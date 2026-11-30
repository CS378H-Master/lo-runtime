//! Spill-everything "allocator": every virtual register lives in its own stack slot.
//!
//! It produces the same `ProgramAllocation` as linear scan, so code generation does
//! not know which producer ran. It is the reference for debugging: a native
//! divergence that disappears under spill-everything points at the allocator, not
//! at instruction selection.

use std::collections::HashMap;

use crate::ir::{CheckedIr, FunctionIr, VirtualRegId};

use super::{FunctionAllocation, PhysicalLocation, ProgramAllocation, SpillSlotId};

/// Every value gets a spill slot, except references with permanent debug root
/// homes. Without root homes, register `n` gets spill slot `n` as before.
/// No physical registers are used, so none need preserving.
pub fn spill_everything(function: &FunctionIr) -> FunctionAllocation {
    let count = function.register_types.len();
    let mut spill_slot_count = 0;
    let register_locations = (0..count)
        .map(|n| {
            let register = VirtualRegId(n);
            let location = match function.debug_root_homes.get(&register) {
                Some(&slot) => PhysicalLocation::Root(slot),
                None => {
                    let slot = SpillSlotId(spill_slot_count);
                    spill_slot_count += 1;
                    PhysicalLocation::Spill(slot)
                }
            };
            (register, location)
        })
        .collect();
    FunctionAllocation {
        register_locations,
        spill_slot_count,
        used_callee_saved_registers: vec![],
    }
}

pub fn spill_everything_program(ir: &CheckedIr) -> ProgramAllocation {
    let function_allocations: HashMap<_, _> = ir
        .program()
        .functions
        .iter()
        .map(|function| (function.symbol, spill_everything(function)))
        .collect();
    ProgramAllocation {
        function_allocations,
    }
}
