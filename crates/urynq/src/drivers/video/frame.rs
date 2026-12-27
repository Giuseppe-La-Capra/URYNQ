//! Frame buffers, and the cache that reuses them.

use std::{
    ops::{Deref, DerefMut},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use super::VideoMode;
use crate::{Buffer, Error, Memory, Result};

/// How many unused buffers are kept, as in PYNQ.
const CAPACITY: usize = 5;

type Free = Arc<Mutex<Vec<Buffer<u8>>>>;

/// A video frame in physically contiguous memory, which can be used as a slice of bytes.
///
/// Dropping a frame gives its buffer back for the next frame of the same channel.
#[derive(Debug)]
pub struct Frame {
    /// Only empty while the frame is being dropped.
    buffer: Option<Buffer<u8>>,
    free: Free,
    mode: VideoMode,
}

impl Frame {
    /// The mode the frame was made for.
    pub fn mode(&self) -> VideoMode {
        self.mode
    }

    /// Width in pixels.
    pub fn width(&self) -> u32 {
        self.mode.width
    }

    /// Height in lines.
    pub fn height(&self) -> u32 {
        self.mode.height
    }

    /// Distance between the starts of two lines, in bytes.
    pub fn stride(&self) -> u32 {
        self.mode.stride
    }

    /// The pixels of line `y`, without the padding up to the stride.
    pub fn row(&self, y: u32) -> Option<&[u8]> {
        let start = (y as usize).checked_mul(self.mode.stride as usize)?;
        (y < self.mode.height).then(|| &self[start..start + self.mode.line_bytes() as usize])
    }

    /// Like [`Frame::row`], for writing.
    pub fn row_mut(&mut self, y: u32) -> Option<&mut [u8]> {
        let start = (y as usize).checked_mul(self.mode.stride as usize)?;
        let len = self.mode.line_bytes() as usize;
        (y < self.mode.height).then(|| &mut self[start..start + len])
    }

    /// Physical address of the first pixel.
    pub fn phys_addr(&self) -> u64 {
        self.buffer.as_ref().map_or(0, Buffer::phys_addr)
    }

    /// Never frees the buffer, for when hardware may still write to it.
    pub(crate) fn leak(mut self) {
        std::mem::forget(self.buffer.take());
    }
}

impl Deref for Frame {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        self.buffer.as_deref().unwrap_or_default()
    }
}

impl DerefMut for Frame {
    fn deref_mut(&mut self) -> &mut [u8] {
        self.buffer.as_deref_mut().unwrap_or_default()
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        if let Some(buffer) = self.buffer.take() {
            let mut free = lock(&self.free);
            if free.len() < CAPACITY {
                free.push(buffer);
            }
        }
    }
}

/// Makes the frames of one mode, reusing the buffers of dropped ones.
#[derive(Debug)]
pub(crate) struct FrameCache {
    free: Free,
    mode: VideoMode,
    memory: Memory,
}

impl FrameCache {
    pub(crate) fn new(mode: VideoMode, memory: Memory) -> Result<Self> {
        if mode.width == 0 || mode.height == 0 || mode.stride < mode.line_bytes() {
            return Err(Error::Unsupported(format!(
                "a frame with stride {} for {mode}: the size must not be zero and a line must fit",
                mode.stride
            )));
        }
        Ok(Self { free: Free::default(), mode, memory })
    }

    /// A frame with undefined contents.
    pub(crate) fn frame(&self) -> Result<Frame> {
        let buffer = lock(&self.free).pop();
        let buffer = match buffer {
            Some(buffer) => buffer,
            // PYNQ allocates the pixels only. With a wider stride the engine would go past the end.
            None => {
                self.memory.alloc((self.mode.stride as usize).saturating_mul(self.mode.height as usize))?
            }
        };
        Ok(Frame { buffer: Some(buffer), free: self.free.clone(), mode: self.mode })
    }

    pub(crate) fn clear(&self) {
        lock(&self.free).clear();
    }
}

fn lock(free: &Free) -> MutexGuard<'_, Vec<Buffer<u8>>> {
    free.lock().unwrap_or_else(PoisonError::into_inner)
}
