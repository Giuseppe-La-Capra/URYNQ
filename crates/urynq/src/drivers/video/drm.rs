//! Display output through the Linux kernel's DRM/KMS interface, as `DrmDriver` and `DisplayPort` in
//! `pynq.lib.video.drm`.
//!
//! PYNQ calls a C library built on libdrm. This driver makes the same kernel calls itself. Frames are
//! "dumb" buffers of the kernel: once one has been written to the display, the kernel owns it.
//!
//! ```no_run
//! use urynq::drivers::video::{DrmDriver, PIXEL_BGR};
//!
//! let mut display = DrmDriver::display_port()?;
//! let mode = display.modes()[0];
//! display.configure(mode, PIXEL_BGR)?;
//! let mut frame = display.new_frame()?;
//! frame.fill(0);
//! display.write_frame(frame)?;
//! # Ok::<(), urynq::Error>(())
//! ```

use std::{
    fmt,
    fs::{File, OpenOptions},
    io::{self, Read},
    ops::{Deref, DerefMut},
    os::fd::AsRawFd,
    path::{Path, PathBuf},
    slice,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use super::{PixelFormat, VideoMode};
use crate::{mmio::Mapping, Error, Result};

/// How long to wait for a page flip before giving up.
const FLIP_TIMEOUT_MS: libc::c_int = 5000;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The open display device.
#[derive(Debug)]
struct Card {
    file: File,
    path: PathBuf,
}

impl Card {
    fn error(&self, what: &str, source: impl fmt::Display) -> Error {
        Error::Unsupported(format!("{}: {what}: {source}", self.path.display()))
    }

    /// Runs a request, again if it was interrupted, as `drmIoctl`.
    ///
    /// # Safety
    ///
    /// `T` must be the argument type of the request, and pointers in it must be valid for the
    /// lengths given with them.
    unsafe fn request<T>(&self, number: u8, arg: &mut T) -> io::Result<()> {
        loop {
            // SAFETY: passed on to the caller.
            let result = unsafe { libc::ioctl(self.file.as_raw_fd(), code::<T>(number) as _, arg as *mut T) };
            if result == 0 {
                return Ok(());
            }
            let error = io::Error::last_os_error();
            if !matches!(error.raw_os_error(), Some(libc::EINTR | libc::EAGAIN)) {
                return Err(error);
            }
        }
    }
}

/// Encodes a request like `_IOWR` does on ARM and x86. All DRM requests used here are of that kind.
const fn code<T>(number: u8) -> u32 {
    3 << 30 | (size_of::<T>() as u32) << 16 | (b'd' as u32) << 8 | number as u32
}

const GET_CAP: u8 = 0x0C;
const GET_RESOURCES: u8 = 0xA0;
const GET_CRTC: u8 = 0xA1;
const SET_CRTC: u8 = 0xA2;
const GET_ENCODER: u8 = 0xA6;
const GET_CONNECTOR: u8 = 0xA7;
const REMOVE_FB: u8 = 0xAF;
const PAGE_FLIP: u8 = 0xB0;
const CREATE_DUMB: u8 = 0xB2;
const MAP_DUMB: u8 = 0xB3;
const DESTROY_DUMB: u8 = 0xB4;
const ADD_FB2: u8 = 0xB8;

const CAP_DUMB_BUFFER: u64 = 1;
const CONNECTED: u32 = 1;
const PAGE_FLIP_EVENT: u32 = 1;

#[repr(C)]
struct GetCap {
    capability: u64,
    value: u64,
}

#[repr(C)]
#[derive(Default)]
struct Resources {
    fb_ids: u64,
    crtc_ids: u64,
    connector_ids: u64,
    encoder_ids: u64,
    count_fbs: u32,
    count_crtcs: u32,
    count_connectors: u32,
    count_encoders: u32,
    min_width: u32,
    max_width: u32,
    min_height: u32,
    max_height: u32,
}

/// `drm_mode_modeinfo`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ModeInfo {
    clock: u32,
    hdisplay: u16,
    hsync_start: u16,
    hsync_end: u16,
    htotal: u16,
    hskew: u16,
    vdisplay: u16,
    vsync_start: u16,
    vsync_end: u16,
    vtotal: u16,
    vscan: u16,
    vrefresh: u32,
    flags: u32,
    kind: u32,
    name: [u8; 32],
}

#[repr(C)]
#[derive(Default)]
struct GetConnector {
    encoders: u64,
    modes: u64,
    props: u64,
    prop_values: u64,
    count_modes: u32,
    count_props: u32,
    count_encoders: u32,
    encoder_id: u32,
    connector_id: u32,
    connector_type: u32,
    connector_type_id: u32,
    connection: u32,
    mm_width: u32,
    mm_height: u32,
    subpixel: u32,
    pad: u32,
}

#[repr(C)]
#[derive(Default)]
struct Encoder {
    encoder_id: u32,
    encoder_type: u32,
    crtc_id: u32,
    possible_crtcs: u32,
    possible_clones: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Crtc {
    set_connectors: u64,
    count_connectors: u32,
    crtc_id: u32,
    fb_id: u32,
    x: u32,
    y: u32,
    gamma_size: u32,
    mode_valid: u32,
    mode: ModeInfo,
}

#[repr(C)]
struct CreateDumb {
    height: u32,
    width: u32,
    bpp: u32,
    flags: u32,
    handle: u32,
    pitch: u32,
    size: u64,
}

#[repr(C)]
struct MapDumb {
    handle: u32,
    pad: u32,
    offset: u64,
}

#[repr(C)]
#[derive(Default)]
struct FbCmd2 {
    fb_id: u32,
    width: u32,
    height: u32,
    pixel_format: u32,
    flags: u32,
    handles: [u32; 4],
    pitches: [u32; 4],
    offsets: [u32; 4],
    modifier: [u64; 4],
}

#[repr(C)]
struct PageFlip {
    crtc_id: u32,
    fb_id: u32,
    flags: u32,
    reserved: u32,
    user_data: u64,
}

/// Bytes per pixel of the formats that PYNQ accepts.
fn fourcc_bytes(fourcc: [u8; 4]) -> Option<u32> {
    match &fourcc {
        b"RGB8" | b"BGR8" => Some(1),
        b"XB12" | b"RX12" | b"BX12" | b"AB12" | b"RA12" | b"BA12" | b"XB15" | b"RX15" | b"BX15" | b"AB15"
        | b"RA15" | b"BA15" | b"RG16" | b"BG16" => Some(2),
        b"RG24" | b"BG24" => Some(3),
        b"XB24" | b"RX24" | b"AB24" | b"RA24" | b"XR30" | b"XB30" | b"RX30" | b"BX30" | b"AR30" | b"AB30"
        | b"RA30" | b"BA30" => Some(4),
        _ => None,
    }
}

/// A dumb buffer with its frame buffer object and mapping.
#[derive(Debug)]
struct Dumb {
    card: Arc<Card>,
    handle: u32,
    fb_id: u32,
    stride: u32,
    /// Only empty while being dropped.
    mapping: Option<Mapping>,
    len: usize,
}

impl Dumb {
    fn new(card: &Arc<Card>, width: u32, height: u32, fourcc: [u8; 4], bytes: u32) -> Result<Self> {
        let mut create = CreateDumb { height, width, bpp: bytes * 8, flags: 0, handle: 0, pitch: 0, size: 0 };
        // SAFETY: the argument type matches.
        unsafe { card.request(CREATE_DUMB, &mut create) }
            .map_err(|e| card.error("cannot create a buffer", e))?;
        // Dropping releases what has been acquired so far.
        let mut dumb = Dumb {
            card: card.clone(),
            handle: create.handle,
            fb_id: 0,
            stride: create.pitch,
            mapping: None,
            len: create.size as usize,
        };
        let mut fb = FbCmd2 { width, height, pixel_format: u32::from_le_bytes(fourcc), ..FbCmd2::default() };
        fb.handles[0] = create.handle;
        fb.pitches[0] = create.pitch;
        // SAFETY: the argument type matches.
        unsafe { card.request(ADD_FB2, &mut fb) }.map_err(|e| card.error("cannot add a frame buffer", e))?;
        dumb.fb_id = fb.fb_id;
        let mut map = MapDumb { handle: create.handle, pad: 0, offset: 0 };
        // SAFETY: the argument type matches.
        unsafe { card.request(MAP_DUMB, &mut map) }.map_err(|e| card.error("cannot map a buffer", e))?;
        let mapping = Mapping::new(dumb.len, libc::MAP_SHARED, card.file.as_raw_fd(), map.offset)
            .map_err(|e| card.error("cannot map a buffer", e))?;
        // SAFETY: the mapping has `len` bytes.
        unsafe { mapping.base().write_bytes(0, dumb.len) };
        dumb.mapping = Some(mapping);
        Ok(dumb)
    }
}

impl Drop for Dumb {
    fn drop(&mut self) {
        self.mapping = None;
        // Failures cannot be handled, and closing the device releases everything anyway.
        if self.fb_id != 0 {
            let mut id = self.fb_id;
            // SAFETY: the argument type matches.
            let _ = unsafe { self.card.request(REMOVE_FB, &mut id) };
        }
        let mut handle = self.handle;
        // SAFETY: the argument type matches.
        let _ = unsafe { self.card.request(DESTROY_DUMB, &mut handle) };
    }
}

/// Buffers that are free for reuse.
type Pool = Arc<Mutex<Vec<Dumb>>>;

/// A frame of the display, which can be used as a slice of bytes.
///
/// Its contents are undefined until written, except in a buffer that has never been used, which is
/// zero. Dropping it gives the buffer back.
pub struct DrmFrame {
    /// Only empty while the frame is being dropped.
    dumb: Option<Dumb>,
    pool: Pool,
    mode: VideoMode,
}

impl DrmFrame {
    /// Width in pixels.
    pub fn width(&self) -> u32 {
        self.mode.width
    }

    /// Height in lines.
    pub fn height(&self) -> u32 {
        self.mode.height
    }

    /// Distance between the starts of two lines in bytes, which the kernel chooses.
    pub fn stride(&self) -> u32 {
        self.mode.stride
    }

    /// The pixels of line `y`, without padding.
    pub fn row_mut(&mut self, y: u32) -> Option<&mut [u8]> {
        let start = y as usize * self.mode.stride as usize;
        let len = self.mode.line_bytes() as usize;
        if y >= self.mode.height {
            return None;
        }
        self.get_mut(start..start + len)
    }
}

impl fmt::Debug for DrmFrame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "DrmFrame({})", self.mode)
    }
}

impl Deref for DrmFrame {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match self.dumb.as_ref().and_then(|d| Some((d.mapping.as_ref()?, d.len))) {
            // SAFETY: the mapping has `len` bytes and lives as long as `self`.
            Some((mapping, len)) => unsafe { slice::from_raw_parts(mapping.base(), len) },
            None => &[],
        }
    }
}

impl DerefMut for DrmFrame {
    fn deref_mut(&mut self) -> &mut [u8] {
        match self.dumb.as_ref().and_then(|d| Some((d.mapping.as_ref()?, d.len))) {
            // SAFETY: as in `deref`, and `&mut self` makes the access exclusive.
            Some((mapping, len)) => unsafe { slice::from_raw_parts_mut(mapping.base(), len) },
            None => &mut [],
        }
    }
}

impl Drop for DrmFrame {
    fn drop(&mut self) {
        if let Some(dumb) = self.dumb.take() {
            let mut pool = lock(&self.pool);
            if pool.len() <= 5 {
                pool.push(dumb);
            }
        }
    }
}

/// What [`DrmDriver::configure`] chose.
#[derive(Debug)]
struct Configured {
    mode: VideoMode,
    fourcc: [u8; 4],
    bytes: u32,
    crtc: u32,
    pool: Pool,
    /// The frame on the screen.
    active: DrmFrame,
}

/// A display driven through a DRM device.
pub struct DrmDriver {
    card: Arc<Card>,
    modes: Vec<VideoMode>,
    state: Option<Configured>,
    /// What the screen showed before, restored on drop.
    saved: Option<(Crtc, u32)>,
}

impl fmt::Debug for DrmDriver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DrmDriver").field("path", &self.card.path).finish_non_exhaustive()
    }
}

/// A connector with its modes.
struct Connector {
    id: u32,
    connected: bool,
    encoder_id: u32,
    encoders: Vec<u32>,
    modes: Vec<ModeInfo>,
}

impl DrmDriver {
    /// Opens the device at `path`, such as `/dev/dri/card0`, and reads the modes of the connected
    /// displays.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_owned();
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|source| Error::File { path: path.clone(), source })?;
        let card = Arc::new(Card { file, path });
        let mut cap = GetCap { capability: CAP_DUMB_BUFFER, value: 0 };
        // SAFETY: the argument type matches.
        unsafe { card.request(GET_CAP, &mut cap) }.map_err(|e| card.error("not a display device", e))?;
        if cap.value == 0 {
            return Err(card.error("no support for dumb buffers", "cannot be used"));
        }
        let mut driver = Self { card, modes: Vec::new(), state: None, saved: None };
        let (_, connectors) = driver.resources()?;
        for id in connectors {
            let connector = driver.connector(id)?;
            if connector.connected {
                driver.modes.extend(
                    connector.modes.iter().map(|m| {
                        VideoMode::new(m.hdisplay.into(), m.vdisplay.into(), 24).with_fps(m.vrefresh)
                    }),
                );
            }
        }
        Ok(driver)
    }

    /// Opens `/dev/dri/card0`, which on Zynq UltraScale+ should be the hardened DisplayPort.
    pub fn display_port() -> Result<Self> {
        Self::open("/dev/dri/card0")
    }

    /// The modes that the connected displays support.
    pub fn modes(&self) -> &[VideoMode] {
        &self.modes
    }

    /// The configured mode.
    pub fn mode(&self) -> Option<VideoMode> {
        self.state.as_ref().map(|s| s.mode)
    }

    /// Sets the display to one of the [`DrmDriver::modes`] with the pixel format `format`.
    pub fn configure(&mut self, mode: VideoMode, format: PixelFormat) -> Result<()> {
        if !self.modes.contains(&mode) {
            return Err(Error::Unsupported(format!("{mode} is not supported by the display")));
        }
        let fourcc = format.fourcc.ok_or_else(|| Error::Unsupported("a format without a FourCC".into()))?;
        let bytes = fourcc_bytes(fourcc).ok_or_else(|| Error::Unsupported("this FourCC".into()))?;
        let (info, crtc, connector) = self.find_connector(mode)?;

        let pool = Pool::default();
        let dumb = Dumb::new(&self.card, info.hdisplay.into(), info.vdisplay.into(), fourcc, bytes)?;
        let active = frame(dumb, &pool, info.hdisplay.into(), info.vdisplay.into(), bytes, mode.fps);

        if self.saved.is_none() {
            let mut old = Crtc { crtc_id: crtc, ..Crtc::default() };
            // SAFETY: the argument type matches, and no connectors are asked for.
            if unsafe { self.card.request(GET_CRTC, &mut old) }.is_ok() {
                self.saved = Some((old, connector));
            }
        }
        let fb_id = active.dumb.as_ref().map_or(0, |d| d.fb_id);
        let new = Crtc { crtc_id: crtc, fb_id, mode_valid: 1, mode: info, ..Crtc::default() };
        self.set_crtc(new, connector).map_err(|e| self.card.error("cannot set the CRTC", e))?;
        self.state = Some(Configured { mode, fourcc, bytes, crtc, pool, active });
        Ok(())
    }

    /// Does nothing: it matches the interface of the HDMI output.
    pub fn start(&mut self) {}

    /// Does nothing: it matches the interface of the HDMI output.
    pub fn stop(&mut self) {}

    /// A frame to draw into and then give to [`DrmDriver::write_frame`].
    pub fn new_frame(&mut self) -> Result<DrmFrame> {
        let state = self.configured()?;
        let (width, height) = (state.active.width(), state.active.height());
        let free = lock(&state.pool).pop();
        let dumb = match free {
            Some(dumb) => dumb,
            None => Dumb::new(&self.card, width, height, state.fourcc, state.bytes)?,
        };
        Ok(frame(dumb, &state.pool, width, height, state.bytes, state.mode.fps))
    }

    /// Shows `frame` from the next vertical blank on, and waits for that.
    pub fn write_frame(&mut self, frame: DrmFrame) -> Result<()> {
        let card = self.card.clone();
        let Some(state) = self.state.as_mut() else {
            return Err(Error::Unsupported("writing to a display that is not configured".into()));
        };
        let Some(fb_id) = frame.dumb.as_ref().map(|d| d.fb_id) else {
            return Err(Error::Unsupported("an empty frame".into()));
        };
        let mut flip =
            PageFlip { crtc_id: state.crtc, fb_id, flags: PAGE_FLIP_EVENT, reserved: 0, user_data: 0 };
        loop {
            // SAFETY: the argument type matches.
            match unsafe { card.request(PAGE_FLIP, &mut flip) } {
                Ok(()) => break,
                // A flip is already scheduled.
                Err(e) if e.raw_os_error() == Some(libc::EBUSY) => handle_events(&card)?,
                Err(e) => return Err(card.error("cannot write the frame", e)),
            }
        }
        // The old frame goes back to the pool.
        state.active = frame;
        handle_events(&card)
    }

    /// Restores the screen and closes the device.
    pub fn close(self) {}

    fn configured(&self) -> Result<&Configured> {
        self.state.as_ref().ok_or_else(|| Error::Unsupported("a display that is not configured".into()))
    }

    fn set_crtc(&self, mut crtc: Crtc, connector: u32) -> io::Result<()> {
        let connectors = [connector];
        crtc.set_connectors = connectors.as_ptr() as u64;
        crtc.count_connectors = 1;
        // SAFETY: the argument type matches, and there is one connector.
        unsafe { self.card.request(SET_CRTC, &mut crtc) }
    }

    /// The CRTCs and connectors of the device.
    fn resources(&self) -> Result<(Vec<u32>, Vec<u32>)> {
        let fail = |e| self.card.error("cannot list the display resources", e);
        loop {
            let mut count = Resources::default();
            // SAFETY: the argument type matches, and all lengths are zero.
            unsafe { self.card.request(GET_RESOURCES, &mut count) }.map_err(fail)?;
            let mut crtcs = vec![0u32; count.count_crtcs as usize];
            let mut connectors = vec![0u32; count.count_connectors as usize];
            let mut filled = Resources {
                crtc_ids: crtcs.as_mut_ptr() as u64,
                connector_ids: connectors.as_mut_ptr() as u64,
                count_crtcs: count.count_crtcs,
                count_connectors: count.count_connectors,
                ..Resources::default()
            };
            // SAFETY: the argument type matches, and the arrays have the given lengths.
            unsafe { self.card.request(GET_RESOURCES, &mut filled) }.map_err(fail)?;
            if filled.count_crtcs <= count.count_crtcs && filled.count_connectors <= count.count_connectors {
                crtcs.truncate(filled.count_crtcs as usize);
                connectors.truncate(filled.count_connectors as usize);
                return Ok((crtcs, connectors));
            }
        }
    }

    fn connector(&self, id: u32) -> Result<Connector> {
        let fail = |e| self.card.error("cannot read a connector", e);
        loop {
            // Asking with no modes makes the kernel probe the display.
            let mut count = GetConnector { connector_id: id, ..GetConnector::default() };
            // SAFETY: the argument type matches, and all lengths are zero.
            unsafe { self.card.request(GET_CONNECTOR, &mut count) }.map_err(fail)?;
            // At least one mode, so that the second call does not probe again.
            let mut modes = vec![ModeInfo::default(); count.count_modes.max(1) as usize];
            let mut encoders = vec![0u32; count.count_encoders as usize];
            let mut filled = GetConnector {
                connector_id: id,
                modes: modes.as_mut_ptr() as u64,
                encoders: encoders.as_mut_ptr() as u64,
                count_modes: modes.len() as u32,
                count_encoders: count.count_encoders,
                ..GetConnector::default()
            };
            // SAFETY: the argument type matches, and the arrays have the given lengths.
            unsafe { self.card.request(GET_CONNECTOR, &mut filled) }.map_err(fail)?;
            if filled.count_modes as usize <= modes.len() && filled.count_encoders <= count.count_encoders {
                modes.truncate(filled.count_modes as usize);
                encoders.truncate(filled.count_encoders as usize);
                return Ok(Connector {
                    id,
                    connected: filled.connection == CONNECTED,
                    encoder_id: filled.encoder_id,
                    encoders,
                    modes,
                });
            }
        }
    }

    fn encoder(&self, id: u32) -> Option<Encoder> {
        let mut encoder = Encoder { encoder_id: id, ..Encoder::default() };
        // SAFETY: the argument type matches.
        unsafe { self.card.request(GET_ENCODER, &mut encoder) }.ok().map(|()| encoder)
    }

    /// The timing, CRTC and connector for a mode.
    fn find_connector(&self, mode: VideoMode) -> Result<(ModeInfo, u32, u32)> {
        let (crtcs, connectors) = self.resources()?;
        for id in connectors {
            let connector = self.connector(id)?;
            let found = connector.modes.iter().find(|m| {
                (u32::from(m.hdisplay), u32::from(m.vdisplay), m.vrefresh)
                    == (mode.width, mode.height, mode.fps)
            });
            let (true, Some(&info)) = (connector.connected, found) else { continue };
            return Ok((info, self.find_crtc(&crtcs, &connector)?, connector.id));
        }
        Err(Error::NotFound { kind: "compatible display mode", name: mode.to_string() })
    }

    /// The CRTC that drives the connector now, or else one that its encoders can use.
    fn find_crtc(&self, crtcs: &[u32], connector: &Connector) -> Result<u32> {
        let current = Some(connector.encoder_id).filter(|&id| id != 0).and_then(|id| self.encoder(id));
        if let Some(crtc) = current.map(|e| e.crtc_id).filter(|&id| id != 0) {
            return Ok(crtc);
        }
        let possible = connector.encoders.iter().filter_map(|&id| self.encoder(id));
        // As in PYNQ, the last encoder with a usable CRTC decides.
        possible
            .filter_map(|e| crtcs.iter().enumerate().find(|(i, _)| e.possible_crtcs & (1 << i) != 0))
            .map(|(_, &crtc)| crtc)
            .next_back()
            .ok_or_else(|| Error::NotFound { kind: "CRTC for connector", name: connector.id.to_string() })
    }
}

impl Drop for DrmDriver {
    fn drop(&mut self) {
        if let Some((saved, connector)) = self.saved.take() {
            // A failure to restore cannot be reported.
            let _ = self.set_crtc(saved, connector);
        }
    }
}

fn frame(dumb: Dumb, pool: &Pool, width: u32, height: u32, bytes: u32, fps: u32) -> DrmFrame {
    let mode = VideoMode::new(width, height, bytes * 8).with_fps(fps).with_stride(dumb.stride);
    DrmFrame { dumb: Some(dumb), pool: pool.clone(), mode }
}

/// Waits for and consumes the events of the device, as `drmHandleEvent`.
fn handle_events(card: &Card) -> Result<()> {
    let mut poll = libc::pollfd { fd: card.file.as_raw_fd(), events: libc::POLLIN, revents: 0 };
    loop {
        // SAFETY: one valid pollfd.
        match unsafe { libc::poll(&mut poll, 1, FLIP_TIMEOUT_MS) } {
            0 => return Err(card.error("no page flip", "timed out")),
            n if n > 0 => break,
            _ => {
                let error = io::Error::last_os_error();
                if error.kind() != io::ErrorKind::Interrupted {
                    return Err(card.error("cannot wait for a page flip", error));
                }
            }
        }
    }
    let mut events = [0; 1024];
    (&card.file).read(&mut events).map_err(|e| card.error("cannot read display events", e))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The expected values were printed by a C program that includes the kernel headers.
    #[test]
    fn requests_match_the_kernel() {
        assert_eq!(code::<GetCap>(GET_CAP), 0xC010_640C);
        assert_eq!(code::<Resources>(GET_RESOURCES), 0xC040_64A0);
        assert_eq!(code::<Crtc>(SET_CRTC), 0xC068_64A2);
        assert_eq!(code::<Encoder>(GET_ENCODER), 0xC014_64A6);
        assert_eq!(code::<GetConnector>(GET_CONNECTOR), 0xC050_64A7);
        assert_eq!(code::<u32>(REMOVE_FB), 0xC004_64AF);
        assert_eq!(code::<PageFlip>(PAGE_FLIP), 0xC018_64B0);
        assert_eq!(code::<CreateDumb>(CREATE_DUMB), 0xC020_64B2);
        assert_eq!(code::<MapDumb>(MAP_DUMB), 0xC010_64B3);
        assert_eq!(code::<u32>(DESTROY_DUMB), 0xC004_64B4);
        assert_eq!(code::<FbCmd2>(ADD_FB2), 0xC068_64B8);
        assert_eq!(size_of::<ModeInfo>(), 68);
    }
}
