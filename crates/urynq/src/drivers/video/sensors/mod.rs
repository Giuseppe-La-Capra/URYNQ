//! Drivers for MIPI CSI-2 camera sensors, as in `pynq.lib.video.sensors`.
//!
//! Each sensor implements [`CameraSensor`] and carries its register tables and the [`SensorInfo`] that
//! the camera pipeline needs. [`SENSORS`] lists those that [`detect_sensor`] looks for. As in PYNQ, a
//! sensor is reached through the I2C driver of Linux ([`LinuxI2c`]); any other
//! [`I2cMaster`](super::I2cMaster), such as [`AxiIic`](crate::drivers::iic::AxiIic), works too.

mod camera_sensor;
mod ov5640;

pub use camera_sensor::{
    find_i2c_bus, power_cycle, CameraSensor, LinuxI2c, SensorBus, SensorDriver, SensorInfo,
};
pub use ov5640::{Awb, Ov5640};

use crate::Result;

/// The supported sensors.
pub const SENSORS: &[SensorDriver] = &[Ov5640::DRIVER];

/// Identifies the camera on Linux I2C bus `bus`, or on the one that [`find_i2c_bus`] finds.
///
/// Each sensor of [`SENSORS`] is asked for its chip ID, which only reads. Returns `None` if none
/// answers with its ID.
pub fn detect_sensor(bus: Option<u32>) -> Result<Option<&'static SensorDriver>> {
    let bus = match bus {
        Some(bus) => bus,
        None => find_i2c_bus()?,
    };
    Ok(SENSORS.iter().find(|driver| driver.probe(bus)))
}
