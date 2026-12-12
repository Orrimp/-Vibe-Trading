//! bug-log `#298` — a toast card is as tall as its message, at the rendered-PIXEL layer
//! (AD-10). ADR-0046's render policy is "stacked vertical Lumen cards in the bottom-right
//! corner, above the 24 px activity tape". Until `#298` no card met it: each card's 4 px
//! severity stripe is `Length::Fill` high, iced 0.14's `Row::push` gives the row each child's
//! `Fill` (`Length::enclose`), and `Container::new` and `Column::push` carry it up, so the card,
//! and the tray's column, took the window's height. A toast drew as a 320 px panel from the
//! top of the window to the status bar, its message centred, and stacked toasts split that
//! height. The fix: `toast_tray`'s card row is `height(Length::Shrink)`.
//!
//! ## What this file drives
//!
//! The PRODUCTION `update`, `shell::view` and `toast_tray::view`, built inside
//! `test_support::program_from_build` (the `#215` clone trap). Every producer fills the one
//! queue (`state.rs`'s `enqueue_toast`); this file fills it through
//! `Message::ShowToastWithSeverity`, which the binary's failed Training launch sends.
//!
//! **No clock.** The frames hold no activity row. `ToastEntry::created_at` is stamped by
//! `enqueue_toast` and never drawn, and `program_from_build` registers no subscription, so no
//! `ToastTick` reaches the frame and no toast expires before the screenshot. This file reads
//! no clock and is not a `NAMED_FILES` entry of `scripts/check_no_clocks_in_ui_tests.sh`.
//!
//! **Frames.** 1600×1200 at scale 1.0, Dark: the Lab with its Train panel expanded
//! (`training_exit_render.rs`'s `lab_idle()`: `charts_screen_cockpit`, `Screen::Lab`, `v0.sma`
//! × Binance `BTCUSDT`, Synthetic, the fixed `2024 H1` preset, then
//! `update(TrainingPanelToggled)`), the screen whose Train button raises the failed-launch
//! toast; 1200 rows because the expanded panel does not fit 900 (bug-log `#249`). Then the
//! toasts, oldest first:
//! - **N** = no toast (the negative control);
//! - **F** = the binary's failed-launch Danger toast, its PRODUCTION text (a copy of the
//!   binary's inline literal, as `training_exit_render`'s L1 and
//!   `cockpit_training_pressed_wiring` copy it; when bug-log `#288` moves the prefix into
//!   `crate::strings`, this copy should follow): two lines at this card width;
//! - **O** = a STAND-IN no producer sends, the failed-launch prefix alone: one line, so O
//!   differs from F only in its line count (no production toast fits on one line);
//! - **W** = the Lab compare cap's PRODUCTION Warning (`strings::LAB_COMPARE_CAP_HIT`, the text
//!   `state.rs`'s `LabToggleCompare` arm enqueues; two lines), then F's toast. Enqueued, not
//!   triggered: driving `LabToggleCompare` to the cap needs four seeded compare chips, which
//!   redraw the Lab, so W would differ from F outside the card.
//!
//! **The corner** (derived from the tray's constants, not measured off the subject, `#161`).
//! A card's right edge is W − 12 (`TOAST_TRAY_RIGHT_OFFSET_PX`) = [`CARD_RIGHT`], its left
//! edge 320 (`TOAST_CARD_WIDTH_PX`) before that = [`CARD_LEFT`], and the newest card's bottom
//! H − 28 (`TOAST_TRAY_BOTTOM_OFFSET_PX`) = [`CARD_BOTTOM`], 4 px above the status bar. A card
//! is its lines of BODY text (13 px × iced's default `LineHeight::Relative(1.3)` = 16.9 px a
//! line) plus 8 px (`CARD_MSG_PADDING`) above and below: one line 32.9 px, two 49.8 px, two
//! two-line cards and the 4 px `CARD_COLUMN_SPACING` 103.6 px. The ranges allow −2 / +3 rows.
//!
//! **Classifiers.** A token matches when all three channels lie within ±24 of its Dark value;
//! every stripe token is farther than that from Dark `CANVAS` (131820) on R (`DOWN_500` 182,
//! `UP_500` 91, `INFO_400` 113). Foreground is integer luma `(2r + 5g + b) / 8 > 70`, as in
//! `training_exit_render`. `diff_box` bounds every pixel at which two frames differ, over the
//! WHOLE frame. A stripe run is the rows of `[CORNER_TOP, CARD_BOTTOM]` at [`STRIPE_X`] (inside
//! the 4 px stripe) that match a token, `None` unless they form one unbroken run. Row
//! differences are `i64`, so a reversed order fails a clause instead of underflowing.
//!
//! **The box corollary** (not a separate pin). `diff_box` bounds every difference, so a card
//! box within 1 px of the corner's x edges and bottom, and only a card's height tall, means
//! every pixel outside it, every row above the card included, is byte-identical to N. T4 makes
//! that sound: N's corner is bare canvas, so every card pixel differs from N and the box is the
//! card's; and the region above the corner holds the Lab's KPI strip, chart, position and volume strips,
//! so the comparison is of content, not empty canvas.
//!
//! **Measured** (2026-12-12, macOS dev box, HEAD `b2d2f38f`, by the `#[ignore]` `measure`;
//! ADR-0092: a measurement is stated with its render). "Before" is this file on HEAD's
//! `toast_tray.rs` (Step 0), "after" the fix. A stripe run is read in the corner band
//! `[CORNER_TOP, CARD_BOTTOM]`; the whole column, rows `[0, H − 24)`, is in brackets.
//!
//! | frame | before: diff box (rows) · stripe runs | after: diff box (rows) · stripe runs |
//! |---|---|---|
//! | N | none · none; `not_canvas(CORNER)` 0, `foreground(ABOVE_CORNER)` 2246 | the same |
//! | F | `[1268, 1588) × [0, 1172)` (1172) · `DOWN_500` `[972, 1172)` (`[0, 1172)`) | `[1268, 1588) × [1122, 1172)` (50) · `DOWN_500` `[1123, 1172)` |
//! | O | `[1268, 1588) × [0, 1172)` (1172) · `DOWN_500` `[972, 1172)` (`[0, 1172)`) | `[1268, 1588) × [1139, 1172)` (33) · `DOWN_500` `[1139, 1172)` |
//! | W | `[1268, 1588) × [0, 1172)` (1172) · `DOWN_500` `[972, 1172)`, `INFO_400` none (`INFO_400` `[0, 584)`, `DOWN_500` `[588, 1172)`: two 584-row cards) | `[1268, 1588) × [1068, 1172)` (104) · `INFO_400` `[1069, 1118)`, `DOWN_500` `[1123, 1172)` (gap 5) |
//! | IS | `[1268, 1588) × [0, 1172)` (1172) · `UP_500` `[972, 1172)` | `[1268, 1588) × [1102, 1172)` (70) · `FG_2` `[1103, 1135)`, `UP_500` `[1139, 1172)` |
//!
//! A card's top row is partly covered (F's 49.8 px card starts at row 1122.2), so its stripe
//! run can start one row below the box: the clauses allow 1. [`POPULATED_FG_FLOOR`] is N's
//! 2246, halved. `measure`'s fifth frame IS holds an Info toast (`Message::ShowToast`, O's text)
//! above a Success toast (`PLAN_EXPORT_TOAST_SAVED_FMT`), so the two remaining severities can
//! be read; they are not asserted.
//!
//! ## Tests
//!
//! | test | what it pins |
//! |---|---|
//! | `the_failed_launch_toast_draws_a_card_only_in_the_bottom_right_corner` (T1, F vs N) | the card box: F differs from N, the box's x edges within 1 of [`CARD_LEFT`] / [`CARD_RIGHT`], its bottom within 1 of [`CARD_BOTTOM`], its rows in [`TWO_LINE_ROWS`]; the `DOWN_500` stripe spans the box; no `INFO_400` run (the classifier tells the severities apart) |
//! | `a_one_line_toast_is_one_line_shorter_not_the_window_tall` (T2, O; O / F differ in the line count) | O's card box in [`ONE_LINE_ROWS`] and its stripe spanning it; F's box less O's in [`LINE_ROWS`] (one line of text) |
//! | `two_toasts_stack_up_from_the_corner_each_card_its_own_height` (T3, W; F / W differ by one older card) | W's box in [`TWO_CARD_ROWS`]; W's `DOWN_500` run (the newest) within 1 of F's at both ends, so the newest card draws where it draws alone; W's `INFO_400` run (the oldest) starts within 1 of the box's top; the gap between them in [`GAP_ROWS`] |
//! | `no_toast_leaves_a_bare_corner_under_a_populated_screen` (T4, N; `#188`) | N's corner is bare canvas (`not_canvas` 0), and the region above it holds ≥ [`POPULATED_FG_FLOOR`] foreground pixels |
//! | `measure` (`#[ignore]`) | prints each frame's diff box and its rows, the `DOWN_500` / `INFO_400` / `UP_500` / `FG_2` runs and N's two counts, and writes the PNGs |
//!
//! When the frames do not differ, `card_box` records its dependent clauses FAILED ("no card")
//! and returns `None`, and every caller records its own dependent clauses FAILED too: a missing
//! card is never a skipped clause (`#187`).
//!
//! **Not pinned** (recorded): the Info and Success stripe colours (read in IS only;
//! `severity_color` is untouched, and Info has no production sender); the tray's offsets in a
//! second window size (pinned one-sided, at 1600×1200); a five-card stack (REASONED: at most
//! five 49.8 px cards and four 4 px gaps, 265 px); the × button's press (the queue tests cover
//! `DismissToastById`); click-through (a press on a card's body reaches the widget beneath it,
//! bug-log `#305`); Light theme (the cockpit is Dark-locked); Windows rendering (ADR-0057 D2);
//! the producers' own triggers (`LabToggleCompare`, `ExportPlan`; their queue tests cover them).
//!
//! ## T-T4 probes (bug-log `#298`; each one edit, restored after)
//!
//! | probe | one edit | red here (declared) |
//! |---|---|---|
//! | T298-P1 | `card_row`'s `.height(Length::Shrink)` → `Fill` (the bug restored) | T1 (rows, stripe span), T2 (O's rows, O's span, the delta), T3 (rows, the `INFO_400` start, the gap) |
//! | T298-P2 | the stripe `Shrink` high (the entry's first proposal) | the stripe is 0 px: T1, T2 at the span; T3 at newest-equals-F's, the start, the gap |
//! | T298-P3 | the stripe's width `Shrink` (its `Fixed` width is load-bearing) | a ≈17-row stripe centred in each card: T1, T2 at the span; T3 at the start and the gap |
//! | T298-P4 | the column newest-first | T3 at newest-equals-F's, the start, the gap |
//! | T298-P5 | `CARD_COLUMN_SPACING` 4 → 12 | T3 at its rows and the gap |
//! | T298-P6 | `TOAST_TRAY_RIGHT_OFFSET_PX` 12 → 20 | T1-T3 at the x edges and every stripe clause |
//! | T298-P7 | `TOAST_TRAY_BOTTOM_OFFSET_PX` 28 → 40 | T1-T3 at the bottom edge |
//! | T298-P8 | Danger → `INFO_400` | T1 at both stripe clauses; T2 at the span; T3 at newest-equals-F's, the start, the gap |
//! | T298-H1 | T1's toast frame built with no toast | T1 at "the toast draws" and its span ("no card") |
//! | T298-H2 | [`STRIPE_X`] 1270 → 1300 (off the stripe) | T1, T2 at the span; T3 at newest-equals-F's, the start, the gap |
//! | T298-H3 | [`ABOVE_CORNER`] emptied | T4 at the populated clause |
//! | T298-H4 | [`CORNER`] from row 0 | T4 at the bare-corner clause |
//!
//! ## macOS gate (ADR-0057 § D2)
//!
//! Real-renderer pixel assertions are macOS-canonical. No feature gate: the tray,
//! `TrainingPanelToggled`, `lab::state`, `strings` and `test_support` are all ungated.
//! `scripts/ci_test_target_counts.py` declares this target at 5 on macOS (T1-T4 and the
//! `#[ignore]`d `measure`, which `--list` includes) and 0 on Windows.
//!
//! PNGs (from `measure`, or from T1-T3 with `UI_DUMP_PNG` set), in `$UI_DUMP_DIR` (default
//! `/tmp`): `toast_tray_298_{n,f,o,w,is}.png`.

#![cfg(target_os = "macos")]
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

use std::time::Duration;

use smol_str::SmolStr;
use trading_core::{StrategyId, Symbol, Venue};
use ui::lab::state::{DateRange, LabDataSource, Preset};
use ui::state::{Cockpit, Message, Screen, ToastSeverity, update};
use ui::test_support::program_from_build;
use ui::theme::color::{self, ModeColor};

const W: u32 = 1600; // #283's frames: the expanded Train panel needs 1200 rows (#249)
const H: u32 = 1200;
/// W − 12 (`TOAST_TRAY_RIGHT_OFFSET_PX`): a card's right edge (exclusive).
const CARD_RIGHT: u32 = 1588;
/// CARD_RIGHT − 320 (`TOAST_CARD_WIDTH_PX`): a card's left edge.
const CARD_LEFT: u32 = 1268;
/// H − 28 (`TOAST_TRAY_BOTTOM_OFFSET_PX`): the newest card's bottom edge, 4 px above the bar.
const CARD_BOTTOM: u32 = 1172;
/// The corner band's top: every card of O, F and W (≤ 107 rows) lies in `[CORNER_TOP,
/// CARD_BOTTOM]`, and in N that band is bare canvas (T4).
const CORNER_TOP: u32 = 972;
/// A column inside the 4 px stripe `[CARD_LEFT, CARD_LEFT + 4)`.
const STRIPE_X: u32 = 1270;
/// A card's rows: its lines of BODY text (13 px × iced's default `LineHeight::Relative(1.3)` =
/// 16.9 px each) + 8 px above and below; the box counts every row the card touches. One line
/// 32.9 → 33 rows; two 49.8 → 50; two two-line cards + the 4 px spacing 103.6 → 104. Each
/// range is that count −2 / +3.
const ONE_LINE_ROWS: (u32, u32) = (31, 36);
const TWO_LINE_ROWS: (u32, u32) = (48, 53);
const TWO_CARD_ROWS: (u32, u32) = (102, 107);
/// F's box less O's: one line, 16.9 px → 50 − 33 = 17 rows, ±2.
const LINE_ROWS: (i64, i64) = (15, 19);
/// From the oldest stripe's end to the newest's start: `CARD_COLUMN_SPACING`, 4 px. A run
/// counts only rows within ±24 of the token (≥ ≈87 % coverage over bare canvas), so a partly
/// covered edge row can drop out of either run: 4 or 5, −1 / +1.
const GAP_ROWS: (i64, i64) = (3, 6);
/// T4: N's foreground over the region HEAD's card hid above the corner, halved: 2246, measured
/// by `measure` on 2026-12-12 (HEAD `b2d2f38f`, before and after the fix; the same count off
/// `#283`'s E frame).
const POPULATED_FG_FLOOR: u64 = 1123;
#[rustfmt::skip]
const CORNER: Region = Region { x0: CARD_LEFT - 1, x1: CARD_RIGHT + 1, y0: CORNER_TOP, y1: CARD_BOTTOM + 1 };
#[rustfmt::skip]
const ABOVE_CORNER: Region = Region { x0: CARD_LEFT, x1: CARD_RIGHT, y0: 0, y1: CORNER_TOP };
/// The binary's failed-launch toast as `#283`'s L1 frame drew it (a copy of the binary's
/// literal, `#288`): two lines at this card width (MEASURED in that frame).
const FAILED_LAUNCH_TEXT: &str =
    "Training failed to launch: spawn failed: No such file or directory (os error 2)";
const NONE: &[(&str, ToastSeverity)] = &[];
const FAILED_LAUNCH: &[(&str, ToastSeverity)] = &[(FAILED_LAUNCH_TEXT, ToastSeverity::Danger)];
/// A STAND-IN no producer sends: the failed-launch prefix alone, one line, so O differs from F
/// only in its line count.
const ONE_LINE: &[(&str, ToastSeverity)] = &[("Training failed to launch", ToastSeverity::Danger)];
/// Two production toasts the Lab can stack, oldest first: the compare cap's Warning (the text
/// `state.rs`'s `LabToggleCompare` arm enqueues, two lines), then the failed launch.
const CAP_THEN_FAILED_LAUNCH: &[(&str, ToastSeverity)] = &[
    (ui::strings::LAB_COMPARE_CAP_HIT, ToastSeverity::Warning),
    (FAILED_LAUNCH_TEXT, ToastSeverity::Danger),
];

/// A pixel region `[x0, x1) × [y0, y1)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Region {
    x0: u32,
    x1: u32,
    y0: u32,
    y1: u32,
}

impl Region {
    fn rows(self) -> u32 {
        self.y1 - self.y0
    }
}

// ── Frames ───────────────────────────────────────────────────────────────────────

/// The idle Lab, Train panel expanded (`training_exit_render.rs`'s `lab_idle()`).
fn lab() -> Cockpit {
    let mut c = ui::test_support::charts_screen_cockpit();
    c.current_screen = Screen::Lab;
    c.lab_state.strategy = Some(StrategyId::new("v0.sma"));
    c.lab_state.pair = Some((Venue::Binance, Symbol::new("BTCUSDT")));
    c.lab_state.data_source = LabDataSource::Synthetic;
    c.lab_state.set_range(DateRange::Preset(Preset::H1_2024));
    update(&mut c, Message::TrainingPanelToggled);
    c
}

/// The build of a frame: `lab()`, then each toast, oldest first, through the PRODUCTION
/// `update` (`Message::ShowToastWithSeverity`, the binary's failed launch's message).
fn with_toasts(toasts: &'static [(&'static str, ToastSeverity)]) -> impl Fn() -> Cockpit + 'static {
    move || {
        let mut c = lab();
        for &(text, severity) in toasts {
            update(
                &mut c,
                Message::ShowToastWithSeverity(SmolStr::new(text), severity),
            );
        }
        assert_eq!(
            c.toast_queue.len(),
            toasts.len(),
            "HARNESS: every toast is queued"
        );
        c
    }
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
    format!("{dir}/toast_tray_298_{name}.png")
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

/// The token's Dark value as 8-bit RGB.
fn rgb(token: ModeColor) -> [i32; 3] {
    let c = token.current(ui::theme::ThemeMode::Dark);
    [
        (c.r * 255.0).round() as i32,
        (c.g * 255.0).round() as i32,
        (c.b * 255.0).round() as i32,
    ]
}

fn px(rgba: &[u8], x: u32, y: u32) -> &[u8] {
    let i = ((y * W + x) * 4) as usize;
    &rgba[i..i + 4]
}

/// The pixel at `(x, y)` lies within ±24 of `token` on all three channels.
fn is(rgba: &[u8], x: u32, y: u32, token: ModeColor) -> bool {
    let target = rgb(token);
    let p = px(rgba, x, y);
    (0..3).all(|k| (i32::from(p[k]) - target[k]).abs() <= 24)
}

/// The bounding box of every pixel at which the two frames differ, over the WHOLE frame.
fn diff_box(a: &[u8], b: &[u8]) -> Option<Region> {
    let mut found: Option<Region> = None;
    for y in 0..H {
        for x in 0..W {
            if px(a, x, y) != px(b, x, y) {
                found = Some(match found {
                    None => Region {
                        x0: x,
                        x1: x + 1,
                        y0: y,
                        y1: y + 1,
                    },
                    Some(r) => Region {
                        x0: r.x0.min(x),
                        x1: r.x1.max(x + 1),
                        y0: r.y0.min(y),
                        y1: r.y1.max(y + 1),
                    },
                });
            }
        }
    }
    found
}

/// The rows of `[CORNER_TOP, CARD_BOTTOM]` at [`STRIPE_X`] that match `token`, as
/// `[first, last + 1)`; `None` when no row matches or the matching rows are not one run.
fn stripe_run(rgba: &[u8], token: ModeColor) -> Option<(u32, u32)> {
    column_run(rgba, token, CORNER_TOP, CARD_BOTTOM + 1)
}

/// The rows of `[y0, y1)` at [`STRIPE_X`] that match `token`, as `[first, last + 1)`; `None`
/// when no row matches or the matching rows are not one run.
fn column_run(rgba: &[u8], token: ModeColor, y0: u32, y1: u32) -> Option<(u32, u32)> {
    let rows: Vec<u32> = (y0..y1).filter(|&y| is(rgba, STRIPE_X, y, token)).collect();
    let (&first, &last) = (rows.first()?, rows.last()?);
    (last + 1 - first == rows.len() as u32).then_some((first, last + 1))
}

/// Foreground pixels in `r`: integer luma `(2r + 5g + b) / 8 > 70`.
fn foreground(rgba: &[u8], r: Region) -> u64 {
    let mut n = 0;
    for y in r.y0..r.y1 {
        for x in r.x0..r.x1 {
            let p = px(rgba, x, y);
            n += u64::from((i32::from(p[0]) * 2 + i32::from(p[1]) * 5 + i32::from(p[2])) / 8 > 70);
        }
    }
    n
}

/// Pixels in `r` that are not exactly Dark `CANVAS`.
fn not_canvas(rgba: &[u8], r: Region) -> u64 {
    let canvas = rgb(color::CANVAS);
    let mut n = 0;
    for y in r.y0..r.y1 {
        for x in r.x0..r.x1 {
            let p = px(rgba, x, y);
            n += u64::from((0..3).any(|k| i32::from(p[k]) != canvas[k]));
        }
    }
    n
}

fn near(a: u32, b: u32) -> bool {
    (i64::from(a) - i64::from(b)).abs() <= 1
}

fn within<T: PartialOrd>(v: T, range: (T, T)) -> bool {
    range.0 <= v && v <= range.1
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

/// The card's box: `frame` differs from `empty` (the toast draws), the box's x edges lie
/// within 1 of [`CARD_LEFT`] / [`CARD_RIGHT`], its bottom within 1 of [`CARD_BOTTOM`], and its
/// height in `rows`. Returns the box whenever the frames differ, whether or not the edge and
/// height clauses held, so the caller's dependent clauses always run; `None` records the
/// dependent clauses here FAILED ("no card").
fn card_box(
    k: &mut Clauses,
    name: &str,
    frame: &[u8],
    empty: &[u8],
    rows: (u32, u32),
) -> Option<Region> {
    let found = diff_box(frame, empty);
    k.check(
        found.is_some(),
        format!("{name}: the toast draws (the frame differs from N): box {found:?}"),
    );
    let Some(b) = found else {
        k.check(false, format!("{name}: no card, so no x edges"));
        k.check(false, format!("{name}: no card, so no bottom edge"));
        k.check(false, format!("{name}: no card, so no height"));
        return None;
    };
    k.check(
        near(b.x0, CARD_LEFT) && near(b.x1, CARD_RIGHT),
        format!(
            "{name}: box x [{}, {}) within 1 of [{CARD_LEFT}, {CARD_RIGHT})",
            b.x0, b.x1
        ),
    );
    k.check(
        near(b.y1, CARD_BOTTOM),
        format!("{name}: box bottom {} within 1 of {CARD_BOTTOM}", b.y1),
    );
    k.check(
        within(b.rows(), rows),
        format!(
            "{name}: box rows [{}, {}) = {} in {rows:?}",
            b.y0,
            b.y1,
            b.rows()
        ),
    );
    Some(b)
}

/// `run` is `Some` and both its ends lie within 1 of the card's top and bottom.
fn spans(k: &mut Clauses, what: &str, run: Option<(u32, u32)>, card: Option<Region>) {
    match (run, card) {
        (Some((a, b)), Some(c)) => k.check(
            near(a, c.y0) && near(b, c.y1),
            format!(
                "{what}: run [{a}, {b}) spans the card's rows [{}, {}) within 1",
                c.y0, c.y1
            ),
        ),
        (run, card) => k.check(
            false,
            format!("{what}: run {run:?} spans the card {card:?} (no run or no card)"),
        ),
    }
}

// ── Tests ────────────────────────────────────────────────────────────────────────

/// T1 — the binary's failed-launch Danger toast draws a two-line card only in the bottom-right
/// corner (every other pixel is N's), its `DOWN_500` stripe as tall as the card.
#[test]
fn the_failed_launch_toast_draws_a_card_only_in_the_bottom_right_corner() {
    let empty = shot(with_toasts(NONE));
    let toast = shot(with_toasts(FAILED_LAUNCH));
    maybe_dump(&toast, "f");
    let mut k = Clauses::default();
    let card = card_box(&mut k, "F", &toast, &empty, TWO_LINE_ROWS);
    spans(
        &mut k,
        "F DOWN_500 stripe",
        stripe_run(&toast, color::DOWN_500),
        card,
    );
    let info = stripe_run(&toast, color::INFO_400);
    k.check(
        info.is_none(),
        format!("F INFO_400 run = {info:?}, want None (a Danger card has no Warning stripe)"),
    );
    k.assert(
        "T1 (bug-log #298): the failed-launch toast draws a card only in the bottom-right corner",
    );
}

/// T2 — O / F differ only in the line count: a one-line toast is one line of text shorter than
/// F's, not the window tall.
#[test]
fn a_one_line_toast_is_one_line_shorter_not_the_window_tall() {
    let empty = shot(with_toasts(NONE));
    let one_line = shot(with_toasts(ONE_LINE));
    let two_line = shot(with_toasts(FAILED_LAUNCH));
    maybe_dump(&one_line, "o");
    let mut k = Clauses::default();
    let card = card_box(&mut k, "O", &one_line, &empty, ONE_LINE_ROWS);
    spans(
        &mut k,
        "O DOWN_500 stripe",
        stripe_run(&one_line, color::DOWN_500),
        card,
    );
    match (diff_box(&two_line, &empty), card) {
        (Some(f), Some(o)) => {
            let delta = i64::from(f.rows()) - i64::from(o.rows());
            k.check(
                within(delta, LINE_ROWS),
                format!(
                    "F's box rows {} less O's {} = {delta} in {LINE_ROWS:?} (one line)",
                    f.rows(),
                    o.rows()
                ),
            );
        }
        (f, o) => k.check(
            false,
            format!("F's box {f:?} less O's {o:?}: a box is missing (no card)"),
        ),
    }
    k.assert("T2 (bug-log #298): a one-line toast is one line shorter, not the window tall");
}

/// T3 — F / W differ by one older card: the compare cap's Warning stacks above the failed
/// launch, each card its own height, the newest at the bottom where it draws alone.
#[test]
fn two_toasts_stack_up_from_the_corner_each_card_its_own_height() {
    let empty = shot(with_toasts(NONE));
    let stacked = shot(with_toasts(CAP_THEN_FAILED_LAUNCH));
    let newest_alone = shot(with_toasts(FAILED_LAUNCH));
    maybe_dump(&stacked, "w");
    let mut k = Clauses::default();
    let card = card_box(&mut k, "W", &stacked, &empty, TWO_CARD_ROWS);
    let down = stripe_run(&stacked, color::DOWN_500);
    let alone = stripe_run(&newest_alone, color::DOWN_500);
    match (down, alone) {
        (Some(w), Some(f)) => k.check(
            near(w.0, f.0) && near(w.1, f.1),
            format!(
                "W's newest DOWN_500 run [{}, {}) within 1 of F's lone card's [{}, {})",
                w.0, w.1, f.0, f.1
            ),
        ),
        (w, f) => k.check(
            false,
            format!("W's newest DOWN_500 run {w:?} vs F's lone card's {f:?}: a run is missing"),
        ),
    }
    let info = stripe_run(&stacked, color::INFO_400);
    match (info, card) {
        (Some(i), Some(c)) => k.check(
            near(i.0, c.y0),
            format!(
                "W's oldest INFO_400 run starts at {} within 1 of the box's top {}",
                i.0, c.y0
            ),
        ),
        (i, c) => k.check(
            false,
            format!("W's oldest INFO_400 run {i:?} vs the box {c:?}: no run or no card"),
        ),
    }
    match (down, info) {
        (Some(d), Some(i)) => {
            let gap = i64::from(d.0) - i64::from(i.1);
            k.check(
                within(gap, GAP_ROWS),
                format!(
                    "W's gap from the oldest stripe's end {} to the newest's start {} = {gap} in \
                     {GAP_ROWS:?}",
                    i.1, d.0
                ),
            );
        }
        (d, i) => k.check(
            false,
            format!("W's gap: DOWN_500 run {d:?}, INFO_400 run {i:?}: a run is missing"),
        ),
    }
    k.assert("T3 (bug-log #298): two toasts stack up from the corner, each card its own height");
}

/// T4 (`#188`) — the negative control: with no toast the corner is bare canvas, and the region
/// HEAD's full-height card hid above it is populated.
#[test]
fn no_toast_leaves_a_bare_corner_under_a_populated_screen() {
    let empty = shot(with_toasts(NONE));
    maybe_dump(&empty, "n");
    let mut k = Clauses::default();
    let bare = not_canvas(&empty, CORNER);
    k.check(
        bare == 0,
        format!("N: {bare} pixels of the corner {CORNER:?} are not CANVAS, want 0"),
    );
    let fg = foreground(&empty, ABOVE_CORNER);
    k.check(
        fg >= POPULATED_FG_FLOOR,
        format!("N: foreground above the corner {ABOVE_CORNER:?} = {fg} >= {POPULATED_FG_FLOOR}"),
    );
    k.assert("T4 (bug-log #298): no toast leaves a bare corner under a populated screen");
}

/// Prints each frame's diff box from N and its rows, its stripe runs for the four severity
/// tokens, and N's two counts, and writes the five PNGs.
#[test]
#[ignore = "measurement: run by hand to record the boxes, the stripe runs and the floor (ADR-0092)"]
fn measure() {
    let n = shot(with_toasts(NONE));
    dump_png(&n, "n");
    let mut frames = vec![("n", n.clone())];
    for (name, toasts) in [
        ("f", FAILED_LAUNCH),
        ("o", ONE_LINE),
        ("w", CAP_THEN_FAILED_LAUNCH),
    ] {
        let frame = shot(with_toasts(toasts));
        dump_png(&frame, name);
        frames.push((name, frame));
    }
    // IS: an Info toast (`Message::ShowToast`, O's text) above a Success toast (plan export's).
    let is_frame = shot(|| {
        let mut c = lab();
        update(&mut c, Message::ShowToast(SmolStr::new(ONE_LINE[0].0)));
        update(
            &mut c,
            Message::ShowToastWithSeverity(
                SmolStr::new(ui::strings::PLAN_EXPORT_TOAST_SAVED_FMT.replace("{file}", "plan.md")),
                ToastSeverity::Success,
            ),
        );
        c
    });
    dump_png(&is_frame, "is");
    frames.push(("is", is_frame));
    eprintln!(
        "n: not_canvas(CORNER {CORNER:?}) = {}; foreground(ABOVE_CORNER {ABOVE_CORNER:?}) = {}",
        not_canvas(&n, CORNER),
        foreground(&n, ABOVE_CORNER)
    );
    for (name, f) in &frames {
        let b = diff_box(f, &n);
        eprintln!(
            "{name}: diff box {b:?} rows {:?}; runs at x={STRIPE_X} in [{CORNER_TOP}, {}]: \
             DOWN_500 {:?} INFO_400 {:?} UP_500 {:?} FG_2 {:?}",
            b.map(Region::rows),
            CARD_BOTTOM,
            stripe_run(f, color::DOWN_500),
            stripe_run(f, color::INFO_400),
            stripe_run(f, color::UP_500),
            stripe_run(f, color::FG_2),
        );
        eprintln!(
            "{name}: the whole column x={STRIPE_X}, rows [0, {}): DOWN_500 {:?} INFO_400 {:?}",
            H - 24,
            column_run(f, color::DOWN_500, 0, H - 24),
            column_run(f, color::INFO_400, 0, H - 24),
        );
    }
    eprintln!("PNGs: {}", png_path("{n,f,o,w,is}"));
}
