//! Bug-log `#303` (AD-10, ADR-0057 D4): an in-flight Lab draws the same spinner however long its
//! tree waited for its first redraw, and a later redraw still turns it.
//!
//! `iced_test` delivers `RedrawRequested(Instant::now())` before it draws
//! (`iced_test-0.14.0` `src/emulator.rs:462-471`). A spinner's state is created when its tree is
//! built. Until bug-log `#303` that state was seeded with the wall clock, so the phase it drew was
//! the time between the build and the redraw, a turn per second: wall time in the pixels. Since
//! the fix the first redraw a state receives only records its instant, so a freshly built tree
//! draws phase 0, the dot at three o'clock, and every later redraw turns it by the time since the
//! previous one.
//!
//! Two harnesses draw one cockpit, [`in_flight`], at 1600×900, scale 1.0, Dark:
//! - [`render_after`] is the Emulator's. `iced_test::screenshot` builds its tree inside
//!   `Emulator::screenshot`, just before the redraw (its `duration` loop runs before any build,
//!   `src/lib.rs:242-266`), so it cannot put a wait where the bug lived, and a sleep BETWEEN two
//!   such calls tests nothing. Here `Emulator::run` builds the tree and caches it (an `Expect` of
//!   the in-flight row's [`ui::strings::LAB_STOP_BUTTON`]), the test sleeps, and
//!   `Emulator::screenshot` rebuilds from that cache (the spinner keeps its state: same tag, same
//!   position) and delivers the redraw.
//! - [`replay`] is `Emulator::screenshot`'s own sequence (build, `RedrawRequested`, draw,
//!   `Headless::screenshot`; `src/emulator.rs:451-491`, the renderer built as `:93-104` builds
//!   it) on one tree, with redraw instants the test chooses. The public `iced_test` API gives one
//!   redraw per Emulator frame (`Emulator::screenshot` takes its cache and keeps none), so this is
//!   the only way to draw a spinner that a LATER redraw turned, with no wall time in it.
//!
//! | frame | harness | redraws |
//! |---|---|---|
//! | N | [`render_after`] | one, at once |
//! | D | [`render_after`] | one, [`WAIT`] (250 ms) after the build: a quarter turn under the bug |
//! | R0 | [`replay`] | one, at `base` |
//! | RH | [`replay`] | two, at `base` and `base` + [`HALF_TURN`]: half a turn under the fix |
//!
//! | test | asserts |
//! |---|---|
//! | S1 `an_in_flight_lab_draws_the_same_whatever_its_tree_waited_for_its_redraw` | BODY(N) = BODY(D), 0 px (the RUN row's share printed) |
//! | S2 `an_in_flight_lab_draws_its_spinner_at_three_o_clock` | HARNESS: the SPIN box holds ≥ [`DOT_FLOOR`] foreground px in N and D; then phase 0: its right half ≥ [`DOT_FLOOR`], its left half 0, in N and D |
//! | S3 `a_later_redraw_turns_the_in_flight_lab_spinner_and_nothing_else` | R0 right ≥ [`DOT_FLOOR`], left 0; RH right 0, left ≥ [`DOT_FLOOR`]; BODY(R0) vs BODY(RH) ≥ [`DOT_FLOOR`] px differ and 0 outside the SPIN box; BODY(R0) = BODY(N), 0 px: the replay still draws what the Emulator draws |
//! | `measure` (`#[ignore]`) | prints the RUN row's foreground column runs and the SPIN counts of all four frames, BODY(R0) vs BODY(N), and writes the PNGs |
//!
//! Probes (bug-log `#303`): T303-P1 (the clock seed back) reds S1, S2's D clause and S3's last
//! clause (N drew the time between its build and its redraw, R0 none), not S2's N clause;
//! T303-P2 (the phase never advances) reds S3 only; T303-P4 (the first redraw advances half a
//! turn) reds S2 and S3, not S1; T303-P5 (no spinner in the row) reds S2 and S3, not S1; T303-P9
//! (the replay delivers one redraw more than the Emulator) reds S3's last clause only.

#![cfg(target_os = "macos")]
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced_test::Instruction;
use iced_test::core::renderer::{Headless, Style};
use iced_test::core::{Event as UiEvent, clipboard, mouse, window};
use iced_test::emulator::{Emulator, Event, Mode};
use iced_test::futures::Executor;
use iced_test::futures::futures::StreamExt;
use iced_test::futures::futures::channel::mpsc;
use iced_test::futures::futures::executor;
use iced_test::instruction::Expectation;
use iced_test::program::Program;
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface::Cache;
use trading_core::{StrategyId, Symbol, Venue};
use ui::lab::state::{DateRange, Preset};
use ui::state::{Cockpit, Message, Screen};
use ui::test_support::program_from_build;

const W: u32 = 1600;
const H: u32 = 900;
const VIEWPORT: iced::Size = iced::Size::new(1600.0, 900.0);
/// The status bar's content row height (`status_bar.rs`'s `BAR_HEIGHT`).
const BAR_H: u32 = 24;
/// BODY: rows `[BODY_TOP, H − BAR_H)`, below the Lab toolbar (`lab_run_mirror_render.rs`).
const BODY_TOP: u32 = 44;
/// The Run row (`lab_run_mirror_render.rs`).
const RUN_TOP: u32 = 206;
const RUN_BOTTOM: u32 = 252;
/// The end of the 180 px sidebar.
const SIDEBAR_X: u32 = ui::theme::layout::SIDEBAR_WIDTH_PX as u32;
/// D's wait between its tree's build and its redraw: 2.5 periods of the spinner's 10 fps
/// redraw, a quarter turn of its 1 s `rate` under the bug.
const WAIT: Duration = Duration::from_millis(250);
/// RH's second redraw after its first: half of the spinner's 1 s `rate`, so the fixed spinner
/// draws its dot at nine o'clock, as far from the phase-0 dot as it gets.
const HALF_TURN: Duration = Duration::from_millis(500);
/// The spinner's 20×20 bounds, floored, read off `measure` on N: the phase-0 dot is the 4×4 quad
/// at `bounds + (16, 8)` (`throttled_spinner.rs` `draw`: `center + (size − r, 0) − r`, size 10,
/// r 2) and the half-turn dot the one at `bounds + (0, 8)`. Measured 2026-12-13 (bug-log `#303`):
/// N's dot is the column run x `[382, 386)`, rows 222-225, 14 foreground px, so `SPIN_X0` is
/// 382 − 16 and `SPIN_Y0` 222 − 8; D's and R0's runs are N's, and RH's is x `[366, 370)`, rows
/// 222-225.
const SPIN_X0: u32 = 366;
const SPIN_Y0: u32 = 214;
/// Anti-aliasing margin around the 20×20 bounds: their float position rounds either way.
const PAD: u32 = 2;
/// S2, S3: N's right-half foreground, measured (14 px, 2026-12-13; D, R0 and RH's left half
/// alike), halved.
const DOT_FLOOR: u64 = 7;

// An unmeasured box or floor cannot compile (bug-log `#187`): the box sits in the Run row, right
// of the sidebar, and the floor is not vacuous.
const _: () = assert!(
    DOT_FLOOR > 0
        && SPIN_X0 >= SIDEBAR_X + PAD
        && SPIN_Y0 >= RUN_TOP
        && SPIN_Y0 + 20 <= RUN_BOTTOM
        && SPIN_Y0 >= BODY_TOP + PAD
);

/// A rectangle of the frame: rows `[top, bottom)`, columns `[x0, x1)`.
#[derive(Clone, Copy, Debug)]
struct Band {
    top: u32,
    bottom: u32,
    x0: u32,
    x1: u32,
}

const BODY: Band = Band {
    top: BODY_TOP,
    bottom: H - BAR_H,
    x0: SIDEBAR_X,
    x1: W,
};
const RUN: Band = Band {
    top: RUN_TOP,
    bottom: RUN_BOTTOM,
    x0: SIDEBAR_X,
    x1: W,
};
/// The spinner's bounds plus [`PAD`]; split at `SPIN_X0 + 10`, 6 px from either dot.
const SPIN: Band = Band {
    top: SPIN_Y0 - PAD,
    bottom: SPIN_Y0 + 20 + PAD,
    x0: SPIN_X0 - PAD,
    x1: SPIN_X0 + 20 + PAD,
};
const SPIN_LEFT: Band = Band {
    x1: SPIN_X0 + 10,
    ..SPIN
};
const SPIN_RIGHT: Band = Band {
    x0: SPIN_X0 + 10,
    ..SPIN
};

/// The `lab_run_mirror_render.rs` `lab()` cockpit, in flight through the production `update`.
fn in_flight() -> Cockpit {
    let mut c = ui::test_support::charts_screen_cockpit();
    c.current_screen = Screen::Lab;
    c.lab_state.strategy = Some(StrategyId::new("v0.sma"));
    c.lab_state.pair = Some((Venue::Binance, Symbol::new("BTCUSDT")));
    c.selected_symbol = Some((Venue::Binance, Symbol::new("BTCUSDT")));
    c.lab_state.set_range(DateRange::Preset(Preset::H1_2024));
    c.lab_report_roots = Vec::new();
    ui::state::update(&mut c, Message::LabRunRequested);
    assert!(
        c.lab_run_inflight,
        "HARNESS: LabRunRequested puts the Lab in flight"
    );
    c
}

/// The in-flight Lab after its tree waited `wait` between its build and its first redraw.
fn render_after(wait: Duration) -> Vec<u8> {
    ui::force_chart_utc_for_tests();
    let program = program_from_build(in_flight);
    let (tx, mut rx) = mpsc::channel(16);
    let mut emulator = Emulator::new(tx, &program, Mode::Immediate, VIEWPORT);
    // Build the tree and cache it: the spinner's state is created here.
    emulator.run(
        &program,
        Instruction::Expect(Expectation::Text(ui::strings::LAB_STOP_BUTTON.to_owned())),
    );
    // The boot's `Ready` (`Task::none()`, `src/emulator.rs:415-417`) and the `Expect`'s
    // (`:362-369`).
    let mut ready = 0;
    while ready < 2 {
        match executor::block_on(rx.next()) {
            Some(Event::Ready) => ready += 1,
            Some(Event::Action(action)) => emulator.perform(&program, action),
            Some(Event::Failed(instruction)) => {
                panic!("HARNESS: the in-flight Lab draws no Stop: {instruction:?}")
            }
            None => panic!("HARNESS: the emulator's channel closed after {ready} Ready"),
        }
    }
    std::thread::sleep(wait);
    let shot = emulator.screenshot(&program, &iced::Theme::Dark, 1.0);
    assert!(
        shot.size.width == W && shot.size.height == H,
        "HARNESS: frame is {}×{}, expected {W}×{H} at scale 1.0",
        shot.size.width,
        shot.size.height
    );
    shot.rgba.to_vec()
}

/// [`replay`]'s base instant, read before its tree is built.
fn base_instant() -> Instant {
    // CLOCK-OK: an arbitrary base read before the tree is built; S3 reads only the 500 ms
    // between its two redraw instants, because a state's first redraw never advances its
    // phase (bug-log #303), so this value never reaches a pixel.
    Instant::now()
}

/// `Emulator::screenshot`'s sequence on ONE freshly built tree of `program`, with one
/// `RedrawRequested` per entry of `offsets`, each at `base + offset`, in place of its single
/// `Instant::now()`: the renderer as `Emulator::with_preset` builds it (`src/emulator.rs:93-104`),
/// then build, update, draw and `Headless::screenshot` as `:451-491` do.
fn replay<P: Program<Theme = iced::Theme>>(program: &P, offsets: &[Duration]) -> Vec<u8> {
    let base = base_instant();
    let settings = program.settings();
    let executor = P::Executor::new().expect("HARNESS: the program's executor");
    let mut renderer = executor
        .block_on(<P::Renderer as Headless>::new(
            settings.default_font,
            settings.default_text_size,
            None,
        ))
        .expect("HARNESS: a headless renderer");
    let (state, _boot_task) = program.boot();
    let theme = iced::Theme::Dark;
    let style = program.style(&state, &theme);
    let mut tree = UserInterface::build(
        program.view(&state, window::Id::unique()),
        VIEWPORT,
        Cache::default(),
        &mut renderer,
    );
    for offset in offsets {
        let _ = tree.update(
            &[UiEvent::Window(window::Event::RedrawRequested(
                base + *offset,
            ))],
            mouse::Cursor::Unavailable,
            &mut renderer,
            &mut clipboard::Null,
            &mut Vec::new(),
        );
    }
    tree.draw(
        &mut renderer,
        &theme,
        &Style {
            text_color: style.text_color,
        },
        mouse::Cursor::Unavailable,
    );
    renderer.screenshot(iced::Size::new(W, H), 1.0, style.background_color)
}

/// The band's RGBA bytes.
fn bytes(rgba: &[u8], b: Band) -> Vec<u8> {
    let mut out = Vec::new();
    for y in b.top..b.bottom {
        let row = (y * W) as usize * 4;
        out.extend_from_slice(&rgba[row + b.x0 as usize * 4..row + b.x1 as usize * 4]);
    }
    out
}

fn is_fg(p: &[u8]) -> bool {
    (i32::from(p[0]) * 2 + i32::from(p[1]) * 5 + i32::from(p[2])) / 8 > 70
}

/// Foreground pixels: integer luma `(2r + 5g + b) / 8 > 70` (`lab_run_mirror_render.rs`).
fn foreground(rgba: &[u8], b: Band) -> u64 {
    bytes(rgba, b).chunks_exact(4).filter(|p| is_fg(p)).count() as u64
}

/// Pixels that differ between the same band of two frames.
fn differing(a: &[u8], b: &[u8], band: Band) -> u64 {
    bytes(a, band)
        .chunks_exact(4)
        .zip(bytes(b, band).chunks_exact(4))
        .filter(|(p, q)| p != q)
        .count() as u64
}

#[test]
fn an_in_flight_lab_draws_the_same_whatever_its_tree_waited_for_its_redraw() {
    let n = render_after(Duration::ZERO);
    let d = render_after(WAIT);
    let body = differing(&n, &d, BODY);
    let run = differing(&n, &d, RUN);
    eprintln!("S1: BODY(N) vs BODY(D) {body} px differ ({run} in the RUN row), wait {WAIT:?}");
    assert!(
        body == 0,
        "S1: an in-flight Lab whose tree waited {WAIT:?} for its redraw draws {body} BODY px \
         unlike one that did not ({run} in the RUN row): wall time reached the spinner's phase \
         (bug-log #303)"
    );
}

#[test]
fn an_in_flight_lab_draws_its_spinner_at_three_o_clock() {
    let frames = [
        ("N", render_after(Duration::ZERO)),
        ("D", render_after(WAIT)),
    ];
    let seen: Vec<(&str, u64, u64, u64)> = frames
        .iter()
        .map(|(name, f)| {
            (
                *name,
                foreground(f, SPIN),
                foreground(f, SPIN_RIGHT),
                foreground(f, SPIN_LEFT),
            )
        })
        .collect();
    eprintln!("S2: (frame, SPIN box fg, right-half fg, left-half fg) {seen:?}, floor {DOT_FLOOR}");
    assert!(
        seen.iter().all(|&(_, total, _, _)| total >= DOT_FLOOR),
        "HARNESS: the SPIN box holds fewer than {DOT_FLOOR} foreground px in N or D: {seen:?}. \
         The Run row moved; re-measure SPIN_X0 and SPIN_Y0 with `measure`"
    );
    assert!(
        seen.iter()
            .all(|&(_, _, right, left)| right >= DOT_FLOOR && left == 0),
        "S2: the spinner's dot must be drawn at three o'clock (phase 0) in N and D: right half \
         ≥ {DOT_FLOOR} px and left half 0; got {seen:?} (bug-log #303)"
    );
}

#[test]
fn a_later_redraw_turns_the_in_flight_lab_spinner_and_nothing_else() {
    ui::force_chart_utc_for_tests();
    let program = program_from_build(in_flight);
    let first = replay(&program, &[Duration::ZERO]);
    let turned = replay(&program, &[Duration::ZERO, HALF_TURN]);
    let first_halves = (
        foreground(&first, SPIN_RIGHT),
        foreground(&first, SPIN_LEFT),
    );
    let turned_halves = (
        foreground(&turned, SPIN_RIGHT),
        foreground(&turned, SPIN_LEFT),
    );
    let moved = differing(&first, &turned, BODY);
    let outside = moved - differing(&first, &turned, SPIN);
    // The replay stands for `Emulator::screenshot` only while it draws what the Emulator draws.
    let drift = differing(&first, &render_after(Duration::ZERO), BODY);
    eprintln!(
        "S3: (right, left) R0 {first_halves:?} RH {turned_halves:?}; BODY(R0) vs BODY(RH) \
         {moved} px differ, {outside} outside the SPIN box; floor {DOT_FLOOR}; BODY(R0) vs \
         BODY(N) {drift} px differ"
    );
    assert!(
        first_halves.0 >= DOT_FLOOR && first_halves.1 == 0,
        "S3: a state's only redraw must draw phase 0 (right half ≥ {DOT_FLOOR}, left 0); \
         R0 {first_halves:?} (bug-log #303)"
    );
    assert!(
        turned_halves.0 == 0 && turned_halves.1 >= DOT_FLOOR,
        "S3: a second redraw {HALF_TURN:?} after the first must turn the spinner half a turn, \
         to nine o'clock (right half 0, left ≥ {DOT_FLOOR}); RH {turned_halves:?}: the spinner \
         no longer turns in the live window (bug-log #303)"
    );
    assert!(
        moved >= DOT_FLOOR && outside == 0,
        "S3: BODY must change where the spinner is and nowhere else: {moved} px differ \
         (want ≥ {DOT_FLOOR}), {outside} outside the SPIN box (want 0)"
    );
    assert!(
        drift == 0,
        "S3: the replay's one redraw must draw what the Emulator's does: BODY(R0) vs BODY(N) \
         {drift} px differ (want 0). Either the Emulator's sequence changed (an iced_test bump: \
         re-read src/emulator.rs:451-491 and bring `replay` back in line before trusting S3) or \
         a frame's phase depends on when its tree was built (bug-log #303)"
    );
}

fn dump_dir() -> PathBuf {
    std::env::var_os("UI_DUMP_PNG")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .unwrap_or_else(std::env::temp_dir)
}

fn dump_png(rgba: &[u8], frame: &str) {
    let path = dump_dir().join(format!("throttled_spinner_303_{frame}.png"));
    if let Some(img) = image::RgbaImage::from_raw(W, H, rgba.to_vec()) {
        let _ = img.save(&path);
        eprintln!("PNG {}", path.display());
    }
}

/// Every maximal run of `b`'s columns holding a foreground px: `(x0, x1, y_min, y_max, px)`.
fn runs(rgba: &[u8], b: Band) -> Vec<(u32, u32, u32, u32, u64)> {
    let at = |x: u32, y: u32| {
        let i = ((y * W + x) * 4) as usize;
        is_fg(&rgba[i..i + 4])
    };
    let mut out = Vec::new();
    let mut open: Option<(u32, u32, u32, u64)> = None;
    for x in b.x0..b.x1 {
        let ys: Vec<u32> = (b.top..b.bottom).filter(|&y| at(x, y)).collect();
        match (ys.first(), ys.last()) {
            (Some(&lo), Some(&hi)) => {
                let run = open.get_or_insert((x, lo, hi, 0));
                run.1 = run.1.min(lo);
                run.2 = run.2.max(hi);
                run.3 += ys.len() as u64;
            }
            _ => {
                if let Some((x0, lo, hi, px)) = open.take() {
                    out.push((x0, x, lo, hi, px));
                }
            }
        }
    }
    if let Some((x0, lo, hi, px)) = open {
        out.push((x0, b.x1, lo, hi, px));
    }
    out
}

#[test]
#[ignore = "measure: prints what SPIN_X0, SPIN_Y0 and DOT_FLOOR come from; UI_DUMP_PNG writes PNGs"]
fn measure() {
    ui::force_chart_utc_for_tests();
    let program = program_from_build(in_flight);
    let frames = [
        ("N", render_after(Duration::ZERO)),
        ("D", render_after(WAIT)),
        ("R0", replay(&program, &[Duration::ZERO])),
        ("RH", replay(&program, &[Duration::ZERO, HALF_TURN])),
    ];
    for (name, f) in &frames {
        let row = runs(f, RUN);
        eprintln!("{name}: RUN-row foreground column runs (x0, x1, y_min, y_max, px) {row:?}");
        eprintln!(
            "{name}: SPIN box {} fg px (right {}, left {})",
            foreground(f, SPIN),
            foreground(f, SPIN_RIGHT),
            foreground(f, SPIN_LEFT)
        );
        dump_png(f, name);
    }
    eprintln!(
        "BODY(R0) vs BODY(N): {} px differ (0 = the replay draws what the Emulator draws)",
        differing(&frames[2].1, &frames[0].1, BODY)
    );
}
