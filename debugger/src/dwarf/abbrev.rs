//! DWARF abbreviation tables, keyed by abbreviation code.

use std::collections::HashMap;

use super::reader::Reader;
use crate::error::Result;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttrSpec {
    pub name: u64,
    pub form: u64,
    pub implicit_const: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct Abbrev {
    pub code: u64,
    pub tag: u64,
    pub has_children: bool,
    pub attrs: Vec<AttrSpec>,
}

pub type AbbrevTable = HashMap<u64, Abbrev>;

pub fn parse(data: &[u8]) -> Result<AbbrevTable> {
    let mut input = Reader::new(data, ".debug_abbrev");
    let mut table = AbbrevTable::new();
    loop {
        let code = input.uleb()?;
        if code == 0 {
            return Ok(table);
        }
        let tag = input.uleb()?;
        let has_children = match input.u8()? {
            0 => false,
            1 => true,
            _ => return Err(input.error("invalid DW_CHILDREN value")),
        };
        if tag == 0 {
            return Err(input.error("abbreviation tag cannot be zero"));
        }
        let mut attrs = Vec::new();
        loop {
            let name = input.uleb()?;
            let form = input.uleb()?;
            match (name, form) {
                (0, 0) => break,
                (0, _) | (_, 0) => return Err(input.error("invalid attribute terminator")),
                _ => {}
            }
            let implicit_const = (form == 0x21).then(|| input.sleb()).transpose()?;
            attrs.push(AttrSpec {
                name,
                form,
                implicit_const,
            });
        }
        if table
            .insert(
                code,
                Abbrev {
                    code,
                    tag,
                    has_children,
                    attrs,
                },
            )
            .is_some()
        {
            return Err(input.error("duplicate abbreviation code"));
        }
    }
}
