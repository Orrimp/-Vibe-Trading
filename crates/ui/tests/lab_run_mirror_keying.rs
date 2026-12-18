//! bug-log `#246` (ADR-0055 D10) — a Lab run's result is keyed to the tuple it was REQUESTED
//! for and drawn only under it, at the event layer, through the production
//! `ui::lab::run_mirror::LabRunMirror` and the production `ui::state::update`; since bug-log
//! `#278` (ADR-0055 D10.7), also that the Lab chart's coin is the Lab's pair after every pair
//! writer and both binaries' boot (K1-K9, W3, W4); since bug-log `#274` (ADR-0055 D10.8), also
//! that a run's outcome (its error, notice or Stop, and the Run button's Retry or Cancelled) is
//! drawn only under that tuple (O1-O12, W5); since bug-log `#275` (ADR-0055 D10.9), also that a
//! run's fills are drawn only while its result is (F1-F7, W6, W7); since bug-log `#276`
//! (ADR-0055 D10.10), also that a run's SMA windows are part of its tuple, so a run, its outcome
//! and its fills are drawn only under the windows it ran (S1-S8, W8-W10); since bug-logs `#337`
//! and `#338` (ADR-0055 D10.11), also that a run's result is drawn with its own fills or none,
//! never the live ledger's, and that the two keep their own slots (N1-N6); since bug-log `#351`
//! (ADR-0055 D10.12), also that the live strategy's signals are drawn only while no run's
//! result is on screen (G1-G5, W11); since bug-log `#352` (ADR-0055 D10.13), also that the
//! Lab's "Open position" tile draws "—" while a run's result is on screen and the paper loop's
//! position only while none is (V1-V4, W12).
//!
//! ## The bug
//!
//! The live binary stored a completed run's `RunReportMirror` under the tuple on screen when
//! the run COMPLETED (a snapshot taken before `update` applied the completion, lab-end-to-end-v2
//! K3). The selectors stay live during a run, so a strategy, pair, range or source changed
//! mid-run cleared both mirrors, and the completion then stored the old run under the NEW
//! tuple: the Lab drew its KPI strip, "Re-run", bars, position curve, equity curve and fills
//! under the new selection, and the next run there paired with it in the delta badge.
//!
//! ## What this file drives
//!
//! [`step`] replays the binary's order (`bin/cockpit_live.rs`, pinned by W1): `observe` once per
//! message the `#279` door admits, as one unconditional statement before `update`; then `update`;
//! then, when `observe` returned a message, that message through `step` again, as iced runs the
//! binary's returned `Task::done` through `AppState::update`. The test calls no clock:
//! `observe`'s clock is `OffsetDateTime::UNIX_EPOCH`, a constant. Since bug-log `#279` the binary
//! first drops a `LabRunRequested` while a run is in flight. No sequence here sends one, so
//! [`step`] omits that door; `lab_run_request_guard.rs` and `lab_run_mirror_render.rs` (L8, L9)
//! replay it.
//!
//! Base ([`configured`]): `Cockpit::new()`, then `LabSelectPrimaryStrategy(v0.sma)`,
//! `LabSelectPair(Binance, BTCUSDT)` and `LabSelectRange(Preset(H1_2024))` through `update`;
//! the source stays the default Synthetic. T_A is that tuple, T_B its ETHUSDT twin, both built
//! with `LabTuple::new` from literals, never with `LabState::tuple()`, the code under test (their
//! SMA windows are the defaults, written literally as 20/50 since bug-log `#276`). No
//! `lab_state_path`, so nothing is persisted, and no session log is armed (bug-log `#259`).
//!
//! ## Tests
//!
//! | test | what it pins |
//! |---|---|
//! | M1 | a run completed under its own tuple is stored, drawn and its fills load |
//! | M2-M5 | M1's twins with one mid-run click (strategy, pair, range, source): the run is stored under T_A, not drawn, and no fills load |
//! | M6 | M3's twin with one more click: a tuple that came back before the completion draws the run (keyed to the request, gated at read; not "discard any run whose selection moved") |
//! | M7 | an `Err` stores nothing and releases the tuple: a later unrequested `Ok` stores nothing (R2.3, `#187`) |
//! | M8 | a second run of one tuple moves the first into `prev` (the badge's precondition) |
//! | M9 | M8's twin with a mid-run click in the first run: the second run is not paired with it |
//! | M10 | nothing is stored without a requested tuple: (a) a completion with no request, (b) a request with no pair whose pair is chosen before the completion |
//! | M11 | M7's twin: an `Ok` releases the tuple too |
//! | W1 | the binary calls `lab_run_mirror.observe` as one unconditional statement right before `#224`'s, and returns its markers as a top-level statement, and keeps nothing of the old store |
//! | W2 | the Lab view reads the last run only through `last_run_on_screen()` (8 readers since bug-log `#352`) and builds no `LabTuple` of its own |
//! | K1 | bug-log `#278` (ADR-0055 D10.7): `screens::lab::chart_pair` is the Lab's pair, else `selected_symbol`, else the universe's first pair, one case per fallback |
//! | K2, K3 | a Compare cell's press (`OpenLabFromCompare`) and an empty cell's "Run" (`RunInLabFromCompare`) move the chart to the cell's coin with the pair and Run |
//! | K4 | a restored pair (the real `Cockpit::boot` over a tempdir session file) is the chart's coin whatever the binary's boot sets `selected_symbol` to; `Fresh` draws the cold start's pair |
//! | K5 | `SelectSymbol` changes the chart's coin only for a Lab with no pair |
//! | K6, K7 | controls: the pair chip and a leaderboard Inspect move the chart (they write both fields) |
//! | K8 | "Open in Lab" keeps the chart on the Lab's pair; its cold twin seeds the cold start's |
//! | K9 | the fixtures `cockpit` draws its `selected_symbol` until its Lab has a pair, then each press's coin |
//! | W3 | the Lab view reads its coin once, through `chart_pair`, whose definition is the Lab's pair first |
//! | W4 | both binaries' boot sets `selected_symbol` after the boot (the lines K4 and K9 copy), and neither binary's production code writes `lab_state.pair` (reads allowed: `lab_pair_writes`) |
//! | O1 | bug-log `#274` (ADR-0055 D10.8): a failed run under its own tuple draws its error and "Retry" (the populated state, the detector for O2-O5) |
//! | O2-O5 | O1's twins with one mid-run click (strategy, pair, range, source): the error is classified and kept, and nothing of it is drawn ("Run", not "Retry") |
//! | O6 | the switch back: a failed run's error and "Retry" are drawn again when its tuple comes back, whether the click came mid-run or after the completion (the post-completion form) |
//! | O7 | a no-data notice is drawn under its run's tuple only, and again when that tuple comes back; the expected text is derived from `strings` |
//! | O8 | a Stop's "Cancelled — Run again" is drawn under its run's tuple only, and again when that tuple comes back |
//! | O9 | a completion with no run in flight draws no outcome: (a) alone, (b) after a completed run, whose result stays ("Re-run") |
//! | O10 | an accepted request clears the outcome and keys the next; a refused one (`#300`, no pair) keys nothing and keeps the last |
//! | O11 | a run's outcome and its result share its requested tuple (`last_run_tuple` = `last_run_report.tuple`), with or without a mid-run click (`#275`'s cross-pin) |
//! | O12 | the `#325` form: a Compare run whose request the `#279` door drops leaves the in-flight run's error undrawn under the cell's tuple |
//! | W5 | the Lab view reads the outcome only through `LabState`'s `_on_screen` accessors, builds the Run button's state only through `run_state` and draws that state |
//! | F1 | bug-log `#275` (ADR-0055 D10.9): a run completed under its own tuple tags the chart's markers with the id of the result it stored (`LabRunId`), and the Lab draws them (`Cockpit::chart_markers_on_screen`) |
//! | F2 | every tuple writer after a completed run (strategy, range, source, pair, Open in Lab, Inspect, a Compare press, a committing Custom keystroke) hides its fills with its result; a Custom draft keystroke and a screen round trip keep both (the `#161` partners); the slot still holds the fills, hidden, not cleared |
//! | F3 | the run's tuple coming back (a strategy away and back, an Open in Lab of the strategy on screen) redraws none of its fills, as it redraws none of its KPIs |
//! | F4 | F2's partner in provenance: the live ledger's fills (`ChartMarkersLoaded`, with no run and after a run) and a boot seed carry no run and survive a strategy change |
//! | F5 | a later run on another tuple, with no fills, draws none of an earlier run's |
//! | F6 | review round: a later run of the SAME tuple with no fills (a plain re-run, a slow-SMA edit that keeps the windows then a re-run, one that changes them then a re-run (another tuple of the selection since `#276`), a re-run through a second `LabRunMirror`) draws none of an earlier run's; run 2's result has an id of its own; F1's `#161` partner in the run dimension (0 against 2) |
//! | F7 | review round: a re-run of the tuple completed off screen after a strategy change leaves `last_run_report` holding it while another tuple is on screen, and nothing is drawn (the gate reads the result on screen, not the last stored one) |
//! | W6 | only `lab/run_mirror.rs` builds `LabRunMarkersLoaded`; both binaries still dispatch `ChartMarkersLoaded` (the ledger's fetch, the fixtures reseed); no production source under `crates/ui/src` outside `state.rs` and `lab/run_mirror.rs` names the variant or the run slot (`chart_run_markers`, the tag's successor since bug-log `#338`), and `state.rs` assigns the run slot once (`chart_run_markers =`, that arm) |
//! | W7 | the Lab view reads the chart's markers only through `chart_markers_on_screen()` and never reads the run slot |
//! | S1 | bug-log `#276` (ADR-0055 D10.10): an SMA edit after a completed run hides it (its trades, fills and "Re-run"; stored, not cleared) exactly when it changes the committed windows; a draft keystroke (`1`, `abc`, `600`) keeps the committed window and `""` resets it, each row's windows declared from its input |
//! | S2 | the windows coming back redraw the run (the middle step asserted hidden and stored) |
//! | S3 | a mid-run SMA edit stores the run under the windows it was requested with and hides it, but dispatches its fills (its selection is on screen), tagged and hidden until the windows come back; partner: a mid-run range change dispatches nothing |
//! | S4 | a failed run's error is keyed to its windows: hidden after a mid-run edit, drawn when they come back; partner: no edit, drawn |
//! | S5 | an SMA edit hides a run only of a strategy whose run reads the windows (the engine's SMA arm and its aliases, a Compare press on one of them); the others key and send none |
//! | S6 | Run sends the engine the windows the key holds (`lab_run_config` and `tuple()` read `LabState::sma_windows`) |
//! | S7 | an SMA A/B pairs for the delta badge: two runs of one selection and two tuples |
//! | S8 | a run stored off screen by a mid-run SMA edit pairs with the next run of its selection |
//! | W8 | the engine arm that reads the windows is the one `SmaWindows::read_by` names: its alias list is `v0.sma`'s dir's, and it is the engine's only reader of `cfg.sma_fast_len`/`cfg.sma_slow_len` |
//! | W9 | the key and the run read one definition of the windows (`LabState::sma_windows`; `lab_run_config` reads neither raw field) |
//! | W10 | the view pairs the badge on `same_selection` and draws the editor by `read_by`; each SMA arm goes through `sma_window_after`; the run mirror dispatches on the selection |
//! | N1 | bug-log `#337` (ADR-0055 D10.11): a completed run with no fills draws none of the ledger's fills (fetched before or after it) or a seed's; partner: the same slot with no run draws them |
//! | N2 | bug-log `#338`: a ledger message after a completed run (a fetch, a failed fetch, `SelectSymbol`) writes the ledger's slot alone and leaves the run's fills drawn; control: a fetch before the run, outranked (it pins T338-P1; the drawn count's `#161` partner is F4 (b), where a tuple writer after the same late fetch draws the ledger's 3); the moment before the run's markers message draws nothing |
//! | N3 | bug-log `#338`: every tuple writer after a run draws the ledger's fills again (fetched before the run), the run's kept in their slot; partner: no fetch, none |
//! | N4 | bug-log `#338`: a hovered fill is read from the fills the Lab draws (the run's while its result is on screen); partner: no run, the ledger's |
//! | N5 | bug-log `#338` with D10.10: an SMA edit that hides a run (after its completion, or mid-run) draws the ledger's fills until the windows come back, then the run's own; partner: no fetch, none |
//! | N6 | bug-log `#338` (the `#336` note): a failed or no-data re-run of the same tuple keeps the earlier run's result and its own fills drawn, and its request clears no slot; partner: a re-run with no fills, whose own result draws none (F6) |
//! | G1 | bug-log `#351` (ADR-0055 D10.12): a run's result on screen draws none of the live ledger's signals (fetched before or after it, beside a run with fills or none), and the slot keeps them; partner: the same messages with no run draw them |
//! | G2 | bug-log `#351`: every tuple writer that drops a run's result (N3's six, the pair chip, a Custom-range commit) draws the ledger's signals again (fetched before the run); partner: no fetch, none |
//! | G3 | bug-log `#351` with D10.10: an SMA edit that hides a run (after its completion, or mid-run) draws the ledger's signals, and the windows coming back draw none again; partner: no fetch, none |
//! | G4 | bug-log `#351`: a hovered `Signal(2)` is read from the signals the Lab draws: none while a run's result is on screen, the ledger's while an SMA edit hides it, none when the windows come back; partner: no run, the ledger's |
//! | G5 | bug-log `#351`: the ghost layer follows the result on screen, not the run's flight or outcome: a first run in flight, a failed, a no-data and a stopped first run draw the signals; a re-run in flight, a failed, a no-data and a stopped re-run, the earlier result kept, draw none |
//! | W11 | bug-log `#351`: the Lab view reads the signals only through `chart_signals_on_screen()` |
//! | V1 | bug-log `#352` (ADR-0055 D10.13): a run's result on screen draws "—" in the "Open position" tile, whatever the paper loop holds (refreshed before or after it, beside a run with fills or none), and the slot keeps the rows; partner: the same messages with no run draw the paper loop's BTCUSDT row |
//! | V2 | bug-log `#352`: every tuple writer that drops a run's result (N3's six, the pair chip, a Custom-range commit) draws the paper loop's row on the chart's coin again (ETHUSDT after the pair chip); partner: no refresh, none |
//! | V3 | bug-log `#352` with D10.10: an SMA edit that hides a run (after its completion, or mid-run) draws the paper loop's row, and the windows coming back draw "—" again; partner: no refresh, none |
//! | V4 | bug-log `#352`: the tile follows the result on screen, not the run's flight or outcome: a first run in flight, failed, no-data or stopped draws the paper row; a re-run in flight, failed, no-data or stopped, the earlier result kept, draws "—" |
//! | W12 | bug-log `#352`: the Lab view reads the paper loop's positions only through `screens::lab::position_tile`, whose definition is the gate, and draws `KPI_DASH_PLACEHOLDER` for a run's result |
//!
//! K2-K8 check three things after each message ([`coin_clauses`]): the chart's coin, the Lab's
//! pair and the run `lab_run_config` builds (venue and symbol), each expected value derived from
//! the message or the fixture, never measured off the subject. [`split`] is [`configured`] with
//! the Lab's pair on ETHUSDT and `selected_symbol` left on BTCUSDT, the shape a Compare press, a
//! restore or a kept pair leaves.
//!
//! The O-tests (bug-log `#274`) read what the Lab draws through the production readers
//! ([`drawn`]: `LabState::last_run_error_on_screen`, `last_run_notice_on_screen`,
//! `last_run_cancelled_on_screen` and `ui::screens::lab::run_state`), each expected value derived
//! from the fixture, the message or `strings`, never read off the subject. No sequence sends a
//! `LabRunRequested` while a run is in flight. O12 sends no chained request: it asserts that the
//! binary's door would drop it.
//!
//! The F-tests (bug-log `#275`) read what the Lab draws of the chart's markers through the
//! production gate ([`markers_drawn`]: `Cockpit::chart_markers_on_screen`, before the view's coin
//! filter, which every fill here passes: they are all BTCUSDT and so is the chart), and the two
//! slots themselves (since bug-log `#338`: [`markers_len`], the live ledger's `chart_markers`;
//! [`run_tag`] and [`run_len`], the run's `chart_run_markers`, against the stored result's id
//! [`last_run`]), so a "drawn nothing" clause is not vacuous.
//!
//! The T-T4 probes (T246-P1..P19, H1..H3) and their measured red sets are recorded in bug-log
//! `#246`; the `#278` probes (T278-R0, P1-P11, HK1) in bug-log `#278`; the `#274` probes (T274-R0,
//! P2-P14, TH2) in bug-log `#274`; the `#275` probes (T275-R0, P1-P9, H3, the review round's
//! Q1-Q5 and the orchestrator's O1, O2) in bug-log `#275`; the `#276` probes (T276-R0, P1-P19,
//! H1) in bug-log `#276`; the `#337`/`#338` probes (T337-R0, P1-P4, T338-R0, P1-P6, TK1) in
//! bug-log `#337`; the `#351` probes (T351-R0, P1-P12, TK1) in bug-log `#351`; the `#352` probes
//! (T352-R0, P1-P11, TK1) in bug-log `#352`. No cfg on any item: both CI legs list 74
//! (`scripts/ci_test_target_counts.py`).

#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "source_guard/mod.rs"]
mod source_guard;

use std::sync::Arc;

use rust_decimal::Decimal;
use smol_str::SmolStr;
use time::OffsetDateTime;
use trading_core::{StrategyId, Symbol, Venue};
use ui::lab::equity_loader::{LabTuple, SmaWindows};
use ui::lab::persistence::RestoreOutcome;
use ui::lab::run_mirror::LabRunMirror;
use ui::lab::runner::{LabRunId, RunSummary, preload_notice};
use ui::lab::state::{DateRange, LabDataSource, LabState, Preset};
use ui::leaderboard::LeaderboardLookback;
use ui::screens::lab::run_state;
use ui::state::{ChartMarkerIndex, Cockpit, Message, PanelState, Screen, update};
use ui::widgets::run_button::RunState;

/// The binaries' sources and the Lab view's, read at compile time (a build input of this target).
const COCKPIT_LIVE_SRC: &str = include_str!("../src/bin/cockpit_live.rs");
const COCKPIT_SRC: &str = include_str!("../src/bin/cockpit.rs");
const LAB_VIEW_SRC: &str = include_str!("../src/screens/lab.rs");
/// The run mirror's source (W6, bug-log `#275`).
const RUN_MIRROR_SRC: &str = include_str!("../src/lab/run_mirror.rs");
/// The engine's source (W8, bug-log `#276`): the arm that reads a run's SMA windows
/// (`forward_launch_ticket.rs`'s precedent for a sibling crate's source).
const ENGINE_SRC: &str = include_str!("../../backtest/src/engine.rs");
/// The Lab state's and the runner's sources (W9, bug-log `#276`).
const LAB_STATE_SRC: &str = include_str!("../src/lab/state.rs");
const RUNNER_SRC: &str = include_str!("../src/lab/runner.rs");
/// `state.rs`'s source (W10, bug-log `#276`; `lab_run_request_guard.rs`'s precedent).
const STATE_SRC: &str = include_str!("../src/state.rs");

fn t_a() -> LabTuple {
    LabTuple::new(
        &StrategyId::new("v0.sma"),
        Venue::Binance,
        &Symbol::new("BTCUSDT"),
        DateRange::Preset(Preset::H1_2024),
        LabDataSource::Synthetic,
        Some(SmaWindows { fast: 20, slow: 50 }),
    )
}

fn t_b() -> LabTuple {
    LabTuple::new(
        &StrategyId::new("v0.sma"),
        Venue::Binance,
        &Symbol::new("ETHUSDT"),
        DateRange::Preset(Preset::H1_2024),
        LabDataSource::Synthetic,
        Some(SmaWindows { fast: 20, slow: 50 }),
    )
}

/// The base cockpit (module doc): T_A on screen, no run.
fn configured() -> Cockpit {
    let mut c = Cockpit::new();
    update(
        &mut c,
        Message::LabSelectPrimaryStrategy(StrategyId::new("v0.sma")),
    );
    update(
        &mut c,
        Message::LabSelectPair(Venue::Binance, Symbol::new("BTCUSDT")),
    );
    update(
        &mut c,
        Message::LabSelectRange(DateRange::Preset(Preset::H1_2024)),
    );
    assert_eq!(
        c.lab_state.data_source,
        LabDataSource::Synthetic,
        "HARNESS: the base source is the default Synthetic"
    );
    assert!(
        c.lab_state_path.is_none() && c.session_log.is_none(),
        "HARNESS: the base cockpit persists nothing and logs nothing"
    );
    c
}

/// One message in the binary's order (module doc). Returns the fill count of a returned
/// `LabRunMarkersLoaded` (bug-log `#275`); any other returned message fails.
fn step(c: &mut Cockpit, m: &mut LabRunMirror, msg: Message) -> Option<usize> {
    let mk = m.observe(&mut c.lab_state, &msg, || OffsetDateTime::UNIX_EPOCH);
    update(c, msg);
    match mk {
        None => None,
        Some(Message::LabRunMarkersLoaded { run, fills }) => {
            let n = fills.len();
            let inner = step(c, m, Message::LabRunMarkersLoaded { run, fills });
            assert_eq!(
                inner, None,
                "the returned markers message, fed back, must return nothing"
            );
            Some(n)
        }
        Some(other) => panic!("observe returned {other:?}; only LabRunMarkersLoaded is allowed"),
    }
}

/// A run summary told apart by `trades` (`kpis.trade_count`), with `fills` BTCUSDT fills.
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
        fills: ui::fixtures::synthetic_fills_for(Venue::Binance, &Symbol::new("BTCUSDT"), fills),
        kpis,
        bars: Arc::new(Vec::new()),
        position_curve: Vec::new(),
    }
}

fn ok(trades: usize, fills: usize) -> Message {
    Message::LabRunCompleted(Ok(summary(trades, fills)))
}

/// `Some(len)` when the live ledger's slot (`chart_markers`) is `Ready` (bug-log `#338`: a run's
/// fills are in [`run_len`]'s slot).
fn markers_len(c: &Cockpit) -> Option<usize> {
    match &c.chart_markers {
        PanelState::Ready(v) => Some(v.len()),
        _ => None,
    }
}

/// The id the run slot holds its fills under (`chart_run_markers`, bug-log `#338`).
fn run_tag(c: &Cockpit) -> Option<LabRunId> {
    c.chart_run_markers.as_ref().map(|(run, _)| *run)
}

/// `Some(len)` when the run slot holds a run's fills (`chart_run_markers`, bug-log `#338`).
fn run_len(c: &Cockpit) -> Option<usize> {
    c.chart_run_markers.as_ref().map(|(_, fills)| fills.len())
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

fn on_screen_trades(c: &Cockpit) -> Option<usize> {
    c.lab_state.last_run_on_screen().map(|m| m.kpis.trade_count)
}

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
    /// Take `other`'s clauses (W6 reads several files).
    fn absorb(&mut self, other: Clauses) {
        self.red += other.red;
        self.lines.extend(other.lines);
    }
    fn assert(self, what: &str) {
        assert!(
            !self.lines.is_empty() && self.red == 0,
            "{what}:\n  {}",
            self.lines.join("\n  ")
        );
    }
}

/// M1 — the populated state: a run completed under its own tuple is stored under it, drawn,
/// and its fills load.
#[test]
fn a_run_completed_under_its_own_tuple_is_drawn_and_its_fills_load() {
    let mut c = configured();
    let mut m = LabRunMirror::default();
    step(&mut c, &mut m, Message::LabRunRequested);
    let markers = step(&mut c, &mut m, ok(12, 2));
    let mut k = Clauses::default();
    k.check(
        last_tuple(&c) == Some(t_a()),
        format!("last_run_report.tuple == T_A: {:?}", last_tuple(&c)),
    );
    k.check(
        on_screen_trades(&c) == Some(12),
        format!(
            "last_run_on_screen() trade_count == Some(12): {:?}",
            on_screen_trades(&c)
        ),
    );
    k.check(
        markers == Some(2),
        format!("the completion returned the run's 2 fills: {markers:?}"),
    );
    k.check(
        run_len(&c) == Some(2) && markers_len(&c).is_none(),
        format!(
            "the run slot holds the 2 fills, the ledger's none: run {:?}, ledger {:?}",
            run_len(&c),
            markers_len(&c)
        ),
    );
    k.assert("M1 (bug-log #246): a run completed under its own tuple is drawn");
}

/// M2-M5's shared body: Requested, `click`, then `Completed(Ok(12, 2))`.
fn a_mid_run_click_leaves_the_run_keyed_to_its_request(click: Message, name: &str) {
    let mut c = configured();
    let mut m = LabRunMirror::default();
    step(&mut c, &mut m, Message::LabRunRequested);
    step(&mut c, &mut m, click);
    let markers_before = (markers_len(&c), run_len(&c));
    let markers = step(&mut c, &mut m, ok(12, 2));
    let mut k = Clauses::default();
    k.check(
        last_tuple(&c) == Some(t_a()) && last_trades(&c) == Some(12),
        format!(
            "stored under its own tuple: last_run_report.tuple == T_A ({:?}) with trade_count 12 \
             ({:?})",
            last_tuple(&c),
            last_trades(&c)
        ),
    );
    k.check(
        c.lab_state.last_run_on_screen().is_none(),
        format!("last_run_on_screen() is None: {:?}", on_screen_trades(&c)),
    );
    k.check(
        markers.is_none(),
        format!("the completion returned no markers: {markers:?}"),
    );
    k.check(
        (markers_len(&c), run_len(&c)) == markers_before,
        format!(
            "both slots (ledger, run) unchanged by the completion: {:?}, before \
             {markers_before:?}",
            (markers_len(&c), run_len(&c))
        ),
    );
    k.assert(&format!(
        "{name} (bug-log #246): a run whose selection changed mid-run is stored under the tuple \
         it was requested for and not drawn"
    ));
}

/// M2 — M1's twin: one mid-run strategy click.
#[test]
fn a_strategy_changed_mid_run_leaves_the_run_keyed_to_its_request_and_undrawn() {
    a_mid_run_click_leaves_the_run_keyed_to_its_request(
        Message::LabSelectPrimaryStrategy(StrategyId::new("v1.momentum")),
        "M2",
    );
}

/// M3 — the bug-log's scenario: one mid-run pair click.
#[test]
fn a_pair_changed_mid_run_leaves_the_run_keyed_to_its_request_and_undrawn() {
    a_mid_run_click_leaves_the_run_keyed_to_its_request(
        Message::LabSelectPair(Venue::Binance, Symbol::new("ETHUSDT")),
        "M3",
    );
}

/// M4 — one mid-run range click.
#[test]
fn a_range_changed_mid_run_leaves_the_run_keyed_to_its_request_and_undrawn() {
    a_mid_run_click_leaves_the_run_keyed_to_its_request(
        Message::LabSelectRange(DateRange::Preset(Preset::H2_2024)),
        "M4",
    );
}

/// M5 — one mid-run source click (its arm probes the crate-relative `data/yahoo`, not an
/// operator directory).
#[test]
fn a_source_changed_mid_run_leaves_the_run_keyed_to_its_request_and_undrawn() {
    a_mid_run_click_leaves_the_run_keyed_to_its_request(
        Message::LabSelectDataSource(LabDataSource::YahooCache),
        "M5",
    );
}

/// M6 — M3's twin with one more click: the tuple came back before the completion, so the run
/// is drawn, as M1's.
#[test]
fn a_run_whose_tuple_came_back_before_it_completed_is_drawn() {
    let mut c = configured();
    let mut m = LabRunMirror::default();
    step(&mut c, &mut m, Message::LabRunRequested);
    step(
        &mut c,
        &mut m,
        Message::LabSelectPair(Venue::Binance, Symbol::new("ETHUSDT")),
    );
    step(
        &mut c,
        &mut m,
        Message::LabSelectPair(Venue::Binance, Symbol::new("BTCUSDT")),
    );
    let markers = step(&mut c, &mut m, ok(12, 2));
    let mut k = Clauses::default();
    k.check(
        last_tuple(&c) == Some(t_a()),
        format!("last_run_report.tuple == T_A: {:?}", last_tuple(&c)),
    );
    k.check(
        on_screen_trades(&c) == Some(12),
        format!(
            "last_run_on_screen() trade_count == Some(12): {:?}",
            on_screen_trades(&c)
        ),
    );
    k.check(
        markers == Some(2),
        format!("the completion returned the run's 2 fills: {markers:?}"),
    );
    k.check(
        run_len(&c) == Some(2) && markers_len(&c).is_none(),
        format!(
            "the run slot holds the 2 fills, the ledger's none: run {:?}, ledger {:?}",
            run_len(&c),
            markers_len(&c)
        ),
    );
    k.assert("M6 (bug-log #246): a run whose tuple came back before it completed is drawn");
}

/// M7 — an `Err` stores nothing (R2.3) and releases the tuple, so a later completion with no
/// request stores nothing either (`#187`: the refusing path writes nothing).
#[test]
fn a_failed_run_stores_nothing_and_releases_its_tuple() {
    let mut c = configured();
    let mut m = LabRunMirror::default();
    step(&mut c, &mut m, Message::LabRunRequested);
    step(&mut c, &mut m, ok(12, 2));
    step(&mut c, &mut m, Message::LabRunRequested);
    step(
        &mut c,
        &mut m,
        Message::LabRunCompleted(Err(SmolStr::new("engine error"))),
    );
    let mut k = Clauses::default();
    k.check(
        last_trades(&c) == Some(12) && prev_trades(&c).is_none(),
        format!(
            "after the Err: last trade_count 12 ({:?}), prev None ({:?})",
            last_trades(&c),
            prev_trades(&c)
        ),
    );
    let markers = step(&mut c, &mut m, ok(8, 2));
    k.check(
        last_trades(&c) == Some(12) && prev_trades(&c).is_none() && markers.is_none(),
        format!(
            "after an unrequested Ok: last trade_count still 12 ({:?}), prev still None ({:?}), \
             no markers ({markers:?})",
            last_trades(&c),
            prev_trades(&c)
        ),
    );
    k.assert("M7 (bug-log #246): a failed run stores nothing and releases its tuple");
}

/// M8 — a second run of one tuple moves the first into `prev`, both keyed to T_A.
#[test]
fn a_second_run_of_one_tuple_moves_the_first_into_prev() {
    let mut c = configured();
    let mut m = LabRunMirror::default();
    step(&mut c, &mut m, Message::LabRunRequested);
    step(&mut c, &mut m, ok(12, 2));
    step(&mut c, &mut m, Message::LabRunRequested);
    step(&mut c, &mut m, ok(8, 2));
    let mut k = Clauses::default();
    k.check(
        last_trades(&c) == Some(8) && last_tuple(&c) == Some(t_a()),
        format!(
            "last: trade_count 8 ({:?}) under T_A ({:?})",
            last_trades(&c),
            last_tuple(&c)
        ),
    );
    k.check(
        prev_trades(&c) == Some(12) && prev_tuple(&c) == Some(t_a()),
        format!(
            "prev: trade_count 12 ({:?}) under T_A ({:?})",
            prev_trades(&c),
            prev_tuple(&c)
        ),
    );
    k.assert("M8 (bug-log #246): a second run of one tuple moves the first into prev");
}

/// M9 — M8's twin with a mid-run pair click in the first run: the second run, on the new pair,
/// is not of the first's selection, so the view draws no badge (pixel L5; the badge pairs two
/// runs of one selection since bug-log `#276`, S7 and S8 its partners).
#[test]
fn a_run_after_a_stale_run_is_not_paired_with_it() {
    let mut c = configured();
    let mut m = LabRunMirror::default();
    step(&mut c, &mut m, Message::LabRunRequested);
    step(
        &mut c,
        &mut m,
        Message::LabSelectPair(Venue::Binance, Symbol::new("ETHUSDT")),
    );
    step(&mut c, &mut m, ok(12, 2));
    step(&mut c, &mut m, Message::LabRunRequested);
    step(&mut c, &mut m, ok(8, 2));
    let on_screen_tuple = c.lab_state.last_run_on_screen().map(|r| r.tuple.clone());
    let mut k = Clauses::default();
    k.check(
        on_screen_trades(&c) == Some(8) && on_screen_tuple == Some(t_b()),
        format!(
            "last_run_on_screen(): trade_count 8 ({:?}) under T_B ({on_screen_tuple:?})",
            on_screen_trades(&c)
        ),
    );
    k.check(
        prev_trades(&c) == Some(12) && prev_tuple(&c) == Some(t_a()),
        format!(
            "prev: the stale run, trade_count 12 ({:?}) under T_A ({:?})",
            prev_trades(&c),
            prev_tuple(&c)
        ),
    );
    k.check(
        last_tuple(&c)
            .zip(prev_tuple(&c))
            .is_some_and(|(last, prev)| !last.same_selection(&prev)),
        format!(
            "!last.tuple.same_selection(&prev.tuple) (no badge: another selection): {:?} vs {:?}",
            last_tuple(&c),
            prev_tuple(&c)
        ),
    );
    k.assert("M9 (bug-log #246): a run after a stale run is not paired with it");
}

/// M10 — nothing is stored without a requested tuple (`#187`). (a) T_A on screen and a fresh
/// mirror: a completion only. (b) A request with no pair selected (no tuple to capture), then
/// the pair chosen so that T_A is on screen at the completion. A store under the tuple on
/// screen at completion turns both red.
///
/// Since bug-log `#300` no binary posts (b)'s sequence: `update` starts no run for a request
/// with no pair, `cockpit_live` spawns none and the fixtures `cockpit` completes none, so no
/// completion follows it. (b) is kept to pin the mirror half on its own: `LabRunMirror::observe`
/// captures no tuple for a request with no pair (`cockpit_live` still makes that call: its door
/// admits the request, and `observe` runs before `update`), and a completion with no captured
/// tuple is stored nowhere.
#[test]
fn nothing_is_stored_without_a_requested_tuple() {
    let mut k = Clauses::default();
    // (a)
    let mut c = configured();
    let mut m = LabRunMirror::default();
    let markers = step(&mut c, &mut m, ok(12, 2));
    k.check(
        c.lab_state.last_run_report.is_none()
            && c.lab_state.prev_run_report.is_none()
            && markers.is_none(),
        format!(
            "(a) a completion with no request: last {:?}, prev {:?}, markers {markers:?}; want \
             None, None, None",
            last_trades(&c),
            prev_trades(&c)
        ),
    );
    // (b)
    let mut c = Cockpit::new();
    let mut m = LabRunMirror::default();
    step(
        &mut c,
        &mut m,
        Message::LabSelectPrimaryStrategy(StrategyId::new("v0.sma")),
    );
    step(
        &mut c,
        &mut m,
        Message::LabSelectRange(DateRange::Preset(Preset::H1_2024)),
    );
    assert!(
        c.lab_state.pair.is_none(),
        "HARNESS: (b) requests with no pair selected"
    );
    step(&mut c, &mut m, Message::LabRunRequested);
    step(
        &mut c,
        &mut m,
        Message::LabSelectPair(Venue::Binance, Symbol::new("BTCUSDT")),
    );
    assert!(
        c.lab_state.strategy == Some(StrategyId::new("v0.sma"))
            && c.lab_state.pair == Some((Venue::Binance, Symbol::new("BTCUSDT")))
            && c.lab_state.range == DateRange::Preset(Preset::H1_2024)
            && c.lab_state.data_source == LabDataSource::Synthetic,
        "HARNESS: (b) T_A's four fields are on screen at the completion"
    );
    let markers = step(&mut c, &mut m, ok(12, 2));
    k.check(
        c.lab_state.last_run_report.is_none()
            && c.lab_state.prev_run_report.is_none()
            && markers.is_none(),
        format!(
            "(b) a request with no tuple, T_A on screen at completion: last {:?}, prev {:?}, \
             markers {markers:?}; want None, None, None",
            last_trades(&c),
            prev_trades(&c)
        ),
    );
    k.assert("M10 (bug-log #246): nothing is stored without a requested tuple");
}

/// M11 — M7's twin, an `Ok` where M7 has the `Err`: a completed run releases its tuple too.
#[test]
fn a_completed_run_releases_its_tuple() {
    let mut c = configured();
    let mut m = LabRunMirror::default();
    step(&mut c, &mut m, Message::LabRunRequested);
    step(&mut c, &mut m, ok(12, 2));
    let markers = step(&mut c, &mut m, ok(8, 2));
    let mut k = Clauses::default();
    k.check(
        last_trades(&c) == Some(12) && last_tuple(&c) == Some(t_a()),
        format!(
            "last: trade_count 12 ({:?}) under T_A ({:?})",
            last_trades(&c),
            last_tuple(&c)
        ),
    );
    k.check(
        prev_trades(&c).is_none(),
        format!("prev None: {:?}", prev_trades(&c)),
    );
    k.check(
        markers.is_none(),
        format!("the unrequested completion returned no markers: {markers:?}"),
    );
    k.assert("M11 (bug-log #246): a completed run releases its tuple");
}

/// `src` blanked by `source_guard::code_only` and flattened whitespace-free, with each byte
/// tagged by its source line (the `#224` W1 recipe, uncut: W4 reads `bin/cockpit.rs`, which has
/// no tests module).
fn flat(src: &str) -> (String, Vec<usize>) {
    let code = source_guard::code_only(src);
    let mut flat = String::new();
    let mut line_of: Vec<usize> = Vec::new();
    for (n, line) in code.lines().enumerate() {
        for ch in line.chars().filter(|c| !c.is_whitespace()) {
            flat.push(ch);
            line_of.extend(std::iter::repeat_n(n + 1, ch.len_utf8()));
        }
    }
    (flat, line_of)
}

/// [`flat`], cut at its single `mod tests {` (the `#224` W1 recipe). Returns the part before the
/// cut and the line of each byte.
fn production_flat(src: &str, file: &str) -> (String, Vec<usize>) {
    let (mut flat, line_of) = flat(src);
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

/// Count each needle in `production`, report `[ok]`/`[RED]` with its line numbers.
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

/// W1 — the binary stores Lab run results through `ui::lab::run_mirror::LabRunMirror` (`#190`
/// wiring). The call is one unconditional statement directly before `#224`'s
/// `lab_run_activity.observe(&msg);`, which `#224` W1 pins directly before `update`, so it is
/// reached by every message the bug-log `#279` door admits (all but a `LabRunRequested` while a
/// Lab run is in flight, which the door keeps from it so that the held tuple stays the in-flight
/// run's; `lab_run_request_guard.rs` W1 pins that the door is `update`'s only early return before
/// the observers): a count alone would stay green with the call moved into a branch that some
/// messages skip. The markers `return` is a top-level statement directly before the
/// `select_strategy_id` statement, not inside a branch. Nothing of the old store is left: no
/// `RunReportMirror`, `last_run_report`, `prev_run_report` or `LabTuple`, neither deleted
/// capture, and no `r#` (a raw identifier could spell any of them past a substring match).
#[test]
fn the_binary_stores_lab_run_results_through_the_ui_type() {
    let (production, line_of) = production_flat(COCKPIT_LIVE_SRC, "cockpit_live.rs");
    let k = needle_report(
        &production,
        &line_of,
        &[
            ("lab_run_mirror.observe(", 1),
            (
                "letlab_run_markers=self.lab_run_mirror.observe(&mutself.cockpit.lab_state,&msg,\
                 ::time::OffsetDateTime::now_utc,);#[cfg(feature=)]self.lab_run_activity.\
                 observe(&msg);ui::live::update_and_dispatch_explain(",
                1,
            ),
            (
                "ifletSome(markers)=lab_run_markers{returniced::Task::done(markers);}\
                 ifletSome(refid)=select_strategy_id{",
                1,
            ),
            ("RunReportMirror", 0),
            ("last_run_report", 0),
            ("prev_run_report", 0),
            ("LabTuple", 0),
            ("lab_run_completed_pre_tuple", 0),
            ("lab_run_completed_summary", 0),
            ("r#", 0),
        ],
    );
    k.assert(
        "W1 (bug-log #246): cockpit_live.rs must store a Lab run's result through \
         ui::lab::run_mirror::LabRunMirror::observe, called once per message the #279 door \
         admits right before update, and return its markers at the top level, holding no store \
         of its own",
    );
}

/// W2 — the Lab view reads the last run only through `LabState::last_run_on_screen()`: no
/// `.last_run_report` field read (an alias such as `ls.last_run_report` included; the trace
/// field names follow a `,`, not a `.`), the eight readers through the gate (the eighth,
/// `position_tile`, since bug-log `#352`; line numbers
/// printed; a new reader through the gate raises the count in the same commit), and no
/// `LabTuple` of its own (the overlay takes `LabState::tuple()`, open decision 8). Declared
/// limit: a destructuring read (`let LabState { last_run_report, .. } = …`) has no dot and is
/// not caught.
#[test]
fn the_lab_view_reads_the_last_run_only_through_its_on_screen_gate() {
    let (production, line_of) = production_flat(LAB_VIEW_SRC, "screens/lab.rs");
    assert_eq!(
        production.matches("kpi_strip::view_for_lab(").count(),
        1,
        "HARNESS: screens/lab.rs is the Lab view (one `kpi_strip::view_for_lab(` call)"
    );
    let k = needle_report(
        &production,
        &line_of,
        &[
            (".last_run_report", 0),
            ("last_run_on_screen()", 8),
            ("LabTuple", 0),
        ],
    );
    k.assert(
        "W2 (bug-log #246): screens::lab::view must read the last run only through \
         LabState::last_run_on_screen and take its tuple from LabState::tuple",
    );
}

// ── bug-log #278: the Lab chart's coin is the Lab's pair (ADR-0055 D10.7) ──

fn binance(symbol: &str) -> (Venue, Symbol) {
    (Venue::Binance, Symbol::new(symbol))
}

/// [`configured`] with the Lab's pair on ETHUSDT and `selected_symbol` left on BTCUSDT: the split
/// a Compare press, a restore or a kept pair leaves at HEAD (bug-log `#278`).
fn split() -> Cockpit {
    let mut c = configured();
    c.lab_state.pair = Some(binance("ETHUSDT"));
    assert!(
        c.selected_symbol == Some(binance("BTCUSDT")) && c.lab_state.pair != c.selected_symbol,
        "HARNESS: the split cockpit's pair and selected_symbol name different coins"
    );
    c
}

/// [`configured`] on the Compare screen, the screen a Compare cell is pressed on (K2, K3).
/// HARNESS on the fixture's fields: the Lab's pair and `selected_symbol` are both BTCUSDT.
fn on_compare() -> Cockpit {
    let mut c = configured();
    c.current_screen = Screen::Compare;
    assert!(
        c.lab_state.pair == Some(binance("BTCUSDT")) && c.selected_symbol == c.lab_state.pair,
        "HARNESS: the Compare base holds BTCUSDT as the Lab's pair and as selected_symbol"
    );
    c
}

/// After `name`, the chart draws `want`, and the Lab's pair and its Run name the same coin, venue
/// and symbol both.
fn coin_clauses(k: &mut Clauses, c: &Cockpit, want: &(Venue, Symbol), name: &str) {
    let chart = ui::screens::lab::chart_pair(c);
    k.check(
        chart.as_ref() == Some(want),
        format!("{name}: the chart draws {chart:?}, want {want:?}"),
    );
    k.check(
        c.lab_state.pair.as_ref() == Some(want),
        format!(
            "{name}: the Lab's pair is {:?}, want {want:?}",
            c.lab_state.pair
        ),
    );
    let run = ui::lab::runner::lab_run_config(&c.lab_state)
        .map(|r| (r.venue.to_string(), r.symbol.to_string()));
    let want_run = (format!("{:?}", want.0), want.1.0.to_string());
    k.check(
        run.as_ref() == Some(&want_run),
        format!("{name}: Run runs {run:?}, want {want_run:?}"),
    );
}

/// K1 — bug-log `#278` (ADR-0055 D10.7): `screens::lab::chart_pair` is the Lab's pair, else
/// `selected_symbol`, else the universe's first pair. Each case expects a coin no other case
/// expects, and each fallback is pinned by two cases that differ in it (`#161`): (a)/(b) in the
/// pair, (b)/(c) in `selected_symbol`, (c)/(d) in the universe.
#[test]
fn the_lab_chart_draws_the_lab_pair_and_falls_back_only_without_one() {
    let universe = vec![binance("SOLUSDT"), binance("BTCUSDT")];
    let cases = [
        (
            "(a) pair ETHUSDT, selected BTCUSDT, universe [SOLUSDT, BTCUSDT]",
            Some(binance("ETHUSDT")),
            Some(binance("BTCUSDT")),
            universe.clone(),
            Some(binance("ETHUSDT")),
        ),
        (
            "(b) no pair, selected BTCUSDT, universe [SOLUSDT, BTCUSDT]",
            None,
            Some(binance("BTCUSDT")),
            universe.clone(),
            Some(binance("BTCUSDT")),
        ),
        (
            "(c) no pair, nothing selected, universe [SOLUSDT, BTCUSDT]",
            None,
            None,
            universe,
            Some(binance("SOLUSDT")),
        ),
        (
            "(d) no pair, nothing selected, no universe",
            None,
            None,
            Vec::new(),
            None,
        ),
    ];
    let mut k = Clauses::default();
    for (name, pair, selected, universe, want) in cases {
        let mut c = Cockpit::new();
        c.lab_state.pair = pair;
        c.selected_symbol = selected;
        c.universe = universe;
        let chart = ui::screens::lab::chart_pair(&c);
        k.check(
            chart == want,
            format!("{name}: the chart draws {chart:?}, want {want:?}"),
        );
    }
    k.assert(
        "K1 (bug-log #278): the Lab chart must draw the Lab's pair, then selected_symbol, then the \
         universe's first pair",
    );
}

/// K2 — bug-log `#278`: a cached Compare cell's press (`OpenLabFromCompare`) moves the chart to
/// the cell's coin with the chip and Run; a press with no pair keeps the Lab's coin.
#[test]
fn a_compare_cell_press_moves_the_lab_chart_to_the_cells_coin() {
    let mut k = Clauses::default();
    for (name, pair, want) in [
        (
            "Some(ETHUSDT)",
            Some(binance("ETHUSDT")),
            binance("ETHUSDT"),
        ),
        (
            "Some(BTCUSDT)",
            Some(binance("BTCUSDT")),
            binance("BTCUSDT"),
        ),
        ("None, the Lab's pair kept", None, binance("BTCUSDT")),
    ] {
        let mut c = on_compare();
        update(
            &mut c,
            Message::OpenLabFromCompare {
                strategy: StrategyId::new("v0.sma"),
                pair,
                range: DateRange::Preset(Preset::H1_2024),
            },
        );
        coin_clauses(&mut k, &c, &want, &format!("OpenLabFromCompare {name}"));
    }
    k.assert(
        "K2 (bug-log #278): a Compare cell's press must move the Lab chart to the cell's coin",
    );
}

/// K3 — bug-log `#278` over `#299`'s press: an empty Compare cell's "Run"
/// (`RunInLabFromCompare`) selects the cell's coin, and the chart draws the coin its chained run
/// runs (`lab_run_config`, the run's one definition).
#[test]
fn an_empty_compare_cell_run_runs_and_draws_the_cells_coin() {
    let mut k = Clauses::default();
    for symbol in ["ETHUSDT", "BTCUSDT"] {
        let mut c = on_compare();
        update(
            &mut c,
            Message::RunInLabFromCompare {
                strategy: StrategyId::new("v0.sma"),
                pair: binance(symbol),
                range: DateRange::Preset(Preset::H1_2024),
            },
        );
        coin_clauses(
            &mut k,
            &c,
            &binance(symbol),
            &format!("RunInLabFromCompare {symbol}"),
        );
    }
    k.assert("K3 (bug-log #278): an empty Compare cell's Run must draw the coin its run runs");
}

/// K4 — bug-log `#278`: a restored Lab pair is the chart's coin whatever the binary's boot sets
/// `selected_symbol` to. The real restore (`Cockpit::boot` over a tempdir session file written
/// by `persistence::write_sync`, or none for `Fresh`), then the binary's boot lines written out
/// here and pinned to the binaries by W4. `cockpit_live`: the universe as `main` builds it from
/// the default toggles (`config/agent.toml`: USDT on, USDC off; Binance only), `selected_symbol`
/// its first pair. Its cases: a saved ETHUSDT pair; no file (`Fresh`, the cold start's
/// BTCUSDT, the most common production split); a saved session with no pair (the fallback).
/// `cockpit`: XRP-first universe, `selected_symbol` its BTCUSDT entry, a saved XRPUSDT pair;
/// that restore is the `cfg(not(feature = "fixtures"))` branch no build compiles (bug-log
/// `#266`), so the case pins the boot lines' shape, not a reachable session. Declared limit: the
/// test copies the boot lines and the default toggles; it does not run `main` or read
/// `config/agent.toml`.
#[test]
fn a_restored_lab_pair_is_the_lab_charts_coin_whatever_the_boot_selects() {
    let cold = (
        ui::lab::defaults::LAB_COLD_START_VENUE,
        ui::lab::defaults::cold_start_symbol(),
    );
    let live_universe: Vec<(Venue, Symbol)> = trading_core::Universe::from_toggles(true, false)
        .expect("HARNESS: the default toggles build a universe")
        .symbols
        .iter()
        .take(3)
        .map(|s| (Venue::Binance, s.clone()))
        .collect();
    assert!(
        live_universe.len() == 3
            && live_universe[0].1 != Symbol::new("BTCUSDT")
            && live_universe[0].1 != Symbol::new("ETHUSDT"),
        "HARNESS: cockpit_live's default universe starts with neither BTCUSDT nor ETHUSDT, so the \
         saved-ETHUSDT and Fresh cases are splits: {live_universe:?}"
    );
    let xrp_first: Vec<(Venue, Symbol)> = ui::lab::universe::XRP_FIRST_UNIVERSE
        .iter()
        .map(|(v, s)| (*v, Symbol::new(*s)))
        .collect();
    let cockpit_selected = xrp_first
        .iter()
        .find(|(_, s)| s.0.as_str() == "BTCUSDT")
        .cloned();
    assert!(
        cockpit_selected == Some(binance("BTCUSDT")),
        "HARNESS: the cockpit binary's universe holds Binance BTCUSDT"
    );
    // (name, the saved file's pair (outer None: no file), the boot's universe and selection,
    // the chart's expected coin).
    let cases = [
        (
            "cockpit_live, saved ETHUSDT",
            Some(Some(binance("ETHUSDT"))),
            live_universe.clone(),
            live_universe.first().cloned(),
            Some(binance("ETHUSDT")),
        ),
        (
            "cockpit_live, no file (Fresh)",
            None,
            live_universe.clone(),
            live_universe.first().cloned(),
            Some(cold.clone()),
        ),
        (
            "cockpit_live, saved with no pair",
            Some(None),
            live_universe.clone(),
            live_universe.first().cloned(),
            live_universe.first().cloned(),
        ),
        (
            "cockpit (never-built restore, #266), saved XRPUSDT",
            Some(Some(binance("XRPUSDT"))),
            xrp_first,
            cockpit_selected,
            Some(binance("XRPUSDT")),
        ),
    ];
    let mut k = Clauses::default();
    for (name, saved, universe, boot_selected, want) in cases {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("cockpit-lab-state.json");
        if let Some(saved_pair) = &saved {
            ui::lab::persistence::write_sync(
                &LabState::with_selection(
                    Some(StrategyId::new("v0.sma")),
                    saved_pair.clone(),
                    DateRange::Preset(Preset::H1_2024),
                ),
                &path,
            )
            .unwrap();
        }
        let mut c = Cockpit::boot(Some(&path));
        assert!(
            c.session_log.is_none(),
            "HARNESS: {name}: a boot with a path override opens no session log (bug-log #259)"
        );
        match &saved {
            Some(saved_pair) => assert!(
                matches!(c.lab_restore, RestoreOutcome::Restored { .. })
                    && &c.lab_state.pair == saved_pair,
                "HARNESS: {name}: the session came back with its pair {saved_pair:?}: {:?}, {:?}",
                c.lab_restore,
                c.lab_state.pair
            ),
            None => assert!(
                matches!(c.lab_restore, RestoreOutcome::Fresh)
                    && c.lab_state.pair == Some(cold.clone()),
                "HARNESS: {name}: no file is Fresh with the cold start's pair: {:?}, {:?}",
                c.lab_restore,
                c.lab_state.pair
            ),
        }
        // The binary's boot lines (W4).
        c.universe = universe;
        c.selected_symbol = boot_selected;
        match &want {
            Some(w) if c.lab_state.pair.is_some() => coin_clauses(&mut k, &c, w, name),
            _ => {
                let chart = ui::screens::lab::chart_pair(&c);
                let run = ui::lab::runner::lab_run_config(&c.lab_state);
                k.check(
                    chart == want && c.lab_state.pair.is_none() && run.is_none(),
                    format!(
                        "{name}: the chart draws {chart:?} (want {want:?}, the fallback), the pair \
                         is {:?} and Run builds {:?} (want None, None)",
                        c.lab_state.pair,
                        run.map(|r| r.symbol)
                    ),
                );
            }
        }
    }
    k.assert(
        "K4 (bug-log #278): a restored Lab pair must be the Lab chart's coin, whatever the boot \
         sets selected_symbol to",
    );
}

/// K5 — bug-log `#278`: `SelectSymbol` changes the chart's coin only for a Lab with no pair.
/// (a) With the Lab current, (b) from another screen, then to the Lab: the chart stays on the
/// Lab's pair. (c) The no-pair twin (`#161`): the chart follows each `SelectSymbol`.
#[test]
fn select_symbol_moves_the_lab_chart_only_for_a_lab_with_no_pair() {
    let mut k = Clauses::default();
    // (a)
    let mut c = configured();
    c.current_screen = Screen::Lab;
    update(
        &mut c,
        Message::SelectSymbol(Venue::Binance, Symbol::new("ETHUSDT")),
    );
    assert_eq!(
        c.selected_symbol,
        Some(binance("ETHUSDT")),
        "HARNESS: (a) SelectSymbol landed"
    );
    coin_clauses(
        &mut k,
        &c,
        &binance("BTCUSDT"),
        "(a) SelectSymbol(ETHUSDT) on the Lab",
    );
    // (b)
    let mut c = configured();
    c.current_screen = Screen::Compare;
    update(
        &mut c,
        Message::SelectSymbol(Venue::Binance, Symbol::new("ETHUSDT")),
    );
    update(&mut c, Message::SwitchScreen(Screen::Lab));
    coin_clauses(
        &mut k,
        &c,
        &binance("BTCUSDT"),
        "(b) SelectSymbol(ETHUSDT) on Compare, then the Lab",
    );
    // (c)
    let mut c = Cockpit::new();
    update(
        &mut c,
        Message::LabSelectPrimaryStrategy(StrategyId::new("v0.sma")),
    );
    assert!(
        c.lab_state.pair.is_none(),
        "HARNESS: (c) the Lab has no pair"
    );
    for symbol in ["ETHUSDT", "SOLUSDT"] {
        update(
            &mut c,
            Message::SelectSymbol(Venue::Binance, Symbol::new(symbol)),
        );
        let chart = ui::screens::lab::chart_pair(&c);
        k.check(
            chart == Some(binance(symbol)),
            format!("(c) no pair, SelectSymbol({symbol}): the chart draws {chart:?}"),
        );
    }
    k.assert(
        "K5 (bug-log #278): SelectSymbol must change the Lab chart's coin only for a Lab with no \
         pair",
    );
}

/// K6 — bug-log `#278`, a control: the pair chip moves the chart with it, from the base and from
/// a split (T278-P10 shows it can fail).
#[test]
fn the_lab_pair_chip_moves_the_lab_chart_with_it() {
    let mut k = Clauses::default();
    for (name, mut c, symbol) in [
        (
            "LabSelectPair(ETHUSDT) from the base",
            configured(),
            "ETHUSDT",
        ),
        ("LabSelectPair(BTCUSDT) from the split", split(), "BTCUSDT"),
    ] {
        update(
            &mut c,
            Message::LabSelectPair(Venue::Binance, Symbol::new(symbol)),
        );
        coin_clauses(&mut k, &c, &binance(symbol), name);
    }
    k.assert("K6 (bug-log #278): the pair chip must move the Lab chart with it");
}

/// K7 — bug-log `#278`, a control: a leaderboard Inspect moves the chart to the row's coin, from
/// the base and from a split (T278-P11 shows it can fail). `H2_2024` is a fixed half-year, so
/// the arm's wall-clock read does not reach the outcome.
#[test]
fn inspecting_a_leaderboard_row_moves_the_lab_chart_to_its_coin() {
    let mut k = Clauses::default();
    for (name, mut c, symbol) in [
        ("Inspect ETHUSDT from the base", configured(), "ETHUSDT"),
        ("Inspect BTCUSDT from the split", split(), "BTCUSDT"),
    ] {
        update(
            &mut c,
            Message::InspectStrategyFromLeaderboard {
                strategy: StrategyId::new("v0.sma"),
                coin: Symbol::new(symbol),
                lookback: LeaderboardLookback::H2_2024,
            },
        );
        let want = (ui::lab::defaults::LAB_COLD_START_VENUE, Symbol::new(symbol));
        coin_clauses(&mut k, &c, &want, name);
    }
    k.assert("K7 (bug-log #278): a leaderboard Inspect must move the Lab chart to the row's coin");
}

/// K8 — bug-log `#278`: "Open in Lab" keeps the Lab's pair, so the chart stays on it (HEAD drew
/// `selected_symbol`); its cold twin seeds the cold start's pair.
#[test]
fn opening_a_strategy_in_the_lab_keeps_the_lab_chart_on_the_lab_pair() {
    let mut k = Clauses::default();
    let mut c = split();
    update(
        &mut c,
        Message::OpenStrategyInLab(StrategyId::new("v0.sma")),
    );
    coin_clauses(
        &mut k,
        &c,
        &binance("ETHUSDT"),
        "OpenStrategyInLab from the split",
    );
    let mut c = Cockpit::new();
    update(
        &mut c,
        Message::OpenStrategyInLab(StrategyId::new("v0.sma")),
    );
    let cold = (
        ui::lab::defaults::LAB_COLD_START_VENUE,
        ui::lab::defaults::cold_start_symbol(),
    );
    coin_clauses(&mut k, &c, &cold, "OpenStrategyInLab, cold");
    k.assert(
        "K8 (bug-log #278): Open in Lab must keep the Lab chart on the Lab's pair, or seed the \
         cold start's",
    );
}

/// K9 — bug-log `#278`: the fixtures `cockpit`'s Lab (no pair at boot) draws the boot's
/// `selected_symbol` until its Lab has a pair, then each Compare press's coin. The fixture is
/// `fake_cockpit_v15a_pairs_steady_state()` plus `bin/cockpit.rs`'s boot lines (W4).
#[test]
fn the_fixtures_cockpits_lab_chart_falls_back_until_its_lab_has_a_pair() {
    let mut c = ui::fixtures::fake_cockpit_v15a_pairs_steady_state();
    c.universe = ui::lab::universe::XRP_FIRST_UNIVERSE
        .iter()
        .map(|(v, s)| (*v, Symbol::new(*s)))
        .collect();
    c.selected_symbol = c
        .universe
        .iter()
        .find(|(_, s)| s.0.as_str() == "BTCUSDT")
        .cloned();
    assert!(
        c.lab_state.pair.is_none() && c.selected_symbol == Some(binance("BTCUSDT")),
        "HARNESS: the fixtures cockpit boots with no Lab pair and selected_symbol BTCUSDT"
    );
    let mut k = Clauses::default();
    let chart = ui::screens::lab::chart_pair(&c);
    k.check(
        chart == Some(binance("BTCUSDT")),
        format!("boot: the chart draws {chart:?}, want BTCUSDT (the fallback)"),
    );
    for symbol in ["ETHUSDT", "SOLUSDT"] {
        update(
            &mut c,
            Message::OpenLabFromCompare {
                strategy: StrategyId::new("v0.sma"),
                pair: Some(binance(symbol)),
                range: DateRange::Preset(Preset::H1_2024),
            },
        );
        coin_clauses(
            &mut k,
            &c,
            &binance(symbol),
            &format!("OpenLabFromCompare {symbol}"),
        );
    }
    k.assert(
        "K9 (bug-log #278): the fixtures cockpit's Lab chart must fall back until its Lab has a \
         pair, then draw it",
    );
}

/// The flattened `chart_pair` W3 pins (bug-log `#278`): the pair, then `selected_symbol`, then
/// the universe's first pair.
const CHART_PAIR_DEFINITION: &str = concat!(
    "pubfnchart_pair(model:&Cockpit)->Option<(trading_core::Venue,Symbol)>{",
    "model.lab_state.pair.clone()",
    ".or_else(||model.selected_symbol.clone())",
    ".or_else(||model.universe.first().cloned())}"
);

/// W3 — bug-log `#278` (ADR-0055 D10.7): the Lab view takes its coin once, through
/// `chart_pair`, whose definition is the Lab's pair first; `selected_symbol` and
/// `universe.first()` appear in the view's code only inside it. Declared limit: W3 pins the
/// source; that `active` feeds every layer is the pixels' (`lab_run_mirror_render.rs` L12-L18).
#[test]
fn the_lab_view_reads_its_coin_only_through_chart_pair() {
    let (production, line_of) = production_flat(LAB_VIEW_SRC, "screens/lab.rs");
    assert_eq!(
        production.matches("kpi_strip::view_for_lab(").count(),
        1,
        "HARNESS: screens/lab.rs is the Lab view (one `kpi_strip::view_for_lab(` call)"
    );
    let k = needle_report(
        &production,
        &line_of,
        &[
            (CHART_PAIR_DEFINITION, 1),
            ("letactive=chart_pair(model);", 1),
            ("chart_pair(", 2),
            ("selected_symbol", 1),
            ("universe.first()", 1),
        ],
    );
    k.assert(
        "W3 (bug-log #278): screens::lab::view must take its coin once, from chart_pair, the \
         Lab's pair first",
    );
}

/// The offset of `needle`'s one occurrence in `production`, if it occurs exactly once.
/// W4's write detector (bug-log `#278`, review round): the offsets in flattened production code
/// of every write of the Lab's pair that W4 recognises: an assignment `lab_state.pair=` (not
/// `==` or `=>`), a mutating `Option` method on it (`take`, `replace`, `insert`,
/// `get_or_insert`, `get_or_insert_with`, `as_mut`), a `&mut` borrow of it, and an assignment
/// of the whole `lab_state`. A read (`.clone()`, `.as_ref()`, `==`, `&`) is not a write, so a
/// refetch that reads the pair (bug-log `#328`) leaves W4 green. A write through a `LabState`
/// method or a `&mut` borrow of the whole `lab_state` is not recognised: the binaries pass
/// `&mut self.cockpit.lab_state` to the run mirror, which writes the run's result, not the pair.
fn lab_pair_writes(production: &str) -> Vec<usize> {
    const MUTATORS: [&str; 6] = [
        ".take(",
        ".replace(",
        ".insert(",
        ".get_or_insert(",
        ".get_or_insert_with(",
        ".as_mut(",
    ];
    let assigns = |after: &str| {
        after.starts_with('=') && !after.starts_with("==") && !after.starts_with("=>")
    };
    let mut writes = Vec::new();
    for (i, needle) in production.match_indices("lab_state.pair") {
        let after = &production[i + needle.len()..];
        let before = &production[..i];
        let prefix =
            before.trim_end_matches(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == '.');
        // Flattened, `&mut self.cockpit.` reads `&mutself.cockpit.`: the path starts with `mut`.
        let borrowed = prefix.ends_with('&') && before[prefix.len()..].starts_with("mut");
        if assigns(after) || MUTATORS.iter().any(|m| after.starts_with(m)) || borrowed {
            writes.push(i);
        }
    }
    for (i, needle) in production.match_indices("lab_state") {
        if assigns(&production[i + needle.len()..]) {
            writes.push(i);
        }
    }
    writes.sort_unstable();
    writes
}

fn once_at(production: &str, needle: &str) -> Option<usize> {
    let hits: Vec<usize> = production.match_indices(needle).map(|(i, _)| i).collect();
    match hits.as_slice() {
        [only] => Some(*only),
        _ => None,
    }
}

/// W4 — bug-log `#278` (`#191`): the boot lines K4 and K9 copy are the binaries'. `cockpit_live`
/// boots through `Cockpit::boot(None)`, builds its universe from `Universe::from_toggles` taking
/// three symbols per venue, then sets `selected_symbol` to its first pair; `bin/cockpit.rs` (no
/// tests module) sets its universe and `selected_symbol` after both of its `let`s (the fixtures
/// one every build compiles, and `#266`'s never-built `Cockpit::boot(None)`). Neither binary's
/// production code writes `lab_state.pair` ([`lab_pair_writes`]; since the review round reads
/// are allowed, so a refetch that reads the pair, bug-log `#328`, stays green). Declared limit:
/// W4 pins the boot's shape, not `config/agent.toml`'s values.
#[test]
fn the_binaries_boot_writes_selected_symbol_and_never_the_lab_pair() {
    let mut k = Clauses::default();
    let (live, live_lines) = production_flat(COCKPIT_LIVE_SRC, "cockpit_live.rs");
    let boot = "letmutcockpit=Cockpit::boot(None);";
    let live_selected = "cockpit.selected_symbol=Some(first.clone());";
    let live_report = needle_report(
        &live,
        &live_lines,
        &[
            (boot, 1),
            ("cockpit.universe=universe_pairs.clone();", 1),
            (live_selected, 1),
            (
                "trading_core::Universe::from_toggles(cfg.universe.usdt_enabled,cfg.universe.\
                 usdc_enabled,)",
                1,
            ),
            ("forsinsymbols.iter().take(3){", 1),
        ],
    );
    let live_pos = once_at(&live, boot).zip(once_at(&live, live_selected));
    for line in live_report.lines {
        k.lines.push(format!("cockpit_live.rs: {line}"));
    }
    k.red += live_report.red;
    let live_writes = lab_pair_writes(&live);
    k.check(
        live_writes.is_empty(),
        format!(
            "cockpit_live.rs: writes of the Lab's pair at lines {:?}, want none (reads are \
             allowed)",
            live_writes
                .iter()
                .map(|&i| live_lines[i])
                .collect::<Vec<_>>()
        ),
    );
    k.check(
        live_pos.is_some_and(|(b, s)| s > b),
        format!(
            "cockpit_live.rs: selected_symbol is set after the boot (offsets {live_pos:?}, want \
             boot < selected)"
        ),
    );
    let (fixtures_bin, fixtures_lines) = flat(COCKPIT_SRC);
    assert_eq!(
        fixtures_bin.matches("modtests{").count(),
        0,
        "HARNESS: bin/cockpit.rs has no tests module (W4 reads the whole file)"
    );
    let fixtures_let = "letmutcockpit=ui::fixtures::fake_cockpit_v15a_pairs_steady_state();";
    let fixtures_selected = "cockpit.selected_symbol=Some(default_pair.clone());";
    let fixtures_report = needle_report(
        &fixtures_bin,
        &fixtures_lines,
        &[
            (boot, 1),
            (fixtures_let, 1),
            ("cockpit.universe=universe.clone();", 1),
            (fixtures_selected, 1),
        ],
    );
    let fixtures_pos = once_at(&fixtures_bin, fixtures_let)
        .zip(once_at(&fixtures_bin, boot))
        .zip(once_at(&fixtures_bin, fixtures_selected));
    for line in fixtures_report.lines {
        k.lines.push(format!("bin/cockpit.rs: {line}"));
    }
    k.red += fixtures_report.red;
    let fixtures_writes = lab_pair_writes(&fixtures_bin);
    k.check(
        fixtures_writes.is_empty(),
        format!(
            "bin/cockpit.rs: writes of the Lab's pair at lines {:?}, want none (reads are allowed)",
            fixtures_writes
                .iter()
                .map(|&i| fixtures_lines[i])
                .collect::<Vec<_>>()
        ),
    );
    k.check(
        fixtures_pos.is_some_and(|((f, b), s)| s > f && s > b),
        format!(
            "bin/cockpit.rs: selected_symbol is set after both lets (offsets {fixtures_pos:?})"
        ),
    );
    k.assert(
        "W4 (bug-log #278): both binaries' boot must write selected_symbol after the boot and \
         never the Lab's pair",
    );
}

// ── bug-log #274: a Lab run's outcome is keyed to its requested tuple (ADR-0055 D10.8) ──

/// A failed run's message: untagged, so `preload_notice::classify` routes it to `last_run_error`.
const ENGINE_ERROR: &str = "engine error";

fn failed() -> Message {
    Message::LabRunCompleted(Err(SmolStr::new(ENGINE_ERROR)))
}

/// A no-data run's completion (`preload_notice::no_data_message`), routed to `last_run_notice`.
fn no_data() -> Message {
    Message::LabRunCompleted(Err(preload_notice::no_data_message(
        "BTC-USD",
        "2024-01-01",
        "2024-06-30",
    )))
}

/// What the Lab must draw for [`no_data`]: the copy with the fixture's ticker and window, the
/// tag stripped (derived from `strings`, never read off the subject).
fn no_data_body() -> SmolStr {
    SmolStr::new(
        ui::strings::LAB_YAHOO_NO_DATA_NOTICE
            .replace("{ticker}", "BTC-USD")
            .replace("{window}", "2024-01-01..2024-06-30"),
    )
}

/// A stopped run's completion (`preload_notice::cancelled_message`), routed to
/// `last_run_cancelled`.
fn stopped() -> Message {
    Message::LabRunCompleted(Err(preload_notice::cancelled_message("stopped")))
}

fn to_eth() -> Message {
    Message::LabSelectPair(Venue::Binance, Symbol::new("ETHUSDT"))
}

fn to_btc() -> Message {
    Message::LabSelectPair(Venue::Binance, Symbol::new("BTCUSDT"))
}

/// What the Lab draws of the last run's outcome, through the production readers.
#[derive(Debug, PartialEq)]
struct Drawn {
    error: Option<SmolStr>,
    notice: Option<SmolStr>,
    cancelled: bool,
    button: RunState,
}

fn drawn(c: &Cockpit) -> Drawn {
    let lab = &c.lab_state;
    Drawn {
        error: lab.last_run_error_on_screen().cloned(),
        notice: lab.last_run_notice_on_screen().cloned(),
        cancelled: lab.last_run_cancelled_on_screen(),
        button: run_state(c),
    }
}

/// No outcome drawn: no line, no Stop, and "Run".
fn nothing_drawn() -> Drawn {
    Drawn {
        error: None,
        notice: None,
        cancelled: false,
        button: RunState::Idle,
    }
}

/// The failed run drawn: its error and "Retry" (`RunState::Failed`).
fn error_drawn() -> Drawn {
    Drawn {
        error: Some(SmolStr::new(ENGINE_ERROR)),
        button: RunState::Failed,
        ..nothing_drawn()
    }
}

/// One clause: what the Lab draws after `when`, against `want`.
fn drawn_clause(k: &mut Clauses, c: &Cockpit, want: &Drawn, when: &str) {
    let got = drawn(c);
    k.check(
        &got == want,
        format!("{when}: the Lab draws {got:?}, want {want:?}"),
    );
}

/// One clause: the run's error was classified and kept in the field (`#187`: the refusing path
/// is observable, so a "drawn nothing" clause is not vacuous).
fn error_kept_clause(k: &mut Clauses, c: &Cockpit, when: &str) {
    k.check(
        c.lab_state.last_run_error.as_deref() == Some(ENGINE_ERROR),
        format!(
            "{when}: last_run_error is {:?}, want Some({ENGINE_ERROR:?}) (classified and kept)",
            c.lab_state.last_run_error
        ),
    );
}

/// O1 — bug-log `#274` (ADR-0055 D10.8), the populated state and the detector for O2-O5: a run
/// that failed under its own tuple draws its error and "Retry".
#[test]
fn a_failed_run_under_its_own_tuple_draws_its_error_and_retry() {
    let mut c = configured();
    let mut m = LabRunMirror::default();
    step(&mut c, &mut m, Message::LabRunRequested);
    step(&mut c, &mut m, failed());
    let mut k = Clauses::default();
    drawn_clause(&mut k, &c, &error_drawn(), "Requested, failed");
    k.assert("O1 (bug-log #274): a failed run under its own tuple draws its error and Retry");
}

/// O2-O5's shared body: Requested, `click`, then the failure.
fn a_mid_run_click_leaves_the_failed_runs_error_undrawn(click: Message, name: &str) {
    let mut c = configured();
    let mut m = LabRunMirror::default();
    step(&mut c, &mut m, Message::LabRunRequested);
    step(&mut c, &mut m, click);
    step(&mut c, &mut m, failed());
    let mut k = Clauses::default();
    error_kept_clause(&mut k, &c, "Requested, the click, failed");
    drawn_clause(&mut k, &c, &nothing_drawn(), "Requested, the click, failed");
    k.assert(&format!(
        "{name} (bug-log #274): a run that failed after a mid-run click draws nothing of its \
         outcome under the new selection"
    ));
}

/// O2 — O1's twin: one mid-run strategy click.
#[test]
fn a_strategy_changed_mid_run_leaves_the_failed_runs_error_undrawn() {
    a_mid_run_click_leaves_the_failed_runs_error_undrawn(
        Message::LabSelectPrimaryStrategy(StrategyId::new("v1.momentum")),
        "O2",
    );
}

/// O3 — the bug-log's scenario: one mid-run pair click.
#[test]
fn a_pair_changed_mid_run_leaves_the_failed_runs_error_undrawn() {
    a_mid_run_click_leaves_the_failed_runs_error_undrawn(to_eth(), "O3");
}

/// O4 — one mid-run range click.
#[test]
fn a_range_changed_mid_run_leaves_the_failed_runs_error_undrawn() {
    a_mid_run_click_leaves_the_failed_runs_error_undrawn(
        Message::LabSelectRange(DateRange::Preset(Preset::H2_2024)),
        "O4",
    );
}

/// O5 — one mid-run source click (its arm probes the crate-relative `data/yahoo`, as M5's).
#[test]
fn a_source_changed_mid_run_leaves_the_failed_runs_error_undrawn() {
    a_mid_run_click_leaves_the_failed_runs_error_undrawn(
        Message::LabSelectDataSource(LabDataSource::YahooCache),
        "O5",
    );
}

/// O6 — the switch back (ADR-0055 D10.8, open decision 1): (a) O3's twin with one more click,
/// the pair back after the completion, draws the error and "Retry" again; (b) the
/// post-completion form: a run that failed under its own tuple draws nothing of it after a pair
/// change, and all of it again when the pair comes back.
#[test]
fn a_failed_runs_error_comes_back_with_its_tuple() {
    let mut k = Clauses::default();
    // (a)
    let mut c = configured();
    let mut m = LabRunMirror::default();
    for msg in [Message::LabRunRequested, to_eth(), failed(), to_btc()] {
        step(&mut c, &mut m, msg);
    }
    drawn_clause(
        &mut k,
        &c,
        &error_drawn(),
        "(a) Requested, ETH, failed, BTC",
    );
    // (b)
    let mut c = configured();
    let mut m = LabRunMirror::default();
    for msg in [Message::LabRunRequested, failed(), to_eth()] {
        step(&mut c, &mut m, msg);
    }
    drawn_clause(&mut k, &c, &nothing_drawn(), "(b) Requested, failed, ETH");
    step(&mut c, &mut m, to_btc());
    drawn_clause(&mut k, &c, &error_drawn(), "(b) then BTC");
    k.assert("O6 (bug-log #274): a failed run's error comes back with its tuple");
}

/// O7 — a no-data notice is keyed to its run's tuple: (a) drawn under it, with "Run" (a notice is
/// a clean end, R3); (b) a mid-run pair change keeps it in the field and draws nothing; (c) the
/// pair back draws it again.
#[test]
fn a_no_data_notice_is_keyed_to_its_runs_tuple() {
    let notice_drawn = Drawn {
        notice: Some(no_data_body()),
        ..nothing_drawn()
    };
    let mut k = Clauses::default();
    // (a)
    let mut c = configured();
    let mut m = LabRunMirror::default();
    step(&mut c, &mut m, Message::LabRunRequested);
    step(&mut c, &mut m, no_data());
    drawn_clause(&mut k, &c, &notice_drawn, "(a) Requested, no data");
    // (b)
    let mut c = configured();
    let mut m = LabRunMirror::default();
    for msg in [Message::LabRunRequested, to_eth(), no_data()] {
        step(&mut c, &mut m, msg);
    }
    k.check(
        c.lab_state.last_run_notice == Some(no_data_body()),
        format!(
            "(b) Requested, ETH, no data: last_run_notice is {:?}, want the derived copy \
             (classified and kept)",
            c.lab_state.last_run_notice
        ),
    );
    drawn_clause(&mut k, &c, &nothing_drawn(), "(b) Requested, ETH, no data");
    // (c)
    step(&mut c, &mut m, to_btc());
    drawn_clause(&mut k, &c, &notice_drawn, "(c) then BTC");
    k.assert("O7 (bug-log #274): a no-data notice is drawn under its run's tuple only");
}

/// O8 — a Stop is keyed to its run's tuple: (a) "Cancelled — Run again" under it; (b) a mid-run
/// pair change keeps the flag and draws "Run"; (c) the pair back draws the Stop again.
#[test]
fn a_stopped_run_is_keyed_to_its_runs_tuple() {
    let stop_drawn = Drawn {
        cancelled: true,
        button: RunState::Cancelled,
        ..nothing_drawn()
    };
    let mut k = Clauses::default();
    // (a)
    let mut c = configured();
    let mut m = LabRunMirror::default();
    for msg in [
        Message::LabRunRequested,
        Message::LabRunStopRequested,
        stopped(),
    ] {
        step(&mut c, &mut m, msg);
    }
    drawn_clause(&mut k, &c, &stop_drawn, "(a) Requested, Stop, stopped");
    // (b)
    let mut c = configured();
    let mut m = LabRunMirror::default();
    for msg in [
        Message::LabRunRequested,
        Message::LabRunStopRequested,
        to_eth(),
        stopped(),
    ] {
        step(&mut c, &mut m, msg);
    }
    k.check(
        c.lab_state.last_run_cancelled,
        "(b) Requested, Stop, ETH, stopped: last_run_cancelled is set (classified and kept)"
            .to_string(),
    );
    drawn_clause(
        &mut k,
        &c,
        &nothing_drawn(),
        "(b) Requested, Stop, ETH, stopped",
    );
    // (c)
    step(&mut c, &mut m, to_btc());
    drawn_clause(&mut k, &c, &stop_drawn, "(c) then BTC");
    k.assert("O8 (bug-log #274): a stopped run is drawn as cancelled under its run's tuple only");
}

/// O9 — a completion with no run in flight answers no accepted request, so its outcome is keyed
/// to no tuple and draws nothing (D10.2's "a completion with no captured tuple stores
/// nothing"): (a) a failure alone; (b) a failure after a completed run, whose result stays drawn
/// ("Re-run").
#[test]
fn a_completion_with_no_run_in_flight_draws_no_outcome() {
    let mut k = Clauses::default();
    // (a)
    let mut c = configured();
    let mut m = LabRunMirror::default();
    step(&mut c, &mut m, failed());
    error_kept_clause(&mut k, &c, "(a) failed alone");
    drawn_clause(&mut k, &c, &nothing_drawn(), "(a) failed alone");
    // (b)
    let mut c = configured();
    let mut m = LabRunMirror::default();
    for msg in [Message::LabRunRequested, ok(12, 2), failed()] {
        step(&mut c, &mut m, msg);
    }
    error_kept_clause(&mut k, &c, "(b) Requested, Ok, failed");
    drawn_clause(
        &mut k,
        &c,
        &Drawn {
            button: RunState::Completed,
            ..nothing_drawn()
        },
        "(b) Requested, Ok, failed",
    );
    k.check(
        on_screen_trades(&c) == Some(12),
        format!(
            "(b) the completed run stays on screen: trade_count {:?}, want Some(12)",
            on_screen_trades(&c)
        ),
    );
    k.assert("O9 (bug-log #274): a completion with no run in flight draws no outcome");
}

/// O10 — an accepted request clears the outcome and keys the next run's; a refused one keys
/// nothing. (a) A request with no pair (`#300`; the pair cleared by a direct write, as
/// `lab_run_request_guard.rs` D3 does: no message clears a selection) is refused and keeps the
/// failed run's error keyed to T_A, drawn again when T_A is back. (b) A second accepted request
/// clears the error ("Running…"), and its own failure after a mid-run pair change is drawn only
/// under T_A.
#[test]
fn an_accepted_request_clears_the_outcome_and_a_refused_one_keys_nothing() {
    let mut k = Clauses::default();
    // (a)
    let mut c = configured();
    let mut m = LabRunMirror::default();
    step(&mut c, &mut m, Message::LabRunRequested);
    step(&mut c, &mut m, failed());
    c.lab_state.pair = None;
    step(&mut c, &mut m, Message::LabRunRequested);
    assert!(
        !c.lab_run_inflight,
        "HARNESS: (a) the request with no pair is refused (no run in flight)"
    );
    step(&mut c, &mut m, to_btc());
    drawn_clause(
        &mut k,
        &c,
        &error_drawn(),
        "(a) Requested, failed, no pair, Requested (refused), BTC",
    );
    // (b)
    let mut c = configured();
    let mut m = LabRunMirror::default();
    for msg in [Message::LabRunRequested, failed(), Message::LabRunRequested] {
        step(&mut c, &mut m, msg);
    }
    k.check(
        c.lab_state.last_run_error.is_none(),
        format!(
            "(b) Requested, failed, Requested: last_run_error is {:?}, want None (cleared)",
            c.lab_state.last_run_error
        ),
    );
    drawn_clause(
        &mut k,
        &c,
        &Drawn {
            button: RunState::Running,
            ..nothing_drawn()
        },
        "(b) Requested, failed, Requested",
    );
    step(&mut c, &mut m, to_eth());
    step(&mut c, &mut m, failed());
    drawn_clause(&mut k, &c, &nothing_drawn(), "(b) then ETH, failed");
    step(&mut c, &mut m, to_btc());
    drawn_clause(&mut k, &c, &error_drawn(), "(b) then BTC");
    k.assert(
        "O10 (bug-log #274): an accepted request clears the outcome and keys the next; a refused \
         one keys nothing",
    );
}

/// O11 — a run's outcome and its result share its requested tuple (D10.1's one capture; bug-log
/// `#275`'s cross-pin): after a completed run, with or without a mid-run pair click,
/// `last_run_tuple` and `last_run_report.tuple` are both T_A.
#[test]
fn a_runs_outcome_and_result_share_its_requested_tuple() {
    let mut k = Clauses::default();
    for (name, clicks) in [
        ("no click", Vec::new()),
        ("a mid-run ETH click", vec![to_eth()]),
    ] {
        let mut c = configured();
        let mut m = LabRunMirror::default();
        step(&mut c, &mut m, Message::LabRunRequested);
        for click in clicks {
            step(&mut c, &mut m, click);
        }
        step(&mut c, &mut m, ok(12, 2));
        k.check(
            c.lab_state.last_run_tuple == Some(t_a()) && last_tuple(&c) == Some(t_a()),
            format!(
                "{name}: last_run_tuple {:?} and last_run_report.tuple {:?}, want T_A both",
                c.lab_state.last_run_tuple,
                last_tuple(&c)
            ),
        );
    }
    k.assert("O11 (bug-log #274): a run's outcome and result must share its requested tuple");
}

/// O12 — the `#325` form, through the real `open_lab_from_compare`: a Lab run in flight, then an
/// empty Compare cell's "Run" on ETHUSDT. Its arm moves the Lab to the cell's tuple, and the
/// binary chains a `LabRunRequested` that the `#279` door drops (HARNESS: both asserted, so the
/// test does not send it). The in-flight run's failure is kept and drawn nothing of under the
/// cell's tuple.
#[test]
fn a_compare_run_whose_request_the_door_drops_leaves_the_failed_runs_error_undrawn() {
    let mut c = configured();
    let mut m = LabRunMirror::default();
    step(&mut c, &mut m, Message::LabRunRequested);
    let press = Message::RunInLabFromCompare {
        strategy: StrategyId::new("v0.sma"),
        pair: binance("ETHUSDT"),
        range: DateRange::Preset(Preset::H1_2024),
    };
    assert!(
        matches!(
            ui::lab::runner::lab_run_chained_by(&press),
            Some(Message::LabRunRequested)
        ),
        "HARNESS: the empty cell's press chains a LabRunRequested"
    );
    step(&mut c, &mut m, press);
    assert!(
        ui::lab::runner::is_lab_run_request_while_in_flight(&c, &Message::LabRunRequested),
        "HARNESS: the binary's door drops the chained request (a run is in flight)"
    );
    assert_eq!(
        c.lab_state.tuple(),
        Some(t_b()),
        "HARNESS: the press moved the Lab to the cell's tuple, T_B"
    );
    step(&mut c, &mut m, failed());
    let mut k = Clauses::default();
    error_kept_clause(&mut k, &c, "Requested, the cell's Run (dropped), failed");
    drawn_clause(
        &mut k,
        &c,
        &nothing_drawn(),
        "Requested, the cell's Run (dropped), failed",
    );
    k.assert(
        "O12 (bug-log #274): a Compare run whose request the door drops must leave the in-flight \
         run's error undrawn under the cell's tuple",
    );
}

/// W5 — bug-log `#274`: the Lab view reads the last run's outcome only through its on-screen
/// gate. Every mention of `last_run_error`, `last_run_notice` and `last_run_cancelled` in
/// production `screens/lab.rs` is a call of its `_on_screen()` accessor (an alias such as
/// `lab.last_run_error`, or a destructure naming the field, is a mention and fails); the Run
/// button's state is built once, by `run_state`, and the button `view` draws is that state.
/// Declared limit: a read through a helper in another module is not seen.
#[test]
fn the_lab_view_reads_the_run_outcome_only_through_its_on_screen_gate() {
    let (production, line_of) = production_flat(LAB_VIEW_SRC, "screens/lab.rs");
    assert_eq!(
        production.matches("kpi_strip::view_for_lab(").count(),
        1,
        "HARNESS: screens/lab.rs is the Lab view (one `kpi_strip::view_for_lab(` call)"
    );
    let k = needle_report(
        &production,
        &line_of,
        &[
            ("last_run_error", 2),
            ("last_run_error_on_screen()", 2),
            ("last_run_notice", 1),
            ("last_run_notice_on_screen()", 1),
            ("last_run_cancelled", 1),
            ("last_run_cancelled_on_screen()", 1),
            ("RunState::from_cockpit_with_selection(", 1),
            ("run_state(model)", 1),
            ("run_button::view(&run_state,", 1),
        ],
    );
    k.assert(
        "W5 (bug-log #274): screens::lab must read the run's outcome only through LabState's \
         _on_screen accessors, build the Run button's state only through run_state and draw that \
         state",
    );
}

// ── bug-log #275: a Lab run's markers are drawn only with its result (ADR-0055 D10.9) ──

/// The markers the Lab draws, before its coin filter (`Cockpit::chart_markers_on_screen`).
fn markers_drawn(c: &Cockpit) -> usize {
    c.chart_markers_on_screen().len()
}

/// The id of the last stored run result, on screen or not (`LabState::last_run_report`).
fn last_run(c: &Cockpit) -> Option<LabRunId> {
    c.lab_state.last_run_report.as_ref().map(|r| r.run_id)
}

/// T_A's twin on [`custom`]'s committed range (F2's draft and commit rows).
fn t_custom() -> LabTuple {
    LabTuple::new(
        &StrategyId::new("v0.sma"),
        Venue::Binance,
        &Symbol::new("BTCUSDT"),
        DateRange::Custom {
            start_raw: SmolStr::new("2024-01-01T00:00:00Z"),
            end_raw: SmolStr::new("2024-02-01T00:00:00Z"),
        },
        LabDataSource::Synthetic,
        Some(SmaWindows { fast: 20, slow: 50 }),
    )
}

/// [`configured`] with a committed Custom range, so a keystroke is classified against a Custom
/// live range (a Preset one classifies every keystroke as `Clear`,
/// `LabState::classify_custom_edit`).
fn custom() -> Cockpit {
    let mut c = configured();
    update(
        &mut c,
        Message::LabSelectRange(DateRange::Custom {
            start_raw: SmolStr::new("2024-01-01T00:00:00Z"),
            end_raw: SmolStr::new("2024-02-01T00:00:00Z"),
        }),
    );
    c
}

/// `c`, then a run requested and completed on screen with 2 fills. HARNESS: the run's 2 fills
/// reached the run slot (D10.4, `#246`'s dispatch; D10.11's slot; the id is F1's subject, not
/// asserted here).
fn ran_from(mut c: Cockpit) -> (Cockpit, LabRunMirror) {
    let mut m = LabRunMirror::default();
    step(&mut c, &mut m, Message::LabRunRequested);
    let returned = step(&mut c, &mut m, ok(12, 2));
    assert!(
        returned == Some(2) && run_len(&c) == Some(2),
        "HARNESS: the run returned its 2 fills ({returned:?}) and the run slot holds them ({:?})",
        run_len(&c)
    );
    (c, m)
}

/// [`ran_from`] on [`configured`]: T_A's run, on screen.
fn ran() -> (Cockpit, LabRunMirror) {
    ran_from(configured())
}

/// F1 — bug-log `#275` (ADR-0055 D10.9), the populated state: a run completed under its own
/// tuple tags the chart's markers with the id of the result it stored, and the Lab draws them.
#[test]
fn a_completed_runs_fills_are_drawn_and_carry_its_run() {
    let (c, _m) = ran();
    let mut k = Clauses::default();
    k.check(
        run_tag(&c).is_some() && run_tag(&c) == last_run(&c),
        format!(
            "the run slot's id is the stored result's: {:?}, last {:?}",
            run_tag(&c),
            last_run(&c)
        ),
    );
    k.check(
        markers_drawn(&c) == 2,
        format!(
            "chart_markers_on_screen() holds the run's 2 fills: {}",
            markers_drawn(&c)
        ),
    );
    k.assert("F1 (bug-log #275): a completed run's fills are drawn and carry its run");
}

/// F2 — bug-log `#275`, the event-layer pair: every tuple writer after a completed run hides
/// its fills with its result (want 0), and the two messages that keep the tuple and the result
/// (a Custom draft keystroke, a screen round trip) keep them drawn (want 2, the `#161` partners).
/// Each row: the drawn count; the slot still holds the run's 2 fills under its id (the gate
/// hides, nothing clears); and the fills go exactly when the KPIs go.
#[test]
fn a_tuple_writer_after_a_completed_run_hides_its_fills() {
    let v1 = || StrategyId::new("v1.momentum");
    let rows: Vec<(&str, bool, Vec<Message>, usize)> = vec![
        (
            "strategy",
            false,
            vec![Message::LabSelectPrimaryStrategy(v1())],
            0,
        ),
        (
            "range",
            false,
            vec![Message::LabSelectRange(DateRange::Preset(Preset::H2_2024))],
            0,
        ),
        (
            "source",
            false,
            vec![Message::LabSelectDataSource(LabDataSource::YahooCache)],
            0,
        ),
        (
            "pair",
            false,
            vec![Message::LabSelectPair(
                Venue::Binance,
                Symbol::new("ETHUSDT"),
            )],
            0,
        ),
        (
            "Open in Lab",
            false,
            vec![Message::OpenStrategyInLab(v1())],
            0,
        ),
        (
            "Inspect",
            false,
            vec![Message::InspectStrategyFromLeaderboard {
                strategy: v1(),
                coin: Symbol::new("BTCUSDT"),
                lookback: LeaderboardLookback::H2_2024,
            }],
            0,
        ),
        (
            "Compare press",
            false,
            vec![Message::OpenLabFromCompare {
                strategy: v1(),
                pair: Some((Venue::Binance, Symbol::new("BTCUSDT"))),
                range: DateRange::Preset(Preset::H1_2024),
            }],
            0,
        ),
        (
            "Custom commit",
            true,
            vec![Message::LabCustomRangeEdited {
                start_raw: SmolStr::new("2024-01-01T00:00:00Z"),
                end_raw: SmolStr::new("2024-03-01T00:00:00Z"),
            }],
            0,
        ),
        (
            "Custom draft",
            true,
            vec![Message::LabCustomRangeEdited {
                start_raw: SmolStr::new("2024-01-01T00:00:00Z"),
                end_raw: SmolStr::new("2024-03"),
            }],
            2,
        ),
        (
            "screen round trip",
            false,
            vec![
                Message::SwitchScreen(Screen::Live),
                Message::SwitchScreen(Screen::Lab),
            ],
            2,
        ),
    ];
    let mut k = Clauses::default();
    for (name, on_custom, msgs, want) in rows {
        let (base_tuple, (mut c, mut m)) = if on_custom {
            (t_custom(), ran_from(custom()))
        } else {
            (t_a(), ran())
        };
        let run1 = last_run(&c);
        for msg in msgs {
            step(&mut c, &mut m, msg);
        }
        if on_custom {
            let committed =
                c.lab_state.custom_draft.is_none() && c.lab_state.range != base_tuple.range;
            assert!(
                committed == (want == 0),
                "HARNESS: {name} is a {} keystroke (draft {:?}, range {:?})",
                if want == 0 { "committing" } else { "draft" },
                c.lab_state.custom_draft,
                c.lab_state.range
            );
        }
        k.check(
            markers_drawn(&c) == want,
            format!("{name}: drawn {}, want {want}", markers_drawn(&c)),
        );
        k.check(
            run_len(&c) == Some(2) && run1.is_some() && run_tag(&c) == run1,
            format!(
                "{name}: the slot still holds the run's 2 fills under its id: {:?}, tag {:?}, \
                 run {run1:?}",
                run_len(&c),
                run_tag(&c)
            ),
        );
        k.check(
            (want == 0) == on_screen_trades(&c).is_none(),
            format!(
                "{name}: the fills go with the KPIs: last_run_on_screen trades {:?}",
                on_screen_trades(&c)
            ),
        );
    }
    k.assert("F2 (bug-log #275): a tuple writer after a completed run hides its fills");
}

/// F3 — bug-log `#275`: the run's tuple coming back does not redraw its fills, as it does not
/// redraw its KPIs (the result was dropped): a strategy away and back, and an Open in Lab of
/// the strategy on screen (the tuple never moves, the result goes). HARNESS: T_A is on screen.
/// The slot clause keeps the pass from being vacuous (`#187`): the fills are there, hidden.
#[test]
fn a_runs_tuple_that_comes_back_does_not_redraw_its_fills() {
    let rows: Vec<(&str, Vec<Message>)> = vec![
        (
            "strategy away and back",
            vec![
                Message::LabSelectPrimaryStrategy(StrategyId::new("v1.momentum")),
                Message::LabSelectPrimaryStrategy(StrategyId::new("v0.sma")),
            ],
        ),
        (
            "Open in Lab of v0.sma",
            vec![Message::OpenStrategyInLab(StrategyId::new("v0.sma"))],
        ),
    ];
    let mut k = Clauses::default();
    for (name, msgs) in rows {
        let (mut c, mut m) = ran();
        let run1 = last_run(&c);
        for msg in msgs {
            step(&mut c, &mut m, msg);
        }
        assert_eq!(
            c.lab_state.tuple(),
            Some(t_a()),
            "HARNESS: {name} leaves T_A on screen"
        );
        k.check(
            markers_drawn(&c) == 0,
            format!("{name}: drawn {}, want 0", markers_drawn(&c)),
        );
        k.check(
            run_len(&c) == Some(2) && run1.is_some() && run_tag(&c) == run1,
            format!(
                "{name}: the slot holds the run's 2 fills under its id: {:?}, tag {:?}, run \
                 {run1:?}",
                run_len(&c),
                run_tag(&c)
            ),
        );
        k.check(
            on_screen_trades(&c).is_none(),
            format!("{name}: no result on screen: {:?}", on_screen_trades(&c)),
        );
    }
    k.assert("F3 (bug-log #275): a run's tuple coming back does not redraw its fills");
}

/// F4 — bug-log `#275`, F2's `#161` partner in the provenance dimension: the same writer
/// leaves markers that came from no run drawn. (a) the live ledger's (`ChartMarkersLoaded`)
/// with no run; (b) the live ledger's after a run (since bug-log `#338` in the ledger's own
/// slot, the run's 2 kept in theirs; N2 holds what is drawn before the writer); (c) a boot
/// seed written straight into the ledger's slot (`bin/cockpit.rs`'s, `test_support`'s).
#[test]
fn live_ledger_markers_carry_no_run_and_survive_a_tuple_change() {
    let ledger = |n| {
        Message::ChartMarkersLoaded(Ok(ui::fixtures::synthetic_fills_for(
            Venue::Binance,
            &Symbol::new("BTCUSDT"),
            n,
        )))
    };
    let away = || Message::LabSelectPrimaryStrategy(StrategyId::new("v1.momentum"));
    let mut k = Clauses::default();
    // (a)
    let (mut c, mut m) = (configured(), LabRunMirror::default());
    step(&mut c, &mut m, ledger(3));
    k.check(
        run_tag(&c).is_none() && markers_drawn(&c) == 3,
        format!(
            "(a) ledger, no run: tag {:?}, drawn {}",
            run_tag(&c),
            markers_drawn(&c)
        ),
    );
    step(&mut c, &mut m, away());
    k.check(
        markers_drawn(&c) == 3,
        format!("(a) after the strategy change: drawn {}", markers_drawn(&c)),
    );
    // (b)
    let (mut c, mut m) = ran();
    let run1 = last_run(&c);
    step(&mut c, &mut m, ledger(3));
    k.check(
        markers_len(&c) == Some(3)
            && run1.is_some()
            && run_tag(&c) == run1
            && run_len(&c) == Some(2),
        format!(
            "(b) ledger after a run: ledger {:?}; run slot {:?} holding {:?}, run 1 {run1:?}",
            markers_len(&c),
            run_tag(&c),
            run_len(&c)
        ),
    );
    step(&mut c, &mut m, away());
    k.check(
        markers_drawn(&c) == 3,
        format!("(b) after the strategy change: drawn {}", markers_drawn(&c)),
    );
    // (c)
    let (mut c, mut m) = (configured(), LabRunMirror::default());
    c.chart_markers = PanelState::Ready(ui::fixtures::synthetic_fills_for(
        Venue::Binance,
        &Symbol::new("BTCUSDT"),
        4,
    ));
    step(&mut c, &mut m, away());
    k.check(
        run_tag(&c).is_none() && markers_drawn(&c) == 4,
        format!(
            "(c) a boot seed after the strategy change: tag {:?}, drawn {}",
            run_tag(&c),
            markers_drawn(&c)
        ),
    );
    k.assert("F4 (bug-log #275): markers from no run survive a tuple change");
}

/// F5 — bug-log `#275`: a later run on another tuple that has no fills does not draw an
/// earlier run's (HEAD drew run 1's triangles under run 2's KPIs). The slot still holds run 1's.
#[test]
fn a_later_run_on_another_tuple_does_not_draw_an_earlier_runs_fills() {
    let (mut c, mut m) = ran();
    let run1 = last_run(&c);
    step(
        &mut c,
        &mut m,
        Message::LabSelectPrimaryStrategy(StrategyId::new("v1.momentum")),
    );
    step(&mut c, &mut m, Message::LabRunRequested);
    let returned = step(&mut c, &mut m, ok(7, 0));
    let mut k = Clauses::default();
    k.check(
        returned.is_none() && on_screen_trades(&c) == Some(7),
        format!(
            "run 2 is on screen with no markers message: returned {returned:?}, trades {:?}",
            on_screen_trades(&c)
        ),
    );
    k.check(
        markers_drawn(&c) == 0,
        format!("drawn {}, want 0", markers_drawn(&c)),
    );
    k.check(
        run_len(&c) == Some(2) && run1.is_some() && run_tag(&c) == run1,
        format!(
            "the slot still holds run 1's 2 fills under its id: {:?}, tag {:?}, run 1 {run1:?}",
            run_len(&c),
            run_tag(&c)
        ),
    );
    k.assert("F5 (bug-log #275): a later run does not draw an earlier run's fills");
}

/// F6 — bug-log `#275`, review round (R1): a later run of the SAME tuple that sends no fills
/// does not draw an earlier run's. A tag that named the tuple drew run 1's triangles,
/// "(1 trades)" and volume bars beside run 2's KPIs: a slow-SMA edit (`LabSetSmaSlow`; one that
/// changes the windows changes the tuple since bug-log `#276`) and a re-run with no trades. F1's
/// `#161` partner in the run dimension: the same tuple and one more completed run, want 0
/// against F1's 2. Rows: a plain re-run; a slow-SMA edit that keeps the windows, then a re-run;
/// one that changes them (`400`: another tuple of the same selection, the `#275` review round's
/// R1 scenario), then a re-run; and a re-run through a second `LabRunMirror` (an id is the
/// process's, not a mirror's: `LabRunId`). Each row: the tuple on screen is the declared one,
/// run 2 is on screen and is another result, nothing is drawn, and the slot still holds run 1's
/// 2 fills under run 1's id.
#[test]
fn a_same_tuple_rerun_with_no_fills_does_not_draw_an_earlier_runs_fills() {
    let rows: [(&str, Option<Message>, bool, LabTuple); 4] = [
        ("a re-run", None, false, t_a()),
        (
            "a slow-SMA edit that keeps the windows, then a re-run",
            Some(slow("50")),
            false,
            t_a(),
        ),
        (
            "a slow-SMA edit that changes the windows, then a re-run",
            Some(slow("400")),
            false,
            t_w(20, 400),
        ),
        ("a re-run through a second mirror", None, true, t_a()),
    ];
    let mut k = Clauses::default();
    for (name, edit, second_mirror, want) in rows {
        let (mut c, mut m) = ran();
        let run1 = last_run(&c);
        if let Some(msg) = edit {
            step(&mut c, &mut m, msg);
        }
        if second_mirror {
            m = LabRunMirror::default();
        }
        step(&mut c, &mut m, Message::LabRunRequested);
        let returned = step(&mut c, &mut m, ok(7, 0));
        k.check(
            c.lab_state.tuple().as_ref() == Some(&want),
            format!(
                "{name}: the tuple on screen {:?}, want {want:?}",
                c.lab_state.tuple()
            ),
        );
        k.check(
            returned.is_none() && on_screen_trades(&c) == Some(7),
            format!(
                "{name}: run 2 is on screen with no markers message: returned {returned:?}, \
                 trades {:?}",
                on_screen_trades(&c)
            ),
        );
        k.check(
            run1.is_some() && last_run(&c).is_some() && last_run(&c) != run1,
            format!(
                "{name}: run 2's result has an id of its own: {:?}, run 1's {run1:?}",
                last_run(&c)
            ),
        );
        k.check(
            markers_drawn(&c) == 0,
            format!("{name}: drawn {}, want 0", markers_drawn(&c)),
        );
        k.check(
            run_len(&c) == Some(2) && run_tag(&c) == run1,
            format!(
                "{name}: the slot still holds run 1's 2 fills under its id: {:?}, tag {:?}",
                run_len(&c),
                run_tag(&c)
            ),
        );
    }
    k.assert(
        "F6 (bug-log #275): a same-tuple re-run with no fills does not draw an earlier run's fills",
    );
}

/// F7 — bug-log `#275`, review round (the orchestrator's T275-O1 survivor): the gate reads the
/// result ON SCREEN, not the last stored one. Run A with fills (drawn, tagged), a re-run of A,
/// a strategy change to B while it runs, and its completion off screen: `last_run_report` then
/// holds A's second run while B is on screen. HARNESS: B is on screen, `last_run_report` holds
/// the second run (A's tuple, its 9 trades; run 1 had 12) and no markers message came back.
/// Nothing is drawn, and the slot still holds run 1's 2 fills under run 1's id.
#[test]
fn a_rerun_completed_off_screen_draws_no_fills_under_the_tuple_on_screen() {
    let (mut c, mut m) = ran();
    let run1 = last_run(&c);
    step(&mut c, &mut m, Message::LabRunRequested);
    step(
        &mut c,
        &mut m,
        Message::LabSelectPrimaryStrategy(StrategyId::new("v1.momentum")),
    );
    let returned = step(&mut c, &mut m, ok(9, 0));
    let last = c.lab_state.last_run_report.as_ref();
    assert!(
        c.lab_state.tuple().is_some_and(|t| t != t_a())
            && last.is_some_and(|r| r.tuple == t_a() && r.kpis.trade_count == 9)
            && run1.is_some()
            && returned.is_none(),
        "HARNESS: B on screen ({:?}), last_run_report the second run of A ({:?}, trades {:?}), \
         run 1's id {run1:?}, no markers message ({returned:?})",
        c.lab_state.tuple(),
        last.map(|r| &r.tuple),
        last.map(|r| r.kpis.trade_count)
    );
    let mut k = Clauses::default();
    k.check(
        markers_drawn(&c) == 0,
        format!("drawn {}, want 0", markers_drawn(&c)),
    );
    k.check(
        run_len(&c) == Some(2) && run_tag(&c) == run1,
        format!(
            "the slot still holds run 1's 2 fills under its id: {:?}, tag {:?}",
            run_len(&c),
            run_tag(&c)
        ),
    );
    k.assert("F7 (bug-log #275): a re-run completed off screen draws no fills");
}

/// W6 — bug-log `#275` (ADR-0055 D10.9, `#190` wiring): a Lab run's fills reach the chart only
/// through the run mirror, tagged; every other producer stays untagged. `lab/run_mirror.rs`
/// builds one `LabRunMarkersLoaded` and no `ChartMarkersLoaded`; the live ledger's fetch and
/// the fixtures reseed still dispatch `ChartMarkersLoaded`; and no production source under
/// `crates/ui/src` other than `state.rs` (the variant, its arm, the field and the gate) and
/// `lab/run_mirror.rs` names `LabRunMarkersLoaded` or `chart_run_markers` (the run slot, which
/// replaced the tag in bug-log `#338`), the binaries included (each file cut at its first
/// `mod tests {`). In `state.rs` the run slot is assigned once (`chart_run_markers =`, the
/// arm's): no other arm writes or clears it (D10.11).
#[test]
fn run_markers_are_tagged_only_by_the_run_mirror() {
    let mut k = Clauses::default();
    let (mirror, mirror_lines) = flat(RUN_MIRROR_SRC);
    assert_eq!(
        mirror.matches("pubfnobserve(").count(),
        1,
        "HARNESS: lab/run_mirror.rs is the run mirror (one `pub fn observe(`)"
    );
    k.absorb(needle_report(
        &mirror,
        &mirror_lines,
        &[
            ("Message::LabRunMarkersLoaded{", 1),
            ("ChartMarkersLoaded", 0),
        ],
    ));
    let (live, live_lines) = production_flat(COCKPIT_LIVE_SRC, "cockpit_live.rs");
    k.absorb(needle_report(
        &live,
        &live_lines,
        &[("Message::ChartMarkersLoaded,", 1)],
    ));
    let (fixtures, fixtures_lines) = flat(COCKPIT_SRC);
    k.absorb(needle_report(
        &fixtures,
        &fixtures_lines,
        &[("Message::ChartMarkersLoaded(Ok(fills))", 1)],
    ));
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let (mut stack, mut seen, mut offenders) = (vec![root.clone()], Vec::new(), Vec::new());
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("HARNESS: crates/ui/src is readable") {
            let path = entry.expect("HARNESS: a directory entry").path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            let rel = path
                .strip_prefix(&root)
                .expect("HARNESS: under src")
                .to_string_lossy()
                .replace('\\', "/");
            let src = std::fs::read_to_string(&path).expect("HARNESS: a readable source");
            let (mut code, lines) = flat(&src);
            if let Some(cut) = code.find("modtests{") {
                code.truncate(cut);
            }
            if rel == "state.rs" {
                // The variant and its arm, and the arm is the one writer of the run slot.
                k.absorb(needle_report(
                    &code,
                    &lines,
                    &[
                        ("Message::LabRunMarkersLoaded{run,fills}=>", 1),
                        ("LabRunMarkersLoaded", 2),
                        ("chart_run_markers=", 1),
                    ],
                ));
            } else if rel != "lab/run_mirror.rs" {
                for needle in ["LabRunMarkersLoaded", "chart_run_markers"] {
                    for (i, _) in code.match_indices(needle) {
                        offenders.push(format!("src/{rel}:{} `{needle}`", lines[i]));
                    }
                }
            }
            seen.push(rel);
        }
    }
    let must_see = [
        "state.rs",
        "lab/run_mirror.rs",
        "bin/cockpit_live.rs",
        "bin/cockpit.rs",
    ];
    assert!(
        must_see.iter().all(|f| seen.iter().any(|s| s == f)),
        "HARNESS: the walk reads {must_see:?}; it read {} file(s)",
        seen.len()
    );
    k.check(
        offenders.is_empty(),
        format!(
            "{} production source(s) walked; outside state.rs and lab/run_mirror.rs nothing names \
             LabRunMarkersLoaded or chart_run_markers: {offenders:?}",
            seen.len()
        ),
    );
    k.assert(
        "W6 (bug-log #275): only ui::lab::run_mirror::LabRunMirror::observe may tag the chart's \
         markers with a run",
    );
}

/// W7 — bug-log `#275` (ADR-0055 D10.9): the Lab view reads the chart's markers only through
/// `Cockpit::chart_markers_on_screen` (the call is the one `.chart_markers` match) and never
/// reads the run slot (bug-log `#338`). Declared limit, as W2's: a destructuring read has no dot.
#[test]
fn the_lab_view_reads_markers_only_through_chart_markers_on_screen() {
    let (production, line_of) = production_flat(LAB_VIEW_SRC, "screens/lab.rs");
    assert_eq!(
        production.matches("kpi_strip::view_for_lab(").count(),
        1,
        "HARNESS: screens/lab.rs is the Lab view (one `kpi_strip::view_for_lab(` call)"
    );
    let k = needle_report(
        &production,
        &line_of,
        &[
            ("model.chart_markers_on_screen()", 1),
            (".chart_markers", 1),
            ("chart_run_markers", 0),
        ],
    );
    k.assert(
        "W7 (bug-log #275): screens::lab::view must read the chart's markers only through \
         Cockpit::chart_markers_on_screen",
    );
}

// ── bug-log #276: a Lab run's SMA windows are part of its tuple (ADR-0055 D10.10) ──

/// The SMA fast field's keystroke (bug-log `#276`).
fn fast(text: &str) -> Message {
    Message::LabSetSmaFast(text.to_owned())
}

/// The SMA slow field's keystroke (bug-log `#276`).
fn slow(text: &str) -> Message {
    Message::LabSetSmaSlow(text.to_owned())
}

/// [`ran_from`] after `fast "10"` on [`configured`]: T_A's run at 10/50, on screen. HARNESS: its
/// 12 trades are drawn (a fact of the run, whatever the key holds).
fn ran_tuned() -> (Cockpit, LabRunMirror) {
    let mut c = configured();
    step(&mut c, &mut LabRunMirror::default(), fast("10"));
    let (c, m) = ran_from(c);
    assert_eq!(
        on_screen_trades(&c),
        Some(12),
        "HARNESS: the run with 10 typed is on screen"
    );
    (c, m)
}

/// The run's clauses after `when` (bug-log `#276`): drawn (its 12 trades, its 2 fills,
/// "Re-run") or hidden (none of them, "Run"), and in either case stored with its 2 fills in the
/// run slot (`#187`: hidden is not cleared).
fn run_clauses(k: &mut Clauses, c: &Cockpit, drawn: bool, when: &str) {
    let want_trades = drawn.then_some(12);
    k.check(
        on_screen_trades(c) == want_trades,
        format!(
            "{when}: on screen {:?}, want {want_trades:?}",
            on_screen_trades(c)
        ),
    );
    let want_fills = if drawn { 2 } else { 0 };
    k.check(
        markers_drawn(c) == want_fills,
        format!(
            "{when}: drawn {} fills, want {want_fills}",
            markers_drawn(c)
        ),
    );
    let want_state = if drawn {
        RunState::Completed
    } else {
        RunState::Idle
    };
    k.check(
        run_state(c) == want_state,
        format!("{when}: run_state {:?}, want {want_state:?}", run_state(c)),
    );
    k.check(
        last_trades(c) == Some(12) && run_len(c) == Some(2),
        format!(
            "{when}: stored, not cleared: last trades {:?}, run slot {:?}",
            last_trades(c),
            run_len(c)
        ),
    );
}

/// S1 — bug-log `#276` (ADR-0055 D10.10), the entry at the event layer: an SMA edit after a
/// completed run hides it when it changes the committed windows and keeps it drawn when it does
/// not. From `ran()` (20/50): `fast "10"` and `slow "400"` hide; `fast "20"`, `slow "50"`,
/// `fast ""`, and the drafts `fast "1"`, `"abc"`, `"600"` keep. From `ran_tuned()` (10/50): the
/// drafts `1`, `abc`, `600` keep the committed 10 (ADR-0105 D3's draft rule), and `""` and `20`
/// hide. Each row's windows are declared from its input, never read off the subject.
#[test]
fn an_sma_edit_after_a_completed_run_hides_it_only_when_it_changes_the_windows() {
    // (from the 10/50 run, the edit, the committed windows after it, drawn)
    let rows: [(bool, Message, (usize, usize), bool); 13] = [
        (false, fast("10"), (10, 50), false),
        (false, slow("400"), (20, 400), false),
        (false, fast("20"), (20, 50), true),
        (false, slow("50"), (20, 50), true),
        (false, fast(""), (20, 50), true),
        (false, fast("1"), (20, 50), true),
        (false, fast("abc"), (20, 50), true),
        (false, fast("600"), (20, 50), true),
        (true, fast("1"), (10, 50), true),
        (true, fast("abc"), (10, 50), true),
        (true, fast("600"), (10, 50), true),
        (true, fast(""), (20, 50), false),
        (true, fast("20"), (20, 50), false),
    ];
    let mut k = Clauses::default();
    for (tuned, edit, windows, drawn) in rows {
        let (mut c, mut m) = if tuned { ran_tuned() } else { ran() };
        let when = format!(
            "a {} run, then {edit:?} (→ {}/{})",
            if tuned { "10/50" } else { "20/50" },
            windows.0,
            windows.1
        );
        step(&mut c, &mut m, edit);
        run_clauses(&mut k, &c, drawn, &when);
        k.check(
            on_screen_windows(&c) == w(windows.0, windows.1),
            format!("{when}: the windows on screen {:?}", on_screen_windows(&c)),
        );
    }
    k.assert(
        "S1 (bug-log #276): an SMA edit after a completed run must hide it exactly when it changes \
         the committed windows",
    );
}

/// S2 — bug-log `#276`, S1's `#161` partner (the same runs, one edit more): the windows coming
/// back redraw the run, its KPIs, its fills and "Re-run". The middle step is asserted too
/// (hidden, stored, the slot kept), so the end is not drawn by a run that was never hidden.
#[test]
fn the_windows_coming_back_redraw_the_run() {
    // (from the 10/50 run, the edit that hides, the edit that brings the windows back)
    let rows: [(bool, Message, Message); 4] = [
        (false, fast("10"), fast("")),
        (false, fast("10"), fast("20")),
        (false, slow("400"), slow("50")),
        (true, fast(""), fast("10")),
    ];
    let mut k = Clauses::default();
    for (tuned, away, back) in rows {
        let (mut c, mut m) = if tuned { ran_tuned() } else { ran() };
        let name = format!(
            "a {} run, {away:?} then {back:?}",
            if tuned { "10/50" } else { "20/50" }
        );
        step(&mut c, &mut m, away);
        run_clauses(&mut k, &c, false, &format!("{name}: after the first edit"));
        step(&mut c, &mut m, back);
        run_clauses(&mut k, &c, true, &format!("{name}: after the second edit"));
    }
    k.assert("S2 (bug-log #276): the windows coming back must redraw the run");
}

/// S3 — bug-log `#276` (ADR-0055 D10.4 as amended by D10.10, the review's C2): a mid-run SMA
/// edit stores the run under the windows it was requested with and hides it, but its fills are
/// still dispatched (its selection is on screen), tagged with its id and hidden by D10.9's gate;
/// the windows coming back draw the run with its own 2 fills, as HEAD drew them in this sequence.
/// Rows: the edit reverted before the completion (`""`, `"20"`: drawn at once); and the `#161`
/// partner, a mid-run range change (another selection: nothing dispatched).
#[test]
fn a_mid_run_sma_edit_stores_the_run_under_its_windows_and_keeps_its_fills_for_their_return() {
    let mut k = Clauses::default();

    let mut c = configured();
    let mut m = LabRunMirror::default();
    step(&mut c, &mut m, Message::LabRunRequested);
    step(&mut c, &mut m, fast("10"));
    let returned = step(&mut c, &mut m, ok(12, 2));
    k.check(
        returned == Some(2),
        format!("req, fast 10, ok: the run's 2 fills are dispatched, returned {returned:?}"),
    );
    k.check(
        last_tuple(&c) == Some(t_a()) && last_trades(&c) == Some(12),
        format!(
            "req, fast 10, ok: stored under T_A (the windows requested): {:?}",
            last_tuple(&c)
        ),
    );
    k.check(
        run_tag(&c).is_some() && run_tag(&c) == last_run(&c),
        format!(
            "req, fast 10, ok: the slot is tagged with the run's id: {:?} vs {:?}",
            run_tag(&c),
            last_run(&c)
        ),
    );
    k.check(
        on_screen_trades(&c).is_none() && markers_drawn(&c) == 0,
        format!(
            "req, fast 10, ok: nothing drawn under 10/50: on screen {:?}, drawn {}",
            on_screen_trades(&c),
            markers_drawn(&c)
        ),
    );
    step(&mut c, &mut m, fast(""));
    k.check(
        on_screen_trades(&c) == Some(12) && markers_drawn(&c) == 2,
        format!(
            "then fast \"\": the run and its own 2 fills drawn: on screen {:?}, drawn {}",
            on_screen_trades(&c),
            markers_drawn(&c)
        ),
    );

    for back in ["", "20"] {
        let mut c = configured();
        let mut m = LabRunMirror::default();
        step(&mut c, &mut m, Message::LabRunRequested);
        step(&mut c, &mut m, fast("10"));
        step(&mut c, &mut m, fast(back));
        let returned = step(&mut c, &mut m, ok(12, 2));
        run_clauses(
            &mut k,
            &c,
            true,
            &format!("req, fast 10, fast {back:?}, ok (returned {returned:?})"),
        );
        k.check(
            returned == Some(2),
            format!("req, fast 10, fast {back:?}, ok: returned {returned:?}, want Some(2)"),
        );
    }

    let mut c = configured();
    let mut m = LabRunMirror::default();
    step(&mut c, &mut m, Message::LabRunRequested);
    step(
        &mut c,
        &mut m,
        Message::LabSelectRange(DateRange::Preset(Preset::H2_2024)),
    );
    let returned = step(&mut c, &mut m, ok(12, 2));
    k.check(
        returned.is_none() && on_screen_trades(&c).is_none(),
        format!(
            "req, a range change, ok (another selection): returned {returned:?}, want None; on \
             screen {:?}",
            on_screen_trades(&c)
        ),
    );
    k.assert(
        "S3 (bug-log #276): a mid-run SMA edit must store the run under the windows it ran and \
         keep its fills for their return",
    );
}

/// S4 — bug-log `#276`, D10.8 widened: a run that fails after a mid-run SMA edit keeps its
/// error keyed to the windows it was requested with, and draws it only when they come back.
/// Partner (`#161`): the same failure with no edit draws its error and "Retry".
#[test]
fn a_failed_runs_error_is_keyed_to_its_sma_windows() {
    let mut k = Clauses::default();
    let mut c = configured();
    let mut m = LabRunMirror::default();
    step(&mut c, &mut m, Message::LabRunRequested);
    step(&mut c, &mut m, fast("10"));
    step(&mut c, &mut m, failed());
    drawn_clause(&mut k, &c, &nothing_drawn(), "req, fast 10, failed");
    error_kept_clause(&mut k, &c, "req, fast 10, failed");
    k.check(
        c.lab_state.last_run_tuple == Some(t_a()),
        format!(
            "req, fast 10, failed: the outcome is keyed to T_A: {:?}",
            c.lab_state.last_run_tuple
        ),
    );
    step(&mut c, &mut m, fast(""));
    drawn_clause(&mut k, &c, &error_drawn(), "then fast \"\"");

    let mut c = configured();
    let mut m = LabRunMirror::default();
    step(&mut c, &mut m, Message::LabRunRequested);
    step(&mut c, &mut m, failed());
    drawn_clause(&mut k, &c, &error_drawn(), "req, failed (no edit)");
    k.assert("S4 (bug-log #276): a failed run's error must be keyed to its SMA windows");
}

/// T_A with the SMA windows `fast`/`slow` (bug-log `#276`): another tuple of T_A's selection.
fn t_w(fast: usize, slow: usize) -> LabTuple {
    LabTuple {
        sma: Some(SmaWindows { fast, slow }),
        ..t_a()
    }
}

/// `Some(fast/slow)`, a row's declared windows (bug-log `#276`).
fn w(fast: usize, slow: usize) -> Option<SmaWindows> {
    Some(SmaWindows { fast, slow })
}

/// The SMA windows of the tuple on screen (`LabState::tuple`, bug-log `#276`).
fn on_screen_windows(c: &Cockpit) -> Option<SmaWindows> {
    c.lab_state.tuple().and_then(|t| t.sma)
}

/// The windows the Run button's run sends the engine: `lab_run_config`'s (bug-log `#276`).
fn run_windows(c: &Cockpit) -> Option<(Option<usize>, Option<usize>)> {
    ui::lab::runner::lab_run_config(&c.lab_state).map(|r| (r.sma_fast_len, r.sma_slow_len))
}

/// S5 — bug-log `#276`: an SMA edit hides a run only of a strategy whose run reads the windows
/// (`SmaWindows::read_by`, the engine's SMA arm, which W8 pins). Each row runs `id`, then
/// `fast "10"`: the three SMA rows hide the run, key 10/50 and send 10/50; the three others keep
/// it drawn, key no windows and send none. Each row's expectation is declared from the engine's
/// arm, never read off the subject. The reachable alias row: `fast "10"` on `v0.sma`, then a
/// Compare press on `sma_crossover` (an alias), a run and `fast ""`, which hides it.
#[test]
fn an_sma_edit_hides_a_run_only_of_a_strategy_that_reads_the_windows() {
    // (strategy, reads the windows: the engine's SMA arm)
    let rows: [(&str, bool); 6] = [
        ("v0.sma", true),
        ("sma_crossover", true),
        ("v0.sma_cross_ls", true),
        ("pairs_mr_h1", false),
        ("v1.momentum", false),
        ("v0.5.macd", false),
    ];
    let mut k = Clauses::default();
    for (id, reads) in rows {
        let mut c = configured();
        let mut m = LabRunMirror::default();
        step(
            &mut c,
            &mut m,
            Message::LabSelectPrimaryStrategy(StrategyId::new(id)),
        );
        step(&mut c, &mut m, Message::LabRunRequested);
        step(&mut c, &mut m, ok(12, 2));
        k.check(
            on_screen_trades(&c) == Some(12) && last_trades(&c) == Some(12),
            format!(
                "{id}: the run is on screen and stored before the edit: on screen {:?}, stored {:?}",
                on_screen_trades(&c),
                last_trades(&c)
            ),
        );
        step(&mut c, &mut m, fast("10"));
        let (want_on, want_windows, want_run) = if reads {
            (None, w(10, 50), (Some(10), Some(50)))
        } else {
            (Some(12), None, (None, None))
        };
        k.check(
            on_screen_trades(&c) == want_on && last_trades(&c) == Some(12),
            format!(
                "{id}, fast 10: on screen {:?}, want {want_on:?}; stored {:?}",
                on_screen_trades(&c),
                last_trades(&c)
            ),
        );
        k.check(
            on_screen_windows(&c) == want_windows,
            format!(
                "{id}, fast 10: the windows on screen {:?}, want {want_windows:?}",
                on_screen_windows(&c)
            ),
        );
        k.check(
            run_windows(&c) == Some(want_run),
            format!(
                "{id}, fast 10: Run sends {:?}, want {want_run:?}",
                run_windows(&c)
            ),
        );
    }

    let mut c = configured();
    let mut m = LabRunMirror::default();
    step(&mut c, &mut m, fast("10"));
    step(
        &mut c,
        &mut m,
        Message::OpenLabFromCompare {
            strategy: StrategyId::new("sma_crossover"),
            pair: Some((Venue::Binance, Symbol::new("BTCUSDT"))),
            range: DateRange::Preset(Preset::H1_2024),
        },
    );
    step(&mut c, &mut m, Message::LabRunRequested);
    step(&mut c, &mut m, ok(12, 2));
    k.check(
        on_screen_trades(&c) == Some(12)
            && on_screen_windows(&c) == w(10, 50)
            && run_windows(&c) == Some((Some(10), Some(50))),
        format!(
            "fast 10, a Compare press on sma_crossover, a run: on screen {:?}, windows {:?}, Run \
             sends {:?}",
            on_screen_trades(&c),
            on_screen_windows(&c),
            run_windows(&c)
        ),
    );
    step(&mut c, &mut m, fast(""));
    k.check(
        on_screen_trades(&c).is_none() && last_trades(&c) == Some(12),
        format!(
            "then fast \"\": hidden and still stored: on screen {:?}, stored {:?}",
            on_screen_trades(&c),
            last_trades(&c)
        ),
    );
    k.assert(
        "S5 (bug-log #276): an SMA edit must hide a run only of a strategy that reads the windows",
    );
}

/// An S6 row: (name, the messages typed, the windows declared from them; `None` for a
/// strategy that reads none).
type WindowsRow = (&'static str, Vec<Message>, Option<(usize, usize)>);

/// S6 — bug-log `#276`: Run runs the windows the key holds (`lab_run_config` and
/// `LabState::tuple` read one definition, `LabState::sma_windows`; W9). Each row's windows are
/// declared from the typed text: a window commits, a draft keeps the committed one, `""`
/// resets, and a strategy that reads none sends none.
#[test]
fn run_runs_the_windows_the_key_holds() {
    let rows: Vec<WindowsRow> = vec![
        ("nothing typed", vec![], Some((20, 50))),
        ("fast 10", vec![fast("10")], Some((10, 50))),
        ("fast 1", vec![fast("1")], Some((20, 50))),
        ("slow 400", vec![slow("400")], Some((20, 400))),
        ("slow 600", vec![slow("600")], Some((20, 50))),
        (
            "fast 10, fast 1",
            vec![fast("10"), fast("1")],
            Some((10, 50)),
        ),
        (
            "fast 10, fast \"\"",
            vec![fast("10"), fast("")],
            Some((20, 50)),
        ),
        (
            "fast 10, pairs_mr_h1",
            vec![
                fast("10"),
                Message::LabSelectPrimaryStrategy(StrategyId::new("pairs_mr_h1")),
            ],
            None,
        ),
    ];
    let mut k = Clauses::default();
    for (name, msgs, declared) in rows {
        let mut c = configured();
        let mut m = LabRunMirror::default();
        for msg in msgs {
            step(&mut c, &mut m, msg);
        }
        let want_run = declared.map_or((None, None), |(f, s)| (Some(f), Some(s)));
        let want_windows = declared.and_then(|(f, s)| w(f, s));
        k.check(
            run_windows(&c) == Some(want_run),
            format!("{name}: Run sends {:?}, want {want_run:?}", run_windows(&c)),
        );
        k.check(
            on_screen_windows(&c) == want_windows,
            format!(
                "{name}: the windows on screen {:?}, want {want_windows:?}",
                on_screen_windows(&c)
            ),
        );
    }
    k.assert("S6 (bug-log #276): Run must run the windows the key holds");
}

/// S7 — bug-log `#276`: an SMA A/B is a pair for the delta badge. A run at 20/50, `slow "400"`
/// and a run at 20/400: the second is on screen with the first as `prev`, both of one selection
/// and of two tuples (each declared). No fill is drawn (the second run has none; the slot keeps
/// the first's under its id). Then `slow ""` hides the second run, and nothing is drawn: only
/// the last run is mirrored (bug-log `#277`). Partner: M9 (another selection, not paired).
#[test]
fn an_sma_ab_pairs_two_runs_of_one_selection() {
    let (mut c, mut m) = ran();
    let run1 = last_run(&c);
    step(&mut c, &mut m, slow("400"));
    step(&mut c, &mut m, Message::LabRunRequested);
    step(&mut c, &mut m, ok(7, 0));
    let mut k = Clauses::default();
    k.check(
        on_screen_trades(&c) == Some(7) && prev_trades(&c) == Some(12),
        format!(
            "the A/B: on screen {:?}, prev {:?}",
            on_screen_trades(&c),
            prev_trades(&c)
        ),
    );
    k.check(
        last_tuple(&c) == Some(t_w(20, 400)) && prev_tuple(&c) == Some(t_a()),
        format!(
            "the A/B: last {:?} (want 20/400), prev {:?} (want T_A)",
            last_tuple(&c),
            prev_tuple(&c)
        ),
    );
    k.check(
        last_tuple(&c)
            .zip(prev_tuple(&c))
            .is_some_and(|(l, p)| l.same_selection(&p) && l != p),
        "the A/B: last and prev are of one selection and two tuples (the badge pairs them)"
            .to_owned(),
    );
    k.check(
        markers_drawn(&c) == 0 && run_len(&c) == Some(2) && run_tag(&c) == run1,
        format!(
            "the A/B: drawn {}, slot {:?} under {:?} (run 1's {run1:?})",
            markers_drawn(&c),
            run_len(&c),
            run_tag(&c)
        ),
    );
    step(&mut c, &mut m, slow(""));
    k.check(
        on_screen_trades(&c).is_none() && markers_drawn(&c) == 0,
        format!(
            "then slow \"\": on screen {:?}, drawn {}",
            on_screen_trades(&c),
            markers_drawn(&c)
        ),
    );
    k.assert("S7 (bug-log #276): an SMA A/B must pair two runs of one selection");
}

/// S8 — bug-log `#276` (the review's C8): a run stored off screen by a mid-run SMA edit pairs
/// with the next run of its selection. `req, fast "10", ok`: stored under T_A, not drawn under
/// 10/50. Then a run at 10/50: on screen, with the first as `prev`, of one selection (prev's
/// windows the defaults, last's 10/50, both declared). Partner: M9 (a mid-run pair click, then
/// a run: not paired).
#[test]
fn a_run_stored_off_screen_by_a_mid_run_sma_edit_pairs_with_the_next_run() {
    let mut c = configured();
    let mut m = LabRunMirror::default();
    step(&mut c, &mut m, Message::LabRunRequested);
    step(&mut c, &mut m, fast("10"));
    step(&mut c, &mut m, ok(12, 2));
    let mut k = Clauses::default();
    k.check(
        on_screen_trades(&c).is_none() && last_trades(&c) == Some(12),
        format!(
            "req, fast 10, ok: on screen {:?}, stored {:?}",
            on_screen_trades(&c),
            last_trades(&c)
        ),
    );
    step(&mut c, &mut m, Message::LabRunRequested);
    step(&mut c, &mut m, ok(7, 0));
    k.check(
        on_screen_trades(&c) == Some(7) && prev_trades(&c) == Some(12),
        format!(
            "then a run at 10/50: on screen {:?}, prev {:?}",
            on_screen_trades(&c),
            prev_trades(&c)
        ),
    );
    k.check(
        prev_tuple(&c) == Some(t_a()) && last_tuple(&c) == Some(t_w(10, 50)),
        format!(
            "prev {:?} (want T_A), last {:?} (want 10/50)",
            prev_tuple(&c),
            last_tuple(&c)
        ),
    );
    k.check(
        last_tuple(&c)
            .zip(prev_tuple(&c))
            .is_some_and(|(l, p)| l.same_selection(&p)),
        "last and prev are of one selection (the badge pairs them)".to_owned(),
    );
    k.assert(
        "S8 (bug-log #276): a run stored off screen by a mid-run SMA edit must pair with the next \
         run",
    );
}

/// The RAW text of `src`, whitespace-free and cut at its single `modtests{` (bug-log `#276`,
/// W8): an alias list is a list of string literals, which [`flat`] blanks, so this keeps them.
/// It keeps comments too, so a comment that quotes an alias list is counted and W8 fails
/// loudly rather than passing.
fn raw_production_flat(src: &str, file: &str) -> String {
    let mut raw: String = src.chars().filter(|c| !c.is_whitespace()).collect();
    let cuts: Vec<usize> = raw.match_indices("modtests{").map(|(i, _)| i).collect();
    assert_eq!(
        cuts.len(),
        1,
        "HARNESS: {file} must hold exactly one `mod tests {{` in its raw text"
    );
    raw.truncate(cuts[0]);
    raw
}

/// W8 — bug-log `#276`: the engine arm that reads a run's SMA windows is the one
/// `SmaWindows::read_by` names. `read_by` is "the engine writes `strategy` under `v0.sma`'s
/// dir" (`strategy_dir_slug`); so the dir's alias list and the dispatch arm's are one list
/// (it occurs twice), the arm that builds `SmaComposedRunInput` is that list's (once, with no
/// other arm between it and the windows' read), and the engine reads `cfg.sma_fast_len` and
/// `cfg.sma_slow_len` nowhere else.
#[test]
fn the_engine_arm_that_reads_the_windows_is_the_one_read_by_names() {
    let raw = raw_production_flat(ENGINE_SRC, "backtest/src/engine.rs");
    let alias = r#""v0.sma"|"sma_cross"|"sma_crossover"|"sma_cross_h1"|"v0.sma_cross_ls"=>"#;
    let arm = format!("{alias}{{letinput=crate::cli_types::SmaComposedRunInput{{");
    let read = "sma_fast_len:cfg.sma_fast_len,";
    let mut k = Clauses::default();
    let aliases = raw.matches(alias).count();
    k.check(
        aliases == 2,
        format!("the alias list {aliases} time(s), want 2 (the dir slug's and the arm's)"),
    );
    let arms = raw.matches(arm.as_str()).count();
    k.check(arms == 1, format!("the SMA arm {arms} time(s), want 1"));
    let between = raw
        .find(arm.as_str())
        .zip(raw.find(read))
        .filter(|(i, j)| i < j)
        .map(|(i, j)| raw[i..j].matches("=>").count());
    k.check(
        between == Some(1),
        format!("`=>` between the arm and the windows' read: {between:?}, want Some(1)"),
    );
    let (production, line_of) = production_flat(ENGINE_SRC, "backtest/src/engine.rs");
    k.absorb(needle_report(
        &production,
        &line_of,
        &[("cfg.sma_fast_len", 1), ("cfg.sma_slow_len", 1)],
    ));
    k.assert(
        "W8 (bug-log #276): the engine arm that reads the windows must be the one read_by names",
    );
}

/// W9 — bug-log `#276`: the key and the run read one definition of the windows,
/// `LabState::sma_windows` (`SmaWindows::keyed` once): `tuple()` calls it, and so does
/// `lab_run_config`, which reads neither raw field.
#[test]
fn the_key_and_the_run_read_one_definition_of_the_windows() {
    let (state, state_lines) = production_flat(LAB_STATE_SRC, "lab/state.rs");
    let mut k = needle_report(
        &state,
        &state_lines,
        &[("self.sma_windows()", 1), ("SmaWindows::keyed(", 1)],
    );
    let (runner, runner_lines) = production_flat(RUNNER_SRC, "lab/runner.rs");
    k.absorb(needle_report(
        &runner,
        &runner_lines,
        &[
            ("lab.sma_windows()", 1),
            ("lab.sma_fast_len", 0),
            ("lab.sma_slow_len", 0),
        ],
    ));
    k.assert("W9 (bug-log #276): the key and the run must read one definition of the windows");
}

/// W10 — bug-log `#276`: the view pairs the badge on the selection and draws the editor for
/// every strategy that reads the windows (`read_by`); each SMA arm goes through the draft rule
/// (`sma_window_after`), none parses straight into the field; and the run mirror dispatches a
/// run's fills when its selection is on screen.
#[test]
fn the_view_the_arms_and_the_dispatch_read_the_selection_and_the_draft_rule() {
    let (view, view_lines) = production_flat(LAB_VIEW_SRC, "screens/lab.rs");
    let mut k = needle_report(
        &view,
        &view_lines,
        &[
            ("last.tuple.same_selection(&prev.tuple)", 1),
            ("last.tuple==prev.tuple", 0),
            ("SmaWindows::read_by(", 1),
        ],
    );
    let (state, state_lines) = production_flat(STATE_SRC, "state.rs");
    k.absorb(needle_report(
        &state,
        &state_lines,
        &[
            (
                "model.lab_state.sma_fast_len=sma_window_after(&s,model.lab_state.sma_fast_len);",
                1,
            ),
            (
                "model.lab_state.sma_slow_len=sma_window_after(&s,model.lab_state.sma_slow_len);",
                1,
            ),
            ("=parse_sma_window(&s);", 0),
        ],
    ));
    let (mirror, mirror_lines) = flat(RUN_MIRROR_SRC);
    k.absorb(needle_report(
        &mirror,
        &mirror_lines,
        &[(
            "letof_selection=lab.tuple().is_some_and(|t|t.same_selection(&tuple));",
            1,
        )],
    ));
    k.assert(
        "W10 (bug-log #276): the view, the arms and the dispatch must read the selection and the \
         draft rule",
    );
}

// ── bug-logs #337, #338: a run's fills have their own slot (ADR-0055 D10.11) ──

/// The live ledger's message with `n` BTCUSDT fills (bug-logs `#337`, `#338`).
fn ledger_fetch(n: usize) -> Message {
    Message::ChartMarkersLoaded(Ok(ui::fixtures::synthetic_fills_for(
        Venue::Binance,
        &Symbol::new("BTCUSDT"),
        n,
    )))
}

/// The ledger's slot, named (bug-log `#338`): `Ready(n)`, `Loading`, `Empty` or `Error`.
fn ledger_slot(c: &Cockpit) -> String {
    match &c.chart_markers {
        PanelState::Ready(v) => format!("Ready({})", v.len()),
        PanelState::Loading => "Loading".to_owned(),
        PanelState::Empty => "Empty".to_owned(),
        PanelState::Error(_) => "Error".to_owned(),
    }
}

/// Where N1's other fills come from (bug-log `#337`).
#[derive(Clone, Copy, Debug)]
enum Other {
    /// The ledger's, fetched before the run.
    LedgerBefore,
    /// The ledger's, fetched after the run's completion (`#328`'s late fetch).
    LedgerAfter,
    /// A boot seed written straight into the ledger's slot.
    Seed,
}

/// N1 — bug-log `#337` (ADR-0055 D10.11), the entry at the event layer: a completed run that
/// traded nothing draws no fills, whatever the ledger's slot holds: the ledger's 3 fetched
/// before the run, the ledger's 3 fetched after it, a boot seed of 4. Each row's `#161` partner
/// is the same slot with no run, which draws its fills: the run's result is the one dimension,
/// and the drawn count is derived from it. HARNESS per row: the run is on screen (or none is)
/// and returned no markers message, the ledger's slot holds the row's fills, the run slot none.
#[test]
fn a_run_with_no_fills_draws_none_of_the_ledgers_or_a_seeds_fills() {
    let rows = [
        (
            "the ledger's 3, fetched before the run",
            Other::LedgerBefore,
            3,
        ),
        (
            "the ledger's 3, fetched after the run",
            Other::LedgerAfter,
            3,
        ),
        ("a boot seed of 4", Other::Seed, 4),
    ];
    let mut k = Clauses::default();
    for (name, other, n) in rows {
        for with_run in [true, false] {
            let (mut c, mut m) = (configured(), LabRunMirror::default());
            match other {
                Other::LedgerBefore => {
                    step(&mut c, &mut m, ledger_fetch(n));
                }
                Other::Seed => {
                    c.chart_markers = PanelState::Ready(ui::fixtures::synthetic_fills_for(
                        Venue::Binance,
                        &Symbol::new("BTCUSDT"),
                        n,
                    ));
                }
                Other::LedgerAfter => {}
            }
            let returned = if with_run {
                step(&mut c, &mut m, Message::LabRunRequested);
                step(&mut c, &mut m, ok(7, 0))
            } else {
                None
            };
            if matches!(other, Other::LedgerAfter) {
                step(&mut c, &mut m, ledger_fetch(n));
            }
            assert!(
                returned.is_none()
                    && on_screen_trades(&c) == with_run.then_some(7)
                    && markers_len(&c) == Some(n)
                    && run_len(&c).is_none(),
                "HARNESS: {name}, run {with_run}: returned {returned:?}, on screen {:?}, ledger \
                 {:?}, run slot {:?}",
                on_screen_trades(&c),
                markers_len(&c),
                run_len(&c)
            );
            let want = if with_run { 0 } else { n };
            let when = if with_run {
                "a run with no fills on screen"
            } else {
                "no run"
            };
            k.check(
                markers_drawn(&c) == want,
                format!("{name}, {when}: drawn {}, want {want}", markers_drawn(&c)),
            );
        }
    }
    k.assert("N1 (bug-log #337): a run with no fills must draw none of another source's fills");
}

/// N2 — bug-log `#338` (ADR-0055 D10.11), `#328`'s race at the event layer: a ledger message
/// that lands after a completed run writes the ledger's slot alone and leaves the run's 2 fills
/// drawn beside its KPIs: a fetch of 3, a failed fetch, and `SelectSymbol` (its `Loading`; the
/// Lab keeps its pair, so the result stays, K5). A control (the order; it pins T338-P1): the
/// fetch before the run, outranked by the run's fills while its result is on screen and kept in
/// its own slot. The drawn count's `#161` partner is F4 (b): the same late fetch, then a tuple
/// writer, draws the ledger's 3. And the moment between the completion and its markers message
/// (iced runs the returned `Task::done` as a later message): nothing drawn, not the ledger's 3;
/// then the run's 2. Each row's ledger slot is declared from its message.
#[test]
fn a_ledger_message_after_a_completed_run_leaves_its_fills_drawn() {
    let rows: [(&str, Message, &str); 3] = [
        ("a fetch of 3", ledger_fetch(3), "Ready(3)"),
        (
            "a failed fetch",
            Message::ChartMarkersLoaded(Err(SmolStr::new("audit query failed"))),
            "Error",
        ),
        (
            "SelectSymbol",
            Message::SelectSymbol(Venue::Binance, Symbol::new("ETHUSDT")),
            "Loading",
        ),
    ];
    let mut k = Clauses::default();
    for (name, msg, want_ledger) in rows {
        let (mut c, mut m) = ran();
        let run1 = last_run(&c);
        step(&mut c, &mut m, msg);
        k.check(
            on_screen_trades(&c) == Some(12) && markers_drawn(&c) == 2,
            format!(
                "{name} after the run: on screen {:?}, drawn {}, want the run's 2",
                on_screen_trades(&c),
                markers_drawn(&c)
            ),
        );
        k.check(
            ledger_slot(&c) == want_ledger
                && run1.is_some()
                && run_tag(&c) == run1
                && run_len(&c) == Some(2),
            format!(
                "{name}: ledger {} (want {want_ledger}); run slot {:?} holding {:?}, run 1 \
                 {run1:?}",
                ledger_slot(&c),
                run_tag(&c),
                run_len(&c)
            ),
        );
    }
    // The control: the same fetch before the run (T338-P1).
    let mut c = configured();
    step(&mut c, &mut LabRunMirror::default(), ledger_fetch(3));
    let (c, _m) = ran_from(c);
    k.check(
        markers_drawn(&c) == 2 && ledger_slot(&c) == "Ready(3)" && run_len(&c) == Some(2),
        format!(
            "a fetch of 3 before the run: drawn {} (want the run's 2), ledger {}, run slot {:?}",
            markers_drawn(&c),
            ledger_slot(&c),
            run_len(&c)
        ),
    );
    // The moment between the completion and its markers message.
    let (mut c, mut m) = (configured(), LabRunMirror::default());
    step(&mut c, &mut m, ledger_fetch(3));
    step(&mut c, &mut m, Message::LabRunRequested);
    let done = ok(12, 2);
    let markers = m.observe(&mut c.lab_state, &done, || OffsetDateTime::UNIX_EPOCH);
    update(&mut c, done);
    k.check(
        on_screen_trades(&c) == Some(12) && markers_drawn(&c) == 0,
        format!(
            "before its markers message: on screen {:?}, drawn {}, want none (not the ledger's 3)",
            on_screen_trades(&c),
            markers_drawn(&c)
        ),
    );
    let Some(markers) = markers else {
        panic!("HARNESS: the completion on screen returns its markers message");
    };
    step(&mut c, &mut m, markers);
    k.check(
        markers_drawn(&c) == 2,
        format!(
            "after its markers message: drawn {}, want the run's 2",
            markers_drawn(&c)
        ),
    );
    k.assert(
        "N2 (bug-log #338): a ledger message after a completed run must leave its fills drawn",
    );
}

/// One of N3's tuple writers: its name and the message it sends.
type TupleWriter = (&'static str, fn() -> Message);

/// N3's and G2's tuple writers (bug-logs `#338`, `#351`): each drops a completed run's result.
fn result_dropping_writers() -> [TupleWriter; 6] {
    [
        ("strategy", || {
            Message::LabSelectPrimaryStrategy(StrategyId::new("v1.momentum"))
        }),
        ("range", || {
            Message::LabSelectRange(DateRange::Preset(Preset::H2_2024))
        }),
        ("source", || {
            Message::LabSelectDataSource(LabDataSource::YahooCache)
        }),
        ("Open in Lab", || {
            Message::OpenStrategyInLab(StrategyId::new("v1.momentum"))
        }),
        ("Inspect", || Message::InspectStrategyFromLeaderboard {
            strategy: StrategyId::new("v1.momentum"),
            coin: Symbol::new("BTCUSDT"),
            lookback: LeaderboardLookback::H2_2024,
        }),
        ("Compare press", || Message::OpenLabFromCompare {
            strategy: StrategyId::new("v1.momentum"),
            pair: Some((Venue::Binance, Symbol::new("BTCUSDT"))),
            range: DateRange::Preset(Preset::H1_2024),
        }),
    ]
}

/// N3 — bug-log `#338` (ADR-0055 D10.11): the ledger's fills are drawn again when a run's result
/// goes. After the ledger's 3 and then a run with 2, every tuple writer (strategy, range,
/// source, Open in Lab, Inspect, a Compare press) drops the result and draws the ledger's 3
/// (HEAD drew none: the run's fills had replaced them); the run's 2 stay in their slot under its
/// id, hidden. Partner (`#161`, the ledger dimension): the same writer with no fetch draws none,
/// the ledger's slot still `Loading`. The pair writer is F2's alone: the ledger's BTCUSDT fills
/// are filtered off an ETHUSDT chart, and the binary refetches on it.
#[test]
fn the_ledgers_fills_are_drawn_again_when_a_runs_result_goes() {
    let mut k = Clauses::default();
    for (name, writer) in result_dropping_writers() {
        for fetched in [true, false] {
            let mut c = configured();
            if fetched {
                step(&mut c, &mut LabRunMirror::default(), ledger_fetch(3));
            }
            let (mut c, mut m) = ran_from(c);
            let run1 = last_run(&c);
            step(&mut c, &mut m, writer());
            let want = if fetched { 3 } else { 0 };
            k.check(
                on_screen_trades(&c).is_none() && markers_drawn(&c) == want,
                format!(
                    "{name}, fetched {fetched}: on screen {:?}, drawn {}, want {want}",
                    on_screen_trades(&c),
                    markers_drawn(&c)
                ),
            );
            k.check(
                markers_len(&c) == fetched.then_some(3)
                    && run1.is_some()
                    && run_tag(&c) == run1
                    && run_len(&c) == Some(2),
                format!(
                    "{name}, fetched {fetched}: ledger {:?}; run slot {:?} holding {:?}, run 1 \
                     {run1:?}",
                    markers_len(&c),
                    run_tag(&c),
                    run_len(&c)
                ),
            );
        }
    }
    k.assert("N3 (bug-log #338): the ledger's fills must be drawn again when a run's result goes");
}

/// N4 — bug-log `#338` (ADR-0055 D10.11): a hovered fill is read from the fills the Lab draws
/// (`build_tooltip_view` through `chart_markers_on_screen`), the run's while its result is on
/// screen. After the ledger's 3 and then a run with 2, `Fill(1)` reads the run's second fill
/// (its time is not the ledger's second's: `synthetic_fills_for` spreads `n` fills over the
/// hour) and `Fill(2)` reads nothing. Partner (`#161`, the result dimension): the ledger's 3
/// with no run, where `Fill(2)` reads the ledger's third. The times are derived from the
/// fixture, never read off the subject.
#[test]
fn a_hovered_fill_is_read_from_the_fills_the_lab_draws() {
    let btc = |n| ui::fixtures::synthetic_fills_for(Venue::Binance, &Symbol::new("BTCUSDT"), n);
    let (run_fills, ledger_fills) = (btc(2), btc(3));
    assert_ne!(
        run_fills[1].venue_ts, ledger_fills[1].venue_ts,
        "HARNESS: the run's second fill and the ledger's are told apart by their time"
    );
    let hover = |c: &mut Cockpit, i| {
        update(c, Message::ChartMarkerHovered(ChartMarkerIndex::Fill(i)));
        c.chart_tooltip.as_ref().map(|t| t.ts)
    };
    let mut k = Clauses::default();
    let mut c = configured();
    step(&mut c, &mut LabRunMirror::default(), ledger_fetch(3));
    let (mut c, _m) = ran_from(c);
    let (one, two) = (hover(&mut c, 1), hover(&mut c, 2));
    k.check(
        one == Some(run_fills[1].venue_ts),
        format!(
            "a run on screen, Fill(1): {one:?}, want the run's second fill's {:?}",
            run_fills[1].venue_ts
        ),
    );
    k.check(
        two.is_none(),
        format!("a run on screen, Fill(2): {two:?}, want none (the run has 2)"),
    );
    let mut c = configured();
    step(&mut c, &mut LabRunMirror::default(), ledger_fetch(3));
    let two = hover(&mut c, 2);
    k.check(
        two == Some(ledger_fills[2].venue_ts),
        format!(
            "no run, Fill(2): {two:?}, want the ledger's third fill's {:?}",
            ledger_fills[2].venue_ts
        ),
    );
    k.assert("N4 (bug-log #338): a hovered fill must be read from the fills the Lab draws");
}

/// N5 — bug-log `#338` (ADR-0055 D10.11 with D10.10): an SMA edit that hides a run's result
/// draws the ledger's fills until the windows come back, then the run's own again. Rows: the
/// edit after the completion, and a mid-run edit (the completion lands under the edited windows
/// and is stored under its own, `#276`), each × the ledger's 3 fetched before the run or not
/// (`#161`, the ledger dimension: drawn 3 against 0, derived from the fetch). After the edit: no
/// result on screen, the run still stored (12 trades), the ledger's slot as fetched, the run's 2
/// in their slot under its id. After `fast("")` (an empty field resets the window, D10.10): the
/// run on screen and its 2 drawn, fetched or not. HEAD drew none after the edit: the run's
/// fills had replaced the ledger's. HARNESS per row: the completion returned its 2 fills and
/// stored a result.
#[test]
fn a_run_hidden_by_an_sma_edit_draws_the_ledgers_fills_until_its_windows_come_back() {
    let mut k = Clauses::default();
    for mid_run in [false, true] {
        for fetched in [true, false] {
            let when = if mid_run {
                "a mid-run edit"
            } else {
                "an edit after the run"
            };
            let name = format!("{when}, fetched {fetched}");
            let (mut c, mut m) = (configured(), LabRunMirror::default());
            if fetched {
                step(&mut c, &mut m, ledger_fetch(3));
            }
            step(&mut c, &mut m, Message::LabRunRequested);
            if mid_run {
                step(&mut c, &mut m, fast("10"));
            }
            let returned = step(&mut c, &mut m, ok(12, 2));
            if !mid_run {
                step(&mut c, &mut m, fast("10"));
            }
            let run1 = last_run(&c);
            assert!(
                returned == Some(2) && run1.is_some(),
                "HARNESS: {name}: the completion returned its 2 fills ({returned:?}) and stored a \
                 result ({run1:?})"
            );
            let want = if fetched { 3 } else { 0 };
            k.check(
                on_screen_trades(&c).is_none()
                    && last_trades(&c) == Some(12)
                    && markers_drawn(&c) == want,
                format!(
                    "{name}, hidden: on screen {:?}, stored {:?}, drawn {}, want {want}",
                    on_screen_trades(&c),
                    last_trades(&c),
                    markers_drawn(&c)
                ),
            );
            k.check(
                markers_len(&c) == fetched.then_some(3)
                    && run_tag(&c) == run1
                    && run_len(&c) == Some(2),
                format!(
                    "{name}, hidden: ledger {:?}; run slot {:?} holding {:?}, run 1 {run1:?}",
                    markers_len(&c),
                    run_tag(&c),
                    run_len(&c)
                ),
            );
            step(&mut c, &mut m, fast(""));
            k.check(
                on_screen_trades(&c) == Some(12) && markers_drawn(&c) == 2,
                format!(
                    "{name}, the windows back: on screen {:?}, drawn {}, want the run's 2",
                    on_screen_trades(&c),
                    markers_drawn(&c)
                ),
            );
        }
    }
    k.assert(
        "N5 (bug-log #338): an SMA edit that hides a run must draw the ledger's fills until its \
         windows come back",
    );
}

/// N6 — bug-log `#338` (ADR-0055 D10.11), the `#336` note's claim: a re-run of the same tuple
/// that fails, or finds no data, stores nothing (R2.3), so the earlier result stays on screen
/// and so do its own fills, from their slot; the re-run's request clears no slot. Partner
/// (`#161`, the outcome): a re-run that completes with no fills stores a result of its own,
/// which draws none (F6).
#[test]
fn a_failed_rerun_keeps_the_earlier_runs_fills_drawn_with_its_result() {
    let mut k = Clauses::default();
    for (name, outcome) in [
        ("a failed re-run", failed()),
        ("a no-data re-run", no_data()),
    ] {
        let (mut c, mut m) = ran();
        let run1 = last_run(&c);
        step(&mut c, &mut m, Message::LabRunRequested);
        step(&mut c, &mut m, outcome);
        k.check(
            on_screen_trades(&c) == Some(12)
                && last_run(&c) == run1
                && markers_drawn(&c) == 2
                && run_tag(&c) == run1,
            format!(
                "{name}: on screen {:?}, drawn {} (want the earlier run's 2), run slot {:?}, \
                 run 1 {run1:?}",
                on_screen_trades(&c),
                markers_drawn(&c),
                run_tag(&c)
            ),
        );
    }
    let (mut c, mut m) = ran();
    step(&mut c, &mut m, Message::LabRunRequested);
    step(&mut c, &mut m, ok(7, 0));
    k.check(
        on_screen_trades(&c) == Some(7) && markers_drawn(&c) == 0,
        format!(
            "a re-run with no fills: on screen {:?}, drawn {}, want none",
            on_screen_trades(&c),
            markers_drawn(&c)
        ),
    );
    k.assert("N6 (bug-log #338): a failed re-run must keep the earlier run's fills drawn");
}

// ── bug-log #351: the live strategy's signals and a run's result (ADR-0055 D10.12) ──

/// `n` BTCUSDT signals of the live strategy at minutes 15, 30, 45, … of the fixture hour
/// (`ui::fixtures::fake_signal_view`, bug-log `#351`), each at its own time.
fn signal_views(n: usize) -> Vec<trading_core::SignalView> {
    (1..)
        .take(n)
        .map(|i| ui::fixtures::fake_signal_view(15 * i))
        .collect()
}

/// The live ledger's signal message with [`signal_views`]`(n)` (bug-log `#351`).
fn ledger_signals(n: usize) -> Message {
    Message::ChartSignalsLoaded(Ok(signal_views(n)))
}

/// The signals the Lab draws (`Cockpit::chart_signals_on_screen`, bug-log `#351`).
fn signals_drawn(c: &Cockpit) -> usize {
    c.chart_signals_on_screen().len()
}

/// The live ledger's signal slot, named (bug-log `#351`): `Ready(n)`, `Loading`, `Empty` or
/// `Error`.
fn signal_slot(c: &Cockpit) -> String {
    match &c.chart_signals {
        PanelState::Ready(v) => format!("Ready({})", v.len()),
        PanelState::Loading => "Loading".to_owned(),
        PanelState::Empty => "Empty".to_owned(),
        PanelState::Error(_) => "Error".to_owned(),
    }
}

/// G1 — bug-log `#351` (ADR-0055 D10.12), the entry at the event layer: while a run's result is
/// on screen the Lab draws none of the live ledger's signals, whatever their slot holds. Rows:
/// the ledger's 3 fetched before the run or after its completion, beside a run with fills (12
/// trades, 2 fills) or with none (7, 0). Each row's `#161` partner is the same messages with no
/// run, which draws the 3: the result on screen is the one dimension, and the drawn count is
/// derived from it. In every row the slot still holds the 3: the gate writes nothing. HARNESS
/// per row: a run's result is on screen exactly when the row runs one.
#[test]
fn a_runs_result_draws_none_of_the_ledgers_signals() {
    let rows = [
        ("fetched before a run with fills", false, 12, 2),
        ("fetched before a run with no fills", false, 7, 0),
        ("fetched after a run with fills", true, 12, 2),
        ("fetched after a run with no fills", true, 7, 0),
    ];
    let mut k = Clauses::default();
    for (name, after, trades, fills) in rows {
        for with_run in [true, false] {
            let (mut c, mut m) = (configured(), LabRunMirror::default());
            if !after {
                step(&mut c, &mut m, ledger_signals(3));
            }
            if with_run {
                step(&mut c, &mut m, Message::LabRunRequested);
                step(&mut c, &mut m, ok(trades, fills));
            }
            if after {
                step(&mut c, &mut m, ledger_signals(3));
            }
            assert_eq!(
                on_screen_trades(&c),
                with_run.then_some(trades),
                "HARNESS: {name}, run {with_run}: the result on screen"
            );
            let want = if with_run { 0 } else { 3 };
            k.check(
                signals_drawn(&c) == want,
                format!(
                    "{name}, run {with_run}: drawn {}, want {want}",
                    signals_drawn(&c)
                ),
            );
            k.check(
                signal_slot(&c) == "Ready(3)",
                format!(
                    "{name}, run {with_run}: the slot {}, want Ready(3)",
                    signal_slot(&c)
                ),
            );
        }
    }
    k.assert("G1 (bug-log #351): a run's result must draw none of the ledger's signals");
}

/// G2 — bug-log `#351` (ADR-0055 D10.12): the ledger's signals are drawn again when a run's
/// result goes, by every tuple writer that drops it: N3's six ([`result_dropping_writers`]), the
/// pair chip (`LabSelectPair`; the gate hands the ledger's signals over unfiltered, so the old
/// pair's are drawn until `cockpit_live`'s refetch replaces them, bug-log `#328`) and a
/// Custom-range commit (`LabCustomRangeEdited`, bug-log `#230`; it commits only on a Lab already
/// on a Custom range, so that row starts from [`custom`], as F2's does). After the ledger's 3 and
/// then a run with 2 fills, each draws the 3, their slot untouched. Partner (`#161`, the ledger
/// dimension): the same writer with no fetch draws none, the slot still `Loading`. Green on the
/// tree before the fix, which drew the slot whatever was on screen: it pins a fix that hides the
/// signals by destroying them (probes T351-P5, P6, P12). HARNESS: the run's result was on screen
/// before the writer and is not after it.
#[test]
fn the_ledgers_signals_are_drawn_again_when_a_runs_result_goes() {
    let more: [TupleWriter; 2] = [
        ("pair", || {
            Message::LabSelectPair(Venue::Binance, Symbol::new("ETHUSDT"))
        }),
        ("Custom commit", || Message::LabCustomRangeEdited {
            start_raw: SmolStr::new("2024-01-01T00:00:00Z"),
            end_raw: SmolStr::new("2024-03-01T00:00:00Z"),
        }),
    ];
    let mut k = Clauses::default();
    for (name, writer) in result_dropping_writers().into_iter().chain(more) {
        for fetched in [true, false] {
            let mut c = if name == "Custom commit" {
                custom()
            } else {
                configured()
            };
            if fetched {
                update(&mut c, ledger_signals(3));
            }
            let (mut c, mut m) = ran_from(c);
            let before = on_screen_trades(&c);
            step(&mut c, &mut m, writer());
            assert!(
                before == Some(12) && on_screen_trades(&c).is_none(),
                "HARNESS: {name}: the result on screen before the writer {before:?}, after {:?}",
                on_screen_trades(&c)
            );
            let (want, slot) = if fetched {
                (3, "Ready(3)")
            } else {
                (0, "Loading")
            };
            k.check(
                signals_drawn(&c) == want && signal_slot(&c) == slot,
                format!(
                    "{name}, fetched {fetched}: drawn {}, want {want}; the slot {}, want {slot}",
                    signals_drawn(&c),
                    signal_slot(&c)
                ),
            );
        }
    }
    k.assert(
        "G2 (bug-log #351): the ledger's signals must be drawn again when a run's result goes",
    );
}

/// G3 — bug-log `#351` (ADR-0055 D10.12 with D10.10): an SMA edit that hides a run's result
/// draws the ledger's signals until the windows come back, then none again. Rows: the edit after
/// the completion, and a mid-run edit (the completion lands under the edited windows and is
/// stored under its own, `#276`), each × the ledger's 3 fetched before the run or not (`#161`,
/// the ledger dimension: drawn 3 against 0, derived from the fetch). After the edit: drawn and
/// the slot as fetched. After `fast("")` (an empty field resets the window, D10.10): none drawn,
/// the slot still as fetched. HARNESS per row: the completion stored its result (12 trades),
/// hidden after the edit and on screen after `fast("")`.
#[test]
fn a_run_hidden_by_an_sma_edit_draws_the_ledgers_signals_until_its_windows_come_back() {
    let mut k = Clauses::default();
    for mid_run in [false, true] {
        for fetched in [true, false] {
            let when = if mid_run {
                "a mid-run edit"
            } else {
                "an edit after the run"
            };
            let name = format!("{when}, fetched {fetched}");
            let (mut c, mut m) = (configured(), LabRunMirror::default());
            if fetched {
                step(&mut c, &mut m, ledger_signals(3));
            }
            step(&mut c, &mut m, Message::LabRunRequested);
            if mid_run {
                step(&mut c, &mut m, fast("10"));
            }
            step(&mut c, &mut m, ok(12, 2));
            if !mid_run {
                step(&mut c, &mut m, fast("10"));
            }
            assert!(
                last_trades(&c) == Some(12) && on_screen_trades(&c).is_none(),
                "HARNESS: {name}: the result stored {:?}, on screen {:?}",
                last_trades(&c),
                on_screen_trades(&c)
            );
            let (want, slot) = if fetched {
                (3, "Ready(3)")
            } else {
                (0, "Loading")
            };
            k.check(
                signals_drawn(&c) == want && signal_slot(&c) == slot,
                format!(
                    "{name}, hidden: drawn {}, want {want}; the slot {}, want {slot}",
                    signals_drawn(&c),
                    signal_slot(&c)
                ),
            );
            step(&mut c, &mut m, fast(""));
            assert_eq!(
                on_screen_trades(&c),
                Some(12),
                "HARNESS: {name}: the windows back, the result on screen"
            );
            k.check(
                signals_drawn(&c) == 0 && signal_slot(&c) == slot,
                format!(
                    "{name}, the windows back: drawn {}, want none; the slot {}, want {slot}",
                    signals_drawn(&c),
                    signal_slot(&c)
                ),
            );
        }
    }
    k.assert(
        "G3 (bug-log #351): an SMA edit that hides a run must draw the ledger's signals until \
         its windows come back",
    );
}

/// G4 — bug-log `#351` (ADR-0055 D10.12): a hovered signal is read from the signals the Lab
/// draws (`build_tooltip_view` through `chart_signals_on_screen`), so it follows the result on
/// screen, not the stored one. Every row hovers the same `Signal(2)` (as N4 holds `Fill(2)`), so
/// the result is the one dimension (`#161`). After the ledger's 3 and then a run: with its result
/// on screen, none (a stale index the canvas published before the result came builds no
/// tooltip); hidden by `fast "10"`, the third signal's time; with the windows back
/// (`fast ""`), none again. Partner: the ledger's 3 with no run, the third signal's time. The
/// time is minute 45, derived from [`signal_views`], never read off the subject. HARNESS: the
/// result is stored throughout and on screen exactly when the row says.
#[test]
fn a_hovered_signal_is_read_from_the_signals_the_lab_draws() {
    let third = signal_views(3)[2].signal_ts;
    let hover = |c: &mut Cockpit| {
        update(c, Message::ChartMarkerHovered(ChartMarkerIndex::Signal(2)));
        c.chart_tooltip.as_ref().map(|t| t.ts)
    };
    let mut k = Clauses::default();
    let mut c = configured();
    update(&mut c, ledger_signals(3));
    let (mut c, mut m) = ran_from(c);
    for (row, text, on_screen) in [
        ("a run on screen", None, true),
        ("the run hidden by fast \"10\"", Some("10"), false),
        ("the windows back (fast \"\")", Some(""), true),
    ] {
        if let Some(text) = text {
            step(&mut c, &mut m, fast(text));
        }
        assert!(
            last_trades(&c) == Some(12) && on_screen_trades(&c).is_some() == on_screen,
            "HARNESS: {row}: the result stored {:?}, on screen {:?}",
            last_trades(&c),
            on_screen_trades(&c)
        );
        let got = hover(&mut c);
        let want = (!on_screen).then_some(third);
        k.check(
            got == want,
            format!("{row}, Signal(2): {got:?}, want {want:?}"),
        );
    }
    let mut c = configured();
    update(&mut c, ledger_signals(3));
    let got = hover(&mut c);
    k.check(
        got == Some(third),
        format!("no run, Signal(2): {got:?}, want the third signal's {third:?}"),
    );
    k.assert("G4 (bug-log #351): a hovered signal must be read from the signals the Lab draws");
}

/// G5 — bug-log `#351` (ADR-0055 D10.12): the ghost layer follows the result on screen, not a
/// run's flight or its outcome. After the ledger's 3: a first run in flight, and a first run
/// that fails, finds no data or is stopped (R2.3: nothing stored), have no result on screen and
/// draw the 3. After a completed run, a re-run keeps the earlier result on screen, so a re-run
/// in flight (`LabRunRequested` keeps `last_run_report`), and one that fails or finds no data
/// (N6) or is stopped, draw none. A Stop is O8's sequence (`LabRunStopRequested`, then the
/// stopped completion). The `#161` dimension is the result on screen, with the flight on both
/// sides of it (a first run and a re-run in flight), and each row's count is derived from it.
/// HARNESS per row: the result on screen is the declared one, a row with no outcome is in
/// flight, and a row that sends a Stop has it on screen (`last_run_cancelled_on_screen`).
#[test]
fn the_ghost_layer_follows_the_result_on_screen_not_the_runs_outcome() {
    let rows: [(&str, bool, Vec<Message>); 8] = [
        ("a first run in flight", false, vec![]),
        ("a failed first run", false, vec![failed()]),
        ("a no-data first run", false, vec![no_data()]),
        (
            "a stopped first run",
            false,
            vec![Message::LabRunStopRequested, stopped()],
        ),
        ("a re-run in flight", true, vec![]),
        ("a failed re-run", true, vec![failed()]),
        ("a no-data re-run", true, vec![no_data()]),
        (
            "a stopped re-run",
            true,
            vec![Message::LabRunStopRequested, stopped()],
        ),
    ];
    let mut k = Clauses::default();
    for (name, rerun, outcome) in rows {
        let mut c = configured();
        update(&mut c, ledger_signals(3));
        let (mut c, mut m) = if rerun {
            ran_from(c)
        } else {
            (c, LabRunMirror::default())
        };
        step(&mut c, &mut m, Message::LabRunRequested);
        let in_flight = outcome.is_empty();
        let stops = outcome
            .iter()
            .any(|msg| matches!(msg, Message::LabRunStopRequested));
        for msg in outcome {
            step(&mut c, &mut m, msg);
        }
        assert!(
            on_screen_trades(&c) == rerun.then_some(12)
                && c.lab_run_inflight == in_flight
                && c.lab_state.last_run_cancelled_on_screen() == stops,
            "HARNESS: {name}: the result on screen {:?}, in flight {}, a Stop on screen {}",
            on_screen_trades(&c),
            c.lab_run_inflight,
            c.lab_state.last_run_cancelled_on_screen()
        );
        let want = if rerun { 0 } else { 3 };
        k.check(
            signals_drawn(&c) == want,
            format!("{name}: drawn {}, want {want}", signals_drawn(&c)),
        );
    }
    k.assert(
        "G5 (bug-log #351): the ghost layer must follow the result on screen, not the run's \
         flight or outcome",
    );
}

/// W11 — bug-log `#351` (ADR-0055 D10.12): the Lab view reads the live strategy's signals only
/// through `Cockpit::chart_signals_on_screen` (the call is the one `.chart_signals` match), as it
/// reads the fills through `chart_markers_on_screen` (W7). Declared limit, as W2's: a
/// destructuring read has no dot.
#[test]
fn the_lab_view_reads_signals_only_through_chart_signals_on_screen() {
    let (production, line_of) = production_flat(LAB_VIEW_SRC, "screens/lab.rs");
    assert_eq!(
        production.matches("kpi_strip::view_for_lab(").count(),
        1,
        "HARNESS: screens/lab.rs is the Lab view (one `kpi_strip::view_for_lab(` call)"
    );
    let k = needle_report(
        &production,
        &line_of,
        &[
            ("model.chart_signals_on_screen()", 1),
            (".chart_signals", 1),
        ],
    );
    k.assert(
        "W11 (bug-log #351): screens::lab::view must read the signals only through \
         Cockpit::chart_signals_on_screen",
    );
}

// ── bug-log #352: the Lab's "Open position" tile and a run's result (ADR-0055 D10.13) ──

/// The paper loop's rows (bug-log `#352`): `ui::fixtures::fake_v15a_position_btc` and `_eth`,
/// one per coin, as the live stream's `PositionsRefreshed` carries them.
fn paper_positions() -> Vec<trading_core::PositionView> {
    vec![
        ui::fixtures::fake_v15a_position_btc(),
        ui::fixtures::fake_v15a_position_eth(),
    ]
}

/// The paper loop's `PositionsRefreshed` with [`paper_positions`] (bug-log `#352`).
fn paper_refresh() -> Message {
    Message::PositionsRefreshed(paper_positions())
}

/// What the tile draws for the paper loop's row on `coin`, derived from [`paper_positions`],
/// never read off the subject: `paper <coin> <qty>`.
fn paper(coin: &str) -> String {
    let row = paper_positions()
        .into_iter()
        .find(|p| p.symbol == Symbol::new(coin))
        .expect("HARNESS: the paper loop's rows hold one for the coin");
    format!("paper {} {}", row.symbol.0, row.base_qty)
}

/// What the Lab's "Open position" tile draws (`ui::screens::lab::position_tile` on the chart's
/// coin, `chart_pair`), named: `—` beside a run's result, `paper <coin> <qty>`, or `none`.
fn tile(c: &Cockpit) -> String {
    let coin = ui::screens::lab::chart_pair(c).map(|(_, s)| s);
    match ui::screens::lab::position_tile(c, coin.as_ref()) {
        ui::screens::lab::PositionTile::RunResult => "—".to_owned(),
        ui::screens::lab::PositionTile::Paper(Some(p)) => {
            format!("paper {} {}", p.symbol.0, p.base_qty)
        }
        ui::screens::lab::PositionTile::Paper(None) => "none".to_owned(),
    }
}

/// The paper loop's slot, named (bug-log `#352`): `Ready(n)`, `Loading`, `Empty` or `Error`.
fn positions_slot(c: &Cockpit) -> String {
    match &c.positions {
        PanelState::Ready(v) => format!("Ready({})", v.len()),
        PanelState::Loading => "Loading".to_owned(),
        PanelState::Empty => "Empty".to_owned(),
        PanelState::Error(_) => "Error".to_owned(),
    }
}

/// V1 — bug-log `#352` (ADR-0055 D10.13), the entry at the event layer: while a run's result is
/// on screen the Lab's "Open position" tile draws "—", whatever the paper loop holds. Rows: the
/// paper loop's rows refreshed before the run or after its completion, beside a run with fills
/// (12 trades, 2 fills) or with none (7, 0). Each row's `#161` partner is the same messages with
/// no run, which draws the paper loop's BTCUSDT row: the result on screen is the one dimension,
/// and the tile is derived from it. In every row the slot still holds the 2 rows: the gate
/// writes nothing, so the Live screen's readers keep them. HARNESS per row: a run's result is on
/// screen exactly when the row runs one.
#[test]
fn a_runs_result_draws_no_paper_position() {
    let rows = [
        ("refreshed before a run with fills", false, 12, 2),
        ("refreshed before a run with no fills", false, 7, 0),
        ("refreshed after a run with fills", true, 12, 2),
        ("refreshed after a run with no fills", true, 7, 0),
    ];
    let mut k = Clauses::default();
    for (name, after, trades, fills) in rows {
        for with_run in [true, false] {
            let (mut c, mut m) = (configured(), LabRunMirror::default());
            if !after {
                step(&mut c, &mut m, paper_refresh());
            }
            if with_run {
                step(&mut c, &mut m, Message::LabRunRequested);
                step(&mut c, &mut m, ok(trades, fills));
            }
            if after {
                step(&mut c, &mut m, paper_refresh());
            }
            assert_eq!(
                on_screen_trades(&c),
                with_run.then_some(trades),
                "HARNESS: {name}, run {with_run}: the result on screen"
            );
            let want = if with_run {
                "—".to_owned()
            } else {
                paper("BTCUSDT")
            };
            k.check(
                tile(&c) == want,
                format!("{name}, run {with_run}: tile {}, want {want}", tile(&c)),
            );
            k.check(
                positions_slot(&c) == "Ready(2)",
                format!(
                    "{name}, run {with_run}: the slot {}, want Ready(2)",
                    positions_slot(&c)
                ),
            );
        }
    }
    k.assert("V1 (bug-log #352): a run's result must draw no paper position");
}

/// V2 — bug-log `#352` (ADR-0055 D10.13): the paper loop's position is drawn again when a run's
/// result goes, by every tuple writer that drops it: N3's six ([`result_dropping_writers`]), the
/// pair chip (the tile follows the chart's coin, so it draws the paper loop's ETHUSDT row) and a
/// Custom-range commit (from [`custom`], as G2's). After the paper loop's rows and then a run
/// with 2 fills, each draws the coin's row, the slot untouched. Partner (`#161`, the paper
/// dimension): the same writer with no refresh draws `none`, the slot still `Loading`. Green on
/// the tree before the fix, which drew the slot whatever was on screen: it pins a fix that hides
/// the row by clearing the slot (probes T352-P4, P5). HARNESS: the run's result was on screen
/// before the writer and is not after it.
#[test]
fn the_paper_position_is_drawn_again_when_a_runs_result_goes() {
    let more: [TupleWriter; 2] = [
        ("pair", || {
            Message::LabSelectPair(Venue::Binance, Symbol::new("ETHUSDT"))
        }),
        ("Custom commit", || Message::LabCustomRangeEdited {
            start_raw: SmolStr::new("2024-01-01T00:00:00Z"),
            end_raw: SmolStr::new("2024-03-01T00:00:00Z"),
        }),
    ];
    let mut k = Clauses::default();
    for (name, writer) in result_dropping_writers().into_iter().chain(more) {
        let coin = if name == "pair" { "ETHUSDT" } else { "BTCUSDT" };
        for refreshed in [true, false] {
            let mut c = if name == "Custom commit" {
                custom()
            } else {
                configured()
            };
            if refreshed {
                update(&mut c, paper_refresh());
            }
            let (mut c, mut m) = ran_from(c);
            let before = on_screen_trades(&c);
            step(&mut c, &mut m, writer());
            assert!(
                before == Some(12) && on_screen_trades(&c).is_none(),
                "HARNESS: {name}: the result on screen before the writer {before:?}, after {:?}",
                on_screen_trades(&c)
            );
            let (want, slot) = if refreshed {
                (paper(coin), "Ready(2)")
            } else {
                ("none".to_owned(), "Loading")
            };
            k.check(
                tile(&c) == want && positions_slot(&c) == slot,
                format!(
                    "{name}, refreshed {refreshed}: tile {}, want {want}; the slot {}, want {slot}",
                    tile(&c),
                    positions_slot(&c)
                ),
            );
        }
    }
    k.assert("V2 (bug-log #352): the paper position must be drawn again when a run's result goes");
}

/// V3 — bug-log `#352` (ADR-0055 D10.13 with D10.10): an SMA edit that hides a run's result
/// draws the paper loop's row until the windows come back, then "—" again. Rows: the edit after
/// the completion, and a mid-run edit (the completion lands under the edited windows and is
/// stored under its own, `#276`), each × the paper loop's rows refreshed before the run or not
/// (`#161`, the paper dimension: the BTCUSDT row against `none`, derived from the refresh). After
/// the edit: the tile and the slot as refreshed. After `fast("")`: "—", the slot still as
/// refreshed. HARNESS per row: the completion stored its result (12 trades), hidden after the
/// edit and on screen after `fast("")`.
#[test]
fn a_run_hidden_by_an_sma_edit_draws_the_paper_position_until_its_windows_come_back() {
    let mut k = Clauses::default();
    for mid_run in [false, true] {
        for refreshed in [true, false] {
            let when = if mid_run {
                "a mid-run edit"
            } else {
                "an edit after the run"
            };
            let name = format!("{when}, refreshed {refreshed}");
            let (mut c, mut m) = (configured(), LabRunMirror::default());
            if refreshed {
                step(&mut c, &mut m, paper_refresh());
            }
            step(&mut c, &mut m, Message::LabRunRequested);
            if mid_run {
                step(&mut c, &mut m, fast("10"));
            }
            step(&mut c, &mut m, ok(12, 2));
            if !mid_run {
                step(&mut c, &mut m, fast("10"));
            }
            assert!(
                last_trades(&c) == Some(12) && on_screen_trades(&c).is_none(),
                "HARNESS: {name}: the result stored {:?}, on screen {:?}",
                last_trades(&c),
                on_screen_trades(&c)
            );
            let (want, slot) = if refreshed {
                (paper("BTCUSDT"), "Ready(2)")
            } else {
                ("none".to_owned(), "Loading")
            };
            k.check(
                tile(&c) == want && positions_slot(&c) == slot,
                format!(
                    "{name}, hidden: tile {}, want {want}; the slot {}, want {slot}",
                    tile(&c),
                    positions_slot(&c)
                ),
            );
            step(&mut c, &mut m, fast(""));
            assert_eq!(
                on_screen_trades(&c),
                Some(12),
                "HARNESS: {name}: the windows back, the result on screen"
            );
            k.check(
                tile(&c) == "—" && positions_slot(&c) == slot,
                format!(
                    "{name}, the windows back: tile {}, want —; the slot {}, want {slot}",
                    tile(&c),
                    positions_slot(&c)
                ),
            );
        }
    }
    k.assert(
        "V3 (bug-log #352): an SMA edit that hides a run must draw the paper position until its \
         windows come back",
    );
}

/// V4 — bug-log `#352` (ADR-0055 D10.13): the tile follows the result on screen, not a run's
/// flight or its outcome (G5's rows). After the paper loop's rows: a first run in flight, and a
/// first run that fails, finds no data or is stopped (R2.3: nothing stored), have no result on
/// screen and draw the BTCUSDT row. After a completed run, a re-run keeps the earlier result on
/// screen, so a re-run in flight (`LabRunRequested` keeps `last_run_report`), and one that
/// fails, finds no data (N6) or is stopped, draw "—". The `#161` dimension is the result on
/// screen, with the flight and each outcome on both sides of it, and each row's tile is derived
/// from it. HARNESS per row: the result on screen is the declared one, a row with no outcome is
/// in flight, and a row that sends a Stop has it on screen (`last_run_cancelled_on_screen`).
#[test]
fn the_position_tile_follows_the_result_on_screen_not_the_runs_outcome() {
    let rows: [(&str, bool, Vec<Message>); 8] = [
        ("a first run in flight", false, vec![]),
        ("a failed first run", false, vec![failed()]),
        ("a no-data first run", false, vec![no_data()]),
        (
            "a stopped first run",
            false,
            vec![Message::LabRunStopRequested, stopped()],
        ),
        ("a re-run in flight", true, vec![]),
        ("a failed re-run", true, vec![failed()]),
        ("a no-data re-run", true, vec![no_data()]),
        (
            "a stopped re-run",
            true,
            vec![Message::LabRunStopRequested, stopped()],
        ),
    ];
    let mut k = Clauses::default();
    for (name, rerun, outcome) in rows {
        let mut c = configured();
        update(&mut c, paper_refresh());
        let (mut c, mut m) = if rerun {
            ran_from(c)
        } else {
            (c, LabRunMirror::default())
        };
        step(&mut c, &mut m, Message::LabRunRequested);
        let in_flight = outcome.is_empty();
        let stops = outcome
            .iter()
            .any(|msg| matches!(msg, Message::LabRunStopRequested));
        for msg in outcome {
            step(&mut c, &mut m, msg);
        }
        assert!(
            on_screen_trades(&c) == rerun.then_some(12)
                && c.lab_run_inflight == in_flight
                && c.lab_state.last_run_cancelled_on_screen() == stops,
            "HARNESS: {name}: the result on screen {:?}, in flight {}, a Stop on screen {}",
            on_screen_trades(&c),
            c.lab_run_inflight,
            c.lab_state.last_run_cancelled_on_screen()
        );
        let want = if rerun {
            "—".to_owned()
        } else {
            paper("BTCUSDT")
        };
        k.check(
            tile(&c) == want,
            format!("{name}: tile {}, want {want}", tile(&c)),
        );
    }
    k.assert(
        "V4 (bug-log #352): the position tile must follow the result on screen, not the run's \
         flight or outcome",
    );
}

/// The flattened `position_tile` W12 pins (bug-log `#352`): "—" while a run's result is on
/// screen, else the paper loop's row on the coin it is handed.
const POSITION_TILE_DEFINITION: &str = concat!(
    "pubfnposition_tile(model:&Cockpit,coin:Option<&Symbol>)->PositionTile{",
    "ifmodel.lab_state.last_run_on_screen().is_some(){returnPositionTile::RunResult;}",
    "PositionTile::Paper(coin.and_then(|sym|position_for_symbol(model,sym)))}"
);

/// W12 — bug-log `#352` (ADR-0055 D10.13): the Lab view reads the paper loop's positions only
/// through `position_tile`, whose definition is the gate: the view calls it once, on the
/// chart's coin (`active`, W3), and hands the strip what it returns; `position_for_symbol` is
/// called only inside it; `.positions` is read once (inside `position_for_symbol`); and the
/// tile draws `KPI_DASH_PLACEHOLDER` for `RunResult`. Declared limit, as W2's and W11's: a
/// destructuring read has no dot.
#[test]
fn the_lab_view_reads_the_paper_position_only_through_position_tile() {
    let (production, line_of) = production_flat(LAB_VIEW_SRC, "screens/lab.rs");
    assert_eq!(
        production.matches("kpi_strip::view_for_lab(").count(),
        1,
        "HARNESS: screens/lab.rs is the Lab view (one `kpi_strip::view_for_lab(` call)"
    );
    let k = needle_report(
        &production,
        &line_of,
        &[
            (POSITION_TILE_DEFINITION, 1),
            (
                "letactive_position=position_tile(model,active.as_ref().map(|(_,sym)|sym));",
                1,
            ),
            ("position_tile(", 2),
            ("position_for_symbol(model,", 1),
            (".positions", 1),
            ("position_mirror(&active_position,mode)", 1),
            (
                "PositionTile::RunResult=>Text::new(KPI_DASH_PLACEHOLDER)",
                1,
            ),
        ],
    );
    k.assert(
        "W12 (bug-log #352): screens::lab::view must read the paper position only through \
         position_tile",
    );
}
