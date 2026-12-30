# Moving from PYNQ to URYNQ

This guide is for people who know PYNQ. Each section shows the PYNQ code, then the URYNQ code, then the
difference. The reference documentation is `cargo doc --open`, and `cargo doc --open --features rfdc` for the
RF data converters. The README says which parts have run on a board.

The Rust snippets are fragments. They are meant for a function that returns `urynq::Result<()>`, with
`overlay` already loaded.

## Loading an overlay

```python
from pynq import Overlay

overlay = Overlay("design.bit")                    # load
overlay = Overlay("design.bit", download=False)    # use what is loaded
```

```rust
use urynq::{Design, Overlay};

// SAFETY: design.hwh describes design.bit, and nothing else uses the programmable logic.
let overlay = unsafe { Overlay::load("design.bit")? };

// SAFETY: this design is loaded and clocked, and nothing else uses it.
let overlay = unsafe { Overlay::attach("design.hwh")? };

// No hardware: registers are ordinary memory.
let overlay = Overlay::simulated(Design::from_file("design.hwh")?);
```

- `load` needs `design.hwh` next to `design.bit`, and passes `design.dtbo` to the kernel if it is there.
  The path is used as given.
- `attach` takes the handoff file, not the bitstream, and does not set any clock.
- `load` and `attach` are `unsafe` because the program cannot check what they rely on. The handoff file
  must describe exactly the design in the programmable logic, and no other program may use or replace it
  while the overlay, or anything obtained from it, is in use. Some IP can write to any memory when told to
  through its registers, so the caller also answers for what is written to those registers.
- An `Overlay` is cheap to clone. `overlay.design()` returns the parsed handoff file (`Design`), which has
  `modules()`, `addressable()`, `module(path)`, `interrupts()` and `pl_clocks()`. These take the place of
  `ip_dict`, `interrupt_pins` and `interrupt_controllers`.

## Access to IP

```python
dma = overlay.axi_dma_0
fir = overlay.radio.fir_0
info = overlay.ip_dict["axi_dma_0"]
value = fir.read(0x10)
fir.write(0x10, 1)
```

```rust
use urynq::dma::AxiDma;

let dma: AxiDma = overlay.ip("axi_dma_0")?;
let all: Vec<(String, AxiDma)> = overlay.find()?; // every IP the driver is for

let fir = overlay.raw_ip("radio/fir_0")?; // no driver
let regs = fir.mmio("S_AXI")?;            // by interface name
let other = fir.mmio_at(0)?;              // by position in module().segments
let value = regs.read(0x10)?;
regs.write(0x10, 1)?;
println!("{} at {:#x}", fir.module().vlnv, regs.phys_addr());
```

There are no attributes generated from the design: IP are looked up by path, and you name the driver type.
`ip` fails if the driver is not for that type of IP or if the IP is in use. `mmio` fails if the interface
has more than one address range; use `mmio_at` then. `ip` and `raw_ip` also give IP that the processor
cannot address, for their parameters and connections.

### Registers

```python
fir.register_map.CTRL.AP_START = 1
done = fir.register_map.CTRL.AP_DONE
```

```rust
let segment = fir.module().segment("S_AXI")?;
let ctrl = segment.register("CTRL")?;
let reg = ctrl.bind(&regs)?;                    // Reg
let start = ctrl.field("AP_START")?.bind(&reg)?; // Field
let done = ctrl.field("AP_DONE")?.bind(&reg)?;
start.write(1);
let finished = done.read();
```

The names come from the handoff file, as in PYNQ. There is no `register_map` object. Look the register and
field up once and keep the `Reg` and `Field`; reading or writing them is then a single load or store and
cannot fail. `Field::write` and `Reg::modify` are read-modify-write and not atomic. `Field::insert` puts
several fields into one word, to write them together.

### Raw memory windows

```python
from pynq import MMIO
m = MMIO(0xA0000000, 0x1000)
```

```rust
use urynq::Mmio;

// SAFETY: a device is present and clocked at this range, and nothing else uses it.
let m = unsafe { Mmio::map(0xA000_0000, 0x1000)? };
let scratch = Mmio::anonymous(4096)?; // ordinary memory, for tests
```

`Mmio` has `read`, `write`, `read_words`, `write_words`, `fill`, `window` and `reg`. All offsets must be
multiples of four.

## Writing drivers

```python
from pynq import DefaultIP

class Fir(DefaultIP):
    bindto = ["example.org:hls:fir:1.0"]

    def __init__(self, description):
        super().__init__(description)

    def start(self):
        self.write(0x00, 1)
```

```rust
use urynq::{Driver, Ip, Reg, Result};

struct Fir {
    control: Reg,
    _ip: Ip,
}

impl Driver for Fir {
    const BINDS: &'static [&'static str] = &["example.org:hls:fir:1.0"];

    fn new(ip: Ip) -> Result<Self> {
        let control = ip.mmio("S_AXI")?.reg(0x00)?;
        Ok(Self { control, _ip: ip })
    }
}

impl Fir {
    fn start(&self) {
        self.control.write(1);
    }
}

let fir: Fir = overlay.ip("fir_0")?;
```

Nothing is registered: you ask for the driver type you want. Keep the `Ip` in the driver, because the IP
counts as in use until it is dropped. A pattern in `BINDS` is `vendor:library:name`, optionally with a
version; `2.0` also covers `2.0.0` and `2.0.1`. Parameters are read with
`ip.module().parameters.int("...")`, `get` or `parse`.

### Hierarchies

```python
from pynq import DefaultHierarchy

class Radio(DefaultHierarchy):
    @staticmethod
    def checkhierarchy(description):
        return "fir_0" in description["ip"]

radio = overlay.radio
```

```rust
use urynq::{Design, Hierarchy, Overlay, Result};

struct Radio {
    fir: Fir,
}

impl Hierarchy for Radio {
    fn check(design: &Design, path: &str) -> bool {
        design.module(&format!("{path}/fir_0")).is_ok()
    }

    fn new(overlay: &Overlay, path: &str) -> Result<Self> {
        Ok(Self { fir: overlay.ip(&format!("{path}/fir_0"))? })
    }
}

let radio: Radio = overlay.hierarchy("radio")?;
let radios: Vec<(String, Radio)> = overlay.find_hierarchies()?;
```

`hierarchy` fails if `check` returns false. `overlay.hierarchies()` lists all paths.

## Memory

```python
from pynq import allocate

buf = allocate(1024, dtype="i2")
buf[:] = 0
address = buf.physical_address
```

```rust
use urynq::Memory;

let memory = Memory::open()?;                 // or Memory::simulated()
let mut buf = memory.alloc::<i16>(1024)?;     // zeroed
buf.fill(0);                                  // a Buffer is a slice
let address = buf.phys_addr();
```

Buffers come from the `zocl` kernel driver, without XRT; opening it normally needs root. They are one-
dimensional slices of a number type or of arrays of numbers, not numpy arrays. They are always uncached,
so there is no `flush`, `invalidate`, `sync_to_device` or `sync_from_device`. A buffer is released when it
is dropped. `urynq::memory::barrier()` orders buffer accesses relative to register accesses when you drive
hardware yourself.

## DMA

```python
dma = overlay.axi_dma_0
dma.sendchannel.transfer(out_buf)
dma.recvchannel.transfer(in_buf, nbytes=4096)
dma.sendchannel.wait()
await dma.recvchannel.wait_async()
```

```rust
use urynq::dma::AxiDma;

let mut dma: AxiDma = overlay.ip("axi_dma_0")?;
let tx = dma.send.as_mut().expect("send channel");     // None if not built
let rx = dma.receive.as_mut().expect("receive channel");

let receiving = rx.start_range(in_buf, 0..2048)?;      // a range of elements
let sending = tx.start(out_buf)?;
let (out_buf, _) = sending.wait()?;                    // polls
let (in_buf, bytes) = receiving.wait_interrupt()?;     // sleeps on the interrupt
```

- `start` takes the `Buffer`, and `wait` gives it back with the number of bytes transferred. The program
  cannot touch the data during a transfer.
- A channel has one transfer at a time, which the compiler enforces.
- Dropping a `Transfer` ends it. If the channel is stuck, that resets the engine, which also ends a
  transfer on the other channel.
- `wait` keeps the CPU busy and waits forever if the stream never ends. Use `is_done()` with your own time
  limit if that can happen.
- `wait_interrupt` takes the place of `wait_async` and fails if the interrupt is not connected.
- Simple and scatter-gather mode are chosen by how the engine was built. Micro mode with scatter-gather is
  not supported.

### Cyclic mode

```python
dma.sendchannel.transfer(buf, cyclic=True)
dma.sendchannel.stop()
```

```rust
let cyclic = tx.start_cyclic(buf)?;
let buf = cyclic.stop()?;
```

Only for the send channel of a scatter-gather engine. Dropping the `Cyclic` also stops it.

## Interrupts

```python
from pynq import Interrupt

await Interrupt("buttons_gpio/ip2intc_irpt").wait()
```

```rust
use std::time::Duration;

let irq = overlay.interrupt("buttons_gpio/ip2intc_irpt")?;
irq.wait()?;                                              // blocks the thread
let fired: bool = irq.wait_timeout(Duration::from_secs(1))?;
```

There is no asyncio. The calling thread blocks; several threads can wait on different lines of the same
controller. As in PYNQ, the cause in the IP is not cleared, so do that before you wait again. `Ip` has
`interrupt(pin)` for a pin of its own.

## Clocks

```python
from pynq import Clocks

Clocks.fclk0_mhz = 100
print(Clocks.fclk0_mhz, Clocks.cpu_mhz)
```

```rust
let actual = overlay.set_pl_clock_mhz(0, 100.0)?; // clock 0 to 3
println!("{} {}", overlay.pl_clock_mhz(0)?, overlay.cpu_mhz()?);
```

The clocks are methods of an overlay, not a global object. `set_pl_clock_mhz` returns the frequency
reached, which is at most 1% above the request. There is no way to give the dividers directly. Zynq-7000
and Zynq UltraScale+ only; a simulated overlay has no clocks. `Overlay::load` sets the clocks the design
needs.

## Partial reconfiguration

```python
overlay.pr_download("pr_0", "partial.bit", dtbo="partial.dtbo")
```

```rust
use std::path::Path;

// SAFETY: partial.hwh describes partial.bit, made for pr_0, and nothing uses the IP of the region.
let updated =
    unsafe { overlay.pr_download("pr_0", "partial.bit", Some(Path::new("partial.dtbo")))? };
```

The handoff file must be next to the partial bitstream. The call returns a new overlay that has the IP of
the region; the old overlay does not. Existing drivers keep working through either.

## PS GPIO

```python
from pynq import GPIO

led = GPIO(GPIO.get_gpio_pin(10), "out")
led.write(1)
```

```rust
use urynq::gpio::{Direction, Gpio};

let led = Gpio::new(Gpio::pin(10, None)?, Direction::Out)?;
led.write(true)?;
```

Levels are `bool`. The pin is unexported when the `Gpio` is dropped; `release` does the same and reports
errors.

PS GPIO pins wired to a port of an IP (PYNQ's `gpio_dict`, usually through an `xlslice`) come from the
IP, as attributes of a `DefaultIP` do in PYNQ:

```python
overlay.my_ip.reset_in.write(1)
```

```rust
let ip = overlay.raw_ip("my_ip")?;
ip.gpio("reset_in")?.write(true)?;
```

`Design::gpio()` lists the lines, as `gpio_dict`.

## AXI GPIO, AXI IIC and the stream switch

```python
gpio = overlay.axi_gpio_0
gpio.setdirection("out", channel=1)
gpio.channel1[0].on()

iic = overlay.axi_iic_0
iic.send(0x50, bytes([0, 16]), 2)

switch = overlay.axis_switch_0
switch.mi = [-1, 2, 1]
```

```rust
use urynq::drivers::{
    axigpio::{AxiGpio, Direction},
    axiswitch::StreamSwitch,
    iic::AxiIic,
};

let mut gpio: AxiGpio = overlay.ip("axi_gpio_0")?;
gpio.set_direction(Direction::Output, 1)?;   // channel 1 or 2
gpio.pin(0)?.on()?;                          // channel 1
gpio.channel2.wires(0..4)?.write(0b1010)?;   // end is exclusive

let mut iic: AxiIic = overlay.ip("axi_iic_0")?;
iic.send(0x50, &[0, 16], false)?;            // last argument: repeated start
let mut data = [0; 4];
iic.receive(0x50, &mut data, false)?;

let mut switch: StreamSwitch = overlay.ip("axis_switch_0")?;
switch.set_mi(&[-1, 2, 1])?;
```

Lengths come from the slices. `Wires::wait_for_value` and `Channel::wait_for_interrupt` block instead of
being coroutines. The switch also has `default`, `disable` and `mi`.

## Board LEDs, switches, buttons and RGB LEDs

```python
base.leds[0].on()
base.buttons[0].wait_for_value(1)
base.rgbleds[4].on(2)
```

```rust
use urynq::drivers::{
    axigpio::AxiGpio,
    board::{Button, Led, RgbLeds, RGB_GREEN},
};

let mut leds: AxiGpio = overlay.ip("leds_gpio")?;
let mut buttons: AxiGpio = overlay.ip("btns_gpio")?;
Led::new(leds.pin(0)?).on()?;
Button::new(buttons.pin(0)?).wait_for_value(1)?;

let mut rgb: RgbLeds = overlay.ip("rgbleds_gpio")?;
rgb.led(4)?.on(RGB_GREEN)?;
```

There is no base overlay class that creates these objects; you build them from the GPIO controllers.
`Switch` works as `Button` does.

## Audio

```python
audio = base.audio
audio.configure()
audio.select_microphone()
audio.record(3)
audio.save("out.wav")
audio.play()
```

```rust
use urynq::drivers::audio::AudioAdau1761;

let mut audio: AudioAdau1761 = overlay.ip("audio_codec_ctrl_0")?;
audio.configure(48000, 1)?; // sample rate, I2C bus
audio.select_microphone()?;
audio.record(3.0)?;
audio.save("out.wav")?;
audio.play()?;
```

The defaults of PYNQ are arguments here. The samples are in `audio.buffer`. `AudioDirect` is the PDM
controller; it needs its path select pin, given with `set_path_select`, for `bypass_start` and
`bypass_stop`.

## CMAC

```python
cmac = overlay.cmac_usplus_0
cmac.start()
stats = cmac.getStats()
cmac.internal_loopback = True
```

```rust
use urynq::drivers::cmac::Cmac;

let mut cmac: Cmac = overlay.ip("cmac_usplus_0")?;
cmac.start()?;
let stats = cmac.stats(true)?;       // true takes a new snapshot
println!("{}", stats.rx.packets);
cmac.set_internal_loopback(true)?;
```

Statistics are a struct, not a dictionary. Registers are reached with `read_register` and
`write_register`, using the names in `urynq::drivers::cmac::REGISTERS`. `reset` takes three `bool`s for
`tx`, `rx` and `gt`.

## Debug bridge

```python
overlay.debug_bridge_0.start_xvc_server(serverPort=2542)
```

```rust
use urynq::drivers::debugbridge::{DebugBridge, XvcOptions};

let mut bridge: DebugBridge = overlay.ip("debug_bridge_0")?;
let address = bridge.start_xvc_server(&XvcOptions { port: 2542, ..XvcOptions::default() })?;
```

The server runs on its own thread until `stop_xvc_server` or until the driver is dropped. XVC has no
authentication, and the default address is all IPv4 addresses. Stop the server before another design is
loaded.

## WiFi

```python
from pynq.lib import Wifi

wifi = Wifi("wlan0")
wifi.connect("ssid", "password", auto=True)
```

```rust
use urynq::drivers::wifi::Wifi;

let wifi = Wifi::new("wlan0")?;
wifi.connect("ssid", "password", true, false)?; // auto, force
```

`connect` returns `false` if a connection already exists and `force` is not set. The programs get the SSID
and passphrase as arguments, not through a shell.

## PMBus

```python
from pynq import get_rails, DataRecorder

power = get_rails()["VCCINT"].power
recorder = DataRecorder(power)
recorder.record(0.1)
```

```rust
use std::time::Duration;
use urynq::pmbus::{get_rails, DataRecorder};

let rails = get_rails()?;
if let Some(power) = rails.get("VCCINT").and_then(|rail| rail.power.clone()) {
    println!("{} W", power.value()?);
    let mut recorder = DataRecorder::new(vec![power]);
    recorder.record(Duration::from_millis(100))?;
    recorder.stop();
    let frame = recorder.frame();
}
```

The sensors are read from Linux hwmon. `frame` returns a `Frame` with column names and rows, not a pandas
DataFrame. XRT sensors are not read.

## MicroBlaze, Pmod and Grove

```python
from pynq.lib import Pmod_ADC, PynqMicroblaze

mb = PynqMicroblaze(base.iop_pmoda.mb_info, "program.bin")
mb.write(0xF000, 1)

adc = Pmod_ADC(base.PMODA)
volts = adc.read()
```

```rust
use urynq::drivers::{
    microblaze::{Microblaze, MicroblazeInfo},
    pmod::{self, Adc},
};

{
    let info = MicroblazeInfo::hierarchy("iop_pmoda");
    let mut mb = Microblaze::new(&overlay, &info, "program.bin")?;
    mb.write(0xF000, 1)?;
    mb.reset()?;
}

let adc = Adc::new(&overlay, &pmod::pmoda(), "pmod/pmod_adc.bin")?;
let volts = adc.read([true, false, false])?; // one flag for each channel
```

The programs are not part of the crate. Give the path of the `.bin` that PYNQ ships; the `PROGRAM` constant
of a driver is its file name. A Grove driver also takes a `GroveGroup` (`G1` to `G4`). A block RAM is used
by one `Microblaze` at a time, and dropping it leaves the processor as it is. Byte streams are in
`urynq::drivers::microblaze::streams` (`MbStream`). `wait_interrupt` blocks, and `clear_interrupt`
acknowledges.

## RF clocks (xrfclk)

```python
import xrfclk

xrfclk.set_ref_clks(lmk_freq=245.76, lmx_freq=491.52)
```

```rust
use urynq::rfclk::Chips;

let chips = Chips::find()?;
chips.program_dir("/usr/share/tics", 245.76, 491.52)?;
```

The register files (TICS Pro exports, named like `LMX2594_491.52.txt`) are not part of the crate; give the
directory that holds them. `Chips::program` takes register values directly, and
`urynq::rfclk::read_tics` reads one file.

## RF data converters (xrfdc)

Build with the `rfdc` feature, which needs clang.

```python
rfdc = overlay.usp_rf_data_converter_0
rate = rfdc.dac_tiles[0].PLLConfig["SampleRate"]
block = rfdc.adc_tiles[0].blocks[1]
block.NyquistZone = 2
settings = block.MixerSettings
settings["Freq"] = 100.0
block.MixerSettings = settings
```

```rust
use urynq::rfdc::Rfdc;

let rfdc: Rfdc = overlay.ip("usp_rf_data_converter_0")?;
let rate = rfdc.dac_tile(0).pll_config()?.SampleRate;
let block = rfdc.adc_tile(0).block(1);
block.set_nyquist_zone(2)?;
let mut settings = block.mixer_settings()?;
settings.Freq = 100.0;
block.set_mixer_settings(&mut settings)?;
```

A property `X` of PYNQ is a method `x()`, with `set_x()` if it can be written. Other functions keep their
names in snake case. Dictionaries are structs whose field names are those of the C driver. Thresholds are
`block.threshold(0)` or `block.threshold(1)` of an ADC block. The driver binds versions 2.3, 2.4 and 2.6
of the IP.

## Video

Video support is in `urynq::drivers::video`.

A MIPI camera (PYNQ's `MIPICamera`) is a hierarchy driver:

```rust,ignore
use urynq::drivers::video::{CameraOptions, MipiCamera, MipiMode};

let mut camera: MipiCamera = overlay.hierarchy("mipi")?;
camera.configure(MipiMode::R1280x720_60.video_mode(24), CameraOptions::default())?;
camera.start()?;
let frame = camera.read_frame()?;
camera.close()?; // the end of PYNQ's `with` block
```

| PYNQ | URYNQ |
| --- | --- |
| `configure(videomode, sensor=, bayer_phase=, wb_gains=, gamma=)` | `configure(mode, CameraOptions { .. })` |
| `reconfigure(mode)` | `reconfigure(mode, 24)` |
| `bayer_phase`, `wb_gains`, `gamma` | `bayer_phase()`, `wb_gains()`, `gamma()` and their `set_` methods |
| `auto_white_balance()` | `auto_white_balance(4, 6)` |
| `diagnostics()` | `diagnostics()`, a `CameraDiagnostics` |
| `mirror()`, `flip()`, `test_pattern()` | the same |
| `camera.sensor.awb = 'simple'` | `camera.sensor()` then `as_any_mut().downcast_mut::<Ov5640>()` and `set_awb(Awb::Simple)` |
| a `CameraSensor` subclass | implement `sensors::CameraSensor` and pass its `SensorDriver` as `CameraOptions::sensor` |
| `VideoProcessingCSC` | `VideoProcessingCsc`; `colorspace()` and `set_colorspace()` |
| `MipiRx.configure(active_lanes, timeout)` | `MipiRx::configure(2, Duration::from_secs(1))` |

As in PYNQ, the Video Processing Subsystem is only driven as a color space converter, and the OV5640 is
the only sensor. Frames are always uncached, so there is no `cacheable_frames`, and there is no
`readframe_async`. A custom sensor given in `CameraOptions::sensor` is opened on the camera's Linux I2C
bus and is not listed by `detect_sensor`.

### Xilinx HDMI 2.0 subsystem

Build with the `hdmi` feature, which needs clang. The classes of `pynq.lib.video.xilinx_hdmi` keep their
names:

```python
phy = overlay.video.phy.vid_phy_controller
rx = overlay.video.hdmi_in.frontend
tx = overlay.video.hdmi_out.frontend
rx.set_phy(phy)
tx.set_phy(phy)
tx.clocks = [dp159, idt]
rx.start()
tx.mode = rx.mode
tx.start()
```

```rust
use urynq::drivers::video::{HdmiRxSs, HdmiTxSs, VideoInFrontend, VideoOutFrontend, Vphy};

let phy: Vphy = overlay.ip("video/phy/vid_phy_controller")?;
let mut rx: HdmiRxSs = overlay.ip("video/hdmi_in/frontend")?;
let mut tx: HdmiTxSs = overlay.ip("video/hdmi_out/frontend")?;
rx.set_phy(&phy)?;
tx.set_phy(&phy)?;
tx.add_clock(move |_frequency, line_rate| dp159.set_clock(&mut iic, line_rate));
rx.start()?;
tx.set_mode(rx.mode()?)?;
tx.start()?;
```

The paths are those of your design. They fit `VideoIn::with_frontend` and `VideoOut::with_frontend`
for the pipelines.

- `Vphy` is initialized when the driver is taken, so there is no `initialize()`.
- A clock of the `clocks` list is a closure given to `add_clock`, which gets the frequency and the line
  rate.
- `HdmiMode()` and `DviMode()` are `hdmi_mode()` and `dvi_mode()`.
- Waiting for a cable or a signal stops after 60 seconds, or what `set_timeout` says, instead of waiting
  forever.
- A failed assertion of the C drivers is logged, instead of ending the process.
- As in PYNQ, the interrupt handlers only run while the driver polls (`start`, `wait_for_connect`,
  `handle_events`), and the hardware configuration is fixed to that of the ZCU104 base overlay.

### DisplayPort

`DisplayPort()` is `DrmDriver::display_port()`, and `DrmDriver(path)` is `DrmDriver::open(path)`. What
PYNQ's `libdisplayport.so` does is done in Rust, so there is no library to build. `newframe()` and
`writeframe(frame)` are `new_frame()` and `write_frame(frame)`, which blocks until the page flip; there
is no `writeframe_async`. If the display is connected to several outputs, the CRTC is that of the
connector that has the mode, where PYNQ takes that of the last connector.

## Not ported

- XRT devices: Alveo and other PCIe cards, `xclbin` files, XRT memory banks and the `streams` of an IP.
  URYNQ talks to `zocl` directly, on Zynq-7000 and Zynq UltraScale+.
- Versal. Loading, clocks and PS GPIO do not support it.
- Calling HLS IP as a function (`ip.call()`, `ip.start()`). Write the registers instead.
- `ip.register_map` objects and attributes generated from the design (`overlay.ip_name`).
- Compiling MicroBlaze C code, the Jupyter magics, and RPC to a MicroBlaze (`MicroblazeRPC`,
  `MicroblazeLibrary`). Programs must already be compiled.
- Jupyter notebooks and the `pynq` command line tool.
- PYNQ.remote (using a board over the network).
- asyncio. Waiting blocks the thread.

## Behaviour that differs

- Every IP in the block design can have a driver, including those without an AXI interface, such as stream
  FIFOs. `Overlay::find` creates a driver for each IP of a type.
- A driver gets a separate `Mmio` for each memory-mapped interface of its IP. If one interface has several
  address ranges, you choose with `mmio_at`.
- Versions are kept in full. A driver for `2.0` also covers `2.0.0`, so there is no need to list both.
- An IP can have one driver at a time. A second request fails with `Error::InUse`.
- A DMA transfer owns its buffer until it is finished, and reports errors instead of hanging, also when
  waiting on the interrupt: the engine raises it on errors as well as on completion.
- The AXI GPIO and RGB LED drivers start from the outputs that are on, instead of from 0.
- Waiting for interrupts blocks the thread.
- Loading and attaching are `unsafe`.
