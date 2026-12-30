# Safety

Rust promises that safe code cannot corrupt memory. A library that drives programmable logic cannot make
that promise by itself, because the hardware it talks to is outside what the compiler sees. URYNQ puts
the line at the point where the program says which hardware exists.

## Why loading is unsafe

`Overlay::load`, `Overlay::attach` and `Overlay::pr_download` are `unsafe` functions. Everything after
them trusts the handoff file: where each IP is, what its registers are and which type it is. If the file
does not describe the bitstream, a write meant for one register goes to something else. An access to an
address where nothing answers can hang the whole system. Some IP write to any memory address they are
given in a register, including memory that belongs to the kernel.

None of this can be checked by the program. So the caller promises it:

- the handoff file describes exactly the design that is in the programmable logic;
- for `attach`, that design is loaded and its clocks run;
- no other program uses the logic or loads another design, while the overlay or anything obtained from it
  exists;
- for `pr_download`, the partial bitstream is made for that region and nothing uses the IP in it
  meanwhile;
- what the program itself writes to the registers of IP that can write to memory is the caller's
  responsibility too.

`Mmio::map` is unsafe for the same reason, without a design: the caller says that a device is present and
clocked at that range, and that mapping it does not break anyone else's memory.

`Overlay::simulated` and `Mmio::anonymous` are safe, because they only use ordinary memory.

## What Rust guarantees after that

Once the promise is made, the rest of the interface is safe, and it uses the type system for the mistakes
that can be caught.

Each IP has one user at a time. Two drivers for one DMA engine, which would interfere, cannot exist in one
overlay: the second request is an error.

Accesses through `Mmio` are checked for bounds and alignment. A `Reg` or `Field` is checked when created
and keeps its mapping alive, so it cannot dangle.

A DMA transfer takes the buffer by value and gives it back when it is done. Until then the program has no
way to read or write it, or to free it while the engine writes into it. It also borrows the channel, so
a second transfer on the same channel does not compile.

## When the engine does not stop

Dropping a `Transfer` must make sure that the engine no longer touches the buffer before its memory is
released. It halts the channel, and if that does not work, resets the engine. If neither works, the buffer
is leaked: the memory is never given to anything else. Losing memory is the safe choice. The same holds
for cyclic transfers, and forgetting a `Transfer` with `std::mem::forget` also leaks its buffer rather
than freeing it.

## What it cannot guarantee

- That the hardware does what its documentation says. An engine that reports it has halted is believed.
- That registers are used correctly. Writing a value that means something harmful to an IP is safe Rust.
- That two threads do not lose updates. Single reads and writes are not torn, but `Reg::modify` and
  `Field::write` are a read and a write, and are not atomic.
- That the order of register accesses and buffer accesses is what you meant. The DMA drivers place the
  needed barriers; when you drive hardware yourself, use `urynq::memory::barrier`.
- That anything happens when the process is killed. Destructors do not run then, so nothing stops an engine
  that is writing to a buffer, while the kernel takes back what the process held.
- That other programs keep their hands off. The exclusivity of IP is within one overlay in one process.

So the `unsafe` block around `load` is not a formality. It is the one place to check when something in the
hardware goes wrong that the types cannot explain.
