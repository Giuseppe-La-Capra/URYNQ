# Write drivers

A driver is a type that implements [`Driver`](../api/urynq/overlay/trait.Driver.html). It takes the
place of a PYNQ `DefaultIP` subclass. For a first one, step by step, see
[Your first driver](../tutorials/first-driver.md).

## A driver

```rust
use urynq::{Driver, Ip, Reg, Result};

struct Fir {
    control: Reg,
    _ip: Ip,
}

impl Driver for Fir {
    const BINDS: &'static [&'static str] = &["example.org:hls:fir:1.0"];

    fn new(ip: Ip) -> Result<Self> {
        let control = ip.mmio("s_axi")?.reg(0x00)?;
        Ok(Self { control, _ip: ip })
    }
}

impl Fir {
    fn start(&self) {
        self.control.write(1);
    }
}
```

Keep the `Ip` in the driver. The IP counts as in use until it is dropped.

Nothing is registered. You ask for the driver type you want.

## Say which IP a driver is for

Each entry of `BINDS` is `vendor:library:name`, optionally with a version.

| Pattern | Matches versions |
|---|---|
| `example.org:hls:fir` | any |
| `example.org:hls:fir:2.0` | `2.0`, `2.0.0`, `2.0.1`, not `2.1` |

## Create drivers

```rust,ignore
let fir: Fir = overlay.ip("radio/fir_0")?;          // one IP, by path
let all: Vec<(String, Fir)> = overlay.find()?;      // every IP the driver is for
let ip = overlay.raw_ip("radio/fir_0")?;            // no driver, any type
```

[`Overlay::ip`](../api/urynq/overlay/struct.Overlay.html#method.ip) fails if there is no IP at the path,
if the driver is not for its type, or if the IP is in use.
[`Overlay::find`](../api/urynq/overlay/struct.Overlay.html#method.find) returns the IP of each match with
its path. It fails if one of them is in use.

## One driver for each IP

An IP has one user at a time. A second request fails with `Error::InUse`. Drop the first driver to make
the IP available again.

## Use several address windows

An IP with several memory-mapped interfaces has a window for each. Ask for them by interface name:

```rust
use urynq::{Driver, Ip, Mmio, Result};

struct Generator {
    registers: Mmio,
    samples: Mmio,
    _ip: Ip,
}

impl Driver for Generator {
    const BINDS: &'static [&'static str] = &["example.org:ip:generator:1.0"];

    fn new(ip: Ip) -> Result<Self> {
        Ok(Self { registers: ip.mmio("s_lite")?, samples: ip.mmio("s_full")?, _ip: ip })
    }
}
```

If one interface has several ranges, use `ip.mmio_at(index)`.

## Drive an IP without an AXI interface

Every IP in the block design can have a driver, also one that the processor cannot address. It reads the
parameters and connections of the IP:

```rust
use urynq::{Driver, Ip, Result};

struct Fifo {
    bytes: u64,
}

impl Driver for Fifo {
    const BINDS: &'static [&'static str] = &["xilinx.com:ip:axis_data_fifo"];

    fn new(ip: Ip) -> Result<Self> {
        let p = &ip.module().parameters;
        Ok(Self { bytes: p.int("C_AXIS_TDATA_WIDTH")? * p.int("C_FIFO_DEPTH")? / 8 })
    }
}
```

`parameters` has `get` (the text), `int`, `parse`, `contains` and `iter`. For what an IP is wired to, use
`ip.design()` and [`Design::peers`](../api/urynq/hwh/struct.Design.html#method.peers).

## Other things an IP gives you

- `ip.interrupt("ip2intc_irpt")`: an [interrupt](interrupts.md) of the IP.
- `ip.gpio("reset_in")`: the PS [GPIO pin](gpio.md) wired to a pin of the IP.

## Drive a hierarchy

A [`Hierarchy`](../api/urynq/overlay/trait.Hierarchy.html) driver controls a group of IP, as PYNQ's
`DefaultHierarchy`. `check` says whether a hierarchy is one for the driver, and `new` usually creates
drivers for the IP in it.

```rust,ignore
use urynq::{Design, Hierarchy, Overlay, Result};

struct Radio {
    fir: Fir,
}

impl Hierarchy for Radio {
    fn check(design: &Design, path: &str) -> bool {
        design.module(&format!("{path}/fir_0")).is_ok()
    }

    fn new(overlay: &Overlay, path: &str) -> Result<Self> {
        Ok(Self { fir: overlay.ip(&format!("{path}/fir_0"))? })
    }
}

let radio: Radio = overlay.hierarchy("radio")?;
let radios: Vec<(String, Radio)> = overlay.find_hierarchies()?;
```

`hierarchy` fails if there is no hierarchy at the path or if `check` returns false.
`overlay.hierarchies()` lists all paths: every path that some IP is inside of.

## Test the driver

See [Test without hardware](test-without-hardware.md).
