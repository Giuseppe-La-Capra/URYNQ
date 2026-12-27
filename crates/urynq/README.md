# urynq

Runtime overlays for AMD/Xilinx adaptive SoCs, in Rust. A counterpart to PYNQ for programs where the
time spent in Python between two hardware operations matters.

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
| Partial reconfiguration (`Overlay::pr_download`) | done, not yet run on a board |

## Differences from PYNQ

- Every IP in the block design can have a driver, also those without an AXI interface, such as stream
  FIFOs. `Overlay::find` creates a driver for each IP of a type.
- A driver gets a separate `Mmio` for each memory-mapped interface of its IP: `ip.mmio("s_axi")`.
- Versions are kept in full. A driver for `2.0` also covers `2.0.0`, so there is no need to list both.
- An IP can have one driver at a time.
- A DMA transfer owns its buffer until it is finished, and reports errors instead of hanging.

The documentation of the `overlay` module shows how to write a driver: `cargo doc --open`.

## Building for a board

```bash
rustup target add aarch64-unknown-linux-musl
cargo build --release --target aarch64-unknown-linux-musl
```

This gives static binaries and needs no cross compiler.

## Tests

`cargo test` compares the parser with PYNQ's on `tests/data/resizer.hwh`, which comes from
[PYNQ-Metadata](https://github.com/Xilinx/PYNQ-Metadata) under the license next to it. To compare your
own designs, run `tests/pynq_reference.py` on them and set `URYNQ_TEST_DESIGNS` to their directory.
