//! The debugger engine: one [`Command`] in, zero or more [`Event`]s out.
//! **Owner: Rahik.** Both front ends (batch, REPL) drive this; it never
//! touches ptrace or stdout directly.
//!
//! Each concern is its own file with its own `impl Engine` block:
//! [`breakpoints`] (P4.9), [`step`] (P4.9), [`unwind`] (P4.10b),
//! [`eval`] (P4.10b), [`watch`] (P4.11).

pub mod breakpoints;
pub mod eval;
pub mod step;
pub mod unwind;
pub mod watch;

use crate::dwarf::DebugData;
use crate::error::{Error, Result};
use crate::model::Symbol;
use crate::process::Launcher;
use crate::script::Command;
use crate::transcript::Event;

use breakpoints::PointTable;

pub struct Engine<L: Launcher> {
    launcher: L,
    /// `None` before `run` and after the debuggee exits.
    proc: Option<L::Proc>,
    debug: DebugData,
    symbols: Vec<Symbol>,
    /// Breakpoints and watchpoints, one numbering from 1.
    points: PointTable,
}

impl<L: Launcher> Engine<L> {
    pub fn new(launcher: L, debug: DebugData, symbols: Vec<Symbol>) -> Self {
        Engine {
            launcher,
            proc: None,
            debug,
            symbols,
            points: PointTable::default(),
        }
    }

    pub fn execute(&mut self, command: &Command) -> Result<Vec<Event>> {
        match command {
            Command::Run => self.run(),
            Command::Continue => self.resume_continue(),
            Command::Break(spec) => self.set_breakpoint(spec),
            Command::Delete(n) => self.delete_point(*n),
            Command::StepI => self.step_instruction(),
            Command::Step => self.step_line(),
            Command::Next => self.next_line(),
            Command::Backtrace => self.backtrace(),
            Command::InfoLocals => self.info_locals(),
            Command::Print(e) => self.print(e),
            Command::Examine(e) => self.examine(e),
            Command::SetVar { lvalue, value } => self.set_var(lvalue, value),
            Command::Watch(e) => self.set_watchpoint(e),
        }
    }

    fn proc(&mut self) -> Result<&mut L::Proc> {
        self.proc
            .as_mut()
            .ok_or_else(|| Error::Process("the program is not being run".into()))
    }

    /// Launch, plant every enabled breakpoint, continue to the first stop.
    fn run(&mut self) -> Result<Vec<Event>> {
        todo!("P4.9: launch, plant, continue")
    }
}
