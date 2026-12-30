# Wait for interrupts

Block a thread until an interrupt line from the programmable logic is high, with
[`Interrupt`](../api/urynq/interrupt/struct.Interrupt.html). This has not been run on a board yet.

## Check the requirements

Linux must offer the processor interrupt line that the signal ends at as a UIO device (`/dev/uioN`), as
PYNQ images do. The signal can reach the processor directly, or through one or more AXI interrupt
controllers (`axi_intc`). The driver finds the route in the handoff file and programs the controllers.

## Get an interrupt

Name a pin by the path of the IP and the name of its port:

```rust,ignore
let button = overlay.interrupt("btns_gpio/ip2intc_irpt")?;
```

If you hold the [`Ip`](../api/urynq/overlay/struct.Ip.html), for example inside a
[driver](write-drivers.md), give only the port name:

```rust,ignore
let ip = overlay.raw_ip("btns_gpio")?;
let button = ip.interrupt("ip2intc_irpt")?;
```

A name that the design does not connect to the processor fails with `Error::NotFound`. To list the pins
that are connected, use [`Design::interrupts`](../api/urynq/hwh/struct.Design.html#method.interrupts):

```rust,ignore
for pin in overlay.design().interrupts()?.pins.keys() {
    println!("{pin}");
}
```

## Wait

```rust,ignore
use std::time::Duration;

let button = overlay.interrupt("btns_gpio/ip2intc_irpt")?;
button.wait()?; // blocks until the line is high

if !button.wait_timeout(Duration::from_secs(1))? {
    println!("no interrupt within a second");
}
```

[`wait_timeout`](../api/urynq/interrupt/struct.Interrupt.html#method.wait_timeout) returns `false` if
the time runs out.

## Clear the cause in the IP

The signal is a level. `wait` does not clear the cause, as PYNQ does not. Clear it in the IP before you
wait again, or the next `wait` returns at once. How depends on the IP. For an AXI GPIO, the interrupt
also has to be enabled in the IP; [`AxiGpio`](gpio.md#wait-for-an-input) does both for you:

```rust,ignore
use urynq::drivers::axigpio::AxiGpio;

let mut buttons: AxiGpio = overlay.ip("btns_gpio")?;
buttons.channel1.wait_for_interrupt()?; // enables, waits, clears
```

The drivers for [DMA](dma.md) and [video](video.md) also clear their own interrupts.

## Wait in several threads

Several threads can wait at the same time, on different lines of the same controller too:

```rust,ignore
let buttons = overlay.interrupt("btns_gpio/ip2intc_irpt")?;
let switches = overlay.interrupt("switches_gpio/ip2intc_irpt")?;

std::thread::scope(|scope| {
    scope.spawn(|| buttons.wait());
    scope.spawn(|| switches.wait());
});
```

There is no asyncio. The calling thread blocks.
