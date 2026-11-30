use lo_debugger::dwarf;
use lo_debugger::elf::ElfFile;
use lo_debugger::model::{dwarf_reg, CfaRule, LineRow, Location, RegRule, SymbolKind, Type};

const ELF: &[u8] = include_bytes!("fixtures/metadata.elf");

#[test]
fn reads_linked_sections_symbols_and_lo_unit() {
    let elf = ElfFile::parse(ELF.to_vec()).unwrap();
    assert_eq!(elf.elf_type, 2);
    let frame = elf.section(".eh_frame").unwrap();
    assert_eq!((frame.addr, frame.size), (0x45e6f8, 0x6c14)); // readelf -WS
    assert!(elf.section_data(elf.section(".bss").unwrap()).is_empty());

    let symbols = elf.symbols().unwrap();
    let same = symbols
        .iter()
        .find(|s| s.name == "lo_method_5_Child_4_same")
        .unwrap();
    assert_eq!(
        (same.value, same.size, &same.kind),
        (0x406246, 304, &SymbolKind::Func)
    ); // readelf -Ws

    // The linked C runtime contributes other CUs and line programs before and
    // after the LO unit. Decode the one named in the LO DIE.
    let data = dwarf::load(&elf).unwrap();
    let program = data.program;
    assert_eq!(program.file_name, "metadata.lo");
    let (_, child) = program.class_named("Child").unwrap();
    let parent = &program.types[child.parent.unwrap()];
    assert!(matches!(parent, Type::Class(class) if class.name == "Base"
        && class.members[0].name == "count" && class.members[0].offset == 16));
    assert_eq!(child.byte_size, 48);
    assert_eq!(
        child
            .members
            .iter()
            .map(|m| (m.name.as_str(), m.offset))
            .collect::<Vec<_>>(),
        [("enabled", 24), ("label", 32), ("next", 40)]
    );
    let method = program.subprogram_containing(same.value).unwrap();
    assert_eq!(method.name, "same");
    assert_eq!(method.high_pc, same.value + same.size);
    assert_eq!(method.decl_line, 11);
    assert_eq!(method.params[0].name, "this");
    assert!(method.params[0].artificial);
    assert_eq!(method.params[1].location, Location::FrameOffset(-72));
    assert_eq!(method.params.len(), 8);
    assert_eq!(method.locals.last().unwrap().name, "unused7");
    assert_eq!(
        program
            .globals
            .iter()
            .map(|v| v.name.as_str())
            .collect::<Vec<_>>(),
        ["in", "out", "err"]
    );
    assert!(matches!(program.globals[0].location, Location::Static(_)));
    assert_eq!(program.subprograms_named("main").count(), 1);
    assert_eq!(
        program
            .subprograms
            .iter()
            .filter(|s| s.name == "main")
            .count(),
        2
    );

    let oracle_rows: Vec<_> = include_str!("fixtures/metadata.line.txt")
        .lines()
        .map(|line| {
            let columns: Vec<_> = line.split_whitespace().collect();
            LineRow {
                address: u64::from_str_radix(columns[0].trim_start_matches("0x"), 16).unwrap(),
                line: columns[1].parse().unwrap(),
                file: columns[3].parse().unwrap(),
                is_stmt: columns.contains(&"is_stmt"),
                prologue_end: columns.contains(&"prologue_end"),
                end_sequence: columns.contains(&"end_sequence"),
            }
        })
        .collect();
    assert_eq!(data.lines.files, ["metadata.lo", "metadata.lo"]);
    assert_eq!(data.lines.rows, oracle_rows);
}

#[test]
fn evaluates_lo_prologue_and_runtime_frame_rules() {
    let elf = ElfFile::parse(ELF.to_vec()).unwrap();
    let data = dwarf::load(&elf).unwrap();

    // PC and CFA values from readelf --debug-dump=frames-interp.
    for (pc, reg, offset) in [
        (0x406246, dwarf_reg::RSP, 8),
        (0x406247, dwarf_reg::RSP, 16),
        (0x40624a, dwarf_reg::RBP, 16),
    ] {
        let row = data.cfi.unwind_row(pc).unwrap().unwrap();
        assert_eq!(row.cfa, CfaRule::RegOffset { reg, offset });
        assert_eq!(row.ra_reg, dwarf_reg::RA);
        assert_eq!(row.rules.get(&dwarf_reg::RA), Some(&RegRule::Offset(-8)));
        if pc > 0x406246 {
            assert_eq!(row.rules.get(&dwarf_reg::RBP), Some(&RegRule::Offset(-16)));
        }
    }
    let row = data.cfi.unwind_row(0x407065).unwrap().unwrap(); // lo_alloc after saved-register pushes
    assert_eq!(
        row.cfa,
        CfaRule::RegOffset {
            reg: dwarf_reg::RSP,
            offset: 32
        }
    );
    assert_eq!(row.rules.get(&dwarf_reg::RBX), Some(&RegRule::Offset(-32)));
    assert_eq!(row.rules.get(&14), Some(&RegRule::Offset(-24)));
    assert_eq!(row.rules.get(&15), Some(&RegRule::Offset(-16)));
    let row = data.cfi.unwind_row(0x4070e1).unwrap().unwrap(); // restore_state after an epilogue
    assert_eq!(
        row.cfa,
        CfaRule::RegOffset {
            reg: dwarf_reg::RSP,
            offset: 32
        }
    );
    assert!(data.cfi.unwind_row(0).unwrap().is_none());
}

#[test]
fn rejects_truncated_inputs_in_named_sections() {
    for size in [0, 4, 63, ELF.len() - 16] {
        assert!(
            ElfFile::parse(ELF[..size].to_vec()).is_err(),
            "ELF length {size}"
        );
    }
    let elf = ElfFile::parse(ELF.to_vec()).unwrap();
    let bytes = elf.require(".eh_frame").unwrap();
    let address = elf.section(".eh_frame").unwrap().addr;
    assert!(dwarf::cfi::Cfi::parse(&bytes[..13], address).is_err());
}
