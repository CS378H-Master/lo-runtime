//! Decode the LO DWARF 5 compilation unit into the debugger's shared model.

use std::collections::HashMap;

use super::abbrev::{self, AbbrevTable, AttrSpec};
use super::expr::{check_frame_base, decode_location};
use super::reader::{str_at, Reader};
use crate::error::{Error, Result};
use crate::model::{ClassType, Location, Member, Program, Subprogram, Type, TypeId, Variable};

const TAG_CLASS: u64 = 0x02;
const TAG_PARAMETER: u64 = 0x05;
const TAG_MEMBER: u64 = 0x0d;
const TAG_POINTER: u64 = 0x0f;
const TAG_UNIT: u64 = 0x11;
const TAG_INHERITANCE: u64 = 0x1c;
const TAG_BASE: u64 = 0x24;
const TAG_SUBPROGRAM: u64 = 0x2e;
const TAG_VARIABLE: u64 = 0x34;

const AT_LOCATION: u64 = 0x02;
const AT_NAME: u64 = 0x03;
const AT_BYTE_SIZE: u64 = 0x0b;
const AT_STMT_LIST: u64 = 0x10;
const AT_LOW_PC: u64 = 0x11;
const AT_HIGH_PC: u64 = 0x12;
const AT_ARTIFICIAL: u64 = 0x34;
const AT_MEMBER_LOCATION: u64 = 0x38;
const AT_DECL_LINE: u64 = 0x3b;
const AT_ENCODING: u64 = 0x3e;
const AT_EXTERNAL: u64 = 0x3f;
const AT_FRAME_BASE: u64 = 0x40;
const AT_TYPE: u64 = 0x49;

pub struct StringSections<'a> {
    pub debug_str: Option<&'a [u8]>,
    pub debug_line_str: Option<&'a [u8]>,
}

#[derive(Clone, Copy)]
pub(super) enum Attribute<'a> {
    Address(u64),
    Number(u64),
    Signed(i64),
    Text(&'a str),
    Reference(u64),
    Block(&'a [u8]),
    Flag(bool),
    Offset(u32),
}

pub(super) fn read_form<'a>(
    input: &mut Reader<'a>,
    spec: AttrSpec,
    strings: &StringSections<'a>,
) -> Result<Attribute<'a>> {
    let value = match spec.form {
        0x01 => Attribute::Address(input.u64()?),       // addr
        0x05 => Attribute::Number(input.u16()?.into()), // data2
        0x06 => Attribute::Number(input.u32()?.into()), // data4
        0x07 => Attribute::Number(input.u64()?),        // data8
        0x08 => Attribute::Text(input.cstr()?),         // string
        0x0a => {
            // block1
            let length = input.u8()?;
            Attribute::Block(input.bytes(length.into())?)
        }
        0x0b => Attribute::Number(input.u8()?.into()), // data1
        0x0c => Attribute::Flag(input.u8()? != 0),     // flag
        0x0d => Attribute::Signed(input.sleb()?),      // sdata
        0x0e | 0x1f => {
            // strp / line_strp
            let offset = u64::from(input.u32()?);
            let (data, name) = if spec.form == 0x0e {
                (strings.debug_str, ".debug_str")
            } else {
                (strings.debug_line_str, ".debug_line_str")
            };
            let data = data.ok_or_else(|| Error::parse(name, "missing string section"))?;
            Attribute::Text(str_at(data, offset, name)?)
        }
        0x0f => Attribute::Number(input.uleb()?), // udata
        0x11 => Attribute::Reference(input.u8()?.into()), // ref1
        0x12 => Attribute::Reference(input.u16()?.into()), // ref2
        0x13 => Attribute::Reference(input.u32()?.into()), // ref4
        0x14 => Attribute::Reference(input.u64()?), // ref8
        0x15 => Attribute::Reference(input.uleb()?), // ref_udata
        0x17 => Attribute::Offset(input.u32()?),  // sec_offset
        0x18 => {
            // exprloc
            let length = input.uleb()?;
            let length =
                usize::try_from(length).map_err(|_| input.error("expression is too long"))?;
            Attribute::Block(input.bytes(length)?)
        }
        0x19 => Attribute::Flag(true),              // flag_present
        0x1e => Attribute::Block(input.bytes(16)?), // data16 (line table MD5)
        0x21 => Attribute::Signed(
            spec.implicit_const
                .ok_or_else(|| input.error("missing implicit constant"))?,
        ),
        other => return Err(Error::Unsupported(format!("DW_FORM 0x{other:x}"))),
    };
    Ok(value)
}

struct Die<'a> {
    offset: u64,
    tag: u64,
    has_children: bool,
    attributes: HashMap<u64, Attribute<'a>>,
    children: Vec<usize>,
}

impl<'a> Die<'a> {
    fn read(
        input: &mut Reader<'a>,
        abbrevs: &AbbrevTable,
        strings: &StringSections<'a>,
    ) -> Result<Option<Self>> {
        // The cursor starts immediately after the CU's four-byte initial length.
        let offset = input.pos() as u64 + 4;
        let code = input.uleb()?;
        if code == 0 {
            return Ok(None);
        }
        let abbrev = abbrevs
            .get(&code)
            .ok_or_else(|| input.error(&format!("unknown abbreviation {code}")))?;
        let mut attributes = HashMap::new();
        for &spec in &abbrev.attrs {
            let value = read_form(input, spec, strings)?;
            if attributes.insert(spec.name, value).is_some() {
                return Err(input.error("duplicate DIE attribute"));
            }
        }
        Ok(Some(Self {
            offset,
            tag: abbrev.tag,
            has_children: abbrev.has_children,
            attributes,
            children: vec![],
        }))
    }

    fn invalid_attribute(&self, attr: u64) -> Error {
        Error::parse(
            ".debug_info",
            format!(
                "DIE 0x{:x}: missing or invalid attribute 0x{attr:x}",
                self.offset
            ),
        )
    }

    fn text(&self, attr: u64) -> Result<&'a str> {
        match self.attributes.get(&attr) {
            Some(Attribute::Text(value)) => Ok(value),
            _ => Err(self.invalid_attribute(attr)),
        }
    }

    fn number(&self, attr: u64) -> Result<u64> {
        match self.attributes.get(&attr) {
            Some(Attribute::Number(value)) => Ok(*value),
            Some(Attribute::Signed(value)) => {
                u64::try_from(*value).map_err(|_| self.invalid_attribute(attr))
            }
            _ => Err(self.invalid_attribute(attr)),
        }
    }

    fn address(&self, attr: u64) -> Result<u64> {
        match self.attributes.get(&attr) {
            Some(Attribute::Address(value)) => Ok(*value),
            _ => Err(self.invalid_attribute(attr)),
        }
    }

    fn flag(&self, attr: u64) -> Result<bool> {
        match self.attributes.get(&attr) {
            Some(Attribute::Flag(value)) => Ok(*value),
            None => Ok(false),
            _ => Err(self.invalid_attribute(attr)),
        }
    }

    fn block(&self, attr: u64) -> Result<&'a [u8]> {
        match self.attributes.get(&attr) {
            Some(Attribute::Block(value)) => Ok(value),
            _ => Err(self.invalid_attribute(attr)),
        }
    }

    fn type_id(&self, types: &HashMap<u64, TypeId>) -> Result<TypeId> {
        match self.attributes.get(&AT_TYPE) {
            Some(Attribute::Reference(target)) => types
                .get(target)
                .copied()
                .ok_or_else(|| self.invalid_attribute(AT_TYPE)),
            _ => Err(self.invalid_attribute(AT_TYPE)),
        }
    }

    fn declaration_line(&self) -> Result<u32> {
        if !self.attributes.contains_key(&AT_DECL_LINE) {
            return Ok(0);
        }
        u32::try_from(self.number(AT_DECL_LINE)?).map_err(|_| self.invalid_attribute(AT_DECL_LINE))
    }

    fn statement_list(&self) -> Result<usize> {
        match self.attributes.get(&AT_STMT_LIST) {
            Some(Attribute::Offset(value)) => Ok(*value as usize),
            _ => Err(self.invalid_attribute(AT_STMT_LIST)),
        }
    }

    fn unsupported(&self) -> Error {
        Error::Unsupported(format!(
            "DW_TAG 0x{:x} at DIE 0x{:x} in this context",
            self.tag, self.offset
        ))
    }
}

pub fn parse(data: &[u8], abbrevs: &AbbrevTable, strings: &StringSections<'_>) -> Result<Program> {
    let mut input = Reader::new(data, ".debug_info");
    let mut unit = read_unit(&mut input)?;
    read_header(&mut unit)?;
    let root = read_root(&mut unit, abbrevs, strings)?;
    if !input.is_empty() {
        return Err(Error::Unsupported(
            "expected one LO compilation unit".into(),
        ));
    }
    decode_unit(&mut unit, root, abbrevs, strings)
}

/// Read the LO CU and its line-table offset. Unrelated compilation units
/// sometimes come from a linked runtime and use a different DWARF dialect.
pub(super) fn parse_sections(
    info: &[u8],
    abbrevs: &[u8],
    strings: &StringSections<'_>,
) -> Result<(Program, usize)> {
    let mut input = Reader::new(info, ".debug_info");
    let mut lo_unit = None;
    while !input.is_empty() {
        let mut unit = read_unit(&mut input)?;
        let version = unit.u16()?;
        if version != 5 {
            continue;
        }
        let kind = unit.u8()?;
        let address_size = unit.u8()?;
        if kind != 1 || address_size != 8 {
            continue;
        }
        let abbrev_offset = unit.u32()? as usize;
        let table = abbrev::parse(
            abbrevs
                .get(abbrev_offset..)
                .ok_or_else(|| unit.error("abbreviation offset outside section"))?,
        )?;
        let root = read_root(&mut unit, &table, strings)?;
        if !root.text(AT_NAME)?.ends_with(".lo") {
            continue;
        }
        if lo_unit.is_some() {
            return Err(Error::Unsupported("multiple LO compilation units".into()));
        }
        let line_offset = root.statement_list()?;
        lo_unit = Some((decode_unit(&mut unit, root, &table, strings)?, line_offset));
    }
    lo_unit.ok_or_else(|| Error::parse(".debug_info", "no DWARF 5 LO compilation unit"))
}

fn read_unit<'a>(input: &mut Reader<'a>) -> Result<Reader<'a>> {
    let length = input.u32()?;
    if length >= 0xfffffff0 {
        return Err(Error::Unsupported(
            "DWARF64 or reserved compilation-unit length".into(),
        ));
    }
    input.subreader(length as usize)
}

fn read_header(input: &mut Reader<'_>) -> Result<u32> {
    if input.u16()? != 5 || input.u8()? != 1 || input.u8()? != 8 {
        return Err(Error::Unsupported(
            "expected a DWARF 5 compile unit with 8-byte addresses".into(),
        ));
    }
    input.u32()
}

fn read_root<'a>(
    input: &mut Reader<'a>,
    abbrevs: &AbbrevTable,
    strings: &StringSections<'a>,
) -> Result<Die<'a>> {
    let root = Die::read(input, abbrevs, strings)?
        .ok_or_else(|| input.error("no compilation unit DIE"))?;
    if root.tag != TAG_UNIT {
        return Err(root.unsupported());
    }
    Ok(root)
}

fn decode_unit<'a>(
    input: &mut Reader<'a>,
    root: Die<'a>,
    abbrevs: &AbbrevTable,
    strings: &StringSections<'a>,
) -> Result<Program> {
    let dies = read_die_tree(input, root, abbrevs, strings)?;
    let root = &dies[0];
    let type_ids_by_offset: HashMap<_, _> = root
        .children
        .iter()
        .map(|&index| &dies[index])
        .filter(|die| matches!(die.tag, TAG_BASE | TAG_POINTER | TAG_CLASS))
        .enumerate()
        .map(|(id, die)| (die.offset, id))
        .collect();
    let mut program = Program {
        file_name: root.text(AT_NAME)?.into(),
        ..Program::default()
    };
    for &index in &root.children {
        let die = &dies[index];
        match die.tag {
            TAG_BASE | TAG_POINTER | TAG_CLASS => {
                program
                    .types
                    .push(decode_type(die, &dies, &type_ids_by_offset)?)
            }
            TAG_SUBPROGRAM => {
                program
                    .subprograms
                    .push(decode_function(die, &dies, &type_ids_by_offset)?)
            }
            TAG_VARIABLE => program
                .globals
                .push(decode_variable(die, &type_ids_by_offset, true)?),
            _ => return Err(die.unsupported()),
        }
    }
    for ty in &program.types {
        let target = match ty {
            Type::Pointer { pointee } => Some(*pointee),
            Type::Class(class) => class.parent,
            _ => None,
        };
        if target.is_some_and(|id| !matches!(program.types.get(id), Some(Type::Class(_)))) {
            return Err(Error::parse(
                ".debug_info",
                "pointer or inheritance target is not a class",
            ));
        }
    }
    Ok(program)
}

// Null DIEs close child lists. Build the tree before following type references,
// which may point forward to DIEs that have not been visited yet.
fn read_die_tree<'a>(
    input: &mut Reader<'a>,
    root: Die<'a>,
    abbrevs: &AbbrevTable,
    strings: &StringSections<'a>,
) -> Result<Vec<Die<'a>>> {
    let mut parents = Vec::new();
    if root.has_children {
        parents.push(0);
    }
    let mut dies = vec![root];
    while let Some(&parent) = parents.last() {
        if let Some(die) = Die::read(input, abbrevs, strings)? {
            let index = dies.len();
            dies[parent].children.push(index);
            if die.has_children {
                parents.push(index);
            }
            dies.push(die);
        } else {
            parents.pop();
        }
    }
    if !input.is_empty() {
        return Err(input.error("unexpected bytes after the DIE tree"));
    }

    Ok(dies)
}

fn decode_type(die: &Die<'_>, dies: &[Die<'_>], types: &HashMap<u64, TypeId>) -> Result<Type> {
    if die.tag != TAG_CLASS && !die.children.is_empty() {
        return Err(die.unsupported());
    }
    let byte_size = die.number(AT_BYTE_SIZE)?;
    match die.tag {
        TAG_BASE => match (die.text(AT_NAME)?, byte_size, die.number(AT_ENCODING)?) {
            ("int", 4, 5) => Ok(Type::Int),
            ("bool", 1, 2) => Ok(Type::Bool),
            (name, _, _) => Err(Error::Unsupported(format!("invalid LO base type {name}"))),
        },
        TAG_POINTER if byte_size == 8 => Ok(Type::Pointer {
            pointee: die.type_id(types)?,
        }),
        TAG_CLASS => {
            let mut class = ClassType {
                name: die.text(AT_NAME)?.into(),
                byte_size,
                parent: None,
                members: vec![],
            };
            for &index in &die.children {
                let child = &dies[index];
                if !child.children.is_empty() {
                    return Err(child.unsupported());
                }
                match child.tag {
                    TAG_MEMBER => class.members.push(Member {
                        name: child.text(AT_NAME)?.into(),
                        type_id: child.type_id(types)?,
                        offset: child.number(AT_MEMBER_LOCATION)?,
                    }),
                    TAG_INHERITANCE
                        if class.parent.is_none() && child.number(AT_MEMBER_LOCATION)? == 0 =>
                    {
                        class.parent = Some(child.type_id(types)?)
                    }
                    _ => return Err(child.unsupported()),
                }
            }
            Ok(Type::Class(class))
        }
        _ => Err(die.unsupported()),
    }
}

fn decode_function(
    die: &Die<'_>,
    dies: &[Die<'_>],
    types: &HashMap<u64, TypeId>,
) -> Result<Subprogram> {
    check_frame_base(die.block(AT_FRAME_BASE)?)?;
    let low_pc = die.address(AT_LOW_PC)?;
    let high_pc = low_pc
        .checked_add(die.number(AT_HIGH_PC)?)
        .ok_or_else(|| die.invalid_attribute(AT_HIGH_PC))?;
    let mut function = Subprogram {
        name: die.text(AT_NAME)?.into(),
        low_pc,
        high_pc,
        external: die.flag(AT_EXTERNAL)?,
        decl_line: die.declaration_line()?,
        return_type: die
            .attributes
            .contains_key(&AT_TYPE)
            .then(|| die.type_id(types))
            .transpose()?,
        params: vec![],
        locals: vec![],
    };
    for &index in &die.children {
        let child = &dies[index];
        match child.tag {
            TAG_PARAMETER => function.params.push(decode_variable(child, types, false)?),
            TAG_VARIABLE => function.locals.push(decode_variable(child, types, false)?),
            _ => return Err(child.unsupported()),
        }
    }
    Ok(function)
}

fn decode_variable(die: &Die<'_>, types: &HashMap<u64, TypeId>, global: bool) -> Result<Variable> {
    if !die.children.is_empty() {
        return Err(die.unsupported());
    }
    let location = decode_location(die.block(AT_LOCATION)?)?;
    if global != matches!(location, Location::Static(_)) {
        return Err(die.invalid_attribute(AT_LOCATION));
    }
    Ok(Variable {
        name: die.text(AT_NAME)?.into(),
        type_id: die.type_id(types)?,
        decl_line: die.declaration_line()?,
        artificial: die.flag(AT_ARTIFICIAL)?,
        location,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_inline_and_offset_strings() {
        let strings = StringSections {
            debug_str: Some(b"\0first\0"),
            debug_line_str: Some(b"\0file.lo\0"),
        };
        for (form, bytes, expected) in [
            (0x08, &b"name\0"[..], "name"),
            (0x0e, &[1, 0, 0, 0], "first"),
            (0x1f, &[1, 0, 0, 0], "file.lo"),
        ] {
            let mut input = Reader::new(bytes, "test");
            let spec = AttrSpec {
                name: AT_NAME,
                form,
                implicit_const: None,
            };
            let result = read_form(&mut input, spec, &strings).unwrap();
            assert!(matches!(result, Attribute::Text(value) if value == expected));
            assert!(input.is_empty());
        }
    }
}
