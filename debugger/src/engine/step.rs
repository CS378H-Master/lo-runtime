//! Resuming and stepping. **Owner: Rahik (P4.9).** D6; Brand ch. 14.
//! gdb is the oracle; calibrate every rule here on the course host.
//!
//! - `stepi`: one instruction; report the pc's line (greatest row ≤ pc within
//!   the containing subprogram, proposed rule, D6).
//! - `step`: single-step until the pc lands on the start of an `is_stmt` row
//!   with a different line number. Entering a function with no line info
//!   (runtime, `lo_entry`, generated code): run to its return address and
//!   keep stepping. Entering an LO callee: skip rows before `prologue_end`.
//! - `next`: like `step`, but over a call: temporary breakpoint at the
//!   return address, accepted only when the CFA is not deeper than at the
//!   start (recursion).
//! - Returning into a caller mid-line: keep stepping to the next line start.
//! - Leaving `Main.main` is never stepped (scripts use `continue`).

use super::Engine;
use crate::error::Result;
use crate::process::Launcher;
use crate::transcript::Event;

impl<L: Launcher> Engine<L> {
    /// `continue`: step over a breakpoint at pc, run to the next stop.
    pub(super) fn resume_continue(&mut self) -> Result<Vec<Event>> {
        todo!("P4.9: step over, cont, classify stop → BreakpointHit / WatchpointHit / Exited")
    }

    pub(super) fn step_instruction(&mut self) -> Result<Vec<Event>> {
        todo!("P4.9: stepi")
    }

    pub(super) fn step_line(&mut self) -> Result<Vec<Event>> {
        todo!("P4.9: step")
    }

    pub(super) fn next_line(&mut self) -> Result<Vec<Event>> {
        todo!("P4.9: next")
    }
}
