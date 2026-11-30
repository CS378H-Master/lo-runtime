//! `.debug_abbrev`. **Owner: Sarthak (P4.8b).** Brand ch. 12 (v4, same format).
//!
//! Done when: the abbreviation table of a fixture matches
//! `llvm-dwarfdump --debug-abbrev` code-for-code.

use std::collections::HashMap;

use crate::error::Result;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttrSpec {
    pub name: u64,
    pub form: u64,
    /// Only for `DW_FORM_implicit_const`.
    pub implicit_const: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct Abbrev {
    pub code: u64,
    pub tag: u64,
    pub has_children: bool,
    pub attrs: Vec<AttrSpec>,
}

/// Abbreviations keyed by code. One table: our binary has exactly one CU.
pub type AbbrevTable = HashMap<u64, Abbrev>;

pub fn parse(data: &[u8]) -> Result<AbbrevTable> {
    todo!("P4.8b: (code, tag, children, (attr, form)* 0 0)* 0")
}
