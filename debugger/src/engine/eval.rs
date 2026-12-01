//! Expression evaluation: `print`, `x/1dw`, `set var`, `info locals`.
//! **Owner: Rahik (P4.10b).** Brand ch. 21; D10 for widths.
//!
//! An [`Expr`] evaluates in the innermost frame to a [`Place`]: names via the
//! subprogram's params/locals and `Location::address(cfa)`; `a.b` via the
//! pointee's dynamic class members; `$reg` via [`crate::process::Regs`]; C
//! address forms via byte arithmetic. Rendering goes through
//! [`crate::value`]. `set var` writes `Type::value_size()` bytes (bool 1).

use super::Engine;
use crate::error::Result;
use crate::model::{Addr, TypeId};
use crate::process::Launcher;
use crate::script::{CType, Expr, SourceExpr};
use crate::transcript::Event;

/// Where an expression's value lives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// An LO-typed value in memory (variable home, field slot).
    Typed {
        addr: Addr,
        ty: TypeId,
    },
    /// A C-typed lvalue from an address form (`*(int*)(...)`).
    Raw {
        addr: Addr,
        ty: CType,
    },
    Register(String),
    /// A literal or computed rvalue.
    Value(i64),
}

impl<L: Launcher> Engine<L> {
    pub(super) fn evaluate(&mut self, expr: &Expr) -> Result<Place> {
        todo!("P4.10b")
    }

    pub(super) fn print(&mut self, expr: &SourceExpr) -> Result<Vec<Event>> {
        todo!("P4.10b: evaluate → render → Event::Value")
    }

    pub(super) fn examine(&mut self, expr: &SourceExpr) -> Result<Vec<Event>> {
        todo!("P4.10b: x/1dw: 4-byte signed word at the address")
    }

    pub(super) fn set_var(
        &mut self,
        lvalue: &SourceExpr,
        value: &SourceExpr,
    ) -> Result<Vec<Event>> {
        todo!("P4.10b: write value_size() bytes; no event")
    }

    pub(super) fn info_locals(&mut self) -> Result<Vec<Event>> {
        todo!("P4.10b: Event::Locals in DIE order")
    }
}
