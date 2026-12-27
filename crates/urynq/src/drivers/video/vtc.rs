//! The part of the Xilinx Video Timing Controller driver (`xvtc`) that the DVI frontends use.

use crate::{Mmio, Result};

const CTL: usize = 0x000;
const VER: usize = 0x010;
const DASIZE: usize = 0x020;
const DTSTAT: usize = 0x024;
const GASIZE: usize = 0x060;
const GFENC: usize = 0x068;
const GPOL: usize = 0x06C;
const GHSIZE: usize = 0x070;
const GVSIZE: usize = 0x074;
const GHSYNC: usize = 0x078;
const GVBHOFF: usize = 0x07C;
const GVSYNC: usize = 0x080;
const GVSHOFF: usize = 0x084;
const GVBHOFF_F1: usize = 0x088;
const GVSYNC_F1: usize = 0x08C;
const GVSHOFF_F1: usize = 0x090;
const GASIZE_F1: usize = 0x094;

const CTL_REGISTER_UPDATE: u32 = 0x2;
const CTL_GENERATOR: u32 = 0x4;
const CTL_DETECTOR: u32 = 0x8;
const CTL_ALL_SOURCES: u32 = 0x03FD_EF00;
/// Every source select bit that PYNQ sets: all but the field ID polarity and interlacing.
const CTL_GENERATOR_SOURCES: u32 = 0x03F7_EF00;

const POL_ALL: u32 = 0x7F;
const POL_ACTIVE_CHROMA: u32 = 0x20;
const POL_ACTIVE_VIDEO: u32 = 0x10;
const POL_FIELD_ID: u32 = 0x40;
const POL_HSYNC_HBLANK: u32 = 0x08 | 0x02;
const POL_VSYNC_VBLANK: u32 = 0x04 | 0x01;

const ENC_CPARITY: u32 = 0x100;
const ENC_INTERLACED: u32 = 0x40;

/// Progressive timing of one mode, in pixels and lines.
pub(crate) struct Timing {
    pub(crate) h_active: u32,
    pub(crate) h_front_porch: u32,
    pub(crate) h_sync_width: u32,
    pub(crate) h_back_porch: u32,
    pub(crate) h_sync_positive: bool,
    pub(crate) v_active: u32,
    pub(crate) v_front_porch: u32,
    pub(crate) v_sync_width: u32,
    pub(crate) v_back_porch: u32,
    pub(crate) v_sync_positive: bool,
}

#[derive(Debug)]
pub(crate) struct Vtc(pub(crate) Mmio);

impl Vtc {
    fn set_control(&self, bits: u32) -> Result<()> {
        self.0.write(CTL, self.0.read(CTL)? | bits)
    }

    /// `XVtc_SelfTest`: reads the version. PYNQ ignores the result.
    pub(crate) fn self_test(&self) -> Result<()> {
        self.0.read(VER).map(drop)
    }

    pub(crate) fn enable_register_update(&self) -> Result<()> {
        self.set_control(CTL_REGISTER_UPDATE)
    }

    pub(crate) fn enable_detector(&self) -> Result<()> {
        self.set_control(CTL_DETECTOR)
    }

    pub(crate) fn enable_generator(&self) -> Result<()> {
        self.set_control(CTL_GENERATOR)
    }

    pub(crate) fn disable_generator(&self) -> Result<()> {
        self.0.write(CTL, self.0.read(CTL)? & !CTL_GENERATOR)
    }

    pub(crate) fn locked(&self) -> Result<bool> {
        Ok(self.0.read(DTSTAT)? & 1 != 0)
    }

    /// The detected active width and height.
    pub(crate) fn detected_size(&self) -> Result<(u32, u32)> {
        let size = self.0.read(DASIZE)?;
        Ok((size & 0x3FFF, (size >> 16) & 0x3FFF))
    }

    /// `XVtc_SetSource` with PYNQ's selection: the generator registers are the source of everything.
    pub(crate) fn select_generator_sources(&self) -> Result<()> {
        let control = self.0.read(CTL)? & !CTL_ALL_SOURCES;
        self.0.write(CTL, control | CTL_GENERATOR_SOURCES)
    }

    /// `XVtc_SetGeneratorTiming`.
    pub(crate) fn set_generator_timing(&self, t: &Timing) -> Result<()> {
        let h_front = t.h_active;
        let h_sync = h_front + t.h_front_porch;
        let h_back = h_sync + t.h_sync_width;
        let h_total = h_back + t.h_back_porch;
        let v_front = t.v_active;
        let v_sync = v_front + t.v_front_porch - 1;
        let v_back = v_sync + t.v_sync_width;
        let v_total = v_back + t.v_back_porch + 1;

        // SetPolarity.
        let mut polarity = self.0.read(GPOL)? & !POL_ALL;
        polarity |= POL_ACTIVE_CHROMA | POL_ACTIVE_VIDEO | POL_FIELD_ID;
        if t.v_sync_positive {
            polarity |= POL_VSYNC_VBLANK;
        }
        if t.h_sync_positive {
            polarity |= POL_HSYNC_HBLANK;
        }
        self.0.write(GPOL, polarity)?;

        // SetGenerator.
        let pair = |start: u32, end: u32| (start & 0x3FFF) | ((end & 0x3FFF) << 16);
        self.0.write(GHSIZE, h_total & 0x3FFF)?;
        self.0.write(GVSIZE, pair(v_total, v_total))?;
        self.0.write(GASIZE, pair(h_front, v_front))?;
        self.0.write(GASIZE_F1, pair(0, v_front))?;
        self.0.write(GHSYNC, pair(h_sync, h_back))?;
        self.0.write(GVSYNC, pair(v_sync, v_back))?;
        self.0.write(GVSYNC_F1, pair(v_sync, v_back))?;
        let encoding = self.0.read(GFENC)? & !ENC_CPARITY & !ENC_INTERLACED;
        self.0.write(GFENC, encoding)?;

        // The driver writes the horizontal offsets at the end of SetGenerator and once more after it.
        for _ in 0..2 {
            self.0.write(GVBHOFF, pair(h_front, h_front))?;
            self.0.write(GVSHOFF, pair(h_sync, h_sync))?;
            self.0.write(GVBHOFF_F1, pair(h_front, h_front))?;
            self.0.write(GVSHOFF_F1, pair(h_sync, h_sync))?;
        }
        Ok(())
    }
}
