#!/usr/bin/env python3
# /// script
# requires-python = ">=3.9"
# ///
"""ci_test_target_counts.py — each declared `ui` test target must LIST exactly its declared count.

Story 2-63 (lab recipe test harness v0.3), Close (design § 4.5). Bug-log `#190`,
wiring form.

WHY. A test that a cfg compiles out passes in silence. libtest prints
`running 0 tests`, the binary exits 0, and the CI step stays green. A green
step writes no annotation, and this repository's run logs answer HTTP 403
without admin, so from outside a target with 0 tests and a target with 7 look
the same. Story 2-63 removed gates of exactly that shape:

  * `cfg(unix)` kept tests off the Windows leg in `training_log_state_gating.rs`
    (file level) and `cockpit_training_pressed_wiring.rs` (tests 1-3) until
    Wave E2, and in `activity_tape_training_run.rs` (both tests) until Wave E3;
  * `fixtures` cfg gates kept six files off the macOS leg, whose test step
    passes no `--features fixtures`, until Wave E3 (`#![cfg(feature =
    "fixtures")]` in five of them, six item-level `#[cfg]`s in the sixth);
  * `cockpit_live_lab_run_smoke.rs`'s bug-log `#66` fix reaches CI only
    because `yahoo` is a default ui feature (3 of its 7 tests sit under
    `#[cfg(feature = "yahoo")]`).

The waves recorded the Windows half of each port as UNMEASURED. This gate
turns it into a measurement: it reads `cargo test -p ui ... -- --list` from
the build the leg's test step already made and fails unless every target in
`DECLARED` lists exactly the count declared for that leg.

Measured before it was wired: read with `--format run` against the dev box's
full macOS suite log of 2026-11-21 (the tree before Waves E3 and F), the 6 rows
whose count those waves do not change matched, and the 9 whose count they
change were red at their old counts (2, 0, 0, 0, 0, 2, 0, 3 and 0). The parse
also agreed with that log's own totals: 122 test binaries, 1437 tests.

THE COUNTS ARE DECLARED, NOT MEASURED OFF THE SUBJECT. Each one was read off
the source at the stage that ships it: the `#[test]` / `#[tokio::test]` items
that survive the leg's cfg set. Both legs build ui's default features (`live`,
`yahoo`, `binance`, `live-fx`); Windows adds `fixtures`, which no declared file
has a cfg on. Eleven declared files are OS-gated at file level (ADR-0057 D2, pixels
are macOS-canonical), so each declares its count on macOS and 0 on Windows:
`activity_tape_failed_hold_render` (bug-log `#217`),
`plan_export_button_render` and `forward_plan_populated_render` (bug-log `#223`
and `#222`), `lab_custom_range_render` (bug-log `#230`),
`lab_run_mirror_render` (bug-log `#246`), `toast_tray_render` (bug-log
`#298`), `throttled_spinner_render` (bug-log `#303`) and `compare_cell_run_render`
(bug-log `#299`) are `#![cfg(target_os = "macos")]`; `lab_stop_render` (bug-log `#215`) and
`training_exit_render` (bug-log `#263`) are
`#![cfg(all(target_os = "macos", feature = "live"))]`; and `lab_run_activity_render`
(bug-log `#224`) is `#![cfg(all(target_os = "macos", feature = "yahoo", feature =
"binance"))]`. One more,
`bidi_paragraph_separators` (bug-log `#239`), puts `#[cfg(target_os = "macos")]`
on its 4 pixel items only, so Windows lists 4 fewer. The rows make the macOS-only
AD-10 proofs' counts a measurement instead of a silent zero. No other declared
file puts a `target_os`, `unix` or `windows` cfg on a test item (the `cfg(unix)` /
`cfg(windows)` lines left in two of them gate `use` imports only, and
`tests/training_stub/mod.rs`, which `activity_tape_training_run` and
`training_exit_render` include, gates the body of its `exit_with` helper; bug-log
`#263`), so every other row carries the same number for both legs.

PER LEG, ON PURPOSE. The table still names both legs on every row, with no
default and no inheritance. Each column is a claim of its own (the E2/E3 ports
claimed Windows, the E3 `fixtures` ungating claimed macOS), and a future
OS-gated target must state its count on each leg rather than borrow the other
leg's. `--os` picks the column; the CI step passes it explicitly.

It fails when (violation KINDs, each probed by `--self-test`):

  EMPTY       the input holds no `Running` / `Doc-tests` section at all;
  HEADER      a cargo `Running` line this parser cannot read (cargo's format
              moved; every section after it would be misattributed);
  MISSING     a declared target has no section (renamed, deleted, or never ran);
  DUPLICATE   a declared target has two sections;
  INCOMPLETE  a declared target's section has no count line (the binary died
              mid-listing, or the wrong `--format` was passed);
  INCOHERENT  a declared target's section disagrees with itself (two count
              lines, or a summary that does not match the lines listed);
  COUNT       a declared target lists a different number than declared;
  BAD-ROW     a `DECLARED` row lacks a leg, has a non-integer or negative
              count, or has no reason;
  FLOOR       `DECLARED` holds fewer rows than `MIN_DECLARED`.

Undeclared targets are outside this gate's subject: their sections are parsed
(so the declared ones are attributed correctly) and their problems are printed
as notes, never as violations (bug-log `#189`: a gate that fails for reasons
outside its subject reads as broken).

A changed count is not automatically a defect. A test added to a declared file
means raising its row in the same commit; a test that disappeared means finding
out why before lowering it.

INPUT FORMATS.

  --format list (default)  `cargo test -p ui --tests --no-fail-fast -- --list`:
      cargo prints `     Running tests/<name>.rs (<binary>)` (stderr), then
      libtest prints `<test>: test` per test and `N tests, M benchmarks`
      (`1 test`, singular, for one).
  --format run             the log of a normal `cargo test -p ui` run: the count
      is libtest's `running N tests` line. Use it to check the table against a
      dev-box suite log before a push, without a second exec of every binary.

Both forms are read through ANSI colour codes (CI sets `CARGO_TERM_COLOR:
always`), CRLF line ends, and Windows paths (`tests\\x.rs`, `.exe`).

WIRING. `.github/workflows/ci.yml` runs this after each leg's ui test step,
on the file `scripts/ci_run_annotated.sh` tees to
(`$RUNNER_TEMP/ci-annotated-<label>.log`), so the label in the step and the
path it passes here must match. Not in `.githooks/pre-commit`: it needs a cargo
build of every ui test target, which no commit hook here pays for.

Usage:
    scripts/ci_test_target_counts.py --os {macos,windows} [--format {list,run}] <file|->
    scripts/ci_test_target_counts.py --self-test

Exit status: 0 PASS, 1 a violation (or a self-test probe that did not fire),
2 bad usage or an unreadable input.
"""

from __future__ import annotations

import copy
import os
import re
import sys

LEGS = ("macos", "windows")
FORMATS = ("list", "run")

# ── The declaration ───────────────────────────────────────────────────────────
#
# key = the cargo test target name (`crates/ui/tests/<key>.rs`).
# `macos` / `windows` = the number of tests that target holds on that leg.
# `why` = what the count pins, and how it was derived. Required.
DECLARED: dict[str, dict] = {
    # ── Wave E2 (bug-log #66 fix; training ports off `cfg(unix)`) ────────────
    "cockpit_live_lab_run_smoke": {
        "macos": 7,
        "windows": 7,
        "why": "4 unconditional tests + 3 under `#[cfg(feature = \"yahoo\")]` "
               "(`smoke_yahoo_cache_hit` and its two `should_panic` twins, the "
               "bug-log #66 fix). `yahoo` is a default ui feature on both legs; "
               "without it the count is 4.",
    },
    "training_log_state_gating": {
        "macos": 4,
        "windows": 4,
        "why": "3 lifecycle tests + `stub_child_is_rejected_by_libtest`. The file "
               "was `#![cfg(unix)]` until Wave E2, so Windows listed 0.",
    },
    "cockpit_training_pressed_wiring": {
        "macos": 6,
        "windows": 6,
        "why": "Tests 1-3 were `#[cfg(unix)]` (they spawned `sleep`) until Wave E2; "
               "tests 4-5 were not. Wave E2 added test 6, "
               "`stub_child_is_rejected_by_libtest` (5 -> 6).",
    },
    # ── Wave E3 (Windows port; `fixtures` gates removed; lab_run_engine) ─────
    "activity_tape_training_run": {
        "macos": 23,
        "windows": 23,
        "why": "A1-A6, E1-E3, K1, K2, W1, `stub_child_is_rejected_by_libtest` and the "
               "`#[ignore]`d `training_stub::training_stub_child` (which `--list` "
               "includes), bug-log #263 (3 -> 14): the production `TrainingActivity` on a "
               "real bus, a real child posting its exit through the recipe body, the kill "
               "posting none, the binary's wiring; L0-L2 (bug-log #283: a launch the OS "
               "refuses ends its Training activity Failed once, one with no runtime starts "
               "none, one that spawns starts it and is held; 14 -> 17); `live` file gate, no "
               "OS cfg on any test item; 2 -> 3 at Wave E3, when both tests lost their "
               "`#[cfg(unix)]`; S1-S4, L3, W2 (bug-log #285: the Train panel's status records "
               "the first end of a held run, Done / Failed with the exit's reason / Cancelled, "
               "and nothing for an exit after a Cancel or with no run held; a held run says "
               "Training whatever the last end, and its own end replaces it; a refused "
               "launch's strip reason is its activity's; the binary records it as its launch "
               "Err arm's first statement; 17 -> 23).",
    },
    "audit_filter_chip_emits_filter_changed": {
        "macos": 3,
        "windows": 3,
        "why": "`#![cfg(feature = \"fixtures\")]` until Wave E3: the macOS step "
               "passes no `--features fixtures`, so macOS listed 0.",
    },
    "audit_row_opens_modal": {
        "macos": 2,
        "windows": 2,
        "why": "`#![cfg(feature = \"fixtures\")]` until Wave E3 (macOS listed 0).",
    },
    "home_strategies_row_cross_link": {
        "macos": 3,
        "windows": 3,
        "why": "`#![cfg(feature = \"fixtures\")]` until Wave E3 (macOS listed 0).",
    },
    "inspect_strategy_from_leaderboard": {
        "macos": 6,
        "windows": 6,
        "why": "`#![cfg(feature = \"fixtures\")]` until Wave E3 (macOS listed 0).",
    },
    "open_strategy_in_lab": {
        "macos": 4,
        "windows": 4,
        "why": "`#![cfg(feature = \"fixtures\")]` until Wave E3 (macOS listed 0).",
    },
    "strategies_screen_sparkline_replaces_placeholder": {
        "macos": 1,
        "windows": 1,
        "why": "Six item-level `#[cfg(feature = \"fixtures\")]` gates until Wave E3 "
               "(macOS listed 0).",
    },
    "lab_run_engine": {
        "macos": 3,
        "windows": 3,
        "why": "`inner::h3_in_memory_equals_cached_disk` + (bug-log #212, 1 -> 2) "
               "`inner::every_lab_chip_run_is_read_back_from_its_write_root` + (bug-log "
               "#276, 2 -> 3) `inner::a_tuned_sma_run_is_read_back_only_under_its_windows`, "
               "all under `#[cfg(feature = \"live\")] mod inner`, no OS cfg. Wave E3 "
               "deleted the always-passing `#[cfg(not(feature = \"live\"))]` stub, "
               "so a build without `live` lists 0, not 3.",
    },
    # ── Wave F (the Yahoo preload arm, called off-runtime) ───────────────────
    "spawn_lab_run_yahoo_harness": {
        "macos": 8,
        "windows": 8,
        "why": "6 arm tests + 2 under `#[cfg(feature = \"yahoo\")] mod task_driven` "
               "(6 without `yahoo`). The included `yahoo_arm_support/mod.rs` holds "
               "no test.",
    },
    "lab_runner_ticker_e2e": {
        "macos": 1,
        "windows": 1,
        "why": "`ticker_fires_at_least_3_times_in_1s_window`, rewritten in Wave F "
               "to drive the production arm off-runtime.",
    },
    "lab_runner_cancel_e2e": {
        "macos": 7,
        "windows": 7,
        "why": "The 2 kept names + `stop_during_preload_aborts_preload_task` "
               "(Wave F, 2 -> 3), + tests 4-7 (bug-log #215, 3 -> 7): a preload "
               "Stop and a failed preload landed in the Lab state, an engine "
               "Stop and an engine error through the real `spawn_lab_run` Task. "
               "All four are cross-platform (`live` only).",
    },
    "lab_yahoo_empty_range_classification": {
        "macos": 3,
        "windows": 3,
        "why": "Cases A, B and k2 under `#![cfg(all(feature = \"live\", feature = "
               "\"yahoo\"))]` (Wave F moved the gate from `live` alone).",
    },
    # ── bug-log #217 (the activity tape's purge; the first OS-gated row) ─────
    "activity_tape_failed_hold_render": {
        "macos": 4,
        "windows": 0,
        "why": "T1-T4, the AD-10 pixel proof that a failed activity row is red "
               "inside its 3 s hold and gone after it. `#![cfg(target_os = "
               "\"macos\")]` (ADR-0057 D2), so Windows lists 0 by design; a 0 "
               "on macOS is the silent zero this gate exists to catch.",
    },
    # ── bug-log #215 (a Stop ends Cancelled; the second OS-gated row) ────────
    "lab_stop_render": {
        "macos": 4,
        "windows": 0,
        "why": "R1-R3, the AD-10 pixel proof that a Stop draws \"Cancelled — "
               "Run again\" and no red (with the failed-preload negative control "
               "and the jitter control), + the `#[ignore]` `measure` test, which "
               "`--list` includes. `#![cfg(all(target_os = \"macos\", feature = "
               "\"live\"))]` (ADR-0057 D2), so Windows lists 0 by design.",
    },
    # ── bug-log #231 (layout_invariants: one seed, no separators, recorded labels) ──
    "layout_invariants": {
        "macos": 18,
        "windows": 18,
        "why": "12 layout properties + 6 bug-log #231 tests (separator scan, "
               "free_text two-sided, seed, no persistence, recorded labels laid out "
               "raw, parameter allowlist); the cosmic-text canary was deleted by the "
               "bug-log #239 fix (19 -> 18). No cfg on any item, so both legs list "
               "the same.",
    },
    # ── bug-log #239 (the vendored cosmic-text bidi patch, ADR-0106) ─────────
    "bidi_paragraph_separators": {
        "macos": 19,
        "windows": 15,
        "why": "W1, W2, B1-B3 + 5 parent/child pairs (C1, C2, C3, C3t, C4) on both "
               "legs; + the 2 AD-10 pixel pairs LR-a/LR-b (4 items, item-level "
               "`#[cfg(target_os = \"macos\")]`, ADR-0057 D1), so Windows lists 4 "
               "fewer. The 7 children are `#[ignore]`d (run by their parents in a "
               "child process) and `--list` includes them.",
    },
    # ── bug-log #222 + #223 (the forward plan's provenance header and export gate) ──
    "forward_plan_provenance": {
        "macos": 6,
        "windows": 6,
        "why": "E1-E4 and W1 with no cfg, + E5 under `#[cfg(feature = \"live\")] mod "
               "real_chain` (the real crowned and promoted launch chains). `live` is a "
               "default ui feature on both legs; without it the count is 5, the silent "
               "drop this row catches.",
    },
    "plan_export_button_render": {
        "macos": 3,
        "windows": 0,
        "why": "The 2 Q-HE-6 tests + LR-223 (bug-log #223), the AD-10 pixel proof that "
               "the export button shows only beside the bake-off that crowned the plan. "
               "`#![cfg(target_os = \"macos\")]` (ADR-0057 D2), so Windows lists 0 by "
               "design.",
    },
    "forward_plan_populated_render": {
        "macos": 12,
        "windows": 0,
        "why": "9 tests (populated, negative controls, ADR-0070 Proof 2, RSI, F8, "
               "LR-200b) + LR-222 (bug-log #222), the AD-10 pixel proof that a promoted "
               "plan's header is not the crowned one, + LR-244 (bug-log #244), the AD-10 "
               "proof that a plan draws only under the launch it answers, + LR-244b "
               "(`#[cfg(feature = \"live\")]`, a default feature) that a refused launch "
               "keeps the running plan's budget line. "
               "`#![cfg(target_os = \"macos\")]` (ADR-0057 D2), so Windows lists 0 by "
               "design.",
    },
    # ── bug-log #244 (a forward plan lands only on the launch it answers) ─────
    "forward_launch_ticket": {
        "macos": 11,
        "windows": 11,
        "why": "K1-K6, W1, W2 with no cfg, + R1, R2, R3 under `#[cfg(feature = \"live\")]` "
               "(the reply relay, the ticketed dispatch, and the paper run it starts). "
               "`live` is a default ui feature on both legs; without it the count is 8, "
               "the silent drop this row catches (bug-log #244).",
    },
    # ── bug-log #230 (the Lab's Custom range editor; ADR-0105) ───────────────
    "lab_custom_range_render": {
        "macos": 11,
        "windows": 0,
        "why": "F1, F2, F2b, F3a, F3b, F4, F5, F6, F7, F8, the AD-10 pixel proof that the "
               "Custom editor colours a bound by the run's own parse, draws an "
               "uncommitted edit, keeps the last run drawn through a partial bound, that "
               "the Yahoo cadence badge reads an RFC 3339 range and that a whole RFC 3339 "
               "bound shows in its field (F8, the review round), + the `#[ignore]` "
               "`measure` test, which `--list` includes. `#![cfg(target_os = "
               "\"macos\")]` (ADR-0057 D2), so Windows lists 0 by design. The "
               "`iced_test::Simulator` tests of the same fix (W2, W5, W5b, K1-K4) live in "
               "the lib, which no row declares, and run on both legs.",
    },
    "lab_custom_range_order": {
        "macos": 3,
        "windows": 3,
        "why": "O1-O3, the real `spawn_lab_run` Task on Synthetic, Yahoo and Binance: a "
               "reversed Custom pair is refused by name before any preload, its valid twin "
               "passes the mapper (bug-log #230 review, ADR-0105 D8). "
               "`#![cfg(feature = \"live\")]`, a default ui feature on both legs, no OS "
               "cfg; without `live` the count is 0, the silent drop this row catches.",
    },
    # ── bug-log #250 (navigation into the Lab is saved; ADR-0094 § D2 amended) ──
    "lab_session_saves_navigation": {
        "macos": 19,
        "windows": 19,
        "why": "N1-N15, the dirty mark through `state::update` on a clean cockpit, each with a "
               "witness that is false before the message: Inspect, Open in Lab and a Compare cell "
               "mark it when they change a saved field and not when they open what is shown; the "
               "pair, range, strategy, compare and training-panel controls mark it, a pair re-click "
               "and a compare toggle at the cap do not; a screen switch and a progress tick stay "
               "clean. R1-R4, `persistence::restore` after `update`'s own flush "
               "(`Cockpit::boot(Some(path))`, which arms no session log since bug-log #259) reads "
               "back what Inspect, a Compare cell and Open in Lab opened; a "
               "screen switch writes no file. No cfg on any item, so both legs list the same.",
    },
    # ── bug-log #224 (a Lab run's activities end by its classified outcome) ──
    "activity_tape_lab_run": {
        "macos": 10,
        "windows": 10,
        "why": "A1-A9 + W1, bug-log #224, 3 -> 10: the production "
               "`ui::lab::run_activity::LabRunActivity` on a real bus (start, tick, Stop, and "
               "the end by the classified outcome: Ok and a no-data notice Success, a Stop "
               "Cancelled, an error Failed verbatim), the real `spawn_lab_run` Task with both "
               "activities (A8/A9), and the binary's wiring at the source level (W1). `live` "
               "file gate, A8/A9 under `#[cfg(feature = \"yahoo\")] mod task_driven` (8 "
               "without `yahoo`); no OS cfg. Until #224 it held 3 tests of agent's API and no "
               "row.",
    },
    "lab_run_activity_render": {
        "macos": 5,
        "windows": 0,
        "why": "L1-L4, the AD-10 pixel proof that a no-data run and a Stop draw no activity "
               "row and a failed run draws a red one (bug-log #224), + the `#[ignore]` "
               "`measure`, which `--list` includes. `#![cfg(all(target_os = \"macos\", "
               "feature = \"yahoo\", feature = \"binance\"))]` (ADR-0057 D2; `binance` "
               "implies `live`), so Windows lists 0 by design.",
    },
    # ── bug-log #259 (a test's boot arms no session log; ADR-0096 § D6 amended) ──
    "session_log_replays_66_a4": {
        "macos": 9,
        "windows": 9,
        "why": "Story 6-11's five (AC3's #66 A.4 discrimination pair, the round trip to disk, "
               "AC4's fixture cockpit, AC5's retention) + bug-log #259's four: "
               "`a_test_boot_arms_no_session_log` (`Cockpit::boot(Some(path))` arms no sink and "
               "writes nothing beside its state path), W1 (`cockpit_live.rs` calls "
               "`Cockpit::boot(None)` once and names `session_log` only as the module path, "
               "source level), T5 (`Cockpit::boot` itself in a child process with both XDG homes "
               "redirected: the binaries' boot arms the log, the log-off boot and a test's boot "
               "arm none) and its `#[ignore]`d child `boot_child`, which `--list` includes. No "
               "cfg on any item, so both legs list the same.",
    },
    # ── bug-log #262 (a failed Lab session write keeps its mark and is retried; ADR-0094 amended) ──
    "lab_session_retries_a_failed_save": {
        "macos": 2,
        "windows": 2,
        "why": "U1, U2 through `state::update` on a cockpit armed at a tempdir path: in U1 the "
               "config dir is a regular file, so the due flush fails and the mark survives; "
               "once the file is removed the next due tick writes what `persistence::restore` "
               "reads back. U2, its twin on a writable path, clears the mark on the first due "
               "tick. No cfg on any item, so both legs list the same.",
    },
    # ── bug-log #246 (a Lab run's result is keyed to its requested tuple; ADR-0055 D10); #274 (D10.8) ──
    "lab_run_mirror_keying": {
        "macos": 74,
        "windows": 74,
        "why": "M1-M11 + W1, W2: the production `ui::lab::run_mirror::LabRunMirror` in the "
               "binary's order on a `Cockpit`; a run is keyed to the tuple it was requested "
               "for and drawn only under it, for each of strategy, pair, range and source "
               "changed mid-run; an Err, a released tuple or no request stores nothing; the "
               "rotation and the delta pairing; and the binary's and the Lab view's wiring at "
               "the source level, the binary's call and markers return by position; K1-K9 + "
               "W3 + W4 (bug-log #278): the Lab chart's coin is the Lab's pair through "
               "`screens::lab::chart_pair` after every pair writer and both binaries' boot, the "
               "view reads it once, and neither binary's production code writes the pair "
               "(13 -> 24); O1-O12 + W5 (bug-log #274): a run's outcome (error, notice, Stop) "
               "and the Run button's Retry or Cancelled are drawn only while the tuple its run "
               "was requested for is on screen, for each of strategy, pair, range and source "
               "changed mid-run and a Compare run the door drops, again when it comes back, "
               "never for a completion with no run in flight, kept by a refused request and "
               "cleared by an accepted one, keyed to the same tuple as the run's result; the "
               "view reads the outcome only through its on-screen accessors and draws the one "
               "Run state `screens::lab::run_state` builds (24 -> 37); F1-F7 + W6, W7 (bug-log "
               "#275): a run's fills carry the id of the result they came from and are drawn "
               "only while that result is on screen, through `Cockpit::chart_markers_on_screen`, "
               "so neither a later run of another tuple nor a same-tuple re-run with no fills "
               "(the review round's F6, F7) draws them; the live ledger's and a seed's carry "
               "none; only the run mirror tags, and the view reads through the gate (37 -> 46); "
               "S1-S8 + W8-W10 (bug-log #276): a run's SMA windows are part of its tuple, so an "
               "edit that changes them hides its result, outcome and fills, one back brings them "
               "back, a bad keystroke keeps the committed window, a mid-run edit stores the run "
               "under the windows it ran and keeps its fills for their return, a strategy that "
               "reads none is not keyed by them, Run runs the windows the key holds, the badge "
               "pairs an SMA A/B, the engine arm that reads them is the one keyed, and the key, "
               "the run, the view and the arms read one definition (46 -> 57); N1-N6 "
               "(bug-logs #337, #338): a run's fills and the live ledger's keep their own "
               "slots, a run with no fills draws none of the ledger's or a seed's, a late "
               "ledger message leaves a run's fills drawn, the ledger's come back when the "
               "result goes or an SMA edit hides it, a failed re-run keeps the earlier run's "
               "fills, and a hovered fill is read from what the Lab draws (57 -> 63); "
               "G1-G5, W11 (bug-log #351): the live strategy's signals are drawn only "
               "while no run's result is on screen, whatever their slot holds, come back "
               "when the result goes or an SMA edit hides it, follow the result on "
               "screen rather than a run's flight or outcome, a hovered signal is "
               "read from what "
               "the Lab draws, and the view reads them only through the gate (63 -> 69); "
               "V1-V4, W12 (bug-log #352): the paper loop's open position is drawn in "
               "the Lab's tile only while no run's result is on screen, whatever its "
               "slot holds, comes back when the result goes or an SMA edit hides it, "
               "follows the result on screen rather than a run's flight or outcome, "
               "and the view reads it only through the gate (69 -> 74). "
               "No cfg on any item, so both legs list the same.",
    },
    "lab_run_mirror_render": {
        "macos": 41,
        "windows": 0,
        "why": "L1-L7, the AD-10 pixel proof that a run completed under its own tuple draws "
               "its KPI strip, curve, Re-run and fills, and that the same run after a mid-run "
               "strategy or pair change draws none of it; L8, L9 (bug-log #279): the same run "
               "after a batched second request draws as if the request never came (8 -> 10); "
               "L10, L11 (bug-log #300): a run request with no pair leaves the Lab "
               "byte-identical with the disabled Run button (ink, no ACCENT), and one with a "
               "pair redraws the Run row (10 -> 12); L12-L18 (bug-log #278): a Compare "
               "press, an empty-cell Run, a split pair and a run after a press draw the cell's "
               "coin, and SelectSymbol keeps a Lab with a pair on its coin (12 -> 19); "
               "L19-L22 (bug-log #274): a failed run draws its red line and Retry under its "
               "own tuple on both layouts, none of it after a mid-run pair change or a Compare "
               "run the door drops, all of it again when its pair comes back, and a no-data "
               "notice draws under its own tuple only (19 -> 23); L23-L25 (bug-log #275): a "
               "strategy change after a completed run draws none of its fills, its strategy "
               "coming back none either, the live ledger's same fills survive, and a same-tuple "
               "re-run with no fills draws none of the earlier run's (the review round's L26) "
               "(23 -> 27); L27-L33 (bug-log #276): an SMA edit after a run draws none of it "
               "unless it keeps the windows, their return redraws it, a mid-run edit draws the "
               "run only under its windows and with its fills, the badge pairs an SMA A/B, a "
               "cold report draws only under its windows, the editor shows for every strategy "
               "that reads them, and only an empty field resets a window (27 -> 34); "
               "L34-L36 (bug-logs #337, #338): a run with no fills draws none of a seed's or "
               "the ledger's fills, and the ledger's come back when the run's result goes or an "
               "SMA edit hides it; L7 rewritten: a late ledger fetch leaves the run's own fills "
               "drawn (34 -> 37); L37, L38 (bug-log #351): a run's result draws none of "
               "the ledger's signals (before or after it, with fills or none, a re-run "
               "in flight beside it included), and a run "
               "an SMA edit hides draws them (37 -> 39); L39, L40 (bug-log #352): a "
               "run's result draws \"—\" under the open-position tile's label whatever the paper "
               "loop holds (a re-run in flight beside it included), and a run an SMA "
               "edit hides draws the paper loop's row (39 -> 41); "
               "+ the `#[ignore]` `measure`, which `--list` includes. "
               "`#![cfg(target_os = \"macos\")]` (ADR-0057 D2), so Windows lists 0 by design.",
    },
    # ── bug-log #263 (the cockpit awaits its training child; ADR-0034, ADR-0042 amended) ──
    "training_exit_render": {
        "macos": 10,
        "windows": 0,
        "why": "T1-T4, the AD-10 pixel proof that a training run that exits 1 draws a red "
               "Training row and either exit returns the Train panel to Train (no Cancel), with "
               "the held run's Cancel as the negative control; T5/T6 (bug-log #283: a launch "
               "that cannot spawn draws a red Training row beside its toast, one that spawns "
               "draws none, its held run's Cancel the populated control; 6 -> 8); T7/T8 "
               "(bug-log #285: a cancelled run draws Cancelled, neither Done nor red nor "
               "Training, after a late exit; a failed run and a refused launch each draw their "
               "own red reason with the header and button row unmoved; T1/T2 now pin the strip, "
               "Failed red and Done FG_2, neither drawn as Training; 8 -> 10), + the "
               "`#[ignore]` `measure` and the included `#[ignore]`d "
               "`training_stub::training_stub_child`, which `--list` includes. "
               "`#![cfg(all(target_os = \"macos\", feature = \"live\"))]` "
               "(ADR-0057 D2), so Windows lists 0 by design.",
    },
    # ── bug-log #279 (a Lab Run press while a run is in flight starts nothing; ADR-0055 D10 amended); #300; #299 ──
    "lab_run_request_guard": {
        "macos": 25,
        "windows": 25,
        "why": "U1, U2, B1, B2, D1, D2, G1-G4, W1: the production door (in flight = "
               "Cockpit::lab_run_inflight, not the cancel handle, with or without a stored "
               "run); a double click on the production Lab view in one Simulator tree delivers "
               "two run requests and a rebuilt view none; state::update ignores the second "
               "(one run_started, the progress kept); the binary's order replayed with the "
               "production door, LabRunMirror, LabRunActivity and update gives one spawn, one "
               "LabRun Start and one held tuple, from idle and on a Re-run, and a press after "
               "the completion starts a second run for Re-run, Retry and Run again; the "
               "binary's door at the source level, by position, as update's only early return "
               "before its observers; D3, G5, W2 (bug-log #300): a request with no strategy or "
               "no pair starts nothing (no run in flight, no run_started, nothing cleared, no "
               "spawn, no LabRun activity) and the request after the selection runs, through "
               "update and in the binary's order; update's arm and both binaries decide a run by "
               "runner::lab_run_config at the source level, the fixtures binary's completion by "
               "position (11 -> 14); U3, C1, C2, D4, G6-G10, W3, W4 (bug-log #299): Compare's "
               "empty-cell press (RunInLabFromCompare, clicked on the production Compare view) "
               "seeds the Lab as the populated cell's press does and chains one LabRunRequested "
               "through runner::lab_run_chained_by, which takes the door, lab_run_config, the "
               "mirror, the activity and update (one run of the cell's tuple, none started while "
               "a run is in flight, one for a double click), the populated press chains nothing, "
               "and both binaries chain it from an update wrapper around update_inner at the "
               "source level (14 -> 25). `live` file gate "
               "(agent); no OS cfg on any item, so both legs list the same.",
    },
    # ── bug-log #298 (a toast card is as tall as its message; ADR-0046 amended) ──
    "toast_tray_render": {
        "macos": 5,
        "windows": 0,
        "why": "T1-T4, the AD-10 pixel proof that a toast card is as tall as its message: the "
               "failed-launch Danger toast, a one-line toast and the compare cap's Warning "
               "stacked above the failed launch each occupy only a bottom-right box above the "
               "status bar, every other pixel byte-identical to the frame without a toast, "
               "each stripe as tall as its card and the newest card where it draws alone, "
               "with the no-toast frame as the negative control, + the `#[ignore]` `measure`, "
               "which `--list` includes. `#![cfg(target_os = \"macos\")]` (ADR-0057 D2), so "
               "Windows lists 0 by design.",
    },
    # ── bug-log #303 (a spinner's first redraw draws phase 0; ADR-0057 D4) ──
    "throttled_spinner_render": {
        "macos": 4,
        "windows": 0,
        "why": "S1-S3, the AD-10 pixel proof that an in-flight Lab draws the same whatever its "
               "tree waited for its first redraw (BODY byte-identical after a 250 ms wait "
               "between the build and the redraw; the dot at three o'clock in both frames) "
               "and that a later redraw still turns the spinner and nothing else (a replay of "
               "the Emulator's draw with two chosen redraw instants), + the `#[ignore]` "
               "`measure`, which `--list` includes. `#![cfg(target_os = \"macos\")]` "
               "(ADR-0057 D2), so Windows lists 0 by design.",
    },
    # ── bug-log #299 (Compare's empty cell runs its tuple; ADR-0055 D10.6) ──
    "compare_cell_run_render": {
        "macos": 5,
        "windows": 0,
        "why": "X1-X4, the AD-10 pixel proof that a click on Compare's empty Run cell draws "
               "the Lab running the cell's tuple (BODY byte-identical to a Lab Run press on the "
               "same tuple) and a click on a populated cell's Sharpe the Lab on the tuple with no "
               "run (the negative control), with the Run-row and tuple detectors proved; X4 (the "
               "review round) that the run's completion draws the cell's stored result as a Lab "
               "Run press's does and one stored under another tuple draws nothing; + the "
               "`#[ignore]` `measure`, which `--list` includes. `#![cfg(target_os = \"macos\")]` "
               "(ADR-0057 D2), so Windows lists 0 by design.",
    },
}

# Non-vacuity floor for the declaration itself: deleting rows must be deliberate.
# Raise it when a row is added; lowering it is a decision, not a fix.
MIN_DECLARED = 37

# ── Parsing ───────────────────────────────────────────────────────────────────

ANSI_RE = re.compile(r"\x1b\[[0-9;?]*[ -/]*[@-~]")
# cargo right-aligns its status word in 12 columns: "     Running", "   Doc-tests".
CARGO_RUNNING_RE = re.compile(r"^ {5}Running ")
HEADER_RE = re.compile(r"^ {5}Running (?:unittests )?(?P<src>\S+) \((?P<bin>[^()]+)\)$")
DOCTEST_RE = re.compile(r"^ {3}Doc-tests (?P<crate>\S+)$")
LIST_LINE_RE = re.compile(r"^(?P<name>\S.*): (?P<kind>test|benchmark)$")
LIST_SUMMARY_RE = re.compile(r"^(?P<tests>\d+) tests?, (?P<benches>\d+) benchmarks?$")
RUN_COUNT_RE = re.compile(r"^running (?P<n>\d+) tests?$")

_TEST_SRC_RE = re.compile(r"(?:^|/)tests/(?P<name>[^/]+?)(?:\.rs|/main\.rs)$")
_BIN_SRC_RE = re.compile(r"(?:^|/)src/bin/(?P<name>[^/]+?)(?:\.rs|/main\.rs)$")
_BENCH_SRC_RE = re.compile(r"(?:^|/)benches/(?P<name>[^/]+?)(?:\.rs|/main\.rs)$")
_EXAMPLE_SRC_RE = re.compile(r"(?:^|/)examples/(?P<name>[^/]+?)(?:\.rs|/main\.rs)$")
_HASH_SUFFIX_RE = re.compile(r"-[0-9a-f]{8,}$")


def target_key(src: str, binary: str) -> str:
    """The cargo target a `Running` line names. Integration tests key by bare name."""
    p = src.replace("\\", "/")
    for rx, prefix in (
        (_TEST_SRC_RE, ""),
        (_BIN_SRC_RE, "bin:"),
        (_BENCH_SRC_RE, "bench:"),
        (_EXAMPLE_SRC_RE, "example:"),
    ):
        m = rx.search(p)
        if m:
            return prefix + m.group("name")
    if p == "src/lib.rs" or p.endswith("/src/lib.rs"):
        return "lib"
    if p == "src/main.rs" or p.endswith("/src/main.rs"):
        stem = binary.replace("\\", "/").rsplit("/", 1)[-1]
        if stem.endswith(".exe"):
            stem = stem[: -len(".exe")]
        return "bin:" + _HASH_SUFFIX_RE.sub("", stem)
    return "other:" + p


class Section:
    __slots__ = ("key", "line_no", "list_tests", "list_benches", "summaries", "runs")

    def __init__(self, key: str, line_no: int) -> None:
        self.key = key
        self.line_no = line_no
        self.list_tests = 0
        self.list_benches = 0
        self.summaries: list[tuple[int, int]] = []
        self.runs: list[int] = []


def parse(text: str) -> tuple[list[Section], list[tuple[int, str]]]:
    """Split cargo's output into one section per test binary.

    Returns the sections in order and every `Running` line that did not parse.
    """
    sections: list[Section] = []
    bad_headers: list[tuple[int, str]] = []
    cur: Section | None = None
    for line_no, raw in enumerate(text.splitlines(), 1):
        line = ANSI_RE.sub("", raw).rstrip("\r").rstrip()
        m = HEADER_RE.match(line)
        if m:
            cur = Section(target_key(m.group("src"), m.group("bin")), line_no)
            sections.append(cur)
            continue
        if CARGO_RUNNING_RE.match(line):
            bad_headers.append((line_no, line.strip()))
            cur = None
            continue
        m = DOCTEST_RE.match(line)
        if m:
            cur = Section("doc-tests:" + m.group("crate"), line_no)
            sections.append(cur)
            continue
        if cur is None:
            continue
        body = line.strip()
        m = LIST_LINE_RE.match(body)
        if m:
            if m.group("kind") == "test":
                cur.list_tests += 1
            else:
                cur.list_benches += 1
            continue
        m = LIST_SUMMARY_RE.match(body)
        if m:
            cur.summaries.append((int(m.group("tests")), int(m.group("benches"))))
            continue
        m = RUN_COUNT_RE.match(body)
        if m:
            cur.runs.append(int(m.group("n")))
    return sections, bad_headers


def section_count(s: Section, fmt: str) -> tuple[int | None, tuple[str, str] | None]:
    """(count, None) or (None, (KIND, why)) for one binary's section."""
    if fmt == "list":
        if not s.summaries:
            hint = (
                " — this section holds a `running N tests` line, so the input looks like a "
                "test run's log: pass `--format run`"
                if s.runs else ""
            )
            return None, (
                "INCOMPLETE",
                "printed no `N tests, M benchmarks` line (the binary died before it "
                f"finished listing){hint}",
            )
        if len(s.summaries) > 1:
            return None, (
                "INCOHERENT",
                f"holds {len(s.summaries)} `N tests, M benchmarks` lines — a `Running` "
                "header between two binaries was not recognised",
            )
        tests, benches = s.summaries[0]
        if tests != s.list_tests or benches != s.list_benches:
            return None, (
                "INCOHERENT",
                f"its summary says {tests} test(s) and {benches} benchmark(s), but "
                f"{s.list_tests} `: test` and {s.list_benches} `: benchmark` line(s) "
                "were listed",
            )
        return tests, None
    if not s.runs:
        hint = (
            " — this section holds a `N tests, M benchmarks` line, so the input looks "
            "like `--list` output: drop `--format run`"
            if s.summaries else ""
        )
        return None, (
            "INCOMPLETE",
            f"printed no `running N tests` line (the binary did not start){hint}",
        )
    if len(s.runs) > 1:
        return None, (
            "INCOHERENT",
            f"holds {len(s.runs)} `running N tests` lines — a `Running` header was "
            "not recognised, or a test printed one",
        )
    return s.runs[0], None


def table_violations(table: dict[str, dict[str, object]]) -> list[tuple[str, str, str]]:
    out: list[tuple[str, str, str]] = []
    for key in sorted(table):
        row = table[key]
        if not re.fullmatch(r"[A-Za-z0-9_]+", key):
            out.append(("BAD-ROW", key, "the key is not a cargo test target name"))
        unknown = sorted(set(row) - set(LEGS) - {"why"})
        if unknown:
            out.append(("BAD-ROW", key, f"unknown field(s) {unknown}"))
        for leg in LEGS:
            v = row.get(leg)
            if not isinstance(v, int) or isinstance(v, bool) or v < 0:
                out.append(
                    ("BAD-ROW", key, f"`{leg}` must be a count (int >= 0) for every leg; got {v!r}")
                )
        if not str(row.get("why", "")).strip():
            out.append(("BAD-ROW", key, "no `why`: a declared count with no stated subject"))
    if len(table) < MIN_DECLARED:
        out.append(
            ("FLOOR", "-", f"the table declares {len(table)} target(s); the floor is "
                           f"{MIN_DECLARED}. Rows were deleted, or the floor must move "
                           "deliberately")
        )
    return out


def check(
    text: str,
    leg: str,
    fmt: str,
    table: dict[str, dict[str, object]] | None = None,
) -> tuple[list[tuple[str, str, str]], list[str], dict[str, object]]:
    """Return (violations as (KIND, target, message), notes, stats)."""
    table = DECLARED if table is None else table
    violations = table_violations(table)
    notes: list[str] = []
    sections, bad_headers = parse(text)
    stats: dict[str, object] = {"sections": len(sections), "matched": {}}
    for line_no, line in bad_headers:
        violations.append(
            ("HEADER", "-", f"line {line_no}: cargo `Running` line not understood: {line!r}")
        )
    if not sections:
        violations.append(
            ("EMPTY", "-", "no `Running` or `Doc-tests` section in the input: it is empty, "
                           "truncated before the first binary, or not cargo test output")
        )
        return violations, notes, stats

    by_key: dict[str, list[Section]] = {}
    for s in sections:
        by_key.setdefault(s.key, []).append(s)
    total = 0
    for s in sections:
        n, _ = section_count(s, fmt)
        total += n or 0
    stats["tests"] = total

    matched: dict[str, int] = {}
    for target in sorted(table):
        want = table[target].get(leg)
        found = by_key.get(target, [])
        if not found:
            violations.append(
                ("MISSING", target, f"no `Running tests/{target}.rs` section: the target "
                                    "was renamed or deleted, or its binary never ran")
            )
            continue
        if len(found) > 1:
            lines = ", ".join(str(s.line_no) for s in found)
            violations.append(
                ("DUPLICATE", target, f"{len(found)} sections (lines {lines}); the input "
                                      "concatenates two runs, or two packages were tested")
            )
            continue
        n, problem = section_count(found[0], fmt)
        if problem is not None:
            violations.append((problem[0], target, f"section at line {found[0].line_no} {problem[1]}"))
            continue
        if n != want:
            violations.append(
                ("COUNT", target, f"declared {want} on {leg}, listed {n}. A cfg compiled "
                                  "tests out, or tests were added or removed without "
                                  "updating DECLARED")
            )
            continue
        matched[target] = n
    stats["matched"] = matched

    for key in sorted(by_key):
        if key in table:
            continue
        secs = by_key[key]
        if len(secs) > 1:
            notes.append(f"undeclared {key}: {len(secs)} sections")
        for s in secs:
            _, problem = section_count(s, fmt)
            if problem is not None:
                notes.append(f"undeclared {key} (line {s.line_no}): {problem[0]}: {problem[1]}")
    return violations, notes, stats


# ── Output ────────────────────────────────────────────────────────────────────


def _gh_escape(s: str) -> str:
    return s.replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")


def annotate(title: str, lines: list[str], budget: int = 9) -> None:
    """GitHub ANNOTATIONS (readable without admin; logs are 403). ~10 per step."""
    if os.environ.get("GITHUB_ACTIONS") != "true":
        return
    for line in lines[:budget]:
        print(f"::error title={_gh_escape(title)}::{_gh_escape(line)}")
    if len(lines) > budget:
        print(
            f"::error title={_gh_escape(title)}::annotation budget reached — "
            f"{len(lines)} violation(s) in total; see the step log for the rest"
        )


def run_check(path: str, leg: str, fmt: str) -> int:
    try:
        if path == "-":
            text = sys.stdin.read()
        else:
            with open(path, encoding="utf-8", errors="replace") as fh:
                text = fh.read()
    except OSError as e:
        print(f"ci-test-target-counts: cannot read {path!r}: {e}", file=sys.stderr)
        annotate(f"ui test-target counts ({leg})", [f"cannot read {path!r}: {e}"])
        return 2

    violations, notes, stats = check(text, leg, fmt)
    matched = stats.get("matched", {})
    print(
        f"ui test-target counts: leg {leg}, format {fmt}, input {path}: "
        f"{stats.get('sections', 0)} test binaries, {stats.get('tests', 0)} tests"
    )
    for target in sorted(DECLARED):
        if target in matched:
            print(f"  OK        {target:52} {matched[target]}")
    for kind, target, msg in violations:
        print(f"  {kind:9} {target:52} {msg}")
    for note in notes:
        print(f"  note      {note}")
    if violations:
        print(
            f"ci-test-target-counts: FAIL ({len(violations)} violation(s); "
            f"{len(matched)}/{len(DECLARED)} declared targets match on {leg})"
        )
        annotate(
            f"ui test-target counts ({leg})",
            [f"{kind} {target}: {msg}" for kind, target, msg in violations],
        )
        return 1
    print(
        f"ci-test-target-counts: PASS ({len(matched)}/{len(DECLARED)} declared targets "
        f"list exactly their declared count on {leg})"
    )
    return 0


# ── Self-test ─────────────────────────────────────────────────────────────────

ESC = "\x1b"


def _render(
    sections: list[dict[str, object]],
    *,
    fmt: str,
    windows: bool,
    ansi: bool = True,
) -> str:
    """Cargo-shaped output for synthetic binaries.

    Each section: {"src": "tests/x.rs" | "src/lib.rs" | ..., "n": int,
    optional "summary": False (drop the count line), "skew": int (summary
    claims n but lists n - skew lines), "header": str (a raw replacement line)}.
    """
    out: list[str] = [
        "   Compiling ui v0.1.0 (/w/crates/ui)",
        "    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.00s",
    ]
    status = (f"{ESC}[1m{ESC}[92m     Running{ESC}[0m" if ansi else "     Running")
    for i, sec in enumerate(sections):
        src = str(sec["src"])
        n = int(sec["n"])
        stem = src.rsplit("/", 1)[-1].rsplit(".", 1)[0]
        if src.endswith("src/lib.rs"):
            stem = "ui"
        binary = f"target/debug/deps/{stem}-{i:016x}"
        if windows:
            src = src.replace("/", "\\")
            binary = binary.replace("/", "\\") + ".exe"
        unit = "unittests " if src.replace("\\", "/").startswith("src/") else ""
        out.append(str(sec.get("header", f"{status} {unit}{src} ({binary})")))
        if fmt == "list":
            listed = n - int(sec.get("skew", 0))
            for t in range(listed):
                out.append(f"{stem}::case_{t}: test")
            if sec.get("summary", True):
                if n:
                    out.append("")
                out.append(f"{n} {'test' if n == 1 else 'tests'}, 0 benchmarks")
        else:
            out.append("")
            if sec.get("summary", True):
                out.append(f"running {n} {'test' if n == 1 else 'tests'}")
                for t in range(n):
                    out.append(f"test {stem}::case_{t} ... ok")
                out.append("")
                out.append(
                    f"test result: ok. {n} passed; 0 failed; 0 ignored; 0 measured; "
                    "0 filtered out; finished in 0.01s"
                )
            out.append("")
    sep = "\r\n" if windows else "\n"
    return sep.join(out) + sep


def _sections_for(
    leg: str, table: dict[str, dict[str, object]], *, windows: bool
) -> list[dict[str, object]]:
    """The declared targets at their declared counts, among undeclared fillers."""
    secs: list[dict[str, object]] = [
        {"src": "src/lib.rs", "n": 12},
        {"src": "src/bin/cockpit_live.rs", "n": 0},
        {"src": "src/bin/viewer.rs", "n": 2},
    ]
    if windows:
        secs.append({"src": "src/bin/ui-gallery.rs", "n": 0})
    secs.append({"src": "tests/_undeclared_visual.rs", "n": 0 if windows else 5})
    for name in sorted(table):
        secs.append({"src": f"tests/{name}.rs", "n": int(table[name][leg])})
    secs.append({"src": "tests/zz_undeclared_tail.rs", "n": 1})
    return secs


def _replace(secs: list[dict[str, object]], name: str, **kw: object) -> list[dict[str, object]]:
    out = copy.deepcopy(secs)
    for s in out:
        if s["src"] == f"tests/{name}.rs":
            s.update(kw)
            return out
    raise AssertionError(f"self-test fixture has no section for {name}")


def self_test() -> int:
    """Probe the gate. Each perturbation must raise the violation KIND it targets.

    A probe passes only when the expected KIND fires for the expected target and
    the probe's input differs from its control, so an inert probe cannot read OK.
    Every control (macOS list, Windows list, macOS run log) must pass with zero
    violations, which is the other half of each pair.
    """
    print("ci-test-target-counts --self-test")
    rc = 0

    def ok(msg: str) -> None:
        print(f"  OK    {msg}")

    def fail(msg: str) -> None:
        nonlocal rc
        rc = 1
        print(f"  FAIL  {msg}")

    def fires(viol: list[tuple[str, str, str]], kind: str, target: str | None) -> bool:
        return any(k == kind and (target is None or t == target) for k, t, _ in viol)

    # ── The declaration itself ────────────────────────────────────────────────
    own = table_violations(DECLARED)
    if own:
        fail(f"the live DECLARED table has {len(own)} violation(s): {own[0]}")
    else:
        ok(f"control: the live DECLARED table is well-formed ({len(DECLARED)} rows, "
           f"floor {MIN_DECLARED})")

    # ── Controls: every leg/format pair passes clean ──────────────────────────
    controls = {
        ("macos", "list"): _render(_sections_for("macos", DECLARED, windows=False),
                                   fmt="list", windows=False),
        ("windows", "list"): _render(_sections_for("windows", DECLARED, windows=True),
                                     fmt="list", windows=True),
        ("macos", "run"): _render(_sections_for("macos", DECLARED, windows=False),
                                  fmt="run", windows=False),
    }
    # The fixtures must actually carry the quirks they claim to exercise.
    quirks = {
        "ANSI colour on the `Running` lines": all(f"{ESC}[" in t for t in controls.values()),
        "CRLF and backslash paths and `.exe` on Windows":
            "\r\n" in controls[("windows", "list")]
            and "tests\\" in controls[("windows", "list")]
            and ".exe)" in controls[("windows", "list")],
        "a singular `1 test, 0 benchmarks` summary": "\n1 test, 0 benchmarks" in
            controls[("macos", "list")].replace("\r\n", "\n"),
        "a singular `running 1 test` line": "\nrunning 1 test\n" in controls[("macos", "run")],
    }
    for label, present in quirks.items():
        if present:
            ok(f"fixture carries {label}")
        else:
            fail(f"fixture is missing {label}: the controls below would not exercise it")
    for (leg, fmt), text in controls.items():
        viol, _, stats = check(text, leg, fmt)
        if viol:
            fail(f"control {leg}/{fmt} raised {len(viol)} violation(s), first {viol[0]}")
        else:
            ok(f"control {leg}/{fmt}: PASS, {len(stats['matched'])} declared targets "
               f"matched among {stats['sections']} sections")

    # ── Per-target sweeps: wrong count (both directions) and a missing target ─
    for leg, windows in (("macos", False), ("windows", True)):
        base = _sections_for(leg, DECLARED, windows=windows)
        control = _render(base, fmt="list", windows=windows)
        for label, kind, mutate in (
            ("listed one test short", "COUNT",
             lambda n: _replace(base, n, n=int(DECLARED[n][leg]) - 1)),
            ("listed one test over", "COUNT",
             lambda n: _replace(base, n, n=int(DECLARED[n][leg]) + 1)),
            ("absent from the listing", "MISSING",
             lambda n: [s for s in base if s["src"] != f"tests/{n}.rs"]),
        ):
            missed = []
            tried = 0
            for name in sorted(DECLARED):
                if kind == "COUNT" and label.endswith("short") and int(DECLARED[name][leg]) == 0:
                    continue
                tried += 1
                text = _render(mutate(name), fmt="list", windows=windows)
                if text == control:
                    missed.append(f"{name} (inert: the probe changed nothing)")
                    continue
                viol, _, _ = check(text, leg, "list")
                if not fires(viol, kind, name):
                    missed.append(name)
            if missed:
                fail(f"{kind:10} did NOT fire on {leg} for: {', '.join(missed)}")
            else:
                ok(f"{kind:10} fires on {leg} for each of the {tried} declared targets {label}")

    # ── Single probes ─────────────────────────────────────────────────────────
    mac = _sections_for("macos", DECLARED, windows=False)
    mac_list = controls[("macos", "list")]
    first = sorted(DECLARED)[0]
    multi = next(n for n in sorted(DECLARED) if int(DECLARED[n]["macos"]) >= 2)
    singles: list[tuple[str, str, str | None, str, str, str, dict[str, dict[str, object]] | None]] = [
        ("an empty listing", "EMPTY", None, "", "macos", "list", None),
        ("cargo compile noise and no test binary", "EMPTY", None,
         "   Compiling ui v0.1.0 (/w/crates/ui)\n"
         "    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.00s\n",
         "macos", "list", None),
        (f"{multi}'s binary died before its summary", "INCOMPLETE", multi,
         _render(_replace(mac, multi, summary=False), fmt="list", windows=False),
         "macos", "list", None),
        (f"{multi}'s summary disagrees with its listed lines", "INCOHERENT", multi,
         _render(_replace(mac, multi, skew=1), fmt="list", windows=False),
         "macos", "list", None),
        (f"{first} listed twice", "DUPLICATE", first,
         _render(mac + [s for s in mac if s["src"] == f"tests/{first}.rs"],
                 fmt="list", windows=False),
         "macos", "list", None),
        ("a `Running` line without its `(binary)`", "HEADER", None,
         _render(_replace(mac, first, header=f"     Running tests/{first}.rs"),
                 fmt="list", windows=False),
         "macos", "list", None),
        ("a test run's log read as `--list`", "INCOMPLETE", first,
         controls[("macos", "run")], "macos", "list", None),
        ("`--list` output read as a test run's log", "INCOMPLETE", first,
         mac_list, "macos", "run", None),
        (f"a run log where {multi} ran one test short", "COUNT", multi,
         _render(_replace(mac, multi, n=int(DECLARED[multi]["macos"]) - 1),
                 fmt="run", windows=False),
         "macos", "run", None),
    ]

    # The OS dimension, as a two-sided pair: ONE listing, a table whose two
    # columns differ on one row, read once per leg. Only the column changes, so
    # only the column can make the outcomes differ.
    skewed = copy.deepcopy(DECLARED)
    skewed[first]["windows"] = int(skewed[first]["macos"]) + 2
    singles.append(
        ("the windows leg reading a table whose windows column differs", "COUNT", first,
         mac_list.replace("\r\n", "\n"), "windows", "list", skewed)
    )

    bad_leg = copy.deepcopy(DECLARED)
    del bad_leg[first]["windows"]
    singles.append(("a row with no windows count", "BAD-ROW", first, mac_list, "macos", "list", bad_leg))
    bad_neg = copy.deepcopy(DECLARED)
    bad_neg[first]["macos"] = -1
    singles.append(("a negative count", "BAD-ROW", first, mac_list, "macos", "list", bad_neg))
    bad_why = copy.deepcopy(DECLARED)
    bad_why[first]["why"] = "  "
    singles.append(("a row with no reason", "BAD-ROW", first, mac_list, "macos", "list", bad_why))
    shrunk = {k: DECLARED[k] for k in sorted(DECLARED)[: MIN_DECLARED - 1]}
    singles.append(("a table below the floor", "FLOOR", None, _render(
        _sections_for("macos", shrunk, windows=False), fmt="list", windows=False),
        "macos", "list", shrunk))

    for label, kind, target, text, leg, fmt, table in singles:
        viol, _, _ = check(text, leg, fmt, table)
        if fires(viol, kind, target):
            ok(f"{kind:10} fires on: {label}")
        elif viol:
            fail(f"{kind:10} did NOT fire on: {label}; got {viol[0][0]} instead, so the "
                 "branch under test was never reached")
        else:
            fail(f"{kind:10} INERT on: {label}; no violation at all")

    # The other side of the OS pair: the same listing and table on the macOS leg.
    viol, _, _ = check(mac_list, "macos", "list", skewed)
    if viol:
        fail(f"OS pair: the macOS leg should pass on the skewed table; got {viol[0]}")
    else:
        ok("OS pair: the same listing and table PASS on macos (only the column differs)")

    # Undeclared targets are outside the subject: their problems are notes.
    noisy = _render(
        [dict(s, summary=False) if s["src"] == "tests/zz_undeclared_tail.rs" else s for s in mac],
        fmt="list", windows=False,
    )
    viol, notes, _ = check(noisy, "macos", "list")
    if viol:
        fail(f"an undeclared binary's broken listing raised a violation: {viol[0]}")
    elif not notes:
        fail("an undeclared binary's broken listing raised no note either (silent)")
    else:
        ok("an undeclared binary's broken listing is a note, not a violation")

    print(
        "ci-test-target-counts: SELF-TEST PASS"
        if rc == 0
        else "ci-test-target-counts: SELF-TEST FAIL"
    )
    if rc:
        annotate("ui test-target counts self-test", ["a probe did not fire; see the step log"])
    return rc


def main(argv: list[str]) -> int:
    if "--self-test" in argv:
        return self_test()
    leg = fmt = path = None
    fmt = "list"
    it = iter(argv)
    for arg in it:
        if arg == "--os":
            leg = next(it, None)
        elif arg == "--format":
            fmt = next(it, None)
        elif arg in ("-h", "--help"):
            print(__doc__)
            return 0
        elif path is None and (arg == "-" or not arg.startswith("-")):
            path = arg
        else:
            print(f"ci-test-target-counts: unexpected argument {arg!r}", file=sys.stderr)
            return 2
    if leg not in LEGS or fmt not in FORMATS or path is None:
        print(
            "usage: ci_test_target_counts.py --os {macos,windows} [--format {list,run}] <file|->\n"
            "       ci_test_target_counts.py --self-test",
            file=sys.stderr,
        )
        return 2
    return run_check(path, leg, fmt)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
