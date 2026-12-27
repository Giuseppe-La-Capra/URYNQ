//! The video input and output pipelines of an overlay, as in `pynq.lib.video.hierarchies`.
//!
//! An input pipeline is `frontend -> color_convert -> pixel_pack -> video DMA`, and an output pipeline
//! is `video DMA -> pixel_unpack -> color_convert -> frontend`.
//!
//! ```no_run
//! use urynq::{
//!     drivers::video::{HdmiWrapper, PIXEL_BGR},
//!     Overlay,
//! };
//!
//! // SAFETY: PYNQ has loaded this design, and nothing else is using it.
//! let overlay = unsafe { Overlay::attach("base.hwh")? };
//! let mut video = HdmiWrapper::new(&overlay, "video")?;
//! video.hdmi_in.configure(PIXEL_BGR)?;
//! let mode = video.hdmi_in.mode().expect("configured");
//! video.hdmi_out.configure(mode, None)?;
//! video.hdmi_in.start()?;
//! video.hdmi_out.start()?;
//! video.hdmi_in.tie(&mut video.hdmi_out)?;
//! # Ok::<(), urynq::Error>(())
//! ```

use super::{
    AxiVdma, ColorConverter, Frame, HdmiInFrontend, HdmiOutFrontend, Mm2sChannel, PixelFormat, PixelPacker,
    S2mmChannel, VideoInFrontend, VideoMode, VideoOutFrontend, PIXEL_BGR, PIXEL_GRAY, PIXEL_RGBA,
};
use crate::{Driver, Error, Overlay, Result};

fn is<D: Driver>(overlay: &Overlay, path: &str) -> bool {
    overlay.design().module(path).is_ok_and(|m| D::BINDS.iter().any(|p| m.vlnv.matches(p)))
}

fn no_vdma() -> Error {
    Error::Unsupported("a video pipeline without a video DMA channel".into())
}

/// The input video pipeline.
///
/// Dropping it stops the video DMA channel.
#[derive(Debug)]
pub struct VideoIn<F: VideoInFrontend = HdmiInFrontend> {
    // Dropped first: the channel stops before the frontend goes away.
    channel: Option<S2mmChannel>,
    /// Detects the incoming signal.
    pub frontend: F,
    /// Converts the colour format.
    pub color_convert: ColorConverter,
    /// Packs pixels into the size the video DMA writes.
    pub pixel_pack: PixelPacker,
}

impl VideoIn<HdmiInFrontend> {
    /// Whether the hierarchy at `path` is an HDMI input pipeline.
    pub fn matches(overlay: &Overlay, path: &str) -> bool {
        is::<PixelPacker>(overlay, &format!("{path}/pixel_pack"))
            && is::<ColorConverter>(overlay, &format!("{path}/color_convert"))
            && HdmiInFrontend::matches(overlay, &format!("{path}/frontend"))
    }

    /// Takes the IP of the hierarchy at `path`. `channel` is the video DMA channel that the pipeline
    /// feeds.
    pub fn new(overlay: &Overlay, path: &str, channel: Option<S2mmChannel>) -> Result<Self> {
        let frontend = HdmiInFrontend::new(overlay, &format!("{path}/frontend"))?;
        Self::with_frontend(overlay, path, frontend, channel)
    }
}

impl<F: VideoInFrontend> VideoIn<F> {
    /// Like [`VideoIn::new`], with a frontend of another kind.
    pub fn with_frontend(
        overlay: &Overlay,
        path: &str,
        frontend: F,
        channel: Option<S2mmChannel>,
    ) -> Result<Self> {
        Ok(Self {
            channel,
            frontend,
            color_convert: overlay.ip(&format!("{path}/color_convert"))?,
            pixel_pack: overlay.ip(&format!("{path}/pixel_pack"))?,
        })
    }

    /// The video DMA channel, for what the pipeline does not offer itself.
    pub fn channel(&mut self) -> Result<&mut S2mmChannel> {
        self.channel.as_mut().ok_or_else(no_vdma)
    }

    /// Sets the pixel format of the frames, after stopping the pipeline if it is running. Blocks
    /// until the frontend has detected the incoming video.
    pub fn configure(&mut self, format: PixelFormat) -> Result<()> {
        let channel = self.channel.as_mut().ok_or_else(no_vdma)?;
        if channel.running()? {
            channel.stop()?;
        }
        self.color_convert.set_colorspace(&format.in_color)?;
        self.pixel_pack.set_bits_per_pixel(format.bits_per_pixel)?;
        self.frontend.start()?;
        let input = self.frontend.mode()?;
        channel.set_mode(VideoMode::new(input.width, input.height, format.bits_per_pixel).with_fps(input.fps))
    }

    /// Starts the pipeline.
    pub fn start(&mut self) -> Result<()> {
        self.channel()?.start()
    }

    /// Stops the pipeline.
    pub fn stop(&mut self) -> Result<()> {
        self.channel()?.stop()
    }

    /// Stops the pipeline and the frontend.
    pub fn close(&mut self) -> Result<()> {
        self.stop()?;
        self.frontend.stop()
    }

    /// The colour matrix.
    pub fn colorspace(&self) -> Result<[f64; 12]> {
        self.color_convert.colorspace()
    }

    /// Changes the colour matrix, which can be done while running.
    pub fn set_colorspace(&mut self, color: &[f64; 12]) -> Result<()> {
        self.color_convert.set_colorspace(color)
    }

    /// The mode of the frames, once configured.
    pub fn mode(&self) -> Option<VideoMode> {
        self.channel.as_ref()?.mode()
    }

    /// Returns a video frame. See [`S2mmChannel::read_frame`].
    pub fn read_frame(&mut self) -> Result<Frame> {
        self.channel()?.read_frame()
    }

    /// Mirrors the input on to `output`. See [`S2mmChannel::tie`].
    pub fn tie<O: VideoOutFrontend>(&mut self, output: &mut VideoOut<O>) -> Result<()> {
        let output = output.channel()?;
        self.channel()?.tie(Some(output))
    }
}

/// The output video pipeline.
///
/// Dropping it stops the video DMA channel.
#[derive(Debug)]
pub struct VideoOut<F: VideoOutFrontend = HdmiOutFrontend> {
    // Dropped first: the channel stops while the frontend still takes its stream.
    channel: Option<Mm2sChannel>,
    /// Sends the video out.
    pub frontend: F,
    /// Converts the colour format.
    pub color_convert: ColorConverter,
    /// Unpacks pixels to 24 bits.
    pub pixel_unpack: PixelPacker,
}

impl VideoOut<HdmiOutFrontend> {
    /// Whether the hierarchy at `path` is an HDMI output pipeline.
    pub fn matches(overlay: &Overlay, path: &str) -> bool {
        is::<PixelPacker>(overlay, &format!("{path}/pixel_unpack"))
            && is::<ColorConverter>(overlay, &format!("{path}/color_convert"))
            && HdmiOutFrontend::matches(overlay, &format!("{path}/frontend"))
    }

    /// Takes the IP of the hierarchy at `path`. `channel` is the video DMA channel that feeds the
    /// pipeline.
    pub fn new(overlay: &Overlay, path: &str, channel: Option<Mm2sChannel>) -> Result<Self> {
        let frontend = HdmiOutFrontend::new(overlay, &format!("{path}/frontend"))?;
        Self::with_frontend(overlay, path, frontend, channel)
    }
}

impl<F: VideoOutFrontend> VideoOut<F> {
    /// Like [`VideoOut::new`], with a frontend of another kind.
    pub fn with_frontend(
        overlay: &Overlay,
        path: &str,
        frontend: F,
        channel: Option<Mm2sChannel>,
    ) -> Result<Self> {
        Ok(Self {
            channel,
            frontend,
            color_convert: overlay.ip(&format!("{path}/color_convert"))?,
            pixel_unpack: overlay.ip(&format!("{path}/pixel_unpack"))?,
        })
    }

    /// The video DMA channel, for what the pipeline does not offer itself.
    pub fn channel(&mut self) -> Result<&mut Mm2sChannel> {
        self.channel.as_mut().ok_or_else(no_vdma)
    }

    /// Sets the video mode and pixel format, after stopping the pipeline if it is running. Without a
    /// format, the mode's 8, 24 or 32 bits mean grey, BGR or RGBA.
    pub fn configure(&mut self, mode: VideoMode, format: Option<PixelFormat>) -> Result<()> {
        let channel = self.channel.as_mut().ok_or_else(no_vdma)?;
        if channel.running()? {
            channel.stop()?;
        }
        let format = match (format, mode.bits_per_pixel) {
            (Some(format), _) => format,
            (None, 8) => PIXEL_GRAY,
            (None, 24) => PIXEL_BGR,
            (None, 32) => PIXEL_RGBA,
            (None, bits) => {
                return Err(Error::Unsupported(format!("no default pixel format for {bits} bpp")))
            }
        };
        if format.bits_per_pixel != mode.bits_per_pixel {
            return Err(Error::Unsupported("video mode and pixel format have different sized pixels".into()));
        }
        self.color_convert.set_colorspace(&format.out_color)?;
        self.pixel_unpack.set_bits_per_pixel(format.bits_per_pixel)?;
        self.frontend.set_mode(mode)?;
        channel.set_mode(mode)?;
        self.frontend.start()
    }

    /// Starts the pipeline.
    pub fn start(&mut self) -> Result<()> {
        self.channel()?.start()
    }

    /// Stops the pipeline.
    pub fn stop(&mut self) -> Result<()> {
        self.channel()?.stop()
    }

    /// Stops the pipeline and the frontend.
    pub fn close(&mut self) -> Result<()> {
        self.stop()?;
        self.frontend.stop()
    }

    /// The colour matrix.
    pub fn colorspace(&self) -> Result<[f64; 12]> {
        self.color_convert.colorspace()
    }

    /// Changes the colour matrix, which can be done while running.
    pub fn set_colorspace(&mut self, color: &[f64; 12]) -> Result<()> {
        self.color_convert.set_colorspace(color)
    }

    /// The configured video mode.
    pub fn mode(&self) -> Option<VideoMode> {
        self.channel.as_ref()?.mode()
    }

    /// A frame with undefined contents. See [`Mm2sChannel::new_frame`].
    pub fn new_frame(&mut self) -> Result<Frame> {
        self.channel()?.new_frame()
    }

    /// Shows a frame. See [`Mm2sChannel::write_frame`].
    pub fn write_frame(&mut self, frame: Frame) -> Result<()> {
        self.channel()?.write_frame(frame)
    }
}

/// The whole video subsystem: an input pipeline and an output pipeline sharing one video DMA.
#[derive(Debug)]
pub struct HdmiWrapper {
    /// The HDMI input pipeline.
    pub hdmi_in: VideoIn,
    /// The HDMI output pipeline.
    pub hdmi_out: VideoOut,
}

/// The names of the input pipeline, output pipeline and video DMA in a hierarchy.
fn parts(overlay: &Overlay, path: &str) -> Option<[String; 3]> {
    let prefix = format!("{}/", path.trim_matches('/'));
    let (mut input, mut output, mut vdma) = (None, None, None);
    for module in overlay.design().modules() {
        let Some(rest) = module.path.strip_prefix(&prefix) else { continue };
        match rest.split_once('/') {
            None if is::<AxiVdma>(overlay, &module.path) => vdma = Some(module.path.clone()),
            None => {}
            Some((child, _)) => {
                let child = format!("{prefix}{child}");
                if VideoIn::<HdmiInFrontend>::matches(overlay, &child) {
                    input = Some(child);
                } else if VideoOut::<HdmiOutFrontend>::matches(overlay, &child) {
                    output = Some(child);
                }
            }
        }
    }
    Some([input?, output?, vdma?])
}

impl HdmiWrapper {
    /// Whether the hierarchy at `path` holds both pipelines and a video DMA.
    pub fn matches(overlay: &Overlay, path: &str) -> bool {
        parts(overlay, path).is_some()
    }

    /// Takes the IP of the hierarchy at `path`.
    pub fn new(overlay: &Overlay, path: &str) -> Result<Self> {
        let [input, output, vdma] = parts(overlay, path)
            .ok_or_else(|| Error::NotFound { kind: "video subsystem", name: path.into() })?;
        let vdma: AxiVdma = overlay.ip(&vdma)?;
        Ok(Self {
            hdmi_in: VideoIn::new(overlay, &input, vdma.read_channel)?,
            hdmi_out: VideoOut::new(overlay, &output, vdma.write_channel)?,
        })
    }
}
