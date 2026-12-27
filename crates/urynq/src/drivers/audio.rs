//! Drivers for the audio controllers, as in `pynq.lib.audio`: [`AudioAdau1761`] for the ADAU1761 codec
//! and [`AudioDirect`] for the older controller with a PDM microphone.
//!
//! Sound is recorded into and played from a buffer in ordinary memory, which can be saved to and loaded
//! from WAV files. As in PYNQ, the processor moves every sample itself, so recording and playing block,
//! and wait without limit for the controller. PYNQ does this, and configures the codec over I2C, in a C
//! library whose steps are followed here.
//!
//! ```no_run
//! use urynq::{drivers::audio::AudioAdau1761, Overlay};
//!
//! // SAFETY: PYNQ has loaded this design, and nothing else is using it.
//! let overlay = unsafe { Overlay::attach("base.hwh")? };
//! let mut audio: AudioAdau1761 = overlay.ip("audio_codec_ctrl_0")?;
//! audio.configure(48000, 1)?;
//! audio.select_microphone()?;
//! audio.record(3.0)?;
//! audio.save("recording.wav")?;
//! audio.play()?;
//! # Ok::<(), urynq::Error>(())
//! ```

use std::{
    fmt,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::fd::AsRawFd,
    path::{Path, PathBuf},
    time::Instant,
};

use crate::{gpio::Gpio, Driver, Error, Ip, Reg, Result};

/// The I2C address of the ADAU1761.
const CODEC_ADDRESS: libc::c_ulong = 0x3b;
/// The ioctl of i2c-dev that sets the address of the device.
const I2C_SLAVE: libc::c_ulong = 0x0703;

/// Registers of the ADAU1761, at address `0x4000` plus these.
mod codec {
    pub(super) const CLOCK_CONTROL: u8 = 0x00;
    pub(super) const PLL_CONTROL: u8 = 0x02;
    pub(super) const RECORD_MIXER_LEFT_0: u8 = 0x0a;
    pub(super) const RECORD_MIXER_LEFT_1: u8 = 0x0b;
    pub(super) const RECORD_MIXER_RIGHT_0: u8 = 0x0c;
    pub(super) const RECORD_MIXER_RIGHT_1: u8 = 0x0d;
    pub(super) const LEFT_INPUT_VOLUME: u8 = 0x0e;
    pub(super) const RIGHT_INPUT_VOLUME: u8 = 0x0f;
    pub(super) const MICROPHONE_BIAS: u8 = 0x10;
    pub(super) const ALC_CONTROL_3: u8 = 0x14;
    pub(super) const SERIAL_PORT_0: u8 = 0x15;
    pub(super) const ADC_CONTROL: u8 = 0x19;
    pub(super) const PLAYBACK_MIXER_LEFT_0: u8 = 0x1c;
    pub(super) const PLAYBACK_MIXER_LEFT_1: u8 = 0x1d;
    pub(super) const PLAYBACK_MIXER_RIGHT_0: u8 = 0x1e;
    pub(super) const PLAYBACK_MIXER_RIGHT_1: u8 = 0x1f;
    pub(super) const HEADPHONE_LEFT_VOLUME: u8 = 0x23;
    pub(super) const HEADPHONE_RIGHT_VOLUME: u8 = 0x24;
    pub(super) const PLAYBACK_POWER: u8 = 0x29;
    pub(super) const DAC_CONTROL_0: u8 = 0x2a;
    pub(super) const SERIAL_INPUT_ROUTE: u8 = 0xf2;
    pub(super) const SERIAL_OUTPUT_ROUTE: u8 = 0xf3;
    pub(super) const DSP_ENABLE: u8 = 0xf5;
    pub(super) const DSP_RUN: u8 = 0xf6;
    pub(super) const CLOCK_ENABLE_0: u8 = 0xf9;
    pub(super) const CLOCK_ENABLE_1: u8 = 0xfa;
}

/// The I2C bus of the codec: the i2c-dev file, or a stand-in in tests. Each call is one transfer.
struct Bus<T> {
    device: T,
    path: PathBuf,
}

impl Bus<File> {
    fn open(index: u32) -> Result<Self> {
        let path = PathBuf::from(format!("/dev/i2c-{index}"));
        let fail = |source| Error::File { path: path.clone(), source };
        let device = OpenOptions::new().read(true).write(true).open(&path).map_err(fail)?;
        // SAFETY: this ioctl takes the address by value and changes only the open file.
        if unsafe { libc::ioctl(device.as_raw_fd(), I2C_SLAVE as _, CODEC_ADDRESS) } < 0 {
            return Err(fail(io::Error::last_os_error()));
        }
        Ok(Self { device, path })
    }
}

impl<T: Read + Write> Bus<T> {
    fn send(&mut self, bytes: &[u8]) -> Result<()> {
        let done = self.device.write(bytes).and_then(|n| complete(n, bytes.len()));
        done.map_err(|source| Error::Write { path: self.path.clone(), source })
    }

    fn receive(&mut self, bytes: &mut [u8]) -> Result<()> {
        let done = self.device.read(bytes).and_then(|n| complete(n, bytes.len()));
        done.map_err(|source| Error::File { path: self.path.clone(), source })
    }

    fn set(&mut self, register: u8, value: u8) -> Result<()> {
        self.send(&[0x40, register, value])
    }

    fn set_all(&mut self, settings: &[(u8, u8)]) -> Result<()> {
        settings.iter().try_for_each(|&(register, value)| self.set(register, value))
    }

    /// `config_audio_pll`: makes 1024 x 48 kHz = 49.152 MHz from a master clock of 10 MHz.
    fn configure_pll(&mut self) -> Result<()> {
        // Stop the core clock.
        self.set(codec::CLOCK_CONTROL, 0x0e)?;
        // M = 625, N = 572, R = 4, and enable the PLL.
        self.send(&[0x40, codec::PLL_CONTROL, 0x02, 0x71, 0x02, 0x3c, 0x21, 0x03])?;
        // Wait for the PLL to lock.
        let mut status = [0; 6];
        while status[5] & 0x02 == 0 {
            self.send(&[0x40, codec::PLL_CONTROL])?;
            self.receive(&mut status)?;
        }
        // Run the core from the PLL.
        self.set(codec::CLOCK_CONTROL, 0x0f)
    }

    /// `config_audio_codec`: the inputs and outputs stay muted until they are used.
    fn configure_codec(&mut self) -> Result<()> {
        use codec::*;
        self.set_all(&[
            (RECORD_MIXER_LEFT_0, 0x00),
            (RECORD_MIXER_RIGHT_0, 0x00),
            (LEFT_INPUT_VOLUME, 0xb3),
            (RIGHT_INPUT_VOLUME, 0xb3),
            (MICROPHONE_BIAS, 0x01),
            (ALC_CONTROL_3, 0x20),
            // The codec is the slave of the serial port.
            (SERIAL_PORT_0, 0x00),
            (ADC_CONTROL, 0x33),
            (PLAYBACK_MIXER_LEFT_0, 0x00),
            (PLAYBACK_MIXER_RIGHT_0, 0x00),
            (PLAYBACK_MIXER_LEFT_1, 0x00),
            (PLAYBACK_MIXER_RIGHT_1, 0x00),
            (HEADPHONE_LEFT_VOLUME, 0xe5),
            (HEADPHONE_RIGHT_VOLUME, 0xe5),
            (PLAYBACK_POWER, 0x03),
            (DAC_CONTROL_0, 0x03),
            (SERIAL_INPUT_ROUTE, 0x01),
            (SERIAL_OUTPUT_ROUTE, 0x01),
            (DSP_ENABLE, 0x01),
            (DSP_RUN, 0x01),
            (CLOCK_ENABLE_0, 0x7f),
            (CLOCK_ENABLE_1, 0x03),
        ])
    }

    fn select_line_in(&mut self) -> Result<()> {
        use codec::*;
        self.set_all(&[
            (RECORD_MIXER_LEFT_0, 0x01),
            (RECORD_MIXER_LEFT_1, 0x07),
            (RECORD_MIXER_RIGHT_0, 0x01),
            (RECORD_MIXER_RIGHT_1, 0x07),
        ])
    }

    fn select_microphone(&mut self) -> Result<()> {
        use codec::*;
        // Boost of 20 dB and volume of 21 dB on both channels.
        self.set_all(&[
            (RECORD_MIXER_LEFT_0, 0x01),
            (RECORD_MIXER_LEFT_1, 0x10),
            (LEFT_INPUT_VOLUME, 0xb3),
            (RECORD_MIXER_RIGHT_0, 0x01),
            (RECORD_MIXER_RIGHT_1, 0x10),
            (RIGHT_INPUT_VOLUME, 0xb3),
        ])
    }

    fn deselect_inputs(&mut self) -> Result<()> {
        self.set_all(&[(codec::RECORD_MIXER_LEFT_0, 0x00), (codec::RECORD_MIXER_RIGHT_0, 0x00)])
    }

    /// Connects the DACs to the headphones at `volume`, for playing.
    fn open_output(&mut self, volume: u8) -> Result<()> {
        use codec::*;
        let volume = volume << 2 | 0x3;
        self.set_all(&[
            (PLAYBACK_MIXER_LEFT_0, 0x21),
            (PLAYBACK_MIXER_RIGHT_0, 0x41),
            (HEADPHONE_LEFT_VOLUME, volume),
            (HEADPHONE_RIGHT_VOLUME, volume),
        ])
    }

    fn close_playback(&mut self) -> Result<()> {
        use codec::*;
        self.set_all(&[
            (PLAYBACK_MIXER_LEFT_0, 0x01),
            (PLAYBACK_MIXER_RIGHT_0, 0x01),
            (PLAYBACK_MIXER_LEFT_1, 0x00),
            (PLAYBACK_MIXER_RIGHT_1, 0x00),
        ])
    }

    fn mute_analog_inputs(&mut self) -> Result<()> {
        self.set_all(&[(codec::PLAYBACK_MIXER_LEFT_1, 0x00), (codec::PLAYBACK_MIXER_RIGHT_1, 0x00)])
    }

    fn close_bypass(&mut self) -> Result<()> {
        use codec::*;
        self.mute_analog_inputs()?;
        self.set_all(&[
            (PLAYBACK_MIXER_LEFT_0, 0x00),
            (PLAYBACK_MIXER_RIGHT_0, 0x00),
            (HEADPHONE_LEFT_VOLUME, 0xe5),
            (HEADPHONE_RIGHT_VOLUME, 0xe5),
        ])
    }
}

fn complete(done: usize, len: usize) -> io::Result<()> {
    if done == len {
        Ok(())
    } else {
        Err(io::Error::other(format!("only {done} of {len} bytes were transferred")))
    }
}

/// The I2S registers of the codec controller.
#[derive(Debug)]
struct I2s {
    rx_left: Reg,
    rx_right: Reg,
    tx_left: Reg,
    tx_right: Reg,
    status: Reg,
}

impl I2s {
    /// Waits for the next sample period.
    fn next(&self) {
        while self.status.read() == 0 {
            std::hint::spin_loop();
        }
        self.status.write(1);
    }

    fn record(&self, buffer: &mut [i32]) {
        for frame in buffer.chunks_exact_mut(2) {
            self.next();
            frame[0] = self.rx_left.read() as i32;
            frame[1] = self.rx_right.read() as i32;
        }
    }

    fn play(&self, buffer: &[i32]) {
        for frame in buffer.chunks_exact(2) {
            self.next();
            self.tx_left.write(frame[0] as u32);
            self.tx_right.write(frame[1] as u32);
        }
    }

    fn bypass(&self, samples: usize) {
        for _ in 0..samples {
            self.next();
            let (left, right) = (self.rx_left.read(), self.rx_right.read());
            self.tx_left.write(left);
            self.tx_right.write(right);
        }
    }
}

/// Driver for the controller of the ADAU1761 audio codec.
///
/// The codec takes I2S samples of 24 bits, each in the low bits of a word of the buffer, with the left
/// and right channels alternating. It is configured over an I2C bus of the processing system.
#[derive(Debug)]
pub struct AudioAdau1761 {
    /// The recorded or loaded samples, two for each sample period.
    pub buffer: Vec<i32>,
    /// The sample rate of the codec, set by [`AudioAdau1761::configure`] and
    /// [`AudioAdau1761::load`].
    pub sample_rate: Option<u32>,
    /// The number of sample periods to play.
    pub sample_len: usize,
    volume: u8,
    i2c_index: Option<u32>,
    i2s: I2s,
    path: String,
    _ip: Ip,
}

impl Driver for AudioAdau1761 {
    const BINDS: &'static [&'static str] = &["xilinx.com:user:audio_codec_ctrl:1.0"];

    fn new(ip: Ip) -> Result<Self> {
        let mmio = ip.mmio_at(0)?;
        let i2s = I2s {
            rx_left: mmio.reg(0x00)?,
            rx_right: mmio.reg(0x04)?,
            tx_left: mmio.reg(0x08)?,
            tx_right: mmio.reg(0x0c)?,
            status: mmio.reg(0x10)?,
        };
        Ok(Self {
            buffer: Vec::new(),
            sample_rate: None,
            sample_len: 0,
            volume: 57,
            i2c_index: None,
            i2s,
            path: ip.module().path.clone(),
            _ip: ip,
        })
    }
}

impl AudioAdau1761 {
    /// Configures the PLL and the registers of the codec over `/dev/i2c-{i2c_index}`. PYNQ's defaults
    /// are a `sample_rate` of 48000 and the bus 1.
    ///
    /// `sample_rate` says how fast the codec runs, for timing and files; it does not change the codec,
    /// which is set up for 48 kHz.
    pub fn configure(&mut self, sample_rate: u32, i2c_index: u32) -> Result<()> {
        self.sample_rate = Some(sample_rate);
        self.i2c_index = Some(i2c_index);
        let mut bus = self.bus()?;
        bus.configure_pll()?;
        bus.configure_codec()
    }

    /// The output volume, from 0 (-57 dB) to 62. It starts at 57.
    pub fn volume(&self) -> u8 {
        self.volume
    }

    /// Sets the output volume, used from the next [`AudioAdau1761::play`] or
    /// [`AudioAdau1761::bypass`]. As PYNQ, this refuses 63.
    pub fn set_volume(&mut self, volume: u8) -> Result<()> {
        if volume >= 63 {
            return Err(self.error("the volume must be from 0 to 62"));
        }
        self.volume = volume;
        Ok(())
    }

    /// Records from the line input.
    pub fn select_line_in(&mut self) -> Result<()> {
        self.bus()?.select_line_in()
    }

    /// Records from the microphone.
    pub fn select_microphone(&mut self) -> Result<()> {
        self.bus()?.select_microphone()
    }

    /// Disconnects both the line input and the microphone.
    pub fn deselect_inputs(&mut self) -> Result<()> {
        self.bus()?.deselect_inputs()
    }

    /// Records for `seconds`, at most 60, into the buffer.
    pub fn record(&mut self, seconds: f64) -> Result<()> {
        self.sample_len = self.samples(seconds)?;
        self.buffer = vec![0; self.sample_len * 2];
        self.i2s.record(&mut self.buffer);
        Ok(())
    }

    /// Plays the first [`AudioAdau1761::sample_len`] sample periods of the buffer.
    pub fn play(&mut self) -> Result<()> {
        let frames = self.sample_len.checked_mul(2).and_then(|words| self.buffer.get(..words));
        let Some(frames) = frames else {
            return Err(self.error("the buffer is shorter than sample_len"));
        };
        let mut bus = self.bus()?;
        bus.open_output(self.volume)?;
        self.i2s.play(frames);
        bus.close_playback()
    }

    /// Plays the input straight to the output for `seconds`, at most 60. Like PYNQ, this sets
    /// [`AudioAdau1761::sample_len`] but leaves the buffer.
    pub fn bypass(&mut self, seconds: f64) -> Result<()> {
        self.sample_len = self.samples(seconds)?;
        let mut bus = self.bus()?;
        bus.mute_analog_inputs()?;
        bus.open_output(self.volume)?;
        self.i2s.bypass(self.sample_len);
        bus.close_bypass()
    }

    /// Saves the buffer as a stereo WAV file of 24-bit samples.
    pub fn save(&self, file: impl AsRef<Path>) -> Result<()> {
        let rate = self.sample_rate.ok_or_else(|| self.error("there is no sample rate yet"))?;
        if self.sample_len.checked_mul(2) != Some(self.buffer.len()) {
            return Err(self.error("the buffer must have two samples for each of sample_len"));
        }
        // The highest byte of each word is padding.
        let data: Vec<u8> = self.buffer.iter().flat_map(|s| s.to_le_bytes().into_iter().take(3)).collect();
        write_wav(file.as_ref(), 2, 3, rate, &data)
    }

    /// Loads a stereo WAV file of 24-bit samples into the buffer, and takes its sample rate.
    pub fn load(&mut self, file: impl AsRef<Path>) -> Result<()> {
        let file = file.as_ref();
        let (info, data) = read_wav(file)?;
        if data.len() as u64 != u64::from(info.frames) * 6 {
            return Err(bad_file(file, "expected two channels of 24-bit samples"));
        }
        self.buffer = data.chunks_exact(3).map(|s| i32::from_le_bytes([s[0], s[1], s[2], 0])).collect();
        self.sample_rate = Some(info.sample_rate);
        self.sample_len = info.frames as usize;
        Ok(())
    }

    fn samples(&self, seconds: f64) -> Result<usize> {
        let rate = self.sample_rate.ok_or_else(|| self.error("configure the codec first"))?;
        check_duration(&self.path, seconds)?;
        Ok((seconds * f64::from(rate)).ceil() as usize)
    }

    fn bus(&self) -> Result<Bus<File>> {
        Bus::open(self.i2c_index.ok_or_else(|| self.error("configure the codec first"))?)
    }

    fn error(&self, reason: &str) -> Error {
        Error::Unsupported(format!("{}: {reason}", self.path))
    }
}

/// Registers of the direct audio controller.
mod pdm {
    pub(super) const RESET: usize = 0x00;
    pub(super) const TRANSFER_CONTROL: usize = 0x04;
    pub(super) const FIFO_CONTROL: usize = 0x08;
    pub(super) const DATA_IN: usize = 0x0c;
    pub(super) const DATA_OUT: usize = 0x10;
    pub(super) const STATUS: usize = 0x14;
    /// Status flags.
    pub(super) const TX_FIFO_FULL: u32 = 1 << 1;
    pub(super) const RX_FIFO_EMPTY: u32 = 1 << 16;
}

/// The sample rate per word of the direct audio controller.
const PDM_RATE: f64 = 192_000.0;

#[derive(Debug)]
struct Pdm {
    reset: Reg,
    transfer: Reg,
    fifo: Reg,
    data_in: Reg,
    data_out: Reg,
    status: Reg,
}

impl Pdm {
    fn restart(&self, transfer: u32) {
        self.reset.write(0x01);
        self.reset.write(0x00);
        self.fifo.write(0xc000_0000);
        self.fifo.write(0);
        self.transfer.write(0);
        self.transfer.write(transfer);
    }

    fn wait_clear(&self, flag: u32) {
        while self.status.read() & flag != 0 {
            std::hint::spin_loop();
        }
    }

    fn record(&self, buffer: &mut [u32]) {
        self.restart(0x05);
        for word in buffer {
            self.wait_clear(pdm::RX_FIFO_EMPTY);
            self.fifo.write(0x02);
            self.fifo.write(0);
            *word = self.data_out.read();
        }
        self.transfer.write(0x02);
    }

    fn play(&self, buffer: &[u32]) {
        self.restart(0x09);
        for &word in buffer {
            self.wait_clear(pdm::TX_FIFO_FULL);
            self.data_in.write(word);
            self.fifo.write(0x01);
            self.fifo.write(0);
        }
        self.transfer.write(0);
    }
}

/// Driver for the audio controller with a mono PDM microphone and output, such as on the PYNQ-Z1.
///
/// Passing the input straight to the output is selected with a PS GPIO pin, which
/// [`AudioDirect::set_path_select`] gives to the driver.
#[derive(Debug)]
pub struct AudioDirect {
    /// The recorded or loaded words, each holding 16 bits of pulse density modulation.
    pub buffer: Vec<u32>,
    /// The number of words per second of the buffer.
    pub sample_rate: f64,
    /// The number of words that were recorded or loaded.
    pub sample_len: usize,
    path_select: Option<Gpio>,
    pdm: Pdm,
    path: String,
    _ip: Ip,
}

impl Driver for AudioDirect {
    const BINDS: &'static [&'static str] = &["xilinx.com:user:audio_direct:1.1"];

    fn new(ip: Ip) -> Result<Self> {
        let mmio = ip.mmio_at(0)?;
        let pdm = Pdm {
            reset: mmio.reg(pdm::RESET)?,
            transfer: mmio.reg(pdm::TRANSFER_CONTROL)?,
            fifo: mmio.reg(pdm::FIFO_CONTROL)?,
            data_in: mmio.reg(pdm::DATA_IN)?,
            data_out: mmio.reg(pdm::DATA_OUT)?,
            status: mmio.reg(pdm::STATUS)?,
        };
        Ok(Self {
            buffer: Vec::new(),
            sample_rate: 0.0,
            sample_len: 0,
            path_select: None,
            pdm,
            path: ip.module().path.clone(),
            _ip: ip,
        })
    }
}

impl AudioDirect {
    /// Takes the output GPIO pin that selects the audio path.
    pub fn set_path_select(&mut self, gpio: Gpio) {
        self.path_select = Some(gpio);
    }

    /// Records for `seconds`, at most 60, into the buffer, and measures the sample rate.
    pub fn record(&mut self, seconds: f64) -> Result<()> {
        check_duration(&self.path, seconds)?;
        let len = (seconds * PDM_RATE).ceil() as usize;
        self.buffer = vec![0; len];
        let start = Instant::now();
        self.pdm.record(&mut self.buffer);
        self.sample_rate = len as f64 / start.elapsed().as_secs_f64();
        self.sample_len = len;
        Ok(())
    }

    /// Plays the buffer.
    pub fn play(&mut self) {
        self.pdm.play(&self.buffer);
    }

    /// Passes the input straight to the output.
    pub fn bypass_start(&mut self) -> Result<()> {
        self.select(true)
    }

    /// Stops passing the input to the output.
    pub fn bypass_stop(&mut self) -> Result<()> {
        self.select(false)
    }

    /// Saves the buffer as a mono WAV file of 16-bit words, which PYNQ calls `pdm`.
    pub fn save(&self, file: impl AsRef<Path>) -> Result<()> {
        let rate = self.sample_rate.round();
        if !(1.0..=f64::from(u32::MAX)).contains(&rate) {
            return Err(Error::Unsupported(format!("{}: there is no sample rate yet", self.path)));
        }
        let data: Vec<u8> = self.buffer.iter().flat_map(|&word| (word as u16).to_le_bytes()).collect();
        write_wav(file.as_ref(), 1, 2, rate as u32, &data)
    }

    /// Loads a file saved by [`AudioDirect::save`] into the buffer, and takes its sample rate.
    pub fn load(&mut self, file: impl AsRef<Path>) -> Result<()> {
        let file = file.as_ref();
        let (info, data) = read_wav(file)?;
        if data.len() % 2 != 0 {
            return Err(bad_file(file, "expected 16-bit words"));
        }
        self.buffer = data.chunks_exact(2).map(|w| u32::from(u16::from_le_bytes([w[0], w[1]]))).collect();
        self.sample_rate = f64::from(info.sample_rate);
        self.sample_len = info.frames as usize;
        Ok(())
    }

    fn select(&mut self, bypass: bool) -> Result<()> {
        match &self.path_select {
            Some(gpio) => gpio.write(bypass),
            None => Err(Error::Unsupported(format!("{}: no audio path select GPIO", self.path))),
        }
    }
}

fn check_duration(path: &str, seconds: f64) -> Result<()> {
    if seconds > 0.0 && seconds <= 60.0 {
        return Ok(());
    }
    Err(Error::Unsupported(format!("{path}: the time must be more than 0 and at most 60 seconds")))
}

/// The format of a WAV file, as PYNQ's `info` prints it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WavInfo {
    /// The file.
    pub file: PathBuf,
    /// The number of channels.
    pub channels: u16,
    /// The number of bytes of a sample.
    pub sample_width: u16,
    /// Sample periods per second.
    pub sample_rate: u32,
    /// The number of sample periods.
    pub frames: u32,
}

impl fmt::Display for WavInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "File name:          {}", self.file.display())?;
        writeln!(f, "Number of channels: {}", self.channels)?;
        writeln!(f, "Sample width:       {}", self.sample_width)?;
        writeln!(f, "Sample rate:        {}", self.sample_rate)?;
        writeln!(f, "Number of frames:   {}", self.frames)?;
        // Only uncompressed files can be read.
        writeln!(f, "Compression type:   NONE")?;
        write!(f, "Compression name:   not compressed")
    }
}

/// Reads the format of a PCM WAV file.
pub fn wav_info(file: impl AsRef<Path>) -> Result<WavInfo> {
    read_wav(file.as_ref()).map(|(info, _)| info)
}

fn bad_file(file: &Path, reason: &str) -> Error {
    let source = io::Error::new(io::ErrorKind::InvalidData, reason.to_owned());
    Error::File { path: file.to_owned(), source }
}

/// Reads the format and the samples of a PCM WAV file.
fn read_wav(file: &Path) -> Result<(WavInfo, Vec<u8>)> {
    let bytes = fs::read(file).map_err(|source| Error::File { path: file.to_owned(), source })?;
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(bad_file(file, "not a WAV file"));
    }
    let mut rest = &bytes[12..];
    let mut format = None;
    while rest.len() >= 8 {
        let size = u32::from_le_bytes([rest[4], rest[5], rest[6], rest[7]]) as usize;
        let chunk = &rest[8..];
        let body = &chunk[..size.min(chunk.len())];
        match &rest[..4] {
            b"fmt " if body.len() >= 16 => {
                let half = |i: usize| u16::from_le_bytes([body[i], body[i + 1]]);
                // PCM, or PCM in the extensible form.
                let extensible = half(0) == 0xfffe && body.len() >= 26 && half(24) == 1;
                if half(0) != 1 && !extensible {
                    return Err(bad_file(file, "the samples are not PCM"));
                }
                let rate = u32::from_le_bytes([body[4], body[5], body[6], body[7]]);
                format = Some((half(2), half(14).div_ceil(8), rate));
            }
            b"data" => {
                let Some((channels, sample_width, sample_rate)) = format else { break };
                let frame = usize::from(channels) * usize::from(sample_width);
                if frame == 0 {
                    return Err(bad_file(file, "no channels or no bits in a sample"));
                }
                let frames = (size / frame) as u32;
                let data = body[..body.len().min(frames as usize * frame)].to_vec();
                let info = WavInfo { file: file.to_owned(), channels, sample_width, sample_rate, frames };
                return Ok((info, data));
            }
            _ => {}
        }
        // Chunks start at even positions.
        rest = chunk.get(size.saturating_add(size % 2)..).unwrap_or_default();
    }
    Err(bad_file(file, "the format or the data is missing"))
}

fn write_wav(file: &Path, channels: u16, sample_width: u16, rate: u32, data: &[u8]) -> Result<()> {
    let size = u32::try_from(data.len()).ok().filter(|&n| n <= u32::MAX - 36);
    let size = size.ok_or_else(|| bad_file(file, "too many samples for a WAV file"))?;
    let frame = channels * sample_width;
    let mut bytes = Vec::with_capacity(data.len() + 44);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + size).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    for half in [1, channels] {
        bytes.extend_from_slice(&half.to_le_bytes());
    }
    bytes.extend_from_slice(&rate.to_le_bytes());
    bytes.extend_from_slice(&rate.wrapping_mul(u32::from(frame)).to_le_bytes());
    for half in [frame, sample_width * 8] {
        bytes.extend_from_slice(&half.to_le_bytes());
    }
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&size.to_le_bytes());
    bytes.extend_from_slice(data);
    fs::write(file, bytes).map_err(|source| Error::Write { path: file.to_owned(), source })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Design, Overlay};

    const DESIGN: &str = r#"<?xml version="1.0"?>
<EDKSYSTEM>
  <SYSTEMINFO NAME="demo" DEVICE="xc7z020" BOARD="none"/>
  <MODULES>
    <MODULE FULLNAME="/ps" INSTANCE="ps" MODTYPE="processing_system7" VLNV="xilinx.com:ip:processing_system7:5.5">
      <MEMORYMAP>
        <MEMRANGE INSTANCE="codec" MEMTYPE="REGISTER" BASEVALUE="0x43C00000" HIGHVALUE="0x43C0FFFF"
                  MASTERBUSINTERFACE="M_AXI_GP0" SLAVEBUSINTERFACE="S_AXI"/>
        <MEMRANGE INSTANCE="pdm" MEMTYPE="REGISTER" BASEVALUE="0x43C10000" HIGHVALUE="0x43C1FFFF"
                  MASTERBUSINTERFACE="M_AXI_GP0" SLAVEBUSINTERFACE="S_AXI"/>
      </MEMORYMAP>
    </MODULE>
    <MODULE FULLNAME="/codec" INSTANCE="codec" VLNV="xilinx.com:user:audio_codec_ctrl:1.0"/>
    <MODULE FULLNAME="/pdm" INSTANCE="pdm" VLNV="xilinx.com:user:audio_direct:1.1"/>
  </MODULES>
</EDKSYSTEM>"#;

    fn overlay() -> Overlay {
        Overlay::simulated(DESIGN.parse::<Design>().unwrap())
    }

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("urynq-{}-{name}", std::process::id()))
    }

    /// Records what is written, and says that the PLL is locked.
    #[derive(Default)]
    struct Codec(Vec<Vec<u8>>);

    impl Read for Codec {
        fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
            bytes.fill(0x02);
            Ok(bytes.len())
        }
    }

    impl Write for Codec {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.push(bytes.to_vec());
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn configures_the_codec_over_i2c() {
        let mut bus = Bus { device: Codec::default(), path: "codec".into() };
        bus.configure_pll().unwrap();
        bus.configure_codec().unwrap();
        let sent = &bus.device.0;
        assert_eq!(sent[0], [0x40, 0x00, 0x0e]);
        assert_eq!(sent[1], [0x40, 0x02, 0x02, 0x71, 0x02, 0x3c, 0x21, 0x03]);
        assert_eq!(sent[2], [0x40, 0x02]);
        assert_eq!(sent[3], [0x40, 0x00, 0x0f]);
        assert_eq!((sent.len(), sent.last().unwrap().as_slice()), (26, &[0x40, 0xfa, 0x03][..]));
        bus.open_output(57).unwrap();
        assert_eq!(bus.device.0.last().unwrap(), &[0x40, 0x24, 0xe7]);
    }

    #[test]
    fn codec_records_saves_and_loads() {
        let overlay = overlay();
        let mut audio: AudioAdau1761 = overlay.ip("codec").unwrap();
        assert!(audio.record(1.0).is_err());
        assert!(audio.set_volume(63).is_err());
        audio.sample_rate = Some(1000);
        audio.i2s.status.write(1);
        audio.i2s.rx_left.write(0x0012_3456);
        audio.i2s.rx_right.write(0x00ff_fffe);
        assert!(audio.record(61.0).is_err());
        audio.record(0.0025).unwrap();
        assert_eq!(audio.buffer, [0x12_3456, 0xff_fffe].repeat(3));

        let file = temp("codec.wav");
        audio.save(&file).unwrap();
        let recorded = std::mem::take(&mut audio.buffer);
        audio.load(&file).unwrap();
        assert_eq!((audio.buffer.as_slice(), audio.sample_len), (recorded.as_slice(), 3));
        let info = wav_info(&file).unwrap();
        assert_eq!((info.channels, info.sample_width, info.sample_rate, info.frames), (2, 3, 1000, 3));
        fs::remove_file(&file).unwrap();
    }

    #[test]
    fn direct_controller_plays_and_keeps_16_bits() {
        let overlay = overlay();
        let mut audio: AudioDirect = overlay.ip("pdm").unwrap();
        assert!(audio.bypass_start().is_err());
        audio.pdm.data_out.write(0x1_abcd);
        audio.record(0.000_01).unwrap();
        assert_eq!(audio.buffer, [0x1_abcd; 2]);
        audio.play();
        assert_eq!(audio.pdm.data_in.read(), 0x1_abcd);

        audio.sample_rate = 192_000.4;
        let file = temp("direct.pdm");
        audio.save(&file).unwrap();
        audio.load(&file).unwrap();
        assert_eq!((audio.buffer.as_slice(), audio.sample_rate), (&[0xabcd_u32; 2][..], 192_000.0));
        assert!(wav_info(temp("missing.wav")).is_err());
        fs::remove_file(&file).unwrap();
    }
}
