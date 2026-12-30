//! Driver for the AXI GPIO controller, as in `pynq.lib.axigpio`.
//!
//! The controller has two channels of up to 32 pins each. The pins of a channel are read or written as
//! [`Wires`]: a single pin, or a range of them where bit 0 is the lowest pin.
//!
//! ```no_run
//! use urynq::{drivers::axigpio::Direction, Overlay};
//!
//! // SAFETY: PYNQ has loaded this design, and nothing else is using it.
//! let overlay = unsafe { Overlay::attach("design.hwh")? };
//! let mut gpio: urynq::drivers::axigpio::AxiGpio = overlay.ip("axi_gpio_0")?;
//! gpio.set_direction(Direction::Output, 1)?;
//! gpio.pin(0)?.on()?;
//! # Ok::<(), urynq::Error>(())
//! ```
//!
//! If the interrupt of the controller is connected, [`Wires::wait_for_value`] and
//! [`Channel::wait_for_interrupt`] block until the inputs change, as the coroutines of PYNQ do.

use std::{
    ops::Range,
    sync::{Arc, Mutex, OnceLock, PoisonError},
};

use crate::{Driver, Error, Interrupt, Ip, Mmio, Reg, Result};

/// Interrupt registers. Writing a 1 to a bit of the status register toggles it.
const GIER: usize = 0x11c;
const ISR: usize = 0x120;
const IER: usize = 0x128;

/// The name of the interrupt signal of the IP.
const INTERRUPT_PIN: &str = "ip2intc_irpt";

/// What the channels share to wait for interrupts.
#[derive(Debug)]
struct Interrupts {
    status: Reg,
    enable: Reg,
    /// Guards changes of the enable register, which has a bit for each channel.
    changing: Mutex<()>,
    line: OnceLock<Interrupt>,
    ip: Arc<Ip>,
}

impl Interrupts {
    fn line(&self) -> Result<&Interrupt> {
        if let Some(line) = self.line.get() {
            return Ok(line);
        }
        let line = self.ip.interrupt(INTERRUPT_PIN)?;
        Ok(self.line.get_or_init(|| line))
    }

    fn set_enabled(&self, mask: u32, enabled: bool) {
        let _guard = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        self.enable.modify(|old| if enabled { old | mask } else { old & !mask });
    }
}

/// The way the pins of a channel are used.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    /// The pins are only read.
    Input,
    /// The pins are only written.
    Output,
    /// Each pin is an input after it is read and an output after it is written. This is the default.
    #[default]
    InOut,
}

/// One of the two channels of an [`AxiGpio`].
#[derive(Debug)]
pub struct Channel {
    data: Reg,
    tristate: Reg,
    direction: Direction,
    length: usize,
    /// The value of the output pins: read from the data register when the driver starts, so that a
    /// design that is already running keeps its outputs, and then the last value written.
    value: u32,
    /// The bit of this channel in the interrupt registers.
    interrupt_bit: u32,
    interrupts: Option<Arc<Interrupts>>,
}

/// The number of pins in a channel, until [`Channel::set_length`] changes it.
const DEFAULT_LENGTH: usize = 32;

impl Channel {
    fn new(mmio: &Mmio, index: usize, interrupts: Option<Arc<Interrupts>>) -> Result<Self> {
        let base = index * 8;
        let data = mmio.reg(base)?;
        // For output pins, the data register reads back what was last written to it. PYNQ starts from
        // 0 instead, so its first write after attaching clears every other output.
        let value = data.read();
        Ok(Self {
            data,
            tristate: mmio.reg(base + 4)?,
            direction: Direction::default(),
            length: DEFAULT_LENGTH,
            value,
            interrupt_bit: 1 << index,
            interrupts,
        })
    }

    /// The number of pins in the channel.
    pub fn length(&self) -> usize {
        self.length
    }

    /// Sets the number of pins that are connected. [`Channel::pin`] refuses pins beyond it.
    pub fn set_length(&mut self, length: usize) {
        self.length = length;
    }

    /// The direction of the pins.
    pub fn direction(&self) -> Direction {
        self.direction
    }

    /// Sets the direction of the pins. Pins that were already reached keep their old direction.
    pub fn set_direction(&mut self, direction: Direction) {
        self.direction = direction;
    }

    /// Returns the pin at `index`, counting from 0.
    pub fn pin(&mut self, index: usize) -> Result<Wires<'_>> {
        if index >= self.length {
            return Err(Error::NotFound { kind: "pin", name: index.to_string() });
        }
        self.wires(index..index + 1)
    }

    /// Returns the pins from `pins.start` up to `pins.end`, not including the end. At most 32 pins.
    pub fn wires(&mut self, pins: Range<usize>) -> Result<Wires<'_>> {
        let width = pins.end.saturating_sub(pins.start);
        if width == 0 || pins.end > 32 {
            let offset = u32::try_from(pins.start).unwrap_or(u32::MAX);
            let width = u32::try_from(width).unwrap_or(u32::MAX);
            return Err(Error::BitRange { offset, width });
        }
        // Both fit in 32 bits, as the check above showed.
        Ok(Wires { channel: self, start: pins.start as u32, width: width as u32 })
    }

    /// Reads all the pins. Fails for an output channel.
    pub fn read(&self) -> Result<u32> {
        if self.direction == Direction::Output {
            return Err(unsupported("reading an output channel"));
        }
        Ok(self.data.read())
    }

    /// Sets the pins selected by `mask` to the bits of `value` in `mask`, and keeps the other pins.
    /// Fails for an input channel.
    pub fn write(&mut self, value: u32, mask: u32) -> Result<()> {
        if self.direction == Direction::Input {
            return Err(unsupported("writing to an input channel"));
        }
        self.value = (self.value & !mask) | (value & mask);
        self.data.write(self.value);
        Ok(())
    }

    /// Blocks until the interrupt of this channel is signalled, which happens when an input changes.
    ///
    /// Fails if the interrupt of the controller is not connected.
    pub fn wait_for_interrupt(&mut self) -> Result<()> {
        let Some(interrupts) = &self.interrupts else {
            return Err(unsupported("interrupts are not available for this IP"));
        };
        let line = interrupts.line()?;
        interrupts.set_enabled(self.interrupt_bit, true);
        let outcome = line.wait();
        if outcome.is_ok() && interrupts.status.read() & self.interrupt_bit != 0 {
            interrupts.status.write(self.interrupt_bit);
        }
        interrupts.set_enabled(self.interrupt_bit, false);
        outcome
    }

    /// The tristate mask: a 1 bit makes the pin an input, and a 0 bit makes it an output.
    pub fn trimask(&self) -> u32 {
        self.tristate.read()
    }

    /// Sets the tristate mask. See [`Channel::trimask`].
    pub fn set_trimask(&self, mask: u32) {
        self.tristate.write(mask);
    }
}

/// Some pins of a [`Channel`], returned by [`Channel::pin`] or [`Channel::wires`].
#[derive(Debug)]
pub struct Wires<'a> {
    channel: &'a mut Channel,
    /// The lowest pin.
    start: u32,
    /// The number of pins, from 1 to 32.
    width: u32,
}

impl Wires<'_> {
    /// Reads the pins, with bit 0 being the lowest pin. For pins that are used as inputs, this makes
    /// them inputs: see [`Direction::InOut`].
    pub fn read(&self) -> Result<u32> {
        match self.channel.direction {
            Direction::Output => Ok((self.channel.value >> self.start) & self.mask()),
            Direction::Input => Ok((self.channel.read()? >> self.start) & self.mask()),
            Direction::InOut => {
                self.channel.set_trimask(self.channel.trimask() | self.shifted_mask());
                Ok((self.channel.read()? >> self.start) & self.mask())
            }
        }
    }

    /// Blocks until the pins read `value`, waiting for the interrupt of the channel in between.
    ///
    /// Fails for output pins, and if the pins do not have the value and the interrupt of the controller
    /// is not connected.
    pub fn wait_for_value(&mut self, value: u32) -> Result<()> {
        if self.channel.direction == Direction::Output {
            return Err(unsupported("waiting for an output channel"));
        }
        while self.read()? != value {
            self.channel.wait_for_interrupt()?;
        }
        Ok(())
    }

    /// Sets the pins from the bits of `value`, with bit 0 being the lowest pin. For pins that are
    /// used both ways, this makes them outputs.
    ///
    /// Fails if `value` has bits beyond the pins, or if the pins are inputs.
    pub fn write(&mut self, value: u32) -> Result<()> {
        self.check_writable()?;
        if value > self.mask() {
            return Err(unsupported(format!("{value} does not fit in {} bits", self.width)));
        }
        if self.channel.direction == Direction::InOut {
            self.channel.set_trimask(self.channel.trimask() & !self.shifted_mask());
        }
        self.channel.write(value << self.start, self.shifted_mask())
    }

    /// Sets all the pins to 1.
    pub fn on(&mut self) -> Result<()> {
        self.write(self.mask())
    }

    /// Sets all the pins to 0.
    pub fn off(&mut self) -> Result<()> {
        self.write(0)
    }

    /// Inverts all the pins, from the last value written.
    pub fn toggle(&mut self) -> Result<()> {
        self.check_writable()?;
        let value = !(self.channel.value >> self.start) & self.mask();
        self.write(value)
    }

    fn check_writable(&self) -> Result<()> {
        if self.channel.direction == Direction::Input {
            return Err(unsupported("writing to an input channel"));
        }
        Ok(())
    }

    /// The bits of the pins, counting from bit 0.
    fn mask(&self) -> u32 {
        u32::MAX >> (32 - self.width)
    }

    /// The bits of the pins, at their place in the register.
    fn shifted_mask(&self) -> u32 {
        self.mask() << self.start
    }
}

/// Driver for an AXI GPIO controller, with two channels.
#[derive(Debug)]
pub struct AxiGpio {
    /// The first channel. [`AxiGpio::pin`] and [`AxiGpio::wires`] use it.
    pub channel1: Channel,
    /// The second channel.
    pub channel2: Channel,
    has_interrupts: bool,
    _ip: Arc<Ip>,
}

impl Driver for AxiGpio {
    const BINDS: &'static [&'static str] = &["xilinx.com:ip:axi_gpio:2.0"];

    fn new(ip: Ip) -> Result<Self> {
        let mmio = ip.mmio("S_AXI")?;
        let pin = format!("{}/{INTERRUPT_PIN}", ip.module().path);
        let has_interrupts = ip.design().interrupts()?.pins.contains_key(&pin);
        let ip = Arc::new(ip);
        let interrupts = if has_interrupts {
            mmio.write(GIER, 0x8000_0000)?;
            Some(Arc::new(Interrupts {
                status: mmio.reg(ISR)?,
                enable: mmio.reg(IER)?,
                changing: Mutex::new(()),
                line: OnceLock::new(),
                ip: ip.clone(),
            }))
        } else {
            None
        };
        Ok(Self {
            channel1: Channel::new(&mmio, 0, interrupts.clone())?,
            channel2: Channel::new(&mmio, 1, interrupts)?,
            has_interrupts,
            _ip: ip,
        })
    }
}

impl AxiGpio {
    /// Returns a channel by its number, 1 or 2 as in PYNQ.
    pub fn channel(&mut self, number: usize) -> Result<&mut Channel> {
        match number {
            1 => Ok(&mut self.channel1),
            2 => Ok(&mut self.channel2),
            _ => Err(Error::NotFound { kind: "channel", name: number.to_string() }),
        }
    }

    /// Whether the interrupt of the controller is connected, so that its inputs can be waited for.
    pub fn has_interrupts(&self) -> bool {
        self.has_interrupts
    }

    /// Sets the number of pins in a channel, 1 or 2.
    pub fn set_length(&mut self, length: usize, channel: usize) -> Result<()> {
        self.channel(channel)?.set_length(length);
        Ok(())
    }

    /// Sets the direction of the pins of a channel, 1 or 2.
    pub fn set_direction(&mut self, direction: Direction, channel: usize) -> Result<()> {
        self.channel(channel)?.set_direction(direction);
        Ok(())
    }

    /// Returns a pin of the first channel. See [`Channel::pin`].
    pub fn pin(&mut self, index: usize) -> Result<Wires<'_>> {
        self.channel1.pin(index)
    }

    /// Returns pins of the first channel. See [`Channel::wires`].
    pub fn wires(&mut self, pins: Range<usize>) -> Result<Wires<'_>> {
        self.channel1.wires(pins)
    }
}

fn unsupported(reason: impl Into<String>) -> Error {
    Error::Unsupported(reason.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Design, Overlay};

    const DESIGN: &str = r#"<?xml version="1.0"?>
<EDKSYSTEM>
  <SYSTEMINFO NAME="demo" DEVICE="xc7z020" BOARD="none"/>
  <MODULES>
    <MODULE FULLNAME="/ps" INSTANCE="ps" MODTYPE="processing_system7" VLNV="xilinx.com:ip:processing_system7:5.5">
      <MEMORYMAP>
        <MEMRANGE INSTANCE="gpio" MEMTYPE="REGISTER" BASEVALUE="0x41200000" HIGHVALUE="0x4120FFFF"
                  MASTERBUSINTERFACE="M_AXI_GP0" SLAVEBUSINTERFACE="S_AXI"/>
      </MEMORYMAP>
    </MODULE>
    <MODULE FULLNAME="/gpio" INSTANCE="gpio" VLNV="xilinx.com:ip:axi_gpio:2.0"/>
  </MODULES>
</EDKSYSTEM>"#;

    #[test]
    fn pins_read_and_write_their_bits() {
        let overlay = Overlay::simulated(DESIGN.parse::<Design>().unwrap());
        let mut gpio: AxiGpio = overlay.ip("gpio").unwrap();
        gpio.wires(4..8).unwrap().write(0b1010).unwrap();
        assert_eq!(gpio.channel1.read().unwrap(), 0b1010 << 4);
        gpio.pin(4).unwrap().toggle().unwrap();
        assert_eq!(gpio.channel1.read().unwrap(), 0b1011 << 4);

        gpio.set_direction(Direction::Output, 1).unwrap();
        gpio.pin(0).unwrap().on().unwrap();
        assert!(gpio.channel1.read().is_err());
        assert!(gpio.pin(0).unwrap().write(2).is_err());
        assert!(gpio.set_length(8, 3).is_err());
        gpio.set_length(4, 1).unwrap();
        assert!(matches!(gpio.pin(4), Err(Error::NotFound { .. })));
        assert!(matches!(gpio.wires(30..33), Err(Error::BitRange { .. })));
    }

    #[test]
    fn a_running_design_keeps_its_outputs() {
        let overlay = Overlay::simulated(DESIGN.parse::<Design>().unwrap());
        // Pins 0 and 7 are already on, as a design that ran before this program left them.
        overlay.raw_ip("gpio").unwrap().mmio("S_AXI").unwrap().write(0, 0b1000_0001).unwrap();
        let mut gpio: AxiGpio = overlay.ip("gpio").unwrap();
        gpio.set_direction(Direction::Output, 1).unwrap();
        gpio.pin(3).unwrap().on().unwrap();
        drop(gpio);
        let data = overlay.raw_ip("gpio").unwrap().mmio("S_AXI").unwrap().read(0).unwrap();
        assert_eq!(data, 0b1000_1001);
    }

    #[test]
    fn connected_interrupts_are_enabled_at_the_start() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/wiring.hwh");
        let overlay = Overlay::simulated(Design::from_file(path).unwrap());
        let mut gpio: AxiGpio = overlay.ip("gpio").unwrap();
        assert!(gpio.has_interrupts());
        let segment = &overlay.design().module("gpio").unwrap().segments[0];
        assert_eq!(overlay.map(segment).unwrap().read(GIER).unwrap(), 0x8000_0000);
        // The inputs already have the value, so this does not block.
        gpio.pin(0).unwrap().wait_for_value(0).unwrap();

        let other = Overlay::simulated(DESIGN.parse::<Design>().unwrap());
        let mut gpio: AxiGpio = other.ip("gpio").unwrap();
        assert!(!gpio.has_interrupts());
        assert!(gpio.channel2.wait_for_interrupt().is_err());
        assert!(gpio.pin(0).unwrap().wait_for_value(1).is_err());
    }
}
