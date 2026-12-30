# Differences from PYNQ

The documented differences from PYNQ 4.1.0. For the same operations side by side in code, see
[PYNQ to URYNQ](pynq-to-urynq.md). For the reasons, see
[How the port follows PYNQ](../explanation/porting.md).

## Drivers, registers and buffers

- Every IP in the block design can have a driver, also those without an AXI interface, such as stream
  FIFOs, whose parameters a program may need. PYNQ only gives drivers to IP that the processor can
  address. `Overlay::find` creates a driver for each IP of a type.
- A driver gets a separate `Mmio` for each memory-mapped interface of its IP: `ip.mmio("s_axi")`. PYNQ
  gives an IP one window, onto its first interface. If an interface has several address ranges,
  `ip.mmio` fails and `ip.mmio_at` chooses one.
- Buffers are uncached only, so there is no flushing or invalidating, and no cache maintenance to forget.

## From Rust, and from running without Python

- `Overlay::load`, `Overlay::attach` and `Overlay::pr_download` are `unsafe`.
- An IP can have one driver at a time; a second request fails with `Error::InUse`.
- Errors are returned, not printed.
- There are no attributes generated from the design. IP are looked up by path, and you name the driver
  type. Drivers are not registered.
- asyncio waits (interrupts, `wait_async`, GPIO and MicroBlaze waits) are blocking calls. Interrupts
  also have `wait_timeout`.
- Buffers come from the `zocl` kernel driver directly, so XRT is not needed and binaries are static.
- PYNQ properties are methods: `x()` and `set_x(value)`.
- Versions of IP are kept in full. A driver for `2.0` also covers `2.0.0`.
- Warnings go to the `log` crate.

## Per area

### Overlays, clocks and GPIO

- `Overlay::attach` takes the handoff file, not the bitstream, and sets no clock.
- `Overlay::pr_download` returns a new overlay that knows the new region, instead of changing the old
  one. Both share which IP are in use.
- The shutdown managers of the last loaded design are recorded in `/run/urynq-loaded` instead of
  PYNQ's global state file.
- Clocks are methods of an overlay, not a global `Clocks` object. The dividers cannot be given directly.
- GPIO levels are `bool`. A pin is unexported when the `Gpio` is dropped.
- The AXI GPIO and RGB LED drivers read which outputs are on when they start. PYNQ starts from 0, so its
  first write after attaching to a running design turns off every other output.

### Buffers and DMA

- Buffers are one-dimensional slices of a number type, or of arrays of numbers, not numpy arrays.
- A transfer owns its buffer until it is finished.
- A channel has one transfer at a time, which the compiler enforces.
- Dropping a `Transfer` ends it. If the channel is stuck, that resets the engine, which also ends a
  transfer on the other channel.
- When the channel's interrupt is connected, the engine raises it on errors as well as on completion,
  so `wait_interrupt` returns for a failed transfer. PYNQ enables only the completion interrupt, so its
  `wait_async` waits forever for a transfer that fails.
- Each transfer starts with the channel's interrupt flags cleared, so polling and interrupt waits can be
  mixed on one channel.
- Micro mode together with scatter-gather is not supported.

### RF

- `rfclk` reads the TICS register files from a folder you give, as there is no Python package folder.
- In `rfdc`, a PYNQ dictionary is a struct whose field names are those of the C driver.

### Board, WiFi, audio, CMAC, sensors

- There is no base overlay class that creates the LEDs, switches and buttons; you build them from the
  GPIO controllers.
- The WiFi helper runs `wpa_passphrase`, `ip` and `ifup` with arguments instead of shell commands.
  `connect` returns `false` when a connection exists and `force` is not set, where PYNQ warns.
- The defaults of PYNQ's audio functions are arguments.
- CMAC statistics are a struct, not a dictionary. Registers are reached with `read_register` and
  `write_register`.
- `DataRecorder::frame` returns a `Frame` with column names and rows, not a pandas DataFrame. XRT
  sensors are not read.

### MicroBlaze, Pmod and Grove

- Programs must already be compiled. The `.bin` files of PYNQ are not part of the crate; give their path.
- A few decoding mistakes of PYNQ are fixed instead of copied: negative TC1 temperatures, TMP2 and IMU
  floats, and the TH02 log ring buffer.

### Video

- `DrmDriver` makes the kernel calls itself, so there is no `libdisplayport.so`. `write_frame` blocks
  until the page flip; there is no `writeframe_async`. If the display is connected to several outputs,
  the CRTC is that of the connector that has the mode, where PYNQ takes that of the last connector.
- The video DMA driver gives up if the engine does not start, stop or reset in time, and the DVI output
  if the pixel clock does not; PYNQ waits forever.
- Tying a video DMA input to an output removes an input tied to that output earlier; PYNQ would leave it
  writing into the output too.
- The camera has no `cacheable_frames` and no `readframe_async`. A custom sensor in
  `CameraOptions::sensor` is opened on the camera's Linux I2C bus and is not listed by `detect_sensor`.

### HDMI 2.0 (feature `hdmi`)

- `Vphy` is initialized when the driver is taken, so there is no `initialize()`.
- A clock of PYNQ's `clocks` list is a closure given to `add_clock`, which gets the frequency and the
  line rate.
- Waiting for a cable or a signal stops after 60 seconds, or what `set_timeout` says; PYNQ waits forever.
- A failed assertion of the C drivers is logged instead of ending the process.

## Not ported

- XRT devices: Alveo and other PCIe cards, `xclbin` files, XRT memory banks, kernels and the `streams`
  of an IP.
- PYNQ.remote (using a board over the network).
- Versal. Only Zynq-7000 and Zynq UltraScale+, including RFSoC, are supported.
- Calling HLS IP as a function (`ip.call()`, `ip.start()`). Write the registers instead.
- `ip.register_map` objects and attributes generated from the design (`overlay.ip_name`).
- Jupyter parts: notebooks, widgets, the MicroBlaze C compiler magic, and RPC to a MicroBlaze
  (`MicroblazeRPC`, `MicroblazeLibrary`).
- The `pynq` command line tool.
- asyncio. Waiting blocks the thread.
