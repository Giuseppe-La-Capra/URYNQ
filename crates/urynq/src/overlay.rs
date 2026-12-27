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
//! // SAFETY: design.hwh was exported together with design.bit, and nothing else uses the logic.
//! let overlay = unsafe { Overlay::load("design.bit")? };
//! let generator: Generator = overlay.ip("generator_0")?;
//! let fifos: Vec<(String, Fifo)> = overlay.find()?;
//! # Ok(()) }
//! ```

use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak},
};

use crate::{
    clocks::Clocks,
    hwh::{Module, Segment},
    load,
    system::System,
    Design, Error, Mmio, Result,
};

/// The overlays of this process that refer to hardware.
///
/// Locked while a design is being loaded, and before any [`Shared::state`].
static ACTIVE: Mutex<Vec<Weak<Shared>>> = Mutex::new(Vec::new());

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

/// A design that is in the programmable logic. Cloning is cheap.
#[derive(Clone, Debug)]
pub struct Overlay(Arc<Shared>);

#[derive(Debug)]
struct Shared {
    design: Design,
    simulated: bool,
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    /// Another design has been loaded since.
    replaced: bool,
    /// Indices of the modules that have an [`Ip`].
    in_use: HashSet<usize>,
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
    /// Nothing is changed if the files are not right for each other or for this device, or if anything in
    /// this process still uses the previous design: an [`Ip`], a driver, or an [`Mmio`] or register that
    /// came from one. Once a new design is loaded, earlier overlays give [`Error::Replaced`].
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
        let system = System::real();
        let mut active = lock(&ACTIVE);
        let prepared = load::prepare(&system, files)?;
        retire(&active)?;
        active.clear();
        let overlay = Self::new(load::run(&system, prepared)?, false);
        active.push(Arc::downgrade(&overlay.0));
        Ok(overlay)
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
        let overlay = Self::new(Design::from_file(hwh)?, false);
        let mut active = lock(&ACTIVE);
        active.retain(|other| other.strong_count() > 0);
        active.push(Arc::downgrade(&overlay.0));
        Ok(overlay)
    }

    /// Uses ordinary memory instead of hardware, for running driver code on any computer.
    ///
    /// Registers start at zero and hold what is written to them.
    pub fn simulated(design: Design) -> Self {
        Self::new(design, true)
    }

    fn new(design: Design, simulated: bool) -> Self {
        Self(Arc::new(Shared { design, simulated, state: Mutex::default() }))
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

    fn with_clocks<T>(&self, f: impl FnOnce(&Clocks) -> Result<T>) -> Result<T> {
        if self.0.simulated {
            return Err(Error::Unsupported("PL clocks of a simulated overlay".into()));
        }
        let _changing = self.0.current()?;
        f(&Clocks::new(&System::real(), self.design())?)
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
        if !self.0.current()?.in_use.insert(index) {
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
        lock(&self.state)
    }

    /// The state, if the design is still loaded.
    fn current(&self) -> Result<MutexGuard<'_, State>> {
        let state = self.state();
        if state.replaced {
            return Err(Error::Replaced);
        }
        Ok(state)
    }
}

/// Locks data that is consistent between any two statements, so a panic elsewhere does not matter.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Marks all overlays as replaced, or none if any of them is in use.
fn retire(overlays: &[Weak<Shared>]) -> Result<()> {
    let overlays: Vec<_> = overlays.iter().filter_map(Weak::upgrade).collect();
    let mut states: Vec<_> = overlays.iter().map(|overlay| (overlay, overlay.state())).collect();
    for (overlay, state) in &states {
        if let Some(&index) = state.in_use.iter().next() {
            return Err(Error::InUse(overlay.design.modules()[index].path.clone()));
        }
        if let Some((_, window)) = state.windows.iter().find(|(_, window)| window.is_shared()) {
            return Err(Error::InUse(format!("address {:#x}", window.phys_addr())));
        }
    }
    for (_, state) in &mut states {
        state.replaced = true;
        state.windows.clear();
    }
    Ok(())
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
        let mut state = self.overlay.0.state();
        if let Some(window) = state.windows.get(&(segment.base, segment.size)) {
            return Ok(window.clone());
        }
        let window = if self.overlay.0.simulated {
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
        self.overlay.0.state().in_use.remove(&self.index);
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

    #[test]
    fn a_design_in_use_is_not_replaced() {
        let (a, b) = (overlay(), overlay());
        let all = [Arc::downgrade(&a.0), Arc::downgrade(&b.0)];
        let gen: Generator = b.ip("rf/gen").unwrap();
        assert!(matches!(retire(&all), Err(Error::InUse(what)) if what == "rf/gen"));
        // A register can outlive the driver.
        let register = gen.lite.reg(0).unwrap();
        drop(gen);
        assert!(matches!(retire(&all), Err(Error::InUse(what)) if what == "address 0xa0001000"));
        a.raw_ip("rf/fifo").unwrap();

        drop(register);
        retire(&all).unwrap();
        assert!(matches!(a.raw_ip("rf/fifo"), Err(Error::Replaced)));
        assert!(matches!(b.ip::<Generator>("rf/gen"), Err(Error::Replaced)));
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
