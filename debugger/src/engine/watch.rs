//! Hardware watchpoints. **Owner: Rahik (P4.11).** D10; agent context §6.4,
//! §7.6; Brand ch. 9–10.
//!
//! - dr0–dr3 hold addresses; dr7 slot i: local enable bit `2i`, RW bits at
//!   `16 + 4i` (`01` = writes), LEN bits at `18 + 4i` (`00` 1, `01` 2,
//!   `11` 4, `10` 8 bytes). Width = `Type::value_size()`.
//! - On `HardwareBreak { dr6 }`: lowest set bit of dr6[0..4] is the slot;
//!   clear dr6 after every hit. The trap is after the write.
//! - Report only when the value changed (gdb suppresses same-value writes);
//!   otherwise continue silently.
//! - `watch obj.field`: also watch `obj`'s home slot so a GC move re-resolves
//!   the field address (two slots).
//! - Write site inside the runtime (write barrier, collector): report the
//!   nearest LO frame's line (Decision 15, calibrate against gdb).

use crate::model::{Addr, TypeId};

#[derive(Clone, Debug)]
pub struct Watch {
    /// Script text, echoed in `Hardware watchpoint N: EXPR`.
    pub expr: String,
    pub addr: Addr,
    pub ty: TypeId,
    pub width: u64,
    /// Debug-register slots in use (one, or two for `obj.field`).
    pub slots: Vec<usize>,
    /// Rendered value at the last report, for Old/New.
    pub last_value: String,
}

/// dr7 bits enabling slot `slot` as a write watchpoint of `width` bytes.
pub fn dr7_bits(slot: usize, width: u64) -> u64 {
    todo!("P4.11")
}
