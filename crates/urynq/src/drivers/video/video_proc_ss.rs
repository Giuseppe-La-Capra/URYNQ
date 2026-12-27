//! Driver for the Xilinx Video Processing Subsystem in its colour space conversion mode, as in
//! `pynq.lib.video.video_proc_ss`.

use super::common::{AP_CTRL, AP_START_AUTO_RESTART};
use crate::{Driver, Ip, Mmio, Result};

const IN_VIDEO_FORMAT: usize = 0x10;
const OUT_VIDEO_FORMAT: usize = 0x18;
const WIDTH: usize = 0x20;
const HEIGHT: usize = 0x28;
/// `k11` to `k33`, the three offsets, the clamp minimum and the clip maximum, 8 bytes apart.
const COEFFICIENTS: usize = 0x50;

/// The identity matrix without offsets, passing all 8-bit values.
const IDENTITY: [i32; 14] = [0x1000, 0, 0, 0, 0x1000, 0, 0, 0, 0x1000, 0, 0, 0, 0, 0xFF];

/// Driver for the Video Processing Subsystem built as a colour space converter: a 3x3 matrix with an
/// offset for each channel and clamping of the output.
///
/// Coefficients are 16-bit values with `0x1000` for 1.0, offsets have 12 bits and the clamp values 10.
#[derive(Debug)]
pub struct VideoProcessingCsc {
    regs: Mmio,
    _ip: Ip,
}

impl Driver for VideoProcessingCsc {
    const BINDS: &'static [&'static str] = &["xilinx.com:ip:v_proc_ss:2.3"];

    fn new(ip: Ip) -> Result<Self> {
        Ok(Self { regs: ip.mmio_at(0)?, _ip: ip })
    }
}

impl VideoProcessingCsc {
    /// Sets the frame size and the identity matrix, and starts the IP.
    pub fn configure(&mut self, width: u16, height: u16) -> Result<()> {
        self.regs.write(IN_VIDEO_FORMAT, 0)?;
        self.regs.write(OUT_VIDEO_FORMAT, 0)?;
        self.set_colorspace(&IDENTITY)?;
        self.regs.write(WIDTH, width.into())?;
        self.regs.write(HEIGHT, height.into())?;
        self.regs.write(AP_CTRL, AP_START_AUTO_RESTART)
    }

    /// The matrix `k11` to `k33`, the red, green and blue offsets, the clamp minimum and the clip
    /// maximum, as the registers read.
    pub fn colorspace(&self) -> Result<[i32; 14]> {
        let mut out = [0; 14];
        for (i, value) in out.iter_mut().enumerate() {
            *value = self.regs.read(COEFFICIENTS + 8 * i)? as i32;
        }
        Ok(out)
    }

    /// Writes the 14 values of [`VideoProcessingCsc::colorspace`]. Negative ones are written in two's
    /// complement.
    pub fn set_colorspace(&mut self, matrix: &[i32; 14]) -> Result<()> {
        for (i, &value) in matrix.iter().enumerate() {
            self.regs.write(COEFFICIENTS + 8 * i, value as u32)?;
        }
        Ok(())
    }
}
