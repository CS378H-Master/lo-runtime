# lo-debugger

The P4 source-level debugger for native LO binaries built with
`lo-compiler --native -g`. Batch mode reads a gdb-syntax command script and
prints a transcript that must match the golden output byte for byte. Interactive
mode drives the same engine.

Status: **skeleton.** Owners, the order to build things in, and the contract
types are in [`../planning/p4-debugger/debugger-work-split.md`](../planning/p4-debugger/debugger-work-split.md).

## Layout

| Module | Owner | What it is |
|---|---|---|
| `model.rs` | shared | Decoded debug info: the contract between parsers and engine |
| `elf.rs` | Sarthak | ELF64 sections and `.symtab` |
| `dwarf/` | Sarthak | DWARF 5 `.debug_abbrev`/`.debug_info`/`.debug_line`, `.eh_frame`, location expressions |
| `script.rs` | Sarthak (shared types) | Command-script parser |
| `transcript.rs` | Sarthak (shared types) | Transcript printer |
| `value.rs` | Sarthak | Value renderer |
| `process/` | Rahik | `Process`/`Memory` traits, scripted mock, Linux ptrace |
| `engine/` | Rahik | Breakpoints, stepping, unwinding, evaluation, watchpoints |
| `lib.rs`, `main.rs`, `repl.rs` | Rahik | Batch driver, CLI, interactive prompt |

## Build and test

```sh
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

Everything except `process/live.rs` builds and tests on macOS. Live debugging
needs Linux x86-64 (the course host): Rosetta does not support hardware
watchpoints or faithful ptrace.

## Usage (provisional, pending the P4 grading contract)

```sh
lo-debugger --batch script.gdb [--output debuggee.out] [--stdin input.txt] ./program
lo-debugger ./program            # interactive
```
