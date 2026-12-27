// Generated from xrfdc.h (embeddedsw xilinx_v2025.2) and the lists in PYNQ's xrfdc/__init__.py.
// The names are those of the C driver. Do not edit by hand.

#![allow(
    non_snake_case,
    missing_docs,
    clippy::too_many_arguments,
    clippy::unnecessary_cast,
    clippy::unused_unit
)]

#[allow(unused_imports)]
use std::ffi::{c_int, c_ulong, c_void};

use super::{AdcBlock, AdcTile, DacBlock, DacTile, Rfdc};
use crate::Result;

/// `XRFdc_BlockStatus`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct BlockStatus {
    pub SamplingFreq: f64,
    pub AnalogDataPathStatus: u32,
    pub DigitalDataPathStatus: u32,
    pub DataPathClocksStatus: u8,
    pub IsFIFOFlagsEnabled: u8,
    pub IsFIFOFlagsAsserted: u8,
}

/// `XRFdc_Mixer_Settings`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct MixerSettings {
    pub Freq: f64,
    pub PhaseOffset: f64,
    pub EventSource: u32,
    pub CoarseMixFreq: u32,
    pub MixerMode: u32,
    pub FineMixerScale: u8,
    pub MixerType: u8,
}

/// `XRFdc_QMC_Settings`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct QMCSettings {
    pub EnablePhase: u32,
    pub EnableGain: u32,
    pub GainCorrectionFactor: f64,
    pub PhaseCorrectionFactor: f64,
    pub OffsetCorrectionFactor: i32,
    pub EventSource: u32,
}

/// `XRFdc_CoarseDelay_Settings`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CoarseDelaySettings {
    pub CoarseDelay: u32,
    pub EventSource: u32,
}

/// `XRFdc_Pwr_Mode_Settings`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct PwrModeSettings {
    pub DisableIPControl: u32,
    pub PwrMode: u32,
}

/// `XRFdc_Cal_Freeze_Settings`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CalFreezeSettings {
    pub CalFrozen: u32,
    pub DisableFreezePin: u32,
    pub FreezeCalibration: u32,
}

/// `XRFdc_DSA_Settings`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct DSASettings {
    pub DisableRTS: u32,
    pub Attenuation: f32,
}

/// `XRFdc_Signal_Detector_Settings`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SignalDetectorSettings {
    pub Mode: u8,
    pub TimeConstant: u8,
    pub Flush: u8,
    pub EnableIntegrator: u8,
    pub Threshold: u16,
    pub ThreshOnTriggerCnt: u16,
    pub ThreshOffTriggerCnt: u16,
    pub HysteresisEnable: u8,
}

/// `XRFdc_Threshold_Settings`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ThresholdSettings {
    pub UpdateThreshold: u32,
    pub ThresholdMode: [u32; 2],
    pub ThresholdAvgVal: [u32; 2],
    pub ThresholdUnderVal: [u32; 2],
    pub ThresholdOverVal: [u32; 2],
}

/// `XRFdc_Calibration_Coefficients`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CalibrationCoefficients {
    pub Coeff0: u32,
    pub Coeff1: u32,
    pub Coeff2: u32,
    pub Coeff3: u32,
    pub Coeff4: u32,
    pub Coeff5: u32,
    pub Coeff6: u32,
    pub Coeff7: u32,
}

/// `XRFdc_PLL_Settings`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct PLLSettings {
    pub Enabled: u32,
    pub RefClkFreq: f64,
    pub SampleRate: f64,
    pub RefClkDivider: u32,
    pub FeedbackDivider: u32,
    pub OutputDivider: u32,
    pub FractionalMode: u32,
    pub FractionalData: u64,
    pub FractWidth: u32,
}

/// `XRFdc_TileStatus`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct TileStatus {
    pub IsEnabled: u32,
    pub TileState: u32,
    pub BlockStatusMask: u8,
    pub PowerUpState: u32,
    pub PLLState: u32,
}

/// `XRFdc_IPStatus`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct IPStatus {
    pub DACTileStatus: [TileStatus; 4],
    pub ADCTileStatus: [TileStatus; 4],
    pub State: u32,
}

/// `XRFdc_Tile_Clock_Settings`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct TileClockSettings {
    pub SourceType: u8,
    pub SourceTile: u8,
    pub PLLEnable: u32,
    pub RefClkFreq: f64,
    pub SampleRate: f64,
    pub DivisionFactor: u8,
    pub DistributedClock: u8,
    pub Delay: u8,
}

/// `XRFdc_Distribution_Info`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct DistributionInfo {
    pub MaxDelay: u8,
    pub MinDelay: u8,
    pub IsDelayBalanced: u8,
    pub Source: u8,
    pub UpperBound: u8,
    pub LowerBound: u8,
    pub ClkSettings: [[TileClockSettings; 4]; 2],
}

/// `XRFdc_Distribution_Settings`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct DistributionSettings {
    pub SourceType: u32,
    pub SourceTileId: u32,
    pub EdgeTileIds: [u32; 2],
    pub EdgeTypes: [u32; 2],
    pub DistRefClkFreq: f64,
    pub DistributedClock: u32,
    pub SampleRates: [[f64; 4]; 2],
    pub ShutdownMode: u32,
    pub Info: DistributionInfo,
}

/// `XRFdc_Distribution_System_Settings`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct DistributionSystemSettings {
    pub Distributions: [DistributionSettings; 8],
}

/// `XRFdc_MTS_DTC_Settings`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct MTSDTCSettings {
    pub RefTile: u32,
    pub IsPLL: u32,
    pub Target: [c_int; 4],
    pub Scan_Mode: c_int,
    pub DTC_Code: [c_int; 4],
    pub Num_Windows: [c_int; 4],
    pub Max_Gap: [c_int; 4],
    pub Min_Gap: [c_int; 4],
    pub Max_Overlap: [c_int; 4],
}

/// `XRFdc_MultiConverter_Sync_Config`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct MultiConverterSyncConfig {
    pub RefTile: u32,
    pub Tiles: u32,
    pub Target_Latency: c_int,
    pub Offset: [c_int; 4],
    pub Latency: [c_int; 4],
    pub Marker_Delay: c_int,
    pub SysRef_Enable: c_int,
    pub DTC_Set_PLL: MTSDTCSettings,
    pub DTC_Set_T1: MTSDTCSettings,
}

/// `XRFdc_DACBlock_AnalogDataPath_Config`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct DACBlockAnalogDataPathConfig {
    pub BlockAvailable: u32,
    pub InvSyncEnable: u32,
    pub MixMode: u32,
    pub DecoderMode: u32,
}

/// `XRFdc_DACBlock_DigitalDataPath_Config`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct DACBlockDigitalDataPathConfig {
    pub MixerInputDataType: u32,
    pub DataWidth: u32,
    pub InterpolationMode: u32,
    pub FifoEnable: u32,
    pub AdderEnable: u32,
    pub MixerType: u32,
    pub NCOFreq: f64,
}

/// `XRFdc_DACTile_Config`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct DACTileConfig {
    pub Enable: u32,
    pub PLLEnable: u32,
    pub SamplingRate: f64,
    pub RefClkFreq: f64,
    pub FabClkFreq: f64,
    pub FeedbackDiv: u32,
    pub OutputDiv: u32,
    pub RefClkDiv: u32,
    pub MultibandConfig: u32,
    pub MaxSampleRate: f64,
    pub NumSlices: u32,
    pub LinkCoupling: u32,
    pub DACBlock_Analog_Config: [DACBlockAnalogDataPathConfig; 4],
    pub DACBlock_Digital_Config: [DACBlockDigitalDataPathConfig; 4],
}

/// `XRFdc_ADCBlock_AnalogDataPath_Config`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ADCBlockAnalogDataPathConfig {
    pub BlockAvailable: u32,
    pub MixMode: u32,
}

/// `XRFdc_ADCBlock_DigitalDataPath_Config`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ADCBlockDigitalDataPathConfig {
    pub MixerInputDataType: u32,
    pub DataWidth: u32,
    pub DecimationMode: u32,
    pub FifoEnable: u32,
    pub MixerType: u32,
    pub NCOFreq: f64,
}

/// `XRFdc_ADCTile_Config`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ADCTileConfig {
    pub Enable: u32,
    pub PLLEnable: u32,
    pub SamplingRate: f64,
    pub RefClkFreq: f64,
    pub FabClkFreq: f64,
    pub FeedbackDiv: u32,
    pub OutputDiv: u32,
    pub RefClkDiv: u32,
    pub MultibandConfig: u32,
    pub MaxSampleRate: f64,
    pub NumSlices: u32,
    pub ADCBlock_Analog_Config: [ADCBlockAnalogDataPathConfig; 4],
    pub ADCBlock_Digital_Config: [ADCBlockDigitalDataPathConfig; 4],
}

/// `XRFdc_Config`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Config {
    pub DeviceId: u32,
    pub BaseAddr: c_ulong,
    pub ADCType: u32,
    pub MasterADCTile: u32,
    pub MasterDACTile: u32,
    pub ADCSysRefSource: u32,
    pub DACSysRefSource: u32,
    pub IPType: u32,
    pub SiRevision: u32,
    pub DACTile_Config: [DACTileConfig; 4],
    pub ADCTile_Config: [ADCTileConfig; 4],
}

/// Sizes of the structures above, in order, to compare with the C compiler's.
pub(crate) const SIZES: [usize; 26] = [
    std::mem::size_of::<BlockStatus>(),
    std::mem::size_of::<MixerSettings>(),
    std::mem::size_of::<QMCSettings>(),
    std::mem::size_of::<CoarseDelaySettings>(),
    std::mem::size_of::<PwrModeSettings>(),
    std::mem::size_of::<CalFreezeSettings>(),
    std::mem::size_of::<DSASettings>(),
    std::mem::size_of::<SignalDetectorSettings>(),
    std::mem::size_of::<ThresholdSettings>(),
    std::mem::size_of::<CalibrationCoefficients>(),
    std::mem::size_of::<PLLSettings>(),
    std::mem::size_of::<TileStatus>(),
    std::mem::size_of::<IPStatus>(),
    std::mem::size_of::<TileClockSettings>(),
    std::mem::size_of::<DistributionInfo>(),
    std::mem::size_of::<DistributionSettings>(),
    std::mem::size_of::<DistributionSystemSettings>(),
    std::mem::size_of::<MTSDTCSettings>(),
    std::mem::size_of::<MultiConverterSyncConfig>(),
    std::mem::size_of::<DACBlockAnalogDataPathConfig>(),
    std::mem::size_of::<DACBlockDigitalDataPathConfig>(),
    std::mem::size_of::<DACTileConfig>(),
    std::mem::size_of::<ADCBlockAnalogDataPathConfig>(),
    std::mem::size_of::<ADCBlockDigitalDataPathConfig>(),
    std::mem::size_of::<ADCTileConfig>(),
    std::mem::size_of::<Config>(),
];

pub(crate) mod ffi {
    use super::*;
    use crate::rfdc::Instance;
    extern "C" {
        pub fn XRFdc_GetBlockStatus(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            Block_Id: u32,
            BlockStatusPtr: *mut BlockStatus,
        ) -> u32;
        pub fn XRFdc_GetMixerSettings(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            Block_Id: u32,
            MixerSettingsPtr: *mut MixerSettings,
        ) -> u32;
        pub fn XRFdc_SetMixerSettings(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            Block_Id: u32,
            MixerSettingsPtr: *mut MixerSettings,
        ) -> u32;
        pub fn XRFdc_GetQMCSettings(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            Block_Id: u32,
            QMCSettingsPtr: *mut QMCSettings,
        ) -> u32;
        pub fn XRFdc_SetQMCSettings(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            Block_Id: u32,
            QMCSettingsPtr: *mut QMCSettings,
        ) -> u32;
        pub fn XRFdc_GetCoarseDelaySettings(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            Block_Id: u32,
            CoarseDelaySettingsPtr: *mut CoarseDelaySettings,
        ) -> u32;
        pub fn XRFdc_SetCoarseDelaySettings(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            Block_Id: u32,
            CoarseDelaySettingsPtr: *mut CoarseDelaySettings,
        ) -> u32;
        pub fn XRFdc_GetNyquistZone(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            Block_Id: u32,
            NyquistZonePtr: *mut u32,
        ) -> u32;
        pub fn XRFdc_SetNyquistZone(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            Block_Id: u32,
            NyquistZone: u32,
        ) -> u32;
        pub fn XRFdc_GetEnabledInterrupts(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            Block_Id: u32,
            IntrMask: *mut u32,
        ) -> u32;
        pub fn XRFdc_GetPwrMode(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            Block_Id: u32,
            SettingsPtr: *mut PwrModeSettings,
        ) -> u32;
        pub fn XRFdc_SetPwrMode(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            Block_Id: u32,
            SettingsPtr: *mut PwrModeSettings,
        ) -> u32;
        pub fn XRFdc_GetCoupling(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            Block_Id: u32,
            ModePtr: *mut u32,
        ) -> u32;
        pub fn XRFdc_GetDecimationFactor(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            DecimationFactorPtr: *mut u32,
        ) -> u32;
        pub fn XRFdc_SetDecimationFactor(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            DecimationFactor: u32,
        ) -> u32;
        pub fn XRFdc_GetCalibrationMode(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            CalibrationModePtr: *mut u8,
        ) -> u32;
        pub fn XRFdc_SetCalibrationMode(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            CalibrationMode: u8,
        ) -> u32;
        pub fn XRFdc_GetFabRdVldWords(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            Block_Id: u32,
            FabricDataRatePtr: *mut u32,
        ) -> u32;
        pub fn XRFdc_SetFabRdVldWords(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            FabricRdVldWords: u32,
        ) -> u32;
        pub fn XRFdc_GetFabWrVldWords(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            Block_Id: u32,
            FabricDataRatePtr: *mut u32,
        ) -> u32;
        pub fn XRFdc_GetDecimationFactorObs(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            DecimationFactorPtr: *mut u32,
        ) -> u32;
        pub fn XRFdc_SetDecimationFactorObs(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            DecimationFactor: u32,
        ) -> u32;
        pub fn XRFdc_GetFabRdVldWordsObs(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            Block_Id: u32,
            FabricDataRatePtr: *mut u32,
        ) -> u32;
        pub fn XRFdc_SetFabRdVldWordsObs(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            FabricRdVldWords: u32,
        ) -> u32;
        pub fn XRFdc_GetFabWrVldWordsObs(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            Block_Id: u32,
            FabricDataRatePtr: *mut u32,
        ) -> u32;
        pub fn XRFdc_GetDither(inst: *mut Instance, Tile_Id: u32, Block_Id: u32, ModePtr: *mut u32) -> u32;
        pub fn XRFdc_SetDither(inst: *mut Instance, Tile_Id: u32, Block_Id: u32, Mode: u32) -> u32;
        pub fn XRFdc_GetCalFreeze(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            CalFreezePtr: *mut CalFreezeSettings,
        ) -> u32;
        pub fn XRFdc_SetCalFreeze(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            CalFreezePtr: *mut CalFreezeSettings,
        ) -> u32;
        pub fn XRFdc_GetDSA(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            SettingsPtr: *mut DSASettings,
        ) -> u32;
        pub fn XRFdc_SetDSA(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            SettingsPtr: *mut DSASettings,
        ) -> u32;
        pub fn XRFdc_GetSignalDetector(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            SettingsPtr: *mut SignalDetectorSettings,
        ) -> u32;
        pub fn XRFdc_SetSignalDetector(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            SettingsPtr: *mut SignalDetectorSettings,
        ) -> u32;
        pub fn XRFdc_GetLinkCoupling(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            ModePtr: *mut u32,
        ) -> u32;
        pub fn XRFdc_GetThresholdSettings(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            ThresholdSettingsPtr: *mut ThresholdSettings,
        ) -> u32;
        pub fn XRFdc_SetThresholdSettings(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            ThresholdSettingsPtr: *mut ThresholdSettings,
        ) -> u32;
        pub fn XRFdc_ResetNCOPhase(inst: *mut Instance, Type: u32, Tile_Id: u32, Block_Id: u32) -> u32;
        pub fn XRFdc_UpdateEvent(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            Block_Id: u32,
            Event: u32,
        ) -> u32;
        pub fn XRFdc_ResetInternalFIFOWidth(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            Block_Id: u32,
        ) -> u32;
        pub fn XRFdc_GetConnectedIData(inst: *mut Instance, Type: u32, Tile_Id: u32, Block_Id: u32) -> c_int;
        pub fn XRFdc_GetConnectedQData(inst: *mut Instance, Type: u32, Tile_Id: u32, Block_Id: u32) -> c_int;
        pub fn XRFdc_GetConnectedIQData(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            Block_Id: u32,
            ConnectedIData: *mut c_int,
            ConnectedQData: *mut c_int,
        ) -> u32;
        pub fn XRFdc_SetConnectedIQData(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            Block_Id: u32,
            ConnectedIData: c_int,
            ConnectedQData: c_int,
        );
        pub fn XRFdc_GetDataType(inst: *mut Instance, Type: u32, Tile_Id: u32, Block_Id: u32) -> u32;
        pub fn XRFdc_GetDataWidth(inst: *mut Instance, Type: u32, Tile_Id: u32, Block_Id: u32) -> u32;
        pub fn XRFdc_IsFifoEnabled(inst: *mut Instance, Type: u32, Tile_Id: u32, Block_Id: u32) -> u32;
        pub fn XRFdc_CheckBlockEnabled(inst: *mut Instance, Type: u32, Tile_Id: u32, Block_Id: u32) -> u32;
        pub fn XRFdc_CheckDigitalPathEnabled(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            Block_Id: u32,
        ) -> u32;
        pub fn XRFdc_Get_BlockBaseAddr(inst: *mut Instance, Type: u32, Tile_Id: u32, Block_Id: u32) -> u32;
        pub fn XRFdc_DisableCoefficientsOverride(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            CalibrationBlock: u32,
        ) -> u32;
        pub fn XRFdc_ResetInternalFIFOWidthObs(inst: *mut Instance, Tile_Id: u32, Block_Id: u32) -> u32;
        pub fn XRFdc_SetCalCoefficients(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            CalibrationBlock: u32,
            CoeffPtr: *mut CalibrationCoefficients,
        ) -> u32;
        pub fn XRFdc_GetCalCoefficients(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            CalibrationBlock: u32,
            CoeffPtr: *mut CalibrationCoefficients,
        ) -> u32;
        pub fn XRFdc_IsADCBlockEnabled(inst: *mut Instance, Tile_Id: u32, Block_Id: u32) -> u32;
        pub fn XRFdc_IsADCDigitalPathEnabled(inst: *mut Instance, Tile_Id: u32, Block_Id: u32) -> u32;
        pub fn XRFdc_GetInterpolationFactor(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            InterpolationFactorPtr: *mut u32,
        ) -> u32;
        pub fn XRFdc_SetInterpolationFactor(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            InterpolationFactor: u32,
        ) -> u32;
        pub fn XRFdc_GetDecoderMode(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            DecoderModePtr: *mut u32,
        ) -> u32;
        pub fn XRFdc_SetDecoderMode(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            DecoderMode: u32,
        ) -> u32;
        pub fn XRFdc_GetOutputCurr(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            OutputCurrPtr: *mut u32,
        ) -> u32;
        pub fn XRFdc_GetInvSincFIR(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            ModePtr: *mut u16,
        ) -> u32;
        pub fn XRFdc_SetInvSincFIR(inst: *mut Instance, Tile_Id: u32, Block_Id: u32, Mode: u16) -> u32;
        pub fn XRFdc_SetFabWrVldWords(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            FabricWrVldWords: u32,
        ) -> u32;
        pub fn XRFdc_GetDataPathMode(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            ModePtr: *mut u32,
        ) -> u32;
        pub fn XRFdc_SetDataPathMode(inst: *mut Instance, Tile_Id: u32, Block_Id: u32, Mode: u32) -> u32;
        pub fn XRFdc_GetIMRPassMode(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            ModePtr: *mut u32,
        ) -> u32;
        pub fn XRFdc_SetIMRPassMode(inst: *mut Instance, Tile_Id: u32, Block_Id: u32, Mode: u32) -> u32;
        pub fn XRFdc_GetDACCompMode(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            EnabledPtr: *mut u32,
        ) -> u32;
        pub fn XRFdc_SetDACCompMode(inst: *mut Instance, Tile_Id: u32, Block_Id: u32, Enable: u32) -> u32;
        pub fn XRFdc_GetDACDataScaler(
            inst: *mut Instance,
            Tile_Id: u32,
            Block_Id: u32,
            EnablePtr: *mut u32,
        ) -> u32;
        pub fn XRFdc_SetDACDataScaler(inst: *mut Instance, Tile_Id: u32, Block_Id: u32, Enable: u32) -> u32;
        pub fn XRFdc_SetDACVOP(inst: *mut Instance, Tile_Id: u32, Block_Id: u32, uACurrent: u32) -> u32;
        pub fn XRFdc_IsDACBlockEnabled(inst: *mut Instance, Tile_Id: u32, Block_Id: u32) -> u32;
        pub fn XRFdc_IsDACDigitalPathEnabled(inst: *mut Instance, Tile_Id: u32, Block_Id: u32) -> u32;
        pub fn XRFdc_GetInverseSincFilter(inst: *mut Instance, Tile_Id: u32, Block_Id: u32) -> u32;
        pub fn XRFdc_GetMixedMode(inst: *mut Instance, Tile_Id: u32, Block_Id: u32) -> u32;
        pub fn XRFdc_GetFabClkOutDiv(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            FabClkDivPtr: *mut u16,
        ) -> u32;
        pub fn XRFdc_SetFabClkOutDiv(inst: *mut Instance, Type: u32, Tile_Id: u32, FabClkDiv: u16) -> u32;
        pub fn XRFdc_GetFIFOStatus(inst: *mut Instance, Type: u32, Tile_Id: u32, EnablePtr: *mut u8) -> u32;
        pub fn XRFdc_GetClockSource(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            ClockSourcePtr: *mut u32,
        ) -> u32;
        pub fn XRFdc_GetPLLLockStatus(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            LockStatusPtr: *mut u32,
        ) -> u32;
        pub fn XRFdc_GetPLLConfig(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            PLLSettings: *mut PLLSettings,
        ) -> u32;
        pub fn XRFdc_GetMTSEnable(inst: *mut Instance, Type: u32, Tile: u32, EnablePtr: *mut u32) -> u32;
        pub fn XRFdc_GetMaxSampleRate(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            MaxSampleRatePtr: *mut f64,
        ) -> u32;
        pub fn XRFdc_GetMinSampleRate(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            MinSampleRatePtr: *mut f64,
        ) -> u32;
        pub fn XRFdc_StartUp(inst: *mut Instance, Type: u32, Tile_Id: c_int) -> u32;
        pub fn XRFdc_Shutdown(inst: *mut Instance, Type: u32, Tile_Id: c_int) -> u32;
        pub fn XRFdc_Reset(inst: *mut Instance, Type: u32, Tile_Id: c_int) -> u32;
        pub fn XRFdc_CustomStartUp(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: c_int,
            StartState: u32,
            EndState: u32,
        ) -> u32;
        pub fn XRFdc_WaitForState(inst: *mut Instance, Type: u32, Tile: u32, State: u32) -> u32;
        pub fn XRFdc_SetupFIFO(inst: *mut Instance, Type: u32, Tile_Id: c_int, Enable: u8) -> u32;
        pub fn XRFdc_DumpRegs(inst: *mut Instance, Type: u32, Tile_Id: c_int);
        pub fn XRFdc_DynamicPLLConfig(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            Source: u8,
            RefClkFreq: f64,
            SamplingRate: f64,
        ) -> u32;
        pub fn XRFdc_MultiBand(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            DigitalDataPathMask: u8,
            MixerInOutDataType: u32,
            DataConverterMask: u32,
        ) -> u32;
        pub fn XRFdc_GetFabClkFreq(inst: *mut Instance, Type: u32, Tile_Id: u32) -> f64;
        pub fn XRFdc_GetMultibandConfig(inst: *mut Instance, Type: u32, Tile_Id: u32) -> u32;
        pub fn XRFdc_CheckTileEnabled(inst: *mut Instance, Type: u32, Tile_Id: u32) -> u32;
        pub fn XRFdc_Get_TileBaseAddr(inst: *mut Instance, Type: u32, Tile_Id: u32) -> u32;
        pub fn XRFdc_SetupFIFOObs(inst: *mut Instance, Type: u32, Tile_Id: c_int, Enable: u8) -> u32;
        pub fn XRFdc_SetupFIFOBoth(inst: *mut Instance, Type: u32, Tile_Id: c_int, Enable: u8) -> u32;
        pub fn XRFdc_GetFIFOStatusObs(
            inst: *mut Instance,
            Type: u32,
            Tile_Id: u32,
            EnablePtr: *mut u8,
        ) -> u32;
        pub fn XRFdc_GetNoOfADCBlocks(inst: *mut Instance, Tile_Id: u32) -> u32;
        pub fn XRFdc_IsHighSpeedADC(inst: *mut Instance, Tile: u32) -> u32;
        pub fn XRFdc_GetNoOfDACBlock(inst: *mut Instance, Tile_Id: u32) -> u32;
        pub fn XRFdc_GetIPStatus(inst: *mut Instance, IPStatusPtr: *mut IPStatus) -> u32;
        pub fn XRFdc_GetClkDistribution(
            inst: *mut Instance,
            DistributionArrayPtr: *mut DistributionSystemSettings,
        ) -> u32;
        pub fn XRFdc_SetClkDistribution(
            inst: *mut Instance,
            DistributionSettingsPtr: *mut DistributionSettings,
        ) -> u32;
        pub fn XRFdc_GetTileLayout(inst: *mut Instance) -> u8;
        pub fn XRFdc_Get_IPBaseAddr(inst: *mut Instance) -> u32;
        pub fn XRFdc_GetMasterTile(inst: *mut Instance, Type: u32) -> u32;
        pub fn XRFdc_GetSysRefSource(inst: *mut Instance, Type: u32) -> u32;
        pub fn XRFdc_RDReg(inst: *mut Instance, BaseAddr: u32, RegAddr: u32, Mask: u16) -> u16;
        pub fn XRFdc_ClrSetReg(inst: *mut Instance, BaseAddr: u32, RegAddr: u32, Mask: u16, Data: u16);
        pub fn XRFdc_ClrReg(inst: *mut Instance, BaseAddr: u32, RegAddr: u32, Mask: u16);
        pub fn XRFdc_MultiConverter_Sync(
            inst: *mut Instance,
            Type: u32,
            ConfigPtr: *mut MultiConverterSyncConfig,
        ) -> u32;
        pub fn XRFdc_MTS_Sysref_Config(
            inst: *mut Instance,
            DACSyncConfigPtr: *mut MultiConverterSyncConfig,
            ADCSyncConfigPtr: *mut MultiConverterSyncConfig,
            SysRefEnable: u32,
        ) -> u32;
    }
}

impl AdcBlock<'_> {
    /// `XRFdc_GetBlockStatus`.
    pub fn block_status(&self) -> Result<BlockStatus> {
        let mut out0 = <BlockStatus>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetBlockStatus(inst, self.ty as u32, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetBlockStatus", status)?;
        Ok(out0)
    }

    /// `XRFdc_GetMixerSettings`.
    pub fn mixer_settings(&self) -> Result<MixerSettings> {
        let mut out0 = <MixerSettings>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetMixerSettings(inst, self.ty as u32, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetMixerSettings", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetMixerSettings`.
    pub fn set_mixer_settings(&self, mixer_settings: &mut MixerSettings) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_SetMixerSettings(inst, self.ty as u32, self.tile as _, self.block as _, mixer_settings)
        });
        self.rfdc.check("SetMixerSettings", status)?;
        Ok(())
    }

    /// `XRFdc_GetQMCSettings`.
    pub fn qmc_settings(&self) -> Result<QMCSettings> {
        let mut out0 = <QMCSettings>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetQMCSettings(inst, self.ty as u32, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetQMCSettings", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetQMCSettings`.
    pub fn set_qmc_settings(&self, qmc_settings: &mut QMCSettings) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_SetQMCSettings(inst, self.ty as u32, self.tile as _, self.block as _, qmc_settings)
        });
        self.rfdc.check("SetQMCSettings", status)?;
        Ok(())
    }

    /// `XRFdc_GetCoarseDelaySettings`.
    pub fn coarse_delay_settings(&self) -> Result<CoarseDelaySettings> {
        let mut out0 = <CoarseDelaySettings>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetCoarseDelaySettings(
                inst,
                self.ty as u32,
                self.tile as _,
                self.block as _,
                &mut out0,
            )
        });
        self.rfdc.check("GetCoarseDelaySettings", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetCoarseDelaySettings`.
    pub fn set_coarse_delay_settings(&self, coarse_delay_settings: &mut CoarseDelaySettings) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_SetCoarseDelaySettings(
                inst,
                self.ty as u32,
                self.tile as _,
                self.block as _,
                coarse_delay_settings,
            )
        });
        self.rfdc.check("SetCoarseDelaySettings", status)?;
        Ok(())
    }

    /// `XRFdc_GetNyquistZone`.
    pub fn nyquist_zone(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetNyquistZone(inst, self.ty as u32, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetNyquistZone", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetNyquistZone`.
    pub fn set_nyquist_zone(&self, nyquist_zone: u32) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_SetNyquistZone(inst, self.ty as u32, self.tile as _, self.block as _, nyquist_zone)
        });
        self.rfdc.check("SetNyquistZone", status)?;
        Ok(())
    }

    /// `XRFdc_GetEnabledInterrupts`.
    pub fn enabled_interrupts(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetEnabledInterrupts(inst, self.ty as u32, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetEnabledInterrupts", status)?;
        Ok(out0)
    }

    /// `XRFdc_GetPwrMode`.
    pub fn pwr_mode(&self) -> Result<PwrModeSettings> {
        let mut out0 = <PwrModeSettings>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetPwrMode(inst, self.ty as u32, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetPwrMode", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetPwrMode`.
    pub fn set_pwr_mode(&self, settings: &mut PwrModeSettings) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_SetPwrMode(inst, self.ty as u32, self.tile as _, self.block as _, settings)
        });
        self.rfdc.check("SetPwrMode", status)?;
        Ok(())
    }

    /// `XRFdc_GetCoupling`.
    pub fn coupling(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetCoupling(inst, self.ty as u32, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetCoupling", status)?;
        Ok(out0)
    }

    /// `XRFdc_GetDecimationFactor`.
    pub fn decimation_factor(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetDecimationFactor(inst, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetDecimationFactor", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetDecimationFactor`.
    pub fn set_decimation_factor(&self, decimation_factor: u32) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_SetDecimationFactor(inst, self.tile as _, self.block as _, decimation_factor)
        });
        self.rfdc.check("SetDecimationFactor", status)?;
        Ok(())
    }

    /// `XRFdc_GetCalibrationMode`.
    pub fn calibration_mode(&self) -> Result<u8> {
        let mut out0 = <u8>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetCalibrationMode(inst, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetCalibrationMode", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetCalibrationMode`.
    pub fn set_calibration_mode(&self, calibration_mode: u8) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_SetCalibrationMode(inst, self.tile as _, self.block as _, calibration_mode)
        });
        self.rfdc.check("SetCalibrationMode", status)?;
        Ok(())
    }

    /// `XRFdc_GetFabRdVldWords`.
    pub fn fab_rd_vld_words(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetFabRdVldWords(inst, self.ty as u32, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetFabRdVldWords", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetFabRdVldWords`.
    pub fn set_fab_rd_vld_words(&self, fabric_rd_vld_words: u32) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_SetFabRdVldWords(inst, self.tile as _, self.block as _, fabric_rd_vld_words)
        });
        self.rfdc.check("SetFabRdVldWords", status)?;
        Ok(())
    }

    /// `XRFdc_GetFabWrVldWords`.
    pub fn fab_wr_vld_words(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetFabWrVldWords(inst, self.ty as u32, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetFabWrVldWords", status)?;
        Ok(out0)
    }

    /// `XRFdc_GetDecimationFactorObs`.
    pub fn decimation_factor_obs(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetDecimationFactorObs(inst, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetDecimationFactorObs", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetDecimationFactorObs`.
    pub fn set_decimation_factor_obs(&self, decimation_factor: u32) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_SetDecimationFactorObs(inst, self.tile as _, self.block as _, decimation_factor)
        });
        self.rfdc.check("SetDecimationFactorObs", status)?;
        Ok(())
    }

    /// `XRFdc_GetFabRdVldWordsObs`.
    pub fn fab_rd_vld_words_obs(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetFabRdVldWordsObs(inst, self.ty as u32, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetFabRdVldWordsObs", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetFabRdVldWordsObs`.
    pub fn set_fab_rd_vld_words_obs(&self, fabric_rd_vld_words: u32) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_SetFabRdVldWordsObs(inst, self.tile as _, self.block as _, fabric_rd_vld_words)
        });
        self.rfdc.check("SetFabRdVldWordsObs", status)?;
        Ok(())
    }

    /// `XRFdc_GetFabWrVldWordsObs`.
    pub fn fab_wr_vld_words_obs(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetFabWrVldWordsObs(inst, self.ty as u32, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetFabWrVldWordsObs", status)?;
        Ok(out0)
    }

    /// `XRFdc_GetDither`.
    pub fn dither(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self
            .rfdc
            .with(|inst| unsafe { ffi::XRFdc_GetDither(inst, self.tile as _, self.block as _, &mut out0) });
        self.rfdc.check("GetDither", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetDither`.
    pub fn set_dither(&self, mode: u32) -> Result<()> {
        let status = self
            .rfdc
            .with(|inst| unsafe { ffi::XRFdc_SetDither(inst, self.tile as _, self.block as _, mode) });
        self.rfdc.check("SetDither", status)?;
        Ok(())
    }

    /// `XRFdc_GetCalFreeze`.
    pub fn cal_freeze(&self) -> Result<CalFreezeSettings> {
        let mut out0 = <CalFreezeSettings>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetCalFreeze(inst, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetCalFreeze", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetCalFreeze`.
    pub fn set_cal_freeze(&self, cal_freeze: &mut CalFreezeSettings) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_SetCalFreeze(inst, self.tile as _, self.block as _, cal_freeze)
        });
        self.rfdc.check("SetCalFreeze", status)?;
        Ok(())
    }

    /// `XRFdc_GetDSA`.
    pub fn dsa(&self) -> Result<DSASettings> {
        let mut out0 = <DSASettings>::default();
        let status = self
            .rfdc
            .with(|inst| unsafe { ffi::XRFdc_GetDSA(inst, self.tile as _, self.block as _, &mut out0) });
        self.rfdc.check("GetDSA", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetDSA`.
    pub fn set_dsa(&self, settings: &mut DSASettings) -> Result<()> {
        let status = self
            .rfdc
            .with(|inst| unsafe { ffi::XRFdc_SetDSA(inst, self.tile as _, self.block as _, settings) });
        self.rfdc.check("SetDSA", status)?;
        Ok(())
    }

    /// `XRFdc_GetSignalDetector`.
    pub fn signal_detector(&self) -> Result<SignalDetectorSettings> {
        let mut out0 = <SignalDetectorSettings>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetSignalDetector(inst, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetSignalDetector", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetSignalDetector`.
    pub fn set_signal_detector(&self, settings: &mut SignalDetectorSettings) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_SetSignalDetector(inst, self.tile as _, self.block as _, settings)
        });
        self.rfdc.check("SetSignalDetector", status)?;
        Ok(())
    }

    /// `XRFdc_GetLinkCoupling`.
    pub fn link_coupling(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetLinkCoupling(inst, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetLinkCoupling", status)?;
        Ok(out0)
    }

    /// `XRFdc_GetThresholdSettings`.
    pub(super) fn threshold_settings(&self) -> Result<ThresholdSettings> {
        let mut out0 = <ThresholdSettings>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetThresholdSettings(inst, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetThresholdSettings", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetThresholdSettings`.
    pub(super) fn set_threshold_settings(&self, threshold_settings: &mut ThresholdSettings) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_SetThresholdSettings(inst, self.tile as _, self.block as _, threshold_settings)
        });
        self.rfdc.check("SetThresholdSettings", status)?;
        Ok(())
    }

    /// `XRFdc_ResetNCOPhase`.
    pub fn reset_nco_phase(&self) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_ResetNCOPhase(inst, self.ty as u32, self.tile as _, self.block as _)
        });
        self.rfdc.check("ResetNCOPhase", status)?;
        Ok(())
    }

    /// `XRFdc_UpdateEvent`.
    pub fn update_event(&self, event: u32) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_UpdateEvent(inst, self.ty as u32, self.tile as _, self.block as _, event)
        });
        self.rfdc.check("UpdateEvent", status)?;
        Ok(())
    }

    /// `XRFdc_ResetInternalFIFOWidth`.
    pub fn reset_internal_fifo_width(&self) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_ResetInternalFIFOWidth(inst, self.ty as u32, self.tile as _, self.block as _)
        });
        self.rfdc.check("ResetInternalFIFOWidth", status)?;
        Ok(())
    }

    /// `XRFdc_GetConnectedIData`.
    pub fn get_connected_i_data(&self) -> c_int {
        self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetConnectedIData(inst, self.ty as u32, self.tile as _, self.block as _)
        })
    }

    /// `XRFdc_GetConnectedQData`.
    pub fn get_connected_q_data(&self) -> c_int {
        self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetConnectedQData(inst, self.ty as u32, self.tile as _, self.block as _)
        })
    }

    /// `XRFdc_GetConnectedIQData`.
    pub fn get_connected_iq_data(&self) -> Result<(c_int, c_int)> {
        let mut out0 = <c_int>::default();
        let mut out1 = <c_int>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetConnectedIQData(
                inst,
                self.ty as u32,
                self.tile as _,
                self.block as _,
                &mut out0,
                &mut out1,
            )
        });
        self.rfdc.check("GetConnectedIQData", status)?;
        Ok((out0, out1))
    }

    /// `XRFdc_SetConnectedIQData`.
    pub fn set_connected_iq_data(&self, connected_i_data: c_int, connected_q_data: c_int) -> () {
        self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_SetConnectedIQData(
                inst,
                self.ty as u32,
                self.tile as _,
                self.block as _,
                connected_i_data,
                connected_q_data,
            )
        })
    }

    /// `XRFdc_GetDataType`.
    pub fn get_data_type(&self) -> u32 {
        self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetDataType(inst, self.ty as u32, self.tile as _, self.block as _)
        })
    }

    /// `XRFdc_GetDataWidth`.
    pub fn get_data_width(&self) -> u32 {
        self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetDataWidth(inst, self.ty as u32, self.tile as _, self.block as _)
        })
    }

    /// `XRFdc_IsFifoEnabled`.
    pub fn is_fifo_enabled(&self) -> u32 {
        self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_IsFifoEnabled(inst, self.ty as u32, self.tile as _, self.block as _)
        })
    }

    /// `XRFdc_CheckBlockEnabled`.
    pub fn check_block_enabled(&self) -> u32 {
        self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_CheckBlockEnabled(inst, self.ty as u32, self.tile as _, self.block as _)
        })
    }

    /// `XRFdc_CheckDigitalPathEnabled`.
    pub fn check_digital_path_enabled(&self) -> u32 {
        self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_CheckDigitalPathEnabled(inst, self.ty as u32, self.tile as _, self.block as _)
        })
    }

    /// `XRFdc_Get_BlockBaseAddr`.
    pub fn get_block_base_addr(&self) -> u32 {
        self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_Get_BlockBaseAddr(inst, self.ty as u32, self.tile as _, self.block as _)
        })
    }

    /// `XRFdc_DisableCoefficientsOverride`.
    pub fn disable_coefficients_override(&self, calibration_block: u32) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_DisableCoefficientsOverride(inst, self.tile as _, self.block as _, calibration_block)
        });
        self.rfdc.check("DisableCoefficientsOverride", status)?;
        Ok(())
    }

    /// `XRFdc_ResetInternalFIFOWidthObs`.
    pub fn reset_internal_fifo_width_obs(&self) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_ResetInternalFIFOWidthObs(inst, self.tile as _, self.block as _)
        });
        self.rfdc.check("ResetInternalFIFOWidthObs", status)?;
        Ok(())
    }

    /// `XRFdc_SetCalCoefficients`.
    pub fn set_cal_coefficients(
        &self,
        calibration_block: u32,
        coeff: &mut CalibrationCoefficients,
    ) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_SetCalCoefficients(inst, self.tile as _, self.block as _, calibration_block, coeff)
        });
        self.rfdc.check("SetCalCoefficients", status)?;
        Ok(())
    }

    /// `XRFdc_GetCalCoefficients`.
    pub fn get_cal_coefficients(&self, calibration_block: u32) -> Result<CalibrationCoefficients> {
        let mut out0 = <CalibrationCoefficients>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetCalCoefficients(inst, self.tile as _, self.block as _, calibration_block, &mut out0)
        });
        self.rfdc.check("GetCalCoefficients", status)?;
        Ok(out0)
    }

    /// `XRFdc_IsADCBlockEnabled`.
    pub fn is_adc_block_enabled(&self) -> u32 {
        self.rfdc.with(|inst| unsafe { ffi::XRFdc_IsADCBlockEnabled(inst, self.tile as _, self.block as _) })
    }

    /// `XRFdc_IsADCDigitalPathEnabled`.
    pub fn is_adc_digital_path_enabled(&self) -> u32 {
        self.rfdc
            .with(|inst| unsafe { ffi::XRFdc_IsADCDigitalPathEnabled(inst, self.tile as _, self.block as _) })
    }
}

impl DacBlock<'_> {
    /// `XRFdc_GetBlockStatus`.
    pub fn block_status(&self) -> Result<BlockStatus> {
        let mut out0 = <BlockStatus>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetBlockStatus(inst, self.ty as u32, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetBlockStatus", status)?;
        Ok(out0)
    }

    /// `XRFdc_GetMixerSettings`.
    pub fn mixer_settings(&self) -> Result<MixerSettings> {
        let mut out0 = <MixerSettings>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetMixerSettings(inst, self.ty as u32, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetMixerSettings", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetMixerSettings`.
    pub fn set_mixer_settings(&self, mixer_settings: &mut MixerSettings) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_SetMixerSettings(inst, self.ty as u32, self.tile as _, self.block as _, mixer_settings)
        });
        self.rfdc.check("SetMixerSettings", status)?;
        Ok(())
    }

    /// `XRFdc_GetQMCSettings`.
    pub fn qmc_settings(&self) -> Result<QMCSettings> {
        let mut out0 = <QMCSettings>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetQMCSettings(inst, self.ty as u32, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetQMCSettings", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetQMCSettings`.
    pub fn set_qmc_settings(&self, qmc_settings: &mut QMCSettings) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_SetQMCSettings(inst, self.ty as u32, self.tile as _, self.block as _, qmc_settings)
        });
        self.rfdc.check("SetQMCSettings", status)?;
        Ok(())
    }

    /// `XRFdc_GetCoarseDelaySettings`.
    pub fn coarse_delay_settings(&self) -> Result<CoarseDelaySettings> {
        let mut out0 = <CoarseDelaySettings>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetCoarseDelaySettings(
                inst,
                self.ty as u32,
                self.tile as _,
                self.block as _,
                &mut out0,
            )
        });
        self.rfdc.check("GetCoarseDelaySettings", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetCoarseDelaySettings`.
    pub fn set_coarse_delay_settings(&self, coarse_delay_settings: &mut CoarseDelaySettings) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_SetCoarseDelaySettings(
                inst,
                self.ty as u32,
                self.tile as _,
                self.block as _,
                coarse_delay_settings,
            )
        });
        self.rfdc.check("SetCoarseDelaySettings", status)?;
        Ok(())
    }

    /// `XRFdc_GetNyquistZone`.
    pub fn nyquist_zone(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetNyquistZone(inst, self.ty as u32, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetNyquistZone", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetNyquistZone`.
    pub fn set_nyquist_zone(&self, nyquist_zone: u32) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_SetNyquistZone(inst, self.ty as u32, self.tile as _, self.block as _, nyquist_zone)
        });
        self.rfdc.check("SetNyquistZone", status)?;
        Ok(())
    }

    /// `XRFdc_GetEnabledInterrupts`.
    pub fn enabled_interrupts(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetEnabledInterrupts(inst, self.ty as u32, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetEnabledInterrupts", status)?;
        Ok(out0)
    }

    /// `XRFdc_GetPwrMode`.
    pub fn pwr_mode(&self) -> Result<PwrModeSettings> {
        let mut out0 = <PwrModeSettings>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetPwrMode(inst, self.ty as u32, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetPwrMode", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetPwrMode`.
    pub fn set_pwr_mode(&self, settings: &mut PwrModeSettings) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_SetPwrMode(inst, self.ty as u32, self.tile as _, self.block as _, settings)
        });
        self.rfdc.check("SetPwrMode", status)?;
        Ok(())
    }

    /// `XRFdc_GetCoupling`.
    pub fn coupling(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetCoupling(inst, self.ty as u32, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetCoupling", status)?;
        Ok(out0)
    }

    /// `XRFdc_GetInterpolationFactor`.
    pub fn interpolation_factor(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetInterpolationFactor(inst, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetInterpolationFactor", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetInterpolationFactor`.
    pub fn set_interpolation_factor(&self, interpolation_factor: u32) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_SetInterpolationFactor(inst, self.tile as _, self.block as _, interpolation_factor)
        });
        self.rfdc.check("SetInterpolationFactor", status)?;
        Ok(())
    }

    /// `XRFdc_GetDecoderMode`.
    pub fn decoder_mode(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetDecoderMode(inst, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetDecoderMode", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetDecoderMode`.
    pub fn set_decoder_mode(&self, decoder_mode: u32) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_SetDecoderMode(inst, self.tile as _, self.block as _, decoder_mode)
        });
        self.rfdc.check("SetDecoderMode", status)?;
        Ok(())
    }

    /// `XRFdc_GetOutputCurr`.
    pub fn output_curr(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetOutputCurr(inst, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetOutputCurr", status)?;
        Ok(out0)
    }

    /// `XRFdc_GetInvSincFIR`.
    pub fn inv_sinc_fir(&self) -> Result<u16> {
        let mut out0 = <u16>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetInvSincFIR(inst, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetInvSincFIR", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetInvSincFIR`.
    pub fn set_inv_sinc_fir(&self, mode: u16) -> Result<()> {
        let status = self
            .rfdc
            .with(|inst| unsafe { ffi::XRFdc_SetInvSincFIR(inst, self.tile as _, self.block as _, mode) });
        self.rfdc.check("SetInvSincFIR", status)?;
        Ok(())
    }

    /// `XRFdc_GetFabRdVldWords`.
    pub fn fab_rd_vld_words(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetFabRdVldWords(inst, self.ty as u32, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetFabRdVldWords", status)?;
        Ok(out0)
    }

    /// `XRFdc_GetFabWrVldWords`.
    pub fn fab_wr_vld_words(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetFabWrVldWords(inst, self.ty as u32, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetFabWrVldWords", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetFabWrVldWords`.
    pub fn set_fab_wr_vld_words(&self, fabric_wr_vld_words: u32) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_SetFabWrVldWords(inst, self.tile as _, self.block as _, fabric_wr_vld_words)
        });
        self.rfdc.check("SetFabWrVldWords", status)?;
        Ok(())
    }

    /// `XRFdc_GetDataPathMode`.
    pub fn data_path_mode(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetDataPathMode(inst, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetDataPathMode", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetDataPathMode`.
    pub fn set_data_path_mode(&self, mode: u32) -> Result<()> {
        let status = self
            .rfdc
            .with(|inst| unsafe { ffi::XRFdc_SetDataPathMode(inst, self.tile as _, self.block as _, mode) });
        self.rfdc.check("SetDataPathMode", status)?;
        Ok(())
    }

    /// `XRFdc_GetIMRPassMode`.
    pub fn imr_pass_mode(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetIMRPassMode(inst, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetIMRPassMode", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetIMRPassMode`.
    pub fn set_imr_pass_mode(&self, mode: u32) -> Result<()> {
        let status = self
            .rfdc
            .with(|inst| unsafe { ffi::XRFdc_SetIMRPassMode(inst, self.tile as _, self.block as _, mode) });
        self.rfdc.check("SetIMRPassMode", status)?;
        Ok(())
    }

    /// `XRFdc_GetDACCompMode`.
    pub fn dac_comp_mode(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetDACCompMode(inst, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetDACCompMode", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetDACCompMode`.
    pub fn set_dac_comp_mode(&self, enable: u32) -> Result<()> {
        let status = self
            .rfdc
            .with(|inst| unsafe { ffi::XRFdc_SetDACCompMode(inst, self.tile as _, self.block as _, enable) });
        self.rfdc.check("SetDACCompMode", status)?;
        Ok(())
    }

    /// `XRFdc_GetDACDataScaler`.
    pub fn dac_data_scaler(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetDACDataScaler(inst, self.tile as _, self.block as _, &mut out0)
        });
        self.rfdc.check("GetDACDataScaler", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetDACDataScaler`.
    pub fn set_dac_data_scaler(&self, enable: u32) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_SetDACDataScaler(inst, self.tile as _, self.block as _, enable)
        });
        self.rfdc.check("SetDACDataScaler", status)?;
        Ok(())
    }

    /// `XRFdc_ResetNCOPhase`.
    pub fn reset_nco_phase(&self) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_ResetNCOPhase(inst, self.ty as u32, self.tile as _, self.block as _)
        });
        self.rfdc.check("ResetNCOPhase", status)?;
        Ok(())
    }

    /// `XRFdc_UpdateEvent`.
    pub fn update_event(&self, event: u32) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_UpdateEvent(inst, self.ty as u32, self.tile as _, self.block as _, event)
        });
        self.rfdc.check("UpdateEvent", status)?;
        Ok(())
    }

    /// `XRFdc_ResetInternalFIFOWidth`.
    pub fn reset_internal_fifo_width(&self) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_ResetInternalFIFOWidth(inst, self.ty as u32, self.tile as _, self.block as _)
        });
        self.rfdc.check("ResetInternalFIFOWidth", status)?;
        Ok(())
    }

    /// `XRFdc_GetConnectedIData`.
    pub fn get_connected_i_data(&self) -> c_int {
        self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetConnectedIData(inst, self.ty as u32, self.tile as _, self.block as _)
        })
    }

    /// `XRFdc_GetConnectedQData`.
    pub fn get_connected_q_data(&self) -> c_int {
        self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetConnectedQData(inst, self.ty as u32, self.tile as _, self.block as _)
        })
    }

    /// `XRFdc_GetConnectedIQData`.
    pub fn get_connected_iq_data(&self) -> Result<(c_int, c_int)> {
        let mut out0 = <c_int>::default();
        let mut out1 = <c_int>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetConnectedIQData(
                inst,
                self.ty as u32,
                self.tile as _,
                self.block as _,
                &mut out0,
                &mut out1,
            )
        });
        self.rfdc.check("GetConnectedIQData", status)?;
        Ok((out0, out1))
    }

    /// `XRFdc_SetConnectedIQData`.
    pub fn set_connected_iq_data(&self, connected_i_data: c_int, connected_q_data: c_int) -> () {
        self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_SetConnectedIQData(
                inst,
                self.ty as u32,
                self.tile as _,
                self.block as _,
                connected_i_data,
                connected_q_data,
            )
        })
    }

    /// `XRFdc_GetDataType`.
    pub fn get_data_type(&self) -> u32 {
        self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetDataType(inst, self.ty as u32, self.tile as _, self.block as _)
        })
    }

    /// `XRFdc_GetDataWidth`.
    pub fn get_data_width(&self) -> u32 {
        self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetDataWidth(inst, self.ty as u32, self.tile as _, self.block as _)
        })
    }

    /// `XRFdc_IsFifoEnabled`.
    pub fn is_fifo_enabled(&self) -> u32 {
        self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_IsFifoEnabled(inst, self.ty as u32, self.tile as _, self.block as _)
        })
    }

    /// `XRFdc_CheckBlockEnabled`.
    pub fn check_block_enabled(&self) -> u32 {
        self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_CheckBlockEnabled(inst, self.ty as u32, self.tile as _, self.block as _)
        })
    }

    /// `XRFdc_CheckDigitalPathEnabled`.
    pub fn check_digital_path_enabled(&self) -> u32 {
        self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_CheckDigitalPathEnabled(inst, self.ty as u32, self.tile as _, self.block as _)
        })
    }

    /// `XRFdc_Get_BlockBaseAddr`.
    pub fn get_block_base_addr(&self) -> u32 {
        self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_Get_BlockBaseAddr(inst, self.ty as u32, self.tile as _, self.block as _)
        })
    }

    /// `XRFdc_SetDACVOP`.
    pub fn set_dacvop(&self, u_a_current: u32) -> Result<()> {
        let status = self
            .rfdc
            .with(|inst| unsafe { ffi::XRFdc_SetDACVOP(inst, self.tile as _, self.block as _, u_a_current) });
        self.rfdc.check("SetDACVOP", status)?;
        Ok(())
    }

    /// `XRFdc_IsDACBlockEnabled`.
    pub fn is_dac_block_enabled(&self) -> u32 {
        self.rfdc.with(|inst| unsafe { ffi::XRFdc_IsDACBlockEnabled(inst, self.tile as _, self.block as _) })
    }

    /// `XRFdc_IsDACDigitalPathEnabled`.
    pub fn is_dac_digital_path_enabled(&self) -> u32 {
        self.rfdc
            .with(|inst| unsafe { ffi::XRFdc_IsDACDigitalPathEnabled(inst, self.tile as _, self.block as _) })
    }

    /// `XRFdc_GetInverseSincFilter`.
    pub fn get_inverse_sinc_filter(&self) -> u32 {
        self.rfdc
            .with(|inst| unsafe { ffi::XRFdc_GetInverseSincFilter(inst, self.tile as _, self.block as _) })
    }

    /// `XRFdc_GetMixedMode`.
    pub fn get_mixed_mode(&self) -> u32 {
        self.rfdc.with(|inst| unsafe { ffi::XRFdc_GetMixedMode(inst, self.tile as _, self.block as _) })
    }
}

impl AdcTile<'_> {
    /// `XRFdc_GetFabClkOutDiv`.
    pub fn fab_clk_out_div(&self) -> Result<u16> {
        let mut out0 = <u16>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetFabClkOutDiv(inst, self.ty as u32, self.tile as _, &mut out0)
        });
        self.rfdc.check("GetFabClkOutDiv", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetFabClkOutDiv`.
    pub fn set_fab_clk_out_div(&self, fab_clk_div: u16) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_SetFabClkOutDiv(inst, self.ty as u32, self.tile as _, fab_clk_div)
        });
        self.rfdc.check("SetFabClkOutDiv", status)?;
        Ok(())
    }

    /// `XRFdc_GetFIFOStatus`.
    pub fn fifo_status(&self) -> Result<u8> {
        let mut out0 = <u8>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetFIFOStatus(inst, self.ty as u32, self.tile as _, &mut out0)
        });
        self.rfdc.check("GetFIFOStatus", status)?;
        Ok(out0)
    }

    /// `XRFdc_GetClockSource`.
    pub fn clock_source(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetClockSource(inst, self.ty as u32, self.tile as _, &mut out0)
        });
        self.rfdc.check("GetClockSource", status)?;
        Ok(out0)
    }

    /// `XRFdc_GetPLLLockStatus`.
    pub fn pll_lock_status(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetPLLLockStatus(inst, self.ty as u32, self.tile as _, &mut out0)
        });
        self.rfdc.check("GetPLLLockStatus", status)?;
        Ok(out0)
    }

    /// `XRFdc_GetPLLConfig`.
    pub fn pll_config(&self) -> Result<PLLSettings> {
        let mut out0 = <PLLSettings>::default();
        let status = self
            .rfdc
            .with(|inst| unsafe { ffi::XRFdc_GetPLLConfig(inst, self.ty as u32, self.tile as _, &mut out0) });
        self.rfdc.check("GetPLLConfig", status)?;
        Ok(out0)
    }

    /// `XRFdc_GetMTSEnable`.
    pub fn mts_enable(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self
            .rfdc
            .with(|inst| unsafe { ffi::XRFdc_GetMTSEnable(inst, self.ty as u32, self.tile as _, &mut out0) });
        self.rfdc.check("GetMTSEnable", status)?;
        Ok(out0)
    }

    /// `XRFdc_GetMaxSampleRate`.
    pub fn max_sample_rate(&self) -> Result<f64> {
        let mut out0 = <f64>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetMaxSampleRate(inst, self.ty as u32, self.tile as _, &mut out0)
        });
        self.rfdc.check("GetMaxSampleRate", status)?;
        Ok(out0)
    }

    /// `XRFdc_GetMinSampleRate`.
    pub fn min_sample_rate(&self) -> Result<f64> {
        let mut out0 = <f64>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetMinSampleRate(inst, self.ty as u32, self.tile as _, &mut out0)
        });
        self.rfdc.check("GetMinSampleRate", status)?;
        Ok(out0)
    }

    /// `XRFdc_StartUp`.
    pub fn start_up(&self) -> Result<()> {
        let status =
            self.rfdc.with(|inst| unsafe { ffi::XRFdc_StartUp(inst, self.ty as u32, self.tile as _) });
        self.rfdc.check("StartUp", status)?;
        Ok(())
    }

    /// `XRFdc_Shutdown`.
    pub fn shutdown(&self) -> Result<()> {
        let status =
            self.rfdc.with(|inst| unsafe { ffi::XRFdc_Shutdown(inst, self.ty as u32, self.tile as _) });
        self.rfdc.check("Shutdown", status)?;
        Ok(())
    }

    /// `XRFdc_Reset`.
    pub fn reset(&self) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe { ffi::XRFdc_Reset(inst, self.ty as u32, self.tile as _) });
        self.rfdc.check("Reset", status)?;
        Ok(())
    }

    /// `XRFdc_CustomStartUp`.
    pub fn custom_start_up(&self, start_state: u32, end_state: u32) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_CustomStartUp(inst, self.ty as u32, self.tile as _, start_state, end_state)
        });
        self.rfdc.check("CustomStartUp", status)?;
        Ok(())
    }

    /// `XRFdc_WaitForState`.
    pub fn wait_for_state(&self, state: u32) -> Result<()> {
        let status = self
            .rfdc
            .with(|inst| unsafe { ffi::XRFdc_WaitForState(inst, self.ty as u32, self.tile as _, state) });
        self.rfdc.check("WaitForState", status)?;
        Ok(())
    }

    /// `XRFdc_SetupFIFO`.
    pub fn setup_fifo(&self, enable: u8) -> Result<()> {
        let status = self
            .rfdc
            .with(|inst| unsafe { ffi::XRFdc_SetupFIFO(inst, self.ty as u32, self.tile as _, enable) });
        self.rfdc.check("SetupFIFO", status)?;
        Ok(())
    }

    /// `XRFdc_DumpRegs`.
    pub fn dump_regs(&self) -> () {
        self.rfdc.with(|inst| unsafe { ffi::XRFdc_DumpRegs(inst, self.ty as u32, self.tile as _) })
    }

    /// `XRFdc_DynamicPLLConfig`.
    pub fn dynamic_pll_config(&self, source: u8, ref_clk_freq: f64, sampling_rate: f64) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_DynamicPLLConfig(
                inst,
                self.ty as u32,
                self.tile as _,
                source,
                ref_clk_freq,
                sampling_rate,
            )
        });
        self.rfdc.check("DynamicPLLConfig", status)?;
        Ok(())
    }

    /// `XRFdc_MultiBand`.
    pub fn multi_band(
        &self,
        digital_data_path_mask: u8,
        mixer_in_out_data_type: u32,
        data_converter_mask: u32,
    ) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_MultiBand(
                inst,
                self.ty as u32,
                self.tile as _,
                digital_data_path_mask,
                mixer_in_out_data_type,
                data_converter_mask,
            )
        });
        self.rfdc.check("MultiBand", status)?;
        Ok(())
    }

    /// `XRFdc_GetFabClkFreq`.
    pub fn get_fab_clk_freq(&self) -> f64 {
        self.rfdc.with(|inst| unsafe { ffi::XRFdc_GetFabClkFreq(inst, self.ty as u32, self.tile as _) })
    }

    /// `XRFdc_GetMultibandConfig`.
    pub fn get_multiband_config(&self) -> u32 {
        self.rfdc.with(|inst| unsafe { ffi::XRFdc_GetMultibandConfig(inst, self.ty as u32, self.tile as _) })
    }

    /// `XRFdc_CheckTileEnabled`.
    pub fn check_tile_enabled(&self) -> u32 {
        self.rfdc.with(|inst| unsafe { ffi::XRFdc_CheckTileEnabled(inst, self.ty as u32, self.tile as _) })
    }

    /// `XRFdc_Get_TileBaseAddr`.
    pub fn get_tile_base_addr(&self) -> u32 {
        self.rfdc.with(|inst| unsafe { ffi::XRFdc_Get_TileBaseAddr(inst, self.ty as u32, self.tile as _) })
    }

    /// `XRFdc_SetupFIFOObs`.
    pub fn setup_fifo_obs(&self, enable: u8) -> Result<()> {
        let status = self
            .rfdc
            .with(|inst| unsafe { ffi::XRFdc_SetupFIFOObs(inst, self.ty as u32, self.tile as _, enable) });
        self.rfdc.check("SetupFIFOObs", status)?;
        Ok(())
    }

    /// `XRFdc_SetupFIFOBoth`.
    pub fn setup_fifo_both(&self, enable: u8) -> Result<()> {
        let status = self
            .rfdc
            .with(|inst| unsafe { ffi::XRFdc_SetupFIFOBoth(inst, self.ty as u32, self.tile as _, enable) });
        self.rfdc.check("SetupFIFOBoth", status)?;
        Ok(())
    }

    /// `XRFdc_GetFIFOStatusObs`.
    pub fn get_fifo_status_obs(&self) -> Result<u8> {
        let mut out0 = <u8>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetFIFOStatusObs(inst, self.ty as u32, self.tile as _, &mut out0)
        });
        self.rfdc.check("GetFIFOStatusObs", status)?;
        Ok(out0)
    }

    /// `XRFdc_GetNoOfADCBlocks`.
    pub fn get_no_of_adc_blocks(&self) -> u32 {
        self.rfdc.with(|inst| unsafe { ffi::XRFdc_GetNoOfADCBlocks(inst, self.tile as _) })
    }

    /// `XRFdc_IsHighSpeedADC`.
    pub fn is_high_speed_adc(&self) -> u32 {
        self.rfdc.with(|inst| unsafe { ffi::XRFdc_IsHighSpeedADC(inst, self.tile as _) })
    }
}

impl DacTile<'_> {
    /// `XRFdc_GetFabClkOutDiv`.
    pub fn fab_clk_out_div(&self) -> Result<u16> {
        let mut out0 = <u16>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetFabClkOutDiv(inst, self.ty as u32, self.tile as _, &mut out0)
        });
        self.rfdc.check("GetFabClkOutDiv", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetFabClkOutDiv`.
    pub fn set_fab_clk_out_div(&self, fab_clk_div: u16) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_SetFabClkOutDiv(inst, self.ty as u32, self.tile as _, fab_clk_div)
        });
        self.rfdc.check("SetFabClkOutDiv", status)?;
        Ok(())
    }

    /// `XRFdc_GetFIFOStatus`.
    pub fn fifo_status(&self) -> Result<u8> {
        let mut out0 = <u8>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetFIFOStatus(inst, self.ty as u32, self.tile as _, &mut out0)
        });
        self.rfdc.check("GetFIFOStatus", status)?;
        Ok(out0)
    }

    /// `XRFdc_GetClockSource`.
    pub fn clock_source(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetClockSource(inst, self.ty as u32, self.tile as _, &mut out0)
        });
        self.rfdc.check("GetClockSource", status)?;
        Ok(out0)
    }

    /// `XRFdc_GetPLLLockStatus`.
    pub fn pll_lock_status(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetPLLLockStatus(inst, self.ty as u32, self.tile as _, &mut out0)
        });
        self.rfdc.check("GetPLLLockStatus", status)?;
        Ok(out0)
    }

    /// `XRFdc_GetPLLConfig`.
    pub fn pll_config(&self) -> Result<PLLSettings> {
        let mut out0 = <PLLSettings>::default();
        let status = self
            .rfdc
            .with(|inst| unsafe { ffi::XRFdc_GetPLLConfig(inst, self.ty as u32, self.tile as _, &mut out0) });
        self.rfdc.check("GetPLLConfig", status)?;
        Ok(out0)
    }

    /// `XRFdc_GetMTSEnable`.
    pub fn mts_enable(&self) -> Result<u32> {
        let mut out0 = <u32>::default();
        let status = self
            .rfdc
            .with(|inst| unsafe { ffi::XRFdc_GetMTSEnable(inst, self.ty as u32, self.tile as _, &mut out0) });
        self.rfdc.check("GetMTSEnable", status)?;
        Ok(out0)
    }

    /// `XRFdc_GetMaxSampleRate`.
    pub fn max_sample_rate(&self) -> Result<f64> {
        let mut out0 = <f64>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetMaxSampleRate(inst, self.ty as u32, self.tile as _, &mut out0)
        });
        self.rfdc.check("GetMaxSampleRate", status)?;
        Ok(out0)
    }

    /// `XRFdc_GetMinSampleRate`.
    pub fn min_sample_rate(&self) -> Result<f64> {
        let mut out0 = <f64>::default();
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_GetMinSampleRate(inst, self.ty as u32, self.tile as _, &mut out0)
        });
        self.rfdc.check("GetMinSampleRate", status)?;
        Ok(out0)
    }

    /// `XRFdc_StartUp`.
    pub fn start_up(&self) -> Result<()> {
        let status =
            self.rfdc.with(|inst| unsafe { ffi::XRFdc_StartUp(inst, self.ty as u32, self.tile as _) });
        self.rfdc.check("StartUp", status)?;
        Ok(())
    }

    /// `XRFdc_Shutdown`.
    pub fn shutdown(&self) -> Result<()> {
        let status =
            self.rfdc.with(|inst| unsafe { ffi::XRFdc_Shutdown(inst, self.ty as u32, self.tile as _) });
        self.rfdc.check("Shutdown", status)?;
        Ok(())
    }

    /// `XRFdc_Reset`.
    pub fn reset(&self) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe { ffi::XRFdc_Reset(inst, self.ty as u32, self.tile as _) });
        self.rfdc.check("Reset", status)?;
        Ok(())
    }

    /// `XRFdc_CustomStartUp`.
    pub fn custom_start_up(&self, start_state: u32, end_state: u32) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_CustomStartUp(inst, self.ty as u32, self.tile as _, start_state, end_state)
        });
        self.rfdc.check("CustomStartUp", status)?;
        Ok(())
    }

    /// `XRFdc_WaitForState`.
    pub fn wait_for_state(&self, state: u32) -> Result<()> {
        let status = self
            .rfdc
            .with(|inst| unsafe { ffi::XRFdc_WaitForState(inst, self.ty as u32, self.tile as _, state) });
        self.rfdc.check("WaitForState", status)?;
        Ok(())
    }

    /// `XRFdc_SetupFIFO`.
    pub fn setup_fifo(&self, enable: u8) -> Result<()> {
        let status = self
            .rfdc
            .with(|inst| unsafe { ffi::XRFdc_SetupFIFO(inst, self.ty as u32, self.tile as _, enable) });
        self.rfdc.check("SetupFIFO", status)?;
        Ok(())
    }

    /// `XRFdc_DumpRegs`.
    pub fn dump_regs(&self) -> () {
        self.rfdc.with(|inst| unsafe { ffi::XRFdc_DumpRegs(inst, self.ty as u32, self.tile as _) })
    }

    /// `XRFdc_DynamicPLLConfig`.
    pub fn dynamic_pll_config(&self, source: u8, ref_clk_freq: f64, sampling_rate: f64) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_DynamicPLLConfig(
                inst,
                self.ty as u32,
                self.tile as _,
                source,
                ref_clk_freq,
                sampling_rate,
            )
        });
        self.rfdc.check("DynamicPLLConfig", status)?;
        Ok(())
    }

    /// `XRFdc_MultiBand`.
    pub fn multi_band(
        &self,
        digital_data_path_mask: u8,
        mixer_in_out_data_type: u32,
        data_converter_mask: u32,
    ) -> Result<()> {
        let status = self.rfdc.with(|inst| unsafe {
            ffi::XRFdc_MultiBand(
                inst,
                self.ty as u32,
                self.tile as _,
                digital_data_path_mask,
                mixer_in_out_data_type,
                data_converter_mask,
            )
        });
        self.rfdc.check("MultiBand", status)?;
        Ok(())
    }

    /// `XRFdc_GetFabClkFreq`.
    pub fn get_fab_clk_freq(&self) -> f64 {
        self.rfdc.with(|inst| unsafe { ffi::XRFdc_GetFabClkFreq(inst, self.ty as u32, self.tile as _) })
    }

    /// `XRFdc_GetMultibandConfig`.
    pub fn get_multiband_config(&self) -> u32 {
        self.rfdc.with(|inst| unsafe { ffi::XRFdc_GetMultibandConfig(inst, self.ty as u32, self.tile as _) })
    }

    /// `XRFdc_CheckTileEnabled`.
    pub fn check_tile_enabled(&self) -> u32 {
        self.rfdc.with(|inst| unsafe { ffi::XRFdc_CheckTileEnabled(inst, self.ty as u32, self.tile as _) })
    }

    /// `XRFdc_Get_TileBaseAddr`.
    pub fn get_tile_base_addr(&self) -> u32 {
        self.rfdc.with(|inst| unsafe { ffi::XRFdc_Get_TileBaseAddr(inst, self.ty as u32, self.tile as _) })
    }

    /// `XRFdc_GetNoOfDACBlock`.
    pub fn get_no_of_dac_block(&self) -> u32 {
        self.rfdc.with(|inst| unsafe { ffi::XRFdc_GetNoOfDACBlock(inst, self.tile as _) })
    }
}

impl Rfdc {
    /// `XRFdc_GetIPStatus`.
    pub fn ip_status(&self) -> Result<IPStatus> {
        let mut out0 = <IPStatus>::default();
        let status = self.with(|inst| unsafe { ffi::XRFdc_GetIPStatus(inst, &mut out0) });
        self.check("GetIPStatus", status)?;
        Ok(out0)
    }

    /// `XRFdc_GetClkDistribution`.
    pub fn clk_distribution(&self) -> Result<DistributionSystemSettings> {
        let mut out0 = <DistributionSystemSettings>::default();
        let status = self.with(|inst| unsafe { ffi::XRFdc_GetClkDistribution(inst, &mut out0) });
        self.check("GetClkDistribution", status)?;
        Ok(out0)
    }

    /// `XRFdc_SetClkDistribution`.
    pub fn set_clk_distribution(&self, distribution_settings: &mut DistributionSettings) -> Result<()> {
        let status = self.with(|inst| unsafe { ffi::XRFdc_SetClkDistribution(inst, distribution_settings) });
        self.check("SetClkDistribution", status)?;
        Ok(())
    }

    /// `XRFdc_GetTileLayout`.
    pub fn get_tile_layout(&self) -> u8 {
        self.with(|inst| unsafe { ffi::XRFdc_GetTileLayout(inst) })
    }

    /// `XRFdc_Get_IPBaseAddr`.
    pub fn get_ip_base_addr(&self) -> u32 {
        self.with(|inst| unsafe { ffi::XRFdc_Get_IPBaseAddr(inst) })
    }

    /// `XRFdc_GetMasterTile`.
    pub fn get_master_tile(&self, ty: u32) -> u32 {
        self.with(|inst| unsafe { ffi::XRFdc_GetMasterTile(inst, ty) })
    }

    /// `XRFdc_GetSysRefSource`.
    pub fn get_sys_ref_source(&self, ty: u32) -> u32 {
        self.with(|inst| unsafe { ffi::XRFdc_GetSysRefSource(inst, ty) })
    }

    /// `XRFdc_RDReg`.
    pub fn rd_reg(&self, base_addr: u32, reg_addr: u32, mask: u16) -> u16 {
        self.with(|inst| unsafe { ffi::XRFdc_RDReg(inst, base_addr, reg_addr, mask) })
    }

    /// `XRFdc_ClrSetReg`.
    pub fn clr_set_reg(&self, base_addr: u32, reg_addr: u32, mask: u16, data: u16) -> () {
        self.with(|inst| unsafe { ffi::XRFdc_ClrSetReg(inst, base_addr, reg_addr, mask, data) })
    }

    /// `XRFdc_ClrReg`.
    pub fn clr_reg(&self, base_addr: u32, reg_addr: u32, mask: u16) -> () {
        self.with(|inst| unsafe { ffi::XRFdc_ClrReg(inst, base_addr, reg_addr, mask) })
    }

    /// `XRFdc_MultiConverter_Sync`.
    pub fn multi_converter_sync(&self, ty: u32, config: &mut MultiConverterSyncConfig) -> Result<()> {
        let status = self.with(|inst| unsafe { ffi::XRFdc_MultiConverter_Sync(inst, ty, config) });
        self.check("MultiConverter_Sync", status)?;
        Ok(())
    }

    /// `XRFdc_MTS_Sysref_Config`.
    pub fn mts_sysref_config(
        &self,
        dac_sync_config: &mut MultiConverterSyncConfig,
        adc_sync_config: &mut MultiConverterSyncConfig,
        sys_ref_enable: u32,
    ) -> Result<()> {
        let status = self.with(|inst| unsafe {
            ffi::XRFdc_MTS_Sysref_Config(inst, dac_sync_config, adc_sync_config, sys_ref_enable)
        });
        self.check("MTS_Sysref_Config", status)?;
        Ok(())
    }
}
