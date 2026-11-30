//! The spec's example transcript (P4 spec p. 2–3), built from events by hand.
//! Owner: Sarthak (P4.12b). Un-ignore once `transcript::render` is written;
//! it must then pass byte for byte.

use lo_debugger::transcript::{render_all, Event, FrameLine};

const GOLDEN: &str = "\
Breakpoint 1 at test_18.lo:19 (main)
Hit breakpoint 1: test_18.lo:19
#0   main () at test_18.lo:19
c = null
Stopped: test_18.lo:20
c = circle@<heap> (radius = 4)
Debuggee exited with code 48
";

#[test]
#[ignore = "P4.12b: transcript::render not written yet"]
fn spec_example_matches_golden() {
    let file = || "test_18.lo".to_string();
    let events = vec![
        Event::BreakpointSet {
            number: 1,
            file: file(),
            line: 19,
            function: "main".into(),
        },
        Event::BreakpointHit {
            number: 1,
            file: file(),
            line: 19,
        },
        Event::Backtrace(vec![FrameLine {
            level: 0,
            function: "main".into(),
            args: vec![],
            file: file(),
            line: 19,
        }]),
        Event::Value {
            expr: "c".into(),
            value: "null".into(),
        },
        Event::Stopped {
            file: file(),
            line: 20,
        },
        Event::Value {
            expr: "c".into(),
            value: "circle@<heap> (radius = 4)".into(),
        },
        Event::Exited { code: 48 },
    ];
    assert_eq!(render_all(&events), GOLDEN);
}
