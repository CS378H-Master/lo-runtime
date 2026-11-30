//! ELF64 little-endian reader. **Owner: Sarthak (P4.8a).**
//!
//! Scope: the ELF header, the section header table, section names from
//! `.shstrtab`, and `.symtab` + `.strtab`. Nothing else is needed: the
//! debugger finds `.debug_*` and `.eh_frame` by section name. Brand ch. 11.
//!
//! Reject (with [`Error::Unsupported`]) anything that is not ELFCLASS64,
//! ELFDATA2LSB, EM_X86_64. `ET_EXEC` is expected; accept `ET_DYN` but leave
//! the load bias to the process layer (agent context §3.3).
//!
//! Done when: unit tests parse a checked-in fixture (`tests/fixtures/`) and
//! the section list and the `lo_method_*` / `main` symbols match
//! `readelf -S -s` on the same file.

use crate::error::{Error, Result};
use crate::model::{Addr, Symbol};

#[derive(Clone, Debug)]
pub struct Section {
    pub name: String,
    /// `sh_addr`: load address (0 for non-alloc sections like `.debug_info`).
    pub addr: Addr,
    /// `sh_offset`: byte offset in the file.
    pub offset: u64,
    pub size: u64,
    /// `sh_type` (SHT_PROGBITS = 1, SHT_SYMTAB = 2, ...).
    pub kind: u32,
}

#[derive(Debug)]
pub struct ElfFile {
    data: Vec<u8>,
    /// `e_type` (ET_EXEC = 2, ET_DYN = 3).
    pub elf_type: u16,
    pub entry: Addr,
    pub sections: Vec<Section>,
}

impl ElfFile {
    pub fn open(path: &std::path::Path) -> Result<Self> {
        Self::parse(std::fs::read(path)?)
    }

    /// Parse the ELF header and section table; keep `data` for section reads.
    pub fn parse(data: Vec<u8>) -> Result<Self> {
        todo!("P4.8a: ELF64 header + section headers + .shstrtab names")
    }

    pub fn section(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.name == name)
    }

    /// The bytes of a section (empty for SHT_NOBITS).
    pub fn section_data(&self, section: &Section) -> &[u8] {
        let start = section.offset as usize;
        let end = start + section.size as usize;
        self.data.get(start..end).unwrap_or(&[])
    }

    /// Bytes of the named section, or a parse error naming what is missing.
    pub fn require(&self, name: &'static str) -> Result<&[u8]> {
        let section = self
            .section(name)
            .ok_or_else(|| Error::parse(name, "section not present (built without -g?)"))?;
        Ok(self.section_data(section))
    }

    /// `.symtab` entries with names from `.strtab`.
    pub fn symbols(&self) -> Result<Vec<Symbol>> {
        todo!("P4.8a: .symtab/.strtab (Elf64_Sym, 24 bytes each)")
    }
}
