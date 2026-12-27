//! The Xilinx HDMI 2.0 subsystem, as in `pynq.lib.video.xilinx_hdmi`, with the `hdmi` feature.
//!
//! Like PYNQ, this wraps AMD's C drivers through PYNQ's `hdmi_functions.c`. A [`Vphy`] is the
//! transceiver, which [`HdmiRxSs`] and [`HdmiTxSs`] are attached to with `set_phy`. Interrupts are not
//! used: as in PYNQ, the handlers of the drivers run when they are polled.
//!
//! PYNQ's library is built for one hardware configuration, that of the ZCU104 base overlay (GTHE4
//! transceivers, two pixels per clock, 8 bits per component, no HDCP), whatever the design says. So
//! is this.
//!
//! ```no_run
//! use urynq::drivers::video::{HdmiRxSs, HdmiTxSs, VideoInFrontend, VideoOutFrontend, Vphy};
//! # fn example(overlay: urynq::Overlay) -> urynq::Result<()> {
//! let phy: Vphy = overlay.ip("video/phy/vid_phy_controller")?;
//! let mut rx: HdmiRxSs = overlay.ip("video/hdmi_in/frontend")?;
//! let mut tx: HdmiTxSs = overlay.ip("video/hdmi_out/frontend")?;
//! rx.set_phy(&phy)?;
//! tx.set_phy(&phy)?;
//! rx.start()?;
//! tx.set_mode(rx.mode()?)?;
//! tx.start()?;
//! # Ok(()) }
//! ```

use std::{
    ffi::{c_char, c_int, c_uint, c_ulong, c_void, CStr},
    fmt,
    ptr::NonNull,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use super::{VideoInFrontend, VideoMode, VideoOutFrontend};
use crate::{Driver, Error, Ip, Mmio, Result};

extern "C" {
    static urynq_hdmi_sizes: [c_ulong; 4];
    fn urynq_hdmi_detach_rx(phy: *mut c_void);
    fn urynq_hdmi_detach_tx(phy: *mut c_void);

    fn HdmiPhy_new(base: c_ulong) -> *mut c_void;
    fn HdmiPhy_free(handle: *mut c_void);
    fn HdmiPhy_report(handle: *mut c_void);

    fn HdmiRx_new(base: c_ulong, phy: *mut c_void) -> *mut c_void;
    fn HdmiRx_free(handle: *mut c_void);
    fn HdmiRx_handle_events(handle: *mut c_void);
    fn HdmiRx_connected(handle: *mut c_void) -> c_int;
    fn HdmiRx_ready(handle: *mut c_void) -> c_int;
    fn HdmiRx_hsize(handle: *mut c_void) -> c_int;
    fn HdmiRx_vsize(handle: *mut c_void) -> c_int;
    fn HdmiRx_fps(handle: *mut c_void) -> c_int;
    fn HdmiRx_report(handle: *mut c_void);
    fn HdmiRx_load_edid(handle: *mut c_void, data: *mut u8, length: c_uint);
    fn HdmiRx_set_hpd(handle: *mut c_void, value: c_uint);

    fn HdmiTx_new(base: c_ulong, phy: *mut c_void) -> *mut c_void;
    fn HdmiTx_free(handle: *mut c_void);
    fn HdmiTx_handle_events(handle: *mut c_void);
    fn HdmiTx_connected(handle: *mut c_void) -> c_int;
    fn HdmiTx_ready(handle: *mut c_void) -> c_int;
    fn HdmiTx_set_format(handle: *mut c_void, hsize: c_int, vsize: c_int, fps: c_int) -> c_int;
    fn HdmiTx_line_rate(handle: *mut c_void) -> u64;
    fn HdmiTx_start(handle: *mut c_void) -> c_int;
    fn HdmiTx_stop(handle: *mut c_void);
    fn HdmiTx_report(handle: *mut c_void);
    fn HdmiTx_read_edid(handle: *mut c_void, data: *mut u8) -> c_int;
    fn HdmiTx_dvi_mode(handle: *mut c_void);
    fn HdmiTx_hdmi_mode(handle: *mut c_void);
}

/// Called by the C drivers when an assertion fails.
#[no_mangle]
extern "C" fn urynq_hdmi_assertion(file: *const c_char, line: c_int) {
    // SAFETY: the drivers pass `__FILE__`.
    let file = unsafe { CStr::from_ptr(file) }.to_string_lossy();
    log::error!(target: "urynq::hdmi", "assertion failed at {file}:{line}");
}

/// How long to wait for a cable or a stable signal unless told otherwise. PYNQ waits forever.
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(60);

/// The C drivers keep global state, and the PHY calls into both subsystems, so all calls take turns.
static DRIVER: Mutex<()> = Mutex::new(());

fn lock() -> MutexGuard<'static, ()> {
    DRIVER.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The base address of the registers, which the drivers reach up to `len` bytes of.
fn base(registers: &Mmio, ip: &Ip, len: usize) -> Result<c_ulong> {
    if registers.len() < len {
        return Err(Error::Unsupported(format!(
            "{}: {:#x} bytes of registers, but the driver needs {len:#x}",
            ip.module().path,
            registers.len()
        )));
    }
    // SAFETY: a constant array in the glue.
    let sizes = unsafe { urynq_hdmi_sizes };
    if sizes.iter().any(|&size| size as usize != size_of::<usize>()) {
        return Err(Error::Unsupported(format!("C addresses of {sizes:?} bytes")));
    }
    Ok(registers.reg(0)?.as_ptr() as c_ulong)
}

fn init_failed(ip: &Ip) -> Error {
    Error::Peripheral(format!("{}: the HDMI driver could not initialize", ip.module().path))
}

/// Polls `done`, which also handles events, until it returns true.
fn poll(deadline: Instant, what: &str, mut done: impl FnMut() -> bool) -> Result<()> {
    // The lock is released between polls.
    while !done() {
        if Instant::now() >= deadline {
            return Err(Error::Peripheral(format!("HDMI: timed out waiting for {what}")));
        }
        std::thread::yield_now();
    }
    Ok(())
}

/// The PHY handle of the C code, shared with the subsystems attached to it.
#[derive(Debug)]
struct Phy {
    handle: NonNull<c_void>,
    _registers: Mmio,
    _ip: Ip,
}

// SAFETY: the handle is only used while `DRIVER` is locked.
unsafe impl Send for Phy {}
unsafe impl Sync for Phy {}

impl Drop for Phy {
    fn drop(&mut self) {
        let _lock = lock();
        // SAFETY: the subsystems that point to it hold an `Arc` to this, so none is left.
        unsafe { HdmiPhy_free(self.handle.as_ptr()) }
    }
}

/// The HDMI PHY, `vid_phy_controller` 2.2. Taking the driver initializes it, as PYNQ's
/// `initialize`.
#[derive(Debug)]
pub struct Vphy(Arc<Phy>);

impl Driver for Vphy {
    const BINDS: &'static [&'static str] = &["xilinx.com:ip:vid_phy_controller:2.2"];

    fn new(ip: Ip) -> Result<Self> {
        let registers = ip.mmio_at(0)?;
        let base = base(&registers, &ip, 0x1000)?;
        let _lock = lock();
        // SAFETY: `registers` maps the IP and is kept as long as the handle.
        let handle = NonNull::new(unsafe { HdmiPhy_new(base) }).ok_or_else(|| init_failed(&ip))?;
        Ok(Self(Arc::new(Phy { handle, _registers: registers, _ip: ip })))
    }
}

impl Vphy {
    /// Writes the status of the PHY to standard output.
    pub fn report(&self) {
        let _lock = lock();
        // SAFETY: a valid handle.
        unsafe { HdmiPhy_report(self.0.handle.as_ptr()) }
    }
}

/// A subsystem handle of the C code, and the PHY it points to.
#[derive(Debug)]
struct Attached {
    handle: NonNull<c_void>,
    phy: Arc<Phy>,
    detach: unsafe extern "C" fn(*mut c_void),
    free: unsafe extern "C" fn(*mut c_void),
}

// SAFETY: the handle is only used while `DRIVER` is locked.
unsafe impl Send for Attached {}
unsafe impl Sync for Attached {}

impl Attached {
    /// Runs `f` on the handle, with the drivers locked.
    fn with<T>(&self, f: impl FnOnce(*mut c_void) -> T) -> T {
        let _lock = lock();
        f(self.handle.as_ptr())
    }
}

impl Drop for Attached {
    fn drop(&mut self) {
        let _lock = lock();
        // SAFETY: the PHY stops calling back into the handle before it is freed.
        unsafe {
            (self.detach)(self.phy.handle.as_ptr());
            (self.free)(self.handle.as_ptr());
        }
    }
}

fn no_phy() -> Error {
    Error::Unsupported("an HDMI subsystem without a PHY: call set_phy first".into())
}

/// The HDMI transmit subsystem, `v_hdmi_tx_ss` 3.1 and 3.2.
pub struct HdmiTxSs {
    // Dropped first: the C handle uses the registers.
    attached: Option<Attached>,
    registers: Mmio,
    mode: Option<VideoMode>,
    clocks: Vec<Clock>,
    timeout: Duration,
    ip: Ip,
}

/// Sets an external clock to a frequency, for a line rate.
type Clock = Box<dyn FnMut(u64, u64) -> Result<()> + Send>;

impl fmt::Debug for HdmiTxSs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HdmiTxSs").field("path", &self.ip.module().path).finish_non_exhaustive()
    }
}

impl Driver for HdmiTxSs {
    const BINDS: &'static [&'static str] =
        &["xilinx.com:ip:v_hdmi_tx_ss:3.1", "xilinx.com:ip:v_hdmi_tx_ss:3.2"];

    fn new(ip: Ip) -> Result<Self> {
        let registers = ip.mmio_at(0)?;
        Ok(Self { attached: None, registers, mode: None, clocks: Vec::new(), timeout: DEFAULT_TIMEOUT, ip })
    }
}

impl HdmiTxSs {
    /// Attaches the PHY, which the subsystem needs to operate, and initializes the subsystem.
    pub fn set_phy(&mut self, phy: &Vphy) -> Result<()> {
        // The video timing controller is at 0x10000.
        let base = base(&self.registers, &self.ip, 0x20000)?;
        self.attached = None;
        let _lock = lock();
        // SAFETY: the registers and the PHY are kept as long as the handle.
        let handle = unsafe { HdmiTx_new(base, phy.0.handle.as_ptr()) };
        let handle = NonNull::new(handle).ok_or_else(|| init_failed(&self.ip))?;
        self.attached =
            Some(Attached { handle, phy: phy.0.clone(), detach: urynq_hdmi_detach_tx, free: HdmiTx_free });
        Ok(())
    }

    /// Adds a clock to be set on every [`VideoOutFrontend::start`], as PYNQ's `clocks` list. It is
    /// given the reference clock frequency and the line rate, both in Hz, as the `set_clock` methods
    /// of [`Dp159`](super::Dp159), [`Idt8t49n24`](super::Idt8t49n24) and
    /// [`Si5324c`](super::Si5324c) take them.
    pub fn add_clock(&mut self, clock: impl FnMut(u64, u64) -> Result<()> + Send + 'static) {
        self.clocks.push(Box::new(clock));
    }

    /// Sets how long [`VideoOutFrontend::start`] and [`HdmiTxSs::wait_for_connect`] wait. The
    /// default is 60 seconds.
    pub fn set_timeout(&mut self, timeout: Duration) {
        self.timeout = timeout;
    }

    fn attached(&self) -> Result<&Attached> {
        self.attached.as_ref().ok_or_else(no_phy)
    }

    /// Runs the interrupt handlers of the PHY and the transmitter.
    pub fn handle_events(&mut self) -> Result<()> {
        // SAFETY: a valid handle.
        self.attached()?.with(|tx| unsafe { HdmiTx_handle_events(tx) });
        Ok(())
    }

    /// Waits for a cable to be connected to the transmitter port.
    pub fn wait_for_connect(&mut self) -> Result<()> {
        wait_connected(self.attached()?, Instant::now() + self.timeout)
    }

    /// The first 256 bytes of the EDID of the attached monitor.
    pub fn read_edid(&mut self) -> Result<[u8; 256]> {
        let attached = self.attached()?;
        let mut data = [0; 256];
        // SAFETY: a valid handle, and the driver writes 256 bytes.
        let (connected, failed) = attached.with(|tx| unsafe {
            if HdmiTx_connected(tx) == 0 {
                HdmiTx_handle_events(tx);
            }
            let connected = HdmiTx_connected(tx) != 0;
            (connected, connected && HdmiTx_read_edid(tx, data.as_mut_ptr()) != 0)
        });
        match (connected, failed) {
            (false, _) => Err(Error::Peripheral("monitor not detected: use wait_for_connect".into())),
            (true, true) => Err(Error::Peripheral("could not read the EDID".into())),
            (true, false) => Ok(data),
        }
    }

    /// Outputs using HDMI framing, PYNQ's `HdmiMode`.
    pub fn hdmi_mode(&mut self) -> Result<()> {
        // SAFETY: a valid handle.
        self.attached()?.with(|tx| unsafe { HdmiTx_hdmi_mode(tx) });
        Ok(())
    }

    /// Outputs using DVI framing, PYNQ's `DviMode`.
    pub fn dvi_mode(&mut self) -> Result<()> {
        // SAFETY: a valid handle.
        self.attached()?.with(|tx| unsafe { HdmiTx_dvi_mode(tx) });
        Ok(())
    }

    /// Writes the status of the transmitter to standard output.
    pub fn report(&self) -> Result<()> {
        // SAFETY: a valid handle.
        self.attached()?.with(|tx| unsafe { HdmiTx_report(tx) });
        Ok(())
    }
}

fn wait_connected(attached: &Attached, deadline: Instant) -> Result<()> {
    poll(deadline, "a monitor", || {
        // SAFETY: a valid handle.
        attached.with(|tx| unsafe {
            let connected = HdmiTx_connected(tx) != 0;
            if !connected {
                HdmiTx_handle_events(tx);
            }
            connected
        })
    })
}

impl VideoOutFrontend for HdmiTxSs {
    /// Waits for a monitor, sets up the clocks for the mode and blocks until the stream has restarted.
    fn start(&mut self) -> Result<()> {
        let deadline = Instant::now() + self.timeout;
        let attached = self.attached.as_ref().ok_or_else(no_phy)?;
        let mode = self.mode.ok_or_else(|| {
            Error::Unsupported("starting an HDMI output before its mode has been set".into())
        })?;
        wait_connected(attached, deadline)?;
        let int = |value: u32| c_int::try_from(value).unwrap_or(0);
        // SAFETY: a valid handle.
        let frequency = attached
            .with(|tx| unsafe { HdmiTx_set_format(tx, int(mode.width), int(mode.height), int(mode.fps)) });
        let frequency = match frequency {
            -1 => return Err(Error::Unsupported(format!("{mode}: resolution not supported"))),
            -2 => return Err(Error::Clock("could not set the PHY clock".into())),
            0 => return Err(Error::Unsupported("the display does not support HDMI 2.0".into())),
            frequency => frequency as u32,
        };
        for clock in &mut self.clocks {
            // SAFETY: a valid handle.
            let line_rate = attached.with(|tx| unsafe { HdmiTx_line_rate(tx) });
            clock(frequency.into(), line_rate)?;
        }
        // SAFETY: a valid handle.
        attached.with(|tx| unsafe { HdmiTx_start(tx) });
        // The stream has to go down as well as up, or there are not enough events to restart the
        // output when the resolution changes.
        for up in [false, true] {
            poll(deadline, if up { "the stream to start" } else { "the stream to stop" }, || {
                // SAFETY: a valid handle.
                attached.with(|tx| unsafe {
                    let done = (HdmiTx_ready(tx) != 0) == up;
                    if !done {
                        HdmiTx_handle_events(tx);
                    }
                    done
                })
            })?;
        }
        Ok(())
    }

    fn stop(&mut self) -> Result<()> {
        // SAFETY: a valid handle.
        self.attached()?.with(|tx| unsafe { HdmiTx_stop(tx) });
        Ok(())
    }

    fn mode(&mut self) -> Result<VideoMode> {
        self.mode.ok_or_else(|| Error::Unsupported("an HDMI output whose mode has not been set".into()))
    }

    /// Selects the mode that the next [`VideoOutFrontend::start`] uses.
    fn set_mode(&mut self, mode: VideoMode) -> Result<()> {
        self.mode = Some(mode);
        Ok(())
    }
}

/// The HDMI receive subsystem, `v_hdmi_rx_ss` 3.1 and 3.2.
pub struct HdmiRxSs {
    // Dropped first: the C handle uses the registers.
    attached: Option<Attached>,
    registers: Mmio,
    timeout: Duration,
    ip: Ip,
}

impl fmt::Debug for HdmiRxSs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HdmiRxSs").field("path", &self.ip.module().path).finish_non_exhaustive()
    }
}

impl Driver for HdmiRxSs {
    const BINDS: &'static [&'static str] =
        &["xilinx.com:ip:v_hdmi_rx_ss:3.1", "xilinx.com:ip:v_hdmi_rx_ss:3.2"];

    fn new(ip: Ip) -> Result<Self> {
        let registers = ip.mmio_at(0)?;
        Ok(Self { attached: None, registers, timeout: DEFAULT_TIMEOUT, ip })
    }
}

impl HdmiRxSs {
    /// Attaches the PHY, which the subsystem needs to operate, and initializes the subsystem with
    /// PYNQ's default EDID and hot plug detect low.
    pub fn set_phy(&mut self, phy: &Vphy) -> Result<()> {
        let base = base(&self.registers, &self.ip, 0x10000)?;
        self.attached = None;
        let _lock = lock();
        // SAFETY: the registers and the PHY are kept as long as the handle.
        let handle = unsafe { HdmiRx_new(base, phy.0.handle.as_ptr()) };
        let handle = NonNull::new(handle).ok_or_else(|| init_failed(&self.ip))?;
        self.attached =
            Some(Attached { handle, phy: phy.0.clone(), detach: urynq_hdmi_detach_rx, free: HdmiRx_free });
        Ok(())
    }

    /// Sets how long [`VideoInFrontend::start`] waits for a signal. The default is 60 seconds.
    pub fn set_timeout(&mut self, timeout: Duration) {
        self.timeout = timeout;
    }

    fn attached(&self) -> Result<&Attached> {
        self.attached.as_ref().ok_or_else(no_phy)
    }

    /// Writes the status of the receiver to standard output.
    pub fn report(&self) -> Result<()> {
        // SAFETY: a valid handle.
        self.attached()?.with(|rx| unsafe { HdmiRx_report(rx) });
        Ok(())
    }

    /// Configures the EDID that the receiver shows, of at most 256 bytes. Toggle hot plug detect
    /// afterwards so that the source reads it.
    pub fn load_edid(&mut self, data: &[u8]) -> Result<()> {
        let mut buffer = [0; 256];
        let part = buffer
            .get_mut(..data.len())
            .ok_or_else(|| Error::Unsupported("an EDID of more than 256 bytes".into()))?;
        part.copy_from_slice(data);
        let length = data.len() as c_uint;
        // SAFETY: a valid handle and `length` bytes of data.
        self.attached()?.with(|rx| unsafe { HdmiRx_load_edid(rx, buffer.as_mut_ptr(), length) });
        Ok(())
    }

    /// Sets hot plug detect: true advertises a monitor to the source, false a disconnected cable.
    pub fn set_hpd(&mut self, value: bool) -> Result<()> {
        // SAFETY: a valid handle.
        self.attached()?.with(|rx| unsafe { HdmiRx_set_hpd(rx, value.into()) });
        Ok(())
    }
}

impl VideoInFrontend for HdmiRxSs {
    /// Raises hot plug detect and blocks until the signal is stable.
    fn start(&mut self) -> Result<()> {
        let deadline = Instant::now() + self.timeout;
        self.set_hpd(true)?;
        let attached = self.attached()?;
        for (what, test) in [
            ("a source", HdmiRx_connected as unsafe extern "C" fn(*mut c_void) -> c_int),
            ("a stable signal", HdmiRx_ready),
        ] {
            poll(deadline, what, || {
                // SAFETY: a valid handle.
                attached.with(|rx| unsafe {
                    let done = test(rx) != 0;
                    if !done {
                        HdmiRx_handle_events(rx);
                    }
                    done
                })
            })?;
        }
        Ok(())
    }

    /// Does nothing, as in PYNQ.
    fn stop(&mut self) -> Result<()> {
        Ok(())
    }

    fn mode(&mut self) -> Result<VideoMode> {
        let not_ready = || Error::Unsupported("the mode of an HDMI input that is not ready".into());
        let attached = self.attached.as_ref().ok_or_else(not_ready)?;
        // SAFETY: a valid handle.
        let (ready, width, height, fps) = attached.with(|rx| unsafe {
            (HdmiRx_ready(rx) != 0, HdmiRx_hsize(rx), HdmiRx_vsize(rx), HdmiRx_fps(rx))
        });
        if !ready {
            return Err(not_ready());
        }
        Ok(VideoMode::new(width as u32, height as u32, 24).with_fps(fps as u32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Design, Overlay};

    /// A PHY and the two subsystems, with the address ranges of PYNQ's configuration.
    fn design() -> Design {
        let ip = |name: &str, vlnv: &str| {
            format!(r#"<MODULE FULLNAME="/{name}" INSTANCE="{name}" VLNV="xilinx.com:ip:{vlnv}"/>"#)
        };
        let range = |name: &str, base: u32, high: u32| {
            format!(
                r#"<MEMRANGE INSTANCE="{name}" MEMTYPE="REGISTER" BASEVALUE="{base:#x}"
                HIGHVALUE="{high:#x}" MASTERBUSINTERFACE="M" SLAVEBUSINTERFACE="S"/>"#
            )
        };
        let hwh = format!(
            r#"<EDKSYSTEM><SYSTEMINFO NAME="d" DEVICE="xczu7ev" BOARD="none"/><MODULES>
            <MODULE FULLNAME="/ps" INSTANCE="ps" MODTYPE="zynq_ultra_ps_e"
                VLNV="xilinx.com:ip:zynq_ultra_ps_e:3.3"><MEMORYMAP>{}{}{}</MEMORYMAP></MODULE>
            {}{}{}</MODULES></EDKSYSTEM>"#,
            range("phy", 0x8006_0000, 0x8006_FFFF),
            range("tx", 0x8002_0000, 0x8003_FFFF),
            range("rx", 0x8000_0000, 0x8000_FFFF),
            ip("phy", "vid_phy_controller:2.2"),
            ip("tx", "v_hdmi_tx_ss:3.2"),
            ip("rx", "v_hdmi_rx_ss:3.2"),
        );
        hwh.parse().unwrap()
    }

    #[test]
    fn the_c_drivers_run_on_simulated_registers() {
        // SAFETY: a constant array in the glue.
        assert_eq!(unsafe { urynq_hdmi_sizes }.map(|s| s as usize), [size_of::<usize>(); 4]);

        let overlay = Overlay::simulated(design());
        let phy: Vphy = overlay.ip("phy").unwrap();
        let mut tx: HdmiTxSs = overlay.ip("tx").unwrap();
        let mut rx: HdmiRxSs = overlay.ip("rx").unwrap();
        assert!(tx.read_edid().is_err());
        // The identification register of the HDMI cores, which the drivers check.
        tx.registers.write(0x40, 0x2200 << 16).unwrap();
        rx.registers.write(0x40, 0x2200 << 16).unwrap();
        tx.set_phy(&phy).unwrap();
        rx.set_phy(&phy).unwrap();
        tx.handle_events().unwrap();
        tx.set_timeout(Duration::from_millis(10));
        tx.set_mode(VideoMode::new(1920, 1080, 24)).unwrap();
        // No monitor is connected.
        assert!(tx.start().is_err());
        assert!(rx.mode().is_err());
        assert!(rx.load_edid(&[0; 257]).is_err());
        // The set and clear registers of the outputs, and the hot plug detect bit.
        rx.set_hpd(true).unwrap();
        assert_eq!(rx.registers.read(0x40 + 6 * 4).unwrap(), 1 << 3);
        rx.set_hpd(false).unwrap();
        assert_eq!(rx.registers.read(0x40 + 7 * 4).unwrap(), 1 << 3);
        // Attaching again replaces the handle.
        rx.set_phy(&phy).unwrap();
    }
}
