# Use MicroBlaze subsystems, Pmod and Grove

A MicroBlaze subsystem is a small processor in the programmable logic with its program in a block RAM
that Linux can also write. PYNQ uses one, called an IO processor (IOP), for each Pmod connector. This has
not been run on a board yet.

You need a design with such a subsystem, the compiled program as a `.bin` file, and root (the reset is a
PS GPIO pin). URYNQ does not compile C code; use programs that are already built, such as those that come
with PYNQ.

## Load a program

```rust,ignore
use urynq::drivers::microblaze::{Microblaze, MicroblazeInfo};

let info = MicroblazeInfo::hierarchy("iop_pmoda");
let mut mb = Microblaze::new(&overlay, &info, "pmod_mailbox.bin")?; // loads and starts

mb.write(0xF000, 1)?; // shared memory
let value = mb.read(0xF000)?;
mb.reset()?; // holds the processor in reset
mb.program()?; // loads the program again and starts it
```

[`MicroblazeInfo::hierarchy`](../api/urynq/drivers/microblaze/struct.MicroblazeInfo.html#method.hierarchy)
gives the names that PYNQ uses for a hierarchy. If your design uses other names, fill in the fields of
`MicroblazeInfo` yourself. Dropping a [`Microblaze`](../api/urynq/drivers/microblaze/struct.Microblaze.html)
leaves the processor running.

## Wait for the processor

```rust,ignore
use std::time::Duration;

mb.clear_interrupt()?; // before the request, so that the answer is not missed
mb.write(0xF000, 1)?;
if mb.wait_interrupt_timeout(Duration::from_secs(1))? {
    mb.clear_interrupt()?;
}
```

For programs that talk in bytes, as PYNQ's `SimpleMBStream`, use
[`MbStream`](../api/urynq/drivers/microblaze/streams/struct.MbStream.html):

```rust,ignore
use urynq::drivers::microblaze::streams::MbStream;

let stream = MbStream::new(&mb)?;
stream.write_u32(42)?;
let answer = stream.read_u32()?; // spins until four bytes have arrived
```

## Use a Pmod peripheral

[`drivers::pmod`](../api/urynq/drivers/pmod/index.html) has a driver for each peripheral. Each one loads
its own program into the IO processor. The file name is the driver's `PROGRAM` constant; give the path
where you keep it. `pmod::pmoda()` and `pmod::pmodb()` name the two IO processors.

```rust,ignore
use urynq::drivers::pmod::{self, Adc};

let adc = Adc::new(&overlay, &pmod::pmoda(), "pmod/pmod_adc.bin")?;
let volts = adc.read([true, false, false])?; // channel 1 only
println!("{:.3} V", volts[0]);
```

An IO processor runs one driver at a time: drop the driver before you create another one for the same
connector. The other drivers follow the same pattern, for example `Dac`, `Als`, `Tmp2`, `Oled`, `Pwm` and
`Timer`.

For single digital pins, use
[`Io`](../api/urynq/drivers/pmod/struct.Io.html). The pins are 0 to 3 on the upper row and 4 to 7 on the
lower row, from right to left.

```rust,ignore
use urynq::{
    drivers::pmod::{self, DevMode, Io},
    gpio::Direction,
};

let program = format!("pmod/{}", DevMode::PROGRAM);
let pin = Io::new(&overlay, &pmod::pmodb(), program, 0, Direction::Out)?;
pin.write(true)?;
```

## Use a Grove module

With the Pmod to Grove adapter, name the group of pins (`G1` to `G4`). I2C modules work on `G3` and `G4`
only.

```rust,ignore
use urynq::drivers::pmod::{self, GroveAdc, GroveGroup, GroveLight};

let light = GroveLight::new(
    &overlay,
    &pmod::pmoda(),
    format!("pmod/{}", GroveAdc::PROGRAM),
    GroveGroup::G3,
)?;
println!("{}", light.read()?); // resistance of the sensor
```

The [module documentation](../api/urynq/drivers/pmod/index.html) lists the other Grove drivers.

## What is not ported

- Compiling C for the MicroBlaze, and PYNQ's Jupyter magics.
- RPC to a MicroBlaze (`MicroblazeRPC`, `MicroblazeLibrary`).

PYNQ 4.1.0 itself has no Arduino or Raspberry Pi IO processor drivers in `pynq.lib`; older PYNQ versions
did. Their MicroBlaze programs can still be loaded with `Microblaze` and reached through the shared
memory.
