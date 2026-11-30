//! A Lab session write that fails keeps its mark and is retried (bug-log `#262`, ADR-0094 § D2
//! as amended).
//!
//! ## The bug this pins
//!
//! `lab::persistence::PersistenceDebouncer::flush_if_due` cleared its dirty mark whether or not
//! `write_sync` succeeded. A Lab change the disk refused (a full disk, a read-only or blocked
//! config directory) was dropped with one `warn!`, the writer then reported clean, and
//! `ui::state::update` re-marks the session only when a later message changes a saved field
//! (bug-log `#250`), so nothing retried the lost write.
//!
//! ## What the fix is
//!
//! Only a write that lands clears the mark. A write that fails keeps it, re-stamped when the
//! attempt ended, so the first `update` at least `DEBOUNCE_MS` later retries it with the whole
//! current state. The first failure of a streak is a `warn!`, later ones `debug!`, and the write
//! that ends the streak an `info!`. This target is black box over `update`, the `pub` `Cockpit`
//! fields and `lab::persistence`'s file API, so it compiled on the pre-fix tree for Step 0. The
//! throttle itself (the re-stamp, a slow failure, a change made during a streak) and the log
//! policy are pinned at injected instants in `lab::persistence::tests` L1-L3.
//!
//! ## The tests
//!
//! - **U1** arms a cockpit at `<tmp>/not-a-dir/cockpit-lab-state.json`, where `not-a-dir` is a
//!   regular file, so the due flush fails in `create_dir_all`. The mark must survive it; once the
//!   file is removed, the next due tick writes what `persistence::restore` reads back.
//! - **U2**, its twin on a writable path: the first due tick writes and clears the mark (bug-log
//!   `#161`: the pair differs in one dimension, the path, and expects different outcomes).
//!
//! Neither calls `Cockpit::boot`: [`armed`] models `boot`'s Lab half on an empty config
//! directory, because on a path under a regular file `boot`'s `restore` reads differently by OS
//! (bug-log `#273`), and this target's subject is the writer. Every path is under a tempdir.
//!
//! ## Clock dependence
//!
//! The only real-time dependence is the debouncer's `Instant`, read inside `update`.
//! [`settle`] sleeps `DEBOUNCE_MS + 100` and then sends one production 1 Hz tick with a FIXED
//! payload, as the `#250` target does. Every assertion after a sleep holds for any longer delay
//! (a slow box only makes the write more due, and `sleep` never wakes early), so none of them can
//! flake toward a false red. For the same reason this target does NOT assert "no retry on the very
//! next message" after a failure: that would need an assertion within 500 ms of a failed tick,
//! which a stall turns red (bug-log `#189`). The re-stamp is pinned in L1 instead.
//!
//! One assertion is decided by the real clock before any sleep, and that residual is declared:
//! [`choose_macd`]'s `is_dirty()` right after the chip's `update`. `update` marks the session and
//! then asks `is_due()` with a second clock read, so a stall of 500 ms or more between the two,
//! inside that one `update`, makes the write due at once. In U2 it then lands early and
//! `choose_macd` goes red with no defect behind it; in U1 it fails and the mark stays. The `#250`
//! target's `saved_after` shares the residual.
//! `scripts/check_no_clocks_in_ui_tests.sh` does not scan this file (its scope is the render
//! harnesses under `widgets/` and `screens/` plus its named files); by scope, since nothing here
//! renders.
//!
//! ## Step 0 and T-T4 (MEASURED, bug-log `#262`)
//!
//! Step 0, this file alone on `4bfbb71a`'s code: `running 2 tests`, 1 failed {U1}, at "a failed
//! save keeps the mark (bug-log #262)"; U2 passed. With the fix: 2 passed.
//!
//! One contiguous edit each on the fixed tree (its old text asserted to occur once), run with
//! `-p ui --lib`, this target and `lab_session_saves_navigation` (`running 789`, `2` and `19`
//! every time), restored byte-identical (`cmp`). Every observed red set is the declared one:
//!
//! | probe | edit | red in the lib | red here | red in `lab_session_saves_navigation` |
//! |---|---|---|---|---|
//! | P262-1, HEAD's clear inline | `Err` arm: `Some(attempt_ended())` → `None` | L1 | U1 | none |
//! | P262-2, no re-stamp | the `Err` arm's re-stamp line deleted | L1 | none | none |
//! | P262-3, a landed write keeps the mark | `Ok` arm: `self.dirty_since = None;` deleted | L1, L2 | U1, U2 | R1, R2, R3 |
//! | P262-4, the streak is not reset | `self.failed_writes = 0;` deleted | L1 | none | none |
//! | P262-5, failures are not counted | the `saturating_add(1)` line deleted | L1 | none | none |
//! | P262-6, flush unwired | `if model.lab_persist.is_due()` → `if false && …` | none | U1, U2 | R1, R2, R3 |
//! | P262-7, the deadline reads the real clock | `now.saturating_duration_since(t)` → `{ let _ = now; t.elapsed() }` | L1, L2 | none | none |
//! | P262-8, due one instant early | `u128::from(DEBOUNCE_MS)` → `u128::from(DEBOUNCE_MS - 1)` | L1, L2 | none | none |
//! | P262-9, re-stamped one instant late | `Some(attempt_ended())` → `Some(attempt_ended() + Duration::from_millis(1))` | L1 | none | none |
//! | P262-10, a later mark re-stamps | `if self.dirty_since.is_none() {` → `if true {` | L1 | none | none |
//! | P262-11, re-stamped before a slow attempt | `Some(attempt_ended())` → `Some(now)` | L1 | none | none |
//! | P262-12, warn on every failure | `write_log`'s `(false, _)` arm → `FirstFailure` | L3 | none | none |
//! | P262-13, the wrapper's end-of-attempt clock (declared unpinned) | `flush_if_due`: `std::time::Instant::now` → `move \|\| now` | none | none | none |
//! | H1, harness: the failure path is real | U1's `path` under the tempdir, not the blocker | none | U1 | none |

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::field_reassign_with_default
)]

use std::path::Path;
use std::time::Duration;

use trading_core::{StrategyId, Timestamp};
use ui::lab::persistence::{self, DEBOUNCE_MS, RestoreOutcome};
use ui::state::{Cockpit, Message, update};

// ── Helpers ───────────────────────────────────────────────────────────────────

fn sid(s: &str) -> StrategyId {
    StrategyId::new(s)
}

/// A clean cockpit showing the cold start (v0.sma × BTCUSDT × Last 90d) whose writer is armed at
/// `path`: `boot`'s Lab half on an empty config dir, modelled. Not `Cockpit::boot(Some(path))`:
/// on a path under a regular file `boot`'s `restore` reads `NotADirectory` on macOS (→
/// `Unreadable`, measured) and, unmeasured, `NotFound` on Windows (→ `Fresh`), and this target's
/// subject is the writer (bug-log `#273`).
fn armed(path: &Path) -> Cockpit {
    let mut c = Cockpit::default();
    c.lab_state = persistence::cold_start_defaults();
    c.lab_state_path = Some(path.to_path_buf());
    assert!(!c.lab_persist.is_dirty(), "precondition: clean");
    c
}

/// Past the debounce, then a production 1 Hz tick: `update`'s own flush. The tick's payload is
/// irrelevant (the arm only stores it), so it is a fixed instant.
fn settle(c: &mut Cockpit) {
    std::thread::sleep(Duration::from_millis(DEBOUNCE_MS + 100));
    update(
        c,
        Message::ServerTimeTick(Timestamp::new(time::OffsetDateTime::UNIX_EPOCH)),
    );
}

/// The Lab's strategy chip: a saved field changes, so `update` marks the session.
fn choose_macd(c: &mut Cockpit) {
    assert_ne!(
        c.lab_state.strategy,
        Some(sid("v0.5.macd")),
        "witness false before"
    );
    update(c, Message::LabSelectPrimaryStrategy(sid("v0.5.macd")));
    assert_eq!(
        c.lab_state.strategy,
        Some(sid("v0.5.macd")),
        "witness: the arm ran"
    );
    assert!(c.lab_persist.is_dirty(), "a saved field changed");
}

/// The file reads back as v0.5.macd (the cold start is v0.sma, so a `Fresh` read-back fails).
fn assert_restores_macd(path: &Path) {
    let (back, outcome) = persistence::restore(path);
    assert!(
        matches!(outcome, RestoreOutcome::Restored { .. }),
        "got {outcome:?}"
    );
    assert_eq!(back.strategy, Some(sid("v0.5.macd")));
}

// ── U1, U2 ────────────────────────────────────────────────────────────────────

/// U1 — a due flush that fails keeps the mark, and once the path can be written the next due tick
/// writes the change.
///
/// The witness after the first `settle` (the blocker is still a file and no state file exists)
/// says the write could not land; it cannot tell a failed attempt from no attempt at all. That an
/// attempt was made and failed is witnessed by L1's `failed_writes == 1` in
/// `lab::persistence::tests`, which no `pub` item exposes here; this test's subject is the mark.
#[test]
fn a_failed_save_keeps_the_mark_and_the_next_due_tick_writes_it() {
    let tmp = tempfile::tempdir().unwrap();
    let blocker = tmp.path().join("not-a-dir");
    std::fs::write(&blocker, b"a regular file where the config dir goes").unwrap();
    assert!(
        blocker.is_file(),
        "precondition: a file where the config dir goes"
    );
    let path = blocker.join("cockpit-lab-state.json");
    let mut c = armed(&path);
    choose_macd(&mut c);

    settle(&mut c);
    assert!(
        blocker.is_file() && !path.exists(),
        "witness: the write could not land"
    );
    assert!(
        c.lab_persist.is_dirty(),
        "a failed save keeps the mark (bug-log #262)"
    );

    std::fs::remove_file(&blocker).unwrap();
    settle(&mut c);
    assert!(
        !c.lab_persist.is_dirty(),
        "the retry wrote, and cleared the mark"
    );
    assert_restores_macd(&path);
}

/// U2 — U1's twin on a writable path: the first due tick writes and clears the mark.
#[test]
fn a_writable_path_clears_the_mark_on_the_first_due_tick() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("cockpit-lab-state.json");
    let mut c = armed(&path);
    choose_macd(&mut c);

    settle(&mut c);
    assert!(!c.lab_persist.is_dirty(), "the first due tick wrote");
    assert_restores_macd(&path);
}
