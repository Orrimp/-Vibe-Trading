//! T-D-N9 — the binary's `Training` activity, end to end (cockpit-activity-status-bar Wave C;
//! ported off `cfg(unix)` by story 2-63 Wave E3; rewritten by bug-log `#263`).
//!
//! ## The subject: the producer, not agent's API
//!
//! Until bug-log `#263` this file ended the activity through the test's own `drop` and
//! `cancel()`, so it pinned a copy of agent's `ActivityHandle` API, and the binary's
//! producer, which lived in `AppState` (no test can build it, ADR-0048 K3 #6), stayed
//! unpinned. And nothing posted `Message::TrainingExited` at all: the binary's arm that would
//! have ended the activity was unreachable, and it would have ended it `Success` whatever the
//! exit status.
//!
//! Since `#263` every test here drives PRODUCTION code:
//! - `ui::lab::trainer::spawn_training_run` (the `Start`), and `spawn_training_child`, which
//!   pumps the child's stdout and stderr into the run's channel and hands the child to a waiter
//!   that sends the exit as the channel's LAST item; dropping the `TrainingHandle` makes the
//!   waiter kill and reap the child and send nothing;
//! - `ui::lab::training_log::stream_impl`, the recipe body that relays a line as
//!   `Message::TrainingLogLine` and the exit as `Message::TrainingExited`;
//! - `ui::lab::training_activity::TrainingActivity` (`hold`, `observe`), the lifecycle the
//!   binary runs: a tick by the run's cumulative row count, `Cancelled` at a Cancel, and the
//!   end by the exit status (`training_exit_outcome`: 0 → `Success`, non-zero →
//!   `Failed("train_tcn exited with code <n>")`), one End per run;
//! - `ui::state::update`, whose `TrainingExited` arm clears `training_inflight` and, since
//!   bug-log `#285`, records the run's end for the Train panel's status strip
//!   (`LabState::end_training_run`: only the first end of a held run);
//! - and, since bug-log `#283`, a launch that fails (L1: the production spawn of a missing
//!   binary, whose `Err` arm ends the activity it started through
//!   `ui::lab::training_activity::end_failed_launch`) and one with no runtime (L2), beside the
//!   launch that spawns (L0);
//! - and, at the source level (W1), the binary's two calls into `TrainingActivity`; since
//!   bug-log `#285` (W2), its launch `Err` arm's first statement,
//!   `LabState::training_launch_failed`.
//!
//! ## The stub children
//!
//! **libtest's 101 (E3).** [`stub_training_config`] points `binary_path` at
//! `std::env::current_exe()`, this test binary. `spawn_training_run` passes `"--config".into(),`
//! and `"--output-dir".into(),` unconditionally, so libtest rejects the argv before it runs any
//! test and exits 101, naming the option on stderr. [`stub_child_is_rejected_by_libtest`]
//! (copied verbatim from `training_log_state_gating.rs`) re-measures that on every run, on both
//! CI legs. The residual (unguarded, as there): an argv with NO option at all would run this
//! whole binary in the child.
//!
//! **Exit 0, exit 1 and hold (E1, E2, K1, K2).** `spawn_training_run` can produce no other
//! code, so `tests/training_stub/mod.rs` re-runs this binary as its own `#[ignore]`d child test
//! (`training_stub::training_stub_child`) through the PRODUCTION `spawn_training_child`. Its
//! `"hold"` mode reads stdin to EOF, so K1 and K2 differ in one dimension only: K1 drops the
//! kill switch and keeps the child's stdin (a held child cannot exit on its own, so only a kill
//! closes its pipes), K2 drops the stdin and keeps the kill switch.
//!
//! ## Tests
//!
//! | test | drive | pins |
//! |---|---|---|
//! | A1 `training_run_activity_emits_start_and_end_success` | `spawn_and_hold`; `TrainingExited(0)` | `[End(Success)]` |
//! | A2 `training_run_activity_emits_end_failed_on_a_nonzero_exit` | A1 with exit 1 (only the status differs) | `[End(Failed("train_tcn exited with code 1"))]` |
//! | A3 `training_run_activity_emits_end_cancelled_on_stop` | `spawn_and_hold`; Cancel, then exit 1 | `[End(Cancelled)]`, then `[]` (one End per run) |
//! | A4 `an_exit_then_a_cancel_ends_the_training_activity_once` | A3 in the other order | `[End(Failed(code 1))]`, then `[]` |
//! | A5 `a_training_activity_that_has_ended_emits_nothing_more` | exit 0, then Cancel, exit 1, a refresh | `[End(Success)]`, then `[]` three times (`#187`) |
//! | A6 `training_run_activity_ticks_with_the_runs_cumulative_row_count` | refreshes of 2, 3, 0 rows; exit; a second run, 1 row | `Tick(2)`, `Tick(5)`, `[]`, `End(Success)`; the second run `Tick(1)` |
//! | E1 `a_child_that_exits_zero_posts_its_exit_last_and_ends_its_run_success` | stub `"0"`, relayed and replayed as the binary does | the marker line, `TrainingExited(0)` last, `training_inflight` cleared, `[End(Success)]`; since `#285` the strip is `strip_for` of that End, `Done` |
//! | E2 `a_child_that_exits_one_posts_its_exit_last_and_ends_its_run_failed` | E1 with `"1"` (only the mode differs) | as E1, `TrainingExited(1)`, `[End(Failed(code 1))]`; the strip `Failed("train_tcn exited with code 1")` (`#285`) |
//! | E3 `the_production_spawn_posts_its_childs_exit_after_its_stderr` | `spawn_training_run` (`#190` wiring) | libtest's `Unrecognized option` line before `TrainingExited(101)`, last; `[End(Failed(code 101))]`; the strip `Failed("train_tcn exited with code 101")`, the PRODUCTION spawn's exit through the production arm (`#285`) |
//! | K1 `dropping_the_training_handle_kills_the_child_and_posts_no_exit` | stub `"hold"`; the handle dropped | the channel closes with no `Exited` (`#187`) |
//! | K2 `a_held_child_that_exits_posts_its_exit_last` | stub `"hold"`; its stdin dropped (K1's twin) | the marker, then `Exited(0)`, last |
//! | L0 `a_training_launch_that_spawns_starts_its_activity_and_holds_it` | `spawn_training_run` of the libtest stub, then `hold` (L1's twin, only the binary differs; L2's twin, only the runtime differs) | `[Start(Training, <label>)]`; the hold ends nothing; the activity is held |
//! | L1 `a_training_launch_that_cannot_spawn_ends_its_activity_failed_once` | `spawn_training_run` of `<tempdir>/train_tcn`, which does not exist (`#283`) | `Err`; `[Start(Training, "Train train_tcn · running"), End(Failed("train_tcn failed to launch: <that Err>"))]`, one End; then, the runtime, the result and the directory dropped, `[]` (`#187`) |
//! | L2 `a_training_launch_without_a_runtime_starts_no_activity` | `spawn_training_run` with no runtime handle (`#283`) | `Err`; `[]` (`#187`: the refusal writes nothing) |
//! | W1 `the_binary_drives_its_training_activity_through_the_ui_type` | `bin/cockpit_live.rs`'s source | `observe(&msg)` once, straight-line to `update`; `hold(activity_handle)` once; no handle of its own |
//! | S1 `a_cancel_then_a_late_exit_leave_the_training_status_cancelled` (`#285`; A3 at the panel) | stub `"hold"` held by a `Cockpit::new()`, the test's own activity held; `TrainingCancelPressed`, then `TrainingExited(1)`, each replayed as the binary does | before: `Running`; after the Cancel: `[End(Cancelled)]` and the strip `strip_for(Cancelled)`; after the late exit: `[]`, the strip still `Cancelled` (not `Failed`), no run held |
//! | S2 `an_exit_then_a_cancel_leave_the_training_status_of_the_exit` (`#285`; S1's twin, only the order differs; A4 at the panel) | the same, exit 1 then Cancel | after the exit: `[End(Failed(code 1))]`, the strip `Failed("train_tcn exited with code 1")`; after the Cancel: `[]`, the strip unchanged |
//! | S3 `an_exit_or_a_cancel_with_no_run_held_leaves_the_training_status_idle` (`#285`, `#187`) | `Cockpit::new()`, no child; the production `update` of `TrainingExited(1)`, then `TrainingCancelPressed` | `Idle` after each |
//! | S4 `a_held_run_says_training_and_its_end_replaces_the_last_status` (`#285`, the reset rule) | two `"hold"` stubs on one runtime: the first held, then exit 1; the second held (as the binary's `Ok` arm leaves it), then exit 0 | `Failed("train_tcn exited with code 1")`; holding the second, `Running`; after its end, `Done` |
//! | L3 `a_training_launch_that_cannot_spawn_sets_the_status_to_its_activitys_reason` (`#285`; L1's twin at the panel) | L1's launch (`HARNESS:` its `Err` and its last event `Failed(reason)`, L1's subject), then `training_launch_failed(&error)` on a fresh cockpit, the binary's `Err` arm's first statement (W2) | before: `Idle`; after: `Failed(reason)`, the tape's own reason |
//! | W2 `the_binary_records_a_refused_training_launch_for_the_status_strip` (`#285`) | `bin/cockpit_live.rs`'s source (`production_flat`, W1's flattening) | `spawn_training_run(` once; `training_launch_failed(` once; `Err(e)=>{self.cockpit.lab_state.training_launch_failed(&e);` once, at the first `Err(e)=>{` after the spawn call |
//! | `stub_child_is_rejected_by_libtest` | — | the 101 E3 relies on, measured on each leg |
//! | `training_stub::training_stub_child` (`#[ignore]`) | — | the stub child |
//!
//! Every wait has a deadline (`recv_timeout`, bug-log `#258`); the L tests wait on nothing (a
//! broadcast send is synchronous). The `Start` of A5, A6, E1 and E2 is the test's own
//! (`HARNESS:`); a `HARNESS:` precondition never counts an End, a
//! `TrainingExited` or a relayed line, because those are the subject.
//!
//! **Clock.** `stub_child_is_rejected_by_libtest`'s 5 s watchdog reads `Instant::now()` (the
//! copy in `training_log_state_gating.rs` and `cockpit_training_pressed_wiring.rs`): a
//! deadline, never a drawn value, and this file renders nothing, so it is outside
//! `scripts/check_no_clocks_in_ui_tests.sh`'s subject. A6 sleeps past agent's 100 ms tick
//! throttle: a sleep, not a read.
//!
//! ## Windows
//!
//! No test item here has an OS cfg; `scripts/ci_test_target_counts.py` declares 23 on both
//! legs (17 before bug-log `#285`). L0 spawns the libtest stub (as E3 does), L1 and L3 attempt
//! a spawn the OS refuses (neither `train_tcn` nor `train_tcn.exe` exists in a fresh temporary
//! directory; its OS text is never a literal), and L2 spawns nothing. E1-E3, K1, K2, S1, S2
//! and S4 run real children there (`std::process::exit`, `std::io::pipe`, `TerminateProcess`):
//! REASONED portable; that they pass there is measured only by a red one writing an
//! annotation (run logs are 403).
//!
//! ## `live` gate
//!
//! `spawn_training_run`, the bus and `TrainingActivity` exist only under `live` (a default
//! feature): `cargo test -p ui --test activity_tape_training_run`.
//!
//! ## T-T4 falsification probe table (bug-log `#263`)
//!
//! Each probe is ONE exact-once replace in production code (`grep -cF` of the OLD text is 1),
//! restored with `cp -p` + `touch` and checked with `cmp`. Runs: (i) `cargo test -p ui --lib --
//! lab::trainer::tests lab::training_log::tests`; (ii) `cargo test -p ui --test
//! activity_tape_training_run --test training_exit_render --test
//! cockpit_training_pressed_wiring --test training_log_state_gating --test
//! training_log_recipe_harness --no-fail-fast`. w1-w3 are the wiring tests
//! `training_pressed_dispatches_spawn`, `training_completed_clears_inflight_and_drops_activity`
//! and `double_press_is_inert`. The red column is what was OBSERVED on 2026-12-12 (each probe restored
//! byte-identical); the bug-log's `#263` entry holds the declared and observed sets by clause.
//!
//! | probe | where | OLD → NEW | red |
//! |---|---|---|---|
//! | T263-P1 | `await_training_exit` | `let _ = tx.send(TrainingOutput::Exited(status));` → `let _ = status;` | U4, E1, E2, E3, K2, T1, T2 |
//! | T263-P2 | `TrainingActivity::exit` | `end_activity(exited, training_exit_outcome(status));` → `drop(exited);` | A2, A4, E2, E3, T1 |
//! | T263-P3 | `training_exit_outcome` | `if status.success() {` → `if status.code().is_some() {` | U1, A2, A4, E2, E3, T1 |
//! | T263-P4 | `training_exit_outcome` | `Some(code) => …fmt_training_exit_code_reason(code),` → `Some(_) => …TRAINING_EXIT_SIGNAL_REASON.to_owned(),` | U1, A2, A4, E2, E3 |
//! | T263-P5 | `training_exit_outcome` | `None => …TRAINING_EXIT_SIGNAL_REASON.to_owned(),` → `None => String::new(),` | U2 |
//! | T263-P6 | `strings.rs` | `format!("train_tcn exited with code {code}")` → `format!("train_tcn exited {code}")` | U1, A2, A4, E2, E3 |
//! | T263-P7 | `observe` | `Message::TrainingCancelPressed => self.cancel(),` → `… => {}` | A3 |
//! | T263-P8 | `cancel` | `cancelled.cancel();` → `cancelled.fail("operator cancel");` | A3 |
//! | T263-P9 | `observe` | `Message::TrainingExited(status) => self.exit(*status),` → `Message::TrainingExited(_) => {}` | A1, A2, A4, A5, A6, E1, E2, E3, w2, T1 |
//! | T263-P10 | `cancel` | `if let Some(cancelled) = self.handle.take() {` → `if let Some(cancelled) = &self.handle {` | A3 |
//! | T263-P11 | `observe` | `Message::TrainingEventsRefreshed(rows) => self.tick(rows.len()),` → `… (_) => {}` | A6 |
//! | T263-P12 | `tick` | `held.tick(self.events);` → `held.tick(u64::try_from(rows).unwrap_or(u64::MAX));` | A6 |
//! | T263-P13 | `hold` | `self.events = 0;` → removed | A6 |
//! | T263-P14 | `is_active` | `self.handle.is_some()` → `false` | A1-A4, E3 (it shares A1-A4's helper), w1 |
//! | T263-P15 | `hold` | `self.handle = handle;` → `drop(handle);` | A1-A6, E1-E3, w1, T1 |
//! | T263-P16 | `await_training_exit` | `let _ = child.start_kill();` → `let _ = &child;` | K1, lib `cancel_handle_drop_kills_child` |
//! | T263-P17 | `TrainingHandle::drop` | `let _ = kill.send(());` → `std::mem::forget(kill);` | K1, lib `cancel_handle_drop_kills_child` |
//! | T263-P18 | `await_training_exit` | `let _ = pump.await;` → `drop(pump);` | U4 |
//! | T263-P19 | `stream_impl` | `TrainingOutput::Exited(status) => Message::TrainingExited(status),` → `… => Message::TrainingLogLine(SmolStr::default()),` | U3, E1, E2, E3, T1, T2 |
//! | T263-P20 | `spawn_training_run` | `spawn_training_child(handle, &mut cmd, line_tx)?` → `…(handle, &mut cmd, std::sync::mpsc::sync_channel(1).0)?` | E3 |
//! | T263-P21 | `tick` | `if rows == 0 {` → `if rows == usize::MAX {` | A6 |
//! | T263-P22 | `cockpit_live.rs` | `self.training_activity.observe(&msg);` → `let _ = &msg;` | W1 |
//! | T263-P23 | `cockpit_live.rs` | `self.training_activity.hold(activity_handle);` → `drop(activity_handle);` | W1 |
//! | T263-P24 | `cockpit_live.rs` | the `observe` statement moved into the `TrainingCancelPressed` branch above it | W1 (straight-line clause) |
//! | T263-P25 | `await_training_exit`, kill branch | `let _ = child.wait().await;` → `if let Ok(s) = child.wait().await { let _ = tx.send(TrainingOutput::Exited(s)); }` | K1, lib `cancel_handle_drop_kills_child` |
//! | T263-P26 | `pump_lines` | the line send → `let _ = (text, is_stderr);` | E1, E2, E3, K2, T1, T2 |
//! | E3-TR-P1 | `spawn_training_run` | `ActivityKind::Training` → `ActivityKind::LabRun` | A1-A4, E3, w3 |
//!
//! Not pinned (recorded): `biased;` (no deterministic test makes both branches ready);
//! `.kill_on_drop(true);` (no test shuts the runtime down mid-run); the `Err` branch of
//! `wait()` (no portable way to make it fail).
//!
//! Since bug-log `#283`, T263-P20's OLD text is `spawn_training_child(handle, &mut cmd,
//! line_tx)` (the `?` became a `match`); its red set is re-observed in the `#283` table below.
//!
//! ## T-T4 falsification probe table (bug-log `#283`)
//!
//! Same protocol as `#263`'s. Run (i) is `cargo test -p ui --lib -- strings::tests
//! lab::trainer::tests lab::training_log::tests`; run (ii) as `#263`'s; T224-P14 adds `--test
//! activity_tape_lab_run --test lab_run_activity_render`. w1, w3 and w5 are the wiring tests
//! `training_pressed_dispatches_spawn`, `double_press_is_inert` and
//! `spawn_failure_surfaces_toast`; T5, T6 are `training_exit_render.rs`'s. The red column is
//! what was OBSERVED on 2026-12-12 (each probe restored byte-identical); the bug-log's `#283`
//! entry holds the declared and observed sets.
//!
//! | probe | where | OLD → NEW | red |
//! |---|---|---|---|
//! | T283-P1 | `spawn_training_run`, the spawn's `Err` arm | `end_failed_launch(failed, &e);` → `drop(failed);` | L1, T5 (w5 stays green: it reads no bus) |
//! | T283-P2 | `end_failed_launch` | `end_activity(launch, ActivityOutcome::Failed(reason));` → `…(launch, ActivityOutcome::Cancelled);` | L1, T5 |
//! | T283-P3 | `strings.rs` | `format!("train_tcn failed to launch: {error}")` → `format!("{error}")` | L1 (T5 stays green: the status bar does not draw the reason; see the `#285` note below) |
//! | T283-P4 | `spawn_training_run`, the runtime check | `let Some(handle) = rt_handle else {` → the same, then a `Training` `Start` dropped at once | L2 |
//! | T283-P5 | `spawn_training_run`, the spawn's `Ok` arm | `Ok(training) => Ok((training, activity_handle)),` → the handle ended through `end_failed_launch(h, "")` and `None` returned | L0, A1-A4, E3, w1, T6 |
//! | T283-H1 | T5 | `let failed = shot(launched(missing));` → `…launched(PathBuf::from(SPAWNABLE))…` | T5 |
//! | T283-H2 | `launched`'s closure | `update(&mut cockpit, Message::ActivityEventReceived(applied));` → `let _ = applied;` | T5 (T6 stays green: the residual its CONTROLS clause covers) |
//! | T283-H3 | `launched`'s closure | `cockpit.lab_state.training_inflight = handle.take();` → `let _ = handle.take();` | T6 |
//! | E3-TR-P1 (re-run) | `spawn_training_run` | `ActivityKind::Training` → `ActivityKind::LabRun` | A1-A4, E3, w3, L0, L1 |
//! | T263-P14 (re-run) | `is_active` | `self.handle.is_some()` → `false` | A1-A4, E3, w1, L0 |
//! | T263-P15 (re-run) | `hold` | `self.handle = handle;` → `drop(handle);` | A1-A6, E1-E3, w1, T1, L0 |
//! | T263-P20 (re-located) | `spawn_training_run` | `spawn_training_child(handle, &mut cmd, line_tx)` → `…(handle, &mut cmd, std::sync::mpsc::sync_channel(1).0)` | E3 |
//! | T224-P14 (re-run) | `run_activity::end_activity` | `ActivityOutcome::Failed(reason) => handle.fail(reason),` → `ActivityOutcome::Failed(_) => {}` | `activity_tape_lab_run` A2, A4, A9; `lab_run_activity_render` L2; L1, T5; and, not declared by the design, A2, A4, E2, E3, T1 (since `#263` a non-zero exit also ends through `end_activity`) |
//! | T263-H2 (re-run) | `training_exit_render.rs`, STATUS | `top: H - BAR_H` → `top: H` | T4, T1, T5 |
//! | T263-H4 (re-run) | `training_exit_render.rs`, CONTROLS | `Band { top: CONTROLS_TOP, rows: CONTROLS_ROWS }` → `Band { top: LOG_TOP, rows: LOG_ROWS }` | T4, T3, T1, T2, T6 |
//!
//! Since bug-log `#285` (re-run 2026-12-12 under `#285`'s run (i)): T283-P3 also reds the lib's
//! U4 and U5 and w5 (`spawn_failure_surfaces_toast`'s strip clause); T5 and T8 stay green (the
//! strip draws the changed reason, still red and still unlike X1's). T283-P1 (the drop ends
//! the activity `Success`) and T283-P2 (→ `Cancelled`) also red L3, at its `HARNESS:` (the
//! last event is not `Failed`); T8 stays green under both (the render copies the binary's
//! first statement, which does not read the bus). All three observed as declared.
//!
//! Not pinned (recorded): the OS part of the spawn error (pinned only as the `Err` the same call
//! returned); a fallible step added later between the `Start` and the spawn's `match` (no test
//! can drive a step that does not exist; the comment at the `match` names the hazard); a panic
//! inside the launch (ADR-0042 D1.3's own branch).
//!
//! ## T-T4 falsification probe table (bug-log `#285`)
//!
//! Same protocol as `#263`'s (each OLD counted once in its file with Python `str.count` and
//! `grep -cF` first; each run showed one `Compiling ui`). Run (i) is `cargo test -p ui --lib
//! --test training_exit_render --test activity_tape_training_run --test
//! cockpit_training_pressed_wiring --test training_log_state_gating --test panel_snapshots
//! --no-fail-fast -- --test-threads=4`; T285-P6 adds `--test activity_tape_lab_run --test
//! forward_launch_config --test lab_run_mirror_keying --test lab_run_request_guard --test
//! session_log_replays_66_a4`, whose source pins stayed green. U1-U5 are the lib's
//! `lab::state::tests`, w5 is the wiring test `spawn_failure_surfaces_toast`, T1-T8 are
//! `training_exit_render.rs`'s. The red column is what was OBSERVED on 2026-12-12 (each probe
//! restored byte-identical), every set as the design declared it; the bug-log's `#285` entry
//! holds both. The H rows are described, not quoted, so each OLD stays once in its file.
//!
//! | probe | where | OLD → NEW | red |
//! |---|---|---|---|
//! | T285-P1 (HEAD's view) | `screens/lab.rs`, the strip | `let status = model.lab_state.training_status();` → `let status = if inflight { TrainingStatus::Running } else { TrainingStatus::Idle };` | T1, T2, T7, T8 (every strip clause); every event and lib test green |
//! | T285-P2 (HEAD's exit arm) | `state.rs`, `TrainingExited` | `.end_training_run(crate::lab::trainer::training_exit_outcome(status));` → `.training_inflight = None;` then `let _ = status;` | E1, E2, E3, S2, S4, T1, T2; S1, T7 and T8 green |
//! | T285-P3 (HEAD's Cancel arm) | `state.rs`, `TrainingCancelPressed` | `.end_training_run(trading_core::ActivityOutcome::Cancelled);` → `.training_inflight = None;` | S1, T7; S2 green |
//! | T285-P4 (no first-end guard) | `end_training_run` | `if self.training_inflight.take().is_some() {` → the same with `\|\| true` | U5, S1, S2, S3, T7 (C's strip red, 78 px) |
//! | T285-P5 (an end beats a held run) | `training_status` | `if held {` → `if held && last.is_none() {` | U1, S4 |
//! | T285-P6 (the binary records nothing) | `cockpit_live.rs`, the launch `Err` arm | `self.cockpit.lab_state.training_launch_failed(&e);` → `let _ = &e;` | W2 only |
//! | T285-P7 (the reason not drawn) | `fmt_training_status_failed` | `TRAINING_STATUS_FAILED_FMT.replace("{}", reason)` → `…replace("{}", &reason[..0])` | U3, T1 (X1's strip `DOWN_500` 26), T8 (L1's 26; X1 and L1 alike) |
//! | T285-P8 (Done drawn red) | the strip's colour | Done → `DOWN_500` | T2 only (`DOWN_500` 17, `FG_2` 0) |
//! | T285-P9 (Failed drawn as Running's colour) | the strip's colour | Failed → `accent` | T1, T8 (`DOWN_500` 0; `ACCENT` 112 and 262) |
//! | T285-P10 (a launch reason unlike the activity's) | `training_launch_failed` | `crate::strings::fmt_training_launch_failed_reason(error),` → `error.to_owned(),` | U4, U5, L3, w5; T8 green |
//! | T285-P11 (Cancelled reads "Idle") | `TrainingStatus::text` | Cancelled → `TRAINING_STATUS_IDLE` | U3, T7 (C's strip = E's) |
//! | T285-P12 (Done drawn as Idle's colour) | the strip's colour | Done → `fg3` | T2 only (`FG_2` 0) |
//! | T285-P13 (Cancelled drawn as Running's colour) | the strip's colour | Running's arm also takes Cancelled | T7 only (`ACCENT` 34) |
//! | T285-P14 (Cancelled drawn as Done's colour) | the strip's colour | Done's arm also takes Cancelled | T7 only (`FG_2` 25) |
//! | T285-H1 | `training_exit_render.rs`, STRIP | the band moved onto the button row's top | T1, T2, T4 (E's strip `ACCENT` 889, `FG_2` 13, the partition), T7, T8; T3 green |
//! | T285-H2 | the C frame | its Cancel message deleted | T7 only (C's strip `DOWN_500` 78) |
//! | T285-H3 | `launched`'s `Err` branch | the binary's first statement replaced by a discard | T8 only (L1's strip `DOWN_500` 0); T5 green |
//! | T285-H4 | BUTTONS | the band moved onto the strip's top | T1, T2, T7, T8 (their button-row identity), T4 (E's `ACCENT` 356, the partition); T3 green (R's clay ≥ 50) |
//! | T285-H5 | this file, `strip_for` | `Success` mapped to `Idle` | E1 only |
//! | T285-H6 | the wiring copy's `Err` arm | its recording call replaced by a discard | w5 only |
//! | T285-H7 | HEADER | zero rows | T4 only (E's header `ACCENT` 0, the partition); T1, T2, T7, T8 green |
//! | T285-R1 (the review's R1: the filing's "clear at the next Train") | `state.rs`, `TrainingPressed`, and `lab/state.rs` | a `clear_training_end` method added beside `training_launch_failed` and called at the end of the arm (two edits) | w5, T8 (L1's strip `DOWN_500` 0: the press reaches the arm in both); everything else green |
//!
//! Not pinned (recorded): "a held run beats an earlier end" at the pixel layer (no frame holds
//! a second run; U1 and S4 pin it); the exact reason text at the pixel layer (U3 and L3 pin
//! it); Done's exact token beyond "`FG_2`-window pixels present, not red, not `ACCENT`";
//! Cancelled's exact token beyond "not `DOWN_500`, not `ACCENT`, not `FG_2`"; Failed's exact
//! token beyond "red" (the render target's `down` counts within ±24 of `DOWN_500`, which also
//! takes `DOWN_400`; the review's R3); the binary's call position beyond W2's "first statement
//! of the first `Err` arm after the spawn".
//!
//! After the review round (2026-12-13), with the wiring sim and the render target's `launched`
//! sending the press through `update` after the copied intercept: T285-R1 was added, and every
//! probe whose region or declared set names w5 or T8 was re-run (T285-P1, P7, P9, P10, H1, H3,
//! H4, H6 and T283-P1, P2, P3); each observed as declared, restored byte-identical.

#![cfg(feature = "live")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "training_stub/mod.rs"]
mod training_stub;

#[path = "source_guard/mod.rs"]
mod source_guard;

use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};

use agent::EventBus;
use agent::activity::{ActivityEvent, ActivityKind, ActivityOutcome, ActivityPhase};
use agent::config::BusConfig;
use smol_str::SmolStr;
use tokio::sync::broadcast::error::TryRecvError;
use trading_core::views::TrainingEventRow;
use training_stub::{
    STUB_LABEL, STUB_MARKER, StubRun, drain_items, drain_messages, exit_with, spawn_stub,
};
use ui::lab::state::TrainingStatus;
use ui::lab::trainer::{
    TrainingConfig, TrainingHandle, TrainingOutput, cancellation_pair, spawn_training_run,
};
use ui::lab::training_activity::TrainingActivity;
use ui::state::{Cockpit, Message, update};

/// The stub `TrainingConfig`: the child is this test binary (see the module doc
/// for why it cannot recurse). The optional flags stay off, so the child's argv
/// is exactly the measured `--config <p> --output-dir <p>`. Neither path is
/// read: the child exits on the unknown `--config` before it could open one.
fn stub_training_config() -> TrainingConfig {
    TrainingConfig {
        binary_path: std::env::current_exe().expect("the test binary's own path"),
        config_path: std::env::temp_dir().join("training-stub-never-read.toml"),
        output_dir: std::env::temp_dir(),
        dry_run: false,
        epochs: None,
        scenario: None,
        audit_db: None,
    }
}

/// The label `spawn_training_run` must give the `Start` event, derived from
/// the fixture (the stub's binary name) through the documented literal shape
/// `Train <binary-name> · running`.
fn expected_training_label() -> String {
    let cfg = stub_training_config();
    let name = cfg
        .binary_path
        .file_name()
        .and_then(|n| n.to_str())
        .expect("utf-8 exe name");
    format!("Train {name} · running")
}

// ── Helpers ──────────────────────────────────────────────────────────────────────

/// One event, reduced to what the tests compare.
#[derive(Debug, Clone, PartialEq)]
enum Ph {
    Start(ActivityKind, String),
    Tick(u64),
    Success,
    Failed(String),
    Cancelled,
}

fn ph(ev: &ActivityEvent) -> Ph {
    match &ev.phase {
        ActivityPhase::Start { .. } => Ph::Start(ev.kind, ev.label.clone()),
        ActivityPhase::Tick { current, .. } => Ph::Tick(*current),
        ActivityPhase::End(ActivityOutcome::Success) => Ph::Success,
        ActivityPhase::End(ActivityOutcome::Failed(r)) => Ph::Failed(r.clone()),
        ActivityPhase::End(ActivityOutcome::Cancelled) => Ph::Cancelled,
    }
}

/// The status strip a run's End leaves (bug-log `#285`): the panel says how the tape ended.
fn strip_for(end: &Ph) -> TrainingStatus<'_> {
    match end {
        Ph::Success => TrainingStatus::Done,
        Ph::Failed(reason) => TrainingStatus::Failed(reason),
        Ph::Cancelled => TrainingStatus::Cancelled,
        other => panic!("HARNESS: {other:?} is not an End"),
    }
}

/// A real bus, its activity sender and a subscriber made before anything is sent.
struct Tape {
    bus: Arc<EventBus>,
    rx: tokio::sync::broadcast::Receiver<ActivityEvent>,
}

impl Tape {
    fn new() -> Self {
        let bus = Arc::new(EventBus::new(&BusConfig::default()));
        let rx = bus.activity().subscribe();
        Self { bus, rx }
    }

    /// Every event sent so far, read until `Empty`. A broadcast send is synchronous, so what a
    /// call sent is here when it returns. `Lagged` or `Closed` is a `HARNESS:` failure.
    fn drain(&mut self) -> Vec<Ph> {
        let mut out = Vec::new();
        loop {
            match self.rx.try_recv() {
                Ok(ev) => out.push(ph(&ev)),
                Err(TryRecvError::Empty) => return out,
                Err(other) => panic!(
                    "HARNESS: the activity drain hit {other:?}: an event was lost or the bus \
                     closed; drained so far {out:?}"
                ),
            }
        }
    }

    /// Start a `Training` activity of the test's own, as the binary's `TrainingPressed` does.
    fn start(&self) -> Option<agent::ActivityHandle> {
        Some(
            self.bus
                .activity()
                .start(ActivityKind::Training, STUB_LABEL),
        )
    }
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

/// The test's own `Start` after a `hold`: `HARNESS:` that it is one `Training` `Start`, and
/// (subject) that the hold sent nothing else.
fn check_own_start(k: &mut Clauses, events: &[Ph], when: &str) {
    assert!(
        matches!(events.first(), Some(Ph::Start(ActivityKind::Training, l)) if l == STUB_LABEL),
        "HARNESS: {when}: the test's own Training Start comes first; got {events:?}"
    );
    k.check(
        events.len() == 1,
        format!("{when}: the hold sent nothing but the test's own Start: {events:?}"),
    );
}

/// `spawn_training_run` (PRODUCTION) on the libtest stub with the bus, then
/// `TrainingActivity::hold`. Subject clauses: the spawn sent exactly one
/// `Start{Training, <label>}`; the hold sent nothing and holds the activity.
fn spawn_and_hold(
    rt: &tokio::runtime::Runtime,
    tape: &mut Tape,
    k: &mut Clauses,
) -> (
    TrainingHandle,
    TrainingActivity,
    std::sync::mpsc::Receiver<TrainingOutput>,
) {
    let (_cancel, cancel_rx) = cancellation_pair();
    let (line_tx, line_rx) = std::sync::mpsc::sync_channel::<TrainingOutput>(256);
    let (handle, activity) = spawn_training_run(
        Some(rt.handle()),
        &stub_training_config(),
        cancel_rx,
        line_tx,
        Some(tape.bus.activity()),
    )
    .unwrap_or_else(|e| panic!("HARNESS: spawn_training_run failed: {e}"));
    let started = tape.drain();
    k.check(
        started == [Ph::Start(ActivityKind::Training, expected_training_label())],
        format!(
            "spawn_training_run sent exactly [Start(Training, {:?})]: {started:?}",
            expected_training_label()
        ),
    );
    let mut act = TrainingActivity::default();
    act.hold(activity);
    let held = tape.drain();
    k.check(held.is_empty(), format!("hold ends nothing: {held:?}"));
    k.check(
        act.is_active(),
        "the activity is held after hold".to_owned(),
    );
    (handle, act, line_rx)
}

/// A `TrainingEventRow` with every field filled.
fn row(epoch: i64) -> TrainingEventRow {
    TrainingEventRow {
        id: SmolStr::new(format!("row-{epoch}")),
        ts: SmolStr::new("2026-12-12T00:00:00.000000Z"),
        run_id: SmolStr::new("run-263"),
        kind: SmolStr::new("epoch"),
        epoch: Some(epoch),
        total_epochs: Some(10),
        train_loss: Some(0.5),
        val_loss: Some(0.6),
        wall_clock_ms: Some(1_000),
        model_revision: None,
        scenario: SmolStr::new("default"),
        seed: 42,
        pid: Some(4_242),
        error_message: None,
    }
}

/// `TrainingEventsRefreshed` with `n` rows.
fn refreshed(n: i64) -> Message {
    Message::TrainingEventsRefreshed((1..=n).map(row).collect())
}

/// Past agent's 100 ms producer-side tick throttle (ADR-0042 D1.4), so a tick is not dropped.
fn past_the_throttle() {
    std::thread::sleep(Duration::from_millis(110));
}

/// Replay `msgs` as the binary does: `TrainingActivity::observe`, then `update`.
fn replay(act: &mut TrainingActivity, cockpit: &mut Cockpit, msgs: &[Message]) {
    for m in msgs {
        act.observe(m);
        update(cockpit, m.clone());
    }
}

/// The relayed lines' texts.
fn lines_of(msgs: &[Message]) -> Vec<String> {
    msgs.iter()
        .filter_map(|m| match m {
            Message::TrainingLogLine(t) => Some(t.to_string()),
            _ => None,
        })
        .collect()
}

/// The exit codes of every relayed `TrainingExited`, and whether the last message is one.
fn exits_of(msgs: &[Message]) -> (Vec<Option<i32>>, Option<Option<i32>>) {
    let exits = msgs
        .iter()
        .filter_map(|m| match m {
            Message::TrainingExited(s) => Some(s.code()),
            _ => None,
        })
        .collect();
    let last = match msgs.last() {
        Some(Message::TrainingExited(s)) => Some(s.code()),
        _ => None,
    };
    (exits, last)
}

// ── A — the production `TrainingActivity` on a real bus ──────────────────────────

/// A1 — a zero exit ends the run's activity `Success` (the production spawn's `Start`, then
/// `TrainingActivity::observe(TrainingExited(0))`).
#[test]
fn training_run_activity_emits_start_and_end_success() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let mut tape = Tape::new();
    let mut k = Clauses::default();
    let (handle, mut act, _rx) = spawn_and_hold(&rt, &mut tape, &mut k);
    act.observe(&Message::TrainingExited(exit_with(0)));
    let ended = tape.drain();
    k.check(
        ended == [Ph::Success],
        format!("exit 0 ends [End(Success)]: {ended:?}"),
    );
    k.check(
        !act.is_active(),
        "the exit released the activity".to_owned(),
    );
    drop(handle);
    k.assert("A1 (bug-log #263): a zero exit ends the Training activity Success");
}

/// A2 — A1's twin, only the status differs: a non-zero exit ends it `Failed` with the code.
#[test]
fn training_run_activity_emits_end_failed_on_a_nonzero_exit() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let mut tape = Tape::new();
    let mut k = Clauses::default();
    let (handle, mut act, _rx) = spawn_and_hold(&rt, &mut tape, &mut k);
    act.observe(&Message::TrainingExited(exit_with(1)));
    let ended = tape.drain();
    k.check(
        ended == [Ph::Failed("train_tcn exited with code 1".to_owned())],
        format!("exit 1 ends [End(Failed(\"train_tcn exited with code 1\"))]: {ended:?}"),
    );
    k.check(
        !act.is_active(),
        "the exit released the activity".to_owned(),
    );
    drop(handle);
    k.assert("A2 (bug-log #263): a non-zero exit ends the Training activity Failed(code)");
}

/// A3 — a Cancel ends the activity `Cancelled` at the press, and a later exit ends nothing
/// (one End per run).
#[test]
fn training_run_activity_emits_end_cancelled_on_stop() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let mut tape = Tape::new();
    let mut k = Clauses::default();
    let (handle, mut act, _rx) = spawn_and_hold(&rt, &mut tape, &mut k);
    act.observe(&Message::TrainingCancelPressed);
    let cancelled = tape.drain();
    k.check(
        cancelled == [Ph::Cancelled],
        format!("the Cancel ends [End(Cancelled)] at the press: {cancelled:?}"),
    );
    k.check(
        !act.is_active(),
        "the Cancel released the activity".to_owned(),
    );
    act.observe(&Message::TrainingExited(exit_with(1)));
    let after = tape.drain();
    k.check(
        after.is_empty(),
        format!("a later exit ends nothing: {after:?}"),
    );
    drop(handle);
    k.assert("A3 (bug-log #263): a Cancel ends the Training activity Cancelled, once");
}

/// A4 — A3's twin, only the order differs: an exit, then a Cancel, ends it once, by the exit.
#[test]
fn an_exit_then_a_cancel_ends_the_training_activity_once() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let mut tape = Tape::new();
    let mut k = Clauses::default();
    let (handle, mut act, _rx) = spawn_and_hold(&rt, &mut tape, &mut k);
    act.observe(&Message::TrainingExited(exit_with(1)));
    let ended = tape.drain();
    k.check(
        ended == [Ph::Failed("train_tcn exited with code 1".to_owned())],
        format!("exit 1 ends [End(Failed(\"train_tcn exited with code 1\"))]: {ended:?}"),
    );
    k.check(
        !act.is_active(),
        "the exit released the activity".to_owned(),
    );
    act.observe(&Message::TrainingCancelPressed);
    let after = tape.drain();
    k.check(
        after.is_empty(),
        format!("a later Cancel ends nothing: {after:?}"),
    );
    drop(handle);
    k.assert("A4 (bug-log #263): an exit then a Cancel end the Training activity once");
}

/// A5 (`#187`: a refusing path writes nothing) — once the activity has ended, a Cancel, an exit
/// and a refresh emit nothing. There is no hold-less case: without a handle the type reaches no
/// bus, so `[]` would hold by construction and pin nothing.
#[test]
fn a_training_activity_that_has_ended_emits_nothing_more() {
    let mut tape = Tape::new();
    let mut k = Clauses::default();
    let mut act = TrainingActivity::default();
    act.hold(tape.start());
    check_own_start(&mut k, &tape.drain(), "after the hold");
    act.observe(&Message::TrainingExited(exit_with(0)));
    let ended = tape.drain();
    k.check(
        ended == [Ph::Success],
        format!("exit 0 ends [End(Success)]: {ended:?}"),
    );
    act.observe(&Message::TrainingCancelPressed);
    let after_cancel = tape.drain();
    k.check(
        after_cancel.is_empty(),
        format!("a Cancel after the end emits nothing: {after_cancel:?}"),
    );
    act.observe(&Message::TrainingExited(exit_with(1)));
    let after_exit = tape.drain();
    k.check(
        after_exit.is_empty(),
        format!("an exit after the end emits nothing: {after_exit:?}"),
    );
    past_the_throttle();
    act.observe(&refreshed(1));
    let after_refresh = tape.drain();
    k.check(
        after_refresh.is_empty(),
        format!("a refresh after the end emits nothing: {after_refresh:?}"),
    );
    k.check(!act.is_active(), "nothing is held at the end".to_owned());
    k.assert("A5 (bug-log #263): an ended Training activity emits nothing more");
}

/// A6 — a refresh ticks the activity with the run's cumulative row count (not the Lab's
/// all-runs ring); an empty refresh ticks nothing; a new run starts from 0.
#[test]
fn training_run_activity_ticks_with_the_runs_cumulative_row_count() {
    let mut tape = Tape::new();
    let mut k = Clauses::default();
    let mut act = TrainingActivity::default();
    act.hold(tape.start());
    check_own_start(&mut k, &tape.drain(), "after the first hold");
    for (n, want) in [(2, vec![Ph::Tick(2)]), (3, vec![Ph::Tick(5)]), (0, vec![])] {
        past_the_throttle();
        act.observe(&refreshed(n));
        let got = tape.drain();
        k.check(
            got == want,
            format!("a refresh of {n} rows emits {want:?}: {got:?}"),
        );
    }
    act.observe(&Message::TrainingExited(exit_with(0)));
    let ended = tape.drain();
    k.check(
        ended == [Ph::Success],
        format!("exit 0 ends [End(Success)]: {ended:?}"),
    );
    act.hold(tape.start());
    check_own_start(&mut k, &tape.drain(), "after the second hold");
    past_the_throttle();
    act.observe(&refreshed(1));
    let second = tape.drain();
    k.check(
        second == [Ph::Tick(1)],
        format!("the second run's first refresh of 1 row emits [Tick(1)]: {second:?}"),
    );
    k.assert("A6 (bug-log #263): the Training tick is the run's cumulative row count");
}

// ── E — a real child posts its exit through the recipe body ──────────────────────

/// E1 and E2: the stub child in `mode`, its stdin closed at once; the test's own `Training`
/// activity held; the relayed messages replayed as the binary does on a cockpit that holds the
/// run's handle.
fn exits_case(mode: &str, code: i32, outcome: &Ph, what: &str) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let mut tape = Tape::new();
    let mut k = Clauses::default();
    let StubRun { handle, rx, stdin } = spawn_stub(&rt, mode);
    drop(stdin);
    let mut act = TrainingActivity::default();
    act.hold(tape.start());
    check_own_start(&mut k, &tape.drain(), "after the hold");
    let msgs = drain_messages(rx);
    let mut cockpit = Cockpit::new();
    cockpit.lab_state.training_inflight = Some(handle);
    replay(&mut act, &mut cockpit, &msgs);
    let lines = lines_of(&msgs);
    let (exits, last) = exits_of(&msgs);
    k.check(
        lines.iter().any(|l| l == STUB_MARKER),
        format!("the pumps relayed the child's marker line {STUB_MARKER:?}: {lines:?}"),
    );
    k.check(
        exits == [Some(code)] && last == Some(Some(code)),
        format!(
            "exactly one TrainingExited, code {code}, and it is the last message: exits \
             {exits:?}, last {last:?}"
        ),
    );
    k.check(
        cockpit.lab_state.training_inflight.is_none(),
        "the replayed exit cleared training_inflight".to_owned(),
    );
    let status = cockpit.lab_state.training_status();
    k.check(
        status == strip_for(outcome),
        format!(
            "the Train strip says how the run ended (bug-log #285): {status:?}, want {:?}",
            strip_for(outcome)
        ),
    );
    let ended = tape.drain();
    k.check(
        ended == [outcome.clone()],
        format!("the replay ends [{outcome:?}]: {ended:?}"),
    );
    k.check(
        !act.is_active(),
        "the exit released the activity".to_owned(),
    );
    k.assert(what);
}

/// E1 — a child that exits 0 posts `TrainingExited(0)` as the run's last message; the replay
/// clears `training_inflight` and ends the run `Success`.
#[test]
fn a_child_that_exits_zero_posts_its_exit_last_and_ends_its_run_success() {
    exits_case(
        "0",
        0,
        &Ph::Success,
        "E1 (bug-log #263): a child that exits 0 posts its exit last and ends its run Success",
    );
}

/// E2 — E1's twin, only the mode differs: exit 1 ends the run `Failed` with its code.
#[test]
fn a_child_that_exits_one_posts_its_exit_last_and_ends_its_run_failed() {
    exits_case(
        "1",
        1,
        &Ph::Failed("train_tcn exited with code 1".to_owned()),
        "E2 (bug-log #263): a child that exits 1 posts its exit last and ends its run Failed",
    );
}

/// E3 (`#190` wiring: `spawn_training_run` → `spawn_training_child`) — the PRODUCTION spawn
/// relays the child's stderr, then its exit (libtest's 101) as the last message, and the
/// replay ends the run `Failed` with the code.
#[test]
fn the_production_spawn_posts_its_childs_exit_after_its_stderr() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let mut tape = Tape::new();
    let mut k = Clauses::default();
    let (handle, mut act, rx) = spawn_and_hold(&rt, &mut tape, &mut k);
    let msgs = drain_messages(rx);
    let mut cockpit = Cockpit::new();
    cockpit.lab_state.training_inflight = Some(handle);
    replay(&mut act, &mut cockpit, &msgs);
    let (exits, last) = exits_of(&msgs);
    let rejected = msgs.iter().position(
        |m| matches!(m, Message::TrainingLogLine(t) if t.contains("Unrecognized option")),
    );
    k.check(
        rejected.is_some_and(|i| i + 1 < msgs.len()),
        format!(
            "libtest's \"Unrecognized option\" line is relayed before the last message (at \
             {rejected:?} of {})",
            msgs.len()
        ),
    );
    k.check(
        exits == [Some(101)] && last == Some(Some(101)),
        format!(
            "exactly one TrainingExited, code 101, and it is the last message: exits {exits:?}, \
             last {last:?}"
        ),
    );
    k.check(
        cockpit.lab_state.training_inflight.is_none(),
        "the replayed exit cleared training_inflight".to_owned(),
    );
    let status = cockpit.lab_state.training_status();
    k.check(
        status == TrainingStatus::Failed("train_tcn exited with code 101"),
        format!(
            "the Train strip says the production spawn's exit failed, with its reason (bug-log \
             #285): {status:?}"
        ),
    );
    let ended = tape.drain();
    k.check(
        ended == [Ph::Failed("train_tcn exited with code 101".to_owned())],
        format!("the replay ends [End(Failed(\"train_tcn exited with code 101\"))]: {ended:?}"),
    );
    k.check(
        !act.is_active(),
        "the exit released the activity".to_owned(),
    );
    k.assert("E3 (bug-log #263): the production spawn posts its child's exit after its stderr");
}

// ── S — the Train panel's status strip (bug-log `#285`) ──────────────────────────

/// The status the cockpit's Train strip would draw, for a clause's text.
fn status_of(cockpit: &Cockpit) -> TrainingStatus<'_> {
    cockpit.lab_state.training_status()
}

/// S1 and S2's run: a held `"hold"` child on its own runtime, the test's own `Training`
/// activity held, and a cockpit holding the run's handle; each [`HeldRun::step`] replays one
/// message as the binary does and returns what the tape received.
struct HeldRun {
    rt: tokio::runtime::Runtime,
    stdin: std::io::PipeWriter,
    rx: std::sync::mpsc::Receiver<TrainingOutput>,
    act: TrainingActivity,
    cockpit: Cockpit,
    tape: Tape,
}

impl HeldRun {
    /// Spawn the stub child in `"hold"`, hold the test's own activity (`HARNESS:` its Start),
    /// and give the cockpit the run's handle, as the binary's `TrainingPressed` leaves it.
    fn new(k: &mut Clauses) -> Self {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let mut tape = Tape::new();
        let StubRun { handle, rx, stdin } = spawn_stub(&rt, "hold");
        let mut act = TrainingActivity::default();
        act.hold(tape.start());
        check_own_start(k, &tape.drain(), "after the hold");
        let mut cockpit = Cockpit::new();
        cockpit.lab_state.training_inflight = Some(handle);
        Self {
            rt,
            stdin,
            rx,
            act,
            cockpit,
            tape,
        }
    }

    /// Replay one message as the binary does; return what the tape received.
    fn step(&mut self, msg: Message) -> Vec<Ph> {
        replay(&mut self.act, &mut self.cockpit, &[msg]);
        self.tape.drain()
    }

    /// The child's stdin, the channel and the runtime go last, after every clause.
    fn finish(self) {
        drop(self.stdin);
        drop(self.rx);
        drop(self.rt);
    }
}

/// S1 (bug-log `#285`; A3 at the panel) — a Cancel ends a held run `Cancelled` on the Train
/// strip, and the exit a child that had already exited relays after it (bug-log `#263`'s
/// residual) finds no run held: the strip stays `Cancelled`, not `Failed`.
#[test]
fn a_cancel_then_a_late_exit_leave_the_training_status_cancelled() {
    let mut k = Clauses::default();
    let mut run = HeldRun::new(&mut k);
    let before = status_of(&run.cockpit);
    k.check(
        before == TrainingStatus::Running,
        format!("a held run says Training: {before:?}"),
    );
    let cancelled = run.step(Message::TrainingCancelPressed);
    k.check(
        cancelled == [Ph::Cancelled],
        format!("the Cancel ends [End(Cancelled)]: {cancelled:?}"),
    );
    let after_cancel = status_of(&run.cockpit);
    k.check(
        after_cancel == strip_for(&Ph::Cancelled),
        format!("the Train strip says the tape's end after the Cancel: {after_cancel:?}"),
    );
    let late = run.step(Message::TrainingExited(exit_with(1)));
    k.check(
        late.is_empty(),
        format!("the late exit ends nothing on the tape: {late:?}"),
    );
    let after_exit = status_of(&run.cockpit);
    k.check(
        after_exit == TrainingStatus::Cancelled,
        format!("the late exit leaves the strip Cancelled, not Failed: {after_exit:?}"),
    );
    k.check(
        run.cockpit.lab_state.training_inflight.is_none(),
        "no run is held at the end".to_owned(),
    );
    run.finish();
    k.assert("S1 (bug-log #285): a Cancel then a late exit leave the Train strip Cancelled");
}

/// S2 (bug-log `#285`; S1's twin, only the order differs; A4 at the panel) — an exit ends a
/// held run `Failed` with its reason on the Train strip, and a later Cancel leaves it so.
#[test]
fn an_exit_then_a_cancel_leave_the_training_status_of_the_exit() {
    let mut k = Clauses::default();
    let mut run = HeldRun::new(&mut k);
    let ended = run.step(Message::TrainingExited(exit_with(1)));
    k.check(
        ended == [Ph::Failed("train_tcn exited with code 1".to_owned())],
        format!("exit 1 ends [End(Failed(\"train_tcn exited with code 1\"))]: {ended:?}"),
    );
    let after_exit = status_of(&run.cockpit);
    k.check(
        after_exit == TrainingStatus::Failed("train_tcn exited with code 1"),
        format!("the Train strip says the exit failed, with its reason: {after_exit:?}"),
    );
    let later = run.step(Message::TrainingCancelPressed);
    k.check(
        later.is_empty(),
        format!("a later Cancel ends nothing on the tape: {later:?}"),
    );
    let after_cancel = status_of(&run.cockpit);
    k.check(
        after_cancel == TrainingStatus::Failed("train_tcn exited with code 1"),
        format!("a later Cancel leaves the strip as the exit left it: {after_cancel:?}"),
    );
    run.finish();
    k.assert("S2 (bug-log #285): an exit then a Cancel leave the Train strip as the exit left it");
}

/// S3 (bug-log `#285`, `#187`: the refusing path writes nothing) — an exit or a Cancel with no
/// run held records nothing: the strip stays `Idle`.
#[test]
fn an_exit_or_a_cancel_with_no_run_held_leaves_the_training_status_idle() {
    let mut k = Clauses::default();
    let mut c = Cockpit::new();
    update(&mut c, Message::TrainingExited(exit_with(1)));
    let after_exit = status_of(&c);
    k.check(
        after_exit == TrainingStatus::Idle,
        format!("an exit with no run held leaves the strip Idle: {after_exit:?}"),
    );
    update(&mut c, Message::TrainingCancelPressed);
    let after_cancel = status_of(&c);
    k.check(
        after_cancel == TrainingStatus::Idle,
        format!("a Cancel with no run held leaves the strip Idle: {after_cancel:?}"),
    );
    k.assert("S3 (bug-log #285): an exit or a Cancel with no run held leaves the Train strip Idle");
}

/// S4 (bug-log `#285`, the reset rule) — a held run says Training whatever the last run's end,
/// and its own end replaces that end. Two `"hold"` children on one runtime: the first ends by
/// exit 1, the second is held (as the binary's `Ok` arm leaves it), then ends by exit 0.
#[test]
fn a_held_run_says_training_and_its_end_replaces_the_last_status() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let mut k = Clauses::default();
    let mut c = Cockpit::new();
    let first = spawn_stub(&rt, "hold");
    c.lab_state.training_inflight = Some(first.handle);
    update(&mut c, Message::TrainingExited(exit_with(1)));
    let after_first = status_of(&c);
    k.check(
        after_first == TrainingStatus::Failed("train_tcn exited with code 1"),
        format!("the first run's end: {after_first:?}"),
    );
    let second = spawn_stub(&rt, "hold");
    c.lab_state.training_inflight = Some(second.handle);
    let holding = status_of(&c);
    k.check(
        holding == TrainingStatus::Running,
        format!("holding the second run says Training, not the first run's end: {holding:?}"),
    );
    update(&mut c, Message::TrainingExited(exit_with(0)));
    let after_second = status_of(&c);
    k.check(
        after_second == TrainingStatus::Done,
        format!("the second run's end replaces the first's: {after_second:?}"),
    );
    drop((first.stdin, first.rx, second.stdin, second.rx));
    drop(rt);
    k.assert("S4 (bug-log #285): a held run says Training and its end replaces the last run's end");
}

// ── K — the kill switch ──────────────────────────────────────────────────────────

/// K1 (`#187`, the kill pin) — dropping the `TrainingHandle` kills the child and posts no exit.
/// The `"hold"` child keeps running until its stdin closes, and the test keeps its stdin until
/// the channel has closed, so only the kill can close the child's pipes.
#[test]
fn dropping_the_training_handle_kills_the_child_and_posts_no_exit() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let StubRun { handle, rx, stdin } = spawn_stub(&rt, "hold");
    drop(handle);
    let items = drain_items(&rx);
    drop(stdin);
    let exits = items
        .iter()
        .filter(|i| matches!(i, TrainingOutput::Exited(_)))
        .count();
    assert_eq!(
        exits, 0,
        "K1 (bug-log #263): dropping the handle must kill the child and post no exit (the \
         channel closed, with its stdin still held); items {items:?}"
    );
}

/// K2 — K1's twin, only which end is dropped differs: the held child's stdin closes, the kill
/// switch is kept, and the child's exit is the last item.
#[test]
fn a_held_child_that_exits_posts_its_exit_last() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let StubRun { handle, rx, stdin } = spawn_stub(&rt, "hold");
    drop(stdin);
    let items = drain_items(&rx);
    drop(handle);
    let mut k = Clauses::default();
    let marker = items
        .iter()
        .any(|i| matches!(i, TrainingOutput::Line(l) if l.text == STUB_MARKER));
    k.check(
        marker,
        format!("the child's marker line {STUB_MARKER:?} was pumped"),
    );
    let exits: Vec<Option<i32>> = items
        .iter()
        .filter_map(|i| match i {
            TrainingOutput::Exited(s) => Some(s.code()),
            TrainingOutput::Line(_) => None,
        })
        .collect();
    let last = match items.last() {
        Some(TrainingOutput::Exited(s)) => Some(s.code()),
        _ => None,
    };
    k.check(
        exits == [Some(0)] && last == Some(Some(0)),
        format!(
            "exactly one Exited, code 0, and it is the last item: exits {exits:?}, last {last:?}"
        ),
    );
    k.assert("K2 (bug-log #263): a held child that exits posts its exit last");
}

// ── L — the launch (bug-log `#283`) ──────────────────────────────────────────────

/// What `spawn_training_run` returns.
type Launched = Result<(TrainingHandle, Option<agent::ActivityHandle>), SmolStr>;

/// The `Failed` reason a launch the OS refuses ends its activity with: the literal prefix, then
/// the `Err` the same call returned (the spawn error, which the binary's toast also shows).
fn launch_failed(error: &str) -> Ph {
    Ph::Failed(format!("train_tcn failed to launch: {error}"))
}

/// The PRODUCTION `spawn_training_run` of `cfg` on `rt` (or on no runtime) with the tape's bus.
/// Returns the call's result and every event it sent: a broadcast send is synchronous, so what
/// the call sent is on the tape when it returns.
fn launch(
    rt: Option<&tokio::runtime::Runtime>,
    tape: &mut Tape,
    cfg: &TrainingConfig,
) -> (Launched, Vec<Ph>) {
    let (_cancel, cancel_rx) = cancellation_pair();
    let (line_tx, _line_rx) = std::sync::mpsc::sync_channel::<TrainingOutput>(256);
    let launched = spawn_training_run(
        rt.map(tokio::runtime::Runtime::handle),
        cfg,
        cancel_rx,
        line_tx,
        Some(tape.bus.activity()),
    );
    (launched, tape.drain())
}

/// L0 (bug-log `#283`; L1's twin, only the binary differs; L2's twin, only the runtime
/// differs) — a launch that spawns starts its `Training` activity, ends nothing, and the
/// handle it returns is held by the PRODUCTION `TrainingActivity::hold`.
#[test]
fn a_training_launch_that_spawns_starts_its_activity_and_holds_it() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let mut tape = Tape::new();
    let mut k = Clauses::default();
    let (launched, events) = launch(Some(&rt), &mut tape, &stub_training_config());
    let Ok((handle, activity)) = launched else {
        panic!("HARNESS: a launch of the libtest stub spawns")
    };
    k.check(
        events == [Ph::Start(ActivityKind::Training, expected_training_label())],
        format!(
            "the launch sent exactly [Start(Training, {:?})]: {events:?}",
            expected_training_label()
        ),
    );
    let mut act = TrainingActivity::default();
    act.hold(activity);
    let held = tape.drain();
    k.check(held.is_empty(), format!("the hold ends nothing: {held:?}"));
    k.check(
        act.is_active(),
        "the launched run's activity is held after hold".to_owned(),
    );
    drop(handle);
    k.assert("L0 (bug-log #283): a Training launch that spawns starts its activity and holds it");
}

/// L1 (bug-log `#283`) — a launch the OS refuses (the binary does not exist) ends the
/// `Training` activity it started `Failed` with the spawn error, exactly once, before the call
/// returns its `Err`. Before the fix the spawn's `?` dropped the handle and Drop ended it
/// `Success`. Then the runtime, the result and the directory are dropped and the tape is read
/// again: nothing more is ever sent (`#187`).
#[test]
fn a_training_launch_that_cannot_spawn_ends_its_activity_failed_once() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = tempfile::tempdir().expect("HARNESS: a fresh temporary directory");
    let missing = dir.path().join("train_tcn");
    assert!(
        !missing.exists(),
        "HARNESS: {} must not exist",
        missing.display()
    );
    let cfg = TrainingConfig {
        binary_path: missing,
        ..stub_training_config()
    };
    let mut tape = Tape::new();
    let mut k = Clauses::default();
    let (launched, events) = launch(Some(&rt), &mut tape, &cfg);
    let Err(error) = launched else {
        panic!("HARNESS: a launch of a missing binary returns Err")
    };
    let want = [
        Ph::Start(
            ActivityKind::Training,
            "Train train_tcn · running".to_owned(),
        ),
        launch_failed(&error),
    ];
    k.check(
        events == want,
        format!(
            "the launch sent exactly one Start and one End, Failed: want {want:?}, got {events:?}"
        ),
    );
    drop(rt);
    drop(error);
    drop(dir);
    let later = tape.drain();
    k.check(
        later.is_empty(),
        format!("nothing more is sent once the runtime, the result and the directory are gone: {later:?}"),
    );
    k.assert(
        "L1 (bug-log #283): a Training launch that cannot spawn ends its activity Failed with the \
         spawn error, once",
    );
}

/// L2 (bug-log `#283`, `#187`: the refusal writes nothing; L0's twin, only the runtime
/// differs) — a launch with no runtime handle returns `Err` before it starts any activity.
/// Its text is not a literal here (bug-log `#288` will move it).
#[test]
fn a_training_launch_without_a_runtime_starts_no_activity() {
    let mut tape = Tape::new();
    let mut k = Clauses::default();
    let (launched, events) = launch(None, &mut tape, &stub_training_config());
    k.check(
        launched.is_err(),
        "a launch with no runtime handle returns Err".to_owned(),
    );
    k.check(
        events.is_empty(),
        format!("a launch with no runtime handle sends nothing: {events:?}"),
    );
    k.assert("L2 (bug-log #283): a Training launch without a runtime starts no activity");
}

/// L3 (bug-log `#285`; L1's twin at the panel) — the reason a refused launch's Train strip
/// draws is the reason its `Training` activity ended with: L1's launch (`HARNESS:` its `Err`
/// and its last event, `Failed`, L1's subject), then the binary's `Err` arm's first statement
/// (pinned there by W2) on a fresh cockpit.
#[test]
fn a_training_launch_that_cannot_spawn_sets_the_status_to_its_activitys_reason() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = tempfile::tempdir().expect("HARNESS: a fresh temporary directory");
    let missing = dir.path().join("train_tcn");
    assert!(
        !missing.exists(),
        "HARNESS: {} must not exist",
        missing.display()
    );
    let cfg = TrainingConfig {
        binary_path: missing,
        ..stub_training_config()
    };
    let mut tape = Tape::new();
    let mut k = Clauses::default();
    let (launched, events) = launch(Some(&rt), &mut tape, &cfg);
    let Err(error) = launched else {
        panic!("HARNESS: a launch of a missing binary returns Err")
    };
    let Some(Ph::Failed(reason)) = events.last() else {
        panic!("HARNESS: the launch's last event is its Failed End (L1's subject); got {events:?}")
    };
    let mut c = Cockpit::new();
    let before = status_of(&c);
    k.check(
        before == TrainingStatus::Idle,
        format!("before the binary's statement the strip is Idle: {before:?}"),
    );
    c.lab_state.training_launch_failed(&error);
    let after = status_of(&c);
    k.check(
        after == TrainingStatus::Failed(reason),
        format!("the strip's reason is the activity's {reason:?}: {after:?}"),
    );
    drop(rt);
    drop(dir);
    k.assert(
        "L3 (bug-log #285): a Training launch that cannot spawn sets the Train strip to its \
         activity's reason",
    );
}

// ── W1, W2 — the binary's wiring ─────────────────────────────────────────────────

/// The binary's source. Reading it makes the file a build input of this target.
const COCKPIT_LIVE_SRC: &str = include_str!("../src/bin/cockpit_live.rs");

/// The binary's production code, flattened (`#224`'s recipe): comments and literals blanked by
/// `source_guard::code_only`, whitespace removed, each byte tagged by its source line, cut at
/// its one `mod tests {` (`HARNESS:`). Returns the text before the cut and the line tags.
fn production_flat() -> (String, Vec<usize>) {
    let code = source_guard::code_only(COCKPIT_LIVE_SRC);
    let mut flat = String::new();
    let mut line_of: Vec<usize> = Vec::new();
    for (n, line) in code.lines().enumerate() {
        for ch in line.chars().filter(|c| !c.is_whitespace()) {
            flat.push(ch);
            line_of.extend(std::iter::repeat_n(n + 1, ch.len_utf8()));
        }
    }
    let cuts: Vec<usize> = flat.match_indices("modtests{").map(|(i, _)| i).collect();
    assert_eq!(
        cuts.len(),
        1,
        "HARNESS: cockpit_live.rs must hold exactly one `mod tests {{`, at line(s) {:?}",
        cuts.iter().map(|&i| line_of[i]).collect::<Vec<_>>()
    );
    flat.truncate(cuts[0]);
    (flat, line_of)
}

/// W1 — the binary drives its `Training` activity through `ui::lab::training_activity` (bug-log
/// `#263`, `#190` wiring): `training_activity.observe(&msg)` once, with nothing but
/// straight-line code (no `{`, `}` or `return`) between it and `ui::live::update_and_dispatch_explain(`,
/// so it is reached by every message the bug-log `#279` door admits (all but a `LabRunRequested`
/// while a Lab run is in flight, which this observer ignores; `lab_run_request_guard.rs` W1 pins
/// that the door is `update`'s only early return before the observers; a count alone would stay
/// green with the call moved into a branch); `training_activity.hold(activity_handle)` once; and
/// no `training_activity_handle`,
/// no `ActivityHandle` and no `r#` (a raw identifier could spell either past a substring
/// match). The straight-line clause names nothing of `#224`'s W1 needle, so the two guards are
/// independent. `#224`'s recipe: comments and literals blanked by `source_guard::code_only`,
/// flattened whitespace-free with each byte tagged by its source line, cut at its one
/// `mod tests {`.
#[test]
fn the_binary_drives_its_training_activity_through_the_ui_type() {
    let (flat, line_of) = production_flat();
    let production = flat.as_str();
    let lines_of = |needle: &str| -> Vec<usize> {
        production
            .match_indices(needle)
            .map(|(i, _)| line_of[i])
            .collect()
    };
    let mut k = Clauses::default();
    for (needle, want) in [
        ("training_activity.observe(&msg)", 1),
        ("training_activity.hold(activity_handle)", 1),
        ("training_activity_handle", 0),
        ("ActivityHandle", 0),
        ("r#", 0),
    ] {
        let hits = lines_of(needle);
        k.check(
            hits.len() == want,
            format!(
                "`{needle}` {} time(s) at line(s) {hits:?}, want {want}",
                hits.len()
            ),
        );
    }
    let observe = "training_activity.observe(&msg);";
    let update_call = "ui::live::update_and_dispatch_explain(";
    let between = production.find(observe).and_then(|at| {
        let from = at + observe.len();
        production[from..]
            .find(update_call)
            .map(|len| (line_of[at], &production[from..from + len]))
    });
    match between {
        Some((line, text)) => k.check(
            !text.contains('{') && !text.contains('}') && !text.contains("return"),
            format!(
                "straight-line from `{observe}` (line {line}) to `{update_call}`: no `{{`, `}}` \
                 or `return` in between: {text:?}"
            ),
        ),
        None => k.check(
            false,
            format!("`{observe}` followed by `{update_call}` exists"),
        ),
    }
    k.assert(
        "W1 (bug-log #263): cockpit_live.rs must drive its Training activity through \
         ui::lab::training_activity::TrainingActivity (hold on TrainingPressed, observe(&msg) \
         once per message the #279 door admits, straight-line before update), not hold or end a \
         handle itself, where no test can see it",
    );
}

/// W2 (bug-log `#285`, `#190` wiring) — the binary records a launch the OS refused for the
/// Train panel's status strip: `training_launch_failed(` once in its production code, as the
/// FIRST statement of the first `Err(e) => {` after its one `spawn_training_run(` call (the
/// launch's `Err` arm, where its Danger toast is queued). L3 pins what the call records.
#[test]
fn the_binary_records_a_refused_training_launch_for_the_status_strip() {
    let (flat, line_of) = production_flat();
    let production = flat.as_str();
    let lines_of = |needle: &str| -> Vec<usize> {
        production
            .match_indices(needle)
            .map(|(i, _)| line_of[i])
            .collect()
    };
    let spawn = "spawn_training_run(";
    let arm = "Err(e)=>{";
    let first_statement = "Err(e)=>{self.cockpit.lab_state.training_launch_failed(&e);";
    let mut k = Clauses::default();
    for needle in [spawn, "training_launch_failed(", first_statement] {
        let hits = lines_of(needle);
        k.check(
            hits.len() == 1,
            format!(
                "`{needle}` {} time(s) at line(s) {hits:?}, want 1",
                hits.len()
            ),
        );
    }
    let launch_arm = production
        .find(spawn)
        .and_then(|at| production[at..].find(arm).map(|off| at + off));
    let recorded = production.find(first_statement);
    k.check(
        launch_arm.is_some() && launch_arm == recorded,
        format!(
            "the first `{arm}` after `{spawn}` (line {:?}) is the arm whose first statement \
             records the refused launch (line {:?})",
            launch_arm.map(|i| line_of[i]),
            recorded.map(|i| line_of[i])
        ),
    );
    k.assert(
        "W2 (bug-log #285): cockpit_live.rs must record a refused training launch for the \
         Train strip as its launch Err arm's first statement",
    );
}

// ── stub_child_is_rejected_by_libtest (a platform measurement) ───────────────

/// Measures the libtest half of the stub child's no-recursion claim (module
/// doc): this test binary, run with an argv of the shape `spawn_training_run`
/// builds (`--config <p> --output-dir <p>`, the paths from
/// [`stub_training_config`]), exits with libtest's usage error before running
/// any test. It runs on both CI legs, so the Windows half of the claim is
/// measured wherever this test runs (story 2-63 Wave E2 follow-up).
///
/// It spawns `std::env::current_exe()` DIRECTLY with that FIXED argv, never
/// through `spawn_training_run`: were production ever to drop every option,
/// that route would recurse inside this very self-test, while the fixed argv
/// cannot. The child gets 5 s; on expiry it is killed and the test fails.
/// The deadline's kill reaches the direct child only: in the hazard it guards
/// (libtest accepting the argv), grandchildren already spawned through
/// `spawn_training_run` would be orphaned.
///
/// A measurement, no probe (story 2-63 AC4): an argv mutation libtest would
/// accept could recurse, so the subject cannot be mutated safely.
#[test]
fn stub_child_is_rejected_by_libtest() {
    let cfg = stub_training_config();
    let mut child = std::process::Command::new(&cfg.binary_path)
        .arg("--config")
        .arg(&cfg.config_path)
        .arg("--output-dir")
        .arg(&cfg.output_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn this test binary as the stub child");
    let deadline = Instant::now() + Duration::from_secs(5);
    while child.try_wait().expect("poll the stub child").is_none() {
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!(
                "the stub child still ran after 5 s, so libtest did not reject its argv \
                 and it may be running this binary's tests (the recursion hazard); killed it"
            );
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let out = child
        .wait_with_output()
        .expect("collect the stub child's output");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "libtest must reject the stub argv (got {:?}; stderr {stderr:?})",
        out.status
    );
    assert_eq!(
        out.status.code(),
        Some(101),
        "libtest's usage error exits 101 (stderr {stderr:?})"
    );
    assert!(
        !stdout.lines().any(|line| line.starts_with("running ")),
        "the stub child must run no test (stdout {stdout:?})"
    );
    assert!(
        stderr.contains("Unrecognized option"),
        "libtest names the unknown option on stderr (got {stderr:?})"
    );
}
