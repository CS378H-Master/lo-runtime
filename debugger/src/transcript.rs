//! Transcript printer. **Owner: Sarthak (P4.12b).** Spec p. 3.
//!
//! [`Event`] is **shared contract**: the engine emits events, already
//! carrying rendered values (from [`crate::value`]), and this module turns
//! them into bytes. Output must match golden transcripts byte for byte.
//!
//! Grammar (spec p. 3, verbatim):
//!
//! ```text
//! set-break ::= Breakpoint N at FILE:L (FN)
//! set-watch ::= Hardware watchpoint N: EXPR
//! bp-stop   ::= Hit breakpoint N: FILE:L
//! wp-stop   ::= Hit watchpoint N: EXPR at FILE:L NEWLINE
//!               Old value = V NEWLINE
//!               New value = V
//! step-stop ::= Stopped: FILE:L
//! bt-line   ::= #K   FN (ARGS) at FILE:L
//! value     ::= EXPR = V
//! locals    ::= NAME = V ...   |   No locals.
//! exit      ::= Debuggee exited with code D
//! ```
//!
//! Open point to confirm against the published triples: `info locals`
//! with several locals is assumed one `NAME = V` per line; `bt-line` has
//! three spaces after `#K` in the spec example.
//!
//! Done when: `tests/transcript_spec_example.rs` passes (un-ignore it).

/// One observable result of a command. `run`, `continue`, `delete` and
/// `set var` produce no event of their own; a resume yields only the stop or
/// exit it reaches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    BreakpointSet {
        number: u32,
        file: String,
        line: u32,
        function: String,
    },
    WatchpointSet {
        number: u32,
        expr: String,
    },
    BreakpointHit {
        number: u32,
        file: String,
        line: u32,
    },
    WatchpointHit {
        number: u32,
        expr: String,
        file: String,
        line: u32,
        old: String,
        new: String,
    },
    /// After `step`, `next`, `stepi`.
    Stopped {
        file: String,
        line: u32,
    },
    Backtrace(Vec<FrameLine>),
    /// `print` / `x/1dw`; `expr` is the script text.
    Value {
        expr: String,
        value: String,
    },
    /// `(name, rendered value)` in DIE order; empty prints `No locals.`.
    Locals(Vec<(String, String)>),
    Exited {
        code: i32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameLine {
    /// K, counted from 0 over LO frames only.
    pub level: usize,
    pub function: String,
    /// `(name, rendered value)`, `this` already omitted, references as
    /// `<heap>` (see [`crate::value::RenderMode::Arg`]).
    pub args: Vec<(String, String)>,
    pub file: String,
    pub line: u32,
}

/// The transcript text for one event, newline-terminated (possibly several
/// lines).
pub fn render(event: &Event) -> String {
    todo!("P4.12b: one arm per grammar production")
}

/// Concatenate [`render`] over a run's events.
pub fn render_all(events: &[Event]) -> String {
    events.iter().map(render).collect()
}
