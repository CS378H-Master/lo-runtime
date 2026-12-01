# Debugger conformance triples (P4 deliverable 3)

**Owner: Sarthak (P4.13).** Eight triples pair a program, a command script,
and a golden transcript:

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

## Cases

| Case | Coverage |
|---|---|
| scalar | File:line breakpoints, default initialization, signed ints, bools, and locals in declaration order |
| calls | Step into a call, named arguments in a backtrace, delete a breakpoint, and step over a call |
| recursion | Function breakpoints and a backtrace through four recursive frames |
| objects | Null and dynamic-class rendering, inherited fields, a String, and a reference field |
| local-watch | Two changes to a watched local, deletion, and continuation |
| field-watch | Scalar and reference-field writes, a stop inside the write barrier, and shared numbering |
| memory | Local, field, and register writes, a four-byte signed memory read, and pointer casts |
| abort | Instruction stepping, register inspection, and runtime null-dispatch exit code 102 |

## Oracle provenance

The goldens were transcribed from GDB 15.2 on an x86-64 Alpine Linux VM, using
the compiler from PR #47 with the final PR #46 line-table changes and the Rust
LO runtime. GDB reports exit codes in octal. The goldens use decimal and omit
debuggee output, native addresses, the implicit receiver, and non-LO frames.
The object case also uses GDB memory reads to check the dynamic class and
String contents. The VM runs used software watchpoints to verify the values
and the LO writes. Recheck both watch cases with hardware watchpoints and the
combined debugger on the course host.
