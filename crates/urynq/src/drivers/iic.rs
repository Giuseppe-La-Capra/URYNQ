//! Driver for the AXI IIC controller, as in `pynq.lib.iic`.
//!
//! PYNQ does the transfers in a C library. This driver follows the same register sequence and polls the
//! controller, as PYNQ does: the interrupts of the controller are not used. A transfer that takes longer
//! than five seconds fails.
//!
//! ```no_run
//! use urynq::{drivers::iic::AxiIic, Overlay};
//!
//! // SAFETY: PYNQ has loaded this design, and nothing else is using it.
//! let overlay = unsafe { Overlay::attach("design.hwh")? };
//! let mut iic: AxiIic = overlay.ip("axi_iic_0")?;
//! iic.send(0x50, &[0x00, 0x10], false)?;
//! let mut data = [0; 4];
//! iic.receive(0x50, &mut data, false)?;
//! # Ok::<(), urynq::Error>(())
//! ```

use std::time::{Duration, Instant};

use crate::{Driver, Error, Ip, Reg, Result};

/// Register offsets, as in the Xilinx IIC driver.
const INTERRUPT: usize = 0x20;
const RESET: usize = 0x40;
const CONTROL: usize = 0x100;
const STATUS: usize = 0x104;
const TX_FIFO: usize = 0x108;
const RX_FIFO: usize = 0x10c;
const RX_FIFO_DEPTH: usize = 0x120;

/// Written to the reset register to reset the controller.
const RESET_KEY: u32 = 0x0a;

/// Interrupt flags. Writing a 1 clears a flag.
const ARBITRATION_LOST: u32 = 1 << 0;
const TX_ERROR: u32 = 1 << 1;
const TX_EMPTY: u32 = 1 << 2;
const RX_FULL: u32 = 1 << 3;
const BUS_NOT_BUSY: u32 = 1 << 4;

/// Control bits.
const ENABLE: u32 = 1 << 0;
const MASTER: u32 = 1 << 2;
const TRANSMIT: u32 = 1 << 3;
const NO_ACK: u32 = 1 << 4;
const REPEATED_START: u32 = 1 << 5;

/// Status bits.
const BUS_BUSY: u32 = 1 << 2;

/// How long a transfer may take. This is the limit that the PYNQ service of AXI IIC uses.
const TIMEOUT: Duration = Duration::from_secs(5);

const NO_ACK_OR_LOST: &str = "I2C device did not acknowledge or arbitration was lost";
const NO_ACK_LOST_OR_STOPPED: &str =
    "I2C device did not acknowledge, arbitration was lost or the bus stopped";
const CONTROLLER_TIMEOUT: &str = "timed out waiting for the AXI IIC controller";

/// Why a step of a transfer stopped.
enum Stop {
    /// The device or the bus failed. Bytes may already have been moved.
    Bus(&'static str),
    /// The controller did not respond in time.
    Timeout(&'static str),
}

type Step<T = ()> = std::result::Result<T, Stop>;

/// Driver for an AXI IIC controller, as the master of an I2C bus.
#[derive(Debug)]
pub struct AxiIic {
    interrupt: Reg,
    reset: Reg,
    control: Reg,
    status: Reg,
    tx: Reg,
    rx: Reg,
    rx_depth: Reg,
    /// Whether the last transfer kept the bus, so that the next one continues it.
    repeated: bool,
    /// Whether the controller has been reset by this driver.
    initialized: bool,
    path: String,
    _ip: Ip,
}

impl Driver for AxiIic {
    const BINDS: &'static [&'static str] = &["xilinx.com:ip:axi_iic:2.1"];

    fn new(ip: Ip) -> Result<Self> {
        let mmio = ip.mmio("S_AXI")?;
        Ok(Self {
            interrupt: mmio.reg(INTERRUPT)?,
            reset: mmio.reg(RESET)?,
            control: mmio.reg(CONTROL)?,
            status: mmio.reg(STATUS)?,
            tx: mmio.reg(TX_FIFO)?,
            rx: mmio.reg(RX_FIFO)?,
            rx_depth: mmio.reg(RX_FIFO_DEPTH)?,
            repeated: false,
            initialized: false,
            path: ip.module().path.clone(),
            _ip: ip,
        })
    }
}

impl AxiIic {
    /// Sends `data` to the device at `address`, a 7-bit address.
    ///
    /// Set `repeated_start` to keep the bus for the next transfer, as PYNQ's `REPEAT_START` option does.
    /// Returns the number of bytes sent. If the device stops responding after some of them, that
    /// smaller number is returned. Fails if no byte is sent.
    pub fn send(&mut self, address: u8, data: &[u8], repeated_start: bool) -> Result<usize> {
        self.check_transfer(address, data.len())?;
        let deadline = Instant::now() + TIMEOUT;
        let mut sent = 0;
        let outcome = self.send_all(deadline, address, data, repeated_start, &mut sent);
        self.conclude(outcome, sent)
    }

    /// Receives `data.len()` bytes from the device at `address`, a 7-bit address, into `data`.
    ///
    /// Set `repeated_start` to keep the bus for the next transfer, as PYNQ's `REPEAT_START` option does.
    /// Returns the number of bytes received. If the device stops responding after some of them, that
    /// smaller number is returned. Fails if no byte is received.
    pub fn receive(&mut self, address: u8, data: &mut [u8], repeated_start: bool) -> Result<usize> {
        self.check_transfer(address, data.len())?;
        let deadline = Instant::now() + TIMEOUT;
        let mut received = 0;
        let outcome = self.receive_all(deadline, address, data, repeated_start, &mut received);
        self.conclude(outcome, received)
    }

    /// Waits until the bus is free, which is when the last transfer is over. Fails after five seconds.
    ///
    /// This is not allowed while a transfer keeps the bus with `repeated_start`.
    pub fn wait(&mut self) -> Result<()> {
        if self.repeated {
            return Err(self.error("finish the repeated-start transfer before waiting for a free bus"));
        }
        let deadline = Instant::now() + TIMEOUT;
        let outcome = self.wait_free_bus(deadline);
        self.conclude(outcome, 0).map(drop)
    }

    fn check_transfer(&self, address: u8, len: usize) -> Result<()> {
        if address > 0x7f {
            return Err(self.error("the address must be 7 bits"));
        }
        if len == 0 {
            return Err(self.error("there is no data to transfer"));
        }
        Ok(())
    }

    /// Turns the outcome of a transfer into a result. Any failure resets the controller.
    fn conclude(&mut self, outcome: Step, count: usize) -> Result<usize> {
        match outcome {
            Ok(()) => Ok(count),
            Err(stop) => {
                self.reset();
                match stop {
                    Stop::Bus(_) if count > 0 => Ok(count),
                    Stop::Bus(reason) | Stop::Timeout(reason) => Err(self.error(reason)),
                }
            }
        }
    }

    fn send_all(
        &mut self,
        deadline: Instant,
        address: u8,
        data: &[u8],
        repeated_start: bool,
        sent: &mut usize,
    ) -> Step {
        self.start(deadline, address, false, data.len())?;
        for (i, &byte) in data.iter().enumerate() {
            self.ready(deadline, TX_EMPTY, ARBITRATION_LOST | TX_ERROR | BUS_NOT_BUSY)?;
            if i + 1 == data.len() && !repeated_start {
                self.control.write(ENABLE | TRANSMIT);
            }
            self.tx.write(u32::from(byte));
            self.clear(TX_EMPTY);
            // The controller queues each byte, so a byte counts as sent once it is queued.
            *sent += 1;
        }
        if repeated_start {
            self.ready(deadline, TX_EMPTY, ARBITRATION_LOST | TX_ERROR | BUS_NOT_BUSY)?;
            self.control.write(ENABLE | MASTER | TRANSMIT | REPEATED_START);
        } else {
            self.finish(deadline, false)?;
        }
        self.repeated = repeated_start;
        Ok(())
    }

    fn receive_all(
        &mut self,
        deadline: Instant,
        address: u8,
        data: &mut [u8],
        repeated_start: bool,
        received: &mut usize,
    ) -> Step {
        let length = data.len();
        self.start(deadline, address, true, length)?;
        for (i, byte) in data.iter_mut().enumerate() {
            let remaining = length - i;
            // The last byte is received with a NACK, which tells the device to stop.
            let errors = ARBITRATION_LOST | BUS_NOT_BUSY | if remaining == 1 { 0 } else { TX_ERROR };
            self.ready(deadline, RX_FULL, errors)?;
            if remaining == 2 {
                self.control.write(self.control.read() | NO_ACK);
            }
            if remaining == 1 && !repeated_start {
                self.control.write(ENABLE);
            }
            *byte = self.rx.read() as u8;
            *received += 1;
            if remaining == 1 && repeated_start {
                self.control.write(ENABLE | MASTER | REPEATED_START);
            }
            self.clear(RX_FULL | TX_ERROR | ARBITRATION_LOST);
        }
        if !repeated_start {
            self.finish(deadline, true)?;
        }
        self.repeated = repeated_start;
        Ok(())
    }

    /// Addresses the device, and waits until the controller has taken the bus.
    fn start(&mut self, deadline: Instant, address: u8, receive: bool, length: usize) -> Step {
        if !self.repeated {
            self.wait_free_bus(deadline)?;
        }
        if !self.initialized {
            self.reset();
        }
        self.clear(TX_EMPTY | TX_ERROR | ARBITRATION_LOST | RX_FULL);
        if receive {
            self.rx_depth.write(0);
        }
        let mut control = ENABLE | MASTER | if receive { 0 } else { TRANSMIT };
        if receive && length == 1 {
            control |= NO_ACK;
        }
        if self.repeated {
            self.control.write(control | REPEATED_START);
        }
        self.tx.write((u32::from(address) << 1) | u32::from(receive));
        if !self.repeated {
            self.control.write(control);
            poll(deadline, CONTROLLER_TIMEOUT, || {
                if self.status.read() & BUS_BUSY != 0 {
                    return Ok(true);
                }
                if self.interrupt.read() & (ARBITRATION_LOST | TX_ERROR) != 0 {
                    return Err(Stop::Bus(NO_ACK_OR_LOST));
                }
                Ok(false)
            })?;
            self.clear(BUS_NOT_BUSY);
        }
        Ok(())
    }

    /// Ends a transfer and releases the bus.
    fn finish(&self, deadline: Instant, receive: bool) -> Step {
        let errors = ARBITRATION_LOST | if receive { 0 } else { TX_ERROR };
        poll(deadline, CONTROLLER_TIMEOUT, || {
            let status = self.interrupt.read();
            if status & errors != 0 {
                return Err(Stop::Bus(NO_ACK_OR_LOST));
            }
            Ok(status & BUS_NOT_BUSY != 0)
        })?;
        self.wait_free_bus(deadline)?;
        self.control.write(0);
        Ok(())
    }

    fn wait_free_bus(&self, deadline: Instant) -> Step {
        poll(deadline, "timed out waiting for a free bus", || Ok(self.status.read() & BUS_BUSY == 0))
    }

    /// Waits until the controller has a byte to send or receive, or until the bus fails.
    fn ready(&self, deadline: Instant, flag: u32, errors: u32) -> Step {
        poll(deadline, CONTROLLER_TIMEOUT, || {
            let status = self.interrupt.read();
            // A received byte counts even if an error came with it.
            if flag == RX_FULL && status & RX_FULL != 0 {
                return Ok(true);
            }
            if status & errors != 0 {
                return Err(Stop::Bus(NO_ACK_LOST_OR_STOPPED));
            }
            Ok(status & flag != 0)
        })
    }

    /// Clears the interrupt flags that are set in `mask`.
    fn clear(&self, mask: u32) {
        self.interrupt.write(self.interrupt.read() & mask);
    }

    fn reset(&mut self) {
        self.reset.write(RESET_KEY);
        self.repeated = false;
        self.initialized = true;
    }

    fn error(&self, reason: &str) -> Error {
        Error::Unsupported(format!("{}: {reason}", self.path))
    }
}

/// Runs `done` until it returns true. Fails if that takes longer than `deadline`.
fn poll(deadline: Instant, timeout: &'static str, mut done: impl FnMut() -> Step<bool>) -> Step {
    loop {
        if done()? {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(Stop::Timeout(timeout));
        }
        std::hint::spin_loop();
    }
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
        <MEMRANGE INSTANCE="iic" MEMTYPE="REGISTER" BASEVALUE="0x41600000" HIGHVALUE="0x4160FFFF"
                  MASTERBUSINTERFACE="M_AXI_GP0" SLAVEBUSINTERFACE="S_AXI"/>
      </MEMORYMAP>
    </MODULE>
    <MODULE FULLNAME="/iic" INSTANCE="iic" VLNV="xilinx.com:ip:axi_iic:2.1"/>
  </MODULES>
</EDKSYSTEM>"#;

    #[test]
    fn idle_bus_and_rejected_transfers() {
        let overlay = Overlay::simulated(DESIGN.parse::<Design>().unwrap());
        let mut iic: AxiIic = overlay.ip("iic").unwrap();
        iic.wait().unwrap();
        assert!(iic.send(0x80, &[1], false).is_err());
        assert!(iic.send(0x50, &[], false).is_err());
        assert!(iic.receive(0x50, &mut [], false).is_err());
    }
}
