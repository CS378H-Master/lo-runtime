# Debugger conformance triples (P4 deliverable 3)

**Owner: Sarthak (P4.13).** We need at least 8 triples and are aiming for 10.
Each triple is a program, a command script, and a golden transcript:

```
tests/debugger/<name>.lo        # LO program
tests/debugger/<name>.gdb       # command script (graded command forms only)
tests/debugger/<name>.golden    # expected transcript, byte for byte
```

When the instructor's triples are published, switch to their file naming.

## Rules

- No raw addresses anywhere in a script or a transcript.
- Make each golden by running real gdb on the course host, then rewriting its
  output into the transcript grammar (spec p. 3). Review every golden by hand.
  Rahik reviews any golden whose stop line depends on a stepping or
  watchpoint rule (D6, D10).
- Together the triples must exercise every spec §2.2 feature at least once.

## Planned triples (agent context §8.2)

| # | Program | Script exercises |
|---|---|---|
| T1 | Straight-line `Main.main` with int and bool locals | `break file:line`, `run`, `print`, `info locals`, `continue`, exit code |
| T2 | Two classes and a method call | `break <function>`, `step` into the method, `next` over a call, `backtrace` with ARGS (`this` omitted) |
| T3 | **Recursion** (factorial), required | Breakpoint at the base case; `backtrace` through *n* frames; `next` over a recursive call |
| T4 | Class-typed local, null and then constructed; a subclass held in a superclass variable | `print` as `null`, then as `Class@<heap> (...)` with the dynamic class; a String field and a reference field |
| T5 | **Watchpoint** on an int local in a loop, required | `watch`, `continue` twice (old/new values, write-site line), `delete`, `continue` to exit |
| T6 | Watchpoint on `this.field` and on a reference field | Field watch; where the write happens in the barrier; numbering shared with breakpoints |
| T7 | Locals and fields | `set var` on an int, a bool and a field; `x/1dw *(int*)((char*)c + 16)`; `print $rax` after `stepi` |
| T8 | Runtime abort (101 or 102) | Stop before the abort; `continue` to `Debuggee exited with code 101` |
| T9 | Several breakpoints | `delete <n>`, `stepi` `Stopped:` lines |
| T10 | Strings with quotes or escapes | String rendering and escaping |
