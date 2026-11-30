//! DWARF location expressions. **Owner: Sarthak (P4.8d).** LO ref §9.5.
//!
//! The subset is exactly three operations, each used alone:
//! `DW_OP_call_frame_cfa` (0x9c) for `DW_AT_frame_base`, `DW_OP_fbreg`
//! (0x91, SLEB128 offset) for params/locals, `DW_OP_addr` (0x03, 8-byte
//! address) for CU-level globals. Anything else, or extra trailing bytes,
//! is [`crate::error::Error::Unsupported`].
//!
//! Done when: unit tests decode each form and reject e.g. `DW_OP_breg6`.

use crate::error::Result;
use crate::model::Location;

/// Decode a variable's `DW_AT_location` exprloc.
pub fn decode_location(ops: &[u8]) -> Result<Location> {
    todo!("P4.8d: DW_OP_fbreg | DW_OP_addr")
}

/// Check that a subprogram's `DW_AT_frame_base` is exactly
/// `DW_OP_call_frame_cfa`.
pub fn check_frame_base(ops: &[u8]) -> Result<()> {
    todo!("P4.8d: DW_OP_call_frame_cfa")
}
