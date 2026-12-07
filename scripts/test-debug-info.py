#!/usr/bin/env python3
"""Check emitted DWARF with real Linux binutils/LLVM (no ptrace required)."""
import argparse
import re
from pathlib import Path
import subprocess
import tempfile


def checked(*command):
    result = subprocess.run(command, capture_output=True, text=True, timeout=60)
    if result.returncode:
        raise RuntimeError(f"{' '.join(map(str, command))}\n{result.stdout}{result.stderr}")
    return result.stdout + result.stderr


def verify(path):
    output = checked("llvm-dwarfdump", "--verify", path)
    if "warning:" in output.lower() or "error:" in output.lower():
        raise RuntimeError(output)


def check_moving_root_homes(compiler, runtime, work):
    """Read a suspended caller's DWARF home while a nested call forces GC."""
    source = work / "root-homes.lo"
    source.write_text("""class Box (int value;) {
    int id() { return value; }
    int inspect(int a, int b, int c, int d, int e, int f, Box alias) {
        out.print_int(0);
        return (value + (alias.id() - 73));
    }
}
class Main () {
    int main() {
        Box garbage;
        Box watched;
        int result;
        garbage = new Box(11);
        watched = new Box(73);
        garbage = null;
        result = watched.inspect(1, 2, 3, 4, 5, 6, watched);
        watched = null;
        out.print_int(1);
        return result;
    }
}
""")
    # The probe replaces only the integer-print runtime entry point. It runs
    # inside normal generated calls, so the LO callers are genuinely suspended.
    for strategy in ("--linear-scan", "--spill-all"):
        assembly, obj = work / "roots.s", work / "roots.o"
        checked(compiler, "--emit-asm", source, assembly, "-g", strategy)
        checked("as", "--gdwarf-5", "-o", obj, assembly)
        verify(obj)
        dump = checked("llvm-dwarfdump", "--debug-info", obj)
        variable = next(block for block in dump.split("DW_TAG_")
                        if block.startswith("variable") and 'DW_AT_name\t("watched")' in block)
        offset = int(re.search(r"DW_OP_fbreg (-?\d+)", variable).group(1))
        probe = work / "probe.c"
        probe.write_text(r"""
#include <assert.h>
#include <stdint.h>
extern void lo_gc_collect(void);
struct Box { void *descriptor; uint32_t gc_bits, padding; int32_t value; };
void __wrap_lo_print_int(int32_t phase, int32_t to_stderr) {
    (void)to_stderr;
    // phase 0: probe <- Output.print_int <- Box.inspect <- Main.main
    // phase 1: probe <- Output.print_int <- Main.main
    char *caller = phase == 0 ? __builtin_frame_address(3) : __builtin_frame_address(2);
    struct Box **home = (struct Box **)(caller + 16 + HOME_OFFSET);
    if (phase == 0) {
        struct Box *before = *home;
        assert(before && before->value == 73);
        void *descriptor = before->descriptor;
        lo_gc_collect();
        assert(*home != before); // dead prefix makes this object slide
        assert((*home)->descriptor == descriptor && (*home)->value == 73);
        lo_gc_collect();
        assert((*home)->descriptor == descriptor && (*home)->value == 73);
    } else {
        assert(*home == 0); // assignment writes the same debugger-visible slot
        lo_gc_collect();
        assert(*home == 0);
    }
}
""".replace("HOME_OFFSET", str(offset)))
        exe = work / "roots"
        checked("gcc", "-O0", "-fno-omit-frame-pointer", "-static",
                "-Wl,--wrap=lo_print_int", "-o", exe, obj, probe, runtime,
                "-lm", "-lpthread", "-ldl")
        run = subprocess.run([exe], capture_output=True, timeout=30)
        assert (run.returncode, run.stdout, run.stderr) == (73, b"", b""), run


def main():
    root = Path(__file__).resolve().parent.parent
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compiler", type=Path, default=root / "compiler/target/debug/lo-compiler")
    parser.add_argument("--runtime", type=Path, help="also check a linked fixture and default/-g execution parity")
    parser.add_argument("sources", type=Path, nargs="*", help="additional valid native LO source files")
    args = parser.parse_args()
    fixture = root / "tests/debug_info/metadata.lo"
    with tempfile.TemporaryDirectory(prefix="lo-dwarf-") as scratch:
        work = Path(scratch)
        # The path must survive both the .file header and inline DWARF strings.
        escaped = work / 'quoted "source" \\ name.lo'
        escaped.write_bytes(fixture.read_bytes())
        sources = [fixture, escaped, *args.sources]
        for source in sources:
            for strategy in ("--linear-scan", "--spill-all"):
                assembly, obj = work / "program.s", work / "program.o"
                checked(args.compiler, "--emit-asm", source, assembly, "-g", strategy)
                checked("as", "--gdwarf-5", "-o", obj, assembly)
                verify(obj)
        if args.runtime:
            debug, default = work / "debug", work / "default"
            checked(args.compiler, "--native", fixture, debug, "--runtime", args.runtime, "-g")
            checked(args.compiler, "--native", fixture, default, "--runtime", args.runtime)
            verify(debug)
            dump = checked("llvm-dwarfdump", "--debug-info", debug)
            assert dump.count("DW_TAG_compile_unit") == 1, "runtime leaked extra debug units"
            # This deliberately returns 7: compare status as well as both streams.
            runs = [subprocess.run([exe], capture_output=True, timeout=30) for exe in (debug, default)]
            assert [(r.returncode, r.stdout, r.stderr) for r in runs] == [(7, b"", b"")] * 2
            check_moving_root_homes(args.compiler, args.runtime, work)
            types = checked("gdb", "-q", "-batch", debug, "-ex", "ptype struct Child", "-ex", "info address out")
            assert "enabled" in types and "label" in types and "static storage" in types, types
        print(f"PASS: {len(sources)} sources, both allocators, warning-free DWARF verification"
              + ("; linked single-CU fixture, GDB metadata, execution parity and moving-GC root homes" if args.runtime else ""))


if __name__ == "__main__":
    main()
