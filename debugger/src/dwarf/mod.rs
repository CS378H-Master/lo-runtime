//! DWARF 5 and `.eh_frame` readers. **Owner: Sarthak (P4.8b–d).**
//!
//! The contract is LO reference ch. 9 ("a closed contract — what it names,
//! you emit; what it excludes, you must not need"). Each sub-parser decodes
//! straight into [`crate::model`] types and rejects anything outside the
//! subset with [`crate::error::Error::Unsupported`] instead of guessing.
//!
//! Consumers must accept both inline `DW_FORM_string` and `DW_FORM_strp` /
//! `DW_FORM_line_strp` (§9.1): ours inlines `.debug_info` strings, and `as`
//! writes the line program's file table to `.debug_line_str`.
//!
//! Cross-check oracle while developing: `llvm-dwarfdump --debug-info
//! --debug-line --eh-frame <fixture>` and `readelf --debug-dump=frames`.

pub mod abbrev;
pub mod cfi;
pub mod expr;
pub mod info;
pub mod line;
pub mod reader;

use crate::elf::ElfFile;
use crate::error::{Error, Result};
use crate::model::{LineTable, Program};

/// Everything the engine needs from the binary.
#[derive(Debug)]
pub struct DebugData {
    pub program: Program,
    pub lines: LineTable,
    pub cfi: cfi::Cfi,
}

/// Decode `.debug_abbrev` + `.debug_info`, `.debug_line`, and `.eh_frame`.
pub fn load(elf: &ElfFile) -> Result<DebugData> {
    let strings = info::StringSections {
        debug_str: elf.section(".debug_str").map(|s| elf.section_data(s)),
        debug_line_str: elf.section(".debug_line_str").map(|s| elf.section_data(s)),
    };
    let (program, line_offset) = info::parse_sections(
        elf.require(".debug_info")?,
        elf.require(".debug_abbrev")?,
        &strings,
    )?;
    let line_data = elf
        .require(".debug_line")?
        .get(line_offset..)
        .ok_or_else(|| Error::parse(".debug_line", "CU line offset outside section"))?;
    let lines = line::parse(line_data, &strings)?;
    let eh_frame = elf
        .section(".eh_frame")
        .ok_or_else(|| crate::error::Error::parse(".eh_frame", "section not present"))?;
    let cfi = cfi::Cfi::parse(elf.section_data(eh_frame), eh_frame.addr)?;
    Ok(DebugData {
        program,
        lines,
        cfi,
    })
}
