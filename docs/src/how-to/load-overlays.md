# Load an overlay

An [`Overlay`](../api/urynq/overlay/struct.Overlay.html) is a design that is in the programmable logic.
There are three ways to get one.

| You want to | Use |
|---|---|
| load a bitstream, as PYNQ's `Overlay("design.bit")` | `Overlay::load` |
| use the design that is already loaded, as with `download=False` | `Overlay::attach` |
| run without hardware | `Overlay::simulated` |

## Load a bitstream

Put the files of the design in one folder, with the same name:

| File | Needed | Use |
|---|---|---|
| `design.bit` | yes | the bitstream |
| `design.hwh` | yes | describes the design |
| `design.dtbo` | no | device tree overlay, given to the kernel |

```rust,no_run
use urynq::Overlay;

fn main() -> urynq::Result<()> {
    // SAFETY: design.hwh describes design.bit, and nothing else uses the programmable logic.
    let overlay = unsafe { Overlay::load("design.bit")? };
    for module in overlay.design().addressable() {
        println!("{}", module.path);
    }
    Ok(())
}
```

[`load`](../api/urynq/overlay/struct.Overlay.html#method.load) is `unsafe` because the program cannot
check what it relies on. You promise that:

- the handoff file describes exactly the design in the bitstream;
- no other program uses or loads the programmable logic while the overlay, or anything obtained from
  it, is in use;
- what your code writes to the registers is right. Some IP can write to any memory when told to.

## Attach to a loaded design

```rust,no_run
use urynq::Overlay;

fn main() -> urynq::Result<()> {
    // SAFETY: this design is loaded and clocked, and nothing else uses it.
    let overlay = unsafe { Overlay::attach("design.hwh")? };
    Ok(())
}
```

`attach` takes the handoff file, not the bitstream. It loads nothing and sets no clock.

## Use a simulated design

```rust,no_run
use urynq::{Design, Overlay};

fn main() -> urynq::Result<()> {
    let overlay = Overlay::simulated(Design::from_file("design.hwh")?);
    Ok(())
}
```

See [Test without hardware](test-without-hardware.md).

## What `load` does

The steps are those of PYNQ's `Overlay.download`:

1. Reads the bitstream, the handoff file and the `.dtbo`, if there is one. The design must be for
   Zynq-7000 or Zynq UltraScale+.
2. Sets the four clocks of the programmable logic to the frequencies the design was built for. A clock
   that the design does not use is set to 100 MHz.
3. Writes the bitstream to `/lib/firmware`, as `design.bin`.
4. Uses the shutdown managers of the previously loaded design, and records those of the new one.
5. Asks the FPGA manager to load the bitstream.
6. On Zynq UltraScale+, sets the widths of the ports between the processor and the logic.
7. Gives the `.dtbo` to the kernel, if there is one. It fails if the kernel does not apply it.

## Shutdown managers

A [shutdown manager](https://docs.amd.com/r/en-US/pg305-dfx-axi-shutdown-manager) ends the AXI
transfers through it before the logic is replaced. A new process cannot know what an earlier one
loaded, so `load` records the addresses of the shutdown managers of the design it loads in
`/run/urynq-loaded`. The next `load` reads the file and shuts those down first. The file is gone after
a reboot.

A shutdown manager of a design that something else loaded, such as PYNQ, is not used. If a shutdown
manager does not answer, URYNQ logs a warning and continues.

## Read and set the clocks

The clocks from the processing system to the programmable logic are numbered 0 to 3.

```rust,no_run
use urynq::Overlay;

fn show(overlay: &Overlay) -> urynq::Result<()> {
    let actual = overlay.set_pl_clock_mhz(0, 100.0)?;
    println!("asked 100 MHz, got {actual}");
    println!("clock 0: {} MHz", overlay.pl_clock_mhz(0)?);
    println!("processor: {} MHz", overlay.cpu_mhz()?);
    Ok(())
}
```

`set_pl_clock_mhz` sets the closest frequency that the dividers can make and that is at most 1% above
the request, and returns it. Do not exceed what the design was built for. These methods fail on a
simulated overlay.

## Replace a part of the design

See [Reconfigure part of the logic](partial-reconfiguration.md).
