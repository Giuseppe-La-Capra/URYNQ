//! Video: the drivers of `pynq.lib.video`.
//!
//! [`AxiVdma`] moves [`Frame`]s between memory and video streams. [`VideoIn`], [`VideoOut`] and
//! [`HdmiWrapper`] are the HDMI pipelines of an overlay, and [`DrmDriver`] is the display output of
//! Linux. [`MipiCamera`] is the pipeline of a MIPI CSI-2 camera.
//!
//! With the `hdmi` feature, `Vphy`, `HdmiRxSs` and `HdmiTxSs` drive the Xilinx HDMI 2.0 subsystem.

mod clocks;
mod common;
mod demosaic;
mod dma;
mod drm;
mod dvi;
mod frame;
mod frontend;
mod gamma_lut;
mod hierarchies;
mod mipi_camera;
mod mipi_rx;
mod pipeline;
pub mod sensors;
mod video_proc_ss;
mod vtc;
#[cfg(feature = "hdmi")]
mod xilinx_hdmi;

pub use clocks::{Dp159, I2cMaster, Idt8t49n24, Si5324c};
pub use common::*;
pub use demosaic::{BayerPhase, Demosaic};
pub use dma::{AxiVdma, Mm2sChannel, S2mmChannel};
pub use drm::{DrmDriver, DrmFrame};
pub use dvi::{HdmiInFrontend, HdmiOutFrontend};
pub use frame::Frame;
pub use frontend::{VideoInFrontend, VideoOutFrontend};
pub use gamma_lut::{Channel as GammaChannel, GammaLut};
pub use hierarchies::{HdmiWrapper, VideoIn, VideoOut};
pub use mipi_camera::{CameraDiagnostics, CameraOptions, MipiCamera, MipiMode};
pub use mipi_rx::{DphyLaneStatus, MipiRx, MipiRxStatus};
pub use pipeline::{ColorConverter, PixelPacker};
pub use video_proc_ss::VideoProcessingCsc;
#[cfg(feature = "hdmi")]
pub use xilinx_hdmi::{HdmiRxSs, HdmiTxSs, Vphy};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Design, Overlay};

    /// A small video subsystem, with the video DMA also on its own as `vdma`.
    pub(crate) const DESIGN: &str = include_str!("test_design.hwh");

    #[test]
    fn pipelines_are_found_and_configured() {
        let overlay = Overlay::simulated(DESIGN.parse::<Design>().unwrap());
        assert!(HdmiWrapper::matches(&overlay, "video"));
        assert!(!HdmiWrapper::matches(&overlay, "video/hdmi_in"));
        assert!(VideoOut::matches(&overlay, "video/hdmi_out"));
        assert!(!VideoIn::matches(&overlay, "video/hdmi_out"));

        let mut color: ColorConverter = overlay.ip("video/hdmi_out/color_convert").unwrap();
        color.set_colorspace(&COLOR_OUT_YCBCR).unwrap();
        for (read, set) in color.colorspace().unwrap().iter().zip(COLOR_OUT_YCBCR) {
            assert!((read - set).abs() < 1.0 / 256.0, "{read} {set}");
        }
        let mut packer: PixelPacker = overlay.ip("video/hdmi_out/pixel_unpack").unwrap();
        packer.set_bits_per_pixel(16).unwrap();
        packer.set_resample(true).unwrap();
        assert_eq!(packer.bits_per_pixel().unwrap(), 16);
        assert!(packer.set_bits_per_pixel(12).is_err());
    }
}
