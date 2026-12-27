# urynq

Runtime overlays for AMD/Xilinx adaptive SoCs, in Rust. A counterpart to PYNQ for programs where the
time spent in Python between two hardware operations matters.

| Area | State |
|---|---|
| Handoff files (`.hwh`): IP, addresses, registers, parameters, connections, clocks | done |
| Registers and memories (MMIO) | done, not yet run on a board |
| Drivers for any IP, with or without an address | done |
| Buffers, through the `zocl` kernel driver (XRT is not needed) | done, not yet run on a board |
| AXI DMA in simple mode | done, not yet run on a board |
| AXI DMA with scatter-gather | planned |
| Loading overlays: bitstream, PL clocks, port widths, device tree | planned |
| RF data converters and RF clocks (`xrfdc`, `xrfclk`) | planned |
| Interrupts, GPIO, partial reconfiguration | planned |

## Differences from PYNQ

- Every IP in the block design can have a driver, also those without an AXI interface, such as stream
  FIFOs. `Overlay::find` creates a driver for each IP of a type.
- A driver gets a separate `Mmio` for each memory-mapped interface of its IP: `ip.mmio("s_axi")`.
- Versions are kept in full. A driver for `2.0` also covers `2.0.0`, so there is no need to list both.
- An IP can have one driver at a time.
- A DMA transfer owns its buffer until it is finished, and reports errors instead of hanging.

The documentation of the `overlay` module shows how to write a driver: `cargo doc --open`.

## On a board

Overlays cannot be loaded from Rust yet, so load the design with PYNQ first. Then build on any machine:

```bash
rustup target add aarch64-unknown-linux-musl
cargo build --release --examples --target aarch64-unknown-linux-musl
```

Copy `inspect` and `buffers` from `target/aarch64-unknown-linux-musl/release/examples` to the board. Check
that buffers work, which does not need a design:

```bash
sudo ./buffers
```

Time reads of a register. Choose one that has no side effects when read:

```bash
sudo ./inspect DESIGN.hwh IP INTERFACE OFFSET
```

## Tests

`cargo test` compares the parser with PYNQ's on `tests/data/resizer.hwh`, which comes from
[PYNQ-Metadata](https://github.com/Xilinx/PYNQ-Metadata) under the license next to it. To compare your
own designs, run `tests/pynq_reference.py` on them and set `URYNQ_TEST_DESIGNS` to their directory.
