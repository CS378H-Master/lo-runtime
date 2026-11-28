#!/usr/bin/env python3
"""Check emitted DWARF with real Linux binutils/LLVM (no ptrace required)."""
import argparse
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
            types = checked("gdb", "-q", "-batch", debug, "-ex", "ptype struct Child", "-ex", "info address out")
            assert "enabled" in types and "label" in types and "static storage" in types, types
        print(f"PASS: {len(sources)} sources, both allocators, warning-free DWARF verification"
              + ("; linked single-CU fixture, GDB metadata and execution parity" if args.runtime else ""))


if __name__ == "__main__":
    main()
