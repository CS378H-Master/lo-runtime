//! `.debug_line` (DWARF 5) → [`LineTable`]. **Owner: Sarthak (P4.8c).**
//! LO ref §9.3; Brand ch. 13 covers v4 (the v5 header differs).
//!
//! v5 header: `unit_length`, `version = 5`, `address_size`,
//! `segment_selector_size`, `header_length`, `minimum_instruction_length`,
//! `maximum_operations_per_instruction`, `default_is_stmt`, `line_base`,
//! `line_range`, `opcode_base`, `standard_opcode_lengths`, then the
//! **directory and file entry formats + tables** (`DW_LNCT_path` usually as
//! `DW_FORM_line_strp` into `.debug_line_str`; `DW_LNCT_directory_index`,
//! maybe `DW_LNCT_MD5`). Then run the state machine: special opcodes,
//! standard opcodes (copy, advance_pc, advance_line, set_file, negate_stmt,
//! const_add_pc, fixed_advance_pc, set_prologue_end), extended
//! (end_sequence, set_address). `set_column` may appear; ignore the value.
//!
//! Done when: rows for a fixture match `llvm-dwarfdump --debug-line`
//! (address, line, is_stmt, prologue_end, end_sequence) row for row.

use super::info::StringSections;
use crate::error::Result;
use crate::model::LineTable;

pub fn parse(data: &[u8], strings: &StringSections) -> Result<LineTable> {
    todo!("P4.8c: DWARF 5 line program header + state machine")
}
