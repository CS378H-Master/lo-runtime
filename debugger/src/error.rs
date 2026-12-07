//! Crate-wide error type. Owner: shared (change by agreement).
//!
//! Parsers return [`Error::Unsupported`] for anything outside the ch. 9
//! subset rather than guessing (code review grades parser honesty).

use std::fmt;

#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    /// Malformed input in a binary section. `what` names the section or
    /// structure (".debug_line header", "ELF section table", ...).
    Parse {
        what: &'static str,
        msg: String,
    },
    /// Well-formed input that uses something the ch. 9 subset excludes
    /// (an unknown DW_FORM, a DW_OP other than call_frame_cfa/fbreg/addr, ...).
    Unsupported(String),
    /// A command-script line that does not parse. `line` is 1-based.
    Script {
        line: usize,
        msg: String,
    },
    /// ptrace, waitpid, fork/exec, or mock-process failures.
    Process(String),
    /// Expression evaluation: unknown name, bad field, not a pointer, ...
    Eval(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn parse(what: &'static str, msg: impl Into<String>) -> Self {
        Error::Parse {
            what,
            msg: msg.into(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "io: {e}"),
            Error::Parse { what, msg } => write!(f, "malformed {what}: {msg}"),
            Error::Unsupported(msg) => write!(f, "unsupported (outside the ch. 9 subset): {msg}"),
            Error::Script { line, msg } => write!(f, "script line {line}: {msg}"),
            Error::Process(msg) => write!(f, "process: {msg}"),
            Error::Eval(msg) => write!(f, "eval: {msg}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}
