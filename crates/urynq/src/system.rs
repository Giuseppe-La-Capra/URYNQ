//! What loading a design needs from the operating system.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::{hwh::Family, Error, Mmio, Result};

type Registers = dyn Fn(u64, usize) -> Result<Mmio>;

/// The files and registers of a computer: this one, or a pretend one in tests.
pub(crate) struct System {
    root: PathBuf,
    registers: Box<Registers>,
    make_dir: fn(&Path) -> io::Result<()>,
    remove_dir: fn(&Path) -> io::Result<()>,
}

impl System {
    pub(crate) fn real() -> Self {
        Self {
            root: "/".into(),
            // SAFETY: this module is private, and its users only ask for registers of the processing
            // system, after checking the device, and for shutdown managers in the loaded design.
            registers: Box::new(|phys, len| unsafe { Mmio::map(phys, len) }),
            make_dir: |path| fs::create_dir(path),
            remove_dir: |path| fs::remove_dir(path),
        }
    }

    pub(crate) fn registers(&self, phys: u64, len: usize) -> Result<Mmio> {
        (self.registers)(phys, len)
    }

    pub(crate) fn path(&self, path: &str) -> PathBuf {
        self.root.join(path)
    }

    pub(crate) fn read(&self, path: &str) -> Result<Vec<u8>> {
        let path = self.path(path);
        fs::read(&path).map_err(|source| Error::File { path, source })
    }

    pub(crate) fn write(&self, path: &str, data: impl AsRef<[u8]>) -> Result<()> {
        let path = self.path(path);
        fs::write(&path, data).map_err(|source| Error::Write { path, source })
    }

    pub(crate) fn make_dir(&self, path: &str) -> Result<()> {
        let path = self.path(path);
        (self.make_dir)(&path).map_err(|source| Error::Write { path, source })
    }

    /// Removes a directory if it exists.
    pub(crate) fn remove_dir(&self, path: &str) -> Result<()> {
        let path = self.path(path);
        match (self.remove_dir)(&path) {
            Err(source) if source.kind() != io::ErrorKind::NotFound => Err(Error::Write { path, source }),
            _ => Ok(()),
        }
    }

    /// Fails if this computer is known to be of another family.
    pub(crate) fn check_family(&self, family: Family) -> Result<()> {
        let Ok(compatible) = self.read("proc/device-tree/compatible") else { return Ok(()) };
        let compatible = String::from_utf8_lossy(&compatible);
        let is = |name: &str| compatible.split('\0').any(|c| c == name);
        let right = match family {
            Family::Zynq => is("xlnx,zynq-7000"),
            Family::ZynqMp => is("xlnx,zynqmp"),
        };
        if right {
            return Ok(());
        }
        Err(Error::WrongDevice {
            design: match family {
                Family::Zynq => "Zynq-7000".into(),
                Family::ZynqMp => "Zynq UltraScale+".into(),
            },
            found: compatible.trim_end_matches('\0').replace('\0', ", "),
        })
    }

    /// The frequency of the oscillator of the processing system, if the device tree has it.
    pub(crate) fn reference_hz(&self, family: Family, property: &str) -> Option<u32> {
        let nodes: &[&str] = match family {
            Family::Zynq => &["axi/slcr@f8000000/clkc@100", "amba/slcr@f8000000/clkc@100"],
            Family::ZynqMp => &["pss_ref_clk", "pss-ref-clk"],
        };
        nodes.iter().find_map(|node| {
            let value = self.read(&format!("proc/device-tree/{node}/{property}")).ok()?;
            Some(u32::from_be_bytes(value.try_into().ok()?)).filter(|hz| *hz > 0)
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::{cell::RefCell, collections::BTreeMap};

    use super::*;

    /// A pretend board that keeps its files in a temporary directory.
    pub(crate) fn simulated(name: &str) -> System {
        let root = std::env::temp_dir().join(format!("urynq-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for dir in [
            "lib/firmware",
            "proc/device-tree/pss_ref_clk",
            "run",
            "sys/class/fpga_manager/fpga0",
            "sys/kernel/config/device-tree/overlays",
        ] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        let pages: RefCell<BTreeMap<u64, Mmio>> = RefCell::default();
        System {
            root,
            registers: Box::new(move |phys, len| {
                let page = phys & !0xFFF;
                let mut pages = pages.borrow_mut();
                let page = pages.entry(page).or_insert_with(|| Mmio::simulated(page, 0x1000).unwrap());
                page.window((phys & 0xFFF) as usize, len)
            }),
            // The kernel fills these directories by itself.
            make_dir: |path| {
                fs::create_dir(path)?;
                fs::write(path.join("status"), "applied\n")
            },
            remove_dir: |path| fs::remove_dir_all(path),
        }
    }

    /// Like [`simulated`], with a kernel that rejects every device tree overlay.
    pub(crate) fn rejecting(name: &str) -> System {
        let mut system = simulated(name);
        system.make_dir = |path| {
            fs::create_dir(path)?;
            fs::write(path.join("status"), "unapplied\n")
        };
        system
    }

    impl Drop for System {
        fn drop(&mut self) {
            if self.root.starts_with(std::env::temp_dir()) {
                let _ = fs::remove_dir_all(&self.root);
            }
        }
    }

    #[test]
    fn families() {
        let system = simulated("families");
        system.check_family(Family::Zynq).unwrap();
        system.write("proc/device-tree/compatible", "xlnx,zynqmp-zcu216\0xlnx,zynqmp\0").unwrap();
        system.check_family(Family::ZynqMp).unwrap();
        let error = system.check_family(Family::Zynq).unwrap_err().to_string();
        assert_eq!(error, "the design is for Zynq-7000, not for xlnx,zynqmp-zcu216, xlnx,zynqmp");
    }
}
