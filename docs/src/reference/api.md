# API documentation

The API documentation is generated from the doc comments of the crate by rustdoc. It covers every
public module, type, trait and function, what each does, when it fails and, for unsafe functions, what
the caller must ensure.

[Open the API documentation](../api/urynq/index.html)

## Modules

| Module | Contents | Main items |
|---|---|---|
| [`overlay`](../api/urynq/overlay/index.html) | Loading designs, partial reconfiguration, drivers | [`Overlay`](../api/urynq/overlay/struct.Overlay.html), [`Ip`](../api/urynq/overlay/struct.Ip.html), [`Driver`](../api/urynq/overlay/trait.Driver.html), [`Hierarchy`](../api/urynq/overlay/trait.Hierarchy.html) |
| [`hwh`](../api/urynq/hwh/index.html) | The handoff file | [`Design`](../api/urynq/hwh/struct.Design.html), [`Module`](../api/urynq/hwh/struct.Module.html), [`Segment`](../api/urynq/hwh/struct.Segment.html) |
| [`bitstream`](../api/urynq/bitstream/index.html) | Bitstream files (`.bit`) | [`Bitstream`](../api/urynq/bitstream/struct.Bitstream.html) |
| [`mmio`](../api/urynq/mmio/index.html) | Registers and memories | [`Mmio`](../api/urynq/mmio/struct.Mmio.html), [`Reg`](../api/urynq/mmio/struct.Reg.html), [`Field`](../api/urynq/mmio/struct.Field.html) |
| [`memory`](../api/urynq/memory/index.html) | Buffers for hardware | [`Memory`](../api/urynq/memory/struct.Memory.html), [`Buffer`](../api/urynq/memory/struct.Buffer.html), [`barrier`](../api/urynq/memory/fn.barrier.html) |
| [`dma`](../api/urynq/dma/index.html) | The AXI DMA engine | [`AxiDma`](../api/urynq/dma/struct.AxiDma.html), [`Channel`](../api/urynq/dma/struct.Channel.html), [`Transfer`](../api/urynq/dma/struct.Transfer.html) |
| [`interrupt`](../api/urynq/interrupt/index.html) | Interrupts from the programmable logic | [`Interrupt`](../api/urynq/interrupt/struct.Interrupt.html) |
| [`gpio`](../api/urynq/gpio/index.html) | PS GPIO pins | [`Gpio`](../api/urynq/gpio/struct.Gpio.html) |
| [`pmbus`](../api/urynq/pmbus/index.html) | Power, voltage and current sensors | [`get_rails`](../api/urynq/pmbus/fn.get_rails.html), [`DataRecorder`](../api/urynq/pmbus/struct.DataRecorder.html) |
| [`rfclk`](../api/urynq/rfclk/index.html) | LMK and LMX clock chips | [`Chips`](../api/urynq/rfclk/struct.Chips.html) |
| [`rfdc`](../api/urynq/rfdc/index.html) | RF data converters (feature `rfdc`) | [`Rfdc`](../api/urynq/rfdc/struct.Rfdc.html) |
| [`drivers`](../api/urynq/drivers/index.html) | Drivers for particular IP and peripherals | see below |

The crate root also has [`Error`](../api/urynq/enum.Error.html) and
[`Result`](../api/urynq/type.Result.html).

## Drivers

| Module | Contents |
|---|---|
| [`drivers::audio`](../api/urynq/drivers/audio/index.html) | ADAU1761 codec and PDM audio controllers |
| [`drivers::axigpio`](../api/urynq/drivers/axigpio/index.html) | AXI GPIO |
| [`drivers::axiswitch`](../api/urynq/drivers/axiswitch/index.html) | AXI4-Stream switch |
| [`drivers::board`](../api/urynq/drivers/board/index.html) | LEDs, switches, buttons, RGB LEDs |
| [`drivers::cmac`](../api/urynq/drivers/cmac/index.html) | 100G Ethernet (CMAC) |
| [`drivers::debugbridge`](../api/urynq/drivers/debugbridge/index.html) | AXI Debug Bridge with an XVC server |
| [`drivers::iic`](../api/urynq/drivers/iic/index.html) | AXI IIC |
| [`drivers::microblaze`](../api/urynq/drivers/microblaze/index.html) | MicroBlaze subsystems and streams |
| [`drivers::pmod`](../api/urynq/drivers/pmod/index.html) | Pmod and Grove peripherals |
| [`drivers::video`](../api/urynq/drivers/video/index.html) | Video DMA, pipelines, HDMI, DisplayPort, MIPI camera |
| [`drivers::wifi`](../api/urynq/drivers/wifi/index.html) | USB WiFi devices |

## Reading it locally

In a clone of URYNQ:

```bash
cd crates/urynq
cargo doc --open
```

The `rfdc` module and the HDMI 2.0 drivers only appear with their features, which need clang:

```bash
cargo doc --open --features rfdc,hdmi
```

In a project that depends on URYNQ, `cargo doc --open` documents URYNQ along with your own crate.
