use std::path::Path;

use crate::ast::Type;
use crate::ir::register_allocator::{
    allocate_registers, PhysicalLocation, PhysicalRegId, TargetConstraints,
};
use crate::ir::{gc_roots, lower, CheckedIr, DebugMode};
use crate::layout::NATIVE;
use crate::symbols;

use super::{dwarf, emit_program, frame::Frame};

const SOURCE: &str = include_str!("../../../tests/debug_info/metadata.lo");

fn lowered(debug: DebugMode) -> CheckedIr {
    let tokens = crate::lexer::tokenize(SOURCE).unwrap();
    let parsed = crate::parser::parse_program(&tokens).unwrap();
    let (typed, classes) = crate::type_checker::check_program(parsed).unwrap();
    let ir = lower::lower_program(&typed, &classes, NATIVE, debug).unwrap();
    gc_roots::insert_gc_roots(ir, debug).verify().unwrap()
}

#[test]
fn source_metadata_survives_reference_erasure_and_root_insertion() {
    let ir = lowered(DebugMode::On);
    let program = ir.program();
    let info = program.debug_info.as_ref().unwrap();
    let method = info.functions.iter().find(|f| f.name == "same").unwrap();
    let declarations: Vec<_> = method
        .variables
        .iter()
        .map(|v| (&*v.declaration.name, &v.declaration.ty))
        .collect();
    assert_eq!(declarations[0], ("this", &Type::Class("Child".into())));
    assert_eq!(declarations[1], ("other", &Type::Class("Base".into())));
    assert_eq!(declarations[2], ("flag", &Type::Bool));
    assert_eq!(declarations[3], ("text", &Type::String));
    assert_eq!(declarations[8], ("unused0", &Type::Int));
    assert_eq!(method.return_type, Type::Class("Base".into()));
    assert!(method.variables[0].artificial);
    assert!(method.variables[..8].iter().all(|v| v.parameter));
    assert!(method.variables[8..]
        .iter()
        .all(|v| !v.parameter && !v.artificial));
    for variable in &method.variables {
        let line = SOURCE
            .lines()
            .nth(variable.declaration.line as usize - 1)
            .unwrap();
        assert!(variable.artificial || line.contains(&variable.declaration.name));
    }
    let implicit = info.functions.iter().find(|f| f.name == "Leaf").unwrap();
    assert!(SOURCE
        .lines()
        .nth(implicit.decl_line as usize - 1)
        .unwrap()
        .starts_with("class Leaf"));
    let function = program
        .functions
        .iter()
        .find(|f| f.symbol == implicit.symbol)
        .unwrap();
    assert_eq!(function.decl_line, 0); // still no invented executable source row
    assert!(info
        .functions
        .iter()
        .all(|f| Some(f.symbol) != program.startup));
}

#[test]
fn debug_locations_use_actual_frame_homes_after_gc_and_allocation() {
    let ir = lowered(DebugMode::On);
    let allocation = allocate_registers(&ir, &TargetConstraints::system_v(), DebugMode::On);
    let program = ir.program();
    let assembly = emit_program(
        program,
        &allocation,
        DebugMode::On,
        Path::new("metadata.lo"),
    )
    .unwrap();
    let mut has_multibyte_offset = false;
    for function in &program.debug_info.as_ref().unwrap().functions {
        let body = program
            .functions
            .iter()
            .find(|f| f.symbol == function.symbol)
            .unwrap();
        let allocated = &allocation.function_allocations[&function.symbol];
        let frame = Frame::new(body, allocated).unwrap();
        for variable in &function.variables {
            let location = allocated.register_locations[&variable.register];
            let home = match location {
                PhysicalLocation::Spill(slot) => frame.spill(slot),
                PhysicalLocation::Root(slot) => frame.root(slot),
                _ => panic!("no home"),
            };
            let super::x86::Mem::Base { disp, .. } = home else {
                panic!("not rbp-relative")
            };
            let offset = frame.debug_home_offset(location).unwrap();
            assert_eq!(offset, disp - 16); // x86-64 CFA, independent test oracle
            assert!(assembly.contains(&format!(".sleb128 {offset}")));
            has_multibyte_offset |= offset < -64;
        }
    }
    assert!(has_multibyte_offset);
    let symbol = program
        .find_symbol(&symbols::method("Child", "same"))
        .unwrap();
    let mut broken = allocation;
    let variable = program
        .debug_info
        .as_ref()
        .unwrap()
        .functions
        .iter()
        .find(|f| f.symbol == symbol)
        .unwrap()
        .variables[0]
        .register;
    broken
        .function_allocations
        .get_mut(&symbol)
        .unwrap()
        .register_locations
        .insert(variable, PhysicalLocation::Register(PhysicalRegId::Rbx));
    assert!(
        emit_program(program, &broken, DebugMode::On, Path::new("metadata.lo"))
            .unwrap_err()
            .contains("no stack home")
    );
}

#[test]
fn debug_types_and_global_locations_follow_the_shared_layout() {
    let ir = lowered(DebugMode::On);
    let allocation = allocate_registers(&ir, &TargetConstraints::system_v(), DebugMode::On);
    let program = ir.program();
    let assembly = emit_program(
        program,
        &allocation,
        DebugMode::On,
        Path::new("metadata.lo"),
    )
    .unwrap();
    let info = program.debug_info.as_ref().unwrap();
    let child = info.classes.iter().find(|c| c.name == "Child").unwrap();
    assert_eq!(child.parent.as_deref(), Some("Base"));
    assert_eq!(child.layout.fields[0].owner, "Base");
    let start = assembly.find(".Ldebug_class_Child:").unwrap();
    let end = assembly[start..].find(".Ldebug_ptr_Leaf:").unwrap() + start;
    let class_die = &assembly[start..end];
    assert!(!class_die.contains(".asciz \"count\""));
    assert!(class_die.contains(".long .Ldebug_class_Base - .Ldebug_cu"));
    for field in child.layout.fields.iter().filter(|f| f.owner == "Child") {
        assert!(class_die.contains(&format!(".uleb128 {}", field.offset)));
    }
    for slot in 0..3 {
        assert!(assembly.contains(&format!(
            ".quad lo_bindings + {}",
            NATIVE.frame().root(slot)
        )));
    }
    assert!(assembly.contains(".Ldebug_bool:\n.uleb128 2\n.asciz \"bool\"\n.byte 1"));
    assert!(!assembly.contains(".debug_loclists"));
}

#[test]
fn default_build_has_no_debug_side_table_or_dwarf() {
    let ir = lowered(DebugMode::Off);
    assert!(ir.program().debug_info.is_none());
    let allocation = allocate_registers(&ir, &TargetConstraints::system_v(), DebugMode::Off);
    let assembly = emit_program(
        ir.program(),
        &allocation,
        DebugMode::Off,
        Path::new("metadata.lo"),
    )
    .unwrap();
    assert!(!assembly.contains(".debug_"));
    assert!(!assembly.contains(".Ldebug_"));
}

#[test]
fn assembly_strings_escape_paths_without_injecting_directives() {
    assert_eq!(dwarf::quote("a\"b\\c\n\t"), "\"a\\\"b\\\\c\\012\\011\"");
}
