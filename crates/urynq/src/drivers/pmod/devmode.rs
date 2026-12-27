//! Developer mode, where the processing system reaches the IP of the IO processor through the mailbox,
//! and the drivers built on it.

use std::{path::Path, thread::sleep, time::Duration};

use super::{
    invalid, Pmod, DIGITAL_PINS, MAILBOX_OFFSET, MAILBOX_PY2IOP_ADDR_OFFSET, MAILBOX_PY2IOP_CMD_OFFSET,
    MAILBOX_PY2IOP_DATA_OFFSET,
};
use crate::{
    drivers::microblaze::{MicroblazeInfo, State},
    gpio::Direction,
    Error, Overlay, Result,
};

const WRITE_CMD: u32 = 0;
const READ_CMD: u32 = 1;

// The IP as the MicroBlaze sees it.
const SWITCHCONFIG: u32 = 0x44A2_0000;
const DIO_DATA: u32 = 0x4000_0000;
const DIO_TRI: u32 = 0x4000_0004;
const XIIC: u32 = 0x4080_0000;
const XIIC_CR: u32 = XIIC + 0x100;
const XIIC_SR: u32 = XIIC + 0x104;
const XIIC_DTR: u32 = XIIC + 0x108;
const XIIC_DRR: u32 = XIIC + 0x10C;
const XIIC_RFD: u32 = XIIC + 0x120;

// What a pin can be switched to.
const SWCFG_GPIO: u8 = 0x0;
const SWCFG_SDA0: u8 = 0xC;
const SWCFG_SCL0: u8 = 0xD;
const SWCFG_DIOALL: [u8; 8] = [SWCFG_GPIO; 8];

const DIO_ALLOUTPUT: u32 = 0x0;
const DIO_ALLINPUT: u32 = 0xFF;

const I2C_DELAY: Duration = Duration::from_millis(1);
/// PYNQ's default `timeout`, in its unit of milliseconds.
const TIMEOUT: Duration = Duration::from_millis(10);

/// The command word of a developer mode command: bit 0 marks it valid, bits 2:1 are the data width
/// minus one, bit 3 is set for reads, and bits 15:8 are the burst length.
pub fn command_word(read: bool, width: u32, length: u32) -> u32 {
    let command = if read { READ_CMD } else { WRITE_CMD };
    1 | (width - 1) << 1 | command << 3 | length << 8
}

fn pin_index(index: u8) -> Result<u8> {
    if index >= DIGITAL_PINS {
        return Err(invalid("Valid pin indexes are 0 - 7."));
    }
    Ok(index)
}

/// An IO processor running the program that reads and writes on request: PYNQ's `Pmod_DevMode`.
#[derive(Debug)]
pub struct DevMode {
    /// The IO processor.
    pub microblaze: Pmod,
    switch_config: [u8; 8],
}

impl DevMode {
    /// The program this driver needs.
    pub const PROGRAM: &'static str = "pmod_mailbox.bin";

    /// Loads the program at `program`. [`DevMode::start`] applies `switch_config`, which says for
    /// each pin what it is connected to.
    pub fn new(
        overlay: &Overlay,
        info: &MicroblazeInfo,
        program: impl AsRef<Path>,
        switch_config: [u8; 8],
    ) -> Result<Self> {
        Ok(Self { microblaze: Pmod::new(overlay, info, program)?, switch_config })
    }

    /// Runs the processor, clears the command and configures the switch.
    pub fn start(&mut self) -> Result<()> {
        self.microblaze.run()?;
        self.microblaze.write_non_blocking_command(0)?;
        self.load_switch_config(self.switch_config)
    }

    /// Puts the processor into reset.
    pub fn stop(&mut self) -> Result<()> {
        self.microblaze.reset()
    }

    /// Whether the processor is running.
    pub fn status(&self) -> State {
        self.microblaze.state()
    }

    /// The configuration of the switch.
    pub fn switch_config(&self) -> [u8; 8] {
        self.switch_config
    }

    /// Changes the configuration of the switch.
    pub fn load_switch_config(&mut self, config: [u8; 8]) -> Result<()> {
        self.switch_config = config;
        let [a, b, c, d, e, f, g, h] = config;
        self.write_cmd(SWITCHCONFIG, u32::from_le_bytes([a, b, c, d]))?;
        self.write_cmd(SWITCHCONFIG + 4, u32::from_le_bytes([e, f, g, h]))
    }

    /// Writes `data` to `address` in the memory map of the MicroBlaze.
    pub fn write_cmd(&self, address: u32, data: u32) -> Result<()> {
        self.write_cmd_with(address, data, 4, 1, TIMEOUT)
    }

    /// Like [`DevMode::write_cmd`], with the data width in bytes, the burst length, and how long to
    /// wait for the answer.
    pub fn write_cmd_with(
        &self,
        address: u32,
        data: u32,
        width: u32,
        length: u32,
        timeout: Duration,
    ) -> Result<()> {
        self.microblaze.write(MAILBOX_OFFSET + MAILBOX_PY2IOP_ADDR_OFFSET, address)?;
        self.microblaze.write(MAILBOX_OFFSET + MAILBOX_PY2IOP_DATA_OFFSET, data)?;
        self.send_command(command_word(false, width, length), timeout)
    }

    /// Reads from `address` in the memory map of the MicroBlaze.
    pub fn read_cmd(&self, address: u32) -> Result<u32> {
        self.read_cmd_with(address, 4, 1, TIMEOUT)
    }

    /// Like [`DevMode::read_cmd`], with the data width in bytes, the burst length, and how long to
    /// wait for the answer.
    pub fn read_cmd_with(&self, address: u32, width: u32, length: u32, timeout: Duration) -> Result<u32> {
        self.microblaze.write(MAILBOX_OFFSET + MAILBOX_PY2IOP_ADDR_OFFSET, address)?;
        self.send_command(command_word(true, width, length), timeout)?;
        self.microblaze.read_mailbox(MAILBOX_PY2IOP_DATA_OFFSET)
    }

    /// Sends a command and waits for the answer, in steps of a millisecond.
    fn send_command(&self, word: u32, timeout: Duration) -> Result<()> {
        self.microblaze.write_non_blocking_command(word)?;
        let mut left = timeout.as_millis();
        while !self.is_cmd_mailbox_idle()? {
            if left == 0 {
                return Err(Error::Peripheral("developer mode command not acknowledged".into()));
            }
            sleep(Duration::from_millis(1));
            left -= 1;
        }
        Ok(())
    }

    /// Whether the last command has been handled.
    pub fn is_cmd_mailbox_idle(&self) -> Result<bool> {
        Ok(self.microblaze.read_mailbox(MAILBOX_PY2IOP_CMD_OFFSET)? & 1 == 0)
    }
}

/// One pin as a digital input or output: PYNQ's `Pmod_IO`.
#[derive(Debug)]
pub struct Io {
    /// The developer mode processor.
    pub devmode: DevMode,
    index: u8,
    direction: Direction,
}

impl Io {
    /// Starts the program at `program` (see [`DevMode::PROGRAM`]) and sets the direction of the pins.
    pub fn new(
        overlay: &Overlay,
        info: &MicroblazeInfo,
        program: impl AsRef<Path>,
        index: u8,
        direction: Direction,
    ) -> Result<Self> {
        let index = pin_index(index)?;
        let mut devmode = DevMode::new(overlay, info, program, SWCFG_DIOALL)?;
        devmode.start()?;
        let tristate = match direction {
            Direction::In => DIO_ALLINPUT,
            Direction::Out => DIO_ALLOUTPUT,
        };
        devmode.write_cmd(DIO_TRI, tristate)?;
        Ok(Self { devmode, index, direction })
    }

    /// The pin.
    pub fn index(&self) -> u8 {
        self.index
    }

    /// The direction of the pin.
    pub fn direction(&self) -> Direction {
        self.direction
    }

    /// Drives an output pin.
    pub fn write(&self, high: bool) -> Result<()> {
        if self.direction != Direction::Out {
            return Err(invalid("Pmod IO used as output, declared as input."));
        }
        set_bit(&self.devmode, self.index, high)
    }

    /// Reads an input pin.
    pub fn read(&self) -> Result<bool> {
        if self.direction != Direction::In {
            return Err(invalid("Pmod IO used as input, but declared as output."));
        }
        bit(&self.devmode, self.index)
    }
}

fn bit(devmode: &DevMode, index: u8) -> Result<bool> {
    Ok(devmode.read_cmd(DIO_DATA)? >> index & 1 != 0)
}

fn set_bit(devmode: &DevMode, index: u8, high: bool) -> Result<()> {
    let current = devmode.read_cmd(DIO_DATA)?;
    let new = if high { current | 1 << index } else { current & (0xFF ^ 1 << index) };
    devmode.write_cmd(DIO_DATA, new)
}

/// How two Pmod connectors are wired to each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CableType {
    /// The wires are not twisted, so the upper row arrives at the lower row and the other way round.
    Straight,
    /// Each pin arrives at the same pin.
    Loopback,
}

/// One pin of a cable between two Pmod connectors: PYNQ's `Pmod_Cable`.
#[derive(Debug)]
pub struct Cable {
    /// The pin itself.
    pub io: Io,
    /// The kind of cable.
    pub cable: CableType,
}

impl Cable {
    /// Like [`Io::new`], for a pin of a cable.
    pub fn new(
        overlay: &Overlay,
        info: &MicroblazeInfo,
        program: impl AsRef<Path>,
        index: u8,
        direction: Direction,
        cable: CableType,
    ) -> Result<Self> {
        Ok(Self { io: Io::new(overlay, info, program, index, direction)?, cable })
    }

    /// Drives the pin of an output.
    pub fn write(&self, high: bool) -> Result<()> {
        self.io.write(high)
    }

    /// Reads what arrives from pin `index` of the other end.
    pub fn read(&self) -> Result<bool> {
        let index = match self.cable {
            CableType::Straight => (self.io.index + 4) % DIGITAL_PINS,
            CableType::Loopback => self.io.index,
        };
        bit(&self.io.devmode, index)
    }
}

/// One LED of the Pmod LED8: PYNQ's `Pmod_LED8`.
#[derive(Debug)]
pub struct Led8 {
    /// The developer mode processor.
    pub devmode: DevMode,
    index: u8,
}

impl Led8 {
    /// Starts the program at `program` (see [`DevMode::PROGRAM`]) for the LED at `index`.
    pub fn new(
        overlay: &Overlay,
        info: &MicroblazeInfo,
        program: impl AsRef<Path>,
        index: u8,
    ) -> Result<Self> {
        let index = pin_index(index)?;
        let mut devmode = DevMode::new(overlay, info, program, SWCFG_DIOALL)?;
        devmode.start()?;
        devmode.write_cmd(DIO_TRI, DIO_ALLOUTPUT)?;
        Ok(Self { devmode, index })
    }

    /// Turns the LED over.
    pub fn toggle(&self) -> Result<()> {
        let current = self.devmode.read_cmd(DIO_DATA)?;
        self.devmode.write_cmd(DIO_DATA, current ^ 1 << self.index)
    }

    /// Turns the LED on.
    pub fn on(&self) -> Result<()> {
        self.write(true)
    }

    /// Turns the LED off.
    pub fn off(&self) -> Result<()> {
        self.write(false)
    }

    /// Turns the LED on or off.
    pub fn write(&self, on: bool) -> Result<()> {
        set_bit(&self.devmode, self.index, on)
    }

    /// Whether the LED is on.
    pub fn read(&self) -> Result<bool> {
        bit(&self.devmode, self.index)
    }
}

/// An I2C bus on two pins, with the controller driven from the processing system: PYNQ's `Pmod_IIC`.
#[derive(Debug)]
pub struct Iic {
    /// The developer mode processor.
    pub devmode: DevMode,
    address: u8,
}

impl Iic {
    /// Starts the program at `program` (see [`DevMode::PROGRAM`]) with the bus on these pins, to talk
    /// to the device at the 7-bit `address`.
    pub fn new(
        overlay: &Overlay,
        info: &MicroblazeInfo,
        program: impl AsRef<Path>,
        scl_pin: u8,
        sda_pin: u8,
        address: u8,
    ) -> Result<Self> {
        let (scl, sda) = (pin_index(scl_pin)?, pin_index(sda_pin)?);
        let mut config = SWCFG_DIOALL;
        config[usize::from(scl)] = SWCFG_SCL0;
        config[usize::from(sda)] = SWCFG_SDA0;
        let mut devmode = DevMode::new(overlay, info, program, config)?;
        devmode.start()?;
        Ok(Self { devmode, address })
    }

    fn enable(&self) -> Result<()> {
        // Disable the core, set the receive FIFO depth to the maximum, reset the core and flush the
        // transmit FIFO, and enable it.
        self.devmode.write_cmd(XIIC_CR, 0x00)?;
        self.devmode.write_cmd(XIIC_RFD, 0x0F)?;
        self.devmode.write_cmd(XIIC_CR, 0x02)?;
        self.devmode.write_cmd(XIIC_CR, 0x01)?;
        sleep(I2C_DELAY);
        Ok(())
    }

    /// Reads the status register until `done`, at most 100 times.
    fn poll(&self, done: impl Fn(u32) -> bool, what: &str) -> Result<()> {
        let mut timeout = 100;
        while timeout > 0 && !done(self.devmode.read_cmd(XIIC_SR)?) {
            timeout -= 1;
        }
        if timeout == 0 {
            return Err(Error::Peripheral(format!("timeout when {what} IIC")));
        }
        Ok(())
    }

    /// Sends bytes to the device.
    pub fn send(&self, bytes: &[u8]) -> Result<()> {
        self.enable()?;
        // Start, address and write bit.
        self.devmode.write_cmd(XIIC_DTR, 0x100 | u32::from(self.address) << 1)?;
        for (i, &byte) in bytes.iter().enumerate() {
            let stop = if i == bytes.len() - 1 { 0x200 } else { 0 };
            self.devmode.write_cmd(XIIC_DTR, stop | u32::from(byte))?;
            // Wait for the transmit FIFO to be empty.
            self.poll(|status| status & 0x80 != 0, "writing")?;
        }
        sleep(I2C_DELAY);
        Ok(())
    }

    /// Receives `count` bytes from the device.
    pub fn receive(&self, count: u8) -> Result<Vec<u8>> {
        // Reset the core, set the receive FIFO depth to one byte, and send address and read bit.
        self.devmode.write_cmd(XIIC_CR, 0x02)?;
        self.devmode.write_cmd(XIIC_RFD, 0x0)?;
        self.devmode.write_cmd(XIIC_DTR, 0x101 | u32::from(self.address) << 1)?;
        let control = if count == 1 { 0x15 } else { 0x05 };
        self.devmode.write_cmd(XIIC_CR, control)?;
        sleep(I2C_DELAY);
        // Read `count` bytes and stop.
        self.devmode.write_cmd(XIIC_DTR, 0x200 + u32::from(count))?;
        let mut bytes = Vec::with_capacity(count.into());
        for left in (1..=count).rev() {
            if left == 1 {
                self.devmode.write_cmd(XIIC_CR, 0x1)?;
            } else if left == 2 {
                let control = self.devmode.read_cmd(XIIC_CR)?;
                self.devmode.write_cmd(XIIC_CR, control | 0x10)?;
            }
            // Wait for the receive FIFO to have data.
            self.poll(|status| status & 0x40 == 0, "reading")?;
            bytes.push(self.devmode.read_cmd(XIIC_DRR)? as u8);
        }
        sleep(I2C_DELAY);
        Ok(bytes)
    }
}
