# Memory and buffers

IP that reads or writes memory itself, such as a DMA engine, is given a physical address. It knows nothing
about the virtual memory of a process. It needs a buffer that is contiguous in physical memory, that stays
where it is, and whose address the program can learn.

## The zocl driver, without XRT

Linux sets memory aside for this, and on PYNQ images the `zocl` kernel driver hands it out. PYNQ reaches
`zocl` through the XRT library. URYNQ sends the same kind of requests to the driver itself: it opens the
render device that says it is `zocl`, creates a buffer object, asks for its physical address and maps it
into the process. This is all in `src/memory.rs`, a small part of the kernel interface that has not changed
across the XRT versions from 2022.1 to 2025.2.

The buffer is requested from no particular memory bank, so it comes from the contiguous memory of Linux,
whatever banks the loaded design declares. Sizes are rounded up to two pages, partly because some driver
versions would otherwise take small buffers from memory above 4 GB, which many IP cannot reach.

## Static binaries

Leaving out XRT has a practical effect. The program needs no C++ library on the board, so it can be one
static binary that runs on any board image with a suitable kernel, and it can be built on a computer that
has no board software installed. The price is that URYNQ only covers what `zocl` offers on Zynq-7000 and
Zynq UltraScale+: no XRT memory banks and no PCIe cards.

## Uncached only

Processor caches and a DMA engine do not see each other. With a cached buffer, software has to flush what
it wrote before the hardware reads, and invalidate before it reads what the hardware wrote. Forgetting one
of these gives data that is wrong only sometimes.

URYNQ allocates only uncached buffers, as PYNQ's `allocate` does by default, so there is nothing to flush.
The cost is that the processor's own reads and writes of a buffer are slower than in ordinary memory. A
program that processes a large buffer at length may do better to copy it into an ordinary `Vec` first.

Uncached does not mean ordered. The processor may still make a write to a buffer visible after a later
register write that starts the hardware. A barrier between them prevents that. The DMA drivers do this;
code that drives hardware itself calls `urynq::memory::barrier`.

## A buffer as a value

A `Buffer<T>` owns its memory like a `Vec` and can be used as a slice. The element type must be one where
every pattern of bits is a valid value, such as the number types and arrays of them, because hardware can
write anything.

Ownership is what lets the drivers protect the data: a transfer takes the buffer and returns it, so the
program cannot touch it at the wrong moment. See [Safety](safety.md). Dropping a buffer unmaps it and
releases it in the kernel.

## Simulated memory

`Memory::simulated` allocates ordinary memory and makes up physical addresses. It exists so that code that
allocates and passes addresses can be tested on any computer.
