//! The pipeline of a MIPI CSI-2 camera, as in `pynq.lib.video.mipi_camera`.
//!
//! The pipeline is `sensor -> CSI-2 receiver -> demosaic -> gamma LUT -> colour conversion ->
//! pixel_pack -> video DMA`.
//!
//! ```no_run
//! use urynq::{
//!     drivers::video::{CameraOptions, MipiCamera, MipiMode},
//!     Overlay,
//! };
//!
//! // SAFETY: PYNQ has loaded this design, and nothing else is using it.
//! let overlay = unsafe { Overlay::attach("base.hwh")? };
//! let mut camera: MipiCamera = overlay.hierarchy("mipi")?;
//! camera.configure(MipiMode::R1280x720_60.video_mode(24), CameraOptions::default())?;
//! camera.start()?;
//! let frame = camera.read_frame()?;
//! camera.close()?;
//! # Ok::<(), urynq::Error>(())
//! ```

use std::time::Duration;

use super::{
    sensors::{self, CameraSensor, LinuxI2c, SensorDriver, SensorInfo},
    AxiVdma, BayerPhase, Demosaic, Frame, GammaLut, MipiRx, MipiRxStatus, PixelPacker, S2mmChannel,
    VideoMode, VideoOut, VideoOutFrontend, VideoProcessingCsc,
};
use crate::{Design, Error, Hierarchy, Ip, Mmio, Overlay, Result};

/// The IP of a camera hierarchy.
const PARTS: [&str; 7] = [
    "axi_vdma",
    "gpio_ip_reset",
    "mipi_csi2_rx_subsyst",
    "demosaic",
    "gamma_lut",
    "v_proc_sys",
    "pixel_pack",
];

/// The supported input video modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(non_camel_case_types)]
pub enum MipiMode {
    /// 1280x720 at 60 frames per second.
    R1280x720_60,
    /// 1920x1080 at 30 frames per second.
    R1920x1080_30,
    /// 1920x1080 at 15 frames per second.
    R1920x1080_15,
}

impl MipiMode {
    /// The width, height and frame rate.
    pub fn size_and_rate(self) -> (u32, u32, u32) {
        match self {
            MipiMode::R1280x720_60 => (1280, 720, 60),
            MipiMode::R1920x1080_30 => (1920, 1080, 30),
            MipiMode::R1920x1080_15 => (1920, 1080, 15),
        }
    }

    /// The video mode with `bits_per_pixel`.
    pub fn video_mode(self, bits_per_pixel: u32) -> VideoMode {
        let (width, height, fps) = self.size_and_rate();
        VideoMode::new(width, height, bits_per_pixel).with_fps(fps)
    }
}

/// The optional settings of [`MipiCamera::configure`]. What is `None` comes from the sensor.
#[derive(Clone, Copy, Debug, Default)]
pub struct CameraOptions {
    /// Use this sensor instead of detecting one.
    pub sensor: Option<&'static SensorDriver>,
    /// Demosaic Bayer phase. Change it if the image has the wrong hue.
    pub bayer_phase: Option<BayerPhase>,
    /// Red, green and blue white balance gains.
    pub wb_gains: Option<[f32; 3]>,
    /// Encoding gamma; 1 gives linear frames to measure from.
    pub gamma: Option<f32>,
}

/// The state of the camera pipeline, for a capture that stalls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CameraDiagnostics {
    /// The name of the sensor, once there is one.
    pub sensor: Option<&'static str>,
    /// The receiver and D-PHY.
    pub receiver: MipiRxStatus,
}

fn not_configured() -> Error {
    Error::Unsupported("camera not configured; call configure() first".into())
}

/// Driver for a MIPI CSI-2 camera and its pipeline.
///
/// The attached sensor is identified over I2C the first time [`MipiCamera::configure`] is called, so
/// creating the driver works without a camera. Dropping the driver stops the video DMA; call
/// [`MipiCamera::close`] to stop the sensor too.
#[derive(Debug)]
pub struct MipiCamera {
    // Dropped first: the channel stops before the pipeline goes away.
    channel: S2mmChannel,
    gpio: Mmio,
    receiver: MipiRx,
    demosaic: Demosaic,
    gamma_lut: GammaLut,
    csc: VideoProcessingCsc,
    pixel_pack: PixelPacker,
    sensor: Option<Box<dyn CameraSensor>>,
    configured: bool,
    bayer_phase: Option<BayerPhase>,
    wb_gains: Option<[f32; 3]>,
    gamma: Option<f32>,
    _gpio_ip: Ip,
}

impl Hierarchy for MipiCamera {
    fn check(design: &Design, path: &str) -> bool {
        PARTS.iter().all(|part| design.module(&format!("{path}/{part}")).is_ok())
    }

    fn new(overlay: &Overlay, path: &str) -> Result<Self> {
        let part = |name: &str| format!("{path}/{name}");
        let vdma: AxiVdma = overlay.ip(&part("axi_vdma"))?;
        let gpio_ip = overlay.raw_ip(&part("gpio_ip_reset"))?;
        Ok(Self {
            channel: vdma
                .read_channel
                .ok_or_else(|| Error::Unsupported("a camera needs a video DMA into memory".into()))?,
            gpio: gpio_ip.mmio_at(0)?,
            receiver: overlay.ip(&part("mipi_csi2_rx_subsyst"))?,
            demosaic: overlay.ip(&part("demosaic"))?,
            gamma_lut: overlay.ip(&part("gamma_lut"))?,
            csc: overlay.ip(&part("v_proc_sys"))?,
            pixel_pack: overlay.ip(&part("pixel_pack"))?,
            sensor: None,
            configured: false,
            bayer_phase: None,
            wb_gains: None,
            gamma: None,
            _gpio_ip: gpio_ip,
        })
    }
}

impl MipiCamera {
    /// Configures the sensor, the receiver and the image pipeline for `mode`, whose size and frame rate
    /// the sensor must support. A running pipeline is stopped first. Afterwards the sensor streams, and
    /// [`MipiCamera::start`] starts the capture.
    ///
    /// The camera is power-cycled, which takes some seconds with the sensor's set-up.
    pub fn configure(&mut self, mode: VideoMode, options: CameraOptions) -> Result<()> {
        if ![8, 16, 24, 32].contains(&mode.bits_per_pixel) {
            return Err(Error::Unsupported("bits per pixel must be 8, 16, 24 or 32".into()));
        }
        let size = |v: u32| {
            u16::try_from(v).map_err(|_| Error::Unsupported(format!("a frame of {v} pixels or lines")))
        };
        let (width, height) = (size(mode.width)?, size(mode.height)?);

        self.configured = false;
        if self.channel.running()? {
            self.channel.stop()?;
        }

        // Reset the demosaic, gamma LUT and colour conversion before programming them.
        self.gpio.write(0x00, 0x01)?;
        self.gpio.write(0x00, 0x00)?;
        self.gpio.write(0x00, 0x01)?;
        sensors::power_cycle(&self.gpio, Duration::from_secs(1))?;

        self.open_sensor(options.sensor)?;
        let sensor = self.sensor.as_mut().ok_or_else(not_configured)?;
        let info: &SensorInfo = sensor.info();

        let key = (mode.width, mode.height, mode.fps);
        let Some(&(_, mode_id)) = info.modes.iter().find(|(m, _)| *m == key) else {
            let supported: Vec<_> = info.modes.iter().map(|((w, h, f), _)| format!("{w}x{h}@{f}")).collect();
            return Err(Error::Unsupported(format!(
                "{} does not support {}x{}@{}; supported modes are {}",
                info.name,
                mode.width,
                mode.height,
                mode.fps,
                supported.join(", ")
            )));
        };

        let bayer_phase = options.bayer_phase.unwrap_or(info.bayer_phase);
        self.bayer_phase = Some(bayer_phase);
        let wb_gains = options.wb_gains.unwrap_or(info.wb_gains);
        let gamma = options.gamma.unwrap_or(info.gamma);

        sensor.configure(mode_id, &self.gpio, false)?;

        // The D-PHY keeps its built-in HS_SETTLE for every sensor.
        self.receiver.configure(info.lane_count, Duration::from_secs(1))?;

        self.demosaic.configure(width, height, bayer_phase)?;
        // White balance goes on the gamma LUT: the pedestal must come off before the gains, and the
        // offsets of the colour conversion act after its matrix.
        self.gamma_lut.configure(width, height, info.black_level, wb_gains, gamma)?;
        self.csc.configure(width, height)?;

        self.pixel_pack.set_bits_per_pixel(mode.bits_per_pixel)?;
        self.channel.set_mode(mode)?;

        sensor.start()?;
        self.wb_gains = Some(wb_gains);
        self.gamma = Some(gamma);
        self.configured = true;
        Ok(())
    }

    /// Makes sure that there is a sensor, of the kind `wanted` if given.
    fn open_sensor(&mut self, wanted: Option<&'static SensorDriver>) -> Result<()> {
        if let Some(sensor) = &self.sensor {
            if wanted.is_none_or(|w| w.info.name == sensor.info().name) {
                return Ok(());
            }
            self.sensor = None;
        }
        let bus = sensors::find_i2c_bus()?;
        let driver = match wanted {
            Some(driver) => driver,
            None => sensors::detect_sensor(Some(bus))?.ok_or_else(|| {
                let probed: Vec<_> = sensors::SENSORS
                    .iter()
                    .map(|s| format!("{} @ {:#04X}", s.info.name, s.info.address))
                    .collect();
                Error::Peripheral(format!(
                    "no supported camera found on /dev/i2c-{bus}; probed {}. Check the camera is attached \
                     and the ribbon cable is the right way round",
                    probed.join(", ")
                ))
            })?,
        };
        self.sensor = Some((driver.new)(Box::new(LinuxI2c::open(bus)?)));
        Ok(())
    }

    /// Switches to another video mode, keeping the Bayer phase, gains and gamma.
    pub fn reconfigure(&mut self, mode: MipiMode, bits_per_pixel: u32) -> Result<()> {
        let options = CameraOptions {
            sensor: None,
            bayer_phase: self.bayer_phase,
            wb_gains: self.wb_gains,
            gamma: self.gamma,
        };
        self.configure(mode.video_mode(bits_per_pixel), options)
    }

    /// Starts the capture.
    pub fn start(&mut self) -> Result<()> {
        if !self.configured {
            return Err(not_configured());
        }
        self.channel.start()
    }

    /// Stops the capture.
    pub fn stop(&mut self) -> Result<()> {
        self.channel.stop()
    }

    /// Stops the capture and the sensor, and releases the I2C bus.
    pub fn close(&mut self) -> Result<()> {
        self.configured = false;
        self.stop()?;
        match self.sensor.take() {
            Some(mut sensor) => sensor.stop(),
            None => Ok(()),
        }
    }

    /// The sensor driver, or `None` before [`MipiCamera::configure`].
    pub fn sensor(&mut self) -> Option<&mut (dyn CameraSensor + 'static)> {
        self.sensor.as_deref_mut()
    }

    /// The video mode, once configured.
    pub fn mode(&self) -> Option<VideoMode> {
        self.channel.mode()
    }

    /// The video DMA channel, for what the pipeline does not offer itself.
    pub fn channel(&mut self) -> &mut S2mmChannel {
        &mut self.channel
    }

    /// The demosaic Bayer phase, once configured.
    pub fn bayer_phase(&self) -> Option<BayerPhase> {
        self.bayer_phase
    }

    /// Changes the Bayer phase, which can be done while running.
    pub fn set_bayer_phase(&mut self, phase: BayerPhase) -> Result<()> {
        self.bayer_phase = Some(phase);
        self.demosaic.set_bayer_phase(phase)
    }

    /// The red, green and blue white balance gains, once configured.
    pub fn wb_gains(&self) -> Option<[f32; 3]> {
        self.wb_gains
    }

    /// Changes the white balance gains, which can be done while running. Frames already queued in the
    /// video DMA keep the old gains, so discard several before judging the result.
    pub fn set_wb_gains(&mut self, gains: [f32; 3]) -> Result<()> {
        let gamma = self.gamma.ok_or_else(not_configured)?;
        let black = self.require_sensor()?.info().black_level;
        self.gamma_lut.set_curve(black, gains, gamma)?;
        self.wb_gains = Some(gains);
        Ok(())
    }

    /// The encoding gamma, once configured.
    pub fn gamma(&self) -> Option<f32> {
        self.gamma
    }

    /// Changes the gamma, which can be done while running. 1 gives linear output.
    pub fn set_gamma(&mut self, gamma: f32) -> Result<()> {
        let gains = self.wb_gains.ok_or_else(not_configured)?;
        let black = self.require_sensor()?.info().black_level;
        self.gamma_lut.set_curve(black, gains, gamma)?;
        self.gamma = Some(gamma);
        Ok(())
    }

    /// Measures the white balance from the scene, applies it and returns the gains.
    ///
    /// This assumes that the average of the scene is grey, so point the camera at something with many
    /// colours. `discard` frames are dropped to flush the video DMA, then `frames` are averaged; PYNQ
    /// defaults to 4 frames after 6 discarded ones. The pipeline must be running with 24-bit pixels.
    /// Fails if the scene is too dark, and keeps the old gains then.
    pub fn auto_white_balance(&mut self, frames: u32, discard: u32) -> Result<[f32; 3]> {
        if frames == 0 {
            return Err(Error::Unsupported("frames must be greater than zero".into()));
        }
        if !self.channel.running()? {
            return Err(Error::Unsupported(
                "pipeline not started; call start() before auto_white_balance()".into(),
            ));
        }
        let black = self.require_sensor()?.info().black_level;
        if self.mode().map(|m| m.bits_per_pixel) != Some(24) {
            return Err(Error::Unsupported("auto_white_balance requires 24-bit (RGB) pixels".into()));
        }
        let (Some(saved), Some(gamma)) = (self.wb_gains, self.gamma) else {
            return Err(not_configured());
        };
        self.gamma_lut.set_curve(0.0, [1.0; 3], 1.0)?;
        let result = self.grey_world(frames, discard, black).and_then(|gains| {
            self.set_wb_gains(gains)?;
            Ok(gains)
        });
        if result.is_err() {
            self.gamma_lut.set_curve(black, saved, gamma)?;
        }
        result
    }

    fn grey_world(&mut self, frames: u32, discard: u32, black: f32) -> Result<[f32; 3]> {
        for _ in 0..discard {
            self.read_frame()?;
        }
        let mut total = [0.0; 3];
        for _ in 0..frames {
            let frame = self.read_frame()?;
            for (total, mean) in total.iter_mut().zip(channel_means(&frame)) {
                *total += mean;
            }
        }
        grey_world_gains(total.map(|t| t / f64::from(frames)), black.into())
    }

    fn require_sensor(&mut self) -> Result<&mut Box<dyn CameraSensor>> {
        self.sensor.as_mut().ok_or_else(not_configured)
    }

    /// Toggles horizontal mirroring in the sensor.
    pub fn mirror(&mut self) -> Result<()> {
        self.require_sensor()?.mirror()
    }

    /// Toggles vertical flipping in the sensor.
    pub fn flip(&mut self) -> Result<()> {
        self.require_sensor()?.flip()
    }

    /// Turns the test pattern of the sensor on or off. If the pattern arrives but images do not, the
    /// transport works and the sensor set-up is wrong.
    pub fn test_pattern(&mut self, enable: bool) -> Result<()> {
        self.require_sensor()?.test_pattern(enable)
    }

    /// Reads the state of the receiver and D-PHY.
    pub fn diagnostics(&self) -> Result<CameraDiagnostics> {
        Ok(CameraDiagnostics {
            sensor: self.sensor.as_ref().map(|s| s.info().name),
            receiver: self.receiver.status()?,
        })
    }

    /// Returns a video frame. See [`S2mmChannel::read_frame`].
    pub fn read_frame(&mut self) -> Result<Frame> {
        self.channel.read_frame()
    }

    /// Mirrors the camera on to `output`. See [`S2mmChannel::tie`].
    pub fn tie<O: VideoOutFrontend>(&mut self, output: &mut VideoOut<O>) -> Result<()> {
        self.channel.tie(Some(output.channel()?))
    }
}

/// The mean of each of the three bytes of the pixels of a 24-bit frame.
fn channel_means(frame: &Frame) -> [f64; 3] {
    let mut sum = [0u64; 3];
    for row in (0..frame.height()).filter_map(|y| frame.row(y)) {
        for pixel in row.chunks_exact(3) {
            for (sum, &value) in sum.iter_mut().zip(pixel) {
                *sum += u64::from(value);
            }
        }
    }
    let pixels = f64::from(frame.width()) * f64::from(frame.height());
    sum.map(|s| s as f64 / pixels)
}

/// The gains that make the means equal above the black level, none of them below 1.
fn grey_world_gains(means: [f64; 3], black: f64) -> Result<[f32; 3]> {
    let signal = means.map(|m| m - black);
    if signal.iter().any(|&s| s <= 0.0) {
        return Err(Error::Peripheral(format!(
            "scene too dark to white balance: channel means {means:.1?} against a black level of {black}. \
             Raise exposure or gain and retry"
        )));
    }
    let gains = signal.map(|s| signal[1] / s);
    let least = gains.into_iter().fold(f64::INFINITY, f64::min);
    Ok(gains.map(|g| (g / least) as f32))
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::drivers::video::{sensors::Ov5640, I2cMaster};
    use crate::Memory;

    /// A bus with an OV5640 on it, which records the register writes.
    #[derive(Default)]
    struct Bus {
        writes: Arc<Mutex<Vec<(u16, u8)>>>,
        register: u16,
    }

    impl I2cMaster for Bus {
        fn send(&mut self, address: u8, data: &[u8], _: bool) -> Result<()> {
            assert_eq!(address, 0x3C);
            self.register = u16::from_be_bytes([data[0], data[1]]);
            if let Some(&value) = data.get(2) {
                self.writes.lock().unwrap().push((self.register, value));
            }
            Ok(())
        }

        fn receive(&mut self, _: u8, data: &mut [u8]) -> Result<()> {
            data[0] = match self.register {
                0x300A => 0x56,
                0x300B => 0x40,
                _ => 0,
            };
            Ok(())
        }

        fn wait(&mut self) -> Result<()> {
            Ok(())
        }
    }

    #[test]
    fn camera_is_configured() {
        let overlay = Overlay::simulated(crate::drivers::video::tests::DESIGN.parse::<Design>().unwrap());
        let regs = |name: &str| {
            overlay.map(&overlay.design().module(&format!("mipi/{name}")).unwrap().segments[0]).unwrap()
        };
        assert!(overlay.hierarchy::<MipiCamera>("video").is_err());
        let mut camera: MipiCamera = overlay.hierarchy("mipi").unwrap();
        assert!(camera.start().is_err() && camera.mirror().is_err());

        // Halted video DMA, and a receiver with two lanes.
        regs("axi_vdma").write(0x34, 1).unwrap();
        regs("mipi_csi2_rx_subsyst").write(0x04, 1 << 3).unwrap();
        let bus = Bus::default();
        let writes = bus.writes.clone();
        camera.sensor = Some(Box::new(Ov5640::new(bus)));
        camera.configure(MipiMode::R1280x720_60.video_mode(24), CameraOptions::default()).unwrap();

        assert_eq!(writes.lock().unwrap().last(), Some(&(0x3008, 0x02)));
        let receiver = camera.diagnostics().unwrap().receiver;
        assert!(receiver.dphy_enabled);
        assert_eq!((receiver.active_lanes, receiver.maximum_lanes), (2, 2));
        assert_eq!(regs("demosaic").read(0x28).unwrap(), 3);
        assert_eq!(regs("v_proc_sys").read(0x50).unwrap(), 0x1000);
        assert_eq!(regs("v_proc_sys").read(0xB8).unwrap(), 0xFF);
        assert_eq!(regs("gpio_ip_reset").read(0x08).unwrap(), 1);

        camera.channel().set_memory(Memory::simulated());
        regs("axi_vdma").write(0x34, 0).unwrap();
        camera.start().unwrap();
        camera.set_wb_gains([2.0, 1.0, 1.5]).unwrap();
        assert_eq!(camera.wb_gains(), Some([2.0, 1.0, 1.5]));
        regs("axi_vdma").write(0x34, 1).unwrap();
        camera.close().unwrap();
        assert_eq!(writes.lock().unwrap().last(), Some(&(0x3008, 0x42)));
    }

    #[test]
    fn grey_world() {
        assert_eq!(grey_world_gains([60.0, 110.0, 35.0], 10.0).unwrap(), [2.0, 1.0, 4.0]);
        assert!(grey_world_gains([60.0, 10.0, 35.0], 10.0).is_err());
    }
}
