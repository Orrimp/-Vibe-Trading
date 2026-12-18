# Iced UI — debugging & render verification (how not to ship blind)

> **Why this exists.** The cockpit-reports-viewer equity curve shipped *empty*
> twice (2026-06-18) on green checks — because the checks were the wrong layer
> (unit tests, a no-panic `viewer` boot, and a **text** snapshot whose fixture
> hardcoded the empty state). The strong tools existed; they weren't used for the
> state the operator actually sees. Same lesson as the 2026-06 Live-dashboard saga
> ([[feedback_verify_ui_at_render_layer]]). This guide is the antidote.

## The one rule

**Verify cockpit/UI changes at the rendered-PIXEL layer, exercising the
populated/non-trivial state, with a negative control — not via unit tests, text
snapshots, or a no-panic boot.** Those are proxies; they go green while the screen
is blank.

## How the cockpit is built (the parts that matter for debugging)

- **iced 0.14**, Elm-ish: a `Program` with `Message` / `update(state, msg)` /
  `view(state) -> Element`. State you can construct in a test, then render.
- **CPU `tiny-skia` rasterizer** (NOT GPU `wgpu`) — deliberately, so renders are
  **deterministic**. That is *why* pixel snapshots work and are cheap to assert on.
- **Three binaries:** `cockpit_live` (real agent + live bus; **default features**),
  `cockpit` (`--features fixtures`, for smoke), `viewer` (offline single-report).
- **`PanelState<T>` = Loading | Ready(T) | Empty | Error** — every panel renders its
  own state independently (the KPI strip can be Ready while the curve is Empty).
- **Feature flags decide the data path.** `default = [live, yahoo, binance]`;
  `fixtures` is separate **and auto-enabled under `#[cfg(test)]`**. So `cargo test`
  runs *with* fixtures; `cockpit_live` runs *without*. A test can exercise a path the
  live binary never hits (and vice-versa) — **repro under the binary's features.**
- **`workspace_root()` = `env!("CARGO_MANIFEST_DIR")/../..`** (compile-time-baked),
  so `spec/` discovery resolves to the repo identically in tests and the binary,
  regardless of CWD. (Not a runtime env var — don't suspect it for test-vs-binary
  path drift.)

## The verification ladder (weakest → strongest)

| # | Layer | Proves | Does NOT prove |
|---|-------|--------|----------------|
| 1 | **Logic unit tests** (`cargo test -p ui`) — `update`, `PanelState`, loaders | the DATA is right (`loader → Ready`) | that anything renders |
| 2 | **Text-summary snapshots** (`panel_snapshots.rs`, `*_summary()`) | widget-tree STRUCTURE (KPI present) | pixels, draw-panics — and fixtures here often hardcode `Empty`, so the **populated path is untested** |
| 3 | **cockpit-smoke skill** (boots real `cockpit`, greps stderr 7s) | no first-frame panic on the default screen | visual correctness; non-default screens |
| 4 | **Pixel-render harnesses** ⭐ — `iced_test::Emulator::screenshot` → tiny-skia RGBA readback | **the thing actually draws** | (this is the layer to use) |
| 5 | **The live window** — `cargo run -p ui --release --bin cockpit_live` | ground truth | (orchestrator can't see it headless except via #4) |

**Layer-4 harnesses that already exist** (copy their pattern): `render_snapshots.rs`,
`visual_snapshots.rs`, `live_equity_render.rs`, `reports_populated_curve_render.rs`,
`lab_binance_render.rs`, `headless_emulator_smoke.rs`. They count hue-pixels (robust
to cosmic-text font jitter) rather than byte-comparing PNGs, and are `#[cfg(target_os
= "macos")]`-gated for pixel determinism (ADR-0057).

## Iced 0.14 tooling — the full arsenal (verified against the pinned `=0.14.0` source + CHANGELOG)

iced 0.14 ships a complete debug arsenal (comet #2879, time-travel #2910, hot-reload
#3000). **This repo builds iced `default-features = false, features = [tiny-skia,
thread-pool, advanced, canvas]`**, so the live-inspector tools are OFF and need a
feature added to `crates/ui`'s iced dep to use. Pick the right tool per task — the
`ui-debugger` agent encodes the full matrix; summary:

| Tool | What it gives you | Enable / run | Who |
|------|-------------------|--------------|-----|
| **Headless render** — `iced_test::screenshot(&program,&theme,(w,h),scale,Duration)` ⭐ | real `view→update→draw→tiny-skia` → deterministic RGBA PNG; the automated PROOF layer + CI guard | copy a pixel harness; `cargo test -p ui` | headless — anyone/CI |
| **Simulator / test recorder** — `iced_test::simulator(view).click("Reports")` (`tester` feat) | drive clicks/keys by `Selector`, headless; comet can record a live session → export these calls | write a simulator test | headless |
| **comet** — live inspector | widget tree/inspector + **message log** + perf/presentation metrics; **F12** summons it; app emits to the `iced_beacon` socket | add `"debug"` to iced features → run cockpit → F12 (or `cargo install --git https://github.com/iced-rs/comet`) | **live window → orchestrator/operator** |
| **time-travel** | **rewind** message/state history in comet, replay deterministically | `time-travel` feature + `iced::application::timed` update + comet | **live window** |
| **hot-reload** | edit view code without restart | `hot` feature → `cargo-hot` (or `cargo install chaud-cli` → `cargo chaud`) | **live window** |
| **tracing / `iced_debug` spans** | `boot/update/view/layout/draw/…` spans; cheap "did this path run / how slow" probe | temporary `tracing::debug!` | anyone |

**Correction to memory:** iced 0.14 *does* have an inspector — **comet**, summoned by
**F12** when the `debug` feature is enabled (it replaced the old debug overlay). It's
just not compiled into this project's default build. The headless `screenshot`
harnesses stay the day-to-day automated tool; **comet / time-travel / hot-reload are
the heavier live-window escalations** (and the cockpit isn't on `application::timed`,
so time-travel needs a wiring change first). Adding `debug`/`hot` to `crates/ui` is a
TEMPORARY diagnostic build — revert before shipping.

> A dedicated **`ui-debugger` specialist** (charter: `_bmad/custom/ui-debugger-charter.md`;
> the retired full agent definition is archived at `docs/archive/pre-bmad-agents/ui-debugger.md`)
> operationalizes all of this — reproduce headless at pixels → escalate to
> comet/time-travel only when needed → fix → re-prove. Invoke it by name for any
> cockpit/UI bug ("no graph", "looks wrong").

## The rules (each one = a way the curve shipped blind)

1. **Verify the POPULATED state, not the empty one.** A green snapshot of `Empty`
   proves nothing about `Ready`. In the same test file, assert a **positive**
   (real/Ready data → many curve px) AND a **negative control** (Empty → few px), so
   the guard provably discriminates. Pattern: `reports_populated_curve_render.rs`
   (`…draws_in_detail_pane` >1000 px + `…empty_equity_draws_no_curve` <500 px).
2. **Read the actual PNG.** When a harness or sub-agent says "N curve px / it
   renders," `Read` the saved image and *look*. A pixel count is a claim, not proof.
3. **Proxies aren't proof.** `loader → Ready` (unit), `viewer` boots no-panic, text
   snapshot green — none means "the operator's screen shows it." Only #4/#5 do.
4. **Mind the feature flag.** Repro with the SAME features the operator runs
   (`cockpit_live` = default/live), not just `cargo test` (which adds `fixtures`). A
   render that works in the test build but not the binary is a feature-path
   divergence — grep the render path for `#[cfg(feature = …)]`.
5. **Empty-by-data ≠ bug.** A panel correctly shows Empty when the data genuinely
   isn't there (e.g. a report with no companion CSV). Decide whether you're debugging
   a render bug or an absent-data condition *before* touching the renderer.
6. **Render-correct ≠ usable.** The Reports curve was render-correct yet invisible
   because the one data-bearing report was 1 of 112 in the picker. Discoverability
   (marker, auto-select, default-to-non-empty) is part of "it works" — and is itself
   render-testable.

## Debugging an iced render bug — the loop

1. Extend a **pixel-render test** to load the representative state and render to a
   PNG. Make it **RED for the current bug first** (prove it catches the failure).
2. `Read` the PNG; compare to the negative control.
3. Renders in the test but not the live binary? → feature-flag/data-path divergence;
   repro with the binary's features (and check `cfg`-gating + the boot wiring in
   `bin/cockpit_live.rs` vs `bin/cockpit.rs`).
4. `cockpit-smoke` to rule out a boot panic.
5. Interaction bug (click/select)? Drive the `Message::X` path in a test, then render
   — don't assume `view` is even reached, or that the selected index maps as expected.
6. Live-window confirmation: computer-use `request_access` → `screenshot` (the
   binaries are unbundled, so request the process name), or hand the operator a
   recipe naming the exact row/label.

## Iced-0.14 gotchas seen in this repo

- `Emulator::screenshot` `take()`s its `UserInterface::Cache` and never restores it →
  a second `screenshot()` on the same emulator panics; construct a fresh emulator per
  frame (see `benches/cockpit_render.rs`).
- Multi-thread `std::env::set_var` is UB and caused flaky time-axis rendering — the
  test-time UTC override is an `AtomicBool`, not an env var.
- `layout_invariants` runs on one fixed proptest seed and persists nothing (bug-log
  `#231`), so a failure there is deterministic, and re-running will not clear it. Its
  first panic is the cause; `Write font system: PoisonError` and `Read font system:
  PoisonError` panics after it are collateral (iced's font lock is process-wide). The
  fuzzers never generate the bidi paragraph separators that panicked unpatched
  cosmic-text 0.15 (`shape.rs:960`), and the text properties shape their case on a
  private font system first. That panic is fixed by ADR-0106 (the vendored
  `vendor/cosmic-text/` hunk, bug-log `#239`); B2 in `bidi_paragraph_separators.rs`
  pins it, and the exclusion and the guard stay as belt. A green `--nocapture` log
  holds 0 panic lines located in cosmic-text's `src/shape.rs` (`panicked at
  …/src/shape.rs:`, the kept `assert_eq!(line_rtl, rtl)`), so any such line is a real
  trip (a private one names thread `bidi-private-shaping`). Match the file, not a line
  number: the line moves with the hunk (`vendor/cosmic-text/src/shape.rs:971` with the
  fork, `:960` in the unwired registry copy). The `proptest: Saving this and future
  failures in …/planted.proptest-regressions` line and the hint after it are a test
  writing into its own temp dir. A
  `crates/ui/tests/layout_invariants.proptest-regressions` left from before `#231` is
  never read; delete it.
- The cockpit must run in `--release` (the dev `opt-level=0` tiny-skia path is ~40×
  slower → the "1–3 s per interaction" lag). See README "Run the cockpit".
- `test_support::program_from_cockpit` boots from `cockpit.clone()`, and the manual
  `impl Clone for LabState` resets the run-outcome fields (`last_run_error`,
  `last_run_notice`, `last_run_cancelled`, `run_progress`, the `last_run_report` /
  `prev_run_report` mirrors) to their cold-start values, and the SMA windows with their text
  too (`sma_fast_len`, `sma_slow_len`, `sma_fast_input`, `sma_slow_input`; part of the tuple
  since bug-log `#276`). A Lab run outcome seeded on
  the cockpit therefore never reaches the frame: the Run row draws Idle "Run" whatever
  you seeded, and a "no red" assert passes vacuously. Render run-outcome states with
  `test_support::program_from_build(|| …)`, which runs the build closure inside `boot`
  (bug-log `#215`; `tests/lab_stop_render.rs`, whose harness probe H-P1 measures the
  trap). The activity tape derives `Clone`, so it survives either way.
- A Lab run's result is drawn only under the tuple it was requested for
  (`LabState::last_run_on_screen`, bug-log `#246`). A `last_run_report` seeded with a
  fixture tuple, such as `fake_run_report_mirror_pair`'s `v1.momentum × XRPUSDT`, on a
  cockpit showing another selection draws dashes, and a "draws nothing" assert passes
  vacuously. Key a seeded mirror with `LabTuple::new` from literals that match the frame
  (it takes the SMA windows as its last argument: `Some(SmaWindows { fast: 20, slow: 50 })`
  for an SMA strategy, `None` otherwise, bug-log `#276`),
  or at most from the raw fields the frame set (`lab_custom_range_render.rs`'s
  `with_last_run`), never with `LabState::tuple()`, which is the code under test; or drive
  `lab::run_mirror::LabRunMirror::observe` as the binary does
  (`tests/lab_run_mirror_render.rs`).
- The Lab chart draws the Lab's pair (`lab_state.pair`, through `screens::lab::chart_pair`,
  bug-log `#278`), and `selected_symbol` only for a Lab with no pair. A Lab fixture that
  moves `selected_symbol` but leaves the pair on another coin draws the pair's chart, so a
  chart assert can pass on the wrong coin's bars. Set the pair the frame means to draw, and
  seed the buffer and markers for that pair.
- A Lab run's outcome draws only under its run's tuple (bug-log `#274`, ADR-0055 D10.8).
  The red error line, the no-data notice, "Retry" and "Cancelled — Run again" are drawn only
  while `LabState::last_run_tuple` (set by `update` when it accepts a `LabRunRequested`) is the
  tuple on screen. A fixture that wants a failed Lab must send `LabRunRequested`, with a
  strategy and a pair selected, before its `LabRunCompleted(Err(_))`, and keep the selection.
  A bare completion or a completion after a selection change draws nothing. A direct write of
  `last_run_error` draws only when an accepted request on the tuple on screen came first (it
  set `last_run_tuple` to that tuple); on a fresh Lab, or after a selection change, it draws
  nothing. Where nothing is drawn, a "draws the error" assert fails while a "draws no error"
  assert passes vacuously.
- A Lab run's fills are drawn only while that run's result is the one on screen
  (`Cockpit::chart_markers_on_screen`, bug-log `#275`, ADR-0055 D10.9): their slot,
  `Cockpit::chart_run_markers`, holds the id of the result they came from (`LabRunId`), not its
  tuple. A frame that completes a run and then changes the tuple, or re-runs the same tuple with
  no fills, draws none of its triangles, Buys/Sells figures or volume bars. Since bug-logs
  `#337` and `#338` (D10.11) the live ledger's fills (`ChartMarkersLoaded`) and a seed written
  straight into `chart_markers` have a slot of their own and are drawn only while no run's result
  is on screen: beside a result the Lab draws its run's own fills or none. So a seeded fixture
  with a run on screen draws no triangles, and neither does a run with no fills. To draw a run's
  fills, drive `lab::run_mirror::LabRunMirror::observe` as the binary does; to test the gate,
  compare against a frame whose ledger slot holds the same fills (`tests/lab_run_mirror_render.rs`
  RS against QS with no result on screen, QZ against RZ beside one). Since bug-log `#351`
  (D10.12) the ghost-signal layer (`chart_signals`) follows the same rule: it is drawn only
  while no run's result is on screen (`Cockpit::chart_signals_on_screen`), so a frame with a
  result on screen draws no ghost triangles whatever the slot holds. To test the layer,
  compare a frame with the ledger's signals against the same frame without them (GE against
  ZA with no result on screen, GZ against RZ beside one). Since bug-log `#352` (D10.13) the
  status strip's open-position tile follows it too: beside a run's result it draws "—" under
  its "Open position" label (`screens::lab::position_tile`), whatever the paper loop holds.
  To test the tile, compare a frame holding the paper loop's row against the same frame with
  the paper loop flat: ZA against VA with no result on screen, which differ, and Z0 against
  V0 beside one, which are equal.
- A Lab run's result, outcome and fills are drawn only under the SMA windows it ran
  (bug-log `#276`, ADR-0055 D10.10), so a frame that types another window after a run draws
  none of them, and one that types the window in force (`20`) draws them all
  (`lab_run_mirror_render.rs` RK). For a populated control with a typed editor, type the value
  before the run (WK against RK). The cold path reads a report's `signal:` windows: a fixture
  that should answer a tuned tuple must state them (`test_support::lab_report_with_sma_signal`).
  A cold root must be a unique directory (`tempfile` in `CARGO_TARGET_TMPDIR`, the shared
  `target/tmp`).
- `text_input` is controlled and has no blur or focus callback (iced_widget 0.14.2's
  builder has `on_input`, `on_submit` and `on_paste` only), so a message per keystroke
  cannot be avoided, and a field shows only what the model holds. Gate the *effects* in
  `update`, against the live model, and keep uncommitted text in a model draft (the Lab's
  Custom range: `LabState::custom_draft`, ADR-0105, bug-log `#230`). One iced event batch
  is many messages built from ONE view, all applied before the next draw
  (`iced_winit-0.14.0/src/lib.rs:1214-1231`; `iced_test`'s `Simulator` likewise runs every
  `simulate` against the one tree it was built with), so never capture a decision in a
  view closure: a later keystroke of the same batch would be decided against the model as
  drawn, which an earlier keystroke of the batch has already changed. A control the view
  disables after a press is such a decision: the view is built again only after `update` has
  applied the whole batch (one winit `AboutToWait`), so two presses whose events reach the same
  `AboutToWait` both hit the control as it was built enabled, and `update` must refuse the
  second itself (the Lab's Run, bug-log `#279`). Data a closure carries
  goes stale the same way (the Lab's fields carry the other field's text as drawn; ADR-0105
  D3 records the residual). A `Simulator` replays such a batch headless:
  `widgets::date_range::tests` K4 types four keystrokes into one tree and applies them
  through `update`. Select an empty field by its placeholder (the `&str` selector matches
  a text input by `text()`, which is the placeholder while the value is empty), and tap
  `End` after the click so the cursor position does not depend on where the click landed.
- `Row::push` / `Column::push` give the container each child's `Fill`
  (`Length::enclose`, `iced_widget-0.14.2/src/row.rs:131-145`), and `Container::new`
  carries it up (`container.rs:87-97`). One `Fill`-high decoration (a severity stripe, a
  rule) makes its row, and every container above it, as tall as the window. Set
  `height(Length::Shrink)` on the row after the pushes: iced then lays a `Fill`-high child
  with a `Fixed` width out last, at the row's content height
  (`iced_core-0.14.0/src/layout/flex.rs`, passes 2 and 4). A `Shrink` width loses that:
  the child is as tall as the children laid out before it. Bug-log `#298`;
  `tests/toast_tray_render.rs`.
- `iced_test` delivers one `RedrawRequested(Instant::now())` before it draws
  (`Simulator::snapshot`, `iced_test-0.14.0/src/simulator.rs:199-210`; `Emulator::screenshot`,
  `src/emulator.rs:451-491`), so a widget that animates on that event is drawn wherever its
  state got to. The tree state of a widget this crate implements reads time only off the events
  it receives, and its first redraw does not advance it (`widgets::throttled_spinner`, ADR-0057
  D4, bug-log `#303`). So an Emulator frame, which draws a freshly built tree, draws such a
  widget's first-redraw state; a `Simulator` does that only on its FIRST snapshot:
  `Simulator::snapshot(&mut self)` reuses the one `UserInterface` it holds
  (`src/simulator.rs:32`, `:199-219`), so a second snapshot of one `Simulator` is the state's
  second redraw and draws the wall time between the two calls. To test a time-driven widget,
  put the wait between the tree's build and its redraw: `Emulator::run` (an `Expect` builds
  and caches the tree), sleep,
  `Emulator::screenshot`. `iced_test::screenshot`'s `duration` loop runs before its build
  (`src/lib.rs:242-266`), and a sleep between two screenshots tests nothing. To draw a state
  after a LATER redraw with no wall time in it, replay `Emulator::screenshot`'s sequence by hand
  with chosen instants (`iced_test::runtime::UserInterface` build → `update(RedrawRequested(t))`
  per instant → `draw` → `Headless::screenshot`; generic over `iced_test::program::Program`,
  because `iced::Application` has inherent `settings`/`style` builders):
  `tests/throttled_spinner_render.rs` `replay`.
