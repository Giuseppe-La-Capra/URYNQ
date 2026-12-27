//! What all camera sensors share, as in `pynq.lib.video.sensors.camera_sensor`.

use std::{
    any::Any,
    fmt,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::fd::AsRawFd,
    path::{Path, PathBuf},
    thread::sleep,
    time::Duration,
};

use super::super::{BayerPhase, I2cMaster};
use crate::{Error, Mmio, Result};

/// The ioctl of i2c-dev that sets the address of the device.
const I2C_SLAVE: libc::c_ulong = 0x0703;
/// The data register of channel 2 of the GPIO, which powers the camera.
const CAMERA_POWER: usize = 0x08;
/// The bus to use if none is labelled, as PYNQ.
const DEFAULT_BUS: u32 = 6;

/// The I2C bus a sensor is on.
pub type SensorBus = Box<dyn I2cMaster + Send>;

/// An I2C bus of Linux, `/dev/i2c-N`.
#[derive(Debug)]
pub struct LinuxI2c {
    device: File,
    path: PathBuf,
    address: Option<u8>,
}

impl LinuxI2c {
    /// Opens bus number `bus`.
    pub fn open(bus: u32) -> Result<Self> {
        let path = PathBuf::from(format!("/dev/i2c-{bus}"));
        match OpenOptions::new().read(true).write(true).open(&path) {
            Ok(device) => Ok(Self { device, path, address: None }),
            Err(source) => Err(Error::File { path, source }),
        }
    }

    fn select(&mut self, address: u8) -> Result<()> {
        if self.address != Some(address) {
            // SAFETY: the ioctl takes the address itself, not a pointer.
            let result =
                unsafe { libc::ioctl(self.device.as_raw_fd(), I2C_SLAVE as _, libc::c_ulong::from(address)) };
            if result < 0 {
                return Err(Error::Write { path: self.path.clone(), source: io::Error::last_os_error() });
            }
            self.address = Some(address);
        }
        Ok(())
    }
}

impl I2cMaster for LinuxI2c {
    // Every transfer ends with a stop: i2c-dev cannot keep the bus between two calls.
    fn send(&mut self, address: u8, data: &[u8], _repeated_start: bool) -> Result<()> {
        self.select(address)?;
        let written = self.device.write(data);
        written.map(drop).map_err(|source| Error::Write { path: self.path.clone(), source })
    }

    fn receive(&mut self, address: u8, data: &mut [u8]) -> Result<()> {
        self.select(address)?;
        let read = self.device.read_exact(data);
        read.map_err(|source| Error::File { path: self.path.clone(), source })
    }

    fn wait(&mut self) -> Result<()> {
        Ok(())
    }
}

/// Finds the camera I2C bus of Linux by its `RPICAM` label. Without one this is bus 6, and a warning
/// is logged.
pub fn find_i2c_bus() -> Result<u32> {
    let dev = Path::new("/dev");
    let entries = fs::read_dir(dev).map_err(|source| Error::File { path: dev.into(), source })?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(bus) = name.to_str().and_then(|n| n.strip_prefix("i2c-")?.parse::<u32>().ok()) else {
            continue;
        };
        let label = PathBuf::from(format!("/sys/bus/i2c/devices/i2c-{bus}/of_node/label"));
        match fs::read(&label) {
            Ok(text) if String::from_utf8_lossy(&text).contains("RPICAM") => return Ok(bus),
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(source) => return Err(Error::File { path: label, source }),
        }
    }
    log::warn!("RPICAM I2C label not found, falling back to bus {DEFAULT_BUS}");
    Ok(DEFAULT_BUS)
}

/// Turns the camera off and on again through channel 2 of `gpio`, waiting `settle` after each edge.
/// PYNQ waits one second.
///
/// This only switches the power of the sensor. The MIPI lines stay connected, so power the board down
/// before changing cameras.
pub fn power_cycle(gpio: &Mmio, settle: Duration) -> Result<()> {
    gpio.write(CAMERA_POWER, 0)?;
    sleep(settle);
    gpio.write(CAMERA_POWER, 1)?;
    sleep(settle);
    Ok(())
}

/// What the pipeline needs to know about a sensor.
#[derive(Debug)]
pub struct SensorInfo {
    /// Name of the sensor.
    pub name: &'static str,
    /// 7-bit I2C address.
    pub address: u8,
    /// Register of the first byte of the chip ID.
    pub id_register: u16,
    /// The expected chip ID, most significant byte first.
    pub id_value: u32,
    /// Number of registers of the chip ID.
    pub id_bytes: u16,
    /// MIPI data lanes the sensor uses.
    pub lane_count: u32,
    /// Default demosaic Bayer phase.
    pub bayer_phase: BayerPhase,
    /// Default red, green and blue gains. Sensors with their own white balance use 1.
    pub wb_gains: [f32; 3],
    /// The pedestal the sensor adds to every pixel, in 8-bit counts.
    pub black_level: f32,
    /// Default encoding gamma: 1 for a sensor that already encodes its output.
    pub gamma: f32,
    /// The supported modes, as `(width, height, fps)` and the sensor's mode number.
    pub modes: &'static [((u32, u32, u32), u32)],
    /// Delay after each register write of a table.
    pub register_delay: Duration,
}

/// A supported kind of sensor: its information and how to make its driver.
#[derive(Debug)]
pub struct SensorDriver {
    /// Information about the sensor.
    pub info: &'static SensorInfo,
    /// Makes the driver of a sensor on a bus, without accessing it.
    pub new: fn(SensorBus) -> Box<dyn CameraSensor>,
}

impl SensorDriver {
    /// Whether this sensor answers on Linux I2C bus `bus` with its chip ID. An error means that it
    /// does not.
    pub fn probe(&self, bus: u32) -> bool {
        let id = LinuxI2c::open(bus).and_then(|bus| (self.new)(Box::new(bus)).read_id());
        id.is_ok_and(|id| id == self.info.id_value)
    }
}

/// Retries a transfer as PYNQ does: three attempts, a millisecond apart.
fn retry<T>(mut transfer: impl FnMut() -> Result<T>) -> Result<T> {
    for _ in 0..2 {
        if let Ok(value) = transfer() {
            return Ok(value);
        }
        sleep(Duration::from_millis(1));
    }
    transfer()
}

/// A camera sensor with 16-bit register addresses on an I2C bus. Dropping it releases the bus.
pub trait CameraSensor: fmt::Debug + Send {
    /// Information about the sensor.
    fn info(&self) -> &'static SensorInfo;

    /// The bus the sensor is on.
    fn bus(&mut self) -> &mut dyn I2cMaster;

    /// The sensor as [`Any`], to get at what only one kind of sensor has.
    fn as_any_mut(&mut self) -> &mut dyn Any;

    /// Initializes the sensor for mode number `mode` of [`SensorInfo::modes`]. `gpio` powers the
    /// camera; without `power_cycle` it must be on already.
    fn configure(&mut self, mode: u32, gpio: &Mmio, power_cycle: bool) -> Result<()>;

    /// Starts streaming.
    fn start(&mut self) -> Result<()>;

    /// Stops streaming.
    fn stop(&mut self) -> Result<()>;

    /// Turns the test pattern of the sensor on or off. It tests the path over MIPI without the imaging
    /// of the sensor.
    fn test_pattern(&mut self, enable: bool) -> Result<()>;

    /// Toggles horizontal mirroring.
    fn mirror(&mut self) -> Result<()>;

    /// Toggles vertical flipping.
    fn flip(&mut self) -> Result<()>;

    /// Stops, initializes for another mode and starts again, without a power cycle.
    fn reconfigure(&mut self, mode: u32, gpio: &Mmio) -> Result<()> {
        self.stop()?;
        self.configure(mode, gpio, false)?;
        self.start()
    }

    /// Writes one register.
    fn write_reg(&mut self, register: u16, value: u8) -> Result<()> {
        let address = self.info().address;
        let [high, low] = register.to_be_bytes();
        let bus = self.bus();
        retry(|| bus.send(address, &[high, low, value], false))
    }

    /// Reads one register.
    fn read_reg(&mut self, register: u16) -> Result<u8> {
        let address = self.info().address;
        let bus = self.bus();
        retry(|| {
            bus.send(address, &register.to_be_bytes(), false)?;
            let mut value = [0];
            bus.receive(address, &mut value)?;
            Ok(value[0])
        })
    }

    /// Writes a 16-bit value to `register` and the one after it, most significant byte first.
    fn write_reg16(&mut self, register: u16, value: u16) -> Result<()> {
        let [high, low] = value.to_be_bytes();
        self.write_reg(register, high)?;
        self.write_reg(register + 1, low)
    }

    /// Reads a 16-bit value from `register` and the one after it.
    fn read_reg16(&mut self, register: u16) -> Result<u16> {
        Ok(u16::from_be_bytes([self.read_reg(register)?, self.read_reg(register + 1)?]))
    }

    /// Writes a table of registers and values, with [`SensorInfo::register_delay`] after each.
    fn write_config(&mut self, table: &[(u16, u8)]) -> Result<()> {
        let delay = self.info().register_delay;
        for &(register, value) in table {
            self.write_reg(register, value)?;
            sleep(delay);
        }
        Ok(())
    }

    /// Reads the chip ID.
    fn read_id(&mut self) -> Result<u32> {
        let info = self.info();
        let mut id = 0;
        for offset in 0..info.id_bytes {
            id = id << 8 | u32::from(self.read_reg(info.id_register + offset)?);
        }
        Ok(id)
    }

    /// Fails if the chip ID is not the expected one.
    fn verify_sensor_id(&mut self) -> Result<()> {
        let info = self.info();
        let id = self.read_id()?;
        if id != info.id_value {
            return Err(Error::Peripheral(format!(
                "{} not detected: expected ID {:#06X}, got {id:#06X}",
                info.name, info.id_value
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_axi_iic_driver_can_be_a_sensor_bus() {
        fn usable<T: I2cMaster + Send + 'static>() {}
        usable::<crate::drivers::iic::AxiIic>();
    }
}
