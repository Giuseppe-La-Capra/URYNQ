use std::{fmt, io, path::PathBuf};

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
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::File { path, source } => write!(f, "cannot read {}: {source}", path.display()),
            Error::Xml(e) => write!(f, "invalid XML in handoff file: {e}"),
            Error::Hwh(msg) => write!(f, "invalid handoff file: {msg}"),
            Error::NotFound { kind, name } => write!(f, "no {kind} named {name:?}"),
            Error::Unsupported(msg) => write!(f, "not supported: {msg}"),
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
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::File { source, .. } | Error::Map { source, .. } => Some(source),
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
