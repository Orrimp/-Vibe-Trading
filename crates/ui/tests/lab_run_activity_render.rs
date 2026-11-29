//! bug-log `#224` — what a Lab run's activities draw in the status bar, at the rendered-PIXEL
//! layer (AD-10): a no-data run and a Stop draw no activity row; a failed run draws a red one.
//!
//! ## What this file drives
//!
//! Each case runs once through the PRODUCTION producers: the real `spawn_lab_run` Task (with
//! the harness's mock as the Yahoo override; `tests/yahoo_arm_support/mod.rs`), and the
//! binary's `LabRun` activity, `ui::lab::run_activity::LabRunActivity`, started on the same bus
//! before the Task runs and fed the Task's completion, as `bin/cockpit_live.rs` does. A Stop
//! case calls `observe(&LabRunStopRequested)` right after `start`. The builder returns the
//! result and the activity; the events are read while the test holds it, then it is dropped,
//! so no event a frame replays comes from a test-side drop (`#187`).
//!
//! `lab_after` replays the run inside `test_support::program_from_build` (the `#215` clone
//! trap): `charts_screen_cockpit`, `Screen::Lab`, strategy `v0.sma`, pair Binance `BTCUSDT`, the
//! case's data source and range; `LabRunRequested` (then `LabRunStopRequested` for a Stop case),
//! each event as `ActivityEventReceived`, then `LabRunCompleted(result)`. Rendered with
//! `iced_test::screenshot` at 1600×900, scale 1.0, Dark (the `lab_stop_render.rs` constants).
//!
//! **Idle references.** One per source and range, the same Lab cockpit with no run
//! dispatched: EY (YahooCache, Last30d), EB (BinanceCache, NB's Custom range), ES (Synthetic,
//! Last30d). Every case is compared only with its own reference.
//!
//! **The bands** (measured by the `#[ignore]` `measure` test on 2026-11-29, macOS dev box, HEAD
//! `22439eb1` plus this fix; ADR-0092's rule after bug-log `#96`: a band is stated with the render
//! it came from). One-pixel rows of the references' Run-row `ACCENT` (the enabled button):
//!
//! ```text
//! EY (YahooCache, Last30d)   rows 207..237
//! ES (Synthetic, Last30d)    rows 214..244   (= lab_stop_render.rs's 214..244)
//! EB (BinanceCache, Custom)  rows 242..272   (the two date fields push it 28 px below ES)
//! ```
//!
//! - the Run row: rows `[206, 252)` for EY and ES (`lab_stop_render.rs`'s band; that file's Lab
//!   cockpit has the default Synthetic source, and EY's button sits 7 px higher, inside the band
//!   with 1 px to spare above it, clear of the chips that end at row 193) and rows `[234, 280)`
//!   for EB (ES's margins around EB's button), from the end of the 180 px sidebar;
//! - the status bar: its 24 px content row, rows `[H − 24, H)`, from the end of the sidebar.
//!
//! `DOWN_500` and `ACCENT` are the Dark tokens within ±24 per channel; foreground is integer luma
//! `(2r + 5g + b) / 8 > 70` (`activity_tape_failed_hold_render.rs`).
//!
//! **Measured** (the floors below are fixed literals derived from these counts, never recomputed;
//! "diff" = pixels that differ from the case's own reference in that band):
//!
//! | frame | status bar `DOWN_500` / fg / diff | Run row `DOWN_500` / `ACCENT` / diff |
//! |---|---|---|
//! | EY, EB, ES (references) | 0 / 803 / — | 0 / 1534, 1534, 1531 / — |
//! | NY, NB fixed | 0 / 803 / 0 | 0 / 1534 / 3003 (NY), 4800 (NB): the muted `Note: …` |
//! | NY before the fix (red first) | 129 / 1317 / 3216 (two red rows, "Backtesting" and "Loading data") | as fixed |
//! | NB before the fix | 59 / 1065 / 1047 (one red "Backtesting" row) | as fixed |
//! | FY (fixed and before alike) | 129 / 1317 / 3216 | 135 / 1759 / 2441 ("Retry" and the red `⚠` line) |
//! | FS (fixed and before alike) | 59 / 1065 / 1047 | 162 / 1757 / 2527 |
//! | SY (fixed and before alike) | 0 / 803 / 0 | 0 / 4562 / 6136 ("Cancelled — Run again") |
//! | S0 fixed | 0 / 803 / 0 | 0 / 4562 / 6136 |
//! | S0 before the fix | 59 / 1065 / 1047 (a red "Backtesting" row, the `#215` latent path) | as fixed |
//!
//! **Clock.** FS and FY hold failed rows stamped by `ActivityTape::apply`'s own clock read at
//! `boot`, so they are counted only. L1 and L3 byte-compare only status-bar bands whose tape is
//! empty, so no wall-clock label is ever byte-compared (`widgets/activity_tape.rs`'s CLOCK-OK
//! block names this file; it is a `NAMED_FILES` entry of `scripts/check_no_clocks_in_ui_tests.sh`
//! and calls no clock itself).
//!
//! ## Tests
//!
//! | test | what it pins |
//! |---|---|
//! | `a_no_data_run_draws_no_activity_row` (L1) | NY and NB: the status-bar band is byte-identical to the reference's, with `DOWN_500` = 0. Positive clause (`#187`): the Run row differs from the reference's by ≥ [`RUN_ROW_DIFF_FLOOR`] (the run reached the frame), with `DOWN_500` = 0 (the note is muted: the first pixel pin of D-ER-3, two-sided with L2's FY clause) |
//! | `a_failed_run_draws_a_red_lab_run_row` (L2) | the populated NEGATIVE CONTROL: FS's status bar holds the binary's red `LabRun` row alone (≥ [`FS_DOWN_FLOOR`]) and differs from ES's; FY's holds two red rows (≥ [`FY_DOWN_FLOOR`], so one red row is not enough) and its Run row the red `⚠` line (≥ [`RUN_ROW_DOWN_FLOOR`]) |
//! | `a_stopped_run_draws_no_activity_row` (L3) | SY and S0: the status-bar band is byte-identical to EY's. Positive clause: Run-row `ACCENT` ≥ [`LABEL_FACTOR`] × EY's ("Cancelled — Run again") |
//! | `the_bands_hold_the_bar_and_the_run_button` (L4) | scope (`#188`): every reference's status bar holds foreground ≥ [`CHROME_FLOOR`] and no `DOWN_500`, and its Run row the enabled button (≥ [`IDLE_ACCENT_FLOOR`]) |
//! | `measure` (`#[ignore]`) | prints the counts above and each reference's profile, and writes the PNGs |
//!
//! **Pairs.** NB (L1) and FS (L2) are matched on "exactly one `LabRun` row, no Yahoo row" and
//! differ in the classified outcome, which needs another source, strategy and range: no
//! clock-free, corpus-free production path gives a Binance hard error (a revision failure would
//! depend on `crates/ui/data/binance` being absent, `#189`). The single-dimension pair for the
//! `LabRun` row is at the event layer, `activity_tape_lab_run.rs` A3 / A4 (only the tag differs).
//! NY (L1) and FY (L2) differ only in the mock's behaviour.
//!
//! **Residual, recorded.** For an all-`Success` frame the tape is empty by construction, so no
//! pixel can show that the replay applied each event; the positive clause shows that the run's
//! outcome reached the frame, the replay loop is one code path for every case, and L2 proves it
//! on FS and FY.
//!
//! ## T-T4 probes (MEASURED 2026-11-29; the full table is in the bug-log and in
//! `activity_tape_lab_run.rs`)
//!
//! | probe | one edit | red here |
//! |---|---|---|
//! | T224-P1 | `activity_outcome`: a notice → `Failed` | L1 at its status-bar clauses (NY 129, NB 59) |
//! | T224-P2 | `activity_outcome`: a Stop → `Failed` | L3 at S0's status-bar clause (SY green: the Stop branch ended it first) |
//! | T224-P3 | `activity_outcome`: an error → `Success` | L2 at its status-bar clauses (FS 0, FY 0) |
//! | T224-P4 | `complete`: the binary's pre-`#224` mapping | L1 (NY 59, NB 59) and L3 at S0 (59) |
//! | T224-P5 | the Stop branch deleted | none, by design: the completion now classifies the Stop too, so the pixels cannot see this branch (the event layer's A5 can) |
//! | T224-P6 | `stop`: `fail` for `cancel` | L3 at SY's status-bar clause |
//! | T224-P7 | `observe` ignores the completion | L2 (FS 0: the in-flight `LabRun` row is drawn only 200 ms after `boot`; FY 69, its one red `YahooPreload` row); L1 and L3 GREEN, observed, for the same 200 ms reason |
//! | T224-P12 | `end_activity`: `Success` → `fail` | L1 at its status-bar clauses |
//! | T224-P14 | `end_activity`: `Failed` → nothing | L2 at its status-bar clauses |
//! | T224-P15 | the Yahoo arm's pre-`#224` mapping | L1 at NY's status-bar clauses alone (69: one red "Loading data" row; NB has no Yahoo row) |
//! | T224-P18 | `status_bar.rs`: the tape not pushed | L2 at its status-bar clauses; L1, L3, L4 green (the references change the same way) |
//! | T224-H1 | here, L1: `[Case::NoDataYahoo, …]` → `[Case::FailYahoo, …]` | L1 at FY's status-bar clauses and its Run-row `DOWN_500` (135) |
//! | T224-H2 | here, the status-bar band's `top: H - BAR_H` → `top: H` (an empty band) | L4 at its foreground clause (0 on all three references) and L2; L1 and L3 GREEN: two empty bands are equal, which is why L4 exists |
//! | T224-H3 | here, `lab_after` returns the bare reference for NY | L1 at NY's positive Run-row clause alone (0 px differ) |
//!
//! P8-P11, P13, P16, P17 and P19 have no red here by design (an `Ok` run, a tick, the kind,
//! the label, a no-Stop `Success` drop, the binary's wiring and `is_active` are not in these
//! frames).
//!
//! ## macOS + `yahoo` + `binance` gate (ADR-0057 § D2)
//!
//! Real-renderer pixel assertions are macOS-canonical. The Yahoo cases need `yahoo` and NB needs
//! `binance` (`binance` implies `live`); without them `spawn_lab_run` returns an untagged
//! rebuild error. `scripts/ci_test_target_counts.py` declares this target at 5 on macOS
//! (`--list` includes the ignored `measure`) and 0 on Windows.
//!
//! PNGs (from `measure`, or from any test with `UI_DUMP_PNG` set), in `$UI_DUMP_DIR` (default
//! `/tmp`): `lab_run_activity_224_{ey,eb,es,ny,nb,fy,fs,sy,s0}.png`.

#![cfg(all(target_os = "macos", feature = "yahoo", feature = "binance"))]
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

#[path = "yahoo_arm_support/mod.rs"]
mod support;

use std::sync::atomic::Ordering;
use std::time::Duration;

use agent::activity::{ActivityEvent, ActivityPhase};
use futures::StreamExt as _;
use iced_test::runtime::Action;
use smol_str::SmolStr;
use support::{ArmInputs, Behavior, Spec};
use trading_core::{StrategyId, Symbol, Venue};
use ui::lab::run_activity::LabRunActivity;
use ui::lab::runner::LabRunResult;
use ui::lab::runner::preload_notice::{self, RunMessageKind};
use ui::lab::state::{DateRange, LabDataSource, Preset};
use ui::state::{Cockpit, Message, Screen, update};
use ui::test_support::program_from_build;

const W: u32 = 1600;
const H: u32 = 900;

/// The status bar's content row height (`status_bar.rs`'s `BAR_HEIGHT`).
const BAR_H: u32 = 24;

/// The Run row's band on a preset-range Lab (EY, ES; module doc: the measurement).
const RUN_TOP: u32 = 206;
const RUN_BOTTOM: u32 = 252;
/// The Run row's band on a Custom-range Lab (EB): the two date fields push the Run button
/// 28 px below ES's (module doc: the measurement).
const RUN_TOP_CUSTOM: u32 = 234;
const RUN_BOTTOM_CUSTOM: u32 = 280;

/// FY's untagged preload failure.
const FAILURE: &str = "network error: connection refused";

/// FS's strategy: not in the UI's list; the engine refuses it before any bar poll.
const BAD_STRATEGY: &str = "v9.not-a-strategy";

/// NB's Custom range, outside the pinned 2023-2024 Binance span.
const NB_START: &str = "2026-01-01";
const NB_END: &str = "2026-01-31";

/// L3's label clause: a Stop frame's Run-row `ACCENT` must be at least this many times EY's
/// ("Run"); only "Cancelled — Run again" clears it (`lab_stop_render.rs`: 4558 vs 1531).
const LABEL_FACTOR: u64 = 2;

/// L4: the Idle Run row's `ACCENT` floor (`lab_stop_render.rs`'s 765: 1531 measured, halved).
const IDLE_ACCENT_FLOOR: u64 = 765;

/// L2: FS's status-bar `DOWN_500` floor (one red `LabRun` row): 59 measured, halved.
const FS_DOWN_FLOOR: u64 = 29;
/// L2: FY's status-bar `DOWN_500` floor (two red rows): the midpoint of FS's 59 and FY's 129, so
/// one red row (59 or 69) is not enough.
const FY_DOWN_FLOOR: u64 = 94;
/// L2: FY's Run-row `DOWN_500` floor (the red `⚠` line): 135 measured, halved.
const RUN_ROW_DOWN_FLOOR: u64 = 67;
/// L1: the smaller of NY's (3003) and NB's (4800) Run-row differences from their reference,
/// halved.
const RUN_ROW_DIFF_FLOOR: u64 = 1501;
/// L4: the smallest reference status-bar foreground (803 on all three), halved.
const CHROME_FLOOR: u64 = 401;

/// A run case (module doc).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    /// NY: Yahoo, an empty preload (a no-data notice).
    NoDataYahoo,
    /// NB: Binance, a Custom range outside the pinned span (a no-data notice).
    NoDataBinance,
    /// FY: Yahoo, a hard preload failure.
    FailYahoo,
    /// FS: Synthetic, an unknown strategy (an engine error).
    FailSynthetic,
    /// SY: Yahoo, pre-cancelled, with a Stop message.
    StopYahoo,
    /// S0: Yahoo, pre-cancelled, with no Stop message (bug-log `#224` item 3).
    StopNoMessage,
}

/// An idle reference (module doc).
#[derive(Clone, Copy, Debug)]
enum Reference {
    Yahoo,
    Binance,
    Synthetic,
}

impl Case {
    fn reference(self) -> Reference {
        match self {
            Case::NoDataBinance => Reference::Binance,
            Case::FailSynthetic => Reference::Synthetic,
            _ => Reference::Yahoo,
        }
    }
    fn has_stop_message(self) -> bool {
        self == Case::StopYahoo
    }
    fn name(self) -> &'static str {
        match self {
            Case::NoDataYahoo => "ny",
            Case::NoDataBinance => "nb",
            Case::FailYahoo => "fy",
            Case::FailSynthetic => "fs",
            Case::StopYahoo => "sy",
            Case::StopNoMessage => "s0",
        }
    }
}

impl Reference {
    fn source(self) -> LabDataSource {
        match self {
            Reference::Yahoo => LabDataSource::YahooCache,
            Reference::Binance => LabDataSource::BinanceCache,
            Reference::Synthetic => LabDataSource::Synthetic,
        }
    }
    fn range(self) -> DateRange {
        match self {
            Reference::Binance => DateRange::Custom {
                start_raw: SmolStr::new(NB_START),
                end_raw: SmolStr::new(NB_END),
            },
            _ => DateRange::Preset(Preset::Last30d),
        }
    }
    fn name(self) -> &'static str {
        match self {
            Reference::Yahoo => "ey",
            Reference::Binance => "eb",
            Reference::Synthetic => "es",
        }
    }
}

/// What the production run returned, and the activity events both producers sent.
#[derive(Clone, Debug)]
struct Built {
    case: Case,
    result: LabRunResult,
    events: Vec<ActivityEvent>,
}

/// Run `case` through the real `spawn_lab_run` Task and the production `LabRunActivity`.
fn run_case(case: Case) -> Built {
    let spec = match case {
        Case::NoDataYahoo => Spec::new(10, Behavior::Empty),
        Case::FailYahoo => Spec::new(10, Behavior::Fail(FAILURE)),
        Case::NoDataBinance | Case::FailSynthetic => Spec::new(10, Behavior::Bars(120)),
        Case::StopYahoo | Case::StopNoMessage => Spec {
            pre_cancelled: true,
            ..Spec::new(5_000, Behavior::Bars(120))
        },
    };
    let mut run = support::start_with(
        Spec {
            with_activity: true,
            ..spec
        },
        move |inputs, returned| {
            let ArmInputs {
                handle,
                source,
                mut cfg,
                scenario_cfg: _,
                progress_tx,
                cancel_rx,
                sender,
            } = inputs;
            cfg.data_source = case.reference().source();
            cfg.range = case.reference().range();
            if case == Case::FailSynthetic {
                cfg.strategy_id = SmolStr::new(BAD_STRATEGY);
            }
            let sender = sender.expect("HARNESS: with_activity wires a sender");
            let mut act = LabRunActivity::default();
            act.start(&sender, &cfg);
            if case.has_stop_message() {
                act.observe(&Message::LabRunStopRequested);
            }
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
    let (result, act) = run
        .wait_done(Duration::from_secs(30))
        .expect("HARNESS: the Task must complete within 30 s");
    // Read while `act` is held; then drop it (module doc).
    let events = run.activity();
    let calls = run.probe.calls();
    drop(act);
    check_fixture(case, &result, &events, calls);
    Built {
        case,
        result,
        events,
    }
}

/// The `HARNESS:` preconditions: the result's classification and the count of the events the
/// fixture's other producer sends. Never an event of the `LabRun` activity after its Start (its
/// End is the subject): `start` sends that Start before the Task runs, so the first event names
/// the activity's id, and the preload arm's events are the rest (2 on a Yahoo case, 0 otherwise).
/// Counting every event, the design's form, fired on the subject: probe T224-P7 (no End) failed
/// L1-L3 here as `HARNESS:` (bug-log `#189`'s subject form).
fn check_fixture(case: Case, result: &LabRunResult, events: &[ActivityEvent], calls: usize) {
    let e = result
        .as_ref()
        .expect_err("HARNESS: every case completes the Task with Err");
    let kind = match preload_notice::classify(e) {
        RunMessageKind::Notice(_) => "Notice",
        RunMessageKind::Error(_) => "Error",
        RunMessageKind::Cancelled(_) => "Cancelled",
    };
    let (want_kind, want_arm) = match case {
        Case::NoDataYahoo => ("Notice", 2),
        Case::NoDataBinance => ("Notice", 0),
        Case::FailYahoo => ("Error", 2),
        Case::FailSynthetic => ("Error", 0),
        Case::StopYahoo | Case::StopNoMessage => ("Cancelled", 2),
    };
    assert_eq!(
        kind, want_kind,
        "HARNESS: case {case:?} must complete with a {want_kind}; got {e:?}"
    );
    let first = events
        .first()
        .expect("HARNESS: the LabRun activity's Start is sent before the Task runs");
    assert!(
        matches!(first.phase, ActivityPhase::Start { .. }),
        "HARNESS: case {case:?}: the first event is the LabRun activity's Start; got {events:?}"
    );
    let arm = events.iter().filter(|e| e.id != first.id).count();
    assert_eq!(
        arm, want_arm,
        "HARNESS: case {case:?}: the preload arm sends {want_arm} activity events; got {events:?}"
    );
    if case == Case::NoDataBinance {
        let prefix = ui::strings::LAB_BINANCE_OUT_OF_SPAN_NOTICE
            .split("{window}")
            .next()
            .expect("HARNESS: split yields a first piece")
            .replace("{symbol}", "BTCUSDT");
        let body = preload_notice::classify(e).msg().to_string();
        assert!(
            body.starts_with(&prefix),
            "HARNESS: NB must be the out-of-span notice ({prefix:?}…); got {body:?}"
        );
        assert_eq!(
            calls, 0,
            "HARNESS: a Binance run never polls the Yahoo override"
        );
    }
    if case == Case::FailSynthetic {
        assert_eq!(
            e.as_str(),
            "unknown strategy: v9.not-a-strategy",
            "HARNESS: FS must be the engine's unknown-strategy error"
        );
    }
}

/// The Lab cockpit of `reference` with no run dispatched.
fn lab_idle(reference: Reference) -> Cockpit {
    let mut c = ui::test_support::charts_screen_cockpit();
    c.current_screen = Screen::Lab;
    c.lab_state.strategy = Some(StrategyId::new("v0.sma"));
    c.lab_state.pair = Some((Venue::Binance, Symbol::new("BTCUSDT")));
    c.lab_state.data_source = reference.source();
    c.lab_state.set_range(reference.range());
    c
}

/// The Lab cockpit after `built`, through the production `update` arms.
fn lab_after(built: &Built) -> Cockpit {
    let mut c = lab_idle(built.case.reference());
    update(&mut c, Message::LabRunRequested);
    if built.case.has_stop_message() {
        update(&mut c, Message::LabRunStopRequested);
    }
    for ev in &built.events {
        update(&mut c, Message::ActivityEventReceived(ev.clone()));
    }
    update(&mut c, Message::LabRunCompleted(built.result.clone()));
    c
}

/// Render the cockpit `build` returns, built inside `boot` (a fresh screenshot per call).
fn render_built(build: impl Fn() -> Cockpit + 'static) -> Vec<u8> {
    ui::force_chart_utc_for_tests();
    let program = program_from_build(build);
    let shot = iced_test::screenshot(&program, &iced::Theme::Dark, (W, H), 1.0, Duration::ZERO);
    assert!(
        shot.size.width == W && shot.size.height == H,
        "HARNESS: frame is {}×{}, expected {W}×{H} at scale 1.0",
        shot.size.width,
        shot.size.height
    );
    shot.rgba.to_vec()
}

fn render_case(built: &Built) -> Vec<u8> {
    let name = built.case.name();
    let built = built.clone();
    let frame = render_built(move || lab_after(&built));
    maybe_dump(&frame, name);
    frame
}

fn render_reference(reference: Reference) -> Vec<u8> {
    let frame = render_built(move || lab_idle(reference));
    maybe_dump(&frame, reference.name());
    frame
}

fn png_path(name: &str) -> String {
    let dir = std::env::var("UI_DUMP_DIR").unwrap_or_else(|_| "/tmp".to_owned());
    format!("{dir}/lab_run_activity_224_{name}.png")
}

fn dump_png(rgba: &[u8], name: &str) {
    if let Some(img) = image::RgbaImage::from_raw(W, H, rgba.to_vec()) {
        let _ = img.save(png_path(name));
    }
}

fn maybe_dump(rgba: &[u8], name: &str) {
    if std::env::var_os("UI_DUMP_PNG").is_some() {
        dump_png(rgba, name);
    }
}

/// A rectangle of the frame: rows `[top, bottom)`, columns `[x0, W)`.
#[derive(Clone, Copy, Debug)]
struct Band {
    top: u32,
    bottom: u32,
    x0: u32,
}

fn sidebar() -> u32 {
    ui::theme::layout::SIDEBAR_WIDTH_PX as u32
}

/// The Run row, from the end of the sidebar.
fn run_row(reference: Reference) -> Band {
    let (top, bottom) = match reference {
        Reference::Binance => (RUN_TOP_CUSTOM, RUN_BOTTOM_CUSTOM),
        Reference::Yahoo | Reference::Synthetic => (RUN_TOP, RUN_BOTTOM),
    };
    Band {
        top,
        bottom,
        x0: sidebar(),
    }
}

/// The status bar's 24 px content row, from the end of the sidebar.
fn status_bar() -> Band {
    Band {
        top: H - BAR_H,
        bottom: H,
        x0: sidebar(),
    }
}

/// The band's RGBA bytes.
fn bytes(rgba: &[u8], band: Band) -> Vec<u8> {
    let mut out = Vec::new();
    for y in band.top..band.bottom {
        let row = (y * W) as usize * 4;
        out.extend_from_slice(&rgba[row + band.x0 as usize * 4..row + W as usize * 4]);
    }
    out
}

/// The token's Dark value as 8-bit RGB.
fn rgb(token: ui::theme::color::ModeColor) -> [i32; 3] {
    let c = token.current(ui::theme::ThemeMode::Dark);
    [
        (c.r * 255.0).round() as i32,
        (c.g * 255.0).round() as i32,
        (c.b * 255.0).round() as i32,
    ]
}

/// Pixels within ±24 per channel of `token` inside `band`.
fn count(rgba: &[u8], band: Band, token: ui::theme::color::ModeColor) -> u64 {
    let target = rgb(token);
    bytes(rgba, band)
        .chunks_exact(4)
        .filter(|p| (0..3).all(|k| (i32::from(p[k]) - target[k]).abs() <= 24))
        .count() as u64
}

fn down(rgba: &[u8], band: Band) -> u64 {
    count(rgba, band, ui::theme::color::DOWN_500)
}

fn accent(rgba: &[u8], band: Band) -> u64 {
    count(rgba, band, ui::theme::color::ACCENT)
}

/// Foreground pixels: integer luma `(2r + 5g + b) / 8 > 70`
/// (`activity_tape_failed_hold_render.rs`).
fn foreground(rgba: &[u8], band: Band) -> u64 {
    bytes(rgba, band)
        .chunks_exact(4)
        .filter(|p| (i32::from(p[0]) * 2 + i32::from(p[1]) * 5 + i32::from(p[2])) / 8 > 70)
        .count() as u64
}

/// Pixels that differ between the same band of two frames, and their x-span.
fn differing(a: &[u8], b: &[u8], band: Band) -> (u64, Option<(u32, u32)>) {
    let (pa, pb) = (bytes(a, band), bytes(b, band));
    let width = W - band.x0;
    let mut n = 0u64;
    let mut span: Option<(u32, u32)> = None;
    for (i, (p, q)) in pa.chunks_exact(4).zip(pb.chunks_exact(4)).enumerate() {
        if p != q {
            n += 1;
            let x = band.x0 + (i as u32 % width);
            span = Some(span.map_or((x, x), |(lo, hi)| (lo.min(x), hi.max(x))));
        }
    }
    (n, span)
}

fn mark(ok: bool) -> &'static str {
    if ok { "ok" } else { "RED" }
}

/// L1 — a no-data run (NY: Yahoo, NB: Binance) draws no activity row: the status-bar band is
/// byte-identical to its reference's, with no `DOWN_500`. Positive clause (`#187`): the Run row
/// differs from its reference's ("Re-run" and the muted `Note: …`), and holds no `DOWN_500`
/// (the note is muted: D-ER-3).
#[test]
fn a_no_data_run_draws_no_activity_row() {
    let mut clauses = Vec::new();
    let mut ok = true;
    for case in [Case::NoDataYahoo, Case::NoDataBinance] {
        let frame = render_case(&run_case(case));
        let reference = render_reference(case.reference());
        let (bar_diff, bar_span) = differing(&frame, &reference, status_bar());
        let bar_down = down(&frame, status_bar());
        let (run_diff, _) = differing(&frame, &reference, run_row(case.reference()));
        let run_down = down(&frame, run_row(case.reference()));
        let checks = [
            (
                bar_diff == 0,
                format!(
                    "{case:?} status-bar band byte-identical to {}'s: {bar_diff} px differ \
                     (x-span {bar_span:?}), want 0",
                    case.reference().name()
                ),
            ),
            (
                bar_down == 0,
                format!("{case:?} status-bar DOWN_500 = {bar_down}, want 0"),
            ),
            (
                run_diff >= RUN_ROW_DIFF_FLOOR,
                format!(
                    "{case:?} Run row differs from {}'s by {run_diff} px >= \
                     {RUN_ROW_DIFF_FLOOR} (the run reached the frame)",
                    case.reference().name()
                ),
            ),
            (
                run_down == 0,
                format!("{case:?} Run-row DOWN_500 = {run_down}, want 0 (a muted note)"),
            ),
        ];
        for (good, text) in checks {
            ok &= good;
            clauses.push(format!("[{}] {text}", mark(good)));
        }
    }
    assert!(
        ok,
        "L1: a no-data run is a completed run (D-ER-3) and draws no red activity row:\n  {}",
        clauses.join("\n  ")
    );
}

/// L2 — the populated negative control: a failed run draws red rows (FS: the binary's
/// `LabRun` row alone; FY: two rows), and FY's Run row its red `⚠` line. Proves the detector,
/// the bands and the harness see red.
#[test]
fn a_failed_run_draws_a_red_lab_run_row() {
    let fs = render_case(&run_case(Case::FailSynthetic));
    let fy = render_case(&run_case(Case::FailYahoo));
    let es = render_reference(Reference::Synthetic);
    let fs_down = down(&fs, status_bar());
    let fy_down = down(&fy, status_bar());
    let (fs_diff, _) = differing(&fs, &es, status_bar());
    let fy_run_down = down(&fy, run_row(Reference::Yahoo));
    let checks = [
        (
            fs_down >= FS_DOWN_FLOOR,
            format!("FS status-bar DOWN_500 = {fs_down} >= {FS_DOWN_FLOOR} (one red LabRun row)"),
        ),
        (
            fy_down >= FY_DOWN_FLOOR,
            format!("FY status-bar DOWN_500 = {fy_down} >= {FY_DOWN_FLOOR} (two red rows)"),
        ),
        (
            fs_diff > 0,
            format!("FS status-bar band differs from ES's: {fs_diff} px, want > 0"),
        ),
        (
            fy_run_down >= RUN_ROW_DOWN_FLOOR,
            format!("FY Run-row DOWN_500 = {fy_run_down} >= {RUN_ROW_DOWN_FLOOR} (the red line)"),
        ),
    ];
    let ok = checks.iter().all(|(good, _)| *good);
    assert!(
        ok,
        "L2: a failed run must draw a red activity row:\n  {}",
        checks
            .iter()
            .map(|(good, text)| format!("[{}] {text}", mark(*good)))
            .collect::<Vec<_>>()
            .join("\n  ")
    );
}

/// L3 — a Stop (SY: with the Stop message; S0: a Stop-tagged completion with none) draws no
/// activity row: the status-bar band is byte-identical to EY's. Positive clause: the Run row
/// draws "Cancelled — Run again" (`ACCENT` ≥ [`LABEL_FACTOR`] × EY's).
#[test]
fn a_stopped_run_draws_no_activity_row() {
    let ey = render_reference(Reference::Yahoo);
    let ey_accent = accent(&ey, run_row(Reference::Yahoo));
    let mut clauses = Vec::new();
    let mut ok = true;
    for case in [Case::StopYahoo, Case::StopNoMessage] {
        let frame = render_case(&run_case(case));
        let (bar_diff, bar_span) = differing(&frame, &ey, status_bar());
        let run_accent = accent(&frame, run_row(Reference::Yahoo));
        let checks = [
            (
                bar_diff == 0,
                format!(
                    "{case:?} status-bar band byte-identical to EY's: {bar_diff} px differ \
                     (x-span {bar_span:?}), want 0"
                ),
            ),
            (
                run_accent >= LABEL_FACTOR * ey_accent,
                format!(
                    "{case:?} Run-row ACCENT = {run_accent} >= {LABEL_FACTOR} x EY's {ey_accent} \
                     (\"Cancelled — Run again\")"
                ),
            ),
        ];
        for (good, text) in checks {
            ok &= good;
            clauses.push(format!("[{}] {text}", mark(good)));
        }
    }
    assert!(
        ok,
        "L3: a Stop is the operator's own action and draws no red activity row:\n  {}",
        clauses.join("\n  ")
    );
}

/// L4 — scope (`#188`): on every reference the status-bar band holds the bar's chrome and no
/// red, and the Run-row band holds the enabled "Run" button, so L1 and L3 cannot pass on an
/// empty band.
#[test]
fn the_bands_hold_the_bar_and_the_run_button() {
    let mut clauses = Vec::new();
    let mut ok = true;
    for reference in [Reference::Yahoo, Reference::Binance, Reference::Synthetic] {
        let frame = render_reference(reference);
        let fg = foreground(&frame, status_bar());
        let bar_down = down(&frame, status_bar());
        let run_accent = accent(&frame, run_row(reference));
        let checks = [
            (
                fg >= CHROME_FLOOR,
                format!("{reference:?} status-bar foreground = {fg} >= {CHROME_FLOOR}"),
            ),
            (
                bar_down == 0,
                format!("{reference:?} status-bar DOWN_500 = {bar_down}, want 0"),
            ),
            (
                run_accent >= IDLE_ACCENT_FLOOR,
                format!("{reference:?} Run-row ACCENT = {run_accent} >= {IDLE_ACCENT_FLOOR}"),
            ),
        ];
        for (good, text) in checks {
            ok &= good;
            clauses.push(format!("[{}] {text}", mark(good)));
        }
    }
    assert!(
        ok,
        "L4: the bands must hold the status bar and the Run button:\n  {}",
        clauses.join("\n  ")
    );
}

/// Prints every frame's band counts and each reference's 10-px profile, which the bands and
/// floors were read from, and writes the nine PNGs.
#[test]
#[ignore = "measurement: run by hand to re-derive the bands and floors (ADR-0092)"]
fn measure() {
    let refs: Vec<(Reference, Vec<u8>)> =
        [Reference::Yahoo, Reference::Binance, Reference::Synthetic]
            .into_iter()
            .map(|r| (r, render_reference(r)))
            .collect();
    for (r, frame) in &refs {
        dump_png(frame, r.name());
        eprintln!(
            "{}: status bar down={} accent={} fg={}; run row down={} accent={}",
            r.name(),
            down(frame, status_bar()),
            accent(frame, status_bar()),
            foreground(frame, status_bar()),
            down(frame, run_row(*r)),
            accent(frame, run_row(*r))
        );
        for y in (0..H).step_by(10) {
            let band = Band {
                top: y,
                bottom: (y + 10).min(H),
                x0: sidebar(),
            };
            let (d, a) = (down(frame, band), accent(frame, band));
            if d > 0 || a > 0 {
                eprintln!(
                    "  {} y {:>4}..{:<4} down={d:<6} accent={a:<6}",
                    r.name(),
                    band.top,
                    band.bottom
                );
            }
        }
        // One-pixel rows around the Run row, where a Custom range moves the button down.
        for y in 190..300 {
            let band = Band {
                top: y,
                bottom: y + 1,
                x0: sidebar(),
            };
            let (a, f) = (accent(frame, band), foreground(frame, band));
            if a > 0 {
                eprintln!("  {} row {y:>4} accent={a:<5} fg={f:<5}", r.name());
            }
        }
    }
    for case in [
        Case::NoDataYahoo,
        Case::NoDataBinance,
        Case::FailYahoo,
        Case::FailSynthetic,
        Case::StopYahoo,
        Case::StopNoMessage,
    ] {
        let built = run_case(case);
        let frame = render_case(&built);
        dump_png(&frame, case.name());
        let reference = &refs
            .iter()
            .find(|(r, _)| r.name() == case.reference().name())
            .expect("HARNESS: a reference per case")
            .1;
        let (bar_diff, bar_span) = differing(&frame, reference, status_bar());
        let (run_diff, run_span) = differing(&frame, reference, run_row(case.reference()));
        eprintln!(
            "{}: status bar down={} accent={} fg={} diff={bar_diff} span={bar_span:?}; \
             run row down={} accent={} diff={run_diff} span={run_span:?}; result={:?}",
            case.name(),
            down(&frame, status_bar()),
            accent(&frame, status_bar()),
            foreground(&frame, status_bar()),
            down(&frame, run_row(case.reference())),
            accent(&frame, run_row(case.reference())),
            built.result.as_ref().err()
        );
    }
    eprintln!("PNGs: {}", png_path("{ey,eb,es,ny,nb,fy,fs,sy,s0}"));
}
