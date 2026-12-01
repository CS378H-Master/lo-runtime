//! `lo-debugger`: a source-level debugger for native LO binaries built with
//! `lo-compiler --native -g`. P4, CS 378H Fall 2026, Group 6.
//!
//! Layers, lowest first (owners in `planning/p4-debugger/debugger-work-split.md`):
//! [`elf`] → [`dwarf`] → [`model`] (shared contract) → [`process`] →
//! [`engine`] → [`value`] / [`transcript`] → front ends ([`run_batch`],
//! [`repl`]).

// Skeleton stage: stub bodies are `todo!()`, so their parameters are unused.
// Remove this once every module is filled in.
#![allow(unused_variables, dead_code)]

pub mod dwarf;
pub mod elf;
pub mod engine;
pub mod error;
pub mod model;
pub mod process;
pub mod repl;
pub mod script;
pub mod transcript;
pub mod value;

use std::path::Path;

use engine::Engine;
use error::Result;
use process::Launcher;

/// Batch mode: run every command of `script` against `binary` and return the
/// transcript text.
pub fn run_batch<L: Launcher>(launcher: L, binary: &Path, script: &str) -> Result<String> {
    let elf = elf::ElfFile::open(binary)?;
    let debug = dwarf::load(&elf)?;
    let symbols = elf.symbols()?;
    let commands = script::parse_script(script)?;
    let mut engine = Engine::new(launcher, debug, symbols);
    let mut out = String::new();
    for command in &commands {
        // TODO(P4.12c): decide whether a failing command aborts the batch or
        // is reported and skipped; graded scripts are well-formed.
        for event in engine.execute(command)? {
            out.push_str(&transcript::render(&event));
        }
    }
    Ok(out)
}
