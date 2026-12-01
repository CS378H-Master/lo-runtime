//! Scripted in-memory debuggee for macOS tests. **Owner: Rahik (P4.7).**
//!
//! Memory, registers and debug registers are plain storage, so the renderer
//! and evaluator can be unit-tested now: map a few regions, write an object
//! image, point a type at it. Execution is scripted: `cont`/`single_step`
//! record the request and `wait` pops the next queued [`MockStop`], applying
//! its register changes. It does not interpret instructions.

use std::collections::VecDeque;

use super::{Launcher, Memory, Process, Regs, StopReason};
use crate::error::{Error, Result};
use crate::model::Addr;

/// One scripted stop: the reason `wait` returns, plus the registers at it.
#[derive(Clone, Debug)]
pub struct MockStop {
    pub reason: StopReason,
    pub regs: Regs,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resume {
    Cont,
    Step,
}

#[derive(Clone, Debug, Default)]
pub struct MockProcess {
    regions: Vec<(Addr, Vec<u8>)>,
    pub regs: Regs,
    pub debug_regs: [u64; 8],
    pub stops: VecDeque<MockStop>,
    /// Every resume request, in order, for assertions.
    pub resumes: Vec<Resume>,
}

impl MockProcess {
    pub fn new() -> Self {
        Self::default()
    }

    /// Map `bytes` at `addr`. Regions must not overlap.
    pub fn map(&mut self, addr: Addr, bytes: Vec<u8>) {
        self.regions.push((addr, bytes));
    }

    /// Map `len` zero bytes at `addr`.
    pub fn map_zeroed(&mut self, addr: Addr, len: usize) {
        self.map(addr, vec![0; len]);
    }

    fn region(&mut self, addr: Addr, len: usize) -> Result<&mut [u8]> {
        for (base, bytes) in &mut self.regions {
            let end = *base + bytes.len() as u64;
            if *base <= addr && addr + len as u64 <= end {
                let start = (addr - *base) as usize;
                return Ok(&mut bytes[start..start + len]);
            }
        }
        Err(Error::Process(format!(
            "mock: unmapped access of {len} bytes at {addr:#x}"
        )))
    }
}

impl Memory for MockProcess {
    fn read(&mut self, addr: Addr, buf: &mut [u8]) -> Result<()> {
        buf.copy_from_slice(self.region(addr, buf.len())?);
        Ok(())
    }
}

impl Process for MockProcess {
    fn write(&mut self, addr: Addr, bytes: &[u8]) -> Result<()> {
        self.region(addr, bytes.len())?.copy_from_slice(bytes);
        Ok(())
    }

    fn regs(&mut self) -> Result<Regs> {
        Ok(self.regs)
    }

    fn set_regs(&mut self, regs: &Regs) -> Result<()> {
        self.regs = *regs;
        Ok(())
    }

    fn debug_reg(&mut self, i: usize) -> Result<u64> {
        self.debug_regs
            .get(i)
            .copied()
            .ok_or_else(|| Error::Process(format!("mock: no debug register {i}")))
    }

    fn set_debug_reg(&mut self, i: usize, value: u64) -> Result<()> {
        let slot = self
            .debug_regs
            .get_mut(i)
            .ok_or_else(|| Error::Process(format!("mock: no debug register {i}")))?;
        *slot = value;
        Ok(())
    }

    fn cont(&mut self) -> Result<()> {
        self.resumes.push(Resume::Cont);
        Ok(())
    }

    fn single_step(&mut self) -> Result<()> {
        self.resumes.push(Resume::Step);
        Ok(())
    }

    fn wait(&mut self) -> Result<StopReason> {
        let stop = self
            .stops
            .pop_front()
            .ok_or_else(|| Error::Process("mock: no scripted stop left".into()))?;
        self.regs = stop.regs;
        Ok(stop.reason)
    }
}

/// Hands out clones of a prepared [`MockProcess`] on each `run`.
pub struct MockLauncher(pub MockProcess);

impl Launcher for MockLauncher {
    type Proc = MockProcess;
    fn launch(&mut self) -> Result<MockProcess> {
        Ok(self.0.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_round_trips_and_rejects_unmapped() {
        let mut p = MockProcess::new();
        p.map_zeroed(0x1000, 16);
        p.write(0x1004, &(-7i32).to_le_bytes()).unwrap();
        assert_eq!(p.read_i32(0x1004).unwrap(), -7);
        assert!(p.read_u64(0x100c).is_err());
    }

    #[test]
    fn wait_applies_scripted_regs() {
        let mut p = MockProcess::new();
        let regs = Regs {
            rip: 0x401000,
            ..Regs::default()
        };
        p.stops.push_back(MockStop {
            reason: StopReason::SoftwareBreak,
            regs,
        });
        p.cont().unwrap();
        assert_eq!(p.wait().unwrap(), StopReason::SoftwareBreak);
        assert_eq!(p.regs().unwrap().rip, 0x401000);
        assert_eq!(p.resumes, vec![Resume::Cont]);
    }
}
