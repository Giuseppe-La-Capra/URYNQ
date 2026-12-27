//! The RF data converters of RFSoCs: PYNQ's `xrfdc`, with the `rfdc` feature.
//!
//! Like PYNQ, this wraps AMD's C driver, and has the same layout: an [`Rfdc`] has ADC and DAC tiles,
//! and each tile has four blocks. A property `X` of PYNQ is a method `x()` here, with `set_x(value)` if
//! it can be written; other functions keep their names in snake case. The documentation of the C
//! function, named on each method, applies.
//!
//! ```no_run
//! use urynq::rfdc::Rfdc;
//! # fn example(overlay: urynq::Overlay) -> urynq::Result<()> {
//! let rfdc: Rfdc = overlay.ip("usp_rf_data_converter_0")?;
//! let rate = rfdc.dac_tile(0).pll_config()?.SampleRate;
//! rfdc.adc_tile(0).block(1).set_nyquist_zone(2)?;
//! let mut sync = Rfdc::multi_converter_init(0, None, None)?;
//! sync.Tiles = 0b0101;
//! rfdc.multi_converter_sync(1, &mut sync)?;
//! # Ok(()) }
//! ```

mod generated;

use std::{
    ffi::{c_char, c_int, c_ulong, c_void, CStr},
    sync::Mutex,
};

pub use generated::*;

use crate::{hwh::Parameters, Driver, Error, Ip, Mmio, Result};

/// The type of tile in the C driver.
const ADC_TILE: u32 = 0;
const DAC_TILE: u32 = 1;

/// The C driver's `XRFdc`.
#[repr(C)]
pub(crate) struct Instance {
    _opaque: [u8; 0],
}

extern "C" {
    static urynq_rfdc_sizes: [usize; generated::SIZES.len()];
    fn urynq_rfdc_new(registers: *mut c_void, config: *mut Config) -> *mut Instance;
    fn urynq_rfdc_free(rfdc: *mut Instance);
    fn XRFdc_GetDriverVersion() -> f64;
    fn XRFdc_MultiConverter_Init(
        s: *mut MultiConverterSyncConfig,
        pll: *mut c_int,
        t1: *mut c_int,
        tile: u32,
    ) -> u32;
    fn XRFdc_SetThresholdClrMode(
        inst: *mut Instance,
        tile: u32,
        block: u32,
        threshold: u32,
        mode: u32,
    ) -> u32;
    fn XRFdc_ThresholdStickyClear(inst: *mut Instance, tile: u32, block: u32, threshold: u32) -> u32;
}

/// Called by the C driver for its messages, which PYNQ shows in its exceptions.
#[no_mangle]
extern "C" fn urynq_rfdc_message(level: c_int, message: *const c_char) {
    // SAFETY: the glue passes a terminated string in a local buffer.
    let message = unsafe { CStr::from_ptr(message) }.to_string_lossy();
    let message = message.trim();
    match level {
        0..=3 => log::error!(target: "urynq::rfdc", "{message}"),
        4 => log::warn!(target: "urynq::rfdc", "{message}"),
        5 | 6 => log::info!(target: "urynq::rfdc", "{message}"),
        _ => log::debug!(target: "urynq::rfdc", "{message}"),
    }
}

/// The driver for `usp_rf_data_converter` 2.3, 2.4 and 2.6.
pub struct Rfdc {
    /// The C driver keeps state and is not thread-safe, so calls take turns.
    instance: Mutex<*mut Instance>,
    _config: Box<Config>,
    _registers: Mmio,
    path: String,
    _ip: Ip,
}

// SAFETY: the instance is only used while the mutex is held.
unsafe impl Send for Rfdc {}
unsafe impl Sync for Rfdc {}

impl Driver for Rfdc {
    const BINDS: &'static [&'static str] = &[
        "xilinx.com:ip:usp_rf_data_converter:2.6",
        "xilinx.com:ip:usp_rf_data_converter:2.4",
        "xilinx.com:ip:usp_rf_data_converter:2.3",
    ];

    fn new(ip: Ip) -> Result<Self> {
        // SAFETY: a constant array in the glue.
        let sizes = unsafe { urynq_rfdc_sizes };
        if sizes != generated::SIZES {
            return Err(Error::Unsupported(format!(
                "C structures of {sizes:?} bytes, not {:?}",
                generated::SIZES
            )));
        }
        let registers = ip.mmio_at(0)?;
        let mut config = Box::new(config(&ip.module().parameters)?);
        let base = registers.reg(0)?.as_ptr();
        config.BaseAddr = base as c_ulong;
        // SAFETY: `registers` maps the IP and is kept as long as the instance.
        let instance = unsafe { urynq_rfdc_new(base.cast(), &mut *config) };
        if instance.is_null() {
            return Err(Error::Rfdc {
                path: ip.module().path.clone(),
                reason: "CfgInitialize failed".into(),
            });
        }
        let path = ip.module().path.clone();
        Ok(Self { instance: Mutex::new(instance), _config: config, _registers: registers, path, _ip: ip })
    }
}

impl Drop for Rfdc {
    fn drop(&mut self) {
        let instance = *self.instance.get_mut().unwrap_or_else(|e| e.into_inner());
        // SAFETY: made by `urynq_rfdc_new` and not used afterwards.
        unsafe { urynq_rfdc_free(instance) }
    }
}

impl Rfdc {
    fn with<T>(&self, f: impl FnOnce(*mut Instance) -> T) -> T {
        f(*self.instance.lock().unwrap_or_else(|e| e.into_inner()))
    }

    fn check(&self, function: &str, status: u32) -> Result<()> {
        if status == 0 {
            return Ok(());
        }
        let reason = format!("XRFdc_{function} failed ({status:#x}); the log has the driver's messages");
        Err(Error::Rfdc { path: self.path.clone(), reason })
    }

    /// ADC tile 0 to 3.
    pub fn adc_tile(&self, tile: u32) -> AdcTile<'_> {
        AdcTile { rfdc: self, ty: ADC_TILE, tile }
    }

    /// DAC tile 0 to 3.
    pub fn dac_tile(&self, tile: u32) -> DacTile<'_> {
        DacTile { rfdc: self, ty: DAC_TILE, tile }
    }

    /// `XRFdc_GetDriverVersion`.
    pub fn driver_version() -> f64 {
        // SAFETY: no arguments.
        unsafe { XRFdc_GetDriverVersion() }
    }

    /// `XRFdc_MultiConverter_Init`, with the optional PLL and T1 codes of the four tiles.
    pub fn multi_converter_init(
        ref_tile: u32,
        pll_codes: Option<[c_int; 4]>,
        t1_codes: Option<[c_int; 4]>,
    ) -> Result<MultiConverterSyncConfig> {
        let mut s = MultiConverterSyncConfig::default();
        let (mut pll, mut t1) = (pll_codes.unwrap_or_default(), t1_codes.unwrap_or_default());
        let ptr = |codes: &Option<_>, array: &mut [c_int; 4]| {
            if codes.is_some() {
                array.as_mut_ptr()
            } else {
                std::ptr::null_mut()
            }
        };
        let (pll_ptr, t1_ptr) = (ptr(&pll_codes, &mut pll), ptr(&t1_codes, &mut t1));
        // SAFETY: the arrays have four entries or are null, as the C driver expects.
        let status = unsafe { XRFdc_MultiConverter_Init(&mut s, pll_ptr, t1_ptr, ref_tile) };
        if status != 0 {
            return Err(Error::Unsupported(format!("XRFdc_MultiConverter_Init failed ({status:#x})")));
        }
        Ok(s)
    }
}

macro_rules! tile {
    ($tile:ident, $block:ident, $what:literal) => {
        #[doc = concat!("An ", $what, " tile.")]
        #[derive(Clone, Copy)]
        pub struct $tile<'a> {
            rfdc: &'a Rfdc,
            ty: u32,
            tile: u32,
        }

        impl<'a> $tile<'a> {
            /// Block 0 to 3 of the tile.
            pub fn block(&self, block: u32) -> $block<'a> {
                $block { rfdc: self.rfdc, ty: self.ty, tile: self.tile, block }
            }
        }

        #[doc = concat!("An ", $what, " block.")]
        #[derive(Clone, Copy)]
        pub struct $block<'a> {
            rfdc: &'a Rfdc,
            ty: u32,
            tile: u32,
            block: u32,
        }
    };
}
tile!(AdcTile, AdcBlock, "ADC");
tile!(DacTile, DacBlock, "DAC");

impl AdcBlock<'_> {
    /// Threshold 0 or 1 of the block.
    pub fn threshold(&self, index: u32) -> Threshold<'_> {
        Threshold { block: *self, index }
    }
}

/// One of the two thresholds of an ADC block.
pub struct Threshold<'a> {
    block: AdcBlock<'a>,
    index: u32,
}

/// The settings of one threshold, named as in `XRFdc_Threshold_Settings`.
#[allow(non_snake_case, missing_docs)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ThresholdValues {
    pub ThresholdMode: u32,
    pub ThresholdAvgVal: u32,
    pub ThresholdUnderVal: u32,
    pub ThresholdOverVal: u32,
}

impl Threshold<'_> {
    fn call(&self, name: &str, f: impl FnOnce(*mut Instance, u32, u32) -> u32) -> Result<()> {
        let b = &self.block;
        let status = b.rfdc.with(|inst| f(inst, b.tile, b.block));
        b.rfdc.check(name, status)
    }

    /// `XRFdc_SetThresholdClrMode`.
    pub fn set_clr_mode(&self, clr_mode: u32) -> Result<()> {
        let n = self.index + 1;
        // SAFETY: a valid instance.
        self.call("SetThresholdClrMode", |i, t, b| unsafe { XRFdc_SetThresholdClrMode(i, t, b, n, clr_mode) })
    }

    /// `XRFdc_ThresholdStickyClear`.
    pub fn sticky_clear(&self) -> Result<()> {
        let n = self.index + 1;
        // SAFETY: a valid instance.
        self.call("ThresholdStickyClear", |i, t, b| unsafe { XRFdc_ThresholdStickyClear(i, t, b, n) })
    }

    /// This threshold's part of `XRFdc_GetThresholdSettings`.
    pub fn settings(&self) -> Result<ThresholdValues> {
        let s = self.block.threshold_settings()?;
        let i = self.index as usize & 1;
        Ok(ThresholdValues {
            ThresholdMode: s.ThresholdMode[i],
            ThresholdAvgVal: s.ThresholdAvgVal[i],
            ThresholdUnderVal: s.ThresholdUnderVal[i],
            ThresholdOverVal: s.ThresholdOverVal[i],
        })
    }

    /// Changes only this threshold, with `XRFdc_SetThresholdSettings`.
    pub fn set_settings(&self, v: ThresholdValues) -> Result<()> {
        let i = self.index as usize & 1;
        let mut s = ThresholdSettings { UpdateThreshold: self.index + 1, ..ThresholdSettings::default() };
        s.ThresholdMode[i] = v.ThresholdMode;
        s.ThresholdAvgVal[i] = v.ThresholdAvgVal;
        s.ThresholdUnderVal[i] = v.ThresholdUnderVal;
        s.ThresholdOverVal[i] = v.ThresholdOverVal;
        self.block.set_threshold_settings(&mut s)
    }
}

/// Fills the configuration from the parameters of the IP, as PYNQ's `xrfdc/config.py`.
fn config(p: &Parameters) -> Result<Config> {
    let int = |name: &str| -> Result<u32> {
        match p.get(name)? {
            "true" => Ok(1),
            "false" => Ok(0),
            _ => Ok(p.int(name)? as u32),
        }
    };
    let int_or = |name: &str, default| if p.contains(name) { int(name) } else { Ok(default) };
    let float = |name: &str| p.parse::<f64>(name);
    let float_or = |name: &str, default| if p.contains(name) { float(name) } else { Ok(default) };
    let mut c = Config {
        ADCType: int("C_High_Speed_ADC")?,
        ADCSysRefSource: int("C_Sysref_Source")?,
        DACSysRefSource: int("C_Sysref_Source")?,
        IPType: int("C_IP_Type")?,
        SiRevision: int("C_Silicon_Revision")?,
        ..Config::default()
    };
    for i in 0..4 {
        let d = &mut c.DACTile_Config[i];
        let n = |f: &str| format!("C_DAC{i}_{f}");
        (d.Enable, d.PLLEnable) = (int(&n("Enable"))?, int(&n("PLL_Enable"))?);
        (d.SamplingRate, d.RefClkFreq) = (float(&n("Sampling_Rate"))?, float(&n("Refclk_Freq"))?);
        (d.FabClkFreq, d.MaxSampleRate) = (float(&n("Fabric_Freq"))?, float(&n("Fs_Max"))?);
        (d.FeedbackDiv, d.OutputDiv) = (int(&n("FBDIV"))?, int(&n("OutDiv"))?);
        (d.RefClkDiv, d.MultibandConfig) = (int(&n("Refclk_Div"))?, int(&n("Band"))?);
        (d.NumSlices, d.LinkCoupling) = (int(&n("Slices"))?, int_or(&n("Link_Coupling"), 0)?);
        for j in 0..4 {
            let b = |f: &str| format!("C_DAC_{f}{i}{j}");
            let a = &mut d.DACBlock_Analog_Config[j];
            a.BlockAvailable = int(&format!("C_DAC_Slice{i}{j}_Enable"))?;
            (a.InvSyncEnable, a.MixMode) = (int(&b("Invsinc_Ctrl"))?, int(&b("Mixer_Mode"))?);
            a.DecoderMode = int(&b("Decoder_Mode"))?;
            let g = &mut d.DACBlock_Digital_Config[j];
            (g.MixerInputDataType, g.DataWidth) = (int(&b("Data_Type"))?, int(&b("Data_Width"))?);
            (g.InterpolationMode, g.MixerType) = (int(&b("Interpolation_Mode"))?, int(&b("Mixer_Type"))?);
            g.NCOFreq = float_or(&b("NCO_Freq"), 0.0)?;
        }
        let a = &mut c.ADCTile_Config[i];
        let n = |f: &str| format!("C_ADC{i}_{f}");
        (a.Enable, a.PLLEnable) = (int(&n("Enable"))?, int(&n("PLL_Enable"))?);
        (a.SamplingRate, a.RefClkFreq) = (float(&n("Sampling_Rate"))?, float(&n("Refclk_Freq"))?);
        (a.FabClkFreq, a.MaxSampleRate) = (float(&n("Fabric_Freq"))?, float(&n("Fs_Max"))?);
        (a.FeedbackDiv, a.OutputDiv) = (int(&n("FBDIV"))?, int(&n("OutDiv"))?);
        (a.RefClkDiv, a.MultibandConfig) = (int(&n("Refclk_Div"))?, int(&n("Band"))?);
        a.NumSlices = int(&n("Slices"))?;
        for j in 0..4 {
            let b = |f: &str| format!("C_ADC_{f}{i}{j}");
            a.ADCBlock_Analog_Config[j].BlockAvailable = int(&format!("C_ADC_Slice{i}{j}_Enable"))?;
            a.ADCBlock_Analog_Config[j].MixMode = int(&b("Mixer_Mode"))?;
            let g = &mut a.ADCBlock_Digital_Config[j];
            (g.MixerInputDataType, g.DataWidth) = (int(&b("Data_Type"))?, int(&b("Data_Width"))?);
            (g.DecimationMode, g.MixerType) = (int(&b("Decimation_Mode"))?, int(&b("Mixer_Type"))?);
            g.NCOFreq = float_or(&b("NCO_Freq"), 0.0)?;
        }
    }
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_matches_the_c_driver() {
        // SAFETY: a constant array in the glue.
        assert_eq!(unsafe { urynq_rfdc_sizes }, generated::SIZES);
        let s = Rfdc::multi_converter_init(1, None, None).unwrap();
        assert_eq!((s.RefTile, s.SysRef_Enable, s.Target_Latency), (1, 1, -1));
    }
}
