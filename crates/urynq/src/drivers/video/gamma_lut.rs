//! Driver for the Xilinx video gamma LUT, as in `pynq.lib.video.gamma_lut`.

use super::common::{AP_CTRL, AP_START_AUTO_RESTART};
use crate::{Driver, Error, Ip, Mmio, Result};

const WIDTH: usize = 0x10;
const HEIGHT: usize = 0x18;
const VIDEO_FORMAT: usize = 0x20;
/// Start of the red, green and blue tables.
const TABLES: [usize; 3] = [0x800, 0x1000, 0x1800];

/// A colour channel of the [`GammaLut`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    /// Red.
    Red,
    /// Green.
    Green,
    /// Blue.
    Blue,
}

/// Driver for the gamma LUT IP, with a table of 256 entries for each channel.
#[derive(Debug)]
pub struct GammaLut {
    regs: Mmio,
    _ip: Ip,
}

impl Driver for GammaLut {
    const BINDS: &'static [&'static str] = &["xilinx.com:ip:v_gamma_lut:1.1"];

    fn new(ip: Ip) -> Result<Self> {
        Ok(Self { regs: ip.mmio_at(0)?, _ip: ip })
    }
}

fn check(black_level: f32, gains: [f32; 3], gamma: f32) -> Result<()> {
    let invalid = |what: &str| Error::Unsupported(what.into());
    if !gains.iter().all(|g| g.is_finite() && *g >= 0.0) {
        return Err(invalid("gains must be finite and not negative"));
    }
    if !(0.0..=255.0).contains(&black_level) {
        return Err(invalid("black_level must be between 0 and 255"));
    }
    if !gamma.is_finite() || gamma <= 0.0 {
        return Err(invalid("gamma must be finite and greater than zero"));
    }
    Ok(())
}

/// The curve of one channel: the pedestal is removed, the gain applied, then the gamma.
fn curve(black_level: f32, gain: f32, gamma: f32) -> [u16; 256] {
    let span = (255.0 - black_level).max(1.0);
    std::array::from_fn(|x| {
        let mut y = ((x as f32 - black_level) * gain / span).clamp(0.0, 1.0);
        if gamma != 1.0 {
            y = y.powf(1.0 / gamma);
        }
        (y * 255.0).round_ties_even() as u16
    })
}

impl GammaLut {
    /// Sets the frame size and the transfer curve, and starts the IP.
    ///
    /// `black_level` is the pedestal to subtract, from 0 to 255. `gains` are for red, green and blue.
    /// A `gamma` of 1 leaves the output linear, and 2.2 approximates sRGB.
    pub fn configure(
        &mut self,
        width: u16,
        height: u16,
        black_level: f32,
        gains: [f32; 3],
        gamma: f32,
    ) -> Result<()> {
        check(black_level, gains, gamma)?;
        self.regs.write(WIDTH, width.into())?;
        self.regs.write(HEIGHT, height.into())?;
        self.regs.write(VIDEO_FORMAT, 0)?;
        self.set_curve(black_level, gains, gamma)?;
        self.regs.write(AP_CTRL, AP_START_AUTO_RESTART)
    }

    /// Writes the transfer curve of [`GammaLut::configure`] to all three tables, which can be done
    /// while running.
    pub(crate) fn set_curve(&mut self, black_level: f32, gains: [f32; 3], gamma: f32) -> Result<()> {
        check(black_level, gains, gamma)?;
        for (channel, gain) in [Channel::Red, Channel::Green, Channel::Blue].into_iter().zip(gains) {
            self.set_lut(channel, &curve(black_level, gain, gamma))?;
        }
        Ok(())
    }

    /// Writes the table of one channel.
    pub fn set_lut(&mut self, channel: Channel, values: &[u16; 256]) -> Result<()> {
        let words: [u32; 128] =
            std::array::from_fn(|i| u32::from(values[2 * i]) | u32::from(values[2 * i + 1]) << 16);
        self.regs.write_words(TABLES[channel as usize], &words)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves() {
        let identity = curve(0.0, 1.0, 1.0);
        assert!(identity.iter().enumerate().all(|(i, &v)| v == i as u16));
        let lifted = curve(16.0, 2.0, 2.2);
        assert_eq!((lifted[16], lifted[255]), (0, 255));
    }
}
