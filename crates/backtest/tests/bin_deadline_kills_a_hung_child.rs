//! bug-log #258 — pins `support/bin_deadline.rs`, the deadline the 11 spawns of a
//! `CARGO_BIN_EXE_` binary in the `backtest` and `reports` test targets that had none wait
//! under (`param_sweep_bin_axis_guard.rs` keeps #238's own).
//! - D1: a child that exits on its own comes back as `Command::output` gives it: its own exit
//!   status (3), its whole stdout (256 KiB, past any pipe buffer) and its stderr, each stream
//!   holding only its own marker.
//! - D2: a child still running at its deadline is killed and reaped before the helper returns,
//!   no sooner than the deadline and at most `OVERSHOOT` after it; the refusal's first line names
//!   the command, the deadline, the kill and the reap; the lines after it quote at most the last
//!   `STDERR_TAIL` bytes of the child's stderr, each prefixed; the panic points at the spawning
//!   line; the child never reached its own end, and nothing beat after the helper returned (no
//!   orphan).
//! - D3: every file under `backtest/tests/` and `reports/tests/` whose code names
//!   `CARGO_BIN_EXE_`, and `support/sandbox.rs`, waits on a `Command` itself exactly as often as
//!   `BARE_WAITS` declares, so a new `CARGO_BIN_EXE_` spawn in one of those files that waits
//!   with no deadline is red (#190). Its limit is in `BARE_WAITS`'s doc.
//!
//! The child of D1/D2 is this test binary, re-run on its `#[ignore]`d `bin_deadline_child`, which
//! refuses to run unless the parent set `BIN_DEADLINE_CHILD`. Every deadline here is declared
//! (#161). The probes and what each turned red: bug-log #258.
#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "support/bin_deadline.rs"]
mod bin_deadline;

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const CHILD: &str = "bin_deadline_child";
const MODE_ENV: &str = "BIN_DEADLINE_CHILD";
const HEARTBEAT_ENV: &str = "BIN_DEADLINE_HEARTBEAT";
/// D1's deadline: the chatty child exits at once; 120 s only bounds a broken helper.
const EXIT_DEADLINE: Duration = Duration::from_secs(120);
/// D2's deadline: half the 60 s the repo's other re-exec harnesses give a child to start and
/// finish (`bidi_paragraph_separators.rs:570`, `session_log_replays_66_a4.rs:420`), so the
/// child has beaten at least once on a slow runner (D2's precondition).
const HANG_DEADLINE: Duration = Duration::from_secs(30);
/// How far past its deadline D2 lets the helper give up: the kill, the reap, reading the stderr
/// file and formatting the refusal, timed at the panic (the hook records the instant before the
/// default hook prints a backtrace under CI's `RUST_BACKTRACE=1`). Declared, not measured (#161);
/// a helper that waits 3x its deadline overshoots by 60 s.
const OVERSHOOT: Duration = Duration::from_secs(20);
/// The heartbeat child's own end, 4x HANG_DEADLINE: a helper that waits for the child returns
/// only after it, and a broken helper cannot leave a process for longer than this.
const SELF_BOUND: Duration = Duration::from_secs(120);
const SELF_EXIT: &str = "EXITED-ON-ITS-OWN";
const STDOUT_MARK: &str = "BIN-DEADLINE-STDOUT";
const STDERR_MARK: &str = "BIN-DEADLINE-STDERR";
/// What D2's child writes to stderr after `2 * STDERR_TAIL` bytes of `z`: an `error:` line, the
/// shape `ci_run_annotated.sh` would annotate as a build error were it not prefixed.
const HANG_STDERR: &str = "error: BIN-DEADLINE-HANG-STDERR";
/// More than any pipe buffer (64 KiB on macOS, 4 KiB by default on Windows).
const FILLER: usize = 256 * 1024;

/// D3 (bug-log #258, #190). For every `*.rs` under `crates/backtest/tests/` and
/// `crates/reports/tests/` whose code (comment lines skipped) names `CARGO_BIN_EXE_`, plus
/// `support/sandbox.rs` (where `run_serialised` lives), the number of code lines that wait on a
/// `Command` themselves (`.output()`, `.status()`, `.spawn()`), keyed by its path under `crates/`.
/// Exact both ways; an unlisted file must have none. No listed wait spawns a `CARGO_BIN_EXE_`
/// binary: those go through `bin_deadline`. Each is a spawn of something else (`cargo`, `git`,
/// `python3`, a binary the test builds), which waits with no deadline (a sibling of #258), or
/// #238's own deadline loop. A count: a bare wait that replaces a listed one in the same file is
/// not seen. Nor is a wait in a file this does not read: a helper in a file that does not name
/// `CARGO_BIN_EXE_` (other than `sandbox.rs`), taking a `&mut Command` and calling `.output()`
/// on it, waits with no deadline unseen, and so does a `CARGO_BIN_EXE_` spawn handed to it (a
/// declared limit of #258).
const BARE_WAITS: &[(&str, usize)] = &[
    ("backtest/tests/cli_report_paths.rs", 1),           // git
    ("backtest/tests/determinism.rs", 8),                // the builders: cargo, then their build
    ("backtest/tests/param_sweep_bin_axis_guard.rs", 1), // #238's `run`, its own deadline
    ("backtest/tests/reproducibility_sample_figure.rs", 1), // python3
    ("backtest/tests/research_bin_report_paths.rs", 1),  // git
    ("backtest/tests/support/sandbox.rs", 2),            // git, twice
];
const CONDUIT: &str = "backtest/tests/support/sandbox.rs";

type Seen = Arc<Mutex<Option<(String, Instant)>>>;
type Hook = Arc<dyn Fn(&std::panic::PanicHookInfo<'_>) + Send + Sync + 'static>;

fn child_cmd(mode: &str, heartbeat: &Path) -> Command {
    let mut cmd = Command::new(std::env::current_exe().expect("current_exe"));
    cmd.args([
        CHILD,
        "--exact",
        "--ignored",
        "--nocapture",
        "--test-threads",
        "1",
    ])
    .env(MODE_ENV, mode)
    .env(HEARTBEAT_ENV, heartbeat);
    cmd
}

fn beat(path: &std::ffi::OsStr, s: &str) {
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .expect("open heartbeat");
    f.write_all(s.as_bytes()).expect("beat");
}

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
        .map(|e| e.expect("a dir entry").path())
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            rs_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

#[test]
#[ignore = "the child of D1/D2; they run it (bug-log #258)"]
fn bin_deadline_child() {
    let mode = std::env::var(MODE_ENV)
        .unwrap_or_else(|_| panic!("run me through D1/D2: {MODE_ENV} is unset (bug-log #258)"));
    match mode.as_str() {
        "chatty-exit-3" => {
            let mut out = std::io::stdout().lock();
            out.write_all(&vec![b'x'; FILLER]).unwrap();
            writeln!(out, "\n{STDOUT_MARK}").unwrap();
            out.flush().unwrap();
            let mut err = std::io::stderr().lock();
            writeln!(err, "{STDERR_MARK}").unwrap();
            err.flush().unwrap();
            std::process::exit(3);
        }
        "heartbeat" => {
            let path = std::env::var_os(HEARTBEAT_ENV).expect("heartbeat path");
            let mut err = std::io::stderr().lock();
            err.write_all(&vec![b'z'; 2 * bin_deadline::STDERR_TAIL])
                .unwrap();
            writeln!(err, "\n{HANG_STDERR}").unwrap();
            err.flush().unwrap();
            drop(err);
            let started = Instant::now();
            while started.elapsed() < SELF_BOUND {
                beat(&path, ".");
                std::thread::sleep(Duration::from_millis(50));
            }
            beat(&path, SELF_EXIT);
        }
        other => panic!("unknown mode {other:?}"),
    }
}

/// D1.
#[test]
fn d1_a_child_that_exits_comes_back_whole_with_its_own_status() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = bin_deadline::output_within(
        &mut child_cmd("chatty-exit-3", &dir.path().join("heartbeat")),
        EXIT_DEADLINE,
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(3),
        "the child's own exit status, passed through\nstderr:\n{stderr}"
    );
    assert!(
        stdout.contains(&"x".repeat(FILLER)),
        "the whole {FILLER}-byte write: {} bytes came back",
        out.stdout.len()
    );
    assert!(
        stdout.lines().any(|l| l == STDOUT_MARK),
        "the stdout marker on stdout\nstderr:\n{stderr}"
    );
    assert!(
        stderr.lines().any(|l| l == STDERR_MARK),
        "the stderr marker on stderr: {stderr}"
    );
    assert!(
        !stdout.contains(STDERR_MARK) && !stderr.contains(STDOUT_MARK),
        "each stream holds only its own marker"
    );
}

/// D2.
#[test]
fn d2_a_child_past_its_deadline_is_killed_reaped_and_named_at_the_spawning_line() {
    let dir = tempfile::tempdir().expect("tempdir");
    let heartbeat = dir.path().join("heartbeat");
    // The hook records this thread's panic, where and when, then calls whatever hook was
    // installed before it (libtest's or the default); afterwards that hook is put back.
    let me = std::thread::current().id();
    let seen: Seen = Arc::default();
    let previous: Hook = Arc::from(std::panic::take_hook());
    let (hook_seen, chained) = (Arc::clone(&seen), Arc::clone(&previous));
    std::panic::set_hook(Box::new(move |info| {
        if std::thread::current().id() == me
            && let Ok(mut slot) = hook_seen.lock()
        {
            let file = info
                .location()
                .map(|l| l.file().to_string())
                .unwrap_or_default();
            *slot = Some((file, Instant::now()));
        }
        chained(info);
    }));
    let started = Instant::now();
    let caught = std::panic::catch_unwind(|| {
        bin_deadline::output_within(&mut child_cmd("heartbeat", &heartbeat), HANG_DEADLINE)
    });
    let restored = Arc::clone(&previous);
    std::panic::set_hook(Box::new(move |info| restored(info)));
    let payload =
        caught.expect_err("a child alive at its deadline must fail the spawn, not return");
    let msg = payload
        .downcast_ref::<String>()
        .cloned()
        .unwrap_or_default();
    let head = msg.lines().next().unwrap_or_default();
    assert!(
        msg.starts_with("bug-log #258: "),
        "the helper's own refusal: {msg}"
    );
    assert!(
        head.contains(CHILD),
        "its first line names the command: {head}"
    );
    assert!(
        head.contains(&format!("deadline of {HANG_DEADLINE:?}")),
        "its first line names the deadline: {head}"
    );
    assert!(
        msg.lines().any(|l| l == format!("  | {HANG_STDERR}")),
        "it quotes the child's stderr, each line prefixed: {msg}"
    );
    assert!(
        !msg.lines().any(|l| l.starts_with("error")),
        "a quoted line reached the start of a line: {msg}"
    );
    assert!(
        !msg.contains(&"z".repeat(bin_deadline::STDERR_TAIL)),
        "it quoted more than the last {} bytes of stderr",
        bin_deadline::STDERR_TAIL
    );
    let (file, panicked) = seen
        .lock()
        .unwrap()
        .clone()
        .expect("the hook saw the panic");
    let waited = panicked.duration_since(started);
    assert!(
        waited >= HANG_DEADLINE,
        "it gave up after {waited:?}, before its deadline"
    );
    assert_eq!(
        Path::new(&file).file_name().and_then(|n| n.to_str()),
        Some("bin_deadline_kills_a_hung_child.rs"),
        "the panic must point at the spawning line, not the helper: {file}"
    );
    let beats = std::fs::read_to_string(&heartbeat).unwrap_or_default();
    assert!(
        !beats.is_empty(),
        "precondition: the child never beat, so it never ran and this measured nothing (#187)"
    );
    assert!(
        !beats.contains(SELF_EXIT),
        "the child reached its own end: it was waited for, not killed"
    );
    std::thread::sleep(Duration::from_millis(500));
    let later = std::fs::read_to_string(&heartbeat).unwrap_or_default();
    assert_eq!(
        later.len(),
        beats.len(),
        "the child beat after the helper returned: it outlived the helper (an orphan)"
    );
    assert!(
        waited < HANG_DEADLINE + OVERSHOOT,
        "it gave up {waited:?} after the spawn, more than {OVERSHOOT:?} past its deadline"
    );
    assert!(
        head.contains("killed (Ok(()))"),
        "the kill must have succeeded: {head}"
    );
    assert!(
        head.contains("reaped (Ok("),
        "the child must have been reaped (as the helper reports it): {head}"
    );
}

/// D3.
#[test]
fn d3_every_cargo_bin_exe_spawn_waits_through_the_deadline() {
    let name = concat!("CARGO_BIN", "_EXE_");
    let waits = [
        concat!(".out", "put()"),
        concat!(".sta", "tus()"),
        concat!(".spa", "wn()"),
    ];
    let crates = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates/");
    let mut files = Vec::new();
    for sub in ["backtest/tests", "reports/tests"] {
        rs_files(&crates.join(sub), &mut files);
    }
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for path in &files {
        let rel = path
            .strip_prefix(crates)
            .expect("under crates/")
            .to_string_lossy()
            .replace('\\', "/");
        let src = std::fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        let code: Vec<&str> = src
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect();
        if rel != CONDUIT && !code.iter().any(|l| l.contains(name)) {
            continue;
        }
        let n = code
            .iter()
            .filter(|l| waits.iter().any(|w| l.contains(w)))
            .count();
        if n > 0 || BARE_WAITS.iter().any(|(f, _)| *f == rel) {
            seen.insert(rel, n);
        }
    }
    let declared: BTreeMap<String, usize> = BARE_WAITS
        .iter()
        .map(|(f, n)| ((*f).to_string(), *n))
        .collect();
    eprintln!(
        "d3: {} files read under backtest/tests and reports/tests; bare waits: {seen:?}",
        files.len()
    );
    assert_eq!(
        seen, declared,
        "bug-log #258: a file that spawns a {name} binary waits on a Command itself; spawn it \
         through bin_deadline (output_within, or sandbox::run_serialised), or, for a spawn of \
         something else, update BARE_WAITS in the same commit"
    );
}
