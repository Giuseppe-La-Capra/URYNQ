//! The hardware handoff file (`.hwh`) that Vivado writes for a block design.
//!
//! [`Design`] is a read-only description of what is in the bitstream: the IP, the addresses the
//! processor reaches it at, its parameters and registers, and how it is wired together.
//!
//! ```no_run
//! use urynq::Design;
//!
//! let design = Design::from_file("base.hwh")?;
//! let dma = design.module("axi_dma_0")?;
//! let segment = dma.segment("S_AXI_LITE")?;
//! println!("{} is at {:#x}", dma.vlnv, segment.base);
//!
//! // SAFETY: this design is the one loaded in the programmable logic.
//! let regs = unsafe { segment.map()? };
//! let status = segment.register("MM2S_DMASR")?;
//! let idle = status.field("Idle")?.bind(&status.bind(&regs)?)?;
//! while idle.read() == 0 {}
//! # Ok::<(), urynq::Error>(())
//! ```

use std::{
    collections::{BTreeMap, HashMap},
    fmt,
    path::Path,
    str::FromStr,
};

use roxmltree::{Document, Node};

use crate::{Error, Field as BitField, Mmio, Reg, Result};

/// A block design, as described by its handoff file.
#[derive(Clone, Debug)]
pub struct Design {
    /// Name of the block design.
    pub name: String,
    /// The part, such as `xczu49dr`.
    pub device: String,
    /// The board, such as `xilinx.com:zcu216:part0:2.0`, if the project targets one.
    pub board: Option<String>,
    modules: Vec<Module>,
    by_path: HashMap<String, usize>,
    processor: Option<usize>,
    /// The ports of the block design itself.
    pub external_ports: Vec<Port>,
    /// Interrupt pins at the edge of a partial region, and the pins inside that they lead to.
    pin_renames: BTreeMap<String, String>,
}

/// An instance of an IP in a [`Design`].
#[derive(Clone, Debug)]
pub struct Module {
    /// Path in the block design, such as `radio/decimator`, without a leading slash.
    pub path: String,
    /// The type and version of the IP.
    pub vlnv: Vlnv,
    /// Parameters of the IP. Those of its interfaces are in [`Interface::parameters`].
    pub parameters: Parameters,
    /// The buses of the IP.
    pub interfaces: Vec<Interface>,
    /// The clock inputs and outputs of the IP.
    pub clocks: Vec<ClockPort>,
    /// All signal ports of the IP, clocks included.
    pub ports: Vec<Port>,
    /// Where the processor can reach this IP: one entry for each address range, so an IP with
    /// several memory-mapped interfaces has several. Empty if the processor cannot reach it.
    pub segments: Vec<Segment>,
}

/// The type of an IP or bus: vendor, library, name and version.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Vlnv {
    /// Vendor, such as `xilinx.com`.
    pub vendor: String,
    /// Library, such as `ip`.
    pub library: String,
    /// Name, such as `axi_dma`.
    pub name: String,
    /// Version, such as `7.1`.
    pub version: String,
}

/// Parameters by name, as written in the handoff file.
#[derive(Clone, Debug, Default)]
pub struct Parameters(BTreeMap<String, String>);

/// A bus interface of a [`Module`].
#[derive(Clone, Debug)]
pub struct Interface {
    /// Name of the interface, such as `M_AXIS_MM2S`.
    pub name: String,
    /// The type of bus.
    pub vlnv: Option<Vlnv>,
    /// Which side of the bus this is.
    pub role: Role,
    /// The connection this interface is part of; interfaces with the same net are wired together.
    pub net: Option<String>,
    /// Parameters of the interface.
    pub parameters: Parameters,
    /// The ports of the module that make up this interface, as `(logical, physical)` names.
    pub port_maps: Vec<(String, String)>,
}

/// Which side of a bus an [`Interface`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Starts transactions, or sends the stream.
    Manager,
    /// Responds to transactions, or receives the stream.
    Subordinate,
    /// Only observes the bus.
    Monitor,
}

/// A clock input or output of a [`Module`].
#[derive(Clone, Debug)]
pub struct ClockPort {
    /// Name of the port.
    pub name: String,
    /// Whether the module drives this clock.
    pub is_output: bool,
    /// The connection this port is part of.
    pub net: Option<String>,
    /// Frequency recorded on the port itself. See [`Design::clock_hz`] to look up an input's source.
    pub hz: Option<f64>,
}

/// A signal port of a [`Module`], or of the design itself.
#[derive(Clone, Debug)]
pub struct Port {
    /// Name of the port.
    pub name: String,
    /// Whether the port drives the signal.
    pub is_output: bool,
    /// The signal the port is connected to.
    pub net: Option<String>,
    /// Number of bits.
    pub width: u32,
    /// The ports at the other end of the signal, as the handoff file lists them.
    pub connections: Vec<Connection>,
}

/// A port at the other end of a signal.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Connection {
    /// Path of the module, or `None` for a port of the design itself.
    pub module: Option<String>,
    /// Name of the port.
    pub port: String,
}

/// Where an interrupt signal arrives, as PYNQ's `interrupt_pins` and `interrupt_controllers` say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InterruptLine {
    /// Path of the AXI interrupt controller, or `None` for a line straight into the processor.
    pub controller: Option<String>,
    /// The input of the controller, or of the group of processor inputs.
    pub index: u32,
    /// The interrupt number of the processor, for lines straight into it.
    pub raw_irq: Option<u32>,
}

/// A group of PS GPIO pins, as an entry of PYNQ's `gpio_dict`: usually an `xlslice` of the processor's
/// EMIO GPIO.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GpioLine {
    /// The first PS GPIO user pin it takes, or 999 if the design does not say, as in PYNQ.
    pub index: u32,
    /// The pins it drives, as `module/port`.
    pub pins: Vec<String>,
}

/// A range of addresses at which the processor reaches an IP.
#[derive(Clone, Debug)]
pub struct Segment {
    /// The interface of the IP that answers, such as `S_AXI_LITE`.
    pub interface: String,
    /// The interface of the processor the range is reached through, such as `M_AXI_HPM0_FPD`.
    pub manager_interface: String,
    /// Name of the address block, such as `Reg`.
    pub block: String,
    /// Physical address of the first byte.
    pub base: u64,
    /// Size in bytes.
    pub size: u64,
    /// Whether this is registers or memory.
    pub kind: SegmentKind,
    /// The registers in this range, if the IP describes them.
    pub registers: Vec<Register>,
}

/// What is behind a [`Segment`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegmentKind {
    /// Control and status registers.
    Register,
    /// Memory, such as block RAM or DDR.
    Memory,
}

/// A register described by an IP.
#[derive(Clone, Debug)]
pub struct Register {
    /// Name of the register.
    pub name: String,
    /// What it is for.
    pub description: String,
    /// Offset from the start of the segment in bytes.
    pub offset: u64,
    /// Width in bits.
    pub width: u32,
    /// Named groups of bits.
    pub fields: Vec<RegisterField>,
}

/// A named group of bits in a [`Register`].
#[derive(Clone, Debug)]
pub struct RegisterField {
    /// Name of the field.
    pub name: String,
    /// What it is for.
    pub description: String,
    /// Index of the lowest bit.
    pub offset: u32,
    /// Number of bits.
    pub width: u32,
}

/// A device family that can be loaded at run time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Family {
    /// Zynq-7000.
    Zynq,
    /// Zynq UltraScale+, including the RFSoCs.
    ZynqMp,
}

/// A clock from the processing system to the programmable logic.
#[derive(Clone, Debug, PartialEq)]
pub struct PlClock {
    /// Whether the design uses this clock.
    pub enabled: bool,
    /// The frequency the design was built for.
    pub mhz: Option<f64>,
    /// The two divisors applied to the source.
    pub divisors: [u32; 2],
    /// Name of the source, such as `IOPLL`.
    pub source: String,
}

impl Design {
    /// Reads a handoff file.
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let text =
            std::fs::read_to_string(path).map_err(|source| Error::File { path: path.to_owned(), source })?;
        text.parse()
    }

    /// Every module in the design, in file order.
    pub fn modules(&self) -> &[Module] {
        &self.modules
    }

    /// Finds a module by its path, such as `radio/decimator`.
    pub fn module(&self, path: &str) -> Result<&Module> {
        self.index(path).map(|i| &self.modules[i])
    }

    /// Finds the position of a module in [`Design::modules`] by its path.
    pub(crate) fn index(&self, path: &str) -> Result<usize> {
        let index = self.by_path.get(path.trim_start_matches('/')).copied();
        index.ok_or_else(|| Error::NotFound { kind: "IP", name: path.to_owned() })
    }

    /// The modules that the processor can address.
    pub fn addressable(&self) -> impl Iterator<Item = &Module> {
        self.modules.iter().filter(|m| !m.segments.is_empty())
    }

    /// The processing system, if the design contains one.
    pub fn processor(&self) -> Option<&Module> {
        self.processor.map(|i| &self.modules[i])
    }

    /// The family of the device, by its processing system.
    pub(crate) fn family(&self) -> Result<Family> {
        match self.processor().map(|ps| ps.vlnv.name.as_str()) {
            Some("processing_system7") => Ok(Family::Zynq),
            Some("zynq_ultra_ps_e") => Ok(Family::ZynqMp),
            Some(other) => Err(Error::Unsupported(format!("designs for {other}"))),
            None => Err(Error::Unsupported("designs without a processor".into())),
        }
    }

    /// Every interrupt signal and where it arrives, as PYNQ's `interrupt_pins` and
    /// `interrupt_controllers`: found by following each bit of the processor's interrupt inputs
    /// through `xlconcat` and `axi_intc` blocks. Pins are keyed by `module/port`.
    pub fn interrupts(&self) -> Result<Interrupts> {
        let mut walker = Walker { design: self, links: HashMap::new(), found: Interrupts::default() };
        let ports =
            self.modules.iter().enumerate().flat_map(|(i, m)| m.ports.iter().map(move |p| (Some(i), p)));
        for (module, port) in ports.chain(self.external_ports.iter().map(|p| (None, p))) {
            for c in &port.connections {
                let other = (c.module.as_deref().and_then(|m| self.by_path.get(m).copied()), c.port.as_str());
                let this = (module, port.name.as_str());
                walker.links.entry(this).or_default().push(other);
                walker.links.entry(other).or_default().push(this);
            }
        }
        let Some(ps) = self.processor else { return Ok(walker.found) };
        let inputs: &[(&str, &[(u32, u32)])] = match self.family()? {
            Family::Zynq => &[("IRQ_F2P", &[(61, 8), (84, 8)])],
            Family::ZynqMp => &[("pl_ps_irq0", &[(121, 8)]), ("pl_ps_irq1", &[(136, 8)])],
        };
        let mut offset = 0;
        for (input, groups) in inputs {
            let raw: Vec<u32> = groups.iter().flat_map(|&(base, n)| base..base + n).collect();
            if self.modules[ps].ports.iter().any(|p| p.name == *input) {
                for (bit, &irq) in raw.iter().enumerate() {
                    let at = Spot { module: Some(ps), port: input, bit: bit as u32 };
                    walker.walk(at, None, offset + bit as u32, Some(irq), &mut Vec::new())?;
                }
            }
            offset += raw.len() as u32;
        }
        let mut found = walker.found;
        // As PYNQ's `_update_pr_intr_pins`.
        for (edge, inside) in &self.pin_renames {
            if let Some(line) = found.pins.remove(edge) {
                found.pins.insert(inside.clone(), line);
            }
        }
        Ok(found)
    }

    /// The PS GPIO lines of the design, by the name of the block they go through, as PYNQ's
    /// `gpio_dict`: found by following the ports of the processor's `GPIO_0` interface.
    pub fn gpio(&self) -> BTreeMap<String, GpioLine> {
        let mut found = BTreeMap::new();
        let Some(ps) = self.processor() else { return found };
        let Some(bus) = ps.interfaces.iter().find(|i| i.name == "GPIO_0") else { return found };
        for (_, physical) in &bus.port_maps {
            let Some(port) = ps.ports.iter().find(|p| &p.name == physical) else { continue };
            for connection in &port.connections {
                let Some(core) = connection.module.as_deref().and_then(|m| self.module(m).ok()) else {
                    continue;
                };
                let mut pins = Vec::new();
                if let Some(dout) = core.ports.iter().find(|p| p.name == "Dout") {
                    pins.push(format!("{}/Dout", core.path));
                    pins.extend(
                        dout.connections
                            .iter()
                            .filter_map(|c| Some(format!("{}/{}", c.module.as_ref()?, c.port))),
                    );
                }
                let index = core.parameters.int("DIN_FROM").map_or(999, |i| i as u32);
                found.insert(core.name().to_owned(), GpioLine { index, pins });
            }
        }
        found
    }

    /// This design with `partial`, a design for the partial region `region`, in that region: PYNQ's
    /// `update_partial_region`. The modules of the partial design get paths under `region`, and what
    /// was in the region before is gone.
    pub fn with_partial(&self, region: &str, partial: &Design) -> Result<Design> {
        let region = region.trim_matches('/');
        let inside = |path: &str| path.strip_prefix(region).is_some_and(|rest| rest.starts_with('/'));
        if !self.modules.iter().any(|m| m.path == region || inside(&m.path)) {
            return Err(Error::NotFound { kind: "partial region", name: region.to_owned() });
        }
        let mut modules: Vec<Module> = self.modules.iter().filter(|m| !inside(&m.path)).cloned().collect();
        let prefix = |path: &str| format!("{region}/{path}");
        for m in modules.iter_mut() {
            if m.path == region {
                // Its address ranges belong to what is loaded into it.
                m.segments.clear();
            }
        }
        for m in &partial.modules {
            let mut m = m.clone();
            m.path = prefix(&m.path);
            for c in m.ports.iter_mut().flat_map(|p| p.connections.iter_mut()) {
                c.module = c.module.as_deref().map(prefix);
            }
            modules.push(m);
        }
        let mut pin_renames = self.pin_renames.clone();
        pin_renames.retain(|edge, _| !edge.starts_with(&format!("{region}/")));
        for port in &partial.external_ports {
            let edge = prefix(&port.name);
            let candidates = port
                .connections
                .iter()
                .filter_map(|c| Some(format!("{}/{}", prefix(c.module.as_ref()?), c.port)));
            let deepest =
                candidates.chain([edge.clone()]).max_by_key(|p| p.matches('/').count()).unwrap_or_default();
            if deepest != edge {
                pin_renames.insert(edge, deepest);
            }
        }
        let by_path = modules.iter().enumerate().map(|(i, m)| (m.path.clone(), i)).collect();
        let processor = self.processor().and_then(|ps| modules.iter().position(|m| m.path == ps.path));
        Ok(Design { modules, by_path, processor, pin_renames, ..self.clone() })
    }

    /// The interfaces on the other side of the bus that `interface` of `module` is connected to.
    ///
    /// This is the direct connection. Register slices and similar IP are not skipped.
    pub fn peers<'a>(
        &'a self,
        module: &'a Module,
        interface: &str,
    ) -> Result<impl Iterator<Item = (&'a Module, &'a Interface)>> {
        let this = module.interface(interface)?;
        let connected = move |other: &&Interface| {
            this.net.is_some()
                && other.net == this.net
                && other.role != this.role
                && other.role != Role::Monitor
        };
        Ok(self.modules.iter().flat_map(move |m| m.interfaces.iter().filter(connected).map(move |i| (m, i))))
    }

    /// The frequency in Hz at which a clock port of `module` runs, if the design records it.
    pub fn clock_hz(&self, module: &Module, port: &str) -> Result<Option<f64>> {
        let port = find("clock port", &module.clocks, port, |c| &c.name)?;
        if port.is_output || port.net.is_none() {
            return Ok(port.hz);
        }
        let source = self.modules.iter().flat_map(|m| &m.clocks).find(|c| c.is_output && c.net == port.net);
        Ok(source.and_then(|c| c.hz).or(port.hz))
    }

    /// The four clocks from the processing system to the programmable logic.
    pub fn pl_clocks(&self) -> Result<[PlClock; 4]> {
        let ps = self.processor().ok_or_else(|| Error::Unsupported("designs without a processor".into()))?;
        let zynq = self.family()? == Family::Zynq;
        let clock = |i: usize| -> Result<PlClock> {
            let (enable, mhz, divisor, source) = if zynq {
                (
                    format!("PCW_FPGA_FCLK{i}_ENABLE"),
                    format!("PCW_ACT_FPGA{i}_PERIPHERAL_FREQMHZ"),
                    format!("PCW_FCLK{i}_PERIPHERAL_DIVISOR"),
                    format!("PCW_FCLK{i}_PERIPHERAL_CLKSRC"),
                )
            } else {
                let register = format!("PSU__CRL_APB__PL{i}_REF_CTRL__");
                (
                    format!("PSU__FPGA_PL{i}_ENABLE"),
                    format!("{register}ACT_FREQMHZ"),
                    format!("{register}DIVISOR"),
                    format!("{register}SRCSEL"),
                )
            };
            let p = &ps.parameters;
            Ok(PlClock {
                enabled: p.int(&enable)? == 1,
                mhz: if p.contains(&mhz) { Some(p.parse(&mhz)?) } else { None },
                divisors: [p.parse(&format!("{divisor}0"))?, p.parse(&format!("{divisor}1"))?],
                source: p.get(&source)?.to_owned(),
            })
        };
        Ok([clock(0)?, clock(1)?, clock(2)?, clock(3)?])
    }
}

/// The interrupt signals of a design: see [`Design::interrupts`].
#[derive(Clone, Debug, Default)]
pub struct Interrupts {
    /// Interrupt signals of IP, by `module/port`.
    pub pins: BTreeMap<String, InterruptLine>,
    /// AXI interrupt controllers, by path, and where their own output arrives.
    pub controllers: BTreeMap<String, InterruptLine>,
}

type End<'a> = (Option<usize>, &'a str);

/// One bit of a port.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Spot<'a> {
    module: Option<usize>,
    port: &'a str,
    bit: u32,
}

/// pynqmetadata's `_interrupt_metadata`.
struct Walker<'a> {
    design: &'a Design,
    links: HashMap<End<'a>, Vec<End<'a>>>,
    found: Interrupts,
}

impl<'a> Walker<'a> {
    fn port(&self, module: usize, name: &str) -> Option<&'a Port> {
        self.design.modules[module].ports.iter().find(|p| p.name == name)
    }

    fn walk(
        &mut self,
        at: Spot<'a>,
        parent: Option<&str>,
        index: u32,
        raw_irq: Option<u32>,
        visited: &mut Vec<Spot<'a>>,
    ) -> Result<()> {
        let width = match at.module {
            Some(m) => self.port(m, at.port).map_or(1, |p| p.width),
            None => self.design.external_ports.iter().find(|p| p.name == at.port).map_or(1, |p| p.width),
        };
        if at.bit >= width || visited.contains(&at) {
            return Ok(());
        }
        visited.push(at);
        let result = self.visit(at, width, parent, index, raw_irq, visited);
        visited.pop();
        result
    }

    fn visit(
        &mut self,
        at: Spot<'a>,
        width: u32,
        parent: Option<&str>,
        index: u32,
        raw_irq: Option<u32>,
        visited: &mut Vec<Spot<'a>>,
    ) -> Result<()> {
        let design = self.design;
        let line = || InterruptLine {
            controller: parent.map(str::to_owned),
            index,
            raw_irq: if parent.is_none() { raw_irq } else { None },
        };
        if let Some(m) = at.module.filter(|&m| Some(m) != design.processor) {
            let module = &design.modules[m];
            if module.vlnv.name == "xlconcat" && at.port == "dout" {
                let mut inputs: Vec<(u32, &Port)> = module
                    .ports
                    .iter()
                    .filter_map(|p| Some((p.name.strip_prefix("In")?.parse().ok()?, p)))
                    .collect();
                inputs.sort_by_key(|(n, _)| *n);
                let mut offset = 0;
                for (_, input) in inputs {
                    if (offset..offset + input.width).contains(&at.bit) {
                        let next = Spot { module: Some(m), port: &input.name, bit: at.bit - offset };
                        return self.walk(next, parent, index, raw_irq, visited);
                    }
                    offset += input.width;
                }
                return Ok(());
            }
            if module.vlnv.name == "axi_intc" && (at.port == "irq" || at.port == "interrupt") {
                let entry = line();
                let expand = match self.found.controllers.get(&module.path) {
                    Some(previous) if *previous != entry => {
                        return Err(Error::Hwh(format!("conflicting interrupt routes for {}", module.path)))
                    }
                    Some(_) => false,
                    None => true,
                };
                self.found.controllers.insert(module.path.clone(), entry);
                if expand {
                    let inputs = self.port(m, "intr").map_or(0, |p| p.width);
                    for child in 0..inputs {
                        let next = Spot { module: Some(m), port: "intr", bit: child };
                        self.walk(next, Some(&module.path), child, None, &mut Vec::new())?;
                    }
                }
                return Ok(());
            }
            if width == 1 {
                let path = format!("{}/{}", module.path, at.port);
                let entry = line();
                if self.found.pins.get(&path).is_some_and(|previous| *previous != entry) {
                    return Err(Error::Hwh(format!("conflicting interrupt routes for {path}")));
                }
                self.found.pins.insert(path, entry);
            }
        }
        let others = self.links.get(&(at.module, at.port)).cloned().unwrap_or_default();
        for (module, port) in others {
            self.walk(Spot { module, port, bit: at.bit }, parent, index, raw_irq, visited)?;
        }
        Ok(())
    }
}

impl Module {
    /// The last part of the path, such as `decimator` for `radio/decimator`.
    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }

    /// Finds a bus interface by name.
    pub fn interface(&self, name: &str) -> Result<&Interface> {
        find("interface", &self.interfaces, name, |i| &i.name)
    }

    /// Finds the address range answered by the given interface of this IP.
    ///
    /// Fails if the interface has several ranges. Look through [`Module::segments`] for those.
    pub fn segment(&self, interface: &str) -> Result<&Segment> {
        let found = find("addressable interface", &self.segments, interface, |s| &s.interface)?;
        if self.segments.iter().filter(|s| s.interface == interface).count() > 1 {
            return Err(Error::Ambiguous(interface.to_owned()));
        }
        Ok(found)
    }
}

impl Vlnv {
    /// Whether this type is covered by `pattern`: `vendor:library:name`, optionally with a version.
    ///
    /// The version can be shortened: `2.0` covers `2.0.0` and `2.0.1`, but not `2.1`.
    pub fn matches(&self, pattern: &str) -> bool {
        let mut parts = pattern.splitn(4, ':');
        let same = [&self.vendor, &self.library, &self.name].iter().all(|p| parts.next() == Some(p.as_str()));
        same && parts.next().is_none_or(|version| {
            let rest = self.version.strip_prefix(version);
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        })
    }
}

impl Segment {
    /// Maps the whole range.
    ///
    /// # Safety
    ///
    /// The programmable logic must contain this design, and keep it for as long as the window or
    /// anything derived from it is in use. See [`Mmio::map`].
    pub unsafe fn map(&self) -> Result<Mmio> {
        // SAFETY: passed on to the caller.
        unsafe { Mmio::map(self.base, self.len()?) }
    }

    pub(crate) fn len(&self) -> Result<usize> {
        usize::try_from(self.size)
            .map_err(|_| Error::Unsupported(format!("mapping {:#x} bytes at once", self.size)))
    }

    /// Finds a register by name.
    pub fn register(&self, name: &str) -> Result<&Register> {
        find("register", &self.registers, name, |r| &r.name)
    }
}

impl Register {
    /// Returns a handle to this register, given a window that covers its segment.
    pub fn bind(&self, segment: &Mmio) -> Result<Reg> {
        if self.width > 32 {
            return Err(Error::Unsupported(format!("{}-bit register {}", self.width, self.name)));
        }
        segment.reg(usize::try_from(self.offset).unwrap_or(usize::MAX))
    }

    /// Finds a field by name.
    pub fn field(&self, name: &str) -> Result<&RegisterField> {
        find("register field", &self.fields, name, |f| &f.name)
    }
}

impl RegisterField {
    /// Returns a handle to this field, given the handle of its register.
    pub fn bind(&self, register: &Reg) -> Result<BitField> {
        register.field(self.offset, self.width)
    }
}

impl Parameters {
    /// Returns a parameter as written.
    pub fn get(&self, name: &str) -> Result<&str> {
        match self.0.get(name) {
            Some(value) => Ok(value),
            None => Err(Error::NotFound { kind: "parameter", name: name.to_owned() }),
        }
    }

    /// Returns a parameter as an unsigned integer. Accepts decimal and `0x` hexadecimal.
    pub fn int(&self, name: &str) -> Result<u64> {
        let text = self.get(name)?;
        int(text).ok_or_else(|| Self::invalid(name, text))
    }

    /// Returns a parameter converted with [`FromStr`].
    pub fn parse<T: FromStr>(&self, name: &str) -> Result<T> {
        let text = self.get(name)?;
        text.trim().parse().map_err(|_| Self::invalid(name, text))
    }

    /// Whether there is a parameter with this name.
    pub fn contains(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    /// All names and values, sorted by name.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    fn invalid(name: &str, value: &str) -> Error {
        Error::Hwh(format!("parameter {name} has unexpected value {value:?}"))
    }

    /// Collects the `PARAMETER` children of `parent`.
    fn read(parent: Node) -> Self {
        let entry = |p: Node| Some((p.attribute("NAME")?.to_owned(), p.attribute("VALUE")?.to_owned()));
        Self(children(parent, "PARAMETER").filter_map(entry).collect())
    }
}

impl FromStr for Vlnv {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        let parts: Vec<&str> = s.split(':').collect();
        let [vendor, library, name, version] = parts[..] else {
            return Err(Error::Hwh(format!("expected vendor:library:name:version, found {s:?}")));
        };
        Ok(Self {
            vendor: vendor.into(),
            library: library.into(),
            name: name.into(),
            version: version.into(),
        })
    }
}

impl fmt::Display for Vlnv {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}:{}:{}", self.vendor, self.library, self.name, self.version)
    }
}

/// `MODTYPE` of the modules that are processing systems.
const PROCESSORS: [&str; 7] =
    ["processing_system7", "zynq_ultra_ps_e", "versal_cips", "pspmc", "ps_wizard", "ps11", "pmcps"];

impl FromStr for Design {
    type Err = Error;

    /// Parses the text of a handoff file.
    fn from_str(text: &str) -> Result<Self> {
        let doc = Document::parse(text)?;
        let root = doc.root_element();
        let info = child(root, "SYSTEMINFO").ok_or_else(|| Error::Hwh("no SYSTEMINFO".into()))?;

        let nodes: Vec<Node> = root.descendants().filter(|n| n.has_tag_name("MODULE")).collect();
        let mut modules = Vec::with_capacity(nodes.len());
        let mut by_path = HashMap::with_capacity(nodes.len());
        // MEMRANGE refers to modules by INSTANCE, which is unique but is not the path.
        let mut by_instance = HashMap::with_capacity(nodes.len());
        let mut processor = None;
        for (i, &node) in nodes.iter().enumerate() {
            let module = read_module(node)?;
            let instance = attr(node, "INSTANCE")?;
            if by_path.insert(module.path.clone(), i).is_some() || by_instance.insert(instance, i).is_some() {
                return Err(Error::Hwh(format!("more than one module is called {instance:?}")));
            }
            if processor.is_none() && node.attribute("MODTYPE").is_some_and(|t| PROCESSORS.contains(&t)) {
                processor = Some(i);
            }
            modules.push(module);
        }

        // A partial design has no processor; its address ranges are then anywhere in the file.
        let ranges: Vec<Node> = match processor {
            Some(ps) => child(nodes[ps], "MEMORYMAP").iter().flat_map(|m| children(*m, "MEMRANGE")).collect(),
            None => root.descendants().filter(|n| n.has_tag_name("MEMRANGE")).collect(),
        };
        {
            for range in ranges {
                // Ranges can lead out of the design, for example to a partial region.
                let Some(&target) = by_instance.get(attr(range, "INSTANCE")?) else { continue };
                modules[target].segments.extend(read_segments(range, nodes[target])?);
            }
        }

        let mut external_ports =
            child(root, "EXTERNALPORTS").map(read_ports_of).transpose()?.unwrap_or_default();
        // Connections name modules by instance. Anything else is the design itself.
        let paths: Vec<String> = modules.iter().map(|m| m.path.clone()).collect();
        let ports = modules.iter_mut().flat_map(|m| m.ports.iter_mut()).chain(external_ports.iter_mut());
        for connection in ports.flat_map(|p| p.connections.iter_mut()) {
            let instance = connection.module.take();
            connection.module = instance.and_then(|i| by_instance.get(i.as_str())).map(|&i| paths[i].clone());
        }

        Ok(Self {
            name: info.attribute("NAME").unwrap_or_default().to_owned(),
            device: info.attribute("DEVICE").unwrap_or_default().to_owned(),
            board: info.attribute("BOARD").map(str::to_owned),
            modules,
            by_path,
            processor,
            external_ports,
            pin_renames: BTreeMap::new(),
        })
    }
}

fn read_module(node: Node) -> Result<Module> {
    let path = attr(node, "FULLNAME")?.trim_start_matches('/').to_owned();
    let vlnv = match node.attribute("VLNV") {
        Some(vlnv) => vlnv.parse()?,
        // A block design container is not an IP and has no type of its own.
        None if node.attribute("BDTYPE") == Some("BLOCK_CONTAINER") => "xilinx.com:bdc:bdc:1.0".parse()?,
        None => return Err(Error::Hwh(format!("module {path:?} has no VLNV"))),
    };

    let interfaces = child(node, "BUSINTERFACES")
        .iter()
        .flat_map(|n| children(*n, "BUSINTERFACE"))
        .map(|bus| {
            Ok(Interface {
                name: attr(bus, "NAME")?.to_owned(),
                vlnv: bus.attribute("VLNV").map(str::parse).transpose()?,
                role: match bus.attribute("TYPE") {
                    Some("MASTER" | "INITIATOR") => Role::Manager,
                    Some("SLAVE" | "TARGET") => Role::Subordinate,
                    _ => Role::Monitor,
                },
                net: net(bus, "BUSNAME"),
                parameters: Parameters::read(bus),
                port_maps: child(bus, "PORTMAPS")
                    .iter()
                    .flat_map(|m| children(*m, "PORTMAP"))
                    .map(|m| Ok((attr(m, "LOGICAL")?.to_owned(), attr(m, "PHYSICAL")?.to_owned())))
                    .collect::<Result<_>>()?,
            })
        })
        .collect::<Result<_>>()?;

    let ports = read_ports(node)?;
    let clocks = child(node, "PORTS")
        .iter()
        .flat_map(|n| children(*n, "PORT"))
        .filter(|p| p.attribute("SIGIS").is_some_and(|s| s.eq_ignore_ascii_case("clk")))
        .map(|port| {
            Ok(ClockPort {
                name: attr(port, "NAME")?.to_owned(),
                is_output: port.attribute("DIR") == Some("O"),
                net: net(port, "SIGNAME"),
                hz: port.attribute("CLKFREQUENCY").and_then(|f| f.parse().ok()),
            })
        })
        .collect::<Result<_>>()?;

    Ok(Module {
        path,
        vlnv,
        parameters: child(node, "PARAMETERS").map(Parameters::read).unwrap_or_default(),
        interfaces,
        clocks,
        ports,
        segments: Vec::new(),
    })
}

fn read_ports(node: Node) -> Result<Vec<Port>> {
    child(node, "PORTS").map(read_ports_of).transpose().map(Option::unwrap_or_default)
}

fn read_ports_of(ports: Node) -> Result<Vec<Port>> {
    children(ports, "PORT")
        .map(|port| {
            let bit = |name| port.attribute(name).and_then(|v| v.parse::<i64>().ok());
            let width = match (bit("LEFT"), bit("RIGHT")) {
                (Some(l), Some(r)) => (l - r).unsigned_abs() as u32 + 1,
                _ => 1,
            };
            let connections = child(port, "CONNECTIONS")
                .iter()
                .flat_map(|c| children(*c, "CONNECTION"))
                .map(|c| {
                    // Resolved from instance names to paths once all modules are known.
                    let module = c.attribute("INSTANCE").filter(|i| !i.is_empty()).map(str::to_owned);
                    Ok(Connection { module, port: attr(c, "PORT")?.to_owned() })
                })
                .collect::<Result<_>>()?;
            Ok(Port {
                name: attr(port, "NAME")?.to_owned(),
                is_output: port.attribute("DIR") == Some("O"),
                net: net(port, "SIGNAME"),
                width,
                connections,
            })
        })
        .collect()
}

/// Reads one `MEMRANGE` of the processor. A NoC can offer it through several interfaces.
fn read_segments(range: Node, target: Node) -> Result<Vec<Segment>> {
    let address = |name| {
        let text = attr(range, name)?;
        int(text).ok_or_else(|| Error::Hwh(format!("{name} has unexpected value {text:?}")))
    };
    let (base, high) = (address("BASEVALUE")?, address("HIGHVALUE")?);
    let size = high
        .checked_sub(base)
        .and_then(|n| n.checked_add(1))
        .ok_or_else(|| Error::Hwh(format!("invalid address range {base:#x} to {high:#x}")))?;
    let kind = match attr(range, "MEMTYPE")? {
        "REGISTER" => SegmentKind::Register,
        "MEMORY" => SegmentKind::Memory,
        other => return Err(Error::Hwh(format!("unknown MEMTYPE {other:?}"))),
    };
    attr(range, "SLAVEBUSINTERFACE")?
        .split(':')
        .filter(|interface| !interface.is_empty())
        .map(|interface| {
            Ok(Segment {
                interface: interface.to_owned(),
                manager_interface: range.attribute("MASTERBUSINTERFACE").unwrap_or_default().to_owned(),
                block: range.attribute("ADDRESSBLOCK").unwrap_or_default().to_owned(),
                base,
                size,
                kind,
                registers: read_registers(target, interface)?,
            })
        })
        .collect()
}

/// Reads the registers that `module` describes for one of its interfaces.
fn read_registers(module: Node, interface: &str) -> Result<Vec<Register>> {
    child(module, "ADDRESSBLOCKS")
        .iter()
        .flat_map(|n| children(*n, "ADDRESSBLOCK"))
        // Vivado does not always use the same case here as in BUSINTERFACE.
        .filter(|b| b.attribute("INTERFACE").is_some_and(|i| i.eq_ignore_ascii_case(interface)))
        .filter_map(|b| child(b, "REGISTERS"))
        .flat_map(|n| children(n, "REGISTER"))
        .map(|reg| {
            Ok(Register {
                name: attr(reg, "NAME")?.to_owned(),
                description: property(reg, "DESCRIPTION").unwrap_or_default().to_owned(),
                offset: int_property(reg, "ADDRESS_OFFSET")?,
                width: small(int_property(reg, "SIZE")?)?,
                fields: child(reg, "FIELDS")
                    .iter()
                    .flat_map(|n| children(*n, "FIELD"))
                    .map(|field| {
                        Ok(RegisterField {
                            name: attr(field, "NAME")?.to_owned(),
                            description: property(field, "DESCRIPTION").unwrap_or_default().to_owned(),
                            offset: small(int_property(field, "BIT_OFFSET")?)?,
                            width: small(int_property(field, "BIT_WIDTH")?)?,
                        })
                    })
                    .collect::<Result<_>>()?,
            })
        })
        .collect()
}

fn children<'a, 'i: 'a>(node: Node<'a, 'i>, tag: &'static str) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children().filter(move |n| n.has_tag_name(tag))
}

fn child<'a, 'i: 'a>(node: Node<'a, 'i>, tag: &'static str) -> Option<Node<'a, 'i>> {
    children(node, tag).next()
}

fn attr<'a>(node: Node<'a, '_>, name: &str) -> Result<&'a str> {
    node.attribute(name).ok_or_else(|| Error::Hwh(format!("{} without {name}", node.tag_name().name())))
}

/// The value of a `<PROPERTY NAME="..." VALUE="..."/>` child.
fn property<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    children(node, "PROPERTY").find(|p| p.attribute("NAME") == Some(name))?.attribute("VALUE")
}

fn int_property(node: Node, name: &str) -> Result<u64> {
    property(node, name).and_then(int).ok_or_else(|| {
        let owner = node.attribute("NAME").unwrap_or_default();
        Error::Hwh(format!("{} {owner:?} has no valid {name}", node.tag_name().name()))
    })
}

/// The name of a connection, or `None` if there is none.
fn net(node: Node, attribute: &str) -> Option<String> {
    node.attribute(attribute)
        .filter(|n| {
            !n.is_empty() && !n.eq_ignore_ascii_case("__NOC__") && !n.eq_ignore_ascii_case("unconnected")
        })
        .map(str::to_owned)
}

fn int(text: &str) -> Option<u64> {
    let text = text.trim();
    match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(hex) => u64::from_str_radix(hex, 16).ok(),
        None => text.parse().ok(),
    }
}

fn small(value: u64) -> Result<u32> {
    u32::try_from(value).map_err(|_| Error::Hwh(format!("{value} is too large")))
}

fn find<'a, T>(kind: &'static str, items: &'a [T], name: &str, key: impl Fn(&T) -> &String) -> Result<&'a T> {
    items.iter().find(|item| key(item) == name).ok_or_else(|| Error::NotFound { kind, name: name.to_owned() })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A generator with two register windows, fed by a clocking IP and streaming into a FIFO.
    pub(crate) const DESIGN: &str = r#"<?xml version="1.0"?>
<EDKSYSTEM>
  <SYSTEMINFO NAME="demo" DEVICE="xczu49dr" BOARD="xilinx.com:zcu216:part0:2.0"/>
  <MODULES>
    <MODULE FULLNAME="/ps" INSTANCE="ps" MODTYPE="zynq_ultra_ps_e" VLNV="xilinx.com:ip:zynq_ultra_ps_e:3.5">
      <MEMORYMAP>
        <MEMRANGE INSTANCE="rf_gen" MEMTYPE="REGISTER" BASEVALUE="0xA0001000" HIGHVALUE="0xA0001FFF"
                  MASTERBUSINTERFACE="M_AXI" SLAVEBUSINTERFACE="s_lite"/>
        <MEMRANGE INSTANCE="rf_gen" MEMTYPE="REGISTER" BASEVALUE="0xA0040000" HIGHVALUE="0xA007FFFF"
                  MASTERBUSINTERFACE="M_AXI" SLAVEBUSINTERFACE="s_full"/>
        <MEMRANGE INSTANCE="elsewhere" MEMTYPE="REGISTER" BASEVALUE="0x0" HIGHVALUE="0xF"
                  MASTERBUSINTERFACE="M_AXI" SLAVEBUSINTERFACE="s"/>
      </MEMORYMAP>
    </MODULE>
    <MODULE FULLNAME="/rf/gen" INSTANCE="rf_gen" VLNV="example.org:user:gen:1.0">
      <PARAMETERS>
        <PARAMETER NAME="Depth" VALUE="12"/><PARAMETER NAME="Seed" VALUE="0x10"/>
      </PARAMETERS>
      <PORTS>
        <PORT NAME="aclk" DIR="I" SIGIS="clk" SIGNAME="fast"/>
        <PORT NAME="loose" DIR="I" SIGIS="clk"/>
      </PORTS>
      <BUSINTERFACES>
        <BUSINTERFACE NAME="m_axis" TYPE="INITIATOR" VLNV="xilinx.com:interface:axis:1.0" BUSNAME="stream">
          <PARAMETER NAME="Depth" VALUE="99"/>
        </BUSINTERFACE>
        <BUSINTERFACE NAME="m_open" TYPE="MASTER" VLNV="xilinx.com:interface:axis:1.0" BUSNAME="__NOC__"/>
      </BUSINTERFACES>
      <ADDRESSBLOCKS>
        <ADDRESSBLOCK INTERFACE="S_LITE"><REGISTERS><REGISTER NAME="CTRL">
          <PROPERTY NAME="ADDRESS_OFFSET" VALUE="0x4"/><PROPERTY NAME="SIZE" VALUE="32"/>
          <FIELDS><FIELD NAME="GO">
            <PROPERTY NAME="BIT_OFFSET" VALUE="31"/><PROPERTY NAME="BIT_WIDTH" VALUE="1"/>
          </FIELD></FIELDS>
        </REGISTER></REGISTERS></ADDRESSBLOCK>
      </ADDRESSBLOCKS>
    </MODULE>
    <MODULE FULLNAME="/rf/fifo" INSTANCE="rf_fifo" VLNV="xilinx.com:ip:axis_data_fifo:2.0">
      <PARAMETERS><PARAMETER NAME="C_FIFO_DEPTH" VALUE="512"/></PARAMETERS>
      <BUSINTERFACES>
        <BUSINTERFACE NAME="S_AXIS" TYPE="TARGET" VLNV="xilinx.com:interface:axis:1.0" BUSNAME="stream"/>
        <BUSINTERFACE NAME="S_OPEN" TYPE="TARGET" VLNV="xilinx.com:interface:axis:1.0" BUSNAME="__NOC__"/>
      </BUSINTERFACES>
    </MODULE>
    <MODULE FULLNAME="/clocks" INSTANCE="clocks" VLNV="xilinx.com:ip:clk_wiz:6.0">
      <PORTS><PORT NAME="out1" DIR="O" SIGIS="clk" SIGNAME="fast" CLKFREQUENCY="491520000"/></PORTS>
    </MODULE>
  </MODULES>
</EDKSYSTEM>"#;

    #[test]
    fn keeps_every_window_of_an_ip() {
        let design: Design = DESIGN.parse().unwrap();
        let gen = design.module("/rf/gen").unwrap();
        assert_eq!(gen.name(), "gen");
        let lite = gen.segment("s_lite").unwrap();
        let full = gen.segment("s_full").unwrap();
        assert_eq!((lite.base, lite.size), (0xA000_1000, 0x1000));
        assert_eq!((full.base, full.size), (0xA004_0000, 0x4_0000));
        assert!(full.registers.is_empty());
        assert_eq!(design.addressable().count(), 1);

        let mmio = Mmio::anonymous(lite.size as usize).unwrap();
        let ctrl = lite.register("CTRL").unwrap();
        ctrl.field("GO").unwrap().bind(&ctrl.bind(&mmio).unwrap()).unwrap().write(1);
        assert_eq!(mmio.read(4).unwrap(), 0x8000_0000);
    }

    #[test]
    fn follows_connections() {
        let design: Design = DESIGN.parse().unwrap();
        let gen = design.module("rf/gen").unwrap();
        let peers: Vec<_> =
            design.peers(gen, "m_axis").unwrap().map(|(m, i)| (m.path.as_str(), i.name.as_str())).collect();
        assert_eq!(peers, [("rf/fifo", "S_AXIS")]);
        assert_eq!(design.peers(gen, "m_open").unwrap().count(), 0);
        assert_eq!(design.clock_hz(gen, "aclk").unwrap(), Some(491_520_000.0));
        assert_eq!(design.clock_hz(gen, "loose").unwrap(), None);
    }

    #[test]
    fn parameters_keep_ip_and_interface_apart() {
        let design: Design = DESIGN.parse().unwrap();
        let gen = design.module("rf/gen").unwrap();
        assert_eq!(gen.parameters.parse::<u32>("Depth").unwrap(), 12);
        assert_eq!(gen.parameters.int("Seed").unwrap(), 16);
        assert_eq!(gen.interface("m_axis").unwrap().parameters.get("Depth").unwrap(), "99");
        assert!(gen.parameters.parse::<u32>("Seed").is_err());
    }

    #[test]
    fn reports_what_is_wrong() {
        let design: Design = DESIGN.parse().unwrap();
        let error = design.module("dma").unwrap_err().to_string();
        assert_eq!(error, r#"no IP named "dma""#);
        assert!(design.pl_clocks().is_err());

        let broken =
            |from: &str, to: &str| DESIGN.replace(from, to).parse::<Design>().unwrap_err().to_string();
        assert!(broken("0xA0001FFF", "0xA0000FFF").contains("invalid address range"));
        assert!(broken("0xA0001FFF", "lots").contains("HIGHVALUE"));
        assert!(broken("rf_fifo", "rf_gen").contains("more than one module"));
        assert!(broken("</MODULES>", "").contains("XML"));
    }

    #[test]
    fn versions_can_be_shortened() {
        let vlnv: Vlnv = "vlsi:ip:gen:2.0.0".parse().unwrap();
        for pattern in ["vlsi:ip:gen", "vlsi:ip:gen:2", "vlsi:ip:gen:2.0", "vlsi:ip:gen:2.0.0"] {
            assert!(vlnv.matches(pattern), "{pattern}");
        }
        for pattern in ["vlsi:ip:ge", "vlsi:ip", "vlsi:ip:gen:2.0.0.1", "vlsi:ip:gen:2.1", "other:ip:gen", ""]
        {
            assert!(!vlnv.matches(pattern), "{pattern}");
        }
        let ten: Vlnv = "vlsi:ip:gen:10.0".parse().unwrap();
        assert!(!ten.matches("vlsi:ip:gen:1"));
    }

    #[test]
    fn does_not_guess_between_ranges() {
        let text = DESIGN.replace(r#"SLAVEBUSINTERFACE="s_full""#, r#"SLAVEBUSINTERFACE="s_lite""#);
        let design: Design = text.parse().unwrap();
        let gen = design.module("rf/gen").unwrap();
        assert_eq!(gen.segments.len(), 2);
        assert!(matches!(gen.segment("s_lite"), Err(Error::Ambiguous(_))));
    }
}
