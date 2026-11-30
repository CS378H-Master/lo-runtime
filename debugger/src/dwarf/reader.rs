//! Bounds-checked little-endian cursor for ELF and DWARF.

use crate::error::{Error, Result};

pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    what: &'static str,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8], what: &'static str) -> Self {
        Self { data, pos: 0, what }
    }

    pub fn pos(&self) -> usize {
        self.pos
    }

    pub fn seek(&mut self, pos: usize) {
        self.pos = pos;
    }

    pub fn is_empty(&self) -> bool {
        self.pos >= self.data.len()
    }

    pub(super) fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    pub(super) fn subreader(&mut self, n: usize) -> Result<Self> {
        Ok(Self::new(self.bytes(n)?, self.what))
    }

    pub(super) fn error(&self, message: &str) -> Error {
        Error::parse(self.what, format!("offset 0x{:x}: {message}", self.pos))
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut bytes = [0; N];
        bytes.copy_from_slice(self.bytes(N)?);
        Ok(bytes)
    }

    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.array::<1>()?[0])
    }

    pub fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    pub fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    pub fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.array()?))
    }

    pub fn i8(&mut self) -> Result<i8> {
        Ok(i8::from_le_bytes(self.array()?))
    }

    pub fn uleb(&mut self) -> Result<u64> {
        let mut value = 0;
        for shift in (0..64).step_by(7) {
            let byte = self.u8()?;
            let payload = u64::from(byte & 0x7f);
            if shift == 63 && payload > 1 {
                break;
            }
            value |= payload << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(self.error("ULEB128 does not fit in u64"))
    }

    pub fn sleb(&mut self) -> Result<i64> {
        let mut value = 0_i128;
        for shift in (0..64).step_by(7) {
            let byte = self.u8()?;
            value |= i128::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                if byte & 0x40 != 0 {
                    value -= 1_i128 << (shift + 7);
                }
                return i64::try_from(value).map_err(|_| self.error("SLEB128 does not fit in i64"));
            }
        }
        Err(self.error("SLEB128 does not fit in i64"))
    }

    /// NUL-terminated UTF-8 string.
    pub fn cstr(&mut self) -> Result<&'a str> {
        let tail = self
            .data
            .get(self.pos..)
            .ok_or_else(|| self.error("string outside section"))?;
        let length = tail
            .iter()
            .position(|&byte| byte == 0)
            .ok_or_else(|| self.error("unterminated string"))?;
        let value =
            std::str::from_utf8(&tail[..length]).map_err(|_| self.error("string is not UTF-8"))?;
        self.pos += length + 1;
        Ok(value)
    }

    pub fn bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| self.error("length overflow"))?;
        let value = self
            .data
            .get(self.pos..end)
            .ok_or_else(|| self.error("truncated input"))?;
        self.pos = end;
        Ok(value)
    }
}

pub fn str_at<'a>(section: &'a [u8], offset: u64, what: &'static str) -> Result<&'a str> {
    let mut reader = Reader::new(section, what);
    reader.seek(usize::try_from(offset).map_err(|_| reader.error("string offset overflow"))?);
    reader.cstr()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsigned_and_signed_leb_boundaries() {
        for (bytes, expected) in [
            (&[2][..], 2),
            (&[127], 127),
            (&[128, 1], 128),
            (&[129, 1], 129),
            (&[130, 1], 130),
            (&[185, 100], 12857),
            (&[255, 255, 255, 255, 255, 255, 255, 255, 255, 1], u64::MAX),
        ] {
            assert_eq!(Reader::new(bytes, "test").uleb().unwrap(), expected);
        }
        for (bytes, expected) in [
            (&[126][..], -2),
            (&[129, 127], -127),
            (&[128, 127], -128),
            (&[255, 126], -129),
            (
                &[128, 128, 128, 128, 128, 128, 128, 128, 128, 127],
                i64::MIN,
            ),
            (&[255, 255, 255, 255, 255, 255, 255, 255, 255, 0], i64::MAX),
        ] {
            assert_eq!(Reader::new(bytes, "test").sleb().unwrap(), expected);
        }
        assert!(Reader::new(&[128], "test").uleb().is_err());
        assert!(Reader::new(&[128; 10], "test").uleb().is_err());
        assert!(Reader::new(&[127; 1], "test").u32().is_err());
        assert!(str_at(b"unterminated", 0, "test").is_err());
    }
}
