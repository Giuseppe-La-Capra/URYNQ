<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/src/images/logo-dark.svg">
    <img src="docs/src/images/logo.svg" alt="URYNQ" width="420">
  </picture>
</p>

# URYNQ

A port of [PYNQ](https://github.com/Xilinx/PYNQ) to Rust. Like PYNQ, it loads designs into the
programmable logic of AMD/Xilinx adaptive SoCs at run time, and drives the IP in them through
drivers. Unlike PYNQ, programs are compiled: a register access is a single load or store, and a program
is one static file that runs on the board without Python or libraries.

It covers PYNQ 4.1.0 (PYNQ commit
[`d2b03f2`](https://github.com/Xilinx/PYNQ/tree/d2b03f2f6e877a4eac80e84f094df9a73c537499)) on
Zynq-7000, Zynq UltraScale+ and RFSoC:

- **Core:** loading overlays, partial reconfiguration, registers, DMA buffers, interrupts, AXI DMA, PS
  GPIO, clocks, power sensors.
- **RFSoC:** the RF data converters and the clock chips.
- **Drivers from `pynq.lib`:** AXI GPIO, IIC, stream switches, board IO, audio, CMAC, the debug
  bridge, WiFi, video (VDMA, HDMI, DisplayPort, MIPI cameras), and MicroBlaze subsystems with the Pmod
  and Grove drivers.

Nothing has run on a board yet: everything is tested against simulated registers, and the handoff-file
parser against PYNQ's own.

## Start

A program for your system uses URYNQ as a library. The template makes a new one:

```bash
git clone https://github.com/Giuseppe-La-Capra/URYNQ
URYNQ/templates/new-project.sh my-system
cd my-system && cargo test
```

[`templates/urynq-app/README.md`](templates/urynq-app/README.md) explains building for the board
and deploying.

## Documentation

The documentation is at **<https://giuseppe-la-capra.github.io/URYNQ/>**: tutorials, how-to guides,
reference (including the API documentation) and explanation. Its source is the `docs` folder.

- [`crates/urynq/README.md`](crates/urynq/README.md): what is ported, how it differs from PYNQ, what
  is not ported, and building.
- [`crates/urynq/MIGRATING.md`](crates/urynq/MIGRATING.md): PYNQ's API next to URYNQ's, for every
  part of PYNQ.
- `cargo doc --open` in `crates/urynq`: the API documentation.

## Layout

| Path | What |
|---|---|
| `crates/urynq` | The library |
| `templates/urynq-app` | A project template for programs that use it |
| `templates/new-project.sh` | Makes a project from the template |

## Licence

BSD 3-Clause, as PYNQ, whose copyright notices it keeps: see [`LICENSE`](LICENSE). AMD's C drivers in
`crates/urynq/rfdc` and `crates/urynq/hdmi` are under the MIT licence.
