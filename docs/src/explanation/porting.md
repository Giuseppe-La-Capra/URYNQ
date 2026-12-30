# How the port follows PYNQ

URYNQ is a port of PYNQ 4.1.0, commit
[`d2b03f2`](https://github.com/Xilinx/PYNQ/tree/d2b03f2f6e877a4eac80e84f094df9a73c537499). The aim is that
a design that works with PYNQ works the same way with URYNQ: the same steps on the hardware, the same files
beside the bitstream, the same names where they make sense. It is not a wrapper: no Python runs.

## What is kept

The division into parts follows PYNQ, so that someone who knows `pynq.lib.dma` finds `urynq::dma`. Loading
follows `Overlay.download`, with the same register addresses. Where PYNQ drives hardware from a C library,
for example for AXI IIC, the DVI frontends or the audio codec, the same register sequences are made from
Rust. Register names come from the handoff file, as in PYNQ. The board keeps using the kernel parts that
PYNQ uses: the FPGA manager, configfs, UIO and `zocl`. MicroBlaze programs are those PYNQ ships. The RF
data converters and HDMI 2.0 use AMD's C drivers, [as PYNQ does](c-drivers.md).

## How it was checked

No board has run URYNQ yet, so the checks are against PYNQ and its data.

The handoff file parser is compared with PYNQ's own. The script `tests/pynq_reference.py` writes what
`pynqmetadata` reads from a design, and `tests/pynq.rs` compares that with what URYNQ reads: the IP and
their address ranges, parameters and registers, memories, interrupt wiring, PS GPIO lines and PL clocks.
The designs are `resizer.hwh`, from PYNQ-Metadata, and `wiring.hwh`, written to cover interrupt wiring.
Other designs can be checked by setting `URYNQ_TEST_DESIGNS`.

Drivers are tested on simulated registers, which checks what they write and how they read, against what
PYNQ's code does. In some places the expected values were produced by PYNQ itself, such as the settings of
the Si5324 clock chip.

A simulation cannot show that the sequences are right for the hardware, or that the timing is. That needs a
board.

## Where it differs on purpose

The full list is in [Differences from PYNQ](../reference/differences.md). The reasons fall into a few
groups.

**The driver model.** Every IP can have a driver, also one that the processor cannot address, because a
program may need the parameters of IP such as stream FIFOs. Each memory-mapped interface has its own
window, because IP often keep registers and memory behind separate interfaces. Buffers are uncached only:
one kind of buffer, with no cache maintenance to forget.

**Rust.** Things that PYNQ does when the program runs, such as making attributes and picking driver classes,
become explicit requests that the compiler can check. Rules that PYNQ leaves to the user, such as one user
of an IP or not touching a buffer during a transfer, are enforced. What cannot be enforced is marked
`unsafe`. Errors are values.

**No Python and no XRT.** asyncio becomes blocking calls, which fit threads. Buffers come from `zocl`
directly. There is no package folder for data files, so the program gives paths. Jupyter parts, such as
compiling MicroBlaze C code in a notebook, have no place.

**Robustness.** In several places where PYNQ would wait forever, URYNQ gives up with an error. A few
decoding mistakes in the Pmod and Grove drivers are fixed instead of copied.

A change to URYNQ should keep it doing what PYNQ does, unless the difference is intended and written down;
see [Contributing](../contributing.md).
