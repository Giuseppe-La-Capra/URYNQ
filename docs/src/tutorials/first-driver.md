# Your first driver

In this lesson you write a driver for an IP of your own, test it without hardware, and use it from a
program. It is the counterpart of a PYNQ `DefaultIP` subclass with `bindto`.

The IP in this lesson is a PWM generator that you could have made. Its type is
`example.org:user:pwm:1.0`, and it has an AXI4-Lite interface named `s_axi` with three registers:

| Offset | Register | Meaning |
|---|---|---|
| `0x00` | control | bit 0 turns the output on |
| `0x04` | period | length of one period, in clock cycles |
| `0x08` | duty | time the output is high, in clock cycles |

Do [Your first program](first-program.md) first.

## 1. Make a project

In the clone of URYNQ:

```bash
templates/new-project.sh pwm-demo ../pwm-demo
cd ../pwm-demo
```

The template has a driver in `src/my_ip.rs`. Rename it, because you replace its contents:

```bash
mv src/my_ip.rs src/pwm.rs
```

## 2. Describe the design

Without a Vivado project, you write a small handoff file by hand. Save this as `pwm.hwh`, next to
`Cargo.toml`. It has a processor and one PWM generator, `pwm_0`, at address `0xA0000000`:

```xml
<?xml version="1.0"?>
<EDKSYSTEM>
  <SYSTEMINFO NAME="test" DEVICE="xczu49dr"/>
  <MODULES>
    <MODULE FULLNAME="/ps" INSTANCE="ps" MODTYPE="zynq_ultra_ps_e" VLNV="xilinx.com:ip:zynq_ultra_ps_e:3.5">
      <MEMORYMAP>
        <MEMRANGE INSTANCE="pwm_0" MEMTYPE="REGISTER" BASEVALUE="0xA0000000" HIGHVALUE="0xA0000FFF"
                  MASTERBUSINTERFACE="M_AXI_HPM0_FPD" SLAVEBUSINTERFACE="s_axi"/>
      </MEMORYMAP>
    </MODULE>
    <MODULE FULLNAME="/pwm_0" INSTANCE="pwm_0" VLNV="example.org:user:pwm:1.0"/>
  </MODULES>
</EDKSYSTEM>
```

## 3. Write the driver

Replace the contents of `src/pwm.rs` with:

```rust
//! A driver for a PWM generator.

use urynq::{Driver, Field, Ip, Mmio, Reg, Result};

/// Offsets of the registers in the `s_axi` interface.
const CONTROL: usize = 0x00;
const PERIOD: usize = 0x04;
const DUTY: usize = 0x08;

pub struct Pwm {
    /// Bit 0 of the control register.
    enable: Field,
    period: Reg,
    duty: Reg,
    /// Keeps the window mapped.
    _registers: Mmio,
    /// Keeps the IP in use while the driver exists.
    _ip: Ip,
}

impl Driver for Pwm {
    const BINDS: &'static [&'static str] = &["example.org:user:pwm:1.0"];

    fn new(ip: Ip) -> Result<Self> {
        let registers = ip.mmio("s_axi")?;
        Ok(Self {
            enable: registers.reg(CONTROL)?.field(0, 1)?,
            period: registers.reg(PERIOD)?,
            duty: registers.reg(DUTY)?,
            _registers: registers,
            _ip: ip,
        })
    }
}

impl Pwm {
    /// Sets the period and the time the output is high, in clock cycles, and starts the output.
    pub fn start(&mut self, period: u32, high: u32) {
        self.period.write(period);
        self.duty.write(high.min(period));
        self.enable.write(1);
    }

    /// The part of each period that the output is high, from 0.0 to 1.0.
    pub fn ratio(&self) -> f64 {
        match self.period.read() {
            0 => 0.0,
            period => f64::from(self.duty.read()) / f64::from(period),
        }
    }
}
```

`BINDS` names the types of IP the driver is for. `new` looks up the registers once. The methods then
use them directly.

## 4. Use the driver

Replace the contents of `src/main.rs` with:

```rust
//! Starts every PWM generator in a design.
//!
//! On the board:   pwm-demo design.bit
//! On a computer:  pwm-demo --simulate design.hwh

mod pwm;

use std::process::ExitCode;

use urynq::{Design, Overlay};

use crate::pwm::Pwm;

fn main() -> ExitCode {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let overlay = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        // SAFETY: the .hwh next to the bitstream describes it, and nothing else uses the programmable
        // logic while this program runs.
        ["--simulate", hwh, ..] => Design::from_file(hwh).map(Overlay::simulated),
        [bit, ..] => unsafe { Overlay::load(bit) },
        _ => {
            eprintln!("usage: pwm-demo DESIGN.bit | pwm-demo --simulate DESIGN.hwh");
            return ExitCode::FAILURE;
        }
    };
    match overlay.and_then(|overlay| run(&overlay)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(overlay: &Overlay) -> urynq::Result<()> {
    // A driver for each PWM generator in the design.
    for (path, mut pwm) in overlay.find::<Pwm>()? {
        pwm.start(1000, 250);
        println!("{path}: high {:.0}% of the time", pwm.ratio() * 100.0);
    }
    Ok(())
}
```

`find` creates a driver for every IP in the design that `Pwm` is for.

Run the program on your handoff file:

```bash
cargo run -- --simulate pwm.hwh
```

After the build messages, it prints:

```text
pwm_0: high 25% of the time
```

## 5. Test the driver

Add this to the end of `src/pwm.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use urynq::{Design, Overlay};

    const DESIGN: &str = include_str!("../pwm.hwh");

    #[test]
    fn starts() {
        let overlay = Overlay::simulated(DESIGN.parse::<Design>().unwrap());
        let mut pwm: Pwm = overlay.ip("pwm_0").unwrap();

        pwm.start(1000, 250);
        assert_eq!(pwm.enable.read(), 1);
        assert_eq!(pwm.ratio(), 0.25);

        // The time high never exceeds the period.
        pwm.start(1000, 5000);
        assert_eq!(pwm.ratio(), 1.0);
    }
}
```

Run it:

```bash
cargo test
```

It ends like this:

```text
running 1 test
test pwm::tests::starts ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

`Overlay::simulated` uses ordinary memory for the registers: they start at zero and keep what you
write. The test checks what the driver writes, not what your IP does with it.

## 6. Run it on a board

With a real design that has this IP, export its `.hwh` from Vivado, put it next to the `.bit`, and run:

```bash
./deploy.sh xilinx@BOARD path/to/design.bit
```

Change `BINDS`, the interface name and the offsets to match your IP. URYNQ has not been run on a board
yet.

## Next

- [Write drivers](../how-to/write-drivers.md): matching rules, hierarchies and IP without registers.
- [Read and write registers](../how-to/registers.md): use the register names from the handoff file.
- [`Driver`](../api/urynq/overlay/trait.Driver.html) in the API documentation.
