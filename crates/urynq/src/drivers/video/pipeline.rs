//! Colour conversion and pixel packing, as in `pynq.lib.video.pipeline`.

use crate::{Driver, Error, Ip, Mmio, Result};

/// Driver for the colour space converter, a 3x4 matrix applied to every pixel.
///
/// The coefficients are signed fixed-point numbers of 10 bits, 8 of which are fraction:
///
/// ```text
///        in1 in2 in3   1
/// out1   c1  c2  c3  c10
/// out2   c4  c5  c6  c11
/// out3   c7  c8  c9  c12
/// ```
#[derive(Debug)]
pub struct ColorConverter {
    regs: Mmio,
    _ip: Ip,
}

impl Driver for ColorConverter {
    const BINDS: &'static [&'static str] =
        &["xilinx.com:hls:color_convert:1.0", "xilinx.com:hls:color_convert_2:1.0"];

    fn new(ip: Ip) -> Result<Self> {
        Ok(Self { regs: ip.mmio_at(0)?, _ip: ip })
    }
}

impl ColorConverter {
    /// The matrix, as `c1` to `c12`.
    pub fn colorspace(&self) -> Result<[f64; 12]> {
        let mut out = [0.0; 12];
        for (i, value) in out.iter_mut().enumerate() {
            let raw = self.regs.read(0x10 + 8 * i)?;
            *value = f64::from((raw & 0x1FF) as i32 - (raw & 0x200) as i32) / 256.0;
        }
        Ok(out)
    }

    /// Sets the matrix. This can be done while video is streaming.
    pub fn set_colorspace(&mut self, color: &[f64; 12]) -> Result<()> {
        for (i, c) in color.iter().enumerate() {
            self.regs.write(0x10 + 8 * i, (c * 256.0) as i32 as u32)?;
        }
        Ok(())
    }
}

/// Driver for the pixel packer and unpacker, which change the number of bits per pixel of a stream.
///
/// A packer takes 24 bits per pixel and an unpacker produces 24. Pause the stream before changing
/// the width.
#[derive(Debug)]
pub struct PixelPacker {
    regs: Mmio,
    resample: bool,
    _ip: Ip,
}

impl Driver for PixelPacker {
    const BINDS: &'static [&'static str] = &[
        "xilinx.com:hls:pixel_pack:1.0",
        "xilinx.com:hls:pixel_unpack:1.0",
        "xilinx.com:hls:pixel_pack_2:1.0",
        "xilinx.com:hls:pixel_unpack_2:1.0",
    ];

    fn new(ip: Ip) -> Result<Self> {
        let regs = ip.mmio_at(0)?;
        regs.write(0x10, 0)?;
        Ok(Self { regs, resample: false, _ip: ip })
    }
}

impl PixelPacker {
    /// Bits per pixel on the packed side: 8, 16, 24 or 32.
    pub fn bits_per_pixel(&self) -> Result<u32> {
        match self.regs.read(0x10)? {
            0 => Ok(24),
            1 => Ok(32),
            2 => Ok(8),
            3 | 4 => Ok(16),
            other => Err(Error::Unsupported(format!("pixel packer mode {other}"))),
        }
    }

    /// Sets the bits per pixel.
    pub fn set_bits_per_pixel(&mut self, bits: u32) -> Result<()> {
        let mode = match bits {
            24 => 0,
            32 => 1,
            8 => 2,
            16 if self.resample => 4,
            16 => 3,
            _ => return Err(Error::Unsupported("bits per pixel must be 8, 16, 24 or 32".into())),
        };
        self.regs.write(0x10, mode)
    }

    /// Whether 16-bit mode puts the two chroma channels in turn in the second byte.
    pub fn resample(&self) -> bool {
        self.resample
    }

    /// Sets chroma resampling, which only matters in 16-bit mode.
    pub fn set_resample(&mut self, resample: bool) -> Result<()> {
        self.resample = resample;
        if self.bits_per_pixel()? == 16 {
            self.set_bits_per_pixel(16)?;
        }
        Ok(())
    }
}
