//! bug-log `#299` (ADR-0055 D10.6) — a click on Compare's empty "Run" cell draws the Lab running
//! the cell's tuple, at the rendered-PIXEL layer (AD-10): the frame it leaves is the frame a Lab
//! Run press on the same tuple leaves (X1), and a click on a populated cell's Sharpe draws the Lab
//! on the tuple with no run (X2, the negative control). X3 proves the two detectors and the
//! scope. X4 (the review round) proves the run is the cell's: its completion draws T_C's stored
//! result as a Lab Run press's completion does, and a completion stored under another tuple
//! draws nothing.
//!
//! ## What this file drives
//!
//! Every frame is built inside `test_support::program_from_build` (the run mirrors are not
//! cloned, `lab/state.rs`'s `impl Clone`, so `program_from_cockpit` would lose them: the `#215`
//! clone trap) and rendered with `iced_test::screenshot` at 1600×900, scale 1.0, Dark, after
//! `ui::force_chart_utc_for_tests()` (`lab_run_mirror_render.rs`'s recipe; each file stays
//! self-contained). Every message goes through [`step`], `cockpit_live`'s iced `update`, the
//! wrapper (bug-log `#299`): `ui::lab::runner::lab_run_chained_by` read first, then
//! [`step_inner`] (`update_inner`'s order: the production door
//! `ui::lab::runner::is_lab_run_request_while_in_flight` (bug-log `#279`), the production
//! `LabRunMirror::observe` and `ui::state::update`, a returned markers message through `step`),
//! then the chained request through `step` again (the batch's `Task::done(run_request)`).
//!
//! The Compare press is not written out: [`press`] builds the production Compare view
//! (`ui::screens::compare::view`) of the frame's base in one `iced_test::Simulator`, clicks the
//! cell's label, and returns the one message the tree published. It runs in the test body,
//! before the render, never inside `boot`.
//!
//! The test calls no clock: `observe`'s clock is `OffsetDateTime::UNIX_EPOCH`. The Synthetic
//! source skips the Lab's only view-side wall-clock read (the Yahoo cadence badge,
//! `screens/lab.rs`; bug-log `#321`). The status bar's activity tape reads `Instant::now()` and
//! sits outside BODY. Two in-flight frames are byte-identical since bug-log `#303` (the spinner's
//! first redraw records its instant and draws phase 0).
//!
//! ## Frames
//!
//! | frame | build | expected |
//! |---|---|---|
//! | L0 | [`lab`]: `v0.sma` × BTCUSDT × `H1_2024`, idle | the base reference |
//! | LT | L0 + the `pairs_mr_h1` chip + the `Last90d` preset, through the Lab's own messages | the idle Lab on T_C |
//! | LR | LT + `LabRunRequested` | the Lab on T_C, in flight: "Running…", Stop, the spinner, the progress bar |
//! | CE | [`compare`]`(false)` + the message a click on its "Run" cell publishes (chained by `step`) | = LR |
//! | CP | [`compare`]`(true)` + the message a click on its "1.42" cell publishes | = LT |
//! | LD | LR + `LabRunCompleted(Ok(S_C))` ([`s_c`]) | T_C's stored result: "Re-run", the KPIs, S_C's chart, fills and position |
//! | CD | CE + the same completion | = LD |
//! | CB | [`compare`]`(false)` + `LabRunRequested` (the base Lab's own run) + CE's press (its chained request dropped at the door) + the completion | = LT: the result is stored under the base tuple and not drawn (ADR-0055 D10.2) |
//!
//! T_C is `pairs_mr_h1` × Binance BTCUSDT × `Preset(Last90d)`. [`compare`] is
//! `lab_run_request_guard.rs`'s twin: its Lab's pair is ETHUSDT (`selected_symbol` stays
//! BTCUSDT), so a press changes the Lab's strategy, pair and range. Since bug-log `#278` the
//! chart draws the Lab's pair (`screens::lab::chart_pair`), so a press arm that drops the cell's
//! pair leaves the ETHUSDT chip and chart on screen, and X1 (the run arm, T278-P6) or X2 (the open
//! arm, T278-P5) sees it in pixels; the guard's D4 and G6-G10 pin it at the event layer.
//!
//! CE can equal LR byte for byte because no Lab view reads what differs between the two
//! cockpits: `selected_strategy`, `compare_screen_state` and `strategies_config`.
//!
//! ## Bands and floors
//!
//! - BODY: rows `[44, 876)`, x `[180, 1600)`. The toolbar is excluded (its badge reflects the
//!   filesystem and the clock), and so is the status bar (the binary's `LabRun` tape row is not
//!   replayed, and it reads `Instant::now()`).
//! - RUN: rows `[206, 252)`, same x range, borrowed from `lab_run_mirror_render.rs`.
//!   MEASURED by `measure` at Step 0 (2026-12-13, on `18da8e1f` plus this fix): the Run row's
//!   foreground spans rows 214..245 on LT ("Run", "Tune…") and 214..236 on LR ("Running…",
//!   Stop, the spinner, the progress bar), inside RUN; BODY(LR) vs BODY(LT) is 5017 px, all of
//!   them in RUN (0 outside), so X3 keeps its outside-RUN clause; BODY(LT) vs BODY(L0) is
//!   17132 px, none of them in RUN; CE vs LR and CP vs LT are 0 px in BODY and in the toolbar.
//!   MEASURED in the review round (same tree plus the wrapper): BODY(LD) vs BODY(LT) is 38025 px
//!   (2088 in RUN, "Re-run"; 35937 outside); CD vs LD and CB vs LT are 0 px in BODY and in the
//!   toolbar; CB vs LD is 38025 px. The X1-X3 values were unchanged.
//! - Floors are fixed literals, half the measured value, never recomputed:
//!   [`RUN_RUNNING_FLOOR`] (RUN(LR) vs RUN(LT)), [`TUPLE_FLOOR`] (BODY(LT) vs BODY(L0)) and
//!   [`RESULT_FLOOR`] (BODY(LD) vs BODY(LT)).
//!
//! ## Pairs (`#161`)
//!
//! - CE / CP differ in the cell's state and expect LR / LT.
//! - LR / LT differ in one message (`LabRunRequested`), and X3 proves the RUN detector.
//! - LT / L0 differ in two Lab messages, and X3 proves the tuple detector, so X1's and X2's 0-px
//!   equalities pin the strategy and the range, not only the run.
//! - CD / CB differ in whether the base Lab's own run is in flight at the press, and expect LD /
//!   LT; LD / LT differ in the request and its completion, and X4 proves the result detector.
//!
//! The probes of this file (T299-H2..H4, the review round's R2-H2..H4, H6, H7) and the
//! production probes that redden X1-X4 are recorded in `lab_run_request_guard.rs` and bug-log
//! `#299`.
//!
//! ## macOS gate (ADR-0057 § D2)
//!
//! Real-renderer pixel assertions are macOS-canonical. `scripts/ci_test_target_counts.py`
//! declares this target at 5 on macOS (X1-X4 + the ignored `measure`, which `--list` includes)
//! and 0 on Windows.
//!
//! PNGs: set `UI_DUMP_PNG` to a directory (else the OS temp dir is used):
//! `compare_cell_run_299_<frame>.png`.

#![cfg(target_os = "macos")]
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use iced::Settings;
use iced_test::Simulator;
use iced_test::selector::Candidate;
use rust_decimal::Decimal;
use smol_str::SmolStr;
use time::OffsetDateTime;
use trading_core::{StrategyId, Symbol, Venue};
use ui::compare::state::CachedCell;
use ui::fixtures::{fake_run_report_mirror_pair, seed_for, synthetic_candles, synthetic_fills_for};
use ui::lab::run_mirror::LabRunMirror;
use ui::lab::runner::RunSummary;
use ui::lab::state::{DateRange, LabDataSource, Preset};
use ui::state::{Cockpit, Message, PanelState, Screen, StrategiesConfig, StrategyConfigEntry};
use ui::test_support::program_from_build;
use ui::theme::ThemeMode;

const W: u32 = 1600;
const H: u32 = 900;

/// The status bar's content row height (`status_bar.rs`'s `BAR_HEIGHT`).
const BAR_H: u32 = 24;
/// BODY: rows `[BODY_TOP, H − BAR_H)`, below the Lab toolbar row (module doc).
const BODY_TOP: u32 = 44;
/// The Run row (module doc).
const RUN_TOP: u32 = 206;
const RUN_BOTTOM: u32 = 252;

/// X3: RUN(LR) differs from RUN(LT) by at least this many px (the in-flight row): 5017 measured
/// at Step 0, halved (module doc; `lab_run_mirror_render.rs` measured the same 5017 for RQ vs EA).
const RUN_RUNNING_FLOOR: u64 = 2508;
/// X3: BODY(LT) differs from BODY(L0) by at least this many px (the cell's strategy and range):
/// 17132 measured at Step 0, halved (module doc).
const TUPLE_FLOOR: u64 = 8566;
/// X4: BODY(LD) differs from BODY(LT) by at least this many px (T_C's stored result drawn):
/// 38025 measured in the review round, halved (module doc).
const RESULT_FLOOR: u64 = 19012;

/// Compare's empty-cell label and the populated BTCUSDT cell's Sharpe as `widgets/matrix.rs`
/// prints it (`{sharpe:.2}`), written out (bug-log `#191`); X1 and X2 tie each to its source.
const CELL_RUN_LABEL: &str = "Run";
const CELL_KPI_LABEL: &str = "1.42";
const CELL_SHARPE: f64 = 1.42;

/// A frame (module doc). CE, CP, CD and CB carry the message their cell's click published.
#[derive(Clone, Debug)]
enum Frame {
    L0,
    Lt,
    Lr,
    Ce(Message),
    Cp(Message),
    Ld,
    Cd(Message),
    Cb(Message),
}

impl Frame {
    fn name(&self) -> &'static str {
        match self {
            Frame::L0 => "l0",
            Frame::Lt => "lt",
            Frame::Lr => "lr",
            Frame::Ce(_) => "ce",
            Frame::Cp(_) => "cp",
            Frame::Ld => "ld",
            Frame::Cd(_) => "cd",
            Frame::Cb(_) => "cb",
        }
    }
}

fn btc() -> Symbol {
    Symbol::new("BTCUSDT")
}

fn eth() -> Symbol {
    Symbol::new("ETHUSDT")
}

/// The base Lab (`lab_run_mirror_render.rs`'s `lab`).
fn lab() -> Cockpit {
    let mut c = ui::test_support::charts_screen_cockpit();
    c.current_screen = Screen::Lab;
    c.lab_state.strategy = Some(StrategyId::new("v0.sma"));
    c.lab_state.pair = Some((Venue::Binance, btc()));
    c.selected_symbol = Some((Venue::Binance, btc()));
    c.lab_state.set_range(DateRange::Preset(Preset::H1_2024));
    c.lab_report_roots = Vec::new();
    c
}

/// [`lab`] on the Compare screen: `lab_run_request_guard.rs`'s `compare`, the Lab's pair on
/// ETHUSDT (module doc; bug-log `#278`). One strategy, `pairs_mr_h1` (so the matrix's columns are
/// BTCUSDT and ETHUSDT), the range `Preset(Last90d)`, a cached ETHUSDT cell (0.87), and with
/// `populated` a cached BTCUSDT cell ([`CELL_SHARPE`]).
fn compare(populated: bool) -> Cockpit {
    let mut c = lab();
    c.current_screen = Screen::Compare;
    c.lab_state.pair = Some((Venue::Binance, eth()));
    c.strategies_config = Some(StrategiesConfig {
        strategies: vec![StrategyConfigEntry {
            id: StrategyId::new("pairs_mr_h1"),
            source_path: SmolStr::new("config/strategies/pairs_mr_h1.toml"),
            params: Vec::new(),
        }],
    });
    c.compare_screen_state.range = DateRange::Preset(Preset::Last90d);
    let mut cells = vec![(eth(), 0.87)];
    if populated {
        cells.push((btc(), CELL_SHARPE));
    }
    for (symbol, sharpe) in cells {
        c.compare_screen_state.cache.insert(
            (
                SmolStr::new("pairs_mr_h1"),
                symbol,
                DateRange::Preset(Preset::Last90d),
            ),
            cached(sharpe),
        );
    }
    c
}

/// A cached Compare cell with `sharpe` and nothing else drawn: no timestamped series (no overlay
/// chip) and not multi-symbol (no K7 tooltip).
fn cached(sharpe: f64) -> CachedCell {
    CachedCell {
        sharpe,
        total_return_pct: 0.0,
        max_drawdown_pct: 0.0,
        trade_count: 0,
        equity_curve_tail: Vec::new(),
        equity_series_ts: Vec::new(),
        source_report_path: SmolStr::new("lab-runs/pairs_mr_h1/fixture.md"),
        generated_at: SmolStr::new("2026-12-13T00:00:00Z"),
        is_multi_symbol: false,
    }
}

fn to_pairs_mr() -> Message {
    Message::LabSelectPrimaryStrategy(StrategyId::new("pairs_mr_h1"))
}

fn to_90d() -> Message {
    Message::LabSelectRange(DateRange::Preset(Preset::Last90d))
}

fn req() -> Message {
    Message::LabRunRequested
}

/// S_C, the completed run of T_C (`lab_run_mirror_render.rs`'s S, named for T_C): BTCUSDT
/// candles from SOLUSDT's seed (so its chart differs from the buffer's own BTCUSDT bars), a
/// rising equity curve on their close times, the mirror fixture's KPIs, two BTCUSDT fills and a
/// position curve.
fn s_c() -> RunSummary {
    let bars = synthetic_candles(
        seed_for(Venue::Binance, &Symbol::new("SOLUSDT")),
        Venue::Binance,
        btc(),
        60,
    );
    let equity_series = bars
        .iter()
        .zip(0i64..)
        .map(|(b, i)| (b.close_ts.unix_millis(), Decimal::from(100_000 + 320 * i)))
        .collect();
    let position_curve = vec![
        (bars[20].close_ts.unix_millis(), Decimal::new(5, 1)),
        (bars[40].close_ts.unix_millis(), Decimal::ZERO),
    ];
    RunSummary {
        strategy_id: SmolStr::new("pairs_mr_h1"),
        symbol: SmolStr::new("BTCUSDT"),
        report_path: None,
        equity_series,
        fills: synthetic_fills_for(Venue::Binance, &btc(), 2),
        kpis: fake_run_report_mirror_pair().0.kpis,
        bars: Arc::new(bars),
        position_curve,
    }
}

/// The run's completion, as the binary posts it: `LabRunCompleted(Ok(S_C))`.
fn done_c() -> Message {
    Message::LabRunCompleted(Ok(s_c()))
}

/// One message through `cockpit_live`'s iced `update`, the wrapper (bug-log `#299`, module
/// doc): the chain read first, then [`step_inner`], then the chained request through `step`.
fn step(c: &mut Cockpit, m: &mut LabRunMirror, msg: Message) {
    let chained = ui::lab::runner::lab_run_chained_by(&msg);
    step_inner(c, m, msg);
    if let Some(next) = chained {
        step(c, m, next);
    }
}

/// One message through `update_inner`'s order: the bug-log `#279` door, `observe`, `update`, a
/// returned markers message through [`step`].
fn step_inner(c: &mut Cockpit, m: &mut LabRunMirror, msg: Message) {
    if ui::lab::runner::is_lab_run_request_while_in_flight(c, &msg) {
        return;
    }
    let mk = m.observe(&mut c.lab_state, &msg, || OffsetDateTime::UNIX_EPOCH);
    ui::state::update(c, msg);
    match mk {
        None => {}
        Some(markers @ Message::ChartMarkersLoaded(Ok(_))) => step(c, m, markers),
        Some(other) => panic!("observe returned {other:?}; only ChartMarkersLoaded(Ok) is allowed"),
    }
}

/// The frame's cockpit, built through [`step`].
fn build(frame: &Frame) -> Cockpit {
    let (base, msgs) = match frame {
        Frame::L0 => (lab(), vec![]),
        Frame::Lt => (lab(), vec![to_pairs_mr(), to_90d()]),
        Frame::Lr => (lab(), vec![to_pairs_mr(), to_90d(), req()]),
        Frame::Ce(press) => (compare(false), vec![press.clone()]),
        Frame::Cp(press) => (compare(true), vec![press.clone()]),
        Frame::Ld => (lab(), vec![to_pairs_mr(), to_90d(), req(), done_c()]),
        Frame::Cd(press) => (compare(false), vec![press.clone(), done_c()]),
        Frame::Cb(press) => (compare(false), vec![req(), press.clone(), done_c()]),
    };
    let (mut c, mut m) = (base, LabRunMirror::default());
    for msg in msgs {
        step(&mut c, &mut m, msg);
    }
    c
}

/// The `HARNESS:` preconditions, on the fixture only.
fn harness() {
    let c = lab();
    assert!(
        c.lab_state.data_source == LabDataSource::Synthetic
            && !c.lab_run_inflight
            && c.lab_state_path.is_none()
            && c.session_log.is_none(),
        "HARNESS: the base Lab is Synthetic, has no run in flight, persists nothing and logs \
         nothing"
    );
    let PanelState::Ready(rows) = &c.strategies else {
        panic!("HARNESS: the base cockpit's strategies are Ready");
    };
    assert!(
        rows.iter().any(|r| r.id == StrategyId::new("pairs_mr_h1")),
        "HARNESS: the Lab offers the pairs_mr_h1 chip LT clicks"
    );
}

/// The one message a click on the production Compare view of `cockpit`'s `label` publishes, in
/// one `Simulator` at 1600×900 on the embedded UI face (`lab_run_request_guard.rs`'s
/// `clicks_on`). HARNESS: exactly one `Text` reads `label`, and the click publishes one message.
fn press(cockpit: &Cockpit, label: &str) -> Message {
    let mut sim = Simulator::with_size(
        Settings {
            default_font: ui::theme::font::UI,
            fonts: vec![ui::theme::font::UI_REGULAR.into()],
            ..Settings::default()
        },
        (W as f32, H as f32),
        ui::screens::compare::view(cockpit, ThemeMode::Dark),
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
    assert_eq!(
        count, 1,
        "HARNESS: the Compare view draws one {label:?} text"
    );
    if let Err(e) = sim.click(label) {
        panic!("HARNESS: the click on {label:?} failed: {e:?}");
    }
    let mut msgs: Vec<Message> = sim.into_messages().collect();
    assert_eq!(
        msgs.len(),
        1,
        "HARNESS: the click on {label:?} published one message, got {msgs:?}"
    );
    msgs.remove(0)
}

/// CE's frame: the message a click on `compare(false)`'s "Run" publishes.
fn ce() -> Frame {
    Frame::Ce(press(&compare(false), CELL_RUN_LABEL))
}

/// CP's frame: the message a click on `compare(true)`'s "1.42" publishes.
fn cp() -> Frame {
    Frame::Cp(press(&compare(true), CELL_KPI_LABEL))
}

/// CD's frame: CE's press, then the run's completion.
fn cd() -> Frame {
    Frame::Cd(press(&compare(false), CELL_RUN_LABEL))
}

/// CB's frame: the base Lab's own run requested first, then CE's press, then the completion.
fn cb() -> Frame {
    Frame::Cb(press(&compare(false), CELL_RUN_LABEL))
}

/// Render `frame`, built inside `boot` (a fresh screenshot per call).
fn render(frame: &Frame) -> Vec<u8> {
    ui::force_chart_utc_for_tests();
    let built = frame.clone();
    let program = program_from_build(move || build(&built));
    let shot = iced_test::screenshot(&program, &iced::Theme::Dark, (W, H), 1.0, Duration::ZERO);
    assert!(
        shot.size.width == W && shot.size.height == H,
        "HARNESS: frame is {}×{}, expected {W}×{H} at scale 1.0",
        shot.size.width,
        shot.size.height
    );
    let rgba = shot.rgba.to_vec();
    if std::env::var_os("UI_DUMP_PNG").is_some() {
        dump_png(&rgba, frame.name());
    }
    rgba
}

fn dump_dir() -> PathBuf {
    std::env::var_os("UI_DUMP_PNG")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .unwrap_or_else(std::env::temp_dir)
}

fn dump_png(rgba: &[u8], frame: &str) {
    let path = dump_dir().join(format!("compare_cell_run_299_{frame}.png"));
    if let Some(img) = image::RgbaImage::from_raw(W, H, rgba.to_vec()) {
        let _ = img.save(&path);
        eprintln!("PNG {}", path.display());
    }
}

/// A rectangle of the frame: rows `[top, bottom)`, columns `[x0, x1)`.
#[derive(Clone, Copy, Debug)]
struct Band {
    top: u32,
    bottom: u32,
    x0: u32,
    x1: u32,
}

/// The end of the 180 px sidebar, where every full-width band starts.
const SIDEBAR_X: u32 = ui::theme::layout::SIDEBAR_WIDTH_PX as u32;

/// A full-width band: rows `[top, bottom)`, from the end of the sidebar to `W`.
const fn band(top: u32, bottom: u32) -> Band {
    Band {
        top,
        bottom,
        x0: SIDEBAR_X,
        x1: W,
    }
}

const BODY: Band = band(BODY_TOP, H - BAR_H);
const RUN: Band = band(RUN_TOP, RUN_BOTTOM);

/// The band's RGBA bytes.
fn bytes(rgba: &[u8], b: Band) -> Vec<u8> {
    let mut out = Vec::new();
    for y in b.top..b.bottom {
        let row = (y * W) as usize * 4;
        out.extend_from_slice(&rgba[row + b.x0 as usize * 4..row + b.x1 as usize * 4]);
    }
    out
}

/// Whether the pixel is foreground: integer luma `(2r + 5g + b) / 8 > 70`
/// (`activity_tape_failed_hold_render.rs`).
fn is_foreground(p: &[u8]) -> bool {
    (i32::from(p[0]) * 2 + i32::from(p[1]) * 5 + i32::from(p[2])) / 8 > 70
}

/// The first and last row of `b` holding a foreground pixel.
fn foreground_rows(rgba: &[u8], b: Band) -> Option<(u32, u32)> {
    let rows: Vec<u32> = (b.top..b.bottom)
        .filter(|&y| {
            bytes(rgba, band_row(b, y))
                .chunks_exact(4)
                .any(is_foreground)
        })
        .collect();
    rows.first().copied().zip(rows.last().copied())
}

/// Row `y` of `b`.
const fn band_row(b: Band, y: u32) -> Band {
    Band {
        top: y,
        bottom: y + 1,
        x0: b.x0,
        x1: b.x1,
    }
}

/// Pixels that differ between the same band of two frames.
fn differing(a: &[u8], b: &[u8], band: Band) -> u64 {
    bytes(a, band)
        .chunks_exact(4)
        .zip(bytes(b, band).chunks_exact(4))
        .filter(|(p, q)| p != q)
        .count() as u64
}

/// BODY(`a`) against BODY(`b`) outside RUN.
fn differing_outside_run(a: &[u8], b: &[u8]) -> u64 {
    differing(a, b, BODY).saturating_sub(differing(a, b, RUN))
}

fn mark(ok: bool) -> &'static str {
    if ok { "ok" } else { "RED" }
}

/// One assert naming each clause `[ok]`/`[RED]`.
fn assert_clauses(what: &str, clauses: &[(bool, String)]) {
    assert!(
        !clauses.is_empty() && clauses.iter().all(|(good, _)| *good),
        "{what}:\n  {}",
        clauses
            .iter()
            .map(|(good, text)| format!("[{}] {text}", mark(*good)))
            .collect::<Vec<_>>()
            .join("\n  ")
    );
}

/// BODY(`a`) against BODY(`b`), 0 px, with the count split into RUN and the rest of BODY.
fn body_equal_clause(a: (&str, &[u8]), b: (&str, &[u8])) -> (bool, String) {
    let total = differing(a.1, b.1, BODY);
    let run = differing(a.1, b.1, RUN);
    (
        total == 0,
        format!(
            "BODY({}) byte-identical to BODY({}): {total} px differ, want 0 (RUN {run}, rest {})",
            a.0,
            b.0,
            total - run
        ),
    )
}

/// X1 — bug-log `#299`: a click on Compare's empty "Run" cell draws the Lab running the cell's
/// tuple, the frame a Lab Run press on T_C leaves: BODY(CE) = BODY(LR), 0 px.
#[test]
fn an_empty_compare_cell_press_draws_the_lab_running_the_cells_tuple() {
    assert_eq!(
        CELL_RUN_LABEL,
        ui::strings::COMPARE_CELL_RUN_LABEL,
        "HARNESS: CELL_RUN_LABEL is the production cell label"
    );
    harness();
    let (ce, lr) = (render(&ce()), render(&Frame::Lr));
    assert_clauses(
        "X1 (bug-log #299): a press on Compare's empty cell must draw the Lab running the cell's \
         tuple",
        &[body_equal_clause(("CE", &ce), ("LR", &lr))],
    );
}

/// X2 — bug-log `#299`, X1's negative control (`#161`, the cell's state): a click on the
/// populated cell's Sharpe draws the Lab on T_C with no run: BODY(CP) = BODY(LT), 0 px.
#[test]
fn a_populated_compare_cell_press_draws_the_lab_on_the_cells_tuple_with_no_run() {
    assert_eq!(
        format!("{CELL_SHARPE:.2}"),
        CELL_KPI_LABEL,
        "HARNESS: the KPI label is the cached Sharpe as the matrix prints it"
    );
    harness();
    let (cp, lt) = (render(&cp()), render(&Frame::Lt));
    assert_clauses(
        "X2 (bug-log #299): a press on a populated Compare cell must draw the Lab on the cell's \
         tuple with no run",
        &[body_equal_clause(("CP", &cp), ("LT", &lt))],
    );
}

/// X3 — bug-log `#299`, the detectors and the scope of X1 and X2 (`#188`): the Run row tells an
/// in-flight Lab from an idle one (RUN(LR) vs RUN(LT) ≥ [`RUN_RUNNING_FLOOR`]), a run changes
/// nothing of BODY outside RUN (LR vs LT, 0 px), and BODY tells the cell's tuple from the base
/// Lab's (LT vs L0 ≥ [`TUPLE_FLOOR`]: the chip highlight, the SMA editor gone and the 90d preset).
#[test]
fn the_run_row_tells_running_from_idle_and_the_body_tells_the_cells_tuple_from_the_base() {
    harness();
    let (l0, lt, lr) = (render(&Frame::L0), render(&Frame::Lt), render(&Frame::Lr));
    let run = differing(&lr, &lt, RUN);
    let outside = differing_outside_run(&lr, &lt);
    let tuple = differing(&lt, &l0, BODY);
    assert_clauses(
        "X3 (bug-log #299): the Run row must tell running from idle, nothing else may move, and \
         BODY must tell the cell's tuple from the base",
        &[
            (
                run >= RUN_RUNNING_FLOOR,
                format!("RUN differing px(LR, LT) = {run} >= {RUN_RUNNING_FLOOR} (in flight)"),
            ),
            (
                outside == 0,
                format!("BODY outside RUN differing px(LR, LT) = {outside}, want 0"),
            ),
            (
                tuple >= TUPLE_FLOOR,
                format!("BODY differing px(LT, L0) = {tuple} >= {TUPLE_FLOOR} (the cell's tuple)"),
            ),
        ],
    );
}

/// X4 — bug-log `#299` (the review round): the cell's run is T_C's run, not only a run. CE's
/// press then the completion draws T_C's stored result exactly as a Lab Run press on T_C then
/// the same completion does: BODY(CD) = BODY(LD), 0 px. The result is drawn only when stored
/// under the tuple on screen (ADR-0055 D10.2), so the clause fails when the cell's run is not
/// the one that completed (T299-R2-P6: the arm sets the flag itself, the chained request is
/// dropped at the door and the mirror captures nothing). Two-sided (`#161`): LD differs from LT
/// by at least [`RESULT_FLOOR`] (a stored result draws), and CB, where the base Lab's own run is
/// in flight at the press (its chained request dropped at the door, `#325`), so the completion is
/// stored under the base tuple, differs from LD by at least [`RESULT_FLOOR`] (the negative
/// control: a completion stored under another tuple is not drawn) and draws the idle Lab on T_C:
/// BODY(CB) = BODY(LT), 0 px.
#[test]
fn an_empty_compare_cell_press_draws_its_completed_run_as_a_lab_run_press_does() {
    harness();
    let (cd, ld, lt, cb) = (
        render(&cd()),
        render(&Frame::Ld),
        render(&Frame::Lt),
        render(&cb()),
    );
    let result = differing(&ld, &lt, BODY);
    let other = differing(&cb, &ld, BODY);
    assert_clauses(
        "X4 (bug-log #299): the empty cell's completed run must draw as T_C's stored result, and \
         a completion stored under another tuple must not",
        &[
            body_equal_clause(("CD", &cd), ("LD", &ld)),
            (
                result >= RESULT_FLOOR,
                format!("BODY differing px(LD, LT) = {result} >= {RESULT_FLOOR} (a stored result)"),
            ),
            (
                other >= RESULT_FLOOR,
                format!(
                    "BODY differing px(CB, LD) = {other} >= {RESULT_FLOOR} (stored under the base \
                     tuple, not drawn)"
                ),
            ),
            body_equal_clause(("CB", &cb), ("LT", &lt)),
        ],
    );
}

/// Step 0's measurement (module doc): the comparisons X1-X4 make, the Run row's foreground rows,
/// and the eight PNGs (the review round added LD, CD and CB).
#[test]
#[ignore = "measurement: run with --ignored --nocapture and UI_DUMP_PNG"]
fn measure() {
    harness();
    let frames: Vec<(Frame, Vec<u8>)> = [
        Frame::L0,
        Frame::Lt,
        Frame::Lr,
        ce(),
        cp(),
        Frame::Ld,
        cd(),
        cb(),
    ]
    .into_iter()
    .map(|f| {
        let rgba = render(&f);
        (f, rgba)
    })
    .collect();
    for (f, rgba) in &frames {
        dump_png(rgba, f.name());
    }
    let get = |name: &str| -> &Vec<u8> {
        &frames
            .iter()
            .find(|(f, _)| f.name() == name)
            .expect("HARNESS: every frame is rendered")
            .1
    };
    for (a, b) in [
        ("lr", "lt"),
        ("lt", "l0"),
        ("lr", "l0"),
        ("ce", "lr"),
        ("cp", "lt"),
        ("ce", "lt"),
        ("cp", "lr"),
        ("ld", "lt"),
        ("ld", "lr"),
        ("cd", "ld"),
        ("cd", "lt"),
        ("cb", "ld"),
        ("cb", "lt"),
    ] {
        let (x, y) = (get(a), get(b));
        eprintln!(
            "{a} vs {b}: BODY {} (RUN {}, outside RUN {}); toolbar rows {}",
            differing(x, y, BODY),
            differing(x, y, RUN),
            differing_outside_run(x, y),
            differing(x, y, band(0, BODY_TOP)),
        );
    }
    for name in ["lt", "lr", "ce", "cp", "ld", "cd", "cb"] {
        eprintln!(
            "{name}: RUN foreground rows {:?}, BODY foreground rows {:?}",
            foreground_rows(get(name), RUN),
            foreground_rows(get(name), BODY),
        );
    }
}
