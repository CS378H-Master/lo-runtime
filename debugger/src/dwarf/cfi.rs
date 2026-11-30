//! Read .eh_frame and evaluate a covering function's call-frame rules.

use std::collections::{BTreeMap, HashMap};

use super::reader::Reader;
use crate::error::{Error, Result};
use crate::model::{Addr, CfaRule, RegRule, UnwindRow};

struct Encoding;

impl Encoding {
    const ABS_PTR: u8 = 0;
    const PC_RELATIVE: u8 = 0x10;
    const INDIRECT: u8 = 0x80;
    const OMIT: u8 = 0xff;
}

#[derive(Debug)]
struct Instructions {
    bytes: Vec<u8>,
    address: Addr,
}

#[derive(Debug)]
struct Cie {
    code_alignment: u64,
    data_alignment: i64,
    ra_reg: u16,
    pointer_encoding: u8,
    has_augmentation_length: bool,
    initial: Instructions,
}

#[derive(Debug)]
struct Fde {
    start: Addr,
    end: Addr,
    cie: usize,
    instructions: Instructions,
}

#[derive(Debug, Default)]
pub struct Cfi {
    cies: Vec<Cie>,
    fdes: Vec<Fde>,
}

impl Cfi {
    /// The section address is the base for pc-relative encoded pointers.
    pub fn parse(data: &[u8], section_addr: Addr) -> Result<Self> {
        let mut input = Reader::new(data, ".eh_frame");
        let mut cfi = Self::default();
        let mut cie_offsets = HashMap::new();
        while !input.is_empty() {
            let record_offset = input.pos();
            let length = input.u32()?;
            if length == 0 {
                if input
                    .bytes(input.remaining())?
                    .iter()
                    .any(|&byte| byte != 0)
                {
                    return Err(input.error("nonzero bytes after .eh_frame terminator"));
                }
                break;
            }
            if length >= 0xfffffff0 {
                return Err(Error::Unsupported(
                    "DWARF64 or reserved .eh_frame length".into(),
                ));
            }
            let id_offset = input.pos();
            let record_addr = add_address(section_addr, id_offset as u64, &input)?;
            let mut record = input.subreader(length as usize)?;
            let cie_pointer = record.u32()? as usize;
            if cie_pointer == 0 {
                cie_offsets.insert(record_offset, cfi.cies.len());
                cfi.cies.push(parse_cie(&mut record, record_addr)?);
            } else {
                let cie_offset = id_offset
                    .checked_sub(cie_pointer)
                    .ok_or_else(|| record.error("CIE back-reference underflow"))?;
                let &cie_index = cie_offsets
                    .get(&cie_offset)
                    .ok_or_else(|| record.error("FDE points to an unknown CIE"))?;
                cfi.fdes.push(parse_fde(
                    &mut record,
                    record_addr,
                    cie_index,
                    &cfi.cies[cie_index],
                )?);
            }
        }
        Ok(cfi)
    }

    pub fn unwind_row(&self, pc: Addr) -> Result<Option<UnwindRow>> {
        let Some(fde) = self.fdes.iter().find(|fde| fde.start <= pc && pc < fde.end) else {
            return Ok(None);
        };
        let cie = &self.cies[fde.cie];
        let mut initial = State::default();
        execute(&cie.initial, cie, &mut initial, &State::default(), None)?;
        let mut state = initial.clone();
        execute(
            &fde.instructions,
            cie,
            &mut state,
            &initial,
            Some((fde.start, pc)),
        )?;
        let cfa = state
            .cfa
            .ok_or_else(|| Error::parse(".eh_frame", "no CFA rule at this PC"))?;
        Ok(Some(UnwindRow {
            cfa,
            ra_reg: cie.ra_reg,
            rules: state.rules,
        }))
    }
}

fn parse_cie(input: &mut Reader<'_>, record_addr: Addr) -> Result<Cie> {
    let version = input.u8()?;
    if !matches!(version, 1 | 3 | 4) {
        return Err(Error::Unsupported(format!(
            ".eh_frame CIE version {version}"
        )));
    }
    let augmentation = input.cstr()?;
    if version == 4 && (input.u8()? != 8 || input.u8()? != 0) {
        return Err(Error::Unsupported(
            "CIE must use 8-byte addresses without segments".into(),
        ));
    }
    let code_alignment = input.uleb()?;
    if code_alignment == 0 {
        return Err(input.error("zero code alignment"));
    }
    let data_alignment = input.sleb()?;
    let ra_reg = if version == 1 {
        u16::from(input.u8()?)
    } else {
        register(input)?
    };
    let mut pointer_encoding = Encoding::ABS_PTR;
    let has_augmentation_length = augmentation.starts_with('z');
    if let Some(fields) = augmentation.strip_prefix('z') {
        let length = input.uleb()?;
        let length =
            usize::try_from(length).map_err(|_| input.error("CIE augmentation length overflow"))?;
        let mut payload = input.subreader(length)?;
        for field in fields.chars() {
            match field {
                'L' => {
                    payload.u8()?;
                } // LSDA encoding, not needed to unwind.
                'R' => pointer_encoding = payload.u8()?,
                'P' => {
                    // Consume the personality pointer representation. Its value
                    // and indirection are for exception handling, not unwinding.
                    let encoding = payload.u8()?;
                    read_scalar(&mut payload, encoding)?;
                }
                'S' => {} // Signal-frame marker has no payload.
                _ => return Err(Error::Unsupported(format!("CIE augmentation {field:?}"))),
            }
        }
        if !payload.is_empty() {
            return Err(payload.error("extra bytes in CIE augmentation"));
        }
    } else if !augmentation.is_empty() {
        return Err(Error::Unsupported(format!(
            "CIE augmentation {augmentation:?}"
        )));
    }
    Ok(Cie {
        code_alignment,
        data_alignment,
        ra_reg,
        pointer_encoding,
        has_augmentation_length,
        initial: read_instructions(input, record_addr)?,
    })
}

fn parse_fde(
    input: &mut Reader<'_>,
    record_addr: Addr,
    cie_index: usize,
    cie: &Cie,
) -> Result<Fde> {
    let start = read_pointer(input, cie.pointer_encoding, record_addr)?;
    let range = read_scalar(input, cie.pointer_encoding)?;
    let range =
        u64::try_from(range).map_err(|_| input.error("negative or overflowing FDE range"))?;
    let end = add_address(start, range, input)?;
    if cie.has_augmentation_length {
        let length = input.uleb()?;
        let length =
            usize::try_from(length).map_err(|_| input.error("FDE augmentation length overflow"))?;
        input.bytes(length)?;
    }
    Ok(Fde {
        start,
        end,
        cie: cie_index,
        instructions: read_instructions(input, record_addr)?,
    })
}

fn read_instructions(input: &mut Reader<'_>, record_addr: Addr) -> Result<Instructions> {
    let address = add_address(record_addr, input.pos() as u64, input)?;
    let bytes = input.bytes(input.remaining())?.to_vec();
    Ok(Instructions { bytes, address })
}

fn read_pointer(input: &mut Reader<'_>, encoding: u8, address: Addr) -> Result<Addr> {
    if encoding & Encoding::INDIRECT != 0 {
        return Err(Error::Unsupported(format!(
            "indirect FDE pointer encoding 0x{encoding:02x}"
        )));
    }
    let base = match encoding & 0x70 {
        Encoding::ABS_PTR => 0,
        Encoding::PC_RELATIVE => add_address(address, input.pos() as u64, input)?,
        _ => {
            return Err(Error::Unsupported(format!(
                "FDE pointer encoding 0x{encoding:02x}"
            )))
        }
    };
    let value = read_scalar(input, encoding)?;
    u64::try_from(i128::from(base) + value)
        .map_err(|_| input.error("encoded pointer outside address space"))
}

fn read_scalar(input: &mut Reader<'_>, encoding: u8) -> Result<i128> {
    if encoding == Encoding::OMIT {
        return Err(input.error("missing encoded pointer"));
    }
    Ok(match encoding & 0x0f {
        0x00 | 0x04 => input.u64()?.into(),
        0x01 => input.uleb()?.into(),
        0x02 => input.u16()?.into(),
        0x03 => input.u32()?.into(),
        0x08 => (input.u64()? as i64).into(), // signed native pointer
        0x09 => input.sleb()?.into(),
        0x0a => (input.u16()? as i16).into(),
        0x0b => (input.u32()? as i32).into(),
        0x0c => (input.u64()? as i64).into(),
        _ => {
            return Err(Error::Unsupported(format!(
                "encoded pointer format 0x{encoding:02x}"
            )))
        }
    })
}

#[derive(Clone, Default)]
struct State {
    cfa: Option<CfaRule>,
    rules: BTreeMap<u16, RegRule>,
}

impl State {
    fn restore(&mut self, reg: u16, initial: &Self) {
        if let Some(&rule) = initial.rules.get(&reg) {
            self.rules.insert(reg, rule);
        } else {
            self.rules.remove(&reg);
        }
    }

    fn cfa_parts(&self, input: &Reader<'_>) -> Result<(u16, i64)> {
        match self.cfa {
            Some(CfaRule::RegOffset { reg, offset }) => Ok((reg, offset)),
            None => Err(input.error("CFA change before def_cfa")),
        }
    }
}

fn execute(
    instructions: &Instructions,
    cie: &Cie,
    state: &mut State,
    initial: &State,
    range: Option<(Addr, Addr)>,
) -> Result<()> {
    let mut input = Reader::new(&instructions.bytes, ".eh_frame instructions");
    let (mut address, target) = range.unwrap_or((0, u64::MAX));
    let mut saved = Vec::new();

    while !input.is_empty() {
        let opcode = input.u8()?;
        let operand = u16::from(opcode & 0x3f);
        let next_address = match opcode & 0xc0 {
            0x40 => Some(advance(address, operand.into(), cie, &input)?),
            0x80 => {
                let factor = input.uleb()?;
                let offset = factored(i128::from(factor), cie, &input)?;
                state.rules.insert(operand, RegRule::Offset(offset));
                None
            }
            0xc0 => {
                state.restore(operand, initial);
                None
            }
            _ => match opcode {
                0x01 => Some(read_pointer(
                    &mut input,
                    cie.pointer_encoding,
                    instructions.address,
                )?),
                0x02..=0x04 => {
                    let units = match opcode {
                        0x02 => u64::from(input.u8()?),
                        0x03 => u64::from(input.u16()?),
                        _ => u64::from(input.u32()?),
                    };
                    Some(advance(address, units, cie, &input)?)
                }
                _ => {
                    apply(opcode, &mut input, cie, state, initial, &mut saved)?;
                    None
                }
            },
        };
        if let Some(next) = next_address {
            if range.is_none() || next < address {
                return Err(input.error("invalid instruction location change"));
            }
            if target < next {
                return Ok(());
            }
            address = next;
        }
    }
    Ok(())
}

fn apply(
    opcode: u8,
    input: &mut Reader<'_>,
    cie: &Cie,
    state: &mut State,
    initial: &State,
    saved: &mut Vec<State>,
) -> Result<()> {
    match opcode {
        0x00 => {} // nop
        0x05 | 0x11 | 0x14 | 0x15 | 0x2f => {
            let reg = register(input)?;
            let factor = match opcode {
                0x11 | 0x15 => i128::from(input.sleb()?),
                0x2f => -i128::from(input.uleb()?), // GNU_negative_offset_extended
                _ => i128::from(input.uleb()?),
            };
            let offset = factored(factor, cie, input)?;
            let rule = if matches!(opcode, 0x14 | 0x15) {
                RegRule::ValOffset(offset)
            } else {
                RegRule::Offset(offset)
            };
            state.rules.insert(reg, rule);
        }
        0x06 => state.restore(register(input)?, initial), // restore_extended
        0x07 | 0x08 => {
            let reg = register(input)?;
            let rule = if opcode == 0x07 {
                RegRule::Undefined
            } else {
                RegRule::SameValue
            };
            state.rules.insert(reg, rule);
        }
        0x09 => {
            let reg = register(input)?;
            let source = register(input)?;
            state.rules.insert(reg, RegRule::Register(source));
        }
        0x0a => saved.push(state.clone()),
        0x0b => {
            *state = saved
                .pop()
                .ok_or_else(|| input.error("restore_state without remember_state"))?
        }
        0x0c | 0x12 => {
            let reg = register(input)?;
            let offset = cfa_offset(input, cie, opcode == 0x12)?;
            state.cfa = Some(CfaRule::RegOffset { reg, offset });
        }
        0x0d => {
            let reg = register(input)?;
            let (_, offset) = state.cfa_parts(input)?;
            state.cfa = Some(CfaRule::RegOffset { reg, offset });
        }
        0x0e | 0x13 => {
            let (reg, _) = state.cfa_parts(input)?;
            let offset = cfa_offset(input, cie, opcode == 0x13)?;
            state.cfa = Some(CfaRule::RegOffset { reg, offset });
        }
        0x2e => {
            input.uleb()?;
        } // GNU_args_size changes no recovery rule.
        _ => return Err(Error::Unsupported(format!("DW_CFA opcode 0x{opcode:02x}"))),
    }
    Ok(())
}

fn register(input: &mut Reader<'_>) -> Result<u16> {
    u16::try_from(input.uleb()?).map_err(|_| input.error("register number outside u16"))
}

fn cfa_offset(input: &mut Reader<'_>, cie: &Cie, scaled: bool) -> Result<i64> {
    if scaled {
        let factor = input.sleb()?;
        factored(factor.into(), cie, input)
    } else {
        i64::try_from(input.uleb()?).map_err(|_| input.error("CFA offset outside i64"))
    }
}

fn factored(factor: i128, cie: &Cie, input: &Reader<'_>) -> Result<i64> {
    i64::try_from(factor * i128::from(cie.data_alignment))
        .map_err(|_| input.error("factored offset outside i64"))
}

fn add_address(base: Addr, delta: u64, input: &Reader<'_>) -> Result<Addr> {
    base.checked_add(delta)
        .ok_or_else(|| input.error("address overflow"))
}

fn advance(address: Addr, units: u64, cie: &Cie, input: &Reader<'_>) -> Result<Addr> {
    let delta = units
        .checked_mul(cie.code_alignment)
        .ok_or_else(|| input.error("instruction advance overflow"))?;
    add_address(address, delta, input)
}
