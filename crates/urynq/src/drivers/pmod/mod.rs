//! Peripherals on a Pmod connector, run by the MicroBlaze of an IO processor, as in `pynq.lib.pmod`.
//!
//! Each driver loads a program into the IO processor and talks to it through a mailbox. The programs
//! are those that come with PYNQ: give the path of the `.bin` file that is named by the `PROGRAM`
//! constant of the driver. An IO processor runs one driver at a time.
//!
//! ```no_run
//! # fn example(overlay: urynq::Overlay) -> urynq::Result<()> {
//! use urynq::drivers::pmod::{self, Adc};
//!
//! let adc = Adc::new(&overlay, &pmod::pmoda(), "pmod/pmod_adc.bin")?;
//! let volts = adc.read([true, false, false])?;
//! # Ok(()) }
//! ```
//!
//! The index of a pin is 0 to 3 on the upper row and 4 to 7 on the lower row, from right to left.

mod adc;
mod devmode;
mod grove;
mod grove_sensors;
mod oled;
mod sensors;
mod timing;

pub use adc::{Adc, Dac};
pub use devmode::{command_word, Cable, CableType, DevMode, Iic, Io, Led8};
pub use grove::{
    GroveAdc, GroveBuzzer, GroveHapticMotor, GroveLedbar, GroveLight, GrovePir, GroveTmp, ThermistorVersion,
};
pub use grove_sensors::{GroveDlight, GroveEarHr, GroveFingerHr, GroveImu, GroveTh02};
pub use oled::{GroveOled, Oled};
pub use sensors::{Als, Tc1, Tmp2};
pub use timing::{Dpot, Pwm, Timer};

use std::{
    ops::{Deref, DerefMut},
    path::Path,
};

use crate::{
    drivers::microblaze::{Microblaze, MicroblazeInfo},
    Error, Overlay, Result,
};

/// Offset of the mailbox in the memory of an IO processor.
pub const MAILBOX_OFFSET: usize = 0xF000;
/// Size of the mailbox in bytes.
pub const MAILBOX_SIZE: usize = 0x1000;
/// Offset in the mailbox of the command word.
pub const MAILBOX_PY2IOP_CMD_OFFSET: usize = 0xFFC;
/// Offset in the mailbox of the address of a developer mode command.
pub const MAILBOX_PY2IOP_ADDR_OFFSET: usize = 0xFF8;
/// Offset in the mailbox of the data of a developer mode command.
pub const MAILBOX_PY2IOP_DATA_OFFSET: usize = 0xF00;

/// The number of pins of a Pmod connector.
pub const DIGITAL_PINS: u8 = 8;

/// The IO processor on connector PMODA.
pub fn pmoda() -> MicroblazeInfo {
    MicroblazeInfo::hierarchy("iop_pmoda")
}

/// The IO processor on connector PMODB.
pub fn pmodb() -> MicroblazeInfo {
    MicroblazeInfo::hierarchy("iop_pmodb")
}

/// A group of pins of the Pmod to Grove adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroveGroup {
    /// Pins 0 and 4.
    G1,
    /// Pins 1 and 5.
    G2,
    /// Pins 7 and 3.
    G3,
    /// Pins 6 and 2.
    G4,
}

impl GroveGroup {
    /// The two pins of the group. For I2C these are SCL and SDA.
    pub fn pins(self) -> [u32; 2] {
        match self {
            GroveGroup::G1 => [0, 4],
            GroveGroup::G2 => [1, 5],
            GroveGroup::G3 => [7, 3],
            GroveGroup::G4 => [6, 2],
        }
    }

    /// Refuses the groups that have no I2C.
    fn require_i2c(self) -> Result<Self> {
        match self {
            GroveGroup::G3 | GroveGroup::G4 => Ok(self),
            _ => Err(invalid("Group number can only be G3 - G4.")),
        }
    }
}

/// The MicroBlaze of a Pmod IO processor, with its mailbox: PYNQ's `Pmod`.
#[derive(Debug)]
pub struct Pmod(Microblaze);

impl Deref for Pmod {
    type Target = Microblaze;

    fn deref(&self) -> &Microblaze {
        &self.0
    }
}

impl DerefMut for Pmod {
    fn deref_mut(&mut self) -> &mut Microblaze {
        &mut self.0
    }
}

impl Pmod {
    /// Loads `program` into the IO processor and starts it.
    pub fn new(overlay: &Overlay, info: &MicroblazeInfo, program: impl AsRef<Path>) -> Result<Self> {
        Microblaze::new(overlay, info, program).map(Self)
    }

    /// Writes words into the mailbox, starting at byte `offset` of it.
    pub fn write_mailbox(&self, offset: usize, words: &[u32]) -> Result<()> {
        self.write_words(MAILBOX_OFFSET + offset, words)
    }

    /// Reads the word at byte `offset` of the mailbox.
    pub fn read_mailbox(&self, offset: usize) -> Result<u32> {
        self.read(MAILBOX_OFFSET + offset)
    }

    /// Reads `N` words, starting at byte `offset` of the mailbox.
    pub fn read_mailbox_words<const N: usize>(&self, offset: usize) -> Result<[u32; N]> {
        let mut words = [0; N];
        self.mmio().read_words(MAILBOX_OFFSET + offset, &mut words)?;
        Ok(words)
    }

    /// Sends a command and spins until the program clears it. There is no timeout, as in PYNQ.
    pub fn write_blocking_command(&self, command: u32) -> Result<()> {
        self.write_non_blocking_command(command)?;
        while self.read_mailbox(MAILBOX_PY2IOP_CMD_OFFSET)? != 0 {
            std::hint::spin_loop();
        }
        Ok(())
    }

    /// Sends a command without waiting.
    pub fn write_non_blocking_command(&self, command: u32) -> Result<()> {
        self.write(MAILBOX_OFFSET + MAILBOX_PY2IOP_CMD_OFFSET, command)
    }

    /// Reads a log that the program keeps in a ring from byte `start` to `end` of its memory.
    ///
    /// The mailbox says where the oldest word is and where the next one will go.
    fn read_log(&self, start: usize, end: usize) -> Result<Vec<u32>> {
        let [head, tail] = self.read_mailbox_words(0x8)?.map(|p| p as usize);
        let words = |from: usize, to: usize| self.read_words(from, to.saturating_sub(from).div_ceil(4));
        if head <= tail {
            return words(head, tail);
        }
        let mut log = words(head, end)?;
        log.extend(words(start, tail)?);
        Ok(log)
    }
}

/// Where the logs of most programs start.
const LOG_START: usize = MAILBOX_OFFSET + 16;

fn invalid(reason: impl Into<String>) -> Error {
    Error::Unsupported(reason.into())
}

/// Rounds as PYNQ does, by printing with `digits` decimals.
fn round(value: f64, digits: usize) -> f64 {
    format!("{value:.digits$}").parse().unwrap_or(value)
}

/// The number in a register that holds an IEEE 754 single.
fn float(register: u32) -> f64 {
    f32::from_bits(register).into()
}

#[cfg(test)]
mod tests;
