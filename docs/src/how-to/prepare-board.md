# Prepare a board

A program built with URYNQ is one static file. The board needs no Rust, no Python and no libraries. It
needs a Linux kernel with the parts below. A PYNQ SD card image for the board has them: URYNQ uses the
same parts of the kernel as PYNQ. This has not been tried on a board yet.

## Set up the board

1. Put a Linux image for the board on its SD card, such as the PYNQ image, and boot it.
2. Connect the board to your network, and find its address.
3. Check that you can log in from your computer:

   ```bash
   ssh xilinx@BOARD
   ```

4. Run your programs as root, with `sudo`, as with PYNQ.

## Check the kernel

You need only the parts for what your program uses. Run these on the board.

| What the program does | What it uses | Check |
|---|---|---|
| Reads and writes registers, sets clocks | `/dev/mem` | `ls /dev/mem` |
| Loads a bitstream | the FPGA manager and `/lib/firmware` | `ls /sys/class/fpga_manager/fpga0` |
| Loads a `.dtbo` | device tree overlays in configfs | `ls /sys/kernel/config/device-tree/overlays` |
| Allocates buffers, for DMA | the `zocl` driver | `ls /dev/dri` |
| Waits for interrupts | UIO and `/proc/interrupts` | `ls /sys/class/uio` |
| Uses PS GPIO pins | GPIO in sysfs | `ls /sys/class/gpio` |

`Memory::open` looks for the `zocl` driver among `/dev/dri/renderD128` to `renderD191`. XRT itself does
not have to be installed.

Some drivers use more: I2C (`/dev/i2c-N`) for audio and the camera, DRM (`/dev/dri/card0`) for
DisplayPort, SPI (`spidev`) for the RF clock chips, and hwmon (`/sys/class/hwmon`) for the power
sensors. The WiFi driver runs the programs `wpa_passphrase`, `ip` and `ifup`.

The full list is in [Board requirements](../reference/board-requirements.md).

## Next

[Build and deploy to a board](build-and-deploy.md).
