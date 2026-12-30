# Read and write registers

Offsets are in bytes and are multiples of four. Registers are 32 bits wide.

## Get a window onto an IP

Take the IP from the overlay, then ask for the window of one of its memory-mapped interfaces:

```rust,no_run
use urynq::Overlay;

fn run(overlay: &Overlay) -> urynq::Result<()> {
    let fir = overlay.raw_ip("radio/fir_0")?; // or keep the `Ip` of your driver
    let regs = fir.mmio("s_axi")?;
    regs.write(0x10, 1)?;
    let value = regs.read(0x10)?;
    println!("{value:#x} at {:#x}", regs.phys_addr());
    Ok(())
}
```

- [`Ip::mmio`](../api/urynq/overlay/struct.Ip.html#method.mmio) takes the name of the interface, as in
  the handoff file. It fails if the interface has no address range, or several.
- [`Ip::mmio_at`](../api/urynq/overlay/struct.Ip.html#method.mmio_at) takes a position in
  `ip.module().segments`. Use it when an interface has several ranges.

`ip.module().segments` lists each range with its `interface`, `base` and `size`.

## Use the window

An [`Mmio`](../api/urynq/mmio/struct.Mmio.html) checks every access. It returns an error if the offset
is outside the window or not a multiple of four.

| Method | Does |
|---|---|
| `read(offset)`, `write(offset, value)` | one word |
| `read_words(offset, &mut words)`, `write_words(offset, &words)` | consecutive words |
| `fill(offset, count, value)` | the same value to `count` words |
| `window(offset, len)` | a smaller window |
| `reg(offset)` | a handle to one register |
| `len()`, `phys_addr()` | size and physical address |

## Keep a register handle

Get a [`Reg`](../api/urynq/mmio/struct.Reg.html) once and use it many times. It is checked when it is
created; reading or writing it is then a single load or store that cannot fail.

```rust
use urynq::Mmio;

fn main() -> urynq::Result<()> {
    let regs = Mmio::anonymous(4096)?; // ordinary memory, so this runs on any computer
    let control = regs.reg(0x00)?;
    control.write(0b0001);
    control.modify(|value| value | 0b1000);
    assert_eq!(control.read(), 0b1001);
    Ok(())
}
```

## Work with bit fields

A [`Field`](../api/urynq/mmio/struct.Field.html) is a group of adjacent bits of a `Reg`. It takes the
lowest bit and the number of bits.

```rust
use urynq::Mmio;

fn main() -> urynq::Result<()> {
    let control = Mmio::anonymous(4096)?.reg(0x00)?;
    let enable = control.field(0, 1)?;
    let gain = control.field(8, 4)?;

    gain.write(5); // reads the register, changes the field, writes it back
    assert_eq!(gain.read(), 5);

    // Several fields in one write.
    let word = gain.insert(enable.insert(0, 1), 9);
    control.write(word);
    assert_eq!((enable.read(), gain.read()), (1, 9));
    Ok(())
}
```

A value that is too large for a field loses its upper bits. `gain.max()` is the largest that fits.

`Reg::modify` and `Field::write` are not atomic: if two threads change one register this way, one change
can be lost. Do not use them on registers where writing back what was read has an effect, such as flags
that are cleared by writing 1.

## Use the register names of the handoff file

Some IP describe their registers in the handoff file. Look up the names once, and bind them to your
window:

```rust,no_run
use urynq::Overlay;

fn run(overlay: &Overlay) -> urynq::Result<()> {
    let dma = overlay.raw_ip("axi_dma_0")?;
    let regs = dma.mmio("S_AXI_LITE")?;
    let segment = dma.module().segment("S_AXI_LITE")?;

    let status = segment.register("MM2S_DMASR")?;
    let reg = status.bind(&regs)?;
    let idle = status.field("Idle")?.bind(&reg)?;
    println!("idle: {}", idle.read());
    Ok(())
}
```

[`Segment::register`](../api/urynq/hwh/struct.Segment.html#method.register) finds a register,
[`Register::bind`](../api/urynq/hwh/struct.Register.html#method.bind) makes a `Reg`, and
[`RegisterField::bind`](../api/urynq/hwh/struct.RegisterField.html#method.bind) makes a `Field`.
`segment.registers` lists what the IP describes.

## Map an address that is not in a design

```rust,no_run
use urynq::Mmio;

fn main() -> urynq::Result<()> {
    // SAFETY: a device is present and clocked at this range, and nothing else uses it.
    let window = unsafe { Mmio::map(0xA000_0000, 0x1000)? };
    Ok(())
}
```

This needs root. An access to an address that no device answers can hang the system.

## Speed and ordering

In a tight loop, use `Reg` and `Field` handles, not `Mmio::read` and `Mmio::write`. See
[Speed](../explanation/performance.md).

Accesses through this module happen once each, in program order. Nothing orders them against ordinary
memory such as a DMA buffer: use [`memory::barrier`](../api/urynq/memory/fn.barrier.html) if you drive
such hardware yourself. To wait until a write has reached the device, read the register back.
