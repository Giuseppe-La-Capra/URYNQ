//! Driver for the AXI DMA engine.
//!
//! ```no_run
//! use urynq::{dma::AxiDma, Memory, Overlay};
//!
//! // SAFETY: PYNQ has loaded this design, and nothing else is using it.
//! let overlay = unsafe { Overlay::attach("design.hwh")? };
//! let mut dma: AxiDma = overlay.ip("axi_dma_0")?;
//! let rx = dma.receive.as_mut().expect("the engine can receive");
//! let mut buffer = Memory::open()?.alloc::<i16>(4096)?;
//!
//! for _ in 0..1000 {
//!     let transfer = rx.start(buffer)?;
//!     // Trigger the hardware that produces the data here.
//!     let bytes;
//!     (buffer, bytes) = transfer.wait()?;
//!     let samples = &buffer[..bytes / 2];
//! }
//! # Ok::<(), urynq::Error>(())
//! ```

use std::{
    fmt,
    mem::ManuallyDrop,
    ops::Range,
    ptr,
    sync::Arc,
    time::{Duration, Instant},
};

use crate::{
    hwh::Parameters,
    memory::{barrier, Element},
    Buffer, Driver, Error, Ip, Mmio, Reg, Result,
};

/// An AXI DMA engine in direct register mode, also known as simple mode.
///
/// Engines built with scatter-gather are not supported yet.
#[derive(Debug)]
pub struct AxiDma {
    /// Copies from memory to a stream, if the engine was built with this channel.
    pub send: Option<Channel>,
    /// Copies from a stream to memory, if the engine was built with this channel.
    pub receive: Option<Channel>,
}

/// One direction of an [`AxiDma`].
#[derive(Debug)]
pub struct Channel {
    engine: Arc<Engine>,
    receives: bool,
    control: Reg,
    status: Reg,
    address_low: Reg,
    address_high: Reg,
    length: Reg,
    /// Longest transfer in bytes.
    max_len: usize,
    /// What the address of a transfer has to be a multiple of.
    align: u64,
    /// First address that the engine cannot reach.
    address_end: u64,
}

/// What the channels share.
#[derive(Debug)]
struct Engine {
    /// Resets both channels, whichever channel it belongs to.
    control: Reg,
    path: String,
    _ip: Ip,
}

const CONTROL_RUN: u32 = 1 << 0;
const CONTROL_RESET: u32 = 1 << 2;
const STATUS_HALTED: u32 = 1 << 0;
const STATUS_IDLE: u32 = 1 << 1;
const STATUS_ERRORS: u32 = 0b111 << 4;

/// How long to wait for the engine to stop or reset. Either normally takes well under a microsecond.
const PATIENCE: Duration = Duration::from_millis(10);

impl Driver for AxiDma {
    const BINDS: &'static [&'static str] = &["xilinx.com:ip:axi_dma:7.1"];

    /// Takes control of the engine and resets it, which ends any transfer that was in progress.
    fn new(ip: Ip) -> Result<Self> {
        let module = ip.module();
        let p = &module.parameters;
        if p.int("c_include_sg")? != 0 {
            return Err(Error::Unsupported(format!("scatter-gather, which {} is built with", module.path)));
        }
        let mmio = ip.mmio("S_AXI_LITE")?;
        let engine = Engine { control: mmio.reg(0)?, path: module.path.clone(), _ip: ip };
        let engine = Arc::new(engine);
        engine.reset()?;
        let p = &engine._ip.module().parameters;
        Ok(Self {
            send: Channel::new(&engine, &mmio, p, false)?,
            receive: Channel::new(&engine, &mmio, p, true)?,
        })
    }
}

impl Engine {
    fn reset(&self) -> Result<()> {
        self.control.write(CONTROL_RESET);
        if wait_until(|| self.control.read() & CONTROL_RESET == 0) {
            Ok(())
        } else {
            Err(self.error("the engine does not reset; is its clock running?"))
        }
    }

    fn error(&self, reason: impl Into<String>) -> Error {
        Error::Dma { path: self.path.clone(), reason: reason.into() }
    }
}

impl Channel {
    fn new(engine: &Arc<Engine>, mmio: &Mmio, p: &Parameters, receives: bool) -> Result<Option<Self>> {
        let (name, base) = if receives { ("s2mm", 0x30) } else { ("mm2s", 0x00) };
        if p.int(&format!("c_include_{name}"))? == 0 {
            return Ok(None);
        }
        let word = p.int(&format!("c_m_axi_{name}_data_width"))? / 8;
        let max_len = if p.int("c_micro_dma")? != 0 {
            word * p.int(&format!("c_{name}_burst_size"))?
        } else {
            1u64.checked_shl(p.parse("c_sg_length_width")?).unwrap_or(0).wrapping_sub(1)
        };
        Ok(Some(Self {
            engine: Arc::clone(engine),
            receives,
            control: mmio.reg(base)?,
            status: mmio.reg(base + 0x04)?,
            address_low: mmio.reg(base + 0x18)?,
            address_high: mmio.reg(base + 0x1C)?,
            length: mmio.reg(base + 0x28)?,
            max_len: usize::try_from(max_len).unwrap_or(usize::MAX),
            align: if p.int(&format!("c_include_{name}_dre"))? != 0 { 1 } else { word.max(1) },
            address_end: 1u64.checked_shl(p.parse("c_addr_width")?).unwrap_or(u64::MAX),
        }))
    }

    /// The longest transfer that this channel can do, in bytes.
    pub fn max_len(&self) -> usize {
        self.max_len
    }

    /// Starts transferring a whole buffer.
    ///
    /// A receiving channel stops early if the stream ends first. If this fails, the buffer is released.
    pub fn start<T: Element>(&mut self, buffer: Buffer<T>) -> Result<Transfer<'_, T>> {
        let all = 0..buffer.len();
        self.start_range(buffer, all)
    }

    /// Starts transferring part of a buffer, given as a range of elements. See [`Channel::start`].
    pub fn start_range<T: Element>(
        &mut self,
        buffer: Buffer<T>,
        elements: Range<usize>,
    ) -> Result<Transfer<'_, T>> {
        // This also checks that the range is inside the buffer. It is needed in both directions.
        buffer.sync_to_device(elements.clone())?;
        let bytes = elements.len() * size_of::<T>();
        let address = buffer.phys_addr() + (elements.start * size_of::<T>()) as u64;
        if bytes == 0 || bytes > self.max_len {
            let max = self.max_len;
            return Err(self.engine.error(format!("cannot transfer {bytes} bytes; the limit is {max}")));
        }
        if address % self.align != 0 {
            let align = self.align;
            return Err(self.engine.error(format!("address {address:#x} is not a multiple of {align}")));
        }
        if address.checked_add(bytes as u64).is_none_or(|end| end > self.address_end) {
            return Err(self.engine.error(format!("the engine cannot reach a buffer at {address:#x}")));
        }
        self.make_ready()?;

        self.address_low.write(address as u32);
        self.address_high.write((address >> 32) as u32);
        // Writing the length starts the transfer.
        self.length.write(bytes as u32);
        Ok(Transfer { channel: self, buffer: ManuallyDrop::new(buffer), start: elements.start, bytes })
    }

    /// Makes sure that the channel is running and has nothing to do.
    fn make_ready(&self) -> Result<()> {
        let status = self.status.read();
        if status & (STATUS_HALTED | STATUS_IDLE) == STATUS_IDLE {
            return Ok(());
        }
        if status & STATUS_HALTED == 0 {
            // Only possible if an earlier `Transfer` was leaked instead of dropped.
            return Err(self.engine.error("a transfer is still in progress"));
        }
        self.control.write(CONTROL_RUN);
        if wait_until(|| self.status.read() & STATUS_HALTED == 0) {
            Ok(())
        } else {
            Err(self.engine.error("the channel does not start"))
        }
    }

    /// Ends a transfer early. Returns whether the engine is certain not to touch the buffer again.
    fn stop(&self) -> bool {
        self.control.write(0);
        wait_until(|| self.status.read() & STATUS_HALTED != 0) || self.engine.reset().is_ok()
    }
}

/// A transfer in progress, which holds on to its buffer until it is finished.
///
/// Dropping it ends the transfer. If the channel is stuck, for example because the stream has stalled,
/// that takes a reset of the engine, which also ends a transfer on the other channel.
#[must_use = "dropping a transfer ends it; call `wait`"]
pub struct Transfer<'a, T: Element> {
    channel: &'a mut Channel,
    /// Taken by `wait` and `drop`, one of which runs exactly once.
    buffer: ManuallyDrop<Buffer<T>>,
    /// First element of the transfer.
    start: usize,
    /// Requested length.
    bytes: usize,
}

impl<T: Element> Transfer<'_, T> {
    /// Whether the transfer has finished, successfully or not. Reads one register.
    #[inline]
    pub fn is_done(&self) -> bool {
        self.channel.status.read() & (STATUS_IDLE | STATUS_HALTED | STATUS_ERRORS) != 0
    }

    /// Waits for the transfer to finish, and returns the buffer and the number of bytes transferred.
    ///
    /// This keeps the CPU busy, to react as fast as possible. If the hardware needs long, sleep for part
    /// of that time first. It waits forever if the stream never ends; use [`Transfer::is_done`] with a
    /// time limit if that can happen.
    ///
    /// If the transfer failed, the engine is reset and the buffer is released.
    pub fn wait(self) -> Result<(Buffer<T>, usize)> {
        let status = loop {
            let status = self.channel.status.read();
            if status & (STATUS_IDLE | STATUS_HALTED | STATUS_ERRORS) != 0 {
                break status;
            }
            std::hint::spin_loop();
        };
        if status & (STATUS_ERRORS | STATUS_HALTED) != 0 {
            let reason = match status & STATUS_ERRORS {
                0 => "the transfer was interrupted by a reset of the engine",
                e if e & 1 << 4 != 0 => "internal error; the stream may have sent more than fits",
                e if e & 1 << 5 != 0 => "the memory reported an error",
                _ => "there is no memory at the address of the buffer",
            };
            let error = self.channel.engine.error(reason);
            // Only a reset clears an error. After that, dropping `self` can release the buffer.
            if status & STATUS_ERRORS != 0 {
                self.channel.engine.reset()?;
            }
            return Err(error);
        }

        let bytes = if self.channel.receives {
            // In this direction the register changes to what was received.
            (self.channel.length.read() as usize).min(self.bytes)
        } else {
            self.bytes
        };
        let this = ManuallyDrop::new(self);
        // SAFETY: `this` is never dropped, so the buffer is taken only once.
        let mut buffer = ManuallyDrop::into_inner(unsafe { ptr::read(&this.buffer) });
        if this.channel.receives {
            let elements = bytes.div_ceil(size_of::<T>().max(1));
            buffer.sync_from_device(this.start..this.start + elements)?;
        }
        Ok((buffer, bytes))
    }
}

impl<T: Element> Drop for Transfer<'_, T> {
    fn drop(&mut self) {
        if self.channel.stop() {
            barrier();
            // SAFETY: `wait` did not take the buffer, or this would not run.
            unsafe { ManuallyDrop::drop(&mut self.buffer) };
        }
        // Otherwise the engine may still write to the buffer. Losing the memory is the safe choice.
    }
}

impl<T: Element> fmt::Debug for Transfer<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Transfer").field("buffer", &*self.buffer).field("bytes", &self.bytes).finish()
    }
}

fn wait_until(mut condition: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    loop {
        if condition() {
            return true;
        }
        if start.elapsed() > PATIENCE {
            return condition();
        }
        std::hint::spin_loop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Design, Memory, Overlay};

    const RX: usize = 0x30;
    const IDLE: u32 = STATUS_IDLE | 1 << 12;

    /// Runs `test` with a DMA driver and the registers of a pretend engine, which only knows how to
    /// reset, start and stop. The test plays the part of the data transfer.
    fn with_engine(edit: impl Fn(String) -> String, test: impl FnOnce(Result<AxiDma>, &Mmio, &Memory)) {
        let hwh = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/resizer.hwh");
        let design = edit(std::fs::read_to_string(hwh).unwrap()).parse().unwrap();
        let overlay = Overlay::simulated(design);
        let regs = overlay.raw_ip("axi_dma_0").unwrap().mmio("S_AXI_LITE").unwrap();
        let (engine, (alive, gone)) = (regs.clone(), std::sync::mpsc::channel::<()>());
        std::thread::scope(|scope| {
            scope.spawn(move || {
                while gone.try_recv() == Err(std::sync::mpsc::TryRecvError::Empty) {
                    let read = |at| engine.read(at).unwrap();
                    if (read(0) | read(RX)) & CONTROL_RESET != 0 {
                        for base in [0, RX] {
                            engine.write(base + 4, STATUS_HALTED).unwrap();
                            engine.write(base, 0).unwrap();
                        }
                    }
                    for base in [0, RX] {
                        let (run, halted) =
                            (read(base) & CONTROL_RUN != 0, read(base + 4) & STATUS_HALTED != 0);
                        if run == halted {
                            engine.write(base + 4, if run { 0 } else { STATUS_HALTED }).unwrap();
                        }
                    }
                    std::thread::yield_now();
                }
            });
            let _alive = alive;
            test(overlay.ip("axi_dma_0"), &regs, &Memory::simulated());
        });
    }

    fn same(hwh: String) -> String {
        hwh
    }

    #[test]
    fn receives() {
        with_engine(same, |dma, regs, memory| {
            let mut dma = dma.unwrap();
            let rx = dma.receive.as_mut().unwrap();
            let mut buffer = memory.alloc::<u32>(16).unwrap();
            let address = buffer.phys_addr();

            for round in 0..3 {
                let transfer = rx.start_range(buffer, 4..12).unwrap();
                assert_eq!(regs.read(RX + 0x18).unwrap() as u64, address + 16);
                assert_eq!(regs.read(RX + 0x28).unwrap(), 32);
                regs.write(RX + 4, 0).unwrap();
                assert!(!transfer.is_done());

                // The stream ended after 20 of the 32 bytes.
                regs.write(RX + 0x28, 20).unwrap();
                regs.write(RX + 4, IDLE).unwrap();
                assert!(transfer.is_done());
                let bytes;
                (buffer, bytes) = transfer.wait().unwrap();
                assert_eq!((bytes, buffer.phys_addr()), (20, address), "round {round}");
            }
        });
    }

    #[test]
    fn sends() {
        with_engine(same, |dma, regs, memory| {
            let mut dma = dma.unwrap();
            let tx = dma.send.as_mut().unwrap();
            let transfer = tx.start(memory.alloc::<u8>(100).unwrap()).unwrap();
            assert_eq!(regs.read(0x28).unwrap(), 100);
            regs.write(4, IDLE).unwrap();
            assert_eq!(transfer.wait().unwrap().1, 100);
        });
    }

    #[test]
    fn recovers_from_errors() {
        with_engine(same, |dma, regs, memory| {
            let mut dma = dma.unwrap();
            let rx = dma.receive.as_mut().unwrap();
            // Halted, as real engines are after an error, and not.
            for status in [1 << 4 | STATUS_HALTED, 1 << 4] {
                let transfer = rx.start(memory.alloc::<u8>(64).unwrap()).unwrap();
                regs.write(RX + 4, status).unwrap();
                let error = transfer.wait().unwrap_err().to_string();
                assert!(error.starts_with("axi_dma_0: internal error"), "{error}");
            }
            let transfer = rx.start(memory.alloc::<u8>(64).unwrap()).unwrap();
            regs.write(RX + 4, IDLE).unwrap();
            transfer.wait().unwrap();
        });
    }

    #[test]
    fn dropping_a_transfer_stops_it() {
        with_engine(same, |dma, regs, memory| {
            let mut dma = dma.unwrap();
            let rx = dma.receive.as_mut().unwrap();
            drop(rx.start(memory.alloc::<u8>(64).unwrap()).unwrap());
            assert_eq!(regs.read(RX + 4).unwrap(), STATUS_HALTED);

            // One that was leaked is still running, so nothing else can start.
            std::mem::forget(rx.start(memory.alloc::<u8>(64).unwrap()).unwrap());
            let error = rx.start(memory.alloc::<u8>(64).unwrap()).unwrap_err().to_string();
            assert!(error.contains("still in progress"), "{error}");
        });
    }

    #[test]
    fn rejects_what_the_engine_cannot_do() {
        with_engine(same, |dma, _, memory| {
            let mut dma = dma.unwrap();
            let rx = dma.receive.as_mut().unwrap();
            let max = rx.max_len();
            let mut fails = |len: usize, range| {
                rx.start_range(memory.alloc::<u8>(len).unwrap(), range).unwrap_err().to_string()
            };
            assert!(fails(64, 0..0).contains("limit"));
            assert!(fails(max + 1, 0..max + 1).contains("limit"));
            assert!(fails(64, 1..64).contains("not a multiple"));
            assert!(fails(64, 0..65).contains("outside"));
        });
        let narrow = |hwh: String| {
            hwh.replace(r#"NAME="c_addr_width" VALUE="32""#, r#"NAME="c_addr_width" VALUE="28""#)
        };
        with_engine(narrow, |dma, _, memory| {
            let error = dma.unwrap().receive.unwrap().start(memory.alloc::<u8>(64).unwrap()).unwrap_err();
            assert!(error.to_string().contains("cannot reach"), "{error}");
        });
        let sg =
            |hwh: String| hwh.replace(r#"NAME="c_include_sg" VALUE="0""#, r#"NAME="c_include_sg" VALUE="1""#);
        with_engine(sg, |dma, _, _| assert!(matches!(dma, Err(Error::Unsupported(_)))));
    }

    #[test]
    fn reports_an_engine_that_does_not_respond() {
        let hwh = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/resizer.hwh");
        let overlay = Overlay::simulated(Design::from_file(hwh).unwrap());
        assert!(overlay.ip::<AxiDma>("axi_dma_0").unwrap_err().to_string().contains("does not reset"));
        // The failure does not keep the IP in use.
        overlay.raw_ip("axi_dma_0").unwrap();
    }
}
