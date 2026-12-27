use std::{fmt, io, net::SocketAddr, path::PathBuf};

/// The result of a fallible URYNQ operation.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Everything that can go wrong in this crate.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// A file could not be read.
    File {
        /// The file.
        path: PathBuf,
        /// Why it could not be read.
        source: io::Error,
    },
    /// A file, device or kernel setting could not be written.
    Write {
        /// The file.
        path: PathBuf,
        /// Why it could not be written.
        source: io::Error,
    },
    /// The bitstream file is damaged or of another format.
    Bitstream(String),
    /// The kernel did not accept the device tree overlay with this name.
    DeviceTree(String),
    /// A clock cannot be read or set.
    Clock(String),
    /// The handoff file is not well-formed XML.
    Xml(roxmltree::Error),
    /// The handoff file is XML, but not in the expected form.
    Hwh(String),
    /// Something was looked up by a name that does not exist.
    NotFound {
        /// The kind of thing, such as "IP" or "register".
        kind: &'static str,
        /// The name that was asked for.
        name: String,
    },
    /// The feature is not available for this design.
    Unsupported(String),
    /// A peripheral did not answer, or gave a value that makes no sense.
    Peripheral(String),
    /// An access falls outside the mapped window.
    OutOfBounds {
        /// Offset of the access in bytes.
        offset: usize,
        /// Length of the access in bytes.
        len: usize,
        /// Size of the window in bytes.
        window: usize,
    },
    /// An offset or address is not a multiple of four.
    Unaligned(u64),
    /// A bit range does not fit in a 32-bit register.
    BitRange {
        /// Index of the lowest bit.
        offset: u32,
        /// Number of bits.
        width: u32,
    },
    /// Physical memory could not be mapped. This normally requires root.
    Map {
        /// Physical address of the window.
        phys: u64,
        /// Size of the window in bytes.
        len: usize,
        /// Why the mapping failed.
        source: io::Error,
    },
    /// An interface has several address ranges, so its name does not identify one.
    Ambiguous(String),
    /// The IP already has a driver. Drop that first.
    InUse(String),
    /// The driver is not for this type of IP.
    WrongDriver {
        /// Path of the IP.
        path: String,
        /// The type of the IP.
        vlnv: String,
        /// The types that the driver is for.
        binds: &'static [&'static str],
    },
    /// A buffer could not be allocated.
    Allocate {
        /// The size that was asked for.
        bytes: usize,
        /// Why it failed.
        source: io::Error,
    },
    /// A network server could not be started.
    Network {
        /// The address it was to listen on.
        address: SocketAddr,
        /// Why it failed.
        source: io::Error,
    },
    /// The RF data converter driver reported an error.
    Rfdc {
        /// Path of the converter.
        path: String,
        /// What is wrong.
        reason: String,
    },
    /// A DMA engine reported an error, or cannot do what was asked.
    Dma {
        /// Path of the engine.
        path: String,
        /// What is wrong.
        reason: String,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::File { path, source } => write!(f, "cannot read {}: {source}", path.display()),
            Error::Write { path, source } => write!(f, "cannot write {}: {source}", path.display()),
            Error::Bitstream(msg) => write!(f, "invalid bitstream file: {msg}"),
            Error::DeviceTree(name) => write!(f, "the kernel did not apply the device tree overlay {name:?}"),
            Error::Clock(msg) => f.write_str(msg),
            Error::Xml(e) => write!(f, "invalid XML in handoff file: {e}"),
            Error::Hwh(msg) => write!(f, "invalid handoff file: {msg}"),
            Error::NotFound { kind, name } => write!(f, "no {kind} named {name:?}"),
            Error::Unsupported(msg) => write!(f, "not supported: {msg}"),
            Error::Peripheral(msg) => f.write_str(msg),
            Error::OutOfBounds { offset, len, window } => write!(
                f,
                "access of {len} bytes at offset {offset:#x} is outside the {window:#x}-byte window"
            ),
            Error::Unaligned(at) => write!(f, "{at:#x} is not a multiple of 4"),
            Error::BitRange { offset, width } => {
                write!(f, "{width} bits at bit {offset} do not fit in a 32-bit register")
            }
            Error::Map { phys, len, source } => {
                write!(f, "cannot map {len:#x} bytes at physical address {phys:#x}: {source}")?;
                if source.kind() == io::ErrorKind::PermissionDenied {
                    f.write_str(" (this requires root)")?;
                }
                Ok(())
            }
            Error::Ambiguous(name) => {
                write!(f, "interface {name:?} has several address ranges; choose one by index")
            }
            Error::InUse(path) => write!(f, "{path} is already in use"),
            Error::WrongDriver { path, vlnv, binds } => {
                write!(f, "{path} is {vlnv}, but the driver is for {}", binds.join(", "))
            }
            Error::Allocate { bytes, source } => write!(f, "cannot allocate {bytes} bytes: {source}"),
            Error::Network { address, source } => write!(f, "cannot listen on {address}: {source}"),
            Error::Rfdc { path, reason } => write!(f, "{path}: {reason}"),
            Error::Dma { path, reason } => write!(f, "{path}: {reason}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::File { source, .. }
            | Error::Write { source, .. }
            | Error::Map { source, .. }
            | Error::Allocate { source, .. }
            | Error::Network { source, .. } => Some(source),
            Error::Xml(e) => Some(e),
            _ => None,
        }
    }
}

impl From<roxmltree::Error> for Error {
    fn from(e: roxmltree::Error) -> Self {
        Error::Xml(e)
    }
}
