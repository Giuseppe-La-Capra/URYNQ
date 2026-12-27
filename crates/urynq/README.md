# urynq

Runtime overlays for AMD/Xilinx adaptive SoCs, in Rust. A counterpart to PYNQ for programs where the
time spent in Python between two hardware operations matters.

| Area | State |
|---|---|
| Handoff files (`.hwh`): IP, addresses, registers, parameters, connections, clocks | done |
| Registers and memories (MMIO) | done, not yet run on a board |
| Buffers (XRT) and DMA | planned |
| Loading overlays: bitstream, PL clocks, port widths, device tree | planned |
| RF data converters and RF clocks (`xrfdc`, `xrfclk`) | planned |
| Interrupts, GPIO, partial reconfiguration | planned |

Unlike PYNQ, an IP with several memory-mapped interfaces keeps all of them (`Module::segments`).

## On a board

Overlays cannot be loaded from Rust yet, so load the design with PYNQ first. Then build on any machine:

```bash
rustup target add aarch64-unknown-linux-musl
cargo build --release --example inspect --target aarch64-unknown-linux-musl
```

Copy `target/aarch64-unknown-linux-musl/release/examples/inspect` to the board and time a register:

```bash
sudo ./inspect DESIGN.hwh IP INTERFACE OFFSET
```

## Tests

`cargo test` compares the parser with PYNQ's on `tests/data/resizer.hwh`, which comes from
[PYNQ-Metadata](https://github.com/Xilinx/PYNQ-Metadata) under the license next to it. To compare your
own designs, run `tests/pynq_reference.py` on them and set `URYNQ_TEST_DESIGNS` to their directory.
