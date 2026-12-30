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
    Buffer, Driver, Error, Interrupt, Ip, Memory, Mmio, Reg, Result,
};

/// An AXI DMA engine, in direct register mode (simple mode) or with scatter-gather, as the engine was
/// built.
///
/// With scatter-gather, a transfer is split into blocks as PYNQ does it, described in a buffer that is
/// allocated for each transfer.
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
    /// `CURDESC` and `TAILDESC`, low and high words, for scatter-gather.
    descriptors: [Reg; 4],
    /// Where descriptors come from, if the engine has scatter-gather.
    sg: Option<Memory>,
    /// The `mm2s_introut` or `s2mm_introut` of the channel, if it is connected.
    interrupt: Option<Interrupt>,
    /// Longest transfer, or block of a scatter-gather transfer, in bytes.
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
const STATUS_SG_ERRORS: u32 = 0b111 << 8;
const CONTROL_CYCLIC: u32 = 1 << 4;
/// Interrupt on complete, in the control and status registers.
const IOC: u32 = 1 << 12;
/// Interrupt on error, in the control and status registers.
const ERR_IRQ: u32 = 1 << 14;
/// The interrupts this driver uses: on completion and on error, so that a failed transfer also wakes
/// [`Transfer::wait_interrupt`]. PYNQ enables only the first, so it waits forever for a failed transfer.
const IRQS: u32 = IOC | ERR_IRQ;
/// Words of a scatter-gather descriptor, which PYNQ spaces 64 bytes apart.
const DESCRIPTOR_WORDS: usize = 16;

/// How long to wait for the engine to stop or reset. Either normally takes well under a microsecond.
const PATIENCE: Duration = Duration::from_millis(10);

impl Driver for AxiDma {
    const BINDS: &'static [&'static str] = &["xilinx.com:ip:axi_dma:7.1"];

    /// Takes control of the engine and resets it, which ends any transfer that was in progress.
    fn new(ip: Ip) -> Result<Self> {
        let module = ip.module();
        let p = &module.parameters;
        let sg = p.int("c_include_sg")? != 0;
        if sg && p.int("c_micro_dma")? != 0 {
            return Err(Error::Unsupported("micro and scatter-gather modes at the same time".into()));
        }
        let sg = match sg {
            false => None,
            true if ip.is_simulated() => Some(Memory::simulated()),
            true => Some(Memory::open()?),
        };
        let interrupts = [ip.interrupt("mm2s_introut").ok(), ip.interrupt("s2mm_introut").ok()];
        let mmio = ip.mmio("S_AXI_LITE")?;
        let engine = Engine { control: mmio.reg(0)?, path: module.path.clone(), _ip: ip };
        let engine = Arc::new(engine);
        engine.reset()?;
        let p = &engine._ip.module().parameters;
        let [tx, rx] = interrupts;
        Ok(Self {
            send: Channel::new(&engine, &mmio, p, false, sg.clone(), tx)?,
            receive: Channel::new(&engine, &mmio, p, true, sg, rx)?,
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
    fn new(
        engine: &Arc<Engine>,
        mmio: &Mmio,
        p: &Parameters,
        receives: bool,
        sg: Option<Memory>,
        interrupt: Option<Interrupt>,
    ) -> Result<Option<Self>> {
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
            descriptors: [
                mmio.reg(base + 0x08)?,
                mmio.reg(base + 0x0C)?,
                mmio.reg(base + 0x10)?,
                mmio.reg(base + 0x14)?,
            ],
            sg,
            interrupt,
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
        if buffer.get(elements.clone()).is_none() {
            return Err(Error::OutOfBounds {
                offset: elements.start.saturating_mul(size_of::<T>()),
                len: elements.len().saturating_mul(size_of::<T>()),
                window: size_of_val::<[T]>(&buffer),
            });
        }
        let bytes = elements.len() * size_of::<T>();
        let address = buffer.phys_addr() + (elements.start * size_of::<T>()) as u64;
        if bytes == 0 || (bytes > self.max_len && self.sg.is_none()) {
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
        if self.sg.is_some() {
            let descriptors = self.start_sg(address, bytes, false)?;
            return Ok(Transfer { channel: self, buffer: ManuallyDrop::new(buffer), bytes, descriptors });
        }
        self.make_ready()?;
        self.clear_interrupts();

        barrier();
        self.address_low.write(address as u32);
        self.address_high.write((address >> 32) as u32);
        // Writing the length starts the transfer.
        self.length.write(bytes as u32);
        Ok(Transfer { channel: self, buffer: ManuallyDrop::new(buffer), bytes, descriptors: None })
    }

    /// Sends a whole buffer over and over until stopped: PYNQ's cyclic mode, for scatter-gather
    /// engines.
    pub fn start_cyclic<T: Element>(&mut self, buffer: Buffer<T>) -> Result<Cyclic<'_, T>> {
        if self.receives || self.sg.is_none() {
            return Err(self.engine.error("cyclic mode is only for the send channel with scatter-gather"));
        }
        let bytes = size_of_val::<[T]>(&buffer);
        if bytes == 0 || buffer.phys_addr() % self.align != 0 {
            return Err(self.engine.error("cannot send this buffer"));
        }
        let descriptors = self.start_sg(buffer.phys_addr(), bytes, true)?;
        Ok(Cyclic { channel: self, buffer: ManuallyDrop::new(buffer), _descriptors: descriptors })
    }

    /// Describes and starts a scatter-gather transfer, as PYNQ's `_SGDMAChannel.transfer`.
    fn start_sg(&mut self, address: u64, bytes: usize, cyclic: bool) -> Result<Option<Buffer<u32>>> {
        if self.status.read() & STATUS_HALTED == 0 {
            return Err(self.engine.error("the channel is not halted; a transfer is still in progress"));
        }
        let align = self.align as usize;
        let mut block = self.max_len - self.max_len % align;
        if block > bytes {
            // Always at least two descriptors.
            block = bytes / 2;
            block -= block % align;
        }
        if block == 0 {
            return Err(self.engine.error(format!("cannot split {bytes} bytes into blocks of {align}")));
        }
        let count = bytes.div_ceil(block);
        let memory = self.sg.as_ref().expect("scatter-gather");
        let mut d = memory.alloc::<u32>(count * DESCRIPTOR_WORDS)?;
        let first = d.phys_addr();
        let at = |i: usize| first + (i * DESCRIPTOR_WORDS * 4) as u64;
        let mut remain = bytes;
        for i in 0..count {
            let w = &mut d[i * DESCRIPTOR_WORDS..(i + 1) * DESCRIPTOR_WORDS];
            let next = if cyclic && i == count - 1 { first } else { at((i + 1) % count) };
            (w[0], w[1]) = (next as u32, (next >> 32) as u32);
            let len = remain.min(block);
            remain -= len;
            let data = address + (i * block) as u64;
            (w[2], w[3]) = (data as u32, (data >> 32) as u32);
            w[6] = len as u32;
            if i == 0 {
                w[6] |= 1 << 27;
            }
            if remain == 0 {
                w[6] |= 1 << 26;
            }
        }
        self.halt();
        barrier();
        self.descriptors[0].write(first as u32);
        self.descriptors[1].write((first >> 32) as u32);
        let mut control = CONTROL_RUN;
        if cyclic {
            control |= CONTROL_CYCLIC;
        }
        if self.interrupt.is_some() {
            control |= IRQS;
        }
        self.control.write(control);
        if !wait_until(|| self.status.read() & STATUS_HALTED == 0) {
            return Err(self.engine.error("the channel does not start"));
        }
        self.clear_interrupts();
        // Writing the tail starts fetching descriptors. In cyclic mode it points past the last one.
        let tail = if cyclic { at(count) } else { at(count - 1) };
        self.descriptors[2].write(tail as u32);
        self.descriptors[3].write((tail >> 32) as u32);
        Ok(Some(d))
    }

    /// Clears the interrupt flags that an earlier transfer left, which [`Transfer::wait`] does not
    /// clear, so that the next [`Transfer::wait_interrupt`] sleeps until this transfer is done.
    fn clear_interrupts(&self) {
        self.status.write(IRQS);
    }

    /// Stops the channel, as PYNQ's `stop`.
    fn halt(&self) -> bool {
        self.control.write(0);
        wait_until(|| self.status.read() & STATUS_HALTED != 0)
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
        self.control.write(if self.interrupt.is_some() { CONTROL_RUN | IRQS } else { CONTROL_RUN });
        if wait_until(|| self.status.read() & STATUS_HALTED == 0) {
            Ok(())
        } else {
            Err(self.engine.error("the channel does not start"))
        }
    }

    /// Ends a transfer early. Returns whether the engine is certain not to touch the buffer again.
    fn stop(&self) -> bool {
        self.halt() || self.engine.reset().is_ok()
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
    /// Requested length.
    bytes: usize,
    /// The descriptors of a scatter-gather transfer, freed when it ends.
    descriptors: Option<Buffer<u32>>,
}

impl<T: Element> Transfer<'_, T> {
    /// Whether the transfer has finished, successfully or not. Reads one register.
    #[inline]
    pub fn is_done(&self) -> bool {
        self.channel.status.read() & (STATUS_IDLE | STATUS_HALTED | STATUS_ERRORS | STATUS_SG_ERRORS) != 0
    }

    /// Like [`Transfer::wait`], but sleeps on the channel's interrupt instead of reading the status
    /// register: PYNQ's `wait_async`.
    ///
    /// The engine raises the interrupt when the transfer is done and when it fails, so this also returns
    /// for a failed transfer, with its error.
    ///
    /// # Errors
    ///
    /// Fails if the interrupt of the channel is not connected, if the transfer failed, or as
    /// [`Interrupt::wait`].
    pub fn wait_interrupt(self) -> Result<(Buffer<T>, usize)> {
        let Some(interrupt) = &self.channel.interrupt else {
            return Err(self.channel.engine.error("the interrupt of this channel is not connected"));
        };
        while !self.is_done() {
            interrupt.wait()?;
        }
        // The flags are cleared after the result is read. (In the status register a written 1 clears a
        // flag, so clearing them before would not change the result on hardware; simulated registers
        // are plain memory, where it would.)
        let status = self.channel.status.clone();
        let result = self.wait();
        status.write(IRQS);
        result
    }

    /// Waits for the transfer to finish, and returns the buffer and the number of bytes transferred.
    ///
    /// This keeps the CPU busy, to react as fast as possible. If the hardware needs long, sleep for part
    /// of that time first. It waits forever if the stream never ends; use [`Transfer::is_done`] with a
    /// time limit if that can happen.
    ///
    /// If the transfer failed, the engine is reset and the buffer is released.
    pub fn wait(self) -> Result<(Buffer<T>, usize)> {
        let errors = STATUS_ERRORS | STATUS_SG_ERRORS;
        let status = loop {
            let status = self.channel.status.read();
            if status & (STATUS_IDLE | STATUS_HALTED | errors) != 0 {
                break status;
            }
            std::hint::spin_loop();
        };
        // A scatter-gather channel may halt when it is done.
        let interrupted = status & STATUS_HALTED != 0 && self.descriptors.is_none();
        if status & errors != 0 || interrupted {
            let reason = match status & errors {
                0 => "the transfer was interrupted by a reset of the engine",
                e if e & 1 << 4 != 0 => "internal error; the stream may have sent more than fits",
                e if e & 1 << 5 != 0 => "the memory reported an error",
                e if e & 1 << 6 != 0 => "there is no memory at the address of the buffer",
                e if e & 1 << 8 != 0 => "scatter-gather internal error (re-used completed descriptor)",
                e if e & 1 << 9 != 0 => "scatter-gather slave error (cannot read the descriptors)",
                _ => "scatter-gather decode error (invalid descriptor address)",
            };
            let error = self.channel.engine.error(reason);
            // Only a reset clears an error. After that, dropping `self` can release the buffer.
            if status & errors != 0 {
                self.channel.engine.reset()?;
            }
            return Err(error);
        }

        let bytes = if let Some(d) = &self.descriptors {
            barrier();
            let mut sum = 0;
            for status in d.chunks(DESCRIPTOR_WORDS).map(|w| w[7]) {
                if status & 0x3000_0000 != 0 {
                    return Err(self.channel.engine.error("error in a descriptor"));
                }
                sum += (status & 0x03FF_FFFF) as usize;
            }
            self.channel.halt();
            sum
        } else if self.channel.receives {
            // In this direction the register changes to what was received.
            (self.channel.length.read() as usize).min(self.bytes)
        } else {
            self.bytes
        };
        let mut this = ManuallyDrop::new(self);
        drop(this.descriptors.take());
        // SAFETY: `this` is never dropped, so the buffer is taken only once.
        let buffer = ManuallyDrop::into_inner(unsafe { ptr::read(&this.buffer) });
        barrier();
        Ok((buffer, bytes))
    }
}

impl<T: Element> Drop for Transfer<'_, T> {
    fn drop(&mut self) {
        if self.channel.stop() {
            barrier();
            // SAFETY: `wait` did not take the buffer, or this would not run.
            unsafe { ManuallyDrop::drop(&mut self.buffer) };
        } else if let Some(d) = self.descriptors.take() {
            // The engine may still read them.
            std::mem::forget(d);
        }
        // Otherwise the engine may still write to the buffer. Losing the memory is the safe choice.
    }
}

/// A buffer being sent over and over, from [`Channel::start_cyclic`]. Dropping it stops the channel.
#[must_use = "dropping it stops sending"]
pub struct Cyclic<'a, T: Element> {
    channel: &'a mut Channel,
    buffer: ManuallyDrop<Buffer<T>>,
    _descriptors: Option<Buffer<u32>>,
}

impl<T: Element> Cyclic<'_, T> {
    /// Stops sending, as PYNQ's `stop` in cyclic mode, and returns the buffer.
    pub fn stop(self) -> Result<Buffer<T>> {
        let mut this = ManuallyDrop::new(self);
        let stopped = this.channel.stop_cyclic();
        let descriptors = this._descriptors.take();
        if !stopped {
            std::mem::forget(descriptors);
            return Err(this.channel.engine.error("the channel does not stop"));
        }
        drop(descriptors);
        // SAFETY: `this` is never dropped, so the buffer is taken only once.
        Ok(ManuallyDrop::into_inner(unsafe { ptr::read(&this.buffer) }))
    }
}

impl<T: Element> Drop for Cyclic<'_, T> {
    fn drop(&mut self) {
        if self.channel.stop_cyclic() {
            // SAFETY: `stop` did not take the buffer, or this would not run.
            unsafe { ManuallyDrop::drop(&mut self.buffer) };
        } else if let Some(d) = self._descriptors.take() {
            std::mem::forget(d);
        }
    }
}

impl Channel {
    /// PYNQ stops a cyclic transfer by resetting the engine.
    fn stop_cyclic(&self) -> bool {
        self.control.write(0);
        self.engine.reset().is_ok() && self.halt()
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
    fn scatter_gather() {
        let sg =
            |hwh: String| hwh.replace(r#"NAME="c_include_sg" VALUE="0""#, r#"NAME="c_include_sg" VALUE="1""#);
        with_engine(sg, |dma, regs, memory| {
            let mut dma = dma.unwrap();
            let rx = dma.receive.as_mut().unwrap();
            let transfer = rx.start(memory.alloc::<u32>(16).unwrap()).unwrap();
            // At least two blocks, 64 bytes apart.
            let (current, tail) = (regs.read(RX + 0x08).unwrap(), regs.read(RX + 0x10).unwrap());
            assert_eq!(tail - current, 64);
            let mut transfer = transfer;
            let d = transfer.descriptors.as_mut().unwrap();
            assert_eq!((d[6], d[16 + 6]), (32 | 1 << 27, 32 | 1 << 26));
            (d[7], d[16 + 7]) = (32, 12);
            regs.write(RX + 4, IDLE).unwrap();
            assert_eq!(transfer.wait().unwrap().1, 44);
        });
    }

    /// The resizer design with the receive channel's interrupt wired to the processor's first input.
    fn with_interrupt(hwh: String) -> String {
        let pin = r#"<PORT DIR="O" NAME="s2mm_introut" SENSITIVITY="LEVEL_HIGH" SIGIS="INTERRUPT"/>"#;
        let wired = r#"<PORT DIR="O" NAME="s2mm_introut" SIGIS="INTERRUPT" SIGNAME="dma_irq"><CONNECTIONS><CONNECTION INSTANCE="processing_system7_0" PORT="IRQ_F2P"/></CONNECTIONS></PORT>"#;
        let input = r#"<PORT DIR="I" LEFT="0" NAME="IRQ_F2P" RIGHT="0" SIGIS="INTERRUPT" SIGNAME="dma_irq"><CONNECTIONS><CONNECTION INSTANCE="axi_dma_0" PORT="s2mm_introut"/></CONNECTIONS></PORT>"#;
        let ps = hwh.find(r#"MODTYPE="processing_system7""#).unwrap();
        let ports = ps + hwh[ps..].find("<PORTS>").unwrap() + "<PORTS>".len();
        let mut hwh = hwh;
        hwh.insert_str(ports, input);
        hwh.replacen(pin, wired, 1)
    }

    #[test]
    fn a_failed_transfer_wakes_the_interrupt_wait() {
        with_engine(with_interrupt, |dma, regs, memory| {
            let mut dma = dma.unwrap();
            let rx = dma.receive.as_mut().unwrap();
            let line = rx.interrupt.as_ref().expect("the interrupt is wired").simulated_line();
            let transfer = rx.start(memory.alloc::<u32>(16).unwrap()).unwrap();
            assert_eq!(regs.read(RX).unwrap() & IRQS, IRQS);
            regs.write(RX + 4, 0).unwrap();

            let (done, finished) = std::sync::mpsc::channel();
            std::thread::scope(|scope| {
                scope.spawn(move || done.send(transfer.wait_interrupt().map(|(_, bytes)| bytes)).unwrap());
                std::thread::sleep(Duration::from_millis(20));
                // A decode error with its interrupt. (The pretend engine keeps the halted bit in step
                // with the run bit, so it is left out here.)
                regs.write(RX + 4, 1 << 6 | ERR_IRQ).unwrap();
                line.raise();
                let result = finished.recv_timeout(Duration::from_secs(5)).expect("the wait did not return");
                assert!(result.unwrap_err().to_string().contains("no memory at the address"));
            });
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
        let micro_sg = |hwh: String| {
            hwh.replace(r#"NAME="c_include_sg" VALUE="0""#, r#"NAME="c_include_sg" VALUE="1""#)
                .replace(r#"NAME="c_micro_dma" VALUE="0""#, r#"NAME="c_micro_dma" VALUE="1""#)
        };
        with_engine(micro_sg, |dma, _, _| assert!(matches!(dma, Err(Error::Unsupported(_)))));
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
