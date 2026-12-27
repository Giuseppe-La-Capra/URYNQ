//! The OV5640 sensor of the Digilent Pcam 5C, as in `pynq.lib.video.sensors.ov5640`.

use std::{any::Any, fmt, thread::sleep, time::Duration};

use super::{power_cycle, CameraSensor, SensorBus, SensorDriver, SensorInfo};
use crate::{
    drivers::video::{BayerPhase, I2cMaster},
    Error, Mmio, Result,
};

/// How long PYNQ waits after power edges and the software reset.
const SETTLE: Duration = Duration::from_secs(1);

// The register tables are those of PYNQ, ported there from pcam_5c.h.

/// Common initialization.
const CFG_INIT: &[(u16, u8)] = &[
    (0x3008, 0x42),
    (0x3103, 0x03),
    (0x3017, 0x00),
    (0x3018, 0x00),
    (0x3034, 0x18),
    (0x3035, 0x11),
    (0x3036, 0x38),
    (0x3037, 0x11),
    (0x3108, 0x01),
    (0x303D, 0x10),
    (0x303B, 0x19),
    (0x3630, 0x2E),
    (0x3631, 0x0E),
    (0x3632, 0xE2),
    (0x3633, 0x23),
    (0x3621, 0xE0),
    (0x3704, 0xA0),
    (0x3703, 0x5A),
    (0x3715, 0x78),
    (0x3717, 0x01),
    (0x370B, 0x60),
    (0x3705, 0x1A),
    (0x3905, 0x02),
    (0x3906, 0x10),
    (0x3901, 0x0A),
    (0x3731, 0x02),
    (0x3600, 0x37),
    (0x3601, 0x33),
    (0x302D, 0x60),
    (0x3620, 0x52),
    (0x371B, 0x20),
    (0x471C, 0x50),
    (0x3A13, 0x43),
    (0x3A18, 0x00),
    (0x3A19, 0xF8),
    (0x3635, 0x13),
    (0x3636, 0x06),
    (0x3634, 0x44),
    (0x3622, 0x01),
    (0x3C01, 0x34),
    (0x3C04, 0x28),
    (0x3C05, 0x98),
    (0x3C06, 0x00),
    (0x3C07, 0x08),
    (0x3C08, 0x00),
    (0x3C09, 0x1C),
    (0x3C0A, 0x9C),
    (0x3C0B, 0x40),
    (0x503D, 0x00),
    (0x3820, 0x46),
    (0x300E, 0x45),
    (0x4800, 0x14),
    (0x302E, 0x08),
    (0x4300, 0x6F),
    (0x501F, 0x01),
    (0x4713, 0x03),
    (0x4407, 0x04),
    (0x440E, 0x00),
    (0x460B, 0x35),
    (0x460C, 0x20),
    (0x3824, 0x01),
    (0x5000, 0x07),
    (0x5001, 0x03),
];

/// 1280x720 at 60 frames per second.
const CFG_720P_60FPS: &[(u16, u8)] = &[
    (0x3035, 0x21),
    (0x3036, 0x46),
    (0x3037, 0x05),
    (0x3108, 0x11),
    (0x3034, 0x1A),
    (0x3800, 0x00),
    (0x3801, 0x00),
    (0x3802, 0x00),
    (0x3803, 0x08),
    (0x3804, 0x0A),
    (0x3805, 0x3B),
    (0x3806, 0x07),
    (0x3807, 0x9B),
    (0x3810, 0x00),
    (0x3811, 0x00),
    (0x3812, 0x00),
    (0x3813, 0x00),
    (0x3808, 0x05),
    (0x3809, 0x00),
    (0x380A, 0x02),
    (0x380B, 0xD0),
    (0x380C, 0x07),
    (0x380D, 0x68),
    (0x380E, 0x03),
    (0x380F, 0xD8),
    (0x3814, 0x31),
    (0x3815, 0x31),
    (0x3821, 0x01),
    (0x4837, 0x24),
    (0x3618, 0x00),
    (0x3612, 0x59),
    (0x3708, 0x64),
    (0x3709, 0x52),
    (0x370C, 0x03),
    (0x4300, 0x00),
    (0x501F, 0x03),
];

/// 1920x1080 at 15 frames per second.
const CFG_1080P_15FPS: &[(u16, u8)] = &[
    (0x3035, 0x41),
    (0x3036, 0x69),
    (0x3037, 0x05),
    (0x3108, 0x11),
    (0x3034, 0x1A),
    (0x3800, 0x01),
    (0x3801, 0x50),
    (0x3802, 0x01),
    (0x3803, 0xAA),
    (0x3804, 0x08),
    (0x3805, 0xEF),
    (0x3806, 0x05),
    (0x3807, 0xF9),
    (0x3810, 0x00),
    (0x3811, 0x10),
    (0x3812, 0x00),
    (0x3813, 0x0C),
    (0x3808, 0x07),
    (0x3809, 0x80),
    (0x380A, 0x04),
    (0x380B, 0x38),
    (0x380C, 0x09),
    (0x380D, 0xC4),
    (0x380E, 0x04),
    (0x380F, 0x60),
    (0x3814, 0x11),
    (0x3815, 0x11),
    (0x3821, 0x00),
    (0x4837, 0x30),
    (0x3618, 0x00),
    (0x3612, 0x59),
    (0x3708, 0x64),
    (0x3709, 0x52),
    (0x370C, 0x03),
    (0x4300, 0x00),
    (0x501F, 0x03),
];

/// 1920x1080 at 30 frames per second.
const CFG_1080P_30FPS: &[(u16, u8)] = &[
    (0x3035, 0x21),
    (0x3036, 0x69),
    (0x3037, 0x05),
    (0x3108, 0x11),
    (0x3034, 0x1A),
    (0x3800, 0x01),
    (0x3801, 0x50),
    (0x3802, 0x01),
    (0x3803, 0xAA),
    (0x3804, 0x08),
    (0x3805, 0xEF),
    (0x3806, 0x05),
    (0x3807, 0xF9),
    (0x3810, 0x00),
    (0x3811, 0x10),
    (0x3812, 0x00),
    (0x3813, 0x0C),
    (0x3808, 0x07),
    (0x3809, 0x80),
    (0x380A, 0x04),
    (0x380B, 0x38),
    (0x380C, 0x09),
    (0x380D, 0xC4),
    (0x380E, 0x04),
    (0x380F, 0x60),
    (0x3814, 0x11),
    (0x3815, 0x11),
    (0x3821, 0x00),
    (0x4837, 0x18),
    (0x3618, 0x00),
    (0x3612, 0x59),
    (0x3708, 0x64),
    (0x3709, 0x52),
    (0x370C, 0x03),
    (0x4300, 0x00),
    (0x501F, 0x03),
];

/// Advanced auto white balance.
const CFG_ADVANCED_AWB: &[(u16, u8)] = &[
    (0x3406, 0x00),
    (0x5192, 0x04),
    (0x5191, 0xF8),
    (0x518D, 0x26),
    (0x518F, 0x42),
    (0x518E, 0x2B),
    (0x5190, 0x42),
    (0x518B, 0xD0),
    (0x518C, 0xBD),
    (0x5187, 0x18),
    (0x5188, 0x18),
    (0x5189, 0x56),
    (0x518A, 0x5C),
    (0x5186, 0x1C),
    (0x5181, 0x50),
    (0x5184, 0x20),
    (0x5182, 0x11),
    (0x5183, 0x00),
    (0x5001, 0x03),
];

/// Simple auto white balance.
const CFG_SIMPLE_AWB: &[(u16, u8)] = &[
    (0x518D, 0x00),
    (0x518F, 0x20),
    (0x518E, 0x00),
    (0x5190, 0x20),
    (0x518B, 0x00),
    (0x518C, 0x00),
    (0x5187, 0x10),
    (0x5188, 0x10),
    (0x5189, 0x40),
    (0x518A, 0x40),
    (0x5186, 0x10),
    (0x5181, 0x58),
    (0x5184, 0x25),
    (0x5182, 0x11),
    (0x3406, 0x00),
    (0x5183, 0x80),
    (0x5191, 0xFF),
    (0x5192, 0x00),
    (0x5001, 0x03),
];

/// No auto white balance.
const CFG_DISABLE_AWB: &[(u16, u8)] = &[(0x5001, 0x02)];

const INFO: SensorInfo = SensorInfo {
    name: "OV5640",
    address: 0x3C,
    id_register: 0x300A,
    id_value: 0x5640,
    id_bytes: 2,
    lane_count: 2,
    // The initialization sets the flip bits of 0x3820, which shifts the Bayer grid by a line.
    bayer_phase: BayerPhase::Bggr,
    wb_gains: [1.0, 1.0, 1.0],
    black_level: 0.0,
    gamma: 1.0,
    modes: &[((1280, 720, 60), 0), ((1920, 1080, 30), 1), ((1920, 1080, 15), 2)],
    register_delay: Duration::from_millis(10),
};

/// The auto white balance of the sensor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Awb {
    /// The advanced algorithm.
    Advanced,
    /// The simple algorithm.
    Simple,
    /// Off.
    Disabled,
}

/// Driver for the OV5640.
pub struct Ov5640 {
    bus: SensorBus,
    awb: Option<Awb>,
}

impl fmt::Debug for Ov5640 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ov5640").field("awb", &self.awb).finish_non_exhaustive()
    }
}

impl Ov5640 {
    /// The entry of this sensor in [`SENSORS`](super::SENSORS).
    pub const DRIVER: SensorDriver =
        SensorDriver { info: &INFO, new: |bus| Box::new(Ov5640 { bus, awb: None }) };

    /// The driver of a sensor on `bus`. The sensor is not accessed.
    pub fn new(bus: impl I2cMaster + Send + 'static) -> Self {
        Self { bus: Box::new(bus), awb: None }
    }

    /// The white balance mode that was last written, as the sensor cannot tell it. `None` before
    /// the sensor is configured.
    pub fn awb(&self) -> Option<Awb> {
        self.awb
    }

    /// Sets the white balance mode.
    pub fn set_awb(&mut self, mode: Awb) -> Result<()> {
        self.write_config(match mode {
            Awb::Advanced => CFG_ADVANCED_AWB,
            Awb::Simple => CFG_SIMPLE_AWB,
            Awb::Disabled => CFG_DISABLE_AWB,
        })?;
        self.awb = Some(mode);
        Ok(())
    }

    /// [`CameraSensor::configure`], waiting `reset_settle` instead of one second after the software
    /// reset, for the clock and PLL of the sensor to settle.
    pub fn configure_with(
        &mut self,
        mode: u32,
        gpio: &Mmio,
        cycle: bool,
        reset_settle: Duration,
    ) -> Result<()> {
        let table = match mode {
            0 => CFG_720P_60FPS,
            1 => CFG_1080P_30FPS,
            2 => CFG_1080P_15FPS,
            _ => return Err(Error::Unsupported(format!("OV5640 mode {mode}: it must be 0, 1 or 2"))),
        };
        if cycle {
            power_cycle(gpio, SETTLE)?;
        }
        self.verify_sensor_id()?;

        self.write_reg(0x3103, 0x11)?;
        self.write_reg(0x3008, 0x82)?;
        sleep(reset_settle);

        self.write_config(CFG_INIT)?;

        self.write_reg(0x3008, 0x42)?;
        self.write_config(table)?;

        // Wake the sensor, then power it down to set up the white balance.
        self.write_reg(0x3008, 0x02)?;
        sleep(Duration::from_millis(10));
        self.write_reg(0x3008, 0x42)?;
        self.set_awb(Awb::Advanced)
    }
}

impl CameraSensor for Ov5640 {
    fn info(&self) -> &'static SensorInfo {
        &INFO
    }

    fn bus(&mut self) -> &mut dyn I2cMaster {
        self.bus.as_mut()
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn configure(&mut self, mode: u32, gpio: &Mmio, power_cycle: bool) -> Result<()> {
        self.configure_with(mode, gpio, power_cycle, SETTLE)
    }

    fn start(&mut self) -> Result<()> {
        self.write_reg(0x3008, 0x02)
    }

    fn stop(&mut self) -> Result<()> {
        self.write_reg(0x3008, 0x42)
    }

    fn test_pattern(&mut self, enable: bool) -> Result<()> {
        let value = self.read_reg(0x503D)?;
        self.write_reg(0x503D, if enable { value | 0x80 } else { value & !0x80 })
    }

    fn mirror(&mut self) -> Result<()> {
        let value = self.read_reg(0x3821)?;
        self.write_reg(0x3821, value ^ 0x06)
    }

    fn flip(&mut self) -> Result<()> {
        let value = self.read_reg(0x3820)?;
        self.write_reg(0x3820, value ^ 0x06)
    }
}
