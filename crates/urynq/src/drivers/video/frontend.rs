//! What a video pipeline needs from its input or output, as in `pynq.lib.video.frontend`.

use super::VideoMode;
use crate::Result;

/// The start of an input pipeline: a receiver that detects the mode of the incoming video.
pub trait VideoInFrontend {
    /// Starts the receiver and blocks until the video mode is detected.
    fn start(&mut self) -> Result<()>;

    /// Stops the receiver.
    fn stop(&mut self) -> Result<()>;

    /// The detected mode.
    fn mode(&mut self) -> Result<VideoMode>;
}

/// The end of an output pipeline: a transmitter with a selectable mode.
pub trait VideoOutFrontend {
    /// Starts the output. The mode must be set first.
    fn start(&mut self) -> Result<()>;

    /// Stops the output.
    fn stop(&mut self) -> Result<()>;

    /// The mode of the output.
    fn mode(&mut self) -> Result<VideoMode>;

    /// Sets the mode of the output.
    fn set_mode(&mut self, mode: VideoMode) -> Result<()>;
}
