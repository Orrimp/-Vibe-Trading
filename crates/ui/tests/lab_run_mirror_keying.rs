//! bug-log `#246` (ADR-0055 D10) — a Lab run's result is keyed to the tuple it was REQUESTED
//! for and drawn only under it, at the event layer, through the production
//! `ui::lab::run_mirror::LabRunMirror` and the production `ui::state::update`; since bug-log
//! `#278` (ADR-0055 D10.7), also that the Lab chart's coin is the Lab's pair after every pair
//! writer and both binaries' boot (K1-K9, W3, W4).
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
//! | K1 | bug-log `#278` (ADR-0055 D10.7): `screens::lab::chart_pair` is the Lab's pair, else `selected_symbol`, else the universe's first pair, one case per fallback |
//! | K2, K3 | a Compare cell's press (`OpenLabFromCompare`) and an empty cell's "Run" (`RunInLabFromCompare`) move the chart to the cell's coin with the pair and Run |
//! | K4 | a restored pair (the real `Cockpit::boot` over a tempdir session file) is the chart's coin whatever the binary's boot sets `selected_symbol` to; `Fresh` draws the cold start's pair |
//! | K5 | `SelectSymbol` changes the chart's coin only for a Lab with no pair |
//! | K6, K7 | controls: the pair chip and a leaderboard Inspect move the chart (they write both fields) |
//! | K8 | "Open in Lab" keeps the chart on the Lab's pair; its cold twin seeds the cold start's |
//! | K9 | the fixtures `cockpit` draws its `selected_symbol` until its Lab has a pair, then each press's coin |
//! | W3 | the Lab view reads its coin once, through `chart_pair`, whose definition is the Lab's pair first |
//! | W4 | both binaries' boot sets `selected_symbol` after the boot (the lines K4 and K9 copy), and neither binary's production code writes `lab_state.pair` (reads allowed: `lab_pair_writes`) |
//!
//! K2-K8 check three things after each message ([`coin_clauses`]): the chart's coin, the Lab's
//! pair and the run `lab_run_config` builds (venue and symbol), each expected value derived from
//! the message or the fixture, never measured off the subject. [`split`] is [`configured`] with
//! the Lab's pair on ETHUSDT and `selected_symbol` left on BTCUSDT, the shape a Compare press, a
//! restore or a kept pair leaves.
//!
//! The T-T4 probes (T246-P1..P19, H1..H3) and their measured red sets are recorded in bug-log
//! `#246`; the `#278` probes (T278-R0, P1-P11, HK1) in bug-log `#278`. No cfg on any item: both
//! CI legs list 24 (`scripts/ci_test_target_counts.py`).

#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "source_guard/mod.rs"]
mod source_guard;

use std::sync::Arc;

use rust_decimal::Decimal;
use smol_str::SmolStr;
use time::OffsetDateTime;
use trading_core::{StrategyId, Symbol, Venue};
use ui::lab::equity_loader::LabTuple;
use ui::lab::persistence::RestoreOutcome;
use ui::lab::run_mirror::LabRunMirror;
use ui::lab::runner::RunSummary;
use ui::lab::state::{DateRange, LabDataSource, LabState, Preset};
use ui::leaderboard::LeaderboardLookback;
use ui::state::{Cockpit, Message, PanelState, Screen, update};

/// The binaries' sources and the Lab view's, read at compile time (a build input of this target).
const COCKPIT_LIVE_SRC: &str = include_str!("../src/bin/cockpit_live.rs");
const COCKPIT_SRC: &str = include_str!("../src/bin/cockpit.rs");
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
