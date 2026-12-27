//! Grove modules on the Pmod to Grove adapter: the ADC and what builds on it, and the actuators.

use std::path::Path;

use super::{float, invalid, round, GroveGroup, Io, Pmod, LOG_START};
use crate::{drivers::microblaze::MicroblazeInfo, gpio::Direction, Error, Overlay, Result};

const CONFIG_IOP_SWITCH: u32 = 0x1;

const READ_RAW_DATA: u32 = 0x2;
const READ_VOLTAGE: u32 = 0x3;
const READ_AND_LOG_RAW_DATA: u32 = 0x4;
const READ_AND_LOG_VOLTAGE: u32 = 0x5;
const RESET_ADC: u32 = 0xC;
const ADC_LOG_END: usize = LOG_START + 1000 * 4;

const PLAY_TONE: u32 = 0x3;
const PLAY_DEMO: u32 = 0x5;

const LEDBAR_RESET: u32 = 0x3;
const WRITE_LEDS: u32 = 0x5;
const SET_BRIGHTNESS: u32 = 0x7;
const SET_LEVEL: u32 = 0x9;
const READ_LEDS: u32 = 0xB;

const START_WAVEFORM: u32 = 0x2;
const STOP_WAVEFORM: u32 = 0x3;
const READ_IS_PLAYING: u32 = 0x4;

/// Starts a program and tells it which pins to use.
pub(super) fn on_group(
    overlay: &Overlay,
    info: &MicroblazeInfo,
    program: impl AsRef<Path>,
    pins: &[u32],
) -> Result<Pmod> {
    let microblaze = Pmod::new(overlay, info, program)?;
    microblaze.write_mailbox(0, pins)?;
    microblaze.write_blocking_command(CONFIG_IOP_SWITCH)?;
    Ok(microblaze)
}

/// The Grove ADC, a 12-bit converter (ADC121C021) on I2C: PYNQ's `Grove_ADC`.
#[derive(Debug)]
pub struct GroveAdc {
    /// The IO processor.
    pub microblaze: Pmod,
    log_interval_ms: u32,
    log_running: bool,
}

impl GroveAdc {
    /// The program this driver needs.
    pub const PROGRAM: &'static str = "pmod_grove_adc.bin";

    /// Starts the program for the converter on group G3 or G4.
    pub fn new(
        overlay: &Overlay,
        info: &MicroblazeInfo,
        program: impl AsRef<Path>,
        group: GroveGroup,
    ) -> Result<Self> {
        let pins = group.require_i2c()?.pins();
        let microblaze = on_group(overlay, info, program, &pins)?;
        Ok(Self { microblaze, log_interval_ms: 1000, log_running: false })
    }

    fn sample(&self, command: u32) -> Result<u32> {
        self.microblaze.write_blocking_command(command)?;
        self.microblaze.read_mailbox(0)
    }

    /// The raw value of the converter.
    pub fn read_raw(&self) -> Result<u32> {
        self.sample(READ_RAW_DATA)
    }

    /// The voltage at the input.
    pub fn read(&self) -> Result<f64> {
        self.sample(READ_VOLTAGE).map(float)
    }

    /// Sets the time between two samples of a log, in milliseconds. It starts at 1000.
    pub fn set_log_interval_ms(&mut self, interval_ms: u32) -> Result<()> {
        self.log_interval_ms = interval_ms;
        self.microblaze.write_mailbox(0x4, &[interval_ms])
    }

    fn start(&mut self, command: u32) -> Result<()> {
        self.log_running = true;
        self.set_log_interval_ms(self.log_interval_ms)?;
        self.microblaze.write_non_blocking_command(command)
    }

    /// Starts logging raw values.
    pub fn start_log_raw(&mut self) -> Result<()> {
        self.start(READ_AND_LOG_RAW_DATA)
    }

    /// Starts logging voltages.
    pub fn start_log(&mut self) -> Result<()> {
        self.start(READ_AND_LOG_VOLTAGE)
    }

    fn stop(&mut self) -> Result<()> {
        if !self.log_running {
            return Err(invalid("No grove ADC log running."));
        }
        self.microblaze.write_non_blocking_command(RESET_ADC)?;
        self.log_running = false;
        Ok(())
    }

    /// Stops the log of raw values.
    pub fn stop_log_raw(&mut self) -> Result<()> {
        self.stop()
    }

    /// Stops the log of voltages.
    pub fn stop_log(&mut self) -> Result<()> {
        self.stop()
    }

    /// Stops the log and returns the raw values.
    pub fn get_log_raw(&mut self) -> Result<Vec<u32>> {
        self.stop()?;
        self.microblaze.read_log(LOG_START, ADC_LOG_END)
    }

    /// Stops the log and returns the voltages.
    pub fn get_log(&mut self) -> Result<Vec<f64>> {
        Ok(self.get_log_raw()?.into_iter().map(|r| round(float(r), 4)).collect())
    }

    /// Resets the converter.
    pub fn reset(&self) -> Result<()> {
        self.microblaze.write_blocking_command(RESET_ADC)
    }
}

/// The Grove light sensor, read through the Grove ADC: PYNQ's `Grove_Light`.
///
/// Values are the resistance of the sensor, from about 5 (brightest) to 35 (darkest).
#[derive(Debug)]
pub struct GroveLight {
    /// The converter the sensor is connected to.
    pub adc: GroveAdc,
}

impl GroveLight {
    /// See [`GroveAdc::new`].
    pub fn new(
        overlay: &Overlay,
        info: &MicroblazeInfo,
        program: impl AsRef<Path>,
        group: GroveGroup,
    ) -> Result<Self> {
        Ok(Self { adc: GroveAdc::new(overlay, info, program, group)? })
    }

    fn resistance(raw: u32) -> Result<f64> {
        if !(1..=4095).contains(&raw) {
            return Err(out_of_range());
        }
        Ok(round((4095.0 - f64::from(raw)) * 10.0 / f64::from(raw), 2))
    }

    /// The current resistance.
    pub fn read(&self) -> Result<f64> {
        Self::resistance(self.adc.read_raw()?)
    }

    /// Starts logging.
    pub fn start_log(&mut self) -> Result<()> {
        self.adc.start_log_raw()
    }

    /// Stops logging.
    pub fn stop_log(&mut self) -> Result<()> {
        self.adc.stop_log_raw()
    }

    /// Stops the log and returns the resistances.
    pub fn get_log(&mut self) -> Result<Vec<f64>> {
        self.adc.get_log_raw()?.into_iter().map(Self::resistance).collect()
    }
}

/// The hardware version of a Grove temperature sensor, which decides the thermistor constant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThermistorVersion {
    /// Version 1.0.
    V1_0,
    /// Version 1.1.
    V1_1,
    /// Version 1.2.
    #[default]
    V1_2,
}

/// The Grove temperature sensor, a thermistor read through the Grove ADC: PYNQ's `Grove_TMP`.
#[derive(Debug)]
pub struct GroveTmp {
    /// The converter the sensor is connected to.
    pub adc: GroveAdc,
    b_value: f64,
}

impl GroveTmp {
    /// See [`GroveAdc::new`].
    pub fn new(
        overlay: &Overlay,
        info: &MicroblazeInfo,
        program: impl AsRef<Path>,
        group: GroveGroup,
        version: ThermistorVersion,
    ) -> Result<Self> {
        let b_value = match version {
            ThermistorVersion::V1_0 => 3975.0,
            ThermistorVersion::V1_1 | ThermistorVersion::V1_2 => 4250.0,
        };
        Ok(Self { adc: GroveAdc::new(overlay, info, program, group)?, b_value })
    }

    fn celsius(&self, raw: u32) -> Result<f64> {
        if !(1..4095).contains(&raw) {
            return Err(out_of_range());
        }
        let ratio = 4095.0 / f64::from(raw) - 1.0;
        Ok(round(1.0 / (ratio.ln() / self.b_value + 1.0 / 298.15) - 273.15, 2))
    }

    /// The current temperature in degrees Celsius.
    pub fn read(&self) -> Result<f64> {
        self.celsius(self.adc.read_raw()?)
    }

    /// Starts logging.
    pub fn start_log(&mut self) -> Result<()> {
        self.adc.start_log_raw()
    }

    /// Stops logging.
    pub fn stop_log(&mut self) -> Result<()> {
        self.adc.stop_log_raw()
    }

    /// Stops the log and returns the temperatures.
    pub fn get_log(&mut self) -> Result<Vec<f64>> {
        let log = self.adc.get_log_raw()?;
        log.into_iter().map(|raw| self.celsius(raw)).collect()
    }
}

fn out_of_range() -> Error {
    Error::Peripheral("value out of range or device not connected".into())
}

/// The Grove PIR motion sensor: PYNQ's `Grove_PIR`.
#[derive(Debug)]
pub struct GrovePir {
    /// The input the sensor is connected to.
    pub io: Io,
}

impl GrovePir {
    /// Starts the developer mode program (see [`super::DevMode::PROGRAM`]) for the sensor on group G1
    /// or G2.
    pub fn new(
        overlay: &Overlay,
        info: &MicroblazeInfo,
        program: impl AsRef<Path>,
        group: GroveGroup,
    ) -> Result<Self> {
        if !matches!(group, GroveGroup::G1 | GroveGroup::G2) {
            return Err(invalid("Group number can only be G1 - G2."));
        }
        let pin = group.pins()[0] as u8;
        Ok(Self { io: Io::new(overlay, info, program, pin, Direction::In)? })
    }

    /// Whether there is motion.
    pub fn read(&self) -> Result<bool> {
        self.io.read()
    }
}

/// The Grove buzzer: PYNQ's `Grove_Buzzer`.
#[derive(Debug)]
pub struct GroveBuzzer {
    /// The IO processor.
    pub microblaze: Pmod,
}

impl GroveBuzzer {
    /// The program this driver needs.
    pub const PROGRAM: &'static str = "pmod_grove_buzzer.bin";

    /// Starts the program for the buzzer on any group.
    pub fn new(
        overlay: &Overlay,
        info: &MicroblazeInfo,
        program: impl AsRef<Path>,
        group: GroveGroup,
    ) -> Result<Self> {
        Ok(Self { microblaze: on_group(overlay, info, program, &group.pins())? })
    }

    /// Plays a tone with a period of `period_us` microseconds for `cycles` periods, both from 1 to
    /// 32767.
    pub fn play_tone(&self, period_us: u32, cycles: u32) -> Result<()> {
        if !(1..32768).contains(&period_us) {
            return Err(invalid("Valid tone period is between 1 and 32767."));
        }
        if !(1..32768).contains(&cycles) {
            return Err(invalid("Valid number of cycles is between 1 and 32767."));
        }
        self.microblaze.write_mailbox(0, &[period_us, cycles])?;
        self.microblaze.write_blocking_command(PLAY_TONE)
    }

    /// Plays a melody.
    pub fn play_melody(&self) -> Result<()> {
        self.microblaze.write_blocking_command(PLAY_DEMO)
    }
}

/// The Grove LED bar of ten segments: PYNQ's `Grove_LEDbar`.
///
/// Bit 0 of a value is the red LED, and bit 9 the far green one.
#[derive(Debug)]
pub struct GroveLedbar {
    /// The IO processor.
    pub microblaze: Pmod,
}

impl GroveLedbar {
    /// The program this driver needs.
    pub const PROGRAM: &'static str = "pmod_grove_ledbar.bin";
    /// Full brightness.
    pub const HIGH: u8 = 0xFF;
    /// Medium brightness.
    pub const MED: u8 = 0xAA;
    /// Low brightness.
    pub const LOW: u8 = 0x01;
    /// Off.
    pub const OFF: u8 = 0x00;

    /// Starts the program for the bar on any group.
    pub fn new(
        overlay: &Overlay,
        info: &MicroblazeInfo,
        program: impl AsRef<Path>,
        group: GroveGroup,
    ) -> Result<Self> {
        Ok(Self { microblaze: on_group(overlay, info, program, &group.pins())? })
    }

    /// Turns all LEDs off.
    pub fn reset(&self) -> Result<()> {
        self.microblaze.write_blocking_command(LEDBAR_RESET)
    }

    /// Turns each LED on or off, according to the lower ten bits of `leds`.
    pub fn write_binary(&self, leds: u32) -> Result<()> {
        self.microblaze.write_mailbox(0, &[leds])?;
        self.microblaze.write_blocking_command(WRITE_LEDS)
    }

    /// Like [`GroveLedbar::write_binary`], with a brightness for each LED. PYNQ's default is
    /// [`GroveLedbar::MED`] for all of them.
    pub fn write_brightness(&self, leds: u32, brightness: [u8; 10]) -> Result<()> {
        let mut data = [leds; 11];
        for (word, level) in data[1..].iter_mut().zip(brightness) {
            *word = level.into();
        }
        self.microblaze.write_mailbox(0, &data)?;
        self.microblaze.write_blocking_command(SET_BRIGHTNESS)
    }

    /// Lights `level` (1 to 10) LEDs with brightness 0 (off) to 3, starting at the green end if
    /// `green_to_red`.
    pub fn write_level(&self, level: u32, brightness: u32, green_to_red: bool) -> Result<()> {
        self.microblaze.write_mailbox(0, &[level, brightness, green_to_red.into()])?;
        self.microblaze.write_blocking_command(SET_LEVEL)
    }

    /// The state of the LEDs as ten binary digits, the red LED last.
    pub fn read(&self) -> Result<String> {
        self.microblaze.write_blocking_command(READ_LEDS)?;
        Ok(format!("{:010b}", self.microblaze.read_mailbox(0)?))
    }
}

/// The Grove haptic motor (DRV2605L): PYNQ's `Grove_HapticMotor`.
#[derive(Debug)]
pub struct GroveHapticMotor {
    /// The IO processor.
    pub microblaze: Pmod,
}

impl GroveHapticMotor {
    /// The program this driver needs.
    pub const PROGRAM: &'static str = "pmod_grove_haptic_motor.bin";

    /// Starts the program for the motor on group G3 or G4.
    pub fn new(
        overlay: &Overlay,
        info: &MicroblazeInfo,
        program: impl AsRef<Path>,
        group: GroveGroup,
    ) -> Result<Self> {
        let pins = group.require_i2c()?.pins();
        Ok(Self { microblaze: on_group(overlay, info, program, &pins)? })
    }

    /// Plays effect 1 to 127.
    pub fn play(&self, effect: u8) -> Result<()> {
        if !(1..=127).contains(&effect) {
            return Err(invalid("Valid effect identifiers are within 1 and 127."));
        }
        self.microblaze.write_mailbox(0, &[effect.into(), 0])?;
        self.microblaze.write_blocking_command(START_WAVEFORM)
    }

    /// Plays up to 8 effects (1 to 127) and pauses. A pause is negative, from -1 to -127, in steps of
    /// 10 ms.
    pub fn play_sequence(&self, sequence: &[i32]) -> Result<()> {
        if !(1..=8).contains(&sequence.len()) {
            return Err(invalid("The sequence must contain 1 to 8 values."));
        }
        let mut data = [0; 8];
        for (word, &value) in data.iter_mut().zip(sequence) {
            *word = match value {
                -127..=-1 => value.unsigned_abs() + 128,
                1..=127 => value.unsigned_abs(),
                _ => return Err(invalid("Valid values are within -127 and -1, or 1 and 127.")),
            };
        }
        self.microblaze.write_mailbox(0, &data)?;
        self.microblaze.write_blocking_command(START_WAVEFORM)
    }

    /// Stops the motor.
    pub fn stop(&self) -> Result<()> {
        self.microblaze.write_blocking_command(STOP_WAVEFORM)
    }

    /// Whether an effect is playing.
    pub fn is_playing(&self) -> Result<bool> {
        self.microblaze.write_blocking_command(READ_IS_PLAYING)?;
        Ok(self.microblaze.read_mailbox(0)? == 1)
    }
}
