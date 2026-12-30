# Transfer data with DMA

Move data between memory and an AXI4-Stream with the AXI DMA engine (`axi_dma` 7.1), using
[`AxiDma`](../api/urynq/dma/struct.AxiDma.html). This has not been run on a board yet.

You need a loaded design (see [Load an overlay](load-overlays.md)), the `zocl` kernel module, which
PYNQ images load, and usually root.

## Get the channels

```rust,ignore
use urynq::{dma::AxiDma, Memory};

let mut dma: AxiDma = overlay.ip("axi_dma_0")?;
let tx = dma.send.as_mut().expect("the engine has no send channel");
let rx = dma.receive.as_mut().expect("the engine has no receive channel");
```

`send` copies from memory to a stream, and `receive` from a stream to memory. A channel is `None` if the
engine was built without it. Creating the driver resets the engine, which ends any transfer in progress.

## Allocate buffers

```rust,ignore
let memory = Memory::open()?;
let mut out = memory.alloc::<i16>(4096)?;
let input = memory.alloc::<i16>(4096)?;

for (i, sample) in out.iter_mut().enumerate() {
    *sample = i as i16;
}
```

A [`Buffer`](../api/urynq/memory/struct.Buffer.html) is physically contiguous, starts zeroed and is used
as a slice. The elements are numbers, or arrays of numbers such as `[i16; 2]`. Buffers are uncached, so
there is nothing to flush or invalidate; see [Memory and buffers](../explanation/memory.md).

## Send and receive

Start the receiving side first, so that it is ready when data arrives.

```rust,ignore
let receiving = rx.start(input)?;
let sending = tx.start(out)?;

let (out, _) = sending.wait()?;
let (input, bytes) = receiving.wait()?;
let samples = &input[..bytes / 2]; // bytes, not elements
```

[`start`](../api/urynq/dma/struct.Channel.html#method.start) takes the buffer, and
[`wait`](../api/urynq/dma/struct.Transfer.html#method.wait) gives it back with the number of bytes
transferred. A receive ends early if the stream ends first.

To transfer part of a buffer, give a range of elements:

```rust,ignore
let transfer = rx.start_range(input, 0..1024)?;
```

A channel has one transfer at a time. The borrow checker enforces this.

## Wait without reading the status register

`wait` keeps a CPU core busy and reacts as fast as possible. If the interrupt of the channel
(`mm2s_introut` or `s2mm_introut`) is connected, you can sleep on it instead:

```rust,ignore
let (input, bytes) = rx.start(input)?.wait_interrupt()?;
```

[`wait_interrupt`](../api/urynq/dma/struct.Transfer.html#method.wait_interrupt) fails if the interrupt
is not connected. It has no time limit. The driver enables only the completion interrupt, so a transfer
that ends in an error may not wake it.

A transfer that you finish with `wait` leaves the channel's completion flag set. A later
`wait_interrupt` on the same channel then returns the right result, but polls instead of sleeping. Use
one way of waiting on each channel.

## Set a time limit

`wait` blocks forever if the stream never ends. Poll with
[`is_done`](../api/urynq/dma/struct.Transfer.html#method.is_done) if that can happen:

```rust,ignore
use std::time::{Duration, Instant};

let transfer = rx.start(input)?;
let deadline = Instant::now() + Duration::from_millis(100);
while !transfer.is_done() {
    if Instant::now() > deadline {
        return Ok(()); // dropping `transfer` ends it
    }
    std::hint::spin_loop();
}
let (input, bytes) = transfer.wait()?;
```

## Know what happens on drop and on error

A [`Transfer`](../api/urynq/dma/struct.Transfer.html) owns its buffer until it finishes.

- Dropping it stops the channel and frees the buffer. You do not get the buffer back.
- If the channel is stuck, for example because the stream stalled, dropping it resets the engine. That
  also ends a transfer on the other channel.
- If even the reset fails, the memory is never freed, because the engine might still write to it.
- If `start` fails, the buffer is freed.
- If `wait` fails, the engine is reset if it reported an error, and the buffer is freed.

Errors are [`Error::Dma`](../api/urynq/enum.Error.html) with the path of the engine and the reason.
`start` refuses:

- an empty range, or more than
  [`max_len`](../api/urynq/dma/struct.Channel.html#method.max_len) bytes on an engine without
  scatter-gather;
- an address that is not a multiple of the data width, on an engine without the data realignment engine;
- a buffer at an address the engine cannot reach.

A range outside the buffer gives `Error::OutOfBounds`. An internal error while receiving often means
that the stream sent more than the transfer was asked for.

## Use scatter-gather

You do nothing different. The driver reads from the design whether the engine has scatter-gather. If it
does, it splits each transfer into blocks and allocates the descriptors for you, so a transfer can be
longer than `max_len`. Micro mode together with scatter-gather is not supported.

## Send a buffer over and over

Cyclic mode needs the send channel of a scatter-gather engine.

```rust,ignore
let waveform = memory.alloc::<i16>(4096)?;
let cyclic = tx.start_cyclic(waveform)?;
// The engine repeats the buffer until you stop it.
let waveform = cyclic.stop()?;
```

[`stop`](../api/urynq/dma/struct.Cyclic.html#method.stop) resets the engine and returns the buffer.
Dropping the [`Cyclic`](../api/urynq/dma/struct.Cyclic.html) also stops it. The reset affects both
channels.

## Without hardware

[`Memory::simulated`](../api/urynq/memory/struct.Memory.html#method.simulated) gives ordinary memory with
made-up physical addresses. In a simulated overlay nothing answers the engine's reset, so creating
`AxiDma` fails; your test has to play the part of the engine. See
[Test without hardware](test-without-hardware.md).
