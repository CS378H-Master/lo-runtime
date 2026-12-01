//! ELF64 little-endian x86-64 section and symbol reader.

use crate::dwarf::reader::{str_at, Reader};
use crate::error::{Error, Result};
use crate::model::{Addr, Symbol, SymbolKind};

const ELF64_SECTION_SIZE: u64 = 64;
const ELF64_SYMBOL_SIZE: u64 = 24;
const SHT_NULL: u32 = 0;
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
    name_offset: u32,
    section: Section,
    linked_section: u32,
    entry_size: u64,
}

#[derive(Debug)]
struct SymbolTable {
    section_index: usize,
    string_table_index: usize,
    entry_size: u64,
}

#[derive(Debug)]
pub struct ElfFile {
    data: Vec<u8>,
    /// ET_EXEC (2) or ET_DYN (3). The process layer handles any load bias.
    pub elf_type: u16,
    pub entry: Addr,
    pub sections: Vec<Section>,
    symbol_table: Option<SymbolTable>,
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
        let section_count = u64::from(header.u16()?);
        let section_name_index = u32::from(header.u16()?);
        let (sections, symbol_table) = read_sections(
            &data,
            section_offset,
            section_size,
            section_count,
            section_name_index,
        )?;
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
        if matches!(section.kind, SHT_NULL | SHT_NOBITS) {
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
        let table = self
            .symbol_table
            .as_ref()
            .ok_or_else(|| Error::parse(".symtab", "section not present"))?;
        let symbols = &self.sections[table.section_index];
        let strings = self
            .sections
            .get(table.string_table_index)
            .filter(|s| s.kind == SHT_STRTAB)
            .ok_or_else(|| Error::parse(".symtab", "invalid linked string table"))?;
        if table.entry_size != ELF64_SYMBOL_SIZE || !symbols.size.is_multiple_of(table.entry_size) {
            return Err(Error::parse(
                ".symtab",
                "invalid entry size or truncated table",
            ));
        }
        let strings = self.section_data(strings);
        self.section_data(symbols)
            .chunks_exact(table.entry_size as usize)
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

fn read_sections(
    data: &[u8],
    offset: u64,
    entry_size: u64,
    mut count: u64,
    mut name_table_index: u32,
) -> Result<(Vec<Section>, Option<SymbolTable>)> {
    if offset == 0 {
        if count != 0 || name_table_index != 0 {
            return Err(Error::parse(
                "ELF section table",
                "missing section header offset",
            ));
        }
        return Ok((Vec::new(), None));
    }
    if entry_size != ELF64_SECTION_SIZE {
        return Err(Error::parse("ELF section table", "unexpected header size"));
    }

    // The reserved header at index zero carries extended table indices.
    let first = read_section_header(file_range(data, offset, entry_size)?)?;
    if count == 0 {
        count = first.section.size;
    }
    if name_table_index == 0xffff {
        name_table_index = first.linked_section;
    }
    let table_size = entry_size
        .checked_mul(count)
        .ok_or_else(|| Error::parse("ELF section table", "size overflow"))?;
    let headers: Vec<_> = file_range(data, offset, table_size)?
        .as_chunks::<{ ELF64_SECTION_SIZE as usize }>()
        .0
        .iter()
        .map(|bytes| read_section_header(bytes))
        .collect::<Result<_>>()?;
    let names = section_names(data, &headers, name_table_index)?;

    let mut sections = Vec::new();
    let mut symbol_table = None;
    for (index, header) in headers.into_iter().enumerate() {
        let mut section = header.section;
        if index != 0 && section.kind != SHT_NOBITS {
            file_range(data, section.offset, section.size)?;
        }
        if header.name_offset != 0 {
            section.name =
                str_at(names, u64::from(header.name_offset), "ELF section names")?.into();
        }
        if section.kind == SHT_SYMTAB && section.name == ".symtab" {
            symbol_table = Some(SymbolTable {
                section_index: index,
                string_table_index: header.linked_section as usize,
                entry_size: header.entry_size,
            });
        }
        sections.push(section);
    }
    Ok((sections, symbol_table))
}

fn section_names<'a>(data: &'a [u8], headers: &[SectionHeader], index: u32) -> Result<&'a [u8]> {
    if index == 0 {
        return Ok(&[]);
    }
    let header = headers
        .get(index as usize)
        .ok_or_else(|| Error::parse("ELF section table", "invalid section name table index"))?;
    let table = &header.section;
    if table.kind != SHT_STRTAB {
        return Err(Error::parse(
            "ELF section table",
            "section names do not reference a string table",
        ));
    }
    file_range(data, table.offset, table.size)
}

fn read_section_header(bytes: &[u8]) -> Result<SectionHeader> {
    let mut input = Reader::new(bytes, "ELF section header");
    let name_offset = input.u32()?;
    let kind = input.u32()?;
    input.u64()?; // Flags.
    let addr = input.u64()?;
    let offset = input.u64()?;
    let size = input.u64()?;
    let linked_section = input.u32()?;
    input.bytes(12)?; // Info and alignment.
    let entry_size = input.u64()?;
    Ok(SectionHeader {
        name_offset,
        section: Section {
            name: String::new(),
            addr,
            offset,
            size,
            kind,
        },
        linked_section,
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
