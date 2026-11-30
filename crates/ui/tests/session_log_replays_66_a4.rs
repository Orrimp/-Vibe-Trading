//! Story 6-11 AC3 — **the story's real gate**: a replay of bug-log `#66` A.4's shape.
//!
//! ## What #66 A.4 was
//!
//! `report::sma`'s frontmatter template emitted its `strategy:` sub-keys UNINDENTED, so
//! `compare::cache::parse_frontmatter` filed them top-level (`id`, not `strategy.id`),
//! so `scan_one_root`'s `let Some(..) = fm.get("strategy.id") else { continue }` threw
//! away EVERY engine-written report. The Compare screen rendered correctly and showed
//! an empty matrix. An empty matrix is also what a fresh checkout shows. Nothing in the
//! product could tell those two apart, and the defect survived weeks until a code
//! review found it by reading.
//!
//! ## What this file asserts
//!
//! AC3, verbatim: "a surface that renders but populates from nothing must show up in
//! the log as `opened Compare → 0 cells from N discovered reports`, i.e. the log
//! records *emptiness with a denominator*. A log that cannot make that distinction has
//! not met this AC."
//!
//! So the gate is a DISCRIMINATION test, not a presence test: the defect corpus and an
//! empty directory must produce DIFFERENT log lines. A log that says "0 cells" for both
//! is exactly the log that would not have caught #66 A.4, and
//! [`the_defect_is_distinguishable_from_an_empty_corpus`] fails on it.
//!
//! ## AC4, both halves: only the binaries' boot records (bug-log `#259`)
//!
//! Until `#259`, `Cockpit::boot` armed the operator's REAL session log for every caller, and the
//! three lib tests that call `boot(Some(<tempdir path>))` appended a file to it and pruned it to
//! 30 on every `cargo test -p ui --lib`. Since the fix only `boot(None)`, the binaries' boot,
//! arms it (ADR-0096 § D6 as amended):
//! - **T1** [`a_test_boot_arms_no_session_log`]: a test's boot arms no sink and writes nothing
//!   beside its state path (in-process, so vacuous under `TRADING_SESSION_LOG=0`).
//! - **W1** [`cockpit_live_calls_boot_none_once_and_never_touches_session_log`]: the binary's one
//!   boot is `boot(None)`, no other cockpit is built, and nothing after it names the sink (source
//!   level, `#190` wiring; a lower bound, and the tests module must stay the file's last item).
//! - **T5** [`boot_arms_the_operators_session_log_only_for_the_binaries_boot_with_the_log_on`]:
//!   `boot` itself, in a child process ([`boot_child`]) whose `XDG_STATE_HOME` and
//!   `XDG_CONFIG_HOME` lie under a tempdir and whose `TRADING_SESSION_LOG` the parent sets: the
//!   binaries' boot arms the log and writes the README plus one `session_started` line there; the
//!   log-off boot and a test's boot arm none and write nothing. Env-independent. Each child has a
//!   60 s deadline on the monotonic clock (`Instant`; a ui test reads no wall clock), so a hung
//!   child is a red, named row, killed and reaped, not a hung step (bug-log `#258`).
//! - `state::tests` T2-T4 pin the parts (the resolver `session_log_dir`, and `boot_at` in a
//!   tempdir); `lab_session_saves_navigation.rs`'s `launch` asserts no sink on every boot.
//!
//! MEASURED at HEAD `2b218cf9`'s code with only these tests added, the log on and both XDG homes
//! redirected into scratch: T5 alone `running 1`, red on its "a test's boot" row only, nothing
//! written outside its children's tempdirs; this target `running 9`, 2 failed {T1, T5}; the lib
//! 784 passed, writing 3 `session_started` records into one 132-byte file. With the fix: 8 passed,
//! 1 ignored, nothing written. One exact-once edit each on the fixed tree, restored byte-identical
//! (`cmp`, SHA-256): the `state.rs` probes run with the lib, this target and
//! `lab_session_saves_navigation`; the `cockpit_live.rs` and test-file probes with this target only
//! (the lib and the `#250` target do not depend on them); P259-17 last, alone, filtered to T5, with
//! `HOME` in scratch too. Every red set as declared ("records" = `session_started` records written
//! into the redirected `XDG_STATE_HOME`, summed over the runs):
//!
//! | probe | edit | red in the lib | red here | red in the `#250` target | records |
//! |---|---|---|---|---|---|
//! | P259-1 | resolver: `\|\| log_off` only | T3 | T1, T5 "a test's boot" | R1-R4 | 8 |
//! | P259-2 | resolver: `Some(session_dir(None))` → `None` | T2 | T5 "the binaries' boot" | none | 0 |
//! | P259-3 | resolver: the override only | T3 | T5 "log off" | none | 0 |
//! | P259-4 | `boot_at`: `session_log: None` | T4 | T5 "the binaries' boot" | none | 0 |
//! | P259-5 | `open_session_log` creates in `session_dir(None)` | T4 | none | none | 1 |
//! | P259-6 | `open_session_log` skips `prune` | T4 | none | none | 0 |
//! | P259-7 | `boot`: `session_log_dir(None, …)` | none | T1, T5 "a test's boot" | R1-R4 | 8 |
//! | P259-8 | `boot`: the off switch read as `false` | none | T5 "log off" | none | 0 |
//! | P259-9 | `cockpit_live.rs`: `boot(Some(..))` | – | W1 | – | 0 |
//! | P259-10 | `cockpit_live.rs`: `cockpit.session_log = None;` after the boot | – | W1 | – | 0 |
//! | P259-11 | `boot`: `boot_at(.., None)` | none | T5 "the binaries' boot" | none | 0 |
//! | P259-12 | `boot`: the off switch read as `true` | none | T5 "the binaries' boot" | none | 0 |
//! | P259-13 | `cockpit_live.rs`: the booted cockpit shadowed by `Cockpit::new()` | – | W1 | – | 0 |
//! | P259-14 | `cockpit_live.rs`: names `ui::session_log::KEEP_SESSIONS` (negative control) | – | none: W1 green | – | 0 |
//! | P259-15 | `boot_at` writes the Lab file after restoring it | T4 | T1, T5 all three rows | none | 0 |
//! | P259-16 | `boot_child` sleeps 3600 s on "a test's boot" | – | T5 at its 60 s deadline, that row only; no process left | – | 0 |
//! | P259-17 | `session_dir` reads `XDG_STATE_HOME_UNSET` | – | T5, all three rows REFUSED before `boot` | – | 0 |
//! | P259-H1 | T5's parent drops its `XDG_STATE_HOME` redirect | – | T5, all three rows REFUSED | – | 0 |

#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "source_guard/mod.rs"]
mod source_guard;

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use ui::session_log::{Event, JsonlSink, Rejected, ScanTally, SessionSink};

/// A report that parses, is identified as a scenario, and carries NO `strategy.id`.
///
/// **This is not #66 A.4's literal trigger, and saying so matters.** That trigger was an
/// unindented `strategy:` block, and it no longer reproduces: A.4's fix was a
/// tolerant-reader change to `parse_frontmatter`, which now accepts the unindented shape
/// (its own regression test covers that, and this file deliberately does not re-assert
/// it). What this corpus reconstructs is A.4's OUTCOME — a directory full of valid,
/// readable reports that the scanner admits none of, for one attributable reason — which
/// is the thing AC3 asks the log to be able to say. Re-breaking the parser to get a more
/// literal replay would test the parser, not the log.
fn defect_shaped_report(scenario: &str) -> String {
    format!(
        "---\n\
         scenario: {scenario}\n\
         generated: 2026-05-20T10:00:00Z\n\
         data_source: synthetic\n\
         ---\n\
         \n\
         # Backtest Report\n\
         \n\
         | Metric        | Value      |\n\
         |---------------|------------|\n\
         | Sharpe ratio  | **1.42**   |\n\
         | Total return  | **12.3 %** |\n\
         | Max drawdown  | **-5.6 %** |\n\
         | Trade count   | **42**     |\n"
    )
}

/// The same report with the strategy block the scanner needs — the only difference.
fn healthy_report(scenario: &str) -> String {
    defect_shaped_report(scenario).replace(
        "data_source: synthetic\n",
        "data_source: synthetic\nstrategy:\n  id: v0.sma\n  kind: sma_crossover\n",
    )
}

fn write_corpus(root: &Path, bodies: &[String]) {
    let reports = root.join("v0.sma").join("reports");
    std::fs::create_dir_all(&reports).unwrap();
    for (i, body) in bodies.iter().enumerate() {
        std::fs::write(
            reports.join(format!("backtest-2026052{i}-btc_sma.md")),
            body,
        )
        .unwrap();
    }
}

fn scan(root: &Path) -> ScanTally {
    let roots: Vec<PathBuf> = vec![root.to_path_buf()];
    ui::compare::cache::scan_report_roots(&roots).1
}

/// **The gate.** The defect corpus and an empty corpus must not produce the same record.
#[test]
fn the_defect_is_distinguishable_from_an_empty_corpus() {
    const N: usize = 7;

    let broken_dir = tempfile::tempdir().unwrap();
    write_corpus(
        broken_dir.path(),
        &(0..N)
            .map(|_| defect_shaped_report("btc_sma"))
            .collect::<Vec<_>>(),
    );
    let broken = scan(broken_dir.path());

    let empty_dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(empty_dir.path().join("v0.sma").join("reports")).unwrap();
    let empty = scan(empty_dir.path());

    // Both surfaces render an empty Compare matrix. That is the premise, not the bug.
    assert_eq!(broken.admitted, 0, "the defect shape must admit nothing");
    assert_eq!(empty.admitted, 0, "an empty corpus admits nothing either");

    // AC3: the RECORD of the two must differ.
    assert_ne!(
        broken, empty,
        "the log cannot tell a silently-rejected corpus from an empty one — this is \
         exactly the state in which #66 A.4 survived for weeks"
    );
    assert_eq!(
        broken.discovered, N,
        "the denominator must be the number of reports the scan actually considered"
    );
    assert_eq!(empty.discovered, 0, "an empty corpus has no denominator");
    assert_eq!(
        broken.rejected.get(&Rejected::MissingStrategyId),
        Some(&N),
        "every rejection must be ATTRIBUTED, not merely counted — a generic \"skipped\" \
         bucket would leave the operator exactly as blind as #66 A.4 did: got {:?}",
        broken.rejected
    );
    assert!(
        broken.found_everything_and_used_nothing(),
        "the shape predicate must fire on the defect corpus"
    );
    assert!(
        !empty.found_everything_and_used_nothing(),
        "and must NOT fire on an empty one, or it is not a predicate about anything"
    );
}

/// The positive control. With the writer's indentation fixed, the SAME corpus admits
/// every report — so the gate above is measuring the defect and not the harness.
#[test]
fn the_fixed_writer_shape_admits_everything() {
    const N: usize = 7;
    let dir = tempfile::tempdir().unwrap();
    write_corpus(
        dir.path(),
        &(0..N)
            .map(|_| healthy_report("btc_sma"))
            .collect::<Vec<_>>(),
    );
    let t = scan(dir.path());

    assert_eq!(t.discovered, N);
    assert_eq!(
        t.admitted, N,
        "the only difference from the failing corpus is the strategy block; if this \
         does not admit everything, the test corpus is wrong and the gate above proves \
         nothing. tally: {t:?}"
    );
    assert!(
        t.rejected.is_empty(),
        "nothing should be rejected: {:?}",
        t.rejected
    );
}

/// AC1/AC2 — the record reaches disk as plain, inspectable JSONL, and carries the
/// denominator with it. A tally that is correct in memory and lost on the way to the
/// file would meet none of this story's point.
#[test]
fn the_denominator_survives_the_round_trip_to_disk() {
    const N: usize = 7;
    let corpus = tempfile::tempdir().unwrap();
    write_corpus(
        corpus.path(),
        &(0..N)
            .map(|_| defect_shaped_report("btc_sma"))
            .collect::<Vec<_>>(),
    );
    let tally = scan(corpus.path());

    let logs = tempfile::tempdir().unwrap();
    let sink = JsonlSink::create(logs.path(), 1_758_700_000).unwrap();
    sink.record(&Event::ScreenOpened {
        screen: "Compare".to_owned(),
    });
    sink.record(&Event::Scanned {
        what: "compare_reports",
        tally,
    });

    let written = std::fs::read_to_string(sink.path()).unwrap();
    let lines: Vec<&str> = written.lines().collect();
    assert_eq!(lines.len(), 2, "one line per event: {written}");

    let opened: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
    assert_eq!(opened["event"], "screen_opened");
    assert_eq!(opened["screen"], "Compare");

    let scanned: serde_json::Value = serde_json::from_str(lines[1]).unwrap();
    assert_eq!(scanned["event"], "scanned");
    assert_eq!(scanned["what"], "compare_reports");
    assert_eq!(scanned["tally"]["discovered"], N);
    assert_eq!(scanned["tally"]["admitted"], 0);
    assert_eq!(scanned["tally"]["rejected"]["missing_strategy_id"], N);

    // Readable without tooling is an AC, so assert on the raw text a `cat` would show.
    assert!(
        written.contains("\"discovered\":7") && written.contains("\"missing_strategy_id\":7"),
        "the file must be legible as-is: {written}"
    );
}

/// AC4 — off costs nothing, and "off" is the default everywhere but the real binaries.
#[test]
fn the_log_is_off_unless_armed() {
    let c = ui::test_support::charts_screen_cockpit();
    assert!(
        c.session_log.is_none(),
        "a fixture cockpit must not be recording"
    );
    // The recorder on an unarmed cockpit is a no-op rather than a panic or a write.
    c.log_session(&Event::ScreenOpened {
        screen: "Compare".to_owned(),
    });
}

/// AC4, the test half (bug-log `#259`) — a test's boot records nothing. `Cockpit::boot(Some(path))`
/// is the boot tests make; until `#259` its override redirected the Lab file only, and the sink it
/// armed appended to the operator's REAL session log and pruned it to 30 files. In-process, so it
/// is vacuous under a developer's `TRADING_SESSION_LOG=0`; T5's "a test's boot" row is the
/// env-independent twin.
#[test]
fn a_test_boot_arms_no_session_log() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("cockpit-lab-state.json");
    let c = ui::state::Cockpit::boot(Some(&path));
    assert_eq!(
        c.lab_state_path.as_deref(),
        Some(path.as_path()),
        "witness: boot's override path ran"
    );
    assert!(
        c.session_log.is_none(),
        "a test's boot must not arm a session log (bug-log #259)"
    );
    let beside: Vec<_> = std::fs::read_dir(tmp.path())
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert!(
        beside.is_empty(),
        "boot wrote {beside:?} beside its state path"
    );
}

// ── bug-log #259, W1: the binary's one boot ──────────────────────────────────────────

/// The binary's source. Reading it makes the file a build input of this target.
const COCKPIT_LIVE_SRC: &str = include_str!("../src/bin/cockpit_live.rs");

/// W1 — the binary half of AC4 (bug-log `#259`, `#190` wiring). The one boot `cockpit_live`
/// makes is `boot(None)`, which T5 pins to arm the operator's log; nothing replaces that cockpit
/// and nothing after it names the sink. Counted in comment- and literal-blanked production code
/// (`tests/source_guard/mod.rs`), cut at the file's one `mod tests {`: `::boot(` once,
/// `Cockpit::boot(None)` once, no `session_log` that is not the module path (`.session_log`,
/// `session_log:`, a binding; a `ui::session_log::…` use stays green), no `Cockpit::new(`,
/// `Cockpit::default(` or `Cockpit{` (a cockpit that shadows the booted one), and no `r#` (a raw
/// identifier could spell any of them past a substring match).
///
/// The cut makes everything after `mod tests {` invisible, so a HARNESS assert requires the
/// tests module to be the file's last item. W1 is a lower bound: `let c: Cockpit =
/// Default::default();` and other spellings escape it, and T5 does not see the binary.
#[test]
fn cockpit_live_calls_boot_none_once_and_never_touches_session_log() {
    let code = source_guard::code_only(COCKPIT_LIVE_SRC);
    // One whitespace-free string, each byte tagged with its source line.
    let mut flat = String::new();
    let mut line_of: Vec<usize> = Vec::new();
    for (n, line) in code.lines().enumerate() {
        for ch in line.chars().filter(|c| !c.is_whitespace()) {
            flat.push(ch);
            line_of.extend(std::iter::repeat_n(n + 1, ch.len_utf8()));
        }
    }
    let cuts: Vec<usize> = flat.match_indices("modtests{").map(|(i, _)| i).collect();
    assert_eq!(
        cuts.len(),
        1,
        "HARNESS: cockpit_live.rs must hold exactly one `mod tests {{`, at line(s) {:?}",
        cuts.iter().map(|&i| line_of[i]).collect::<Vec<_>>()
    );
    // Everything after the cut is unchecked, so the tests module must be the file's last item:
    // after its closing brace, the whitespace-free text must be empty.
    let open = cuts[0] + "modtests".len();
    let mut depth = 0usize;
    let mut close = None;
    for (i, ch) in flat[open..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(open + i);
                    break;
                }
            }
            _ => {}
        }
    }
    let close = close.expect("HARNESS: cockpit_live.rs's `mod tests {` never closes");
    assert!(
        flat[close + 1..].is_empty(),
        "HARNESS: cockpit_live.rs has code after its `mod tests` (from line {}); W1 counts only the \
         part before `mod tests {{`, so the tests module must stay the file's last item",
        line_of[close + 1]
    );
    let production = &flat[..cuts[0]];
    let at =
        |needle: &str| -> Vec<usize> { production.match_indices(needle).map(|(i, _)| i).collect() };
    let sink: Vec<usize> = at("session_log")
        .into_iter()
        .filter(|&i| !production[i + "session_log".len()..].starts_with("::"))
        .collect();
    let mut report = Vec::new();
    let mut ok = true;
    for (needle, hits, want) in [
        ("::boot(", at("::boot("), 1),
        ("Cockpit::boot(None)", at("Cockpit::boot(None)"), 1),
        ("session_log (not followed by `::`)", sink, 0),
        ("Cockpit::new(", at("Cockpit::new("), 0),
        ("Cockpit::default(", at("Cockpit::default("), 0),
        ("Cockpit{", at("Cockpit{"), 0),
        ("r#", at("r#"), 0),
    ] {
        let lines: Vec<usize> = hits.iter().map(|&i| line_of[i]).collect();
        let this_ok = hits.len() == want;
        ok &= this_ok;
        report.push(format!(
            "[{}] `{needle}` {} time(s) at line(s) {lines:?}, want {want}",
            if this_ok { "ok" } else { "RED" },
            hits.len()
        ));
    }
    assert!(
        ok,
        "W1 (bug-log #259): cockpit_live.rs must boot once, with `Cockpit::boot(None)` (the \
         binaries' boot, the only one that arms the operator's session log), build no other \
         cockpit, and never name the sink after it; a `session_log` mention that is not the \
         module path `…::session_log::` counts:\n  {}",
        report.join("\n  ")
    );
}

// ── bug-log #259, T5: `boot` itself, in a child process with both operator directories redirected ──

const BOOT_CHILD: &str = "boot_child";
const BOOT_CHILD_ENV: &str = "T259_BOOT_CHILD";
const BOOT_ROOT_ENV: &str = "T259_BOOT_ROOT";
const BOOT_DONE: &str = "T259-BOOT-CHILD-DONE";
/// How long one T5 row may take. It turns a hung child into a red row instead of a hung step
/// (bug-log `#258`'s shape; `bidi_paragraph_separators::run_child`'s 60 s); a row normally takes
/// well under a second.
const BOOT_CHILD_DEADLINE: Duration = Duration::from_secs(60);
/// What `boot` records when it arms: today's bytes (bug-log `#259`'s measured 132-byte files are
/// 3 of these).
const SESSION_STARTED_LINE: &str = "{\"event\":\"session_started\",\"app\":\"cockpit\"}\n";

/// The names in `dir`, sorted; empty when `dir` does not exist.
fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// Run T5's child for one row with both operator homes under `root` and `TRADING_SESSION_LOG`
/// set (`log_off`) or removed, and wait for it, at most [`BOOT_CHILD_DEADLINE`]. `Ok` when it
/// exited 0 and printed its done marker; otherwise `Err` naming the row. A child past the deadline
/// is killed and reaped before this returns, so no process outlives the test. Output goes to
/// files outside `root`, so a chatty child cannot block on a full pipe while this polls.
fn run_boot_child(row: &str, key: &str, log_off: bool, root: &Path) -> Result<(), String> {
    let out = tempfile::tempdir().unwrap();
    let stdout_path = out.path().join("stdout.txt");
    let stderr_path = out.path().join("stderr.txt");
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args([
        BOOT_CHILD,
        "--exact",
        "--ignored",
        "--nocapture",
        "--test-threads",
        "1",
    ])
    .env(BOOT_CHILD_ENV, key)
    .env(BOOT_ROOT_ENV, root)
    .env("XDG_STATE_HOME", root.join("state"))
    .env("XDG_CONFIG_HOME", root.join("config"))
    .stdin(Stdio::null())
    .stdout(File::create(&stdout_path).unwrap())
    .stderr(File::create(&stderr_path).unwrap());
    if log_off {
        cmd.env("TRADING_SESSION_LOG", "0");
    } else {
        cmd.env_remove("TRADING_SESSION_LOG");
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("{row}: the child did not spawn: {e}"))?;
    // CLOCK-OK: a watchdog on the monotonic clock; it decides only whether a hung child fails,
    // never a finished row's verdict (bug-log `#258`, `bidi_paragraph_separators::run_child`).
    let deadline = Instant::now() + BOOT_CHILD_DEADLINE;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{row}: try_wait on the child failed: {e}"));
            }
        }
        // CLOCK-OK: the same watchdog (above); a ui test reads no WALL clock.
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!(
                "{row}: the child did not finish within {BOOT_CHILD_DEADLINE:?}; killed and \
                 reaped; stderr:\n{}",
                std::fs::read_to_string(&stderr_path).unwrap_or_default()
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let stdout = std::fs::read_to_string(&stdout_path).unwrap_or_default();
    let stderr = std::fs::read_to_string(&stderr_path).unwrap_or_default();
    let done = format!("{BOOT_DONE} {key}");
    let printed = stdout.lines().any(|l| l == done);
    if status.success() && printed {
        Ok(())
    } else {
        Err(format!(
            "{row}: the child did not finish ({status}; `{done}` printed: {printed}):\n--- \
             stdout\n{stdout}\n--- stderr\n{stderr}"
        ))
    }
}

/// T5 (bug-log `#259`) — `Cockpit::boot` arms the operator's session log for the binaries' boot
/// with the log on, and for nothing else. Each row runs `boot` in a child ([`run_boot_child`])
/// whose `XDG_STATE_HOME` and `XDG_CONFIG_HOME` are under a fresh tempdir and whose
/// `TRADING_SESSION_LOG` the parent sets or removes, so neither the operator's directories nor the
/// developer's environment are in play. The parent reads the tempdir after the child exits. Each
/// row has a 60 s deadline on the monotonic clock (`Instant`, never the wall clock); a row past it
/// is red, named, and the other rows are still run and reported.
#[test]
fn boot_arms_the_operators_session_log_only_for_the_binaries_boot_with_the_log_on() {
    let mut red = Vec::new();
    for (row, key, log_off) in [
        ("the binaries' boot", "bin-on", false),
        ("the binaries' boot, log off", "bin-off", true),
        ("a test's boot", "test-on", false),
    ] {
        // `root` holds nothing until the child writes.
        let root = tempfile::tempdir().unwrap();
        if let Err(why) = run_boot_child(row, key, log_off, root.path()) {
            red.push(why);
            continue;
        }
        let top = names_in(root.path());
        if key == "bin-on" {
            if top != ["state"] {
                red.push(format!(
                    "{row}: the redirected homes hold {top:?}, want [\"state\"] (the log, and no \
                     Lab file)"
                ));
                continue;
            }
            let sessions = root.path().join("state").join("trading").join("sessions");
            let names = names_in(&sessions);
            let is_session = |n: &str| {
                n.strip_prefix("session-")
                    .and_then(|s| s.strip_suffix(".jsonl"))
                    .is_some_and(|s| s.parse::<u64>().is_ok())
            };
            let [readme, session_file] = names.as_slice() else {
                red.push(format!(
                    "{row}: the session directory holds {names:?}, want [\"README.md\", \
                     \"session-<secs>.jsonl\"]"
                ));
                continue;
            };
            if readme != "README.md" || !is_session(session_file) {
                red.push(format!(
                    "{row}: the session directory holds {names:?}, want [\"README.md\", \
                     \"session-<secs>.jsonl\"]"
                ));
                continue;
            }
            let bytes = std::fs::read_to_string(sessions.join(session_file)).unwrap_or_default();
            if bytes != SESSION_STARTED_LINE {
                red.push(format!(
                    "{row}: {session_file} holds {bytes:?}, want {SESSION_STARTED_LINE:?}"
                ));
            }
        } else if !top.is_empty() {
            red.push(format!(
                "{row}: boot wrote {top:?} under the redirected homes; it must arm no log and \
                 write no file"
            ));
        }
    }
    assert!(
        red.is_empty(),
        "T5 (bug-log #259), `Cockpit::boot` in a redirected child:\n  {}",
        red.join("\n  ")
    );
}

/// T5's child. Refuses, before anything touches the disk, unless T5 spawned it with both operator
/// directories under T5's tempdir and `TRADING_SESSION_LOG` as the row sets it (bug-log `#187`:
/// the refusing path writes nothing). Never run it by hand.
#[test]
#[ignore = "child of boot_arms_the_operators_session_log_only_for_the_binaries_boot_with_the_log_on"]
fn boot_child() {
    let key = std::env::var(BOOT_CHILD_ENV).unwrap_or_default();
    let root = std::env::var_os(BOOT_ROOT_ENV)
        .map(PathBuf::from)
        .unwrap_or_default();
    assert!(
        root.is_absolute() && root.is_dir(),
        "REFUSED: run me through T5 ({BOOT_ROOT_ENV} = {root:?})"
    );
    let state = ui::session_log::session_dir(None);
    let lab = ui::lab::persistence::lab_state_path(None);
    assert!(
        state.starts_with(&root) && lab.starts_with(&root),
        "REFUSED: the operator's directories are not redirected under {root:?} (session dir \
         {state:?}, Lab file {lab:?})"
    );
    assert_eq!(
        ui::session_log::disabled_by_env(),
        key == "bin-off",
        "REFUSED: TRADING_SESSION_LOG is not as row {key:?} sets it"
    );
    let c = match key.as_str() {
        "bin-on" | "bin-off" => ui::state::Cockpit::boot(None),
        "test-on" => ui::state::Cockpit::boot(Some(&root.join("cockpit-lab-state.json"))),
        other => panic!("REFUSED: unknown row {other:?}"),
    };
    assert_eq!(
        c.session_log.is_some(),
        key == "bin-on",
        "row {key}: armed = {}",
        c.session_log.is_some()
    );
    println!("\n{BOOT_DONE} {key}");
}

/// AC5 — retention is bounded, and the newest survive.
#[test]
fn retention_keeps_the_newest_and_drops_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let total = ui::session_log::KEEP_SESSIONS + 5;
    for i in 0..total {
        std::fs::write(dir.path().join(format!("session-{i}.jsonl")), "{}\n").unwrap();
    }
    // A stray file that is not a session must survive untouched.
    std::fs::write(dir.path().join("notes.txt"), "keep me").unwrap();

    ui::session_log::prune(dir.path());

    let mut kept: Vec<u64> = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .filter_map(|e| {
            e.path()
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| s.strip_prefix("session-"))
                .and_then(|s| s.parse::<u64>().ok())
        })
        .collect();
    kept.sort_unstable();

    assert_eq!(kept.len(), ui::session_log::KEEP_SESSIONS);
    assert_eq!(
        kept[0] as usize, 5,
        "the five OLDEST must be the ones dropped — a numeric sort, not a lexical one \
         (session-10 is older than session-9 and must not be mistaken for newer)"
    );
    assert!(
        dir.path().join("notes.txt").exists(),
        "pruning must not touch files it does not own"
    );
}
