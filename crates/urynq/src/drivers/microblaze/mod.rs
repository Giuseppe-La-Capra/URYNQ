//! MicroBlaze subsystems, as in `pynq.lib.pynqmicroblaze`.
//!
//! A subsystem is a MicroBlaze with its program and data in a block RAM that the processing system can
//! also reach, a PS GPIO pin that holds it in reset and, optionally, an interrupt with a second pin to
//! acknowledge it. [`Microblaze`] loads a compiled program (`.bin`) and starts it. Compiling C code, as
//! PYNQ does in Jupyter, is not supported.
//!
//! ```no_run
//! # fn example(overlay: urynq::Overlay) -> urynq::Result<()> {
//! use urynq::drivers::microblaze::{Microblaze, MicroblazeInfo};
//!
//! let info = MicroblazeInfo::hierarchy("iop_pmoda");
//! let mut mb = Microblaze::new(&overlay, &info, "pmod_mailbox.bin")?;
//! mb.write(0xF000, 1)?;
//! mb.reset()?;
//! # Ok(()) }
//! ```

pub mod streams;

use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use crate::{
    gpio::{Direction, Gpio},
    Design, Error, Interrupt, Ip, Mmio, Overlay, Result,
};

/// The names in a design that belong to one MicroBlaze subsystem: PYNQ's `mb_info`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MicroblazeInfo {
    /// Path of the block RAM controller of the program memory.
    pub ip_name: String,
    /// Path of the slice of the PS GPIO that resets the processor.
    pub rst_name: String,
    /// The interrupt pin of the processor, if it can interrupt.
    pub intr_pin_name: Option<String>,
    /// Path of the slice of the PS GPIO that acknowledges the interrupt.
    pub intr_ack_name: Option<String>,
}

impl MicroblazeInfo {
    /// The names that PYNQ's `MicroblazeHierarchy` uses for the hierarchy at `path`, such as
    /// `iop_pmoda`.
    pub fn hierarchy(path: &str) -> Self {
        let path = path.trim_start_matches('/');
        let (container, name) = path.split_at(path.rfind('/').map_or(0, |i| i + 1));
        Self {
            ip_name: format!("{path}/mb_bram_ctrl"),
            rst_name: format!("{container}mb_{name}_reset"),
            intr_pin_name: Some(format!("{path}/dff_en_reset_vector_0/q")),
            intr_ack_name: Some(format!("{container}mb_{name}_intr_ack")),
        }
    }
}

/// Whether a [`Microblaze`] is running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Not started yet.
    Idle,
    /// Out of reset.
    Running,
    /// Held in reset.
    Stopped,
}

/// A PS GPIO output, or a stand-in for one in a simulated overlay.
#[derive(Debug)]
enum Pin {
    Sysfs(Gpio),
    Simulated(AtomicBool),
}

impl Pin {
    fn new(overlay: &Overlay, index: u32) -> Result<Self> {
        if overlay.is_simulated() {
            return Ok(Pin::Simulated(AtomicBool::new(false)));
        }
        Ok(Pin::Sysfs(Gpio::new(Gpio::pin(index, None)?, Direction::Out)?))
    }

    fn write(&self, high: bool) -> Result<()> {
        match self {
            Pin::Sysfs(gpio) => gpio.write(high),
            Pin::Simulated(level) => {
                level.store(high, Ordering::SeqCst);
                Ok(())
            }
        }
    }
}

/// The index of the PS GPIO pin behind the slice called `name`, as PYNQ's `gpio_dict`.
fn gpio_index(design: &Design, name: &str) -> Result<u32> {
    let not_found = || Error::NotFound { kind: "PS GPIO slice", name: name.to_owned() };
    let module = design.module(name).map_err(|_| not_found())?;
    let ps = design.processor().ok_or_else(not_found)?;
    let from_ps = module.ports.iter().filter(|p| !p.is_output).flat_map(|p| &p.connections).any(|c| {
        c.module.as_deref() == Some(ps.path.as_str()) && matches!(c.port.as_str(), "GPIO_O" | "emio_gpio_o")
    });
    if !from_ps {
        return Err(not_found());
    }
    module.parameters.parse("DIN_FROM")
}

/// A MicroBlaze processor in the programmable logic, running a program: PYNQ's `PynqMicroblaze`.
///
/// Its block RAM is used by one `Microblaze` at a time. Dropping it leaves the processor as it is.
#[derive(Debug)]
pub struct Microblaze {
    mmio: Mmio,
    reset_pin: Pin,
    /// The interrupt and the pin that clears it.
    interrupt: Option<(Interrupt, Pin)>,
    program: PathBuf,
    state: State,
    _ip: Ip,
}

impl Microblaze {
    /// Loads `program`, a raw binary image of the program memory, and starts it.
    pub fn new(overlay: &Overlay, info: &MicroblazeInfo, program: impl AsRef<Path>) -> Result<Self> {
        let program = program.as_ref().to_owned();
        if !program.is_file() {
            return Err(Error::NotFound { kind: "program", name: program.display().to_string() });
        }
        let ip = overlay.raw_ip(&info.ip_name)?;
        let mmio = ip.mmio_at(0)?;
        let reset = gpio_index(overlay.design(), &info.rst_name)?;
        let interrupt = match (&info.intr_pin_name, &info.intr_ack_name) {
            (Some(pin), Some(ack)) => {
                let interrupt = overlay.interrupt(pin)?;
                Some((interrupt, Pin::new(overlay, gpio_index(overlay.design(), ack)?)?))
            }
            _ => None,
        };
        let reset_pin = Pin::new(overlay, reset)?;
        let mut microblaze = Self { mmio, reset_pin, interrupt, program, state: State::Idle, _ip: ip };
        microblaze.program()?;
        Ok(microblaze)
    }

    /// The path of the program.
    pub fn program_path(&self) -> &Path {
        &self.program
    }

    /// Whether the processor is running.
    pub fn state(&self) -> State {
        self.state
    }

    /// Releases the reset, so that the program runs.
    pub fn run(&mut self) -> Result<()> {
        self.reset_pin.write(false)?;
        self.state = State::Running;
        Ok(())
    }

    /// Holds the processor in reset.
    pub fn reset(&mut self) -> Result<()> {
        self.reset_pin.write(true)?;
        self.state = State::Stopped;
        Ok(())
    }

    /// Resets the processor, loads the program again, zeroing the rest of the memory, and starts it.
    pub fn program(&mut self) -> Result<()> {
        let path = &self.program;
        let data = fs::read(path).map_err(|source| Error::File { path: path.clone(), source })?;
        if data.len() > self.mmio.len() {
            return Err(Error::OutOfBounds { offset: 0, len: data.len(), window: self.mmio.len() });
        }
        let mut words: Vec<u32> = data
            .chunks(4)
            .map(|chunk| {
                let mut word = [0; 4];
                word[..chunk.len()].copy_from_slice(chunk);
                u32::from_le_bytes(word)
            })
            .collect();
        words.resize(self.mmio.len() / 4, 0);
        self.reset()?;
        self.mmio.write_words(0, &words)?;
        if self.interrupt.is_some() {
            self.clear_interrupt()?;
        }
        self.run()
    }

    /// The memory of the processor, which it shares with the processing system.
    pub fn mmio(&self) -> &Mmio {
        &self.mmio
    }

    /// Writes a word into the shared memory.
    pub fn write(&self, offset: usize, value: u32) -> Result<()> {
        self.mmio.write(offset, value)
    }

    /// Writes consecutive words into the shared memory.
    pub fn write_words(&self, offset: usize, words: &[u32]) -> Result<()> {
        self.mmio.write_words(offset, words)
    }

    /// Reads a word from the shared memory.
    pub fn read(&self, offset: usize) -> Result<u32> {
        self.mmio.read(offset)
    }

    /// Reads `length` consecutive words from the shared memory.
    pub fn read_words(&self, offset: usize, length: usize) -> Result<Vec<u32>> {
        // Refuse absurd lengths before allocating.
        if length > self.mmio.len() / 4 {
            let len = length.saturating_mul(4);
            return Err(Error::OutOfBounds { offset, len, window: self.mmio.len() });
        }
        let mut words = vec![0; length];
        self.mmio.read_words(offset, &mut words)?;
        Ok(words)
    }

    fn interrupt_parts(&self) -> Result<&(Interrupt, Pin)> {
        self.interrupt.as_ref().ok_or_else(|| Error::Unsupported("a MicroBlaze without interrupt".into()))
    }

    /// Blocks until the processor raises its interrupt.
    ///
    /// To not miss one, call [`Microblaze::clear_interrupt`] before sending the request that it answers.
    pub fn wait_interrupt(&self) -> Result<()> {
        self.interrupt_parts()?.0.wait()
    }

    /// Like [`Microblaze::wait_interrupt`], but gives up after `timeout` and returns whether it came.
    pub fn wait_interrupt_timeout(&self, timeout: Duration) -> Result<bool> {
        self.interrupt_parts()?.0.wait_timeout(timeout)
    }

    /// Acknowledges the interrupt.
    pub fn clear_interrupt(&self) -> Result<()> {
        let pin = &self.interrupt_parts()?.1;
        pin.write(true)?;
        pin.write(false)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A design with one Pmod IOP, without interrupt.
    pub(crate) const DESIGN: &str = r#"<?xml version="1.0"?>
<EDKSYSTEM>
  <SYSTEMINFO NAME="demo" DEVICE="xczu3eg" BOARD="none"/>
  <MODULES>
    <MODULE FULLNAME="/ps" INSTANCE="ps" MODTYPE="zynq_ultra_ps_e" VLNV="xilinx.com:ip:zynq_ultra_ps_e:3.5">
      <MEMORYMAP>
        <MEMRANGE INSTANCE="bram" MEMTYPE="MEMORY" BASEVALUE="0x80000000" HIGHVALUE="0x8000FFFF"
                  MASTERBUSINTERFACE="M_AXI" SLAVEBUSINTERFACE="S_AXI"/>
      </MEMORYMAP>
    </MODULE>
    <MODULE FULLNAME="/iop_pmoda/mb_bram_ctrl" INSTANCE="bram" VLNV="xilinx.com:ip:axi_bram_ctrl:4.1"/>
    <MODULE FULLNAME="/mb_iop_pmoda_reset" INSTANCE="rst" VLNV="xilinx.com:ip:xlslice:1.0">
      <PARAMETERS><PARAMETER NAME="DIN_FROM" VALUE="0"/></PARAMETERS>
      <PORTS><PORT NAME="Din" DIR="I" SIGNAME="gpio">
        <CONNECTIONS><CONNECTION INSTANCE="ps" PORT="emio_gpio_o"/></CONNECTIONS>
      </PORT></PORTS>
    </MODULE>
  </MODULES>
</EDKSYSTEM>"#;

    /// The names of the IOP in [`DESIGN`].
    pub(crate) fn info() -> MicroblazeInfo {
        MicroblazeInfo { intr_pin_name: None, intr_ack_name: None, ..MicroblazeInfo::hierarchy("iop_pmoda") }
    }

    /// Writes a program file of five bytes.
    pub(crate) fn program(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("urynq-{}-{name}.bin", std::process::id()));
        fs::write(&path, [1, 2, 3, 4, 5]).unwrap();
        path
    }

    #[test]
    fn names_of_a_hierarchy() {
        let info = MicroblazeInfo::hierarchy("a/iop");
        assert_eq!(info.ip_name, "a/iop/mb_bram_ctrl");
        assert_eq!(info.rst_name, "a/mb_iop_reset");
        assert_eq!(info.intr_ack_name.as_deref(), Some("a/mb_iop_intr_ack"));
    }

    #[test]
    fn loads_a_program_and_zeroes_the_rest() {
        let overlay = Overlay::simulated(DESIGN.parse().unwrap());
        let path = program("load");
        let mut mb = Microblaze::new(&overlay, &info(), &path).unwrap();
        assert_eq!(mb.state(), State::Running);
        assert_eq!(mb.read_words(0, 3).unwrap(), [0x0403_0201, 5, 0]);
        mb.write(0x100, 7).unwrap();
        mb.program().unwrap();
        assert_eq!(mb.read(0x100).unwrap(), 0);
        assert!(mb.wait_interrupt().is_err());
        assert!(matches!(Microblaze::new(&overlay, &info(), &path), Err(Error::InUse(_))));
        fs::remove_file(path).unwrap();
    }
}
