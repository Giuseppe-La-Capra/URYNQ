//! Loading a design. The steps and their register addresses are those of PYNQ.

use std::{
    fs::File,
    io::Read,
    path::Path,
    time::{Duration, Instant},
};

use crate::{
    bitstream::Bitstream,
    clocks::Clocks,
    hwh::{Family, Module},
    system::System,
    Design, Error, Result,
};

/// What this crate loaded last, for the next process that loads something. Cleared at boot.
const RECORD: &str = "run/urynq-loaded";
const FPGA_MANAGER: &str = "sys/class/fpga_manager/fpga0";
const DEVICE_TREES: &str = "sys/kernel/config/device-tree/overlays";

const SHUTDOWN_MANAGERS: [&str; 2] =
    ["xilinx.com:ip:pr_axi_shutdown_manager", "xilinx.com:ip:dfx_axi_shutdown_manager"];
const SHUTDOWN_TIMEOUT: Duration = Duration::from_millis(100);

/// The files of a design.
pub(crate) struct Files {
    /// Name of the files, without the extension.
    name: String,
    bitstream: Bitstream,
    design: Design,
    device_tree: Option<Vec<u8>>,
}

impl Files {
    pub(crate) fn read(bit: &Path) -> Result<Self> {
        let name = bit.file_stem().and_then(|name| name.to_str());
        let name = name.ok_or_else(|| Error::Bitstream(format!("{} is not a file name", bit.display())))?;
        let bitstream = Bitstream::from_file(bit)?;
        let design = Design::from_file(bit.with_extension("hwh"))?;
        let device_tree = bit.with_extension("dtbo");
        let device_tree = match std::fs::read(&device_tree) {
            Ok(data) => Some(data),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(source) => return Err(Error::File { path: device_tree, source }),
        };
        Ok(Self { name: name.to_owned(), bitstream, design, device_tree })
    }
}

/// A design that has been checked and is ready to be loaded.
pub(crate) struct Prepared {
    files: Files,
    family: Family,
    firmware: String,
    widths: Vec<PortWidth>,
}

/// Does everything that does not affect the programmable logic.
pub(crate) fn prepare(system: &System, files: Files) -> Result<Prepared> {
    let family = files.design.family()?;
    system.check_family(family)?;
    if !files.bitstream.is_for(&files.design.device) {
        return Err(Error::WrongDevice {
            design: files.bitstream.part.clone(),
            found: format!("{}, which the handoff file is for", files.design.device),
        });
    }
    files.design.pl_clocks()?;
    let widths = if family == Family::ZynqMp { port_widths(&files.design)? } else { Vec::new() };
    let firmware = format!("{}.bin", files.name);
    system.write(&format!("lib/firmware/{firmware}"), files.bitstream.to_firmware())?;
    Ok(Prepared { files, family, firmware, widths })
}

/// Replaces the design in the programmable logic.
pub(crate) fn run(system: &System, prepared: Prepared) -> Result<Design> {
    let Prepared { files, family, firmware, widths } = prepared;
    let design = files.design;

    // Drivers in the kernel must let go of the hardware before it disappears.
    let previous = Record::read(system);
    for name in &previous.device_trees {
        system.remove_dir(&format!("{DEVICE_TREES}/{name}"))?;
    }
    // Before touching the clocks: without its clock, a shutdown manager does not answer.
    for &address in &previous.shutdown_managers {
        shut_down(system, address)?;
    }
    Record::default().write(system)?;

    let clocks = Clocks::new(system, &design)?;
    for (i, clock) in design.pl_clocks()?.iter().enumerate().filter(|(_, clock)| clock.enabled) {
        let mhz = clock.mhz.ok_or_else(|| Error::Hwh(format!("PL clock {i} has no frequency")))?;
        clocks.set(i, mhz)?;
    }

    system.write(&format!("{FPGA_MANAGER}/flags"), "0")?;
    system.write(&format!("{FPGA_MANAGER}/firmware"), &firmware)?;
    log::info!("loaded {} for {:?}", files.name, family);
    for port in widths {
        port.apply(system)?;
    }

    let mut record = Record {
        shutdown_managers: design.modules().iter().filter_map(shutdown_manager).collect(),
        device_trees: Vec::new(),
    };
    if files.device_tree.is_some() {
        record.device_trees.push(files.name.clone());
    }
    record.write(system)?;
    if let Some(data) = files.device_tree {
        insert_device_tree(system, &files.name, &data)?;
    }
    Ok(design)
}

/// The address of the control registers, if `module` is a shutdown manager.
fn shutdown_manager(module: &Module) -> Option<u64> {
    if !SHUTDOWN_MANAGERS.iter().any(|pattern| module.vlnv.matches(pattern)) {
        return None;
    }
    let control = module.segments.iter().find(|s| s.interface.eq_ignore_ascii_case("S_AXI_CTRL"));
    control.or(module.segments.first()).map(|s| s.base)
}

/// Finishes the transfers through a shutdown manager and blocks new ones.
fn shut_down(system: &System, address: u64) -> Result<()> {
    let control = system.registers(address, 4)?.reg(0)?;
    control.write(1);
    let start = Instant::now();
    while control.read() != 0xF {
        if start.elapsed() > SHUTDOWN_TIMEOUT {
            log::warn!("the shutdown manager at {address:#x} did not finish");
            break;
        }
        std::hint::spin_loop();
    }
    Ok(())
}

/// The width of a port between the processing system and the programmable logic.
#[derive(Debug, PartialEq)]
struct PortWidth {
    address: u64,
    offset: u32,
    value: u32,
}

impl PortWidth {
    fn apply(&self, system: &System) -> Result<()> {
        system.registers(self.address, 4)?.reg(0)?.field(self.offset, 2)?.write(self.value);
        Ok(())
    }
}

/// The settings for all ports of a Zynq UltraScale+ design.
///
/// They are chosen when the board boots and may differ in the design; see
/// <https://adaptivesupport.amd.com/s/article/66295>.
fn port_widths(design: &Design) -> Result<Vec<PortWidth>> {
    let Some(ps) = design.processor() else { return Ok(Vec::new()) };
    // Returns the index of the width in `codes`, which are for 32, 64 and 128 bits.
    let code = |name: &str, codes: [u32; 3]| -> Result<Option<u32>> {
        if !ps.parameters.contains(name) {
            return Ok(None);
        }
        match ps.parameters.int(name)? {
            32 => Ok(Some(codes[0])),
            64 => Ok(Some(codes[1])),
            128 => Ok(Some(codes[2])),
            other => Err(Error::Hwh(format!("{name} is {other}"))),
        }
    };
    let mut widths = Vec::new();
    for (i, (address, offset)) in
        [(0xFD61_5000, 8), (0xFD61_5000, 10), (0xFF41_9000, 8)].into_iter().enumerate()
    {
        if let Some(value) = code(&format!("C_MAXIGP{i}_DATA_WIDTH"), [0, 1, 2])? {
            widths.push(PortWidth { address, offset, value });
        }
    }
    let inputs = [0xFD36_0000, 0xFD37_0000, 0xFD38_0000, 0xFD39_0000, 0xFD3A_0000, 0xFD3B_0000, 0xFF9B_0000];
    for (i, base) in inputs.into_iter().enumerate() {
        if let Some(value) = code(&format!("C_SAXIGP{i}_DATA_WIDTH"), [2, 1, 0])? {
            // Reading and writing are set separately.
            widths.extend([base, base + 0x14].map(|address| PortWidth { address, offset: 0, value }));
        }
    }
    Ok(widths)
}

fn insert_device_tree(system: &System, name: &str, data: &[u8]) -> Result<()> {
    let dir = format!("{DEVICE_TREES}/{name}");
    system.remove_dir(&dir)?;
    system.make_dir(&dir)?;
    let file = format!("{dir}/dtbo");
    let applied = system.write(&file, data).and_then(|()| {
        // Writing succeeds even if the kernel rejects the data; then it cannot be read back. All of it
        // has to be read at once.
        let path = system.path(&file);
        let mut found = vec![0; data.len() + 1];
        let read = File::open(&path).and_then(|mut file| file.read(&mut found));
        let read = read.map_err(|source| Error::File { path, source })?;
        let status = system.read(&format!("{dir}/status"))?;
        Ok(&found[..read] == data && status == b"applied\n")
    });
    match applied {
        Ok(true) => Ok(()),
        failed => {
            let _ = system.remove_dir(&dir);
            Err(failed.err().unwrap_or_else(|| Error::DeviceTree(name.to_owned())))
        }
    }
}

/// What has to be undone before the next design is loaded.
#[derive(Debug, Default, PartialEq)]
struct Record {
    shutdown_managers: Vec<u64>,
    device_trees: Vec<String>,
}

impl Record {
    fn read(system: &System) -> Self {
        let mut record = Self::default();
        let text = system.read(RECORD).unwrap_or_default();
        for line in String::from_utf8_lossy(&text).lines() {
            match line.split_once(' ') {
                Some(("shutdown", address)) => record.shutdown_managers.extend(address.parse::<u64>()),
                Some(("device-tree", name)) => record.device_trees.push(name.to_owned()),
                _ => {}
            }
        }
        record
    }

    fn write(&self, system: &System) -> Result<()> {
        let mut text = String::new();
        for address in &self.shutdown_managers {
            text += &format!("shutdown {address}\n");
        }
        for name in &self.device_trees {
            text += &format!("device-tree {name}\n");
        }
        system.write(RECORD, text)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        bitstream::tests::bit_file,
        hwh::tests::DESIGN,
        system::tests::{rejecting, simulated},
    };

    /// The test design with a complete processing system and a shutdown manager.
    pub(crate) fn design() -> Design {
        let mut parameters = String::from("<PARAMETERS>");
        let mut add =
            |name: &str, value: &str| parameters += &format!(r#"<PARAMETER NAME="{name}" VALUE="{value}"/>"#);
        add("PSU__PSS_REF_CLK__FREQMHZ", "33.333");
        for i in 0..4 {
            add(&format!("PSU__FPGA_PL{i}_ENABLE"), if i == 1 { "1" } else { "0" });
            add(&format!("PSU__CRL_APB__PL{i}_REF_CTRL__ACT_FREQMHZ"), "99.999");
            add(&format!("PSU__CRL_APB__PL{i}_REF_CTRL__DIVISOR0"), "15");
            add(&format!("PSU__CRL_APB__PL{i}_REF_CTRL__DIVISOR1"), "1");
            add(&format!("PSU__CRL_APB__PL{i}_REF_CTRL__SRCSEL"), "IOPLL");
        }
        add("C_MAXIGP1_DATA_WIDTH", "128");
        add("C_SAXIGP6_DATA_WIDTH", "32");
        parameters += "</PARAMETERS>";
        let text = DESIGN
            .replacen("<MEMORYMAP>", &format!("{parameters}<MEMORYMAP>"), 1)
            .replace("example.org:user:gen:1.0", "xilinx.com:ip:dfx_axi_shutdown_manager:1.0");
        text.parse().unwrap()
    }

    fn files(name: &str, device_tree: Option<&[u8]>) -> Files {
        Files {
            name: name.into(),
            bitstream: Bitstream::parse(&bit_file("xczu49dr-ffvf1760-2-e", &[1, 2, 3, 4])).unwrap(),
            design: design(),
            device_tree: device_tree.map(<[u8]>::to_vec),
        }
    }

    fn load(system: &System, files: Files) -> Result<Design> {
        run(system, prepare(system, files)?)
    }

    #[test]
    fn all_steps() {
        let system = simulated("load");
        let register = |address| system.registers(address, 4).unwrap().reg(0).unwrap();
        register(0xFF5E_0020).write(90 << 8 | 1 << 16);
        register(0xFD61_5000).write(0xFFFF_FFFF);
        load(&system, files("first", Some(b"tree"))).unwrap();

        assert_eq!(system.read("lib/firmware/first.bin").unwrap(), [4, 3, 2, 1]);
        assert_eq!(system.read("sys/class/fpga_manager/fpga0/firmware").unwrap(), b"first.bin");
        assert_eq!(system.read("sys/class/fpga_manager/fpga0/flags").unwrap(), b"0");
        // Only the clock that the design uses is on.
        assert_ne!(register(0xFF5E_00C4).read(), 0);
        assert_eq!(register(0xFF5E_00C0).read(), 0);
        assert_eq!(register(0xFD61_5000).read(), 0xFFFF_FBFF);
        assert_eq!((register(0xFF9B_0000).read(), register(0xFF9B_0014).read()), (2, 2));
        let tree = "sys/kernel/config/device-tree/overlays/first";
        assert_eq!(system.read(&format!("{tree}/dtbo")).unwrap(), b"tree");
        // Nothing was loaded before, so there was nothing to shut down.
        assert_eq!(register(0xA000_1000).read(), 0);

        // The next design undoes what the first one left.
        load(&system, files("second", None)).unwrap();
        assert_eq!(register(0xA000_1000).read(), 1);
        assert!(!system.path(tree).exists());
        assert_eq!(Record::read(&system).device_trees, [""; 0]);
        assert_eq!(Record::read(&system).shutdown_managers, [0xA000_1000]);
    }

    #[test]
    fn mismatches_are_found_before_anything_changes() {
        let system = simulated("mismatch");
        let mut other_part = files("other", None);
        other_part.bitstream.part = "xczu48dr-ffvg1517-2-e".into();
        assert!(matches!(load(&system, other_part), Err(Error::WrongDevice { .. })));
        system.write("proc/device-tree/compatible", "xlnx,zynq-7000\0").unwrap();
        assert!(matches!(load(&system, files("other", None)), Err(Error::WrongDevice { .. })));
        assert!(!system.path("sys/class/fpga_manager/fpga0/firmware").exists());
        assert!(!system.path("lib/firmware/other.bin").exists());
    }

    #[test]
    fn a_rejected_device_tree_is_removed() {
        let system = rejecting("rejected");
        let error = insert_device_tree(&system, "name", b"data").unwrap_err();
        assert!(matches!(error, Error::DeviceTree(name) if name == "name"));
        assert!(!system.path(&format!("{DEVICE_TREES}/name")).exists());
    }
}
