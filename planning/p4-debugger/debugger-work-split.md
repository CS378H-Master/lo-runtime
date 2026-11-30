# P4 debugger: work split (Rahik / Sarthak)

Draft, 11/29. Due Mon 11/30, 11:59pm, tagged `p4-final`. The skeleton is in
`debugger/` (PR `feat/p4-debugger-skeleton`). Every stub is a `todo!("P4.x: ...")`
whose module doc names its owner, the spec sections it implements, and how we
know it's done.

## How the split was chosen

Sarthak has more agent budget but less time, so he gets the **spec-closed,
code-heavy** packages. For these, LO reference ch. 9 or the spec's grammar fixes
the answer, and you can check correctness offline against `readelf` /
`llvm-dwarfdump` or a golden string. Rahik takes the **judgment-heavy** work:
gdb-behaviour calibration (stepping and stop lines), ptrace on the course host,
and the engine that ties everything together.

## Sarthak

| Pkg | File(s) | Done when |
|---|---|---|
| P4.8a | `src/elf.rs` | Section list and symbols match `readelf -S -s` on a fixture |
| P4.8b | `src/dwarf/{reader,abbrev,info}.rs` | Decoded `Program` matches `llvm-dwarfdump --debug-info`; ULEB/SLEB tests |
| P4.8c | `src/dwarf/line.rs` | Rows match `llvm-dwarfdump --debug-line` row for row |
| P4.8d | `src/dwarf/{cfi,expr}.rs` | §9.6 rules at entry, after `push rbp`, and in the body; runtime FDEs match `readelf --debug-dump=frames-interp` |
| P4.12a | `src/script.rs` (parsers) | Every graded command form parses, including `*(int*)((char*)c + 16)` |
| P4.12b | `src/transcript.rs` (`render`) | `tests/transcript_spec_example.rs` passes once un-ignored |
| P4.10a | `src/value.rs` | Renderer tests over a `MockProcess` memory image: every value rule, dynamic class, inherited fields first |
| P4.13 | `tests/debugger/` | At least 8 triples (target 10, list in `tests/debugger/README.md`), goldens from gdb on the host |

Suggested order: `reader.rs` → `elf.rs` → `abbrev`/`info` → `line` →
`script` + `transcript` → `value` → `cfi`/`expr` → triples. Everything before the
triples runs on macOS against checked-in fixtures (`debugger/tests/fixtures/README.md`).
The triples need the course host.

## Rahik

| Pkg | File(s) | Done when |
|---|---|---|
| P4.7 | `src/process/{mod,mock,live}.rs` | On the host, launch + continue reports the right exit code; `int3` at `main` stops at pc = addr + 1 |
| P4.9 | `src/engine/{mod,breakpoints,step}.rs` | `break` (all three forms), `run`, `continue`, `stepi`/`step`/`next` agree with gdb on T1–T3 |
| P4.10b | `src/engine/{unwind,eval}.rs` | `backtrace` with the LO-only filter; `print`, `info locals`, `x/1dw`, `set var` |
| P4.11 | `src/engine/watch.rs` | T5 and T6 pass: dr7/dr6, old/new values, same-value suppression |
| P4.12c | `src/main.rs`, `src/repl.rs`, `src/lib.rs` | Batch mode reproduces every golden on the host; interactive prompt works |
| P4.14 (README) | `debugger/README.md` | Build, run, and test instructions |

**Open, unassigned:** the P4.14 design note (2–3 pages), language declaration, and viva prep.

## Contract between the lanes (change only by agreement)

- `src/model.rs`: everything the parsers hand to the engine (`Program`, `Subprogram`,
  `Variable`, `Location`, `Type`, `ClassType`, `LineTable`/`LineRow`, `Symbol`,
  `UnwindRow`/`CfaRule`/`RegRule`).
- `src/dwarf/mod.rs`: `load(&ElfFile) -> DebugData { program, lines, cfi }`, and
  `Cfi::unwind_row(pc)`.
- `src/script.rs`: `Command`, `BreakSpec`, `SourceExpr`, `Expr`, `CType`.
- `src/transcript.rs`: `Event`, `FrameLine`. The engine emits these with values
  already rendered.
- `src/process/mod.rs`: the `Memory` trait (the renderer reads through `&mut dyn
  Memory`), plus `Process`, `StopReason` and `Regs`.
- `src/value.rs`: `render_at(mem, program, ty, addr, RenderMode)`.

To change a contract type, make the change in its own small commit and tell the
other person.

## Questions to settle (either person, whoever hits them first)

- Do implicit constructors and preamble I/O methods appear in `backtrace`? (D7; decide from the published triples.)
- How are `"` and `\` escaped in String values? (instructor question 8)
- Is `info locals` printed one local per line? Are there three spaces after `#K`? Confirm against the published triples.
- What CLI and debuggee-output handling does the P4 grading contract expect? (D5; `main.rs` has a provisional shape.)
- Does a failing command abort the batch run? (`run_batch` TODO)

## Branch notes

- `.debug_info` comes from Neha's `feat/p4-debug-info`, which was cut before #46's
  six follow-up commits and conflicts with main in `codegen/mod.rs`. Fixtures
  need her branch rebased on main.
- `debugger/` is new and touches no shared compiler file.
