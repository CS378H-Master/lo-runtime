//! Breakpoint/watchpoint table and software breakpoints. **Owner: Rahik (P4.9).**
//! Agent context §6.3, D6; Brand ch. 7, 14.
//!
//! - `break FN`: the `prologue_end` row of each non-external subprogram
//!   named FN (fallback: its second row).
//! - `break FILE:L`: `is_stmt` rows for L, one per function, lowest address;
//!   a function's opening line moves to `prologue_end`; a line with no code
//!   slides forward to the next line with code. Never an `end_sequence` row.
//! - `break *ADDR`: that address.
//! - int3: save byte, write 0xCC; after a hit reset pc to pc - 1; resume by
//!   restore, single-step, replant.

use std::collections::BTreeMap;

use super::Engine;
use crate::error::Result;
use crate::model::Addr;
use crate::process::Launcher;
use crate::script::{BreakSpec, SourceExpr};
use crate::transcript::Event;

#[derive(Debug)]
pub enum Point {
    Breakpoint {
        addr: Addr,
        /// The original byte while 0xCC is planted.
        saved: Option<u8>,
    },
    Watchpoint(super::watch::Watch),
}

#[derive(Debug, Default)]
pub struct PointTable {
    pub points: BTreeMap<u32, Point>,
    pub next_number: u32,
}

impl PointTable {
    /// Next shared number, starting at 1.
    pub fn allocate(&mut self) -> u32 {
        self.next_number += 1;
        self.next_number
    }
}

impl<L: Launcher> Engine<L> {
    pub(super) fn set_breakpoint(&mut self, spec: &BreakSpec) -> Result<Vec<Event>> {
        todo!("P4.9: resolve spec, record, plant if running; emit BreakpointSet")
    }

    pub(super) fn delete_point(&mut self, number: u32) -> Result<Vec<Event>> {
        todo!("P4.9: unplant / clear debug reg; no event")
    }

    pub(super) fn set_watchpoint(&mut self, expr: &SourceExpr) -> Result<Vec<Event>> {
        todo!("P4.11: see watch.rs")
    }
}
