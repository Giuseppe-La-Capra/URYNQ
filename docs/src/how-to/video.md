# Capture and display video

[`drivers::video`](../api/urynq/drivers/video/index.html) has PYNQ's video pipelines. Pick the section for
your output or input. None of this has been run on a board yet.

Frames that go through a video DMA come from the `zocl` kernel driver, as in [DMA](dma.md). The pipelines
wait for frames with the interrupts `s2mm_introut` and `mm2s_introut` of the video DMA, so connect them;
see [Wait for interrupts](interrupts.md).

## Pass HDMI input to HDMI output

This is for designs with PYNQ's DVI-based video hierarchy, such as the base overlay of the PYNQ-Z1 and
Z2: a video DMA, an input pipeline and an output pipeline under one hierarchy.

```rust,ignore
use urynq::drivers::video::{HdmiWrapper, PIXEL_BGR};

let mut video = HdmiWrapper::new(&overlay, "video")?;

video.hdmi_in.configure(PIXEL_BGR)?; // blocks until there is a signal
let mode = video.hdmi_in.mode().expect("configured");
video.hdmi_out.configure(mode, None)?;

video.hdmi_in.start()?;
video.hdmi_out.start()?;
```

The input waits 60 seconds for a signal; change that with
`video.hdmi_in.frontend.set_timeout`. The output supports 640x480, 800x600, 1280x720, 1280x1024 and
1920x1080.

To process each frame:

```rust,ignore
loop {
    let mut frame = video.hdmi_in.read_frame()?;
    for byte in frame.iter_mut() {
        *byte = !*byte; // invert
    }
    video.hdmi_out.write_frame(frame)?;
}
```

To mirror the input to the output without the processor:

```rust,ignore
video.hdmi_in.tie(&mut video.hdmi_out)?;
```

The tie ends when the input stops or you write a frame to the output. Dropping a pipeline stops its DMA
channel.

[`VideoIn`](../api/urynq/drivers/video/struct.VideoIn.html) and
[`VideoOut`](../api/urynq/drivers/video/struct.VideoOut.html) can also be created on their own, and with
another frontend (`with_frontend`).

## Use a video DMA on its own

[`AxiVdma`](../api/urynq/drivers/video/struct.AxiVdma.html) (6.2 and 6.3, 32-bit addresses) has
`read_channel` (stream to memory) and `write_channel` (memory to stream).

```rust,ignore
use urynq::drivers::video::{AxiVdma, VideoMode};

let mut vdma: AxiVdma = overlay.ip("video/axi_vdma")?;
let output = vdma.write_channel.as_mut().expect("the engine can send");

output.set_mode(VideoMode::new(1280, 720, 24))?;
output.start()?;
let mut frame = output.new_frame()?;
frame.fill(0);
output.write_frame(frame)?;
```

A [`Frame`](../api/urynq/drivers/video/struct.Frame.html) is a slice of bytes, with `row_mut` for one
line. A frame belongs either to you or to the engine: `write_frame` gives it away, and dropping a frame
returns its buffer for the next one.

## Show frames on DisplayPort

On Zynq UltraScale+, [`DrmDriver`](../api/urynq/drivers/video/struct.DrmDriver.html) draws on the display
output of Linux. It needs no overlay.

```rust,ignore
use urynq::drivers::video::{DrmDriver, PIXEL_BGR};

let mut display = DrmDriver::display_port()?; // /dev/dri/card0
let mode = *display.modes().first().expect("no display connected");
display.configure(mode, PIXEL_BGR)?;

let mut frame = display.new_frame()?;
frame.fill(0);
display.write_frame(frame)?; // returns after the page flip
```

Use [`DrmDriver::open`](../api/urynq/drivers/video/struct.DrmDriver.html#method.open) for another device.
The screen is restored when the driver is dropped.

## Capture from a MIPI camera

[`MipiCamera`](../api/urynq/drivers/video/struct.MipiCamera.html) drives the camera hierarchy of a design.
The OV5640 is the only sensor that comes with the crate; you can add your own with
[`CameraSensor`](../api/urynq/drivers/video/sensors/trait.CameraSensor.html).

```rust,ignore
use urynq::drivers::video::{CameraOptions, MipiCamera, MipiMode};

let mut camera: MipiCamera = overlay.hierarchy("mipi")?;
camera.configure(MipiMode::R1280x720_60.video_mode(24), CameraOptions::default())?;
camera.start()?;
let frame = camera.read_frame()?;
camera.close()?; // stops the sensor too
```

`configure` takes some seconds, because it power-cycles the camera.
[`CameraOptions`](../api/urynq/drivers/video/struct.CameraOptions.html) sets the sensor, Bayer phase,
white balance and gamma. If no frames arrive, look at `camera.diagnostics()` and try
`camera.test_pattern(true)`.

## Use the HDMI 2.0 subsystem

On Zynq UltraScale+, the Xilinx HDMI 2.0 subsystem needs the `hdmi` cargo feature, which builds AMD's C
drivers with clang (see [Cargo features and targets](../reference/features.md)). As PYNQ's library, it is
built for one hardware configuration, that of the ZCU104 base overlay. The IP paths below are that
design's.

```rust,ignore
use urynq::drivers::video::{HdmiRxSs, HdmiTxSs, VideoInFrontend, VideoOutFrontend, Vphy};

let phy: Vphy = overlay.ip("video/phy/vid_phy_controller")?;
let mut rx: HdmiRxSs = overlay.ip("video/hdmi_in/frontend")?;
let mut tx: HdmiTxSs = overlay.ip("video/hdmi_out/frontend")?;
rx.set_phy(&phy)?;
tx.set_phy(&phy)?;

rx.start()?;
tx.set_mode(rx.mode()?)?;
tx.start()?;
```

Board clock chips on the output path are given to
[`add_clock`](../api/urynq/drivers/video/struct.HdmiTxSs.html#method.add_clock) before `start`; the crate
has `Dp159`, `Idt8t49n24` and `Si5324c`. Interrupts are not used: events are handled while the driver
waits, or when you call `handle_events`.
