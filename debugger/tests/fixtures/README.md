# Debugger fixtures

Checked-in `-g` binaries that the parser tests (ELF, DWARF, `.eh_frame`) read on
macOS. They are build outputs, so rebuild them whenever the compiler's `-g`
output changes, and commit the `.lo` source next to each binary.

## Building a fixture

You need Linux x86-64: the course host, or the course container with
`--platform linux/amd64`. From the repo root:

```sh
( cd rust && cargo build --release )                 # liblo_runtime.a
( cd compiler && cargo build )
compiler/target/debug/lo-compiler --native -g \
    --runtime rust/target/release/liblo_runtime.a \
    debugger/tests/fixtures/<name>.lo debugger/tests/fixtures/<name>
llvm-dwarfdump --verify debugger/tests/fixtures/<name>
```

**Branch note (11/29):** `.debug_info` and `.debug_abbrev` come from Neha's
DWARF emitter (`feat/p4-debug-info`), which is still in review. Until it merges,
build fixtures from that branch rebased on main. `main` alone gives
`.debug_line` and `.eh_frame` but no `.debug_info`.

## Oracle dumps

Each parser test compares against the real tools' output on the same file.
Save these next to each fixture:

```sh
readelf -S -s <name>                 > <name>.readelf.txt
llvm-dwarfdump --debug-info <name>   > <name>.info.txt
llvm-dwarfdump --debug-line <name>   > <name>.line.txt
readelf --debug-dump=frames-interp <name> > <name>.frames.txt
```

## Checked-in metadata fixture

The LO compilation unit in metadata.elf was built from metadata.lo with the
compiler from PR #47 combined locally with the line-table changes in PR #46.
GNU binutils 2.43.1 linked the output statically with the Rust LO runtime and
musl. The fixture keeps libc's unrelated debug units to exercise selecting the
LO unit and following its line-table offset. The oracle files retain the LO
unit, its line rows, the relevant symbols and sections, and two frame
descriptions. ELF addresses belong to this fixture and are used only by the
parser tests.
