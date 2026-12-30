//! The LEDs, switches, buttons and RGB LEDs of a board, as `pynq.lib.led`, `switch`, `button` and
//! `rgbled`.
//!
//! These are thin wrappers. [`Led`], [`Switch`] and [`Button`] work on any device with the needed
//! operations, such as the pins of an [`AxiGpio`](super::axigpio::AxiGpio). [`RgbLeds`] drives the GPIO
//! controller of the RGB LEDs itself.
//!
//! ```no_run
//! use urynq::{drivers::axigpio::AxiGpio, drivers::board::{Button, Led}, Overlay};
//!
//! // SAFETY: PYNQ has loaded this design, and nothing else is using it.
//! let overlay = unsafe { Overlay::attach("base.hwh")? };
//! let mut leds: AxiGpio = overlay.ip("leds_gpio")?;
//! let mut buttons: AxiGpio = overlay.ip("btns_gpio")?;
//! Button::new(buttons.pin(0)?).wait_for_value(1)?;
//! Led::new(leds.pin(0)?).on()?;
//! # Ok::<(), urynq::Error>(())
//! ```

use crate::{drivers::axigpio::Wires, Driver, Error, Ip, Reg, Result};

/// What an [`Led`] needs from the device that drives it.
pub trait LedDevice {
    /// Turns the LED on.
    fn on(&mut self) -> Result<()>;
    /// Turns the LED off.
    fn off(&mut self) -> Result<()>;
    /// Inverts the LED.
    fn toggle(&mut self) -> Result<()>;
}

/// What a [`Switch`] or [`Button`] needs from the device that reads it.
pub trait InputDevice {
    /// Reads the current value.
    fn read(&mut self) -> Result<u32>;
    /// Blocks until the value is `value`.
    fn wait_for_value(&mut self, value: u32) -> Result<()>;
}

impl LedDevice for Wires<'_> {
    fn on(&mut self) -> Result<()> {
        Wires::on(self)
    }

    fn off(&mut self) -> Result<()> {
        Wires::off(self)
    }

    fn toggle(&mut self) -> Result<()> {
        Wires::toggle(self)
    }
}

impl InputDevice for Wires<'_> {
    fn read(&mut self) -> Result<u32> {
        Wires::read(self)
    }

    fn wait_for_value(&mut self, value: u32) -> Result<()> {
        Wires::wait_for_value(self, value)
    }
}

/// An LED on the board.
#[derive(Debug)]
pub struct Led<D>(D);

impl<D: LedDevice> Led<D> {
    /// Makes an LED from the device that drives it.
    pub fn new(device: D) -> Self {
        Self(device)
    }

    /// Turns the LED on.
    pub fn on(&mut self) -> Result<()> {
        self.0.on()
    }

    /// Turns the LED off.
    pub fn off(&mut self) -> Result<()> {
        self.0.off()
    }

    /// Turns the LED on if it is off, and off if it is on.
    pub fn toggle(&mut self) -> Result<()> {
        self.0.toggle()
    }
}

/// A switch on the board: 1 is up and 0 is down.
#[derive(Debug)]
pub struct Switch<D>(D);

impl<D: InputDevice> Switch<D> {
    /// Makes a switch from the device that reads it.
    pub fn new(device: D) -> Self {
        Self(device)
    }

    /// Reads the position of the switch.
    pub fn read(&mut self) -> Result<u32> {
        self.0.read()
    }

    /// Blocks until the switch is at `value`, which is 0 or 1.
    pub fn wait_for_value(&mut self, value: u32) -> Result<()> {
        check_level(value)?;
        self.0.wait_for_value(value)
    }
}

/// A push button on the board: 1 is pressed and 0 is released.
#[derive(Debug)]
pub struct Button<D>(D);

impl<D: InputDevice> Button<D> {
    /// Makes a button from the device that reads it.
    pub fn new(device: D) -> Self {
        Self(device)
    }

    /// Reads whether the button is pressed.
    pub fn read(&mut self) -> Result<u32> {
        self.0.read()
    }

    /// Blocks until the button is pressed (1) or released (0).
    pub fn wait_for_value(&mut self, value: u32) -> Result<()> {
        check_level(value)?;
        self.0.wait_for_value(value)
    }
}

fn check_level(value: u32) -> Result<()> {
    if value > 1 {
        return Err(Error::Unsupported(format!("the value must be 0 or 1, not {value}")));
    }
    Ok(())
}

/// Color of an RGB LED that is off.
pub const RGB_CLEAR: u32 = 0;
/// Blue.
pub const RGB_BLUE: u32 = 1;
/// Green.
pub const RGB_GREEN: u32 = 2;
/// Cyan.
pub const RGB_CYAN: u32 = 3;
/// Red.
pub const RGB_RED: u32 = 4;
/// Magenta.
pub const RGB_MAGENTA: u32 = 5;
/// Yellow.
pub const RGB_YELLOW: u32 = 6;
/// White.
pub const RGB_WHITE: u32 = 7;

/// The GPIO controller of the RGB LEDs, which PYNQ expects to be called `rgbleds_gpio`.
///
/// Each LED has three bits of the first channel, starting with the LED of the lowest index.
#[derive(Debug)]
pub struct RgbLeds {
    data: Reg,
    value: u32,
    start_index: Option<u32>,
    _ip: Ip,
}

impl Driver for RgbLeds {
    const BINDS: &'static [&'static str] = &["xilinx.com:ip:axi_gpio:2.0"];

    fn new(ip: Ip) -> Result<Self> {
        let data = ip.mmio("S_AXI")?.reg(0)?;
        // The LEDs that are already lit stay lit: start from what the outputs are, not from 0.
        let value = data.read();
        Ok(Self { data, value, start_index: None, _ip: ip })
    }
}

impl RgbLeds {
    /// Sets the index of the LED in the lowest bits. Without this it is the lowest index that
    /// [`RgbLeds::led`] was given.
    pub fn set_start_index(&mut self, start_index: u32) {
        self.start_index = Some(self.start_index.map_or(start_index, |old| old.min(start_index)));
    }

    /// Returns the RGB LED with the number `index`, such as 4 or 5 on a PYNQ-Z1.
    ///
    /// An index below the lowest one so far becomes the new start, as in PYNQ. Fails if the LED does
    /// not fit in the 32 bits of the channel.
    pub fn led(&mut self, index: u32) -> Result<RgbLed<'_>> {
        let start = self.start_index.map_or(index, |start| start.min(index));
        let shift = (index - start)
            .checked_mul(3)
            .filter(|&shift| shift <= 29)
            .ok_or_else(|| Error::NotFound { kind: "RGB LED", name: index.to_string() })?;
        self.start_index = Some(start);
        Ok(RgbLed { leds: self, shift })
    }
}

/// One RGB LED, returned by [`RgbLeds::led`].
#[derive(Debug)]
pub struct RgbLed<'a> {
    leds: &'a mut RgbLeds,
    shift: u32,
}

impl RgbLed<'_> {
    /// Turns the LED on in a color from 0 to 7, such as [`RGB_RED`].
    pub fn on(&mut self, color: u32) -> Result<()> {
        if color > RGB_WHITE {
            return Err(Error::Unsupported(format!("color {color} is not from 0 to 7")));
        }
        self.set(color);
        Ok(())
    }

    /// Turns the LED off.
    pub fn off(&mut self) {
        self.set(RGB_CLEAR);
    }

    /// The same as [`RgbLed::on`].
    pub fn write(&mut self, color: u32) -> Result<()> {
        self.on(color)
    }

    /// The color last written to the LED.
    pub fn read(&self) -> u32 {
        (self.leds.value >> self.shift) & 0x7
    }

    fn set(&mut self, color: u32) {
        self.leds.value = (self.leds.value & !(0x7 << self.shift)) | (color << self.shift);
        self.leds.data.write(self.leds.value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{drivers::axigpio::AxiGpio, Design, Overlay};

    fn overlay() -> Overlay {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/wiring.hwh");
        Overlay::simulated(Design::from_file(path).unwrap())
    }

    #[test]
    fn leds_and_switches_use_gpio_pins() {
        let overlay = overlay();
        let mut gpio: AxiGpio = overlay.ip("gpio").unwrap();
        Led::new(gpio.pin(1).unwrap()).on().unwrap();
        assert_eq!(gpio.channel1.read().unwrap(), 0b10);
        Led::new(gpio.pin(1).unwrap()).toggle().unwrap();
        let mut switch = Switch::new(gpio.pin(0).unwrap());
        assert_eq!(switch.read().unwrap(), 0);
        switch.wait_for_value(0).unwrap();
        assert!(switch.wait_for_value(2).is_err());
    }

    #[test]
    fn lit_rgb_leds_stay_lit() {
        let overlay = overlay();
        overlay.raw_ip("gpio").unwrap().mmio("S_AXI").unwrap().write(0, 0b111_000).unwrap();
        let mut leds: RgbLeds = overlay.ip("gpio").unwrap();
        leds.set_start_index(0);
        leds.led(0).unwrap().write(RGB_RED).unwrap();
        drop(leds);
        let data = overlay.raw_ip("gpio").unwrap().mmio("S_AXI").unwrap().read(0).unwrap();
        assert_eq!(data, 0b111_000 | RGB_RED);
    }

    #[test]
    fn rgb_leds_share_one_register() {
        let overlay = overlay();
        let mut leds: RgbLeds = overlay.ip("gpio").unwrap();
        leds.led(4).unwrap().on(RGB_RED).unwrap();
        leds.led(5).unwrap().on(RGB_GREEN).unwrap();
        assert_eq!(leds.data.read(), 0b010_100);
        leds.led(4).unwrap().off();
        assert_eq!((leds.led(5).unwrap().read(), leds.data.read()), (RGB_GREEN, 0b010_000));
        assert!(leds.led(5).unwrap().on(8).is_err());
        assert!(leds.led(40).is_err());
    }
}
