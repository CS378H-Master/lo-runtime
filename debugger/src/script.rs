//! Command-script parser. **Owner: Sarthak (P4.12a).** Spec p. 3.
//!
//! [`Command`] and [`Expr`] are **shared contract** (the engine matches on
//! them); the parsing functions are Sarthak's.
//!
//! Graded scripts use only these forms (one per line; skip blank lines):
//! `run`, `continue`, `break <function>`, `break <file>:<line>`,
//! `break *<address>`, `delete <n>`, `stepi`, `step`, `next`, `backtrace`,
//! `info locals`, `print <expr>`, `x/1dw <expr>`,
//! `set var <lvalue> = <value>`, `watch <expr>`.
//!
//! `<expr>`: a local or parameter name; `a.b` (chains allowed; inside a
//! method a field is `this.radius`, never bare); a register `$rax`;
//! an integer (decimal or `0x` hex, optionally negative); `true`, `false`,
//! `null`; and C-style address forms such as `*(int*)((char*)c + 16)`.
//!
//! Done when: unit tests parse every form above, including the spec's
//! address example, and the spec example script (spec p. 2) round-trips.

use crate::error::Result;
use crate::model::Addr;

/// One script line, decoded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Run,
    Continue,
    Break(BreakSpec),
    /// Breakpoints and watchpoints share one numbering from 1.
    Delete(u32),
    StepI,
    Step,
    Next,
    Backtrace,
    InfoLocals,
    Print(SourceExpr),
    /// `x/1dw <expr>`: one signed decimal 4-byte word at the address.
    Examine(SourceExpr),
    SetVar {
        lvalue: SourceExpr,
        value: SourceExpr,
    },
    Watch(SourceExpr),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BreakSpec {
    /// `break Foo` / `break Foo.bar`.
    Function(String),
    FileLine {
        file: String,
        line: u32,
    },
    /// `break *0x401136`.
    Address(Addr),
}

/// An expression plus its text exactly as written in the script: `print`,
/// `x/1dw` and `watch` echo the text in the transcript.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceExpr {
    pub text: String,
    pub expr: Expr,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expr {
    /// A local, parameter, or `this`.
    Name(String),
    Field {
        base: Box<Expr>,
        field: String,
    },
    /// `$rax` → `"rax"`.
    Register(String),
    Int(i64),
    Bool(bool),
    Null,
    /// `(T*)e`.
    Cast {
        ty: CType,
        expr: Box<Expr>,
    },
    /// `*e`, where `e` has a C pointer type.
    Deref(Box<Expr>),
    /// `e + k` / `e - k` on a pointer (scaled by pointee size) or an int.
    Add(Box<Expr>, Box<Expr>),
    Sub(Box<Expr>, Box<Expr>),
}

/// The C types that appear in address forms: `int*`, `char*`, `long*`,
/// possibly with more `*`s.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CType {
    pub base: CBase,
    /// Number of `*`s (at least 1 in practice).
    pub pointer_depth: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CBase {
    /// 1 byte.
    Char,
    /// 4 bytes.
    Int,
    /// 8 bytes.
    Long,
}

/// Parse a whole script; errors carry the 1-based line number.
pub fn parse_script(text: &str) -> Result<Vec<Command>> {
    todo!("P4.12a: lines → parse_command")
}

pub fn parse_command(line: &str) -> Result<Command> {
    todo!("P4.12a: the 15 command forms")
}

pub fn parse_expr(text: &str) -> Result<Expr> {
    todo!("P4.12a: recursive descent over the <expr> grammar")
}
