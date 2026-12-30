# Use GPIO, LEDs, switches and buttons

There are two kinds of GPIO: pins of the processing system (PS GPIO), which Linux controls, and AXI GPIO
controllers in the programmable logic. The board LEDs, switches and buttons are on AXI GPIO in PYNQ's
base designs. None of this has been run on a board yet.

## Use a PS GPIO pin

Use [`Gpio`](../api/urynq/gpio/struct.Gpio.html). It needs root.

```rust,ignore
use urynq::gpio::{Direction, Gpio};

let led = Gpio::new(Gpio::pin(10, None)?, Direction::Out)?;
led.write(true)?;

let input = Gpio::new(Gpio::pin(11, None)?, Direction::In)?;
let high = input.read()?;
```

[`Gpio::pin`](../api/urynq/gpio/struct.Gpio.html#method.pin) turns a number counted from the first user
pin into the kernel's number. It works on Zynq-7000 and Zynq UltraScale+. A pin is unexported when the
`Gpio` is dropped, so keep it as long as you need the level.

## Drive a PS GPIO pin that is wired to an IP

A design often connects PS GPIO to a port of an IP, such as a reset, through an `xlslice`. Ask the IP for
the pin by its port name. It is opened as an output.

```rust,ignore
let ip = overlay.raw_ip("my_ip")?;
let reset = ip.gpio("reset_in")?;
reset.write(true)?;
```

[`Design::gpio`](../api/urynq/hwh/struct.Design.html#method.gpio) lists the lines the design has, with the
pins that each one drives.

## Use an AXI GPIO controller

[`AxiGpio`](../api/urynq/drivers/axigpio/struct.AxiGpio.html) has two channels of up to 32 pins. You read
or write [`Wires`](../api/urynq/drivers/axigpio/struct.Wires.html): one pin, or a range where bit 0 is the
lowest pin.

```rust,ignore
use urynq::drivers::axigpio::{AxiGpio, Direction};

let mut gpio: AxiGpio = overlay.ip("axi_gpio_0")?;
gpio.set_direction(Direction::Output, 1)?; // channel 1 or 2

gpio.pin(0)?.on()?; // channel 1
gpio.channel2.wires(0..4)?.write(0b1010)?; // the end is not included
```

The default direction is `InOut`: reading a pin makes it an input, and writing it makes it an output. The
driver remembers what it wrote, starting from zero, and does not read back the levels that another program
left. So the first write of a pin sets the other pins of the channel to 0.

[`set_length`](../api/urynq/drivers/axigpio/struct.AxiGpio.html#method.set_length) limits the pins that
`pin` accepts to those that are connected.

## Wait for an input

If the interrupt of the controller is connected (`ip2intc_irpt`), you can sleep until inputs change:

```rust,ignore
let mut buttons: AxiGpio = overlay.ip("btns_gpio")?;
buttons.pin(0)?.wait_for_value(1)?;

buttons.channel1.wait_for_interrupt()?; // any change on the channel
```

See [Wait for interrupts](interrupts.md).

## Use the board's LEDs, switches and buttons

[`Led`, `Switch` and `Button`](../api/urynq/drivers/board/index.html) wrap wires of an AXI GPIO. The IP
names are those of your design; these are the ones of PYNQ's base designs.

```rust,ignore
use urynq::drivers::{
    axigpio::AxiGpio,
    board::{Button, Led, Switch},
};

let mut leds: AxiGpio = overlay.ip("leds_gpio")?;
let mut buttons: AxiGpio = overlay.ip("btns_gpio")?;
let mut switches: AxiGpio = overlay.ip("switches_gpio")?;

Button::new(buttons.pin(0)?).wait_for_value(1)?; // pressed
Led::new(leds.pin(0)?).toggle()?;
let up = Switch::new(switches.pin(0)?).read()? == 1;
```

## Light the RGB LEDs

[`RgbLeds`](../api/urynq/drivers/board/struct.RgbLeds.html) drives the GPIO controller of the RGB LEDs,
with three bits for each LED.

```rust,ignore
use urynq::drivers::board::{RgbLeds, RGB_GREEN};

let mut rgb: RgbLeds = overlay.ip("rgbleds_gpio")?;
let mut led = rgb.led(4)?; // the LED number on the board, such as 4 or 5 on a PYNQ-Z1
led.on(RGB_GREEN)?;
led.off();
```

The lowest number you ask for is taken as the LED in the lowest bits. If you use a higher one first,
call `set_start_index` before it.
