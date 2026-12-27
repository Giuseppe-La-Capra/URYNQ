//! The analog converters: Pmod AD2 and Pmod DA4.

use std::path::Path;

use super::{float, invalid, round, Pmod, LOG_START};
use crate::{drivers::microblaze::MicroblazeInfo, Overlay, Result};

const RESET_ADC: u32 = 0x1;
const READ_RAW_DATA: u32 = 0x3;
const READ_VOLTAGE: u32 = 0x5;
const READ_AND_LOG_RAW_DATA: u32 = 0x7;
const READ_AND_LOG_VOLTAGE: u32 = 0x9;
const LOG_END: usize = LOG_START + 1008 * 4;

const FIXEDGEN: u32 = 0x3;

fn command(channels: [bool; 3], code: u32) -> u32 {
    let [ch1, ch2, ch3] = channels.map(u32::from);
    ch3 << 6 | ch2 << 5 | ch1 << 4 | code
}

/// The Pmod AD2, a 12-bit analog-to-digital converter (AD7991): PYNQ's `Pmod_ADC`.
///
/// `channels` says which of the channels 1 to 3 to use; PYNQ's default is only the first. The fourth
/// channel is not available because of jumper JP1.
#[derive(Debug)]
pub struct Adc {
    /// The IO processor.
    pub microblaze: Pmod,
    log_running: bool,
}

impl Adc {
    /// The program this driver needs.
    pub const PROGRAM: &'static str = "pmod_adc.bin";

    /// Starts the program at `program` on the IO processor.
    pub fn new(overlay: &Overlay, info: &MicroblazeInfo, program: impl AsRef<Path>) -> Result<Self> {
        Ok(Self { microblaze: Pmod::new(overlay, info, program)?, log_running: false })
    }

    /// Resets the converter.
    pub fn reset(&self) -> Result<()> {
        self.microblaze.write_blocking_command(RESET_ADC)
    }

    fn sample(&self, channels: [bool; 3], code: u32) -> Result<Vec<u32>> {
        self.microblaze.write_blocking_command(command(channels, code))?;
        let readings: [u32; 3] = self.microblaze.read_mailbox_words(0)?;
        Ok(readings.into_iter().zip(channels).filter_map(|(r, on)| on.then_some(r)).collect())
    }

    /// Takes one raw sample of each selected channel.
    pub fn read_raw(&self, channels: [bool; 3]) -> Result<Vec<u32>> {
        self.sample(channels, READ_RAW_DATA)
    }

    /// Takes one sample of each selected channel, in volts.
    pub fn read(&self, channels: [bool; 3]) -> Result<Vec<f64>> {
        let readings = self.sample(channels, READ_VOLTAGE)?;
        Ok(readings.into_iter().map(|r| round(float(r), 4)).collect())
    }

    fn start(&mut self, channels: [bool; 3], code: u32, interval_us: u32) -> Result<()> {
        self.log_running = true;
        self.microblaze.write_mailbox(0, &[interval_us])?;
        self.microblaze.write_non_blocking_command(command(channels, code))
    }

    /// Starts logging raw values every `interval_us` microseconds. PYNQ's default is 100.
    pub fn start_log_raw(&mut self, channels: [bool; 3], interval_us: u32) -> Result<()> {
        self.start(channels, READ_AND_LOG_RAW_DATA, interval_us)
    }

    /// Starts logging voltages every `interval_us` microseconds. PYNQ's default is 100.
    pub fn start_log(&mut self, channels: [bool; 3], interval_us: u32) -> Result<()> {
        self.start(channels, READ_AND_LOG_VOLTAGE, interval_us)
    }

    fn stop(&mut self) -> Result<()> {
        if !self.log_running {
            return Err(invalid("No ADC log running."));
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
        self.microblaze.read_log(LOG_START, LOG_END)
    }

    /// Stops the log and returns the voltages.
    pub fn get_log(&mut self) -> Result<Vec<f64>> {
        Ok(self.get_log_raw()?.into_iter().map(|r| round(float(r), 4)).collect())
    }
}

/// The Pmod DA4, a 12-bit digital-to-analog converter (AD5628): PYNQ's `Pmod_DAC`.
#[derive(Debug)]
pub struct Dac {
    /// The IO processor.
    pub microblaze: Pmod,
}

impl Dac {
    /// The program this driver needs.
    pub const PROGRAM: &'static str = "pmod_dac.bin";

    /// Starts the program at `program` on the IO processor.
    pub fn new(overlay: &Overlay, info: &MicroblazeInfo, program: impl AsRef<Path>) -> Result<Self> {
        Ok(Self { microblaze: Pmod::new(overlay, info, program)? })
    }

    /// Sets the output voltage, from 0 to 2.5.
    pub fn write(&self, volts: f64) -> Result<()> {
        if !(0.0..=2.5).contains(&volts) {
            return Err(invalid("Requested value not in range [0.00, 2.50]."));
        }
        let code = (volts / 0.000_610_5) as u32;
        self.microblaze.write_blocking_command(code << 20 | FIXEDGEN)
    }
}
