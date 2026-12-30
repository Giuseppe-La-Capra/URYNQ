# urynq

A port of [PYNQ](https://github.com/Xilinx/PYNQ) 4.1.0 to Rust: load overlays into AMD/Xilinx adaptive SoCs at run time, and drive the IP in
them from compiled code. It is for programs where the time spent in Python between two hardware
operations matters: a register access is a single load or store.

```rust,no_run
use urynq::{dma::AxiDma, Memory, Overlay};

// SAFETY: design.hwh describes design.bit, and nothing else uses the programmable logic.
let overlay = unsafe { Overlay::load("design.bit")? };
let mut dma: AxiDma = overlay.ip("axi_dma_0")?;
let rx = dma.receive.as_mut().expect("the engine can receive");
let buffer = Memory::open()?.alloc::<i16>(4096)?;
let (buffer, bytes) = rx.start(buffer)?.wait()?;
# Ok::<(), urynq::Error>(())
```

The documentation is at <https://giuseppe-la-capra.github.io/URYNQ/>.

[MIGRATING.md](MIGRATING.md) puts PYNQ's API next to this one. `cargo doc --open` has the rest; the
documentation of the `overlay` module shows how to write a driver.

Nothing has been run on a board yet. Everything is tested against simulated registers and files, and
the handoff-file parser against PYNQ's own on real designs.

## Using it in a project

URYNQ is a library: a program for your system depends on it, as a Python script imports `pynq`. The
quickest start is the project template, which builds for the board with one command and deploys with one
script:

```bash
templates/new-project.sh my-system ../my-system
```

See [`templates/urynq-app/README.md`](../../templates/urynq-app/README.md). In an existing Rust project,
add the dependency to its `Cargo.toml`, and copy the template's `.cargo/config.toml` for the board
builds:

```toml
urynq = { git = "https://github.com/Giuseppe-La-Capra/URYNQ", branch = "master" }
```

## What is ported

| Area | State |
|---|---|
| Handoff files (`.hwh`): IP, addresses, registers, parameters, connections, clocks | done |
| Registers and memories (MMIO) | done, not yet run on a board |
| Drivers for any IP, with or without an address | done |
| Buffers, through the `zocl` kernel driver (XRT is not needed) | done, not yet run on a board |
| AXI DMA: simple mode, scatter-gather and cyclic mode, waiting by polling or interrupt | done, not yet run on a board |
| AXI GPIO, AXI IIC, AXI4-Stream switch drivers | done, not yet run on a board |
| LEDs, switches, buttons, RGB LEDs, WiFi | done, not yet run on a board |
| Audio drivers (ADAU1761 codec and PDM), 100G CMAC, AXI Debug Bridge with XVC server | done, not yet run on a board |
| Loading overlays: bitstream, PL clocks, port widths, shutdown managers, device tree | done, not yet run on a board |
| RF clocks (`xrfclk`) | done, not yet run on a board |
| RF data converters (`xrfdc`): AMD's C driver, as in PYNQ, with the `rfdc` feature (needs clang) | done, not yet run on a board |
| PS GPIO through sysfs | done, not yet run on a board |
| Power monitoring (PMBus) | done, not yet run on a board |
| Interrupts: UIO and AXI interrupt controllers, as PYNQ, blocking instead of asyncio | done, not yet run on a board |
| MicroBlaze subsystems: loading programs, reset, interrupts, streams (not compiling C, or RPC) | done, not yet run on a board |
| Pmod and Grove peripheral drivers (`pynq.lib.pmod`) | done, not yet run on a board |
| Video: VDMA, DVI/HDMI in and out with their clock chips, color conversion, pixel packing, gamma, demosaic, DRM display for DisplayPort, MIPI CSI-2 camera (OV5640) with the video processing subsystem as color converter, and the Xilinx HDMI 2.0 subsystem of Zynq UltraScale+ (AMD's C drivers, as in PYNQ, with the `hdmi` feature) | done, not yet run on a board |
| Partial reconfiguration (`Overlay::pr_download`) | done, not yet run on a board |

## Differences from PYNQ

These were asked for:

- Every IP in the block design can have a driver, also those without an AXI interface, such as stream
  FIFOs. `Overlay::find` creates a driver for each IP of a type.
- A driver gets a separate `Mmio` for each memory-mapped interface of its IP: `ip.mmio("s_axi")`.
- Buffers are uncached only, so there is no flushing or invalidating.

These come from Rust or from running without Python:

- Loading or attaching an overlay is `unsafe`: the compiler cannot check that the handoff file matches
  the bitstream, and the wrong registers can hang the system or overwrite memory.
- An IP can have one driver at a time, and a DMA transfer owns its buffer until it is finished.
  Errors are returned, not printed.
- asyncio waits (interrupts, `wait_async`, GPIO and MicroBlaze waits) are blocking calls; interrupts
  also have `wait_timeout`.
- Buffers come from the `zocl` kernel driver directly, so XRT is not needed and binaries are static.
- PYNQ properties become methods: `x()` and `set_x(value)`, as in the RF data converter driver.
- Versions are kept in full. A driver for `2.0` also covers `2.0.0`.
- `Overlay::pr_download` returns a new overlay that knows the new region, instead of changing the old
  one. Both share which IP are in use.
- The shutdown managers of the last loaded design are recorded in `/run/urynq-loaded` instead of
  PYNQ's global state file.
- `rfclk` reads the TICS register files from a folder you give, as there is no Python package folder.
- The WiFi helper runs `wpa_passphrase`, `ip` and `ifup` with arguments instead of shell commands.
- In the Pmod drivers, a few decoding mistakes of PYNQ are fixed instead of copied: negative TC1
  temperatures, TMP2 and IMU floats, and the TH02 log ring buffer.

The module documentation lists the smaller differences of each driver.

## Not ported

- XRT devices: Alveo and other PCIe cards, xclbin loading and kernels, and PYNQ's remote devices.
- Versal: only Zynq-7000 and Zynq UltraScale+ (including RFSoC) are supported.
- Jupyter parts: the MicroBlaze C compiler magic, MicroBlaze RPC stubs, widgets and notebooks.

## Building for a board

```bash
rustup target add aarch64-unknown-linux-musl
cargo build --release --target aarch64-unknown-linux-musl
```

This gives static binaries for Zynq UltraScale+ and RFSoC, and needs no cross compiler. For Zynq-7000,
use the target `armv7-unknown-linux-musleabihf` the same way.

The RF data converter driver is the `rfdc` feature. It builds AMD's C driver, as PYNQ does, which
needs clang (set `URYNQ_CLANG` to use another than `clang`):

```bash
cargo build --release --target aarch64-unknown-linux-musl --features rfdc
```

The Xilinx HDMI 2.0 subsystem is the `hdmi` feature, which builds AMD's C drivers and needs clang in the
same way. As PYNQ's library, it is made for one hardware configuration, that of the ZCU104 base overlay.

## Tests

`cargo test` runs everything against simulated registers and files. It also compares the parser with
PYNQ's on `tests/data`: `resizer.hwh` comes from
[PYNQ-Metadata](https://github.com/Xilinx/PYNQ-Metadata), and `wiring.hwh` was written to cover
interrupt wiring. To compare your own designs, run `tests/pynq_reference.py` on them (it needs
`pynqmetadata`) and set `URYNQ_TEST_DESIGNS` to their directory.

## Licences

BSD 3-Clause, as PYNQ, from which URYNQ is ported and whose copyright notices it keeps: see
[`LICENSE`](LICENSE). `rfdc/src` and `hdmi/src` are AMD's drivers under the MIT licence, and
`tests/data/resizer.hwh` is from PYNQ-Metadata under BSD 3-Clause; their licences are next to them.
