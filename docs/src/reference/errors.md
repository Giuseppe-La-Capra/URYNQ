# Errors

Fallible functions return [`urynq::Result`](../api/urynq/type.Result.html), whose error is
[`urynq::Error`](../api/urynq/enum.Error.html). The enum is `non_exhaustive`: a `match` on it needs a
`_` arm. It implements `std::error::Error`; `File`, `Write`, `Map`, `Allocate`, `Network` and `Xml`
have a `source`.

## Files, designs and clocks

| Variant | Fields | When |
|---|---|---|
| `File` | `path`, `source` | A file or device cannot be read or opened: a bitstream or handoff file, a sysfs entry, a device in `/dev`. Also a value in it that is not what was expected, a bad WAV file, or a program that cannot be run (WiFi). |
| `Write` | `path`, `source` | A file, device or kernel setting cannot be written, or a directory created or removed. |
| `Bitstream` | message | The `.bit` file has no `.bit` header, is cut off, misses a field or the data, or its length does not match the header; or the path is not a file name. |
| `DeviceTree` | name | The kernel did not apply the device tree overlay. |
| `Xml` | `roxmltree::Error` | The handoff file is not well-formed XML. |
| `Hwh` | message | The handoff file is not in the expected form: no `SYSTEMINFO`, two modules with one name, a missing attribute, a bad number, an unknown memory type, conflicting interrupt routes, a PL clock in use without a frequency. Also a bad line in a TICS register file, or a bad `num_bytes` of a clock chip. |
| `Clock` | message | A clock cannot be read or set: its source is not a PLL, does not run from the oscillator, is stopped or divided by zero; the frequency is not positive or too low; a video clock cannot be made or does not respond. |

## Lookups and use

| Variant | Fields | When |
|---|---|---|
| `NotFound` | `kind`, `name` | Something does not exist by that name, for example an IP, hierarchy, register, field, parameter, interface, address range, partial region, PL clock, interrupt pin or UIO device, GPIO chip or pin, pin or channel of a controller, clock chip or register file, MicroBlaze program, WiFi device, or display mode. |
| `Unsupported` | message | The operation is not available, or an argument is not allowed: a design without a supported processor, the clocks of a simulated overlay, a hierarchy driver whose `check` says no, reading an output pin, buffers without `zocl`, C structures of the wrong size, a driver argument out of range or a call in the wrong order. A failed AXI IIC transfer, including a timeout, and a failed program of the WiFi helper are reported with this variant too. |
| `Ambiguous` | interface | The interface has several address ranges; use `Ip::mmio_at`. |
| `InUse` | path | The IP already has a driver. Drop that first. |
| `WrongDriver` | `path`, `vlnv`, `binds` | The driver is not for this type of IP. |

## Registers and memory

| Variant | Fields | When |
|---|---|---|
| `OutOfBounds` | `offset`, `len`, `window` | An access, a range of a buffer or a MicroBlaze program does not fit in its window. |
| `Unaligned` | address or offset | It is not a multiple of four. |
| `BitRange` | `offset`, `width` | The bits do not fit in the register, or the width is zero. |
| `Map` | `phys`, `len`, `source` | A window of physical memory cannot be mapped. The message says when root is required. |
| `Allocate` | `bytes`, `source` | A buffer cannot be allocated. |

## Devices

| Variant | Fields | When |
|---|---|---|
| `Peripheral` | message | A peripheral did not answer or gave a value that makes no sense: Pmod and Grove modules, HDMI (no monitor, EDID, timeout, initialization), MIPI receiver reset, camera not detected, or a scene too dark to white balance. |
| `Dma` | `path`, `reason` | A DMA engine (AXI DMA or video DMA) reported an error, does not start, stop or reset, or cannot do what was asked. |
| `Rfdc` | `path`, `reason` | The RF data converter driver returned an error. Its messages are in the log. |
| `Network` | `address`, `source` | A server cannot listen on the address (XVC server). |
