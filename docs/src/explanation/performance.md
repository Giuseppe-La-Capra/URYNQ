# Speed

URYNQ exists for programs where the time spent in software between two hardware operations matters: a
control loop that reads a status, decides and writes, or a system that must start the next transfer as
soon as one ends.

**No timings have been measured on a board yet.** What follows is how the code is built, not benchmark
results.

## Where the time goes in Python

In PYNQ, each register access is a Python method call. The interpreter looks up names, creates objects and
runs checks before the load or store happens, and again for the next access. The work around the access is
much larger than the access, and it varies from one time to the next.

## Checking once

Compiled code removes the interpreter. URYNQ also moves the remaining work out of the loop. Finding an IP,
an address range, a register or a field by name, and checking offsets and widths, happen once, when a
`Reg` or `Field` is created. Reading or writing the handle afterwards is a single volatile load or store
that cannot fail, and the compiler inlines it into the caller.

The accessors of `Mmio` that take an offset, such as `read` and `write`, check the offset on every call.
The check is small, but a `Reg` avoids it. `Field::write` is a read followed by a write, so it costs two
accesses to the device; `Field::insert` composes a whole word to write once.

The time of one access to a register is then set by the hardware: the bus between the processor and the
programmable logic and the clock of the IP. Software cannot make that shorter.

## Waiting

`Transfer::wait` polls the status register and keeps a processor core busy, to react as fast as possible.
`Transfer::wait_interrupt` and `Interrupt::wait` sleep in the kernel instead, which frees the core but adds
the time Linux needs to wake the thread. Which is better depends on how long the hardware takes and what
else the processor has to do.

## Costs that remain

- With scatter-gather, each transfer allocates a buffer for its descriptors, which takes calls into the
  kernel. A simple-mode engine does not.
- Buffers are uncached, so the processor's work on their contents is slower than in ordinary memory; see
  [Memory and buffers](memory.md).
- Calls into the RF data converter and HDMI drivers go through a lock, because the C drivers are not
  thread-safe.
- Linux is not a real-time system. Removing Python makes reaction times shorter, not bounded.

## Measuring

If timing matters to you, measure it on your board with your design, with a release build.
