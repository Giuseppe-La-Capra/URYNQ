//! The LMK and LMX clock chips that feed the RF data converters, as `xrfclk` in PYNQ.
//!
//! The register values come from files exported by TI's TICS Pro, one value per line, such as
//! `LMK04828_245.76.txt` and `LMX2594_491.52.txt`. Board support packages install them.
//!
//! ```no_run
//! # fn example() -> urynq::Result<()> {
//! let chips = urynq::rfclk::Chips::find()?;
//! chips.program_dir("/usr/share/tics", 245.76, 491.52)?;
//! # Ok(()) }
//! ```

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use crate::{Error, Result};

/// The kind of a clock chip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A clock distributor, written with this many bytes per register.
    Lmk(usize),
    /// A synthesizer.
    Lmx,
}

/// One clock chip on an SPI bus.
#[derive(Clone, Debug)]
pub struct Chip {
    /// The chip, such as `lmk04828`.
    pub name: String,
    /// Its kind.
    pub kind: Kind,
    /// The `spidev` file it is reached through.
    pub device: PathBuf,
}

/// The clock chips of the board.
#[derive(Clone, Debug)]
pub struct Chips {
    /// All of them, in the order of the device tree.
    pub chips: Vec<Chip>,
}

impl Chips {
    /// Finds the chips in the device tree and makes them reachable through `spidev`. Needs root.
    pub fn find() -> Result<Self> {
        Self::find_in(Path::new("/"))
    }

    fn find_in(root: &Path) -> Result<Self> {
        let bus = root.join("sys/bus/spi/devices");
        let read_err = |path: &Path| {
            let path = path.to_owned();
            move |source| Error::File { path, source }
        };
        let mut entries: Vec<_> = fs::read_dir(&bus)
            .map_err(read_err(&bus))?
            .filter_map(|entry| entry.ok().map(|e| e.path()))
            .collect();
        entries.sort();
        let mut chips = Vec::new();
        for dev in entries {
            let Ok(compatible) = fs::read(dev.join("of_node/compatible")) else { continue };
            let compatible = String::from_utf8_lossy(&compatible);
            let name = compatible.trim_end_matches('\0').trim_start_matches("ti,").to_owned();
            let kind = if name.starts_with("lmk") {
                let path = dev.join("of_node/num_bytes");
                let bytes = fs::read(&path).map_err(read_err(&path))?;
                let bytes: [u8; 4] =
                    bytes.try_into().map_err(|_| Error::Hwh("num_bytes is not a u32".into()))?;
                Kind::Lmk(u32::from_be_bytes(bytes) as usize)
            } else if name.starts_with("lmx") {
                Kind::Lmx
            } else {
                continue;
            };
            let device = bind_spidev(root, &dev)?;
            chips.push(Chip { name, kind, device });
        }
        if !chips.iter().any(|c| matches!(c.kind, Kind::Lmk(_))) || !chips.iter().any(|c| c.kind == Kind::Lmx)
        {
            return Err(Error::NotFound {
                kind: "LMK and LMX clock chips in",
                name: bus.display().to_string(),
            });
        }
        Ok(Self { chips })
    }

    /// Programs every LMK with `lmk` and then every LMX with `lmx`, which depend on the LMK.
    pub fn program(&self, lmk: &[u32], lmx: &[u32]) -> Result<()> {
        for kind in [true, false] {
            for chip in self.chips.iter().filter(|c| matches!(c.kind, Kind::Lmk(_)) == kind) {
                chip.program(if kind { lmk } else { lmx })?;
            }
        }
        Ok(())
    }

    /// Like [`Chips::program`], with the files `<CHIP>_<MHz>.txt` from `dir` for each kind of chip.
    pub fn program_dir(&self, dir: impl AsRef<Path>, lmk_mhz: f64, lmx_mhz: f64) -> Result<()> {
        for kind in [true, false] {
            for chip in self.chips.iter().filter(|c| matches!(c.kind, Kind::Lmk(_)) == kind) {
                let mhz = if kind { lmk_mhz } else { lmx_mhz };
                chip.program(&read_tics(&tics_file(dir.as_ref(), &chip.name, mhz)?)?)?;
            }
        }
        Ok(())
    }
}

impl Chip {
    /// Writes the registers in the order of the file, which is the order the chip needs.
    pub fn program(&self, registers: &[u32]) -> Result<()> {
        let fail = |source| Error::Write { path: self.device.clone(), source };
        // One write per register: each is one SPI transfer.
        let mut file = fs::OpenOptions::new().write(true).open(&self.device).map_err(fail)?;
        let mut write = |bytes: &[u8]| file.write_all(bytes).map_err(fail);
        match self.kind {
            Kind::Lmk(n) => {
                if !(1..=4).contains(&n) {
                    return Err(Error::Unsupported(format!("{n}-byte registers on {}", self.name)));
                }
                for r in registers {
                    write(&r.to_be_bytes()[4 - n..])?;
                }
            }
            Kind::Lmx => {
                // Reset, release, then all registers and R0 again so that the VCO calibrates from a
                // stable state.
                let r0 = *registers.last().ok_or_else(|| Error::Unsupported("no LMX registers".into()))?;
                for r in [0x02_0000, 0].iter().chain(registers).chain([r0].iter()) {
                    write(&r.to_be_bytes()[1..])?;
                }
            }
        }
        Ok(())
    }
}

/// Hands the device to the `spidev` driver and returns its file in `/dev`.
fn bind_spidev(root: &Path, dev: &Path) -> Result<PathBuf> {
    let name = dev.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let write =
        |path: PathBuf, value: &str| fs::write(&path, value).map_err(|source| Error::Write { path, source });
    if dev.join("driver").exists() {
        write(dev.join("driver/unbind"), name)?;
    }
    write(dev.join("driver_override"), "spidev")?;
    write(root.join("sys/bus/spi/drivers/spidev/bind"), name)?;
    // The kernel creates the device shortly after binding.
    let start = Instant::now();
    loop {
        if let Some(entry) =
            fs::read_dir(dev.join("spidev")).ok().and_then(|mut d| d.next()).and_then(|e| e.ok())
        {
            return Ok(root.join("dev").join(entry.file_name()));
        }
        if start.elapsed() > Duration::from_secs(1) {
            return Err(Error::NotFound { kind: "spidev device for", name: name.to_owned() });
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Finds `<chip>_<mhz>.txt` in `dir`, ignoring case.
fn tics_file(dir: &Path, chip: &str, mhz: f64) -> Result<PathBuf> {
    let entries = fs::read_dir(dir).map_err(|source| Error::File { path: dir.to_owned(), source })?;
    entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .find(|path| {
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
            let txt = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("txt"));
            matches!(stem.split_once('_'), Some((c, f)) if txt && c.eq_ignore_ascii_case(chip)
                && f.parse::<f64>().is_ok_and(|f| (f - mhz).abs() < 1e-6))
        })
        .ok_or_else(|| Error::NotFound {
            kind: "register file",
            name: format!("{}/{chip}_{mhz}.txt", dir.display()),
        })
}

/// Reads a register file from TICS Pro: the first hexadecimal number on each line.
pub fn read_tics(path: impl AsRef<Path>) -> Result<Vec<u32>> {
    let path = path.as_ref();
    let text = fs::read_to_string(path).map_err(|source| Error::File { path: path.to_owned(), source })?;
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let hex = line.split_once("0x").map(|(_, rest)| rest).unwrap_or_default();
            let hex: String = hex.chars().take_while(char::is_ascii_hexdigit).collect();
            u32::from_str_radix(&hex, 16)
                .map_err(|_| Error::Hwh(format!("{}: bad line {line:?}", path.display())))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_and_programs_chips() {
        let root = std::env::temp_dir().join(format!("urynq-{}-rfclk", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let dev = |name: &str, compatible: &str, spidev: &str| {
            let d = root.join("sys/bus/spi/devices").join(name);
            fs::create_dir_all(d.join("of_node")).unwrap();
            fs::create_dir_all(d.join("spidev").join(spidev)).unwrap();
            fs::write(d.join("of_node/compatible"), format!("{compatible}\0")).unwrap();
            fs::write(d.join("of_node/num_bytes"), 3u32.to_be_bytes()).unwrap();
        };
        dev("spi1.1", "ti,lmk04828", "spidev1.1");
        dev("spi1.2", "ti,lmx2594", "spidev1.2");
        dev("spi1.9", "other", "spidev1.9");
        fs::create_dir_all(root.join("sys/bus/spi/drivers/spidev")).unwrap();
        fs::create_dir_all(root.join("dev")).unwrap();
        fs::create_dir_all(root.join("tics")).unwrap();
        fs::write(root.join("tics/LMK04828_245.76.txt"), "R0 (INIT)\t0x000090\nR2\t0x000200\n").unwrap();
        fs::write(root.join("tics/LMX2594_491.52.txt"), "R1\t0x010808\nR0\t0x00249C\n").unwrap();

        let chips = Chips::find_in(&root).unwrap();
        assert_eq!(chips.chips.len(), 2);
        assert_eq!(chips.chips[0].kind, Kind::Lmk(3));
        for spidev in ["spidev1.1", "spidev1.2"] {
            fs::write(root.join("dev").join(spidev), "").unwrap();
        }
        chips.program_dir(root.join("tics"), 245.76, 491.52).unwrap();
        assert_eq!(fs::read(root.join("dev/spidev1.1")).unwrap(), [0, 0, 0x90, 0, 0x02, 0]);
        let lmx = [[2, 0, 0], [0; 3], [1, 8, 8], [0, 0x24, 0x9C], [0, 0x24, 0x9C]].concat();
        assert_eq!(fs::read(root.join("dev/spidev1.2")).unwrap(), lmx);
        assert!(chips.program_dir(root.join("tics"), 122.88, 491.52).is_err());
        fs::remove_dir_all(&root).unwrap();
    }
}
