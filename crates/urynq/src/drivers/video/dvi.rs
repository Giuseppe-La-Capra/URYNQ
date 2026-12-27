//! The HDMI frontends of boards that use DVI IP, as in `pynq.lib.video.dvi`.
//!
//! PYNQ drives the hardware from C (`_video`, from Digilent's display controller); the same register
//! sequences are used here. The input detects the mode with a video timing controller, and the output
//! generates timing with one and its pixel clock with the `axi_dynclk` IP.

use std::time::{Duration, Instant};

use super::{
    vtc::{Timing, Vtc},
    VideoInFrontend, VideoMode, VideoOutFrontend,
};
use crate::{Error, Ip, Mmio, Overlay, Result};

/// AXI GPIO registers: the hot plug detect output on channel 1 and the clock lock input on channel 2.
const HPD_DATA: usize = 0x0;
const HPD_TRISTATE: usize = 0x4;
const LOCKED_DATA: usize = 0x8;
const LOCKED_TRISTATE: usize = 0xC;

/// `axi_dynclk` registers.
const CLOCK_CONTROL: usize = 0x00;
const CLOCK_STATUS: usize = 0x04;
const CLOCK_CONFIG: usize = 0x08;

/// How long the pixel clock may take to start or stop. PYNQ waits forever.
const CLOCK_TIMEOUT: Duration = Duration::from_secs(1);

/// How long [`HdmiInFrontend`] waits for a video signal unless told otherwise.
const DEFAULT_INPUT_TIMEOUT: Duration = Duration::from_secs(60);

fn has(overlay: &Overlay, path: &str) -> bool {
    overlay.design().module(path).is_ok()
}

/// HDMI input: a video timing controller and a GPIO.
#[derive(Debug)]
pub struct HdmiInFrontend {
    vtc: Vtc,
    gpio: Mmio,
    timeout: Duration,
    started: bool,
    _ips: [Ip; 2],
}

impl HdmiInFrontend {
    /// Whether the hierarchy at `path` has the IP of this frontend, as PYNQ's `checkhierarchy`.
    pub fn matches(overlay: &Overlay, path: &str) -> bool {
        has(overlay, &format!("{path}/vtc_in")) && has(overlay, &format!("{path}/axi_gpio_hdmiin"))
    }

    /// Takes the IP of the hierarchy at `path`.
    pub fn new(overlay: &Overlay, path: &str) -> Result<Self> {
        let vtc = overlay.raw_ip(&format!("{path}/vtc_in"))?;
        let gpio = overlay.raw_ip(&format!("{path}/axi_gpio_hdmiin"))?;
        Ok(Self {
            vtc: Vtc(vtc.mmio_at(0)?),
            gpio: gpio.mmio_at(0)?,
            timeout: DEFAULT_INPUT_TIMEOUT,
            started: false,
            _ips: [vtc, gpio],
        })
    }

    /// Sets how long [`VideoInFrontend::start`] waits for a signal. The default is 60 seconds.
    pub fn set_timeout(&mut self, timeout: Duration) {
        self.timeout = timeout;
    }

    fn no_signal() -> Error {
        Error::NotFound { kind: "incoming video signal", name: "HDMI input".into() }
    }
}

impl VideoInFrontend for HdmiInFrontend {
    /// Raises hot plug detect, and waits until the pixel clock is locked and the timing detector has
    /// been locked for a second.
    fn start(&mut self) -> Result<()> {
        self.gpio.write(HPD_DATA, 0)?;
        self.gpio.write(HPD_TRISTATE, 0)?;
        self.gpio.write(LOCKED_TRISTATE, 1)?;
        self.gpio.write(HPD_DATA, 1)?;

        let deadline = Instant::now() + self.timeout;
        while self.gpio.read(LOCKED_DATA)? == 0 {
            if Instant::now() >= deadline {
                return Err(Self::no_signal());
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        self.vtc.self_test()?;
        self.vtc.enable_register_update()?;
        self.vtc.enable_detector()?;
        let mut locked_since = None;
        while Instant::now() < deadline {
            if !self.vtc.locked()? {
                locked_since = None;
            } else if locked_since.get_or_insert_with(Instant::now).elapsed() >= Duration::from_secs(1) {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        if locked_since.is_none() {
            return Err(Self::no_signal());
        }
        self.started = true;
        Ok(())
    }

    /// Does nothing, as in PYNQ.
    fn stop(&mut self) -> Result<()> {
        Ok(())
    }

    fn mode(&mut self) -> Result<VideoMode> {
        if !self.started {
            return Err(Error::Unsupported("the mode of an HDMI input that has not been started".into()));
        }
        let (width, height) = self.vtc.detected_size()?;
        Ok(VideoMode::new(width, height, 24))
    }
}

/// The timing of one output mode, as in `video_modes.h`.
#[derive(Debug)]
struct DisplayMode {
    width: u32,
    height: u32,
    /// Start and end of the sync pulse, and the last pixel or line.
    horizontal: [u32; 3],
    vertical: [u32; 3],
    positive_sync: bool,
    /// Pixel clock in MHz.
    mhz: f64,
}

macro_rules! mode {
    ($w:expr, $h:expr, $hor:expr, $ver:expr, $positive:expr, $mhz:expr) => {
        DisplayMode {
            width: $w,
            height: $h,
            horizontal: $hor,
            vertical: $ver,
            positive_sync: $positive,
            mhz: $mhz,
        }
    };
}

const MODES: [DisplayMode; 5] = [
    mode!(640, 480, [656, 752, 799], [490, 492, 524], false, 25.0),
    mode!(800, 600, [840, 968, 1055], [601, 605, 627], true, 40.0),
    mode!(1280, 720, [1390, 1430, 1649], [725, 730, 749], true, 74.25),
    mode!(1280, 1024, [1328, 1440, 1687], [1025, 1028, 1065], true, 108.0),
    mode!(1920, 1080, [2008, 2052, 2199], [1084, 1089, 1124], true, 148.5),
];

/// Dividers of the MMCM, which has a 100 MHz input.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ClockDividers {
    output: u32,
    feedback: u32,
    input: u32,
}

/// `DisplayClkFindParams`: the dividers closest to `mhz`.
fn find_dividers(mhz: f64) -> ClockDividers {
    let mut best_error = 2000.0;
    let mut best = ClockDividers { output: 0, feedback: 0, input: 0 };
    for input in 1..=10u32 {
        // The VCO runs from 600 to 1200 MHz.
        let multiply = (100.0 / f64::from(input)) / mhz;
        for feedback in input * 6..=(input * 12).min(64) {
            let output = (multiply * f64::from(feedback) + 0.5) as u32;
            let actual = (100.0 / f64::from(input)) / f64::from(output) * f64::from(feedback);
            let error = (actual - mhz).abs();
            if error < best_error {
                best_error = error;
                best = ClockDividers { output, feedback, input };
            }
        }
    }
    best
}

/// `DisplayClkDivider`: the high and low times of a counter.
fn divider(divide: u32) -> Option<u32> {
    match divide {
        1 => Some(0x1041),
        2..=128 => {
            let high = divide / 2;
            let (low, wedge) = if divide & 1 != 0 { (high + 1, 1 << 13) } else { (high, 0) };
            Some(wedge | (low & 0x3F) | ((high << 6) & 0xFC0))
        }
        _ => None,
    }
}

/// `DisplayClkCountCalc`.
fn counter(divide: u32) -> Option<u32> {
    divider(divide).map(|d| (d & 0xFFF) | ((d << 10) & 0x00C0_0000))
}

/// `DisplayClkFindReg`: the values of the six configuration registers.
fn clock_registers(d: ClockDividers) -> Option<[u32; 6]> {
    if !(2..=64).contains(&d.feedback) {
        return None;
    }
    let index = d.feedback as usize - 1;
    let lock = LOCK_LOOKUP[index];
    let filter = ((lock >> 32) as u32 & 0xFF) | ((FILTER_LOOKUP_LOW[index] << 16) & 0x03FF_0000);
    Some([counter(d.output)?, counter(d.feedback)?, 0, divider(d.input)?, lock as u32, filter])
}

/// HDMI output: a video timing controller and a dynamic clock generator.
///
/// The resolutions are 640x480, 800x600, 1280x720, 1280x1024 and 1920x1080.
#[derive(Debug)]
pub struct HdmiOutFrontend {
    vtc: Vtc,
    clock: Mmio,
    mode: &'static DisplayMode,
    running: bool,
    _ips: [Ip; 2],
}

impl HdmiOutFrontend {
    /// Whether the hierarchy at `path` has the IP of this frontend, as PYNQ's `checkhierarchy`.
    pub fn matches(overlay: &Overlay, path: &str) -> bool {
        has(overlay, &format!("{path}/vtc_out")) && has(overlay, &format!("{path}/axi_dynclk"))
    }

    /// Takes the IP of the hierarchy at `path`, and starts the pixel clock for 640x480.
    pub fn new(overlay: &Overlay, path: &str) -> Result<Self> {
        let vtc = overlay.raw_ip(&format!("{path}/vtc_out"))?;
        let clock = overlay.raw_ip(&format!("{path}/axi_dynclk"))?;
        let output = Self {
            vtc: Vtc(vtc.mmio_at(0)?),
            clock: clock.mmio_at(0)?,
            mode: &MODES[0],
            running: false,
            _ips: [vtc, clock],
        };
        output.configure_clock()?;
        output.clock.write(CLOCK_CONTROL, 1)?;
        output.wait_clock(true)?;
        Ok(output)
    }

    /// The serial clock is five times the pixel clock.
    fn configure_clock(&self) -> Result<()> {
        let registers = clock_registers(find_dividers(self.mode.mhz * 5.0))
            .ok_or_else(|| Error::Clock("cannot make the pixel clock".into()))?;
        self.clock.write_words(CLOCK_CONFIG, &registers)
    }

    fn wait_clock(&self, running: bool) -> Result<()> {
        let deadline = Instant::now() + CLOCK_TIMEOUT;
        while (self.clock.read(CLOCK_STATUS)? & 1 != 0) != running {
            if Instant::now() > deadline {
                return Err(Error::Clock("the pixel clock generator did not respond".into()));
            }
        }
        Ok(())
    }
}

impl VideoOutFrontend for HdmiOutFrontend {
    fn start(&mut self) -> Result<()> {
        if self.running {
            return Ok(());
        }
        self.configure_clock()?;
        self.clock.write(CLOCK_CONTROL, 0)?;
        self.wait_clock(false)?;
        self.clock.write(CLOCK_CONTROL, 1)?;
        self.wait_clock(true)?;

        let m = self.mode;
        let [hps, hpe, hmax] = m.horizontal;
        let [vps, vpe, vmax] = m.vertical;
        let timing = Timing {
            h_active: m.width,
            h_front_porch: hps - m.width,
            h_sync_width: hpe - hps,
            h_back_porch: hmax - hpe + 1,
            h_sync_positive: m.positive_sync,
            v_active: m.height,
            v_front_porch: vps - m.height,
            v_sync_width: vpe - vps,
            v_back_porch: vmax - vpe + 1,
            v_sync_positive: m.positive_sync,
        };
        self.vtc.self_test()?;
        self.vtc.enable_register_update()?;
        self.vtc.set_generator_timing(&timing)?;
        self.vtc.select_generator_sources()?;
        // This releases the back pressure on the video DMA.
        self.vtc.enable_generator()?;
        self.running = true;
        Ok(())
    }

    fn stop(&mut self) -> Result<()> {
        if self.running {
            self.vtc.disable_generator()?;
            self.running = false;
        }
        Ok(())
    }

    fn mode(&mut self) -> Result<VideoMode> {
        Ok(VideoMode::new(self.mode.width, self.mode.height, 24))
    }

    /// Stops the output and selects a resolution; the frame rate and depth are ignored.
    fn set_mode(&mut self, mode: VideoMode) -> Result<()> {
        let found = MODES.iter().find(|m| (m.width, m.height) == (mode.width, mode.height));
        let found = found
            .ok_or_else(|| Error::Unsupported(format!("output resolution {}x{}", mode.width, mode.height)))?;
        self.stop()?;
        self.mode = found;
        Ok(())
    }
}

impl Drop for HdmiOutFrontend {
    fn drop(&mut self) {
        // A failure to stop cannot be reported.
        let _ = self.stop();
    }
}

/// Lock settings of the MMCM for each feedback divider.
const LOCK_LOOKUP: [u64; 64] = [
    0x31BE8FA401,
    0x31BE8FA401,
    0x423E8FA401,
    0x5AFE8FA401,
    0x73BE8FA401,
    0x8C7E8FA401,
    0x9CFE8FA401,
    0xB5BE8FA401,
    0xCE7E8FA401,
    0xE73E8FA401,
    0xFFF84FA401,
    0xFFF39FA401,
    0xFFEEEFA401,
    0xFFEBCFA401,
    0xFFE8AFA401,
    0xFFE71FA401,
    0xFFE3FFA401,
    0xFFE26FA401,
    0xFFE0DFA401,
    0xFFDF4FA401,
    0xFFDDBFA401,
    0xFFDC2FA401,
    0xFFDA9FA401,
    0xFFD90FA401,
    0xFFD90FA401,
    0xFFD77FA401,
    0xFFD5EFA401,
    0xFFD5EFA401,
    0xFFD45FA401,
    0xFFD45FA401,
    0xFFD2CFA401,
    0xFFD2CFA401,
    0xFFD2CFA401,
    0xFFD13FA401,
    0xFFD13FA401,
    0xFFD13FA401,
    0xFFCFAFA401,
    0xFFCFAFA401,
    0xFFCFAFA401,
    0xFFCFAFA401,
    0xFFCFAFA401,
    0xFFCFAFA401,
    0xFFCFAFA401,
    0xFFCFAFA401,
    0xFFCFAFA401,
    0xFFCFAFA401,
    0xFFCFAFA401,
    0xFFCFAFA401,
    0xFFCFAFA401,
    0xFFCFAFA401,
    0xFFCFAFA401,
    0xFFCFAFA401,
    0xFFCFAFA401,
    0xFFCFAFA401,
    0xFFCFAFA401,
    0xFFCFAFA401,
    0xFFCFAFA401,
    0xFFCFAFA401,
    0xFFCFAFA401,
    0xFFCFAFA401,
    0xFFCFAFA401,
    0xFFCFAFA401,
    0xFFCFAFA401,
    0xFFCFAFA401,
];
/// Loop filter settings of the MMCM for each feedback divider.
const FILTER_LOOKUP_LOW: [u32; 64] = [
    0x05F, 0x057, 0x07B, 0x05B, 0x06B, 0x073, 0x073, 0x073, 0x073, 0x04B, 0x04B, 0x04B, 0x0B3, 0x053, 0x053,
    0x053, 0x053, 0x053, 0x053, 0x053, 0x053, 0x053, 0x053, 0x063, 0x063, 0x063, 0x063, 0x063, 0x063, 0x063,
    0x063, 0x063, 0x063, 0x063, 0x063, 0x063, 0x063, 0x093, 0x093, 0x093, 0x093, 0x093, 0x093, 0x093, 0x093,
    0x093, 0x093, 0x0A3, 0x0A3, 0x0A3, 0x0A3, 0x0A3, 0x0A3, 0x0A3, 0x0A3, 0x0A3, 0x0A3, 0x0A3, 0x0A3, 0x0A3,
    0x0A3, 0x0A3, 0x0A3, 0x0A3,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_clock_dividers() {
        // 1280x720 needs 371.25 MHz; the closest is 100 MHz / 8 * 59 / 2.
        let d = find_dividers(371.25);
        assert_eq!(d, ClockDividers { output: 2, feedback: 52, input: 7 });
        let registers = clock_registers(d).unwrap();
        assert_eq!(&registers[..4], &[0x41, 0x69A, 0, 0xC4 | 1 << 13]);
        assert_eq!(divider(1), Some(0x1041));
        assert_eq!(divider(129), None);
    }
}
