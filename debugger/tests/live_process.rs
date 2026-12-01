//! Live ptrace tests (P4.7). Linux x86-64 only. They run in CI and on the
//! course host. They use system binaries (`/bin/true`, `/bin/sh`), so they
//! need no LO compiler or `-g` fixture.
//!
//! Tests that need real debug-register hardware are `#[ignore]`d. Run them
//! on the course host with `cargo test --test live_process -- --ignored`.

#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use std::path::PathBuf;

use lo_debugger::process::live::{LaunchOptions, LiveLauncher, LiveProcess};
use lo_debugger::process::{Launcher, Memory, Process, StopReason};

fn launch(program: &str, args: &[&str]) -> LiveProcess {
    launch_with(program, args, None, None)
}

fn launch_with(
    program: &str,
    args: &[&str],
    output: Option<PathBuf>,
    stdin: Option<PathBuf>,
) -> LiveProcess {
    LiveLauncher(LaunchOptions {
        program: program.into(),
        args: args.iter().map(|a| a.to_string()).collect(),
        output,
        stdin,
    })
    .launch()
    .expect("launch")
}

fn sh(script: &str) -> LiveProcess {
    launch("/bin/sh", &["-c", script])
}

fn temp_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("lo-debugger-{}-{name}", std::process::id()))
}

fn run_to_end(p: &mut LiveProcess) -> StopReason {
    p.cont().unwrap();
    p.wait().unwrap()
}

#[test]
fn exit_code_is_reported() {
    let mut p = sh("exit 7");
    assert_eq!(run_to_end(&mut p), StopReason::Exited(7));
    // Nothing may touch the pid once it has been reaped.
    assert!(p.regs().is_err());
}

#[test]
fn initial_stack_holds_argc_and_argv() {
    let mut p = launch("/bin/true", &["a", "b"]);
    let rsp = p.regs().unwrap().rsp;
    assert_eq!(p.read_u64(rsp).unwrap(), 3, "argc");
    let argv0 = p.read_u64(rsp + 8).unwrap();
    let mut buf = [0u8; 10];
    p.read(argv0, &mut buf).unwrap();
    assert_eq!(&buf, b"/bin/true\0");
    assert_eq!(run_to_end(&mut p), StopReason::Exited(0));
}

#[test]
fn unaligned_write_round_trips() {
    let mut p = launch("/bin/true", &[]);
    // Scratch space below the initial stack pointer is mapped and unused.
    let at = p.regs().unwrap().rsp - 64 + 3;
    let data: Vec<u8> = (1..=13).collect();
    p.write(at, &data).unwrap();
    let mut back = vec![0u8; data.len()];
    p.read(at, &mut back).unwrap();
    assert_eq!(back, data);
}

#[test]
fn launch_survives_denied_personality() {
    const CHILD: &str = "LO_TEST_DENY_PERSONALITY";
    if std::env::var_os(CHILD).is_none() {
        // Restrict only a subprocess, never the shared test runner.
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "launch_survives_denied_personality",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    // Reproduce a sandbox in which personality returns
    // EPERM, but tracing and exec are still allowed. seccomp_data.nr is first.
    let filter = [
        libc::sock_filter {
            code: (libc::BPF_LD | libc::BPF_W | libc::BPF_ABS) as u16,
            jt: 0,
            jf: 0,
            k: 0,
        },
        libc::sock_filter {
            code: (libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K) as u16,
            jt: 0,
            jf: 1,
            k: libc::SYS_personality as u32,
        },
        libc::sock_filter {
            code: (libc::BPF_RET | libc::BPF_K) as u16,
            jt: 0,
            jf: 0,
            k: libc::SECCOMP_RET_ERRNO | libc::EPERM as u32,
        },
        libc::sock_filter {
            code: (libc::BPF_RET | libc::BPF_K) as u16,
            jt: 0,
            jf: 0,
            k: libc::SECCOMP_RET_ALLOW,
        },
    ];
    let program = libc::sock_fprog {
        len: filter.len() as u16,
        filter: filter.as_ptr().cast_mut(),
    };
    // SAFETY: the filter is valid for the duration of prctl, which copies it.
    unsafe {
        assert_eq!(libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0), 0);
        assert_eq!(
            libc::prctl(libc::PR_SET_SECCOMP, libc::SECCOMP_MODE_FILTER, &program),
            0
        );
        assert_eq!(
            libc::personality(libc::ADDR_NO_RANDOMIZE as libc::c_ulong),
            -1
        );
        assert_eq!(*libc::__errno_location(), libc::EPERM);
    }
    let mut process = launch("/bin/true", &[]);
    assert_eq!(run_to_end(&mut process), StopReason::Exited(0));
}

#[test]
fn int3_stops_one_past_and_resumes() {
    let mut p = launch("/bin/true", &[]);
    let mut regs = p.regs().unwrap();
    let pc = regs.rip;
    let original = p.read_u8(pc).unwrap();
    p.write(pc, &[0xcc]).unwrap();

    assert_eq!(run_to_end(&mut p), StopReason::SoftwareBreak);
    assert_eq!(p.regs().unwrap().rip, pc + 1);

    // Restore the byte and rewind, the way the engine steps over a breakpoint.
    p.write(pc, &[original]).unwrap();
    regs = p.regs().unwrap();
    regs.rip = pc;
    p.set_regs(&regs).unwrap();
    assert_eq!(run_to_end(&mut p), StopReason::Exited(0));
}

#[test]
fn single_step_advances_pc() {
    let mut p = launch("/bin/true", &[]);
    let before = p.regs().unwrap().rip;
    p.single_step().unwrap();
    assert_eq!(p.wait().unwrap(), StopReason::SingleStep);
    assert_ne!(p.regs().unwrap().rip, before);
}

#[test]
fn output_goes_to_the_redirect_file() {
    let out = temp_path("out");
    let mut p = launch_with(
        "/bin/sh",
        &["-c", "echo hi; echo err >&2"],
        Some(out.clone()),
        None,
    );
    assert_eq!(run_to_end(&mut p), StopReason::Exited(0));
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "hi\nerr\n");
    let _ = std::fs::remove_file(out);
}

#[test]
fn stdin_comes_from_the_given_file() {
    let input = temp_path("in");
    std::fs::write(&input, "5\n").unwrap();
    let mut p = launch_with(
        "/bin/sh",
        &["-c", "read x; exit $x"],
        None,
        Some(input.clone()),
    );
    assert_eq!(run_to_end(&mut p), StopReason::Exited(5));
    let _ = std::fs::remove_file(input);
}

#[test]
fn exec_failure_is_an_error() {
    let err = LiveLauncher(LaunchOptions {
        program: "/nonexistent/lo-program".into(),
        args: vec![],
        output: None,
        stdin: None,
    })
    .launch()
    .err()
    .expect("launching a missing program must fail");
    assert!(err.to_string().contains("exec"), "{err}");
}

#[test]
fn stdin_is_inherited_without_reopening_it() {
    const CHILD: &str = "LO_TEST_INHERITED_STDIN";
    if let Some(mode) = std::env::var_os(CHILD) {
        let input = (mode == "explicit").then(|| PathBuf::from("/dev/stdin"));
        let mut p = launch_with("/bin/sh", &["-c", "read n; exit \"$n\""], None, input);
        assert_eq!(run_to_end(&mut p), StopReason::Exited(21));
        return;
    }
    for mode in ["default", "explicit"] {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "stdin_is_inherited_without_reopening_it",
                "--nocapture",
            ])
            .env(CHILD, mode)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(b"21\n").unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn signal_is_reported_then_delivered() {
    let mut p = sh("kill -SEGV $$");
    assert_eq!(run_to_end(&mut p), StopReason::Signal(libc::SIGSEGV));
    assert_eq!(run_to_end(&mut p), StopReason::Signaled(libc::SIGSEGV));
}

#[test]
fn dropping_kills_the_debuggee() {
    let p = sh("sleep 100");
    let pid = p.pid();
    drop(p);
    // SAFETY: signal 0 only checks whether the pid exists.
    let alive = unsafe { libc::kill(pid, 0) } == 0;
    assert!(!alive);
}

#[test]
fn debug_registers_round_trip() {
    let mut p = launch("/bin/true", &[]);
    let addr = p.regs().unwrap().rsp & !7;
    p.set_debug_reg(0, addr).unwrap();
    assert_eq!(p.debug_reg(0).unwrap(), addr);
    assert!(p.debug_reg(4).is_err(), "dr4 is reserved");
}

#[test]
#[ignore = "needs real debug registers; run on the course host with --ignored"]
fn hardware_breakpoint_reports_its_slot() {
    let mut p = launch("/bin/true", &[]);
    let pc = p.regs().unwrap().rip;
    // dr0 = pc as an execute breakpoint: L0 enable, RW = 00, LEN = 00.
    p.set_debug_reg(0, pc).unwrap();
    p.set_debug_reg(7, 1).unwrap();
    match run_to_end(&mut p) {
        StopReason::HardwareBreak { dr6 } => assert_eq!(dr6 & 0xf, 1, "slot 0"),
        other => panic!("expected a hardware break, got {other:?}"),
    }
    assert_eq!(p.debug_reg(6).unwrap() & 0xf, 0, "wait clears dr6");
    p.set_debug_reg(7, 0).unwrap();
    assert_eq!(run_to_end(&mut p), StopReason::Exited(0));
}
