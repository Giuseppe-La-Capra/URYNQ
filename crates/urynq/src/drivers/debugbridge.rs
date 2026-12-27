//! Driver for the AXI Debug Bridge, as in `pynq.lib.debugbridge`.
//!
//! It runs a Xilinx Virtual Cable (XVC) server, which the hardware server of Vivado connects to in order
//! to debug ILAs and VIOs in the design (AXI to BSCAN) or another device (AXI to JTAG). Connections and
//! errors are reported through the `log` crate.
//!
//! Stop the server, or drop the driver, before another design is loaded, or the processor may halt.
//!
//! ```no_run
//! use urynq::{drivers::debugbridge::{DebugBridge, XvcOptions}, Overlay};
//!
//! // SAFETY: PYNQ has loaded this design, and nothing else is using it.
//! let overlay = unsafe { Overlay::attach("design.hwh")? };
//! let mut bridge: DebugBridge = overlay.ip("debug_bridge_0")?;
//! bridge.start_xvc_server(&XvcOptions::default())?;
//! std::thread::park();
//! # Ok::<(), urynq::Error>(())
//! ```

use std::{
    io::{self, Read, Write},
    net::{IpAddr, Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard, PoisonError,
    },
    thread::{self, JoinHandle},
};

use crate::{Driver, Error, Ip, Reg, Result};

/// The most bytes of one vector that the server accepts in a shift.
const BUFFER_LEN: usize = 4096;

/// The shift registers of the bridge.
#[derive(Clone, Debug)]
struct Registers {
    length: Reg,
    tms: Reg,
    tdi: Reg,
    tdo: Reg,
    control: Reg,
}

/// Where and how the XVC server listens.
#[derive(Clone, Debug)]
pub struct XvcOptions {
    /// The address to listen on. The default is all IPv4 addresses.
    ///
    /// Anyone who can reach it can use the debug bridge: XVC has no authentication.
    pub address: IpAddr,
    /// The port, 2542 by default. With 0 the system picks one.
    pub port: u16,
    /// Whether to accept another client after one has disconnected. This is the default.
    pub reconnect: bool,
}

impl Default for XvcOptions {
    fn default() -> Self {
        Self { address: Ipv4Addr::UNSPECIFIED.into(), port: 2542, reconnect: true }
    }
}

/// What the server thread shares with the driver.
#[derive(Debug, Default)]
struct Control {
    stop: AtomicBool,
    client: Mutex<Option<TcpStream>>,
}

impl Control {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    fn client(&self) -> MutexGuard<'_, Option<TcpStream>> {
        self.client.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(Debug)]
struct Server {
    control: Arc<Control>,
    address: SocketAddr,
    thread: JoinHandle<()>,
}

/// Driver for an AXI Debug Bridge.
#[derive(Debug)]
pub struct DebugBridge {
    registers: Registers,
    server: Option<Server>,
    _ip: Ip,
}

impl Driver for DebugBridge {
    const BINDS: &'static [&'static str] = &["xilinx.com:ip:debug_bridge:3.0"];

    fn new(ip: Ip) -> Result<Self> {
        let mmio = ip.mmio_at(0)?;
        let registers = Registers {
            length: mmio.reg(0x00)?,
            tms: mmio.reg(0x04)?,
            tdi: mmio.reg(0x08)?,
            tdo: mmio.reg(0x0c)?,
            control: mmio.reg(0x10)?,
        };
        Ok(Self { registers, server: None, _ip: ip })
    }
}

impl DebugBridge {
    /// Starts an XVC server on its own thread, after stopping one that is running. Returns the address
    /// it listens on.
    pub fn start_xvc_server(&mut self, options: &XvcOptions) -> Result<SocketAddr> {
        self.stop_xvc_server();
        let wanted = SocketAddr::new(options.address, options.port);
        let fail = |source| Error::Network { address: wanted, source };
        let listener = TcpListener::bind(wanted).map_err(fail)?;
        let address = listener.local_addr().map_err(fail)?;
        let control = Arc::new(Control::default());
        let thread = thread::Builder::new()
            .name("xvc-server".into())
            .spawn({
                let (control, registers) = (control.clone(), self.registers.clone());
                let reconnect = options.reconnect;
                move || serve(&listener, &registers, &control, reconnect)
            })
            .map_err(fail)?;
        self.server = Some(Server { control, address, thread });
        Ok(address)
    }

    /// Stops the XVC server and disconnects its client. Does nothing if no server was started.
    pub fn stop_xvc_server(&mut self) {
        let Some(server) = self.server.take() else { return };
        server.control.stop.store(true, Ordering::SeqCst);
        if let Some(client) = server.control.client().as_ref() {
            // It may have disconnected already.
            let _ = client.shutdown(Shutdown::Both);
        }
        // A connection wakes a server that is waiting for one. It fails if the server has ended.
        let mut address = server.address;
        if address.ip().is_unspecified() {
            address.set_ip(match address.ip() {
                IpAddr::V4(_) => Ipv4Addr::LOCALHOST.into(),
                IpAddr::V6(_) => Ipv6Addr::LOCALHOST.into(),
            });
        }
        let wake = TcpStream::connect(address);
        if wake.is_ok() || server.thread.is_finished() {
            let _ = server.thread.join();
        } else {
            log::warn!("cannot wake the XVC server at {address}; its thread is left waiting");
        }
    }
}

impl Drop for DebugBridge {
    fn drop(&mut self) {
        self.stop_xvc_server();
    }
}

fn serve(listener: &TcpListener, registers: &Registers, control: &Control, reconnect: bool) {
    log::info!("XVC server started");
    while !control.stopped() {
        let (mut stream, peer) = match listener.accept() {
            Ok(client) => client,
            Err(error) => {
                log::warn!("XVC server cannot accept a client: {error}");
                break;
            }
        };
        {
            let mut client = control.client();
            if control.stopped() {
                break;
            }
            *client = stream.try_clone().ok();
        }
        log::info!("XVC connection from {peer}");
        let outcome = stream.set_nodelay(true).and_then(|()| session(&mut stream, registers, control));
        match outcome {
            _ if control.stopped() => log::info!("XVC client {peer} disconnected by stop"),
            Ok(()) => log::info!("XVC client {peer} disconnected"),
            Err(error) => log::warn!("XVC client {peer} disconnected: {error}"),
        }
        *control.client() = None;
        if !reconnect {
            break;
        }
    }
    log::info!("XVC server stopped");
}

/// Serves the commands of one client until it disconnects.
fn session(stream: &mut TcpStream, registers: &Registers, control: &Control) -> io::Result<()> {
    let info = format!("xvcServer_v1.0:{BUFFER_LEN}\n");
    let mut tms = [0; BUFFER_LEN];
    let mut tdi = [0; BUFFER_LEN];
    let mut tdo = [0; BUFFER_LEN];
    loop {
        let mut command = [0; 2];
        if let Err(error) = stream.read_exact(&mut command) {
            return match error.kind() {
                io::ErrorKind::UnexpectedEof => Ok(()),
                _ => Err(error),
            };
        }
        match &command {
            // "getinfo:"
            b"ge" => {
                stream.read_exact(&mut [0; 6])?;
                stream.write_all(info.as_bytes())?;
            }
            // "settck:<period>", which the bridge cannot change.
            b"se" => {
                stream.read_exact(&mut [0; 5])?;
                let mut period = [0; 4];
                stream.read_exact(&mut period)?;
                stream.write_all(&period)?;
            }
            // "shift:<number of bits><TMS vector><TDI vector>"
            b"sh" => {
                stream.read_exact(&mut [0; 4])?;
                let mut bits = [0; 4];
                stream.read_exact(&mut bits)?;
                let bits = u32::from_le_bytes(bits);
                let bytes = bits.div_ceil(8) as usize;
                if bytes > BUFFER_LEN {
                    return Err(invalid(format!("a shift of {bits} bits is too long")));
                }
                stream.read_exact(&mut tms[..bytes])?;
                stream.read_exact(&mut tdi[..bytes])?;
                shift(registers, control, bits, &tms, &tdi, &mut tdo)?;
                stream.write_all(&tdo[..bytes])?;
            }
            _ => return Err(invalid(format!("invalid command {:?}", String::from_utf8_lossy(&command)))),
        }
    }
}

/// Shifts `bits` bits through the chain, a word at a time.
fn shift(
    registers: &Registers,
    control: &Control,
    bits: u32,
    tms: &[u8],
    tdi: &[u8],
    tdo: &mut [u8],
) -> io::Result<()> {
    let words = bits.div_ceil(32) as usize;
    let word = |bytes: &[u8], i: usize| {
        u32::from_le_bytes([bytes[4 * i], bytes[4 * i + 1], bytes[4 * i + 2], bytes[4 * i + 3]])
    };
    registers.length.write(32);
    for i in 0..words {
        if i + 1 == words {
            // As PYNQ, this is 0 if the last word is full.
            registers.length.write(bits % 32);
        }
        // The high bits of the last word are not shifted.
        registers.tms.write(word(tms, i));
        registers.tdi.write(word(tdi, i));
        registers.control.write(1);
        while registers.control.read() != 0 {
            if control.stopped() {
                return Err(invalid("stopped during a shift".into()));
            }
            std::hint::spin_loop();
        }
        tdo[4 * i..4 * i + 4].copy_from_slice(&registers.tdo.read().to_le_bytes());
    }
    Ok(())
}

fn invalid(reason: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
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
        <MEMRANGE INSTANCE="bridge" MEMTYPE="REGISTER" BASEVALUE="0x43C00000" HIGHVALUE="0x43C0FFFF"
                  MASTERBUSINTERFACE="M_AXI_GP0" SLAVEBUSINTERFACE="S_AXI"/>
      </MEMORYMAP>
    </MODULE>
    <MODULE FULLNAME="/bridge" INSTANCE="bridge" VLNV="xilinx.com:ip:debug_bridge:3.0"/>
  </MODULES>
</EDKSYSTEM>"#;

    #[test]
    fn serves_xvc_commands() {
        let overlay = Overlay::simulated(DESIGN.parse::<Design>().unwrap());
        let mut bridge: DebugBridge = overlay.ip("bridge").unwrap();
        let options = XvcOptions { address: Ipv4Addr::LOCALHOST.into(), port: 0, ..Default::default() };
        let address = bridge.start_xvc_server(&options).unwrap();
        let mut client = TcpStream::connect(address).unwrap();
        client.write_all(b"getinfo:").unwrap();
        let mut reply = [0; 20];
        client.read_exact(&mut reply).unwrap();
        assert_eq!(&reply, b"xvcServer_v1.0:4096\n");

        // A shift of 40 bits, with hardware that finishes at once and returns what it was given.
        let registers = bridge.registers.clone();
        let hardware = thread::spawn(move || {
            for _ in 0..2 {
                while registers.control.read() == 0 {
                    thread::yield_now();
                }
                registers.tdo.write(registers.tdi.read());
                registers.control.write(0);
            }
        });
        client.write_all(b"shift:\x28\0\0\0\0\0\0\0\0\x01\x02\x03\x04\x05").unwrap();
        let mut tdo = [0; 5];
        client.read_exact(&mut tdo).unwrap();
        assert_eq!(tdo, [1, 2, 3, 4, 5]);
        hardware.join().unwrap();
        assert_eq!(bridge.registers.length.read(), 8);
        bridge.stop_xvc_server();
        assert_eq!(client.read(&mut tdo).unwrap_or(0), 0);
    }
}
