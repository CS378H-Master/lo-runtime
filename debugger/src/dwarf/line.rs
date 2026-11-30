//! DWARF 5 line-program header and state machine for native LO.

use super::abbrev::AttrSpec;
use super::info::{read_form, Attribute, StringSections};
use super::reader::Reader;
use crate::error::{Error, Result};
use crate::model::{LineRow, LineTable};

pub fn parse(data: &[u8], strings: &StringSections<'_>) -> Result<LineTable> {
    let mut section = Reader::new(data, ".debug_line");
    let length = section.u32()?;
    if length >= 0xfffffff0 {
        return Err(Error::Unsupported(
            "DWARF64 or reserved line-program length".into(),
        ));
    }
    let mut program = section.subreader(length as usize)?;
    if program.u16()? != 5 || program.u8()? != 8 || program.u8()? != 0 {
        return Err(Error::Unsupported(
            "expected a DWARF 5 line program with 8-byte addresses and no segments".into(),
        ));
    }

    let header_length = program.u32()?;
    let mut header = program.subreader(header_length as usize)?;
    let min_instruction = header.u8()?;
    if header.u8()? != 1 {
        return Err(Error::Unsupported(
            "multiple operations per line-program instruction".into(),
        ));
    }
    let default_is_stmt = match header.u8()? {
        0 => false,
        1 => true,
        _ => return Err(header.error("invalid default_is_stmt value")),
    };
    let line_base = i64::from(header.i8()?);
    let line_range = header.u8()?;
    let opcode_base = header.u8()?;
    if min_instruction == 0 || line_range == 0 || opcode_base == 0 {
        return Err(header.error("zero instruction length, line range, or opcode base"));
    }
    header.bytes(usize::from(opcode_base - 1))?; // Standard opcode operand counts.
    read_paths(&mut header, strings)?; // Directory table; FILE uses the file's base name.
    let files = read_paths(&mut header, strings)?;
    if !header.is_empty() {
        return Err(header.error("extra bytes in the line header"));
    }

    let mut rows: Vec<LineRow> = Vec::new();
    let mut state = State::new(default_is_stmt);
    let mut active = false;
    while !program.is_empty() {
        active = true;
        let opcode = program.u8()?;
        let (emit, end_sequence) = match opcode {
            0 => {
                let length = program.uleb()?;
                let length = usize::try_from(length)
                    .map_err(|_| program.error("extended opcode length overflow"))?;
                let mut instruction = program.subreader(length)?;
                let emit = match instruction.u8()? {
                    1 => true, // end_sequence
                    2 => {
                        // set_address
                        state.address = instruction.u64()?;
                        false
                    }
                    4 => {
                        // set_discriminator
                        instruction.uleb()?;
                        false
                    }
                    code => return Err(Error::Unsupported(format!("DW_LNE opcode {code}"))),
                };
                if !instruction.is_empty() {
                    return Err(instruction.error("extra bytes in extended opcode"));
                }
                (emit, emit)
            }
            special if special >= opcode_base => {
                let adjusted = special - opcode_base;
                state.advance_address(
                    u64::from(adjusted / line_range) * u64::from(min_instruction),
                    &program,
                )?;
                state.advance_line(line_base + i64::from(adjusted % line_range), &program)?;
                (true, false)
            }
            1 => (true, false), // copy
            standard => {
                match standard {
                    2 => {
                        // advance_pc
                        let units = program.uleb()?;
                        let bytes = units
                            .checked_mul(u64::from(min_instruction))
                            .ok_or_else(|| program.error("address delta overflow"))?;
                        state.advance_address(bytes, &program)?;
                    }
                    3 => {
                        // advance_line
                        let delta = program.sleb()?;
                        state.advance_line(delta, &program)?;
                    }
                    4 => {
                        // set_file
                        state.file = usize::try_from(program.uleb()?)
                            .map_err(|_| program.error("file index overflow"))?;
                    }
                    5 | 12 => {
                        // set_column / set_isa
                        program.uleb()?;
                    }
                    6 => state.is_stmt = !state.is_stmt, // negate_stmt
                    7 | 11 => {}                         // set_basic_block / set_epilogue_begin
                    8 => {
                        // const_add_pc
                        let bytes = u64::from((255 - opcode_base) / line_range)
                            * u64::from(min_instruction);
                        state.advance_address(bytes, &program)?;
                    }
                    9 => {
                        // fixed_advance_pc
                        let bytes = program.u16()?;
                        state.advance_address(bytes.into(), &program)?;
                    }
                    10 => state.prologue_end = true,
                    other => return Err(Error::Unsupported(format!("DW_LNS opcode {other}"))),
                }
                (false, false)
            }
        };
        if emit {
            if state.file >= files.len() {
                return Err(program.error("file index outside the file table"));
            }
            if rows
                .last()
                .is_some_and(|row| !row.end_sequence && row.address > state.address)
            {
                return Err(program.error("line addresses decrease within a sequence"));
            }
            rows.push(LineRow {
                address: state.address,
                file: state.file,
                line: u32::try_from(state.line)
                    .map_err(|_| program.error("line number outside u32"))?,
                is_stmt: state.is_stmt,
                prologue_end: state.prologue_end,
                end_sequence,
            });
            state.prologue_end = false;
            if end_sequence {
                state = State::new(default_is_stmt);
                active = false;
            }
        }
    }
    if active {
        return Err(program.error("line sequence has no end_sequence"));
    }
    Ok(LineTable { files, rows })
}

fn read_paths<'a>(input: &mut Reader<'a>, strings: &StringSections<'a>) -> Result<Vec<String>> {
    let format_count = input.u8()?;
    let mut formats = Vec::new();
    for _ in 0..format_count {
        formats.push(AttrSpec {
            name: input.uleb()?,
            form: input.uleb()?,
            implicit_const: None,
        });
    }
    let entry_count = input.uleb()?;
    if entry_count > 0 && formats.iter().filter(|format| format.name == 1).count() != 1 {
        return Err(input.error("line table entry format needs one path"));
    }
    let mut paths = Vec::new();
    for _ in 0..entry_count {
        let mut path = None;
        for &format in &formats {
            let value = read_form(input, format, strings)?;
            if format.name == 1 {
                // DW_LNCT_path
                let Attribute::Text(text) = value else {
                    return Err(input.error("non-string line table path"));
                };
                path = Some(text);
            }
        }
        paths.push(
            path.ok_or_else(|| input.error("missing line table path"))?
                .into(),
        );
    }
    Ok(paths)
}

struct State {
    address: u64,
    file: usize,
    line: i64,
    is_stmt: bool,
    prologue_end: bool,
}

impl State {
    fn new(is_stmt: bool) -> Self {
        Self {
            address: 0,
            file: 1,
            line: 1,
            is_stmt,
            prologue_end: false,
        }
    }

    fn advance_address(&mut self, delta: u64, input: &Reader<'_>) -> Result<()> {
        self.address = self
            .address
            .checked_add(delta)
            .ok_or_else(|| input.error("address overflow"))?;
        Ok(())
    }

    fn advance_line(&mut self, delta: i64, input: &Reader<'_>) -> Result<()> {
        self.line = self
            .line
            .checked_add(delta)
            .ok_or_else(|| input.error("line number overflow"))?;
        Ok(())
    }
}
