//! Programs that use the timers of the IO processor, and the Pmod DPOT.

use std::path::Path;

use super::{invalid, Pmod, DIGITAL_PINS};
use crate::{drivers::microblaze::MicroblazeInfo, Overlay, Result};

const CONFIG_IOP_SWITCH: u32 = 0x1;

const GENERATE: u32 = 0x3;
const STOP: u32 = 0x5;

const STOP_TIMER: u32 = 0x3;
const GENERATE_FOREVER: u32 = 0x5;
const GENERATE_N_TIMES: u32 = 0x7;
const EVENT_OCCURED: u32 = 0x9;
const COUNT_EVENTS: u32 = 0xB;
const MEASURE_PERIOD: u32 = 0xD;

const CANCEL: u32 = 0x1;
const SET_POT_SIMPLE: u32 = 0x3;
const SET_POT_RAMP: u32 = 0x5;

/// Starts a program that works on one pin.
fn on_pin(overlay: &Overlay, info: &MicroblazeInfo, program: impl AsRef<Path>, index: u8) -> Result<Pmod> {
    if index >= DIGITAL_PINS {
        return Err(invalid("Valid pin indexes are 0 - 7."));
    }
    let microblaze = Pmod::new(overlay, info, program)?;
    microblaze.write_mailbox(0, &[index.into()])?;
    microblaze.write_blocking_command(CONFIG_IOP_SWITCH)?;
    Ok(microblaze)
}

/// A pulse-width modulated output on one pin: PYNQ's `Pmod_PWM`.
#[derive(Debug)]
pub struct Pwm {
    /// The IO processor.
    pub microblaze: Pmod,
}

impl Pwm {
    /// The program this driver needs.
    pub const PROGRAM: &'static str = "pmod_pwm.bin";

    /// Starts the program at `program` for the pin at `index`.
    pub fn new(
        overlay: &Overlay,
        info: &MicroblazeInfo,
        program: impl AsRef<Path>,
        index: u8,
    ) -> Result<Self> {
        Ok(Self { microblaze: on_pin(overlay, info, program, index)? })
    }

    /// Generates a signal with a period of `period_us` microseconds (1 to 65535) that is high for
    /// `duty_percent` percent of it (1 to 98, as in PYNQ).
    pub fn generate(&self, period_us: u32, duty_percent: u32) -> Result<()> {
        if !(1..65536).contains(&period_us) {
            return Err(invalid("Valid tone period is between 1 and 65536."));
        }
        if !(1..99).contains(&duty_percent) {
            return Err(invalid("Valid duty cycle is between 1 and 99."));
        }
        self.microblaze.write_mailbox(0, &[period_us, duty_percent])?;
        self.microblaze.write_blocking_command(GENERATE)
    }

    /// Stops the signal.
    pub fn stop(&self) -> Result<()> {
        self.microblaze.write_blocking_command(STOP)
    }
}

/// The timer of the IO processor, generating or capturing on one pin: PYNQ's `Pmod_Timer`.
///
/// Periods are in clock cycles of the IO processor.
#[derive(Debug)]
pub struct Timer {
    /// The IO processor.
    pub microblaze: Pmod,
    clk_period_ns: u64,
}

impl Timer {
    /// The program this driver needs.
    pub const PROGRAM: &'static str = "pmod_timer.bin";

    /// Starts the program at `program` for the pin at `index`.
    ///
    /// The clock period is taken from PL clock 0.
    pub fn new(
        overlay: &Overlay,
        info: &MicroblazeInfo,
        program: impl AsRef<Path>,
        index: u8,
    ) -> Result<Self> {
        let clk_period_ns = (1000.0 / overlay.pl_clock_mhz(0)?) as u64;
        Ok(Self { microblaze: on_pin(overlay, info, program, index)?, clk_period_ns })
    }

    /// The clock period of the IO processor in whole nanoseconds.
    pub fn clk_period_ns(&self) -> u64 {
        self.clk_period_ns
    }

    /// Stops the timer.
    pub fn stop(&self) -> Result<()> {
        self.microblaze.write_blocking_command(STOP_TIMER)
    }

    /// Generates a pulse of one clock every `period` clocks, `times` times (up to 254), or until
    /// stopped if `times` is 0.
    pub fn generate_pulse(&self, period: u64, times: u32) -> Result<()> {
        if times == 0 {
            if !(3..1 << 32).contains(&period) {
                return Err(invalid("Valid period is between 3 and 4294967296."));
            }
            self.microblaze.write_mailbox(0, &[period as u32])?;
            self.microblaze.write_blocking_command(GENERATE_FOREVER)
        } else if times < 255 {
            if !(3..16_777_217).contains(&period) {
                return Err(invalid("Valid period is between 3 and 16777217."));
            }
            self.microblaze.write_mailbox(0, &[((period as u32 - 2) << 8) | times])?;
            self.microblaze.write_blocking_command(GENERATE_N_TIMES)
        } else {
            Err(invalid("Valid number of times is between 1 and 255."))
        }
    }

    fn measure(&self, period: u64, max: u64, command: u32) -> Result<u32> {
        if !(52..=max).contains(&period) {
            return Err(invalid(format!("Valid period is between 52 and {}.", max + 1)));
        }
        self.microblaze.write_mailbox(0, &[(period - 2) as u32])?;
        self.microblaze.write_blocking_command(command)?;
        self.microblaze.read_mailbox(0)
    }

    /// Whether a rising edge or a high level is seen within `period` clocks.
    pub fn event_detected(&self, period: u64) -> Result<bool> {
        Ok(self.measure(period, u64::from(u32::MAX), EVENT_OCCURED)? != 0)
    }

    /// The number of rising edges within `period` clocks.
    pub fn event_count(&self, period: u64) -> Result<u32> {
        self.measure(period, 1 << 32, COUNT_EVENTS)
    }

    /// Measures the time between two rising edges, in nanoseconds.
    pub fn get_period_ns(&self) -> Result<u64> {
        self.microblaze.write_blocking_command(MEASURE_PERIOD)?;
        Ok(u64::from(self.microblaze.read_mailbox(0)?) * self.clk_period_ns)
    }
}

/// The Pmod DPOT, a digital potentiometer (AD5160): PYNQ's `Pmod_DPOT`.
#[derive(Debug)]
pub struct Dpot {
    /// The IO processor.
    pub microblaze: Pmod,
}

impl Dpot {
    /// The program this driver needs.
    pub const PROGRAM: &'static str = "pmod_dpot.bin";

    /// Starts the program at `program` on the IO processor.
    pub fn new(overlay: &Overlay, info: &MicroblazeInfo, program: impl AsRef<Path>) -> Result<Self> {
        Ok(Self { microblaze: Pmod::new(overlay, info, program)? })
    }

    /// Sets the potentiometer to `value`, then raises it in `step` steps. `log_ms` is for debugging;
    /// PYNQ's default for it and for `step` is 0.
    pub fn write(&self, value: u8, step: u8, log_ms: u32) -> Result<()> {
        if step > 255 - value {
            return Err(invalid(format!("Ramp steps should be in range [0, {}].", 255 - value)));
        }
        self.microblaze.write_non_blocking_command(CANCEL)?;
        self.microblaze.write_mailbox(0, &[value.into(), step.into(), log_ms])?;
        let command = if step == 0 { SET_POT_SIMPLE } else { SET_POT_RAMP };
        self.microblaze.write_non_blocking_command(command)
    }
}
