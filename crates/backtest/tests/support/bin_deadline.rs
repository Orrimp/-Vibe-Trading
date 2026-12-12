//! bug-log #258 — the deadline the 11 spawns of a `CARGO_BIN_EXE_` binary in the `backtest`
//! and `reports` test targets that had none wait under (the sites #258 names);
//! `param_sweep_bin_axis_guard.rs` keeps #238's own 300 s `RUN_DEADLINE`. It does not cover
//! their other spawns (`cargo`, `git`, `python3`, a binary a test builds itself), which still
//! wait with no deadline (a sibling of #258). Not a test target: cargo autodiscovers only
//! `tests/*.rs` and `tests/*/main.rs`. Included three ways:
//! - `support/sandbox.rs` nests it, so `run_serialised` and the files that include `sandbox.rs`
//!   reach it as `sandbox::bin_deadline`;
//! - `#[path = "support/bin_deadline.rs"] mod bin_deadline;` (`determinism.rs`,
//!   `multi_pair_determinism.rs`, `reproducibility_sample_figure.rs`,
//!   `yahoo_report_helper_shape.rs`, `bin_deadline_kills_a_hung_child.rs`). In the two
//!   determinism targets `t229_every_spawn_takes_cargos_binary_or_a_builders` admits exactly
//!   that pair and reads this file as a third, so a spawn written here is a site it sees;
//! - `crates/reports/tests/reconciliation_mismatch.rs`, through
//!   `#[path = "../../backtest/tests/support/bin_deadline.rs"]` (the cross-crate mount
//!   `crates/audit/tests/open_positions_at.rs` already uses).
//!
//! `bin_deadline_kills_a_hung_child.rs` pins it (D1, D2) and counts the waits in these targets
//! that do not go through it (D3, whose doc gives its limit). One hang is named at its own test
//! after `BIN_DEADLINE`; a hang in every such spawn outlasts the CI step's ceiling first and is
//! named at the step only. It never names a program: it runs the command it is handed.
//! Precedents for the shape: `param_sweep_bin_axis_guard.rs`'s `run` (#238),
//! `ui/tests/bidi_paragraph_separators.rs`'s `run_child`,
//! `ui/tests/session_log_replays_66_a4.rs`'s `run_boot_child` (#259).

#![allow(dead_code)] // each including target uses a subset

use std::fs::File;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// A spawned bin still running after this is hung, not slow: the deadline turns a hang into a
/// named failure and measures no speed (bug-log #251's lesson). Derived, not measured off a
/// subject (#161). The slowest spawn it covers is `research_bin_report_paths`'s WS1
/// (`param_robustness_sweep`, CPU-bound on rayon): 88.4 s and 91.0 s alone on the dev box, 10
/// performance and 4 efficiency cores (bug-log #227). windows-latest has 4 vCPUs (2 cores with
/// SMT), each slower per thread; if WS1's work scales with cores it could take about 9x as long
/// there, about 830 s. That is an estimate, not a bound: nothing has timed WS1 on CI (#227's CI
/// cost read is pending). 1800 s is twice it, rounded up to 10 minutes. One hang then costs its
/// test 30 minutes, inside the workspace step's 150-minute ceiling (ADR-0102 D8; that step took
/// 69.4 minutes on windows-latest from a cold cache).
pub const BIN_DEADLINE: Duration = Duration::from_secs(1800);

/// How often the wait looks.
const POLL: Duration = Duration::from_millis(20);

/// How much of a refused child's stderr the refusal quotes: its last bytes, each line prefixed
/// with `  | `, so a line the child logged (`error: …`, `test … FAILED`) cannot match
/// `scripts/ci_run_annotated.sh`'s anchored matchers and spend the step's annotation budget.
pub const STDERR_TAIL: usize = 4096;

fn read(p: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(p).map_err(|e| format!("bug-log #258: read {}: {e}", p.display()))
}

fn quoted_tail(bytes: &[u8]) -> String {
    let tail = &bytes[bytes.len().saturating_sub(STDERR_TAIL)..];
    String::from_utf8_lossy(tail)
        .lines()
        .map(|l| format!("  | {l}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// [`output_within`], with the refusal returned rather than raised, for a caller that must
/// release a lock first (`sandbox::run_serialised`).
///
/// Like `Command::output`: stdin is null, stdout and stderr come back whole, the exit status is
/// passed through. Unlike it, both streams go to files in a private tempdir, so a chatty child
/// cannot block on a full pipe while this polls. Any stdio the caller set is replaced, and is
/// left at null afterwards: that drops this side's copies of the two files, so the tempdir can
/// be removed on Windows too. No caller reuses its `Command` after the wait.
///
/// # Errors
/// When the command cannot be spawned or a log cannot be made or read; and when the child is
/// still running at `deadline`, after it has been killed and reaped. That refusal's first line
/// names the command, the deadline, the time waited and how the kill and the reap went (it is
/// the line `ci_run_annotated.sh` pairs with `panicked at`); the lines after it quote the last
/// `STDERR_TAIL` bytes of the child's stderr, each prefixed with `  | `. When the child cannot
/// be polled it is killed and reaped the same way, and the first line says `could not be
/// polled` and gives the error instead: a poll that fails is not a timeout.
pub fn try_output_within(cmd: &mut Command, deadline: Duration) -> Result<Output, String> {
    let logs =
        tempfile::tempdir().map_err(|e| format!("bug-log #258: a log dir for {cmd:?}: {e}"))?;
    let (out_p, err_p) = (logs.path().join("stdout"), logs.path().join("stderr"));
    let create = |p: &Path| {
        File::create(p).map_err(|e| format!("bug-log #258: create {}: {e}", p.display()))
    };
    cmd.stdin(Stdio::null())
        .stdout(create(&out_p)?)
        .stderr(create(&err_p)?);
    let spawned = cmd.spawn();
    cmd.stdout(Stdio::null()).stderr(Stdio::null());
    let mut child = spawned.map_err(|e| format!("bug-log #258: spawn {cmd:?}: {e}"))?;
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < deadline => std::thread::sleep(POLL),
            waited => {
                let killed = child.kill();
                let reaped = child.wait();
                if let Err(e) = &waited {
                    return Err(format!(
                        "bug-log #258: {cmd:?} could not be polled: {e}; killed ({killed:?}) and \
                         reaped ({reaped:?}); the last {STDERR_TAIL} bytes of its stderr, each \
                         line prefixed \"  | \":\n{}",
                        quoted_tail(&read(&err_p).unwrap_or_default())
                    ));
                }
                return Err(format!(
                    "bug-log #258: {cmd:?} did not exit within its deadline of {deadline:?} \
                     ({waited:?} after {:?}); killed ({killed:?}) and reaped ({reaped:?}); the \
                     last {STDERR_TAIL} bytes of its stderr, each line prefixed \"  | \":\n{}",
                    started.elapsed(),
                    quoted_tail(&read(&err_p).unwrap_or_default())
                ));
            }
        }
    };
    Ok(Output {
        status,
        stdout: read(&out_p)?,
        stderr: read(&err_p)?,
    })
}

/// `cmd.output()` with a deadline (bug-log #258); see [`try_output_within`]. It panics where it
/// was called (`#[track_caller]`), so the `panicked at` line a CI annotation carries is the
/// spawn site, not this file.
#[track_caller]
pub fn output_within(cmd: &mut Command, deadline: Duration) -> Output {
    match try_output_within(cmd, deadline) {
        Ok(out) => out,
        Err(e) => panic!("{e}"),
    }
}
