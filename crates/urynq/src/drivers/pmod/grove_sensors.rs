//! Grove sensors on the Pmod to Grove adapter with their own programs.

use std::{f64::consts::PI, path::Path};

use super::{float, grove::on_group, invalid, round, GroveGroup, Pmod, LOG_START};
use crate::{drivers::microblaze::MicroblazeInfo, Error, Overlay, Result};

const GET_ACCL_DATA: u32 = 0x3;
const GET_GYRO_DATA: u32 = 0x5;
const GET_COMPASS_DATA: u32 = 0x7;
const GET_TEMPERATURE: u32 = 0xB;
const GET_PRESSURE: u32 = 0xD;
const RESET: u32 = 0xF;

const GET_LIGHT_VALUE: u32 = 0x3;
const GET_LUX_VALUE: u32 = 0x5;

const READ_DATA: u32 = 0x2;
const READ_AND_LOG_DATA: u32 = 0x3;
const STOP_LOG: u32 = 0xC;
const TH02_LOG_END: usize = LOG_START + 500 * 8;
const FINGER_LOG_END: usize = LOG_START + 1000 * 4;

/// The Grove IMU with 10 degrees of freedom (MPU9250 and BMP180): PYNQ's `Grove_IMU`.
#[derive(Debug)]
pub struct GroveImu {
    /// The IO processor.
    pub microblaze: Pmod,
}

impl GroveImu {
    /// The program this driver needs.
    pub const PROGRAM: &'static str = "pmod_grove_imu.bin";

    /// Starts the program for the sensor on group G3 or G4, and resets it.
    pub fn new(
        overlay: &Overlay,
        info: &MicroblazeInfo,
        program: impl AsRef<Path>,
        group: GroveGroup,
    ) -> Result<Self> {
        let pins = group.require_i2c()?.pins();
        let imu = Self { microblaze: on_group(overlay, info, program, &pins)? };
        imu.reset()?;
        Ok(imu)
    }

    /// Resets all the sensors.
    pub fn reset(&self) -> Result<()> {
        self.microblaze.write_blocking_command(RESET)
    }

    /// Reads three signed values and scales them.
    fn vector(&self, command: u32, scale: f64, full: f64) -> Result<[f64; 3]> {
        self.microblaze.write_blocking_command(command)?;
        let data: [u32; 3] = self.microblaze.read_mailbox_words(0)?;
        Ok(data.map(|v| round(f64::from(v as i32) * scale / full, 2)))
    }

    /// The acceleration along the X, Y and Z axes.
    pub fn get_accl(&self) -> Result<[f64; 3]> {
        self.vector(GET_ACCL_DATA, 1.0, 16384.0)
    }

    /// The rotation around the X, Y and Z axes.
    pub fn get_gyro(&self) -> Result<[f64; 3]> {
        self.vector(GET_GYRO_DATA, 250.0, 32768.0)
    }

    /// The magnetic field along the X, Y and Z axes.
    pub fn get_compass(&self) -> Result<[f64; 3]> {
        self.vector(GET_COMPASS_DATA, 1200.0, 4096.0)
    }

    /// The angle in degrees from the X axis towards the Y axis.
    pub fn get_heading(&self) -> Result<f64> {
        let [mx, my, _] = self.get_compass()?;
        let mut heading = 180.0 * my.atan2(mx) / PI;
        if heading < 0.0 {
            heading += 360.0;
        }
        Ok(round(heading, 2))
    }

    /// The heading in degrees, corrected for the tilt of the sensor.
    pub fn get_tilt_heading(&self) -> Result<f64> {
        let [ax, ay, _] = self.get_accl()?;
        let [mx, my, mz] = self.get_compass()?;
        let pitch = (-ax).asin();
        let roll = (ay / pitch.cos()).asin();
        if roll.is_nan() {
            return Err(Error::Peripheral("value out of range or device not connected".into()));
        }
        let xh = mx * pitch.cos() + mz * pitch.sin();
        let yh = mx * roll.sin() * pitch.sin() + my * roll.cos() - mz * roll.sin() * pitch.cos();
        let mut heading = 180.0 * yh.atan2(xh) / PI;
        if yh < 0.0 {
            heading += 360.0;
        }
        Ok(round(heading, 2))
    }

    fn scalar(&self, command: u32) -> Result<f64> {
        self.microblaze.write_blocking_command(command)?;
        Ok(round(float(self.microblaze.read_mailbox(0)?), 2))
    }

    /// The temperature in degrees Celsius.
    pub fn get_temperature(&self) -> Result<f64> {
        self.scalar(GET_TEMPERATURE)
    }

    /// The air pressure in pascal.
    pub fn get_pressure(&self) -> Result<f64> {
        self.scalar(GET_PRESSURE)
    }

    /// The air pressure in atmospheres.
    pub fn get_atm(&self) -> Result<f64> {
        Ok(round(self.get_pressure()? / 101_325.0, 2))
    }

    /// The altitude in metres, from the air pressure.
    pub fn get_altitude(&self) -> Result<f64> {
        let ratio = self.get_pressure()? / 101_325.0;
        Ok(round(44_300.0 * (1.0 - ratio.powf(1.0 / 5.255)), 2))
    }
}

/// The Grove digital light sensor (TCS3414CS): PYNQ's `Grove_Dlight`.
#[derive(Debug)]
pub struct GroveDlight {
    /// The IO processor.
    pub microblaze: Pmod,
}

impl GroveDlight {
    /// The program this driver needs.
    pub const PROGRAM: &'static str = "pmod_grove_dlight.bin";

    /// Starts the program for the sensor on group G3 or G4.
    pub fn new(
        overlay: &Overlay,
        info: &MicroblazeInfo,
        program: impl AsRef<Path>,
        group: GroveGroup,
    ) -> Result<Self> {
        let pins = group.require_i2c()?.pins();
        Ok(Self { microblaze: on_group(overlay, info, program, &pins)? })
    }

    /// The visible and the infrared channel.
    pub fn read_raw_light(&self) -> Result<(u32, u32)> {
        self.microblaze.write_blocking_command(GET_LIGHT_VALUE)?;
        let [visible, infrared] = self.microblaze.read_mailbox_words(0)?;
        Ok((visible, infrared))
    }

    /// The light level in lux.
    pub fn read_lux(&self) -> Result<u32> {
        self.microblaze.write_blocking_command(GET_LUX_VALUE)?;
        self.microblaze.read_mailbox(0x8)
    }
}

/// The Grove ear clip heart rate sensor: PYNQ's `Grove_EarHR`.
#[derive(Debug)]
pub struct GroveEarHr {
    /// The IO processor.
    pub microblaze: Pmod,
}

impl GroveEarHr {
    /// The program this driver needs.
    pub const PROGRAM: &'static str = "pmod_grove_ear_hr.bin";

    /// Starts the program for the sensor on any group.
    pub fn new(
        overlay: &Overlay,
        info: &MicroblazeInfo,
        program: impl AsRef<Path>,
        group: GroveGroup,
    ) -> Result<Self> {
        Ok(Self { microblaze: on_group(overlay, info, program, &group.pins()[..1])? })
    }

    /// The number of beats so far, and the time between the last two in milliseconds.
    pub fn read_raw(&self) -> Result<(u32, u32)> {
        let beats = self.microblaze.read_mailbox(0x4)?;
        let interval_ms = self.microblaze.read_mailbox(0x8 + (beats % 4) as usize * 4)?;
        Ok((beats, interval_ms))
    }

    /// The heart rate in beats per minute.
    pub fn read(&self) -> Result<f64> {
        let (_, interval_ms) = self.read_raw()?;
        if !(1..2500).contains(&interval_ms) {
            return Err(Error::Peripheral("value out of range or device not connected".into()));
        }
        Ok(60_000.0 / f64::from(interval_ms))
    }
}

/// What the two sensors with a log that can be stopped have in common.
macro_rules! logging_grove {
    ($name:ident, $program:literal) => {
        impl $name {
            /// The program this driver needs.
            pub const PROGRAM: &'static str = $program;

            /// Starts the program for the sensor on group G3 or G4.
            pub fn new(
                overlay: &Overlay,
                info: &MicroblazeInfo,
                program: impl AsRef<Path>,
                group: GroveGroup,
            ) -> Result<Self> {
                let pins = group.require_i2c()?.pins();
                Ok(Self { microblaze: on_group(overlay, info, program, &pins)?, log_running: false })
            }

            /// Starts logging every `interval_ms` milliseconds. PYNQ's default is 100.
            pub fn start_log(&mut self, interval_ms: u32) -> Result<()> {
                self.log_running = true;
                self.microblaze.write_mailbox(0x4, &[interval_ms])?;
                self.microblaze.write_non_blocking_command(READ_AND_LOG_DATA)
            }

            /// Stops logging.
            pub fn stop_log(&mut self) -> Result<()> {
                if !self.log_running {
                    return Err(invalid("No grove log running."));
                }
                self.microblaze.write_non_blocking_command(STOP_LOG)?;
                self.log_running = false;
                Ok(())
            }
        }
    };
}

/// The Grove temperature and humidity sensor (TH02): PYNQ's `Grove_TH02`.
#[derive(Debug)]
pub struct GroveTh02 {
    /// The IO processor.
    pub microblaze: Pmod,
    log_running: bool,
}

logging_grove!(GroveTh02, "pmod_grove_th02.bin");

impl GroveTh02 {
    fn convert([temperature, humidity]: [u32; 2]) -> (f64, f64) {
        (f64::from(temperature) / 32.0 - 50.0, f64::from(humidity) / 16.0 - 24.0)
    }

    /// The temperature in degrees Celsius and the relative humidity in percent.
    pub fn read(&self) -> Result<(f64, f64)> {
        self.microblaze.write_blocking_command(READ_DATA)?;
        self.microblaze.read_mailbox_words(0).map(Self::convert)
    }

    /// Stops the log and returns pairs of temperature and humidity.
    pub fn get_log(&mut self) -> Result<Vec<(f64, f64)>> {
        self.stop_log()?;
        let log = self.microblaze.read_log(LOG_START, TH02_LOG_END)?;
        Ok(log.chunks_exact(2).map(|pair| Self::convert([pair[0], pair[1]])).collect())
    }
}

/// The Grove finger clip heart rate sensor: PYNQ's `Grove_FingerHR`.
#[derive(Debug)]
pub struct GroveFingerHr {
    /// The IO processor.
    pub microblaze: Pmod,
    log_running: bool,
}

logging_grove!(GroveFingerHr, "pmod_grove_finger_hr.bin");

impl GroveFingerHr {
    /// The heart rate.
    pub fn read(&self) -> Result<u32> {
        self.microblaze.write_blocking_command(READ_DATA)?;
        self.microblaze.read_mailbox(0)
    }

    /// Stops the log and returns the heart rates.
    pub fn get_log(&mut self) -> Result<Vec<u32>> {
        self.stop_log()?;
        self.microblaze.read_log(LOG_START, FINGER_LOG_END)
    }
}
