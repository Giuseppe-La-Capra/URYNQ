//! Driver for the AXI video DMA, as in `pynq.lib.video.dma`.
//!
//! The engine has a channel from a video stream into memory ([`S2mmChannel`]) and one from memory to
//! a video stream ([`Mm2sChannel`]). A frame is owned either by the engine or by the program:
//! [`S2mmChannel::read_frame`] and [`Mm2sChannel::new_frame`] hand a frame to the program, and
//! [`Mm2sChannel::write_frame`] hands it back.
//!
//! ```no_run
//! use urynq::{
//!     drivers::video::{AxiVdma, VideoMode},
//!     Overlay,
//! };
//!
//! // SAFETY: PYNQ has loaded this design, and nothing else is using it.
//! let overlay = unsafe { Overlay::attach("base.hwh")? };
//! let mut vdma: AxiVdma = overlay.ip("video/axi_vdma")?;
//! let output = vdma.write_channel.as_mut().expect("the engine can send");
//! output.set_mode(VideoMode::new(1280, 720, 24))?;
//! output.start()?;
//! let mut frame = output.new_frame()?;
//! frame.fill(0);
//! output.write_frame(frame)?;
//! # Ok::<(), urynq::Error>(())
//! ```

use std::{
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc, Mutex, MutexGuard, PoisonError,
    },
    time::{Duration, Instant},
};

use super::{
    frame::{Frame, FrameCache},
    VideoMode,
};
use crate::{memory, Driver, Error, Interrupt, Ip, Memory, Mmio, Result};

const MM2S_CONTROL: usize = 0x00;
const MM2S_STATUS: usize = 0x04;
const PARK_POINTER: usize = 0x28;
const S2MM_CONTROL: usize = 0x30;
const S2MM_STATUS: usize = 0x34;
const MM2S_VSIZE: usize = 0x50;
const MM2S_HSIZE: usize = 0x54;
const MM2S_STRIDE: usize = 0x58;
const MM2S_ADDRESSES: usize = 0x5C;
const S2MM_VSIZE: usize = 0xA0;
const S2MM_HSIZE: usize = 0xA4;
const S2MM_STRIDE: usize = 0xA8;
const S2MM_ADDRESSES: usize = 0xAC;

/// Control bits.
const CIRCULAR: u32 = 0x2;
const SOFT_RESET: u32 = 0x4;
/// Status bits.
const HALTED: u32 = 0x1;
const FRAME_COUNT_IRQ: u32 = 0x1000;
/// Errors that can happen at the start of a transfer into memory.
const SPURIOUS_ERRORS: u32 = 0x8980;
/// Errors that are cleared to make the park pointer meaningful.
const POINTER_ERRORS: u32 = 0x4090;

/// How long the engine may take to start, stop or reset. PYNQ waits forever.
const TIMEOUT: Duration = Duration::from_secs(1);

/// What a tie needs to know about the frame slots of one channel.
#[derive(Clone, Debug)]
struct Slots {
    regs: Mmio,
    addresses: usize,
    status: usize,
    vsize: usize,
    /// Height of the current mode, or zero without one.
    height: Arc<AtomicU32>,
}

impl Slots {
    fn set_address(&self, index: usize, address: u32) -> Result<()> {
        self.regs.write(self.addresses + 4 * index, address)
    }

    fn running(&self) -> Result<bool> {
        Ok(self.regs.read(self.status)? & HALTED == 0)
    }

    /// Writing the vertical size makes a running engine take over new settings.
    fn reload(&self) -> Result<()> {
        let height = self.height.load(Ordering::Relaxed);
        if height != 0 && self.running()? {
            self.regs.write(self.vsize, height)?;
        }
        Ok(())
    }
}

/// The output channel that an input channel is tied to. Either end can empty it.
type Link = Arc<Mutex<Option<Slots>>>;

fn lock(link: &Link) -> MutexGuard<'_, Option<Slots>> {
    link.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Ends a tie and parks the output.
fn untie(link: &Link) -> Result<()> {
    let mut sink = lock(link);
    if let Some(slots) = sink.take() {
        set_parked_mm2s(&slots.regs, true)?;
    }
    Ok(())
}

fn active_mm2s(regs: &Mmio) -> Result<u32> {
    regs.write(MM2S_STATUS, POINTER_ERRORS)?;
    Ok((regs.read(PARK_POINTER)? >> 16) & 0x1F)
}

fn set_parked_mm2s(regs: &Mmio, parked: bool) -> Result<()> {
    let mut control = regs.read(MM2S_CONTROL)?;
    if parked {
        let active = active_mm2s(regs)?;
        let pointer = regs.read(PARK_POINTER)? & !0x1F;
        regs.write(PARK_POINTER, pointer | active)?;
        control &= !CIRCULAR;
    } else {
        control |= CIRCULAR;
    }
    regs.write(MM2S_CONTROL, control)
}

/// What both channels have in common.
#[derive(Debug)]
struct Channel {
    slots: Slots,
    frames: Vec<Option<Frame>>,
    cache: Option<FrameCache>,
    memory: Option<Memory>,
    interrupt: std::result::Result<Interrupt, String>,
    mode: Option<VideoMode>,
    path: String,
    _ip: Arc<Ip>,
}

impl Channel {
    fn new(ip: &Arc<Ip>, regs: Mmio, count: usize, to_memory: bool) -> Self {
        let (addresses, status, vsize, pin) = if to_memory {
            (S2MM_ADDRESSES, S2MM_STATUS, S2MM_VSIZE, "s2mm_introut")
        } else {
            (MM2S_ADDRESSES, MM2S_STATUS, MM2S_VSIZE, "mm2s_introut")
        };
        Self {
            slots: Slots { regs, addresses, status, vsize, height: Arc::default() },
            frames: (0..count).map(|_| None).collect(),
            cache: None,
            memory: None,
            interrupt: ip.interrupt(pin).map_err(|e| e.to_string()),
            mode: None,
            path: ip.module().path.clone(),
            _ip: ip.clone(),
        }
    }

    fn regs(&self) -> &Mmio {
        &self.slots.regs
    }

    fn error(&self, reason: impl Into<String>) -> Error {
        Error::Dma { path: self.path.clone(), reason: reason.into() }
    }

    fn mode_to_start(&self) -> Result<VideoMode> {
        self.mode.ok_or_else(|| self.error("video mode not set, channel not started"))
    }

    fn new_cache(&mut self, mode: VideoMode) -> Result<()> {
        let memory = match &self.memory {
            Some(memory) => memory.clone(),
            None => self.memory.insert(Memory::open()?).clone(),
        };
        self.cache = Some(FrameCache::new(mode, memory)?);
        Ok(())
    }

    fn new_frame(&self) -> Result<Frame> {
        match &self.cache {
            Some(cache) => cache.frame(),
            None => Err(self.error("DMA channel not started")),
        }
    }

    fn address(&self, frame: &Frame) -> Result<u32> {
        let end = frame.phys_addr() + frame.len() as u64;
        if end > 1 << 32 {
            return Err(self.error("the engine only reaches the first 4 GB of memory"));
        }
        Ok(frame.phys_addr() as u32)
    }

    /// Puts `frame` in a slot and, if there is one, in the same slot of the tied output.
    fn set_frame(&mut self, index: usize, frame: Option<Frame>, sink: Option<&Link>) -> Result<()> {
        let address = match &frame {
            Some(frame) => self.address(frame)?,
            None => 0,
        };
        memory::barrier();
        self.slots.set_address(index, address)?;
        // The old frame is only released once the engine has the new address.
        let _old = std::mem::replace(&mut self.frames[index], frame);
        self.slots.reload()?;
        if let Some(link) = sink {
            if let Some(sink) = lock(link).as_ref() {
                sink.set_address(index, address)?;
                sink.reload()?;
            }
        }
        Ok(())
    }

    fn wait_for(&self, what: &str, done: impl Fn() -> Result<bool>) -> Result<()> {
        let deadline = Instant::now() + TIMEOUT;
        while !done()? {
            if Instant::now() > deadline {
                return Err(self.error(format!("the channel did not {what}")));
            }
            std::hint::spin_loop();
        }
        Ok(())
    }

    /// Waits for the frame interrupt and clears it.
    fn wait_for_frame(&self) -> Result<()> {
        while self.regs().read(self.slots.status)? & FRAME_COUNT_IRQ == 0 {
            match &self.interrupt {
                Ok(interrupt) => interrupt.wait()?,
                Err(reason) => return Err(self.error(format!("cannot wait for a frame: {reason}"))),
            }
        }
        self.regs().write(self.slots.status, FRAME_COUNT_IRQ)
    }

    fn set_mode(&mut self, mode: VideoMode) {
        self.slots.height.store(mode.height, Ordering::Relaxed);
        self.mode = Some(mode);
    }

    fn clear_frames(&mut self, sink: Option<&Link>) -> Result<()> {
        for index in 0..self.frames.len() {
            self.set_frame(index, None, sink)?;
        }
        if let Some(cache) = &self.cache {
            cache.clear();
        }
        Ok(())
    }

    /// For when the engine did not stop: the buffers must never be reused.
    fn leak_frames(&mut self) {
        self.frames.iter_mut().filter_map(Option::take).for_each(Frame::leak);
    }
}

/// The channel from a video input into memory.
///
/// Dropping it stops the channel.
#[derive(Debug)]
pub struct S2mmChannel {
    channel: Channel,
    sink: Option<Link>,
}

impl S2mmChannel {
    /// Where frames are allocated. Without this, [`Memory::open`] is used.
    pub fn set_memory(&mut self, memory: Memory) {
        self.channel.memory = Some(memory);
    }

    /// The video mode, if one has been set.
    pub fn mode(&self) -> Option<VideoMode> {
        self.channel.mode
    }

    /// Sets the video mode. A running channel is stopped first.
    pub fn set_mode(&mut self, mode: VideoMode) -> Result<()> {
        if self.running()? {
            self.stop()?;
        }
        self.channel.set_mode(mode);
        Ok(())
    }

    /// Whether the channel is running.
    pub fn running(&self) -> Result<bool> {
        self.channel.slots.running()
    }

    /// Whether the channel stays on one frame instead of going round all of them.
    pub fn parked(&self) -> Result<bool> {
        Ok(self.channel.regs().read(S2MM_CONTROL)? & CIRCULAR == 0)
    }

    /// Parks the channel, or lets it go round the frames.
    pub fn set_parked(&mut self, parked: bool) -> Result<()> {
        let control = self.channel.regs().read(S2MM_CONTROL)?;
        let control = if parked { control & !CIRCULAR } else { control | CIRCULAR };
        self.channel.regs().write(S2MM_CONTROL, control)
    }

    /// The number of frames for each interrupt.
    pub fn irq_frame_count(&self) -> Result<u8> {
        Ok((self.channel.regs().read(S2MM_CONTROL)? >> 16) as u8)
    }

    /// Sets the number of frames for each interrupt.
    pub fn set_irq_frame_count(&mut self, count: u8) -> Result<()> {
        let control = self.channel.regs().read(S2MM_CONTROL)?;
        let new = (control & 0xFF00_FFFF) | (u32::from(count) << 16);
        if new != control {
            self.channel.regs().write(S2MM_CONTROL, new)?;
        }
        Ok(())
    }

    /// The index of the frame the engine is working on. Clears error bits.
    pub fn active_frame(&mut self) -> Result<usize> {
        self.channel.regs().write(S2MM_STATUS, POINTER_ERRORS)?;
        Ok(((self.channel.regs().read(PARK_POINTER)? >> 24) & 0x1F) as usize)
    }

    /// The index of the next frame the engine will work on.
    pub fn desired_frame(&self) -> Result<usize> {
        Ok(((self.channel.regs().read(PARK_POINTER)? >> 8) & 0x1F) as usize)
    }

    /// Sets the index of the next frame.
    pub fn set_desired_frame(&mut self, index: usize) -> Result<()> {
        if index >= self.channel.frames.len() {
            return Err(self.channel.error("invalid frame index"));
        }
        let pointer = self.channel.regs().read(PARK_POINTER)? & !(0x1F << 8);
        self.channel.regs().write(PARK_POINTER, pointer | (index as u32) << 8)
    }

    /// Starts capturing. The mode must be set. A running channel is restarted.
    pub fn start(&mut self) -> Result<()> {
        let mode = self.channel.mode_to_start()?;
        if self.running()? && self.channel.cache.is_some() {
            self.stop()?;
        }
        self.set_desired_frame(0)?;
        self.channel.new_cache(mode)?;
        for index in 0..self.channel.frames.len() {
            let frame = self.channel.new_frame()?;
            self.channel.set_frame(index, Some(frame), self.sink.as_ref())?;
        }
        self.channel.regs().write(S2MM_HSIZE, mode.line_bytes())?;
        self.channel.regs().write(S2MM_STRIDE, mode.stride)?;
        self.channel.slots.reload()?;
        self.channel.regs().write(S2MM_CONTROL, 0x0001_1083)?;
        // Four frames for the first interrupt, so that all frames are written.
        self.set_irq_frame_count(4)?;
        self.channel.regs().write(S2MM_STATUS, FRAME_COUNT_IRQ)?;
        self.channel.wait_for("start", || self.channel.slots.running())?;
        self.channel.slots.reload()?;
        self.set_desired_frame(1)
    }

    /// Stops the channel, frees its frames and unties any output.
    pub fn stop(&mut self) -> Result<()> {
        self.tie(None)?;
        self.channel.regs().write(S2MM_CONTROL, 0x0001_1080)?;
        self.channel.wait_for("stop", || Ok(!self.channel.slots.running()?))?;
        self.channel.clear_frames(None)
    }

    /// Stops the channel and resets the engine.
    pub fn reset(&mut self) -> Result<()> {
        self.stop()?;
        self.channel.regs().write(S2MM_CONTROL, 0x0001_1084)?;
        let regs = self.channel.regs();
        self.channel.wait_for("reset", || Ok(regs.read(S2MM_CONTROL)? & SOFT_RESET == 0))
    }

    /// Returns the last complete frame, waiting for one if needed.
    ///
    /// One frame is kept, so the first frame after a pause can be old.
    pub fn read_frame(&mut self) -> Result<Frame> {
        if !self.running()? {
            return Err(self.channel.error("DMA channel not started"));
        }
        self.channel.wait_for_frame()?;
        if self.channel.regs().read(S2MM_STATUS)? & SPURIOUS_ERRORS != 0 {
            self.channel.regs().write(S2MM_STATUS, SPURIOUS_ERRORS)?;
        }
        self.set_irq_frame_count(1)?;
        let next = self.channel.new_frame()?;
        let previous = (self.active_frame()? + 2) % self.channel.frames.len();
        let Some(captured) = self.channel.frames[previous].take() else {
            return Err(self.channel.error("DMA channel not started by this driver"));
        };
        self.channel.set_frame(previous, Some(next), self.sink.as_ref())?;
        memory::barrier();
        Ok(captured)
    }

    /// Shows the input on `output` without the processor handling each frame.
    ///
    /// Only one output can be tied. The tie ends with `tie(None)`, when this channel stops, or when a
    /// frame is written to the output.
    pub fn tie(&mut self, output: Option<&mut Mm2sChannel>) -> Result<()> {
        if let Some(link) = self.sink.take() {
            untie(&link)?;
        }
        let Some(output) = output else {
            return Ok(());
        };
        if output.channel.frames.len() < self.channel.frames.len() {
            return Err(self.channel.error("the output has fewer frame stores than the input"));
        }
        // PYNQ would leave an earlier input writing into the output too.
        if let Some(old) = output.source.take() {
            lock(&old).take();
        }
        let sink = output.channel.slots.clone();
        for (index, frame) in self.channel.frames.iter().enumerate() {
            let address = match frame {
                Some(frame) => self.channel.address(frame)?,
                None => 0,
            };
            sink.set_address(index, address)?;
            sink.reload()?;
            output.channel.frames[index] = None;
        }
        sink.reload()?;
        set_parked_mm2s(&sink.regs, false)?;
        output.set_frame_delay(1)?;
        let link: Link = Arc::new(Mutex::new(Some(sink)));
        self.sink = Some(link.clone());
        output.source = Some(link);
        Ok(())
    }
}

impl Drop for S2mmChannel {
    fn drop(&mut self) {
        // Only a channel that this driver gave frames to is stopped.
        if self.channel.frames.iter().any(Option::is_some) && self.stop().is_err() {
            self.channel.leak_frames();
        }
    }
}

/// The channel from memory to a video output. It repeats the last frame written to it.
///
/// Dropping it stops the channel.
#[derive(Debug)]
pub struct Mm2sChannel {
    channel: Channel,
    source: Option<Link>,
}

impl Mm2sChannel {
    /// Where frames are allocated. Without this, [`Memory::open`] is used.
    pub fn set_memory(&mut self, memory: Memory) {
        self.channel.memory = Some(memory);
    }

    /// The video mode, if one has been set.
    pub fn mode(&self) -> Option<VideoMode> {
        self.channel.mode
    }

    /// Sets the video mode. A running channel is stopped first.
    pub fn set_mode(&mut self, mode: VideoMode) -> Result<()> {
        if self.running()? {
            self.stop()?;
        }
        self.channel.set_mode(mode);
        Ok(())
    }

    /// Whether the channel is running.
    pub fn running(&self) -> Result<bool> {
        self.channel.slots.running()
    }

    /// Whether the channel stays on one frame instead of going round all of them.
    pub fn parked(&self) -> Result<bool> {
        Ok(self.channel.regs().read(MM2S_CONTROL)? & CIRCULAR == 0)
    }

    /// Parks the channel on the active frame, or lets it go round the frames.
    pub fn set_parked(&mut self, parked: bool) -> Result<()> {
        set_parked_mm2s(self.channel.regs(), parked)
    }

    /// How many frames the output is behind the input it is tied to.
    pub fn frame_delay(&self) -> Result<u8> {
        Ok((self.channel.regs().read(MM2S_STRIDE)? >> 24) as u8)
    }

    /// Sets the frame delay.
    pub fn set_frame_delay(&mut self, delay: u8) -> Result<()> {
        let register = self.channel.regs().read(MM2S_STRIDE)? & 0xFFFF;
        self.channel.regs().write(MM2S_STRIDE, register | u32::from(delay) << 24)
    }

    /// The index of the frame the engine is working on. Clears error bits.
    pub fn active_frame(&mut self) -> Result<usize> {
        Ok(active_mm2s(self.channel.regs())? as usize)
    }

    /// The index of the next frame the engine will work on.
    pub fn desired_frame(&self) -> Result<usize> {
        Ok((self.channel.regs().read(PARK_POINTER)? & 0x1F) as usize)
    }

    /// Sets the index of the next frame.
    pub fn set_desired_frame(&mut self, index: usize) -> Result<()> {
        if index >= self.channel.frames.len() {
            return Err(self.channel.error("invalid frame index"));
        }
        let pointer = self.channel.regs().read(PARK_POINTER)? & !0x1F;
        self.channel.regs().write(PARK_POINTER, pointer | index as u32)
    }

    /// Starts the channel with a frame of undefined contents. The mode must be set. A running channel
    /// is restarted.
    pub fn start(&mut self) -> Result<()> {
        let mode = self.channel.mode_to_start()?;
        if self.running()? && self.channel.cache.is_some() {
            self.stop()?;
        }
        self.channel.new_cache(mode)?;
        let frame = self.channel.new_frame()?;
        self.channel.set_frame(0, Some(frame), None)?;
        self.channel.regs().write(MM2S_HSIZE, mode.line_bytes())?;
        // Only the frame delay is kept from the old value, as in PYNQ.
        let register = self.channel.regs().read(MM2S_STRIDE)? & (0xF << 24);
        self.channel.regs().write(MM2S_STRIDE, register | mode.stride)?;
        self.channel.slots.reload()?;
        self.channel.regs().write(MM2S_CONTROL, 0x0001_1089)?;
        self.channel.wait_for("start", || self.channel.slots.running())?;
        self.channel.slots.reload()?;
        self.set_desired_frame(0)
    }

    /// Stops the channel and frees its frames.
    pub fn stop(&mut self) -> Result<()> {
        self.channel.regs().write(MM2S_CONTROL, 0x0001_1080)?;
        self.channel.wait_for("stop", || Ok(!self.channel.slots.running()?))?;
        self.channel.clear_frames(None)
    }

    /// Stops the channel and resets the engine.
    pub fn reset(&mut self) -> Result<()> {
        self.stop()?;
        self.channel.regs().write(MM2S_CONTROL, 0x0001_1084)?;
        let regs = self.channel.regs();
        self.channel.wait_for("reset", || Ok(regs.read(MM2S_CONTROL)? & SOFT_RESET == 0))
    }

    /// A frame of the right size for the mode, with undefined contents. The channel must be started.
    pub fn new_frame(&self) -> Result<Frame> {
        self.channel.new_frame()
    }

    /// Shows `frame` next, waiting if a frame is already scheduled. Unties the input.
    pub fn write_frame(&mut self, frame: Frame) -> Result<()> {
        if !self.running()? {
            return Err(self.channel.error("DMA channel not started"));
        }
        self.check_size(&frame)?;
        self.channel.wait_for_frame()?;
        if let Some(link) = self.source.take() {
            untie(&link)?;
        }
        let next = (self.desired_frame()? + 1) % self.channel.frames.len();
        self.channel.set_frame(next, Some(frame), None)?;
        self.set_desired_frame(next)
    }

    /// Puts `frame` in the current slot without waiting and without taking it.
    ///
    /// The engine reads the frame for as long as the slot is not replaced, so keep it until then.
    /// [`Mm2sChannel::write_frame`] is normally the better choice.
    pub fn set_frame(&mut self, frame: &Frame) -> Result<()> {
        self.check_size(frame)?;
        let index = self.desired_frame()?;
        if index >= self.channel.frames.len() {
            return Err(self.channel.error("invalid frame index"));
        }
        let address = self.channel.address(frame)?;
        memory::barrier();
        self.channel.slots.set_address(index, address)?;
        self.channel.frames[index] = None;
        self.channel.slots.reload()
    }

    fn check_size(&self, frame: &Frame) -> Result<()> {
        match self.channel.mode {
            Some(mode) if frame.len() >= mode.stride as usize * mode.height as usize => Ok(()),
            _ => Err(self.channel.error("the frame is too small for the video mode")),
        }
    }
}

impl Drop for Mm2sChannel {
    fn drop(&mut self) {
        // An input that is tied to this output must stop writing its registers.
        if let Some(link) = self.source.take() {
            lock(&link).take();
        }
        if self.channel.frames.iter().any(Option::is_some) && self.stop().is_err() {
            self.channel.leak_frames();
        }
    }
}

/// Driver for an AXI video DMA engine.
#[derive(Debug)]
pub struct AxiVdma {
    /// The channel into memory, if the engine has one.
    pub read_channel: Option<S2mmChannel>,
    /// The channel out of memory, if the engine has one.
    pub write_channel: Option<Mm2sChannel>,
}

impl Driver for AxiVdma {
    const BINDS: &'static [&'static str] = &["xilinx.com:ip:axi_vdma:6.2", "xilinx.com:ip:axi_vdma:6.3"];

    fn new(ip: Ip) -> Result<Self> {
        let p = &ip.module().parameters;
        let (mut s2mm, mut mm2s, mut count) = (true, true, 4);
        if p.contains("C_NUM_FSTORES") {
            s2mm = p.int("C_INCLUDE_S2MM")? == 1;
            mm2s = p.int("C_INCLUDE_MM2S")? == 1;
            count = p.int("C_NUM_FSTORES")? as usize;
            if (s2mm && p.int("C_M_AXI_S2MM_ADDR_WIDTH")? > 32)
                || (mm2s && p.int("C_M_AXI_MM2S_ADDR_WIDTH")? > 32)
            {
                return Err(Error::Unsupported("the VDMA driver only supports 32-bit addresses".into()));
            }
        }
        if !(1..=16).contains(&count) {
            return Err(Error::Unsupported(format!("a VDMA with {count} frame stores")));
        }
        let regs = ip.mmio("S_AXI_LITE")?;
        let ip = Arc::new(ip);
        Ok(Self {
            read_channel: s2mm
                .then(|| S2mmChannel { channel: Channel::new(&ip, regs.clone(), count, true), sink: None }),
            write_channel: mm2s.then(|| Mm2sChannel {
                channel: Channel::new(&ip, regs.clone(), count, false),
                source: None,
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Design, Overlay};

    #[test]
    fn frames_move_between_program_and_engine() {
        let overlay = Overlay::simulated(crate::drivers::video::tests::DESIGN.parse::<Design>().unwrap());
        let regs = overlay.map(&overlay.design().module("vdma").unwrap().segments[0]).unwrap();
        let mut vdma: AxiVdma = overlay.ip("vdma").unwrap();
        let (input, output) = (vdma.read_channel.as_mut().unwrap(), vdma.write_channel.as_mut().unwrap());
        input.set_memory(Memory::simulated());
        output.set_memory(Memory::simulated());

        // Registers start at zero, which means running.
        regs.write(MM2S_STATUS, HALTED).unwrap();
        assert!(output.start().is_err());
        output.set_mode(VideoMode::new(64, 4, 24)).unwrap();
        regs.write(MM2S_STATUS, 0).unwrap();
        output.start().unwrap();
        assert_eq!((regs.read(MM2S_HSIZE).unwrap(), regs.read(MM2S_STRIDE).unwrap()), (192, 192));
        assert_eq!(regs.read(MM2S_VSIZE).unwrap(), 4);
        assert_eq!(regs.read(MM2S_CONTROL).unwrap(), 0x0001_1089);

        regs.write(MM2S_STATUS, FRAME_COUNT_IRQ).unwrap();
        let frame = output.new_frame().unwrap();
        let address = frame.phys_addr() as u32;
        assert_eq!(frame.len(), 192 * 4);
        output.write_frame(frame).unwrap();
        assert_eq!(output.desired_frame().unwrap(), 1);
        assert_eq!(regs.read(MM2S_ADDRESSES + 4).unwrap(), address);

        input.set_mode(VideoMode::new(64, 4, 24)).unwrap_err();
        regs.write(S2MM_STATUS, HALTED).unwrap();
        input.set_mode(VideoMode::new(64, 4, 24)).unwrap();
        regs.write(S2MM_STATUS, 0).unwrap();
        input.start().unwrap();
        input.tie(Some(output)).unwrap();
        assert!(!output.parked().unwrap());
        assert_eq!(regs.read(MM2S_ADDRESSES).unwrap(), regs.read(S2MM_ADDRESSES).unwrap());

        regs.write(S2MM_STATUS, FRAME_COUNT_IRQ).unwrap();
        let slot = regs.read(S2MM_ADDRESSES + 8).unwrap();
        let captured = input.read_frame().unwrap();
        assert_eq!(captured.phys_addr() as u32, slot);
        assert_eq!(regs.read(MM2S_ADDRESSES + 8).unwrap(), regs.read(S2MM_ADDRESSES + 8).unwrap());
        assert_ne!(regs.read(S2MM_ADDRESSES + 8).unwrap(), slot);

        regs.write(MM2S_STATUS, FRAME_COUNT_IRQ).unwrap();
        output.write_frame(captured).unwrap();
        assert!(output.parked().unwrap());

        regs.write(MM2S_STATUS, HALTED).unwrap();
        regs.write(S2MM_STATUS, HALTED).unwrap();
    }
}
