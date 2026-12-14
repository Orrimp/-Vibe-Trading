//! bug-log `#279` and `#300` (ADR-0055 D10, amended) — a Lab Run press while a Lab run is in flight
//! starts nothing: through the production door
//! `ui::lab::runner::is_lab_run_request_while_in_flight`, which `bin/cockpit_live.rs` calls as its
//! `update_inner`'s first statement, and the production `ui::state::update`, whose
//! `LabRunRequested` arm ignores such a request too. Since bug-log `#300`, nor does a press no run
//! can be built for (no strategy or no pair): `update`'s arm, `cockpit_live`'s spawn branch and the
//! fixtures `cockpit`'s synthetic completion all decide by `ui::lab::runner::lab_run_config` (D3,
//! G5, W2). Since bug-log `#299`, Compare's empty-cell "Run" is such a press too: both binaries
//! chain one `LabRunRequested` after it, through `ui::lab::runner::lab_run_chained_by`, from an
//! iced `update` that wraps their `update_inner` (ADR-0055 D10.6), so its run takes the Lab Run
//! press's path whatever `update_inner` returns for the press (U3, C1, C2, D4, G6-G10, W3, W4).
//!
//! ## The bug
//!
//! The Run button is disabled while `Cockpit::lab_run_inflight` is set, but that is decided when
//! the view is built, and iced builds the view again only after `update` has applied the whole
//! event batch (one winit `AboutToWait`, `iced_winit-0.14.0/src/lib.rs:1122-1231`). Two clicks
//! whose events reach one batch both hit the button as it was built enabled, so two
//! `LabRunRequested` arrived. The binary built and spawned a run for each: the second's cancel
//! handle replaced (and so cancelled) the first's, its `LabRun` activity replaced the first's
//! (which ended `Success`), `LabRunMirror` took its tuple, and `update` logged a second
//! `run_started` and cleared the run's progress.
//!
//! ## What this file drives
//!
//! - [`Rig::step`] replays `cockpit_live`'s iced `update`, the wrapper (bug-log `#299`, W3):
//!   `lab_run_chained_by` read first, then [`Rig::step_inner`], then the chained request through
//!   `step` again. [`Rig::step_inner`] replays `update_inner`'s order, each step commented with
//!   the binary's statement: the door (its position is W1's subject); the pre-update
//!   `lab_run_config`; `LabRunMirror::observe`; `LabRunActivity::observe`; `update`; for an
//!   accepted request with a config, the spawn branch's `LabRunActivity::start` (the run is
//!   recorded in `spawned`, not run); a returned markers message through `step` again, as iced
//!   runs the binary's `Task::done` through `AppState::update`.
//! - [`mirror_then_update`] is `lab_run_mirror_keying.rs`'s `step`: the binary's order without
//!   the door, so D1 (b) and U1's prior-run cockpit reach their state without the subject.
//! - D1, D2, D3 and D4 drive `update` alone, as the fixtures binary and every replay test call
//!   it.
//! - [`clicks`] builds the production Lab view (`ui::screens::lab::view`) in one
//!   `iced_test::Simulator` tree and clicks one label on it: one tree, so one batch
//!   (`iced_test-0.14.0/src/simulator.rs:143-196`); [`compare_clicks`] does the same on the
//!   production Compare view (`ui::screens::compare::view`, bug-log `#299`).
//!
//! Base ([`lab`], `lab_run_mirror_render.rs`'s): `test_support::charts_screen_cockpit()`,
//! `Screen::Lab`, strategy `v0.sma`, pair Binance `BTCUSDT`, `Preset(H1_2024)`, the default
//! Synthetic source and `lab_report_roots = Vec::new()`; no `lab_state_path` (nothing is
//! persisted) and no session log but a test's own capture (bug-log `#259`). T_A is that tuple
//! and T_B its ETHUSDT twin, both built with `LabTuple::new` from literals. Expected values are
//! literals (bug-log `#191`), and each pair below differs in one dimension (`#161`). A
//! `HARNESS:` precondition never counts a spawn, a `run_started`, an activity event or a stored
//! tuple: those are the subject.
//!
//! **Declared clock reads of the driven production code.** The tests call no clock (`observe`'s
//! clock is `OffsetDateTime::UNIX_EPOCH`). The `LabRunCompleted` arm reads `SystemTime::now()` and
//! stats the crate-relative `data/yahoo` (`cache_state::probe_summary`); `ActivitySender::start`
//! and an `ActivityHandle` read `Instant::now()` and `now_ms()` (`agent::activity`); the in-flight
//! Lab view's spinner reads no clock (bug-log `#303`; `widgets::throttled_spinner`, built by B2's
//! Simulator). No clause reads `cache_summary`, a `ts_ms`, a timestamp or the spinner. No test
//! spawns a child, waits or writes a file.
//!
//! **Scope.** The binary's spawn branch is reached only through the replay; W1 pins by position
//! that the door runs before it. The plain double-click (no click between the two requests) has
//! no pixel signature: both runs are on one tuple and the state after `[Req, Req]` equals the
//! state after `[Req]`; the drawn half, a pair clicked between the two requests, is
//! `lab_run_mirror_render.rs` L8 and L9. iced_winit's batching is cited, not run: B1 measures
//! `iced_test`'s `Simulator`, which applies every `simulate` to one tree.
//!
//! ## Tests
//!
//! | # | test | what it pins |
//! |---|---|---|
//! | U1 | `the_door_drops_a_run_request_only_while_a_lab_run_is_in_flight` | the door: idle + Req → false; in flight + Req → true; in flight with a stored run (reached) + Req → true; in flight + Stop, an `Err` completion, a progress tick → false each |
//! | U2 | `in_flight_is_the_runs_flag_not_its_cancel_handle` | (a) in flight with no cancel handle (a Stop's window) + Req → true; (b) not in flight with a handle + Req → false |
//! | B1 | `a_double_click_on_run_in_one_view_delivers_two_run_requests` | two clicks on the Lab's enabled "Run" in one Simulator tree publish 2 `LabRunRequested` |
//! | B2 | `a_click_on_run_after_the_view_is_rebuilt_delivers_nothing` | B1's twin, the view rebuilt after the first request: two clicks on "Running…" publish 0 |
//! | D1 | `update_ignores_a_run_request_while_a_lab_run_is_in_flight` | `update` alone, (a) from idle and (b) with a stored run: the second request logs no `run_started` and keeps the run's progress |
//! | D2 | `update_starts_a_second_run_after_the_first_completed` | D1 (a)'s twin with a completion between: two `run_started`, progress and the error cleared |
//! | G1 | `two_run_requests_in_one_batch_start_one_run` | the binary's order, from idle and on a Re-run: one spawn, one `LabRun` Start (no End), one `run_started`; the completion ends that activity and stores the run under T_A |
//! | G2 | `a_run_request_after_the_run_completed_starts_a_second_run` | G1's twin, a completion between, for Re-run, Retry and Run again: a second spawn and Start |
//! | G3 | `a_pair_clicked_between_two_batched_run_requests_leaves_the_run_keyed_to_the_first` | the mirror half: Req, ETH, Req, `Ok`: one BTCUSDT spawn, the run stored under T_A, not drawn, no markers |
//! | G4 | `a_pair_clicked_and_a_run_requested_after_the_completion_runs_the_new_pair` | G3's twin, the completion before the second request: an ETHUSDT run stored under T_B and drawn |
//! | W1 | `the_binary_drops_a_run_request_while_a_lab_run_is_in_flight_at_its_door` | the binary calls the door once, as `update_inner`'s first statement (`update` is `#299`'s wrapper), returning; `update_inner`'s only `return` before its observers; no in-flight read of its own |
//! | D3 | `update_starts_no_run_for_a_request_with_no_strategy_or_no_pair` | bug-log `#300`, `update` alone after a failed run, (a) no pair and (b) no strategy: the request logs no `run_started`, sets no run in flight and keeps the error; after the selection the request starts a run and clears it |
//! | G5 | `a_request_with_no_strategy_or_no_pair_starts_nothing_and_a_later_request_runs` | bug-log `#300`, the binary's order, (a) and (b): the request passes the door and spawns nothing, starts no `LabRun` activity, logs no `run_started`; after the selection the request spawns one BTCUSDT run, whose completion ends its activity and stores it under T_A |
//! | W2 | `every_run_decider_reads_lab_run_config` | bug-log `#300`: `update`'s arm returns when `lab_run_config` is `None` (its one reader in `state.rs`); `cockpit_live` builds its run with it once and spawns only under `if let Some`; the fixtures `cockpit` builds it the same way and posts its one `LabRunCompleted(` inside that `if let`'s block (POS), both names of its summary read from the run it built and nothing from `lab_state` there (SRC); no `r#` in `state.rs` or `cockpit.rs`; each file cut at its last-item `mod tests` |
//! | U3 | `only_the_compare_empty_cell_press_chains_a_lab_run_request` | bug-log `#299`: `lab_run_chained_by` chains `LabRunRequested` after `RunInLabFromCompare` and after nothing else (the populated press on the same tuple, one with no pair, a request, the Lab's own selections) |
//! | C1 | `an_empty_compare_cell_publishes_a_run_of_its_tuple` | bug-log `#299`: the production Compare view's one "Run" cell, clicked in one Simulator tree, publishes one `RunInLabFromCompare` of T_C |
//! | C2 | `a_populated_compare_cell_publishes_an_open_of_its_tuple` | C1's twin on the cell state: no "Run"; a click on "1.42" publishes one `OpenLabFromCompare` of T_C, which chains nothing |
//! | D4 | `the_empty_and_populated_compare_presses_seed_the_same_lab` | bug-log `#299`, `update` alone: both presses leave the Lab screen on T_C, the selected strategy and the Compare range set, nothing in flight, and a Lab `lab_run_config` builds T_C's run for |
//! | G6 | `an_empty_compare_cell_press_runs_its_tuple_once` | bug-log `#299`, the binary's order: the press spawns one T_C run through the chained request (one chain, no drop), one `LabRun` Start, one `run_started`, "Running…"; the completion stores it under T_C, drawn, one `run_finished` |
//! | G7 | `a_populated_compare_cell_press_opens_its_tuple_and_runs_nothing` | G6's twin on the press: the Lab on T_C, no chain, no spawn, no activity, no `run_started`, "Run" |
//! | G8 | `an_empty_compare_cell_press_while_a_lab_run_is_in_flight_starts_no_second_run` | with T_B's run in flight: the press seeds T_C and its chained request is dropped at the door; only T_B was spawned; its completion is stored under T_B, not drawn |
//! | G9 | `an_empty_compare_cell_press_after_the_run_completed_runs_its_tuple` | G8's twin on in flight: after T_B's completion the press spawns T_C's run (a Start, a second `run_started`), stored under T_C, the log paired 2 / 2 |
//! | G10 | `a_double_click_on_an_empty_compare_cell_starts_one_run` | G6's twin on the click count: two presses in one tree, two chained requests, one spawn (one dropped), the log paired 1 / 1 |
//! | W3 | `the_binary_chains_a_lab_run_request_after_an_empty_compare_cell_press` | bug-log `#299`, `cockpit_live`: iced's `update` is the wrapper, whole (`lab_run_chained_by(&msg)` read, `self.update_inner(msg)` once, the request batched with its result); `update_inner(` twice (no other caller); the wiring names `AppState::update`; `lab_run_chained_by(` once, `chained_lab_run` twice, no `RunInLabFromCompare`, no hand-built `Task::done(Message::LabRunRequested` |
//! | W4 | `the_fixtures_binary_chains_a_lab_run_request_after_an_empty_compare_cell_press` | W3 for the fixtures `cockpit`: the same wrapper, the wiring `App::update` |
//!
//! **Pairs (`#161`).** U1's idle and in-flight halves; U1's in-flight and in-flight-with-a-stored
//! -run clauses; B1/B2 (whether the view was rebuilt); D1/D2 and G1/G2 and G3/G4 (whether the
//! first run is in flight at the second request); D1 (a)/(b) and G1's two cases (whether a run
//! is stored). W1's `return` count is two-sided: T279-P5 (0) and T279-P16 (2) red it, the fix
//! holds 1. D3 and G5 (bug-log `#300`) compare each case with its own twin after the selection
//! (no run, then a run), and the two cases differ in which selection is missing; D3's error
//! clause is two-sided within the test (kept by the refused request, cleared by the accepted
//! one, D2's clear).
//!
//! ## bug-log #299
//!
//! [`compare`]`(populated)` is [`lab`] on the Compare screen with one strategy, `pairs_mr_h1`
//! (columns BTCUSDT and ETHUSDT), the Compare range `Preset(Last90d)`, a cached ETHUSDT cell and,
//! with `populated`, a cached BTCUSDT cell: so the BTCUSDT cell is the one "Run" cell or the "1.42"
//! cell, and both name T_C (`pairs_mr_h1` × BTCUSDT × `Last90d`). Its Lab pair is ETHUSDT
//! (`selected_symbol` stays BTCUSDT), so every press changes the Lab's strategy, pair and range and
//! a press arm that drops the pair is seen (T299-P5, P7); `compare_cell_run_render.rs`'s twin holds
//! the same pair, so since bug-log `#278` (the chart draws the Lab's pair) it sees one in pixels
//! too (T278-P5, P6). The Rig's `step`
//! replays `cockpit_live`'s wrapper: `lab_run_chained_by` read first, `step_inner`, then the
//! request through `step` again (iced runs the batch's `Task::done(run_request)` after `update`
//! returns). The Rig recurses depth-first, while iced applies a batch's presses before their
//! chained requests (REASONED); the spawn and drop counts and the final state are the same for
//! every test here, because a press's arm never reads the in-flight flag. Pairs (`#161`): C1/C2
//! (the cell empty or populated), G6/G7 (the press), G8/G9 (a run in flight or completed), G6/G10
//! (one click or two), U3 (the variant on one tuple), D4 (its base differs from T_C in the
//! strategy, the pair, the range and the Compare range), W3/W4's `lab_run_chained_by(` count (0
//! under R2-P9/P11, 2 under R2-P14/P16). W3's declared trade-offs are in its doc. The review
//! round's wrapper (R1) took the chain out of `update_inner`'s control flow: round 1's shape, the
//! chain as the last arm of the binary's else-if chain, could be swallowed by an early return
//! before it with every test green (T299-OS-2, MEASURED); the same edit inside `update_inner`
//! (T299-R2-P23) no longer drops the run.
//!
//! ## T-T4 probes
//!
//! Each is one exact-once replace on the fixed tree, restored with `cp -p` + `touch`. The red
//! sets were MEASURED on 2026-12-12 (bug-log `#279` records the runs); the run is this target
//! with `lab_run_mirror_render`, `lab_run_mirror_keying`, `activity_tape_lab_run`,
//! `lab_stop_button_gating`, `lab_run_cancel`, `lab_run_integration`, `lab_runner_cancel_e2e`,
//! `session_log_replays_66_a4`, `activity_tape_training_run` and `forward_launch_config`.
//!
//! | probe | where | OLD → NEW | red |
//! |---|---|---|---|
//! | T279-P1 | `runner.rs` | the door's `&& cockpit.lab_run_inflight` → `&& false` | U1 (2 in-flight clauses), U2 (a), G1, G3, render L8, L9 |
//! | T279-P2 | `runner.rs` | the door's body → `cockpit.lab_run_inflight` | U1 (3 other-message clauses), G1, G2, G3, G4, render L1, L2, L3, L4, L5, L7, L8, L9 (L4 and L9 by the in-flight spinner alone: every run frame stays in flight, and two in-flight frames differ in the spinner, 7 and 12 RUN px, because `iced_test` delivers `RedrawRequested(Instant::now())` before each snapshot, against the spinner's `CLOCK-OK` premise: bug-log #303; the design had reasoned L4 and L9 green) |
//! | T279-P3 | `state.rs` | `if model.lab_run_inflight {` → `if false {` | D1 |
//! | T279-P4 | `cockpit_live.rs` | the door's `if` → `if false {` | W1 |
//! | T279-P5 | `cockpit_live.rs` | the door's `return iced::Task::none();` → `let _ = ();` | W1 |
//! | T279-P6 | `cockpit_live.rs` | the door's `if` → `if matches!(msg, Message::LabRunRequested) && self.cockpit.lab_run_inflight {` | W1 |
//! | T279-P7 | `cockpit_live.rs` | a `lab_run_mirror.observe` call above the door | W1, `lab_run_mirror_keying` W1 |
//! | T279-P8 | `state.rs` | the arm's guard `\|\| model.lab_state.last_run_error.is_some()` | D2, G2 |
//! | T279-P9 | `state.rs` | the arm's guard `\|\| model.lab_state.last_run_cancelled` | G2, `lab_stop_button_gating::a_stop_completion_is_cancelled_and_a_new_run_clears_it` |
//! | T279-P10 | `runner.rs` | the door `&& (in flight \|\| a stored run)` | G1, G2, G4, render L5 |
//! | T279-P11 | `runner.rs` | the door `&& cockpit.lab_state.run_cancel.is_some()` | U1, U2, G1, G3, render L8, L9 |
//! | T279-P12 | `run_button.rs` | `if is_disabled {` → `if false {` | B2 |
//! | T279-P13 | `runner.rs` | the door `&& in flight && no stored run` | U1, G1 |
//! | T279-P14 | `state.rs` | the arm's guard `&& model.lab_state.last_run_report.is_none()` | D1 |
//! | T279-P15 | `run_button.rs` | `if is_disabled {` → `if true {` | B1 |
//! | T279-P16 | `cockpit_live.rs` | `if false { return iced::Task::none(); }` above the Stop capture | W1 |
//! | T279-H1 | this file, [`Rig::step`] | the door → `if false {` | G1, G3 |
//! | T279-H2 | `lab_run_mirror_render.rs` `step` | the door → `if false {` | render L8, L9 |
//! | T279-H3 | `lab_run_mirror_render.rs` `build` | `Frame::Dp` gains `to_btc()` | render L8 |
//! | T279-H4 | `lab_run_mirror_render.rs` `build` | `Frame::Db` loses `to_btc()` | render L9 |
//! | T279-H5 | B1 | two clicks → one | B1 |
//!
//! T279-P3, P8, P9 and P14 were measured on the `#279` fix tree. `#300` reshaped their anchor
//! `if model.lab_run_inflight {` into `if model.lab_run_inflight` /
//! `|| crate::lab::runner::lab_run_config(&model.lab_state).is_none()` / `{`. On today's tree
//! (MEASURED 2026-12-13, the `#300` review round), each also reds W2's needle 1 (the arm's
//! guard):
//! - P3: `if model.lab_run_inflight` → `if false`; red D1 (a, b), W2 (1).
//! - P8 and P9: their `|| …` term on a new line after the `lab_run_config` line (`||` is
//!   associative, so the term still widens the refusal); P8 red D2, G2, D3 clause 2 in both cases
//!   (the request after the selection follows a failed run), W2 (1); P9 red G2,
//!   `lab_stop_button_gating::a_stop_completion_is_cancelled_and_a_new_run_clears_it`, W2 (1).
//! - P14: its `&&` term must attach to the flag: `if model.lab_run_inflight` →
//!   `if (model.lab_run_inflight && model.lab_state.last_run_report.is_none())`; red D1 (b),
//!   W2 (1). Appended after the `lab_run_config` line it binds as
//!   `inflight || (no config && no report)`, leaves the in-flight refusal whole and reds W2 (1)
//!   alone, D1 green.
//!
//! The T300 probes (bug-log `#300`) were MEASURED on 2026-12-13 on the `#300` fix tree (the
//! bug-log entry records the runs). The run is this target with `lab_run_mirror_render`,
//! `cockpit_live_lab_run_smoke`, `lab_stop_button_gating`, `lab_run_cancel`,
//! `lab_yahoo_empty_range_classification`, `lab_runner_cancel_e2e`, `lab_run_mirror_keying`,
//! `activity_tape_lab_run`, `session_log_replays_66_a4`, `lab_run_integration`, `lab_stop_render`
//! and `lab_run_activity_render`, then the lib's `run_button` tests. W2's needles: 1 the arm's
//! guard, 2 `lab_run_config(` in `state.rs`; 3 `cockpit_live`'s `let lab_run_cfg`, 4 its spawn
//! `else if let`, 5 its `lab_run_config(`; 6 `cockpit.rs`'s `let lab_run_cfg`, 7 its `if let`,
//! 9 `LabRunCompleted(`, 10 `lab_run_requested`; POS the completion inside 7's block; SRC inside
//! that block `strategy_id: run_cfg.` and `symbol: run_cfg.` once each, `lab_state` and
//! `unwrap_or` 0. Needle 8 was `strategy_id: run_cfg.strategy_id,` until the review round, which
//! replaced it with SRC (it pinned a spelling: P6 reddened it, and a `lab_state` fallback for
//! `symbol` passed it); P6 and P16 were measured on SRC. Every red set below is the declared one.
//!
//! | probe | where | OLD → NEW | red |
//! |---|---|---|---|
//! | T300-P1 | `state.rs` | the arm's `\|\| …lab_run_config(&model.lab_state).is_none()` → `\|\| false` (the old arm) | D3 (a, b), G5 (a, b), W2 (1, 2), render L10 (c), `smoke_empty_selection_lifecycle_flags` |
//! | T300-P2 | `state.rs` | the same → `\|\| model.lab_state.tuple().is_none()` (a second definition) | W2 (1, 2) |
//! | T300-P3 | `state.rs` | the same → `\|\| model.lab_state.strategy.is_none()` | D3 (a), G5 (a), W2 (1, 2), render L10 (c) |
//! | T300-P4 | `state.rs` | the same → `\|\| model.lab_state.pair.is_none()` | D3 (b), G5 (b), W2 (1, 2) |
//! | T300-P5 | `cockpit.rs` | `if matches!(msg, Message::LabRunRequested) {` → `if true {` | W2 (6) |
//! | T300-P6 | `cockpit.rs` | `strategy_id: run_cfg.strategy_id,` → `….strategy_id.clone(),` | none (SRC: the same source; it reddened the old needle 8) |
//! | T300-P7 | `cockpit_live.rs` | `lab_run_config(&self.cockpit.lab_state)` → `…lab_state.clone())` | W2 (3) |
//! | T300-P8 | `run_button.rs` | `if !strategy_selected \|\| !pair_selected {` → `if false {` | render L10 (b) (RUN ACCENT(EN) 1531), lib `run_state_disabled_when_selection_incomplete` |
//! | T300-P9 | `cockpit_live.rs` | `} else if let Some(run_cfg) = lab_run_cfg {` → `….clone() {` | W2 (4) |
//! | T300-P10 | `cockpit_live.rs` | a `let _ = ui::lab::runner::lab_run_config(&self.cockpit.lab_state);` after `let lab_run_requested` | W2 (5: 2) |
//! | T300-P11 | `cockpit.rs` | the completion hoisted out of the `if let` (`let _ = summary;` inside, an `if false { return …LabRunCompleted(Err(…)) }` after) | W2 (POS) |
//! | T300-P12 | `cockpit.rs` | an `if false { return …LabRunCompleted(Err(…)) }` before `update`'s last `iced::Task::none()` | W2 (9: 2; POS not computed) |
//! | T300-P13 | `state.rs` | a `let _ = crate::lab::runner::lab_run_config(&model.lab_state);` in the `LabRunCompleted` arm | W2 (2: 2) |
//! | T300-P14 | `state.rs` | `model.lab_state.last_run_error = None;` before the arm's guard | D3 (a, b) clause 1 (the error cleared), W2 (1) |
//! | T300-P15 | `run_button.rs` | `RunState::Disabled => LAB_RUN_BUTTON_DISABLED,` → `… => "",` | render L10 (a) (RUN foreground(EN) 104 < 234); `consistency` green (`""` is structural) |
//! | T300-H1 | this file, D3 | `update(&mut c, select);` → `let _ = select;` | D3 (a, b) clause 2 |
//! | T300-H2 | this file, G5 | `g.run(vec![select, req()]);` → `g.run(vec![req(), select]);` | G5 (a, b) clauses 2 and 3 |
//! | T300-H3 | `lab_run_mirror_render.rs` `build` | `Frame::En \| Frame::Nr => lab_without_pair(),` → `Frame::Nr => …` | render L10 (b), (c) (8039 px; its HARNESS holds) |
//! | T300-H4 | `lab_run_mirror_render.rs` `build` | `Frame::Rq => vec![req()],` → `Frame::Rq => vec![],` | render L11 (0 px) |
//! | T300-P16 | `cockpit.rs` | `symbol: run_cfg.symbol,` → `symbol: self.cockpit.lab_state.pair.as_ref().map(…).unwrap_or_else(…new_static("")),` (HEAD's fallback) | W2 SRC (`symbol: run_cfg.` 0, `lab_state` 1, `unwrap_or` 1) |
//!
//! The T299 probes (bug-log `#299`) were MEASURED on 2026-12-13 on the `#299` fix tree after its
//! review round (the bug-log entry records the runs), each declared before it ran. The run is
//! this target with `compare_cell_run_render` (P7 adds `lab_session_saves_navigation` and the
//! lib's `open_lab_from_compare` tests, P13 `lab_run_mirror_render`); a probe of a binary or of
//! this file runs this target alone (a `cockpit.rs` probe adds `cargo check -p ui --bin cockpit
//! --features fixtures`, exit 0 each), one of the render file that file alone. Every observed red
//! set is the declared one. Round 1 chained the request as the last arm of `cockpit_live`'s
//! else-if chain; there T299-OS-2 (an early `return iced::Task::none();` keyed on the Lab's pair
//! changing, after `update_and_dispatch_explain`) left this target 25/25 green while the press
//! would start no run, which is why each binary's `update` is now a wrapper (W3, W4). Round 1's
//! batch, on that shape, is in the bug-log entry. T300-P9 reds W2 alone again on this tree (W3 no
//! longer ends in the spawn head).
//!
//! | probe | where | OLD → NEW | red |
//! |---|---|---|---|
//! | T299-R2-P1 | `matrix.rs` | the empty cell's press → `OpenLabFromCompare { …, pair: Some((Venue::Binance, symbol)), … }` | C1, G6, G8, G9, G10, render X1, X4 (a) |
//! | T299-R2-P2 | `runner.rs` | `lab_run_chained_by` matches `OpenLabFromCompare` | U3, C2, G6, G7, G8, G9, G10, render X1, X2, X4 (a) |
//! | T299-R2-P3 | `runner.rs` | it matches both presses | U3, C2, G7, render X2 |
//! | T299-R2-P4 | `runner.rs` | `.then_some(…LabRunRequested)` + `.filter(\|_\| false)` (nothing chains) | U3, G6, G8, G9, G10, render X1, X4 (a) |
//! | T299-R2-P5 | `state.rs` | the run arm's `Some(pair)` → `Some(pair).filter(\|_\| false)` | D4, G6, G8, G9, G10 |
//! | T299-R2-P6 | `state.rs` | the run arm + `model.lab_run_inflight = true;` | D4, G6, G9, G10, render X4 (a) (CD 38025 px from LD: nothing stored); G8 and X1 green |
//! | T299-R2-P7 | `state.rs` | the open arm's `pair` → `pair.filter(\|_\| false)` | D4, G7, lib `open_lab_from_compare_sets_lab_strategy_pair_and_range`, `lab_session_saves_navigation::restore_after_the_flush_shows_the_lab_a_compare_cell_opened` |
//! | T299-R2-P8 | `cockpit_live.rs` | the wrapper's `if let Some(run_request) = chained_lab_run {` → `….filter(\|_\| false) {` | W3 (wrapper 0) |
//! | T299-R2-OP | `cockpit_live.rs` | `iced::Task::batch([task, iced::Task::done(run_request)])` → `{ let _ = run_request; task }` (the orchestrator's probe, on the wrapper) | W3 (wrapper 0) |
//! | T299-R2-P9 | `cockpit_live.rs` | the capture → `matches!(msg, Message::RunInLabFromCompare { .. }).then_some(…)` | W3 (wrapper 0, call 0, `RunInLabFromCompare` 1) |
//! | T299-R2-P14 | `cockpit_live.rs` | a second `lab_run_chained_by(&msg)` call after `update_inner`'s door | W3 (call 2) |
//! | T299-R2-P15 | `cockpit_live.rs` | the wrapper re-binds `let chained_lab_run = chained_lab_run.filter(\|_\| false);` | W3 (wrapper 0, `chained_lab_run` 4) |
//! | T299-R2-P20 | `cockpit_live.rs` | `select_pair` gains `Message::RunInLabFromCompare { pair, .. } => Some(pair.clone()),` | W3 (`RunInLabFromCompare` 1) |
//! | T299-R2-P21 | `cockpit_live.rs` | the wiring `AppState::update,` → `AppState::update_inner,` | W3 (`AppState::update,` 0) |
//! | T299-R2-P23 | `cockpit_live.rs` | OS-2's early return, inside `update_inner` | none: the wrapper still batches the request (REASONED; no test runs the binary's `update`) |
//! | T299-R2-P10 | `cockpit.rs` | the wrapper's `if let`, `.filter(\|_\| false)` | W4 (wrapper 0) |
//! | T299-R2-P11 | `cockpit.rs` | the capture → P9's `matches!` form | W4 (wrapper 0, call 0, `RunInLabFromCompare` 1) |
//! | T299-R2-P16 | `cockpit.rs` | a second call at `update_inner`'s top | W4 (call 2) |
//! | T299-R2-P17 | `cockpit.rs` | the wrapper re-binds `chained_lab_run` | W4 (wrapper 0, `chained_lab_run` 4) |
//! | T299-R2-P22 | `cockpit.rs` | `App::update,` → `App::update_inner,` | W4 (`App::update,` 0) |
//! | T299-R2-P12 | `matrix.rs` | the populated press → `RunInLabFromCompare { …, pair: (Venue::Binance, sym_clone), … }` | C2, G7, render X2 |
//! | T299-R2-P13 | `runner.rs` | the door `&& cockpit.lab_run_inflight` → `&& false` (= T279-P1) | U1, U2, G1, G3, G8, G10, render L8, L9, X4 (c), (d) (CB = LD: the base run's completion stored under T_C) |
//! | T299-R2-P18 | `state.rs` | the helper's `model.compare_screen_state.range = range;` → `let _ = range;` | D4 |
//! | T299-R2-P19 | `state.rs` | the run arm + `model.lab_state.pair = None;` (the chained request meets `#300`'s refusal) | D4, G6, G8, G9, G10, render X1, X4 (a), (d) (G6: in flight false, spawned [], no `run_started`) |
//! | T299-R2-H1 | this file, [`Rig::step`] | `if let Some(next) = chained {` → `….filter(\|_\| false)` | G6, G8, G9, G10 |
//! | T299-R2-H5 | this file, [`compare`] | `if populated {` → `if true {` | C1 (count), G6, G8, G9, G10 (`HARNESS:` click) |
//! | T299-R2-H2 | `compare_cell_run_render.rs` `step` | `if let Some(next) = chained {` → `….filter(\|_\| false)` | render X1, X4 (a) |
//! | T299-R2-H3 | `compare_cell_run_render.rs` `build` | LR and LD without `req()` | render X1, X3 (RUN 0 px), X4 (a), (b), (c) |
//! | T299-R2-H4 | `compare_cell_run_render.rs` `build` | LT with no message | render X2, X3 (tuple 0 px, outside RUN 17132 px), X4 (d) |
//! | T299-R2-H6 | `compare_cell_run_render.rs` `build` | CD without the completion | render X4 (a) (40953 px) |
//! | T299-R2-H7 | `compare_cell_run_render.rs` `build` | CB without the base run's request | render X4 (c), (d) (CB = LD) |
//!
//! No cfg but the file's `live` gate (agent, `LabRunActivity`; `live` is a default ui feature):
//! both CI legs list 25 (`scripts/ci_test_target_counts.py`).

#![cfg(feature = "live")]
#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "source_guard/mod.rs"]
mod source_guard;

use std::sync::{Arc, Mutex};

use agent::EventBus;
use agent::activity::{ActivityEvent, ActivityKind, ActivityOutcome, ActivityPhase};
use agent::config::BusConfig;
use iced::Settings;
use iced_test::Simulator;
use iced_test::selector::Candidate;
use rust_decimal::Decimal;
use smol_str::SmolStr;
use time::OffsetDateTime;
use tokio::sync::broadcast::error::TryRecvError;
use trading_core::{StrategyId, Symbol, Venue};
use ui::compare::state::CachedCell;
use ui::lab::equity_loader::{LabTuple, SmaWindows};
use ui::lab::run_activity::LabRunActivity;
use ui::lab::run_mirror::LabRunMirror;
use ui::lab::runner::{
    LabRunConfig, RunSummary, is_lab_run_request_while_in_flight, lab_run_chained_by,
    lab_run_config, preload_notice,
};
use ui::lab::state::{DateRange, LabDataSource, Preset};
use ui::session_log::{Event, SessionSink};
use ui::state::{Cockpit, Message, Screen, StrategiesConfig, StrategyConfigEntry, update};
use ui::theme::ThemeMode;

/// The binary's source, read at compile time (a build input of this target).
const COCKPIT_LIVE_SRC: &str = include_str!("../src/bin/cockpit_live.rs");

/// `update`'s source and the fixtures binary's, read at compile time (build inputs of this
/// target; bug-log `#300`, W2). `cockpit.rs` is read, not compiled, by `cargo test -p ui`: its
/// `[[bin]]` has `required-features = ["fixtures"]`.
const STATE_SRC: &str = include_str!("../src/state.rs");
const COCKPIT_SRC: &str = include_str!("../src/bin/cockpit.rs");

/// The Lab's enabled Run label and its in-flight label, written out (bug-log `#191`).
const RUN_LABEL: &str = "Run";
const RUNNING_LABEL: &str = "Running\u{2026}";

/// The body of the Stop fixture (the preload arm's own Stop body).
const STOP_BODY: &str = "operator cancelled during preload";

/// The engine error of the Retry fixture.
const ENGINE_ERROR: &str = "engine error";

/// Compare's empty-cell label and the populated BTCUSDT cell's Sharpe as `widgets/matrix.rs`
/// prints it (`{sharpe:.2}`), written out (bug-log `#191`); C1 and C2 tie each to its source
/// (bug-log `#299`).
const CELL_RUN_LABEL: &str = "Run";
const CELL_KPI_LABEL: &str = "1.42";
const CELL_SHARPE: f64 = 1.42;

// ── Fixtures ─────────────────────────────────────────────────────────────────────────

fn btc() -> Symbol {
    Symbol::new("BTCUSDT")
}

fn eth() -> Symbol {
    Symbol::new("ETHUSDT")
}

/// T_A: the base tuple (module doc).
fn t_a() -> LabTuple {
    LabTuple::new(
        &StrategyId::new("v0.sma"),
        Venue::Binance,
        &btc(),
        DateRange::Preset(Preset::H1_2024),
        LabDataSource::Synthetic,
        Some(SmaWindows { fast: 20, slow: 50 }),
    )
}

/// T_B: T_A's ETHUSDT twin.
fn t_b() -> LabTuple {
    LabTuple::new(
        &StrategyId::new("v0.sma"),
        Venue::Binance,
        &eth(),
        DateRange::Preset(Preset::H1_2024),
        LabDataSource::Synthetic,
        Some(SmaWindows { fast: 20, slow: 50 }),
    )
}

/// T_C (bug-log `#299`): the Compare cell's tuple, `pairs_mr_h1` × Binance `BTCUSDT` ×
/// `Preset(Last90d)`, on the Lab's source (a cell names none).
fn t_c() -> LabTuple {
    LabTuple::new(
        &StrategyId::new("pairs_mr_h1"),
        Venue::Binance,
        &btc(),
        DateRange::Preset(Preset::Last90d),
        LabDataSource::Synthetic,
        None,
    )
}

/// Compare's empty-cell press on T_C (bug-log `#299`).
fn run_in_lab() -> Message {
    Message::RunInLabFromCompare {
        strategy: StrategyId::new("pairs_mr_h1"),
        pair: (Venue::Binance, btc()),
        range: DateRange::Preset(Preset::Last90d),
    }
}

/// Compare's populated-cell press on T_C (bug-log `#299`).
fn open_from_compare() -> Message {
    Message::OpenLabFromCompare {
        strategy: StrategyId::new("pairs_mr_h1"),
        pair: Some((Venue::Binance, btc())),
        range: DateRange::Preset(Preset::Last90d),
    }
}

/// A spawned run's `(strategy, symbol, range)` as `LabRunConfig` carries it (bug-log `#299`).
type RunKey = (String, String, DateRange);

fn run_key(strategy: &str, symbol: &str, range: Preset) -> RunKey {
    (
        strategy.to_owned(),
        symbol.to_owned(),
        DateRange::Preset(range),
    )
}

/// The base Lab (module doc; `lab_run_mirror_render.rs`'s `lab`).
fn lab() -> Cockpit {
    let mut c = ui::test_support::charts_screen_cockpit();
    c.current_screen = Screen::Lab;
    c.lab_state.strategy = Some(StrategyId::new("v0.sma"));
    c.lab_state.pair = Some((Venue::Binance, btc()));
    c.selected_symbol = Some((Venue::Binance, btc()));
    c.lab_state.set_range(DateRange::Preset(Preset::H1_2024));
    c.lab_report_roots = Vec::new();
    assert!(
        c.lab_state.data_source == LabDataSource::Synthetic && !c.lab_run_inflight,
        "HARNESS: the base Lab is Synthetic and has no run in flight"
    );
    assert!(
        c.lab_state_path.is_none() && c.session_log.is_none(),
        "HARNESS: the base Lab persists nothing and logs nothing"
    );
    c
}

/// [`lab`] on the Compare screen (bug-log `#299`): one strategy, `pairs_mr_h1` (a `pairs*` id, so
/// the matrix's columns are BTCUSDT and ETHUSDT, `widgets/matrix.rs` `strategy_universe`), the
/// range `Preset(Last90d)`, a cached ETHUSDT cell (0.87), and with `populated` a cached BTCUSDT
/// cell ([`CELL_SHARPE`]). So the BTCUSDT cell is the one "Run" cell, or the "1.42" cell; both
/// name T_C. The Lab's pair is ETHUSDT (`selected_symbol` stays BTCUSDT): a press changes the
/// Lab's strategy, pair and range, so a press arm that drops the pair is seen by D4 and G6-G10
/// (T299-P5, -P7). `compare_cell_run_render.rs`'s twin holds the same ETHUSDT pair: since bug-log
/// `#278` its chart draws the Lab's pair, so its X1 and X2 see a dropped pair in pixels.
fn compare(populated: bool) -> Cockpit {
    let mut c = lab();
    c.current_screen = Screen::Compare;
    c.lab_state.pair = Some((Venue::Binance, eth()));
    c.strategies_config = Some(StrategiesConfig {
        strategies: vec![StrategyConfigEntry {
            id: StrategyId::new("pairs_mr_h1"),
            source_path: SmolStr::new("config/strategies/pairs_mr_h1.toml"),
            params: Vec::new(),
        }],
    });
    c.compare_screen_state.range = DateRange::Preset(Preset::Last90d);
    let mut cells = vec![(eth(), 0.87)];
    if populated {
        cells.push((btc(), CELL_SHARPE));
    }
    for (symbol, sharpe) in cells {
        c.compare_screen_state.cache.insert(
            (
                SmolStr::new("pairs_mr_h1"),
                symbol,
                DateRange::Preset(Preset::Last90d),
            ),
            cached(sharpe),
        );
    }
    c
}

/// A cached Compare cell with `sharpe` and nothing else drawn: no timestamped series (no overlay
/// chip) and not multi-symbol (no K7 tooltip).
fn cached(sharpe: f64) -> CachedCell {
    CachedCell {
        sharpe,
        total_return_pct: 0.0,
        max_drawdown_pct: 0.0,
        trade_count: 0,
        equity_curve_tail: Vec::new(),
        equity_series_ts: Vec::new(),
        source_report_path: SmolStr::new("lab-runs/pairs_mr_h1/fixture.md"),
        generated_at: SmolStr::new("2026-12-13T00:00:00Z"),
        is_multi_symbol: false,
    }
}

/// A run summary told apart by `trades` (`kpis.trade_count`), with `fills` BTCUSDT fills
/// (`lab_run_mirror_keying.rs`'s `summary`).
fn summary(trades: usize, fills: usize) -> RunSummary {
    let mut kpis = ui::fixtures::fake_run_report_mirror_pair().0.kpis;
    kpis.trade_count = trades;
    RunSummary {
        strategy_id: SmolStr::new("v0.sma"),
        symbol: SmolStr::new("BTCUSDT"),
        report_path: None,
        equity_series: vec![
            (1_704_067_200_000, Decimal::new(100_000, 0)),
            (1_704_070_800_000, Decimal::new(100_320, 0)),
            (1_704_074_400_000, Decimal::new(100_640, 0)),
        ],
        fills: ui::fixtures::synthetic_fills_for(Venue::Binance, &btc(), fills),
        kpis,
        bars: Arc::new(Vec::new()),
        position_curve: Vec::new(),
    }
}

fn req() -> Message {
    Message::LabRunRequested
}

fn ok(trades: usize, fills: usize) -> Message {
    Message::LabRunCompleted(Ok(summary(trades, fills)))
}

fn engine_error() -> Message {
    Message::LabRunCompleted(Err(SmolStr::new(ENGINE_ERROR)))
}

/// The completion a Stop leads to: the production Stop builder (bug-log `#215`).
fn stopped() -> Message {
    let raw = preload_notice::cancelled_message(STOP_BODY);
    assert!(
        raw.starts_with(preload_notice::CANCELLED_TAG),
        "HARNESS: the Stop fixture carries the Stop tag"
    );
    Message::LabRunCompleted(Err(raw))
}

fn progress() -> Message {
    Message::LabRunProgress(backtest::progress::Progress {
        current_bar: 15,
        total_bars: 30,
        elapsed_ms: 1500,
    })
}

fn to_eth() -> Message {
    Message::LabSelectPair(Venue::Binance, eth())
}

fn to_btc() -> Message {
    Message::LabSelectPair(Venue::Binance, btc())
}

fn to_sma() -> Message {
    Message::LabSelectPrimaryStrategy(StrategyId::new("v0.sma"))
}

fn last_trades(c: &Cockpit) -> Option<usize> {
    c.lab_state
        .last_run_report
        .as_ref()
        .map(|m| m.kpis.trade_count)
}

fn last_tuple(c: &Cockpit) -> Option<LabTuple> {
    c.lab_state
        .last_run_report
        .as_ref()
        .map(|m| m.tuple.clone())
}

fn prev_trades(c: &Cockpit) -> Option<usize> {
    c.lab_state
        .prev_run_report
        .as_ref()
        .map(|m| m.kpis.trade_count)
}

fn prev_tuple(c: &Cockpit) -> Option<LabTuple> {
    c.lab_state
        .prev_run_report
        .as_ref()
        .map(|m| m.tuple.clone())
}

fn progress_of(c: &Cockpit) -> Option<(usize, usize)> {
    c.lab_state
        .run_progress
        .as_ref()
        .map(|p| (p.current_bar, p.total_bars))
}

/// A session-log sink that keeps every event (`lab_runner_cancel_e2e.rs`'s `Capture`), so a
/// test reads what the production `state::update` arms logged.
#[derive(Debug, Default)]
struct Capture(Mutex<Vec<Event>>);

impl SessionSink for Capture {
    fn record(&self, event: &Event) {
        self.0.lock().unwrap().push(event.clone());
    }
}

impl Capture {
    /// The `pair` input of each `run_started`, in order.
    fn started_pairs(&self) -> Vec<String> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter_map(|e| match e {
                Event::RunStarted { inputs, .. } => {
                    Some(inputs.get("pair").cloned().unwrap_or_default())
                }
                _ => None,
            })
            .collect()
    }

    /// The `(strategy, pair)` inputs of each `run_started`, in order.
    fn started_runs(&self) -> Vec<(String, String)> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter_map(|e| match e {
                Event::RunStarted { inputs, .. } => Some((
                    inputs.get("strategy").cloned().unwrap_or_default(),
                    inputs.get("pair").cloned().unwrap_or_default(),
                )),
                _ => None,
            })
            .collect()
    }

    /// How many `run_finished` were logged.
    fn finished(&self) -> usize {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter(|e| matches!(e, Event::RunFinished { .. }))
            .count()
    }
}

/// [`lab`] with a capture armed as its session log.
fn logged_lab() -> (Cockpit, Arc<Capture>) {
    let log = Arc::new(Capture::default());
    let mut c = lab();
    c.session_log = Some(Arc::clone(&log) as Arc<dyn SessionSink>);
    (c, log)
}

fn pairs(list: &[&str]) -> Vec<String> {
    list.iter().map(|p| (*p).to_owned()).collect()
}

/// `n` runs of T_A's strategy and pair, as `run_started` logs them.
fn t_a_runs(n: usize) -> Vec<(String, String)> {
    vec![("v0.sma".to_owned(), "Binance:BTCUSDT".to_owned()); n]
}

/// The selection a bug-log `#300` case leaves out of [`lab`].
#[derive(Clone, Copy, Debug)]
enum Unset {
    Pair,
    Strategy,
}

impl Unset {
    /// Clear this selection on `c`; return the message that makes it again.
    fn apply(self, c: &mut Cockpit) -> Message {
        let select = match self {
            Unset::Pair => {
                c.lab_state.pair = None;
                to_btc()
            }
            Unset::Strategy => {
                c.lab_state.strategy = None;
                to_sma()
            }
        };
        assert!(
            (c.lab_state.pair.is_none() != c.lab_state.strategy.is_none()) && !c.lab_run_inflight,
            "HARNESS: {self:?} unset: exactly one selection missing, no run in flight"
        );
        select
    }
}

// ── The activity tape (`activity_tape_lab_run.rs`'s `Tape` and `Ph`) ─────────────────

/// One event, reduced to what the tests compare.
#[derive(Debug, PartialEq)]
enum Ph {
    Start,
    Tick(u64),
    Success,
    Failed(String),
    Cancelled,
}

fn ph(ev: &ActivityEvent) -> Ph {
    match &ev.phase {
        ActivityPhase::Start { .. } => Ph::Start,
        ActivityPhase::Tick { current, .. } => Ph::Tick(*current),
        ActivityPhase::End(ActivityOutcome::Success) => Ph::Success,
        ActivityPhase::End(ActivityOutcome::Failed(r)) => Ph::Failed(r.clone()),
        ActivityPhase::End(ActivityOutcome::Cancelled) => Ph::Cancelled,
    }
}

/// A real bus, its activity sender and a subscriber made before anything is sent.
struct Tape {
    _bus: Arc<EventBus>,
    sender: agent::activity::ActivitySender,
    rx: tokio::sync::broadcast::Receiver<ActivityEvent>,
}

impl Tape {
    fn new() -> Self {
        let bus = Arc::new(EventBus::new(&BusConfig::default()));
        let sender = bus.activity();
        let rx = sender.subscribe();
        Self {
            _bus: bus,
            sender,
            rx,
        }
    }

    /// The events sent since the last call, as `(kind, phase)`. A broadcast send is
    /// synchronous, so what a step sent is here when it returns.
    fn phases(&mut self) -> Vec<(ActivityKind, Ph)> {
        let mut out = Vec::new();
        loop {
            match self.rx.try_recv() {
                Ok(ev) => out.push((ev.kind, ph(&ev))),
                Err(TryRecvError::Empty | TryRecvError::Closed) => return out,
                Err(TryRecvError::Lagged(n)) => {
                    panic!("HARNESS: the activity receiver lagged by {n} events")
                }
            }
        }
    }
}

// ── The binary's order ─────────────────────────────────────────────────────────────

/// `cockpit_live`'s `AppState`, reduced to what a Lab run request reaches (module doc).
struct Rig {
    c: Cockpit,
    mirror: LabRunMirror,
    act: LabRunActivity,
    tape: Tape,
    log: Arc<Capture>,
    /// The runs the spawn branch was reached for, in order.
    spawned: Vec<LabRunConfig>,
    /// The messages the door dropped.
    dropped: usize,
    /// The fill count of each returned `LabRunMarkersLoaded` (bug-log `#275`).
    markers: Vec<usize>,
    /// The run requests the wrapper chained (bug-log `#299`).
    chains: usize,
}

impl Rig {
    fn new() -> Self {
        let (c, log) = logged_lab();
        Self::on(c, log)
    }

    /// [`compare`]`(populated)` with a capture armed as its session log, as [`logged_lab`] arms
    /// one (bug-log `#299`).
    fn compare(populated: bool) -> Self {
        let log = Arc::new(Capture::default());
        let mut c = compare(populated);
        c.session_log = Some(Arc::clone(&log) as Arc<dyn SessionSink>);
        Self::on(c, log)
    }

    fn on(c: Cockpit, log: Arc<Capture>) -> Self {
        Self {
            c,
            mirror: LabRunMirror::default(),
            act: LabRunActivity::default(),
            tape: Tape::new(),
            log,
            spawned: Vec::new(),
            dropped: 0,
            markers: Vec::new(),
            chains: 0,
        }
    }

    /// One message through `cockpit_live`'s iced `update`, the wrapper (bug-log #299, W3):
    /// `let chained_lab_run = ui::lab::runner::lab_run_chained_by(&msg);`, then
    /// `self.update_inner(msg)` ([`Rig::step_inner`]), then the chained request, which iced
    /// feeds back through `update` from `Task::batch([task, Task::done(run_request)])`.
    fn step(&mut self, msg: Message) {
        let chained = lab_run_chained_by(&msg);
        self.step_inner(msg);
        if let Some(next) = chained {
            self.chains += 1;
            self.step(next);
        }
    }

    /// One message through `cockpit_live`'s `update_inner`, in its order.
    fn step_inner(&mut self, msg: Message) {
        // `update_inner`'s first statement: the bug-log #279 door (W1).
        if is_lab_run_request_while_in_flight(&self.c, &msg) {
            self.dropped += 1;
            return;
        }
        // `lab_run_requested` / `lab_run_cfg`, captured before `update`.
        let cfg = if matches!(msg, Message::LabRunRequested) {
            lab_run_config(&self.c.lab_state)
        } else {
            None
        };
        // `let lab_run_markers = self.lab_run_mirror.observe(…)`.
        let mk = self
            .mirror
            .observe(&mut self.c.lab_state, &msg, || OffsetDateTime::UNIX_EPOCH);
        // `self.lab_run_activity.observe(&msg);`.
        self.act.observe(&msg);
        // `ui::live::update_and_dispatch_explain(&mut self.cockpit, msg, …)`.
        update(&mut self.c, msg);
        // The spawn branch, `else if let Some(run_cfg) = lab_run_cfg`: the activity is started
        // and the run spawned. A request returns no markers, so its order against the markers
        // return below does not matter.
        if let Some(cfg) = cfg {
            self.act.start(&self.tape.sender, &cfg);
            self.spawned.push(cfg);
        }
        // `if let Some(markers) = lab_run_markers { return iced::Task::done(markers); }`.
        match mk {
            None => {}
            Some(Message::LabRunMarkersLoaded { run, fills }) => {
                self.markers.push(fills.len());
                self.step(Message::LabRunMarkersLoaded { run, fills });
            }
            Some(other) => {
                panic!("observe returned {other:?}; only LabRunMarkersLoaded is allowed")
            }
        }
    }

    fn run(&mut self, msgs: Vec<Message>) {
        for msg in msgs {
            self.step(msg);
        }
    }

    fn spawned_symbols(&self) -> Vec<String> {
        self.spawned.iter().map(|c| c.symbol.to_string()).collect()
    }

    /// Each spawned run's `(strategy, symbol, range)` (bug-log `#299`).
    fn spawned_runs(&self) -> Vec<RunKey> {
        self.spawned
            .iter()
            .map(|c| {
                (
                    c.strategy_id.to_string(),
                    c.symbol.to_string(),
                    c.range.clone(),
                )
            })
            .collect()
    }
}

/// `lab_run_mirror_keying.rs`'s `step`: the binary's order without the door.
fn mirror_then_update(c: &mut Cockpit, m: &mut LabRunMirror, msg: Message) {
    let mk = m.observe(&mut c.lab_state, &msg, || OffsetDateTime::UNIX_EPOCH);
    update(c, msg);
    match mk {
        None => {}
        Some(markers @ Message::LabRunMarkersLoaded { .. }) => mirror_then_update(c, m, markers),
        Some(other) => panic!("observe returned {other:?}; only LabRunMarkersLoaded is allowed"),
    }
}

// ── The Lab view in one Simulator tree ────────────────────────────────────────────

/// Build the production Lab view of `cockpit` in one `Simulator` (see [`clicks_on`]).
fn clicks(cockpit: &Cockpit, label: &str, times: usize) -> (usize, Vec<Message>) {
    clicks_on(
        ui::screens::lab::view(cockpit, ThemeMode::Dark),
        label,
        times,
    )
}

/// Build the production Compare view of `cockpit` in one `Simulator` (bug-log `#299`; see
/// [`clicks_on`]). The selector matches a `Text` whose content equals `label` exactly.
fn compare_clicks(cockpit: &Cockpit, label: &str, times: usize) -> (usize, Vec<Message>) {
    clicks_on(
        ui::screens::compare::view(cockpit, ThemeMode::Dark),
        label,
        times,
    )
}

/// Put `view` in one `Simulator` at 1600×900 on the embedded UI face
/// (`bidi_paragraph_separators.rs`'s recipe), count the `Text`s whose content is `label`, click
/// `label` `times` times, and return the count and every message the tree published.
fn clicks_on(view: ui::Element<'_>, label: &str, times: usize) -> (usize, Vec<Message>) {
    let mut sim = Simulator::with_size(
        Settings {
            default_font: ui::theme::font::UI,
            fonts: vec![ui::theme::font::UI_REGULAR.into()],
            ..Settings::default()
        },
        (1600.0, 900.0),
        view,
    );
    let hits = Arc::new(Mutex::new(0_usize));
    let sink = Arc::clone(&hits);
    let wanted = label.to_owned();
    // The selector never matches, so `find` visits every candidate.
    let _ = sim.find(move |candidate: Candidate<'_>| -> Option<()> {
        if let Candidate::Text { content, .. } = candidate
            && content == wanted
        {
            *sink.lock().expect("the hit count") += 1;
        }
        None
    });
    let count = *hits.lock().expect("the hit count");
    for n in 0..times {
        if let Err(e) = sim.click(label) {
            panic!("HARNESS: click {n} on {label:?} failed: {e:?}");
        }
    }
    (count, sim.into_messages().collect())
}

fn run_requests(msgs: &[Message]) -> usize {
    msgs.iter()
        .filter(|m| matches!(m, Message::LabRunRequested))
        .count()
}

/// Whether `msg` is Compare's empty-cell press on T_C (bug-log `#299`).
fn is_run_in_lab_on_t_c(msg: &Message) -> bool {
    matches!(
        msg,
        Message::RunInLabFromCompare { strategy, pair, range }
            if *strategy == StrategyId::new("pairs_mr_h1")
                && *pair == (Venue::Binance, btc())
                && *range == DateRange::Preset(Preset::Last90d)
    )
}

/// Whether `msg` is Compare's populated-cell press on T_C (bug-log `#299`).
fn is_open_from_compare_on_t_c(msg: &Message) -> bool {
    matches!(
        msg,
        Message::OpenLabFromCompare { strategy, pair: Some(pair), range }
            if *strategy == StrategyId::new("pairs_mr_h1")
                && *pair == (Venue::Binance, btc())
                && *range == DateRange::Preset(Preset::Last90d)
    )
}

// ── Clauses (`lab_run_mirror_keying.rs`) ─────────────────────────────────────────

/// Clauses gathered by a test and asserted once, each named `[ok]` or `[RED]`. A test with no
/// clause fails.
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
    /// Take `other`'s clauses, each line prefixed with the file it was counted in.
    fn absorb(&mut self, file: &str, other: Clauses) {
        self.red += other.red;
        self.lines.extend(
            other
                .lines
                .into_iter()
                .map(|line| format!("{file}: {line}")),
        );
    }
    fn assert(self, what: &str) {
        assert!(
            !self.lines.is_empty() && self.red == 0,
            "{what}:\n  {}",
            self.lines.join("\n  ")
        );
    }
}

// ── U: the door ────────────────────────────────────────────────────────────────────

/// U1 — the door drops a `LabRunRequested` only while a Lab run is in flight, with or without a
/// stored run, and drops no other message of a run in flight.
#[test]
fn the_door_drops_a_run_request_only_while_a_lab_run_is_in_flight() {
    let idle = Cockpit::new();
    assert!(
        !idle.lab_run_inflight,
        "HARNESS: a new cockpit has no run in flight"
    );
    let mut in_flight = Cockpit::new();
    in_flight.lab_run_inflight = true;
    let mut rerun = lab();
    let mut m = LabRunMirror::default();
    for msg in [req(), ok(12, 2), req()] {
        mirror_then_update(&mut rerun, &mut m, msg);
    }
    assert!(
        rerun.lab_run_inflight && rerun.lab_state.last_run_report.is_some(),
        "HARNESS: [Req, Ok, Req] reaches a run in flight with a stored run"
    );
    let mut k = Clauses::default();
    let idle_req = is_lab_run_request_while_in_flight(&idle, &req());
    k.check(!idle_req, format!("idle + Req: {idle_req}, want false"));
    let flight_req = is_lab_run_request_while_in_flight(&in_flight, &req());
    k.check(
        flight_req,
        format!("in flight + Req: {flight_req}, want true"),
    );
    let rerun_req = is_lab_run_request_while_in_flight(&rerun, &req());
    k.check(
        rerun_req,
        format!("in flight with a stored run + Req: {rerun_req}, want true"),
    );
    for (name, msg) in [
        ("LabRunStopRequested", Message::LabRunStopRequested),
        ("LabRunCompleted(Err)", engine_error()),
        ("LabRunProgress", progress()),
    ] {
        let got = is_lab_run_request_while_in_flight(&in_flight, &msg);
        k.check(!got, format!("in flight + {name}: {got}, want false"));
    }
    k.assert(
        "U1 (bug-log #279): the door must drop a LabRunRequested while a Lab run is in flight and \
         nothing else",
    );
}

/// U2 — in flight is the run's flag, not its cancel handle: a Stop drops the handle at the press
/// and the run completes later.
#[test]
fn in_flight_is_the_runs_flag_not_its_cancel_handle() {
    let mut stopped_run = Cockpit::new();
    stopped_run.lab_run_inflight = true;
    assert!(
        stopped_run.lab_state.run_cancel.is_none(),
        "HARNESS: (a) holds no cancel handle"
    );
    let mut handle_only = Cockpit::new();
    handle_only.lab_state.run_cancel = Some(ui::lab::runner::cancellation_pair().0);
    assert!(
        !handle_only.lab_run_inflight,
        "HARNESS: (b) has no run in flight"
    );
    let mut k = Clauses::default();
    let a = is_lab_run_request_while_in_flight(&stopped_run, &req());
    k.check(
        a,
        format!("(a) in flight, no cancel handle + Req: {a}, want true"),
    );
    let b = is_lab_run_request_while_in_flight(&handle_only, &req());
    k.check(
        !b,
        format!("(b) not in flight, a cancel handle + Req: {b}, want false"),
    );
    k.assert("U2 (bug-log #279): in flight must be Cockpit::lab_run_inflight");
}

// ── B: the premise, in iced_test's Simulator ─────────────────────────────────────────

/// B1 — the premise, MEASURED in `iced_test`'s `Simulator`: two clicks on the Lab's enabled Run
/// button in one tree (one batch) publish two `LabRunRequested`.
#[test]
fn a_double_click_on_run_in_one_view_delivers_two_run_requests() {
    assert_eq!(
        RUN_LABEL,
        ui::strings::LAB_RUN_BUTTON,
        "HARNESS: RUN_LABEL is the production Run label"
    );
    let (labels, msgs) = clicks(&lab(), RUN_LABEL, 2);
    assert_eq!(
        labels, 1,
        "HARNESS: the idle Lab draws one {RUN_LABEL:?} text"
    );
    let n = run_requests(&msgs);
    let mut k = Clauses::default();
    k.check(
        n == 2,
        format!("LabRunRequested published: {n}, want 2; every message: {msgs:?}"),
    );
    k.assert(
        "B1 (bug-log #279): two clicks on the enabled Run in one view must publish two requests",
    );
}

/// B2 — B1's twin, the view rebuilt after the first request: the in-flight Run button publishes
/// nothing.
#[test]
fn a_click_on_run_after_the_view_is_rebuilt_delivers_nothing() {
    assert_eq!(
        RUNNING_LABEL,
        ui::strings::LAB_RUN_BUTTON_RUNNING,
        "HARNESS: RUNNING_LABEL is the production in-flight label"
    );
    let mut c = lab();
    update(&mut c, req());
    let (labels, msgs) = clicks(&c, RUNNING_LABEL, 2);
    assert_eq!(
        labels, 1,
        "HARNESS: the in-flight Lab draws one {RUNNING_LABEL:?} text"
    );
    let n = run_requests(&msgs);
    let mut k = Clauses::default();
    k.check(
        n == 0,
        format!("LabRunRequested published: {n}, want 0; every message: {msgs:?}"),
    );
    k.assert(
        "B2 (bug-log #279): the Run button rebuilt while a run is in flight must publish nothing",
    );
}

// ── D: `update` alone ─────────────────────────────────────────────────────────────

/// D1 — the production `update` ignores a `LabRunRequested` while a Lab run is in flight: (a)
/// from idle, `update` alone; (b) with a stored run, in the binary's order without the door. It
/// logs no `run_started` and keeps the run's progress.
#[test]
fn update_ignores_a_run_request_while_a_lab_run_is_in_flight() {
    let mut k = Clauses::default();

    let (mut a, log_a) = logged_lab();
    for msg in [req(), progress(), req()] {
        update(&mut a, msg);
    }
    let started_a = log_a.started_pairs();
    k.check(
        started_a == pairs(&["Binance:BTCUSDT"]),
        format!("(a) run_started pairs: {started_a:?}, want [\"Binance:BTCUSDT\"]"),
    );
    k.check(a.lab_run_inflight, "(a) a run is in flight".to_owned());
    k.check(
        progress_of(&a) == Some((15, 30)),
        format!("(a) progress {:?}, want Some((15, 30))", progress_of(&a)),
    );

    let (mut b, log_b) = logged_lab();
    let mut m = LabRunMirror::default();
    for msg in [req(), ok(12, 2), req(), progress()] {
        mirror_then_update(&mut b, &mut m, msg);
    }
    assert!(
        b.lab_run_inflight && b.lab_state.last_run_report.is_some(),
        "HARNESS: (b) has a run in flight and a stored run before its last request"
    );
    mirror_then_update(&mut b, &mut m, req());
    let started_b = log_b.started_pairs();
    k.check(
        started_b == pairs(&["Binance:BTCUSDT", "Binance:BTCUSDT"]),
        format!(
            "(b) run_started pairs: {started_b:?}, want [\"Binance:BTCUSDT\", \
             \"Binance:BTCUSDT\"]"
        ),
    );
    let finished_b = log_b.finished();
    k.check(
        finished_b == 1,
        format!("(b) run_finished: {finished_b}, want 1"),
    );
    k.check(b.lab_run_inflight, "(b) a run is in flight".to_owned());
    k.check(
        progress_of(&b) == Some((15, 30)),
        format!("(b) progress {:?}, want Some((15, 30))", progress_of(&b)),
    );
    k.assert(
        "D1 (bug-log #279): update must ignore a LabRunRequested while a Lab run is in flight",
    );
}

/// D2 — D1 (a)'s twin with a completion between: the second request starts a second run.
#[test]
fn update_starts_a_second_run_after_the_first_completed() {
    let (mut c, log) = logged_lab();
    for msg in [req(), progress(), engine_error(), req()] {
        update(&mut c, msg);
    }
    let mut k = Clauses::default();
    let started = log.started_pairs();
    k.check(
        started == pairs(&["Binance:BTCUSDT", "Binance:BTCUSDT"]),
        format!("run_started pairs: {started:?}, want two \"Binance:BTCUSDT\""),
    );
    let finished = log.finished();
    k.check(finished == 1, format!("run_finished: {finished}, want 1"));
    k.check(c.lab_run_inflight, "a run is in flight".to_owned());
    k.check(
        progress_of(&c).is_none(),
        format!("progress {:?}, want None", progress_of(&c)),
    );
    k.check(
        c.lab_state.last_run_error.is_none(),
        format!(
            "last_run_error {:?}, want None (Retry clears it)",
            c.lab_state.last_run_error
        ),
    );
    k.assert("D2 (bug-log #279): a request after the completion must start a second run");
}

/// D3 — bug-log `#300`: `update` alone (as the fixtures binary and the replays call it) starts
/// no run for a request with no pair (a) or no strategy (b). After a failed run, such a request
/// logs no `run_started`, sets no run in flight and keeps the run's error; once the selection is
/// made again, the request starts a run and clears the error (D2's clear).
#[test]
fn update_starts_no_run_for_a_request_with_no_strategy_or_no_pair() {
    let mut k = Clauses::default();
    for unset in [Unset::Pair, Unset::Strategy] {
        let (mut c, log) = logged_lab();
        for msg in [req(), engine_error()] {
            update(&mut c, msg);
        }
        let error = c.lab_state.last_run_error.clone();
        assert!(
            error.is_some() && !c.lab_run_inflight,
            "HARNESS: {unset:?}: the failed run left its error and no run in flight"
        );
        let select = unset.apply(&mut c);
        update(&mut c, req());
        let (started, finished) = (log.started_runs(), log.finished());
        k.check(
            !c.lab_run_inflight
                && started == t_a_runs(1)
                && finished == 1
                && c.lab_state.last_run_error == error,
            format!(
                "{unset:?} unset, the request: in flight {}, run_started {started:?}, \
                 run_finished {finished}, last_run_error {:?}; want false, the failed run's \
                 only, 1, {error:?} (kept)",
                c.lab_run_inflight, c.lab_state.last_run_error
            ),
        );
        update(&mut c, select);
        update(&mut c, req());
        let started = log.started_runs();
        k.check(
            c.lab_run_inflight && started == t_a_runs(2) && c.lab_state.last_run_error.is_none(),
            format!(
                "{unset:?} selected again, the request: in flight {}, run_started {started:?}, \
                 last_run_error {:?}; want true, two T_A runs, None (cleared)",
                c.lab_run_inflight, c.lab_state.last_run_error
            ),
        );
    }
    k.assert(
        "D3 (bug-log #300): update must start no run and clear nothing for a request with no \
         strategy or no pair, and start one once both are selected",
    );
}

// ── G: the binary's order ───────────────────────────────────────────────────────────

/// G1 — two run requests in one batch start one run: one spawn, one `LabRun` Start with no End
/// (the first run's activity is not replaced), one `run_started`; from idle and on a Re-run.
#[test]
fn two_run_requests_in_one_batch_start_one_run() {
    let mut k = Clauses::default();

    let mut g = Rig::new();
    g.run(vec![req(), req()]);
    k.check(
        g.spawned_symbols() == ["BTCUSDT"] && g.spawned[0].strategy_id == "v0.sma",
        format!(
            "idle, after the batch: spawned {:?} ({:?}), want [BTCUSDT] (v0.sma)",
            g.spawned_symbols(),
            g.spawned
                .iter()
                .map(|c| c.strategy_id.as_str())
                .collect::<Vec<_>>()
        ),
    );
    k.check(
        g.dropped == 1,
        format!("idle, after the batch: dropped {}, want 1", g.dropped),
    );
    let tape = g.tape.phases();
    k.check(
        tape == [(ActivityKind::LabRun, Ph::Start)],
        format!("idle, after the batch: tape {tape:?}, want [(LabRun, Start)]"),
    );
    let started = g.log.started_pairs();
    k.check(
        started == pairs(&["Binance:BTCUSDT"]),
        format!("idle, after the batch: run_started pairs {started:?}, want [\"Binance:BTCUSDT\"]"),
    );
    k.check(
        g.c.lab_run_inflight && g.act.is_active(),
        format!(
            "idle, after the batch: in flight {} and the activity held {}, want both",
            g.c.lab_run_inflight,
            g.act.is_active()
        ),
    );
    g.step(ok(12, 2));
    let tape = g.tape.phases();
    k.check(
        tape == [(ActivityKind::LabRun, Ph::Success)],
        format!("idle, after the completion: tape {tape:?}, want [(LabRun, Success)]"),
    );
    let finished = g.log.finished();
    k.check(
        finished == 1,
        format!("idle, after the completion: run_finished {finished}, want 1"),
    );
    k.check(
        last_tuple(&g.c) == Some(t_a()) && last_trades(&g.c) == Some(12),
        format!(
            "idle, after the completion: last {:?} with {:?} trades, want T_A with 12",
            last_tuple(&g.c),
            last_trades(&g.c)
        ),
    );
    k.check(
        g.markers == [2] && !g.act.is_active(),
        format!(
            "idle, after the completion: markers {:?}, want [2]; activity held {}, want false",
            g.markers,
            g.act.is_active()
        ),
    );

    let mut r = Rig::new();
    r.run(vec![req(), ok(12, 2), req(), req(), ok(8, 0)]);
    k.check(
        r.spawned_symbols() == ["BTCUSDT", "BTCUSDT"],
        format!(
            "Re-run: spawned {:?}, want two BTCUSDT",
            r.spawned_symbols()
        ),
    );
    k.check(
        r.dropped == 1,
        format!("Re-run: dropped {}, want 1", r.dropped),
    );
    let tape = r.tape.phases();
    k.check(
        tape == [
            (ActivityKind::LabRun, Ph::Start),
            (ActivityKind::LabRun, Ph::Success),
            (ActivityKind::LabRun, Ph::Start),
            (ActivityKind::LabRun, Ph::Success),
        ],
        format!("Re-run: tape {tape:?}, want [Start, Success, Start, Success]"),
    );
    let started = r.log.started_pairs();
    k.check(
        started == pairs(&["Binance:BTCUSDT", "Binance:BTCUSDT"]),
        format!("Re-run: run_started pairs {started:?}, want two \"Binance:BTCUSDT\""),
    );
    let finished = r.log.finished();
    k.check(
        finished == 2,
        format!("Re-run: run_finished {finished}, want 2"),
    );
    k.check(
        last_tuple(&r.c) == Some(t_a())
            && last_trades(&r.c) == Some(8)
            && prev_tuple(&r.c) == Some(t_a())
            && prev_trades(&r.c) == Some(12),
        format!(
            "Re-run: last {:?} with {:?} trades, prev {:?} with {:?}; want T_A with 8, T_A with 12",
            last_tuple(&r.c),
            last_trades(&r.c),
            prev_tuple(&r.c),
            prev_trades(&r.c)
        ),
    );
    k.check(
        r.markers == [2] && !r.act.is_active(),
        format!(
            "Re-run: markers {:?}, want [2]; activity held {}, want false",
            r.markers,
            r.act.is_active()
        ),
    );
    k.assert(
        "G1 (bug-log #279): two run requests in one batch must start one run, from idle and on a \
         Re-run",
    );
}

/// G2 — G1's twin, a completion between the two requests: the second request starts a second
/// run, after a run that completed `Ok` (Re-run), `Err` (Retry) or was stopped (Run again).
#[test]
fn a_run_request_after_the_run_completed_starts_a_second_run() {
    let mut k = Clauses::default();
    for (case, between, end) in [
        ("Re-run", vec![ok(12, 2)], Ph::Success),
        (
            "Retry",
            vec![engine_error()],
            Ph::Failed(ENGINE_ERROR.to_owned()),
        ),
        (
            "Run again",
            vec![Message::LabRunStopRequested, stopped()],
            Ph::Cancelled,
        ),
    ] {
        let mut g = Rig::new();
        g.step(req());
        g.run(between);
        g.step(req());
        k.check(
            g.spawned.len() == 2 && g.dropped == 0,
            format!(
                "{case}: spawned {}, dropped {}; want 2 and 0",
                g.spawned.len(),
                g.dropped
            ),
        );
        let tape = g.tape.phases();
        let want = [
            (ActivityKind::LabRun, Ph::Start),
            (ActivityKind::LabRun, end),
            (ActivityKind::LabRun, Ph::Start),
        ];
        k.check(
            tape == want,
            format!("{case}: tape {tape:?}, want {want:?}"),
        );
        let started = g.log.started_pairs();
        k.check(
            started.len() == 2,
            format!("{case}: run_started pairs {started:?}, want two"),
        );
        let finished = g.log.finished();
        k.check(
            finished == 1,
            format!("{case}: run_finished {finished}, want 1"),
        );
        k.check(
            g.c.lab_run_inflight && g.act.is_active(),
            format!(
                "{case}: in flight {} and the activity held {}, want both",
                g.c.lab_run_inflight,
                g.act.is_active()
            ),
        );
        k.check(
            g.c.lab_state.last_run_error.is_none() && !g.c.lab_state.last_run_cancelled,
            format!(
                "{case}: last_run_error {:?} and last_run_cancelled {}, want None and false",
                g.c.lab_state.last_run_error, g.c.lab_state.last_run_cancelled
            ),
        );
    }
    k.assert(
        "G2 (bug-log #279): a run request after the run completed must start a second run, for \
         Re-run, Retry and Run again",
    );
}

/// G3 — the mirror half: a pair clicked between two batched run requests leaves the run keyed to
/// the first request, so it is stored under T_A and not drawn under ETHUSDT.
#[test]
fn a_pair_clicked_between_two_batched_run_requests_leaves_the_run_keyed_to_the_first() {
    let mut g = Rig::new();
    g.run(vec![req(), to_eth(), req(), ok(12, 2)]);
    let mut k = Clauses::default();
    k.check(
        g.spawned_symbols() == ["BTCUSDT"] && g.dropped == 1,
        format!(
            "spawned {:?}, dropped {}; want [BTCUSDT] and 1",
            g.spawned_symbols(),
            g.dropped
        ),
    );
    let started = g.log.started_pairs();
    k.check(
        started == pairs(&["Binance:BTCUSDT"]),
        format!("run_started pairs {started:?}, want [\"Binance:BTCUSDT\"]"),
    );
    k.check(
        last_tuple(&g.c) == Some(t_a()) && last_trades(&g.c) == Some(12),
        format!(
            "last {:?} with {:?} trades, want T_A with 12",
            last_tuple(&g.c),
            last_trades(&g.c)
        ),
    );
    let on_screen = g.c.lab_state.last_run_on_screen().is_some();
    k.check(
        !on_screen && g.markers.is_empty(),
        format!(
            "drawn under ETHUSDT {on_screen}, markers {:?}; want false and []",
            g.markers
        ),
    );
    k.assert(
        "G3 (bug-log #279): a pair clicked between two batched run requests must leave the run \
         keyed to the first",
    );
}

/// G4 — G3's twin, the completion before the second request: the second request runs the new
/// pair, stored under T_B and drawn.
#[test]
fn a_pair_clicked_and_a_run_requested_after_the_completion_runs_the_new_pair() {
    let mut g = Rig::new();
    g.run(vec![req(), to_eth(), ok(12, 2), req(), ok(8, 0)]);
    let mut k = Clauses::default();
    k.check(
        g.spawned_symbols() == ["BTCUSDT", "ETHUSDT"] && g.dropped == 0,
        format!(
            "spawned {:?}, dropped {}; want [BTCUSDT, ETHUSDT] and 0",
            g.spawned_symbols(),
            g.dropped
        ),
    );
    let started = g.log.started_pairs();
    k.check(
        started == pairs(&["Binance:BTCUSDT", "Binance:ETHUSDT"]),
        format!("run_started pairs {started:?}, want [Binance:BTCUSDT, Binance:ETHUSDT]"),
    );
    let on_screen =
        g.c.lab_state
            .last_run_on_screen()
            .map(|m| m.kpis.trade_count);
    k.check(
        last_tuple(&g.c) == Some(t_b()) && last_trades(&g.c) == Some(8) && on_screen == Some(8),
        format!(
            "last {:?} with {:?} trades, on screen {on_screen:?}; want T_B with 8, on screen",
            last_tuple(&g.c),
            last_trades(&g.c)
        ),
    );
    k.check(
        prev_tuple(&g.c) == Some(t_a()) && prev_trades(&g.c) == Some(12),
        format!(
            "prev {:?} with {:?} trades, want T_A with 12",
            prev_tuple(&g.c),
            prev_trades(&g.c)
        ),
    );
    k.assert("G4 (bug-log #279): a run requested after the completion must run the pair on screen");
}

/// G5 — bug-log `#300`, the binary's order: a request with no pair (a) or no strategy (b) passes
/// the door and starts nothing (no spawn, no `LabRun` activity, no `run_started`, no run in
/// flight); once the selection is made again, the request runs, and its completion ends the
/// activity and stores the run under T_A, as G1's.
#[test]
fn a_request_with_no_strategy_or_no_pair_starts_nothing_and_a_later_request_runs() {
    let mut k = Clauses::default();
    for unset in [Unset::Pair, Unset::Strategy] {
        let mut g = Rig::new();
        let select = unset.apply(&mut g.c);
        g.step(req());
        let (tape, started) = (g.tape.phases(), g.log.started_runs());
        k.check(
            g.spawned.is_empty()
                && g.dropped == 0
                && tape.is_empty()
                && started.is_empty()
                && !g.c.lab_run_inflight
                && !g.act.is_active(),
            format!(
                "{unset:?} unset, the request: spawned {:?}, dropped {}, tape {tape:?}, \
                 run_started {started:?}, in flight {}, activity held {}; want [], 0, [], [], \
                 false, false",
                g.spawned_symbols(),
                g.dropped,
                g.c.lab_run_inflight,
                g.act.is_active()
            ),
        );
        g.run(vec![select, req()]);
        let (tape, started) = (g.tape.phases(), g.log.started_runs());
        k.check(
            g.spawned_symbols() == ["BTCUSDT"]
                && g.spawned.first().is_some_and(|c| c.strategy_id == "v0.sma")
                && g.dropped == 0
                && tape == [(ActivityKind::LabRun, Ph::Start)]
                && started == t_a_runs(1)
                && g.c.lab_run_inflight
                && g.act.is_active(),
            format!(
                "{unset:?} selected again, the request: spawned {:?} ({:?}), dropped {}, tape \
                 {tape:?}, run_started {started:?}, in flight {}, activity held {}; want \
                 [BTCUSDT] (v0.sma), 0, [(LabRun, Start)], one T_A run, true, true",
                g.spawned_symbols(),
                g.spawned
                    .iter()
                    .map(|c| c.strategy_id.as_str())
                    .collect::<Vec<_>>(),
                g.dropped,
                g.c.lab_run_inflight,
                g.act.is_active()
            ),
        );
        g.step(ok(12, 2));
        let (tape, finished) = (g.tape.phases(), g.log.finished());
        k.check(
            tape == [(ActivityKind::LabRun, Ph::Success)]
                && finished == 1
                && !g.c.lab_run_inflight
                && last_tuple(&g.c) == Some(t_a())
                && last_trades(&g.c) == Some(12)
                && g.markers == [2],
            format!(
                "{unset:?}, after the completion: tape {tape:?}, run_finished {finished}, in \
                 flight {}, last {:?} with {:?} trades, markers {:?}; want [(LabRun, Success)], \
                 1, false, T_A with 12, [2]",
                g.c.lab_run_inflight,
                last_tuple(&g.c),
                last_trades(&g.c),
                g.markers
            ),
        );
    }
    k.assert(
        "G5 (bug-log #300): a request with no strategy or no pair must start nothing in the \
         binary's order, and the request after the selection must run",
    );
}

// ── W1: the binary's door ──────────────────────────────────────────────────────────

/// `src` blanked by `source_guard::code_only` and flattened whitespace-free, each byte tagged
/// by its source line (the `#224` W1 recipe).
fn flatten(src: &str) -> (String, Vec<usize>) {
    let code = source_guard::code_only(src);
    let mut flat = String::new();
    let mut line_of: Vec<usize> = Vec::new();
    for (n, line) in code.lines().enumerate() {
        for ch in line.chars().filter(|c| !c.is_whitespace()) {
            flat.push(ch);
            line_of.extend(std::iter::repeat_n(n + 1, ch.len_utf8()));
        }
    }
    (flat, line_of)
}

/// The index in `flat` of the brace that closes the `{` at `open`, by depth (`None` when `open`
/// is not a `{` or the block never closes).
fn block_end(flat: &str, open: usize) -> Option<usize> {
    if !flat.get(open..).is_some_and(|rest| rest.starts_with('{')) {
        return None;
    }
    let mut depth = 0usize;
    for (i, ch) in flat[open..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(open + i);
                }
            }
            _ => {}
        }
    }
    None
}

/// [`flatten`]ed `src`, cut at its single `mod tests {` (`lab_run_mirror_keying.rs`'s
/// `production_flat`). Everything after the cut is unchecked, so the tests module must be the
/// file's last item: after its closing brace the flattened text must be empty
/// (`session_log_replays_66_a4.rs` W1's tail HARNESS).
fn production_flat(src: &str, file: &str) -> (String, Vec<usize>) {
    let (mut flat, line_of) = flatten(src);
    let cuts: Vec<usize> = flat.match_indices("modtests{").map(|(i, _)| i).collect();
    assert_eq!(
        cuts.len(),
        1,
        "HARNESS: {file} must hold exactly one `mod tests {{`, at line(s) {:?}",
        cuts.iter().map(|&i| line_of[i]).collect::<Vec<_>>()
    );
    let close = block_end(&flat, cuts[0] + "modtests".len())
        .unwrap_or_else(|| panic!("HARNESS: {file}'s `mod tests {{` never closes"));
    assert!(
        flat[close + 1..].is_empty(),
        "HARNESS: {file} has code after its `mod tests` (from line {}); only the part before \
         `mod tests {{` is checked, so the tests module must stay the file's last item",
        line_of[close + 1]
    );
    flat.truncate(cuts[0]);
    (flat, line_of)
}

/// Count each needle in `production`, report `[ok]`/`[RED]` with its line numbers
/// (`lab_run_mirror_keying.rs`'s `needle_report`).
fn needle_report(production: &str, line_of: &[usize], needles: &[(&str, usize)]) -> Clauses {
    let mut k = Clauses::default();
    for &(needle, want) in needles {
        let hits: Vec<usize> = production
            .match_indices(needle)
            .map(|(i, _)| line_of[i])
            .collect();
        k.check(
            hits.len() == want,
            format!(
                "`{needle}` {} time(s) at line(s) {hits:?}, want {want}",
                hits.len()
            ),
        );
    }
    k
}

/// `AppState::update_inner`'s header, flattened: since bug-log `#299` (ADR-0055 D10.6)
/// `AppState::update` is a wrapper (W3) and the binary's handling of a message, the door first,
/// is `update_inner`.
const UPDATE_HEADER: &str = "fnupdate_inner(&mutself,msg:Message)->iced::Task<Message>{";

/// `AppState::update`'s header, flattened (the wrapper, W3; bug-log `#299`).
const WRAPPER_HEADER: &str = "fnupdate(&mutself,msg:Message)->iced::Task<Message>{";

/// W1 — the binary drops a `LabRunRequested` while a Lab run is in flight at its door (`#190`
/// wiring): it calls `is_lab_run_request_while_in_flight(` once, as `update_inner`'s first
/// statement, returning `iced::Task::none()`, so no consumer of the message (the run mirror, the
/// config build, the spawn branch) runs before it; `return` occurs exactly once between
/// `update_inner`'s header and `training_activity.observe(&msg);`, so the door is its only early
/// return before its observers (`#263`'s W1 pins the straight line from there to `update`); and
/// the binary keeps no in-flight definition of its own (`lab_run_inflight` 0), and no `r#`.
/// Since bug-log `#299` iced's `update` is a wrapper that reads the message only through
/// `lab_run_chained_by` before it calls `update_inner` (W3 pins the wrapper whole), so the door
/// is still the first statement that acts on a message.
///
/// Declared trade-offs: `lab_run_inflight` 0 counts every production reader in the binary, so a
/// future unrelated reader raises the count in the same commit, deliberately (`#246` W2's
/// precedent); narrowing it to one spelling would pass any other spelling of a second
/// definition. The `return` count is a substring count over code, so an identifier holding
/// `return` would count, and a `return` inside a closure before the observers would red this
/// test although it returns from the closure only.
#[test]
fn the_binary_drops_a_run_request_while_a_lab_run_is_in_flight_at_its_door() {
    let (production, line_of) = production_flat(COCKPIT_LIVE_SRC, "cockpit_live.rs");
    assert_eq!(
        production.matches(UPDATE_HEADER).count(),
        1,
        "HARNESS: cockpit_live.rs holds one `fn update_inner(&mut self, msg: Message) -> \
         iced::Task<Message> {{`"
    );
    let mut k = needle_report(
        &production,
        &line_of,
        &[
            ("is_lab_run_request_while_in_flight(", 1),
            (
                "fnupdate_inner(&mutself,msg:Message)->iced::Task<Message>{\
                 ifui::lab::runner::is_lab_run_request_while_in_flight(&self.cockpit,&msg){\
                 returniced::Task::none();}",
                1,
            ),
            ("lab_run_inflight", 0),
            ("r#", 0),
        ],
    );
    let observe = "training_activity.observe(&msg);";
    let region = production.find(UPDATE_HEADER).and_then(|at| {
        production[at..]
            .find(observe)
            .map(|len| (at, &production[at..at + len]))
    });
    match region {
        Some((at, text)) => {
            let returns: Vec<usize> = text
                .match_indices("return")
                .map(|(i, _)| line_of[at + i])
                .collect();
            k.check(
                returns.len() == 1,
                format!(
                    "`return` {} time(s) between `update_inner`'s header (line {}) and \
                     `{observe}`, at line(s) {returns:?}, want 1 (the door)",
                    returns.len(),
                    line_of[at]
                ),
            );
        }
        None => k.check(
            false,
            format!("`update_inner`'s header followed by `{observe}` exists"),
        ),
    }
    k.assert(
        "W1 (bug-log #279): cockpit_live.rs must drop a LabRunRequested while a Lab run is in \
         flight as update_inner's first statement, through ui::lab::runner::\
         is_lab_run_request_while_in_flight, with no other early return before its observers",
    );
}

// ── W2: every run decider reads `lab_run_config` ───────────────────────────────────

/// The fixtures binary's spawn-free branch, flattened, up to its opening brace (W2).
const FIXTURES_RUN_IF: &str = "ifletSome(run_cfg)=lab_run_cfg";

/// W2 — bug-log `#300`: every run decider reads `lab_run_config` (`#190` wiring, the `#224` W1
/// recipe), so with no run in flight a press is a run in all three or in none (while one is in
/// flight the fixtures binary, which has no door, still completes a run `update` refused:
/// `#279` decision 3).
///
/// - `state.rs` (cut at its `mod tests`, which must be its last item): `update`'s
///   `LabRunRequested` arm opens with `if model.lab_run_inflight ||
///   crate::lab::runner::lab_run_config(&model.lab_state).is_none() { return; }`, and that is
///   the file's only `lab_run_config(`; no `r#`.
/// - `cockpit_live.rs` (cut likewise): it builds `lab_run_cfg` with `lab_run_config` before
///   `update`, reads it nowhere else, and spawns only under `else if let Some(run_cfg) =
///   lab_run_cfg {`.
/// - `cockpit.rs`, the fixtures binary (no `mod tests`: the whole file is production): it builds
///   `lab_run_cfg` the same way, posts `LabRunCompleted(` exactly once, keeps no
///   `lab_run_requested` flag and no `r#`; POS: that one `LabRunCompleted(` lies strictly inside
///   the block opened by the `{` of `if let Some(run_cfg) = lab_run_cfg`, so no completion is
///   posted for a request it built no run for; and SRC: inside that block both names of the
///   summary come from the run it built (`strategy_id: run_cfg.` and `symbol: run_cfg.` once
///   each), and nothing reads `lab_state` or falls back with `unwrap_or` (the `""` fallbacks it
///   had). POS and SRC are not computed, so red, unless that `if let` and `LabRunCompleted(` each
///   occur once and the block closes. SRC pins where the names come from, not how they are
///   spelled: a `.clone()` of `run_cfg`'s field passes it (T300-P6), a `lab_state` read fails it
///   (T300-P16).
///
/// Declared trade-offs: the counts are substring counts over comment- and literal-blanked code,
/// so a future second reader of `lab_run_config(` in `state.rs` or `cockpit_live.rs` production
/// raises a count in the same commit, deliberately (`#246` W2's precedent). The fixtures binary's
/// `AppState` cannot be built in a test (ADR-0048 K3 #6), so its behaviour is pinned here at the
/// source level only. A lexing slip can drop or add a match (a literal read as code, or code
/// blanked as a literal); none of the three files holds `r#`, and the `r#` needles keep it so.
#[test]
fn every_run_decider_reads_lab_run_config() {
    let mut k = Clauses::default();

    let (state, state_lines) = production_flat(STATE_SRC, "state.rs");
    k.absorb(
        "state.rs",
        needle_report(
            &state,
            &state_lines,
            &[
                (
                    "Message::LabRunRequested=>{ifmodel.lab_run_inflight\
                     ||crate::lab::runner::lab_run_config(&model.lab_state).is_none(){return;}",
                    1,
                ),
                ("lab_run_config(", 1),
                ("r#", 0),
            ],
        ),
    );

    let (live, live_lines) = production_flat(COCKPIT_LIVE_SRC, "cockpit_live.rs");
    k.absorb(
        "cockpit_live.rs",
        needle_report(
            &live,
            &live_lines,
            &[
                (
                    "letlab_run_cfg=iflab_run_requested{\
                     ui::lab::runner::lab_run_config(&self.cockpit.lab_state)}else{None};",
                    1,
                ),
                ("elseifletSome(run_cfg)=lab_run_cfg{", 1),
                ("lab_run_config(", 1),
            ],
        ),
    );

    let (fixtures, fixtures_lines) = flatten(COCKPIT_SRC);
    assert_eq!(
        fixtures.matches("modtests{").count(),
        0,
        "HARNESS: cockpit.rs holds no `mod tests {{`, so the whole file is production"
    );
    k.absorb(
        "cockpit.rs",
        needle_report(
            &fixtures,
            &fixtures_lines,
            &[
                (
                    "letlab_run_cfg=ifmatches!(msg,Message::LabRunRequested){\
                     ui::lab::runner::lab_run_config(&self.cockpit.lab_state)}else{None};",
                    1,
                ),
                ("ifletSome(run_cfg)=lab_run_cfg{", 1),
                ("LabRunCompleted(", 1),
                ("lab_run_requested", 0),
                ("r#", 0),
            ],
        ),
    );
    let opens: Vec<usize> = fixtures
        .match_indices(&format!("{FIXTURES_RUN_IF}{{"))
        .map(|(i, _)| i + FIXTURES_RUN_IF.len())
        .collect();
    let completions: Vec<usize> = fixtures
        .match_indices("LabRunCompleted(")
        .map(|(i, _)| i)
        .collect();
    if let ([open], [done]) = (opens.as_slice(), completions.as_slice()) {
        let end = block_end(&fixtures, *open);
        let inside = end.is_some_and(|end| *open < *done && *done < end);
        k.check(
            inside,
            format!(
                "cockpit.rs: POS: the one `LabRunCompleted(` (line {}) lies inside the block of \
                 `if let Some(run_cfg) = lab_run_cfg {{` (lines {} to {:?}): {inside}, want true",
                fixtures_lines[*done],
                fixtures_lines[*open],
                end.map(|end| fixtures_lines[end])
            ),
        );
        match end {
            Some(end) => {
                let block = &fixtures[*open..=end];
                for (needle, want) in [
                    ("strategy_id:run_cfg.", 1),
                    ("symbol:run_cfg.", 1),
                    ("lab_state", 0),
                    ("unwrap_or", 0),
                ] {
                    let n = block.matches(needle).count();
                    k.check(
                        n == want,
                        format!(
                            "cockpit.rs: SRC: `{needle}` {n} time(s) inside the block (lines {} \
                             to {}), want {want}",
                            fixtures_lines[*open], fixtures_lines[end]
                        ),
                    );
                }
            }
            None => k.check(
                false,
                "cockpit.rs: SRC not computed: the `if let` block never closes".to_string(),
            ),
        }
    } else {
        k.check(
            false,
            format!(
                "cockpit.rs: POS not computed: `if let Some(run_cfg) = lab_run_cfg {{` {} time(s), \
                 `LabRunCompleted(` {} time(s), want 1 and 1; SRC not computed",
                opens.len(),
                completions.len()
            ),
        );
    }
    k.assert(
        "W2 (bug-log #300): update's LabRunRequested arm, cockpit_live's spawn branch and the \
         fixtures cockpit's synthetic completion must each decide a run by \
         ui::lab::runner::lab_run_config, the completion inside its if-let and named from its run",
    );
}

// ── bug-log #299: Compare's empty cell runs its tuple ──────────────────────────────────

/// U3 — bug-log `#299`: `lab_run_chained_by` chains a `LabRunRequested` after Compare's
/// empty-cell press and after nothing else: not after the populated cell's press on the same
/// tuple (`#161`, the variant is the one dimension), not after one with no pair, not after a
/// `LabRunRequested` (a chain would feed itself), not after the Lab's own selection messages.
#[test]
fn only_the_compare_empty_cell_press_chains_a_lab_run_request() {
    let mut k = Clauses::default();
    let chained = lab_run_chained_by(&run_in_lab());
    k.check(
        matches!(chained, Some(Message::LabRunRequested)),
        format!("RunInLabFromCompare (T_C): {chained:?}, want Some(LabRunRequested)"),
    );
    for (name, msg) in [
        ("OpenLabFromCompare (T_C)", open_from_compare()),
        (
            "OpenLabFromCompare { pair: None, .. }",
            Message::OpenLabFromCompare {
                strategy: StrategyId::new("pairs_mr_h1"),
                pair: None,
                range: DateRange::Preset(Preset::Last90d),
            },
        ),
        ("LabRunRequested", req()),
        ("LabSelectPair(ETHUSDT)", to_eth()),
        (
            "LabSelectPrimaryStrategy(pairs_mr_h1)",
            Message::LabSelectPrimaryStrategy(StrategyId::new("pairs_mr_h1")),
        ),
        ("SwitchScreen(Lab)", Message::SwitchScreen(Screen::Lab)),
    ] {
        let got = lab_run_chained_by(&msg);
        k.check(got.is_none(), format!("{name}: {got:?}, want None"));
    }
    k.assert(
        "U3 (bug-log #299): only Compare's empty-cell press may chain a Lab run request, and it \
         chains exactly LabRunRequested",
    );
}

/// C1 — bug-log `#299`: the empty BTCUSDT cell of the production Compare view, clicked in one
/// `Simulator` tree, publishes one `RunInLabFromCompare` of its tuple T_C.
#[test]
fn an_empty_compare_cell_publishes_a_run_of_its_tuple() {
    assert_eq!(
        CELL_RUN_LABEL,
        ui::strings::COMPARE_CELL_RUN_LABEL,
        "HARNESS: CELL_RUN_LABEL is the production cell label"
    );
    let cockpit = compare(false);
    let (labels, _) = compare_clicks(&cockpit, CELL_RUN_LABEL, 0);
    let msgs = if labels > 0 {
        compare_clicks(&cockpit, CELL_RUN_LABEL, 1).1
    } else {
        Vec::new()
    };
    let mut k = Clauses::default();
    k.check(
        labels == 1,
        format!(
            "{CELL_RUN_LABEL:?} texts in the Compare view: {labels}, want 1 (the empty BTCUSDT \
             cell)"
        ),
    );
    k.check(
        msgs.len() == 1 && msgs.iter().all(is_run_in_lab_on_t_c),
        format!(
            "published {msgs:?}, want exactly one RunInLabFromCompare {{ pairs_mr_h1, (Binance, \
             BTCUSDT), Preset(Last90d) }}"
        ),
    );
    k.assert("C1 (bug-log #299): the empty Compare cell must publish a run of its tuple");
}

/// C2 — bug-log `#299`, C1's twin on the cell state (`#161`): with the BTCUSDT cell cached, the
/// Compare view draws no "Run", and a click on the cell's Sharpe publishes one
/// `OpenLabFromCompare` of T_C, after which nothing chains.
#[test]
fn a_populated_compare_cell_publishes_an_open_of_its_tuple() {
    assert_eq!(
        format!("{CELL_SHARPE:.2}"),
        CELL_KPI_LABEL,
        "HARNESS: the KPI label is the cached Sharpe as the matrix prints it"
    );
    let cockpit = compare(true);
    let runs = compare_clicks(&cockpit, CELL_RUN_LABEL, 0).0;
    let (labels, msgs) = compare_clicks(&cockpit, CELL_KPI_LABEL, 1);
    assert_eq!(
        labels, 1,
        "HARNESS: the populated BTCUSDT cell draws one {CELL_KPI_LABEL:?} text"
    );
    let mut k = Clauses::default();
    k.check(
        runs == 0,
        format!("{CELL_RUN_LABEL:?} texts in the Compare view: {runs}, want 0 (no empty cell)"),
    );
    k.check(
        msgs.len() == 1 && msgs.iter().all(is_open_from_compare_on_t_c),
        format!(
            "published {msgs:?}, want exactly one OpenLabFromCompare {{ pairs_mr_h1, Some((Binance, \
             BTCUSDT)), Preset(Last90d) }}"
        ),
    );
    let chained: Vec<Option<Message>> = msgs.iter().map(lab_run_chained_by).collect();
    k.check(
        chained.iter().all(Option::is_none),
        format!("lab_run_chained_by of what was published: {chained:?}, want None"),
    );
    k.assert(
        "C2 (bug-log #299): the populated Compare cell must publish an open of its tuple, which \
         chains nothing",
    );
}

/// D4 — bug-log `#299`, `update` alone, no chain: the empty cell's press and the populated
/// cell's press seed the same Lab (one helper): the Lab screen, T_C, the selected strategy and
/// the Compare range; neither starts a run; and the Lab they leave builds a run
/// (`lab_run_config`), so the empty cell's chained request can never meet `#300`'s refusal.
#[test]
fn the_empty_and_populated_compare_presses_seed_the_same_lab() {
    let base = || {
        let mut c = compare(false);
        c.compare_screen_state.range = DateRange::Preset(Preset::H1_2024);
        c
    };
    let b = base();
    assert!(
        b.current_screen == Screen::Compare
            && b.lab_state.strategy == Some(StrategyId::new("v0.sma"))
            && b.lab_state.pair == Some((Venue::Binance, eth()))
            && b.lab_state.range == DateRange::Preset(Preset::H1_2024)
            && b.selected_strategy != Some(StrategyId::new("pairs_mr_h1"))
            && b.compare_screen_state.range == DateRange::Preset(Preset::H1_2024)
            && !b.lab_run_inflight,
        "HARNESS: the base differs from T_C in the screen, the Lab's strategy, pair and range, \
         the selected strategy and the Compare range, and has no run in flight"
    );
    let mut k = Clauses::default();
    for (name, press) in [
        ("RunInLabFromCompare", run_in_lab()),
        ("OpenLabFromCompare", open_from_compare()),
    ] {
        let mut c = base();
        update(&mut c, press);
        let tuple = c.lab_state.tuple();
        k.check(
            c.current_screen == Screen::Lab && tuple == Some(t_c()),
            format!(
                "{name}: screen {:?}, tuple {tuple:?}; want Lab, T_C",
                c.current_screen
            ),
        );
        k.check(
            c.selected_strategy == Some(StrategyId::new("pairs_mr_h1"))
                && c.compare_screen_state.range == DateRange::Preset(Preset::Last90d),
            format!(
                "{name}: selected strategy {:?}, Compare range {:?}; want pairs_mr_h1, \
                 Preset(Last90d)",
                c.selected_strategy, c.compare_screen_state.range
            ),
        );
        k.check(
            !c.lab_run_inflight,
            format!("{name}: in flight {}, want false", c.lab_run_inflight),
        );
        let cfg = lab_run_config(&c.lab_state)
            .map(|r| (r.strategy_id.to_string(), r.symbol.to_string(), r.range));
        k.check(
            cfg == Some(run_key("pairs_mr_h1", "BTCUSDT", Preset::Last90d)),
            format!(
                "{name}: lab_run_config {cfg:?}, want Some((\"pairs_mr_h1\", \"BTCUSDT\", \
                 Preset(Last90d)))"
            ),
        );
    }
    k.assert(
        "D4 (bug-log #299): both Compare presses must seed the same Lab on the cell's tuple, start \
         nothing, and leave a Lab a run can be built for",
    );
}

/// G6 — bug-log `#299`, the binary's order: a click on Compare's empty cell runs its tuple once.
/// The press seeds the Lab with T_C; its chained request passes the door, spawns one
/// `pairs_mr_h1` × BTCUSDT × `Last90d` run, starts one `LabRun` activity, logs one `run_started`
/// and the Lab draws "Running…"; the completion stores the run under T_C, drawn, and the session
/// log holds one `run_started` and one `run_finished`.
#[test]
fn an_empty_compare_cell_press_runs_its_tuple_once() {
    let mut rig = Rig::compare(false);
    let (labels, msgs) = compare_clicks(&rig.c, CELL_RUN_LABEL, 1);
    assert_eq!(
        labels, 1,
        "HARNESS: the empty BTCUSDT cell draws one {CELL_RUN_LABEL:?} text"
    );
    rig.run(msgs);
    let mut k = Clauses::default();
    let tuple = rig.c.lab_state.tuple();
    k.check(
        rig.c.current_screen == Screen::Lab && tuple == Some(t_c()) && rig.c.lab_run_inflight,
        format!(
            "screen {:?}, tuple {tuple:?}, in flight {}; want Lab, T_C, true",
            rig.c.current_screen, rig.c.lab_run_inflight
        ),
    );
    let spawned = rig.spawned_runs();
    k.check(
        spawned == [run_key("pairs_mr_h1", "BTCUSDT", Preset::Last90d)]
            && rig.chains == 1
            && rig.dropped == 0,
        format!(
            "spawned {spawned:?}, chains {}, dropped {}; want [pairs_mr_h1 × BTCUSDT × Last90d], \
             1, 0",
            rig.chains, rig.dropped
        ),
    );
    let (started, tape) = (rig.log.started_pairs(), rig.tape.phases());
    k.check(
        started == pairs(&["Binance:BTCUSDT"]) && tape == [(ActivityKind::LabRun, Ph::Start)],
        format!(
            "run_started pairs {started:?}, tape {tape:?}; want [\"Binance:BTCUSDT\"], [(LabRun, \
             Start)]"
        ),
    );
    let (running, idle) = (
        clicks(&rig.c, RUNNING_LABEL, 0).0,
        clicks(&rig.c, RUN_LABEL, 0).0,
    );
    k.check(
        running == 1 && idle == 0,
        format!(
            "the Lab view draws {RUNNING_LABEL:?} {running} time(s) and {RUN_LABEL:?} {idle}; \
             want 1 and 0"
        ),
    );
    rig.step(ok(12, 2));
    let on_screen = rig.c.lab_state.last_run_on_screen().is_some();
    k.check(
        last_tuple(&rig.c) == Some(t_c()) && on_screen && !rig.c.lab_run_inflight,
        format!(
            "after the completion: last {:?}, drawn {on_screen}, in flight {}; want T_C, true, \
             false",
            last_tuple(&rig.c),
            rig.c.lab_run_inflight
        ),
    );
    let (n_started, finished) = (rig.log.started_pairs().len(), rig.log.finished());
    k.check(
        n_started == 1 && finished == 1,
        format!(
            "after the completion: run_started {n_started}, run_finished {finished}; want 1, 1"
        ),
    );
    k.assert("G6 (bug-log #299): a press on Compare's empty cell must run its tuple once");
}

/// G7 — bug-log `#299`, G6's twin on the press (`#161`): a click on the populated cell's Sharpe
/// opens the Lab on T_C and runs nothing: no chain, no spawn, no `LabRun` activity, no
/// `run_started`, and the Lab draws the idle "Run".
#[test]
fn a_populated_compare_cell_press_opens_its_tuple_and_runs_nothing() {
    let mut rig = Rig::compare(true);
    let (labels, msgs) = compare_clicks(&rig.c, CELL_KPI_LABEL, 1);
    assert_eq!(
        labels, 1,
        "HARNESS: the populated BTCUSDT cell draws one {CELL_KPI_LABEL:?} text"
    );
    rig.run(msgs);
    let mut k = Clauses::default();
    let tuple = rig.c.lab_state.tuple();
    k.check(
        rig.c.current_screen == Screen::Lab && tuple == Some(t_c()) && !rig.c.lab_run_inflight,
        format!(
            "screen {:?}, tuple {tuple:?}, in flight {}; want Lab, T_C, false",
            rig.c.current_screen, rig.c.lab_run_inflight
        ),
    );
    let spawned = rig.spawned_runs();
    k.check(
        spawned.is_empty() && rig.chains == 0 && rig.dropped == 0,
        format!(
            "spawned {spawned:?}, chains {}, dropped {}; want [], 0, 0",
            rig.chains, rig.dropped
        ),
    );
    let (started, tape) = (rig.log.started_pairs(), rig.tape.phases());
    k.check(
        started.is_empty() && tape.is_empty(),
        format!("run_started pairs {started:?}, tape {tape:?}; want [], []"),
    );
    let (idle, running) = (
        clicks(&rig.c, RUN_LABEL, 0).0,
        clicks(&rig.c, RUNNING_LABEL, 0).0,
    );
    k.check(
        idle == 1 && running == 0,
        format!(
            "the Lab view draws {RUN_LABEL:?} {idle} time(s) and {RUNNING_LABEL:?} {running}; \
             want 1 and 0"
        ),
    );
    k.assert(
        "G7 (bug-log #299): a press on a populated Compare cell must open its tuple and run nothing",
    );
}

/// G8 — bug-log `#299`, with a Lab run in flight (T_B, the base Lab's): a click on the empty
/// cell seeds the Lab with T_C and its chained request is dropped at the door, so no second run
/// starts (the cell stays enabled while a Lab run is in flight, a decision of the bug-log `#299`
/// fix); the run in flight keeps its tuple, so its completion is stored under T_B and not drawn
/// (ADR-0055 D10.2).
#[test]
fn an_empty_compare_cell_press_while_a_lab_run_is_in_flight_starts_no_second_run() {
    let mut rig = Rig::compare(false);
    rig.step(req());
    assert!(
        rig.c.lab_run_inflight,
        "HARNESS: the base Lab's request left a run in flight"
    );
    let _ = rig.tape.phases();
    let (labels, msgs) = compare_clicks(&rig.c, CELL_RUN_LABEL, 1);
    assert_eq!(
        labels, 1,
        "HARNESS: the empty BTCUSDT cell draws one {CELL_RUN_LABEL:?} text"
    );
    rig.run(msgs);
    let mut k = Clauses::default();
    let spawned = rig.spawned_runs();
    k.check(
        spawned == [run_key("v0.sma", "ETHUSDT", Preset::H1_2024)]
            && rig.dropped == 1
            && rig.chains == 1,
        format!(
            "spawned {spawned:?}, dropped {}, chains {}; want [v0.sma × ETHUSDT × H1_2024] (T_B's \
             only), 1, 1",
            rig.dropped, rig.chains
        ),
    );
    let tuple = rig.c.lab_state.tuple();
    k.check(
        rig.c.lab_run_inflight && tuple == Some(t_c()),
        format!(
            "in flight {}, tuple {tuple:?}; want true, T_C (the press navigated)",
            rig.c.lab_run_inflight
        ),
    );
    let (started, tape) = (rig.log.started_pairs(), rig.tape.phases());
    k.check(
        started == pairs(&["Binance:ETHUSDT"]) && tape.is_empty(),
        format!("run_started pairs {started:?}, tape {tape:?}; want [\"Binance:ETHUSDT\"], []"),
    );
    rig.step(ok(12, 2));
    let on_screen = rig.c.lab_state.last_run_on_screen().is_some();
    let finished = rig.log.finished();
    k.check(
        last_tuple(&rig.c) == Some(t_b()) && !on_screen && !rig.c.lab_run_inflight && finished == 1,
        format!(
            "after the completion: last {:?}, drawn {on_screen}, in flight {}, run_finished \
             {finished}; want T_B, false, false, 1",
            last_tuple(&rig.c),
            rig.c.lab_run_inflight
        ),
    );
    k.assert(
        "G8 (bug-log #299): a press on Compare's empty cell while a Lab run is in flight must \
         start no second run and leave the run in flight keyed to its own tuple",
    );
}

/// G9 — bug-log `#299`, G8's twin on in flight (`#161`): after the base Lab's run completed, a
/// click on the empty cell runs T_C: a second spawn, a `LabRun` Start (G8's empty tape's twin),
/// the run stored under T_C, two `run_started` and two `run_finished`.
#[test]
fn an_empty_compare_cell_press_after_the_run_completed_runs_its_tuple() {
    let mut rig = Rig::compare(false);
    rig.run(vec![req(), ok(12, 2)]);
    assert!(
        !rig.c.lab_run_inflight,
        "HARNESS: the base Lab's run completed"
    );
    let _ = rig.tape.phases();
    let (labels, msgs) = compare_clicks(&rig.c, CELL_RUN_LABEL, 1);
    assert_eq!(
        labels, 1,
        "HARNESS: the empty BTCUSDT cell draws one {CELL_RUN_LABEL:?} text"
    );
    rig.run(msgs);
    let mut k = Clauses::default();
    let spawned = rig.spawned_runs();
    k.check(
        spawned
            == [
                run_key("v0.sma", "ETHUSDT", Preset::H1_2024),
                run_key("pairs_mr_h1", "BTCUSDT", Preset::Last90d),
            ]
            && rig.dropped == 0
            && rig.chains == 1,
        format!(
            "spawned {spawned:?}, dropped {}, chains {}; want [T_B's run, pairs_mr_h1 × BTCUSDT × \
             Last90d], 0, 1",
            rig.dropped, rig.chains
        ),
    );
    let tuple = rig.c.lab_state.tuple();
    k.check(
        rig.c.lab_run_inflight && tuple == Some(t_c()),
        format!(
            "in flight {}, tuple {tuple:?}; want true, T_C",
            rig.c.lab_run_inflight
        ),
    );
    let (started, tape) = (rig.log.started_pairs(), rig.tape.phases());
    k.check(
        started == pairs(&["Binance:ETHUSDT", "Binance:BTCUSDT"])
            && tape == [(ActivityKind::LabRun, Ph::Start)],
        format!(
            "run_started pairs {started:?}, tape {tape:?}; want [\"Binance:ETHUSDT\", \
             \"Binance:BTCUSDT\"], [(LabRun, Start)]"
        ),
    );
    rig.step(ok(12, 2));
    let (n_started, finished) = (rig.log.started_pairs().len(), rig.log.finished());
    k.check(
        last_tuple(&rig.c) == Some(t_c())
            && !rig.c.lab_run_inflight
            && n_started == 2
            && finished == 2,
        format!(
            "after the completion: last {:?}, in flight {}, run_started {n_started}, run_finished \
             {finished}; want T_C, false, 2, 2",
            last_tuple(&rig.c),
            rig.c.lab_run_inflight
        ),
    );
    k.assert(
        "G9 (bug-log #299): a press on Compare's empty cell after the run completed must run its \
         tuple",
    );
}

/// G10 — bug-log `#299`, G6's twin on the click count (`#161`): two clicks on the empty cell in
/// one `Simulator` tree (one batch) publish two presses, and their two chained requests start
/// one run: the second meets the door; the completion pairs the session log.
#[test]
fn a_double_click_on_an_empty_compare_cell_starts_one_run() {
    let mut rig = Rig::compare(false);
    let (labels, msgs) = compare_clicks(&rig.c, CELL_RUN_LABEL, 2);
    assert_eq!(
        labels, 1,
        "HARNESS: the empty BTCUSDT cell draws one {CELL_RUN_LABEL:?} text"
    );
    let mut k = Clauses::default();
    k.check(
        msgs.len() == 2 && msgs.iter().all(is_run_in_lab_on_t_c),
        format!("published {msgs:?}, want two RunInLabFromCompare of T_C"),
    );
    rig.run(msgs);
    let spawned = rig.spawned_runs();
    k.check(
        spawned == [run_key("pairs_mr_h1", "BTCUSDT", Preset::Last90d)]
            && rig.chains == 2
            && rig.dropped == 1,
        format!(
            "spawned {spawned:?}, chains {}, dropped {}; want [pairs_mr_h1 × BTCUSDT × Last90d], \
             2, 1",
            rig.chains, rig.dropped
        ),
    );
    let (started, tape) = (rig.log.started_pairs(), rig.tape.phases());
    let tuple = rig.c.lab_state.tuple();
    k.check(
        started == pairs(&["Binance:BTCUSDT"])
            && tape == [(ActivityKind::LabRun, Ph::Start)]
            && rig.c.lab_run_inflight
            && tuple == Some(t_c()),
        format!(
            "run_started pairs {started:?}, tape {tape:?}, in flight {}, tuple {tuple:?}; want \
             [\"Binance:BTCUSDT\"], [(LabRun, Start)], true, T_C",
            rig.c.lab_run_inflight
        ),
    );
    rig.step(ok(12, 2));
    let (n_started, finished) = (rig.log.started_pairs().len(), rig.log.finished());
    k.check(
        !rig.c.lab_run_inflight && n_started == 1 && finished == 1,
        format!(
            "after the completion: in flight {}, run_started {n_started}, run_finished \
             {finished}; want false, 1, 1",
            rig.c.lab_run_inflight
        ),
    );
    k.assert("G10 (bug-log #299): a double click on Compare's empty cell must start one run");
}

/// Each binary's iced `update`, the wrapper (W3, W4; ADR-0055 D10.6), flattened whole: the chain
/// read first, `update_inner` called once, the chained request batched with its result.
const WRAPPER: &str = "fnupdate(&mutself,msg:Message)->iced::Task<Message>{\
    letchained_lab_run=ui::lab::runner::lab_run_chained_by(&msg);\
    lettask=self.update_inner(msg);\
    ifletSome(run_request)=chained_lab_run{\
    iced::Task::batch([task,iced::Task::done(run_request)])\
    }else{task}}";

/// The needles W3 and W4 share: the wrapper whole and its header, `update_inner(` twice (the
/// definition and the wrapper's one call), `wiring` once, `lab_run_chained_by(` once,
/// `chained_lab_run` twice, and no `RunInLabFromCompare`, hand-built request or `r#`.
fn wrapper_needles(wiring: &'static str) -> [(&'static str, usize); 9] {
    [
        (WRAPPER, 1),
        (WRAPPER_HEADER, 1),
        ("update_inner(", 2),
        (wiring, 1),
        ("lab_run_chained_by(", 1),
        ("chained_lab_run", 2),
        ("RunInLabFromCompare", 0),
        ("Task::done(Message::LabRunRequested", 0),
        ("r#", 0),
    ]
}

/// W3 — bug-log `#299` (`#190` wiring, `#191` citation; ADR-0055 D10.6): `cockpit_live`'s iced
/// `update` is a wrapper, so Compare's empty-cell run does not depend on how the binary handles
/// the press. It reads `ui::lab::runner::lab_run_chained_by(&msg)` (the definition U3 pins and
/// the Rig replays), hands the message to `update_inner` once, and returns
/// `iced::Task::batch([task, iced::Task::done(run_request)])` when a request is chained, else
/// `task`. No early return inside `update_inner` (the markers return, the `select_pair` fetches,
/// a future refetch keyed on the Lab's pair: T299-R2-P23) can drop the run, and the request comes
/// back through the wrapper, the door, `lab_run_cfg` and `update`'s arm like a Run press.
///
/// - The wrapper, flattened whole, once: nothing else runs in it, and the result of its one
///   `update_inner` call is what is batched (T299-R2-P8, R2-OP).
/// - `update_inner(` 2, its definition and that call: nothing else calls it, so no message
///   bypasses the chain. `AppState::update,` 1: the `iced::application` wiring names the
///   wrapper (T299-R2-P21).
/// - `lab_run_chained_by(` 1 is two-sided: 0 under T299-R2-P9 (a binary-local copy), 2 under
///   T299-R2-P14 (a second call). `chained_lab_run` 2 (the capture and the `if let`) catches a
///   re-binding (T299-R2-P15).
/// - `RunInLabFromCompare` 0: no binary code names the variant, so no binary-local copy decides
///   what chains; `Task::done(Message::LabRunRequested` 0: no request is built by hand, so the
///   chained one is `lab_run_chained_by`'s; no `r#`.
///
/// Declared trade-offs (W1's form): `RunInLabFromCompare` 0 counts every production mention, so
/// a future reader (a refetch keyed on the press: T299-OS-1, R2-P20) raises it in the same
/// commit, deliberately; such a reader no longer drops the run, but its author must re-pin it
/// here. The wrapper needle pins one spelling of the shape; an equivalent spelling reds it and
/// must be re-pinned. That the batch runs both tasks is iced's `Task::batch` contract, REASONED,
/// not run here (the Rig replays the request after the wrapper's inner call).
#[test]
fn the_binary_chains_a_lab_run_request_after_an_empty_compare_cell_press() {
    let (production, line_of) = production_flat(COCKPIT_LIVE_SRC, "cockpit_live.rs");
    assert_eq!(
        production.matches(UPDATE_HEADER).count(),
        1,
        "HARNESS: cockpit_live.rs holds one `fn update_inner(&mut self, msg: Message) -> \
         iced::Task<Message> {{`"
    );
    let k = needle_report(&production, &line_of, &wrapper_needles("AppState::update,"));
    k.assert(
        "W3 (bug-log #299): cockpit_live.rs's iced update must be a wrapper that reads \
         ui::lab::runner::lab_run_chained_by, calls update_inner once and batches the chained Lab \
         run request with its result, and nothing else may call update_inner",
    );
}

/// W4 — bug-log `#299`, W3 for the fixtures binary (no `mod tests`: the whole file is
/// production): `cockpit.rs`'s iced `update` is the same wrapper, so the chained request comes
/// back through `update_inner`, builds its `lab_run_cfg` from the tuple the press selected and
/// reaches `#300`'s synthetic completion like a Run press, whatever `update_inner` returns for
/// the press (its `cross_link_strategies` return included). The needles are W3's, with the
/// wiring `App::update,`.
#[test]
fn the_fixtures_binary_chains_a_lab_run_request_after_an_empty_compare_cell_press() {
    let (fixtures, line_of) = flatten(COCKPIT_SRC);
    assert_eq!(
        fixtures.matches("modtests{").count(),
        0,
        "HARNESS: cockpit.rs holds no `mod tests {{`, so the whole file is production"
    );
    let k = needle_report(&fixtures, &line_of, &wrapper_needles("App::update,"));
    k.assert(
        "W4 (bug-log #299): the fixtures cockpit.rs's iced update must be the same wrapper: \
         ui::lab::runner::lab_run_chained_by read first, update_inner called once, the chained Lab \
         run request batched with its result",
    );
}
