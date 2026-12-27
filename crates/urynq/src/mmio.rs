//! Access to memory-mapped registers and memories.
//!
//! An [`Mmio`] is a window onto physical memory. Its own accessors check every call. For code that
//! touches the same register repeatedly, take a [`Reg`] or [`Field`] first: they are checked when
//! created, and cannot fail afterwards.
//!
//! # Ordering
//!
//! Every access happens exactly once and in program order relative to other accesses made through this
//! module by the same thread. Nothing here orders register accesses against *ordinary* memory, such as a
//! DMA buffer, or waits for a write to reach the device; reading a register back does the latter.
//!
//! # Sharing
//!
//! Handles can be shared between threads, and single reads and writes are never torn. Read-modify-write
//! operations ([`Reg::modify`], [`Field::write`]) are not atomic: if two threads update the same
//! register this way, one update can be lost.

use std::{fs::OpenOptions, io, os::fd::AsRawFd, os::unix::fs::OpenOptionsExt, ptr, sync::Arc};

use crate::{Error, Result};

/// An owned `mmap` region, unmapped when the last handle to it goes away.
#[derive(Debug)]
pub(crate) struct Mapping {
    base: *mut u8,
    len: usize,
}

// SAFETY: the region is valid from any thread until `Mapping` is dropped, and is only accessed
// through raw volatile operations.
unsafe impl Send for Mapping {}
unsafe impl Sync for Mapping {}

impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: `base` and `len` come from the successful `mmap` in `Mapping::new`.
        unsafe { libc::munmap(self.base.cast(), self.len) };
    }
}

impl Mapping {
    pub(crate) fn new(len: usize, flags: libc::c_int, fd: libc::c_int, offset: u64) -> io::Result<Self> {
        let offset = libc::off64_t::try_from(offset)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "address is too large"))?;
        // SAFETY: a new mapping at an address chosen by the kernel cannot affect existing memory.
        let base = unsafe {
            libc::mmap64(ptr::null_mut(), len, libc::PROT_READ | libc::PROT_WRITE, flags, fd, offset)
        };
        if base == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { base: base.cast(), len })
    }

    /// Zeroed memory that is only set aside once it is used.
    pub(crate) fn anonymous(len: usize) -> io::Result<Self> {
        Self::new(len, libc::MAP_PRIVATE | libc::MAP_ANONYMOUS | libc::MAP_NORESERVE, -1, 0)
    }

    pub(crate) fn base(&self) -> *mut u8 {
        self.base
    }
}

/// A window onto device registers or memory.
///
/// Cloning is cheap, and all clones and sub-windows refer to the same memory.
#[derive(Clone, Debug)]
pub struct Mmio {
    mapping: Arc<Mapping>,
    /// Offset of this window in `mapping`; always a multiple of four.
    start: usize,
    len: usize,
    phys: u64,
}

impl Mmio {
    /// Maps `len` bytes of physical memory starting at `phys`, using `/dev/mem`.
    ///
    /// # Safety
    ///
    /// The range must belong to a device that is present and clocked for as long as the window or
    /// anything derived from it is in use. Accessing an address no device answers can hang the whole
    /// system, and mapping memory that the kernel or another program uses breaks their memory safety.
    pub unsafe fn map(phys: u64, len: usize) -> Result<Self> {
        if phys % 4 != 0 {
            return Err(Error::Unaligned(phys));
        }
        let fail = |source| Error::Map { phys, len, source };
        // SAFETY: `sysconf` has no preconditions.
        let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as u64;
        let start = (phys % page) as usize;
        let map_len = start
            .checked_add(len)
            .ok_or_else(|| fail(io::Error::new(io::ErrorKind::InvalidInput, "window is too large")))?;
        // O_SYNC is what makes the kernel map the range as uncached device memory.
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_SYNC)
            .open("/dev/mem")
            .map_err(fail)?;
        let mapping =
            Mapping::new(map_len, libc::MAP_SHARED, file.as_raw_fd(), phys - start as u64).map_err(fail)?;
        Ok(Self { mapping: Arc::new(mapping), start, len, phys })
    }

    /// Creates a zeroed window backed by ordinary memory, for running driver code without hardware.
    pub fn anonymous(len: usize) -> Result<Self> {
        Self::simulated(0, len)
    }

    /// Like [`Mmio::anonymous`], but claims to be at `phys`.
    pub(crate) fn simulated(phys: u64, len: usize) -> Result<Self> {
        let mapping = Mapping::anonymous(len).map_err(|source| Error::Map { phys, len, source })?;
        Ok(Self { mapping: Arc::new(mapping), start: 0, len, phys })
    }

    /// Size of the window in bytes.
    #[allow(clippy::len_without_is_empty)]
    pub fn len(&self) -> usize {
        self.len
    }

    /// Physical address of the start of the window; zero-based for [`Mmio::anonymous`].
    pub fn phys_addr(&self) -> u64 {
        self.phys
    }

    /// Returns a smaller window, `len` bytes long, starting at `offset`.
    pub fn window(&self, offset: usize, len: usize) -> Result<Self> {
        self.check(offset, len)?;
        Ok(Self {
            mapping: Arc::clone(&self.mapping),
            start: self.start + offset,
            len,
            phys: self.phys + offset as u64,
        })
    }

    /// Returns a handle to the 32-bit register at `offset`.
    pub fn reg(&self, offset: usize) -> Result<Reg> {
        let ptr = self.words(offset, 1)?;
        Ok(Reg { ptr, _mapping: Arc::clone(&self.mapping) })
    }

    /// Reads the 32-bit word at `offset`.
    #[inline]
    pub fn read(&self, offset: usize) -> Result<u32> {
        let ptr = self.words(offset, 1)?;
        // SAFETY: `words` checked bounds and alignment, and `self` keeps the mapping alive.
        Ok(unsafe { ptr.read_volatile() })
    }

    /// Writes the 32-bit word at `offset`.
    #[inline]
    pub fn write(&self, offset: usize, value: u32) -> Result<()> {
        let ptr = self.words(offset, 1)?;
        // SAFETY: as in `read`.
        unsafe { ptr.write_volatile(value) };
        Ok(())
    }

    /// Reads consecutive words starting at `offset`, in ascending order, until `out` is full.
    pub fn read_words(&self, offset: usize, out: &mut [u32]) -> Result<()> {
        let ptr = self.words(offset, out.len())?;
        for (i, word) in out.iter_mut().enumerate() {
            // SAFETY: `words` checked the whole range.
            *word = unsafe { ptr.add(i).read_volatile() };
        }
        Ok(())
    }

    /// Writes consecutive words starting at `offset`, in ascending order.
    ///
    /// Nothing is written if the words do not all fit.
    pub fn write_words(&self, offset: usize, words: &[u32]) -> Result<()> {
        let ptr = self.words(offset, words.len())?;
        for (i, &word) in words.iter().enumerate() {
            // SAFETY: `words` checked the whole range.
            unsafe { ptr.add(i).write_volatile(word) };
        }
        Ok(())
    }

    /// Writes `value` to `count` consecutive words starting at `offset`, in ascending order.
    pub fn fill(&self, offset: usize, count: usize, value: u32) -> Result<()> {
        let ptr = self.words(offset, count)?;
        for i in 0..count {
            // SAFETY: `words` checked the whole range.
            unsafe { ptr.add(i).write_volatile(value) };
        }
        Ok(())
    }

    #[inline]
    fn check(&self, offset: usize, len: usize) -> Result<()> {
        if offset % 4 != 0 {
            return Err(Error::Unaligned(offset as u64));
        }
        match offset.checked_add(len) {
            Some(end) if end <= self.len => Ok(()),
            _ => Err(Error::OutOfBounds { offset, len, window: self.len }),
        }
    }

    /// Checks that `count` words at `offset` are inside the window and returns a pointer to them.
    #[inline]
    fn words(&self, offset: usize, count: usize) -> Result<*mut u32> {
        self.check(offset, count.saturating_mul(4))?;
        // SAFETY: the range was just checked to be inside the window, which is inside the mapping.
        // The result is aligned: mappings start on a page, and `start` and `offset` are multiples of 4.
        Ok(unsafe { self.mapping.base.add(self.start + offset) }.cast())
    }
}

/// A 32-bit register, checked once so that using it is a single load or store.
#[derive(Clone, Debug)]
pub struct Reg {
    ptr: *mut u32,
    _mapping: Arc<Mapping>,
}

// SAFETY: see `Mapping`; `ptr` points into the mapping that `_mapping` keeps alive.
unsafe impl Send for Reg {}
unsafe impl Sync for Reg {}

impl Reg {
    /// The address of the register in this process, for code in other languages.
    #[cfg(any(feature = "rfdc", feature = "hdmi"))]
    pub(crate) fn as_ptr(&self) -> *mut u32 {
        self.ptr
    }

    /// Reads the register.
    #[inline(always)]
    pub fn read(&self) -> u32 {
        // SAFETY: `Mmio::reg` checked the pointer, and `_mapping` keeps it valid.
        unsafe { self.ptr.read_volatile() }
    }

    /// Writes the register.
    #[inline(always)]
    pub fn write(&self, value: u32) {
        // SAFETY: as in `read`.
        unsafe { self.ptr.write_volatile(value) }
    }

    /// Reads the register, applies `f` and writes the result back. Not atomic.
    ///
    /// Take care with registers where writing back what was read has an effect, such as interrupt
    /// flags that are cleared by writing 1.
    #[inline(always)]
    pub fn modify(&self, f: impl FnOnce(u32) -> u32) {
        self.write(f(self.read()));
    }

    /// Returns a handle to `width` bits of this register, the lowest being bit `offset`.
    pub fn field(&self, offset: u32, width: u32) -> Result<Field> {
        if width == 0 || offset.checked_add(width).is_none_or(|end| end > 32) {
            return Err(Error::BitRange { offset, width });
        }
        Ok(Field { reg: self.clone(), shift: offset, max: u32::MAX >> (32 - width) })
    }
}

/// A group of adjacent bits in a [`Reg`].
#[derive(Clone, Debug)]
pub struct Field {
    reg: Reg,
    shift: u32,
    max: u32,
}

impl Field {
    /// Reads the field, shifted down to bit 0.
    #[inline(always)]
    pub fn read(&self) -> u32 {
        (self.reg.read() >> self.shift) & self.max
    }

    /// Replaces the field and keeps the other bits, using [`Reg::modify`]. Excess bits are dropped.
    #[inline(always)]
    pub fn write(&self, value: u32) {
        self.reg.modify(|old| self.insert(old, value));
    }

    /// Returns `word` with this field replaced, so that several fields can go out in one write.
    #[inline(always)]
    pub fn insert(&self, word: u32, value: u32) -> u32 {
        (word & !(self.max << self.shift)) | ((value & self.max) << self.shift)
    }

    /// The largest value the field can hold.
    pub fn max(&self) -> u32 {
        self.max
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_and_alignment() {
        let m = Mmio::anonymous(64).unwrap();
        m.write(60, 7).unwrap();
        assert_eq!(m.read(60).unwrap(), 7);
        assert!(matches!(m.read(64), Err(Error::OutOfBounds { offset: 64, len: 4, window: 64 })));
        assert!(matches!(m.write(2, 0), Err(Error::Unaligned(2))));
        assert!(m.reg(usize::MAX - 3).is_err());
        assert!(m.fill(0, usize::MAX, 0).is_err());
    }

    #[test]
    fn bulk_writes_are_all_or_nothing() {
        let m = Mmio::anonymous(16).unwrap();
        assert!(m.write_words(8, &[1, 2, 3]).is_err());
        let mut out = [9; 4];
        m.read_words(0, &mut out).unwrap();
        assert_eq!(out, [0; 4]);
        m.write_words(4, &[1, 2, 3]).unwrap();
        m.read_words(0, &mut out).unwrap();
        assert_eq!(out, [0, 1, 2, 3]);
    }

    #[test]
    fn windows_share_memory_and_outlive_their_parent() {
        let m = Mmio::anonymous(64).unwrap();
        let w = m.window(16, 16).unwrap().window(4, 8).unwrap();
        assert_eq!((w.phys_addr(), w.len()), (20, 8));
        assert!(w.window(4, 8).is_err());
        let reg = w.reg(4).unwrap();
        m.write(24, 5).unwrap();
        drop((m, w));
        assert_eq!(reg.read(), 5);
    }

    #[test]
    fn fields() {
        let reg = Mmio::anonymous(4).unwrap().reg(0).unwrap();
        reg.write(0xFFFF_FFFF);
        let f = reg.field(8, 4).unwrap();
        f.write(0x35);
        assert_eq!((reg.read(), f.read(), f.max()), (0xFFFF_F5FF, 5, 15));
        let whole = reg.field(0, 32).unwrap();
        whole.write(0x1234_5678);
        assert_eq!(whole.read(), 0x1234_5678);
        for (offset, width) in [(0, 0), (31, 2), (32, 1), (u32::MAX, 1), (0, 33)] {
            assert!(reg.field(offset, width).is_err(), "{offset} {width}");
        }
    }

    #[test]
    fn map_rejects_unaligned_addresses() {
        // SAFETY: fails before anything is mapped.
        assert!(matches!(unsafe { Mmio::map(0xA000_0002, 4) }, Err(Error::Unaligned(_))));
    }
}
