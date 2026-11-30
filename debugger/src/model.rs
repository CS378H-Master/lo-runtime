//! **Shared contract** between the parser lane (Sarthak) and the engine lane
//! (Rahik). The parsers in [`crate::elf`] and [`crate::dwarf`] produce these
//! types; the engine, evaluator and renderer consume them. Change only by
//! agreement between both owners (see `planning/p4-debugger/debugger-work-split.md`).
//!
//! Every type here is the debugger's view of the ch. 9 DWARF subset
//! (LO reference §9.3–§9.6), already decoded: no raw DIE offsets or forms
//! leak past the parser.

use std::collections::BTreeMap;

/// A virtual address in the debuggee. Our links are non-PIE (`gcc -static`
/// or `cc -no-pie`), so ELF addresses equal runtime addresses.
pub type Addr = u64;

/// Index into [`Program::types`].
pub type TypeId = usize;

// ---------------------------------------------------------------------------
// .symtab
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SymbolKind {
    Func,
    Object,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    pub value: Addr,
    pub size: u64,
    pub kind: SymbolKind,
}

// ---------------------------------------------------------------------------
// .debug_info (§9.4)
// ---------------------------------------------------------------------------

/// The one compilation unit from our `.s` file, decoded.
#[derive(Clone, Debug, Default)]
pub struct Program {
    /// `DW_AT_name` of the CU; its base name is FILE in transcripts.
    pub file_name: String,
    pub subprograms: Vec<Subprogram>,
    pub types: Vec<Type>,
    /// CU-level `DW_TAG_variable`s (`in`, `out`, `err`; `DW_OP_addr`).
    pub globals: Vec<Variable>,
}

/// One `DW_TAG_subprogram` (§9.4.2). Frame base is always
/// `DW_OP_call_frame_cfa`; the parser rejects anything else.
#[derive(Clone, Debug)]
pub struct Subprogram {
    /// Bare source name: `main` for `Main.main` and for the C wrapper,
    /// the class name for constructors.
    pub name: String,
    pub low_pc: Addr,
    /// Exclusive end (`low_pc + DW_AT_high_pc` offset form).
    pub high_pc: Addr,
    /// `DW_AT_external`: true only on the synthesized C `main` wrapper.
    /// The backtrace filter and `break main` skip it.
    pub external: bool,
    pub decl_line: u32,
    /// `None` for void.
    pub return_type: Option<TypeId>,
    /// `DW_TAG_formal_parameter`s in source order; `this` first with
    /// `artificial = true` when present.
    pub params: Vec<Variable>,
    /// `DW_TAG_variable`s in source order (`info locals` order).
    pub locals: Vec<Variable>,
}

#[derive(Clone, Debug)]
pub struct Variable {
    pub name: String,
    pub type_id: TypeId,
    pub decl_line: u32,
    /// `DW_AT_artificial` (only `this`); ARGS in a backtrace omits these.
    pub artificial: bool,
    pub location: Location,
}

/// A decoded single-op location expression (§9.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Location {
    /// `DW_OP_fbreg(off)`: address = CFA + off.
    FrameOffset(i64),
    /// `DW_OP_addr(a)`: a static address.
    Static(Addr),
}

impl Location {
    /// Resolve to an address given the frame's CFA.
    pub fn address(self, cfa: Addr) -> Addr {
        match self {
            Location::FrameOffset(off) => cfa.wrapping_add_signed(off),
            Location::Static(a) => a,
        }
    }
}

/// The LO type DIE table (§9.4.4).
#[derive(Clone, Debug)]
pub enum Type {
    /// `int`: signed, byte size 4.
    Int,
    /// `bool`: byte size 1.
    Bool,
    /// A class-typed variable is a pointer to a class type.
    Pointer {
        pointee: TypeId,
    },
    Class(ClassType),
}

impl Type {
    /// `DW_AT_byte_size` of a value of this type as stored in a variable or
    /// field: the width used by `watch` and `set var` (D10).
    pub fn value_size(&self) -> u64 {
        match self {
            Type::Int => 4,
            Type::Bool => 1,
            Type::Pointer { .. } => 8,
            Type::Class(c) => c.byte_size,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ClassType {
    /// Exactly the LO class name; matches the class descriptor's name bytes.
    /// `String` is name-only (no members, byte size 16).
    pub name: String,
    pub byte_size: u64,
    /// `DW_TAG_inheritance` target (offset 0), if any.
    pub parent: Option<TypeId>,
    /// Only the fields this class itself declares, at absolute offsets from
    /// the object start (first field at 16). The renderer walks `parent`
    /// root-first to print inherited fields first (D8).
    pub members: Vec<Member>,
}

#[derive(Clone, Debug)]
pub struct Member {
    pub name: String,
    pub type_id: TypeId,
    pub offset: u64,
}

impl Program {
    /// The subprogram whose `[low_pc, high_pc)` contains `pc`.
    pub fn subprogram_containing(&self, pc: Addr) -> Option<&Subprogram> {
        self.subprograms
            .iter()
            .find(|s| s.low_pc <= pc && pc < s.high_pc)
    }

    /// Non-external subprograms named `name` (`break <function>`).
    pub fn subprograms_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Subprogram> {
        self.subprograms
            .iter()
            .filter(move |s| !s.external && s.name == name)
    }

    /// The class type DIE with this exact name (dynamic-class lookup, D8).
    pub fn class_named(&self, name: &str) -> Option<(TypeId, &ClassType)> {
        self.types.iter().enumerate().find_map(|(id, t)| match t {
            Type::Class(c) if c.name == name => Some((id, c)),
            _ => None,
        })
    }
}

// ---------------------------------------------------------------------------
// .debug_line (§9.3)
// ---------------------------------------------------------------------------

/// One row of the decoded line-number matrix. No columns (§9.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineRow {
    pub address: Addr,
    /// Index into [`LineTable::files`].
    pub file: usize,
    pub line: u32,
    pub is_stmt: bool,
    pub prologue_end: bool,
    /// Marks the first address past a sequence; never a breakpoint site.
    pub end_sequence: bool,
}

#[derive(Clone, Debug, Default)]
pub struct LineTable {
    /// File names from the DWARF 5 file table, index 0 included.
    pub files: Vec<String>,
    /// Rows in address order, as the line program emits them.
    pub rows: Vec<LineRow>,
}

impl LineTable {
    /// The row whose address exactly matches `pc` (row-at-boundary, §9.3),
    /// ignoring `end_sequence` rows.
    pub fn row_at(&self, pc: Addr) -> Option<&LineRow> {
        self.rows
            .iter()
            .find(|r| r.address == pc && !r.end_sequence)
    }

    /// Base name of the row's file, as FILE prints in transcripts.
    pub fn file_base_name(&self, row: &LineRow) -> &str {
        let path = self.files.get(row.file).map(String::as_str).unwrap_or("");
        path.rsplit('/').next().unwrap_or(path)
    }
}

// ---------------------------------------------------------------------------
// .eh_frame (§9.6 for LO frames; general CFA ops for runtime frames)
// ---------------------------------------------------------------------------

/// DWARF register numbers for x86-64 used by CFI.
pub mod dwarf_reg {
    pub const RAX: u16 = 0;
    pub const RDX: u16 = 1;
    pub const RCX: u16 = 2;
    pub const RBX: u16 = 3;
    pub const RSI: u16 = 4;
    pub const RDI: u16 = 5;
    pub const RBP: u16 = 6;
    pub const RSP: u16 = 7;
    /// R8..R15 are 8..15.
    pub const R8: u16 = 8;
    /// Return-address column.
    pub const RA: u16 = 16;
}

/// How to compute the CFA at a given pc.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CfaRule {
    /// CFA = reg + offset. `DW_CFA_def_cfa_expression` is rejected as
    /// unsupported by the parser.
    RegOffset { reg: u16, offset: i64 },
}

/// How to recover a caller's register.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegRule {
    Undefined,
    SameValue,
    /// Saved at address CFA + n.
    Offset(i64),
    /// The value is CFA + n.
    ValOffset(i64),
    /// Held in another register.
    Register(u16),
}

/// The CFI table row in effect at one pc: everything the unwinder needs to
/// step from a frame to its caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnwindRow {
    pub cfa: CfaRule,
    /// CIE return-address register (16 on x86-64).
    pub ra_reg: u16,
    /// Registers without an entry follow the CIE default (same value).
    pub rules: BTreeMap<u16, RegRule>,
}
