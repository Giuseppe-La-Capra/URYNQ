//! PS GPIO pins through the Linux sysfs GPIO interface, as `GPIO` in PYNQ.
//!
//! [`Gpio::pin`] maps a number counted from the first user pin of the processing system to the
//! number the kernel uses, as PYNQ does. Without a label it looks for the Zynq and ZynqMP drivers.
//! A pin is exported when it is opened and unexported when it is dropped.
//!
//! ```no_run
//! # fn example() -> urynq::Result<()> {
//! use urynq::gpio::{Direction, Gpio};
//!
//! let led = Gpio::new(Gpio::pin(10, None)?, Direction::Out)?;
//! led.write(true)?;
//! led.release()?;
//! # Ok(()) }
//! ```

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::{Error, Result};

/// The direction of a pin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// The pin reads a level.
    In,
    /// The pin drives a level.
    Out,
}

impl Direction {
    fn as_str(self) -> &'static str {
        match self {
            Direction::In => "in",
            Direction::Out => "out",
        }
    }
}

/// A PS GPIO pin that is exported through sysfs. It is unexported when dropped.
#[derive(Debug)]
pub struct Gpio {
    index: u32,
    direction: Direction,
    path: PathBuf,
    class: PathBuf,
}

impl Gpio {
    /// Exports the pin with the kernel number `index` and sets its direction. Needs root.
    ///
    /// A pin that is already exported keeps its state; only the direction is set.
    pub fn new(index: u32, direction: Direction) -> Result<Self> {
        Self::new_in(Path::new("/"), index, direction)
    }

    fn new_in(root: &Path, index: u32, direction: Direction) -> Result<Self> {
        let class = class_dir(root);
        let path = class.join(format!("gpio{index}"));
        if !path.exists() {
            write_file(&class.join("export"), &index.to_string())?;
        }
        let gpio = Self { index, direction, path, class };
        // If this fails, `gpio` is dropped and the pin is unexported again.
        write_file(&gpio.path.join("direction"), direction.as_str())?;
        Ok(gpio)
    }

    /// The kernel number of the pin.
    pub fn index(&self) -> u32 {
        self.index
    }

    /// The direction the pin was opened with.
    pub fn direction(&self) -> Direction {
        self.direction
    }

    /// The sysfs directory of the pin, such as `/sys/class/gpio/gpio138`.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether the pin is still exported.
    pub fn is_exported(&self) -> bool {
        self.path.exists()
    }

    /// Reads the level of an input pin.
    pub fn read(&self) -> Result<bool> {
        if self.direction != Direction::In {
            return Err(Error::Unsupported("reading an output pin".into()));
        }
        let path = self.path.join("value");
        match read_file(&path)?.trim() {
            "0" => Ok(false),
            "1" => Ok(true),
            _ => Err(invalid_data(&path, "expected 0 or 1")),
        }
    }

    /// Drives an output pin high (`true`) or low (`false`).
    pub fn write(&self, high: bool) -> Result<()> {
        if self.direction != Direction::Out {
            return Err(Error::Unsupported("writing an input pin".into()));
        }
        write_file(&self.path.join("value"), if high { "1" } else { "0" })
    }

    /// Unexports the pin and reports any error. Dropping the pin does the same but ignores errors.
    pub fn release(self) -> Result<()> {
        self.unexport()
    }

    fn unexport(&self) -> Result<()> {
        if self.is_exported() {
            write_file(&self.class.join("unexport"), &self.index.to_string())?;
        }
        Ok(())
    }

    /// The directory of the GPIO chip whose driver has the label `target_label`, such as
    /// `/sys/class/gpio/gpiochip138`. Without a label, the Zynq and ZynqMP drivers are searched for.
    pub fn base_path(target_label: Option<&str>) -> Result<PathBuf> {
        Self::base_path_in(Path::new("/"), target_label)
    }

    fn base_path_in(root: &Path, target_label: Option<&str>) -> Result<PathBuf> {
        let labels: Vec<&str> = match target_label {
            Some(label) => vec![label],
            None => vec!["zynqmp_gpio", "zynq_gpio"],
        };
        let class = class_dir(root);
        let entries = fs::read_dir(&class).map_err(|source| Error::File { path: class.clone(), source })?;
        let mut chips: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.contains("gpiochip")))
            .collect();
        chips.sort();
        for chip in chips {
            let label = read_file(&chip.join("label"))?;
            if labels.contains(&label.trim_end()) {
                return Ok(chip);
            }
        }
        Err(Error::NotFound { kind: "GPIO chip", name: labels.join(" or ") })
    }

    /// The kernel number of the first pin of the GPIO chip, such as 138 for `gpiochip138`.
    pub fn base(target_label: Option<&str>) -> Result<u32> {
        Self::base_in(Path::new("/"), target_label)
    }

    fn base_in(root: &Path, target_label: Option<&str>) -> Result<u32> {
        let path = Self::base_path_in(root, target_label)?;
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        name.strip_prefix("gpiochip")
            .and_then(|n| n.parse().ok())
            .ok_or_else(|| Error::NotFound { kind: "GPIO chip number in", name: path.display().to_string() })
    }

    /// The kernel number of PS GPIO pin `user_index`, counted from 0.
    ///
    /// With a label the index counts from the first pin of that chip. Without one it counts from
    /// the first user pin of the processing system, which is 54 on Zynq-7000 and 78 on ZynqMP.
    pub fn pin(user_index: u32, target_label: Option<&str>) -> Result<u32> {
        Self::pin_in(Path::new("/"), user_index, target_label)
    }

    fn pin_in(root: &Path, user_index: u32, target_label: Option<&str>) -> Result<u32> {
        let offset = match target_label {
            Some(_) => 0,
            None => min_user_pin(std::env::consts::ARCH)?,
        };
        let base = Self::base_in(root, target_label)?;
        base.checked_add(offset)
            .and_then(|n| n.checked_add(user_index))
            .ok_or_else(|| Error::Unsupported(format!("GPIO pin {user_index} is out of range")))
    }

    /// The number of pins of the GPIO chip with the label `target_label`, or of the PS by default.
    pub fn npins(target_label: Option<&str>) -> Result<u32> {
        Self::npins_in(Path::new("/"), target_label)
    }

    fn npins_in(root: &Path, target_label: Option<&str>) -> Result<u32> {
        let path = Self::base_path_in(root, target_label)?.join("ngpio");
        read_file(&path)?.trim().parse().map_err(|_| invalid_data(&path, "not a number"))
    }
}

impl Drop for Gpio {
    fn drop(&mut self) {
        // Errors cannot be returned from drop. Use `release` to see them.
        let _ = self.unexport();
    }
}

/// The first user pin of PS GPIO for a CPU architecture, as `_GPIO_MIN_USER_PIN` in PYNQ.
///
/// `arm` is Zynq-7000 and `aarch64` is ZynqMP. Versal also reports `aarch64`, but it is not
/// supported.
fn min_user_pin(arch: &str) -> Result<u32> {
    match arch {
        "arm" => Ok(54),
        "aarch64" => Ok(78),
        _ => Err(Error::Unsupported(format!("PS GPIO on {arch}"))),
    }
}

fn class_dir(root: &Path) -> PathBuf {
    root.join("sys/class/gpio")
}

fn read_file(path: &Path) -> Result<String> {
    fs::read_to_string(path).map_err(|source| Error::File { path: path.to_owned(), source })
}

fn write_file(path: &Path, value: &str) -> Result<()> {
    fs::write(path, value).map_err(|source| Error::Write { path: path.to_owned(), source })
}

fn invalid_data(path: &Path, reason: &str) -> Error {
    Error::File {
        path: path.to_owned(),
        source: io::Error::new(io::ErrorKind::InvalidData, reason.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An empty fake sysfs root with the GPIO class directory.
    fn fake_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("urynq-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(class_dir(&root)).unwrap();
        root
    }

    #[test]
    fn finds_chips_and_pins() {
        let root = fake_root("gpio-chips");
        let class = class_dir(&root);
        for (chip, label, ngpio) in
            [("gpiochip120", "ti-gpio", "32\n"), ("gpiochip138", "zynqmp_gpio", "78\n")]
        {
            fs::create_dir(class.join(chip)).unwrap();
            fs::write(class.join(chip).join("label"), format!("{label}\n")).unwrap();
            fs::write(class.join(chip).join("ngpio"), ngpio).unwrap();
        }
        assert_eq!(Gpio::base_path_in(&root, None).unwrap(), class.join("gpiochip138"));
        assert_eq!(Gpio::base_in(&root, None).unwrap(), 138);
        assert_eq!(Gpio::npins_in(&root, None).unwrap(), 78);
        assert_eq!(Gpio::base_in(&root, Some("ti-gpio")).unwrap(), 120);
        assert_eq!(Gpio::npins_in(&root, Some("ti-gpio")).unwrap(), 32);
        assert_eq!(Gpio::pin_in(&root, 10, Some("ti-gpio")).unwrap(), 130);
        assert!(Gpio::base_in(&root, Some("missing")).is_err());
        assert_eq!(min_user_pin("arm").unwrap(), 54);
        assert_eq!(min_user_pin("aarch64").unwrap(), 78);
        assert!(min_user_pin("x86_64").is_err());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn reads_writes_and_releases_a_pin() {
        let root = fake_root("gpio-pins");
        let class = class_dir(&root);
        // The kernel creates these files on export; the fake ones are made by hand.
        for (index, value) in [(140, "1\n"), (141, "0\n")] {
            fs::create_dir(class.join(format!("gpio{index}"))).unwrap();
            fs::write(class.join(format!("gpio{index}/value")), value).unwrap();
        }

        let input = Gpio::new_in(&root, 140, Direction::In).unwrap();
        assert_eq!(fs::read_to_string(class.join("gpio140/direction")).unwrap(), "in");
        assert!(input.read().unwrap());
        assert!(input.write(true).is_err());
        input.release().unwrap();
        assert_eq!(fs::read_to_string(class.join("unexport")).unwrap(), "140");

        let output = Gpio::new_in(&root, 141, Direction::Out).unwrap();
        output.write(true).unwrap();
        assert_eq!(fs::read_to_string(class.join("gpio141/value")).unwrap(), "1");
        assert!(output.read().is_err());
        fs::remove_dir_all(&root).unwrap();
    }
}
