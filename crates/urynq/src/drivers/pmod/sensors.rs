//! The sensors: Pmod ALS, Pmod TMP2 and Pmod TC1.

use std::path::Path;

use super::{float, round, Pmod, LOG_START};
use crate::{drivers::microblaze::MicroblazeInfo, Overlay, Result};

const RESET: u32 = 0x1;
const READ_SINGLE_VALUE: u32 = 0x3;
const READ_AND_LOG: u32 = 0x7;
const LOG_END: usize = LOG_START + 1000 * 4;

/// What the three sensors have in common: single reads and a log of them.
macro_rules! logging_sensor {
    ($name:ident, $program:literal) => {
        impl $name {
            /// The program this driver needs.
            pub const PROGRAM: &'static str = $program;

            /// Starts the program at `program` on the IO processor.
            pub fn new(overlay: &Overlay, info: &MicroblazeInfo, program: impl AsRef<Path>) -> Result<Self> {
                Ok(Self { microblaze: Pmod::new(overlay, info, program)?, log_interval_ms: 1000 })
            }

            fn sample(&self) -> Result<u32> {
                self.microblaze.write_blocking_command(READ_SINGLE_VALUE)?;
                self.microblaze.read_mailbox(0)
            }

            /// The time between two samples of a log, in milliseconds. It starts at 1000.
            pub fn log_interval_ms(&self) -> u32 {
                self.log_interval_ms
            }

            /// Sets the time between two samples of a log, in milliseconds.
            pub fn set_log_interval_ms(&mut self, interval_ms: u32) -> Result<()> {
                self.log_interval_ms = interval_ms;
                self.microblaze.write_mailbox(0x4, &[interval_ms])
            }

            /// Starts logging samples.
            pub fn start_log(&mut self) -> Result<()> {
                self.set_log_interval_ms(self.log_interval_ms)?;
                self.microblaze.write_non_blocking_command(READ_AND_LOG)
            }

            /// Stops logging.
            pub fn stop_log(&self) -> Result<()> {
                self.microblaze.write_non_blocking_command(RESET)
            }

            fn log(&self) -> Result<Vec<u32>> {
                self.stop_log()?;
                self.microblaze.read_log(LOG_START, LOG_END)
            }
        }
    };
}

/// The Pmod ALS, an ambient light sensor: PYNQ's `Pmod_ALS`.
#[derive(Debug)]
pub struct Als {
    /// The IO processor.
    pub microblaze: Pmod,
    log_interval_ms: u32,
}

logging_sensor!(Als, "pmod_als.bin");

impl Als {
    /// The current light level, from 0 to 255.
    pub fn read(&self) -> Result<u32> {
        self.sample()
    }

    /// Stops the log and returns the light levels.
    pub fn get_log(&self) -> Result<Vec<u32>> {
        self.log()
    }
}

/// The Pmod TMP2, an ambient temperature sensor (ADT7420): PYNQ's `Pmod_TMP2`.
#[derive(Debug)]
pub struct Tmp2 {
    /// The IO processor.
    pub microblaze: Pmod,
    log_interval_ms: u32,
}

logging_sensor!(Tmp2, "pmod_tmp2.bin");

impl Tmp2 {
    /// The current temperature in degrees Celsius.
    pub fn read(&self) -> Result<f64> {
        Ok(round(float(self.sample()?), 1))
    }

    /// Stops the log and returns the temperatures in degrees Celsius.
    pub fn get_log(&self) -> Result<Vec<f64>> {
        Ok(self.log()?.into_iter().map(|r| round(float(r), 1)).collect())
    }
}

/// The Pmod TC1, a K-type thermocouple converter (MAX31855): PYNQ's `Pmod_TC1`.
#[derive(Debug)]
pub struct Tc1 {
    /// The IO processor.
    pub microblaze: Pmod,
    log_interval_ms: u32,
}

logging_sensor!(Tc1, "pmod_tc1.bin");

impl Tc1 {
    /// The whole 32-bit register of the converter.
    pub fn read_raw(&self) -> Result<u32> {
        self.sample()
    }

    /// The temperature of the reference junction in degrees Celsius.
    pub fn read_junction_temperature(&self) -> Result<f64> {
        self.read_raw().map(Self::junction_temperature)
    }

    /// The temperature at the thermocouple in degrees Celsius.
    pub fn read_thermocouple_temperature(&self) -> Result<f64> {
        self.read_raw().map(Self::thermocouple_temperature)
    }

    /// The alarm flags: bit 0 for an open circuit, bit 1 for a short to ground, bit 2 for a short to
    /// VCC, and bit 16 if any of them is set.
    pub fn read_alarm_flags(&self) -> Result<u32> {
        self.read_raw().map(Self::alarm_flags)
    }

    /// Stops the log and returns the raw registers.
    pub fn get_log(&self) -> Result<Vec<u32>> {
        self.log()
    }

    /// The thermocouple temperature in a raw register.
    pub fn thermocouple_temperature(register: u32) -> f64 {
        // The signed bits 31 to 18, in steps of a quarter degree.
        f64::from(register as i32 >> 18) * 0.25
    }

    /// The reference junction temperature in a raw register.
    pub fn junction_temperature(register: u32) -> f64 {
        // The signed bits 15 to 4, in steps of a sixteenth of a degree.
        f64::from((register << 16) as i32 >> 20) * 0.0625
    }

    /// The alarm flags in a raw register.
    pub fn alarm_flags(register: u32) -> u32 {
        register & 0x0001_000F
    }
}
