//! Read .eh_frame and evaluate a covering function's call-frame rules.

use std::collections::{BTreeMap, HashMap};

use super::reader::Reader;
use crate::error::{Error, Result};
use crate::model::{Addr, CfaRule, RegRule, UnwindRow};

const DW_EH_PE_ABSPTR: u8 = 0;
const DW_EH_PE_PCREL: u8 = 0x10;
const DW_EH_PE_INDIRECT: u8 = 0x80;
const DW_EH_PE_OMIT: u8 = 0xff;

const DW_CFA_NOP: u8 = 0x00;
const DW_CFA_SET_LOC: u8 = 0x01;
const DW_CFA_ADVANCE_LOC1: u8 = 0x02;
const DW_CFA_ADVANCE_LOC2: u8 = 0x03;
const DW_CFA_ADVANCE_LOC4: u8 = 0x04;
const DW_CFA_OFFSET_EXTENDED: u8 = 0x05;
const DW_CFA_RESTORE_EXTENDED: u8 = 0x06;
const DW_CFA_UNDEFINED: u8 = 0x07;
const DW_CFA_SAME_VALUE: u8 = 0x08;
const DW_CFA_REGISTER: u8 = 0x09;
const DW_CFA_REMEMBER_STATE: u8 = 0x0a;
const DW_CFA_RESTORE_STATE: u8 = 0x0b;
const DW_CFA_DEF_CFA: u8 = 0x0c;
const DW_CFA_DEF_CFA_REGISTER: u8 = 0x0d;
const DW_CFA_DEF_CFA_OFFSET: u8 = 0x0e;
const DW_CFA_OFFSET_EXTENDED_SF: u8 = 0x11;
const DW_CFA_DEF_CFA_SF: u8 = 0x12;
const DW_CFA_DEF_CFA_OFFSET_SF: u8 = 0x13;
const DW_CFA_VAL_OFFSET: u8 = 0x14;
const DW_CFA_VAL_OFFSET_SF: u8 = 0x15;
const DW_CFA_GNU_ARGS_SIZE: u8 = 0x2e;
const DW_CFA_GNU_NEGATIVE_OFFSET_EXTENDED: u8 = 0x2f;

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
        let mut initial = FrameRules::default();
        execute(
            &cie.initial,
            cie,
            &mut initial,
            &FrameRules::default(),
            None,
        )?;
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
    let mut pointer_encoding = DW_EH_PE_ABSPTR;
    let has_augmentation_length = augmentation.starts_with('z');
    if let Some(fields) = augmentation.strip_prefix('z') {
        let length = input.uleb()?;
        let length =
            usize::try_from(length).map_err(|_| input.error("CIE augmentation length overflow"))?;
        let mut payload = input.subreader(length)?;
        for field in fields.chars() {
            match field {
                'L' => {
                    // Skip the LSDA encoding. Unwinding needs only the FDE pointers.
                    payload.u8()?;
                }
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
    if encoding & DW_EH_PE_INDIRECT != 0 {
        return Err(Error::Unsupported(format!(
            "indirect FDE pointer encoding 0x{encoding:02x}"
        )));
    }
    let base = match encoding & 0x70 {
        DW_EH_PE_ABSPTR => 0,
        DW_EH_PE_PCREL => add_address(address, input.pos() as u64, input)?,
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
    if encoding == DW_EH_PE_OMIT {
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
struct FrameRules {
    cfa: Option<CfaRule>,
    rules: BTreeMap<u16, RegRule>,
}

impl FrameRules {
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
    state: &mut FrameRules,
    initial: &FrameRules,
    range: Option<(Addr, Addr)>,
) -> Result<()> {
    let mut input = Reader::new(&instructions.bytes, ".eh_frame instructions");
    let mut address = range.map_or(0, |(start, _)| start);
    let mut saved = Vec::new();

    while !input.is_empty() {
        let opcode = input.u8()?;
        // The three compact opcode classes carry a six-bit operand.
        let operand = u16::from(opcode & 0x3f);
        let next_address = match opcode {
            0x40..=0x7f => {
                // DW_CFA_advance_loc
                advance_code_location(address, operand.into(), cie, &input)?
            }
            0x80..=0xbf => {
                // DW_CFA_offset
                let factor = input.uleb()?;
                let offset = scale_data_offset(i128::from(factor), cie, &input)?;
                state.rules.insert(operand, RegRule::Offset(offset));
                continue;
            }
            0xc0..=0xff => {
                // DW_CFA_restore
                state.restore(operand, initial);
                continue;
            }
            DW_CFA_SET_LOC => read_pointer(&mut input, cie.pointer_encoding, instructions.address)?,
            DW_CFA_ADVANCE_LOC1..=DW_CFA_ADVANCE_LOC4 => {
                let units = match opcode {
                    DW_CFA_ADVANCE_LOC1 => u64::from(input.u8()?),
                    DW_CFA_ADVANCE_LOC2 => u64::from(input.u16()?),
                    _ => u64::from(input.u32()?),
                };
                advance_code_location(address, units, cie, &input)?
            }
            _ => {
                apply_rule(opcode, &mut input, cie, state, initial, &mut saved)?;
                continue;
            }
        };
        // CIE instructions establish initial rules without changing the PC.
        let Some((_, target_pc)) = range else {
            return Err(input.error("invalid instruction location change"));
        };
        if next_address < address {
            return Err(input.error("invalid instruction location change"));
        }
        if target_pc < next_address {
            return Ok(());
        }
        address = next_address;
    }
    Ok(())
}

fn apply_rule(
    opcode: u8,
    input: &mut Reader<'_>,
    cie: &Cie,
    state: &mut FrameRules,
    initial: &FrameRules,
    saved: &mut Vec<FrameRules>,
) -> Result<()> {
    match opcode {
        DW_CFA_NOP => {}
        DW_CFA_OFFSET_EXTENDED
        | DW_CFA_OFFSET_EXTENDED_SF
        | DW_CFA_VAL_OFFSET
        | DW_CFA_VAL_OFFSET_SF
        | DW_CFA_GNU_NEGATIVE_OFFSET_EXTENDED => {
            let reg = register(input)?;
            let factor = match opcode {
                DW_CFA_OFFSET_EXTENDED_SF | DW_CFA_VAL_OFFSET_SF => i128::from(input.sleb()?),
                DW_CFA_GNU_NEGATIVE_OFFSET_EXTENDED => -i128::from(input.uleb()?),
                _ => i128::from(input.uleb()?),
            };
            let offset = scale_data_offset(factor, cie, input)?;
            let rule = if matches!(opcode, DW_CFA_VAL_OFFSET | DW_CFA_VAL_OFFSET_SF) {
                RegRule::ValOffset(offset)
            } else {
                RegRule::Offset(offset)
            };
            state.rules.insert(reg, rule);
        }
        DW_CFA_RESTORE_EXTENDED => state.restore(register(input)?, initial),
        DW_CFA_UNDEFINED | DW_CFA_SAME_VALUE => {
            let reg = register(input)?;
            let rule = if opcode == DW_CFA_UNDEFINED {
                RegRule::Undefined
            } else {
                RegRule::SameValue
            };
            state.rules.insert(reg, rule);
        }
        DW_CFA_REGISTER => {
            let reg = register(input)?;
            let source = register(input)?;
            state.rules.insert(reg, RegRule::Register(source));
        }
        DW_CFA_REMEMBER_STATE => saved.push(state.clone()),
        DW_CFA_RESTORE_STATE => {
            *state = saved
                .pop()
                .ok_or_else(|| input.error("restore_state without remember_state"))?
        }
        DW_CFA_DEF_CFA | DW_CFA_DEF_CFA_SF => {
            let reg = register(input)?;
            let offset = cfa_offset(input, cie, opcode == DW_CFA_DEF_CFA_SF)?;
            state.cfa = Some(CfaRule::RegOffset { reg, offset });
        }
        DW_CFA_DEF_CFA_REGISTER => {
            let reg = register(input)?;
            let (_, offset) = state.cfa_parts(input)?;
            state.cfa = Some(CfaRule::RegOffset { reg, offset });
        }
        DW_CFA_DEF_CFA_OFFSET | DW_CFA_DEF_CFA_OFFSET_SF => {
            let (reg, _) = state.cfa_parts(input)?;
            let offset = cfa_offset(input, cie, opcode == DW_CFA_DEF_CFA_OFFSET_SF)?;
            state.cfa = Some(CfaRule::RegOffset { reg, offset });
        }
        DW_CFA_GNU_ARGS_SIZE => {
            input.uleb()?;
        } // Argument size changes no recovery rule.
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
        scale_data_offset(factor.into(), cie, input)
    } else {
        i64::try_from(input.uleb()?).map_err(|_| input.error("CFA offset outside i64"))
    }
}

fn scale_data_offset(factor: i128, cie: &Cie, input: &Reader<'_>) -> Result<i64> {
    i64::try_from(factor * i128::from(cie.data_alignment))
        .map_err(|_| input.error("factored offset outside i64"))
}

fn add_address(base: Addr, delta: u64, input: &Reader<'_>) -> Result<Addr> {
    base.checked_add(delta)
        .ok_or_else(|| input.error("address overflow"))
}

fn advance_code_location(address: Addr, units: u64, cie: &Cie, input: &Reader<'_>) -> Result<Addr> {
    let delta = units
        .checked_mul(cie.code_alignment)
        .ok_or_else(|| input.error("instruction advance overflow"))?;
    add_address(address, delta, input)
}
