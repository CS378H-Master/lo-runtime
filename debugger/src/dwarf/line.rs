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

    let (encoding, files) = read_header(&mut program, strings)?;
    let rows = read_rows(&mut program, &encoding, files.len())?;
    Ok(LineTable { files, rows })
}

struct LineEncoding {
    min_instruction_length: u8,
    default_is_stmt: bool,
    line_base: i64,
    line_range: u8,
    opcode_base: u8,
}

impl LineEncoding {
    fn special_address_delta(&self, adjusted_opcode: u8) -> u64 {
        u64::from(adjusted_opcode / self.line_range) * u64::from(self.min_instruction_length)
    }
}

fn read_header<'a>(
    program: &mut Reader<'a>,
    strings: &StringSections<'a>,
) -> Result<(LineEncoding, Vec<String>)> {
    let header_length = program.u32()?;
    let mut header = program.subreader(header_length as usize)?;
    let min_instruction_length = header.u8()?;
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
    if min_instruction_length == 0 || line_range == 0 || opcode_base == 0 {
        return Err(header.error("zero instruction length, line range, or opcode base"));
    }
    header.bytes(usize::from(opcode_base - 1))?; // Standard opcode operand counts.
    read_paths(&mut header, strings)?; // Directory table; FILE uses the file's base name.
    let files = read_paths(&mut header, strings)?;
    if !header.is_empty() {
        return Err(header.error("extra bytes in the line header"));
    }
    Ok((
        LineEncoding {
            min_instruction_length,
            default_is_stmt,
            line_base,
            line_range,
            opcode_base,
        },
        files,
    ))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RowAction {
    Continue,
    Emit,
    EndSequence,
}

fn read_rows(
    program: &mut Reader<'_>,
    encoding: &LineEncoding,
    file_count: usize,
) -> Result<Vec<LineRow>> {
    let mut rows: Vec<LineRow> = Vec::new();
    let mut state = LineState::new(encoding.default_is_stmt);
    let mut sequence_open = false;
    while !program.is_empty() {
        let action = state.execute(program, encoding)?;
        sequence_open = action != RowAction::EndSequence;
        if action == RowAction::Continue {
            continue;
        }
        if state.file >= file_count {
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
            end_sequence: !sequence_open,
        });
        if sequence_open {
            state.prologue_end = false;
        } else {
            state = LineState::new(encoding.default_is_stmt);
        }
    }
    if sequence_open {
        return Err(program.error("line sequence has no end_sequence"));
    }
    Ok(rows)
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

struct LineState {
    address: u64,
    file: usize,
    line: i64,
    is_stmt: bool,
    prologue_end: bool,
}

impl LineState {
    fn new(is_stmt: bool) -> Self {
        Self {
            address: 0,
            file: 1,
            line: 1,
            is_stmt,
            prologue_end: false,
        }
    }

    fn execute(&mut self, program: &mut Reader<'_>, encoding: &LineEncoding) -> Result<RowAction> {
        let opcode = program.u8()?;
        if opcode == 0 {
            return self.execute_extended(program);
        }
        if opcode >= encoding.opcode_base {
            let adjusted = opcode - encoding.opcode_base;
            self.advance_address(encoding.special_address_delta(adjusted), program)?;
            self.advance_line(
                encoding.line_base + i64::from(adjusted % encoding.line_range),
                program,
            )?;
            return Ok(RowAction::Emit);
        }
        match opcode {
            1 => return Ok(RowAction::Emit), // DW_LNS_copy
            2 => {
                // DW_LNS_advance_pc
                let units = program.uleb()?;
                let bytes = units
                    .checked_mul(u64::from(encoding.min_instruction_length))
                    .ok_or_else(|| program.error("address delta overflow"))?;
                self.advance_address(bytes, program)?;
            }
            3 => {
                // DW_LNS_advance_line
                let delta = program.sleb()?;
                self.advance_line(delta, program)?;
            }
            4 => {
                // DW_LNS_set_file
                self.file = usize::try_from(program.uleb()?)
                    .map_err(|_| program.error("file index overflow"))?;
            }
            5 | 12 => {
                // DW_LNS_set_column / DW_LNS_set_isa
                program.uleb()?;
            }
            6 => self.is_stmt = !self.is_stmt, // DW_LNS_negate_stmt
            7 | 11 => {}                       // DW_LNS_set_basic_block / DW_LNS_set_epilogue_begin
            8 => {
                // DW_LNS_const_add_pc
                let adjusted = u8::MAX - encoding.opcode_base;
                self.advance_address(encoding.special_address_delta(adjusted), program)?;
            }
            9 => {
                // DW_LNS_fixed_advance_pc
                let bytes = program.u16()?;
                self.advance_address(bytes.into(), program)?;
            }
            10 => self.prologue_end = true, // DW_LNS_set_prologue_end
            other => return Err(Error::Unsupported(format!("DW_LNS opcode {other}"))),
        }
        Ok(RowAction::Continue)
    }

    fn execute_extended(&mut self, program: &mut Reader<'_>) -> Result<RowAction> {
        let length = usize::try_from(program.uleb()?)
            .map_err(|_| program.error("extended opcode length overflow"))?;
        let mut instruction = program.subreader(length)?;
        let action = match instruction.u8()? {
            1 => RowAction::EndSequence, // DW_LNE_end_sequence
            2 => {
                // DW_LNE_set_address
                self.address = instruction.u64()?;
                RowAction::Continue
            }
            4 => {
                // DW_LNE_set_discriminator
                instruction.uleb()?;
                RowAction::Continue
            }
            code => return Err(Error::Unsupported(format!("DW_LNE opcode {code}"))),
        };
        if !instruction.is_empty() {
            return Err(instruction.error("extra bytes in extended opcode"));
        }
        Ok(action)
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
