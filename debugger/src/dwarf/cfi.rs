//! `.eh_frame` CIE/FDE parsing and CFA-rule evaluation.
//! **Owner: Sarthak (P4.8d).** LO ref §9.6; Brand ch. 15.
//!
//! LO functions use the three-state program from §9.6 (CFA = rsp+8 at
//! entry; rsp+16 after `push rbp`; rbp+16 after `mov rbp, rsp`; no
//! epilogue CFI). The Rust runtime's and libc's FDEs use more of the
//! instruction set (`def_cfa_offset` after each push, possibly
//! `remember_state`/`restore_state`, `advance_loc1/2/4`), so implement the
//! general `DW_CFA_*` interpreter, not only the LO subset. Run
//! `readelf --debug-dump=frames` on a fixture first to size it.
//!
//! `.eh_frame` specifics vs `.debug_frame`: CIE id 0, CIE pointer is
//! relative to the field's own position, augmentation string (`zR`, `zPLR`)
//! with pointer encodings (`DW_EH_PE_pcrel | sdata4` is the usual one; the
//! pc-relative base is the section's load address + offset, hence
//! `section_addr`). Do not depend on `.eh_frame_hdr`; a linear scan is fine.
//!
//! Done when: for every LO function in a fixture, `unwind_row` at entry,
//! after `push rbp`, and in the body gives the §9.6 rules, and for a runtime
//! function it matches `readelf --debug-dump=frames-interp`.

use crate::error::Result;
use crate::model::{Addr, UnwindRow};

#[derive(Debug, Default)]
pub struct Cfi {
    // Sarthak's choice: parsed CIEs and FDEs (pc range + instruction bytes).
}

impl Cfi {
    /// `section_addr` is `.eh_frame`'s `sh_addr`, the base for pc-relative
    /// pointer encodings.
    pub fn parse(data: &[u8], section_addr: Addr) -> Result<Self> {
        todo!("P4.8d: CIE/FDE parse")
    }

    /// Execute the covering FDE's CIE initial instructions plus its own
    /// instructions up to `pc`. `Ok(None)` when no FDE covers `pc`.
    pub fn unwind_row(&self, pc: Addr) -> Result<Option<UnwindRow>> {
        todo!("P4.8d: run DW_CFA_* to pc")
    }
}
