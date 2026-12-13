//! bug-log `#246` (ADR-0055 D10) — a Lab run's result is keyed to the tuple it was REQUESTED
//! for and drawn only under it, at the event layer, through the production
//! `ui::lab::run_mirror::LabRunMirror` and the production `ui::state::update`.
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
//! with `LabTuple::new` from literals, never with `LabState::tuple()`, the code under test. No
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
//! | W2 | the Lab view reads the last run only through `last_run_on_screen()` (7 readers) and builds no `LabTuple` of its own |
//!
//! The T-T4 probes (T246-P1..P19, H1..H3) and their measured red sets are recorded in bug-log
//! `#246`. No cfg on any item: both CI legs list 13 (`scripts/ci_test_target_counts.py`).

#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "source_guard/mod.rs"]
mod source_guard;

use std::sync::Arc;

use rust_decimal::Decimal;
use smol_str::SmolStr;
use time::OffsetDateTime;
use trading_core::{StrategyId, Symbol, Venue};
use ui::lab::equity_loader::LabTuple;
use ui::lab::run_mirror::LabRunMirror;
use ui::lab::runner::RunSummary;
use ui::lab::state::{DateRange, LabDataSource, Preset};
use ui::state::{Cockpit, Message, PanelState, update};

/// The binary's source and the Lab view's, read at compile time (a build input of this target).
const COCKPIT_LIVE_SRC: &str = include_str!("../src/bin/cockpit_live.rs");
const LAB_VIEW_SRC: &str = include_str!("../src/screens/lab.rs");

fn t_a() -> LabTuple {
    LabTuple::new(
        &StrategyId::new("v0.sma"),
        Venue::Binance,
        &Symbol::new("BTCUSDT"),
        DateRange::Preset(Preset::H1_2024),
        LabDataSource::Synthetic,
    )
}

fn t_b() -> LabTuple {
    LabTuple::new(
        &StrategyId::new("v0.sma"),
        Venue::Binance,
        &Symbol::new("ETHUSDT"),
        DateRange::Preset(Preset::H1_2024),
        LabDataSource::Synthetic,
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
/// `ChartMarkersLoaded(Ok(f))`; any other returned message fails.
fn step(c: &mut Cockpit, m: &mut LabRunMirror, msg: Message) -> Option<usize> {
    let mk = m.observe(&mut c.lab_state, &msg, || OffsetDateTime::UNIX_EPOCH);
    update(c, msg);
    match mk {
        None => None,
        Some(Message::ChartMarkersLoaded(Ok(fills))) => {
            let n = fills.len();
            let inner = step(c, m, Message::ChartMarkersLoaded(Ok(fills)));
            assert_eq!(
                inner, None,
                "the returned markers message, fed back, must return nothing"
            );
            Some(n)
        }
        Some(other) => panic!("observe returned {other:?}; only ChartMarkersLoaded(Ok) is allowed"),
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

/// `Some(len)` when the chart's markers are `Ready`.
fn markers_len(c: &Cockpit) -> Option<usize> {
    match &c.chart_markers {
        PanelState::Ready(v) => Some(v.len()),
        _ => None,
    }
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
        markers_len(&c) == Some(2),
        format!("chart_markers holds the 2 fills: {:?}", markers_len(&c)),
    );
    k.assert("M1 (bug-log #246): a run completed under its own tuple is drawn");
}

/// M2-M5's shared body: Requested, `click`, then `Completed(Ok(12, 2))`.
fn a_mid_run_click_leaves_the_run_keyed_to_its_request(click: Message, name: &str) {
    let mut c = configured();
    let mut m = LabRunMirror::default();
    step(&mut c, &mut m, Message::LabRunRequested);
    step(&mut c, &mut m, click);
    let markers_before = markers_len(&c);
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
        markers_len(&c) == markers_before,
        format!(
            "chart_markers unchanged by the completion: {:?}, before {markers_before:?}",
            markers_len(&c)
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
        markers_len(&c) == Some(2),
        format!("chart_markers holds the 2 fills: {:?}", markers_len(&c)),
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
/// does not share a tuple with the first, so the view draws no badge (pixel L5).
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
        last_tuple(&c) != prev_tuple(&c),
        format!(
            "last.tuple != prev.tuple (no badge): {:?} vs {:?}",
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

/// `src` blanked by `source_guard::code_only`, flattened whitespace-free with each byte tagged
/// by its source line, and cut at its single `mod tests {` (the `#224` W1 recipe). Returns the
/// part before the cut and the line of each byte.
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
/// field names follow a `,`, not a `.`), the seven readers through the gate (line numbers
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
            ("last_run_on_screen()", 7),
            ("LabTuple", 0),
        ],
    );
    k.assert(
        "W2 (bug-log #246): screens::lab::view must read the last run only through \
         LabState::last_run_on_screen and take its tuple from LabState::tuple",
    );
}
