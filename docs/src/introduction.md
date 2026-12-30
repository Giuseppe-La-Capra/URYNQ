<img class="logo logo-light" src="images/logo.svg" alt="URYNQ">
<img class="logo logo-dark" src="images/logo-dark.svg" alt="URYNQ">

# Introduction

URYNQ is a port of [PYNQ](https://github.com/Xilinx/PYNQ) to Rust. Like PYNQ, it loads designs into the
programmable logic of AMD/Xilinx adaptive SoCs while the system runs, and drives the IP in them through
drivers. Unlike PYNQ, a program that uses it is compiled. A register access is a single load or store
instead of a trip through Python, and the program is one static file that runs on the board without
Python or libraries.

It ports PYNQ 4.1.0 to Zynq-7000, Zynq UltraScale+ and RFSoC boards: loading overlays and parts of them,
registers, DMA, interrupts, GPIO, clocks, the RF data converters, and the drivers of `pynq.lib`, from
AXI GPIO to video and MicroBlaze subsystems. [What is ported](reference/status.md) has the full list.

> **Not yet run on a board.** Everything is tested against simulated registers and files, and the
> handoff-file parser against PYNQ's own. Reports from boards are welcome.

## How this documentation is organised

It follows the [Diátaxis](https://diataxis.fr/) framework, by what you need at the moment:

- **[Tutorials](tutorials/first-program.md)** teach by doing. Start here if URYNQ is new to you: the
  first one takes you from an empty computer to a program running against a design.
- **[How-to guides](how-to/install.md)** are steps for a task you already have, such as moving data
  with DMA or waiting for an interrupt.
- **[Reference](reference/api.md)** is for looking things up: the [API documentation](reference/api.md),
  [PYNQ's API next to URYNQ's](reference/pynq-to-urynq.md), features, board requirements and errors.
- **[Explanation](explanation/architecture.md)** is the background: how URYNQ is built, why some calls
  are `unsafe`, how memory works and where the speed comes from.

## Coming from PYNQ

The ideas are the same: an `Overlay`, the IP in it, and drivers bound to IP by their type. The main
differences are that a program is compiled for the board instead of run there, that each IP has one
driver at a time, and that waits block instead of using asyncio.
[PYNQ to URYNQ](reference/pynq-to-urynq.md) shows each part of PYNQ's API next to URYNQ's, and
[Differences from PYNQ](reference/differences.md) lists every difference.

## Licence

URYNQ is under the BSD 3-Clause licence, as PYNQ is, and keeps PYNQ's copyright notices. See
[Licence](license.md).
