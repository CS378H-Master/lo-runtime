//! Native x86-64 back end: Intel-syntax assembly for the System V AMD64 ABI.

pub mod data;
pub mod driver;
pub mod frame;
pub mod moves;
pub mod print;
pub mod select;
pub mod x86;

use crate::ir::register_allocator::ProgramAllocation;
use std::path::Path;

use crate::ir::{DebugMode, FunctionIr, ProgramIr, GENERATED_LINE};

use frame::{frame_end, frame_setup};

use x86::{Inst, Item, Operand, Reg};

/// The whole assembly file for a verified, rooted program and its allocation.
/// `source` is the `.lo` file; under `-g` the line table names it.
pub fn emit_program(
    program: &ProgramIr,
    allocation: &ProgramAllocation,
    debug: DebugMode,
    source: &Path,
) -> Result<String, String> {
    let mut items = vec![];
    if debug == DebugMode::On {
        items.extend(line_table_header(source));
    }
    for emitted in emission_order(program, debug) {
        match emitted {
            Emitted::CMain => items.extend(main_wrapper(program, debug)?),
            Emitted::Function(function) => {
                let function_allocation = allocation
                    .function_allocations
                    .get(&function.symbol)
                    .ok_or_else(|| {
                        format!(
                            "no allocation for {}",
                            program.symbols[function.symbol.0].name
                        )
                    })?;
                items.extend(select::select_function(
                    program,
                    function,
                    function_allocation,
                    debug,
                )?);
            }
        }
        items.extend(frame_end(debug));
    }
    items.extend(data::emit_data(program)?);
    // Without this note the linker assumes an executable stack.
    items.push(Item::Blank);
    items.push(Item::Directive(
        ".section .note.GNU-stack,\"\",@progbits".into(),
    ));
    Ok(print::file(&items))
}

/// One function in the file, in `emission_order`.
enum Emitted<'a> {
    /// The C entry point `main` (not the LO method `Main.main`).
    CMain,
    Function(&'a FunctionIr),
}

/// The default build emits the IR's functions in order, then the C `main`.
///
/// Under `-g`, the functions the compiler writes come first: the C `main`,
/// `lo_entry`, implicit constructors and the preamble's IO methods. The line
/// table only covers code after its first line mark, so they map to no source
/// line. (A line mark for line 0 would not do it: the assembler drops those.)
fn emission_order(program: &ProgramIr, debug: DebugMode) -> Vec<Emitted<'_>> {
    match debug {
        DebugMode::Off => program
            .functions
            .iter()
            .map(Emitted::Function)
            .chain([Emitted::CMain])
            .collect(),
        DebugMode::On => {
            let (generated, declared): (Vec<_>, Vec<_>) = program
                .functions
                .iter()
                .partition(|function| function.decl_line == GENERATED_LINE);
            std::iter::once(Emitted::CMain)
                .chain(generated.into_iter().map(Emitted::Function))
                .chain(declared.into_iter().map(Emitted::Function))
                .collect()
        }
    }
}

/// Under `-g`, the top of the file. It names the source file the line marks
/// refer to, then puts a label at the start of `.debug_line` for the debug info
/// to point at.
///
/// DWARF 5 (the debug-info format) requires entry 0 of the file list to be the
/// compilation's own file and directory. The marks refer to the same file as
/// entry 1, as gcc does and as the lecture's reference output shows
/// (`.file 1 "cross_lo3.lo"`, `.loc 1 9 0`).
fn line_table_header(source: &Path) -> Vec<Item> {
    let absolute = std::path::absolute(source).unwrap_or_else(|_| source.to_path_buf());
    let directory = absolute.parent().unwrap_or(Path::new("."));
    let name = absolute.file_name().map(Path::new).unwrap_or(source);
    let quoted = |path: &Path| {
        let text = path
            .to_string_lossy()
            .replace('\\', "\\\\")
            .replace('"', "\\\"");
        format!("\"{text}\"")
    };
    vec![
        Item::Directive(format!(".file 0 {} {}", quoted(directory), quoted(name))),
        Item::Directive(format!(".file 1 {}", quoted(name))),
        Item::Directive(".section .debug_line,\"\",@progbits".into()),
        Item::Label(".Ldebug_line0".into()),
        Item::Directive(".text".into()),
    ]
}

/// The C entry point. `gcc -static` supplies `_start`, which calls `main` and
/// passes its `eax` to `exit`, so `Main.main`'s result becomes the exit status.
/// The runtime is initialized here, before `lo_entry` registers its shadow frame
/// (`runtime-abi.md` §3.6), so `lo_entry` needs no special prologue.
fn main_wrapper(program: &ProgramIr, debug: DebugMode) -> Result<Vec<Item>, String> {
    let startup = program
        .startup
        .ok_or("program has no startup function (lo_entry)")?;
    let entry = program.symbols[startup.0].name.clone();
    // `main` is entered with rsp = 8 (mod 16); push rbp makes it 0 for the calls.
    let mut items = vec![
        Item::Blank,
        Item::Directive(".globl main".into()),
        Item::Label("main".into()),
    ];
    items.extend(frame_setup(debug));
    items.extend([
        Item::Inst(Inst::Call("lo_runtime_init".into())),
        Item::Inst(Inst::Call(entry)),
        Item::Inst(Inst::Pop(Operand::r64(Reg::Rbp))),
        Item::Inst(Inst::Ret),
    ]);
    x86::check_instructions("main", &items)?;
    Ok(items)
}
