//! Buffers that hardware can read and write.
//!
//! IP with its own access to memory, such as a DMA engine, needs physically contiguous buffers.
//! [`Memory`] allocates them from the `zocl` kernel driver, the one that PYNQ uses through XRT. It talks
//! to the driver directly, so XRT itself does not have to be installed.
//!
//! A [`Buffer`] is used like a slice. Drivers take ownership of it while the hardware uses it, so a
//! program cannot touch the data at the wrong moment.
//!
//! # Caching
//!
//! [`Memory::alloc`] gives cached memory: fast for the CPU, but the caches must be synchronised around
//! each transfer. Drivers in this crate do that, for just the part that is transferred. It costs a
//! system call. [`Memory::alloc_uncached`] needs no synchronisation, but the CPU reads it slowly. It
//! suits small buffers that are mostly written.

use std::{
    fmt,
    fs::{File, OpenOptions},
    io, mem,
    ops::{Deref, DerefMut, Range},
    os::fd::AsRawFd,
    ptr::NonNull,
    slice,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};

use crate::{mmio::Mapping, Error, Result};

/// Types that hardware can write: any pattern of bits is a valid value.
///
/// # Safety
///
/// The type must have no padding, no invalid values and no pointers or references.
pub unsafe trait Element: Copy + Send + Sync + 'static {}

macro_rules! elements {
    ($($t:ty)*) => { $(
        // SAFETY: every bit pattern is a valid number.
        unsafe impl Element for $t {}
    )* };
}
elements!(u8 u16 u32 u64 u128 i8 i16 i32 i64 i128 f32 f64);

// SAFETY: arrays have no padding between their elements.
unsafe impl<T: Element, const N: usize> Element for [T; N] {}

/// Allocates [`Buffer`]s. Cloning is cheap.
#[derive(Clone, Debug)]
pub struct Memory(Arc<Source>);

#[derive(Debug)]
enum Source {
    Zocl(File),
    /// Holds the next unused pretend physical address.
    Simulated(AtomicU64),
}

/// The kernel only hands out whole pages. Below two pages, some versions of the driver allocate from
/// memory that can have addresses above 4 GB, which many IP cannot reach.
const MIN_SIZE: usize = 8192;

impl Memory {
    /// Opens the kernel driver.
    ///
    /// The `zocl` module must be loaded, as it is on PYNQ images. This normally requires root.
    pub fn open() -> Result<Self> {
        let mut denied = None;
        for minor in 128..192 {
            let path = format!("/dev/dri/renderD{minor}");
            match OpenOptions::new().read(true).write(true).open(&path) {
                Ok(file) if zocl::is_zocl(&file) => return Ok(Self(Arc::new(Source::Zocl(file)))),
                Err(e) if e.kind() == io::ErrorKind::PermissionDenied => denied = Some((path, e)),
                _ => {}
            }
        }
        Err(match denied {
            Some((path, source)) => Error::File { path: path.into(), source },
            None => Error::Unsupported("allocating buffers without the zocl kernel driver".into()),
        })
    }

    /// Allocates from ordinary memory, for running driver code without hardware.
    ///
    /// The physical addresses are made up.
    pub fn simulated() -> Self {
        Self(Arc::new(Source::Simulated(AtomicU64::new(0x1000_0000))))
    }

    /// Allocates a zeroed, cached buffer of `len` elements. See the [module documentation](self).
    pub fn alloc<T: Element>(&self, len: usize) -> Result<Buffer<T>> {
        self.allocate(len, true)
    }

    /// Allocates a zeroed, uncached buffer of `len` elements. See the [module documentation](self).
    pub fn alloc_uncached<T: Element>(&self, len: usize) -> Result<Buffer<T>> {
        self.allocate(len, false)
    }

    fn allocate<T: Element>(&self, len: usize, cached: bool) -> Result<Buffer<T>> {
        let bytes = len.saturating_mul(size_of::<T>());
        let fail = |source| Error::Allocate { bytes, source };
        let size = bytes
            .max(MIN_SIZE)
            .checked_next_multiple_of(MIN_SIZE)
            .filter(|&size| size <= isize::MAX as usize)
            .ok_or_else(|| fail(io::ErrorKind::OutOfMemory.into()))?;

        let (mapping, phys, handle) = match &*self.0 {
            Source::Zocl(file) => {
                let object = zocl::Object::new(self, size, cached).map_err(fail)?;
                let phys = object.phys(file).map_err(fail)?;
                (object.map(file, size).map_err(fail)?, phys, Some(object))
            }
            Source::Simulated(next) => {
                let phys = next.fetch_add(size as u64, Ordering::Relaxed);
                (Mapping::anonymous(size).map_err(fail)?, phys, None)
            }
        };
        // SAFETY: a successful mapping is not null.
        let ptr = unsafe { NonNull::new_unchecked(mapping.base()) }.cast();
        Ok(Buffer { ptr, len, phys, cached, _mapping: mapping, object: handle })
    }
}

/// A physically contiguous buffer of `T`, which can be used as a slice.
pub struct Buffer<T> {
    /// Start of `_mapping`, which is page-aligned and holds at least `len` elements.
    ptr: NonNull<T>,
    len: usize,
    phys: u64,
    cached: bool,
    // Dropped in this order: unmapped first, then released.
    _mapping: Mapping,
    object: Option<zocl::Object>,
}

// SAFETY: a buffer owns its memory, like a `Vec`.
unsafe impl<T: Element> Send for Buffer<T> {}
unsafe impl<T: Element> Sync for Buffer<T> {}

impl<T: Element> Buffer<T> {
    /// Physical address of the first element.
    pub fn phys_addr(&self) -> u64 {
        self.phys
    }

    /// Whether the CPU accesses this buffer through its caches.
    pub fn is_cached(&self) -> bool {
        self.cached
    }

    /// Makes what the CPU wrote to these elements visible to hardware.
    ///
    /// Also call this before hardware *writes* to the buffer: otherwise older data that is still in the
    /// caches can overwrite the result. This is only needed when writing a driver.
    pub fn sync_to_device(&self, elements: Range<usize>) -> Result<()> {
        self.sync(elements, zocl::TO_DEVICE)?;
        barrier();
        Ok(())
    }

    /// Makes what hardware wrote to these elements visible to the CPU.
    ///
    /// This is only needed when writing a driver.
    pub fn sync_from_device(&mut self, elements: Range<usize>) -> Result<()> {
        barrier();
        self.sync(elements, zocl::FROM_DEVICE)
    }

    fn sync(&self, elements: Range<usize>, direction: u32) -> Result<()> {
        let part = self.get(elements.clone()).ok_or(Error::OutOfBounds {
            offset: elements.start.saturating_mul(size_of::<T>()),
            len: elements.len().saturating_mul(size_of::<T>()),
            window: mem::size_of_val::<[T]>(self),
        })?;
        let bytes = mem::size_of_val(part);
        match &self.object {
            Some(object) if self.cached && bytes > 0 => {
                object.sync(elements.start * size_of::<T>(), bytes, direction).map_err(Error::Sync)
            }
            _ => Ok(()),
        }
    }
}

impl<T: Element> Deref for Buffer<T> {
    type Target = [T];

    #[inline]
    fn deref(&self) -> &[T] {
        // SAFETY: see `ptr`. The memory was zeroed, and `T` allows whatever hardware wrote since.
        unsafe { slice::from_raw_parts(self.ptr.as_ptr(), self.len) }
    }
}

impl<T: Element> DerefMut for Buffer<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut [T] {
        // SAFETY: as in `deref`, and `&mut self` makes the access exclusive.
        unsafe { slice::from_raw_parts_mut(self.ptr.as_ptr(), self.len) }
    }
}

impl<T: Element> fmt::Debug for Buffer<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Buffer<{}>({} at {:#x})", std::any::type_name::<T>(), self.len, self.phys)
    }
}

/// Orders accesses to buffers relative to accesses to registers, as seen by hardware.
///
/// The fences in `std::sync::atomic` only cover other CPU cores.
#[inline]
pub fn barrier() {
    #[cfg(any(target_arch = "aarch64", target_arch = "arm"))]
    // SAFETY: a barrier has no preconditions.
    unsafe {
        std::arch::asm!("dsb sy", options(nostack, preserves_flags))
    };
    #[cfg(not(any(target_arch = "aarch64", target_arch = "arm")))]
    std::sync::atomic::fence(Ordering::SeqCst);
}

/// The part of the `zocl` kernel interface that deals with buffers.
///
/// From `zynq_ioctl.h` in XRT, where it is unchanged at least from 2.13 (2022.1) to 2.20 (2025.2).
mod zocl {
    use super::*;

    pub const TO_DEVICE: u32 = 0;
    pub const FROM_DEVICE: u32 = 1;

    const CACHEABLE: u32 = 1 << 24;
    /// Not a memory bank. The driver then uses the contiguous memory that Linux set aside, whichever
    /// banks the loaded design declares.
    const NO_BANK: u32 = 0xFFFF;

    #[repr(C)]
    struct Version {
        numbers: [libc::c_int; 3],
        name_len: libc::size_t,
        name: *mut libc::c_char,
        date_len: libc::size_t,
        date: *mut libc::c_char,
        desc_len: libc::size_t,
        desc: *mut libc::c_char,
    }

    #[repr(C)]
    struct Create {
        size: u64,
        handle: u32,
        flags: u32,
    }

    #[repr(C)]
    struct Map {
        handle: u32,
        pad: u32,
        offset: u64,
    }

    #[repr(C)]
    struct Sync {
        handle: u32,
        direction: u32,
        offset: u64,
        size: u64,
    }

    #[repr(C)]
    struct Info {
        handle: u32,
        flags: u32,
        size: u64,
        phys: u64,
    }

    #[repr(C)]
    struct Close {
        handle: u32,
        pad: u32,
    }

    /// Encodes a request like `_IOW` and `_IOWR` do on ARM and x86.
    const fn code<T>(read: bool, number: u8) -> u32 {
        let direction = if read { 3 } else { 1 };
        direction << 30 | (size_of::<T>() as u32) << 16 | (b'd' as u32) << 8 | number as u32
    }

    /// Runs DRM request `number`.
    ///
    /// # Safety
    ///
    /// `T` must be the argument type of the request, and pointers in it must be valid.
    unsafe fn request<T>(file: &File, read: bool, number: u8, arg: &mut T) -> io::Result<()> {
        let code = code::<T>(read, number);
        loop {
            // SAFETY: passed on to the caller.
            if unsafe { libc::ioctl(file.as_raw_fd(), code as _, arg as *mut T) } == 0 {
                return Ok(());
            }
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
    }

    const VERSION: u8 = 0x00;
    const GEM_CLOSE: u8 = 0x09;
    const CREATE_BO: u8 = 0x40;
    const MAP_BO: u8 = 0x43;
    const SYNC_BO: u8 = 0x44;
    const INFO_BO: u8 = 0x45;

    pub fn is_zocl(file: &File) -> bool {
        let mut name = [0u8; 16];
        // SAFETY: all-zero is valid for integers and null pointers.
        let mut version: Version = unsafe { mem::zeroed() };
        version.name_len = name.len();
        version.name = name.as_mut_ptr().cast();
        // SAFETY: `name` is valid for `name_len` bytes; the other lengths are zero.
        unsafe { request(file, true, VERSION, &mut version) }.is_ok() && name.starts_with(b"zocl\0")
    }

    /// A buffer owned by the kernel, released on drop.
    #[derive(Debug)]
    pub struct Object {
        memory: Memory,
        handle: u32,
    }

    impl Object {
        pub fn new(memory: &Memory, size: usize, cached: bool) -> io::Result<Self> {
            let flags = NO_BANK | if cached { CACHEABLE } else { 0 };
            let mut arg = Create { size: size as u64, handle: 0, flags };
            // SAFETY: the argument type matches.
            unsafe { request(file(memory), true, CREATE_BO, &mut arg)? };
            Ok(Self { memory: memory.clone(), handle: arg.handle })
        }

        pub fn phys(&self, file: &File) -> io::Result<u64> {
            let mut arg = Info { handle: self.handle, flags: 0, size: 0, phys: 0 };
            // SAFETY: the argument type matches.
            unsafe { request(file, true, INFO_BO, &mut arg)? };
            Ok(arg.phys)
        }

        pub fn map(&self, file: &File, size: usize) -> io::Result<Mapping> {
            let mut arg = Map { handle: self.handle, pad: 0, offset: 0 };
            // SAFETY: the argument type matches.
            unsafe { request(file, true, MAP_BO, &mut arg)? };
            Mapping::new(size, libc::MAP_SHARED, file.as_raw_fd(), arg.offset)
        }

        pub fn sync(&self, offset: usize, size: usize, direction: u32) -> io::Result<()> {
            let mut arg = Sync { handle: self.handle, direction, offset: offset as u64, size: size as u64 };
            // SAFETY: the argument type matches.
            unsafe { request(file(&self.memory), true, SYNC_BO, &mut arg) }
        }
    }

    impl Drop for Object {
        fn drop(&mut self) {
            let mut arg = Close { handle: self.handle, pad: 0 };
            // SAFETY: the argument type matches. Failure can only mean that it is already gone.
            let _ = unsafe { request(file(&self.memory), false, GEM_CLOSE, &mut arg) };
        }
    }

    fn file(memory: &Memory) -> &File {
        match &*memory.0 {
            Source::Zocl(file) => file,
            Source::Simulated(_) => unreachable!("simulated memory has no kernel objects"),
        }
    }

    /// The expected values were printed by a C program that includes the header.
    #[cfg(test)]
    #[test]
    fn requests_match_the_kernel() {
        #[cfg(target_pointer_width = "64")]
        assert_eq!(code::<Version>(true, VERSION), 0xC040_6400);
        assert_eq!(code::<Close>(false, GEM_CLOSE), 0x4008_6409);
        assert_eq!(code::<Create>(true, CREATE_BO), 0xC010_6440);
        assert_eq!(code::<Map>(true, MAP_BO), 0xC010_6443);
        assert_eq!(code::<Sync>(true, SYNC_BO), 0xC018_6444);
        assert_eq!(code::<Info>(true, INFO_BO), 0xC018_6445);
        assert_eq!(mem::offset_of!(Create, flags), 12);
        assert_eq!(mem::offset_of!(Map, offset), 8);
        assert_eq!(mem::offset_of!(Sync, offset), 8);
        assert_eq!(mem::offset_of!(Info, phys), 16);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buffers_are_slices_with_distinct_addresses() {
        let memory = Memory::simulated();
        let mut a = memory.alloc::<u16>(5000).unwrap();
        let b = memory.alloc_uncached::<[i16; 2]>(3).unwrap();
        assert_eq!((a.len(), b.len()), (5000, 3));
        assert!(a.iter().all(|&x| x == 0));
        a[4999] = 7;
        assert_eq!(a[4999], 7);
        assert!(b.phys_addr() >= a.phys_addr() + 10_000);
        assert!(a.is_cached() && !b.is_cached());
    }

    #[test]
    fn rejects_impossible_requests() {
        let memory = Memory::simulated();
        assert!(memory.alloc::<u64>(usize::MAX).is_err());
        assert!(memory.alloc::<u8>(usize::MAX).is_err());
        assert_eq!(memory.alloc::<u8>(0).unwrap().len(), 0);
        let buffer = memory.alloc::<u32>(4).unwrap();
        buffer.sync_to_device(0..4).unwrap();
        assert!(matches!(
            buffer.sync_to_device(2..5),
            Err(Error::OutOfBounds { offset: 8, len: 12, window: 16 })
        ));
    }
}
