# Test without hardware

Driver code runs on any computer against ordinary memory. A test of this kind checks what your code
reads and writes. It does not check what the IP does.

## Simulate a design

[`Overlay::simulated`](../api/urynq/overlay/struct.Overlay.html#method.simulated) takes a `Design` and
loads nothing. Registers start at zero and keep what is written. The same address range is the same
memory each time you map it.

```rust,no_run
use urynq::{Design, Overlay};

fn main() -> urynq::Result<()> {
    let overlay = Overlay::simulated(Design::from_file("design.hwh")?);
    let regs = overlay.raw_ip("axi_dma_0")?.mmio("S_AXI_LITE")?;
    regs.write(0x00, 1)?;
    assert_eq!(regs.read(0x00)?, 1);
    Ok(())
}
```

Because nothing answers, a register that hardware would set stays as you left it. Write it yourself in
the test, to play the part of the hardware.

## Write a handoff file by hand

A test needs only the part of a design that the driver uses. A module has a path (`FULLNAME`), a unique
`INSTANCE` and a `VLNV`. Address ranges are `MEMRANGE` entries in the `MEMORYMAP` of the processor.

```rust
use urynq::{Design, Driver, Ip, Overlay, Reg, Result};

const DESIGN: &str = r#"<?xml version="1.0"?>
<EDKSYSTEM>
  <SYSTEMINFO NAME="test" DEVICE="xczu49dr"/>
  <MODULES>
    <MODULE FULLNAME="/ps" INSTANCE="ps" MODTYPE="zynq_ultra_ps_e" VLNV="xilinx.com:ip:zynq_ultra_ps_e:3.5">
      <MEMORYMAP>
        <MEMRANGE INSTANCE="my_ip_0" MEMTYPE="REGISTER" BASEVALUE="0xA0000000" HIGHVALUE="0xA0000FFF"
                  MASTERBUSINTERFACE="M_AXI_HPM0_FPD" SLAVEBUSINTERFACE="s_axi"/>
      </MEMORYMAP>
    </MODULE>
    <MODULE FULLNAME="/my_ip_0" INSTANCE="my_ip_0" VLNV="example.org:user:my_ip:1.0"/>
  </MODULES>
</EDKSYSTEM>"#;

struct MyIp {
    control: Reg,
    _ip: Ip,
}

impl Driver for MyIp {
    const BINDS: &'static [&'static str] = &["example.org:user:my_ip:1.0"];

    fn new(ip: Ip) -> Result<Self> {
        Ok(Self { control: ip.mmio("s_axi")?.reg(0)?, _ip: ip })
    }
}

fn main() -> Result<()> {
    let overlay = Overlay::simulated(DESIGN.parse::<Design>()?);
    let ip: MyIp = overlay.ip("my_ip_0")?;
    ip.control.write(1);
    assert_eq!(ip.control.read(), 1);
    Ok(())
}
```

In a project, put the body of `main` in a `#[test]` function. A handoff file exported by Vivado works
too: read it with `Design::from_file`, or include it with `include_str!` and `parse`.

## Simulate registers or buffers alone

For code that takes a window or a buffer and needs no design:

```rust
use urynq::{Memory, Mmio};

fn main() -> urynq::Result<()> {
    let regs = Mmio::anonymous(4096)?; // zeroed; its address is 0
    regs.write(0, 7)?;

    let mut buffer = Memory::simulated().alloc::<i16>(1024)?; // zeroed
    buffer[0] = -1;
    println!("{:#x}", buffer.phys_addr()); // a made-up address
    Ok(())
}
```

## What a simulation cannot do

- The clock methods of an overlay fail.
- No hardware raises an interrupt: `wait` on a simulated overlay does not return. Use `wait_timeout`.
- `Overlay::load` needs a board. So does code that uses Linux devices, such as PS GPIO.

## Run a whole program without a board

The project template takes a handoff file with `--simulate`:

```bash
cargo run -- --simulate design.hwh
```

## Compare the parser with PYNQ

URYNQ's tests compare what it reads from handoff files with what PYNQ reads. To check your own designs,
use a clone of URYNQ.

1. Copy your `.hwh` files to a folder, for example `designs`.
2. Install what the script needs:

   ```bash
   pip install pynqmetadata 'pycparser<3'
   ```

3. Write the reference of each design. This creates a `.json` file next to each `.hwh`:

   ```bash
   python3 crates/urynq/tests/pynq_reference.py designs/*.hwh
   ```

4. Run the comparison, with the absolute path of the folder:

   ```bash
   URYNQ_TEST_DESIGNS="$PWD/designs" cargo test -p urynq --test pynq
   ```

The test `extra_designs` compares every `.hwh` in the folder.
