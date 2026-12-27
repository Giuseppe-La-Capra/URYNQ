//! Driver for the Xilinx video demosaic IP, as in `pynq.lib.video.demosaic`.

use super::common::{AP_CTRL, AP_START_AUTO_RESTART};
use crate::{Driver, Ip, Mmio, Result};

const WIDTH: usize = 0x10;
const HEIGHT: usize = 0x18;
const RESERVED: usize = 0x20;
const BAYER_PHASE: usize = 0x28;

/// The order of the colours at the start of the Bayer pattern.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BayerPhase {
    /// Red, green, green, blue.
    #[default]
    Rggb = 0,
    /// Green, red, blue, green.
    Grbg = 1,
    /// Green, blue, red, green.
    Gbrg = 2,
    /// Blue, green, green, red.
    Bggr = 3,
}

/// Driver for the demosaic IP, which turns raw Bayer sensor data into RGB.
#[derive(Debug)]
pub struct Demosaic {
    regs: Mmio,
    _ip: Ip,
}

impl Driver for Demosaic {
    const BINDS: &'static [&'static str] = &["xilinx.com:ip:v_demosaic:1.1"];

    fn new(ip: Ip) -> Result<Self> {
        Ok(Self { regs: ip.mmio_at(0)?, _ip: ip })
    }
}

impl Demosaic {
    /// Sets the frame size and Bayer phase, and starts the IP.
    pub fn configure(&mut self, width: u16, height: u16, phase: BayerPhase) -> Result<()> {
        self.regs.write(WIDTH, width.into())?;
        self.regs.write(HEIGHT, height.into())?;
        self.regs.write(RESERVED, 0)?;
        self.regs.write(BAYER_PHASE, phase as u32)?;
        self.regs.write(AP_CTRL, AP_START_AUTO_RESTART)
    }

    /// Changes the Bayer phase, which can be done while running.
    pub fn set_bayer_phase(&mut self, phase: BayerPhase) -> Result<()> {
        self.regs.write(BAYER_PHASE, phase as u32)
    }
}
