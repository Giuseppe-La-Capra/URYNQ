//! Loading a design. The steps and their register addresses are those of PYNQ.

use std::{fs::File, io::Read, path::Path};

use crate::{
    bitstream::Bitstream,
    clocks::Clocks,
    hwh::{Family, Module},
    system::System,
    Design, Error, Result,
};

/// The shutdown managers of what this crate loaded last, for the next process. Cleared at boot.
const RECORD: &str = "run/urynq-loaded";
const FPGA_MANAGER: &str = "sys/class/fpga_manager/fpga0";
const DEVICE_TREES: &str = "sys/kernel/config/device-tree/overlays";

const SHUTDOWN_MANAGERS: [&str; 2] =
    ["xilinx.com:ip:pr_axi_shutdown_manager", "xilinx.com:ip:dfx_axi_shutdown_manager"];
/// How often PYNQ reads a shutdown manager before giving up.
const SHUTDOWN_TRIES: u32 = 16000;
const DEFAULT_PL_CLOCK_MHZ: f64 = 100.0;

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

/// Loads a full bitstream as PYNQ's `Overlay.download` does, and returns its design.
pub(crate) fn download(system: &System, files: Files) -> Result<Design> {
    let Files { name, bitstream, design, device_tree } = files;
    let family = design.family()?;

    // `_prepare_download`: every PL clock, at 100 MHz if the design does not use it.
    let clocks = Clocks::new(system, &design)?;
    for (i, clock) in design.pl_clocks()?.iter().enumerate() {
        let mhz = match (clock.enabled, clock.mhz) {
            (true, Some(mhz)) => mhz,
            (true, None) => return Err(Error::Hwh(format!("PL clock {i} has no frequency"))),
            (false, _) => DEFAULT_PL_CLOCK_MHZ,
        };
        clocks.set(i, mhz)?;
    }

    // `download`.
    let firmware = format!("{name}.bin");
    system.write(&format!("lib/firmware/{firmware}"), bitstream.to_firmware())?;
    for address in read_record(system) {
        shut_down(system, address)?;
    }
    write_record(system, &design)?;
    system.write(&format!("{FPGA_MANAGER}/flags"), "0")?;
    system.write(&format!("{FPGA_MANAGER}/firmware"), &firmware)?;
    if family == Family::ZynqMp {
        for port in port_widths(&design)? {
            port.apply(system)?;
        }
    }

    if let Some(data) = device_tree {
        insert_device_tree(system, &name, &data)?;
    }
    Ok(design)
}

/// Loads a partial bitstream as PYNQ's `DefaultHierarchy.download`, and returns the name of the device
/// tree overlay it inserted, if any, with its design.
pub(crate) fn download_partial(
    system: &System,
    files: Files,
    previous_dtbo: Option<&str>,
    dtbo: Option<(&Path, &[u8])>,
) -> Result<(Option<String>, Design)> {
    let Files { name, bitstream, design, .. } = files;
    if let Some(previous) = previous_dtbo {
        system.remove_dir(&format!("{DEVICE_TREES}/{previous}"))?;
    }
    let firmware = format!("{name}.bin");
    system.write(&format!("lib/firmware/{firmware}"), bitstream.to_firmware())?;
    system.write(&format!("{FPGA_MANAGER}/flags"), "1")?;
    system.write(&format!("{FPGA_MANAGER}/firmware"), &firmware)?;
    let inserted = match dtbo {
        Some((path, data)) => {
            // PYNQ names a device tree overlay after its file.
            let stem = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
            let stem = stem.split('.').next().unwrap_or_default().to_owned();
            insert_device_tree(system, &stem, data)?;
            Some(stem)
        }
        None => None,
    };
    Ok((inserted, design))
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
    if !(0..SHUTDOWN_TRIES).any(|_| control.read() == 0xF) {
        log::warn!(
            "timeout for the shutdown manager at {address:#x}; the loaded bitstream and its metadata \
             probably do not match"
        );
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

/// The shutdown managers of the design this crate loaded last, as in PYNQ's global state file.
fn read_record(system: &System) -> Vec<u64> {
    let text = system.read(RECORD).unwrap_or_default();
    String::from_utf8_lossy(&text).lines().filter_map(|line| line.parse().ok()).collect()
}

fn write_record(system: &System, design: &Design) -> Result<()> {
    let addresses: String =
        design.modules().iter().filter_map(shutdown_manager).map(|a| format!("{a}\n")).collect();
    system.write(RECORD, addresses)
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

    #[test]
    fn all_steps() {
        let system = simulated("load");
        let register = |address| system.registers(address, 4).unwrap().reg(0).unwrap();
        register(0xFF5E_0020).write(90 << 8 | 1 << 16);
        register(0xFD61_5000).write(0xFFFF_FFFF);
        download(&system, files("first", Some(b"tree"))).unwrap();

        assert_eq!(system.read("lib/firmware/first.bin").unwrap(), [4, 3, 2, 1]);
        assert_eq!(system.read("sys/class/fpga_manager/fpga0/firmware").unwrap(), b"first.bin");
        assert_eq!(system.read("sys/class/fpga_manager/fpga0/flags").unwrap(), b"0");
        // Every clock runs; the unused ones at 100 MHz.
        assert!(register(0xFF5E_00C0).read() & 1 << 24 != 0);
        assert_eq!(register(0xFD61_5000).read(), 0xFFFF_FBFF);
        assert_eq!((register(0xFF9B_0000).read(), register(0xFF9B_0014).read()), (2, 2));
        let tree = "sys/kernel/config/device-tree/overlays/first";
        assert_eq!(system.read(&format!("{tree}/dtbo")).unwrap(), b"tree");
        // Nothing was loaded before, so there was nothing to shut down.
        assert_eq!(register(0xA000_1000).read(), 0);

        download(&system, files("second", None)).unwrap();
        assert_eq!(register(0xA000_1000).read(), 1);
    }

    #[test]
    fn partial_download() {
        let system = simulated("partial");
        let mut files = files("part", None);
        files.design = PARTIAL.parse().unwrap();
        let (dtbo, partial) =
            download_partial(&system, files, None, Some((Path::new("part.dtbo"), b"pr"))).unwrap();
        assert_eq!(dtbo.as_deref(), Some("part"));
        assert_eq!(system.read("sys/class/fpga_manager/fpga0/flags").unwrap(), b"1");
        assert_eq!(system.read("sys/class/fpga_manager/fpga0/firmware").unwrap(), b"part.bin");
        assert!(system.path(&format!("{DEVICE_TREES}/part/dtbo")).exists());

        // The full design has a region `rf`; its new IP gets paths under it.
        let merged = design().with_partial("rf", &partial).unwrap();
        let fir = merged.module("rf/fir").unwrap();
        assert_eq!(fir.segments[0].base, 0xA001_0000);
        assert!(merged.module("rf/gen").is_err());
        assert!(merged.module("clocks").is_ok());

        download_partial(&system, files_partial(), Some("part"), None).unwrap();
        assert!(!system.path(&format!("{DEVICE_TREES}/part")).exists());
    }

    fn files_partial() -> Files {
        let mut files = files("part", None);
        files.design = PARTIAL.parse().unwrap();
        files
    }

    /// A partial design, as Vivado writes it for a reconfigurable module: no processor.
    const PARTIAL: &str = r#"<?xml version="1.0"?>
<EDKSYSTEM>
  <SYSTEMINFO NAME="part" DEVICE="xczu49dr"/>
  <EXTERNALPORTS><PORT NAME="irq" DIR="O" SIGNAME="fir_irq">
    <CONNECTIONS><CONNECTION INSTANCE="fir" PORT="irq"/></CONNECTIONS>
  </PORT></EXTERNALPORTS>
  <MODULES>
    <MODULE FULLNAME="/fir" INSTANCE="fir" VLNV="example.org:user:fir:1.0">
      <BUSINTERFACES><BUSINTERFACE NAME="s_axi" TYPE="SLAVE" VLNV="xilinx.com:interface:aximm:1.0"/></BUSINTERFACES>
    </MODULE>
  </MODULES>
  <MEMORYMAP>
    <MEMRANGE INSTANCE="fir" MEMTYPE="REGISTER" BASEVALUE="0xA0010000" HIGHVALUE="0xA001FFFF"
              MASTERBUSINTERFACE="S_AXI" SLAVEBUSINTERFACE="s_axi"/>
  </MEMORYMAP>
</EDKSYSTEM>"#;

    #[test]
    fn a_rejected_device_tree_is_removed() {
        let system = rejecting("rejected");
        let error = insert_device_tree(&system, "name", b"data").unwrap_err();
        assert!(matches!(error, Error::DeviceTree(name) if name == "name"));
        assert!(!system.path(&format!("{DEVICE_TREES}/name")).exists());
    }
}
