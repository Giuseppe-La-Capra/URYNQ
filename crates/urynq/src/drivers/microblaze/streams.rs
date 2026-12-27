//! Byte streams between the processing system and a MicroBlaze, as in
//! `pynq.lib.pynqmicroblaze.streams`.
//!
//! Each direction is a ring buffer in the shared memory: a write position, a read position, and then
//! the data. One side only moves the write position, and the other only the read position.

use crate::{Mmio, Result};

use super::Microblaze;

/// What to add to an address in memory to make it an address for the MicroBlaze.
pub const PTR_OFFSET: u32 = 0x8000_0000;
/// Where in the shared memory the stream from the processing system starts.
pub const WRITE_OFFSET: usize = 0xF000;
/// Where in the shared memory the stream to the processing system starts.
pub const READ_OFFSET: usize = 0xF400;
/// The size of each of the two, the positions included.
pub const CHANNEL_SIZE: usize = 0x400;

/// One direction of a stream: PYNQ's `SimpleMBChannel`.
#[derive(Debug)]
pub struct Channel {
    /// The positions, followed by the data.
    memory: Mmio,
}

impl Channel {
    /// A ring buffer of `length` bytes at `offset` in `memory`, of which 8 hold the positions.
    pub fn new(memory: &Mmio, offset: usize, length: usize) -> Result<Self> {
        let length = length.max(12) & !3;
        Ok(Self { memory: memory.window(offset, length)? })
    }

    /// The number of bytes of data the buffer holds; one of them is always left empty.
    fn size(&self) -> usize {
        self.memory.len() - 8
    }

    /// Reads a position until it gives the same value twice.
    fn position(&self, index: usize) -> Result<usize> {
        let mut last = self.memory.read(index * 4)?;
        loop {
            let value = self.memory.read(index * 4)?;
            if value == last {
                return Ok(value as usize % self.size());
            }
            last = value;
        }
    }

    /// The number of bytes waiting to be read.
    pub fn bytes_available(&self) -> Result<usize> {
        let (written, read) = (self.position(0)?, self.position(1)?);
        Ok((written + self.size() - read) % self.size())
    }

    /// The number of bytes that can be written now.
    pub fn buffer_space(&self) -> Result<usize> {
        let (written, read) = (self.position(0)?, self.position(1)?);
        Ok((read + 2 * self.size() - written - 1) % self.size())
    }

    /// Writes as much of `bytes` as fits, and returns how many bytes that was.
    pub fn write(&self, bytes: &[u8]) -> Result<usize> {
        let written = self.position(0)?;
        let count = bytes.len().min(self.buffer_space()?);
        for (i, &byte) in bytes[..count].iter().enumerate() {
            let at = (written + i) % self.size();
            let offset = 8 + (at & !3);
            let mut word = self.memory.read(offset)?.to_le_bytes();
            word[at % 4] = byte;
            self.memory.write(offset, u32::from_le_bytes(word))?;
        }
        self.memory.write(0, ((written + count) % self.size()) as u32)?;
        Ok(count)
    }

    /// Reads what is waiting, but at most `max` bytes. Does not block.
    pub fn read_up_to(&self, max: usize) -> Result<Vec<u8>> {
        let read = self.position(1)?;
        let count = max.min(self.bytes_available()?);
        let mut bytes = Vec::with_capacity(count);
        for i in 0..count {
            let at = (read + i) % self.size();
            bytes.push(self.memory.read(8 + (at & !3))?.to_le_bytes()[at % 4]);
        }
        if count > 0 {
            self.memory.write(4, ((read + count) % self.size()) as u32)?;
        }
        Ok(bytes)
    }

    /// Reads exactly `count` bytes, spinning until they have arrived.
    pub fn read(&self, count: usize) -> Result<Vec<u8>> {
        let mut bytes = self.read_up_to(count)?;
        while bytes.len() < count {
            std::hint::spin_loop();
            bytes.extend(self.read_up_to(count - bytes.len())?);
        }
        Ok(bytes)
    }
}

/// A stream in both directions: PYNQ's `SimpleMBStream` and `InterruptMBStream`.
///
/// Numbers are sent in little-endian order. Like [`Channel::write`], the `write_` methods return the
/// number of bytes that fitted. The `read_` methods block until the whole value has arrived.
#[derive(Debug)]
pub struct MbStream {
    /// From the MicroBlaze.
    pub read_channel: Channel,
    /// To the MicroBlaze.
    pub write_channel: Channel,
}

macro_rules! numbers {
    ($($type:ident: $write:ident, $read:ident;)*) => {$(
        #[doc = concat!("Writes a `", stringify!($type), "`.")]
        pub fn $write(&self, value: $type) -> Result<usize> {
            self.write(&value.to_le_bytes())
        }

        #[doc = concat!("Reads a `", stringify!($type), "`.")]
        pub fn $read(&self) -> Result<$type> {
            let mut bytes = [0; std::mem::size_of::<$type>()];
            bytes.copy_from_slice(&self.read(std::mem::size_of::<$type>())?);
            Ok($type::from_le_bytes(bytes))
        }
    )*};
}

impl MbStream {
    /// The stream at PYNQ's usual places in the memory of `microblaze`.
    pub fn new(microblaze: &Microblaze) -> Result<Self> {
        Self::with_offsets(microblaze.mmio(), READ_OFFSET, WRITE_OFFSET)
    }

    /// A stream whose two buffers start at these offsets of `memory`.
    pub fn with_offsets(memory: &Mmio, read_offset: usize, write_offset: usize) -> Result<Self> {
        Ok(Self {
            read_channel: Channel::new(memory, read_offset, CHANNEL_SIZE)?,
            write_channel: Channel::new(memory, write_offset, CHANNEL_SIZE)?,
        })
    }

    /// Writes as much as fits. See [`Channel::write`].
    pub fn write(&self, bytes: &[u8]) -> Result<usize> {
        self.write_channel.write(bytes)
    }

    /// Reads exactly `count` bytes. See [`Channel::read`].
    pub fn read(&self, count: usize) -> Result<Vec<u8>> {
        self.read_channel.read(count)
    }

    /// Reads what is waiting, without blocking.
    pub fn read_available(&self) -> Result<Vec<u8>> {
        self.read_channel.read_up_to(usize::MAX)
    }

    /// The number of bytes waiting to be read.
    pub fn bytes_available(&self) -> Result<usize> {
        self.read_channel.bytes_available()
    }

    /// The number of bytes that can be written now.
    pub fn buffer_space(&self) -> Result<usize> {
        self.write_channel.buffer_space()
    }

    numbers! {
        u8: write_u8, read_u8;
        i16: write_i16, read_i16;
        u16: write_u16, read_u16;
        i32: write_i32, read_i32;
        u32: write_u32, read_u32;
        f32: write_f32, read_f32;
    }

    /// Writes a length as `u16`, followed by the bytes.
    pub fn write_string(&self, bytes: &[u8]) -> Result<usize> {
        let length = u16::try_from(bytes.len())
            .map_err(|_| crate::Error::Unsupported("strings over 65535 bytes".into()))?;
        self.write(&[&length.to_le_bytes(), bytes].concat())
    }

    /// Reads a string written with its length in front.
    pub fn read_string(&self) -> Result<Vec<u8>> {
        let length = self.read_u16()?;
        self.read(length.into())
    }

    /// Writes an address of memory. With `adjust`, it is changed into one the MicroBlaze can use.
    pub fn write_address(&self, address: u32, adjust: bool) -> Result<usize> {
        self.write_u32(if adjust { address | PTR_OFFSET } else { address })
    }

    /// Blocks until there is something to read, sleeping until the interrupt of `microblaze`.
    pub fn wait_for_data(&self, microblaze: &Microblaze) -> Result<()> {
        while self.bytes_available()? == 0 {
            microblaze.wait_interrupt()?;
            microblaze.clear_interrupt()?;
        }
        Ok(())
    }

    /// Like [`MbStream::read_available`], but if there is nothing, waits for the interrupt of
    /// `microblaze` until there is: PYNQ's `read_async`.
    pub fn read_on_interrupt(&self, microblaze: &Microblaze) -> Result<Vec<u8>> {
        let mut bytes = self.read_available()?;
        while bytes.is_empty() {
            microblaze.wait_interrupt()?;
            bytes = self.read_available()?;
            microblaze.clear_interrupt()?;
        }
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_around_and_stops_when_full() {
        let memory = Mmio::anonymous(64).unwrap();
        // 8 bytes of data, of which 7 can be used.
        let channel = Channel::new(&memory, 16, 16).unwrap();
        assert_eq!(channel.write(&[1, 2, 3, 4, 5]).unwrap(), 5);
        assert_eq!(channel.read(5).unwrap(), [1, 2, 3, 4, 5]);
        assert_eq!(channel.write(&[6, 7, 8, 9, 10, 11, 12, 13]).unwrap(), 7);
        assert_eq!((channel.bytes_available().unwrap(), channel.buffer_space().unwrap()), (7, 0));
        assert_eq!(channel.read_up_to(usize::MAX).unwrap(), [6, 7, 8, 9, 10, 11, 12]);
        assert_eq!(memory.read(16).unwrap(), 4);
    }

    #[test]
    fn typed_values() {
        let memory = Mmio::anonymous(0x1_0000).unwrap();
        let stream = MbStream::with_offsets(&memory, 0, 0).unwrap();
        stream.write_i16(-2).unwrap();
        stream.write_string(b"hi").unwrap();
        stream.write_f32(1.5).unwrap();
        assert_eq!(stream.read_i16().unwrap(), -2);
        assert_eq!(stream.read_string().unwrap(), b"hi");
        assert_eq!(stream.read_f32().unwrap(), 1.5);
    }
}
