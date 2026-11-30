//! Little-endian byte cursor shared by every DWARF / `.eh_frame` parser.
//! **Owner: Sarthak (P4.8b).** Write this first; everything else uses it.
//!
//! Done when: unit tests cover ULEB128/SLEB128 edge cases (DWARF 5 spec
//! §7.6 examples: 2, 127, 128, 129, 130, 12857 and -2, -127, -128, -129)
//! and reads past the end return a parse error, never panic.

use crate::error::Result;

pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    /// Names the structure being read, for error messages.
    what: &'static str,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8], what: &'static str) -> Self {
        Reader { data, pos: 0, what }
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

    pub fn u8(&mut self) -> Result<u8> {
        todo!("P4.8b")
    }
    pub fn u16(&mut self) -> Result<u16> {
        todo!("P4.8b")
    }
    pub fn u32(&mut self) -> Result<u32> {
        todo!("P4.8b")
    }
    pub fn u64(&mut self) -> Result<u64> {
        todo!("P4.8b")
    }
    pub fn i8(&mut self) -> Result<i8> {
        todo!("P4.8b")
    }
    pub fn uleb(&mut self) -> Result<u64> {
        todo!("P4.8b: ULEB128")
    }
    pub fn sleb(&mut self) -> Result<i64> {
        todo!("P4.8b: SLEB128")
    }
    /// NUL-terminated string (DW_FORM_string, file names, augmentation).
    pub fn cstr(&mut self) -> Result<&'a str> {
        todo!("P4.8b")
    }
    pub fn bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        todo!("P4.8b")
    }
}

/// Read a NUL-terminated string at `offset` in a string section
/// (`.debug_str` / `.debug_line_str`).
pub fn str_at<'a>(section: &'a [u8], offset: u64, what: &'static str) -> Result<&'a str> {
    todo!("P4.8b")
}
