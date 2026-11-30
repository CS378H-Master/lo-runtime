//! Value renderer: memory + type → the V of the transcript grammar.
//! **Owner: Sarthak (P4.10a).** Spec p. 3; LO ref §9.7, §6.2–§6.2.2.
//!
//! Rules (spec p. 3):
//! - int: signed decimal (4 bytes). bool: `true` / `false` (read 1 byte).
//! - null reference (pointer value 0): `null`.
//! - String (pointee class named `"String"`): contents in double quotes;
//!   length is a u32 at `obj + 16`, UTF-8 bytes from `obj + 20`. Escaping
//!   of `"` and `\` is an open question (instructor question 8).
//! - Object, [`RenderMode::Full`]: `Class@<heap> (f = V, ...)` using the
//!   **dynamic** class: read the descriptor pointer at `obj + 0`, the name
//!   pointer at `desc + 0` and `name_len` (u32) at `desc + 8`, look the name
//!   up with [`Program::class_named`], then print inherited fields first by
//!   walking `parent` root-first. A reference held in a field prints
//!   `Class@<heap>` with no fields (one level only).
//! - [`RenderMode::Arg`] (backtrace ARGS): non-null references print `<heap>`.
//! - Registers: signed decimal of the 64-bit value ([`render_register`]).
//!
//! Done when: unit tests over a [`crate::process::mock::MockProcess`] memory
//! image cover each rule, including a subclass held in a superclass-typed
//! variable and an object with a reference field.

use crate::error::Result;
use crate::model::{Addr, Program, TypeId};
use crate::process::Memory;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderMode {
    /// `print`, `info locals`, watch old/new values.
    Full,
    /// Backtrace ARGS.
    Arg,
}

/// Render the value of type `ty` stored at `addr` (a variable's home slot,
/// a field slot, ...).
pub fn render_at(
    mem: &mut dyn Memory,
    program: &Program,
    ty: TypeId,
    addr: Addr,
    mode: RenderMode,
) -> Result<String> {
    todo!("P4.10a")
}

pub fn render_register(value: u64) -> String {
    (value as i64).to_string()
}

/// The dynamic class name of the object at `obj` (non-null), read through
/// the class descriptor (§9.7).
pub fn dynamic_class_name(mem: &mut dyn Memory, obj: Addr) -> Result<String> {
    todo!("P4.10a: obj+0 -> desc; desc+0 name ptr, desc+8 name_len")
}
