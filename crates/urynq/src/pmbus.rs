//! The power, voltage, current and temperature sensors of the board, as `pmbus` in PYNQ.
//!
//! The sensors are read from the Linux hwmon interface in `/sys/class/hwmon`, which is what
//! `libsensors` reads too. Sensors that share a label belong to the same power rail, so the voltage,
//! current and power of a rail come together:
//!
//! ```no_run
//! # fn example() -> urynq::Result<()> {
//! let rails = urynq::pmbus::get_rails()?;
//! if let Some(power) = rails.get("VCCINT").and_then(|rail| rail.power.as_ref()) {
//!     println!("{}: {:.3} W", power.name, power.value()?);
//! }
//! # Ok(()) }
//! ```

use std::{
    collections::BTreeMap,
    fs, io,
    iter::once,
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex, MutexGuard, PoisonError},
    thread::{self, JoinHandle},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use crate::{Error, Result};

/// One reading of the board: a voltage, a current or a power.
#[derive(Clone, Debug)]
pub struct Sensor {
    /// The name of the sensor, such as `VCCINT_voltage`.
    pub name: String,
    /// The file that holds the raw reading.
    path: PathBuf,
    /// What the raw reading is divided by to get volts, amperes or watts.
    divisor: f64,
}

impl Sensor {
    /// Reads the sensor now. The value is in volts, amperes or watts, depending on the sensor.
    pub fn value(&self) -> Result<f64> {
        let text = fs::read_to_string(&self.path)
            .map_err(|source| Error::File { path: self.path.clone(), source })?;
        let raw: i64 = text.trim().parse().map_err(|_| invalid(&self.path, &text))?;
        Ok(raw as f64 / self.divisor)
    }
}

/// The sensors that measure one power rail. Each one is `None` if the board does not have it.
#[derive(Clone, Debug)]
pub struct Rail {
    /// The name of the rail, which is the label of its sensors.
    pub name: String,
    /// The voltage sensor, in volts.
    pub voltage: Option<Sensor>,
    /// The current sensor, in amperes.
    pub current: Option<Sensor>,
    /// The power sensor, in watts.
    pub power: Option<Sensor>,
}

impl Rail {
    fn new(name: String) -> Self {
        Self { name, voltage: None, current: None, power: None }
    }
}

/// The kinds of hwmon reading that make up a rail, in the order of libsensors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Voltage,
    Power,
    Current,
}

impl Kind {
    const ALL: [Kind; 3] = [Kind::Voltage, Kind::Power, Kind::Current];

    /// The start of the file name, such as `in` for `in1_input`.
    fn prefix(self) -> &'static str {
        match self {
            Kind::Voltage => "in",
            Kind::Power => "power",
            Kind::Current => "curr",
        }
    }

    /// The raw readings are in millivolts, microwatts and milliamperes.
    fn divisor(self) -> f64 {
        match self {
            Kind::Voltage | Kind::Current => 1e3,
            Kind::Power => 1e6,
        }
    }

    /// The word the sensor name ends with.
    fn word(self) -> &'static str {
        match self {
            Kind::Voltage => "voltage",
            Kind::Power => "power",
            Kind::Current => "current",
        }
    }

    fn slot(self, rail: &mut Rail) -> &mut Option<Sensor> {
        match self {
            Kind::Voltage => &mut rail.voltage,
            Kind::Power => &mut rail.power,
            Kind::Current => &mut rail.current,
        }
    }
}

/// Returns the power rails of the board, by name.
///
/// Sensors with the same label on different chips are merged into one rail. If two sensors of the
/// same kind have the same label, the last one found wins. Returns no rails if the board has no
/// hwmon devices.
pub fn get_rails() -> Result<BTreeMap<String, Rail>> {
    get_rails_in(Path::new("/"))
}

fn get_rails_in(root: &Path) -> Result<BTreeMap<String, Rail>> {
    let dir = root.join("sys/class/hwmon");
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(source) => return Err(Error::File { path: dir, source }),
    };
    let mut chips: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    chips.sort();

    let mut rails = BTreeMap::new();
    for chip in chips {
        for (kind, number) in features(&chip)? {
            let feature = format!("{}{number}", kind.prefix());
            let label = match fs::read_to_string(chip.join(format!("{feature}_label"))) {
                Ok(label) => label.trim_end().to_owned(),
                Err(_) => feature.clone(),
            };
            let sensor = Sensor {
                name: format!("{label}_{}", kind.word()),
                path: chip.join(format!("{feature}_input")),
                divisor: kind.divisor(),
            };
            let rail = rails.entry(label.clone()).or_insert_with(|| Rail::new(label));
            *kind.slot(rail) = Some(sensor);
        }
    }
    Ok(rails)
}

/// The readings in a chip directory, such as `in1_input`, in the order of kind and number.
fn features(chip: &Path) -> Result<Vec<(Kind, u32)>> {
    let entries = fs::read_dir(chip).map_err(|source| Error::File { path: chip.to_owned(), source })?;
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(stem) = name.to_str().and_then(|n| n.strip_suffix("_input")) else { continue };
        for kind in Kind::ALL {
            if let Some(number) = stem.strip_prefix(kind.prefix()).and_then(|n| n.parse().ok()) {
                found.push((kind, number));
            }
        }
    }
    found.sort();
    Ok(found)
}

fn invalid(path: &Path, text: &str) -> Error {
    let reason = format!("{:?} is not a number", text.trim());
    Error::File { path: path.to_owned(), source: io::Error::new(io::ErrorKind::InvalidData, reason) }
}

/// The values recorded by a [`DataRecorder`], as a copy.
#[derive(Clone, Debug)]
pub struct Frame {
    /// The names of the columns: `Mark`, then the sensors in the order they were given.
    pub columns: Vec<String>,
    /// One row per sample: the time in seconds since the Unix epoch, and the values in the order of
    /// `columns`. The first value of each row is the mark that was current when it was taken.
    pub rows: Vec<(f64, Vec<f64>)>,
}

#[derive(Debug)]
struct State {
    mark: i64,
    rows: Vec<(f64, Vec<f64>)>,
}

/// Records sensors in a background thread, as `DataRecorder` in PYNQ.
///
/// [`record`](DataRecorder::record) starts a recording and [`stop`](DataRecorder::stop) ends it. The
/// recorder also stops when it is dropped. [`mark`](DataRecorder::mark) numbers the parts of a
/// recording so that they can be told apart in the [`frame`](DataRecorder::frame).
pub struct DataRecorder {
    sensors: Vec<Sensor>,
    state: Arc<Mutex<State>>,
    recording: Option<Recording>,
}

struct Recording {
    /// Dropping this wakes the thread, which then ends.
    stop: mpsc::Sender<()>,
    handle: JoinHandle<()>,
}

impl DataRecorder {
    /// Creates a recorder for these sensors. Nothing is read until [`record`](DataRecorder::record).
    pub fn new(sensors: Vec<Sensor>) -> Self {
        let state = State { mark: -1, rows: Vec::new() };
        Self { sensors, state: Arc::new(Mutex::new(state)), recording: None }
    }

    /// Starts recording a sample of every sensor each `interval`, and counts a new mark.
    pub fn record(&mut self, interval: Duration) -> Result<()> {
        if self.recording.is_some() {
            return Err(Error::Unsupported("the data recorder is already recording".into()));
        }
        lock(&self.state).mark += 1;
        let (stop, stopped) = mpsc::channel();
        let sensors = self.sensors.clone();
        let state = Arc::clone(&self.state);
        let handle = thread::spawn(move || sample(&sensors, &state, interval, &stopped));
        self.recording = Some(Recording { stop, handle });
        Ok(())
    }

    /// Stops recording, and waits for the thread to finish. Does nothing if not recording.
    pub fn stop(&mut self) {
        if let Some(recording) = self.recording.take() {
            drop(recording.stop);
            let _ = recording.handle.join();
        }
    }

    /// Starts a new mark, so that the rows after it can be told apart. Returns the new mark.
    pub fn mark(&self) -> i64 {
        let mut state = lock(&self.state);
        state.mark += 1;
        state.mark
    }

    /// Forgets the recorded rows and starts the marks again from the beginning. The sensors stay the
    /// same, and a recording in progress carries on.
    pub fn reset(&self) {
        let mut state = lock(&self.state);
        state.rows.clear();
        state.mark = -1;
    }

    /// Returns a copy of the rows recorded so far.
    pub fn frame(&self) -> Frame {
        let columns = once("Mark".to_owned()).chain(self.sensors.iter().map(|s| s.name.clone())).collect();
        Frame { columns, rows: lock(&self.state).rows.clone() }
    }
}

impl Drop for DataRecorder {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The body of the recording thread: one sample, then wait for the interval or for a stop.
fn sample(sensors: &[Sensor], state: &Mutex<State>, interval: Duration, stopped: &mpsc::Receiver<()>) {
    loop {
        let mark = lock(state).mark;
        let values = sensors.iter().map(|s| {
            s.value().unwrap_or_else(|e| {
                log::warn!(target: "urynq::pmbus", "{e}");
                f64::NAN
            })
        });
        let row = once(mark as f64).chain(values).collect();
        let time = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
        lock(state).rows.push((time, row));
        if !matches!(stopped.recv_timeout(interval), Err(mpsc::RecvTimeoutError::Timeout)) {
            break;
        }
    }
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_sensors_into_rails_by_label() {
        let root = std::env::temp_dir().join(format!("urynq-{}-pmbus", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let write = |chip: &str, file: &str, text: &str| {
            let dir = root.join("sys/class/hwmon").join(chip);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join(file), text).unwrap();
        };
        write("hwmon0", "in1_input", "850\n");
        write("hwmon0", "in1_label", "VCCINT\n");
        write("hwmon0", "curr1_input", "1200\n");
        write("hwmon0", "curr1_label", "VCCINT\n");
        write("hwmon0", "power1_input", "1020000\n");
        write("hwmon0", "power1_label", "VCCINT\n");
        write("hwmon0", "in2_input", "1800\n");
        write("hwmon0", "temp1_input", "40000\n");
        write("hwmon1", "in1_input", "3300\n");
        write("hwmon1", "in1_label", "VCC3V3\n");

        let rails = get_rails_in(&root).unwrap();
        assert_eq!(rails.keys().collect::<Vec<_>>(), ["VCC3V3", "VCCINT", "in2"]);
        let vccint = &rails["VCCINT"];
        assert_eq!(vccint.voltage.as_ref().unwrap().value().unwrap(), 0.85);
        assert_eq!(vccint.current.as_ref().unwrap().value().unwrap(), 1.2);
        let power = vccint.power.as_ref().unwrap();
        assert_eq!((power.name.as_str(), power.value().unwrap()), ("VCCINT_power", 1.02));
        assert!(rails["in2"].current.is_none() && rails["in2"].power.is_none());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn records_samples_until_stopped() {
        let dir = std::env::temp_dir().join(format!("urynq-{}-recorder", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("value");
        fs::write(&path, "2500\n").unwrap();
        let sensor = Sensor { name: "x_voltage".into(), path, divisor: 1e3 };

        let mut recorder = DataRecorder::new(vec![sensor]);
        recorder.record(Duration::from_millis(1)).unwrap();
        thread::sleep(Duration::from_millis(20));
        assert_eq!(recorder.mark(), 1);
        recorder.stop();
        fs::remove_dir_all(&dir).unwrap();

        let frame = recorder.frame();
        assert_eq!(frame.columns, ["Mark", "x_voltage"]);
        assert_eq!(frame.rows[0].1, [0.0, 2.5]);
        recorder.reset();
        assert!(recorder.frame().rows.is_empty());
    }
}
