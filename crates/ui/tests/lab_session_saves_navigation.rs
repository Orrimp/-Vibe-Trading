//! A Lab opened from the registry, the leaderboard or Compare is saved (bug-log `#250`,
//! ADR-0094 § D2 as amended).
//!
//! ## The bug this pins
//!
//! `ui::state::update` marked the Lab session dirty only for a LIST of messages (the Lab's own
//! controls) plus the `#230` Custom commit. Three navigation messages, `OpenStrategyInLab`,
//! `InspectStrategyFromLeaderboard` and `OpenLabFromCompare`, also write the saved fields
//! (strategy, pair, range) and were never listed, so a Lab reached by navigation was not
//! written until a listed message followed, and the next launch restored the previous session.
//!
//! ## What the fix is
//!
//! The mark is derived, not listed: `update` takes `lab::persistence::SavedLab` (what the file
//! records) before the state machine runs and marks the session dirty when the projection after
//! it differs. This target does not name `SavedLab`: it is black box over `update`, the `pub`
//! `Cockpit` fields and `lab::persistence`'s file API, so it compiled on HEAD's tree for Step 0.
//!
//! ## The tests
//!
//! - **N1-N15**, the dirty mark through `update` on a clean, unarmed cockpit (two-sided per
//!   message, bug-log `#161`). Each test asserts a witness that is FALSE before the message and
//!   TRUE after it, so a dropped message or an emptied arm fails the witness, and no clean-side
//!   twin passes vacuously. Each starts on the screen production sends its message from
//!   (`Cockpit::default` starts on `Screen::Lab`, which would make "screen = Lab" vacuous). No
//!   witness reads the run mirrors: `#247`'s proposed fix changes when they are cleared.
//! - **R1-R4**, the read-back after `update`'s OWN flush (the wiring, bug-log `#190`): the file
//!   is the observable, read back with `persistence::restore` plus an armed path. That is the Lab
//!   half of `Cockpit::boot`, modelled by [`launch`], NOT `boot` itself, which also opens the
//!   operator's REAL session log and prunes it to 30 files (bug-log `#259`); `boot`'s own call to
//!   `restore` is pinned by `state::tests::boot_restores_persisted_state`. R1 and R2 differ from
//!   the seeded session A and from the cold start in strategy, pair and range; R3 differs from A
//!   in strategy only (`open_strategy_in_lab` keeps an existing pair and never writes the range),
//!   and its pair and range tell A apart from a cold start. R4 is their control: the same chain,
//!   sleep and tick, and a message that changes no saved field writes no file (the refusing path
//!   writes nothing, bug-log `#187`).
//!
//! ## Clock dependence
//!
//! The only real-time dependence is the debouncer's `Instant` (`lab::persistence`
//! `PersistenceDebouncer::mark_dirty` / `is_due`). [`settle`] sleeps `DEBOUNCE_MS + 100` and then
//! sends one production 1 Hz tick with a FIXED payload (the arm only stores it); a slower box
//! only makes the write more due, so the timing cannot flake toward a false red. The Inspect arm
//! reads `now_utc` to resolve a rolling lookback; every Inspect here uses `H2_2024`, which maps
//! to `Preset(H2_2024)` without reading the clock. `scripts/check_no_clocks_in_ui_tests.sh` does
//! not scan this file (its scope is the render harnesses under `widgets/` and `screens/` plus its
//! named files); by scope, since nothing here renders.
//!
//! ## Step 0 and T-T4 (MEASURED, bug-log `#250`)
//!
//! Step 0, this file and `lab::persistence::tests` SV2 on HEAD `65456a0a`'s code:
//! `running 19 tests`, 8 failed, {N1, N3, N5, N8, N12, R1, R2, R3}, as declared, each at its
//! dirty assertion; SV2 `running 1 test`, 1 passed. With the fix: 19 passed.
//!
//! One contiguous edit each on the fixed tree, run with this target and `-p ui --lib`
//! (`running 19` and `running 781` every time), restored byte-identical (`cmp`). Every red set
//! is as declared but P250-2's lib set, which also holds `state::tests::switch_screen_is_pure`
//! (it compares the whole `Cockpit`'s `Debug`, the debouncer included); the design missed it:
//!
//! | probe | edit | red here | red in the lib |
//! |---|---|---|---|
//! | P250-1, HEAD's list inline | the wrapper marks on HEAD's five messages plus a Custom commit | N1, N3, N5, N8, N12, R1, R2, R3 | none |
//! | P250-2, always dirty | `!= saved {` → `!= saved \|\| true {` | N2, N4, N6, N8, N9, N10, N12, R4 | D1, D8, K1, `switch_screen_is_pure` |
//! | P250-3, never dirty | `!= saved {` → `!= saved && false {` | N1, N3, N5, N7, N11, N13, N14, N15, R1, R2, R3 | D2, K2 |
//! | P250-4, flush unwired | `if model.lab_persist.is_due()` → `if false && …` | R1, R2, R3 | none |
//! | P250-5, the projection reads the draft | `SavedLab::of`: `range: state.run_range()` | none | SV1, PS2, D1, D8, K1 |
//! | P250-6, the file ignores a projected field | `encode_saved`: `training_panel_collapsed: true` | none | SV1, SV2, `training_panel_collapsed_roundtrips` |
//! | P250-7, the projection drops the compare set | `SavedLab::of`: `compare_set: from_fn(\|_\| None)` | N11 | SV1, SV2, `encode_decode_roundtrip`, `write_then_restore_roundtrip` |

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::field_reassign_with_default
)]

use std::path::Path;
use std::time::Duration;

use backtest::progress::Progress;
use smol_str::SmolStr;
use trading_core::{StrategyId, Symbol, Timestamp, Venue};
use ui::lab::defaults::LAB_COLD_START_VENUE;
use ui::lab::persistence::{self, DEBOUNCE_MS, RestoreOutcome};
use ui::lab::state::{DateRange, LabState, Preset};
use ui::leaderboard::LeaderboardLookback;
use ui::state::{Cockpit, Message, Screen, update};

// ── Helpers ───────────────────────────────────────────────────────────────────

fn custom(start: &str, end: &str) -> DateRange {
    DateRange::Custom {
        start_raw: SmolStr::new(start),
        end_raw: SmolStr::new(end),
    }
}

fn sid(s: &str) -> StrategyId {
    StrategyId::new(s)
}

fn binance(coin: &str) -> (Venue, Symbol) {
    (Venue::Binance, Symbol::new(coin))
}

/// A clean cockpit on `screen` whose Lab shows `strategy × (Binance, coin) × range`, set by
/// direct assignment, not through `update` (the subject). `selected_strategy` and
/// `selected_symbol` stay `None` (`Cockpit::default`), so every navigation arm's write to them
/// is a witness that the arm ran.
fn lab_showing(screen: Screen, strategy: &str, coin: &str, range: DateRange) -> Cockpit {
    let mut c = Cockpit::default();
    c.current_screen = screen;
    c.lab_state.strategy = Some(sid(strategy));
    c.lab_state.pair = Some(binance(coin));
    c.lab_state.range = range;
    assert!(
        !c.lab_persist.is_dirty(),
        "precondition: the session is clean"
    );
    assert!(c.selected_strategy.is_none() && c.selected_symbol.is_none());
    c
}

fn base(screen: Screen) -> Cockpit {
    lab_showing(
        screen,
        "v0.sma",
        "BTCUSDT",
        DateRange::Preset(Preset::Last90d),
    )
}

fn inspect(strategy: &str, coin: &str) -> Message {
    Message::InspectStrategyFromLeaderboard {
        strategy: sid(strategy),
        coin: Symbol::new(coin),
        lookback: LeaderboardLookback::H2_2024,
    }
}

/// The Lab half of `Cockpit::boot`, modelled (`boot`: `persistence::restore`, then the writer
/// armed at that path). NOT `boot` itself: `boot` also opens the operator's REAL session log
/// and prunes it to 30 files (bug-log `#259`). `boot`'s own call to `restore` is pinned by
/// `state::tests::boot_restores_persisted_state`.
fn launch(path: &Path) -> Cockpit {
    let (lab_state, lab_restore) = persistence::restore(path);
    let mut c = Cockpit::default();
    c.lab_state = lab_state;
    c.lab_restore = lab_restore;
    c.lab_state_path = Some(path.to_path_buf());
    c
}

/// The previous session, A = v1.momentum × (Binance, XRPUSDT) × H1 2024, on disk.
fn seed_a(path: &Path) {
    persistence::write_sync(
        &LabState::with_selection(
            Some(sid("v1.momentum")),
            Some(binance("XRPUSDT")),
            DateRange::Preset(Preset::H1_2024),
        ),
        path,
    )
    .expect("seed A");
}

/// Past the debounce, then a production 1 Hz tick: `update`'s own flush, not `force_flush`.
/// The tick's payload is irrelevant (the arm only stores it), so it is a fixed instant.
fn settle(c: &mut Cockpit) {
    std::thread::sleep(Duration::from_millis(DEBOUNCE_MS + 100));
    update(
        c,
        Message::ServerTimeTick(Timestamp::new(time::OffsetDateTime::UNIX_EPOCH)),
    );
}

/// `seed_a`, then `launch`, with the preconditions every R test shares.
fn launched_on_a(path: &Path, screen: Screen) -> Cockpit {
    seed_a(path);
    let mut c = launch(path);
    assert!(
        matches!(c.lab_restore, RestoreOutcome::Restored { .. }),
        "precondition: A restored, got {:?}",
        c.lab_restore
    );
    assert_eq!(
        c.lab_state.strategy,
        Some(sid("v1.momentum")),
        "precondition: A"
    );
    assert!(
        !c.lab_persist.is_dirty(),
        "precondition: a launch is not a change"
    );
    c.current_screen = screen;
    c
}

/// Send `msg`, assert it marked the session dirty, let `update`'s own flush write it, and read
/// the file back as the next launch's Lab half would.
fn saved_after(path: &Path, screen: Screen, msg: Message) -> Cockpit {
    let mut c = launched_on_a(path, screen);
    update(&mut c, msg);
    assert_eq!(c.current_screen, Screen::Lab, "witness: the arm ran");
    assert!(
        c.lab_persist.is_dirty(),
        "the message changed a saved field"
    );
    settle(&mut c);
    assert!(!c.lab_persist.is_dirty(), "update's own flush wrote it");
    let next = launch(path);
    assert!(
        matches!(next.lab_restore, RestoreOutcome::Restored { .. }),
        "the read-back restores, got {:?}",
        next.lab_restore
    );
    next
}

// ── N1-N15: the dirty mark through `update` ───────────────────────────────────

/// N1 — Inspect of another strategy and coin marks the session dirty.
#[test]
fn inspect_from_the_leaderboard_marks_the_session_dirty() {
    let mut c = base(Screen::Leaderboard);
    assert_ne!(c.current_screen, Screen::Lab);
    update(&mut c, inspect("v0.5.macd", "ETHUSDT"));
    assert_eq!(c.current_screen, Screen::Lab, "witness: screen");
    assert_eq!(c.selected_strategy, Some(sid("v0.5.macd")), "witness");
    assert!(c.lab_persist.is_dirty(), "Inspect changed a saved field");
}

/// N2 — N1's twin: Inspect of the selection the Lab already shows changes no saved field.
#[test]
fn inspect_of_the_selection_shown_leaves_the_session_clean() {
    let mut c = lab_showing(
        Screen::Leaderboard,
        "v0.sma",
        "BTCUSDT",
        DateRange::Preset(Preset::H2_2024),
    );
    assert_ne!(c.current_screen, Screen::Lab);
    update(&mut c, inspect("v0.sma", "BTCUSDT"));
    assert_eq!(c.current_screen, Screen::Lab, "witness: screen");
    assert_eq!(c.selected_strategy, Some(sid("v0.sma")), "witness");
    assert_eq!(c.selected_symbol, Some(binance("BTCUSDT")), "witness");
    assert!(!c.lab_persist.is_dirty(), "nothing saved changed");
}

/// N3 — "Open in Lab" of another strategy marks the session dirty.
#[test]
fn open_in_lab_marks_the_session_dirty() {
    let mut c = base(Screen::Strategies);
    assert_ne!(c.current_screen, Screen::Lab);
    update(&mut c, Message::OpenStrategyInLab(sid("v0.5.macd")));
    assert_eq!(c.current_screen, Screen::Lab, "witness: screen");
    assert_eq!(c.selected_strategy, Some(sid("v0.5.macd")), "witness");
    assert!(
        c.lab_persist.is_dirty(),
        "Open in Lab changed a saved field"
    );
}

/// N4 — N3's twin: "Open in Lab" of the strategy shown changes no saved field.
#[test]
fn open_in_lab_of_the_strategy_shown_leaves_the_session_clean() {
    let mut c = base(Screen::Strategies);
    assert_ne!(c.current_screen, Screen::Lab);
    update(&mut c, Message::OpenStrategyInLab(sid("v0.sma")));
    assert_eq!(c.current_screen, Screen::Lab, "witness: screen");
    assert_eq!(c.selected_strategy, Some(sid("v0.sma")), "witness");
    assert!(!c.lab_persist.is_dirty(), "nothing saved changed");
}

/// N5 — a Compare cell that changes only the range marks the session dirty.
#[test]
fn a_compare_cell_marks_the_session_dirty() {
    let mut c = base(Screen::Compare);
    let r = custom("2024-03-01", "2024-04-01");
    assert_ne!(c.current_screen, Screen::Lab);
    assert_ne!(c.lab_state.range, r);
    update(
        &mut c,
        Message::OpenLabFromCompare {
            strategy: sid("v0.sma"),
            pair: Some(binance("BTCUSDT")),
            range: r.clone(),
        },
    );
    assert_eq!(c.current_screen, Screen::Lab, "witness: screen");
    assert_eq!(c.selected_strategy, Some(sid("v0.sma")), "witness");
    assert_eq!(c.lab_state.range, r, "witness: the range");
    assert!(
        c.lab_persist.is_dirty(),
        "the Compare cell changed the range"
    );
}

/// N6 — N5's twin: a Compare cell of the selection shown changes no saved field.
#[test]
fn a_compare_cell_of_the_selection_shown_leaves_the_session_clean() {
    let mut c = base(Screen::Compare);
    assert_ne!(c.current_screen, Screen::Lab);
    update(
        &mut c,
        Message::OpenLabFromCompare {
            strategy: sid("v0.sma"),
            pair: Some(binance("BTCUSDT")),
            range: DateRange::Preset(Preset::Last90d),
        },
    );
    assert_eq!(c.current_screen, Screen::Lab, "witness: screen");
    assert_eq!(c.selected_strategy, Some(sid("v0.sma")), "witness");
    assert!(!c.lab_persist.is_dirty(), "nothing saved changed");
}

/// N7 — a pair chip marks the session dirty (HEAD's behaviour, kept; Inspect is now saved like
/// the chip).
#[test]
fn a_pair_chip_marks_the_session_dirty() {
    let mut c = base(Screen::Lab);
    assert_ne!(c.lab_state.pair, Some(binance("ETHUSDT")));
    update(
        &mut c,
        Message::LabSelectPair(Venue::Binance, Symbol::new("ETHUSDT")),
    );
    assert_eq!(c.lab_state.pair, Some(binance("ETHUSDT")), "witness");
    assert!(c.lab_persist.is_dirty());
}

/// N8 — N7's twin, a declared change: a re-click of the selected pair chip changes no saved
/// field, so it marks nothing (it did at HEAD). The witness is the arm's `selected_symbol` sync,
/// which `#247`'s proposed fix keeps.
#[test]
fn re_clicking_the_selected_pair_chip_leaves_the_session_clean() {
    let mut c = base(Screen::Lab);
    update(
        &mut c,
        Message::LabSelectPair(Venue::Binance, Symbol::new("BTCUSDT")),
    );
    assert_eq!(
        c.selected_symbol,
        Some(binance("BTCUSDT")),
        "witness: the arm ran"
    );
    assert!(!c.lab_persist.is_dirty(), "nothing saved changed");
}

/// N9 — N1's negative: a screen switch into the Lab navigates and writes no saved field.
#[test]
fn a_screen_switch_into_the_lab_leaves_the_session_clean() {
    let mut c = base(Screen::Leaderboard);
    assert_ne!(c.current_screen, Screen::Lab);
    update(&mut c, Message::SwitchScreen(Screen::Lab));
    assert_eq!(c.current_screen, Screen::Lab, "witness: screen");
    assert!(!c.lab_persist.is_dirty());
}

/// N10 — ADR-0094 D2's reason against a `Lab*` prefix match still holds: a progress tick
/// changes no saved field.
#[test]
fn a_run_progress_tick_leaves_the_session_clean() {
    let mut c = base(Screen::Lab);
    assert!(c.lab_state.run_progress.is_none());
    update(
        &mut c,
        Message::LabRunProgress(Progress {
            current_bar: 3,
            total_bars: 10,
            elapsed_ms: 7,
        }),
    );
    assert!(c.lab_state.run_progress.is_some(), "witness");
    assert!(!c.lab_persist.is_dirty());
}

/// N11 — adding a compare strategy marks the session dirty.
#[test]
fn adding_a_compare_strategy_marks_the_session_dirty() {
    let mut c = base(Screen::Lab);
    assert_eq!(c.lab_state.compare_len(), 0);
    update(&mut c, Message::LabToggleCompare(sid("v0.5.macd")));
    assert_eq!(c.lab_state.compare_len(), 1, "witness");
    assert!(c.lab_persist.is_dirty());
}

/// N12 — N11's twin, a declared change: a compare toggle at the cap only raises the toast, so
/// it marks nothing (it did at HEAD).
#[test]
fn a_compare_toggle_at_the_cap_leaves_the_session_clean() {
    let mut c = base(Screen::Lab);
    for id in ["v1.momentum", "v0.5.macd", "v0.rsi", "v0.bollinger"] {
        assert!(c.lab_state.toggle_compare(sid(id)), "seed {id}");
    }
    assert_eq!(c.lab_state.compare_len(), 4);
    assert!(
        !c.lab_persist.is_dirty(),
        "precondition: seeded without `update`"
    );
    assert!(c.toast_queue.is_empty());
    update(&mut c, Message::LabToggleCompare(sid("v0.donchian")));
    assert_eq!(c.toast_queue.len(), 1, "witness: the cap toast");
    assert_eq!(c.lab_state.compare_len(), 4);
    assert!(!c.lab_persist.is_dirty(), "nothing saved changed");
}

/// N13 — a range chip marks the session dirty.
#[test]
fn a_range_chip_marks_the_session_dirty() {
    let mut c = base(Screen::Lab);
    assert_ne!(c.lab_state.range, DateRange::Preset(Preset::H2_2024));
    update(
        &mut c,
        Message::LabSelectRange(DateRange::Preset(Preset::H2_2024)),
    );
    assert_eq!(
        c.lab_state.range,
        DateRange::Preset(Preset::H2_2024),
        "witness"
    );
    assert!(c.lab_persist.is_dirty());
}

/// N14 — toggling the training panel marks the session dirty.
#[test]
fn toggling_the_training_panel_marks_the_session_dirty() {
    let mut c = base(Screen::Lab);
    let before = c.lab_state.training_panel_collapsed;
    update(&mut c, Message::TrainingPanelToggled);
    assert_ne!(c.lab_state.training_panel_collapsed, before, "witness");
    assert!(c.lab_persist.is_dirty());
}

/// N15 — a strategy chip marks the session dirty.
#[test]
fn a_strategy_chip_marks_the_session_dirty() {
    let mut c = base(Screen::Lab);
    assert_ne!(c.lab_state.strategy, Some(sid("v0.5.macd")));
    update(&mut c, Message::LabSelectPrimaryStrategy(sid("v0.5.macd")));
    assert_eq!(c.lab_state.strategy, Some(sid("v0.5.macd")), "witness");
    assert!(c.lab_persist.is_dirty());
}

// ── R1-R4: the read-back after `update`'s own flush ───────────────────────────

/// R1 — the file after Inspect's flush restores the Lab Inspect opened.
#[test]
fn restore_after_the_flush_shows_the_lab_inspect_opened() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("cockpit-lab-state.json");
    let next = saved_after(&path, Screen::Leaderboard, inspect("v0.5.macd", "ETHUSDT"));
    assert_eq!(next.lab_state.strategy, Some(sid("v0.5.macd")));
    assert_eq!(
        next.lab_state.pair,
        Some((LAB_COLD_START_VENUE, Symbol::new("ETHUSDT")))
    );
    assert_eq!(next.lab_state.range, DateRange::Preset(Preset::H2_2024));
}

/// R2 — the file after a Compare cell's flush restores exactly that cell's strategy, pair and
/// range.
#[test]
fn restore_after_the_flush_shows_the_lab_a_compare_cell_opened() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("cockpit-lab-state.json");
    let r = custom("2024-03-01", "2024-04-01");
    let next = saved_after(
        &path,
        Screen::Compare,
        Message::OpenLabFromCompare {
            strategy: sid("v0.5.macd"),
            pair: Some(binance("SOLUSDT")),
            range: r.clone(),
        },
    );
    assert_eq!(next.lab_state.strategy, Some(sid("v0.5.macd")));
    assert_eq!(next.lab_state.pair, Some(binance("SOLUSDT")));
    assert_eq!(next.lab_state.range, r);
}

/// R3 — the file after "Open in Lab"'s flush restores the chosen strategy over A's pair and
/// range (the helper keeps an existing pair and never writes the range).
#[test]
fn restore_after_the_flush_shows_the_strategy_open_in_lab_chose() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("cockpit-lab-state.json");
    let next = saved_after(
        &path,
        Screen::Strategies,
        Message::OpenStrategyInLab(sid("v0.5.macd")),
    );
    assert_eq!(next.lab_state.strategy, Some(sid("v0.5.macd")));
    assert_eq!(next.lab_state.pair, Some(binance("XRPUSDT")), "A's pair");
    assert_eq!(
        next.lab_state.range,
        DateRange::Preset(Preset::H1_2024),
        "A's range"
    );
}

/// R4 — R1-R3's control: through the same chain, sleep and tick, a screen switch writes no
/// session file.
#[test]
fn a_screen_switch_writes_no_session_file() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("cockpit-lab-state.json");
    let mut c = launched_on_a(&path, Screen::Leaderboard);
    std::fs::remove_file(&path).unwrap();
    assert!(!path.exists(), "precondition: no file");
    update(&mut c, Message::SwitchScreen(Screen::Lab));
    assert_eq!(c.current_screen, Screen::Lab, "witness: screen");
    assert!(!c.lab_persist.is_dirty());
    settle(&mut c);
    assert!(!c.lab_persist.is_dirty());
    assert!(!path.exists(), "nothing was written");
    assert_eq!(launch(&path).lab_restore, RestoreOutcome::Fresh);
}
