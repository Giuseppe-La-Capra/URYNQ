# Use other IP

Short recipes for the other drivers. The IP names are examples: use the paths of your design. None of this
has been run on a board yet. For IP that has no driver here, see [Read and write registers](registers.md)
and [Write drivers](write-drivers.md).

## Talk to I2C devices with AXI IIC

[`AxiIic`](../api/urynq/drivers/iic/struct.AxiIic.html) is the master of the bus. It polls the controller.

```rust,ignore
use urynq::drivers::iic::AxiIic;

let mut iic: AxiIic = overlay.ip("axi_iic_0")?;
iic.send(0x50, &[0x00, 0x10], true)?; // 7-bit address; keep the bus
let mut data = [0; 4];
let count = iic.receive(0x50, &mut data, false)?;
```

Both return the number of bytes moved, which is smaller if the device stops answering part-way. A transfer
that takes more than five seconds fails.

## Route streams with an AXI4-Stream switch

```rust,ignore
use urynq::drivers::axiswitch::StreamSwitch;

let mut switch: StreamSwitch = overlay.ip("axis_switch_0")?;
switch.set_mi(&[-1, 2, 1])?; // for each output, the input it takes; -1 disables it
switch.default(); // output i takes input i
```

See [`StreamSwitch`](../api/urynq/drivers/axiswitch/struct.StreamSwitch.html).

## Record and play audio

[`AudioAdau1761`](../api/urynq/drivers/audio/struct.AudioAdau1761.html) is for boards with the ADAU1761
codec.

```rust,ignore
use urynq::drivers::audio::AudioAdau1761;

let mut audio: AudioAdau1761 = overlay.ip("audio_codec_ctrl_0")?;
audio.configure(48000, 1)?; // sample rate and /dev/i2c number
audio.select_microphone()?; // or select_line_in
audio.record(3.0)?; // seconds, at most 60
audio.save("recording.wav")?;
audio.play()?;
```

The codec is set up for 48 kHz. The processor moves every sample, so `record` and `play` block. For the
PDM microphone controller of older boards, use
[`AudioDirect`](../api/urynq/drivers/audio/struct.AudioDirect.html).

## Use the 100G Ethernet subsystem

```rust,ignore
use urynq::drivers::cmac::Cmac;

let mut cmac: Cmac = overlay.ip("cmac_usplus_0")?;
cmac.set_internal_loopback(true)?;
cmac.start()?; // fails if the receive channel does not align
println!("{} packets received", cmac.stats(true)?.rx.packets);
```

`stats(true)` takes a new snapshot of the counters. See
[`Cmac`](../api/urynq/drivers/cmac/struct.Cmac.html) for reset and register access.

## Debug the logic from Vivado with XVC

[`DebugBridge`](../api/urynq/drivers/debugbridge/struct.DebugBridge.html) runs a Xilinx Virtual Cable
server on a thread, which Vivado's hardware server connects to.

```rust,ignore
use std::net::Ipv4Addr;
use urynq::drivers::debugbridge::{DebugBridge, XvcOptions};

let mut bridge: DebugBridge = overlay.ip("debug_bridge_0")?;
let options = XvcOptions { address: Ipv4Addr::LOCALHOST.into(), ..XvcOptions::default() };
let address = bridge.start_xvc_server(&options)?;
println!("listening on {address}");
std::thread::park();
```

XVC has no authentication. The default address is all IPv4 addresses; the example listens on the board
only, for use through an SSH tunnel. Stop the server (`stop_xvc_server`), or drop the driver, before you
load another design, or the processor may halt.

## Connect to a WiFi network

[`Wifi`](../api/urynq/drivers/wifi/struct.Wifi.html) needs no overlay. It needs root, `ifup` and
`wpa_passphrase`, and writes a file to `/etc/network/interfaces.d`.

```rust,ignore
use urynq::drivers::wifi::Wifi;

let wifi = Wifi::new("wlan0")?; // or the first device whose name starts with "wl"
wifi.connect("ssid", "password", true, false)?; // connect at boot, do not force
```

`connect` returns `false` if there is already a connection and `force` is not set. It does not report
whether `ifup` succeeded.

## Read the board's power sensors

[`pmbus`](../api/urynq/pmbus/index.html) reads the Linux hwmon sensors and needs no overlay.

```rust,ignore
use std::time::Duration;
use urynq::pmbus::{get_rails, DataRecorder};

let rails = get_rails()?;
if let Some(power) = rails.get("VCCINT").and_then(|rail| rail.power.clone()) {
    println!("{:.3} W", power.value()?);

    let mut recorder = DataRecorder::new(vec![power]);
    recorder.record(Duration::from_millis(100))?;
    std::thread::sleep(Duration::from_secs(1));
    recorder.stop();
    println!("{} samples", recorder.frame().rows.len());
}
```

The names of the rails depend on the board. [`DataRecorder`](../api/urynq/pmbus/struct.DataRecorder.html)
samples in the background; `mark` separates parts of a recording.
