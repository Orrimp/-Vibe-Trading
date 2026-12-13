//! bug-log `#279` (ADR-0055 D10, amended) — a Lab Run press while a Lab run is in flight starts
//! nothing: through the production door `ui::lab::runner::is_lab_run_request_while_in_flight`,
//! which `bin/cockpit_live.rs` calls as its `update`'s first statement, and the production
//! `ui::state::update`, whose `LabRunRequested` arm ignores such a request too.
//!
//! ## The bug
//!
//! The Run button is disabled while `Cockpit::lab_run_inflight` is set, but that is decided when
//! the view is built, and iced builds the view again only after `update` has applied the whole
//! event batch (one winit `AboutToWait`, `iced_winit-0.14.0/src/lib.rs:1122-1231`). Two clicks
//! whose events reach one batch both hit the button as it was built enabled, so two
//! `LabRunRequested` arrived. The binary built and spawned a run for each: the second's cancel
//! handle replaced (and so cancelled) the first's, its `LabRun` activity replaced the first's
//! (which ended `Success`), `LabRunMirror` took its tuple, and `update` logged a second
//! `run_started` and cleared the run's progress.
//!
//! ## What this file drives
//!
//! - [`Rig::step`] replays `cockpit_live`'s order, each step commented with the binary's
//!   statement: the door (its position is W1's subject); the pre-update `lab_run_config`;
//!   `LabRunMirror::observe`; `LabRunActivity::observe`; `update`; for an accepted request with
//!   a config, the spawn branch's `LabRunActivity::start` (the run is recorded in `spawned`, not
//!   run); a returned markers message through `step` again, as iced runs the binary's
//!   `Task::done` through `AppState::update`.
//! - [`mirror_then_update`] is `lab_run_mirror_keying.rs`'s `step`: the binary's order without
//!   the door, so D1 (b) and U1's prior-run cockpit reach their state without the subject.
//! - D1 and D2 drive `update` alone, as the fixtures binary and every replay test call it.
//! - [`clicks`] builds the production Lab view (`ui::screens::lab::view`) in one
//!   `iced_test::Simulator` tree and clicks one label on it: one tree, so one batch
//!   (`iced_test-0.14.0/src/simulator.rs:143-196`).
//!
//! Base ([`lab`], `lab_run_mirror_render.rs`'s): `test_support::charts_screen_cockpit()`,
//! `Screen::Lab`, strategy `v0.sma`, pair Binance `BTCUSDT`, `Preset(H1_2024)`, the default
//! Synthetic source and `lab_report_roots = Vec::new()`; no `lab_state_path` (nothing is
//! persisted) and no session log but a test's own capture (bug-log `#259`). T_A is that tuple
//! and T_B its ETHUSDT twin, both built with `LabTuple::new` from literals. Expected values are
//! literals (bug-log `#191`), and each pair below differs in one dimension (`#161`). A
//! `HARNESS:` precondition never counts a spawn, a `run_started`, an activity event or a stored
//! tuple: those are the subject.
//!
//! **Declared clock reads of the driven production code.** The tests call no clock (`observe`'s
//! clock is `OffsetDateTime::UNIX_EPOCH`). The `LabRunCompleted` arm reads `SystemTime::now()` and
//! stats the crate-relative `data/yahoo` (`cache_state::probe_summary`); `ActivitySender::start`
//! and an `ActivityHandle` read `Instant::now()` and `now_ms()` (`agent::activity`); the in-flight
//! Lab view's spinner reads no clock (bug-log `#303`; `widgets::throttled_spinner`, built by B2's
//! Simulator). No clause reads `cache_summary`, a `ts_ms`, a timestamp or the spinner. No test
//! spawns a child, waits or writes a file.
//!
//! **Scope.** The binary's spawn branch is reached only through the replay; W1 pins by position
//! that the door runs before it. The plain double-click (no click between the two requests) has
//! no pixel signature: both runs are on one tuple and the state after `[Req, Req]` equals the
//! state after `[Req]`; the drawn half, a pair clicked between the two requests, is
//! `lab_run_mirror_render.rs` L8 and L9. iced_winit's batching is cited, not run: B1 measures
//! `iced_test`'s `Simulator`, which applies every `simulate` to one tree.
//!
//! ## Tests
//!
//! | # | test | what it pins |
//! |---|---|---|
//! | U1 | `the_door_drops_a_run_request_only_while_a_lab_run_is_in_flight` | the door: idle + Req → false; in flight + Req → true; in flight with a stored run (reached) + Req → true; in flight + Stop, an `Err` completion, a progress tick → false each |
//! | U2 | `in_flight_is_the_runs_flag_not_its_cancel_handle` | (a) in flight with no cancel handle (a Stop's window) + Req → true; (b) not in flight with a handle + Req → false |
//! | B1 | `a_double_click_on_run_in_one_view_delivers_two_run_requests` | two clicks on the Lab's enabled "Run" in one Simulator tree publish 2 `LabRunRequested` |
//! | B2 | `a_click_on_run_after_the_view_is_rebuilt_delivers_nothing` | B1's twin, the view rebuilt after the first request: two clicks on "Running…" publish 0 |
//! | D1 | `update_ignores_a_run_request_while_a_lab_run_is_in_flight` | `update` alone, (a) from idle and (b) with a stored run: the second request logs no `run_started` and keeps the run's progress |
//! | D2 | `update_starts_a_second_run_after_the_first_completed` | D1 (a)'s twin with a completion between: two `run_started`, progress and the error cleared |
//! | G1 | `two_run_requests_in_one_batch_start_one_run` | the binary's order, from idle and on a Re-run: one spawn, one `LabRun` Start (no End), one `run_started`; the completion ends that activity and stores the run under T_A |
//! | G2 | `a_run_request_after_the_run_completed_starts_a_second_run` | G1's twin, a completion between, for Re-run, Retry and Run again: a second spawn and Start |
//! | G3 | `a_pair_clicked_between_two_batched_run_requests_leaves_the_run_keyed_to_the_first` | the mirror half: Req, ETH, Req, `Ok`: one BTCUSDT spawn, the run stored under T_A, not drawn, no markers |
//! | G4 | `a_pair_clicked_and_a_run_requested_after_the_completion_runs_the_new_pair` | G3's twin, the completion before the second request: an ETHUSDT run stored under T_B and drawn |
//! | W1 | `the_binary_drops_a_run_request_while_a_lab_run_is_in_flight_at_its_door` | the binary calls the door once, as `update`'s first statement, returning; `update`'s only `return` before its observers; no in-flight read of its own |
//!
//! **Pairs (`#161`).** U1's idle and in-flight halves; U1's in-flight and in-flight-with-a-stored
//! -run clauses; B1/B2 (whether the view was rebuilt); D1/D2 and G1/G2 and G3/G4 (whether the
//! first run is in flight at the second request); D1 (a)/(b) and G1's two cases (whether a run
//! is stored). W1's `return` count is two-sided: T279-P5 (0) and T279-P16 (2) red it, the fix
//! holds 1.
//!
//! ## T-T4 probes
//!
//! Each is one exact-once replace on the fixed tree, restored with `cp -p` + `touch`. The red
//! sets were MEASURED on 2026-12-12 (bug-log `#279` records the runs); the run is this target
//! with `lab_run_mirror_render`, `lab_run_mirror_keying`, `activity_tape_lab_run`,
//! `lab_stop_button_gating`, `lab_run_cancel`, `lab_run_integration`, `lab_runner_cancel_e2e`,
//! `session_log_replays_66_a4`, `activity_tape_training_run` and `forward_launch_config`.
//!
//! | probe | where | OLD → NEW | red |
//! |---|---|---|---|
//! | T279-P1 | `runner.rs` | the door's `&& cockpit.lab_run_inflight` → `&& false` | U1 (2 in-flight clauses), U2 (a), G1, G3, render L8, L9 |
//! | T279-P2 | `runner.rs` | the door's body → `cockpit.lab_run_inflight` | U1 (3 other-message clauses), G1, G2, G3, G4, render L1, L2, L3, L4, L5, L7, L8, L9 (L4 and L9 by the in-flight spinner alone: every run frame stays in flight, and two in-flight frames differ in the spinner, 7 and 12 RUN px, because `iced_test` delivers `RedrawRequested(Instant::now())` before each snapshot, against the spinner's `CLOCK-OK` premise: bug-log #303; the design had reasoned L4 and L9 green) |
//! | T279-P3 | `state.rs` | `if model.lab_run_inflight {` → `if false {` | D1 |
//! | T279-P4 | `cockpit_live.rs` | the door's `if` → `if false {` | W1 |
//! | T279-P5 | `cockpit_live.rs` | the door's `return iced::Task::none();` → `let _ = ();` | W1 |
//! | T279-P6 | `cockpit_live.rs` | the door's `if` → `if matches!(msg, Message::LabRunRequested) && self.cockpit.lab_run_inflight {` | W1 |
//! | T279-P7 | `cockpit_live.rs` | a `lab_run_mirror.observe` call above the door | W1, `lab_run_mirror_keying` W1 |
//! | T279-P8 | `state.rs` | the arm's guard `\|\| model.lab_state.last_run_error.is_some()` | D2, G2 |
//! | T279-P9 | `state.rs` | the arm's guard `\|\| model.lab_state.last_run_cancelled` | G2, `lab_stop_button_gating::a_stop_completion_is_cancelled_and_a_new_run_clears_it` |
//! | T279-P10 | `runner.rs` | the door `&& (in flight \|\| a stored run)` | G1, G2, G4, render L5 |
//! | T279-P11 | `runner.rs` | the door `&& cockpit.lab_state.run_cancel.is_some()` | U1, U2, G1, G3, render L8, L9 |
//! | T279-P12 | `run_button.rs` | `if is_disabled {` → `if false {` | B2 |
//! | T279-P13 | `runner.rs` | the door `&& in flight && no stored run` | U1, G1 |
//! | T279-P14 | `state.rs` | the arm's guard `&& model.lab_state.last_run_report.is_none()` | D1 |
//! | T279-P15 | `run_button.rs` | `if is_disabled {` → `if true {` | B1 |
//! | T279-P16 | `cockpit_live.rs` | `if false { return iced::Task::none(); }` above the Stop capture | W1 |
//! | T279-H1 | this file, [`Rig::step`] | the door → `if false {` | G1, G3 |
//! | T279-H2 | `lab_run_mirror_render.rs` `step` | the door → `if false {` | render L8, L9 |
//! | T279-H3 | `lab_run_mirror_render.rs` `build` | `Frame::Dp` gains `to_btc()` | render L8 |
//! | T279-H4 | `lab_run_mirror_render.rs` `build` | `Frame::Db` loses `to_btc()` | render L9 |
//! | T279-H5 | B1 | two clicks → one | B1 |
//!
//! No cfg but the file's `live` gate (agent, `LabRunActivity`; `live` is a default ui feature):
//! both CI legs list 11 (`scripts/ci_test_target_counts.py`).

#![cfg(feature = "live")]
#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "source_guard/mod.rs"]
mod source_guard;

use std::sync::{Arc, Mutex};

use agent::EventBus;
use agent::activity::{ActivityEvent, ActivityKind, ActivityOutcome, ActivityPhase};
use agent::config::BusConfig;
use iced::Settings;
use iced_test::Simulator;
use iced_test::selector::Candidate;
use rust_decimal::Decimal;
use smol_str::SmolStr;
use time::OffsetDateTime;
use tokio::sync::broadcast::error::TryRecvError;
use trading_core::{StrategyId, Symbol, Venue};
use ui::lab::equity_loader::LabTuple;
use ui::lab::run_activity::LabRunActivity;
use ui::lab::run_mirror::LabRunMirror;
use ui::lab::runner::{
    LabRunConfig, RunSummary, is_lab_run_request_while_in_flight, lab_run_config, preload_notice,
};
use ui::lab::state::{DateRange, LabDataSource, Preset};
use ui::session_log::{Event, SessionSink};
use ui::state::{Cockpit, Message, Screen, update};
use ui::theme::ThemeMode;

/// The binary's source, read at compile time (a build input of this target).
const COCKPIT_LIVE_SRC: &str = include_str!("../src/bin/cockpit_live.rs");

/// The Lab's enabled Run label and its in-flight label, written out (bug-log `#191`).
const RUN_LABEL: &str = "Run";
const RUNNING_LABEL: &str = "Running\u{2026}";

/// The body of the Stop fixture (the preload arm's own Stop body).
const STOP_BODY: &str = "operator cancelled during preload";

/// The engine error of the Retry fixture.
const ENGINE_ERROR: &str = "engine error";

// ── Fixtures ─────────────────────────────────────────────────────────────────────────

fn btc() -> Symbol {
    Symbol::new("BTCUSDT")
}

fn eth() -> Symbol {
    Symbol::new("ETHUSDT")
}

/// T_A: the base tuple (module doc).
fn t_a() -> LabTuple {
    LabTuple::new(
        &StrategyId::new("v0.sma"),
        Venue::Binance,
        &btc(),
        DateRange::Preset(Preset::H1_2024),
        LabDataSource::Synthetic,
    )
}

/// T_B: T_A's ETHUSDT twin.
fn t_b() -> LabTuple {
    LabTuple::new(
        &StrategyId::new("v0.sma"),
        Venue::Binance,
        &eth(),
        DateRange::Preset(Preset::H1_2024),
        LabDataSource::Synthetic,
    )
}

/// The base Lab (module doc; `lab_run_mirror_render.rs`'s `lab`).
fn lab() -> Cockpit {
    let mut c = ui::test_support::charts_screen_cockpit();
    c.current_screen = Screen::Lab;
    c.lab_state.strategy = Some(StrategyId::new("v0.sma"));
    c.lab_state.pair = Some((Venue::Binance, btc()));
    c.selected_symbol = Some((Venue::Binance, btc()));
    c.lab_state.set_range(DateRange::Preset(Preset::H1_2024));
    c.lab_report_roots = Vec::new();
    assert!(
        c.lab_state.data_source == LabDataSource::Synthetic && !c.lab_run_inflight,
        "HARNESS: the base Lab is Synthetic and has no run in flight"
    );
    assert!(
        c.lab_state_path.is_none() && c.session_log.is_none(),
        "HARNESS: the base Lab persists nothing and logs nothing"
    );
    c
}

/// A run summary told apart by `trades` (`kpis.trade_count`), with `fills` BTCUSDT fills
/// (`lab_run_mirror_keying.rs`'s `summary`).
fn summary(trades: usize, fills: usize) -> RunSummary {
    let mut kpis = ui::fixtures::fake_run_report_mirror_pair().0.kpis;
    kpis.trade_count = trades;
    RunSummary {
        strategy_id: SmolStr::new("v0.sma"),
        symbol: SmolStr::new("BTCUSDT"),
        report_path: None,
        equity_series: vec![
            (1_704_067_200_000, Decimal::new(100_000, 0)),
            (1_704_070_800_000, Decimal::new(100_320, 0)),
            (1_704_074_400_000, Decimal::new(100_640, 0)),
        ],
        fills: ui::fixtures::synthetic_fills_for(Venue::Binance, &btc(), fills),
        kpis,
        bars: Arc::new(Vec::new()),
        position_curve: Vec::new(),
    }
}

fn req() -> Message {
    Message::LabRunRequested
}

fn ok(trades: usize, fills: usize) -> Message {
    Message::LabRunCompleted(Ok(summary(trades, fills)))
}

fn engine_error() -> Message {
    Message::LabRunCompleted(Err(SmolStr::new(ENGINE_ERROR)))
}

/// The completion a Stop leads to: the production Stop builder (bug-log `#215`).
fn stopped() -> Message {
    let raw = preload_notice::cancelled_message(STOP_BODY);
    assert!(
        raw.starts_with(preload_notice::CANCELLED_TAG),
        "HARNESS: the Stop fixture carries the Stop tag"
    );
    Message::LabRunCompleted(Err(raw))
}

fn progress() -> Message {
    Message::LabRunProgress(backtest::progress::Progress {
        current_bar: 15,
        total_bars: 30,
        elapsed_ms: 1500,
    })
}

fn to_eth() -> Message {
    Message::LabSelectPair(Venue::Binance, eth())
}

fn last_trades(c: &Cockpit) -> Option<usize> {
    c.lab_state
        .last_run_report
        .as_ref()
        .map(|m| m.kpis.trade_count)
}

fn last_tuple(c: &Cockpit) -> Option<LabTuple> {
    c.lab_state
        .last_run_report
        .as_ref()
        .map(|m| m.tuple.clone())
}

fn prev_trades(c: &Cockpit) -> Option<usize> {
    c.lab_state
        .prev_run_report
        .as_ref()
        .map(|m| m.kpis.trade_count)
}

fn prev_tuple(c: &Cockpit) -> Option<LabTuple> {
    c.lab_state
        .prev_run_report
        .as_ref()
        .map(|m| m.tuple.clone())
}

fn progress_of(c: &Cockpit) -> Option<(usize, usize)> {
    c.lab_state
        .run_progress
        .as_ref()
        .map(|p| (p.current_bar, p.total_bars))
}

/// A session-log sink that keeps every event (`lab_runner_cancel_e2e.rs`'s `Capture`), so a
/// test reads what the production `state::update` arms logged.
#[derive(Debug, Default)]
struct Capture(Mutex<Vec<Event>>);

impl SessionSink for Capture {
    fn record(&self, event: &Event) {
        self.0.lock().unwrap().push(event.clone());
    }
}

impl Capture {
    /// The `pair` input of each `run_started`, in order.
    fn started_pairs(&self) -> Vec<String> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter_map(|e| match e {
                Event::RunStarted { inputs, .. } => {
                    Some(inputs.get("pair").cloned().unwrap_or_default())
                }
                _ => None,
            })
            .collect()
    }

    /// How many `run_finished` were logged.
    fn finished(&self) -> usize {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter(|e| matches!(e, Event::RunFinished { .. }))
            .count()
    }
}

/// [`lab`] with a capture armed as its session log.
fn logged_lab() -> (Cockpit, Arc<Capture>) {
    let log = Arc::new(Capture::default());
    let mut c = lab();
    c.session_log = Some(Arc::clone(&log) as Arc<dyn SessionSink>);
    (c, log)
}

fn pairs(list: &[&str]) -> Vec<String> {
    list.iter().map(|p| (*p).to_owned()).collect()
}

// ── The activity tape (`activity_tape_lab_run.rs`'s `Tape` and `Ph`) ─────────────────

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

    /// The events sent since the last call, as `(kind, phase)`. A broadcast send is
    /// synchronous, so what a step sent is here when it returns.
    fn phases(&mut self) -> Vec<(ActivityKind, Ph)> {
        let mut out = Vec::new();
        loop {
            match self.rx.try_recv() {
                Ok(ev) => out.push((ev.kind, ph(&ev))),
                Err(TryRecvError::Empty | TryRecvError::Closed) => return out,
                Err(TryRecvError::Lagged(n)) => {
                    panic!("HARNESS: the activity receiver lagged by {n} events")
                }
            }
        }
    }
}

// ── The binary's order ─────────────────────────────────────────────────────────────

/// `cockpit_live`'s `AppState`, reduced to what a Lab run request reaches (module doc).
struct Rig {
    c: Cockpit,
    mirror: LabRunMirror,
    act: LabRunActivity,
    tape: Tape,
    log: Arc<Capture>,
    /// The runs the spawn branch was reached for, in order.
    spawned: Vec<LabRunConfig>,
    /// The messages the door dropped.
    dropped: usize,
    /// The fill count of each returned `ChartMarkersLoaded(Ok)`.
    markers: Vec<usize>,
}

impl Rig {
    fn new() -> Self {
        let (c, log) = logged_lab();
        Self {
            c,
            mirror: LabRunMirror::default(),
            act: LabRunActivity::default(),
            tape: Tape::new(),
            log,
            spawned: Vec::new(),
            dropped: 0,
            markers: Vec::new(),
        }
    }

    /// One message in `cockpit_live`'s order.
    fn step(&mut self, msg: Message) {
        // `update`'s first statement: the bug-log #279 door (W1).
        if is_lab_run_request_while_in_flight(&self.c, &msg) {
            self.dropped += 1;
            return;
        }
        // `lab_run_requested` / `lab_run_cfg`, captured before `update`.
        let cfg = if matches!(msg, Message::LabRunRequested) {
            lab_run_config(&self.c.lab_state)
        } else {
            None
        };
        // `let lab_run_markers = self.lab_run_mirror.observe(…)`.
        let mk = self
            .mirror
            .observe(&mut self.c.lab_state, &msg, || OffsetDateTime::UNIX_EPOCH);
        // `self.lab_run_activity.observe(&msg);`.
        self.act.observe(&msg);
        // `ui::live::update_and_dispatch_explain(&mut self.cockpit, msg, …)`.
        update(&mut self.c, msg);
        // The spawn branch, `else if let Some(run_cfg) = lab_run_cfg`: the activity is started
        // and the run spawned. A request returns no markers, so its order against the markers
        // return below does not matter.
        if let Some(cfg) = cfg {
            self.act.start(&self.tape.sender, &cfg);
            self.spawned.push(cfg);
        }
        // `if let Some(markers) = lab_run_markers { return iced::Task::done(markers); }`.
        match mk {
            None => {}
            Some(Message::ChartMarkersLoaded(Ok(fills))) => {
                self.markers.push(fills.len());
                self.step(Message::ChartMarkersLoaded(Ok(fills)));
            }
            Some(other) => {
                panic!("observe returned {other:?}; only ChartMarkersLoaded(Ok) is allowed")
            }
        }
    }

    fn run(&mut self, msgs: Vec<Message>) {
        for msg in msgs {
            self.step(msg);
        }
    }

    fn spawned_symbols(&self) -> Vec<String> {
        self.spawned.iter().map(|c| c.symbol.to_string()).collect()
    }
}

/// `lab_run_mirror_keying.rs`'s `step`: the binary's order without the door.
fn mirror_then_update(c: &mut Cockpit, m: &mut LabRunMirror, msg: Message) {
    let mk = m.observe(&mut c.lab_state, &msg, || OffsetDateTime::UNIX_EPOCH);
    update(c, msg);
    match mk {
        None => {}
        Some(markers @ Message::ChartMarkersLoaded(Ok(_))) => mirror_then_update(c, m, markers),
        Some(other) => panic!("observe returned {other:?}; only ChartMarkersLoaded(Ok) is allowed"),
    }
}

// ── The Lab view in one Simulator tree ────────────────────────────────────────────

/// Build the production Lab view of `cockpit` in one `Simulator` at 1600×900 on the embedded UI
/// face (`bidi_paragraph_separators.rs`'s recipe), count the `Text`s whose content is `label`,
/// click `label` `times` times, and return the count and every message the tree published.
fn clicks(cockpit: &Cockpit, label: &str, times: usize) -> (usize, Vec<Message>) {
    let mut sim = Simulator::with_size(
        Settings {
            default_font: ui::theme::font::UI,
            fonts: vec![ui::theme::font::UI_REGULAR.into()],
            ..Settings::default()
        },
        (1600.0, 900.0),
        ui::screens::lab::view(cockpit, ThemeMode::Dark),
    );
    let hits = Arc::new(Mutex::new(0_usize));
    let sink = Arc::clone(&hits);
    let wanted = label.to_owned();
    // The selector never matches, so `find` visits every candidate.
    let _ = sim.find(move |candidate: Candidate<'_>| -> Option<()> {
        if let Candidate::Text { content, .. } = candidate
            && content == wanted
        {
            *sink.lock().expect("the hit count") += 1;
        }
        None
    });
    let count = *hits.lock().expect("the hit count");
    for n in 0..times {
        if let Err(e) = sim.click(label) {
            panic!("HARNESS: click {n} on {label:?} failed: {e:?}");
        }
    }
    (count, sim.into_messages().collect())
}

fn run_requests(msgs: &[Message]) -> usize {
    msgs.iter()
        .filter(|m| matches!(m, Message::LabRunRequested))
        .count()
}

// ── Clauses (`lab_run_mirror_keying.rs`) ─────────────────────────────────────────

/// Clauses gathered by a test and asserted once, each named `[ok]` or `[RED]`. A test with no
/// clause fails.
#[derive(Default)]
struct Clauses {
    lines: Vec<String>,
    red: usize,
}

impl Clauses {
    fn check(&mut self, good: bool, text: String) {
        self.red += usize::from(!good);
        self.lines
            .push(format!("[{}] {text}", if good { "ok" } else { "RED" }));
    }
    fn assert(self, what: &str) {
        assert!(
            !self.lines.is_empty() && self.red == 0,
            "{what}:\n  {}",
            self.lines.join("\n  ")
        );
    }
}

// ── U: the door ────────────────────────────────────────────────────────────────────

/// U1 — the door drops a `LabRunRequested` only while a Lab run is in flight, with or without a
/// stored run, and drops no other message of a run in flight.
#[test]
fn the_door_drops_a_run_request_only_while_a_lab_run_is_in_flight() {
    let idle = Cockpit::new();
    assert!(
        !idle.lab_run_inflight,
        "HARNESS: a new cockpit has no run in flight"
    );
    let mut in_flight = Cockpit::new();
    in_flight.lab_run_inflight = true;
    let mut rerun = lab();
    let mut m = LabRunMirror::default();
    for msg in [req(), ok(12, 2), req()] {
        mirror_then_update(&mut rerun, &mut m, msg);
    }
    assert!(
        rerun.lab_run_inflight && rerun.lab_state.last_run_report.is_some(),
        "HARNESS: [Req, Ok, Req] reaches a run in flight with a stored run"
    );
    let mut k = Clauses::default();
    let idle_req = is_lab_run_request_while_in_flight(&idle, &req());
    k.check(!idle_req, format!("idle + Req: {idle_req}, want false"));
    let flight_req = is_lab_run_request_while_in_flight(&in_flight, &req());
    k.check(
        flight_req,
        format!("in flight + Req: {flight_req}, want true"),
    );
    let rerun_req = is_lab_run_request_while_in_flight(&rerun, &req());
    k.check(
        rerun_req,
        format!("in flight with a stored run + Req: {rerun_req}, want true"),
    );
    for (name, msg) in [
        ("LabRunStopRequested", Message::LabRunStopRequested),
        ("LabRunCompleted(Err)", engine_error()),
        ("LabRunProgress", progress()),
    ] {
        let got = is_lab_run_request_while_in_flight(&in_flight, &msg);
        k.check(!got, format!("in flight + {name}: {got}, want false"));
    }
    k.assert(
        "U1 (bug-log #279): the door must drop a LabRunRequested while a Lab run is in flight and \
         nothing else",
    );
}

/// U2 — in flight is the run's flag, not its cancel handle: a Stop drops the handle at the press
/// and the run completes later.
#[test]
fn in_flight_is_the_runs_flag_not_its_cancel_handle() {
    let mut stopped_run = Cockpit::new();
    stopped_run.lab_run_inflight = true;
    assert!(
        stopped_run.lab_state.run_cancel.is_none(),
        "HARNESS: (a) holds no cancel handle"
    );
    let mut handle_only = Cockpit::new();
    handle_only.lab_state.run_cancel = Some(ui::lab::runner::cancellation_pair().0);
    assert!(
        !handle_only.lab_run_inflight,
        "HARNESS: (b) has no run in flight"
    );
    let mut k = Clauses::default();
    let a = is_lab_run_request_while_in_flight(&stopped_run, &req());
    k.check(
        a,
        format!("(a) in flight, no cancel handle + Req: {a}, want true"),
    );
    let b = is_lab_run_request_while_in_flight(&handle_only, &req());
    k.check(
        !b,
        format!("(b) not in flight, a cancel handle + Req: {b}, want false"),
    );
    k.assert("U2 (bug-log #279): in flight must be Cockpit::lab_run_inflight");
}

// ── B: the premise, in iced_test's Simulator ─────────────────────────────────────────

/// B1 — the premise, MEASURED in `iced_test`'s `Simulator`: two clicks on the Lab's enabled Run
/// button in one tree (one batch) publish two `LabRunRequested`.
#[test]
fn a_double_click_on_run_in_one_view_delivers_two_run_requests() {
    assert_eq!(
        RUN_LABEL,
        ui::strings::LAB_RUN_BUTTON,
        "HARNESS: RUN_LABEL is the production Run label"
    );
    let (labels, msgs) = clicks(&lab(), RUN_LABEL, 2);
    assert_eq!(
        labels, 1,
        "HARNESS: the idle Lab draws one {RUN_LABEL:?} text"
    );
    let n = run_requests(&msgs);
    let mut k = Clauses::default();
    k.check(
        n == 2,
        format!("LabRunRequested published: {n}, want 2; every message: {msgs:?}"),
    );
    k.assert(
        "B1 (bug-log #279): two clicks on the enabled Run in one view must publish two requests",
    );
}

/// B2 — B1's twin, the view rebuilt after the first request: the in-flight Run button publishes
/// nothing.
#[test]
fn a_click_on_run_after_the_view_is_rebuilt_delivers_nothing() {
    assert_eq!(
        RUNNING_LABEL,
        ui::strings::LAB_RUN_BUTTON_RUNNING,
        "HARNESS: RUNNING_LABEL is the production in-flight label"
    );
    let mut c = lab();
    update(&mut c, req());
    let (labels, msgs) = clicks(&c, RUNNING_LABEL, 2);
    assert_eq!(
        labels, 1,
        "HARNESS: the in-flight Lab draws one {RUNNING_LABEL:?} text"
    );
    let n = run_requests(&msgs);
    let mut k = Clauses::default();
    k.check(
        n == 0,
        format!("LabRunRequested published: {n}, want 0; every message: {msgs:?}"),
    );
    k.assert(
        "B2 (bug-log #279): the Run button rebuilt while a run is in flight must publish nothing",
    );
}

// ── D: `update` alone ─────────────────────────────────────────────────────────────

/// D1 — the production `update` ignores a `LabRunRequested` while a Lab run is in flight: (a)
/// from idle, `update` alone; (b) with a stored run, in the binary's order without the door. It
/// logs no `run_started` and keeps the run's progress.
#[test]
fn update_ignores_a_run_request_while_a_lab_run_is_in_flight() {
    let mut k = Clauses::default();

    let (mut a, log_a) = logged_lab();
    for msg in [req(), progress(), req()] {
        update(&mut a, msg);
    }
    let started_a = log_a.started_pairs();
    k.check(
        started_a == pairs(&["Binance:BTCUSDT"]),
        format!("(a) run_started pairs: {started_a:?}, want [\"Binance:BTCUSDT\"]"),
    );
    k.check(a.lab_run_inflight, "(a) a run is in flight".to_owned());
    k.check(
        progress_of(&a) == Some((15, 30)),
        format!("(a) progress {:?}, want Some((15, 30))", progress_of(&a)),
    );

    let (mut b, log_b) = logged_lab();
    let mut m = LabRunMirror::default();
    for msg in [req(), ok(12, 2), req(), progress()] {
        mirror_then_update(&mut b, &mut m, msg);
    }
    assert!(
        b.lab_run_inflight && b.lab_state.last_run_report.is_some(),
        "HARNESS: (b) has a run in flight and a stored run before its last request"
    );
    mirror_then_update(&mut b, &mut m, req());
    let started_b = log_b.started_pairs();
    k.check(
        started_b == pairs(&["Binance:BTCUSDT", "Binance:BTCUSDT"]),
        format!(
            "(b) run_started pairs: {started_b:?}, want [\"Binance:BTCUSDT\", \
             \"Binance:BTCUSDT\"]"
        ),
    );
    let finished_b = log_b.finished();
    k.check(
        finished_b == 1,
        format!("(b) run_finished: {finished_b}, want 1"),
    );
    k.check(b.lab_run_inflight, "(b) a run is in flight".to_owned());
    k.check(
        progress_of(&b) == Some((15, 30)),
        format!("(b) progress {:?}, want Some((15, 30))", progress_of(&b)),
    );
    k.assert(
        "D1 (bug-log #279): update must ignore a LabRunRequested while a Lab run is in flight",
    );
}

/// D2 — D1 (a)'s twin with a completion between: the second request starts a second run.
#[test]
fn update_starts_a_second_run_after_the_first_completed() {
    let (mut c, log) = logged_lab();
    for msg in [req(), progress(), engine_error(), req()] {
        update(&mut c, msg);
    }
    let mut k = Clauses::default();
    let started = log.started_pairs();
    k.check(
        started == pairs(&["Binance:BTCUSDT", "Binance:BTCUSDT"]),
        format!("run_started pairs: {started:?}, want two \"Binance:BTCUSDT\""),
    );
    let finished = log.finished();
    k.check(finished == 1, format!("run_finished: {finished}, want 1"));
    k.check(c.lab_run_inflight, "a run is in flight".to_owned());
    k.check(
        progress_of(&c).is_none(),
        format!("progress {:?}, want None", progress_of(&c)),
    );
    k.check(
        c.lab_state.last_run_error.is_none(),
        format!(
            "last_run_error {:?}, want None (Retry clears it)",
            c.lab_state.last_run_error
        ),
    );
    k.assert("D2 (bug-log #279): a request after the completion must start a second run");
}

// ── G: the binary's order ───────────────────────────────────────────────────────────

/// G1 — two run requests in one batch start one run: one spawn, one `LabRun` Start with no End
/// (the first run's activity is not replaced), one `run_started`; from idle and on a Re-run.
#[test]
fn two_run_requests_in_one_batch_start_one_run() {
    let mut k = Clauses::default();

    let mut g = Rig::new();
    g.run(vec![req(), req()]);
    k.check(
        g.spawned_symbols() == ["BTCUSDT"] && g.spawned[0].strategy_id == "v0.sma",
        format!(
            "idle, after the batch: spawned {:?} ({:?}), want [BTCUSDT] (v0.sma)",
            g.spawned_symbols(),
            g.spawned
                .iter()
                .map(|c| c.strategy_id.as_str())
                .collect::<Vec<_>>()
        ),
    );
    k.check(
        g.dropped == 1,
        format!("idle, after the batch: dropped {}, want 1", g.dropped),
    );
    let tape = g.tape.phases();
    k.check(
        tape == [(ActivityKind::LabRun, Ph::Start)],
        format!("idle, after the batch: tape {tape:?}, want [(LabRun, Start)]"),
    );
    let started = g.log.started_pairs();
    k.check(
        started == pairs(&["Binance:BTCUSDT"]),
        format!("idle, after the batch: run_started pairs {started:?}, want [\"Binance:BTCUSDT\"]"),
    );
    k.check(
        g.c.lab_run_inflight && g.act.is_active(),
        format!(
            "idle, after the batch: in flight {} and the activity held {}, want both",
            g.c.lab_run_inflight,
            g.act.is_active()
        ),
    );
    g.step(ok(12, 2));
    let tape = g.tape.phases();
    k.check(
        tape == [(ActivityKind::LabRun, Ph::Success)],
        format!("idle, after the completion: tape {tape:?}, want [(LabRun, Success)]"),
    );
    let finished = g.log.finished();
    k.check(
        finished == 1,
        format!("idle, after the completion: run_finished {finished}, want 1"),
    );
    k.check(
        last_tuple(&g.c) == Some(t_a()) && last_trades(&g.c) == Some(12),
        format!(
            "idle, after the completion: last {:?} with {:?} trades, want T_A with 12",
            last_tuple(&g.c),
            last_trades(&g.c)
        ),
    );
    k.check(
        g.markers == [2] && !g.act.is_active(),
        format!(
            "idle, after the completion: markers {:?}, want [2]; activity held {}, want false",
            g.markers,
            g.act.is_active()
        ),
    );

    let mut r = Rig::new();
    r.run(vec![req(), ok(12, 2), req(), req(), ok(8, 0)]);
    k.check(
        r.spawned_symbols() == ["BTCUSDT", "BTCUSDT"],
        format!(
            "Re-run: spawned {:?}, want two BTCUSDT",
            r.spawned_symbols()
        ),
    );
    k.check(
        r.dropped == 1,
        format!("Re-run: dropped {}, want 1", r.dropped),
    );
    let tape = r.tape.phases();
    k.check(
        tape == [
            (ActivityKind::LabRun, Ph::Start),
            (ActivityKind::LabRun, Ph::Success),
            (ActivityKind::LabRun, Ph::Start),
            (ActivityKind::LabRun, Ph::Success),
        ],
        format!("Re-run: tape {tape:?}, want [Start, Success, Start, Success]"),
    );
    let started = r.log.started_pairs();
    k.check(
        started == pairs(&["Binance:BTCUSDT", "Binance:BTCUSDT"]),
        format!("Re-run: run_started pairs {started:?}, want two \"Binance:BTCUSDT\""),
    );
    let finished = r.log.finished();
    k.check(
        finished == 2,
        format!("Re-run: run_finished {finished}, want 2"),
    );
    k.check(
        last_tuple(&r.c) == Some(t_a())
            && last_trades(&r.c) == Some(8)
            && prev_tuple(&r.c) == Some(t_a())
            && prev_trades(&r.c) == Some(12),
        format!(
            "Re-run: last {:?} with {:?} trades, prev {:?} with {:?}; want T_A with 8, T_A with 12",
            last_tuple(&r.c),
            last_trades(&r.c),
            prev_tuple(&r.c),
            prev_trades(&r.c)
        ),
    );
    k.check(
        r.markers == [2] && !r.act.is_active(),
        format!(
            "Re-run: markers {:?}, want [2]; activity held {}, want false",
            r.markers,
            r.act.is_active()
        ),
    );
    k.assert(
        "G1 (bug-log #279): two run requests in one batch must start one run, from idle and on a \
         Re-run",
    );
}

/// G2 — G1's twin, a completion between the two requests: the second request starts a second
/// run, after a run that completed `Ok` (Re-run), `Err` (Retry) or was stopped (Run again).
#[test]
fn a_run_request_after_the_run_completed_starts_a_second_run() {
    let mut k = Clauses::default();
    for (case, between, end) in [
        ("Re-run", vec![ok(12, 2)], Ph::Success),
        (
            "Retry",
            vec![engine_error()],
            Ph::Failed(ENGINE_ERROR.to_owned()),
        ),
        (
            "Run again",
            vec![Message::LabRunStopRequested, stopped()],
            Ph::Cancelled,
        ),
    ] {
        let mut g = Rig::new();
        g.step(req());
        g.run(between);
        g.step(req());
        k.check(
            g.spawned.len() == 2 && g.dropped == 0,
            format!(
                "{case}: spawned {}, dropped {}; want 2 and 0",
                g.spawned.len(),
                g.dropped
            ),
        );
        let tape = g.tape.phases();
        let want = [
            (ActivityKind::LabRun, Ph::Start),
            (ActivityKind::LabRun, end),
            (ActivityKind::LabRun, Ph::Start),
        ];
        k.check(
            tape == want,
            format!("{case}: tape {tape:?}, want {want:?}"),
        );
        let started = g.log.started_pairs();
        k.check(
            started.len() == 2,
            format!("{case}: run_started pairs {started:?}, want two"),
        );
        let finished = g.log.finished();
        k.check(
            finished == 1,
            format!("{case}: run_finished {finished}, want 1"),
        );
        k.check(
            g.c.lab_run_inflight && g.act.is_active(),
            format!(
                "{case}: in flight {} and the activity held {}, want both",
                g.c.lab_run_inflight,
                g.act.is_active()
            ),
        );
        k.check(
            g.c.lab_state.last_run_error.is_none() && !g.c.lab_state.last_run_cancelled,
            format!(
                "{case}: last_run_error {:?} and last_run_cancelled {}, want None and false",
                g.c.lab_state.last_run_error, g.c.lab_state.last_run_cancelled
            ),
        );
    }
    k.assert(
        "G2 (bug-log #279): a run request after the run completed must start a second run, for \
         Re-run, Retry and Run again",
    );
}

/// G3 — the mirror half: a pair clicked between two batched run requests leaves the run keyed to
/// the first request, so it is stored under T_A and not drawn under ETHUSDT.
#[test]
fn a_pair_clicked_between_two_batched_run_requests_leaves_the_run_keyed_to_the_first() {
    let mut g = Rig::new();
    g.run(vec![req(), to_eth(), req(), ok(12, 2)]);
    let mut k = Clauses::default();
    k.check(
        g.spawned_symbols() == ["BTCUSDT"] && g.dropped == 1,
        format!(
            "spawned {:?}, dropped {}; want [BTCUSDT] and 1",
            g.spawned_symbols(),
            g.dropped
        ),
    );
    let started = g.log.started_pairs();
    k.check(
        started == pairs(&["Binance:BTCUSDT"]),
        format!("run_started pairs {started:?}, want [\"Binance:BTCUSDT\"]"),
    );
    k.check(
        last_tuple(&g.c) == Some(t_a()) && last_trades(&g.c) == Some(12),
        format!(
            "last {:?} with {:?} trades, want T_A with 12",
            last_tuple(&g.c),
            last_trades(&g.c)
        ),
    );
    let on_screen = g.c.lab_state.last_run_on_screen().is_some();
    k.check(
        !on_screen && g.markers.is_empty(),
        format!(
            "drawn under ETHUSDT {on_screen}, markers {:?}; want false and []",
            g.markers
        ),
    );
    k.assert(
        "G3 (bug-log #279): a pair clicked between two batched run requests must leave the run \
         keyed to the first",
    );
}

/// G4 — G3's twin, the completion before the second request: the second request runs the new
/// pair, stored under T_B and drawn.
#[test]
fn a_pair_clicked_and_a_run_requested_after_the_completion_runs_the_new_pair() {
    let mut g = Rig::new();
    g.run(vec![req(), to_eth(), ok(12, 2), req(), ok(8, 0)]);
    let mut k = Clauses::default();
    k.check(
        g.spawned_symbols() == ["BTCUSDT", "ETHUSDT"] && g.dropped == 0,
        format!(
            "spawned {:?}, dropped {}; want [BTCUSDT, ETHUSDT] and 0",
            g.spawned_symbols(),
            g.dropped
        ),
    );
    let started = g.log.started_pairs();
    k.check(
        started == pairs(&["Binance:BTCUSDT", "Binance:ETHUSDT"]),
        format!("run_started pairs {started:?}, want [Binance:BTCUSDT, Binance:ETHUSDT]"),
    );
    let on_screen =
        g.c.lab_state
            .last_run_on_screen()
            .map(|m| m.kpis.trade_count);
    k.check(
        last_tuple(&g.c) == Some(t_b()) && last_trades(&g.c) == Some(8) && on_screen == Some(8),
        format!(
            "last {:?} with {:?} trades, on screen {on_screen:?}; want T_B with 8, on screen",
            last_tuple(&g.c),
            last_trades(&g.c)
        ),
    );
    k.check(
        prev_tuple(&g.c) == Some(t_a()) && prev_trades(&g.c) == Some(12),
        format!(
            "prev {:?} with {:?} trades, want T_A with 12",
            prev_tuple(&g.c),
            prev_trades(&g.c)
        ),
    );
    k.assert("G4 (bug-log #279): a run requested after the completion must run the pair on screen");
}

// ── W1: the binary's door ──────────────────────────────────────────────────────────

/// `src` blanked by `source_guard::code_only`, flattened whitespace-free with each byte tagged
/// by its source line, and cut at its single `mod tests {` (`lab_run_mirror_keying.rs`'s
/// `production_flat`, the `#224` W1 recipe).
fn production_flat(src: &str, file: &str) -> (String, Vec<usize>) {
    let code = source_guard::code_only(src);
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
        "HARNESS: {file} must hold exactly one `mod tests {{`, at line(s) {:?}",
        cuts.iter().map(|&i| line_of[i]).collect::<Vec<_>>()
    );
    flat.truncate(cuts[0]);
    (flat, line_of)
}

/// Count each needle in `production`, report `[ok]`/`[RED]` with its line numbers
/// (`lab_run_mirror_keying.rs`'s `needle_report`).
fn needle_report(production: &str, line_of: &[usize], needles: &[(&str, usize)]) -> Clauses {
    let mut k = Clauses::default();
    for &(needle, want) in needles {
        let hits: Vec<usize> = production
            .match_indices(needle)
            .map(|(i, _)| line_of[i])
            .collect();
        k.check(
            hits.len() == want,
            format!(
                "`{needle}` {} time(s) at line(s) {hits:?}, want {want}",
                hits.len()
            ),
        );
    }
    k
}

/// `AppState::update`'s header, flattened.
const UPDATE_HEADER: &str = "fnupdate(&mutself,msg:Message)->iced::Task<Message>{";

/// W1 — the binary drops a `LabRunRequested` while a Lab run is in flight at its door (`#190`
/// wiring): it calls `is_lab_run_request_while_in_flight(` once, as `update`'s first statement,
/// returning `iced::Task::none()`, so no consumer of the message (the run mirror, the config
/// build, the spawn branch) runs before it; `return` occurs exactly once between `update`'s
/// header and `training_activity.observe(&msg);`, so the door is `update`'s only early return
/// before its observers (`#263`'s W1 pins the straight line from there to `update`); and the
/// binary keeps no in-flight definition of its own (`lab_run_inflight` 0), and no `r#`.
///
/// Declared trade-offs: `lab_run_inflight` 0 counts every production reader in the binary, so a
/// future unrelated reader raises the count in the same commit, deliberately (`#246` W2's
/// precedent); narrowing it to one spelling would pass any other spelling of a second
/// definition. The `return` count is a substring count over code, so an identifier holding
/// `return` would count, and a `return` inside a closure before the observers would red this
/// test although it returns from the closure only.
#[test]
fn the_binary_drops_a_run_request_while_a_lab_run_is_in_flight_at_its_door() {
    let (production, line_of) = production_flat(COCKPIT_LIVE_SRC, "cockpit_live.rs");
    assert_eq!(
        production.matches(UPDATE_HEADER).count(),
        1,
        "HARNESS: cockpit_live.rs holds one `fn update(&mut self, msg: Message) -> \
         iced::Task<Message> {{`"
    );
    let mut k = needle_report(
        &production,
        &line_of,
        &[
            ("is_lab_run_request_while_in_flight(", 1),
            (
                "fnupdate(&mutself,msg:Message)->iced::Task<Message>{\
                 ifui::lab::runner::is_lab_run_request_while_in_flight(&self.cockpit,&msg){\
                 returniced::Task::none();}",
                1,
            ),
            ("lab_run_inflight", 0),
            ("r#", 0),
        ],
    );
    let observe = "training_activity.observe(&msg);";
    let region = production.find(UPDATE_HEADER).and_then(|at| {
        production[at..]
            .find(observe)
            .map(|len| (at, &production[at..at + len]))
    });
    match region {
        Some((at, text)) => {
            let returns: Vec<usize> = text
                .match_indices("return")
                .map(|(i, _)| line_of[at + i])
                .collect();
            k.check(
                returns.len() == 1,
                format!(
                    "`return` {} time(s) between `update`'s header (line {}) and `{observe}`, at \
                     line(s) {returns:?}, want 1 (the door)",
                    returns.len(),
                    line_of[at]
                ),
            );
        }
        None => k.check(
            false,
            format!("`update`'s header followed by `{observe}` exists"),
        ),
    }
    k.assert(
        "W1 (bug-log #279): cockpit_live.rs must drop a LabRunRequested while a Lab run is in \
         flight as update's first statement, through ui::lab::runner::\
         is_lab_run_request_while_in_flight, with no other early return before its observers",
    );
}
