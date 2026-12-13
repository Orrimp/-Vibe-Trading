//! bug-log `#263` — what a training run's natural exit draws, at the rendered-PIXEL layer
//! (AD-10): a failed run draws a red `Training` row in the status bar, and either exit returns
//! the Train panel to Train (no Cancel). Before `#263` nothing posted `TrainingExited`, so the
//! panel kept Cancel and the row stayed in flight until Cancel was pressed. Since bug-log
//! `#283` it also renders what a training LAUNCH draws: a launch the OS refuses draws a red
//! `Training` row beside the binary's Danger toast (before `#283` the launch's activity ended
//! `Success` and the bar drew nothing), and a launch that spawns draws none. Since bug-log
//! `#285` it also renders what the Train panel's status strip says once a run has ended:
//! "Done" for an exit 0, "Failed: <reason>" in red for an exit 1 or a refused launch, and
//! "Cancelled" for a cancelled run whose exit arrives late (before `#285` every one of them
//! returned the strip to "Idle").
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
//! each relayed message through the production `update`, then the rest of the events. The
//! last run's end (bug-log `#285`) is `LabState`'s private `training_last_outcome`, written
//! only by the production `update` arms and the binary's launch `Err` statement, and NOT
//! cloned: every frame builds its cockpit inside `boot`, and nothing seeds the end.
//!
//! **Frames.** 1600×1200 at scale 1.0, Dark. 1200, not the `#224` 900: the expanded Train
//! panel does not fit a 1600×900 Lab (bug-log `#249`'s note of 2026-12-12). `lab_idle()` is
//! `charts_screen_cockpit`, `Screen::Lab`, `v0.sma` × Binance `BTCUSDT`, Synthetic, the fixed
//! `2024 H1` preset, then `update(TrainingPanelToggled)` (expanded, as the operator's header
//! chip click leaves it).
//! - **E** = `lab_idle()`;
//! - **R** = E holding a `"hold"` child's handle (a run in flight; its stdin and runtime outlive
//!   the screenshot, and the handle drops with the program, which kills the child);
//! - **X0** = `replayed("0")`; **X1** = `replayed("1")`;
//! - **C** (bug-log `#285`) = R's build, then `TrainingCancelPressed` and `TrainingExited` with
//!   code 1 (the exit a child that had already exited relays after a Cancel, `#263`'s
//!   residual), each through the production `update` ([`cancelled_shot`]). It replays no
//!   activity event, so it draws no tape row.
//!
//! **The launch frames (bug-log `#283`).** `launched(binary)` runs the PRODUCTION
//! `spawn_training_run` of `binary` with a real bus (and, on `Ok`, the PRODUCTION
//! `TrainingActivity::hold`), reads the launch's events while the activity is held, then builds
//! the state the binary's `TrainingPressed` leaves inside `program_from_build`: `lab_idle()`
//! holding the run's handle (the `Ok` arm), or the binary's `Err` arm: its first statement,
//! `LabState::training_launch_failed` (bug-log `#285`; pinned there by
//! `activity_tape_training_run.rs` W2), then its Danger toast queued through the production
//! `update` (a copy of its literal, as the wiring sim's); then, for both arms, the press
//! through the production `update`, as the binary sends it after its intercept (bug-log
//! `#285`'s review, R1); then the events as `ActivityEventReceived`, as `ActivityRecipe`
//! delivers them.
//! - **L0** = `launched("/usr/bin/true")` ([`SPAWNABLE`]): the run held, its `[Start]` applied;
//! - **L1** = `launched(<tempdir>/train_tcn)`, a binary that does not exist: no run held, the
//!   Danger toast queued, the launch's `[Start, End(Failed)]` applied. The toast's stripe is
//!   `DOWN_500`, T5's own classifier, and lies above the STATUS band: on HEAD `90d29a0d`'s code
//!   this frame drew the toast and no row, and its STATUS band was E's (0 / 803 / 0, measured).
//!
//! **The bands** (measured by the `#[ignore]` `measure` on 2026-12-12, macOS dev box, HEAD
//! `f5772fd2` plus the `#263` fix; the three `#285` bands on HEAD `bead4855` plus the `#285`
//! fix; ADR-0092's rule after bug-log `#96`: a band is stated with the render it came from).
//! All start at the end of the 180 px sidebar and run to the right edge:
//! - STATUS: the status bar's 24 px content row, rows `[H − 24, H)`;
//! - CONTROLS: rows `[914, 998)`, the Train panel's header chip (`ACCENT` rows 926..934), its
//!   status strip (R differs on rows 950..961) and its button row (968..992; R's Cancel border
//!   is clay on row 969);
//! - HEADER `[914, 944)`, STRIP `[944, 966)` and BUTTONS `[966, 998)` (bug-log `#285`): the
//!   header chip, the status strip and the button row, which partition CONTROLS (T4 checks it
//!   at run time, so a band probe still compiles). In the one-pixel rows `[940, 1000)`, X1, L1
//!   and C differ from E on rows 950..961 only;
//! - LOG: rows `[998, 1160)`, the empty-log hint (from row 1001) down past the panel's last row.
//!
//! `DOWN_500`, `ACCENT` and (bug-log `#285`) `FG_2` are the Dark tokens within ±24 per channel
//! ("clay" is the same `DOWN_500` classifier: the Cancel button's Dark `DOWN_400`, DD8E70, lies
//! within 20 of `DOWN_500`, C97B5E, on every channel); foreground is integer luma
//! `(2r + 5g + b) / 8 > 70`. On the strip's background no blend of `FG_2` or `FG_3` reaches
//! `DOWN_500`, none of `FG_2`, `FG_3` or `DOWN_500` reaches `ACCENT`, and none of `FG_3`,
//! `DOWN_500` or `ACCENT` reaches `FG_2` (REASONED from the tokens; E's and R's strip `FG_2`
//! is 0, measured), so a count of 0 in those tokens is sound for the strips that draw none.
//!
//! **Measured** (the floors are fixed literals derived from these counts, never recomputed;
//! "diff" = pixels that differ from E's in that band). On the `#263` / `#283` tree:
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
//! **On the `#285` tree** (2026-12-12, HEAD `bead4855` plus the `#285` fix, three runs alike;
//! STATUS, CONTROLS' `ACCENT` and LOG as above; C's STATUS and LOG are E's). The strip's ended
//! states move CONTROLS' diff of X0, X1 and L1 off 0 (182, 852 and 1970; C's is 318), its clay
//! count of X1 and L1 to the strip's red (78 and 164), and L1's `DOWN_500` above the bar to
//! 1954 (1790 plus the strip's 164):
//!
//! | frame | HEADER `ACCENT` / diff | STRIP fg / `ACCENT` / `DOWN_500` / `FG_2` / diff | BUTTONS clay / `ACCENT` / diff |
//! |---|---|---|---|
//! | E | 61 / — | 53 / 0 / 0 / 0 / — ("Idle", `FG_3`) | 0 / 1097 / — |
//! | R | 61 / 0 | 134 / 33 / 0 / 0 / 267 ("Training…") | 100 / 1097 / 1479 (Cancel) |
//! | X0 | 61 / 0 | 84 / 0 / 0 / 22 / 182 ("Done") | 0 / 1097 / 0 |
//! | X1 | 61 / 0 | 416 / 0 / 78 / 0 / 852 ("Failed: train_tcn exited with code 1") | 0 / 1097 / 0 |
//! | L0 | 61 / 0 | 134 / 33 / 0 / 0 / 267 (R's) | 100 / 1097 / 1479 (R's) |
//! | L1 | 61 / 0 | 987 / 0 / 164 / 0 / 1970 ("Failed: train_tcn failed to launch: …") | 0 / 1097 / 0 |
//! | C | 61 / 0 | 137 / 0 / 0 / 0 / 318 ("Cancelled") | 0 / 1097 / 0 |
//!
//! Between frames: C's strip differs from X0's by 305 px, X1's from L1's by 1736. Every
//! frame's button row holds 13 pixels in `FG_2`'s window; no clause reads BUTTONS' `FG_2`.
//!
//! **Clock.** X1's red row is stamped by `ActivityTape::apply`'s own clock read at `boot`, and
//! its elapsed label is wall-clock, so it is only counted; so is L1's (`#283`), beside the
//! launch's toast, which draws no time. L0's in-flight row may be drawn past the 200 ms floor,
//! and only its `DOWN_500` count (0) is read. No byte comparison involves L0, and none
//! involves a band that holds a row. The byte comparisons cover X0's EMPTY status bar (a
//! `Success` row is dropped at once) and, since bug-log `#285`, the HEADER and BUTTONS bands
//! of X0, X1, C and L1 against E's, which draw no time; STRIP pairs are counted, never
//! byte-equal (`widgets/activity_tape.rs`'s CLOCK-OK block names this file; it is a
//! `NAMED_FILES` entry of `scripts/check_no_clocks_in_ui_tests.sh` and calls no clock itself).
//!
//! ## Tests
//!
//! | test | what it pins |
//! |---|---|
//! | `a_failed_training_run_draws_a_red_row_and_returns_the_panel_to_train` (T1, X1) | STATUS `DOWN_500` ≥ [`TRAIN_DOWN_FLOOR`]; HEADER and BUTTONS byte-identical to E's (was CONTROLS before `#285`), BUTTONS clay 0; STRIP `DOWN_500` ≥ [`STRIP_FAILED_FLOOR`] ("Failed: …" in red) and `ACCENT` 0 (not "Training…"; `#285`); LOG differs from E's by ≥ [`LOG_DIFF_FLOOR`] (the run's relayed lines reached the frame) |
//! | `a_successful_training_run_draws_no_row_and_returns_the_panel_to_train` (T2, X0; T1's twin, only the code differs) | STATUS byte-identical to E's, `DOWN_500` 0; HEADER and BUTTONS as T1; STRIP differs from E's by ≥ [`STRIP_DONE_DIFF_FLOOR`] ("Done", not "Idle"), `FG_2` ≥ [`STRIP_DONE_FG2_FLOOR`], `DOWN_500` 0 and `ACCENT` 0 (`#285`); LOG as T1 |
//! | `a_held_training_run_draws_cancel` (T3, R) | the populated NEGATIVE CONTROL for the panel: CONTROLS differs from E's by ≥ [`CONTROLS_DIFF_FLOOR`] and its clay ≥ [`CANCEL_FLOOR`]: the band and the classifier see Cancel, and an unreplayed X frame (which starts from a held handle) equals R, not E. Since `#285`: BUTTONS clay ≥ [`CANCEL_FLOOR`] (the button-row identity of T1, T2, T7 and T8 is not vacuous against an unreplayed frame) and STRIP `ACCENT` ≥ [`STRIP_RUNNING_ACCENT_FLOOR`] (the positive side of every ended strip's `ACCENT` 0) |
//! | `a_training_launch_that_cannot_spawn_draws_a_red_row` (T5, L1; `#283`) | STATUS `DOWN_500` ≥ [`LAUNCH_DOWN_FLOOR`]: the red row, with the production toast present (on HEAD's code this frame counts 0) |
//! | `a_training_launch_that_spawns_draws_no_red_row` (T6, L0; T5's twin, only the binary differs) | CONTROLS clay ≥ [`CANCEL_FLOOR`] (the launched run is held: the populated half); STATUS `DOWN_500` 0. That STATUS is an empty-band control when the frame renders within 200 ms of `boot` (the in-flight row is hidden by the floor) and a non-red in-flight row past it (`ACCENT` / `FG_3`, far from `DOWN_500`); `DOWN_500 == 0` holds either way and is falsified only by T283-P5 |
//! | `the_bands_hold_the_bar_and_the_train_panel` (T4, E; `#188`) | STATUS fg ≥ [`CHROME_FLOOR`] and `DOWN_500` 0; CONTROLS `ACCENT` ≥ [`TRAIN_ACCENT_FLOOR`] (the Train button), clay 0; LOG fg ≥ [`LOG_FG_FLOOR`] (the empty-log hint). Since `#285`, E being the Idle NEGATIVE CONTROL: HEADER, STRIP and BUTTONS partition CONTROLS; HEADER `ACCENT` ≥ [`HEADER_ACCENT_FLOOR`]; STRIP fg ≥ [`STRIP_FG_FLOOR`] ("Idle" is in the band) and `DOWN_500`, `ACCENT` and `FG_2` 0 (the negative sides of T1's, T3's and T2's strip clauses); BUTTONS `ACCENT` ≥ [`BUTTONS_ACCENT_FLOOR`] (the Train button), clay 0 |
//! | `a_cancelled_training_run_draws_cancelled_and_returns_the_panel_to_train` (T7, C; `#285`) | STRIP differs from E's and from X0's by ≥ [`STRIP_CANCELLED_DIFF_FLOOR`] (neither "Idle" nor "Done"); STRIP `DOWN_500` 0 (the late exit did not make it Failed), `ACCENT` 0 and `FG_2` 0 (not Done's colour); HEADER and BUTTONS byte-identical to E's |
//! | `a_failed_run_and_a_failed_launch_draw_their_own_reasons` (T8, X1 against L1, only the run's end differs; `#285`) | L1 STRIP `DOWN_500` ≥ [`STRIP_FAILED_FLOOR`] and `ACCENT` 0; X1's and L1's STRIPs differ by ≥ [`STRIP_REASON_DIFF_FLOOR`] (each draws its own reason, `#161`); L1 HEADER and BUTTONS byte-identical to E's (the 85-character launch reason neither wraps nor moves the buttons). L1 is drawn after the press reached `update`'s `TrainingPressed` arm, so a clear of the last end there reds T8 (`#285`'s review, R1) |
//! | `measure` (`#[ignore]`) | prints the counts above, E's 10-px profile of rows `[H − 340, H)`, the one-pixel rows of the panel's top and (`#285`) every frame's HEADER, STRIP and BUTTONS counts, the strip differences C vs X0 and X1 vs L1, and the one-pixel rows `[940, 1000)` of X1, L1 and C against E; writes the PNGs |
//!
//! **Residuals, recorded.** X0's STATUS clause alone would pass on an unreplayed frame; its
//! BUTTONS clause cannot (an unreplayed X frame keeps Cancel, T3), and its LOG clause proves
//! the replay. The in-flight symptom (a row that stays in flight and counts) has no pixel pin:
//! `activity_tape::view` reads `Instant::now()` for its 200 ms render floor, so a row younger
//! than that at the screenshot is hidden; it is pinned at the event layer
//! (`activity_tape_training_run.rs` E1/E2). T2's STATUS clause under a probe that leaves the
//! row in flight is therefore timing-dependent. Not pinned at the pixel layer (bug-log
//! `#285`, recorded): "a held run beats an earlier end" (no frame holds a second run; the lib's
//! U1 and `activity_tape_training_run.rs` S4 pin it); the exact reason text (U3 and L3 pin
//! it); Done's exact token beyond "`FG_2`-window pixels present, not red, not `ACCENT`" (an
//! `FG_1` strip's anti-aliased edges also land in `FG_2`'s window, REASONED); Cancelled's
//! exact token beyond "not `DOWN_500`, not `ACCENT`, not `FG_2`"; Failed's exact token beyond
//! "red": [`down`] counts within ±24 of `DOWN_500`, a window that also takes `DOWN_400` (its
//! doc), so "Failed in `DOWN_500`" is pinned as a red of either (`#285`'s review, R3).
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
//! Since bug-log `#285` (2026-12-12, under `#285`'s run (i); each observed as declared and
//! restored byte-identical; described, not quoted, so each OLD stays once in this file):
//!
//! | probe | one edit | red here |
//! |---|---|---|
//! | T285-H1 | the STRIP band moved onto the button row's top | T4 (E's strip `ACCENT` 889 and `FG_2` 13, the partition), T1, T2, T7, T8; T3 GREEN (R's strip still holds `ACCENT`) |
//! | T285-H2 | the C frame's Cancel message deleted | T7 only (C's strip `DOWN_500` 78: the exit is then the run's first end) |
//! | T285-H3 | `launched`'s `Err` branch skips the binary's first statement | T8 only (L1's strip `DOWN_500` 0, and X1's and L1's strips differ by 852 < 868); T5 GREEN |
//! | T285-H4 | the BUTTONS band moved onto the strip's top | T1, T2, T7, T8 (their button-row identity: the strip's text is then inside), T4 (E's `ACCENT` 356 < 548, the partition); T3 GREEN (R's clay there is 52 by the design's count, ≥ 50) |
//! | T285-H7 | the HEADER band given zero rows | T4 only (E's header `ACCENT` 0, the partition); T1, T2, T7, T8 GREEN (two empty bands are equal, which is why T4's clause exists) |
//!
//! Re-run under `#285` (2026-12-12): T263-H3 now reds T1 at STATUS, STRIP (`DOWN_500` 0,
//! `ACCENT` 33), BUTTONS (Cancel: 1479 px, clay 100) and LOG, and T2 at STRIP (`FG_2` 0,
//! `ACCENT` 33), BUTTONS and LOG. T263-H4 (CONTROLS → LOG) no longer reds T1 or T2, which read
//! HEADER, STRIP and BUTTONS, each its own constant; it still reds T3, T4 (CONTROLS `ACCENT` and
//! the partition) and T6. The production probes' red sets for this file are in
//! `activity_tape_training_run.rs`'s `#285` table; its T285-R1 (a clear of the last end in
//! `update`'s `TrainingPressed` arm) reds T8 here, through the press `launched` sends.
//!
//! ## macOS + `live` gate (ADR-0057 § D2)
//!
//! Real-renderer pixel assertions are macOS-canonical, and the stub run needs `live`; so does
//! the launch, and L0's `/usr/bin/true` is a macOS path. `scripts/ci_test_target_counts.py`
//! declares this target at 10 on macOS (T1-T8, `measure` and the included
//! `training_stub::training_stub_child`, both `#[ignore]`d and listed; 8 before bug-log `#285`)
//! and 0 on Windows.
//!
//! PNGs (from `measure`, or from any test with `UI_DUMP_PNG` set), in `$UI_DUMP_DIR` (default
//! `/tmp`): `training_exit_263_{e,r,x0,x1,l0_283,l1_283,c_285}.png`.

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
use training_stub::{STUB_LABEL, StubRun, drain_messages, exit_with, spawn_stub};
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
/// The Train panel's header chip, rows `[914, 944)` (bug-log `#285`): `ACCENT` rows 926..934.
const HEADER_ROWS: u32 = 30;
/// The Train panel's status strip, rows `[944, 966)`: its text's rows 950..961 (bug-log `#285`;
/// measured, module doc).
const STRIP_TOP: u32 = 944;
const STRIP_ROWS: u32 = 22;
/// The Train panel's button row, rows `[966, 998)`: the buttons' rows 968..992 (R's Cancel
/// border is clay on row 969).
const BUTTONS_TOP: u32 = 966;
const BUTTONS_ROWS: u32 = 32;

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

/// T4 (bug-log `#285`): E's status-strip foreground floor ("Idle"): 53 measured, halved.
const STRIP_FG_FLOOR: u64 = 26;
/// T3 (bug-log `#285`): R's status-strip `ACCENT` floor ("Training…"): 33 measured, halved.
const STRIP_RUNNING_ACCENT_FLOOR: u64 = 16;
/// T4 (bug-log `#285`): E's button-row `ACCENT` floor (the Train button): 1097 measured, halved.
const BUTTONS_ACCENT_FLOOR: u64 = 548;
/// T4 (bug-log `#285`): E's header `ACCENT` floor (the header chip): 61 measured, halved.
const HEADER_ACCENT_FLOOR: u64 = 30;
/// T1, T8 (bug-log `#285`): a failed run's and a refused launch's status-strip `DOWN_500`
/// floor ("Failed: <reason>" in red): the smaller of X1's (78) and L1's (164), halved.
const STRIP_FAILED_FLOOR: u64 = 39;
/// T2 (bug-log `#285`): X0's status-strip `FG_2` floor ("Done"): 22 measured, halved.
const STRIP_DONE_FG2_FLOOR: u64 = 11;
/// T2 (bug-log `#285`): X0's status strip differs from E's by at least this ("Done", not
/// "Idle"): 182 measured, halved.
const STRIP_DONE_DIFF_FLOOR: u64 = 91;
/// T7 (bug-log `#285`): C's status strip differs from E's and from X0's by at least this
/// ("Cancelled", neither "Idle" nor "Done"): the smaller of the two (318, 305), halved.
const STRIP_CANCELLED_DIFF_FLOOR: u64 = 152;
/// T8 (bug-log `#285`): X1's and L1's status strips differ by at least this (each draws its own
/// reason): 1736 measured, halved.
const STRIP_REASON_DIFF_FLOOR: u64 = 868;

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
#[rustfmt::skip]
const HEADER: Band = Band { top: CONTROLS_TOP, rows: HEADER_ROWS };
#[rustfmt::skip]
const STRIP: Band = Band { top: STRIP_TOP, rows: STRIP_ROWS };
#[rustfmt::skip]
const BUTTONS: Band = Band { top: BUTTONS_TOP, rows: BUTTONS_ROWS };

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
/// press through the production `update`, as the binary sends it after its intercept (bug-log
/// `#285`'s review, R1: that arm must leave a refused launch's end); then the launch's events
/// as `ActivityEventReceived`, as `ActivityRecipe` delivers them later.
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
            // The binary's `Err` arm, its first statement (bug-log `#285`, pinned there by
            // `activity_tape_training_run.rs` W2), then its toast.
            cockpit.lab_state.training_launch_failed(e);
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
        // The binary's `update_and_dispatch_explain` of the press, after the intercept.
        update(&mut cockpit, Message::TrainingPressed);
        for applied in events.iter().cloned() {
            update(&mut cockpit, Message::ActivityEventReceived(applied));
        }
        cockpit
    }
}

/// A held frame (R's build) followed by `msgs` through the production `update` (bug-log `#285`).
/// The child's stdin and the runtime outlive the screenshot.
fn held_shot_then(msgs: Vec<Message>) -> Vec<u8> {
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
        for m in &msgs {
            update(&mut cockpit, m.clone());
        }
        cockpit
    });
    drop(stdin);
    drop(rx);
    drop(rt);
    frame
}

/// Frame R: [`held_shot_then`] with no message: the idle Lab holding a `"hold"` child's handle
/// (a run in flight); the handle drops with the program.
fn held_shot() -> Vec<u8> {
    held_shot_then(Vec::new())
}

/// Frame C (bug-log `#285`): a held run cancelled, then the exit a child that had already
/// exited relays after the Cancel.
fn cancelled_shot() -> Vec<u8> {
    held_shot_then(vec![
        Message::TrainingCancelPressed,
        Message::TrainingExited(exit_with(1)),
    ])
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

/// `FG_2` (Dark B7BFCB), ±24 (bug-log `#285`: the strip's "Done").
fn fg2(rgba: &[u8], band: Band) -> u64 {
    count(rgba, band, ui::theme::color::FG_2)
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

/// The band's byte identity to E's, as a clause.
fn same_as(k: &mut Clauses, frame: &[u8], e: &[u8], band: Band, what: &str) {
    let d = differing(frame, e, band);
    k.check(
        d == 0,
        format!("{what} byte-identical to E's: {d} px differ, want 0"),
    );
}

/// T1 — a run that exits 1 draws a red `Training` row in the status bar, returns the Train
/// panel's header chip and button row to E's (no Cancel), draws "Failed: <reason>" in red in
/// its status strip (bug-log `#285`), and its relayed lines reach the log.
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
    same_as(&mut k, &x1, &e, HEADER, "X1 header chip");
    same_as(&mut k, &x1, &e, BUTTONS, "X1 button row");
    let clay = down(&x1, BUTTONS);
    k.check(
        clay == 0,
        format!("X1 button-row clay = {clay}, want 0 (no Cancel)"),
    );
    let strip_down = down(&x1, STRIP);
    k.check(
        strip_down >= STRIP_FAILED_FLOOR,
        format!(
            "X1 status-strip DOWN_500 = {strip_down} >= {STRIP_FAILED_FLOOR} (\"Failed: …\" in \
             red, bug-log #285)"
        ),
    );
    let strip_accent = accent(&x1, STRIP);
    k.check(
        strip_accent == 0,
        format!("X1 status-strip ACCENT = {strip_accent}, want 0 (not \"Training…\")"),
    );
    let log_diff = differing(&x1, &e, LOG);
    k.check(
        log_diff >= LOG_DIFF_FLOOR,
        format!("X1 log band differs from E's by {log_diff} >= {LOG_DIFF_FLOOR} (the run's lines)"),
    );
    k.assert(
        "T1 (bug-log #263, #285): a failed training run draws a red row, says Failed in red and \
         returns the panel to Train",
    );
}

/// T2 — T1's twin, only the code differs: a run that exits 0 draws no row (the status bar is
/// E's), returns the panel to Train, and its status strip says "Done" in `FG_2` (bug-log
/// `#285`), neither red nor "Training…".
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
    same_as(&mut k, &x0, &e, HEADER, "X0 header chip");
    same_as(&mut k, &x0, &e, BUTTONS, "X0 button row");
    let clay = down(&x0, BUTTONS);
    k.check(
        clay == 0,
        format!("X0 button-row clay = {clay}, want 0 (no Cancel)"),
    );
    let strip_diff = differing(&x0, &e, STRIP);
    k.check(
        strip_diff >= STRIP_DONE_DIFF_FLOOR,
        format!(
            "X0 status strip differs from E's by {strip_diff} >= {STRIP_DONE_DIFF_FLOOR} \
             (\"Done\", not \"Idle\", bug-log #285)"
        ),
    );
    let strip_fg2 = fg2(&x0, STRIP);
    k.check(
        strip_fg2 >= STRIP_DONE_FG2_FLOOR,
        format!("X0 status-strip FG_2 = {strip_fg2} >= {STRIP_DONE_FG2_FLOOR} (Done is FG_2)"),
    );
    let strip_down = down(&x0, STRIP);
    k.check(
        strip_down == 0,
        format!("X0 status-strip DOWN_500 = {strip_down}, want 0 (Done is not red)"),
    );
    let strip_accent = accent(&x0, STRIP);
    k.check(
        strip_accent == 0,
        format!("X0 status-strip ACCENT = {strip_accent}, want 0 (not \"Training…\")"),
    );
    let log_diff = differing(&x0, &e, LOG);
    k.check(
        log_diff >= LOG_DIFF_FLOOR,
        format!("X0 log band differs from E's by {log_diff} >= {LOG_DIFF_FLOOR} (the run's lines)"),
    );
    k.assert(
        "T2 (bug-log #263, #285): a successful training run draws no row, says Done and returns \
         the panel to Train",
    );
}

/// T3 — the populated NEGATIVE CONTROL for the panel: a held run draws Cancel, so the controls
/// band and the clay classifier do see it (and an unreplayed X frame, which starts from a held
/// handle, would equal R, not E). Since bug-log `#285` the button row alone sees Cancel (so
/// the button-row identity of T1, T2, T7 and T8 is not vacuous against an unreplayed frame),
/// and the status strip says "Training…" in `ACCENT` (the positive side of every ended
/// frame's `ACCENT == 0`).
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
    let buttons_clay = down(&r, BUTTONS);
    k.check(
        buttons_clay >= CANCEL_FLOOR,
        format!("R button-row clay = {buttons_clay} >= {CANCEL_FLOOR} (the Cancel button)"),
    );
    let strip_accent = accent(&r, STRIP);
    k.check(
        strip_accent >= STRIP_RUNNING_ACCENT_FLOOR,
        format!(
            "R status-strip ACCENT = {strip_accent} >= {STRIP_RUNNING_ACCENT_FLOOR} \
             (\"Training…\")"
        ),
    );
    k.assert("T3 (bug-log #263, #285): a held training run draws Cancel and says Training");
}

/// T4 (`#188`) — the bands hold what the other tests read: E's status bar holds its chrome
/// and no red, its controls band the Train button and no clay, its log band the empty-log hint.
/// Since bug-log `#285`: the header chip, the status strip and the button row partition the
/// controls band (checked at run time, so a band probe still compiles); E's header holds the
/// chip, its strip "Idle" with no red, `ACCENT` or `FG_2` (the negative sides of T1's, T3's
/// and T2's strip clauses), its button row the Train button and no clay.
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
    let partition = HEADER.top == CONTROLS.top
        && STRIP.top == HEADER.top + HEADER.rows
        && BUTTONS.top == STRIP.top + STRIP.rows
        && BUTTONS.top + BUTTONS.rows == CONTROLS.top + CONTROLS.rows;
    k.check(
        partition,
        format!(
            "HEADER {HEADER:?}, STRIP {STRIP:?} and BUTTONS {BUTTONS:?} partition CONTROLS \
             {CONTROLS:?}"
        ),
    );
    let header = accent(&e, HEADER);
    k.check(
        header >= HEADER_ACCENT_FLOOR,
        format!("E header ACCENT = {header} >= {HEADER_ACCENT_FLOOR} (the header chip)"),
    );
    let strip_fg = foreground(&e, STRIP);
    k.check(
        strip_fg >= STRIP_FG_FLOOR,
        format!("E status-strip foreground = {strip_fg} >= {STRIP_FG_FLOOR} (\"Idle\")"),
    );
    for (name, n) in [
        ("DOWN_500", down(&e, STRIP)),
        ("ACCENT", accent(&e, STRIP)),
        ("FG_2", fg2(&e, STRIP)),
    ] {
        k.check(n == 0, format!("E status-strip {name} = {n}, want 0"));
    }
    let buttons = accent(&e, BUTTONS);
    k.check(
        buttons >= BUTTONS_ACCENT_FLOOR,
        format!("E button-row ACCENT = {buttons} >= {BUTTONS_ACCENT_FLOOR} (the Train button)"),
    );
    let buttons_clay = down(&e, BUTTONS);
    k.check(
        buttons_clay == 0,
        format!("E button-row clay = {buttons_clay}, want 0"),
    );
    k.assert("T4 (bug-log #263, #285): the bands hold the status bar and the Train panel");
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

/// T7 (bug-log `#285`) — a held run cancelled, then a late exit (bug-log `#263`'s residual),
/// draws "Cancelled" in its status strip: neither "Idle" (E) nor "Done" (X0), not red (the
/// late exit did not make it Failed), not `ACCENT` ("Training…") and not `FG_2` (Done's
/// colour); the header chip and the button row are E's (frame C).
#[test]
fn a_cancelled_training_run_draws_cancelled_and_returns_the_panel_to_train() {
    let e = shot(lab_idle);
    let x0 = shot(replayed("0"));
    let c = cancelled_shot();
    maybe_dump(&c, "c_285");
    let mut k = Clauses::default();
    for (other, name) in [(&e, "E"), (&x0, "X0")] {
        let d = differing(&c, other, STRIP);
        k.check(
            d >= STRIP_CANCELLED_DIFF_FLOOR,
            format!("C status strip differs from {name}'s by {d} >= {STRIP_CANCELLED_DIFF_FLOOR}"),
        );
    }
    for (name, n) in [
        ("DOWN_500", down(&c, STRIP)),
        ("ACCENT", accent(&c, STRIP)),
        ("FG_2", fg2(&c, STRIP)),
    ] {
        k.check(n == 0, format!("C status-strip {name} = {n}, want 0"));
    }
    same_as(&mut k, &c, &e, HEADER, "C header chip");
    same_as(&mut k, &c, &e, BUTTONS, "C button row");
    k.assert(
        "T7 (bug-log #285): a cancelled training run draws Cancelled and returns the panel to \
         Train",
    );
}

/// T8 (bug-log `#285`; X1 against L1, only the run's end differs) — a failed run and a refused
/// launch each draw their own reason in red in the status strip, and the launch's long reason
/// moves neither the header chip nor the button row.
#[test]
fn a_failed_run_and_a_failed_launch_draw_their_own_reasons() {
    let dir = tempfile::tempdir().expect("HARNESS: a fresh temporary directory");
    let missing = dir.path().join("train_tcn");
    assert!(
        !missing.exists(),
        "HARNESS: {} must not exist",
        missing.display()
    );
    let e = shot(lab_idle);
    let x1 = shot(replayed("1"));
    let l1 = shot(launched(missing));
    let mut k = Clauses::default();
    let strip_down = down(&l1, STRIP);
    k.check(
        strip_down >= STRIP_FAILED_FLOOR,
        format!(
            "L1 status-strip DOWN_500 = {strip_down} >= {STRIP_FAILED_FLOOR} (\"Failed: …\" in \
             red)"
        ),
    );
    let strip_accent = accent(&l1, STRIP);
    k.check(
        strip_accent == 0,
        format!("L1 status-strip ACCENT = {strip_accent}, want 0 (not \"Training…\")"),
    );
    let reasons = differing(&x1, &l1, STRIP);
    k.check(
        reasons >= STRIP_REASON_DIFF_FLOOR,
        format!(
            "X1's and L1's status strips differ by {reasons} >= {STRIP_REASON_DIFF_FLOOR} (each \
             draws its own reason)"
        ),
    );
    same_as(&mut k, &l1, &e, HEADER, "L1 header chip");
    same_as(&mut k, &l1, &e, BUTTONS, "L1 button row");
    k.assert(
        "T8 (bug-log #285): a failed run and a failed launch draw their own reasons, the header \
         and button row unmoved",
    );
}

/// Prints every frame's band counts and differences from E, plus E's 10-px profile of rows
/// `[H − 340, H)`, which the bands and floors were read from, and L1's `DOWN_500` above the bar
/// (bug-log `#283`: the launch's toast); since bug-log `#285`, every frame's header, strip and
/// button-row counts, the strip differences C vs X0 and X1 vs L1, and the one-pixel rows
/// `[940, 1000)` of X1, L1 and C against E; and writes the seven PNGs.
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
    // bug-log #285: frame C, after L1, so `frames[4]` stays L1.
    let c = cancelled_shot();
    dump_png(&c, "c_285");
    frames.push(("c_285", c));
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
    // bug-log #285: the header, strip and button-row counts of E and of every frame.
    let mut all = vec![("e", e.clone())];
    all.extend(frames.iter().cloned());
    for (name, f) in &all {
        for (band_name, band) in [("header", HEADER), ("strip", STRIP), ("buttons", BUTTONS)] {
            eprintln!(
                "  {name} {band_name}: down={} accent={} fg2={} fg={} diff={}",
                down(f, band),
                accent(f, band),
                fg2(f, band),
                foreground(f, band),
                differing(f, &e, band),
            );
        }
    }
    eprintln!(
        "  strip diff: c_285 vs x0 = {}, x1 vs l1_283 = {}",
        differing(&frames[5].1, &frames[1].1, STRIP),
        differing(&frames[2].1, &frames[4].1, STRIP),
    );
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
    // bug-log #285: the one-pixel rows [940, 1000) of X1, L1 and C against E, to confirm no
    // row outside the strip [944, 966) differs in the panel's top.
    for y in 940..1000 {
        let band = Band { top: y, rows: 1 };
        let (x1d, l1d, cd) = (
            differing(&frames[2].1, &e, band),
            differing(&frames[4].1, &e, band),
            differing(&frames[5].1, &e, band),
        );
        if x1d + l1d + cd > 0 {
            eprintln!("  row {y:>4} | x1 diff={x1d:<5} l1_283 diff={l1d:<5} c_285 diff={cd:<5}");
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
    eprintln!("PNGs: {}", png_path("{e,r,x0,x1,l0_283,l1_283,c_285}"));
}
