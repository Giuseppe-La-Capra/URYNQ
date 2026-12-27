//! A design in the programmable logic, and drivers for the IP in it.
//!
//! Everything in the block design is an IP here, whether or not the processor can address it. A
//! [`Driver`] says which types of IP it is for and is built from an [`Ip`], which gives it the parameters
//! and connections of the IP and access to *each* of its memory-mapped interfaces.
//!
//! ```
//! use urynq::{Driver, Ip, Mmio, Overlay, Result};
//!
//! /// A stream FIFO: no registers, but its size is worth knowing.
//! struct Fifo {
//!     bytes: u64,
//! }
//!
//! impl Driver for Fifo {
//!     const BINDS: &'static [&'static str] = &["xilinx.com:ip:axis_data_fifo"];
//!
//!     fn new(ip: Ip) -> Result<Self> {
//!         let p = &ip.module().parameters;
//!         Ok(Self { bytes: p.int("C_AXIS_TDATA_WIDTH")? * p.int("C_FIFO_DEPTH")? / 8 })
//!     }
//! }
//!
//! /// A signal generator with its registers and its memory on separate interfaces.
//! struct Generator {
//!     registers: Mmio,
//!     samples: Mmio,
//!     _ip: Ip,
//! }
//!
//! impl Driver for Generator {
//!     const BINDS: &'static [&'static str] = &["example.org:ip:generator:1.0"];
//!
//!     fn new(ip: Ip) -> Result<Self> {
//!         Ok(Self { registers: ip.mmio("s_lite")?, samples: ip.mmio("s_full")?, _ip: ip })
//!     }
//! }
//!
//! # fn example() -> Result<()> {
//! // SAFETY: design.hwh describes design.bit, and nothing else uses the programmable logic.
//! let overlay = unsafe { Overlay::load("design.bit")? };
//! let generator: Generator = overlay.ip("generator_0")?;
//! let fifos: Vec<(String, Fifo)> = overlay.find()?;
//! # Ok(()) }
//! ```

use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use crate::{
    clocks::Clocks,
    hwh::{Module, Segment},
    interrupt::{self, Interrupt},
    load,
    system::System,
    Design, Error, Mmio, Result,
};

/// Controls one type of IP.
pub trait Driver: Sized {
    /// The types of IP this driver is for, as `vendor:library:name` or `vendor:library:name:version`.
    ///
    /// A version covers all that start with it: `2.0` covers `2.0.0` and `2.0.1`, but not `2.1`.
    const BINDS: &'static [&'static str];

    /// Takes control of an IP.
    ///
    /// The IP counts as in use until `ip` is dropped, so a driver that controls hardware should keep it.
    fn new(ip: Ip) -> Result<Self>;
}

/// Controls a hierarchy of IP, as PYNQ's subclasses of `DefaultHierarchy`.
pub trait Hierarchy: Sized {
    /// Whether the hierarchy at `path` is one this driver is for: PYNQ's `checkhierarchy`.
    fn check(design: &Design, path: &str) -> bool;

    /// Takes control of the hierarchy, usually by creating drivers for the IP in it.
    fn new(overlay: &Overlay, path: &str) -> Result<Self>;
}

/// A design that is in the programmable logic. Cloning is cheap.
#[derive(Clone, Debug)]
pub struct Overlay(Arc<Shared>);

#[derive(Debug)]
struct Shared {
    design: Design,
    simulated: bool,
    /// Shared with the overlays made from this one by partial reconfiguration.
    state: Arc<Mutex<State>>,
    interrupts: interrupt::Shared,
}

#[derive(Debug, Default)]
struct State {
    /// Indices of the modules that have an [`Ip`].
    in_use: HashSet<String>,
    /// The device tree overlay loaded into each partial region.
    regions: HashMap<String, Option<String>>,
    /// Address ranges that have been mapped, by base and size.
    windows: HashMap<(u64, u64), Mmio>,
}

impl Overlay {
    /// Loads a design into the programmable logic, replacing what is there.
    ///
    /// `bit` is a full bitstream. The handoff file must be next to it under the same name, as in
    /// `design.bit` and `design.hwh`. If there is also a `design.dtbo`, it is given to the kernel.
    ///
    /// This sets the clocks of the programmable logic and the widths of the ports to it as the design
    /// needs them. [Shutdown managers] in the previous design are used if this crate loaded it.
    ///
    /// The steps are those of PYNQ's `Overlay.download`.
    ///
    /// [Shutdown managers]: https://docs.amd.com/r/en-US/pg305-dfx-axi-shutdown-manager
    ///
    /// # Safety
    ///
    /// The handoff file must describe exactly the design in the bitstream. No other program may use the
    /// programmable logic or load another design into it, from now until this overlay and anything
    /// obtained from it are gone.
    ///
    /// Some IP can write to any memory when told to through its registers. By calling this you also take
    /// responsibility for what your own code writes to the registers of such IP.
    pub unsafe fn load(bit: impl AsRef<Path>) -> Result<Self> {
        let files = load::Files::read(bit.as_ref())?;
        Ok(Self::new(load::download(&System::real(), files)?, false))
    }

    /// Loads a partial bitstream into the partial region `region`, as PYNQ's `pr_download`, and returns
    /// an overlay that knows the new design of the region.
    ///
    /// The handoff file must be next to `bit` under the same name. If `dtbo` is given, it replaces the
    /// device tree overlay of the previous design of the region. Drivers keep working through either
    /// overlay; only the returned one has the IP of the new region.
    ///
    /// # Safety
    ///
    /// As for [`Overlay::load`]: the handoff file must describe the partial bitstream, which must be
    /// made for this region of the loaded design, and nothing may use the IP of the region meanwhile.
    pub unsafe fn pr_download(
        &self,
        region: &str,
        bit: impl AsRef<Path>,
        dtbo: Option<&Path>,
    ) -> Result<Self> {
        let region = region.trim_matches('/').to_owned();
        let files = load::Files::read(bit.as_ref())?;
        let dtbo = dtbo
            .map(|path| {
                std::fs::read(path)
                    .map(|data| (path, data))
                    .map_err(|source| Error::File { path: path.to_owned(), source })
            })
            .transpose()?;
        let previous = self.0.state().regions.get(&region).cloned().flatten();
        let name = load::download_partial(
            &System::real(),
            files,
            previous.as_deref(),
            dtbo.as_ref().map(|(p, d)| (*p, d.as_slice())),
        )?;
        let design = self.design().with_partial(&region, &name.1)?;
        self.0.state().regions.insert(region.clone(), name.0);
        Ok(Self(Arc::new(Shared {
            design,
            simulated: self.0.simulated,
            state: self.0.state.clone(),
            interrupts: self.0.interrupts.for_partial(&region),
        })))
    }

    /// Uses the design that is already loaded, described by a handoff file.
    ///
    /// # Safety
    ///
    /// The programmable logic must contain exactly this design, with its clocks running, for as long as
    /// the overlay or anything obtained from it is in use. No other program may be using it.
    ///
    /// Some IP can write to any memory when told to through its registers. By calling this you also take
    /// responsibility for what your own code writes to the registers of such IP.
    pub unsafe fn attach(hwh: impl AsRef<Path>) -> Result<Self> {
        Ok(Self::new(Design::from_file(hwh)?, false))
    }

    /// Uses ordinary memory instead of hardware, for running driver code on any computer.
    ///
    /// Registers start at zero and hold what is written to them.
    pub fn simulated(design: Design) -> Self {
        Self::new(design, true)
    }

    fn new(design: Design, simulated: bool) -> Self {
        Self(Arc::new(Shared { design, simulated, state: Arc::default(), interrupts: Default::default() }))
    }

    /// The description of the design.
    pub fn design(&self) -> &Design {
        &self.0.design
    }

    /// The current frequency in MHz of clock 0 to 3 from the processing system to the programmable logic.
    pub fn pl_clock_mhz(&self, index: usize) -> Result<f64> {
        self.with_clocks(|clocks| clocks.get(index))
    }

    /// Changes the frequency of clock 0 to 3 and returns the frequency it really has, both in MHz.
    ///
    /// This is the closest one that the dividers can make and that is at most 1% too fast. Take care not
    /// to exceed what the design was built for.
    pub fn set_pl_clock_mhz(&self, index: usize, mhz: f64) -> Result<f64> {
        self.with_clocks(|clocks| clocks.set(index, mhz))
    }

    /// The frequency of the processor cores in MHz, as PYNQ's `Clocks.cpu_mhz`.
    pub fn cpu_mhz(&self) -> Result<f64> {
        self.with_clocks(|clocks| clocks.cpu())
    }

    /// Creates a driver for the hierarchy at `path`, such as `video/hdmi_in`, as PYNQ binds hierarchy
    /// drivers. Fails if [`Hierarchy::check`] says the hierarchy is not one for `H`.
    pub fn hierarchy<H: Hierarchy>(&self, path: &str) -> Result<H> {
        let path = path.trim_matches('/');
        if !self.hierarchies().iter().any(|h| h == path) {
            return Err(Error::NotFound { kind: "hierarchy", name: path.to_owned() });
        }
        if !H::check(self.design(), path) {
            return Err(Error::Unsupported(format!("the driver is not for the hierarchy {path}")));
        }
        H::new(self, path)
    }

    /// Creates a driver for every hierarchy that `H` is for, and returns them with their paths.
    pub fn find_hierarchies<H: Hierarchy>(&self) -> Result<Vec<(String, H)>> {
        let found = self.hierarchies().into_iter().filter(|h| H::check(self.design(), h));
        found.map(|h| Ok((h.clone(), H::new(self, &h)?))).collect()
    }

    /// The paths of all hierarchies in the design: every path that some IP is inside of.
    pub fn hierarchies(&self) -> Vec<String> {
        let mut found: Vec<String> = self
            .design()
            .modules()
            .iter()
            .flat_map(|m| m.path.match_indices('/').map(|(i, _)| m.path[..i].to_owned()).collect::<Vec<_>>())
            .collect();
        found.sort();
        found.dedup();
        found
    }

    fn with_clocks<T>(&self, f: impl FnOnce(&Clocks) -> Result<T>) -> Result<T> {
        if self.0.simulated {
            return Err(Error::Unsupported("PL clocks of a simulated overlay".into()));
        }
        f(&Clocks::new(&System::real(), self.design())?)
    }

    /// The interrupt signal at `pin`, such as `buttons/gpio/ip2intc_irpt`.
    pub fn interrupt(&self, pin: &str) -> Result<Interrupt> {
        Interrupt::new(self, pin)
    }

    pub(crate) fn interrupts(&self) -> &interrupt::Shared {
        &self.0.interrupts
    }

    pub(crate) fn is_simulated(&self) -> bool {
        self.0.simulated
    }

    /// Creates a driver for the IP at `path`, such as `radio/axi_dma_0`.
    ///
    /// Fails if the driver is not for this type of IP, or if the IP is already in use.
    pub fn ip<D: Driver>(&self, path: &str) -> Result<D> {
        let index = self.design().index(path)?;
        let module = &self.design().modules()[index];
        if !binds::<D>(module) {
            return Err(Error::WrongDriver {
                path: module.path.clone(),
                vlnv: module.vlnv.to_string(),
                binds: D::BINDS,
            });
        }
        D::new(self.take(index)?)
    }

    /// Creates a driver for every IP that `D` is for, and returns them with their paths.
    pub fn find<D: Driver>(&self) -> Result<Vec<(String, D)>> {
        let modules = self.design().modules().iter().enumerate();
        modules
            .filter(|(_, module)| binds::<D>(module))
            .map(|(i, module)| Ok((module.path.clone(), D::new(self.take(i)?)?)))
            .collect()
    }

    /// Takes the IP at `path` without a driver, whatever its type.
    pub fn raw_ip(&self, path: &str) -> Result<Ip> {
        self.take(self.design().index(path)?)
    }

    fn take(&self, index: usize) -> Result<Ip> {
        if !self.0.state().in_use.insert(self.design().modules()[index].path.clone()) {
            return Err(Error::InUse(self.design().modules()[index].path.clone()));
        }
        Ok(Ip { overlay: self.clone(), index })
    }
}

fn binds<D: Driver>(module: &Module) -> bool {
    D::BINDS.iter().any(|pattern| module.vlnv.matches(pattern))
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        // The state is consistent between any two statements, so a panic elsewhere does not matter.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Exclusive use of one IP in an [`Overlay`]. Dropping it makes the IP available again.
#[derive(Debug)]
pub struct Ip {
    overlay: Overlay,
    index: usize,
}

impl Ip {
    /// The description of this IP: its type, parameters, interfaces and address ranges.
    pub fn module(&self) -> &Module {
        &self.overlay.design().modules()[self.index]
    }

    /// The design this IP is in, for looking up what it is connected to.
    pub fn design(&self) -> &Design {
        self.overlay.design()
    }

    /// Returns a window onto the address range of one memory-mapped interface, such as `S_AXI_LITE`.
    ///
    /// Fails if the interface has several ranges, instead of picking one. Use [`Ip::mmio_at`] for those.
    pub fn mmio(&self, interface: &str) -> Result<Mmio> {
        self.map(self.module().segment(interface)?)
    }

    /// Returns a window onto the address range at `index` in [`Module::segments`].
    pub fn mmio_at(&self, index: usize) -> Result<Mmio> {
        let segment = self.module().segments.get(index);
        self.map(segment.ok_or_else(|| Error::NotFound { kind: "address range", name: index.to_string() })?)
    }

    fn map(&self, segment: &Segment) -> Result<Mmio> {
        self.overlay.map(segment)
    }

    /// Whether the overlay is simulated.
    pub(crate) fn is_simulated(&self) -> bool {
        self.overlay.is_simulated()
    }

    /// The PS GPIO pin that drives `pin` of this IP, as an output, as PYNQ's `DefaultIP` makes it.
    pub fn gpio(&self, pin: &str) -> Result<crate::gpio::Gpio> {
        let wanted = format!("{}/{pin}", self.module().path);
        let lines = self.design().gpio();
        let line = lines
            .values()
            .find(|line| line.pins.contains(&wanted))
            .ok_or_else(|| Error::NotFound { kind: "PS GPIO pin", name: wanted.clone() })?;
        let number = crate::gpio::Gpio::pin(line.index, None)?;
        crate::gpio::Gpio::new(number, crate::gpio::Direction::Out)
    }

    /// The interrupt signal `pin` of this IP, such as `ip2intc_irpt`.
    pub fn interrupt(&self, pin: &str) -> Result<Interrupt> {
        Interrupt::new(&self.overlay, &format!("{}/{pin}", self.module().path))
    }
}

impl Overlay {
    /// Maps an address range of the design once, and shares it afterwards.
    pub(crate) fn map(&self, segment: &Segment) -> Result<Mmio> {
        let mut state = self.0.state();
        if let Some(window) = state.windows.get(&(segment.base, segment.size)) {
            return Ok(window.clone());
        }
        let window = if self.0.simulated {
            Mmio::simulated(segment.base, segment.len()?)?
        } else {
            // SAFETY: the caller of `Overlay::attach` promised that this design is loaded, and the
            // segment is part of it.
            unsafe { segment.map()? }
        };
        state.windows.insert((segment.base, segment.size), window.clone());
        Ok(window)
    }
}

impl Drop for Ip {
    fn drop(&mut self) {
        let path = &self.overlay.design().modules()[self.index].path;
        self.overlay.0.state().in_use.remove(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hwh::tests::DESIGN;

    #[derive(Debug)]
    struct Fifo(u64);
    impl Driver for Fifo {
        const BINDS: &'static [&'static str] = &["xilinx.com:ip:axis_data_fifo:2.0"];
        fn new(ip: Ip) -> Result<Self> {
            ip.module().parameters.int("C_FIFO_DEPTH").map(Self)
        }
    }

    #[derive(Debug)]
    struct Generator {
        lite: Mmio,
        full: Mmio,
        _ip: Ip,
    }
    impl Driver for Generator {
        const BINDS: &'static [&'static str] = &["example.org:user:gen"];
        fn new(ip: Ip) -> Result<Self> {
            Ok(Self { lite: ip.mmio("s_lite")?, full: ip.mmio("s_full")?, _ip: ip })
        }
    }

    fn overlay() -> Overlay {
        Overlay::simulated(DESIGN.parse().unwrap())
    }

    #[test]
    fn ip_without_addresses_gets_a_driver() {
        let overlay = overlay();
        let fifos = overlay.find::<Fifo>().unwrap();
        assert_eq!(fifos.len(), 1);
        assert_eq!((fifos[0].0.as_str(), fifos[0].1 .0), ("rf/fifo", 512));
        assert!(overlay.raw_ip("rf/fifo").unwrap().mmio("S_AXIS").is_err());
    }

    #[test]
    fn every_interface_has_its_own_window() {
        let overlay = overlay();
        let gen: Generator = overlay.ip("rf/gen").unwrap();
        assert_eq!((gen.lite.phys_addr(), gen.lite.len()), (0xA000_1000, 0x1000));
        assert_eq!((gen.full.phys_addr(), gen.full.len()), (0xA004_0000, 0x4_0000));
        gen.lite.write(0, 1).unwrap();
        assert_eq!(gen.full.read(0).unwrap(), 0);

        // The same range always gives the same registers.
        drop(gen);
        assert_eq!(overlay.raw_ip("rf/gen").unwrap().mmio_at(0).unwrap().read(0).unwrap(), 1);
    }

    #[test]
    fn an_ip_has_one_user_at_a_time() {
        let overlay = overlay();
        let gen: Generator = overlay.ip("rf/gen").unwrap();
        assert!(matches!(overlay.ip::<Generator>("/rf/gen"), Err(Error::InUse(p)) if p == "rf/gen"));
        assert!(overlay.find::<Generator>().is_err());
        drop(gen);
        overlay.ip::<Generator>("rf/gen").unwrap();
    }

    struct Radio(Generator);
    impl Hierarchy for Radio {
        fn check(design: &Design, path: &str) -> bool {
            design.module(&format!("{path}/gen")).is_ok()
        }
        fn new(overlay: &Overlay, path: &str) -> Result<Self> {
            Ok(Self(overlay.ip(&format!("{path}/gen"))?))
        }
    }

    #[test]
    fn hierarchy_drivers() {
        let overlay = overlay();
        assert_eq!(overlay.hierarchies(), ["rf"]);
        let radio: Radio = overlay.hierarchy("rf").unwrap();
        assert_eq!(radio.0.lite.len(), 0x1000);
        drop(radio);
        assert_eq!(overlay.find_hierarchies::<Radio>().unwrap().len(), 1);
        assert!(overlay.hierarchy::<Radio>("clocks").is_err());
    }

    #[test]
    fn a_driver_must_match_the_ip() {
        let error = overlay().ip::<Fifo>("rf/gen").unwrap_err().to_string();
        assert_eq!(
            error,
            "rf/gen is example.org:user:gen:1.0, but the driver is for xilinx.com:ip:axis_data_fifo:2.0"
        );
        assert!(matches!(overlay().ip::<Fifo>("nothing"), Err(Error::NotFound { .. })));
    }
}
