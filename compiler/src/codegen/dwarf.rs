//! The closed DWARF 5 subset in LO reference chapter 9. GNU as encodes LEB128
//! values and resolves labels; no offsets or expression lengths are guessed.
//! Source declarations come from IR's debug side table, storage from Frame.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::ast::Type;
use crate::ir::debug_info::DebugInfo;
use crate::ir::register_allocator::ProgramAllocation;
use crate::ir::ProgramIr;
use crate::layout::NATIVE;
use crate::symbols;

use super::frame::Frame;
use super::x86::Item;

// DWARF 5 standard encodings used by the course's closed subset.
mod dw {
    pub const TAG_CLASS_TYPE: u16 = 0x02;
    pub const TAG_FORMAL_PARAMETER: u16 = 0x05;
    pub const TAG_MEMBER: u16 = 0x0d;
    pub const TAG_POINTER_TYPE: u16 = 0x0f;
    pub const TAG_COMPILE_UNIT: u16 = 0x11;
    pub const TAG_INHERITANCE: u16 = 0x1c;
    pub const TAG_BASE_TYPE: u16 = 0x24;
    pub const TAG_SUBPROGRAM: u16 = 0x2e;
    pub const TAG_VARIABLE: u16 = 0x34;
    pub const AT_LOCATION: u16 = 0x02;
    pub const AT_NAME: u16 = 0x03;
    pub const AT_BYTE_SIZE: u16 = 0x0b;
    pub const AT_STMT_LIST: u16 = 0x10;
    pub const AT_LOW_PC: u16 = 0x11;
    pub const AT_HIGH_PC: u16 = 0x12;
    pub const AT_LANGUAGE: u16 = 0x13;
    pub const AT_COMP_DIR: u16 = 0x1b;
    pub const AT_PRODUCER: u16 = 0x25;
    pub const AT_ARTIFICIAL: u16 = 0x34;
    pub const AT_DATA_MEMBER_LOCATION: u16 = 0x38;
    pub const AT_DECL_FILE: u16 = 0x3a;
    pub const AT_DECL_LINE: u16 = 0x3b;
    pub const AT_ENCODING: u16 = 0x3e;
    pub const AT_EXTERNAL: u16 = 0x3f;
    pub const AT_FRAME_BASE: u16 = 0x40;
    pub const AT_TYPE: u16 = 0x49;
    pub const FORM_ADDR: u16 = 0x01;
    pub const FORM_DATA2: u16 = 0x05;
    pub const FORM_DATA4: u16 = 0x06;
    pub const FORM_STRING: u16 = 0x08;
    pub const FORM_DATA1: u16 = 0x0b;
    pub const FORM_FLAG: u16 = 0x0c;
    pub const FORM_UDATA: u16 = 0x0f;
    pub const FORM_REF4: u16 = 0x13;
    pub const FORM_SEC_OFFSET: u16 = 0x17;
    pub const FORM_EXPRLOC: u16 = 0x18;
    pub const FORM_FLAG_PRESENT: u16 = 0x19;
    pub const UT_COMPILE: u8 = 0x01;
    pub const LANG_C99: u16 = 0x0c;
    pub const ATE_SIGNED: u8 = 0x05;
    pub const ATE_BOOLEAN: u8 = 0x02;
    pub const OP_ADDR: u8 = 0x03;
    pub const OP_FBREG: u8 = 0x91;
    pub const OP_CALL_FRAME_CFA: u8 = 0x9c;
}

#[derive(Clone, Copy)]
#[repr(u8)]
enum Abbrev {
    Unit = 1,
    Base,
    Pointer,
    Class,
    Member,
    Inheritance,
    Function,
    VoidFunction,
    Parameter,
    Receiver,
    Variable,
    EmptyClass,
    Wrapper,
}

pub(super) fn emit(
    program: &ProgramIr,
    allocation: &ProgramAllocation,
    source: &Path,
) -> Result<Vec<Item>, String> {
    let info = program
        .debug_info
        .as_ref()
        .ok_or("debug: missing source side table")?;
    let functions: HashMap<_, _> = program.functions.iter().map(|f| (f.symbol, f)).collect();
    let mut out = Writer {
        items: vec![],
        expression: 0,
        class_names: info.classes.iter().map(|c| c.name.as_str()).collect(),
    };
    out.abbreviations();
    out.directive(".section .debug_info,\"\",@progbits");
    out.label(".Ldebug_cu"); // ref4 is relative to this label, including unit_length.
    out.directive(".long .Ldebug_cu_end - .Ldebug_cu_header");
    out.label(".Ldebug_cu_header");
    out.directive(".short 5");
    out.byte(dw::UT_COMPILE);
    out.byte(NATIVE.ptr);
    out.directive(".long .Ldebug_abbrev0");
    out.abbrev(Abbrev::Unit);
    out.string(concat!("lo-compiler ", env!("CARGO_PKG_VERSION")));
    out.directive(format!(".short {}", dw::LANG_C99));
    let (directory, name) = source_path(source);
    out.string(&name);
    out.string(&directory);
    out.directive(".quad .Ldebug_text_start");
    out.directive(".long .Ldebug_text_end - .Ldebug_text_start");
    out.directive(".long .Ldebug_line0");
    out.types(info)?;
    for function in &info.functions {
        let ir_function = functions
            .get(&function.symbol)
            .ok_or("debug: source function has no IR body")?;
        let allocated = allocation
            .function_allocations
            .get(&function.symbol)
            .ok_or("debug: source function has no allocation")?;
        let frame = Frame::new(ir_function, allocated)?;
        let symbol = &program.symbols[function.symbol.0].name;
        out.function(
            &function.name,
            symbol,
            &function.return_type,
            function.decl_line,
            false,
        )?;
        for variable in &function.variables {
            let declaration = &variable.declaration;
            out.abbrev(if variable.artificial {
                Abbrev::Receiver
            } else if variable.parameter {
                Abbrev::Parameter
            } else {
                Abbrev::Variable
            });
            out.string(&declaration.name);
            out.type_ref(&declaration.ty)?;
            out.uleb(declaration.line);
            let home = allocated
                .register_locations
                .get(&variable.register)
                .ok_or("debug: source variable has no allocation")?;
            let offset = frame.debug_home_offset(*home)?;
            out.expression(|out| {
                out.byte(dw::OP_FBREG);
                out.directive(format!(".sleb128 {offset}"));
            });
        }
        out.byte(0); // end subprogram children
    }
    out.function("main", "main", &Type::Int, 0, true)?;
    for (slot, name) in symbols::PREBOUND.iter().enumerate() {
        out.abbrev(Abbrev::Variable);
        out.string(name);
        out.type_ref(&Type::Class(
            if *name == "in" { "Input" } else { "Output" }.into(),
        ))?;
        out.uleb(0);
        out.expression(|out| {
            out.byte(dw::OP_ADDR);
            // This is the address of the root slot, not its current object.
            out.directive(format!(
                ".quad {} + {}",
                symbols::BINDINGS,
                NATIVE.frame().root(slot as u32)
            ));
        });
    }
    out.byte(0); // end CU children
    out.label(".Ldebug_cu_end");
    Ok(out.items)
}

struct Writer<'a> {
    class_names: HashSet<&'a str>,
    items: Vec<Item>,
    expression: usize,
}

impl Writer<'_> {
    fn directive(&mut self, text: impl Into<String>) {
        self.items.push(Item::Directive(text.into()));
    }
    fn label(&mut self, text: impl Into<String>) {
        self.items.push(Item::Label(text.into()));
    }
    fn byte(&mut self, n: impl std::fmt::Display) {
        self.directive(format!(".byte {n}"));
    }
    fn uleb(&mut self, n: impl std::fmt::Display) {
        self.directive(format!(".uleb128 {n}"));
    }
    fn string(&mut self, text: &str) {
        self.directive(format!(".asciz {}", quote(text)));
    }
    fn abbrev(&mut self, a: Abbrev) {
        self.uleb(a as u8);
    }
    fn reference(&mut self, label: &str) {
        self.directive(format!(".long {label} - .Ldebug_cu"));
    }
    fn expression(&mut self, write: impl FnOnce(&mut Self)) {
        let id = self.expression;
        self.expression += 1;
        self.directive(format!(".uleb128 .Ldebug_expr_end{id} - .Ldebug_expr{id}"));
        self.label(format!(".Ldebug_expr{id}"));
        write(self);
        self.label(format!(".Ldebug_expr_end{id}"));
    }
    fn type_ref(&mut self, ty: &Type) -> Result<(), String> {
        let label = match ty {
            Type::Int => ".Ldebug_int".into(),
            Type::Bool => ".Ldebug_bool".into(),
            Type::String => ".Ldebug_ptr_String".into(),
            Type::Class(name) if self.class_names.contains(name.as_str()) => {
                format!(".Ldebug_ptr_{name}")
            }
            _ => return Err(format!("debug: unsupported source type {ty:?}")),
        };
        self.reference(&label);
        Ok(())
    }
    fn types(&mut self, info: &DebugInfo) -> Result<(), String> {
        for (name, size, encoding) in [("int", 4, dw::ATE_SIGNED), ("bool", 1, dw::ATE_BOOLEAN)] {
            self.label(format!(".Ldebug_{name}"));
            self.abbrev(Abbrev::Base);
            self.string(name);
            self.byte(size);
            self.byte(encoding);
        }
        self.class_pointer("String");
        self.label(".Ldebug_class_String");
        self.abbrev(Abbrev::EmptyClass);
        self.string("String");
        self.uleb(NATIVE.header_size()); // nominal size required by DSR §9.4.4
        for class in &info.classes {
            self.class_pointer(&class.name);
            self.label(format!(".Ldebug_class_{}", class.name));
            let children =
                class.parent.is_some() || class.layout.fields.iter().any(|f| f.owner == class.name);
            self.abbrev(if children {
                Abbrev::Class
            } else {
                Abbrev::EmptyClass
            });
            self.string(&class.name);
            self.uleb(class.layout.instance_size);
            if let Some(parent) = &class.parent {
                self.abbrev(Abbrev::Inheritance);
                self.reference(&format!(".Ldebug_class_{parent}"));
                self.uleb(0);
            }
            // Inherited members are reached through the parent DIE, not repeated.
            for field in class.layout.fields.iter().filter(|f| f.owner == class.name) {
                self.abbrev(Abbrev::Member);
                self.string(&field.name);
                self.type_ref(&field.ty)?;
                self.uleb(field.offset);
            }
            if children {
                self.byte(0);
            }
        }
        Ok(())
    }
    fn class_pointer(&mut self, name: &str) {
        self.label(format!(".Ldebug_ptr_{name}"));
        self.abbrev(Abbrev::Pointer);
        self.byte(NATIVE.ptr);
        self.reference(&format!(".Ldebug_class_{name}"));
    }
    fn function(
        &mut self,
        name: &str,
        symbol: &str,
        result: &Type,
        line: u32,
        external: bool,
    ) -> Result<(), String> {
        self.abbrev(if external {
            Abbrev::Wrapper
        } else if *result == Type::Void {
            Abbrev::VoidFunction
        } else {
            Abbrev::Function
        });
        self.string(name);
        self.directive(format!(".quad {symbol}"));
        self.directive(format!(".long .Ldebug_end_{symbol} - {symbol}"));
        self.expression(|out| out.byte(dw::OP_CALL_FRAME_CFA));
        self.uleb(1); // file 1, shared with .loc
        self.uleb(line);
        self.byte(u8::from(external));
        if *result != Type::Void {
            self.type_ref(result)?;
        }
        Ok(())
    }
    fn definition(&mut self, a: Abbrev, tag: u16, children: bool, attrs: &[(u16, u16)]) {
        self.abbrev(a);
        self.uleb(tag);
        self.byte(u8::from(children));
        for &(attr, form) in attrs {
            self.uleb(attr);
            self.uleb(form);
        }
        self.byte(0);
        self.byte(0);
    }
    fn abbreviations(&mut self) {
        use dw::*;
        self.directive(".section .debug_abbrev,\"\",@progbits");
        self.label(".Ldebug_abbrev0");
        self.definition(
            Abbrev::Unit,
            TAG_COMPILE_UNIT,
            true,
            &[
                (AT_PRODUCER, FORM_STRING),
                (AT_LANGUAGE, FORM_DATA2),
                (AT_NAME, FORM_STRING),
                (AT_COMP_DIR, FORM_STRING),
                (AT_LOW_PC, FORM_ADDR),
                (AT_HIGH_PC, FORM_DATA4),
                (AT_STMT_LIST, FORM_SEC_OFFSET),
            ],
        );
        self.definition(
            Abbrev::Base,
            TAG_BASE_TYPE,
            false,
            &[
                (AT_NAME, FORM_STRING),
                (AT_BYTE_SIZE, FORM_DATA1),
                (AT_ENCODING, FORM_DATA1),
            ],
        );
        self.definition(
            Abbrev::Pointer,
            TAG_POINTER_TYPE,
            false,
            &[(AT_BYTE_SIZE, FORM_DATA1), (AT_TYPE, FORM_REF4)],
        );
        self.definition(
            Abbrev::Class,
            TAG_CLASS_TYPE,
            true,
            &[(AT_NAME, FORM_STRING), (AT_BYTE_SIZE, FORM_UDATA)],
        );
        self.definition(
            Abbrev::Member,
            TAG_MEMBER,
            false,
            &[
                (AT_NAME, FORM_STRING),
                (AT_TYPE, FORM_REF4),
                (AT_DATA_MEMBER_LOCATION, FORM_UDATA),
            ],
        );
        self.definition(
            Abbrev::Inheritance,
            TAG_INHERITANCE,
            false,
            &[(AT_TYPE, FORM_REF4), (AT_DATA_MEMBER_LOCATION, FORM_UDATA)],
        );
        let mut function = vec![
            (AT_NAME, FORM_STRING),
            (AT_LOW_PC, FORM_ADDR),
            (AT_HIGH_PC, FORM_DATA4),
            (AT_FRAME_BASE, FORM_EXPRLOC),
            (AT_DECL_FILE, FORM_UDATA),
            (AT_DECL_LINE, FORM_UDATA),
            (AT_EXTERNAL, FORM_FLAG),
        ];
        self.definition(Abbrev::VoidFunction, TAG_SUBPROGRAM, true, &function);
        function.push((AT_TYPE, FORM_REF4));
        self.definition(Abbrev::Function, TAG_SUBPROGRAM, true, &function);
        self.definition(Abbrev::Wrapper, TAG_SUBPROGRAM, false, &function);
        self.definition(
            Abbrev::EmptyClass,
            TAG_CLASS_TYPE,
            false,
            &[(AT_NAME, FORM_STRING), (AT_BYTE_SIZE, FORM_UDATA)],
        );
        let mut variable = vec![
            (AT_NAME, FORM_STRING),
            (AT_TYPE, FORM_REF4),
            (AT_DECL_LINE, FORM_UDATA),
            (AT_LOCATION, FORM_EXPRLOC),
        ];
        self.definition(Abbrev::Variable, TAG_VARIABLE, false, &variable);
        self.definition(Abbrev::Parameter, TAG_FORMAL_PARAMETER, false, &variable);
        variable.push((AT_ARTIFICIAL, FORM_FLAG_PRESENT));
        self.definition(Abbrev::Receiver, TAG_FORMAL_PARAMETER, false, &variable);
        self.byte(0); // end abbreviations
    }
}

pub(super) fn source_path(source: &Path) -> (String, String) {
    let absolute = std::path::absolute(source).unwrap_or_else(|_| source.to_path_buf());
    let directory = absolute.parent().unwrap_or(Path::new("."));
    let name = absolute.file_name().map(Path::new).unwrap_or(source);
    (
        directory.to_string_lossy().into_owned(),
        name.to_string_lossy().into_owned(),
    )
}

/// GAS string literal: escape bytes so quotes, backslashes and unusual paths
/// cannot become assembly directives. Octal escapes have exactly three digits.
pub(super) fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for byte in text.bytes() {
        match byte {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            32..=126 => out.push(char::from(byte)),
            _ => out.push_str(&format!("\\{byte:03o}")),
        }
    }
    out.push('"');
    out
}
