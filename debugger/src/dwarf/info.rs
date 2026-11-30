//! `.debug_info` → [`Program`]. **Owner: Sarthak (P4.8b).** LO ref §9.4.
//!
//! Steps: DWARF 5 unit header (`unit_length`, `version = 5`,
//! `unit_type = DW_UT_compile`, `address_size = 8`, `debug_abbrev_offset`);
//! walk the DIE tree; decode the tags ch. 9 names:
//!
//! - `DW_TAG_compile_unit` → `Program::file_name`
//! - `DW_TAG_subprogram` (§9.4.2) → [`crate::model::Subprogram`]; require
//!   `DW_AT_frame_base = DW_OP_call_frame_cfa`
//! - `DW_TAG_formal_parameter` / `DW_TAG_variable` (§9.4.3) →
//!   [`crate::model::Variable`], location via [`super::expr::decode_location`]
//! - `DW_TAG_base_type`, `DW_TAG_pointer_type`, `DW_TAG_class_type`,
//!   `DW_TAG_member`, `DW_TAG_inheritance` (§9.4.4) → [`crate::model::Type`].
//!   Map DIE offsets to `TypeId`s; `DW_AT_type` references are CU-relative
//!   (`DW_FORM_ref4`), so resolve them after the walk.
//!
//! Any other tag, or a form not handled, is
//! [`crate::error::Error::Unsupported`].
//!
//! Done when: a fixture's decoded `Program` matches `llvm-dwarfdump
//! --debug-info` (names, pc ranges, params incl. artificial `this`, locals in
//! order, fbreg offsets, class members and parents).

use super::abbrev::AbbrevTable;
use crate::error::Result;
use crate::model::Program;

/// Optional string sections; `None` when the producer inlined every string.
pub struct StringSections<'a> {
    pub debug_str: Option<&'a [u8]>,
    pub debug_line_str: Option<&'a [u8]>,
}

pub fn parse(data: &[u8], abbrevs: &AbbrevTable, strings: &StringSections) -> Result<Program> {
    todo!("P4.8b: DWARF 5 CU header + DIE walk into model::Program")
}
