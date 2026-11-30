//! ELF64 little-endian x86-64 section and symbol reader.

use crate::dwarf::reader::{str_at, Reader};
use crate::error::{Error, Result};
use crate::model::{Addr, Symbol, SymbolKind};

const ELF64_SECTION_SIZE: u64 = 64;
const ELF64_SYMBOL_SIZE: u64 = 24;
const SHT_SYMTAB: u32 = 2;
const SHT_STRTAB: u32 = 3;
const SHT_NOBITS: u32 = 8;

#[derive(Clone, Debug)]
pub struct Section {
    pub name: String,
    /// Load address, zero for non-alloc sections.
    pub addr: Addr,
    pub offset: u64,
    pub size: u64,
    pub kind: u32,
}

struct SectionHeader {
    name: u32,
    section: Section,
    link: u32,
    entry_size: u64,
}

#[derive(Debug)]
pub struct ElfFile {
    data: Vec<u8>,
    /// ET_EXEC (2) or ET_DYN (3). The process layer handles any load bias.
    pub elf_type: u16,
    pub entry: Addr,
    pub sections: Vec<Section>,
    symbol_table: Option<(usize, usize, u64)>,
}

impl ElfFile {
    pub fn open(path: &std::path::Path) -> Result<Self> {
        Self::parse(std::fs::read(path)?)
    }

    pub fn parse(data: Vec<u8>) -> Result<Self> {
        let mut header = Reader::new(&data, "ELF header");
        let ident = header.bytes(16)?;
        if &ident[..4] != b"\x7fELF" {
            return Err(Error::parse("ELF header", "bad magic"));
        }
        if ident[4..7] != [2, 1, 1] {
            return Err(Error::Unsupported(
                "expected ELF64, little-endian, version 1".into(),
            ));
        }
        let elf_type = header.u16()?;
        let machine = header.u16()?;
        if !matches!(elf_type, 2 | 3) || machine != 62 || header.u32()? != 1 {
            return Err(Error::Unsupported(
                "expected an x86-64 ELF executable or shared object".into(),
            ));
        }
        let entry = header.u64()?;
        header.u64()?; // Program-header offset.
        let section_offset = header.u64()?;
        header.bytes(10)?; // Flags and program-header metadata.
        let section_size = u64::from(header.u16()?);
        let mut count = u64::from(header.u16()?);
        let mut name_index = u32::from(header.u16()?);

        let mut sections = Vec::new();
        let mut symbol_table = None;
        if section_offset != 0 {
            if section_size != ELF64_SECTION_SIZE {
                return Err(Error::parse("ELF section table", "unexpected header size"));
            }
            let first = section_header(file_range(&data, section_offset, section_size)?)?;
            if count == 0 {
                count = first.section.size;
            }
            if name_index == 0xffff {
                name_index = first.link;
            }
            let size = section_size
                .checked_mul(count)
                .ok_or_else(|| Error::parse("ELF section table", "size overflow"))?;
            let table = file_range(&data, section_offset, size)?;
            let headers: Vec<_> = table
                .as_chunks::<{ ELF64_SECTION_SIZE as usize }>()
                .0
                .iter()
                .map(|bytes| section_header(bytes))
                .collect::<Result<_>>()?;
            let names = if name_index == 0 {
                &[][..]
            } else {
                let names = headers.get(name_index as usize).ok_or_else(|| {
                    Error::parse("ELF section table", "invalid section name table index")
                })?;
                if names.section.kind != SHT_STRTAB {
                    return Err(Error::parse(
                        "ELF section table",
                        "section names do not reference a string table",
                    ));
                }
                file_range(&data, names.section.offset, names.section.size)?
            };

            for (index, mut item) in headers.into_iter().enumerate() {
                if index != 0 && item.section.kind != SHT_NOBITS {
                    file_range(&data, item.section.offset, item.section.size)?;
                }
                if item.name != 0 {
                    item.section.name =
                        str_at(names, u64::from(item.name), "ELF section names")?.into();
                }
                if item.section.kind == SHT_SYMTAB && item.section.name == ".symtab" {
                    symbol_table = Some((index, item.link as usize, item.entry_size));
                }
                sections.push(item.section);
            }
        } else if count != 0 || name_index != 0 {
            return Err(Error::parse(
                "ELF section table",
                "missing section header offset",
            ));
        }
        Ok(Self {
            data,
            elf_type,
            entry,
            sections,
            symbol_table,
        })
    }

    pub fn section(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.name == name)
    }

    /// SHT_NOBITS has a logical size but occupies no bytes in the file.
    pub fn section_data(&self, section: &Section) -> &[u8] {
        if matches!(section.kind, 0 | SHT_NOBITS) {
            return &[];
        }
        file_range(&self.data, section.offset, section.size).unwrap_or(&[])
    }

    pub fn require(&self, name: &'static str) -> Result<&[u8]> {
        let section = self
            .section(name)
            .ok_or_else(|| Error::parse(name, "section not present (built without -g?)"))?;
        Ok(self.section_data(section))
    }

    pub fn symbols(&self) -> Result<Vec<Symbol>> {
        let (sym_index, string_index, entry_size) = self
            .symbol_table
            .ok_or_else(|| Error::parse(".symtab", "section not present"))?;
        let symbols = &self.sections[sym_index];
        let strings = self
            .sections
            .get(string_index)
            .filter(|s| s.kind == SHT_STRTAB)
            .ok_or_else(|| Error::parse(".symtab", "invalid linked string table"))?;
        if entry_size != ELF64_SYMBOL_SIZE || !symbols.size.is_multiple_of(entry_size) {
            return Err(Error::parse(
                ".symtab",
                "invalid entry size or truncated table",
            ));
        }
        let strings = self.section_data(strings);
        self.section_data(symbols)
            .chunks_exact(entry_size as usize)
            .map(|bytes| {
                let mut symbol = Reader::new(bytes, ".symtab");
                let offset = symbol.u32()?;
                let kind = match symbol.u8()? & 0xf {
                    1 => SymbolKind::Object,
                    2 => SymbolKind::Func,
                    _ => SymbolKind::Other,
                };
                symbol.bytes(3)?; // Visibility and section index.
                let value = symbol.u64()?;
                let size = symbol.u64()?;
                let name = str_at(strings, u64::from(offset), "ELF symbol names")?.into();
                Ok(Symbol {
                    name,
                    value,
                    size,
                    kind,
                })
            })
            .collect()
    }
}

fn section_header(bytes: &[u8]) -> Result<SectionHeader> {
    let mut input = Reader::new(bytes, "ELF section header");
    let name = input.u32()?;
    let kind = input.u32()?;
    input.u64()?; // Flags.
    let addr = input.u64()?;
    let offset = input.u64()?;
    let size = input.u64()?;
    let link = input.u32()?;
    input.bytes(12)?; // Info and alignment.
    let entry_size = input.u64()?;
    Ok(SectionHeader {
        name,
        section: Section {
            name: String::new(),
            addr,
            offset,
            size,
            kind,
        },
        link,
        entry_size,
    })
}

fn file_range(data: &[u8], offset: u64, size: u64) -> Result<&[u8]> {
    let out_of_bounds = || {
        Error::parse(
            "ELF file",
            format!("byte range 0x{offset:x} + 0x{size:x} is out of bounds"),
        )
    };
    let start = usize::try_from(offset).map_err(|_| out_of_bounds())?;
    let length = usize::try_from(size).map_err(|_| out_of_bounds())?;
    let end = start.checked_add(length).ok_or_else(out_of_bounds)?;
    data.get(start..end).ok_or_else(out_of_bounds)
}
