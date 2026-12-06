//! Source information erased by semantic IR (`Ref` alone cannot name a class).
//! Built only under `-g`, before the typed AST is dropped; register IDs survive
//! root insertion and allocation. Byte locations are assigned later by Frame.

use std::collections::HashMap;

use crate::ast::Type;
use crate::layout::{class_layout, ClassLayout, Target};
use crate::symbols;
use crate::type_checker::{ClassTable, TypedConstructor, TypedMethodBody, TypedProgram, TypedVar};

use super::{FunctionIr, ProgramIr, SymbolId, VirtualRegId};

pub struct DebugInfo {
    pub classes: Vec<DebugClass>,
    pub functions: Vec<DebugFunction>,
}

pub struct DebugClass {
    pub name: String,
    pub parent: Option<String>,
    pub layout: ClassLayout,
}

pub struct DebugFunction {
    pub symbol: SymbolId,
    pub name: String,
    pub return_type: Type,
    pub decl_line: u32,
    /// Receiver first, then formals, then locals, all in declaration order.
    pub variables: Vec<DebugVariable>,
}

pub struct DebugVariable {
    pub declaration: TypedVar,
    pub register: VirtualRegId,
    pub parameter: bool,
    pub artificial: bool,
}

impl DebugInfo {
    pub fn new(
        typed: &TypedProgram,
        classes: &ClassTable,
        ir: &ProgramIr,
        target: Target,
    ) -> Result<Self, String> {
        let functions: HashMap<_, _> = ir.functions.iter().map(|f| (f.symbol, f)).collect();
        let mut info = Self {
            classes: vec![],
            functions: vec![],
        };
        for class in &typed.classes {
            let class_name = &class.class_name;
            info.classes.push(DebugClass {
                name: class_name.clone(),
                parent: class.extends.clone(),
                layout: class_layout(target, classes, class_name),
            });
            for ctor in &class.constructors {
                let (formals, locals, line) = match ctor {
                    TypedConstructor::Explicit {
                        formals,
                        locals,
                        line,
                        ..
                    } => (formals.as_slice(), locals.as_slice(), *line),
                    // The class declaration is the source of an implicit ctor;
                    // FunctionIr::decl_line remains 0 (no executable source rows).
                    TypedConstructor::Implicit { fields } => {
                        (fields.as_slice(), &[][..], class.line)
                    }
                };
                info.functions.push(DebugFunction::new(
                    ir,
                    &functions,
                    &symbols::constructor(class_name, formals.len()),
                    class_name,
                    class_name,
                    &Type::Void,
                    line,
                    formals,
                    locals,
                )?);
            }
            for method in &class.methods {
                let locals = match &method.body {
                    TypedMethodBody::UserDefined { locals, .. } => locals.as_slice(),
                    TypedMethodBody::Io(_) | TypedMethodBody::ReflectQuery => &[],
                };
                info.functions.push(DebugFunction::new(
                    ir,
                    &functions,
                    &symbols::method(class_name, &method.method_name),
                    class_name,
                    &method.method_name,
                    &method.return_type,
                    method.line,
                    &method.formals,
                    locals,
                )?);
            }
        }
        // lo_entry has no source-level DIE. The native emitter describes the
        // C main wrapper separately, because it is not a FunctionIr.
        Ok(info)
    }
}

impl DebugFunction {
    #[allow(clippy::too_many_arguments)]
    fn new(
        ir: &ProgramIr,
        functions: &HashMap<SymbolId, &FunctionIr>,
        link_name: &str,
        class: &str,
        name: &str,
        return_type: &Type,
        decl_line: u32,
        formals: &[TypedVar],
        locals: &[TypedVar],
    ) -> Result<Self, String> {
        let symbol = ir
            .find_symbol(link_name)
            .ok_or_else(|| format!("debug: missing {link_name}"))?;
        let function = functions
            .get(&symbol)
            .ok_or_else(|| format!("debug: no body for {link_name}"))?;
        let mut variables = vec![];
        let mut add = |declaration: TypedVar, parameter, artificial| -> Result<(), String> {
            // LO's flat scope gives each named source variable one unique IR
            // register. Look it up rather than assume a register numbering scheme.
            let register = function
                .register_names
                .iter()
                .position(|n| n.as_deref() == Some(declaration.name.as_str()))
                .ok_or_else(|| format!("debug: missing {link_name}.{}", declaration.name))?;
            variables.push(DebugVariable {
                declaration,
                register: VirtualRegId(register),
                parameter,
                artificial,
            });
            Ok(())
        };
        add(
            TypedVar {
                name: "this".into(),
                ty: Type::Class(class.into()),
                line: decl_line,
            },
            true,
            true,
        )?;
        for formal in formals {
            add(formal.clone(), true, false)?;
        }
        for local in locals {
            add(local.clone(), false, false)?;
        }
        Ok(Self {
            symbol,
            name: name.into(),
            return_type: return_type.clone(),
            decl_line,
            variables,
        })
    }
}
