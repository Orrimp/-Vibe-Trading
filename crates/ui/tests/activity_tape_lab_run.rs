//! The binary's `LabRun` activity, driven through the PRODUCTION producer (bug-log `#224`).
//!
//! cockpit-activity-status-bar T-D-N8 (approach A: the handle is held on the iced side, ticked
//! by `LabRunProgress`, ended by `LabRunStopRequested` or `LabRunCompleted`). Until `#224` this
//! file pinned agent's `ActivityHandle` API under a label it wrote itself and never ran the
//! binary's producer, which lived in `AppState` (not constructible in a test, ADR-0048 K3 #6).
//! The fix moved the producer into `ui::lab::run_activity::LabRunActivity` (`start`, `observe`);
//! the binary calls `start` on `LabRunRequested` and `observe(&msg)` once per message the door at
//! the top of its `update` admits (every message but a `LabRunRequested` while a Lab run is in
//! flight, which it drops first; bug-log `#279`), and this
//! file drives that type on a real `agent::EventBus` sender, draining the subscriber after each
//! step (a lagged receiver is a `HARNESS:` panic).
//!
//! **What a run's `LabRun` activity ends with** (`preload_notice::activity_outcome`, the one
//! mapping both Lab producers use; ADR-0042 § Changelog 2026-11-29): `Ok` → `Success`; a no-data
//! notice (`NO_DATA_TAG`) → `Success`, a completed run (lab-yahoo-empty-range-ux D-ER-3), so the
//! status bar's tape drops the row at once; a Stop → `Cancelled`, at the press (the Stop branch,
//! A5) or from a `CANCELLED_TAG` completion with no Stop before it (A6, the latent `#215` path);
//! any other error → `Failed(<the error, verbatim, no tag>)`.
//!
//! Expected values are literals stated here, never read off the subject (bug-log `#191`): the
//! label and every reason. A fixture that holds a production string (a tagged notice, a tagged
//! Stop) builds it with the production builder and asserts its tag as a `HARNESS:` precondition.
//! Each two-sided pair differs in one dimension (bug-log `#161`): A3 / A4 only in the tag, A5 /
//! A6 only in the Stop message, A8 / A9 only in the mock's behaviour.
//!
//! ## Tests
//!
//! | # | test | what can fail it |
//! |---|---|---|
//! | A1 | `lab_run_activity_emits_start_tick_end_success` | wrong kind or label; no Tick or a wrong `current`; an `Ok` run not ended `Success`; `is_active()` wrong either way |
//! | A2 | `lab_run_activity_emits_end_failed_on_error` | a hard error not ended `Failed(<verbatim>)` |
//! | A3 | `a_no_data_notice_ends_the_lab_run_activity_success` | a no-data notice ended `Failed` (the bug, item 1; the failure prints the tagged reason, item 2) |
//! | A4 | `the_same_notice_untagged_ends_the_lab_run_activity_failed` | A3's twin: the same body untagged not ended `Failed(<body>)` |
//! | A5 | `lab_run_activity_emits_end_cancelled_on_stop` | the Stop branch (item 4): no `End(Cancelled)` at the press, a second End at the completion, `is_active()` wrong either way |
//! | A6 | `a_stop_tagged_completion_with_no_stop_ends_the_lab_run_activity_cancelled` | a `CANCELLED_TAG` completion with no Stop before it ended `Failed` (item 3) |
//! | A7 | `nothing_is_emitted_without_a_held_activity` | an event with no held activity, or a second End after one (`#187`: the refusing path writes nothing) |
//! | A8 | `task_driven::a_no_data_yahoo_run_ends_both_of_its_activities_success` (`yahoo`) | the REAL `spawn_lab_run` Task on an empty Yahoo preload: either activity not ended `Success`, or the order wrong |
//! | A9 | `task_driven::a_failed_yahoo_run_ends_both_of_its_activities_failed_with_the_error` (`yahoo`) | A8's twin: a hard preload error not ending both `Failed(<the error>)` |
//! | W1 | `the_binary_drives_its_lab_run_activity_through_the_ui_type` | the binary's `observe(&msg)` or `start(` call gone or doubled; `observe(&msg);` no longer the statement right before the unconditional `ui::live::update_and_dispatch_explain(` call (moved into a branch, so some messages skip it); an `ActivityKind`, a `lab_activity_handle` or an `r#` left in its production code (`#190` wiring) |
//!
//! **Why A8 and A9 return the activity.** `support::start_with` runs the body on its own thread
//! and sends its value back over a channel. A `LabRunActivity` local to the body would be
//! dropped when the body returns, before `run.activity()` is read, and its handle's `Drop` would
//! emit the very `End(Success)` A8 checks for, whatever `complete` did (`#187`). So the body
//! returns `(result, act)`, the events are read while the test holds `act`, and `act` is
//! dropped only after both reads. Event order is deterministic: every send happens on the one
//! harness thread, in program order, and the subscriber exists before the body runs.
//!
//! **W1** reads `bin/cockpit_live.rs` with `include_str!`, blanks comments and literals
//! (`tests/source_guard/mod.rs`, the `#213` L5 lexer), cuts it at its one `mod tests {` so the
//! binary's own `#[cfg(test)]` module is not in the haystack (`#238`'s recorded fix), and counts
//! each needle in ONE whitespace-free string, so a call rustfmt splits across lines still
//! matches. Each retained byte keeps its source line, for the report.
//!
//! ## T-T4 probes (bug-log `#224`; MEASURED 2026-11-29, the full table is in the bug-log)
//!
//! One exact-once edit each, run with `cargo test -p ui --test activity_tape_lab_run --test
//! lab_run_activity_render --test spawn_lab_run_yahoo_harness --test lab_runner_cancel_e2e
//! --test lab_stop_render` (the lib's U1-U3 in a separate run), restored byte-identical. The red
//! set here:
//!
//! | probe | one edit | red here (MEASURED) |
//! |---|---|---|
//! | T224-P1 | `activity_outcome`: `Notice(_) => Success` → `Notice(msg) => Failed(msg)` | A3, A8 |
//! | T224-P2 | `activity_outcome`: `Cancelled(_) => Cancelled` → `Cancelled(msg) => Failed(msg)` | A6 (A5 stays green: the Stop branch ended it first) |
//! | T224-P3 | `activity_outcome`: `Error(msg) => Failed(msg)` → `Error(_) => Success` | A2, A4, A9 |
//! | T224-P4 | `complete`: `Err(e) => preload_notice::activity_outcome(e),` → `Err(e) => ActivityOutcome::Failed(e.to_string()),` (the binary's pre-`#224` mapping) | A3, A6, A8 |
//! | T224-P5 | `observe`: `Message::LabRunStopRequested => self.stop(),` → `… => {}` (the Stop branch deleted, item 4) | A5 alone |
//! | T224-P6 | `stop`: `stopped.cancel();` → `stopped.fail("operator stop");` | A5 |
//! | T224-P7 | `observe`: `Message::LabRunCompleted(outcome) => self.complete(outcome),` → `… (_) => {}` | A1, A2, A3, A4, A6, A7, A8, A9 |
//! | T224-P8 | `complete`: `Ok(_) => ActivityOutcome::Success,` → `… Failed(String::new()),` | A1, A7 |
//! | T224-P9 | `observe`: `Message::LabRunProgress(p) => self.tick(p.current_bar),` → `… (_) => {}` | A1 (its Tick clause) |
//! | T224-P10 | `start`: `ActivityKind::LabRun, label` → `ActivityKind::YahooPreload, label` | A1-A9 (A2-A7 compare the kind too; the design declared A1, A8, A9) |
//! | T224-P11 | `strings::fmt_lab_run_activity_label`: the `{symbol}` dropped | A1 (its label clause) |
//! | T224-P12 | `end_activity`: `ActivityOutcome::Success => {}` → `… => handle.fail("success"),` | A1, A3, A7, A8 |
//! | T224-P13 | `end_activity`: `ActivityOutcome::Cancelled => handle.cancel(),` → `… => {}` | A6 alone |
//! | T224-P14 | `end_activity`: `ActivityOutcome::Failed(reason) => handle.fail(reason),` → `… (_) => {}` | A2, A4, A9 |
//! | T224-P15 | the Yahoo arm: `let outcome = preload_notice::activity_outcome(&e);` → `… Failed(<classify(e).msg()>)` (the arm's pre-`#224` mapping) | A8 |
//! | T224-P16 | `cockpit_live.rs`: `self.lab_run_activity.observe(&msg);` → `let _ = &msg;` | W1 alone (`observe(&msg)` 0 times) |
//! | T224-P17 | `cockpit_live.rs`: `self.lab_run_activity.start(&self.bus.activity(), &run_cfg);` → `let _ = &run_cfg;` | W1 alone (`start(` 0 times) |
//! | T224-P20 | `cockpit_live.rs`: the `observe(&msg);` statement moved into the `TrainingCancelPressed` branch just above it | W1 alone (the adjacency needle 0 times; `observe(&msg)` still once). Every A and L test stays green: they drive `LabRunActivity` directly |
//! | T224-P18 | `widgets/status_bar.rs`: the `.push(tape_widget)` line removed | none here (pixel-only) |
//! | T224-P19 | `is_active`: `self.handle.is_some()` → `false` | A1, A5 (their `is_active()`-after-start clauses) |
//!
//! ## Gates
//!
//! `#![cfg(feature = "live")]` (`agent` is `live`-only); A8 and A9 also need `yahoo` (without
//! it `spawn_lab_run` returns its untagged "requires the `yahoo` feature" error, a reason outside
//! the subject, `#189`). Both are default ui features on both CI legs.
//! `scripts/ci_test_target_counts.py` declares this target at 10 on both legs.

#![cfg(feature = "live")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "yahoo_arm_support/mod.rs"]
mod support;

#[path = "source_guard/mod.rs"]
mod source_guard;

use std::sync::Arc;
use std::time::Duration;

use agent::EventBus;
use agent::activity::{ActivityEvent, ActivityKind, ActivityOutcome, ActivityPhase};
use agent::config::BusConfig;
use smol_str::SmolStr;
use tokio::sync::broadcast::error::TryRecvError;
use ui::lab::run_activity::LabRunActivity;
use ui::lab::runner::preload_notice;
use ui::state::Message;

/// The label the binary's `LabRun` activity carries for [`support::yahoo_cache_cfg`]
/// (`v0.sma × BTCUSDT × Last30d`), written out (bug-log `#191`).
const LABEL: &str = "Backtest v0.sma · BTCUSDT · Last30d";

/// The body of the Stop fixture A5 and A6 share (the preload arm's own Stop body).
const STOP_BODY: &str = "operator cancelled during preload";

/// One event, reduced to what the tests compare.
#[derive(Debug, PartialEq)]
enum Ph {
    Start,
    Tick(u64),
    Success,
    Failed(String),
    Cancelled,
}

fn ph(ev: &ActivityEvent) -> Ph {
    match &ev.phase {
        ActivityPhase::Start { .. } => Ph::Start,
        ActivityPhase::Tick { current, .. } => Ph::Tick(*current),
        ActivityPhase::End(ActivityOutcome::Success) => Ph::Success,
        ActivityPhase::End(ActivityOutcome::Failed(r)) => Ph::Failed(r.clone()),
        ActivityPhase::End(ActivityOutcome::Cancelled) => Ph::Cancelled,
    }
}

/// A real bus, its activity sender and a subscriber made before anything is sent.
struct Tape {
    _bus: Arc<EventBus>,
    sender: agent::activity::ActivitySender,
    rx: tokio::sync::broadcast::Receiver<ActivityEvent>,
}

impl Tape {
    fn new() -> Self {
        let bus = Arc::new(EventBus::new(&BusConfig::default()));
        let sender = bus.activity();
        let rx = sender.subscribe();
        Self {
            _bus: bus,
            sender,
            rx,
        }
    }

    /// Every event sent so far. A broadcast send is synchronous, so what a call sent is here
    /// when it returns.
    fn drain(&mut self) -> Vec<ActivityEvent> {
        let mut out = Vec::new();
        loop {
            match self.rx.try_recv() {
                Ok(ev) => out.push(ev),
                Err(TryRecvError::Empty | TryRecvError::Closed) => return out,
                Err(TryRecvError::Lagged(n)) => {
                    panic!("HARNESS: the activity receiver lagged by {n} events")
                }
            }
        }
    }

    /// The drained events as `(kind, phase)`.
    fn phases(&mut self) -> Vec<(ActivityKind, Ph)> {
        self.drain().iter().map(|e| (e.kind, ph(e))).collect()
    }
}

/// An `Ok` run outcome: an empty `RunSummary` (the activity reads only `Ok` / `Err`).
fn ok_outcome() -> Message {
    let cfg = support::yahoo_cache_cfg();
    Message::LabRunCompleted(Ok(ui::lab::runner::RunSummary {
        strategy_id: cfg.strategy_id,
        symbol: cfg.symbol,
        report_path: None,
        equity_series: Vec::new(),
        fills: Vec::new(),
        kpis: backtest::BacktestKpis::default(),
        bars: Arc::new(Vec::new()),
        position_curve: Vec::new(),
    }))
}

fn err_outcome(e: &str) -> Message {
    Message::LabRunCompleted(Err(SmolStr::new(e)))
}

/// The tagged Stop fixture, built with the production builder; its tag is a precondition.
fn stop_fixture() -> SmolStr {
    let stop = preload_notice::cancelled_message(STOP_BODY);
    assert_eq!(
        stop.as_str(),
        "\u{1}CANCELLED\u{1}operator cancelled during preload",
        "HARNESS: cancelled_message must build the tagged Stop fixture"
    );
    stop
}

/// The tagged no-data fixture, built with the production builder; its tag is a precondition.
fn no_data_fixture() -> SmolStr {
    let notice = preload_notice::no_data_message("BTC-USD", "2026-04-29", "2026-05-29");
    assert!(
        notice.starts_with("\u{1}NODATA\u{1}"),
        "HARNESS: no_data_message must build a NO_DATA_TAG-tagged fixture; got {notice:?}"
    );
    notice
}

/// Start the production activity for [`support::yahoo_cache_cfg`] and drain its Start.
fn started(tape: &mut Tape) -> LabRunActivity {
    let mut act = LabRunActivity::default();
    act.start(&tape.sender, &support::yahoo_cache_cfg());
    let start = tape.drain();
    assert!(
        start.len() == 1 && matches!(start[0].phase, ActivityPhase::Start { .. }),
        "HARNESS: start must send exactly one Start; got {start:?}"
    );
    act
}

/// A1 — `start` sends one `Start{LabRun, <label>}`, a progress message one `Tick`, and an `Ok`
/// completion `End(Success)`; `is_active()` is true while the activity is held and false after.
#[test]
fn lab_run_activity_emits_start_tick_end_success() {
    let mut tape = Tape::new();
    let mut act = LabRunActivity::default();
    act.start(&tape.sender, &support::yahoo_cache_cfg());
    let start = tape.drain();
    let active_after_start = act.is_active();
    // The handle throttles a tick within 100 ms of its start (ADR-0042 D1.4).
    std::thread::sleep(Duration::from_millis(110));
    act.observe(&Message::LabRunProgress(backtest::progress::Progress {
        current_bar: 15,
        total_bars: 30,
        elapsed_ms: 0,
    }));
    let tick = tape.phases();
    act.observe(&ok_outcome());
    let end = tape.phases();
    let active_after_end = act.is_active();

    let start_ok = start.len() == 1
        && start[0].kind == ActivityKind::LabRun
        && matches!(start[0].phase, ActivityPhase::Start { .. })
        && start[0].label == LABEL;
    let mark = |ok: bool| if ok { "ok" } else { "RED" };
    let tick_ok = tick == vec![(ActivityKind::LabRun, Ph::Tick(15))];
    let end_ok = end == vec![(ActivityKind::LabRun, Ph::Success)];
    assert!(
        start_ok && active_after_start && tick_ok && end_ok && !active_after_end,
        "A1: [{}] start sends exactly Start{{LabRun, {LABEL:?}}}; got {start:?}; \
         [{}] is_active() after start; \
         [{}] LabRunProgress{{current_bar: 15}} sends exactly Tick{{current: 15}}; got {tick:?}; \
         [{}] LabRunCompleted(Ok) sends exactly End(Success); got {end:?}; \
         [{}] !is_active() after the end",
        mark(start_ok),
        mark(active_after_start),
        mark(tick_ok),
        mark(end_ok),
        mark(!active_after_end)
    );
}

/// A2 — a hard error ends the activity `Failed(<the error, verbatim>)`.
#[test]
fn lab_run_activity_emits_end_failed_on_error() {
    let mut tape = Tape::new();
    let mut act = started(&mut tape);
    act.observe(&err_outcome("unknown strategy: v1.momentum"));
    let end = tape.phases();
    assert_eq!(
        end,
        vec![(
            ActivityKind::LabRun,
            Ph::Failed("unknown strategy: v1.momentum".to_owned())
        )],
        "A2: a hard error must end the LabRun activity Failed(<the error, verbatim>)"
    );
}

/// A3 — a no-data notice is a completed run (D-ER-3): it ends the activity `Success`, so the
/// status bar's tape drops the row at once. The failure prints the event, so a tagged
/// `Failed` reason (bug-log `#224` item 2) is visible when this is red.
#[test]
fn a_no_data_notice_ends_the_lab_run_activity_success() {
    let mut tape = Tape::new();
    let mut act = started(&mut tape);
    act.observe(&Message::LabRunCompleted(Err(no_data_fixture())));
    let end = tape.drain();
    let got: Vec<(ActivityKind, Ph)> = end.iter().map(|e| (e.kind, ph(e))).collect();
    assert_eq!(
        got,
        vec![(ActivityKind::LabRun, Ph::Success)],
        "A3: a no-data notice must end the LabRun activity Success (a completed run, D-ER-3), \
         not a red Failed row; events: {end:?}"
    );
}

/// A4 — A3's twin, only the tag differs: the same body untagged is a hard error and ends
/// `Failed(<body>)`.
#[test]
fn the_same_notice_untagged_ends_the_lab_run_activity_failed() {
    let notice = no_data_fixture();
    let body = notice
        .strip_prefix("\u{1}NODATA\u{1}")
        .expect("HARNESS: the fixture starts with the no-data tag");
    let mut tape = Tape::new();
    let mut act = started(&mut tape);
    act.observe(&err_outcome(body));
    let end = tape.phases();
    assert_eq!(
        end,
        vec![(ActivityKind::LabRun, Ph::Failed(body.to_owned()))],
        "A4: the same body without the no-data tag is a hard error: Failed(<body>)"
    );
}

/// A5 — the Stop branch (bug-log `#224` item 4): `LabRunStopRequested` ends the activity
/// `Cancelled` at the press, and the Stop's later completion sends nothing (one End per run).
#[test]
fn lab_run_activity_emits_end_cancelled_on_stop() {
    let stop = stop_fixture();
    let mut tape = Tape::new();
    let mut act = started(&mut tape);
    let active_after_start = act.is_active();
    act.observe(&Message::LabRunStopRequested);
    let at_press = tape.phases();
    let active_after_press = act.is_active();
    act.observe(&Message::LabRunCompleted(Err(stop)));
    let at_completion = tape.phases();

    let mark = |ok: bool| if ok { "ok" } else { "RED" };
    let press_ok = at_press == vec![(ActivityKind::LabRun, Ph::Cancelled)];
    let completion_ok = at_completion.is_empty();
    assert!(
        active_after_start && press_ok && !active_after_press && completion_ok,
        "A5: [{}] is_active() after start; \
         [{}] LabRunStopRequested sends exactly End(Cancelled), before any completion; got \
         {at_press:?}; \
         [{}] !is_active() after the Stop; \
         [{}] the Stop's tagged completion then sends nothing (one End per run); got \
         {at_completion:?}",
        mark(active_after_start),
        mark(press_ok),
        mark(!active_after_press),
        mark(completion_ok)
    );
}

/// A6 — A5's twin, only the Stop message differs (bug-log `#224` item 3, the latent `#215`
/// path): a `CANCELLED_TAG` completion with no Stop before it still ends `Cancelled`.
#[test]
fn a_stop_tagged_completion_with_no_stop_ends_the_lab_run_activity_cancelled() {
    let stop = stop_fixture();
    let mut tape = Tape::new();
    let mut act = started(&mut tape);
    act.observe(&Message::LabRunCompleted(Err(stop)));
    let end = tape.drain();
    let got: Vec<(ActivityKind, Ph)> = end.iter().map(|e| (e.kind, ph(e))).collect();
    assert_eq!(
        got,
        vec![(ActivityKind::LabRun, Ph::Cancelled)],
        "A6: a Stop-tagged completion must end the LabRun activity Cancelled, not a red \
         Failed row; events: {end:?}"
    );
}

/// A7 — the refusing path writes nothing (bug-log `#187`): with no held activity no message
/// sends an event, and after an End nothing more is sent.
#[test]
fn nothing_is_emitted_without_a_held_activity() {
    let mut tape = Tape::new();
    // (a) No start.
    let mut idle = LabRunActivity::default();
    idle.observe(&Message::LabRunProgress(backtest::progress::Progress {
        current_bar: 1,
        total_bars: 2,
        elapsed_ms: 0,
    }));
    idle.observe(&Message::LabRunStopRequested);
    idle.observe(&ok_outcome());
    idle.observe(&err_outcome("boom"));
    let none = tape.phases();
    // (b) Start, an `Ok` completion, then a Stop and an error.
    let mut act = LabRunActivity::default();
    act.start(&tape.sender, &support::yahoo_cache_cfg());
    act.observe(&ok_outcome());
    let run = tape.phases();
    act.observe(&Message::LabRunStopRequested);
    act.observe(&err_outcome("boom"));
    let after = tape.phases();

    let mark = |ok: bool| if ok { "ok" } else { "RED" };
    let a = none.is_empty();
    let b = run
        == vec![
            (ActivityKind::LabRun, Ph::Start),
            (ActivityKind::LabRun, Ph::Success),
        ];
    let c = after.is_empty();
    assert!(
        a && b && c,
        "A7: [{}] with no activity held, Progress, Stop and both completions send nothing; got \
         {none:?}; [{}] start then Ok sends exactly Start, End(Success); got {run:?}; [{}] after \
         the End, a Stop and an error send nothing; got {after:?}",
        mark(a),
        mark(b),
        mark(c)
    );
}

// ── A8-A9 — the real spawn_lab_run Task, with the activity on the same bus ───────────

#[cfg(feature = "yahoo")]
mod task_driven {
    use std::sync::atomic::Ordering;
    use std::time::Duration;

    use agent::activity::ActivityKind;
    use futures::StreamExt as _;
    use iced_test::runtime::Action;
    use ui::lab::run_activity::LabRunActivity;
    use ui::lab::runner::LabRunResult;
    use ui::lab::runner::preload_notice::{self, RunMessageKind};
    use ui::state::Message;

    use super::support::{self, ArmInputs, Behavior, Spec};
    use super::{Ph, ph};

    /// The untagged preload failure of A9.
    const FAILURE: &str = "network error: connection refused";

    /// Run the REAL `spawn_lab_run` Task with the mock as the Yahoo override, the production
    /// `LabRunActivity` started first on the same sender (as the binary does), and the
    /// completion observed, as the binary does. The body returns the activity (module doc).
    fn run_with_activity(
        behavior: Behavior,
    ) -> (LabRunResult, LabRunActivity, Vec<(ActivityKind, Ph)>, usize) {
        let mut run = support::start_with(
            Spec {
                with_activity: true,
                ..Spec::new(10, behavior)
            },
            |inputs, returned| {
                let ArmInputs {
                    handle,
                    source,
                    cfg,
                    scenario_cfg: _,
                    progress_tx,
                    cancel_rx,
                    sender,
                } = inputs;
                let sender = sender.expect("HARNESS: with_activity wires a sender");
                let mut act = LabRunActivity::default();
                act.start(&sender, &cfg);
                let task = ui::lab::runner::spawn_lab_run(
                    Some(&handle),
                    cfg,
                    cancel_rx,
                    progress_tx,
                    Some(sender),
                    Some(source),
                );
                let mut stream = iced_test::runtime::task::into_stream(task)
                    .expect("HARNESS: spawn_lab_run must return a Task with a stream");
                let first = futures::executor::block_on(stream.next());
                returned.store(true, Ordering::SeqCst);
                let r = match first {
                    Some(Action::Output(Message::LabRunCompleted(r))) => r,
                    Some(Action::Output(other)) => {
                        panic!("HARNESS: the Task must output LabRunCompleted; got {other:?}")
                    }
                    Some(_) => panic!("HARNESS: the Task must output a message"),
                    None => panic!("HARNESS: the Task's stream ended without an output"),
                };
                act.observe(&Message::LabRunCompleted(r.clone()));
                (r, act)
            },
        );
        let (r, act) = run
            .wait_done(Duration::from_secs(30))
            .expect("HARNESS: the Task must complete within 30 s");
        // Read while `act` is held, so no event below comes from a test-side drop.
        let events: Vec<(ActivityKind, Ph)> =
            run.activity().iter().map(|e| (e.kind, ph(e))).collect();
        let calls = run.probe.calls();
        (r, act, events, calls)
    }

    /// A8 — an empty Yahoo preload through the real Task: the binary's `LabRun` and the arm's
    /// `YahooPreload` both end `Success`, in order.
    #[test]
    fn a_no_data_yahoo_run_ends_both_of_its_activities_success() {
        let (r, act, events, calls) = run_with_activity(Behavior::Empty);
        let e = r
            .as_ref()
            .expect_err("HARNESS: an empty preload completes the Task with Err");
        assert!(
            matches!(preload_notice::classify(e), RunMessageKind::Notice(_)),
            "HARNESS: an empty preload completes with a no-data notice; got {e:?}"
        );
        assert_eq!(calls, 1, "HARNESS: the mock is the Yahoo source");
        let active = act.is_active();
        assert_eq!(
            events,
            vec![
                (ActivityKind::LabRun, Ph::Start),
                (ActivityKind::YahooPreload, Ph::Start),
                (ActivityKind::YahooPreload, Ph::Success),
                (ActivityKind::LabRun, Ph::Success),
            ],
            "A8: a no-data Yahoo run is a completed run: both activities end Success"
        );
        assert!(!active, "A8: the completion must end the held activity");
        drop(act);
    }

    /// A9 — A8's twin, only the mock's behaviour differs: a hard preload error ends both
    /// activities `Failed(<the error>)`.
    #[test]
    fn a_failed_yahoo_run_ends_both_of_its_activities_failed_with_the_error() {
        let (r, act, events, calls) = run_with_activity(Behavior::Fail(FAILURE));
        let e = r
            .as_ref()
            .expect_err("HARNESS: a failed preload completes the Task with Err");
        assert!(
            matches!(preload_notice::classify(e), RunMessageKind::Error(_)),
            "HARNESS: a failed preload completes with an untagged error; got {e:?}"
        );
        assert_eq!(calls, 1, "HARNESS: the mock is the Yahoo source");
        let active = act.is_active();
        assert_eq!(
            events,
            vec![
                (ActivityKind::LabRun, Ph::Start),
                (ActivityKind::YahooPreload, Ph::Start),
                (
                    ActivityKind::YahooPreload,
                    Ph::Failed("network error: connection refused".to_owned())
                ),
                (
                    ActivityKind::LabRun,
                    Ph::Failed("network error: connection refused".to_owned())
                ),
            ],
            "A9: a hard preload error must end both activities Failed(<the error, verbatim>)"
        );
        assert!(!active, "A9: the completion must end the held activity");
        drop(act);
    }
}

// ── W1 — the binary's wiring ─────────────────────────────────────────────────────────

/// The binary's source. Reading it makes the file a build input of this target.
const COCKPIT_LIVE_SRC: &str = include_str!("../src/bin/cockpit_live.rs");

/// W1 — the binary drives its `LabRun` activity through `ui::lab::run_activity` (bug-log `#224`,
/// `#190` wiring): it calls `lab_run_activity.observe(&msg)` once and `lab_run_activity.start(`
/// once, and its production code names no `ActivityKind`, no `lab_activity_handle` and no `r#`
/// (a raw identifier could spell either past a substring match). The `observe` statement is the
/// one right before `ui::live::update_and_dispatch_explain(`, which every message the bug-log
/// `#279` door admits reaches (all but a `LabRunRequested` while a Lab run is in flight, which
/// this observer ignores; `lab_run_request_guard.rs` W1 pins that the door is `update`'s only
/// early return before the observers): a count alone would stay green with the call moved into
/// a branch that some messages skip.
#[test]
fn the_binary_drives_its_lab_run_activity_through_the_ui_type() {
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
    let production = &flat[..cuts[0]];
    let lines_of = |needle: &str| -> Vec<usize> {
        production
            .match_indices(needle)
            .map(|(i, _)| line_of[i])
            .collect()
    };
    let mut report = Vec::new();
    let mut ok = true;
    for (needle, want) in [
        ("lab_run_activity.observe(&msg)", 1),
        (
            "lab_run_activity.observe(&msg);ui::live::update_and_dispatch_explain(",
            1,
        ),
        ("lab_run_activity.start(", 1),
        ("ActivityKind", 0),
        ("lab_activity_handle", 0),
        ("r#", 0),
    ] {
        let hits = lines_of(needle);
        let this_ok = hits.len() == want;
        ok &= this_ok;
        report.push(format!(
            "[{}] `{needle}` {} time(s) at line(s) {hits:?}, want {want}",
            if this_ok { "ok" } else { "RED" },
            hits.len()
        ));
    }
    assert!(
        ok,
        "W1 (bug-log #224): cockpit_live.rs must drive its LabRun activity through \
         ui::lab::run_activity::LabRunActivity (start on LabRunRequested, observe(&msg) once per \
         message the #279 door admits), not hold or end a handle itself, where no test can see \
         it:\n  {}",
        report.join("\n  ")
    );
}
