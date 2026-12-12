//! bug-log `#263` — what a training run's natural exit draws, at the rendered-PIXEL layer
//! (AD-10): a failed run draws a red `Training` row in the status bar, and either exit returns
//! the Train panel to Train (no Cancel). Before `#263` nothing posted `TrainingExited`, so the
//! panel kept Cancel and the row stayed in flight until Cancel was pressed.
//!
//! ## What this file drives
//!
//! Each X case runs the stub child (`tests/training_stub/mod.rs`, this binary re-run as its
//! `#[ignore]`d child) through the PRODUCTION `spawn_training_child`, its stdin closed at once,
//! relays the run's channel through the PRODUCTION `ui::lab::training_log::stream_impl` (no
//! tokio context, bug-log `#196`'s topology), and feeds every message to the PRODUCTION
//! `ui::lab::training_activity::TrainingActivity`, held on a real bus with the test's own
//! `Training` `Start`. The events are read while the activity is held, then it is dropped, so
//! no replayed event comes from a test-side drop (`#224` Q1). The only `HARNESS:` is that the
//! first event is that Start: the subject's evidence (the End, the relayed exit, the lines) is
//! what T1 and T2 assert.
//!
//! `replayed(mode)` builds the frame inside `test_support::program_from_build` (the `#215`
//! clone trap; `TrainingHandle` is not `Clone`, so the run's own handle sits in a `Cell` the
//! build takes once): `lab_idle()` holding the run's handle in `training_inflight` (as the
//! binary's `TrainingPressed` leaves it), then `replay`: the Start as `ActivityEventReceived`,
//! each relayed message through the production `update`, then the rest of the events.
//!
//! **Frames.** 1600×1200 at scale 1.0, Dark. 1200, not the `#224` 900: the expanded Train
//! panel does not fit a 1600×900 Lab (bug-log `#249`'s note of 2026-12-12). `lab_idle()` is
//! `charts_screen_cockpit`, `Screen::Lab`, `v0.sma` × Binance `BTCUSDT`, Synthetic, the fixed
//! `2024 H1` preset, then `update(TrainingPanelToggled)` (expanded, as the operator's header
//! chip click leaves it).
//! - **E** = `lab_idle()`;
//! - **R** = E holding a `"hold"` child's handle (a run in flight; its stdin and runtime outlive
//!   the screenshot, and the handle drops with the program, which kills the child);
//! - **X0** = `replayed("0")`; **X1** = `replayed("1")`.
//!
//! **The bands** (measured by the `#[ignore]` `measure` on 2026-12-12, macOS dev box, HEAD
//! `f5772fd2` plus this fix; ADR-0092's rule after bug-log `#96`: a band is stated with the
//! render it came from). All start at the end of the 180 px sidebar and run to the right edge:
//! - STATUS: the status bar's 24 px content row, rows `[H − 24, H)`;
//! - CONTROLS: rows `[914, 998)`, the Train panel's header chip (`ACCENT` rows 926..934), its
//!   status strip (R differs on rows 950..961) and its button row (968..992; R's Cancel border
//!   is clay on row 969);
//! - LOG: rows `[998, 1160)`, the empty-log hint (from row 1001) down past the panel's last row.
//!
//! `DOWN_500` and `ACCENT` are the Dark tokens within ±24 per channel ("clay" is the same
//! `DOWN_500` classifier: the Cancel button's Dark `DOWN_400`, DD8E70, lies within 20 of
//! `DOWN_500`, C97B5E, on every channel); foreground is integer luma `(2r + 5g + b) / 8 > 70`.
//!
//! **Measured** (the floors are fixed literals derived from these counts, never recomputed;
//! "diff" = pixels that differ from E's in that band):
//!
//! | frame | STATUS `DOWN_500` / fg / diff | CONTROLS clay / `ACCENT` / diff | LOG fg / diff |
//! |---|---|---|---|
//! | E | 0 / 803 / — | 0 / 1158 / — | 611 / — |
//! | R | 0 / 803 / 0 | 100 / 1191 / 1746 ("Training…" and Cancel) | 611 / 0 |
//! | X0 | 0 / 803 / 0 | 0 / 1158 / 0 | 1921 / 3881 |
//! | X1 | 55 / 1003 / 936 (a red "Training" row) | 0 / 1158 / 0 | 1921 / 3881 |
//!
//! **Clock.** X1's red row is stamped by `ActivityTape::apply`'s own clock read at `boot`, and
//! its elapsed label is wall-clock, so it is only counted. The byte comparisons cover X0's
//! EMPTY status bar (a `Success` row is dropped at once) and the CONTROLS band, which draws no
//! time (`widgets/activity_tape.rs`'s CLOCK-OK block names this file; it is a `NAMED_FILES`
//! entry of `scripts/check_no_clocks_in_ui_tests.sh` and calls no clock itself).
//!
//! ## Tests
//!
//! | test | what it pins |
//! |---|---|
//! | `a_failed_training_run_draws_a_red_row_and_returns_the_panel_to_train` (T1, X1) | STATUS `DOWN_500` ≥ [`TRAIN_DOWN_FLOOR`]; CONTROLS byte-identical to E's, clay 0; LOG differs from E's by ≥ [`LOG_DIFF_FLOOR`] (the run's relayed lines reached the frame) |
//! | `a_successful_training_run_draws_no_row_and_returns_the_panel_to_train` (T2, X0; T1's twin, only the code differs) | STATUS byte-identical to E's, `DOWN_500` 0; CONTROLS as T1; LOG as T1 |
//! | `a_held_training_run_draws_cancel` (T3, R) | the populated NEGATIVE CONTROL for the panel: CONTROLS differs from E's by ≥ [`CONTROLS_DIFF_FLOOR`] and its clay ≥ [`CANCEL_FLOOR`]: the band and the classifier see Cancel, and an unreplayed X frame (which starts from a held handle) equals R, not E |
//! | `the_bands_hold_the_bar_and_the_train_panel` (T4, E; `#188`) | STATUS fg ≥ [`CHROME_FLOOR`] and `DOWN_500` 0; CONTROLS `ACCENT` ≥ [`TRAIN_ACCENT_FLOOR`] (the Train button), clay 0; LOG fg ≥ [`LOG_FG_FLOOR`] (the empty-log hint) |
//! | `measure` (`#[ignore]`) | prints the counts above, E's 10-px profile of rows `[H − 340, H)` and the one-pixel rows of the panel's top, and writes the PNGs |
//!
//! **Residuals, recorded.** X0's STATUS clause alone would pass on an unreplayed frame; its
//! CONTROLS clause cannot (an unreplayed X frame keeps Cancel, T3), and its LOG clause proves
//! the replay. The in-flight symptom (a row that stays in flight and counts) has no pixel pin:
//! `activity_tape::view` reads `Instant::now()` for its 200 ms render floor, so a row younger
//! than that at the screenshot is hidden; it is pinned at the event layer
//! (`activity_tape_training_run.rs` E1/E2). T2's STATUS clause under a probe that leaves the
//! row in flight is therefore timing-dependent.
//!
//! ## T-T4 probes (the full table is in `activity_tape_training_run.rs` and the bug-log)
//!
//! | probe | one edit | red here (declared) |
//! |---|---|---|
//! | T263-H1 | T1's frame built from mode `"0"` instead of `"1"` | T1 at STATUS |
//! | T263-H2 | the STATUS band's top moved from `H` less `BAR_H` to `H` (an empty band) | T4 at STATUS fg, T1 at STATUS; T2 GREEN (two empty bands are equal, which is why T4 exists) |
//! | T263-H3 | `replayed`'s closure skips its `replay` call (the run only borrowed) | T1 (STATUS, CONTROLS, LOG), T2 (CONTROLS, LOG) |
//! | T263-H4 | the CONTROLS band → the LOG band | T4 (CONTROLS `ACCENT`), T3, T1 and T2 at CONTROLS |
//!
//! ## macOS + `live` gate (ADR-0057 § D2)
//!
//! Real-renderer pixel assertions are macOS-canonical, and the stub run needs `live`.
//! `scripts/ci_test_target_counts.py` declares this target at 6 on macOS (T1-T4, `measure` and
//! the included `training_stub::training_stub_child`, both `#[ignore]`d and listed) and 0 on
//! Windows.
//!
//! PNGs (from `measure`, or from any test with `UI_DUMP_PNG` set), in `$UI_DUMP_DIR` (default
//! `/tmp`): `training_exit_263_{e,r,x0,x1}.png`.

#![cfg(all(target_os = "macos", feature = "live"))]
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

#[path = "training_stub/mod.rs"]
mod training_stub;

use std::cell::Cell;
use std::sync::Arc;
use std::time::Duration;

use agent::EventBus;
use agent::activity::{ActivityEvent, ActivityKind, ActivityPhase};
use agent::config::BusConfig;
use tokio::sync::broadcast::error::TryRecvError;
use trading_core::{StrategyId, Symbol, Venue};
use training_stub::{STUB_LABEL, StubRun, drain_messages, spawn_stub};
use ui::lab::state::{DateRange, LabDataSource, Preset};
use ui::lab::trainer::TrainingHandle;
use ui::lab::training_activity::TrainingActivity;
use ui::state::{Cockpit, Message, Screen, update};
use ui::test_support::program_from_build;

const W: u32 = 1600;
/// 1200, not 900: the expanded Train panel does not fit a 1600×900 Lab (module doc).
const H: u32 = 1200;

/// The status bar's content row height (`status_bar.rs`'s `BAR_HEIGHT`).
const BAR_H: u32 = 24;

/// The Train panel's controls band, rows `[914, 998)`: its header chip (one-pixel `ACCENT` rows
/// 926..934), the status strip (rows 950..961 differ in R) and the button row (968..992); the
/// empty-log hint starts at row 1001 (module doc: the measurement).
const CONTROLS_TOP: u32 = 914;
const CONTROLS_ROWS: u32 = 84;
/// The Train panel's log band, rows `[998, 1160)`: from the end of the controls to past the
/// panel's last row (the panel is 240 px from row ~918; the status bar starts at 1176).
const LOG_TOP: u32 = 998;
const LOG_ROWS: u32 = 162;

/// T1: X1's status-bar `DOWN_500` floor (one red `Training` row): 55 measured, halved.
const TRAIN_DOWN_FLOOR: u64 = 27;
/// T3: R's controls-band clay floor (the Cancel button): 100 measured, halved.
const CANCEL_FLOOR: u64 = 50;
/// T3: R's controls band differs from E's by at least this: 1746 measured, halved.
const CONTROLS_DIFF_FLOOR: u64 = 873;
/// T1, T2: the log band of X0 and X1 differs from E's by at least this: the smaller of X0's
/// and X1's (3881 both), halved.
const LOG_DIFF_FLOOR: u64 = 1940;
/// T4: E's status-bar foreground floor: 803 measured, halved.
const CHROME_FLOOR: u64 = 401;
/// T4: E's controls-band `ACCENT` floor (the Train button and the header chip): 1158
/// measured, halved.
const TRAIN_ACCENT_FLOOR: u64 = 579;
/// T4: E's log-band foreground floor (the empty-log hint): 611 measured, halved.
const LOG_FG_FLOOR: u64 = 305;

/// A band of rows `[top, top + rows)`, from the end of the sidebar to the right edge, read
/// clamped to the image.
#[derive(Clone, Copy, Debug)]
struct Band {
    top: u32,
    rows: u32,
}

#[rustfmt::skip]
const STATUS: Band = Band { top: H - BAR_H, rows: BAR_H };
#[rustfmt::skip]
const CONTROLS: Band = Band { top: CONTROLS_TOP, rows: CONTROLS_ROWS };
#[rustfmt::skip]
const LOG: Band = Band { top: LOG_TOP, rows: LOG_ROWS };

// ── Frames ───────────────────────────────────────────────────────────────────────

/// The idle Lab, Train panel expanded (the operator's header-chip click).
fn lab_idle() -> Cockpit {
    let mut c = ui::test_support::charts_screen_cockpit();
    c.current_screen = Screen::Lab;
    c.lab_state.strategy = Some(StrategyId::new("v0.sma"));
    c.lab_state.pair = Some((Venue::Binance, Symbol::new("BTCUSDT")));
    c.lab_state.data_source = LabDataSource::Synthetic;
    c.lab_state.set_range(DateRange::Preset(Preset::H1_2024));
    update(&mut c, Message::TrainingPanelToggled);
    c
}

/// A finished stub run: its kill switch, the relayed messages and the activity events.
struct Played {
    msgs: Vec<Message>,
    events: Vec<ActivityEvent>,
}

/// Run the stub child in `mode` through the PRODUCTION spawn, relay and `TrainingActivity`.
fn run_case(mode: &str) -> (TrainingHandle, Played) {
    let rt = tokio::runtime::Runtime::new().expect("HARNESS: a tokio runtime");
    let bus = Arc::new(EventBus::new(&BusConfig::default()));
    let mut events_rx = bus.activity().subscribe();
    let StubRun { handle, rx, stdin } = spawn_stub(&rt, mode);
    drop(stdin);
    let mut act = TrainingActivity::default();
    act.hold(Some(
        bus.activity().start(ActivityKind::Training, STUB_LABEL),
    ));
    let msgs = drain_messages(rx);
    for m in &msgs {
        act.observe(m);
    }
    // Read while `act` is held; then drop it (#224 Q1): no replayed event is a test-side drop.
    let mut events = Vec::new();
    loop {
        match events_rx.try_recv() {
            Ok(ev) => events.push(ev),
            Err(TryRecvError::Empty) => break,
            Err(other) => panic!("HARNESS: the activity drain hit {other:?}"),
        }
    }
    drop(act);
    assert!(
        matches!(events.first(), Some(e) if e.kind == ActivityKind::Training
            && matches!(e.phase, ActivityPhase::Start { .. })),
        "HARNESS: the first event is the test's own Training Start; got {events:?}"
    );
    (handle, Played { msgs, events })
}

/// The run's events and messages through the production `update`: its Start, each message,
/// then the rest of its events.
fn replay(cockpit: &mut Cockpit, run: &Played) {
    let (first, rest) = run
        .events
        .split_first()
        .expect("HARNESS: a run has its Start");
    update(cockpit, Message::ActivityEventReceived(first.clone()));
    for m in &run.msgs {
        update(cockpit, m.clone());
    }
    for ev in rest {
        update(cockpit, Message::ActivityEventReceived(ev.clone()));
    }
}

/// The build of an X frame: the idle Lab holding the run's own handle, then the replay.
fn replayed(mode: &str) -> impl Fn() -> Cockpit + 'static {
    let (handle, run) = run_case(mode);
    let handle = Cell::new(Some(handle));
    move || {
        let mut cockpit = lab_idle();
        cockpit.lab_state.training_inflight = Some(
            handle
                .take()
                .expect("HARNESS: build runs once per screenshot"),
        );
        replay(&mut cockpit, &run);
        cockpit
    }
}

/// Frame R: the idle Lab holding a `"hold"` child's handle (a run in flight). The child's
/// stdin and the runtime outlive the screenshot; the handle drops with the program.
fn held_shot() -> Vec<u8> {
    let rt = tokio::runtime::Runtime::new().expect("HARNESS: a tokio runtime");
    let StubRun { handle, rx, stdin } = spawn_stub(&rt, "hold");
    let handle = Cell::new(Some(handle));
    let frame = shot(move || {
        let mut cockpit = lab_idle();
        cockpit.lab_state.training_inflight = Some(
            handle
                .take()
                .expect("HARNESS: build runs once per screenshot"),
        );
        cockpit
    });
    drop(stdin);
    drop(rx);
    drop(rt);
    frame
}

/// Render the cockpit `build` returns, built inside `boot` (once per screenshot).
fn shot(build: impl Fn() -> Cockpit + 'static) -> Vec<u8> {
    ui::force_chart_utc_for_tests();
    let program = program_from_build(build);
    let s = iced_test::screenshot(&program, &iced::Theme::Dark, (W, H), 1.0, Duration::ZERO);
    assert!(
        s.size.width == W && s.size.height == H,
        "HARNESS: frame is {}×{}, expected {W}×{H} at scale 1.0",
        s.size.width,
        s.size.height
    );
    s.rgba.to_vec()
}

fn png_path(name: &str) -> String {
    let dir = std::env::var("UI_DUMP_DIR").unwrap_or_else(|_| "/tmp".to_owned());
    format!("{dir}/training_exit_263_{name}.png")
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

// ── Classifiers ──────────────────────────────────────────────────────────────────

fn sidebar() -> u32 {
    ui::theme::layout::SIDEBAR_WIDTH_PX as u32
}

/// The band's RGBA bytes, rows clamped to the image.
fn bytes(rgba: &[u8], band: Band) -> Vec<u8> {
    let x0 = sidebar() as usize;
    let mut out = Vec::new();
    for y in band.top.min(H)..(band.top + band.rows).min(H) {
        let row = (y * W) as usize * 4;
        out.extend_from_slice(&rgba[row + x0 * 4..row + W as usize * 4]);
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

/// `DOWN_500` (Dark C97B5E), ±24. Also the "clay" classifier: Dark `DOWN_400` (DD8E70), the
/// Cancel button's colour, lies within 20 of it on every channel.
fn down(rgba: &[u8], band: Band) -> u64 {
    count(rgba, band, ui::theme::color::DOWN_500)
}

fn accent(rgba: &[u8], band: Band) -> u64 {
    count(rgba, band, ui::theme::color::ACCENT)
}

/// Foreground pixels: integer luma `(2r + 5g + b) / 8 > 70`.
fn foreground(rgba: &[u8], band: Band) -> u64 {
    bytes(rgba, band)
        .chunks_exact(4)
        .filter(|p| (i32::from(p[0]) * 2 + i32::from(p[1]) * 5 + i32::from(p[2])) / 8 > 70)
        .count() as u64
}

/// Pixels that differ between the same band of two frames.
fn differing(a: &[u8], b: &[u8], band: Band) -> u64 {
    bytes(a, band)
        .chunks_exact(4)
        .zip(bytes(b, band).chunks_exact(4))
        .filter(|(p, q)| p != q)
        .count() as u64
}

/// `[ok]` / `[RED]` clauses, asserted at once.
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

// ── Tests ────────────────────────────────────────────────────────────────────────

/// T1 — a run that exits 1 draws a red `Training` row in the status bar, returns the Train
/// panel's controls to E's (no Cancel), and its relayed lines reach the log.
#[test]
fn a_failed_training_run_draws_a_red_row_and_returns_the_panel_to_train() {
    let e = shot(lab_idle);
    let x1 = shot(replayed("1"));
    maybe_dump(&x1, "x1");
    let mut k = Clauses::default();
    let status_down = down(&x1, STATUS);
    k.check(
        status_down >= TRAIN_DOWN_FLOOR,
        format!(
            "X1 status-bar DOWN_500 = {status_down} >= {TRAIN_DOWN_FLOOR} (a red Training row)"
        ),
    );
    let controls_diff = differing(&x1, &e, CONTROLS);
    k.check(
        controls_diff == 0,
        format!("X1 controls band byte-identical to E's: {controls_diff} px differ, want 0"),
    );
    let clay = down(&x1, CONTROLS);
    k.check(
        clay == 0,
        format!("X1 controls-band clay = {clay}, want 0 (no Cancel)"),
    );
    let log_diff = differing(&x1, &e, LOG);
    k.check(
        log_diff >= LOG_DIFF_FLOOR,
        format!("X1 log band differs from E's by {log_diff} >= {LOG_DIFF_FLOOR} (the run's lines)"),
    );
    k.assert(
        "T1 (bug-log #263): a failed training run draws a red row and returns the panel to Train",
    );
}

/// T2 — T1's twin, only the code differs: a run that exits 0 draws no row (the status bar is
/// E's), and returns the panel to Train.
#[test]
fn a_successful_training_run_draws_no_row_and_returns_the_panel_to_train() {
    let e = shot(lab_idle);
    let x0 = shot(replayed("0"));
    maybe_dump(&x0, "x0");
    let mut k = Clauses::default();
    let status_diff = differing(&x0, &e, STATUS);
    k.check(
        status_diff == 0,
        format!("X0 status bar byte-identical to E's: {status_diff} px differ, want 0"),
    );
    let status_down = down(&x0, STATUS);
    k.check(
        status_down == 0,
        format!("X0 status-bar DOWN_500 = {status_down}, want 0"),
    );
    let controls_diff = differing(&x0, &e, CONTROLS);
    k.check(
        controls_diff == 0,
        format!("X0 controls band byte-identical to E's: {controls_diff} px differ, want 0"),
    );
    let clay = down(&x0, CONTROLS);
    k.check(
        clay == 0,
        format!("X0 controls-band clay = {clay}, want 0 (no Cancel)"),
    );
    let log_diff = differing(&x0, &e, LOG);
    k.check(
        log_diff >= LOG_DIFF_FLOOR,
        format!("X0 log band differs from E's by {log_diff} >= {LOG_DIFF_FLOOR} (the run's lines)"),
    );
    k.assert(
        "T2 (bug-log #263): a successful training run draws no row and returns the panel to Train",
    );
}

/// T3 — the populated NEGATIVE CONTROL for the panel: a held run draws Cancel, so the controls
/// band and the clay classifier do see it (and an unreplayed X frame, which starts from a held
/// handle, would equal R, not E).
#[test]
fn a_held_training_run_draws_cancel() {
    let e = shot(lab_idle);
    let r = held_shot();
    maybe_dump(&r, "r");
    let mut k = Clauses::default();
    let controls_diff = differing(&r, &e, CONTROLS);
    k.check(
        controls_diff >= CONTROLS_DIFF_FLOOR,
        format!("R controls band differs from E's by {controls_diff} >= {CONTROLS_DIFF_FLOOR}"),
    );
    let clay = down(&r, CONTROLS);
    k.check(
        clay >= CANCEL_FLOOR,
        format!("R controls-band clay = {clay} >= {CANCEL_FLOOR} (the Cancel button)"),
    );
    k.assert("T3 (bug-log #263): a held training run draws Cancel");
}

/// T4 (`#188`) — the bands hold what the other tests read: E's status bar holds its chrome
/// and no red, its controls band the Train button and no clay, its log band the empty-log hint.
#[test]
fn the_bands_hold_the_bar_and_the_train_panel() {
    let e = shot(lab_idle);
    maybe_dump(&e, "e");
    let mut k = Clauses::default();
    let fg = foreground(&e, STATUS);
    k.check(
        fg >= CHROME_FLOOR,
        format!("E status-bar foreground = {fg} >= {CHROME_FLOOR}"),
    );
    let status_down = down(&e, STATUS);
    k.check(
        status_down == 0,
        format!("E status-bar DOWN_500 = {status_down}, want 0"),
    );
    let train = accent(&e, CONTROLS);
    k.check(
        train >= TRAIN_ACCENT_FLOOR,
        format!("E controls-band ACCENT = {train} >= {TRAIN_ACCENT_FLOOR} (the Train button)"),
    );
    let clay = down(&e, CONTROLS);
    k.check(clay == 0, format!("E controls-band clay = {clay}, want 0"));
    let log_fg = foreground(&e, LOG);
    k.check(
        log_fg >= LOG_FG_FLOOR,
        format!("E log-band foreground = {log_fg} >= {LOG_FG_FLOOR} (the empty-log hint)"),
    );
    k.assert("T4 (bug-log #263): the bands hold the status bar and the Train panel");
}

/// Prints every frame's band counts and differences from E, plus E's 10-px profile of rows
/// `[H − 340, H)`, which the bands and floors were read from, and writes the four PNGs.
#[test]
#[ignore = "measurement: run by hand to re-derive the bands and floors (ADR-0092)"]
fn measure() {
    let e = shot(lab_idle);
    dump_png(&e, "e");
    let r = held_shot();
    dump_png(&r, "r");
    let mut frames = vec![("r", r)];
    for mode in ["0", "1"] {
        let frame = shot(replayed(mode));
        let name = if mode == "0" { "x0" } else { "x1" };
        dump_png(&frame, name);
        frames.push((name, frame));
    }
    eprintln!(
        "e: status down={} accent={} fg={}; controls down={} accent={} fg={}; log down={} \
         accent={} fg={}",
        down(&e, STATUS),
        accent(&e, STATUS),
        foreground(&e, STATUS),
        down(&e, CONTROLS),
        accent(&e, CONTROLS),
        foreground(&e, CONTROLS),
        down(&e, LOG),
        accent(&e, LOG),
        foreground(&e, LOG),
    );
    for (name, f) in &frames {
        eprintln!(
            "{name}: status down={} accent={} fg={} diff={}; controls down={} accent={} fg={} \
             diff={}; log down={} accent={} fg={} diff={}",
            down(f, STATUS),
            accent(f, STATUS),
            foreground(f, STATUS),
            differing(f, &e, STATUS),
            down(f, CONTROLS),
            accent(f, CONTROLS),
            foreground(f, CONTROLS),
            differing(f, &e, CONTROLS),
            down(f, LOG),
            accent(f, LOG),
            foreground(f, LOG),
            differing(f, &e, LOG),
        );
    }
    for y in ((H - 340)..H).step_by(10) {
        let band = Band { top: y, rows: 10 };
        eprintln!(
            "  e y {:>4}..{:<4} down={:<5} accent={:<5} fg={:<6} | r diff={:<6} x0 diff={:<6} \
             x1 diff={:<6}",
            y,
            y + 10,
            down(&e, band),
            accent(&e, band),
            foreground(&e, band),
            differing(&frames[0].1, &e, band),
            differing(&frames[1].1, &e, band),
            differing(&frames[2].1, &e, band),
        );
    }
    // One-pixel rows of the Train panel's top, where the controls end and the log begins.
    for y in (H - 290)..(H - 180) {
        let band = Band { top: y, rows: 1 };
        let (d, a, f) = (down(&e, band), accent(&e, band), foreground(&e, band));
        let (rd, xd) = (
            differing(&frames[0].1, &e, band),
            differing(&frames[2].1, &e, band),
        );
        if d + a + f + rd + xd > 0 {
            eprintln!(
                "  e row {y:>4} down={d:<4} accent={a:<4} fg={f:<5} | r diff={rd:<5} r clay={:<4} \
                 x1 diff={xd:<5}",
                down(&frames[0].1, band)
            );
        }
    }
    eprintln!("PNGs: {}", png_path("{e,r,x0,x1}"));
}
