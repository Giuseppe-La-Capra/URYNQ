# What is ported

The port follows PYNQ 4.1.0. "Done" means that the code exists and is tested against simulated
registers and files. **Nothing has been run on a board yet.**

| Area | PYNQ module | URYNQ module | State |
|---|---|---|---|
| Handoff files: IP, addresses, registers, parameters, connections, clocks | `pynqmetadata` | [`hwh`](../api/urynq/hwh/index.html) | done; compared with PYNQ's parser |
| Loading overlays: bitstream, PL clocks, port widths, shutdown managers, device tree | `pynq.overlay`, `pynq.bitstream` | [`overlay`](../api/urynq/overlay/index.html), [`bitstream`](../api/urynq/bitstream/index.html) | done |
| Partial reconfiguration | `pynq.overlay` | [`Overlay::pr_download`](../api/urynq/overlay/struct.Overlay.html#method.pr_download) | done |
| Drivers for any IP, with or without an address, and for hierarchies | `pynq.overlay` | [`overlay`](../api/urynq/overlay/index.html) | done |
| Registers and memories | `pynq.mmio` | [`mmio`](../api/urynq/mmio/index.html) | done |
| Buffers, through `zocl` without XRT | `pynq.buffer` | [`memory`](../api/urynq/memory/index.html) | done |
| AXI DMA: simple, scatter-gather and cyclic modes | `pynq.lib.dma` | [`dma`](../api/urynq/dma/index.html) | done |
| Interrupts, blocking instead of asyncio | `pynq.interrupt` | [`interrupt`](../api/urynq/interrupt/index.html) | done |
| Processor and PL clocks | `pynq.ps` | [`Overlay`](../api/urynq/overlay/struct.Overlay.html) methods | done |
| PS GPIO | `pynq.gpio` | [`gpio`](../api/urynq/gpio/index.html) | done |
| Power monitoring | `pynq.pmbus` | [`pmbus`](../api/urynq/pmbus/index.html) | done |
| RF clocks | `xrfclk` | [`rfclk`](../api/urynq/rfclk/index.html) | done |
| RF data converters | `xrfdc` | [`rfdc`](../api/urynq/rfdc/index.html) | done; feature `rfdc` |
| AXI GPIO | `pynq.lib.axigpio` | [`drivers::axigpio`](../api/urynq/drivers/axigpio/index.html) | done |
| AXI IIC | `pynq.lib.iic` | [`drivers::iic`](../api/urynq/drivers/iic/index.html) | done |
| AXI4-Stream switch | `pynq.lib.axiswitch` | [`drivers::axiswitch`](../api/urynq/drivers/axiswitch/index.html) | done |
| LEDs, switches, buttons, RGB LEDs | `pynq.lib.led`, `switch`, `button`, `rgbled` | [`drivers::board`](../api/urynq/drivers/board/index.html) | done |
| WiFi | `pynq.lib.wifi` | [`drivers::wifi`](../api/urynq/drivers/wifi/index.html) | done |
| Audio | `pynq.lib.audio` | [`drivers::audio`](../api/urynq/drivers/audio/index.html) | done |
| 100G CMAC | `pynq.lib.cmac` | [`drivers::cmac`](../api/urynq/drivers/cmac/index.html) | done |
| Debug bridge with XVC server | `pynq.lib.debugbridge` | [`drivers::debugbridge`](../api/urynq/drivers/debugbridge/index.html) | done |
| MicroBlaze subsystems: programs, reset, interrupts, streams | `pynq.lib.pynqmicroblaze` | [`drivers::microblaze`](../api/urynq/drivers/microblaze/index.html) | done; no compiling of C, no RPC |
| Pmod and Grove peripherals | `pynq.lib.pmod` | [`drivers::pmod`](../api/urynq/drivers/pmod/index.html) | done |
| Video: VDMA, DVI/HDMI in and out, color conversion, pixel packing, gamma, demosaic | `pynq.lib.video` | [`drivers::video`](../api/urynq/drivers/video/index.html) | done |
| DisplayPort through DRM | `pynq.lib.video.drm` | [`drivers::video`](../api/urynq/drivers/video/index.html) | done |
| MIPI CSI-2 camera (OV5640) | `pynq.lib.video.mipi_camera` | [`drivers::video`](../api/urynq/drivers/video/index.html) | done |
| Xilinx HDMI 2.0 subsystem (Zynq UltraScale+) | `pynq.lib.video.xilinx_hdmi` | [`drivers::video`](../api/urynq/drivers/video/index.html) | done; feature `hdmi` |

What is left out is listed in [Differences from PYNQ](differences.md#not-ported). The PYNQ and URYNQ
code for each area is side by side in [PYNQ to URYNQ](pynq-to-urynq.md).
