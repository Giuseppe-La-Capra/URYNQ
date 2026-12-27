//! Video modes, pixel formats and colour matrices, as in `pynq.lib.video.common`.

/// Offset of the control register of an HLS video IP.
pub(crate) const AP_CTRL: usize = 0x00;
/// `ap_start` and `auto_restart`, written together.
pub(crate) const AP_START_AUTO_RESTART: u32 = 0x81;

/// The size, depth and rate of a video stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoMode {
    /// Width of the frame in pixels.
    pub width: u32,
    /// Height of the frame in lines.
    pub height: u32,
    /// Number of bits in each pixel.
    pub bits_per_pixel: u32,
    /// Frames per second.
    pub fps: u32,
    /// Distance between the starts of two lines, in bytes.
    pub stride: u32,
}

impl VideoMode {
    /// A mode at 60 frames per second whose lines follow each other without gaps.
    pub fn new(width: u32, height: u32, bits_per_pixel: u32) -> Self {
        let bytes = bits_per_pixel.div_ceil(8);
        Self { width, height, bits_per_pixel, fps: 60, stride: width.saturating_mul(bytes) }
    }

    /// The same mode with another frame rate.
    pub fn with_fps(mut self, fps: u32) -> Self {
        self.fps = fps;
        self
    }

    /// The same mode with another line stride in bytes. Zero keeps the stride, as in PYNQ.
    pub fn with_stride(mut self, stride: u32) -> Self {
        if stride != 0 {
            self.stride = stride;
        }
        self
    }

    /// Number of bytes needed for one pixel.
    pub fn bytes_per_pixel(&self) -> u32 {
        self.bits_per_pixel.div_ceil(8)
    }

    /// Number of bytes of pixels in one line.
    pub fn line_bytes(&self) -> u32 {
        self.width.saturating_mul(self.bytes_per_pixel())
    }
}

impl std::fmt::Display for VideoMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { width, height, bits_per_pixel, fps, .. } = self;
        write!(f, "VideoMode: width={width} height={height} bpp={bits_per_pixel} fps={fps}")
    }
}

/// How pixels are laid out in memory.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PixelFormat {
    /// Number of bits in each pixel.
    pub bits_per_pixel: u32,
    /// Matrix from the BGR stream to this format.
    pub in_color: [f64; 12],
    /// Matrix from this format to the BGR stream.
    pub out_color: [f64; 12],
    /// The FourCC code that Linux uses for the format, if it has one.
    pub fourcc: Option<[u8; 4]>,
}

impl PixelFormat {
    const fn new(bits: u32, in_color: [f64; 12], out_color: [f64; 12], fourcc: Option<[u8; 4]>) -> Self {
        Self { bits_per_pixel: bits, in_color, out_color, fourcc }
    }
}

/// Keeps a BGR stream as BGR.
pub const COLOR_IN_BGR: [f64; 12] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];
/// Keeps BGR pixels as BGR.
pub const COLOR_OUT_BGR: [f64; 12] = COLOR_IN_BGR;
/// From BGR to RGB.
pub const COLOR_IN_RGB: [f64; 12] = [0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
/// From RGB to BGR.
pub const COLOR_OUT_RGB: [f64; 12] = COLOR_IN_RGB;
/// From BGR to YCbCr.
pub const COLOR_IN_YCBCR: [f64; 12] =
    [0.114, 0.587, 0.299, 0.5, -0.331264, -0.168736, -0.081312, -0.41866, 0.5, 0.0, 0.5, 0.5];
/// From YCbCr to BGR.
pub const COLOR_OUT_YCBCR: [f64; 12] =
    [1.0, 1.772, 0.0, 1.0, -0.3344136, -0.714136, 1.0, 0.0, 1.402, -0.886, 0.529136, -0.701];
/// From grey to BGR.
pub const COLOR_OUT_GRAY: [f64; 12] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0];

/// 24-bit RGB.
pub const PIXEL_RGB: PixelFormat = PixelFormat::new(24, COLOR_IN_RGB, COLOR_OUT_RGB, Some(*b"RG24"));
/// 32-bit RGBA.
pub const PIXEL_RGBA: PixelFormat = PixelFormat::new(32, COLOR_IN_RGB, COLOR_OUT_RGB, Some(*b"RA24"));
/// 24-bit BGR.
pub const PIXEL_BGR: PixelFormat = PixelFormat::new(24, COLOR_IN_BGR, COLOR_OUT_BGR, Some(*b"BG24"));
/// 24-bit YCbCr.
pub const PIXEL_YCBCR: PixelFormat = PixelFormat::new(24, COLOR_IN_YCBCR, COLOR_OUT_YCBCR, Some(*b"YU24"));
/// 8-bit grey.
pub const PIXEL_GRAY: PixelFormat = PixelFormat::new(8, COLOR_IN_YCBCR, COLOR_OUT_GRAY, None);
