//! Reading bitstream files (`.bit`).

use std::path::Path;

use crate::{Error, Result};

/// The contents of a `.bit` file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bitstream {
    /// Name of the design, followed by options such as `;Version=2023.1`.
    pub design: String,
    /// The device it is for, such as `xczu49dr-ffvf1760-2-e`.
    pub part: String,
    /// The date it was made.
    pub date: String,
    /// The time it was made.
    pub time: String,
    /// The configuration data, without the header.
    pub data: Vec<u8>,
}

impl Bitstream {
    /// Reads a `.bit` file.
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let bytes = std::fs::read(path).map_err(|source| Error::File { path: path.to_owned(), source })?;
        Self::parse(&bytes)
    }

    /// Reads the contents of a `.bit` file.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let mut rest = Reader(bytes);
        let magic = rest.field()?;
        if magic.len() != 9 || rest.take(2)? != [0, 1] {
            return Err(Error::Bitstream("it does not start with a .bit header".into()));
        }
        let mut text = |tag| {
            if rest.take(1)? != [tag] {
                return Err(Error::Bitstream(format!("header field {:?} is missing", char::from(tag))));
            }
            let value = String::from_utf8_lossy(rest.field()?);
            Ok(value.trim_end_matches('\0').to_owned())
        };
        let (design, part, date, time) = (text(b'a')?, text(b'b')?, text(b'c')?, text(b'd')?);
        if rest.take(1)? != b"e" {
            return Err(Error::Bitstream("the data is missing".into()));
        }
        let len = u32::from_be_bytes(rest.take(4)?.try_into().expect("four bytes")) as usize;
        if len != rest.0.len() || len % 4 != 0 || len == 0 {
            let found = rest.0.len();
            return Err(Error::Bitstream(format!(
                "the header says {len} bytes of data, but there are {found}"
            )));
        }
        Ok(Self { design, part, date, time, data: rest.0.to_vec() })
    }

    /// The data in the byte order that the Linux FPGA manager needs.
    pub fn to_firmware(&self) -> Vec<u8> {
        let mut data = self.data.clone();
        data.chunks_exact_mut(4).for_each(<[u8]>::reverse);
        data
    }

    /// Whether this is for the device named in a handoff file, such as `xczu49dr`.
    pub(crate) fn is_for(&self, device: &str) -> bool {
        // Depending on the family, one or both of the names lack the `xc`.
        let strip = |name: &str| {
            let name = name.to_ascii_lowercase();
            name.strip_prefix("xc").map(str::to_owned).unwrap_or(name)
        };
        strip(&self.part).starts_with(&strip(device))
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8]> {
        if len > self.0.len() {
            return Err(Error::Bitstream("the file is cut off in the header".into()));
        }
        let (taken, rest) = self.0.split_at(len);
        self.0 = rest;
        Ok(taken)
    }

    /// Reads a two-byte length and that many bytes.
    fn field(&mut self) -> Result<&'a [u8]> {
        let len = u16::from_be_bytes(self.take(2)?.try_into().expect("two bytes"));
        self.take(len.into())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Builds a `.bit` file.
    pub(crate) fn bit_file(part: &str, data: &[u8]) -> Vec<u8> {
        let mut file = vec![0, 9, 0x0F, 0xF0, 0x0F, 0xF0, 0x0F, 0xF0, 0x0F, 0xF0, 0, 0, 1];
        for (tag, text) in
            [(b'a', "top;Version=2023.1"), (b'b', part), (b'c', "2024/01/02"), (b'd', "03:04:05")]
        {
            file.push(tag);
            file.extend((text.len() as u16 + 1).to_be_bytes());
            file.extend(text.as_bytes());
            file.push(0);
        }
        file.push(b'e');
        file.extend((data.len() as u32).to_be_bytes());
        file.extend(data);
        file
    }

    #[test]
    fn header_and_byte_order() {
        let bit = Bitstream::parse(&bit_file("xczu49dr-ffvf1760-2-e", &[1, 2, 3, 4, 5, 6, 7, 8])).unwrap();
        assert_eq!((bit.design.as_str(), bit.date.as_str()), ("top;Version=2023.1", "2024/01/02"));
        assert_eq!((bit.part.as_str(), bit.time.as_str()), ("xczu49dr-ffvf1760-2-e", "03:04:05"));
        assert_eq!(bit.to_firmware(), [4, 3, 2, 1, 8, 7, 6, 5]);
    }

    #[test]
    fn device_names() {
        let is_for = |part, device| Bitstream::parse(&bit_file(part, &[0; 4])).unwrap().is_for(device);
        assert!(is_for("xczu49dr-ffvf1760-2-e", "xczu49dr"));
        assert!(is_for("7z020clg400", "xc7z020"));
        assert!(!is_for("xczu48dr-ffvg1517-2-e", "xczu49dr"));
    }

    #[test]
    fn damaged_files_are_errors() {
        let good = bit_file("p", &[1; 8]);
        for len in 0..good.len() {
            assert!(Bitstream::parse(&good[..len]).is_err(), "{len}");
        }
        assert!(Bitstream::parse(&[good, vec![0; 4]].concat()).is_err());
        assert!(Bitstream::parse(b"\xff\xff\xff\xff\xaa\x99\x55\x66").is_err());
    }
}
