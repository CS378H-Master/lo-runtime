//! CFI unwinding and `backtrace`. **Owner: Rahik (P4.10b).**
//! LO ref §9.6; D7; Brand ch. 16.
//!
//! Walk frames with [`crate::dwarf::cfi::Cfi::unwind_row`]: CFA from the
//! rule, caller regs from the register rules, caller pc from the RA column.
//! Use the rbp chain only as a cross-check/fallback. Look up caller lines at
//! `return address - 1`.
//!
//! Filter: keep frames whose pc is in a subprogram DIE with
//! `external = false`; drop runtime, libc, `lo_entry` and the C `main`
//! wrapper. Open (D7): whether implicit constructors and preamble I/O
//! methods are shown; settle from the published triples. K counts from 0
//! over kept frames. ARGS omit `this` and render with `RenderMode::Arg`.

use super::Engine;
use crate::error::Result;
use crate::model::Addr;
use crate::process::{Launcher, Regs};
use crate::transcript::Event;

/// One physical frame, innermost first.
#[derive(Clone, Debug)]
pub struct Frame {
    pub pc: Addr,
    pub cfa: Addr,
    pub regs: Regs,
}

impl<L: Launcher> Engine<L> {
    /// Physical frames from the current stop outward, unfiltered.
    pub(super) fn frames(&mut self) -> Result<Vec<Frame>> {
        todo!("P4.10b: CFI unwind loop")
    }

    pub(super) fn backtrace(&mut self) -> Result<Vec<Event>> {
        todo!("P4.10b: frames → LO filter → FrameLine")
    }
}
