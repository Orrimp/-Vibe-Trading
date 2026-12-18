//! bug-log `#246` (ADR-0055 D10) — a Lab run's result is drawn only under the tuple it was
//! requested for, at the rendered-PIXEL layer (AD-10); since bug-log `#279`, also after a second
//! run request batched while the run is in flight (L8, L9); since bug-log `#300`, a run request
//! with no pair draws nothing of a run (L10, with L11 its populated twin); since bug-log `#278`
//! (ADR-0055 D10.7), the Lab chart draws the Lab's pair after every pair writer (L12-L18); since
//! bug-log `#274` (ADR-0055 D10.8), a run's outcome (a failed run's red `⚠` line and "Retry", a
//! no-data notice) draws only under the tuple the run was requested for (L19-L22); since bug-log
//! `#275` (ADR-0055 D10.9), a run's fills are drawn only with its result (L23-L25), and since its
//! review round not beside a same-tuple re-run's (L26); since bug-log `#276` (ADR-0055 D10.10),
//! a run, its fills and a cold report are drawn only under the SMA windows they ran, the delta
//! badge pairs an SMA A/B, and the SMA editor is drawn for every strategy that reads the windows
//! (L27-L33); since bug-logs `#337` and `#338` (ADR-0055 D10.11), a run's result is drawn with
//! its own fills or none, never the live ledger's or a seed's, and the ledger's come back when
//! the result goes, an SMA edit that hides the result included (L7 rewritten, L34-L36); since
//! bug-log `#351` (ADR-0055 D10.12), a run's result is drawn with none of the live strategy's
//! signals, a re-run in flight beside it included, and they are drawn while no result is on
//! screen, a hidden one included (L37, L38); since bug-log `#352` (ADR-0055 D10.13), the
//! "Open position" tile draws "—" beside a run's result whatever the paper loop holds, a
//! re-run in flight included, and the paper loop's row while no result is on screen, a
//! hidden one included (L39, L40).
//!
//! ## What this file drives
//!
//! Every frame is built inside `test_support::program_from_build` (the run mirrors are not
//! cloned, `lab/state.rs`'s `impl Clone`, so `program_from_cockpit` would lose them: the `#215`
//! clone trap) and rendered with `iced_test::screenshot` at 1600×900, scale 1.0, Dark, after
//! `ui::force_chart_utc_for_tests()`. Every message goes through [`step`], the binary's order:
//! the production `ui::lab::run_mirror::LabRunMirror::observe`, then the production
//! `ui::state::update`, then the returned markers message through `step` again (iced runs the
//! binary's `Task::done` through `AppState::update`). Since bug-log `#279` the binary first
//! drops a `LabRunRequested` while a Lab run is in flight, through the production
//! `ui::lab::runner::is_lab_run_request_while_in_flight` as its `update`'s first statement, and
//! `step` does too; only DP and DB send such a request, and FC's press chains one. NR sends one with no pair, which
//! `step`'s door admits and `update` refuses (bug-log `#300`). Since bug-log `#299` the binary's
//! iced `update` is a wrapper that reads `ui::lab::runner::lab_run_chained_by` first, hands the
//! message to `update_inner` (the door, `observe`, `update` above) and then runs the chained
//! request; [`step`] replays it (the chain, then [`step_inner`], then the request through
//! `step`), and only RC and FC send a press that chains one. The test calls no clock:
//! `observe`'s clock is `OffsetDateTime::UNIX_EPOCH`, and no frame draws `generated_at`.
//!
//! [`lab`]: `test_support::charts_screen_cockpit()`, `Screen::Lab`, strategy `v0.sma`, pair
//! Binance `BTCUSDT` (`selected_symbol` the same), `set_range(Preset(H1_2024))`, the source the
//! default Synthetic, and `lab_report_roots = Vec::new()`, so no report walk touches the box and
//! the equity overlay's cold path always misses. The cold frames alone (CR, CD, CT, CW; bug-log
//! `#276`) read a root: a fresh directory under `CARGO_TARGET_TMPDIR` holding their
//! [`COLD_REPORTS`] (each with its `signal:` line, `test_support::lab_report_with_sma_signal`),
//! held until the screenshot returns and then deleted.
//!
//! **Summaries.** S, a BTCUSDT run: `bars` are `synthetic_candles` of BTCUSDT from SOLUSDT's
//! seed (a stale bar draw is visible; the fixed fixture epoch), `equity_series`
//! `(bars[i].close_ts, 100 000 + 320·i)` (all in-window, so the equity axis is drawn), `kpis`
//! `fake_run_report_mirror_pair().0.kpis` (+3.20 %, max DD 8 %, 12 trades), `fills`
//! `synthetic_fills_for(Binance, BTCUSDT, 2)`, `position_curve` `[(bars[20].close_ts, 0.5),
//! (bars[40].close_ts, 0)]`. S0 is S with no fills (the mirror holds no fills, so S and S0
//! store the same mirror). S_eth_last / S_eth_prev, ETHUSDT runs: no bars (the chart draws the
//! buffer's ETH bars), `equity_series` over the close times of the buffer's own ETH candles,
//! `kpis` the fixture pair's `.0` / `.1`, no fills, no position curve. S′ (bug-log `#276`'s A/B
//! frames) is S with the fixture pair's `.1` KPIs and an equity rise of 120 per bar, so the
//! badge's deltas are not 0.
//!
//! **Frames.**
//!
//! | frame | build | expected |
//! |---|---|---|
//! | EA | `lab()` | idle reference (v0.sma × BTCUSDT) |
//! | R | `lab()` + Requested + Completed(Ok(S)) | populated: KPIs, curve, "Re-run", S's bars and S's 2 fills |
//! | RD | `lab()` + Requested + Completed(Ok(S0)) + `ChartMarkersLoaded(Ok(synthetic_fills_for(Binance, BTCUSDT, 2)))` | = Z0 (bug-log `#337`: the ledger's 2, fetched after a run with no fills, are not drawn beside it; HEAD drew them, = R) |
//! | R0 | `lab()` + Requested + Completed(Ok(S0)) | = Z0 (bug-log `#337`: the seeded 4 are not drawn beside a run with no fills; HEAD drew them) |
//! | ES | `lab()` + `LabSelectPrimaryStrategy(pairs_mr_h1)` | idle reference |
//! | MS | `lab()` + Requested + `LabSelectPrimaryStrategy(pairs_mr_h1)` + Completed(Ok(S)) | = ES |
//! | EP | `lab()` + `LabSelectPair(Binance, ETHUSDT)` | idle reference |
//! | MP | `lab()` + Requested + `LabSelectPair(Binance, ETHUSDT)` + Completed(Ok(S)) (the bug-log's scenario) | = EP |
//! | B | `lab()` + Requested + `LabSelectPair(ETH)` + `LabSelectPair(BTC)` + Completed(Ok(S)) | = R |
//! | P1 | EP + Requested + Completed(Ok(S_eth_last)) | one ETH run, no badge |
//! | P2 | EP + Requested + Completed(Ok(S_eth_prev)) + Requested + Completed(Ok(S_eth_last)) | the delta badge |
//! | PX | `lab()` + Requested + `LabSelectPair(ETH)` + Completed(Ok(S_eth_prev)) + Requested + Completed(Ok(S_eth_last)) | = P1; PX and P2 differ only in whether the first Requested comes before or after `LabSelectPair(ETH)` |
//! | RN | `lab()` + Requested + Completed(Ok(S without bars)) | EA's price axis (the chart falls back to the buffer's bars); R and RN differ in the summary's bars only |
//! | RP | `lab()` + Requested + Completed(Ok(S without a position curve)) | EA's position strip; R and RP differ in the summary's position curve only |
//! | DP | `lab()` + Requested + `LabSelectPair(ETH)` + Requested + Completed(Ok(S)) (bug-log `#279`: the second request, in flight, is dropped at the door) | = EP (as MP) |
//! | DB | `lab()` + Requested + `LabSelectPair(ETH)` + Requested + `LabSelectPair(BTC)` + Completed(Ok(S)) | = R (as B) |
//! | EN | `lab_without_pair()`: `lab()` with `lab_state.pair = None` (strategy v0.sma; `selected_symbol` stays BTCUSDT, so the chart draws BTCUSDT's bars) | the no-pair idle reference: "Select pair & strategy" (disabled), Tune… |
//! | NR | EN + Requested (bug-log `#300`: `step`'s door admits it, `update` refuses it) | = EN |
//! | RQ | `lab()` + Requested | in flight: "Running…", Stop, the spinner at phase 0 (bug-log `#303`), the indeterminate bar, no Tune… |
//! | OC | `lab()` + `OpenLabFromCompare(v0.sma, Some(Binance ETHUSDT), H1_2024)` (bug-log `#278`: a cached Compare cell's press) | = EP |
//! | OB | `lab()` + the same press on BTCUSDT, the Lab's own coin | = EA |
//! | LS | `lab_split_eth()`: `lab()` with the Lab's pair on ETHUSDT and `selected_symbol` left on BTCUSDT, no message | = EP |
//! | RC | `lab()` + `RunInLabFromCompare(v0.sma, Binance ETHUSDT, H1_2024)` (an empty cell's "Run"; `step` chains its request, so it is in flight) | = EQ |
//! | EQ | `lab()` + `LabSelectPair(ETH)` + Requested | the chip's in-flight reference |
//! | SS / SB | `lab()` + `SelectSymbol(Binance, ETHUSDT)` / `(BTCUSDT)` | SS = SB (the Lab has a pair) |
//! | SN / SNB | `lab_without_pair()` + the same two | SN ≠ SNB (no pair: the chart follows) |
//! | PF | EP + Requested + Completed(Ok(S_eth_run)) | the chip's reference with a run of its own: S_eth_run is S_eth_last with ETHUSDT bars from SOLUSDT's seed and 2 ETHUSDT fills |
//! | PFN | EP + Requested + Completed(Ok(S_eth_run without its fills)) (bug-log `#278`, review round) | ≠ PF (the fills alone) and ≠ P1 (the bars alone) |
//! | MC | OC + Requested + Completed(Ok(S_eth_run)) | = PF |
//! | FE | `lab()` + Requested + Completed(Err(FAILURE)) (bug-log `#274`) | the populated state: "Retry" and the red `⚠` line under the run's own tuple |
//! | FP | `lab()` + `LabSelectPair(ETH)` + Requested + Completed(Err(FAILURE)) | FE on the ETHUSDT layout: the detector for FM and FC |
//! | FM | `lab()` + Requested + `LabSelectPair(ETH)` + Completed(Err(FAILURE)) (the entry's scenario) | = EP |
//! | FC | `lab()` + Requested + `RunInLabFromCompare(v0.sma, Binance ETHUSDT, H1_2024)` + Completed(Err(FAILURE)) (the `#325` form: `step` chains the cell's request and the door drops it) | = EP |
//! | FB | `lab()` + Requested + `LabSelectPair(ETH)` + Completed(Err(FAILURE)) + `LabSelectPair(BTC)` (the switch back) | = FE |
//! | NP | `lab()` + `LabSelectPair(ETH)` + Requested + Completed(Err(no-data notice)) | the notice drawn under its own tuple, beside "Run": the detector for NM |
//! | NM | `lab()` + Requested + `LabSelectPair(ETH)` + Completed(Err(no-data notice)) | = EP |
//! | ZA | `lab_no_markers()` (`lab()` with an empty `Ready` marker slot) + `pairs_mr_h1` + `v0.sma` (bug-log `#275`) | T_A, no run, no markers |
//! | Z0 | `lab_no_markers()` + Requested + Completed(Ok(S0)) | S0's result on screen, no markers |
//! | RZ | `lab_no_markers()` + Requested + Completed(Ok(S)) | S's result and its 2 fills, tagged with its id: = R |
//! | RS | RZ + `pairs_mr_h1` | the result dropped; the run slot keeps S's 2 fills, hidden: = ZS |
//! | ZS | `lab_no_markers()` + `pairs_mr_h1` | no run, no markers |
//! | QS | `lab_no_markers()` + `ChartMarkersLoaded(Ok(S's 2 fills))` + `pairs_mr_h1` | the ledger's 2 fills (no run) stay drawn: ≠ ZS |
//! | RB | RS + `v0.sma` | T_A back with no result: = ZA |
//! | ZZ | `lab_no_markers()` + Requested + Completed(Ok(S0)) + Requested + Completed(Ok(S0)) (bug-log `#275`, review round) | two runs of T_A, no markers: the two-run reference (the delta badge, all zero, moves the rows below the Run row) |
//! | RR | `lab_no_markers()` + Requested + Completed(Ok(S)) + Requested + Completed(Ok(S0)) (the review round's scenario: a re-run of the same tuple with no fills) | = ZZ (the slot keeps S's 2 fills, hidden) |
//! | RF | `lab_no_markers()` + Requested + Completed(Ok(S0)) + Requested + Completed(Ok(S)) | the second run's 2 fills drawn on the two-run layout: ≠ ZZ |
//! | WE | `lab_no_markers()` + `LabSetSmaFast("10")` (bug-log `#276`) | idle under 10/50: the reference for RW, MW and CW |
//! | RW | `lab_no_markers()` + Requested + Completed(Ok(S)) + `fast "10"` (the entry's scenario) | = WE |
//! | WK | `lab_no_markers()` + `fast "20"` + Requested + Completed(Ok(S)) | a run drawn with `20` typed: RK's reference |
//! | RK | `lab_no_markers()` + Requested + Completed(Ok(S)) + `fast "20"` (the windows kept) | = WK |
//! | WB | RW + `fast ""` (the windows back) | = RZ |
//! | WZ | `lab_no_markers()` + `fast "10"` + Requested + Completed(Ok(S)) + `fast ""` (`""` resets) | = ZA |
//! | WJ | `lab_no_markers()` + `fast "1"` + Requested + Completed(Ok(S)) | a 20/50 run, editor `1`: WD's reference |
//! | WD | `lab_no_markers()` + `fast "10"` + Requested + Completed(Ok(S)) + `fast "1"` (a draft keeps 10/50) | = WJ |
//! | MW | `lab_no_markers()` + Requested + `fast "10"` + Completed(Ok(S)) (a mid-run edit) | = WE |
//! | MB | `lab_no_markers()` + Requested + `fast "10"` + `fast ""` + Completed(Ok(S)) | = RZ |
//! | MR | `lab_no_markers()` + Requested + `fast "10"` + Completed(Ok(S)) + `fast ""` | = RZ (the run's own fills, dispatched at the completion and hidden until the windows came back) |
//! | WW | `lab_no_markers()` + `fast "10"` + Requested + Completed(Ok(S′)) + Requested + Completed(Ok(S)) | two runs at one window: the badge's reference |
//! | AB | `lab_no_markers()` + Requested + Completed(Ok(S′)) + `fast "10"` + Requested + Completed(Ok(S)) (an SMA A/B) | = WW |
//! | AO | `lab_no_markers()` + Requested + `fast "10"` + Completed(Ok(S′)) + Requested + Completed(Ok(S)) | = WW (the run stored off screen pairs) |
//! | WR | `lab_no_markers()` + `fast "10"` + Requested + Completed(Ok(S)) | AB's second run alone: no badge |
//! | CR | `lab_no_markers()`, a root holding the older 20/50 report (rising) | the cold curve |
//! | CD | `lab_no_markers()`, a root holding it and the newer 10/50 report (falling; the entry's restart scenario) | = CR |
//! | CT | CD + `fast "10"` | the falling curve: ≠ CD |
//! | CW | CR + `fast "10"` (no report answers 10/50) | = WE |
//! | XC | `lab_no_markers()` + `OpenLabFromCompare(sma_crossover, Some(Binance BTCUSDT), H1_2024)` (an alias of the SMA arm) | XT's reference: the editor drawn empty |
//! | XT | `lab_no_markers()` + `fast "10"` + XC's press | the editor reads `10`: ≠ XC |
//! | XQ | `lab_no_markers()` + `fast "10"` + `pairs_mr_h1` (reads no windows) | = ZS |
//! | QZ | `lab_no_markers()` + `ChartMarkersLoaded(Ok(S's 2 fills))` + Requested + Completed(Ok(S0)) (bug-log `#337`: the ledger's fills fetched before a run with no fills) | = Z0 (HEAD: = RZ) |
//! | RL | `lab_no_markers()` + Requested + Completed(Ok(S)) + `ChartMarkersLoaded(Ok(synthetic_fills_for(Binance, BTCUSDT, 4)))` (bug-log `#338`: a ledger fetch that lands after the completion) | = RZ (HEAD: = R4) |
//! | R4 | `lab_no_markers()` + Requested + Completed(Ok(S with 4 fills)) | the run's own 4 fills: L7's detector against RL |
//! | QL | `lab_no_markers()` + the same 4-fill fetch + Requested + Completed(Ok(S)) + `pairs_mr_h1` (bug-log `#338`: the result goes) | = ES (the ledger's 4 drawn again; HEAD: = ZS) |
//! | SE | `lab()` + `fast "10"` (bug-log `#338`) | the seed's 4 under 10/50, no run: SW's reference |
//! | SW | `lab()` + Requested + Completed(Ok(S)) + `fast "10"` (bug-log `#338`: an SMA edit hides the run over the seed) | = SE (the seed's 4 drawn while the run is hidden; HEAD: = RW, none) |
//! | GE | `lab_no_markers()` + `ChartSignalsLoaded(Ok(3 BTCUSDT signals at minutes 15, 30, 45))` + `pairs_mr_h1` + `v0.sma` (bug-log `#351`: ZA with the live ledger's signals) | the 3 ghost triangles over the buffer's bars, no run: L37's detector against ZA |
//! | GZ | `lab_no_markers()` + the 3 signals + Requested + Completed(Ok(S)) (bug-log `#351`) | = RZ (HEAD: RZ with the 3 ghosts over S's bars) |
//! | GL | `lab_no_markers()` + Requested + Completed(Ok(S)) + the 3 signals (a fetch after the completion) | = RZ (HEAD: = GZ) |
//! | G0 | `lab_no_markers()` + the 3 signals + Requested + Completed(Ok(S0)) (a run with no fills) | = Z0 (HEAD: Z0 with the 3 ghosts) |
//! | GV | `lab_no_markers()` + the 3 signals + `fast "10"` (bug-log `#351`) | the 3 under 10/50, no run: GW's reference |
//! | GW | `lab_no_markers()` + the 3 signals + Requested + Completed(Ok(S)) + `fast "10"` (the result hidden, still stored) | = GV (the 3 drawn while the run is hidden, on both trees) |
//! | RI | `lab_no_markers()` + Requested + Completed(Ok(S)) + Requested (bug-log `#351`: a re-run in flight; `LabRunRequested` keeps S's result on screen) | S's result and fills with the in-flight Run row: GI's partner |
//! | GI | `lab_no_markers()` + the 3 signals + Requested + Completed(Ok(S)) + Requested | = RI (HEAD: RI with the 3 ghosts) |
//! | VA | `lab_no_markers()` + `PositionsRefreshed(vec![])` (the paper loop flat) + `pairs_mr_h1` + `v0.sma` (bug-log `#352`) | ZA with the none text: L39's detector against ZA |
//! | V0 | `lab_no_markers()` + the paper loop flat + Requested + Completed(Ok(S0)) | = Z0 (HEAD: Z0 with the none text, not the paper BTCUSDT row) |
//! | VI | `lab_no_markers()` + the paper loop flat + Requested + Completed(Ok(S)) + Requested (a re-run in flight) | = RI (HEAD: RI with the none text) |
//! | VW | `lab_no_markers()` + the paper loop flat + Requested + Completed(Ok(S)) + `fast "10"` (the result hidden, still stored) | RW with the none text: L40's detector against RW, on both trees |
//!
//! ## The bands
//!
//! Measured by the `#[ignore]` `measure` test on 2026-11-30 (macOS dev box, HEAD `110a9927`
//! plus this fix at red-first stage E1; no reference frame dispatches a run, so the references
//! are the fixed code's) and read off its PNGs one pixel row at a time (ADR-0092's rule after
//! bug-log `#96`: a band is stated with the render it came from). Non-background rows, x ≥ the
//! 180 px sidebar, inclusive:
//!
//! ```text
//!                  BTCUSDT frames (EA, R, ES)   ETHUSDT frames (EP, P1)   P2 (with the badge)
//! toolbar badge    16..38                       16..38                    16..38
//! pair chips       50..81                       50..81                    50..81
//! Run row          213..245                     213..245                  213..246
//! Buys/Sells card  257..349 (its Net wraps)     257..326                  259..328
//! KPI strip        362..527                     338..504                  340..506
//! chart            539..625                     516..614                  518..614
//! position strip   628..704                     628..704                  628..704
//! volume histogram 719..814                     719..814                  719..814
//! status bar       875..899                     875..899                  875..899
//! ```
//!
//! - BODY: rows `[44, H − 24)`, below the toolbar row (its cache badge ends at row 38) and above
//!   the 24 px status bar. The toolbar is excluded because its badge reflects the filesystem and
//!   the wall clock (the `LabRunCompleted` arm probes the working directory's `data/yahoo` with
//!   `SystemTime::now()`), not because it differs: `measure` printed 0 differing toolbar px for
//!   every frame pair it compares.
//! - RUN: rows `[206, 252)` (`lab_stop_render.rs`'s band; the Run button, "Re-run" and the delta
//!   badge, clear of the range chips that end at row 201 and the card that starts at 257).
//! - KPI and CHART move with the pair, because the Buys/Sells card's `Net` wraps to two lines on
//!   BTCUSDT and not on ETHUSDT: KPI `[356, 534)` and CHART `[534, 627)` on a BTCUSDT frame, KPI
//!   `[332, 511)` and CHART `[511, 627)` on an ETHUSDT frame (used only to split L3's and L5's
//!   failure counts). POSITION `[627, 712)`.
//! - PRICE_AXIS: rows `[536, 592)`, x `[180, 246)` on a BTCUSDT frame: the chart's left price
//!   labels (measured at x 191..241, rows 543..586, on EA and R), clear of the plot (its line
//!   starts at x 252) and of the time labels (from row 595). They depend on the bars alone: R
//!   (S's other-seed bars) differs from EA there, RN (no bars, so the buffer's) does not.
//! - TILE: rows `[257, 321)`, x `[758, W)`: the "Open position" tile's box beside the
//!   Buys/Sells card (bug-log `#352`; measured on ZA's E1 PNG: border rows 257-259 and
//!   319-321, columns 758-759 and 1583). Inside it, x `[762, 1580)`: TILE_LABEL rows
//!   `[260, 288)`, where "Open position" inks rows 272..283, and TILE_BODY rows `[288, 312)`,
//!   where the row, the none text or "—" inks rows 294..306 from column 770. In the two-run
//!   frames (AB, AO, P2, RF, RR, WW, ZZ) the strip sits 2 rows lower (272..283 → 274..285,
//!   294..306 → 296..308), still inside both bands; L39 and L40 read V, Z and R frames only.
//!
//! `DOWN_500` and `ACCENT` are the Dark tokens within ±24 per channel (`lab_stop_render.rs`'s
//! classifier); the rightmost-`ACCENT` column uses ±10 (`lab_buy_sell_overlay_render.rs`).
//! Foreground is integer luma `(2r + 5g + b) / 8 > 70` (`activity_tape_failed_hold_render.rs`).
//!
//! **Measured** (the floors are fixed literals, the measured value halved, never recomputed):
//!
//! | what | measured | floor |
//! |---|---|---|
//! | KPI `DOWN_500`, R / EA (the max-DD figure) | 233 / 0 | [`KPI_DOWN_FLOOR`] 116 |
//! | RUN differing px, R vs EA ("Re-run") | 2088 | [`RUN_DIFF_FLOOR`] 1044 |
//! | CHART rightmost `ACCENT` column, EA → R | 1559 → 1518 (41 px; want 40 within `[34, 44]`) | — |
//! | RUN differing px, P2 vs P1 (the badge) | 1231 | [`BADGE_DIFF_FLOOR`] 615 |
//! | BODY differing px, R0 vs RD (4 seeded fills against 2; HEAD's drawing, the detector until bug-log `#338`, whose L7 reads R4 vs RL, the same two charts) | 9245 | [`FILLS_DIFF_FLOOR`] 4622 |
//! | BODY foreground, EA / ES / EP | 21722 / 21339 / 19151 | [`BODY_INK_FLOOR`] 9575 |
//! | KPI foreground, EA | 1513 | [`KPI_INK_FLOOR`] 756 |
//! | CHART `ACCENT`, EA | 860 | [`CHART_ACCENT_FLOOR`] 430 |
//! | RUN `ACCENT`, EA (= ES = EP) | 1531 | [`IDLE_ACCENT_FLOOR`] 765 |
//! | BODY differing px, R vs RD (HEAD's drawing; since bug-log `#338` R vs RL) and B vs R | 0 and 0 | — |
//! | PRICE_AXIS differing px, R vs EA / RN vs EA (fix round, 2026-11-30) | 1470 / 0 | [`PRICE_AXIS_DIFF_FLOOR`] 735 |
//! | POSITION differing px, R vs EA / RP vs EA (fix round) | 2908 / 0 | [`POSITION_DIFF_FLOOR`] 1454 |
//! | RUN foreground, EN (2026-12-13, bug-log `#300`; HEAD `56682e53`'s src and the fix alike) | 468 | [`NO_PAIR_RUN_INK_FLOOR`] 234 |
//! | RUN differing px, RQ vs EA (the in-flight row; HEAD's src and the fix alike) | 5017 | [`INFLIGHT_RUN_DIFF_FLOOR`] 2508 |
//! | RUN `ACCENT`, EN / RQ (HEAD's src and the fix alike) | 0 / 0 | — (L10 (b) holds EN's below [`IDLE_ACCENT_FLOOR`]) |
//! | BODY differing px, NR vs EN: HEAD's src / the fix | 4731 (all in RUN: the in-flight row, the bug) / 0 | — |
//! | BELOW_RUN differing px, EP vs EA (2026-12-13, bug-log `#278`; HEAD's expression and the fix alike) | 116871 | [`COIN_FLOOR`] 58435 |
//! | CHIPS differing px, EP vs EA (the same run) | 5141 | [`CHIP_FLOOR`] 2570 |
//! | BELOW_RUN differing px, SN vs SNB (the same run) | 10096 | [`SELECT_SYMBOL_COIN_FLOOR`] 5048 |
//! | BODY differing px, HEAD's expression / the fix: OC vs EP, LS vs EP, RC vs EQ | 116871 each / 0 | — |
//! | BODY differing px, HEAD's expression / the fix: SS vs SB, MC vs PF | 10096, 127573 / 0, 0 | — |
//! | BODY differing px, OC vs EA, HEAD's expression | 5141, all in CHIPS (BELOW_RUN 0: the chip moved, the chart did not) | — |
//! | BELOW_RUN differing px, PF vs P1 (the run's bars and fills together; L18's detector until the review round) | 124978 | — |
//! | BELOW_RUN differing px, PF vs PFN (the run's fills alone: the Buys/Sells card, which wraps PF's Net and moves the KPI strip and chart down, the 2 triangles and the 2 volume bars; review round, 2026-12-13) | 124802 (KPI 57500, CHART 56722) | [`RUN_FILLS_FLOOR`] 62401 |
//! | BELOW_RUN differing px, PFN vs P1 (the run's bars alone, all in CHART; the same run) | 6729 | [`RUN_BARS_FLOOR`] 3364 |
//! | RUN `DOWN_500`, FE / FP (2026-12-14, bug-log `#274`; HEAD `09434395`'s src and the fix alike) / EA / EP | 135 / 135 / 0 / 0 | [`ERROR_DOWN_FLOOR`] 67 |
//! | RUN `ACCENT`, FE / FP ("Retry") against EA / EP ("Run"), the same run | 1757 / 1757 against 1531 / 1531 (226 more) | [`RETRY_ACCENT_FLOOR`] 113 |
//! | RUN differing px, NP vs EP (the notice line; the same run) | 3402 | [`NOTICE_RUN_DIFF_FLOOR`] 1701 |
//! | BODY differing px, HEAD's src / the fix: FM vs EP, FC vs EP | 2412, 2412 (all in RUN: "Retry" and the red line, the bug) / 0, 0 | — |
//! | BODY differing px, HEAD's src / the fix: NM vs EP | 3402 (all in RUN: the notice, the bug) / 0 | — |
//! | BODY differing px, FB vs FE and FM vs FP: HEAD's src / the fix | 0 and 0 / 0 and 2412 | — |
//! | BELOW_RUN / HISTOGRAM differing px, RZ vs Z0 (2026-12-14, bug-log `#275`; HEAD `4075e17a`'s drawing, T275-R0, and the fix alike: a run's 2 fills, which wrap the Buys/Sells card's Net and draw 2 triangles and 2 volume bars) | 125081 / 973 | [`TAGGED_FILLS_FLOOR`] 62540 / [`TAGGED_HIST_FLOOR`] 486 |
//! | BELOW_RUN / HISTOGRAM differing px, QS vs ZS (the ledger's same 2 fills, after the same strategy change; the same runs) | 111809 / 1004 | [`LEDGER_FILLS_FLOOR`] 55904 / [`LEDGER_HIST_FLOOR`] 502 |
//! | BODY differing px, HEAD's drawing (T275-R0) / the fix: RS vs ZS, RB vs ZA | 111809, 111809 (the run's fills under `pairs_mr_h1`, and under `v0.sma` with no result: the bug) / 0, 0 | — |
//! | BELOW_RUN / HISTOGRAM differing px, RF vs ZZ (2026-12-14, bug-log `#275` review round; the final tree and T275-Q1 alike: the second run's 2 fills on the two-run layout) | 124768 / 973 | [`RERUN_FILLS_FLOOR`] 62384 / [`RERUN_HIST_FLOOR`] 486 |
//! | BODY differing px, the round-1 tag's drawing (T275-Q1, an id that names the tuple) / the fix: RR vs ZZ | 124768 (the first run's 2 triangles, "(1 trades)" and 2 volume bars beside the second run's KPIs: the review round's bug) / 0 | — |
//! | BODY differing px, ZZ vs Z0 (one run against two: the delta badge's row) | 66332 (RUN 908, BELOW_RUN 65424, HISTOGRAM 0), so RR's reference is ZZ, not Z0 | — |
//! | BODY differing px, HEAD's key / the fix (2026-12-14, bug-log `#276`; HEAD `bb34e917`'s src and the fix, measured at red-first and after): RW vs WE, MW vs WE, WZ vs ZA | 130673 each (RUN 2088, KPI 53130, CHART 61791, POSITION 2908, rest 10756: the run drawn under windows it did not run, the bug) / 0 | — |
//! | RUN / BELOW_RUN differing px, RK vs RW (the fix; HEAD's BODY is 111, the editor's text alone) | 2088 / 128585 | [`SMA_KEPT_RUN_FLOOR`] 1044 / [`SMA_KEPT_FILLS_FLOOR`] 64292 |
//! | RUN differing px, AB vs WR (HEAD and the fix alike: the delta badge; BELOW_RUN 67135, the badge shifts every row below the Run row) | 1231 | [`SMA_BADGE_FLOOR`] 615 |
//! | BELOW_RUN differing px, CR vs ZA (HEAD and the fix alike: the cold curve) | 17477 | [`COLD_CURVE_FLOOR`] 8738 |
//! | BELOW_RUN differing px, CT vs CD: HEAD / the fix | 0 (HEAD's CD draws the newer tuned report: CD vs CR 5330, the entry's restart bug) / 5330 | [`COLD_SWAP_FLOOR`] 2665 |
//! | BODY differing px, CW vs WE: HEAD / the fix | 17477 (the 20/50 report's curve under 10/50: the bug) / 0 | — |
//! | BODY differing px, XT vs XC: HEAD / the fix | 0 (no editor under `sma_crossover`: the bug) / 518 (the editor reads `10`) | [`SMA_EDITOR_FLOOR`] 259 |
//! | BODY differing px, WE vs ZA (HEAD and the fix alike) | 518, RUN 0 and BELOW_RUN 0: the editor's text lies above the Run row | — |
//! | BODY differing px, HEAD `b1c819b6`'s src (E1) / the fix (S1) (2026-12-15, bug-logs `#337`, `#338`): R0, RD and QZ vs Z0 | 126268, 125081, 125081 (the seeded 4 and the ledger's 2 drawn beside a run with no fills: the bug) / 0, 0, 0 | — |
//! | BELOW_RUN / HISTOGRAM differing px, RZ vs QZ: HEAD's src (E1) / the fix (S1) | 0 / 0 (QZ drew RZ) / 125081 / 973 (= RZ vs Z0) | [`TAGGED_FILLS_FLOOR`] / [`TAGGED_HIST_FLOOR`] |
//! | BODY differing px, R4 vs RL: HEAD's src (E1) / the fix (S1) | 0 (RL drew R4) / 9245 (= HEAD's R0 vs RD: the same two charts) | [`FILLS_DIFF_FLOOR`] |
//! | BELOW_RUN / HISTOGRAM differing px, ES vs ZS (HEAD's src and the fix alike: the seed's 4 under `pairs_mr_h1`, no result; E1, S1 re-reads) | 113019 / 1996 | [`LEDGER_BACK_FILLS_FLOOR`] / [`LEDGER_BACK_HIST_FLOOR`] |
//! | BELOW_RUN / HISTOGRAM differing px, QL vs RS: HEAD's src (E1) / the fix (S1) | 0 / 0 (QL drew ZS = RS) / = ES vs ZS (QL = ES, RS = ZS) | L35's detector, [`LEDGER_BACK_FILLS_FLOOR`] / [`LEDGER_BACK_HIST_FLOOR`] |
//! | BELOW_RUN / HISTOGRAM differing px, SE vs WE (HEAD's src and the fix alike: the seed's 4 under 10/50, no run; E1, S1 re-reads) | 113019 / 1996 | [`SMA_HIDDEN_FILLS_FLOOR`] / [`SMA_HIDDEN_HIST_FLOOR`] |
//! | BELOW_RUN / HISTOGRAM differing px, SW vs RW: HEAD's src (E1) / the fix (S1) | 0 / 0 (SW drew RW: the run's fills had replaced the seed) / = SE vs WE (SW = SE, RW = WE) | L36's detector, [`SMA_HIDDEN_FILLS_FLOOR`] / [`SMA_HIDDEN_HIST_FLOOR`] |
//! | BODY differing px, GZ vs RZ, GL vs RZ, G0 vs Z0, GI vs RI: HEAD's src (E1) / the fix (S1) (bug-log `#351`) | 138, 138, 137, 138 (the 3 ghosts drawn beside a run's result: the bug) / 0, 0, 0, 0 | — |
//! | CHART (the ETHUSDT layout's band) / HISTOGRAM differing px, GE vs ZA (HEAD's src and the fix alike: the 3 ghosts, no result; E1, S1 re-reads) | 132 / 0 | [`GHOST_IDLE_FLOOR`] |
//! | CHART differing px, GV vs WE (HEAD's src and the fix alike: the 3 ghosts under 10/50, no run; E1, S1 re-reads) | 132 | [`GHOST_HIDDEN_FLOOR`] |
//! | CHART differing px, GW vs RW: HEAD's src (E1) / the fix (S1) | = GV vs WE on both (GW = GV, RW = WE) | L38's detector, [`GHOST_HIDDEN_FLOOR`] |
//! | TILE differing px, ZA vs VA (2026-12-18, bug-log `#352`; HEAD's src (E1) and the fix (S1) alike: the paper loop's BTCUSDT row against the none text, no result on screen) | 2483 (all in TILE_BODY) | [`TILE_PAPER_FLOOR`] 1241 |
//! | TILE_BODY foreground px: VA (the none text), ZA (the paper row), E1 and S1 alike; V0, VI, Z0, RI on the fix ("—") | 570, 1241; 24 | [`TILE_DASH_CEILING`] 285, a ceiling: "—" must ink 1..=285 |
//! | TILE_LABEL foreground px, every V, Z and R frame, E1 and S1 alike ("Open position") | 227 | [`TILE_LABEL_FLOOR`] 113 |
//!
//! CHIPS is rows `[44, 88)` (the pair chips, rows 50..81) and BELOW_RUN rows `[252, 876)`, both
//! from the sidebar to `W` (bug-log `#278`). Every frame other than OC, LS, RC, SS and MC is
//! byte-identical (PNG) between HEAD's expression and the fix (PFN came after, in the review
//! round).
//!
//! Bug-log `#275`: every frame other than RS and RB is byte-identical (PNG) between HEAD's drawing
//! (T275-R0) and the fix; under the fix RS and ZS, RB and ZA, and RZ and R are byte-identical;
//! under T275-R0 RS and QS are. The 38 frames HEAD's file draws are byte-identical between HEAD
//! `4075e17a`'s src and the fix. Review round: the 45 frames before ZZ are byte-identical between
//! the first fix (a tuple tag) and the final one (an id); under T275-Q1 only RR differs from the
//! final tree, and it is byte-identical to RF; under the final tree RR and ZZ are.
//!
//! Bug-log `#276`: the 48 frames before WE are byte-identical (PNG) between HEAD `bb34e917`'s src
//! and the fix, and so are 15 of the 22 new ones; RW, MW, WZ, CD, CW, XC and XT differ. Under the
//! fix RW, MW, CW and XT are byte-identical to WE, WZ and XC to ZA, CD to CR, MB, MR and WB to
//! RZ; under HEAD's src RW and MW draw WR, WZ draws RZ, and XT draws XC.
//!
//! Bug-logs `#337`, `#338`: under the fix R0, RD and QZ are byte-identical to Z0, RL to RZ, QL to
//! ES and SW to SE; R4 is byte-identical to HEAD's R0 and RL to HEAD's RD (the same fills, KPIs
//! and bars). The other 68 frames of HEAD's 70, and the new R4 and SE, are byte-identical (PNG)
//! between HEAD `b1c819b6`'s src and the fix: 70 of 76. Under HEAD's src R0 drew the seeded 4, RD
//! drew R, QZ RZ, RL R4, QL ZS and SW RW. `Frame::layout` puts R0, RD and QZ on the ETHUSDT
//! layout, the fix's drawing (no BTCUSDT fill, so the card's Net does not wrap); under HEAD's src
//! they draw BTCUSDT fills, so their KPI/CHART split in a diagnostic line is approximate there.
//! BODY, RUN, BELOW_RUN and HISTOGRAM do not move with the layout, and no clause reads the split.
//!
//! Bug-log `#351`: under the fix GZ and GL are byte-identical to RZ, G0 to Z0 and GI to RI; GW to
//! GV on both trees. Of the 84 frames, only GZ, GL, G0 and GI differ (PNG) between HEAD's src
//! and the fix: 80 of 84. Under HEAD's src GZ and GL drew RZ with the 3 ghost triangles over
//! S's bars, G0 drew Z0 with them, and GI drew RI with them. Declared limit of L37: its
//! detector (GE against ZA) reads frames with no result, drawn on the buffer's bars with no
//! equity gutter, while its equalities read S's bars with the gutter; a ghost suppression
//! specific to a result's layout would leave the equalities vacuous on the fixed tree. E1 (the
//! four equalities red under HEAD's src) and L37's HARNESS (the 3 lie inside S's bars) stand
//! against one; no frame on the fixed tree can. No frame before GE loads a signal (every base leaves
//! `chart_signals` at `Loading`), so none of the 76 moves.
//!
//! EN against EA: BODY 8039 px, RUN 5464 and the other 2575 in the pair chips row (KPI, CHART
//! and POSITION 0), so EN's layout is EA's outside the chips and the Run row. Under the fix the
//! EN and NR PNGs are byte-identical, and every other frame is byte-identical to HEAD's src.
//!
//! ## Tests
//!
//! | test | what it pins |
//! |---|---|
//! | L1 `a_run_completed_under_its_own_tuple_draws_its_kpis_and_curve` | the populated state, and the detector control for L2/L3: R's KPI band holds the max-DD figure's `DOWN_500` (≥ [`KPI_DOWN_FLOOR`], EA's 0), the chart's rightmost `ACCENT` column moves left by [`ui::test_support::EQUITY_GUTTER_WIDENING_PX`] (the curve's axis is drawn), the Run row differs from EA's (≥ [`RUN_DIFF_FLOOR`], "Re-run"), the price axis differs from EA's (≥ [`PRICE_AXIS_DIFF_FLOOR`], the run's bars) while RN's does not, and the position strip differs from EA's (≥ [`POSITION_DIFF_FLOOR`], the run's position curve) while RP's does not (the fix round's positive clauses for the bars and position readers) |
//! | L2 `the_same_run_after_a_mid_run_strategy_change_draws_none_of_it` | the negative control, L1's twin with one message: BODY(MS) = BODY(ES), 0 px |
//! | L3 `the_same_run_after_a_mid_run_pair_change_draws_none_of_it` | BODY(MP) = BODY(EP), 0 px |
//! | L4 `a_run_whose_tuple_came_back_before_it_completed_draws_like_an_undisturbed_run` | L3's twin with one more click: BODY(B) = BODY(R), 0 px |
//! | L5 `a_run_after_a_stale_run_draws_no_delta_badge` | BODY(PX) = BODY(P1), 0 px; and the Run row of P2 differs from P1's (≥ [`BADGE_DIFF_FLOOR`]: the badge is drawn when the first run was requested for the same tuple) |
//! | L6 `the_bands_hold_the_lab` | scope (`#188`): EA, ES and EP's BODY hold ink, and EA's KPI, CHART and RUN bands what L1-L5 compare |
//! | L7 `a_run_completed_under_its_own_tuple_draws_its_fills` | since bug-log `#338`: BODY(RL) = BODY(RZ), 0 px (the chart draws exactly S's 2 triangles, a ledger fetch that lands after the completion included; RZ, not R, so a view that read the ledger's slot would draw RL's 4 against RZ's none), and BODY(R4) ≠ BODY(RL) (≥ [`FILLS_DIFF_FLOOR`]: the detector, the run's own 4); RL's slots hold the fetch's 4 and the run's 2, R4's ledger slot none; HARNESS: R4's run slot holds its 4 |
//! | L8 `a_second_run_request_after_a_mid_run_pair_change_leaves_the_run_undrawn` | bug-log `#279`, the negative control: BODY(DP) = BODY(EP), 0 px |
//! | L9 `a_second_run_request_after_a_mid_run_pair_change_draws_the_run_when_its_pair_comes_back` | bug-log `#279`, the populated state: BODY(DB) = BODY(R), 0 px |
//! | L10 `a_run_request_with_no_pair_draws_the_disabled_run_button_not_running_and_stop` | bug-log `#300`, HARNESS on the fixture `lab_without_pair()`: (a) scope (`#188`), EN's BODY foreground ≥ [`BODY_INK_FLOOR`] and its Run row's ≥ [`NO_PAIR_RUN_INK_FLOOR`]; (b) the disabled button, EN's Run-row `ACCENT` < [`IDLE_ACCENT_FLOOR`], which L6 holds EA's at or above; (c) the negative control, BODY(NR) = BODY(EN), 0 px |
//! | L11 `a_run_request_with_a_pair_redraws_the_run_row` | bug-log `#300`, L10's populated twin and the detector: RUN differing px(RQ, EA) ≥ [`INFLIGHT_RUN_DIFF_FLOOR`] |
//! | L12 `a_compare_cell_press_on_another_coin_draws_that_coins_chart` | bug-log `#278`, the entry's AD-10 pair: OC's Lab pair is ETHUSDT, BODY(OC) = BODY(EP), 0 px; and OC differs from EA in CHIPS (≥ [`CHIP_FLOOR`]) and BELOW_RUN (≥ [`COIN_FLOOR`]) |
//! | L13 `a_compare_cell_press_on_the_labs_coin_moves_nothing_else_on_the_lab` | bug-log `#278`, a scope clause: BODY(OB) = BODY(EA), 0 px, so L12's equality is the coin alone |
//! | L14 `a_lab_pair_beside_another_selected_symbol_draws_the_pairs_chart` | bug-log `#278`, HARNESS on the fixture: BODY(LS) = BODY(EP), 0 px |
//! | L15 `an_empty_compare_cell_run_on_another_coin_draws_that_coin_running` | bug-log `#278` over `#299`, HARNESS: RC and EQ in flight; BODY(RC) = BODY(EQ), 0 px |
//! | L16 `select_symbol_leaves_the_lab_chart_on_the_lab_pair` | bug-log `#278`: BODY(SS) = BODY(SB), 0 px; the negative control BELOW_RUN(SN, SNB) ≥ [`SELECT_SYMBOL_COIN_FLOOR`] |
//! | L17 `the_body_tells_the_labs_coin_apart_below_the_run_row` | bug-log `#278`, the detector control for L12, L14, L15: EP against EA, BELOW_RUN ≥ [`COIN_FLOOR`] and CHIPS ≥ [`CHIP_FLOOR`] |
//! | L18 `a_run_after_a_compare_cell_press_draws_its_fills_on_the_cells_coin` | bug-log `#278`, HARNESS (S_eth_run has ETHUSDT fills and bars, PFN's run none of its fills; MC, PF and PFN hold their run on screen): BODY(MC) = BODY(PF), 0 px; the detectors BELOW_RUN(PF, PFN) ≥ [`RUN_FILLS_FLOOR`] (the fills are drawn) and BELOW_RUN(PFN, P1) ≥ [`RUN_BARS_FLOOR`] (the bars are drawn) |
//! | L19 `a_failed_run_draws_its_error_and_retry_under_its_own_tuple` | bug-log `#274` (ADR-0055 D10.8), the populated state and the detector for L20 and L21: for (FE, EA) and (FP, EP), the Run row's `DOWN_500` ≥ [`ERROR_DOWN_FLOOR`] (the red line) against the reference's 0, and its `ACCENT` at least [`RETRY_ACCENT_FLOOR`] above the reference's ("Retry" against "Run") |
//! | L20 `a_failed_run_after_a_mid_run_tuple_change_draws_no_error_and_no_retry` | bug-log `#274`, the entry's AD-10 pin, HARNESS (each run failed and ended; FC's Lab is on ETHUSDT): BODY(FM) = BODY(EP) and BODY(FC) = BODY(EP), 0 px, and neither Run row holds `DOWN_500` |
//! | L21 `a_failed_runs_error_comes_back_with_its_pair` | bug-log `#274`, the switch back: FB's Run row holds the red line (≥ [`ERROR_DOWN_FLOOR`]) and BODY(FB) = BODY(FE), 0 px |
//! | L22 `a_no_data_notice_draws_under_its_own_tuple_only` | bug-log `#274`, HARNESS (NP and NM classified a notice): RUN differing px(NP, EP) ≥ [`NOTICE_RUN_DIFF_FLOOR`] (the notice line) and BODY(NM) = BODY(EP), 0 px |
//! | L23 `a_completed_runs_fills_are_drawn_under_its_tuple` | bug-log `#275` (ADR-0055 D10.9), the populated state and L24's detector: BELOW_RUN and HISTOGRAM differing px(RZ, Z0) ≥ [`TAGGED_FILLS_FLOOR`] / [`TAGGED_HIST_FLOOR`]; BODY(RZ) = BODY(R); HARNESS: the run slots hold 2 and none, both runs on screen |
//! | L24 `a_strategy_change_after_a_completed_run_draws_none_of_its_fills` | bug-log `#275`: BODY(RS) = BODY(ZS) and BODY(RB) = BODY(ZA), 0 px; HARNESS: RS's and RB's slots still hold S's 2 fills, ZS's none |
//! | L25 `markers_from_the_live_ledger_survive_the_same_strategy_change` | bug-log `#275`, L24's negative control and its `#161` partner in provenance: BELOW_RUN and HISTOGRAM differing px(QS, ZS) ≥ [`LEDGER_FILLS_FLOOR`] / [`LEDGER_HIST_FLOOR`]; HARNESS: QS's ledger slot holds the 2 fills, its run slot none |
//! | L26 `a_same_tuple_rerun_with_no_fills_draws_none_of_the_earlier_runs_fills` | bug-log `#275`, review round, the AD-10 twin: BODY(RR) = BODY(ZZ), 0 px; the detector BELOW_RUN and HISTOGRAM differing px(RF, ZZ) ≥ [`RERUN_FILLS_FLOOR`] / [`RERUN_HIST_FLOOR`]; HARNESS: the slots hold 2, 0 and 2, and each frame holds its second run on screen after a first |
//! | L27 `an_sma_edit_after_a_completed_run_draws_none_of_it_unless_it_keeps_the_windows` | bug-log `#276` (ADR-0055 D10.10), the entry's AD-10 pin: BODY(RW) = BODY(WE) and BODY(RK) = BODY(WK), 0 px; the detector RUN and BELOW_RUN differing px(RK, RW) ≥ [`SMA_KEPT_RUN_FLOOR`] / [`SMA_KEPT_FILLS_FLOOR`]; HARNESS: the typed text, the slots, and WE = ZA over RUN and BELOW_RUN |
//! | L28 `the_windows_coming_back_redraw_the_run` | L27's `#161` partner: BODY(WB) = BODY(RZ) |
//! | L29 `a_mid_run_sma_edit_draws_the_run_only_under_the_windows_it_ran` | BODY(MW) = BODY(WE), BODY(MB) = BODY(RZ), BODY(MR) = BODY(RZ) (the run's own fills); the MW and MR slots hold its 2 fills under its id |
//! | L30 `the_delta_badge_pairs_two_runs_of_one_selection_across_windows` | BODY(AB) = BODY(WW) and BODY(AO) = BODY(WW); the detector RUN differing px(AB, WR) ≥ [`SMA_BADGE_FLOOR`] |
//! | L31 `a_cold_report_is_drawn_only_under_the_sma_windows_it_ran` | D9 criterion 5: BELOW_RUN px(CR, ZA) ≥ [`COLD_CURVE_FLOOR`], BODY(CD) = BODY(CR), BELOW_RUN px(CT, CD) ≥ [`COLD_SWAP_FLOOR`], BODY(CW) = BODY(WE); the overlay's report per frame |
//! | L32 `the_sma_editor_is_drawn_for_every_strategy_that_reads_the_windows` | BODY px(XT, XC) ≥ [`SMA_EDITOR_FLOOR`]; BODY(XQ) = BODY(ZS) |
//! | L33 `an_unparseable_window_keeps_the_committed_one_and_only_an_empty_field_resets` | BODY(WD) = BODY(WJ) and BODY(WZ) = BODY(ZA), 0 px |
//! | L34 `a_run_with_no_fills_draws_none_of_another_sources_fills` | bug-log `#337` (ADR-0055 D10.11): BODY(R0), BODY(RD) and BODY(QZ) = BODY(Z0), 0 px (a seed, the ledger's after the run, the ledger's before it); the detector BELOW_RUN and HISTOGRAM differing px(RZ, QZ) ≥ [`TAGGED_FILLS_FLOOR`] / [`TAGGED_HIST_FLOOR`] (S's 2 fills are the ledger message's 2); each frame's ledger slot holds the other source's fills and its run slot none |
//! | L35 `the_ledgers_fills_come_back_when_a_runs_result_goes` | bug-log `#338`: BODY(QL) = BODY(ES), 0 px; the detector BELOW_RUN and HISTOGRAM differing px(QL, RS) ≥ [`LEDGER_BACK_FILLS_FLOOR`] / [`LEDGER_BACK_HIST_FLOOR`]; QL's slots hold the fetch's 4 and the run's 2, RS's none and the run's 2 |
//! | L36 `an_sma_edit_that_hides_a_run_draws_the_ledgers_fills` | bug-log `#338` with D10.10: BODY(SW) = BODY(SE), 0 px; the detector BELOW_RUN and HISTOGRAM differing px(SW, RW) ≥ [`SMA_HIDDEN_FILLS_FLOOR`] / [`SMA_HIDDEN_HIST_FLOOR`]; SW's slots hold the seed's 4 and the run's 2, RW's none and the run's 2; both on 10/50 |
//! | L37 `a_runs_result_draws_none_of_the_ledgers_signals` | bug-log `#351` (ADR-0055 D10.12): BODY(GZ) = BODY(RZ), BODY(GL) = BODY(RZ), BODY(G0) = BODY(Z0), BODY(GI) = BODY(RI), 0 px (the ledger's 3 signals before the run, after it, beside a run with no fills, beside a re-run in flight); the detector CHART differing px(GE, ZA) ≥ [`GHOST_IDLE_FLOOR`]; each signal frame's slot holds the 3; HARNESS: the 3 lie inside S's bars and the buffer's |
//! | L38 `a_hidden_runs_result_draws_the_ledgers_signals` | bug-log `#351` with D10.10: BODY(GW) = BODY(GV), 0 px; the detector CHART differing px(GW, RW) ≥ [`GHOST_HIDDEN_FLOOR`]; GW's and GV's slots hold the 3; both on 10/50 |
//! | L39 `a_runs_result_draws_no_paper_position` | bug-log `#352` (ADR-0055 D10.13): BODY(V0) = BODY(Z0) and BODY(VI) = BODY(RI), 0 px (the paper loop flat or holding its BTCUSDT row, beside S0's result and beside a re-run in flight); the detector TILE differing px(ZA, VA) ≥ [`TILE_PAPER_FLOOR`]; the dash clauses, V0's and VI's TILE_BODY foreground in 1..=[`TILE_DASH_CEILING`]; the label clauses, TILE differing px(V0, VA) = TILE_BODY differing px(V0, VA) and the same for VI (the tile keeps VA's label and box); each frame's paper-loop slot as built; HARNESS: ZA and VA differ in TILE alone, VA's none text and ZA's paper row each ink more than the ceiling, VA's label more than [`TILE_LABEL_FLOOR`] |
//! | L40 `a_hidden_runs_result_draws_the_paper_position` | bug-log `#352` with D10.10: the detector TILE differing px(RW, VW) ≥ [`TILE_PAPER_FLOOR`]; RW's slot holds the three legs, VW's none; both on 10/50; HARNESS: RW and VW differ in TILE alone |
//! | `measure` (`#[ignore]`) | prints what the bands and floors were read from, and writes the PNGs |
//!
//! **Pairs (`#161`).** R/MS and R/MP differ in one message and expect populated against
//! idle-equal; B/MP differ in one message and expect R-equal against EP-equal; PX/P2 differ only
//! in the first run's requested tuple and expect no badge against a badge; R/R0 differ only in
//! the summary's fills and expect their 2 drawn against none (Z0-equal, bug-log `#337`); R/RN
//! differ only in the
//! summary's bars and expect a changed price axis against EA's; R/RP differ only in the
//! position curve and expect a drawn position strip against EA's; DP/DB differ in one message
//! (`LabSelectPair(BTC)` before the completion) and expect EP-equal against R-equal. Range and
//! source changes are pinned at the event layer only (`lab_run_mirror_keying.rs` M4, M5). L8 and
//! L9 add no band or floor: L1 measures R against EA and L6 the bands, and under the fix DP's
//! cockpit is MP's and DB's is B's, which L3 and L4 hold at 0 px. In the pair-selected dimension
//! (bug-log `#300`), the same request changes BODY by 0 px without a pair (EN → NR, L10 (c)) and
//! the Run row by at least [`INFLIGHT_RUN_DIFF_FLOOR`] px with one (EA → RQ, L11); and L10 (b)
//! and L6 hold EN's and EA's Run-row `ACCENT` on either side of [`IDLE_ACCENT_FLOOR`], EN and EA
//! differing in the pair only. The no-strategy case is pinned at the event layer only
//! (`lab_run_request_guard.rs` D3 (b), G5 (b)): a refused request takes one `return` whichever
//! selection is missing, so its drawn outcome cannot depend on which. In the coin dimension
//! (bug-log `#278`): OC/OB differ in the press's coin and expect EP-equal against EA-equal; SS/SN
//! differ in whether the Lab has a pair and expect SB-equal against SNB-different; EP/EA differ
//! in the chip's coin and L17 holds the bands L12, L14 and L15 read apart; PF/PFN differ in the
//! run's fills alone and PFN/P1 in its bars alone, and each pair differs below the Run row, so
//! L18's MC = PF is not drawn on an empty fills or bars layer. In the outcome dimension (bug-log
//! `#274`): FP/FM and NP/NM differ only in whether the request comes before or after
//! `LabSelectPair(ETH)` and expect the outcome drawn against EP-equal; FM/FB differ in one more
//! click and expect EP-equal against FE-equal; FE/EA and FP/EP differ in the failure alone and
//! expect the red line and "Retry" against neither. In the provenance dimension (bug-log `#275`):
//! RS/QS hold the same 2 fills and differ only in the message that put them
//! there (a run's `LabRunMarkersLoaded` against the ledger's `ChartMarkersLoaded`), and expect
//! ZS-equal against ZS-different; RZ/Z0 differ only in the summary's fills and expect drawn fills
//! against none; in the run dimension (the review round), RR/RF differ only in which of two
//! same-tuple runs has the fills and expect ZZ-equal against ZZ-different. In the source
//! dimension (bug-logs `#337`, `#338`): QZ/RZ differ only in whether S's 2 fills came as the
//! ledger's or the run's and expect Z0-equal against R-equal; RL/R4 hold 4 fills as the
//! ledger's against as the run's and expect R-equal against R-different; QL/RS differ only in
//! the ledger's fetch before the run and expect ES-equal against ZS-equal. The range and source
//! writers are pinned at the event layer only
//! (`lab_run_mirror_keying.rs` F2): each drops the result through the arm family whose drawing
//! the strategy writer's L24 holds. In the windows dimension (bug-log `#276`): RW/RK differ only
//! in the typed value and expect WE-equal against WK-equal; WD/WZ differ only in the last
//! keystroke and expect WJ-equal against ZA-equal; MW/MB differ in the reverting keystroke and
//! MB/MR in its order against the completion; CD/CT differ in the typed window and CR/CD in the
//! root's newer tuned report; XT/XQ differ in the strategy, which reads the windows or not.
//! Every bug-log `#276` frame states its windows ([`windows_clauses`]), each declared. In the
//! signal dimension (bug-log `#351`): GZ/RZ, G0/Z0 and GI/RI differ only in the ledger's
//! signals, beside a result, and expect equal; GE/ZA differ in the same signals with no result and
//! expect different; GW/RW the same, a result hidden, and expect GV-equal against WE-equal.
//!
//! The T-T4 probes (T246-P1..P19, H1..H3) and their measured red sets are recorded in bug-log
//! `#246`; those of L8 and L9 (T279-P1, P2, P11, H2-H4) in `lab_run_request_guard.rs` and
//! bug-log `#279`; those of L10 and L11 (T300-P1, P3, P8, P15, H3, H4) in
//! `lab_run_request_guard.rs` and bug-log `#300`; those of L12-L18 (T278-R0, P1-P12, H1-H5,
//! and the orchestrator's T278-O1) in bug-log `#278`; those of L19-L22 (T274-R0, P2-P14, TH1,
//! TH3) in bug-log `#274`; those of L23-L26 (T275-R0, P1, P3-P6, P9, H1, H2, and the review
//! round's Q1-Q3 and H4) in bug-log `#275`; those of L27-L33 (T276-R0, P1-P19, H1) in bug-log
//! `#276`; those of the rewritten L7 and L34-L36 (T337-R0, P1-P4, T338-R0, P1-P6, TH1-TH3) in
//! bug-log `#337`; those of L37 and L38 (T351-R0, P1-P12, TH1-TH3) in bug-log `#351`.
//!
//! ## macOS gate (ADR-0057 § D2)
//!
//! Real-renderer pixel assertions are macOS-canonical. `scripts/ci_test_target_counts.py`
//! declares this target at 39 on macOS (38 tests + the ignored `measure`, which `--list`
//! includes) and 0 on Windows.
//!
//! PNGs: set `UI_DUMP_PNG` to a directory (else the OS temp dir is used):
//! `lab_run_mirror_246_<frame>.png`.

#![cfg(target_os = "macos")]
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use rust_decimal::Decimal;
use smol_str::SmolStr;
use time::OffsetDateTime;
use trading_core::{StrategyId, Symbol, Venue};
use ui::fixtures::{
    fake_run_report_mirror_pair, fake_signal_view, seed_for, synthetic_candles, synthetic_fills_for,
};
use ui::lab::run_mirror::LabRunMirror;
use ui::lab::runner::{LabRunId, RunSummary, preload_notice};
use ui::lab::state::{DateRange, Preset};
use ui::state::{Cockpit, Message, PanelState, Screen};
use ui::test_support::{LabReportFixture, lab_report_with_sma_signal, program_from_build};

const W: u32 = 1600;
const H: u32 = 900;

/// The status bar's content row height (`status_bar.rs`'s `BAR_HEIGHT`).
const BAR_H: u32 = 24;

/// BODY: rows `[BODY_TOP, H − BAR_H)`, below the Lab toolbar row (module doc).
const BODY_TOP: u32 = 44;
/// The Run row (module doc).
const RUN_TOP: u32 = 206;
const RUN_BOTTOM: u32 = 252;
/// The KPI strip on a BTCUSDT frame (module doc).
const KPI_TOP: u32 = 356;
const KPI_BOTTOM: u32 = 534;
/// The chart on a BTCUSDT frame (module doc).
const CHART_TOP: u32 = 534;
const CHART_BOTTOM: u32 = 627;
/// The KPI strip and the chart on an ETHUSDT frame (module doc; failure splits only).
const KPI_ETH_TOP: u32 = 332;
const KPI_ETH_BOTTOM: u32 = 511;
const CHART_ETH_TOP: u32 = 511;
const CHART_ETH_BOTTOM: u32 = 627;
/// The position-curve strip (module doc).
const POSITION_TOP: u32 = 627;
const POSITION_BOTTOM: u32 = 712;
/// The chart's price-axis labels on a BTCUSDT frame: rows `[PRICE_AXIS_TOP,
/// PRICE_AXIS_BOTTOM)`, from the sidebar to `PRICE_AXIS_X1` (module doc).
const PRICE_AXIS_TOP: u32 = 536;
const PRICE_AXIS_BOTTOM: u32 = 592;
const PRICE_AXIS_X1: u32 = 246;

/// L1: R's KPI-band `DOWN_500` floor (the max-DD figure): 233 measured, halved.
const KPI_DOWN_FLOOR: u64 = 116;
/// L1: R's Run row differs from EA's by at least this many px ("Re-run"): 2088 measured, halved.
const RUN_DIFF_FLOOR: u64 = 1044;
/// L1: R's price-axis labels differ from EA's by at least this many px (S's bars drawn): 1470
/// measured, halved (RN, S without bars: 0).
const PRICE_AXIS_DIFF_FLOOR: u64 = 735;
/// L1: R's position strip differs from EA's by at least this many px (S's position curve): 2908
/// measured, halved (RP, S without a position curve: 0).
const POSITION_DIFF_FLOOR: u64 = 1454;
/// L5: P2's Run row differs from P1's by at least this many px (the delta badge): 1231
/// measured, halved.
const BADGE_DIFF_FLOOR: u64 = 615;
/// L7 (bug-log `#338`): R4's BODY differs from RL's by at least this many px (a run's own 4
/// fills against its 2): 9245 measured on HEAD's R0 against RD, which drew the same two charts,
/// halved. R4 and RL draw those charts byte for byte, so S1 requires R4 against RL = 9245.
const FILLS_DIFF_FLOOR: u64 = 4622;
/// L6: the smallest reference BODY foreground (EP's 19151), halved.
const BODY_INK_FLOOR: u64 = 9575;
/// L6: EA's KPI-band foreground (8 labels and dashes): 1513 measured, halved.
const KPI_INK_FLOOR: u64 = 756;
/// L6: EA's CHART-band `ACCENT` (the price line): 860 measured, halved.
const CHART_ACCENT_FLOOR: u64 = 430;
/// L6: EA's Run-row `ACCENT` (the enabled "Run"): 1531 measured, halved (`lab_stop_render.rs`'s
/// 765).
const IDLE_ACCENT_FLOOR: u64 = 765;
/// L10: EN's Run-row foreground (the disabled "Select pair & strategy" label and the Tune
/// button's): 468 measured, halved.
const NO_PAIR_RUN_INK_FLOOR: u64 = 234;
/// L11: RQ's Run row differs from EA's by at least this many px (the in-flight row): 5017
/// measured, halved.
const INFLIGHT_RUN_DIFF_FLOOR: u64 = 2508;
/// L12, L17 (bug-log `#278`): EP's BELOW_RUN differs from EA's by at least this many px (the
/// chart's coin): 116871 measured, halved.
const COIN_FLOOR: u64 = 58435;
/// L12, L17: EP's pair-chip row differs from EA's by at least this many px (the chip): 5141
/// measured, halved.
const CHIP_FLOOR: u64 = 2570;
/// L16: SN's BELOW_RUN differs from SNB's by at least this many px (a Lab with no pair follows
/// `SelectSymbol`): 10096 measured, halved.
const SELECT_SYMBOL_COIN_FLOOR: u64 = 5048;
/// L18 (bug-log `#278`, review round): PF's BELOW_RUN differs from PFN's, its twin without
/// fills, by at least this many px (the run's fills are drawn): 124802 measured, halved.
const RUN_FILLS_FLOOR: u64 = 62401;
/// L18: PFN's BELOW_RUN differs from P1's, whose summary has no bars, by at least this many px
/// (the run's bars are drawn): 6729 measured, halved.
const RUN_BARS_FLOOR: u64 = 3364;
/// L19, L21 (bug-log `#274`): the red `⚠` line's `DOWN_500` in the Run row of a failed run drawn
/// under its own tuple: min(FE, FP) = 135 measured, halved.
const ERROR_DOWN_FLOOR: u64 = 67;
/// L19: how much more Run-row `ACCENT` "Retry" draws than "Run": min(FE − EA, FP − EP) = 226
/// measured, halved.
const RETRY_ACCENT_FLOOR: u64 = 113;
/// L22: NP's Run row differs from EP's by at least this many px (the no-data notice line): 3402
/// measured, halved.
const NOTICE_RUN_DIFF_FLOOR: u64 = 1701;
/// L23 (bug-log `#275`): RZ's BELOW_RUN differs from Z0's by at least this many px (a run's own
/// fills, tagged with its tuple, are drawn): 125081 measured, halved.
const TAGGED_FILLS_FLOOR: u64 = 62540;
/// L23: RZ's HISTOGRAM differs from Z0's by at least this many px (the run's 2 volume bars):
/// 973 measured, halved.
const TAGGED_HIST_FLOOR: u64 = 486;
/// L25 (bug-log `#275`): QS's BELOW_RUN differs from ZS's by at least this many px (the live
/// ledger's 2 fills survive the strategy change): 111809 measured, halved.
const LEDGER_FILLS_FLOOR: u64 = 55904;
/// L25: QS's HISTOGRAM differs from ZS's by at least this many px: 1004 measured, halved.
const LEDGER_HIST_FLOOR: u64 = 502;
/// L26 (bug-log `#275`, review round): RF's BELOW_RUN differs from ZZ's by at least this many
/// px (the second run's own fills are drawn on the two-run layout): 124768 measured, halved.
const RERUN_FILLS_FLOOR: u64 = 62384;
/// L26: RF's HISTOGRAM differs from ZZ's by at least this many px (its 2 volume bars): 973
/// measured, halved.
const RERUN_HIST_FLOOR: u64 = 486;

/// L27 (bug-log `#276`): RK's Run row differs from RW's by at least this many px ("Re-run"):
/// 2088 measured, halved.
const SMA_KEPT_RUN_FLOOR: u64 = 1044;
/// L27: RK's BELOW_RUN differs from RW's by at least this many px (the run drawn): 128585
/// measured, halved.
const SMA_KEPT_FILLS_FLOOR: u64 = 64292;
/// L30 (bug-log `#276`): AB's Run row differs from WR's by at least this many px (the delta
/// badge): 1231 measured, halved.
const SMA_BADGE_FLOOR: u64 = 615;
/// L31 (bug-log `#276`): CR's BELOW_RUN differs from ZA's by at least this many px (the cold
/// curve): 17477 measured, halved.
const COLD_CURVE_FLOOR: u64 = 8738;
/// L31: CT's BELOW_RUN differs from CD's by at least this many px (the tuned curve): 5330
/// measured, halved.
const COLD_SWAP_FLOOR: u64 = 2665;
/// L32 (bug-log `#276`): XT's BODY differs from XC's by at least this many px (the SMA editor
/// reads `10`): 518 measured, halved.
const SMA_EDITOR_FLOOR: u64 = 259;
/// L35 (bug-log `#338`): QL's BELOW_RUN differs from RS's by at least this many px (the ledger's
/// 4 fills drawn again after the run's result went). Derived from frames the fix does not
/// change: QL = ES and RS = ZS, so QL vs RS is ES vs ZS, 113019 measured on HEAD
/// `b1c819b6`'s src (E1), halved, as this file's other floors are (its convention, not an
/// ADR-0092 rule: ADR-0092 asks a band to cite the render it came from).
const LEDGER_BACK_FILLS_FLOOR: u64 = 56509;
/// L35: QL's HISTOGRAM differs from RS's by at least this many px (the ledger's 4 volume bars):
/// ES vs ZS, 1996 measured on HEAD's src (E1), halved.
const LEDGER_BACK_HIST_FLOOR: u64 = 998;
/// L36 (bug-log `#338`): SW's BELOW_RUN differs from RW's by at least this many px (the seed's 4
/// fills drawn while an SMA edit hides the run). Derived as [`LEDGER_BACK_FILLS_FLOOR`]: SW = SE
/// and RW = WE, so SW vs RW is SE vs WE, 113019 measured on HEAD's src (E1),
/// halved.
const SMA_HIDDEN_FILLS_FLOOR: u64 = 56509;
/// L36: SW's HISTOGRAM differs from RW's by at least this many px: SE vs WE,
/// 1996 measured on HEAD's src (E1), halved.
const SMA_HIDDEN_HIST_FLOOR: u64 = 998;
/// L37 (bug-log `#351`): GE's chart band (the ETHUSDT layout's) differs from ZA's by at least
/// this many px (the 3 ghost triangles, no result on screen). GE and ZA draw no result, so the
/// fix does not move them: 132 measured on HEAD's src (E1), halved, as this file's
/// other floors are (L35's convention, not an ADR-0092 rule: ADR-0092 asks a band to cite the
/// render it came from).
const GHOST_IDLE_FLOOR: u64 = 66;
/// L38 (bug-log `#351`): GW's chart band differs from RW's by at least this many px (the 3
/// ghost triangles while an SMA edit hides the run). Derived from frames the fix does not
/// move: GW = GV and RW = WE, so GW vs RW is GV vs WE, 132 measured on HEAD's src
/// (E1), halved (L35's convention, as above).
const GHOST_HIDDEN_FLOOR: u64 = 66;
/// The "Open position" tile (bug-log `#352`): rows `[TILE_TOP, TILE_BOTTOM)` from column
/// `TILE_X0` to `W`, the tile's box beside the Buys/Sells card on every layout (module doc).
const TILE_TOP: u32 = 257;
const TILE_BOTTOM: u32 = 321;
const TILE_X0: u32 = 758;
/// L39, L40 (bug-log `#352`): TILE differs by at least this many px between a frame whose
/// tile draws the paper loop's BTCUSDT row and its twin with the paper loop flat (the none
/// text). Derived from frames the fix does not move (ZA and VA hold no result on screen):
/// 2483 measured on HEAD's src (E1), halved (L35's convention).
const TILE_PAPER_FLOOR: u64 = 1241;
/// The tile's body line (bug-log `#352`): rows 288..312 between the label (its ink rows
/// 272..283) and the bottom border (rows 319..321), columns 762..1580 inside the side borders
/// (758..759, 1583); the body text inks rows 294..306 from column 770 (module doc).
const TILE_BODY_TOP: u32 = 288;
const TILE_BODY_BOTTOM: u32 = 312;
const TILE_BODY_X0: u32 = 762;
const TILE_BODY_X1: u32 = 1580;
/// L39 (bug-log `#352`): a CEILING, not a floor: the most foreground px (luma > 70) the
/// tile's body line may hold beside a run's result (the fix's "—" inks 24). VA's body line
/// (the none text) inks 570 and ZA's (the paper row) 1241, on HEAD's src (E1) and the fix
/// (S1) alike: neither holds a result, so the fix moves neither. 570 halved (L35's
/// convention); L39's HARNESS checks that both stay above it.
const TILE_DASH_CEILING: u64 = 285;
/// The tile's label line (bug-log `#352`): rows 260..288, below the top border and above
/// TILE_BODY, columns as TILE_BODY's; "Open position" inks rows 272..283 (module doc).
const TILE_LABEL_TOP: u32 = 260;
const TILE_LABEL_BOTTOM: u32 = 288;
/// L39 (bug-log `#352`): VA's label inks more than this many foreground px, so L39's label
/// clauses compare a drawn label. 227 measured in every V, Z and R frame on HEAD's src (E1)
/// and the fix (S1), halved (L35's convention).
const TILE_LABEL_FLOOR: u64 = 113;

/// A frame (module doc).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Frame {
    Ea,
    R,
    Rd,
    R0,
    Es,
    Ms,
    Ep,
    Mp,
    B,
    P1,
    P2,
    Px,
    Rn,
    Rp,
    Dp,
    Db,
    En,
    Nr,
    Rq,
    Oc,
    Ob,
    Ls,
    Rc,
    Eq,
    Ss,
    Sb,
    Sn,
    Snb,
    Pf,
    Pfn,
    Mc,
    Fe,
    Fp,
    Fm,
    Fc,
    Fb,
    Np,
    Nm,
    Za,
    Z0,
    Rz,
    Rs,
    Zs,
    Qs,
    Rb,
    Zz,
    Rr,
    Rf,
    We,
    Rw,
    Wk,
    Rk,
    Wb,
    Wz,
    Wj,
    Wd,
    Mw,
    Mb,
    Mr,
    Ww,
    Ab,
    Ao,
    Wr,
    Cr,
    Cd,
    Ct,
    Cw,
    Xc,
    Xt,
    Xq,
    Qz,
    Rl,
    R4,
    Ql,
    Se,
    Sw,
    Ge,
    Gz,
    Gl,
    G0,
    Gv,
    Gw,
    Ri,
    Gi,
    Va,
    V0,
    Vi,
    Vw,
}

impl Frame {
    /// The bands that move with the pair (module doc): a frame that draws no BTCUSDT fills has
    /// the ETHUSDT layout (the Buys/Sells card's Net does not wrap).
    fn layout(self) -> Layout {
        match self {
            Frame::Ep
            | Frame::Mp
            | Frame::P1
            | Frame::P2
            | Frame::Px
            | Frame::Dp
            | Frame::Oc
            | Frame::Ls
            | Frame::Rc
            | Frame::Eq
            | Frame::Ss
            | Frame::Sb
            | Frame::Sn
            | Frame::Snb
            | Frame::Pf
            | Frame::Pfn
            | Frame::Mc
            | Frame::Fp
            | Frame::Fm
            | Frame::Fc
            | Frame::Np
            | Frame::Nm
            | Frame::Za
            | Frame::Z0
            | Frame::Rs
            | Frame::Zs
            | Frame::Rb
            | Frame::Zz
            | Frame::Rr
            | Frame::We
            | Frame::Rw
            | Frame::Wz
            | Frame::Mw
            | Frame::Cr
            | Frame::Cd
            | Frame::Ct
            | Frame::Cw
            | Frame::Xc
            | Frame::Xt
            | Frame::Xq
            | Frame::R0
            | Frame::Rd
            | Frame::Qz
            | Frame::Ge
            | Frame::G0
            | Frame::Gv
            | Frame::Gw
            | Frame::Va
            | Frame::V0
            | Frame::Vw => ETH_LAYOUT,
            _ => BTC_LAYOUT,
        }
    }
    const ALL: [Frame; 88] = [
        Frame::Ea,
        Frame::R,
        Frame::Rd,
        Frame::R0,
        Frame::Es,
        Frame::Ms,
        Frame::Ep,
        Frame::Mp,
        Frame::B,
        Frame::P1,
        Frame::P2,
        Frame::Px,
        Frame::Rn,
        Frame::Rp,
        Frame::Dp,
        Frame::Db,
        Frame::En,
        Frame::Nr,
        Frame::Rq,
        Frame::Oc,
        Frame::Ob,
        Frame::Ls,
        Frame::Rc,
        Frame::Eq,
        Frame::Ss,
        Frame::Sb,
        Frame::Sn,
        Frame::Snb,
        Frame::Pf,
        Frame::Pfn,
        Frame::Mc,
        Frame::Fe,
        Frame::Fp,
        Frame::Fm,
        Frame::Fc,
        Frame::Fb,
        Frame::Np,
        Frame::Nm,
        Frame::Za,
        Frame::Z0,
        Frame::Rz,
        Frame::Rs,
        Frame::Zs,
        Frame::Qs,
        Frame::Rb,
        Frame::Zz,
        Frame::Rr,
        Frame::Rf,
        Frame::We,
        Frame::Rw,
        Frame::Wk,
        Frame::Rk,
        Frame::Wb,
        Frame::Wz,
        Frame::Wj,
        Frame::Wd,
        Frame::Mw,
        Frame::Mb,
        Frame::Mr,
        Frame::Ww,
        Frame::Ab,
        Frame::Ao,
        Frame::Wr,
        Frame::Cr,
        Frame::Cd,
        Frame::Ct,
        Frame::Cw,
        Frame::Xc,
        Frame::Xt,
        Frame::Xq,
        Frame::Qz,
        Frame::Rl,
        Frame::R4,
        Frame::Ql,
        Frame::Se,
        Frame::Sw,
        Frame::Ge,
        Frame::Gz,
        Frame::Gl,
        Frame::G0,
        Frame::Gv,
        Frame::Gw,
        Frame::Ri,
        Frame::Gi,
        Frame::Va,
        Frame::V0,
        Frame::Vi,
        Frame::Vw,
    ];
    fn name(self) -> &'static str {
        match self {
            Frame::Ea => "ea",
            Frame::R => "r",
            Frame::Rd => "rd",
            Frame::R0 => "r0",
            Frame::Es => "es",
            Frame::Ms => "ms",
            Frame::Ep => "ep",
            Frame::Mp => "mp",
            Frame::B => "b",
            Frame::P1 => "p1",
            Frame::P2 => "p2",
            Frame::Px => "px",
            Frame::Rn => "rn",
            Frame::Rp => "rp",
            Frame::Dp => "dp",
            Frame::Db => "db",
            Frame::En => "en",
            Frame::Nr => "nr",
            Frame::Rq => "rq",
            Frame::Oc => "oc",
            Frame::Ob => "ob",
            Frame::Ls => "ls",
            Frame::Rc => "rc",
            Frame::Eq => "eq",
            Frame::Ss => "ss",
            Frame::Sb => "sb",
            Frame::Sn => "sn",
            Frame::Snb => "snb",
            Frame::Pf => "pf",
            Frame::Pfn => "pfn",
            Frame::Mc => "mc",
            Frame::Fe => "fe",
            Frame::Fp => "fp",
            Frame::Fm => "fm",
            Frame::Fc => "fc",
            Frame::Fb => "fb",
            Frame::Np => "np",
            Frame::Nm => "nm",
            Frame::Za => "za",
            Frame::Z0 => "z0",
            Frame::Rz => "rz",
            Frame::Rs => "rs",
            Frame::Zs => "zs",
            Frame::Qs => "qs",
            Frame::Rb => "rb",
            Frame::Zz => "zz",
            Frame::Rr => "rr",
            Frame::Rf => "rf",
            Frame::We => "we",
            Frame::Rw => "rw",
            Frame::Wk => "wk",
            Frame::Rk => "rk",
            Frame::Wb => "wb",
            Frame::Wz => "wz",
            Frame::Wj => "wj",
            Frame::Wd => "wd",
            Frame::Mw => "mw",
            Frame::Mb => "mb",
            Frame::Mr => "mr",
            Frame::Ww => "ww",
            Frame::Ab => "ab",
            Frame::Ao => "ao",
            Frame::Wr => "wr",
            Frame::Cr => "cr",
            Frame::Cd => "cd",
            Frame::Ct => "ct",
            Frame::Cw => "cw",
            Frame::Xc => "xc",
            Frame::Xt => "xt",
            Frame::Xq => "xq",
            Frame::Qz => "qz",
            Frame::Rl => "rl",
            Frame::R4 => "r4",
            Frame::Ql => "ql",
            Frame::Se => "se",
            Frame::Sw => "sw",
            Frame::Ge => "ge",
            Frame::Gz => "gz",
            Frame::Gl => "gl",
            Frame::G0 => "g0",
            Frame::Gv => "gv",
            Frame::Gw => "gw",
            Frame::Ri => "ri",
            Frame::Gi => "gi",
            Frame::Va => "va",
            Frame::V0 => "v0",
            Frame::Vi => "vi",
            Frame::Vw => "vw",
        }
    }
    /// The [`COLD_REPORTS`] a cold frame's root holds (bug-log `#276`); empty for every other
    /// frame, which reads no root.
    fn cold_reports(self) -> &'static [usize] {
        match self {
            Frame::Cr | Frame::Cw => &[0],
            Frame::Cd | Frame::Ct => &[0, 1],
            _ => &[],
        }
    }
}

fn btc() -> Symbol {
    Symbol::new("BTCUSDT")
}

fn eth() -> Symbol {
    Symbol::new("ETHUSDT")
}

/// S's bars: BTCUSDT candles from SOLUSDT's seed (module doc).
fn s_bars() -> Vec<trading_core::Bar> {
    synthetic_candles(
        seed_for(Venue::Binance, &Symbol::new("SOLUSDT")),
        Venue::Binance,
        btc(),
        60,
    )
}

/// S with `fills` BTCUSDT fills (S: 2, S0: 0).
fn s(fills: usize) -> RunSummary {
    let bars = s_bars();
    let equity_series = bars
        .iter()
        .zip(0i64..)
        .map(|(b, i)| (b.close_ts.unix_millis(), Decimal::from(100_000 + 320 * i)))
        .collect();
    let position_curve = vec![
        (bars[20].close_ts.unix_millis(), Decimal::new(5, 1)),
        (bars[40].close_ts.unix_millis(), Decimal::ZERO),
    ];
    RunSummary {
        strategy_id: SmolStr::new("v0.sma"),
        symbol: SmolStr::new("BTCUSDT"),
        report_path: None,
        equity_series,
        fills: synthetic_fills_for(Venue::Binance, &btc(), fills),
        kpis: fake_run_report_mirror_pair().0.kpis,
        bars: Arc::new(bars),
        position_curve,
    }
}

/// S with no bars: the chart falls back to the buffer's own BTCUSDT bars (RN, L1's partner for
/// the price-axis clause; S's equity samples sit on the same close times, so its curve is drawn).
fn s_no_bars() -> RunSummary {
    RunSummary {
        bars: Arc::new(Vec::new()),
        ..s(2)
    }
}

/// S with no position curve (RP, L1's partner for the position clause).
fn s_no_position() -> RunSummary {
    RunSummary {
        position_curve: Vec::new(),
        ..s(2)
    }
}

/// S_eth_last (`last`) or S_eth_prev: an ETHUSDT run over the buffer's own ETH candles.
fn s_eth(last: bool) -> RunSummary {
    let candles = synthetic_candles(seed_for(Venue::Binance, &eth()), Venue::Binance, eth(), 60);
    let (pair_last, pair_prev) = fake_run_report_mirror_pair();
    let (rise, kpis) = if last {
        (320, pair_last.kpis)
    } else {
        (120, pair_prev.kpis)
    };
    RunSummary {
        strategy_id: SmolStr::new("v0.sma"),
        symbol: SmolStr::new("ETHUSDT"),
        report_path: None,
        equity_series: candles
            .iter()
            .zip(0i64..)
            .map(|(b, i)| (b.close_ts.unix_millis(), Decimal::from(100_000 + rise * i)))
            .collect(),
        fills: Vec::new(),
        kpis,
        bars: Arc::new(Vec::new()),
        position_curve: Vec::new(),
    }
}

/// An ETHUSDT run with bars and fills of its own (L18; bug-log `#278`): ETHUSDT candles from
/// SOLUSDT's seed, so they are not the buffer's, and two ETHUSDT fills on them.
fn s_eth_run() -> RunSummary {
    RunSummary {
        bars: Arc::new(synthetic_candles(
            seed_for(Venue::Binance, &Symbol::new("SOLUSDT")),
            Venue::Binance,
            eth(),
            60,
        )),
        fills: synthetic_fills_for(Venue::Binance, &eth(), 2),
        ..s_eth(true)
    }
}

/// [`s_eth_run`] without its fills (L18's detector; bug-log `#278`, review round): PF and PFN
/// differ in the run's fills alone, PFN and P1 in the run's bars alone.
fn s_eth_run_without_fills() -> RunSummary {
    RunSummary {
        fills: Vec::new(),
        ..s_eth_run()
    }
}

/// The base Lab (module doc).
fn lab() -> Cockpit {
    let mut c = ui::test_support::charts_screen_cockpit();
    c.current_screen = Screen::Lab;
    c.lab_state.strategy = Some(StrategyId::new("v0.sma"));
    c.lab_state.pair = Some((Venue::Binance, btc()));
    c.selected_symbol = Some((Venue::Binance, btc()));
    c.lab_state.set_range(DateRange::Preset(Preset::H1_2024));
    c.lab_report_roots = Vec::new();
    c
}

/// [`lab`] with an empty `Ready` marker slot (bug-log `#275`'s frames ZA to RB): a run's or the
/// ledger message's fills are then the only triangles, so their absence measures 0 px.
fn lab_no_markers() -> Cockpit {
    let mut c = lab();
    c.chart_markers = PanelState::Ready(Vec::new());
    c
}

/// [`lab`] with no pair (EN, NR; bug-log `#300`): strategy v0.sma; `selected_symbol` stays
/// BTCUSDT, so the chart draws BTCUSDT's bars. The Run button is disabled.
fn lab_without_pair() -> Cockpit {
    let mut c = lab();
    c.lab_state.pair = None;
    c
}

/// [`lab`] with the Lab's pair on ETHUSDT and `selected_symbol` left on BTCUSDT: a split on the
/// render cockpit's coins, the shape a restore, a Compare press or a kept pair leaves
/// (`lab_run_mirror_keying.rs` K4 drives the real restore and the binaries' boot).
fn lab_split_eth() -> Cockpit {
    let mut c = lab();
    c.lab_state.pair = Some((Venue::Binance, eth()));
    c
}

/// One message through the binary's iced `update`, the wrapper (bug-log `#299`): the chain read
/// first (`ui::lab::runner::lab_run_chained_by`), then [`step_inner`], then the chained request
/// through `step` again (the batch's `Task::done(run_request)`). Only RC and FC send a press
/// that chains one (FC's, in flight, is dropped at the door).
fn step(c: &mut Cockpit, m: &mut LabRunMirror, msg: Message) {
    let chained = ui::lab::runner::lab_run_chained_by(&msg);
    step_inner(c, m, msg);
    if let Some(next) = chained {
        step(c, m, next);
    }
}

/// One message in `update_inner`'s order (module doc): the bug-log `#279` door first, then
/// `observe`, then `update`; a returned markers message is fed back through [`step`].
fn step_inner(c: &mut Cockpit, m: &mut LabRunMirror, msg: Message) {
    // bug-log #279: the binary's door, its `update_inner`'s first statement.
    if ui::lab::runner::is_lab_run_request_while_in_flight(c, &msg) {
        return;
    }
    let mk = m.observe(&mut c.lab_state, &msg, || OffsetDateTime::UNIX_EPOCH);
    ui::state::update(c, msg);
    match mk {
        None => {}
        Some(markers @ Message::LabRunMarkersLoaded { .. }) => step(c, m, markers),
        Some(other) => panic!("observe returned {other:?}; only LabRunMarkersLoaded is allowed"),
    }
}

fn req() -> Message {
    Message::LabRunRequested
}

fn done(summary: RunSummary) -> Message {
    Message::LabRunCompleted(Ok(summary))
}

/// The failed run's message (L19-L21, bug-log `#274`): `lab_stop_render.rs`'s `FAILURE`,
/// untagged, so `preload_notice::classify` routes it to `last_run_error`.
const FAILURE: &str = "network error: connection refused";

fn failed() -> Message {
    Message::LabRunCompleted(Err(SmolStr::new(FAILURE)))
}

/// A no-data run's completion (L22, bug-log `#274`), routed to `last_run_notice`.
fn no_data() -> Message {
    let notice = preload_notice::no_data_message("BTC-USD", "2024-01-01", "2024-06-30");
    Message::LabRunCompleted(Err(notice))
}

fn to_eth() -> Message {
    Message::LabSelectPair(Venue::Binance, eth())
}

fn to_btc() -> Message {
    Message::LabSelectPair(Venue::Binance, btc())
}

fn to_pairs_mr() -> Message {
    Message::LabSelectPrimaryStrategy(StrategyId::new("pairs_mr_h1"))
}

/// The message a cached Compare cell's press publishes: v0.sma × Binance `symbol` × H1_2024, the
/// base Lab's strategy and range (bug-log `#278`).
fn from_compare(symbol: Symbol) -> Message {
    Message::OpenLabFromCompare {
        strategy: StrategyId::new("v0.sma"),
        pair: Some((Venue::Binance, symbol)),
        range: DateRange::Preset(Preset::H1_2024),
    }
}

/// The message an empty Compare cell's "Run" publishes (bug-log `#299`); [`step`] chains its
/// `LabRunRequested`.
fn run_from_compare(symbol: Symbol) -> Message {
    Message::RunInLabFromCompare {
        strategy: StrategyId::new("v0.sma"),
        pair: (Venue::Binance, symbol),
        range: DateRange::Preset(Preset::H1_2024),
    }
}

/// The live ledger's message with S's 2 fills (bug-log `#275`'s QS, `#337`'s RD and QZ): the same
/// fills RS's and RZ's run holds in its own slot.
fn ledger_fills() -> Message {
    Message::ChartMarkersLoaded(Ok(synthetic_fills_for(Venue::Binance, &btc(), 2)))
}

/// The live ledger's message with `n` BTCUSDT fills (bug-log `#338`'s RL and QL: 4, the seeded
/// count, so QL's ledger slot is ES's).
fn ledger_fetch(n: usize) -> Message {
    Message::ChartMarkersLoaded(Ok(synthetic_fills_for(Venue::Binance, &btc(), n)))
}

/// The live ledger's signal message (bug-log `#351`): 3 BTCUSDT signals of the live strategy at
/// minutes 15, 30 and 45 of the fixture hour (`ui::fixtures::fake_signal_view`), inside S's
/// bars and the buffer's, clear of S's fills (minutes 20 and 40).
fn ghosts() -> Message {
    Message::ChartSignalsLoaded(Ok(ghost_views()))
}

/// [`ghosts`]' signals (L37's HARNESS reads their times).
fn ghost_views() -> Vec<trading_core::SignalView> {
    [15, 30, 45].map(fake_signal_view).to_vec()
}

fn to_sma() -> Message {
    Message::LabSelectPrimaryStrategy(StrategyId::new("v0.sma"))
}

fn select_symbol(symbol: Symbol) -> Message {
    Message::SelectSymbol(Venue::Binance, symbol)
}

/// The frame's cockpit, built through [`step`] from [`lab`]; a cold frame (bug-log `#276`) goes
/// through [`build_cold`] or [`render`], which hold its root.
fn build(frame: Frame) -> Cockpit {
    assert!(
        frame.cold_reports().is_empty(),
        "HARNESS: {} reads a root; build it with build_cold",
        frame.name()
    );
    build_in(frame, Vec::new())
}

/// [`build`]'s body with the report roots `roots` (bug-log `#276`'s cold frames).
fn build_in(frame: Frame, roots: Vec<PathBuf>) -> Cockpit {
    let msgs: Vec<Message> = match frame {
        Frame::Ea => vec![],
        Frame::R => vec![req(), done(s(2))],
        Frame::Rd => vec![
            req(),
            done(s(0)),
            Message::ChartMarkersLoaded(Ok(synthetic_fills_for(Venue::Binance, &btc(), 2))),
        ],
        Frame::R0 => vec![req(), done(s(0))],
        Frame::Es => vec![to_pairs_mr()],
        Frame::Ms => vec![req(), to_pairs_mr(), done(s(2))],
        Frame::Ep => vec![to_eth()],
        Frame::Mp => vec![req(), to_eth(), done(s(2))],
        Frame::B => vec![req(), to_eth(), to_btc(), done(s(2))],
        Frame::P1 => vec![to_eth(), req(), done(s_eth(true))],
        Frame::P2 => vec![
            to_eth(),
            req(),
            done(s_eth(false)),
            req(),
            done(s_eth(true)),
        ],
        Frame::Px => vec![
            req(),
            to_eth(),
            done(s_eth(false)),
            req(),
            done(s_eth(true)),
        ],
        Frame::Rn => vec![req(), done(s_no_bars())],
        Frame::Rp => vec![req(), done(s_no_position())],
        Frame::Dp => vec![req(), to_eth(), req(), done(s(2))],
        Frame::Db => vec![req(), to_eth(), req(), to_btc(), done(s(2))],
        Frame::En => vec![],
        Frame::Nr => vec![req()],
        Frame::Rq => vec![req()],
        Frame::Oc => vec![from_compare(eth())],
        Frame::Ob => vec![from_compare(btc())],
        Frame::Ls => vec![],
        Frame::Rc => vec![run_from_compare(eth())],
        Frame::Eq => vec![to_eth(), req()],
        Frame::Ss | Frame::Sn => vec![select_symbol(eth())],
        Frame::Sb | Frame::Snb => vec![select_symbol(btc())],
        Frame::Pf => vec![to_eth(), req(), done(s_eth_run())],
        Frame::Pfn => vec![to_eth(), req(), done(s_eth_run_without_fills())],
        Frame::Mc => vec![from_compare(eth()), req(), done(s_eth_run())],
        Frame::Fe => vec![req(), failed()],
        Frame::Fp => vec![to_eth(), req(), failed()],
        Frame::Fm => vec![req(), to_eth(), failed()],
        Frame::Fc => vec![req(), run_from_compare(eth()), failed()],
        Frame::Fb => vec![req(), to_eth(), failed(), to_btc()],
        Frame::Np => vec![to_eth(), req(), no_data()],
        Frame::Nm => vec![req(), to_eth(), no_data()],
        Frame::Za => vec![to_pairs_mr(), to_sma()],
        Frame::Z0 => vec![req(), done(s(0))],
        Frame::Rz => vec![req(), done(s(2))],
        Frame::Rs => vec![req(), done(s(2)), to_pairs_mr()],
        Frame::Zs => vec![to_pairs_mr()],
        Frame::Qs => vec![ledger_fills(), to_pairs_mr()],
        Frame::Rb => vec![req(), done(s(2)), to_pairs_mr(), to_sma()],
        Frame::Zz => vec![req(), done(s(0)), req(), done(s(0))],
        Frame::Rr => vec![req(), done(s(2)), req(), done(s(0))],
        Frame::Rf => vec![req(), done(s(0)), req(), done(s(2))],
        Frame::We => vec![fast("10")],
        Frame::Rw => vec![req(), done(s(2)), fast("10")],
        Frame::Wk => vec![fast("20"), req(), done(s(2))],
        Frame::Rk => vec![req(), done(s(2)), fast("20")],
        Frame::Wb => vec![req(), done(s(2)), fast("10"), fast("")],
        Frame::Wz => vec![fast("10"), req(), done(s(2)), fast("")],
        Frame::Wj => vec![fast("1"), req(), done(s(2))],
        Frame::Wd => vec![fast("10"), req(), done(s(2)), fast("1")],
        Frame::Mw => vec![req(), fast("10"), done(s(2))],
        Frame::Mb => vec![req(), fast("10"), fast(""), done(s(2))],
        Frame::Mr => vec![req(), fast("10"), done(s(2)), fast("")],
        Frame::Ww => vec![fast("10"), req(), done(s_prime()), req(), done(s(2))],
        Frame::Ab => vec![req(), done(s_prime()), fast("10"), req(), done(s(2))],
        Frame::Ao => vec![req(), fast("10"), done(s_prime()), req(), done(s(2))],
        Frame::Wr => vec![fast("10"), req(), done(s(2))],
        Frame::Cr => vec![],
        Frame::Cd => vec![],
        Frame::Ct => vec![fast("10")],
        Frame::Cw => vec![fast("10")],
        Frame::Xc => vec![from_compare_sma_crossover()],
        Frame::Xt => vec![fast("10"), from_compare_sma_crossover()],
        Frame::Xq => vec![fast("10"), to_pairs_mr()],
        Frame::Qz => vec![ledger_fills(), req(), done(s(0))],
        Frame::Rl => vec![req(), done(s(2)), ledger_fetch(4)],
        Frame::R4 => vec![req(), done(s(4))],
        Frame::Ql => vec![ledger_fetch(4), req(), done(s(2)), to_pairs_mr()],
        Frame::Se => vec![fast("10")],
        Frame::Sw => vec![req(), done(s(2)), fast("10")],
        Frame::Ge => vec![ghosts(), to_pairs_mr(), to_sma()],
        Frame::Gz => vec![ghosts(), req(), done(s(2))],
        Frame::Gl => vec![req(), done(s(2)), ghosts()],
        Frame::G0 => vec![ghosts(), req(), done(s(0))],
        Frame::Gv => vec![ghosts(), fast("10")],
        Frame::Gw => vec![ghosts(), req(), done(s(2)), fast("10")],
        Frame::Ri => vec![req(), done(s(2)), req()],
        Frame::Gi => vec![ghosts(), req(), done(s(2)), req()],
        Frame::Va => vec![paper_flat(), to_pairs_mr(), to_sma()],
        Frame::V0 => vec![paper_flat(), req(), done(s(0))],
        Frame::Vi => vec![paper_flat(), req(), done(s(2)), req()],
        Frame::Vw => vec![paper_flat(), req(), done(s(2)), fast("10")],
    };
    let mut c = match frame {
        Frame::En | Frame::Nr | Frame::Sn | Frame::Snb => lab_without_pair(),
        Frame::Ls => lab_split_eth(),
        Frame::Za
        | Frame::Z0
        | Frame::Rz
        | Frame::Rs
        | Frame::Zs
        | Frame::Qs
        | Frame::Rb
        | Frame::Zz
        | Frame::Rr
        | Frame::Rf
        | Frame::We
        | Frame::Rw
        | Frame::Wk
        | Frame::Rk
        | Frame::Wb
        | Frame::Wz
        | Frame::Wj
        | Frame::Wd
        | Frame::Mw
        | Frame::Mb
        | Frame::Mr
        | Frame::Ww
        | Frame::Ab
        | Frame::Ao
        | Frame::Wr
        | Frame::Cr
        | Frame::Cd
        | Frame::Ct
        | Frame::Cw
        | Frame::Xc
        | Frame::Xt
        | Frame::Xq
        | Frame::Qz
        | Frame::Rl
        | Frame::R4
        | Frame::Ql
        | Frame::Ge
        | Frame::Gz
        | Frame::Gl
        | Frame::G0
        | Frame::Gv
        | Frame::Gw
        | Frame::Ri
        | Frame::Gi
        | Frame::Va
        | Frame::V0
        | Frame::Vi
        | Frame::Vw => lab_no_markers(),
        _ => lab(),
    };
    c.lab_report_roots = roots;
    let mut m = LabRunMirror::default();
    for msg in msgs {
        step(&mut c, &mut m, msg);
    }
    c
}

/// The `HARNESS:` preconditions, on the fixture only (module doc).
fn harness() {
    let c = lab();
    let PanelState::Ready(rows) = &c.strategies else {
        panic!("HARNESS: the base cockpit's strategies are Ready");
    };
    assert!(
        rows.iter().any(|r| r.id == StrategyId::new("pairs_mr_h1")),
        "HARNESS: the Lab offers the pairs_mr_h1 chip MS and ES click"
    );
    assert!(
        c.universe.contains(&(Venue::Binance, eth())),
        "HARNESS: the universe holds Binance ETHUSDT"
    );
    let buffer_first = c
        .chart_buffer
        .bars(Venue::Binance, &btc())
        .next()
        .map(|b| b.close);
    let s_first = s_bars().first().map(|b| b.close);
    assert!(
        buffer_first.is_some() && buffer_first != s_first,
        "HARNESS: S's bars differ from the buffer's BTCUSDT bars ({s_first:?} vs {buffer_first:?})"
    );
    let PanelState::Ready(seeded) = &c.chart_markers else {
        panic!("HARNESS: the base cockpit's chart markers are Ready");
    };
    assert!(
        seeded.len() == 4 && s(2).fills.len() == 2,
        "HARNESS: S has 2 fills against the seeded {}",
        seeded.len()
    );
}

/// Render `frame`, built inside `boot` (a fresh screenshot per call).
fn render(frame: Frame) -> Vec<u8> {
    ui::force_chart_utc_for_tests();
    // bug-log #276: a cold frame's root lives until the screenshot returns.
    let cold = (!frame.cold_reports().is_empty()).then(|| cold_root(frame));
    let roots: Vec<PathBuf> = cold.iter().map(|d| d.path().join("lab-runs")).collect();
    let program = program_from_build(move || build_in(frame, roots.clone()));
    let shot = iced_test::screenshot(&program, &iced::Theme::Dark, (W, H), 1.0, Duration::ZERO);
    assert!(
        shot.size.width == W && shot.size.height == H,
        "HARNESS: frame is {}×{}, expected {W}×{H} at scale 1.0",
        shot.size.width,
        shot.size.height
    );
    let rgba = shot.rgba.to_vec();
    if std::env::var_os("UI_DUMP_PNG").is_some() {
        dump_png(&rgba, frame.name());
    }
    rgba
}

fn dump_dir() -> PathBuf {
    std::env::var_os("UI_DUMP_PNG")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .unwrap_or_else(std::env::temp_dir)
}

fn dump_png(rgba: &[u8], frame: &str) {
    let path = dump_dir().join(format!("lab_run_mirror_246_{frame}.png"));
    if let Some(img) = image::RgbaImage::from_raw(W, H, rgba.to_vec()) {
        let _ = img.save(&path);
        eprintln!("PNG {}", path.display());
    }
}

/// A rectangle of the frame: rows `[top, bottom)`, columns `[x0, x1)`.
#[derive(Clone, Copy, Debug)]
struct Band {
    top: u32,
    bottom: u32,
    x0: u32,
    x1: u32,
}

/// The end of the 180 px sidebar, where every full-width band starts.
const SIDEBAR_X: u32 = ui::theme::layout::SIDEBAR_WIDTH_PX as u32;

/// A full-width band: rows `[top, bottom)`, from the end of the sidebar to `W`.
const fn band(top: u32, bottom: u32) -> Band {
    Band {
        top,
        bottom,
        x0: SIDEBAR_X,
        x1: W,
    }
}

const BODY: Band = band(BODY_TOP, H - BAR_H);
const RUN: Band = band(RUN_TOP, RUN_BOTTOM);
const KPI: Band = band(KPI_TOP, KPI_BOTTOM);
const CHART: Band = band(CHART_TOP, CHART_BOTTOM);
const POSITION: Band = band(POSITION_TOP, POSITION_BOTTOM);
/// The pair-chip row (drawn on rows 50..81, module doc; bug-log `#278`).
const CHIPS: Band = band(BODY_TOP, 88);
/// Below the Run row: the Buys/Sells card, the KPI strip, the chart, the position strip and the
/// histogram, everything the chart's coin moves (bug-log `#278`).
const BELOW_RUN: Band = band(RUN_BOTTOM, H - BAR_H);
/// The volume histogram, rows 719..814 on every layout (module doc), so a fills clause there
/// does not ride on the Buys/Sells card's wrap (bug-log `#275`).
const HISTOGRAM: Band = band(719, 815);
/// The chart's price-axis labels on a BTCUSDT frame (module doc).
const PRICE_AXIS: Band = Band {
    top: PRICE_AXIS_TOP,
    bottom: PRICE_AXIS_BOTTOM,
    x0: SIDEBAR_X,
    x1: PRICE_AXIS_X1,
};
/// The "Open position" tile (bug-log `#352`; module doc).
const TILE: Band = Band {
    top: TILE_TOP,
    bottom: TILE_BOTTOM,
    x0: TILE_X0,
    x1: W,
};
/// The tile's body line (bug-log `#352`; module doc).
const TILE_BODY: Band = Band {
    top: TILE_BODY_TOP,
    bottom: TILE_BODY_BOTTOM,
    x0: TILE_BODY_X0,
    x1: TILE_BODY_X1,
};
/// The tile's label line (bug-log `#352`; module doc).
const TILE_LABEL: Band = Band {
    top: TILE_LABEL_TOP,
    bottom: TILE_LABEL_BOTTOM,
    x0: TILE_BODY_X0,
    x1: TILE_BODY_X1,
};

/// The bands that move with the pair (module doc).
#[derive(Clone, Copy, Debug)]
struct Layout {
    kpi: Band,
    chart: Band,
}

const BTC_LAYOUT: Layout = Layout {
    kpi: KPI,
    chart: CHART,
};

const ETH_LAYOUT: Layout = Layout {
    kpi: band(KPI_ETH_TOP, KPI_ETH_BOTTOM),
    chart: band(CHART_ETH_TOP, CHART_ETH_BOTTOM),
};

/// The band's RGBA bytes.
fn bytes(rgba: &[u8], b: Band) -> Vec<u8> {
    let mut out = Vec::new();
    for y in b.top..b.bottom {
        let row = (y * W) as usize * 4;
        out.extend_from_slice(&rgba[row + b.x0 as usize * 4..row + b.x1 as usize * 4]);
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

fn near(p: &[u8], target: [i32; 3], tol: i32) -> bool {
    (0..3).all(|k| (i32::from(p[k]) - target[k]).abs() <= tol)
}

/// Pixels within ±24 per channel of `token` inside `b` (`lab_stop_render.rs`'s classifier).
fn count(rgba: &[u8], b: Band, token: ui::theme::color::ModeColor) -> u64 {
    let target = rgb(token);
    bytes(rgba, b)
        .chunks_exact(4)
        .filter(|p| near(p, target, 24))
        .count() as u64
}

fn down(rgba: &[u8], b: Band) -> u64 {
    count(rgba, b, ui::theme::color::DOWN_500)
}

fn accent(rgba: &[u8], b: Band) -> u64 {
    count(rgba, b, ui::theme::color::ACCENT)
}

/// Foreground pixels: integer luma `(2r + 5g + b) / 8 > 70`
/// (`activity_tape_failed_hold_render.rs`).
fn foreground(rgba: &[u8], b: Band) -> u64 {
    bytes(rgba, b)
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

/// The rightmost column of `b` holding an `ACCENT` pixel within ±10 per channel
/// (`lab_buy_sell_overlay_render.rs`'s `rightmost_accent_column`): the price line's last vertex
/// sits on the plot's right edge.
fn rightmost_accent_column(rgba: &[u8], b: Band) -> Option<u32> {
    let target = rgb(ui::theme::color::ACCENT);
    (b.x0..b.x1).rev().find(|&x| {
        (b.top..b.bottom).any(|y| {
            let i = ((y * W + x) * 4) as usize;
            near(&rgba[i..i + 4], target, 10)
        })
    })
}

fn mark(ok: bool) -> &'static str {
    if ok { "ok" } else { "RED" }
}

/// One assert naming each clause `[ok]`/`[RED]`.
fn assert_clauses(what: &str, clauses: &[(bool, String)]) {
    assert!(
        !clauses.is_empty() && clauses.iter().all(|(good, _)| *good),
        "{what}:\n  {}",
        clauses
            .iter()
            .map(|(good, text)| format!("[{}] {text}", mark(*good)))
            .collect::<Vec<_>>()
            .join("\n  ")
    );
}

/// BODY(`a`) against BODY(`b`), 0 px, with the count split into RUN, KPI, CHART, POSITION and
/// the rest of BODY, at `b`'s layout.
fn body_equal_clause(a: (&str, &[u8]), b: (&str, &[u8]), layout: Layout) -> (bool, String) {
    let total = differing(a.1, b.1, BODY);
    let parts = [RUN, layout.kpi, layout.chart, POSITION].map(|band| differing(a.1, b.1, band));
    let rest = total.saturating_sub(parts.iter().sum::<u64>());
    (
        total == 0,
        format!(
            "BODY({}) byte-identical to BODY({}): {total} px differ, want 0 (RUN {}, KPI {}, \
             CHART {}, POSITION {}, rest {rest})",
            a.0, b.0, parts[0], parts[1], parts[2], parts[3]
        ),
    )
}

/// L1 — the populated state, and the detector control for L2 and L3: a run completed under
/// its own tuple draws its KPI strip, its equity curve (the chart reserves the equity axis),
/// "Re-run", its bars (the price-axis labels change) and its position curve. The bars and
/// position clauses are two-sided (`#161`): RN (S without bars) draws EA's price axis, and RP
/// (S without a position curve) EA's position strip, so each clause measures its own reader.
#[test]
fn a_run_completed_under_its_own_tuple_draws_its_kpis_and_curve() {
    harness();
    let (ea, r) = (render(Frame::Ea), render(Frame::R));
    let (rn, rp) = (render(Frame::Rn), render(Frame::Rp));
    let (axis_r, axis_rn) = (
        differing(&r, &ea, PRICE_AXIS),
        differing(&rn, &ea, PRICE_AXIS),
    );
    let (pos_r, pos_rp) = (differing(&r, &ea, POSITION), differing(&rp, &ea, POSITION));
    let (kpi_r, kpi_ea) = (down(&r, KPI), down(&ea, KPI));
    let (col_ea, col_r) = (
        rightmost_accent_column(&ea, CHART),
        rightmost_accent_column(&r, CHART),
    );
    let exp = ui::test_support::EQUITY_GUTTER_WIDENING_PX.round() as i64;
    let shift = col_ea.zip(col_r).map(|(e, r)| i64::from(e) - i64::from(r));
    let run_diff = differing(&r, &ea, RUN);
    assert_clauses(
        "L1 (bug-log #246): a run completed under its own tuple must draw its KPIs, curve and \
         Re-run",
        &[
            (
                kpi_r >= KPI_DOWN_FLOOR,
                format!("KPI DOWN_500(R) = {kpi_r} >= {KPI_DOWN_FLOOR} (the max-DD figure)"),
            ),
            (kpi_ea == 0, format!("KPI DOWN_500(EA) = {kpi_ea}, want 0")),
            (
                shift.is_some_and(|d| (exp - 6..=exp + 4).contains(&d)),
                format!(
                    "CHART rightmost ACCENT column EA {col_ea:?} -> R {col_r:?}: moved left by \
                     {shift:?}, want {exp} within [{}, {}] (the equity axis is drawn)",
                    exp - 6,
                    exp + 4
                ),
            ),
            (
                run_diff >= RUN_DIFF_FLOOR,
                format!("RUN differing px(R, EA) = {run_diff} >= {RUN_DIFF_FLOOR} (Re-run)"),
            ),
            (
                axis_r >= PRICE_AXIS_DIFF_FLOOR,
                format!(
                    "PRICE_AXIS differing px(R, EA) = {axis_r} >= {PRICE_AXIS_DIFF_FLOOR} (the \
                     run's bars are drawn)"
                ),
            ),
            (
                axis_rn == 0,
                format!(
                    "PRICE_AXIS differing px(RN, EA) = {axis_rn}, want 0 (a run without bars draws \
                     the buffer's)"
                ),
            ),
            (
                pos_r >= POSITION_DIFF_FLOOR,
                format!(
                    "POSITION differing px(R, EA) = {pos_r} >= {POSITION_DIFF_FLOOR} (the run's \
                     position curve is drawn)"
                ),
            ),
            (
                pos_rp == 0,
                format!(
                    "POSITION differing px(RP, EA) = {pos_rp}, want 0 (a run without a position \
                     curve draws none)"
                ),
            ),
        ],
    );
}

/// L2 — the negative control, L1's twin with one message: the same run after a mid-run
/// strategy change draws none of it.
#[test]
fn the_same_run_after_a_mid_run_strategy_change_draws_none_of_it() {
    harness();
    let (es, ms) = (render(Frame::Es), render(Frame::Ms));
    assert_clauses(
        "L2 (bug-log #246): a run whose strategy changed mid-run must draw nothing under the new \
         selection",
        &[body_equal_clause(("MS", &ms), ("ES", &es), BTC_LAYOUT)],
    );
}

/// L3 — the bug-log's scenario: the same run after a mid-run pair change draws none of it.
#[test]
fn the_same_run_after_a_mid_run_pair_change_draws_none_of_it() {
    harness();
    let (ep, mp) = (render(Frame::Ep), render(Frame::Mp));
    assert_clauses(
        "L3 (bug-log #246): a run whose pair changed mid-run must draw nothing under the new \
         pair",
        &[body_equal_clause(("MP", &mp), ("EP", &ep), ETH_LAYOUT)],
    );
}

/// L4 — L3's twin with one more click: a run whose tuple came back before it completed draws
/// like an undisturbed run.
#[test]
fn a_run_whose_tuple_came_back_before_it_completed_draws_like_an_undisturbed_run() {
    harness();
    let (r, b) = (render(Frame::R), render(Frame::B));
    assert_clauses(
        "L4 (bug-log #246): a run whose tuple came back before it completed must draw as R",
        &[body_equal_clause(("B", &b), ("R", &r), BTC_LAYOUT)],
    );
}

/// L5 — a run after a stale run draws no delta badge (PX = P1), while a run after a run of its
/// own tuple does (P2's Run row differs from P1's).
#[test]
fn a_run_after_a_stale_run_draws_no_delta_badge() {
    harness();
    let (p1, p2, px) = (render(Frame::P1), render(Frame::P2), render(Frame::Px));
    let badge = differing(&p2, &p1, RUN);
    assert_clauses(
        "L5 (bug-log #246): a run must pair in the delta badge only with a run requested for its \
         own tuple",
        &[
            body_equal_clause(("PX", &px), ("P1", &p1), ETH_LAYOUT),
            (
                badge >= BADGE_DIFF_FLOOR,
                format!(
                    "RUN differing px(P2, P1) = {badge} >= {BADGE_DIFF_FLOOR} (the badge is drawn)"
                ),
            ),
        ],
    );
}

/// L6 — scope (`#188`): the bands hold the Lab, so L2-L5's and L7's comparisons are not made on
/// empty bands.
#[test]
fn the_bands_hold_the_lab() {
    harness();
    let (ea, es, ep) = (render(Frame::Ea), render(Frame::Es), render(Frame::Ep));
    let mut clauses = Vec::new();
    for (name, frame) in [("EA", &ea), ("ES", &es), ("EP", &ep)] {
        let fg = foreground(frame, BODY);
        clauses.push((
            fg >= BODY_INK_FLOOR,
            format!("BODY foreground({name}) = {fg} >= {BODY_INK_FLOOR}"),
        ));
    }
    let (kpi_fg, chart_accent, run_accent) =
        (foreground(&ea, KPI), accent(&ea, CHART), accent(&ea, RUN));
    clauses.push((
        kpi_fg >= KPI_INK_FLOOR,
        format!("KPI foreground(EA) = {kpi_fg} >= {KPI_INK_FLOOR} (8 labels and dashes)"),
    ));
    clauses.push((
        chart_accent >= CHART_ACCENT_FLOOR,
        format!("CHART ACCENT(EA) = {chart_accent} >= {CHART_ACCENT_FLOOR} (the price line)"),
    ));
    clauses.push((
        run_accent >= IDLE_ACCENT_FLOOR,
        format!("RUN ACCENT(EA) = {run_accent} >= {IDLE_ACCENT_FLOOR} (the enabled Run)"),
    ));
    assert_clauses("L6 (bug-log #246): the bands must hold the Lab", &clauses);
}

/// L7 — a run completed under its own tuple draws its fills, and since bug-log `#338` (ADR-0055
/// D10.11) only its own: RL (S, with 2 fills, then a ledger fetch of 4 that lands after the
/// completion, `#328`'s race) draws as RZ (the same run over an empty ledger, = R by L23), and
/// R4 (S with 4 fills, no fetch) does not: the detector, and RL's `#161` partner in the source
/// of the 4. RZ, not R: R's seed is RL's fetch byte for byte, so a view that read the ledger's
/// slot would draw 4 in both and pass against R. Under HEAD's src RL drew R4 (the ledger's 4
/// replaced the run's 2 under its KPIs). HARNESS: RL and R4 hold their run on screen, and R4's
/// run slot its 4.
#[test]
fn a_run_completed_under_its_own_tuple_draws_its_fills() {
    harness();
    assert!(
        [Frame::Rl, Frame::R4]
            .iter()
            .all(|&f| build(f).lab_state.last_run_on_screen().is_some())
            && run_slot(Frame::R4) == Some(4),
        "HARNESS: RL and R4 hold their run on screen, and R4's run slot its 4 fills"
    );
    let rl_slots = (ledger_slot(Frame::Rl), run_slot(Frame::Rl));
    let r4_ledger = ledger_slot(Frame::R4);
    let (rz, rl, r4) = (render(Frame::Rz), render(Frame::Rl), render(Frame::R4));
    let detector = differing(&r4, &rl, BODY);
    assert_clauses(
        "L7 (bug-logs #246, #338): a run completed under its own tuple must draw its own fills",
        &[
            body_equal_clause(("RL", &rl), ("RZ", &rz), BTC_LAYOUT),
            (
                detector >= FILLS_DIFF_FLOOR,
                format!(
                    "BODY differing px(R4, RL) = {detector} >= {FILLS_DIFF_FLOOR} (the run's 4 \
                     fills against its 2)"
                ),
            ),
            (
                rl_slots == (Some(4), Some(2)),
                format!(
                    "RL's slots (ledger, run) hold the fetch's 4 and the run's 2: {rl_slots:?}"
                ),
            ),
            (
                r4_ledger == Some(0),
                format!("R4's ledger slot holds none of the run's 4: {r4_ledger:?}"),
            ),
        ],
    );
}

/// L8 — bug-log `#279`, the negative control: Run, a pair change and Run again in one batch,
/// then the completion. The second request is dropped at the binary's door, so the run stays
/// keyed to BTCUSDT and nothing of it is drawn under ETHUSDT: BODY(DP) = BODY(EP), as MP.
#[test]
fn a_second_run_request_after_a_mid_run_pair_change_leaves_the_run_undrawn() {
    harness();
    let (ep, dp) = (render(Frame::Ep), render(Frame::Dp));
    assert_clauses(
        "L8 (bug-log #279): a second run request after a mid-run pair change must not re-key the \
         run to the new pair",
        &[body_equal_clause(("DP", &dp), ("EP", &ep), ETH_LAYOUT)],
    );
}

/// L9 — bug-log `#279`, the populated state, production-reachable (Run, ETH and Run in one
/// batch, then BTC before the run completes): the run is still keyed to BTCUSDT, so it draws as
/// an undisturbed run once its pair is back: BODY(DB) = BODY(R), as B. L8's twin with one more
/// message (`#161`).
#[test]
fn a_second_run_request_after_a_mid_run_pair_change_draws_the_run_when_its_pair_comes_back() {
    harness();
    let (r, db) = (render(Frame::R), render(Frame::Db));
    assert_clauses(
        "L9 (bug-log #279): a run whose second, batched request came after a pair change must \
         draw as R when its pair comes back",
        &[body_equal_clause(("DB", &db), ("R", &r), BTC_LAYOUT)],
    );
}

/// L10 — bug-log `#300`: a run request with no pair draws the disabled Run button, not
/// "Running…" and Stop. (a) Scope (`#188`): EN's BODY and Run row hold ink. (b) The disabled
/// button, two-sided with L6 (`#161`): EN's Run row holds less `ACCENT` than
/// [`IDLE_ACCENT_FLOOR`], which L6 holds EA's (a pair selected) at or above, so the enabled
/// Run's fill is drawn with a pair and not without one. (c) The negative control and the fix's
/// claim: BODY(NR) = BODY(EN), 0 px (`step`'s door admits the request, `update` refuses it).
#[test]
fn a_run_request_with_no_pair_draws_the_disabled_run_button_not_running_and_stop() {
    harness();
    let fixture = lab_without_pair();
    assert!(
        fixture.lab_state.pair.is_none()
            && fixture.lab_state.strategy == Some(StrategyId::new("v0.sma"))
            && !fixture.lab_run_inflight,
        "HARNESS: the no-pair Lab has strategy v0.sma, no pair and no run in flight"
    );
    let (en, nr) = (render(Frame::En), render(Frame::Nr));
    let (body_fg, run_fg, run_accent) = (
        foreground(&en, BODY),
        foreground(&en, RUN),
        accent(&en, RUN),
    );
    assert_clauses(
        "L10 (bug-log #300): a run request with no pair must leave the Lab drawing the disabled \
         Run button",
        &[
            (
                body_fg >= BODY_INK_FLOOR,
                format!("BODY foreground(EN) = {body_fg} >= {BODY_INK_FLOOR}"),
            ),
            (
                run_fg >= NO_PAIR_RUN_INK_FLOOR,
                format!(
                    "RUN foreground(EN) = {run_fg} >= {NO_PAIR_RUN_INK_FLOOR} (the disabled label \
                     and the Tune button)"
                ),
            ),
            (
                run_accent < IDLE_ACCENT_FLOOR,
                format!(
                    "RUN ACCENT(EN) = {run_accent} < {IDLE_ACCENT_FLOOR} (no enabled Run fill; L6 \
                     holds EA's at or above it)"
                ),
            ),
            body_equal_clause(("NR", &nr), ("EN", &en), BTC_LAYOUT),
        ],
    );
}

/// L11 — bug-log `#300`, L10's populated twin and the detector: a run request with a pair
/// redraws the Run row (RQ against EA, at least [`INFLIGHT_RUN_DIFF_FLOOR`] px).
#[test]
fn a_run_request_with_a_pair_redraws_the_run_row() {
    harness();
    let (ea, rq) = (render(Frame::Ea), render(Frame::Rq));
    let diff = differing(&rq, &ea, RUN);
    assert_clauses(
        "L11 (bug-log #300): a run request with a pair must redraw the Run row",
        &[(
            diff >= INFLIGHT_RUN_DIFF_FLOOR,
            format!(
                "RUN differing px(RQ, EA) = {diff} >= {INFLIGHT_RUN_DIFF_FLOOR} (the in-flight row)"
            ),
        )],
    );
}

/// L12 — bug-log `#278` (ADR-0055 D10.7), the entry's AD-10 pair: a Compare cell's press on
/// another coin (`OpenLabFromCompare(ETHUSDT)`) draws the frame the pair chip on that coin
/// draws, BODY byte-identical (OC = EP). The pair check is a clause, so the pixel clauses are
/// always evaluated; the press moves the chip row ([`CHIP_FLOOR`]) and everything below the Run
/// row ([`COIN_FLOOR`]) away from the base.
#[test]
fn a_compare_cell_press_on_another_coin_draws_that_coins_chart() {
    harness();
    let pair = build(Frame::Oc).lab_state.pair;
    let (oc, ep, ea) = (render(Frame::Oc), render(Frame::Ep), render(Frame::Ea));
    let (chips, below) = (differing(&oc, &ea, CHIPS), differing(&oc, &ea, BELOW_RUN));
    assert_clauses(
        "L12 (bug-log #278): a Compare cell's press on another coin must draw that coin's chart",
        &[
            (
                pair == Some((Venue::Binance, eth())),
                format!("OC's Lab pair is {pair:?}, want Binance ETHUSDT"),
            ),
            body_equal_clause(("OC", &oc), ("EP", &ep), ETH_LAYOUT),
            (
                chips >= CHIP_FLOOR,
                format!("CHIPS differing px(OC, EA) = {chips} >= {CHIP_FLOOR} (the chip moved)"),
            ),
            (
                below >= COIN_FLOOR,
                format!(
                    "BELOW_RUN differing px(OC, EA) = {below} >= {COIN_FLOOR} (the chart moved)"
                ),
            ),
        ],
    );
}

/// L13 — bug-log `#278`, a scope clause: a Compare cell's press on the Lab's own coin moves
/// nothing on the Lab (OB = EA), so L12's equality is the coin alone. T278-P9 shows it sees a
/// press's other effects.
#[test]
fn a_compare_cell_press_on_the_labs_coin_moves_nothing_else_on_the_lab() {
    harness();
    let (ob, ea) = (render(Frame::Ob), render(Frame::Ea));
    assert_clauses(
        "L13 (bug-log #278): a Compare cell's press on the Lab's coin must move nothing else on \
         the Lab",
        &[body_equal_clause(("OB", &ob), ("EA", &ea), BTC_LAYOUT)],
    );
}

/// L14 — bug-log `#278`: a Lab pair beside another `selected_symbol` (the split a restore, a
/// Compare press or a kept pair leaves; no message at all) draws the pair's chart (LS = EP).
#[test]
fn a_lab_pair_beside_another_selected_symbol_draws_the_pairs_chart() {
    harness();
    let fixture = lab_split_eth();
    assert!(
        fixture.lab_state.pair == Some((Venue::Binance, eth()))
            && fixture.selected_symbol == Some((Venue::Binance, btc())),
        "HARNESS: LS's pair is ETHUSDT and its selected_symbol BTCUSDT"
    );
    let (ls, ep) = (render(Frame::Ls), render(Frame::Ep));
    assert_clauses(
        "L14 (bug-log #278): a Lab pair beside another selected_symbol must draw the pair's chart",
        &[body_equal_clause(("LS", &ls), ("EP", &ep), ETH_LAYOUT)],
    );
}

/// L15 — bug-log `#278` over `#299`'s press: an empty Compare cell's "Run" on another coin draws
/// the Lab running that coin, as the pair chip and Run do (RC = EQ). In-flight frames are
/// byte-reproducible since bug-log `#303`.
#[test]
fn an_empty_compare_cell_run_on_another_coin_draws_that_coin_running() {
    harness();
    assert!(
        build(Frame::Rc).lab_run_inflight && build(Frame::Eq).lab_run_inflight,
        "HARNESS: RC and EQ each hold a Lab run in flight"
    );
    let (rc, eq) = (render(Frame::Rc), render(Frame::Eq));
    assert_clauses(
        "L15 (bug-log #278): an empty Compare cell's Run on another coin must draw that coin \
         running",
        &[body_equal_clause(("RC", &rc), ("EQ", &eq), ETH_LAYOUT)],
    );
}

/// L16 — bug-log `#278`: `SelectSymbol` leaves the chart of a Lab with a pair on the pair
/// (SS = SB). The negative control: a Lab with no pair does follow it, so the band tells the two
/// coins apart (SN against SNB, at least [`SELECT_SYMBOL_COIN_FLOOR`] px). All four frames hold
/// markers and signals `Loading`, so they compare like with like.
#[test]
fn select_symbol_leaves_the_lab_chart_on_the_lab_pair() {
    harness();
    let (ss, sb) = (render(Frame::Ss), render(Frame::Sb));
    let (sn, snb) = (render(Frame::Sn), render(Frame::Snb));
    let control = differing(&sn, &snb, BELOW_RUN);
    assert_clauses(
        "L16 (bug-log #278): SelectSymbol must leave the chart of a Lab with a pair on the pair",
        &[
            body_equal_clause(("SS", &ss), ("SB", &sb), ETH_LAYOUT),
            (
                control >= SELECT_SYMBOL_COIN_FLOOR,
                format!(
                    "BELOW_RUN differing px(SN, SNB) = {control} >= {SELECT_SYMBOL_COIN_FLOOR} (a \
                     Lab with no pair follows SelectSymbol)"
                ),
            ),
        ],
    );
}

/// L17 — bug-log `#278`, the detector control for L12, L14 and L15 (`#161`): the bands they read
/// tell the Lab's two coins apart, below the Run row (EP against EA, at least [`COIN_FLOOR`])
/// and in the chip row (at least [`CHIP_FLOOR`]). T278-P10 shows it can fail.
#[test]
fn the_body_tells_the_labs_coin_apart_below_the_run_row() {
    harness();
    let (ep, ea) = (render(Frame::Ep), render(Frame::Ea));
    let (below, chips) = (differing(&ep, &ea, BELOW_RUN), differing(&ep, &ea, CHIPS));
    assert_clauses(
        "L17 (bug-log #278): the body must tell the Lab's coin apart",
        &[
            (
                below >= COIN_FLOOR,
                format!("BELOW_RUN differing px(EP, EA) = {below} >= {COIN_FLOOR}"),
            ),
            (
                chips >= CHIP_FLOOR,
                format!("CHIPS differing px(EP, EA) = {chips} >= {CHIP_FLOOR}"),
            ),
        ],
    );
}

/// L18 — bug-log `#278`: a run after a Compare cell's press draws its bars and fills on the
/// cell's coin, as a run after the pair chip does (MC = PF). The detectors (review round): PF
/// differs from PFN, its twin without fills, below the Run row, so PF's fills are drawn; and PFN
/// differs from P1, whose summary has no bars, so the run's bars are drawn. HARNESS
/// (non-vacuous, `#187`): S_eth_run's fills and bars exist and are all ETHUSDT, PFN's run has
/// none of its fills, and MC, PF and PFN hold their run on screen.
#[test]
fn a_run_after_a_compare_cell_press_draws_its_fills_on_the_cells_coin() {
    harness();
    let run = s_eth_run();
    assert!(
        !run.fills.is_empty() && run.fills.iter().all(|f| f.symbol == eth()),
        "HARNESS: S_eth_run has fills, all ETHUSDT"
    );
    assert!(
        !run.bars.is_empty() && run.bars.iter().all(|b| b.symbol == eth()),
        "HARNESS: S_eth_run has bars, all ETHUSDT"
    );
    assert!(
        s_eth_run_without_fills().fills.is_empty(),
        "HARNESS: PFN's run has no fills"
    );
    assert!(
        [Frame::Mc, Frame::Pf, Frame::Pfn]
            .iter()
            .all(|&f| build(f).lab_state.last_run_on_screen().is_some()),
        "HARNESS: MC, PF and PFN each hold their run on screen"
    );
    let (mc, pf, pfn, p1) = (
        render(Frame::Mc),
        render(Frame::Pf),
        render(Frame::Pfn),
        render(Frame::P1),
    );
    let fills = differing(&pf, &pfn, BELOW_RUN);
    let bars = differing(&pfn, &p1, BELOW_RUN);
    assert_clauses(
        "L18 (bug-log #278): a run after a Compare cell's press must draw its bars and fills on \
         the cell's coin",
        &[
            body_equal_clause(("MC", &mc), ("PF", &pf), ETH_LAYOUT),
            (
                fills >= RUN_FILLS_FLOOR,
                format!(
                    "BELOW_RUN differing px(PF, PFN) = {fills} >= {RUN_FILLS_FLOOR} (PF and PFN \
                     differ in the run's fills alone: its fills are drawn)"
                ),
            ),
            (
                bars >= RUN_BARS_FLOOR,
                format!(
                    "BELOW_RUN differing px(PFN, P1) = {bars} >= {RUN_BARS_FLOOR} (PFN and P1 \
                     differ in the run's bars alone: its bars are drawn)"
                ),
            ),
        ],
    );
}

/// L19 — bug-log `#274` (ADR-0055 D10.8), the populated state and the detector for L20 and L21:
/// a failed run draws its red `⚠` line and "Retry" under its own tuple, on both layouts (FE
/// against EA, FP against EP). Each pair is two-sided (`#161`): the reference draws no
/// `DOWN_500` in the Run row, and "Retry" draws more `ACCENT` than "Run" (`lab_stop_render.rs`
/// R1's label form), so the label clause sees "Retry" apart from the red line (T274-P13).
#[test]
fn a_failed_run_draws_its_error_and_retry_under_its_own_tuple() {
    harness();
    let (fe, ea) = (render(Frame::Fe), render(Frame::Ea));
    let (fp, ep) = (render(Frame::Fp), render(Frame::Ep));
    let mut clauses = Vec::new();
    for ((name, frame), (ref_name, reference)) in
        [(("FE", &fe), ("EA", &ea)), (("FP", &fp), ("EP", &ep))]
    {
        let (red, ref_red) = (down(frame, RUN), down(reference, RUN));
        let (label, ref_label) = (accent(frame, RUN), accent(reference, RUN));
        clauses.push((
            red >= ERROR_DOWN_FLOOR,
            format!("RUN DOWN_500({name}) = {red} >= {ERROR_DOWN_FLOOR} (the red line)"),
        ));
        clauses.push((
            ref_red == 0,
            format!("RUN DOWN_500({ref_name}) = {ref_red}, want 0 (no red without a failure)"),
        ));
        clauses.push((
            label.saturating_sub(ref_label) >= RETRY_ACCENT_FLOOR,
            format!(
                "RUN ACCENT({name}) = {label}, {ref_name}'s {ref_label}: {name} draws at least \
                 {RETRY_ACCENT_FLOOR} more (\"Retry\" against \"Run\")"
            ),
        ));
    }
    assert_clauses(
        "L19 (bug-log #274): a failed run must draw its error and Retry under its own tuple",
        &clauses,
    );
}

/// L20 — bug-log `#274`, the entry's AD-10 pin and the fix's claim: a failed run whose pair
/// changed mid-run (FM), or whose Lab a Compare run the door drops moved to another coin (FC, the
/// `#325` form), draws no red line and no "Retry" under the new pair: each is BODY-equal to EP.
/// FM is L19's FP with one message order swapped (`#161`). HARNESS (`#187`): each run failed and
/// ended, so the refusing path is observable.
#[test]
fn a_failed_run_after_a_mid_run_tuple_change_draws_no_error_and_no_retry() {
    harness();
    for (name, frame) in [("FM", Frame::Fm), ("FC", Frame::Fc)] {
        let c = build(frame);
        assert!(
            c.lab_state.last_run_error.as_deref() == Some(FAILURE) && !c.lab_run_inflight,
            "HARNESS: {name}'s run failed and ended ({:?}, in flight {})",
            c.lab_state.last_run_error,
            c.lab_run_inflight
        );
    }
    assert!(
        build(Frame::Fc).lab_state.pair == Some((Venue::Binance, eth())),
        "HARNESS: FC's press moved the Lab to Binance ETHUSDT"
    );
    let (fm, fc, ep) = (render(Frame::Fm), render(Frame::Fc), render(Frame::Ep));
    let (red_fm, red_fc) = (down(&fm, RUN), down(&fc, RUN));
    assert_clauses(
        "L20 (bug-log #274): a failed run whose tuple changed mid-run must draw no error and no \
         Retry under the new tuple",
        &[
            body_equal_clause(("FM", &fm), ("EP", &ep), ETH_LAYOUT),
            (red_fm == 0, format!("RUN DOWN_500(FM) = {red_fm}, want 0")),
            body_equal_clause(("FC", &fc), ("EP", &ep), ETH_LAYOUT),
            (red_fc == 0, format!("RUN DOWN_500(FC) = {red_fc}, want 0")),
        ],
    );
}

/// L21 — bug-log `#274`, the switch back (ADR-0055 D10.8, open decision 1): L20's FM with one
/// more click, the pair back to BTCUSDT after the completion, draws the failed run's error and
/// "Retry" again: BODY(FB) = BODY(FE), with the red line drawn (so the equality is not between
/// two empty Run rows).
#[test]
fn a_failed_runs_error_comes_back_with_its_pair() {
    harness();
    let (fb, fe) = (render(Frame::Fb), render(Frame::Fe));
    let red = down(&fb, RUN);
    assert_clauses(
        "L21 (bug-log #274): a failed run's error and Retry must come back with its pair",
        &[
            (
                red >= ERROR_DOWN_FLOOR,
                format!("RUN DOWN_500(FB) = {red} >= {ERROR_DOWN_FLOOR} (the red line)"),
            ),
            body_equal_clause(("FB", &fb), ("FE", &fe), BTC_LAYOUT),
        ],
    );
}

/// L22 — bug-log `#274`: a no-data notice draws under its own tuple only. NP (the run on ETHUSDT)
/// draws the muted line beside "Run", so its Run row differs from EP's; NM (the same run
/// requested on BTCUSDT, the pair changed mid-run) is BODY-equal to EP. NM is NP with one message
/// order swapped (`#161`). HARNESS: both completions were classified as notices (T274-TH3).
#[test]
fn a_no_data_notice_draws_under_its_own_tuple_only() {
    harness();
    for (name, frame) in [("NP", Frame::Np), ("NM", Frame::Nm)] {
        assert!(
            build(frame).lab_state.last_run_notice.is_some(),
            "HARNESS: {name}'s completion is classified as a no-data notice"
        );
    }
    let (np, nm, ep) = (render(Frame::Np), render(Frame::Nm), render(Frame::Ep));
    let notice = differing(&np, &ep, RUN);
    assert_clauses(
        "L22 (bug-log #274): a no-data notice must draw under its own tuple only",
        &[
            (
                notice >= NOTICE_RUN_DIFF_FLOOR,
                format!(
                    "RUN differing px(NP, EP) = {notice} >= {NOTICE_RUN_DIFF_FLOOR} (the notice \
                     line)"
                ),
            ),
            body_equal_clause(("NM", &nm), ("EP", &ep), ETH_LAYOUT),
        ],
    );
}

/// The run slot's id and fill count (`Cockpit::chart_run_markers`, bug-log `#338`).
fn run_slot_of(c: &Cockpit) -> Option<(LabRunId, usize)> {
    c.chart_run_markers
        .as_ref()
        .map(|(run, fills)| (*run, fills.len()))
}

/// The live ledger's slot's fill count when `Ready` (`Cockpit::chart_markers`).
fn ledger_slot_of(c: &Cockpit) -> Option<usize> {
    match &c.chart_markers {
        PanelState::Ready(v) => Some(v.len()),
        _ => None,
    }
}

/// `frame`'s run slot's fill count (bug-log `#338`).
fn run_slot(frame: Frame) -> Option<usize> {
    run_slot_of(&build(frame)).map(|(_, n)| n)
}

/// `frame`'s ledger slot's fill count (bug-log `#338`).
fn ledger_slot(frame: Frame) -> Option<usize> {
    ledger_slot_of(&build(frame))
}

/// `frame`'s live signal slot's count when `Ready` (`Cockpit::chart_signals`, bug-log `#351`).
fn signal_slot(frame: Frame) -> Option<usize> {
    match &build(frame).chart_signals {
        PanelState::Ready(v) => Some(v.len()),
        _ => None,
    }
}

/// L23 — bug-log `#275` (ADR-0055 D10.9), the populated state and L24's detector control: a
/// run completed under its own tuple draws its fills on a Lab with no other markers. RZ and Z0
/// differ only in the summary's fills (S against S0) and both hold their run on screen; RZ
/// draws as R, whose run's own fills are drawn and the seeded 4 are not. HARNESS (`#187`): the
/// run slots hold 2 and none.
#[test]
fn a_completed_runs_fills_are_drawn_under_its_tuple() {
    harness();
    assert!(
        run_slot(Frame::Rz) == Some(2)
            && run_slot(Frame::Z0).is_none()
            && [Frame::Rz, Frame::Z0]
                .iter()
                .all(|&f| build(f).lab_state.last_run_on_screen().is_some()),
        "HARNESS: RZ's run slot holds S's 2 fills, Z0's none, and both hold their run on screen"
    );
    let (rz, z0, r) = (render(Frame::Rz), render(Frame::Z0), render(Frame::R));
    let (below, hist) = (
        differing(&rz, &z0, BELOW_RUN),
        differing(&rz, &z0, HISTOGRAM),
    );
    assert_clauses(
        "L23 (bug-log #275): a completed run's fills must be drawn under its tuple",
        &[
            (
                below >= TAGGED_FILLS_FLOOR,
                format!("BELOW_RUN differing px(RZ, Z0) = {below} >= {TAGGED_FILLS_FLOOR}"),
            ),
            (
                hist >= TAGGED_HIST_FLOOR,
                format!(
                    "HISTOGRAM differing px(RZ, Z0) = {hist} >= {TAGGED_HIST_FLOOR} (the run's 2 \
                     volume bars)"
                ),
            ),
            body_equal_clause(("RZ", &rz), ("R", &r), BTC_LAYOUT),
        ],
    );
}

/// L24 — bug-log `#275` (ADR-0055 D10.9), the AD-10 pair: a strategy change after a completed
/// run draws none of its fills (RS = ZS, 0 px), and the run's strategy coming back does not
/// redraw them, as it does not redraw the KPIs (RB = ZA, 0 px). HARNESS: RS's and RB's slots
/// still hold S's 2 fills (hidden, not cleared), ZS's none. Before the fix both drew S's 2 fills.
#[test]
fn a_strategy_change_after_a_completed_run_draws_none_of_its_fills() {
    harness();
    assert!(
        run_slot(Frame::Rs) == Some(2)
            && run_slot(Frame::Rb) == Some(2)
            && run_slot(Frame::Zs).is_none(),
        "HARNESS: RS's and RB's run slots hold S's 2 fills, ZS's none"
    );
    let (rs, zs, rb, za) = (
        render(Frame::Rs),
        render(Frame::Zs),
        render(Frame::Rb),
        render(Frame::Za),
    );
    assert_clauses(
        "L24 (bug-log #275): a strategy change after a completed run must draw none of its fills",
        &[
            body_equal_clause(("RS", &rs), ("ZS", &zs), ETH_LAYOUT),
            body_equal_clause(("RB", &rb), ("ZA", &za), ETH_LAYOUT),
        ],
    );
}

/// L25 — bug-log `#275`, L24's negative control and its `#161` partner in the provenance
/// dimension: the same 2 fills, delivered by the live ledger's message (its own slot since `#338`)
/// (`ChartMarkersLoaded`, no run) where RS's came as a run's (`LabRunMarkersLoaded`), stay drawn
/// after the same strategy change. So L24's equality is not "no marker is drawn under
/// `pairs_mr_h1`". HARNESS: QS's slot holds the 2 fills.
#[test]
fn markers_from_the_live_ledger_survive_the_same_strategy_change() {
    harness();
    assert!(
        ledger_slot(Frame::Qs) == Some(2) && run_slot(Frame::Qs).is_none(),
        "HARNESS: QS's ledger slot holds the ledger's 2 fills, its run slot none"
    );
    let (qs, zs) = (render(Frame::Qs), render(Frame::Zs));
    let (below, hist) = (
        differing(&qs, &zs, BELOW_RUN),
        differing(&qs, &zs, HISTOGRAM),
    );
    assert_clauses(
        "L25 (bug-log #275): the live ledger's markers must survive the strategy change",
        &[
            (
                below >= LEDGER_FILLS_FLOOR,
                format!("BELOW_RUN differing px(QS, ZS) = {below} >= {LEDGER_FILLS_FLOOR}"),
            ),
            (
                hist >= LEDGER_HIST_FLOOR,
                format!("HISTOGRAM differing px(QS, ZS) = {hist} >= {LEDGER_HIST_FLOOR}"),
            ),
        ],
    );
}

/// L26 — bug-log `#275`, review round (R1), the AD-10 twin: a later run of the SAME tuple that
/// sends no fills draws none of an earlier run's (RR = ZZ, 0 px; ZZ is two runs with no fills).
/// RR and RF differ only in which of the two runs has the fills (the first against the second)
/// and expect ZZ-equal against ZZ-different (BELOW_RUN and HISTOGRAM ≥ [`RERUN_FILLS_FLOOR`] /
/// [`RERUN_HIST_FLOOR`]), so the equality is not drawn on an empty fills layer (`#161`). A tag
/// that named the tuple drew the first run's triangles, Buys/Sells figures and volume bars
/// beside the second run's KPIs (T275-Q1). HARNESS (`#187`): the slots hold 2, 0 and 2, and each
/// frame holds its second run on screen with the first as the previous one.
#[test]
fn a_same_tuple_rerun_with_no_fills_draws_none_of_the_earlier_runs_fills() {
    harness();
    assert!(
        run_slot(Frame::Rr) == Some(2)
            && run_slot(Frame::Zz).is_none()
            && run_slot(Frame::Rf) == Some(2)
            && [Frame::Rr, Frame::Zz, Frame::Rf].iter().all(|&f| {
                let c = build(f);
                c.lab_state.last_run_on_screen().is_some() && c.lab_state.prev_run_report.is_some()
            }),
        "HARNESS: RR's slot holds S's 2 fills, ZZ's none, RF's S's 2, and each holds its second \
         run on screen after a first"
    );
    let (rr, zz, rf) = (render(Frame::Rr), render(Frame::Zz), render(Frame::Rf));
    let (below, hist) = (
        differing(&rf, &zz, BELOW_RUN),
        differing(&rf, &zz, HISTOGRAM),
    );
    assert_clauses(
        "L26 (bug-log #275): a same-tuple re-run with no fills must draw none of the earlier \
         run's fills",
        &[
            body_equal_clause(("RR", &rr), ("ZZ", &zz), ETH_LAYOUT),
            (
                below >= RERUN_FILLS_FLOOR,
                format!("BELOW_RUN differing px(RF, ZZ) = {below} >= {RERUN_FILLS_FLOOR}"),
            ),
            (
                hist >= RERUN_HIST_FLOOR,
                format!(
                    "HISTOGRAM differing px(RF, ZZ) = {hist} >= {RERUN_HIST_FLOOR} (the second \
                     run's 2 volume bars)"
                ),
            ),
        ],
    );
}

/// L34 — bug-log `#337` (ADR-0055 D10.11), the entry's AD-10 pin: a run completed with no fills
/// draws no fills, whatever the ledger's slot holds: R0 (the seeded 4), RD (the ledger's 2,
/// fetched after the completion) and QZ (the ledger's 2, fetched before the run) draw as Z0 (the
/// same run over an empty slot), 0 px. Under HEAD's src each drew its slot's triangles,
/// Buys/Sells figures and volume bars beside the run's KPIs (QZ drew RZ). The detector and QZ's
/// `#161` partner in the source of the 2: RZ, whose 2 are the run's own (S's fills are the
/// ledger message's), differs from QZ by BELOW_RUN ≥ [`TAGGED_FILLS_FLOOR`] and HISTOGRAM ≥
/// [`TAGGED_HIST_FLOOR`]. HARNESS: all four hold their run on screen.
#[test]
fn a_run_with_no_fills_draws_none_of_another_sources_fills() {
    harness();
    assert!(
        [Frame::R0, Frame::Rd, Frame::Qz, Frame::Z0]
            .iter()
            .all(|&f| build(f).lab_state.last_run_on_screen().is_some()),
        "HARNESS: R0, RD, QZ and Z0 hold their run on screen"
    );
    let (z0, r0, rd, qz, rz) = (
        render(Frame::Z0),
        render(Frame::R0),
        render(Frame::Rd),
        render(Frame::Qz),
        render(Frame::Rz),
    );
    let (below, hist) = (
        differing(&rz, &qz, BELOW_RUN),
        differing(&rz, &qz, HISTOGRAM),
    );
    let mut clauses = vec![
        body_equal_clause(("R0", &r0), ("Z0", &z0), ETH_LAYOUT),
        body_equal_clause(("RD", &rd), ("Z0", &z0), ETH_LAYOUT),
        body_equal_clause(("QZ", &qz), ("Z0", &z0), ETH_LAYOUT),
        (
            below >= TAGGED_FILLS_FLOOR,
            format!("BELOW_RUN differing px(RZ, QZ) = {below} >= {TAGGED_FILLS_FLOOR}"),
        ),
        (
            hist >= TAGGED_HIST_FLOOR,
            format!(
                "HISTOGRAM differing px(RZ, QZ) = {hist} >= {TAGGED_HIST_FLOOR} (the run's 2 \
                 volume bars)"
            ),
        ),
    ];
    for (f, ledger) in [(Frame::R0, 4), (Frame::Rd, 2), (Frame::Qz, 2)] {
        let slots = (ledger_slot(f), run_slot(f));
        clauses.push((
            slots == (Some(ledger), None),
            format!(
                "{}'s slots (ledger, run): {slots:?}, want the other source's {ledger} and no \
                 run's",
                f.name()
            ),
        ));
    }
    assert_clauses(
        "L34 (bug-log #337): a run with no fills must draw none of another source's fills",
        &clauses,
    );
}

/// L35 — bug-log `#338` (ADR-0055 D10.11): the ledger's fills are drawn again when a run's
/// result goes. QL (the ledger's 4, then a run with S's 2, then `pairs_mr_h1`, which drops the
/// result) draws as ES (the seeded 4 under `pairs_mr_h1`, no run), 0 px; under HEAD's src the
/// run's fills had replaced the ledger's and were hidden, so QL drew ZS. The detector and QL's
/// `#161` partner in the ledger's fetch: RS (the same run and change, no fetch; = ZS, L24)
/// differs from QL by BELOW_RUN ≥ [`LEDGER_BACK_FILLS_FLOOR`] and HISTOGRAM ≥
/// [`LEDGER_BACK_HIST_FLOOR`]. HARNESS: neither holds a run on screen.
#[test]
fn the_ledgers_fills_come_back_when_a_runs_result_goes() {
    harness();
    assert!(
        [Frame::Ql, Frame::Rs]
            .iter()
            .all(|&f| build(f).lab_state.last_run_on_screen().is_none()),
        "HARNESS: QL and RS hold no run on screen"
    );
    let (ql, es, rs) = (render(Frame::Ql), render(Frame::Es), render(Frame::Rs));
    let (below, hist) = (
        differing(&ql, &rs, BELOW_RUN),
        differing(&ql, &rs, HISTOGRAM),
    );
    let mut clauses = vec![
        body_equal_clause(("QL", &ql), ("ES", &es), BTC_LAYOUT),
        (
            below >= LEDGER_BACK_FILLS_FLOOR,
            format!("BELOW_RUN differing px(QL, RS) = {below} >= {LEDGER_BACK_FILLS_FLOOR}"),
        ),
        (
            hist >= LEDGER_BACK_HIST_FLOOR,
            format!("HISTOGRAM differing px(QL, RS) = {hist} >= {LEDGER_BACK_HIST_FLOOR}"),
        ),
    ];
    for (f, ledger) in [(Frame::Ql, 4), (Frame::Rs, 0)] {
        let slots = (ledger_slot(f), run_slot(f));
        clauses.push((
            slots == (Some(ledger), Some(2)),
            format!(
                "{}'s slots (ledger, run): {slots:?}, want ({ledger}, the run's 2)",
                f.name()
            ),
        ));
    }
    assert_clauses(
        "L35 (bug-log #338): the ledger's fills must be drawn again when a run's result goes",
        &clauses,
    );
}

/// L36 — bug-log `#338` (ADR-0055 D10.11 with D10.10), the AD-10 pin of an SMA edit that hides a
/// run: SW (S's run over the seed, then `fast "10"`) draws as SE (the seed under 10/50, no run),
/// 0 px; under HEAD's src the run's fills had replaced the seed and were hidden with it, so SW
/// drew RW. The detector and SW's `#161` partner in the ledger: RW (the same messages over an
/// empty ledger; = WE by L27) differs from SW by BELOW_RUN ≥ [`SMA_HIDDEN_FILLS_FLOOR`] and
/// HISTOGRAM ≥ [`SMA_HIDDEN_HIST_FLOOR`]. HARNESS: none of SW, SE and RW holds a run on screen,
/// and SW and RW hold the run stored; their windows are 10/50.
#[test]
fn an_sma_edit_that_hides_a_run_draws_the_ledgers_fills() {
    harness();
    harness_276(&[Frame::Se, Frame::Sw]);
    assert!(
        [Frame::Sw, Frame::Se, Frame::Rw]
            .iter()
            .all(|&f| build(f).lab_state.last_run_on_screen().is_none())
            && [Frame::Sw, Frame::Rw]
                .iter()
                .all(|&f| build(f).lab_state.last_run_report.is_some()),
        "HARNESS: SW, SE and RW hold no run on screen, and SW and RW hold the run stored"
    );
    let (sw, se, rw) = (render(Frame::Sw), render(Frame::Se), render(Frame::Rw));
    let (below, hist) = (
        differing(&sw, &rw, BELOW_RUN),
        differing(&sw, &rw, HISTOGRAM),
    );
    let mut clauses = vec![
        body_equal_clause(("SW", &sw), ("SE", &se), BTC_LAYOUT),
        (
            below >= SMA_HIDDEN_FILLS_FLOOR,
            format!("BELOW_RUN differing px(SW, RW) = {below} >= {SMA_HIDDEN_FILLS_FLOOR}"),
        ),
        (
            hist >= SMA_HIDDEN_HIST_FLOOR,
            format!("HISTOGRAM differing px(SW, RW) = {hist} >= {SMA_HIDDEN_HIST_FLOOR}"),
        ),
    ];
    for (f, ledger) in [(Frame::Sw, 4), (Frame::Rw, 0)] {
        let slots = (ledger_slot(f), run_slot(f));
        clauses.push((
            slots == (Some(ledger), Some(2)),
            format!(
                "{}'s slots (ledger, run): {slots:?}, want ({ledger}, the run's 2)",
                f.name()
            ),
        ));
    }
    clauses.extend(windows_clauses(&[
        (Frame::Sw, Some((10, 50))),
        (Frame::Se, Some((10, 50))),
    ]));
    assert_clauses(
        "L36 (bug-log #338): an SMA edit that hides a run must draw the ledger's fills",
        &clauses,
    );
}

/// L37 — bug-log `#351` (ADR-0055 D10.12), the entry's AD-10 pin: a run's result is drawn with
/// none of the live ledger's signals. GZ (the ledger's 3 signals, then S's run), GL (S's run,
/// then the 3), G0 (the 3, then S0's run, no fills) and GI (the 3, S's run, then a re-run in
/// flight, which keeps S's result on screen) draw as RZ, RZ, Z0 and RI, the same frames with no
/// signals, 0 px; under HEAD's src each drew the 3 ghost triangles over the run's bars. The
/// detector and the `#161` partner in the result: GE (the 3 with no run, ZA's messages) differs
/// from ZA in the chart band by at least [`GHOST_IDLE_FLOOR`], so the layer still draws with no
/// result on screen. Each signal frame's slot holds the 3: the gate writes nothing. Declared
/// limit (module doc): the detector's frames hold no result and draw the buffer's bars with no
/// equity gutter, while the equalities' frames draw S's bars with the gutter, so a suppression
/// of the ghosts specific to a result's layout would leave the equalities vacuous on the fixed
/// tree; what stands against one is E1 (all four red under HEAD's src) and the HARNESS that the
/// 3 lie inside S's bars. HARNESS: GZ, GL, G0, GI, RZ, Z0 and RI hold their run on screen, GI
/// and RI with a re-run in flight; GE and ZA hold none; RZ, Z0, RI and ZA hold no signal to draw
/// (a probe that empties the slot is read by the clauses, not here); each of the 3 lies inside
/// S's bars and inside the buffer's BTCUSDT bars (derived from [`s_bars`] and the base cockpit,
/// not measured); and GE differs from ZA by 0 px in HISTOGRAM.
#[test]
fn a_runs_result_draws_none_of_the_ledgers_signals() {
    harness();
    assert!(
        [
            Frame::Gz,
            Frame::Gl,
            Frame::G0,
            Frame::Gi,
            Frame::Rz,
            Frame::Z0,
            Frame::Ri,
        ]
        .iter()
        .all(|&f| build(f).lab_state.last_run_on_screen().is_some())
            && [Frame::Gi, Frame::Ri]
                .iter()
                .all(|&f| build(f).lab_run_inflight)
            && [Frame::Ge, Frame::Za]
                .iter()
                .all(|&f| build(f).lab_state.last_run_on_screen().is_none())
            && [Frame::Rz, Frame::Z0, Frame::Ri, Frame::Za]
                .iter()
                .all(|&f| signal_slot(f).unwrap_or(0) == 0),
        "HARNESS: GZ, GL, G0, GI, RZ, Z0 and RI hold their run on screen, GI and RI in flight, GE \
         and ZA none; RZ, Z0, RI and ZA hold no signal to draw"
    );
    let buffer: Vec<trading_core::Bar> = lab_no_markers()
        .chart_buffer
        .bars(Venue::Binance, &btc())
        .cloned()
        .collect();
    for (whose, bars) in [("S's", s_bars()), ("the buffer's", buffer)] {
        let (first, last) = (
            bars.first().map(|b| b.open_ts.unix_millis()),
            bars.last().map(|b| b.close_ts.unix_millis()),
        );
        for ghost in ghost_views() {
            let ts = ghost.signal_ts.unix_millis();
            assert!(
                first.is_some_and(|f| f <= ts) && last.is_some_and(|l| ts <= l),
                "HARNESS: the ghost at {ts} lies inside {whose} bars ({first:?} ..= {last:?})"
            );
        }
    }
    let (gz, gl, g0, gi, rz, z0, ri, ge, za) = (
        render(Frame::Gz),
        render(Frame::Gl),
        render(Frame::G0),
        render(Frame::Gi),
        render(Frame::Rz),
        render(Frame::Z0),
        render(Frame::Ri),
        render(Frame::Ge),
        render(Frame::Za),
    );
    let (chart, hist) = (
        differing(&ge, &za, ETH_LAYOUT.chart),
        differing(&ge, &za, HISTOGRAM),
    );
    assert_eq!(
        hist, 0,
        "HARNESS: GE and ZA differ in the signals alone, which draw no volume bar"
    );
    let mut clauses = vec![
        body_equal_clause(("GZ", &gz), ("RZ", &rz), BTC_LAYOUT),
        body_equal_clause(("GL", &gl), ("RZ", &rz), BTC_LAYOUT),
        body_equal_clause(("G0", &g0), ("Z0", &z0), ETH_LAYOUT),
        body_equal_clause(("GI", &gi), ("RI", &ri), BTC_LAYOUT),
        (
            chart >= GHOST_IDLE_FLOOR,
            format!(
                "chart-band differing px(GE, ZA) = {chart} >= {GHOST_IDLE_FLOOR} (the 3 ghost \
                 triangles, no result on screen)"
            ),
        ),
    ];
    for f in [Frame::Gz, Frame::Gl, Frame::G0, Frame::Gi, Frame::Ge] {
        let slot = signal_slot(f);
        clauses.push((
            slot == Some(3),
            format!("{}'s signal slot: {slot:?}, want the ledger's 3", f.name()),
        ));
    }
    assert_clauses(
        "L37 (bug-log #351): a run's result must draw none of the ledger's signals",
        &clauses,
    );
}

/// L38 — bug-log `#351` (ADR-0055 D10.12 with D10.10): with no result on screen the ledger's
/// signals are drawn, a stored result hidden by an SMA edit included. GW (the 3 signals, S's
/// run, then `fast "10"`) draws as GV (the 3 under 10/50, no run), 0 px. The detector and GW's
/// `#161` partner in the signals: RW (the same run and edit, no signals; = WE, L27) differs from
/// GW in the chart band by at least [`GHOST_HIDDEN_FLOOR`]. Green on the tree before the fix,
/// which drew the slot whatever was on screen: it pins a gate keyed on the stored result, not
/// the one on screen (probe T351-P2), and a fix that destroys the signals (T351-P5, P6).
/// HARNESS: none of GW, GV and RW holds a run on screen, GW and RW hold the run stored, and RW
/// holds no signal to draw.
#[test]
fn a_hidden_runs_result_draws_the_ledgers_signals() {
    harness();
    harness_276(&[Frame::Gv, Frame::Gw]);
    assert!(
        [Frame::Gw, Frame::Gv, Frame::Rw]
            .iter()
            .all(|&f| build(f).lab_state.last_run_on_screen().is_none())
            && [Frame::Gw, Frame::Rw]
                .iter()
                .all(|&f| build(f).lab_state.last_run_report.is_some())
            && signal_slot(Frame::Rw).unwrap_or(0) == 0,
        "HARNESS: GW, GV and RW hold no run on screen, GW and RW hold the run stored, and RW \
         holds no signal to draw"
    );
    let (gw, gv, rw) = (render(Frame::Gw), render(Frame::Gv), render(Frame::Rw));
    let chart = differing(&gw, &rw, ETH_LAYOUT.chart);
    let mut clauses = vec![
        body_equal_clause(("GW", &gw), ("GV", &gv), ETH_LAYOUT),
        (
            chart >= GHOST_HIDDEN_FLOOR,
            format!("chart-band differing px(GW, RW) = {chart} >= {GHOST_HIDDEN_FLOOR}"),
        ),
    ];
    for f in [Frame::Gw, Frame::Gv] {
        let slot = signal_slot(f);
        clauses.push((
            slot == Some(3),
            format!("{}'s signal slot: {slot:?}, want the ledger's 3", f.name()),
        ));
    }
    clauses.extend(windows_clauses(&[
        (Frame::Gw, Some((10, 50))),
        (Frame::Gv, Some((10, 50))),
    ]));
    assert_clauses(
        "L38 (bug-log #351): a hidden run's result must draw the ledger's signals",
        &clauses,
    );
}

// ── bug-log #352: the Lab's "Open position" tile and a run's result (ADR-0055 D10.13) ──

/// The paper loop going flat (bug-log `#352`): `PositionsRefreshed` with no rows, so the slot is
/// `Empty` and no coin has a row (the base cockpit holds the three `fake_v15a_three_long_legs`).
fn paper_flat() -> Message {
    Message::PositionsRefreshed(Vec::new())
}

/// The frame's paper-loop rows: `Some(n)` for a `Ready` slot, else `None` (bug-log `#352`).
fn positions_rows(frame: Frame) -> Option<usize> {
    match &build(frame).positions {
        PanelState::Ready(v) => Some(v.len()),
        _ => None,
    }
}

/// One clause per frame: its paper-loop slot holds `want` rows (`None`: not `Ready`).
fn positions_clauses(frames: &[(Frame, Option<usize>)]) -> Vec<(bool, String)> {
    frames
        .iter()
        .map(|&(f, want)| {
            let got = positions_rows(f);
            (
                got == want,
                format!(
                    "{}'s paper-loop slot: {got:?} rows, want {want:?}",
                    f.name()
                ),
            )
        })
        .collect()
}

/// L39 — bug-log `#352` (ADR-0055 D10.13), the entry's AD-10 pin: beside a run's result the
/// "Open position" tile draws "—", whatever the paper loop holds. V0 (the paper loop flat, then
/// S0's run) and VI (flat, then S's run and a re-run in flight, which keeps S's result on
/// screen) draw as Z0 and RI, the same frames with the base cockpit's paper BTCUSDT row, 0 px;
/// under HEAD's src Z0 and RI drew that row and V0 and VI "No open position on this symbol.".
/// The detector and the `#161` partner in the result: ZA (no run, the paper row) differs from
/// VA (ZA's messages, the paper loop flat) in TILE by at least [`TILE_PAPER_FLOOR`], so the tile
/// still draws the paper loop with no result on screen. The dash clauses, two-sided: V0's and
/// VI's tile body line (TILE_BODY) holds some ink and at most [`TILE_DASH_CEILING`] px of it, a
/// ceiling under both the none text's ink in VA and the paper row's in ZA, so it is neither
/// empty nor the none text nor the paper row (the fix's "—" inks 24 px; under HEAD's src both
/// drew the none text, 570). The label clauses: V0 and VI differ from VA in TILE exactly where
/// they differ in TILE_BODY, so beside a run's result the tile keeps VA's "Open position"
/// label and box. Each frame's paper-loop slot is as built: the gate writes nothing. HARNESS:
/// V0, Z0, VI and RI hold their run on screen, VI and RI in flight; VA and ZA hold none; ZA
/// and VA differ in TILE alone (their BODY count is their TILE count); VA's none text and ZA's
/// paper row each ink more than the ceiling; and VA's label inks more than
/// [`TILE_LABEL_FLOOR`], so the label clauses compare a drawn label.
#[test]
fn a_runs_result_draws_no_paper_position() {
    harness();
    assert!(
        [Frame::V0, Frame::Z0, Frame::Vi, Frame::Ri]
            .iter()
            .all(|&f| build(f).lab_state.last_run_on_screen().is_some())
            && [Frame::Vi, Frame::Ri]
                .iter()
                .all(|&f| build(f).lab_run_inflight)
            && [Frame::Va, Frame::Za]
                .iter()
                .all(|&f| build(f).lab_state.last_run_on_screen().is_none()),
        "HARNESS: V0, Z0, VI and RI hold their run on screen, VI and RI in flight, VA and ZA none"
    );
    let (v0, z0, vi, ri, va, za) = (
        render(Frame::V0),
        render(Frame::Z0),
        render(Frame::Vi),
        render(Frame::Ri),
        render(Frame::Va),
        render(Frame::Za),
    );
    let (paper, body, none, paper_ink, label) = (
        differing(&za, &va, TILE),
        differing(&za, &va, BODY),
        foreground(&va, TILE_BODY),
        foreground(&za, TILE_BODY),
        foreground(&va, TILE_LABEL),
    );
    assert!(
        body == paper
            && none > TILE_DASH_CEILING
            && paper_ink > TILE_DASH_CEILING
            && label > TILE_LABEL_FLOOR,
        "HARNESS: ZA and VA differ in TILE alone (BODY {body} px, TILE {paper} px); VA's none \
         text inks {none} px and ZA's paper row {paper_ink}, each more than \
         {TILE_DASH_CEILING}; VA's label inks {label} px, more than {TILE_LABEL_FLOOR}"
    );
    let legs = Some(ui::fixtures::fake_v15a_three_long_legs().len());
    let mut clauses = vec![
        body_equal_clause(("V0", &v0), ("Z0", &z0), ETH_LAYOUT),
        body_equal_clause(("VI", &vi), ("RI", &ri), BTC_LAYOUT),
        (
            paper >= TILE_PAPER_FLOOR,
            format!(
                "TILE differing px(ZA, VA) = {paper} >= {TILE_PAPER_FLOOR} (the paper loop's \
                 BTCUSDT row against the none text, no result on screen)"
            ),
        ),
    ];
    for (name, rgba) in [("V0", &v0), ("VI", &vi)] {
        let ink = foreground(rgba, TILE_BODY);
        clauses.push((
            ink > 0 && ink <= TILE_DASH_CEILING,
            format!(
                "{name}'s TILE_BODY foreground = {ink}, want 1..={TILE_DASH_CEILING} (\"—\", neither \
                 empty nor the none text nor the paper row)"
            ),
        ));
        let (tile, body_line) = (differing(rgba, &va, TILE), differing(rgba, &va, TILE_BODY));
        clauses.push((
            tile == body_line,
            format!(
                "TILE differing px({name}, VA) = {tile}, want TILE_BODY's {body_line} (the tile \
                 keeps VA's \"Open position\" label and box beside a run's result)"
            ),
        ));
    }
    clauses.extend(positions_clauses(&[
        (Frame::Za, legs),
        (Frame::Z0, legs),
        (Frame::Ri, legs),
        (Frame::Va, None),
        (Frame::V0, None),
        (Frame::Vi, None),
    ]));
    assert_clauses(
        "L39 (bug-log #352): a run's result must draw no paper position",
        &clauses,
    );
}

/// L40 — bug-log `#352` (ADR-0055 D10.13 with D10.10): with no result on screen the tile draws
/// the paper loop's row, a stored result hidden by an SMA edit included. The detector and the
/// `#161` partner in the paper dimension: RW (the base cockpit's paper BTCUSDT row, S's run, then
/// `fast "10"`; = WE, L27) differs from VW (the same with the paper loop flat first) in TILE by
/// at least [`TILE_PAPER_FLOOR`]. Green on the tree before the fix, which drew the slot whatever
/// was on screen: it pins a gate keyed on the stored result, not the one on screen (probe
/// T352-P2), and a fix that clears the slot (T352-P4). HARNESS: RW and VW hold the run stored,
/// not on screen, and differ in TILE alone.
#[test]
fn a_hidden_runs_result_draws_the_paper_position() {
    harness();
    assert!(
        [Frame::Rw, Frame::Vw].iter().all(|&f| {
            let c = build(f);
            c.lab_state.last_run_on_screen().is_none() && c.lab_state.last_run_report.is_some()
        }),
        "HARNESS: RW and VW hold their run stored, not on screen"
    );
    let (rw, vw) = (render(Frame::Rw), render(Frame::Vw));
    let (paper, body) = (differing(&rw, &vw, TILE), differing(&rw, &vw, BODY));
    assert_eq!(
        body, paper,
        "HARNESS: RW and VW differ in TILE alone (BODY {body} px, TILE {paper} px)"
    );
    let legs = Some(ui::fixtures::fake_v15a_three_long_legs().len());
    let mut clauses = vec![(
        paper >= TILE_PAPER_FLOOR,
        format!(
            "TILE differing px(RW, VW) = {paper} >= {TILE_PAPER_FLOOR} (the paper loop's BTCUSDT \
             row while an SMA edit hides the run)"
        ),
    )];
    clauses.extend(positions_clauses(&[(Frame::Rw, legs), (Frame::Vw, None)]));
    clauses.extend(windows_clauses(&[
        (Frame::Rw, Some((10, 50))),
        (Frame::Vw, Some((10, 50))),
    ]));
    assert_clauses(
        "L40 (bug-log #352): a hidden run's result must draw the paper position",
        &clauses,
    );
}

// ── bug-log #276: a Lab run's SMA windows are part of its tuple (ADR-0055 D10.10) ──

/// The SMA fast field's keystroke (bug-log `#276`).
fn fast(text: &str) -> Message {
    Message::LabSetSmaFast(text.to_owned())
}

/// A cached Compare cell's press on `sma_crossover` × Binance BTCUSDT × `H1_2024` (bug-log
/// `#276`, L32): Compare's rows come from `strategies_config`, whose SMA row is `sma_crossover`
/// (`config/agent.toml`), an alias of the engine's SMA arm.
fn from_compare_sma_crossover() -> Message {
    Message::OpenLabFromCompare {
        strategy: StrategyId::new("sma_crossover"),
        pair: Some((Venue::Binance, btc())),
        range: DateRange::Preset(Preset::H1_2024),
    }
}

/// S′ (bug-log `#276`'s A/B frames): S with the fixture pair's `.1` KPIs and an equity rise of
/// 120 per bar, so the first run of an A/B draws other KPIs and the badge's deltas are not 0.
fn s_prime() -> RunSummary {
    let s = s(2);
    let equity_series = s
        .equity_series
        .iter()
        .zip(0i64..)
        .map(|(&(t, _), i)| (t, Decimal::from(100_000 + 120 * i)))
        .collect();
    RunSummary {
        equity_series,
        kpis: fake_run_report_mirror_pair().1.kpis,
        ..s
    }
}

/// The cold frames' reports (bug-log `#276`, L31), each a `sma_crossover` × BTCUSDT × `H1_2024`
/// synthetic run as the engine writes it under `v0.sma`'s directory: (file name, `generated:`,
/// falling, fast, slow). Index 0, `rising`, is the older 20/50 run; index 1, `falling`, the
/// newer 10/50 run: the entry's restart scenario (the newest report of the four fields is a
/// tuned one).
const COLD_REPORTS: [(&str, &str, bool, usize, usize); 2] = [
    (
        "backtest-20260601-120000000-btcusdt-2024-h1-sma-cross-synthetic.md",
        "2026-06-01T12:00:00Z",
        false,
        20,
        50,
    ),
    (
        "backtest-20260602-120000000-btcusdt-2024-h1-sma-cross-synthetic.md",
        "2026-06-02T12:00:00Z",
        true,
        10,
        50,
    ),
];

/// A cold frame's report root (bug-log `#276`): a fresh directory under `CARGO_TARGET_TMPDIR`
/// (one `target/tmp` shared by every test target, so the name is unique per call), deleted when
/// dropped. It holds the frame's [`COLD_REPORTS`] under `lab-runs/<v0.sma's dir>/reports/`.
fn cold_root(frame: Frame) -> tempfile::TempDir {
    let base = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    std::fs::create_dir_all(base).expect("create CARGO_TARGET_TMPDIR");
    let dir = tempfile::Builder::new()
        .prefix("lab_run_mirror_276_")
        .tempdir_in(base)
        .expect("a fresh cold root");
    let reports = dir
        .path()
        .join("lab-runs")
        .join(backtest::engine::strategy_dir_slug("v0.sma"))
        .join("reports");
    std::fs::create_dir_all(&reports).expect("create the reports dir");
    for &i in frame.cold_reports() {
        let (name, generated, falling, fast, slow) = COLD_REPORTS[i];
        let fixture = LabReportFixture {
            strategy_id: Some("sma_crossover"),
            scenario: "btcusdt-2024-h1-sma-cross-synthetic",
            symbol_row: Some("BTCUSDT"),
            universe: &[],
            generated,
            data_source: "synthetic",
            level: 100_000,
            falling,
        };
        std::fs::write(
            reports.join(name),
            lab_report_with_sma_signal(&fixture, fast, slow),
        )
        .expect("write the report");
    }
    dir
}

/// A cold frame's cockpit and the root it reads, which the caller holds while it reads both.
fn build_cold(frame: Frame) -> (Cockpit, tempfile::TempDir) {
    let dir = cold_root(frame);
    let c = build_in(frame, vec![dir.path().join("lab-runs")]);
    (c, dir)
}

/// The equity overlay the Lab draws for `c`: `screens::lab::view`'s call, on a fresh cache.
fn overlay(c: &Cockpit) -> Option<ui::lab::equity_loader::LabEquitySeries> {
    let tuple = c.lab_state.tuple()?;
    ui::lab::equity_loader::route_equity_overlay(
        &c.lab_state,
        &mut ui::lab::equity_loader::EquityCache::new(),
        &tuple,
        &c.lab_report_roots,
    )
}

/// The `HARNESS:` facts of bug-log `#276`'s frames that hold whatever the fix does (`#187`):
/// the text each frame typed last, with the committed window where that text is a window or
/// empty; the slot of every frame whose last completion had its request's windows on screen
/// (2 fills: stored, never cleared); and a cold frame's root (its reports, each with its
/// `signal:` line, and CR's and CD's overlay drawn). Asserted for `frames` only, so a test
/// stops here only for the frames it renders.
fn harness_276(frames: &[Frame]) {
    for &f in frames {
        let typed: Option<(&str, Option<Option<usize>>)> = match f {
            Frame::We
            | Frame::Rw
            | Frame::Mw
            | Frame::Ww
            | Frame::Ab
            | Frame::Ao
            | Frame::Wr
            | Frame::Ct
            | Frame::Cw
            | Frame::Xt
            | Frame::Xq
            | Frame::Se
            | Frame::Sw
            | Frame::Gv
            | Frame::Gw => Some(("10", Some(Some(10)))),
            Frame::Wk | Frame::Rk => Some(("20", Some(Some(20)))),
            Frame::Wb | Frame::Wz | Frame::Mb | Frame::Mr => Some(("", Some(None))),
            Frame::Wj | Frame::Wd => Some(("1", None)),
            _ => None,
        };
        let c = if f.cold_reports().is_empty() {
            build(f)
        } else {
            build_cold(f).0
        };
        if let Some((text, len)) = typed {
            assert!(
                c.lab_state.sma_fast_input == text
                    && len.is_none_or(|l| c.lab_state.sma_fast_len == l),
                "HARNESS: {} typed {text:?} (committed {len:?}): input {:?}, committed {:?}",
                f.name(),
                c.lab_state.sma_fast_input,
                c.lab_state.sma_fast_len
            );
        }
        if matches!(
            f,
            Frame::Rw
                | Frame::Rk
                | Frame::Wk
                | Frame::Wb
                | Frame::Wz
                | Frame::Wd
                | Frame::Wj
                | Frame::Mb
                | Frame::Ww
                | Frame::Ab
                | Frame::Ao
                | Frame::Wr
                | Frame::Sw
                | Frame::Gw
        ) {
            assert!(
                run_slot(f) == Some(2),
                "HARNESS: {}'s run slot holds its run's 2 fills",
                f.name()
            );
        }
        if !f.cold_reports().is_empty() {
            let (c, dir) = build_cold(f);
            let reports = dir
                .path()
                .join("lab-runs")
                .join(backtest::engine::strategy_dir_slug("v0.sma"))
                .join("reports");
            let mut found: Vec<String> = std::fs::read_dir(&reports)
                .expect("read the cold root")
                .map(|e| {
                    e.expect("a dir entry")
                        .file_name()
                        .into_string()
                        .expect("utf-8")
                })
                .filter(|n| n.ends_with(".md"))
                .collect();
            found.sort();
            let want: Vec<String> = f
                .cold_reports()
                .iter()
                .map(|&i| COLD_REPORTS[i].0.to_owned())
                .collect();
            assert_eq!(
                found,
                want,
                "HARNESS: {}'s root holds its reports",
                f.name()
            );
            for &i in f.cold_reports() {
                let (name, _, _, fast, slow) = COLD_REPORTS[i];
                let text = std::fs::read_to_string(reports.join(name)).expect("read the report");
                assert_eq!(
                    text.matches(&format!(
                        "\nsignal: sma_crossover(fast={fast}, slow={slow})\n"
                    ))
                    .count(),
                    1,
                    "HARNESS: {name} states its windows {fast}/{slow} once"
                );
            }
            if matches!(f, Frame::Cr | Frame::Cd) {
                assert!(
                    overlay(&c).is_some(),
                    "HARNESS: {} draws a curve from its root",
                    f.name()
                );
            }
        }
    }
}

/// One clause per frame: its last run is on screen (`want`) or not (bug-log `#276`).
fn on_screen_clauses(frames: &[(Frame, bool)]) -> Vec<(bool, String)> {
    frames
        .iter()
        .map(|&(f, want)| {
            let got = build(f).lab_state.last_run_on_screen().is_some();
            (
                got == want,
                format!(
                    "{}: last_run_on_screen() is {}, want {}",
                    f.name(),
                    if got { "Some" } else { "None" },
                    if want { "Some" } else { "None" }
                ),
            )
        })
        .collect()
}

/// One clause per frame: the SMA windows of the tuple on screen (`LabState::tuple`) are the
/// declared ones (bug-log `#276`): `Some((fast, slow))`, or `None` for a strategy that reads none.
fn windows_clauses(frames: &[(Frame, Option<(usize, usize)>)]) -> Vec<(bool, String)> {
    frames
        .iter()
        .map(|&(f, want)| {
            let c = if f.cold_reports().is_empty() {
                build(f)
            } else {
                build_cold(f).0
            };
            let got = c.lab_state.tuple().and_then(|t| t.sma);
            let want = want.map(|(fast, slow)| ui::lab::SmaWindows { fast, slow });
            (
                got == want,
                format!("{}: the windows on screen {got:?}, want {want:?}", f.name()),
            )
        })
        .collect()
}

/// L27 — bug-log `#276` (ADR-0055 D10.10), the entry's AD-10 pin: an SMA edit after a completed
/// run that changes the windows draws none of the run (RW = WE, 0 px), and one that keeps them
/// draws it (RK = WK, 0 px). RW and RK differ only in the typed value (`10` against `20`) and
/// differ in the Run row ("Re-run" against "Run") and below it (the run's card, KPIs, curve,
/// bars, position and fills), each by at least a floor. HARNESS: the typed text and the slots,
/// and the editor sits outside RUN and BELOW_RUN (WE against ZA, 0 px each), so the typed text
/// never reaches the bands the clauses read.
#[test]
fn an_sma_edit_after_a_completed_run_draws_none_of_it_unless_it_keeps_the_windows() {
    harness();
    harness_276(&[Frame::We, Frame::Rw, Frame::Wk, Frame::Rk]);
    let (we, rw, wk, rk, za) = (
        render(Frame::We),
        render(Frame::Rw),
        render(Frame::Wk),
        render(Frame::Rk),
        render(Frame::Za),
    );
    assert!(
        differing(&we, &za, RUN) == 0 && differing(&we, &za, BELOW_RUN) == 0,
        "HARNESS: the editor's text is drawn outside RUN and BELOW_RUN (WE vs ZA: RUN {}, \
         BELOW_RUN {})",
        differing(&we, &za, RUN),
        differing(&we, &za, BELOW_RUN)
    );
    let (run, below) = (differing(&rk, &rw, RUN), differing(&rk, &rw, BELOW_RUN));
    let mut clauses = vec![
        body_equal_clause(("RW", &rw), ("WE", &we), ETH_LAYOUT),
        body_equal_clause(("RK", &rk), ("WK", &wk), BTC_LAYOUT),
        (
            run >= SMA_KEPT_RUN_FLOOR,
            format!("RUN differing px(RK, RW) = {run} >= {SMA_KEPT_RUN_FLOOR} (\"Re-run\")"),
        ),
        (
            below >= SMA_KEPT_FILLS_FLOOR,
            format!(
                "BELOW_RUN differing px(RK, RW) = {below} >= {SMA_KEPT_FILLS_FLOOR} (the run's \
                 card, KPIs, curve, bars, position and fills)"
            ),
        ),
    ];
    clauses.extend(on_screen_clauses(&[
        (Frame::We, false),
        (Frame::Rw, false),
        (Frame::Wk, true),
        (Frame::Rk, true),
    ]));
    clauses.extend(windows_clauses(&[
        (Frame::We, Some((10, 50))),
        (Frame::Rw, Some((10, 50))),
        (Frame::Wk, Some((20, 50))),
        (Frame::Rk, Some((20, 50))),
    ]));
    assert_clauses(
        "L27 (bug-log #276): an SMA edit after a completed run must draw none of it unless it \
         keeps the windows",
        &clauses,
    );
}

/// L28 — bug-log `#276`, L27's `#161` partner (RW with one keystroke more): the windows coming
/// back redraw the run, its KPIs, curve and fills (WB = RZ, 0 px).
#[test]
fn the_windows_coming_back_redraw_the_run() {
    harness();
    harness_276(&[Frame::Wb]);
    let (wb, rz) = (render(Frame::Wb), render(Frame::Rz));
    let mut clauses = vec![body_equal_clause(("WB", &wb), ("RZ", &rz), BTC_LAYOUT)];
    clauses.extend(on_screen_clauses(&[(Frame::Wb, true)]));
    clauses.extend(windows_clauses(&[(Frame::Wb, Some((20, 50)))]));
    assert_clauses(
        "L28 (bug-log #276): the windows coming back must redraw the run",
        &clauses,
    );
}

/// L29 — bug-log `#276`: a mid-run SMA edit draws the run only under the windows it ran. MW
/// (the edit kept) draws none of it (= WE); MB (the edit reverted before the completion) draws
/// it (= RZ); MR (reverted after) draws it with its own fills (= RZ: the review's C2, the fills
/// dispatched to the slot under the run's id and hidden until the windows came back). MW and MB
/// differ only in the reverting keystroke, MB and MR in its order against the completion.
#[test]
fn a_mid_run_sma_edit_draws_the_run_only_under_the_windows_it_ran() {
    harness();
    harness_276(&[Frame::We, Frame::Mw, Frame::Mb, Frame::Mr]);
    let (mw, we, mb, mr, rz) = (
        render(Frame::Mw),
        render(Frame::We),
        render(Frame::Mb),
        render(Frame::Mr),
        render(Frame::Rz),
    );
    let mut clauses = vec![
        body_equal_clause(("MW", &mw), ("WE", &we), ETH_LAYOUT),
        body_equal_clause(("MB", &mb), ("RZ", &rz), BTC_LAYOUT),
        body_equal_clause(("MR", &mr), ("RZ", &rz), BTC_LAYOUT),
    ];
    for f in [Frame::Mw, Frame::Mr] {
        let c = build(f);
        let run = c.lab_state.last_run_report.as_ref().map(|r| r.run_id);
        clauses.push((
            run.is_some() && run_slot_of(&c) == run.map(|r| (r, 2)),
            format!(
                "{}: the run slot holds the run's 2 fills under its id ({:?}, run {run:?})",
                f.name(),
                run_slot_of(&c)
            ),
        ));
    }
    clauses.extend(on_screen_clauses(&[
        (Frame::Mw, false),
        (Frame::Mb, true),
        (Frame::Mr, true),
    ]));
    clauses.extend(windows_clauses(&[
        (Frame::Mw, Some((10, 50))),
        (Frame::Mb, Some((20, 50))),
        (Frame::Mr, Some((20, 50))),
    ]));
    assert_clauses(
        "L29 (bug-log #276): a mid-run SMA edit must draw the run only under the windows it ran",
        &clauses,
    );
}

/// L30 — bug-log `#276`: the delta badge pairs two runs of one selection across their windows.
/// AB (an A/B: S′ at 20/50, then S at 10/50) and AO (S′ completed while 10 was typed mid-run,
/// so stored under 20/50 off screen; then S at 10/50: the review's C8) both draw WW (the same two
/// runs at one window, which pair under any rule), 0 px. The badge's row is taller, so the
/// detector is the Run row alone: RUN differing px(AB, WR) ≥ the floor, WR being AB's second
/// run alone (the review's C1: below the Run row the badge shifts every row).
#[test]
fn the_delta_badge_pairs_two_runs_of_one_selection_across_windows() {
    harness();
    harness_276(&[Frame::Ab, Frame::Ao, Frame::Ww, Frame::Wr]);
    let (ab, ao, ww, wr) = (
        render(Frame::Ab),
        render(Frame::Ao),
        render(Frame::Ww),
        render(Frame::Wr),
    );
    let run = differing(&ab, &wr, RUN);
    let mut clauses = vec![
        body_equal_clause(("AB", &ab), ("WW", &ww), BTC_LAYOUT),
        body_equal_clause(("AO", &ao), ("WW", &ww), BTC_LAYOUT),
        (
            run >= SMA_BADGE_FLOOR,
            format!("RUN differing px(AB, WR) = {run} >= {SMA_BADGE_FLOOR} (the delta badge)"),
        ),
    ];
    for (f, want) in [
        (Frame::Ab, true),
        (Frame::Ao, true),
        (Frame::Ww, true),
        (Frame::Wr, false),
    ] {
        let got = build(f).lab_state.prev_run_report.is_some();
        clauses.push((
            got == want,
            format!("{}: prev_run_report is_some {got}, want {want}", f.name()),
        ));
    }
    clauses.extend(on_screen_clauses(&[
        (Frame::Ab, true),
        (Frame::Ao, true),
        (Frame::Ww, true),
        (Frame::Wr, true),
    ]));
    clauses.extend(windows_clauses(&[
        (Frame::Ab, Some((10, 50))),
        (Frame::Ao, Some((10, 50))),
        (Frame::Ww, Some((10, 50))),
        (Frame::Wr, Some((10, 50))),
    ]));
    assert_clauses(
        "L30 (bug-log #276): the delta badge must pair two runs of one selection across windows",
        &clauses,
    );
}

/// L31 — bug-log `#276` (ADR-0055 D9 criterion 5): a cold report is drawn only under the SMA
/// windows it ran. CR (`rising`, 20/50, alone) draws its curve (the detector, against ZA); CD
/// (`rising` and the newer `falling`, 10/50: the entry's restart scenario) draws CR, 0 px,
/// because the default windows skip the newer tuned report; CT (the same root, 10 typed) draws
/// `falling` (the detector against CD); CW (`rising` alone, 10 typed) draws no curve (= WE):
/// no report answers 10/50.
#[test]
fn a_cold_report_is_drawn_only_under_the_sma_windows_it_ran() {
    harness();
    harness_276(&[Frame::We, Frame::Cr, Frame::Cd, Frame::Ct, Frame::Cw]);
    let (cr, cd, ct, cw, we, za) = (
        render(Frame::Cr),
        render(Frame::Cd),
        render(Frame::Ct),
        render(Frame::Cw),
        render(Frame::We),
        render(Frame::Za),
    );
    let (curve, swap) = (
        differing(&cr, &za, BELOW_RUN),
        differing(&ct, &cd, BELOW_RUN),
    );
    let mut clauses = vec![
        (
            curve >= COLD_CURVE_FLOOR,
            format!("BELOW_RUN differing px(CR, ZA) = {curve} >= {COLD_CURVE_FLOOR} (the curve)"),
        ),
        body_equal_clause(("CD", &cd), ("CR", &cr), ETH_LAYOUT),
        (
            swap >= COLD_SWAP_FLOOR,
            format!(
                "BELOW_RUN differing px(CT, CD) = {swap} >= {COLD_SWAP_FLOOR} (the tuned curve)"
            ),
        ),
        body_equal_clause(("CW", &cw), ("WE", &we), ETH_LAYOUT),
    ];
    for (f, want) in [
        (Frame::Cd, Some(COLD_REPORTS[0].0)),
        (Frame::Ct, Some(COLD_REPORTS[1].0)),
        (Frame::Cw, None),
    ] {
        let (c, _dir) = build_cold(f);
        let got = overlay(&c).map(|s| s.source_report);
        clauses.push((
            got.as_deref() == want,
            format!(
                "{}: the overlay's report is {got:?}, want {want:?}",
                f.name()
            ),
        ));
    }
    clauses.extend(windows_clauses(&[
        (Frame::Cr, Some((20, 50))),
        (Frame::Cd, Some((20, 50))),
        (Frame::Ct, Some((10, 50))),
        (Frame::Cw, Some((10, 50))),
    ]));
    assert_clauses(
        "L31 (bug-log #276): a cold report must be drawn only under the SMA windows it ran",
        &clauses,
    );
}

/// L32 — bug-log `#276` (the review's C4): the SMA editor is drawn for every strategy whose run
/// reads the windows. XT (10 typed on `v0.sma`, then a Compare press on `sma_crossover`) draws
/// the editor with `10`, so it differs from XC (the press alone) in BODY by at least the floor.
/// Partner (`#161`, the strategy): XQ (10 typed, then `pairs_mr_h1`, which reads none) draws ZS.
#[test]
fn the_sma_editor_is_drawn_for_every_strategy_that_reads_the_windows() {
    harness();
    harness_276(&[Frame::Xt, Frame::Xq]);
    let (xt, xc, xq, zs) = (
        render(Frame::Xt),
        render(Frame::Xc),
        render(Frame::Xq),
        render(Frame::Zs),
    );
    let editor = differing(&xt, &xc, BODY);
    let mut clauses = vec![
        (
            editor >= SMA_EDITOR_FLOOR,
            format!(
                "BODY differing px(XT, XC) = {editor} >= {SMA_EDITOR_FLOOR} (the editor reads 10)"
            ),
        ),
        body_equal_clause(("XQ", &xq), ("ZS", &zs), ETH_LAYOUT),
    ];
    clauses.extend(windows_clauses(&[
        (Frame::Xt, Some((10, 50))),
        (Frame::Xc, Some((20, 50))),
        (Frame::Xq, None),
    ]));
    assert_clauses(
        "L32 (bug-log #276): the SMA editor must be drawn for every strategy that reads the \
         windows",
        &clauses,
    );
}

/// L33 — bug-log `#276` (the review's C6, ADR-0105 D3's draft rule): an unparseable window keeps
/// the committed one, and only an empty field resets. WD (a 10/50 run, then `1`) draws WJ (a
/// run with `1` typed before it), 0 px: the run stays drawn under its 10. WZ (a 10/50 run, then
/// `""`) draws ZA, 0 px: the default windows hide it. WD and WZ differ only in the last keystroke.
#[test]
fn an_unparseable_window_keeps_the_committed_one_and_only_an_empty_field_resets() {
    harness();
    harness_276(&[Frame::Wd, Frame::Wj, Frame::Wz]);
    let (wd, wj, wz, za) = (
        render(Frame::Wd),
        render(Frame::Wj),
        render(Frame::Wz),
        render(Frame::Za),
    );
    let mut clauses = vec![
        body_equal_clause(("WD", &wd), ("WJ", &wj), BTC_LAYOUT),
        body_equal_clause(("WZ", &wz), ("ZA", &za), ETH_LAYOUT),
    ];
    clauses.extend(on_screen_clauses(&[
        (Frame::Wd, true),
        (Frame::Wj, true),
        (Frame::Wz, false),
    ]));
    clauses.extend(windows_clauses(&[
        (Frame::Wd, Some((10, 50))),
        (Frame::Wj, Some((20, 50))),
        (Frame::Wz, Some((20, 50))),
    ]));
    assert_clauses(
        "L33 (bug-log #276): an unparseable window must keep the committed one, and only an \
         empty field resets",
        &clauses,
    );
}

/// Prints what the bands and floors were read from, and writes every frame's PNG.
#[test]
#[ignore = "measurement: run by hand to re-derive the bands and floors (ADR-0092)"]
fn measure() {
    harness();
    let frames: Vec<(Frame, Vec<u8>)> = Frame::ALL.iter().map(|&f| (f, render(f))).collect();
    let get = |f: Frame| -> &Vec<u8> {
        &frames
            .iter()
            .find(|(g, _)| *g == f)
            .expect("HARNESS: every frame is rendered")
            .1
    };
    for (f, rgba) in &frames {
        dump_png(rgba, f.name());
    }
    let toolbar = band(0, BODY_TOP);
    for (a, b) in [
        (Frame::R, Frame::Ea),
        (Frame::Rl, Frame::Rz),
        (Frame::R4, Frame::Rl),
        (Frame::R0, Frame::Z0),
        (Frame::Rd, Frame::Z0),
        (Frame::Qz, Frame::Z0),
        (Frame::Rz, Frame::Qz),
        (Frame::Ql, Frame::Es),
        (Frame::Ql, Frame::Rs),
        (Frame::Es, Frame::Zs),
        (Frame::Se, Frame::We),
        (Frame::Sw, Frame::Se),
        (Frame::Sw, Frame::Rw),
        (Frame::Gz, Frame::Rz),
        (Frame::Gl, Frame::Rz),
        (Frame::G0, Frame::Z0),
        (Frame::Ge, Frame::Za),
        (Frame::Gv, Frame::We),
        (Frame::Gw, Frame::Gv),
        (Frame::Gw, Frame::Rw),
        (Frame::Gz, Frame::Gl),
        (Frame::Gi, Frame::Ri),
        (Frame::Ri, Frame::Rz),
        (Frame::Za, Frame::Va),
        (Frame::V0, Frame::Z0),
        (Frame::Vi, Frame::Ri),
        (Frame::V0, Frame::Va),
        (Frame::Rw, Frame::Vw),
        (Frame::Z0, Frame::Za),
        (Frame::Ms, Frame::Es),
        (Frame::Mp, Frame::Ep),
        (Frame::B, Frame::R),
        (Frame::P1, Frame::Ep),
        (Frame::P2, Frame::P1),
        (Frame::Px, Frame::P1),
        (Frame::Es, Frame::Ea),
        (Frame::Ep, Frame::Ea),
        (Frame::Rn, Frame::Ea),
        (Frame::Rp, Frame::Ea),
        (Frame::Dp, Frame::Ep),
        (Frame::Db, Frame::R),
        (Frame::En, Frame::Ea),
        (Frame::Nr, Frame::En),
        (Frame::Rq, Frame::Ea),
        (Frame::Rq, Frame::En),
        (Frame::Oc, Frame::Ep),
        (Frame::Oc, Frame::Ea),
        (Frame::Ob, Frame::Ea),
        (Frame::Ls, Frame::Ep),
        (Frame::Rc, Frame::Eq),
        (Frame::Eq, Frame::Ep),
        (Frame::Ss, Frame::Sb),
        (Frame::Sn, Frame::Snb),
        (Frame::Mc, Frame::Pf),
        (Frame::Pf, Frame::P1),
        (Frame::Pf, Frame::Pfn),
        (Frame::Pfn, Frame::P1),
        (Frame::Fe, Frame::Ea),
        (Frame::Fp, Frame::Ep),
        (Frame::Fm, Frame::Ep),
        (Frame::Fc, Frame::Ep),
        (Frame::Fb, Frame::Fe),
        (Frame::Fm, Frame::Fp),
        (Frame::Np, Frame::Ep),
        (Frame::Nm, Frame::Ep),
        (Frame::Nm, Frame::Np),
        (Frame::Rz, Frame::Z0),
        (Frame::Rz, Frame::R),
        (Frame::Rs, Frame::Zs),
        (Frame::Rb, Frame::Za),
        (Frame::Qs, Frame::Zs),
        (Frame::Z0, Frame::Za),
        (Frame::Rr, Frame::Zz),
        (Frame::Rf, Frame::Zz),
        (Frame::Rr, Frame::Rf),
        (Frame::Zz, Frame::Z0),
        (Frame::Rf, Frame::Rz),
        (Frame::Rw, Frame::We),
        (Frame::Rk, Frame::Wk),
        (Frame::Rk, Frame::Rw),
        (Frame::Wb, Frame::Rz),
        (Frame::Wz, Frame::Za),
        (Frame::Wd, Frame::Wj),
        (Frame::Mw, Frame::We),
        (Frame::Mb, Frame::Rz),
        (Frame::Mr, Frame::Rz),
        (Frame::Ab, Frame::Ww),
        (Frame::Ao, Frame::Ww),
        (Frame::Ab, Frame::Wr),
        (Frame::Cd, Frame::Cr),
        (Frame::Ct, Frame::Cd),
        (Frame::Cr, Frame::Za),
        (Frame::Cw, Frame::We),
        (Frame::We, Frame::Za),
        (Frame::Xt, Frame::Xc),
        (Frame::Xq, Frame::Zs),
    ] {
        let (x, y) = (get(a), get(b));
        let layout = b.layout();
        eprintln!(
            "{} vs {}: BODY {} (RUN {}, KPI {}, CHART {}, POSITION {}, PRICE_AXIS {}, CHIPS {}, \
             BELOW_RUN {}, HISTOGRAM {}, TILE {}); toolbar rows {}",
            a.name(),
            b.name(),
            differing(x, y, BODY),
            differing(x, y, RUN),
            differing(x, y, layout.kpi),
            differing(x, y, layout.chart),
            differing(x, y, POSITION),
            differing(x, y, PRICE_AXIS),
            differing(x, y, CHIPS),
            differing(x, y, BELOW_RUN),
            differing(x, y, HISTOGRAM),
            differing(x, y, TILE),
            differing(x, y, toolbar),
        );
    }
    for (f, rgba) in &frames {
        let layout = f.layout();
        eprintln!(
            "{}: KPI down={} fg={}; RUN accent={} fg={} down={}; CHART accent={} \
             rightmost-accent={:?}; BODY fg={}",
            f.name(),
            down(rgba, layout.kpi),
            foreground(rgba, layout.kpi),
            accent(rgba, RUN),
            foreground(rgba, RUN),
            down(rgba, RUN),
            accent(rgba, layout.chart),
            rightmost_accent_column(rgba, layout.chart),
            foreground(rgba, BODY),
        );
    }
    for f in [Frame::Ea, Frame::Es, Frame::Ep, Frame::R, Frame::P2] {
        let rgba = get(f);
        for y in (0..H).step_by(10) {
            let b = band(y, (y + 10).min(H));
            eprintln!(
                "  {:<3} y {:>4}..{:<4} down={:<6} accent={:<6} fg={:<6}",
                f.name(),
                b.top,
                b.bottom,
                down(rgba, b),
                accent(rgba, b),
                foreground(rgba, b)
            );
        }
    }
    for f in [Frame::Ea, Frame::Ep] {
        let rgba = get(f);
        for y in 150..300 {
            let a = accent(rgba, band(y, y + 1));
            if a > 0 {
                eprintln!("  {} row {y:>4} accent={a}", f.name());
            }
        }
    }
    eprintln!(
        "PNGs: {}",
        dump_dir().join("lab_run_mirror_246_<frame>.png").display()
    );
}
