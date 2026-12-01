//! ptrace-backed debuggee, Linux x86-64 only. **Owner: Rahik (P4.7).**
//! Agent context §6; Brand ch. 3, 5, 8, 10.
//!
//! - Launch: `fork`; child: `personality(ADDR_NO_RANDOMIZE)`,
//!   `ptrace(PTRACE_TRACEME)`, `dup2` stdout/stderr to [`LaunchOptions`]
//!   targets (and stdin from a file if given), `execv`. Parent: `waitpid` for
//!   the post-exec SIGTRAP.
//! - Memory: `PTRACE_PEEKDATA`/`POKEDATA` word-wise (or `/proc/pid/mem`).
//! - Debug registers: `PTRACE_PEEKUSER`/`POKEUSER` at
//!   `offsetof(struct user, u_debugreg) + 8 * i`.
//! - `wait`: classify SIGTRAP via `PTRACE_GETSIGINFO` (`si_code`), see
//!   [`super::StopReason`].
//!
//! Done when: on the course host, launch-and-continue of a fixture reports
//! `Exited(code)` matching a plain run, and an `int3` at `main` stops with
//! `SoftwareBreak` at pc = addr + 1.

use std::path::PathBuf;

use super::{Launcher, Memory, Process, Regs, StopReason};
use crate::error::Result;
use crate::model::Addr;

#[derive(Clone, Debug)]
pub struct LaunchOptions {
    pub program: PathBuf,
    pub args: Vec<String>,
    /// Where the debuggee's stdout/stderr go (D5); `None` = `/dev/null`.
    pub output: Option<PathBuf>,
    pub stdin: Option<PathBuf>,
}

pub struct LiveLauncher(pub LaunchOptions);

pub struct LiveProcess {
    pid: libc::pid_t,
}

impl Launcher for LiveLauncher {
    type Proc = LiveProcess;
    fn launch(&mut self) -> Result<LiveProcess> {
        todo!("P4.7: fork/personality/TRACEME/dup2/execv/waitpid")
    }
}

impl Memory for LiveProcess {
    fn read(&mut self, addr: Addr, buf: &mut [u8]) -> Result<()> {
        todo!("P4.7: PEEKDATA")
    }
}

impl Process for LiveProcess {
    fn write(&mut self, addr: Addr, bytes: &[u8]) -> Result<()> {
        todo!("P4.7: POKEDATA (read-modify-write partial words)")
    }
    fn regs(&mut self) -> Result<Regs> {
        todo!("P4.7: PTRACE_GETREGS → Regs")
    }
    fn set_regs(&mut self, regs: &Regs) -> Result<()> {
        todo!("P4.7: PTRACE_SETREGS")
    }
    fn debug_reg(&mut self, i: usize) -> Result<u64> {
        todo!("P4.7: PEEKUSER u_debugreg")
    }
    fn set_debug_reg(&mut self, i: usize, value: u64) -> Result<()> {
        todo!("P4.7: POKEUSER u_debugreg")
    }
    fn cont(&mut self) -> Result<()> {
        todo!("P4.7: PTRACE_CONT")
    }
    fn single_step(&mut self) -> Result<()> {
        todo!("P4.7: PTRACE_SINGLESTEP")
    }
    fn wait(&mut self) -> Result<StopReason> {
        todo!("P4.7: waitpid + GETSIGINFO classification")
    }
}
