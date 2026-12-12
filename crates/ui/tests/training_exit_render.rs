//! bug-log `#263` — what a training run's natural exit draws, at the rendered-PIXEL layer
//! (AD-10): a failed run draws a red `Training` row in the status bar, and either exit returns
//! the Train panel to Train (no Cancel). Before `#263` nothing posted `TrainingExited`, so the
//! panel kept Cancel and the row stayed in flight until Cancel was pressed. Since bug-log
//! `#283` it also renders what a training LAUNCH draws: a launch the OS refuses draws a red
//! `Training` row beside the binary's Danger toast (before `#283` the launch's activity ended
//! `Success` and the bar drew nothing), and a launch that spawns draws none.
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
//! **The launch frames (bug-log `#283`).** `launched(binary)` runs the PRODUCTION
//! `spawn_training_run` of `binary` with a real bus (and, on `Ok`, the PRODUCTION
//! `TrainingActivity::hold`), reads the launch's events while the activity is held, then builds
//! the state the binary's `TrainingPressed` leaves inside `program_from_build`: `lab_idle()`
//! holding the run's handle (the `Ok` arm), or with the binary's Danger toast queued through
//! the production `update` (the `Err` arm; a copy of its literal, as the wiring sim's), then the
//! events as `ActivityEventReceived`, as `ActivityRecipe` delivers them.
//! - **L0** = `launched("/usr/bin/true")` ([`SPAWNABLE`]): the run held, its `[Start]` applied;
//! - **L1** = `launched(<tempdir>/train_tcn)`, a binary that does not exist: no run held, the
//!   Danger toast queued, the launch's `[Start, End(Failed)]` applied. The toast's stripe is
//!   `DOWN_500`, T5's own classifier, and lies above the STATUS band: on HEAD `90d29a0d`'s code
//!   this frame drew the toast and no row, and its STATUS band was E's (0 / 803 / 0, measured).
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
//! | L0 (`#283`) | 0 / — / — (timing-dependent; 803 / 0 in each of three runs) | 100 / 1191 / 1746 (R's: "Training…" and Cancel) | 611 / 0 |
//! | L1 (`#283`; re-measured after bug-log `#298`) | 55 / 1003 / 936 (a red "Training" row, X1's) | 0 / 1158 / 0 (E's: the toast card lies below the band) | 2545 / 12150 (the card's rows `[1122, 1160)`) |
//!
//! L0 and L1 were measured on the fixed tree, three runs alike. L1's row was re-measured after
//! bug-log `#298` (2026-12-12, HEAD `b2d2f38f` plus that fix, three runs alike): the toast is
//! now a bottom-right card above the bar, rows `[1122, 1172)`, so it no longer crosses
//! CONTROLS. L1's `DOWN_500` above the bar (rows `[0, H − 24)`) is 1790: E's own 1594 plus the
//! card's 4 px stripe, 4 × 49 = 196 in the stripe's columns. Before `#298` it was 5767, the
//! full-height stripe's 4688 plus the 1079 of E's 1594 that the card left uncovered. No floor
//! is derived from L0's STATUS foreground or difference: with the frame rendered past the
//! tape's 200 ms floor, its in-flight row would draw.
//!
//! **Clock.** X1's red row is stamped by `ActivityTape::apply`'s own clock read at `boot`, and
//! its elapsed label is wall-clock, so it is only counted; so is L1's (`#283`), beside the
//! launch's toast, which draws no time. L0's in-flight row may be drawn past the 200 ms floor,
//! and only its `DOWN_500` count (0) is read. No byte comparison involves L0 or L1. The byte comparisons cover X0's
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
//! | `a_training_launch_that_cannot_spawn_draws_a_red_row` (T5, L1; `#283`) | STATUS `DOWN_500` ≥ [`LAUNCH_DOWN_FLOOR`]: the red row, with the production toast present (on HEAD's code this frame counts 0) |
//! | `a_training_launch_that_spawns_draws_no_red_row` (T6, L0; T5's twin, only the binary differs) | CONTROLS clay ≥ [`CANCEL_FLOOR`] (the launched run is held: the populated half); STATUS `DOWN_500` 0. That STATUS is an empty-band control when the frame renders within 200 ms of `boot` (the in-flight row is hidden by the floor) and a non-red in-flight row past it (`ACCENT` / `FG_3`, far from `DOWN_500`); `DOWN_500 == 0` holds either way and is falsified only by T283-P5 |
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
//! | T283-H1 | T5's frame launched from [`SPAWNABLE`] instead of the missing binary | T5 |
//! | T283-H2 | `launched`'s closure skips the events' replay | T5; T6 GREEN (an unreplayed launch draws no red either: the residual its CONTROLS clause covers) |
//! | T283-H3 | `launched`'s closure drops the run's handle instead of holding it | T6 (CONTROLS clay) |
//!
//! Since bug-log `#283`, T263-H2 also reds T5 (an empty band), and T263-H4 also reds T6 (no
//! clay in the log band); observed with the `#283` table in `activity_tape_training_run.rs`.
//!
//! ## macOS + `live` gate (ADR-0057 § D2)
//!
//! Real-renderer pixel assertions are macOS-canonical, and the stub run needs `live`; so does
//! the launch, and L0's `/usr/bin/true` is a macOS path. `scripts/ci_test_target_counts.py`
//! declares this target at 8 on macOS (T1-T6, `measure` and the included
//! `training_stub::training_stub_child`, both `#[ignore]`d and listed) and 0 on Windows.
//!
//! PNGs (from `measure`, or from any test with `UI_DUMP_PNG` set), in `$UI_DUMP_DIR` (default
//! `/tmp`): `training_exit_263_{e,r,x0,x1,l0_283,l1_283}.png`.

#![cfg(all(target_os = "macos", feature = "live"))]
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

#[path = "training_stub/mod.rs"]
mod training_stub;

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use agent::EventBus;
use agent::activity::{ActivityEvent, ActivityKind, ActivityPhase};
use agent::config::BusConfig;
use smol_str::SmolStr;
use tokio::sync::broadcast::error::TryRecvError;
use trading_core::{StrategyId, Symbol, Venue};
use training_stub::{STUB_LABEL, StubRun, drain_messages, spawn_stub};
use ui::lab::state::{DateRange, LabDataSource, Preset};
use ui::lab::trainer::{
    TrainingConfig, TrainingHandle, TrainingOutput, cancellation_pair, spawn_training_run,
};
use ui::lab::training_activity::TrainingActivity;
use ui::state::{Cockpit, Message, Screen, ToastSeverity, update};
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

/// T6 (bug-log `#283`): a binary that spawns. macOS's `true` ignores its argv (`--config <p>
/// --output-dir <p>`) and exits 0. An absolute path: no PATH lookup and no re-run of this
/// binary, so no recursion hazard and no clock.
const SPAWNABLE: &str = "/usr/bin/true";
/// T5 (bug-log `#283`): L1's status-bar `DOWN_500` floor (one red `Training` row beside the
/// launch's Danger toast): 55 measured (X1's row), halved.
const LAUNCH_DOWN_FLOOR: u64 = 27;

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

/// A launch's `TrainingConfig` (bug-log `#283`): `binary_path`, and paths in the temp
/// directory that nothing opens (`true` ignores them; a missing binary never runs). The
/// optional flags stay off.
fn launch_config(binary_path: PathBuf) -> TrainingConfig {
    TrainingConfig {
        binary_path,
        config_path: std::env::temp_dir().join("training-launch-never-read.toml"),
        output_dir: std::env::temp_dir(),
        dry_run: false,
        epochs: None,
        scenario: None,
        audit_db: None,
    }
}

/// A launch of `binary_path` through the PRODUCTION `spawn_training_run` with a real bus and,
/// on `Ok`, the PRODUCTION `TrainingActivity::hold`, as the binary's `TrainingPressed` does.
/// Returns the run's handle (or the `Err`) and the launch's events, read while the activity is
/// held; then it is dropped (`#224` Q1: no event comes from a test-side drop). The runtime
/// drops at return (the run's child is killed with it, `kill_on_drop`).
fn launch(binary_path: PathBuf) -> (Result<TrainingHandle, SmolStr>, Vec<ActivityEvent>) {
    let rt = tokio::runtime::Runtime::new().expect("HARNESS: a tokio runtime");
    let bus = Arc::new(EventBus::new(&BusConfig::default()));
    let mut events_rx = bus.activity().subscribe();
    let (_cancel, cancel_rx) = cancellation_pair();
    let (line_tx, _line_rx) = std::sync::mpsc::sync_channel::<TrainingOutput>(256);
    let mut act = TrainingActivity::default();
    let result = match spawn_training_run(
        Some(rt.handle()),
        &launch_config(binary_path),
        cancel_rx,
        line_tx,
        Some(bus.activity()),
    ) {
        Ok((handle, activity)) => {
            act.hold(activity);
            Ok(handle)
        }
        Err(e) => Err(e),
    };
    let mut events = Vec::new();
    loop {
        match events_rx.try_recv() {
            Ok(ev) => events.push(ev),
            Err(TryRecvError::Empty) => break,
            Err(other) => panic!("HARNESS: the activity drain hit {other:?}"),
        }
    }
    drop(act);
    (result, events)
}

/// The build of a launch frame (bug-log `#283`), in production order: the idle Lab, holding
/// the run's handle when the launch spawned (the binary's `Ok` arm); the binary's Danger toast
/// when it did not (its `Err` arm queues it inside the `TrainingPressed` update); then the
/// launch's events as `ActivityEventReceived`, as `ActivityRecipe` delivers them later.
fn launched(binary_path: PathBuf) -> impl Fn() -> Cockpit + 'static {
    let (result, events) = launch(binary_path);
    let (handle, error) = match result {
        Ok(handle) => (Some(handle), None),
        Err(e) => (None, Some(e)),
    };
    let handle = Cell::new(handle);
    move || {
        let mut cockpit = lab_idle();
        cockpit.lab_state.training_inflight = handle.take();
        if let Some(e) = &error {
            // The binary's `Err` arm (`cockpit_live.rs`), a copy of its literal as the wiring
            // sim's (`cockpit_training_pressed_wiring.rs`).
            update(
                &mut cockpit,
                Message::ShowToastWithSeverity(
                    SmolStr::new(format!("Training failed to launch: {e}")),
                    ToastSeverity::Danger,
                ),
            );
            assert!(
                !cockpit.toast_queue.is_empty(),
                "HARNESS: the launch's Danger toast is queued"
            );
        }
        for applied in events.iter().cloned() {
            update(&mut cockpit, Message::ActivityEventReceived(applied));
        }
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

/// T5 (bug-log `#283`) — a launch the OS refuses (the binary does not exist) draws a red
/// `Training` row in the status bar, beside the launch's Danger toast (frame L1). Before the
/// fix the launch's activity ended `Success` and the bar drew nothing.
#[test]
fn a_training_launch_that_cannot_spawn_draws_a_red_row() {
    let dir = tempfile::tempdir().expect("HARNESS: a fresh temporary directory");
    let missing = dir.path().join("train_tcn");
    assert!(
        !missing.exists(),
        "HARNESS: {} must not exist",
        missing.display()
    );
    let failed = shot(launched(missing));
    maybe_dump(&failed, "l1_283");
    let mut k = Clauses::default();
    let status_down = down(&failed, STATUS);
    k.check(
        status_down >= LAUNCH_DOWN_FLOOR,
        format!(
            "L1 status-bar DOWN_500 = {status_down} >= {LAUNCH_DOWN_FLOOR} (a red Training row \
             beside the launch's toast)"
        ),
    );
    k.assert("T5 (bug-log #283): a Training launch that cannot spawn draws a red row");
}

/// T6 (bug-log `#283`; T5's twin, only the binary differs) — a launch that spawns draws no red
/// row, and its run is held: the Train panel draws Cancel (frame L0, the populated half). Its
/// STATUS clause is an empty-band control when the frame renders within the tape's 200 ms
/// floor and a non-red in-flight row past it; `DOWN_500 == 0` holds either way.
#[test]
fn a_training_launch_that_spawns_draws_no_red_row() {
    assert!(
        Path::new(SPAWNABLE).exists(),
        "HARNESS: {SPAWNABLE} exists on macOS"
    );
    let spawned = shot(launched(PathBuf::from(SPAWNABLE)));
    maybe_dump(&spawned, "l0_283");
    let mut k = Clauses::default();
    let clay = down(&spawned, CONTROLS);
    k.check(
        clay >= CANCEL_FLOOR,
        format!("L0 controls-band clay = {clay} >= {CANCEL_FLOOR} (the launched run's Cancel)"),
    );
    let status_down = down(&spawned, STATUS);
    k.check(
        status_down == 0,
        format!("L0 status-bar DOWN_500 = {status_down}, want 0 (no red row)"),
    );
    k.assert("T6 (bug-log #283): a Training launch that spawns draws no red row");
}

/// Prints every frame's band counts and differences from E, plus E's 10-px profile of rows
/// `[H − 340, H)`, which the bands and floors were read from, and L1's `DOWN_500` above the bar
/// (bug-log `#283`: the launch's toast), and writes the six PNGs.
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
    // bug-log #283: the launch frames, after x1, so `frames[0..3]` stay R, X0, X1.
    let dir = tempfile::tempdir().expect("HARNESS: a fresh temporary directory");
    for (name, binary) in [
        ("l0_283", PathBuf::from(SPAWNABLE)),
        ("l1_283", dir.path().join("train_tcn")),
    ] {
        let frame = shot(launched(binary));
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
    eprintln!(
        "l1_283: DOWN_500 above the bar (the launch's Danger toast) = {}",
        down(
            &frames[4].1,
            Band {
                top: 0,
                rows: H - BAR_H
            }
        )
    );
    eprintln!("PNGs: {}", png_path("{e,r,x0,x1,l0_283,l1_283}"));
}
