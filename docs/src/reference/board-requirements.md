# Board requirements

URYNQ supports Zynq-7000 and Zynq UltraScale+ (including RFSoC) boards that run Linux. It uses the
kernel directly: the board needs no Python, no XRT library and no Rust. A part of this list only matters
if your program uses the module that is named.

Nothing has been run on a board yet; this list is what the code accesses.

## Permissions

Run the program as root. Mapping physical memory, loading designs, exporting GPIO pins, opening the
`zocl` device, setting up the RF clock chips and configuring WiFi need it.

## Files and devices

| Path | Used by | For |
|---|---|---|
| `/dev/mem` | `mmio` (also `overlay`, `dma`, `interrupt`, drivers) | Registers and memories of IP; clock, port width and shutdown manager registers |
| `/lib/firmware/` | `overlay` | The bitstream is written here as `<name>.bin` |
| `/sys/class/fpga_manager/fpga0/flags`, `.../firmware` | `overlay` | Loading a full or partial bitstream |
| `/sys/kernel/config/device-tree/overlays/` | `overlay` | Applying a `.dtbo`: needs configfs with device tree overlay support |
| `/run/urynq-loaded` | `overlay` | Written by URYNQ: the shutdown managers of the design it loaded last |
| `/dev/dri/renderD128` to `renderD191` | `memory` | The `zocl` driver, which allocates buffers |
| `/proc/interrupts` | `interrupt` | Finding the UIO device of an interrupt |
| `/sys/class/uio/*/name`, `/dev/uio*` | `interrupt` | Waiting for an interrupt |
| `/sys/class/gpio/` (`export`, `unexport`, `gpio*/direction`, `gpio*/value`, `gpiochip*/label`, `gpiochip*/ngpio`) | `gpio` (also `Ip::gpio` and `drivers::microblaze`) | PS GPIO pins; the chip is labelled `zynqmp_gpio` or `zynq_gpio` |
| `/sys/class/hwmon/` | `pmbus` | Power, voltage and current sensors |
| `/sys/bus/spi/devices/`, `/sys/bus/spi/drivers/spidev/bind` | `rfclk` | Finding the LMK and LMX chips in the device tree and binding them to `spidev` |
| `/dev/spidev*` | `rfclk` | Writing the clock chip registers |
| `/dev/i2c-*` | `drivers::audio`, `drivers::video` (camera sensors) | The I2C bus of the audio codec or camera |
| `/sys/bus/i2c/devices/i2c-*/of_node/label` | `drivers::video` (camera) | Finding the camera bus by its `RPICAM` label; without it bus 6 is used |
| `/dev/dri/card0` | `drivers::video` (`DrmDriver`) | DisplayPort output; `DrmDriver::open` takes another path |
| `/sys/class/net/` | `drivers::wifi` | Finding the WiFi device |
| `/etc/network/interfaces.d/` | `drivers::wifi` | The network configuration that is written |

## Kernel

| Needed | For |
|---|---|
| FPGA manager (`fpga0`) | loading designs |
| configfs device tree overlays | designs that come with a `.dtbo` |
| `zocl` module, as on PYNQ images | buffers: DMA and video |
| UIO devices for the interrupts of the programmable logic | interrupts |
| sysfs GPIO | PS GPIO, MicroBlaze subsystems |
| `i2c-dev`, `spidev` | audio, camera, RF clocks |
| DRM driver of the display | DisplayPort |

## Programs and network

- `drivers::wifi` runs `ip`, `ifup`, `wpa_passphrase` and `killall`.
- `drivers::debugbridge` listens on a TCP port (2542 by default), on all IPv4 addresses by default.

## Files that you provide

- The design: `design.bit` and `design.hwh`, and `design.dtbo` if there is one.
- For `rfclk::Chips::program_dir`, the TICS register files, named like `LMX2594_491.52.txt`.
- For `drivers::microblaze` and `drivers::pmod`, the compiled MicroBlaze programs (`.bin`).

See [Prepare a board](../how-to/prepare-board.md).
