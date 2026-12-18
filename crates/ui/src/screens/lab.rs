//! Lab screen — ui-rethink-phase-a-lab Phase A (ex-`charts.rs`).
//!
//! Renamed from `screens/charts.rs` per T-D-2 (verbatim move at M0 —
//! no body changes). Phase A M1 extends this screen with the three-row
//! top bar (pair chips → strategy chips → date-range picker); chart
//! canvas extensions land in M2.
//!
//! Composes the chip row + the chart canvas + the post-v1.9 counter
//! views:
//!
//! 1. Chip row of `(venue, symbol)` selectors (unchanged from Phase 2).
//! 2. **Status strip** above the chart (Q5 = β) — three-tile cumulative
//!    window-volume card (`compute_window_volume`) + an open-position
//!    mirror filtered to the active symbol (R7.3), drawn "—" while a
//!    run's result is on screen (`position_tile`, bug-log `#352`).
//! 3. Chart canvas at `Length::Fill` (R8.1 — chart keeps prominence).
//! 4. **Volume histogram** below the chart at fixed 80-px height
//!    (R7.2, Q5).
//!
//! Compose-time derivation: `VolumeBin`s are built from the markers the
//! Lab draws (`Cockpit::chart_markers_on_screen`, bug-log `#275`, filtered
//! to the chart's coin) aggregated per `Bar.close_ts`; the cumulative tile
//! numbers come from the same slice; the open-position mirror reads
//! `position_tile`: the paper loop's `model.positions` filtered to the
//! active symbol, only while no run's result is on screen (bug-log `#352`,
//! ADR-0055 D10.13).
//!
//! **Zero string literals** — copy via `crate::strings`.
//! **Zero hex colours** — tokens via `crate::theme`.

use iced::widget::{Column, Container, Row, Text, container};
use iced::{Border, Length};
use rust_decimal::Decimal;
use trading_core::{FillView, PositionView, Side, Symbol};

use crate::lab::equity_loader::route_equity_overlay;
use crate::lab::state::{LabDataSource, StrategyFamily, TrainingStatus};
use crate::state::{Cockpit, Message, PanelState};
use crate::strings::{
    CHART_POSITION_MIRROR_LABEL, CHART_POSITION_MIRROR_NONE, CHART_VOLUME_HISTOGRAM_LABEL,
    CHART_VOLUME_TILE_BUYS_LABEL, CHART_VOLUME_TILE_NET_LABEL, CHART_VOLUME_TILE_SELLS_LABEL,
    CHART_VOLUME_TILE_TRADES_SUFFIX, KPI_DASH_PLACEHOLDER, LAB_POSITION_CURVE_LABEL,
};
use crate::theme::{ThemeMode, color, color_for_delta, radius, space, text};
use crate::widgets::num::{fmt_pct, fmt_price, fmt_qty, fmt_usdt_signed};
use crate::widgets::run_button::{self, RunState};
use crate::widgets::volume_histogram::{self, VolumeBin};
use crate::widgets::{
    cache_state_badge, cache_state_summary_badge, cadence_badge, chart, date_range, kpi_strip,
    pair_chip, position_curve, progress_bar, source_toggle, strategy_chip, throttled_spinner,
};

/// Fixed pixel height for the per-bar volume histogram strip below the
/// chart (R7.2 + Q5 — operator-locked at ~80 px).
const HISTOGRAM_HEIGHT_PX: f32 = 80.0;

/// Fixed pixel height for the position-curve strip between the chart and
/// the volume histogram (lab-polish-round-2 R1 — ~60 px).
const POSITION_CURVE_HEIGHT_PX: f32 = 60.0;

/// Approximate chip-row height (one row of Lumen `SMALL`-sized buttons
/// with `XS`/`M` padding).  Used for the [`chart_canvas_height_for_body`]
/// allocation calculation; the real iced layout engine resolves this
/// dynamically based on font metrics, but the constant captures the
/// allocation budget the column reasons against.
const CHIP_ROW_HEIGHT_PX: f32 = 32.0;

/// Approximate status-strip height (the three-tile volume card +
/// position mirror, both `space::M` padded with `text::H2`-sized values
/// and a `text::SMALL` label above).
const STATUS_STRIP_HEIGHT_PX: f32 = 80.0;

/// Approximate strategy-chip row height (T-D-6 / T-D-8 — one row of
/// `SMALL`-sized buttons with `XS`/`M` padding). Same budget as `CHIP_ROW_HEIGHT_PX`.
const STRATEGY_ROW_HEIGHT_PX: f32 = 32.0;

/// Approximate date-range picker row height (T-D-7 / T-D-8 — one row
/// of preset chips at `SMALL` size with `XS`/`M` padding).
const DATE_RANGE_ROW_HEIGHT_PX: f32 = 32.0;

/// Approximate histogram-label height (`text::MICRO` + `space::XXS`
/// gap) — the volume-histogram column's first child.
const HISTOGRAM_LABEL_HEIGHT_PX: f32 = 14.0;

/// Approximate Run button row height (T-D-14b — button in a Row with
/// `space::M` spacing, `SMALL`-sized text, `S`/`L` padding).
const RUN_BUTTON_ROW_HEIGHT_PX: f32 = 36.0;

/// Approximate Lab single-run KPI strip height (two text lines per card
/// + M padding on each side ≈ 80 px; same budget as `STATUS_STRIP_HEIGHT_PX`).
///
/// lab-end-to-end-v2 Wave D-1.1 F8.
const LAB_KPI_STRIP_HEIGHT_PX: f32 = 80.0;

/// Training panel header height when collapsed (header chip only, T-D-N3).
const TRAINING_PANEL_COLLAPSED_HEIGHT_PX: f32 = 32.0;

/// Training panel height when expanded (log + status strip + buttons, T-D-N3).
const TRAINING_PANEL_EXPANDED_HEIGHT_PX: f32 = 240.0;

/// lab-yahoo-realdata T-C3.4 / simple-strategies-realdata T-B2 — strategies
/// compatible with a real-data Lab path (Yahoo OR Binance).
///
/// Cross-sectional strategies (v1.*, v2.*) require the multi-symbol universe
/// and reject `YahooCache` / `BinanceCache` at the engine level with
/// `RunError::UnsupportedDataSource`. Only these four single-symbol
/// strategies are shown when `data_source` is a real-data source.
const SINGLE_SYMBOL_STRATEGIES: &[&str] = &["v0.sma", "v0.5.macd", "v0.5.rsi", "v0.5.bbands"];

/// Pure calculation of the chart canvas's vertical allocation given a
/// body height.  Mirrors the Layout β arithmetic this module's
/// [`view`] composes: chip row + status strip + chart (Fill) + volume
/// histogram (label + 80-px canvas) stacked in a `Column` with
/// `space::M` between children and `space::L` padding on every side.
///
/// **Why a pure helper:** T2032's chart-cropping regression reduced to
/// a `Length`-propagation problem in the chart-body column; the
/// defensive fix gives the chart-body container an explicit
/// `Length::Fill` on both axes (see the comment in [`view`] for the
/// corrected mechanic — the in-source rationale shipped with M6.2
/// blamed `Container::new`'s default width, but the iced 0.14 source
/// shows that diagnosis was wrong).  This helper exposes the resulting
/// budget arithmetic so the unit test
/// `chart_canvas_height_grows_with_body_height` can pin the invariant
/// without dragging in an iced layout runtime.
///
/// Returns `0.0` when the body height is smaller than the fixed-
/// allocation siblings — pathological but defended.
/// Compute the chart canvas's vertical allocation given a body height.
///
/// `training_collapsed` should be `model.lab_state.training_panel_collapsed`.
/// When `true`, only the header chip (~32 px) is deducted; when `false`,
/// the expanded panel (~240 px) is deducted instead.
#[must_use]
pub fn chart_canvas_height_for_body(body_height_px: f32) -> f32 {
    chart_canvas_height_for_body_with_training(body_height_px, true)
}

/// Full version used by the view (accounts for training panel state).
#[must_use]
pub fn chart_canvas_height_for_body_with_training(
    body_height_px: f32,
    training_collapsed: bool,
) -> f32 {
    #[allow(clippy::cast_precision_loss)]
    let padding = (space::L as f32) * 2.0;
    // 12 children: cache_summary_toolbar_row (lab-yahoo-realdata v0.1.2 T-DU4),
    // pair_row, source_toggle_row, strategy_row, date_range_row,
    // run_button_row, status_strip, lab_kpi_strip, chart (Fill),
    // position_curve, histogram, training_panel → 11 gaps.
    // lab-polish-round-2 R1: added position_curve strip (+1 child, +1 gap).
    // lab-yahoo-realdata v0.1.2 T-DU4: added cache_summary toolbar row (+1 child, +1 gap).
    #[allow(clippy::cast_precision_loss)]
    let spacing = (space::M as f32) * 11.0;
    let training_height = if training_collapsed {
        TRAINING_PANEL_COLLAPSED_HEIGHT_PX
    } else {
        TRAINING_PANEL_EXPANDED_HEIGHT_PX
    };
    let fixed = CHIP_ROW_HEIGHT_PX  // cache_summary toolbar row (v0.1.2 T-DU4)
        + CHIP_ROW_HEIGHT_PX  // pair_row
        + CHIP_ROW_HEIGHT_PX  // source_toggle_row (~same height as pair chip row)
        + STRATEGY_ROW_HEIGHT_PX
        + DATE_RANGE_ROW_HEIGHT_PX
        + RUN_BUTTON_ROW_HEIGHT_PX
        + STATUS_STRIP_HEIGHT_PX
        + LAB_KPI_STRIP_HEIGHT_PX
        + POSITION_CURVE_HEIGHT_PX  // lab-polish-round-2 R1
        + HISTOGRAM_LABEL_HEIGHT_PX
        + HISTOGRAM_HEIGHT_PX
        + training_height;
    (body_height_px - padding - spacing - fixed).max(0.0)
}

/// The coin the Lab chart draws (bug-log `#278`, ADR-0055 D10.7): the Lab's pair,
/// `lab_state.pair`, which the pair chip highlights, Run runs (`lab::runner::lab_run_config`),
/// the session file saves and `LabState::tuple` keys the last run by. A Lab with no pair (a
/// fixture or gallery cockpit, or a session file restored without one) falls back to
/// `Cockpit::selected_symbol`, then to the universe's first pair. [`view`] takes its bars (the
/// buffer's when no run is on screen, filtered to it either way), its markers, the position
/// mirror and the equity-gutter decision from it.
#[must_use]
pub fn chart_pair(model: &Cockpit) -> Option<(trading_core::Venue, Symbol)> {
    model
        .lab_state
        .pair
        .clone()
        .or_else(|| model.selected_symbol.clone())
        .or_else(|| model.universe.first().cloned())
}

/// The Run button's state (bug-log `#274`, ADR-0055 D10.8): `Running` while a run is in
/// flight, `Disabled` without a strategy or a pair, else the last run's outcome while the tuple
/// it was requested for is on screen ("Retry" for its error, the Stop's label for its Stop,
/// "Re-run" for its result, `LabState::last_run_on_screen`), else "Run". [`view`] draws the
/// button from it.
#[must_use]
pub fn run_state(model: &Cockpit) -> RunState {
    let lab = &model.lab_state;
    // Bug #54 — Failed for an error, Completed for a run on screen (bug-log `#246`); both keyed
    // to the tuple the last run was requested for (bug-log `#274`).
    let last_run_ok = if lab.last_run_error_on_screen().is_some() {
        Some(false)
    } else if lab.last_run_on_screen().is_some() {
        Some(true)
    } else {
        None
    };
    // bug-log #215 — a Stop draws "Cancelled — Run again", not "Retry".
    RunState::from_cockpit_with_selection(
        model.lab_run_inflight,
        last_run_ok,
        lab.strategy.is_some(),
        lab.pair.is_some(),
    )
    .with_cancelled(lab.last_run_cancelled_on_screen())
}

/// Render the Lab screen body.
#[allow(
    clippy::cast_possible_truncation,
    clippy::needless_pass_by_value,
    clippy::too_many_lines
)]
#[must_use]
pub fn view(model: &Cockpit, mode: ThemeMode) -> crate::Element<'_> {
    // bug-log #278 (ADR-0055 D10.7): the chart draws the Lab's pair; one definition.
    let active = chart_pair(model);

    // ── lab-yahoo-realdata v0.1.2 — Lab toolbar row (T-DU4 / Q2 lock) ──
    // NEW row inserted as the FIRST child of the Lab body Column, ABOVE
    // the pair-chip row. Renders the aggregate Yahoo cache summary badge
    // right-aligned via `width(Fill)` + leading spacer. Visible for every
    // Lab activation regardless of `data_source` (operator Q2 lock
    // 2026-05-27); independent of the per-pair pill on the source-toggle
    // row.
    //
    // Cold-start: `lab_state.cache_summary == None` → render the empty
    // label. Invalidation hooks in `state.rs::LabSelectDataSource` and
    // `state.rs::LabRunCompleted` re-populate the field via
    // `cache_state::probe_summary`; cached value lives on `LabState`
    // and is read immutably here (D-V0.1.2-1).
    let cache_summary_borrow: crate::lab::cache_state::CacheSummary = model
        .lab_state
        .cache_summary
        .clone()
        .unwrap_or_else(crate::lab::cache_state::CacheSummary::empty);
    // ── 3-21 AC4 / bug-log #102 — session-restore notice ───────────────
    // "Restored from <when>" / "Fresh session" / the failure and where the
    // unreadable file was kept. Until #102 the cockpit restored nothing, so a
    // reset was indistinguishable from a saved session; this line is what
    // makes a restart legible.
    //
    // Pushed INTO the existing toolbar row rather than added as a new body
    // child on purpose: `chart_body_height_px` above counts the body Column's
    // 12 children to size the chart, and a 13th would silently mis-size it.
    //
    // Gated on `lab_state_path.is_some()` — i.e. on persistence actually being
    // armed for THIS cockpit. A fixture, gallery or demo cockpit persists
    // nothing, so telling its viewer "Fresh session" would be a claim about
    // durability that is not true there. Silence is the honest render when
    // there is no session to have restored. (Caught by the 8 byte-exact
    // `render_snapshots` baselines, which are fixture cockpits.)
    let restore_failed = model.lab_restore.is_failure();
    let restore_line: crate::Element<'_> = if model.lab_state_path.is_some() {
        let mut line = model.lab_restore.headline();
        if let Some(detail) = model.lab_restore.detail() {
            line.push_str(" — ");
            line.push_str(&detail);
        }
        Text::new(line)
            .size(text::SMALL)
            .color(if restore_failed {
                color::DOWN_500.current(mode)
            } else {
                color::FG_2.current(mode)
            })
            .into()
    } else {
        iced::widget::Space::new()
            .width(Length::Fixed(0.0))
            .height(Length::Fixed(0.0))
            .into()
    };
    let cache_summary_toolbar_row = Row::new()
        .spacing(space::S)
        .push(restore_line)
        .push(iced::widget::Space::new().width(Length::Fill))
        .push(cache_state_summary_badge::view(&cache_summary_borrow, mode))
        .width(Length::Fill);

    // ── Phase A top-bar row 1: pair chips (T-D-5 / T-D-8) ──────────────
    // Use XRP-first universe (operator-locked order per R3.2). The chips
    // dispatch `LabSelectPair`, and the chart draws the chip's pair
    // (`chart_pair`, bug-log #278).
    // lab-yahoo-realdata T-C3.4: when data_source == YahooCache, render
    // the Yahoo crypto-mirror universe (Venue::Yahoo chips) instead of
    // the Binance universe.
    let is_yahoo = model.lab_state.data_source == LabDataSource::YahooCache;
    // simple-strategies-realdata T-B2: `is_realdata` gates the single-symbol
    // strategy filter (cross-sectional arms hidden) for BOTH Yahoo and
    // Binance, since the engine rejects each on the cross-sectional arms.
    // Binance keeps the Binance-native universe (`BTCUSDT`, …) because its
    // loader reads `data/binance/<SYM>USDT/…`; only Yahoo swaps to the
    // Venue::Yahoo crypto-mirror universe + the Yahoo-only cache badge.
    let is_binance = model.lab_state.data_source == LabDataSource::BinanceCache;
    let is_realdata = is_yahoo || is_binance;
    let mut pair_chip_row = Row::new().spacing(space::S);
    let pair_universe: &[(trading_core::Venue, &str)] = if is_yahoo {
        crate::lab::universe::YAHOO_CRYPTO_UNIVERSE
    } else {
        crate::lab::universe::XRP_FIRST_UNIVERSE
    };
    for (v, s) in pair_universe {
        let sym = Symbol::new(*s);
        let is_active = model
            .lab_state
            .pair
            .as_ref()
            .is_some_and(|(pv, ps)| pv == v && ps == &sym);
        pair_chip_row = pair_chip_row.push(pair_chip::view(*v, sym, is_active, false, mode));
    }
    let chip_row = pair_chip_row;

    // ── lab-yahoo-realdata T-C3.4 — Source toggle row ──────────────────
    // Inserted between the pair chip row and the strategy chip row.
    // T-D2 follow-up: append cache-state badge when YahooCache is active.
    let mut source_toggle_row = Row::new()
        .spacing(space::S)
        .push(source_toggle::view(model.lab_state.data_source, mode));
    if is_yahoo {
        // Active ticker probe — Binance symbol → Yahoo ticker conversion
        // mirrors the runner's dispatch boundary (Q6=(a) / ADR-0040 § D7).
        // Falls back to BTC-USD if no pair selected (cold-start) or symbol
        // is unmapped (10-pair table miss).
        let yahoo_ticker = model
            .lab_state
            .pair
            .as_ref()
            .and_then(|(_, sym)| {
                crate::lab::cache_state::binance_to_yahoo_ticker_lookup(sym.0.as_str())
            })
            .unwrap_or("BTC-USD");
        let cache_root = crate::lab::cache_state::default_cache_root();
        let state = crate::lab::cache_state::probe_now(&cache_root, yahoo_ticker);
        source_toggle_row = source_toggle_row.push(cache_state_badge::view(state, mode));
    }
    let source_toggle_row = source_toggle_row.width(Length::Fill);

    // ── Phase A top-bar row 2: strategy chips (T-D-6 / T-D-8) ──────────
    // Collect strategy ids from the strategies panel; fall back to empty
    // at cold start (strategies panel is Loading). No family-registry at
    // Phase A — all strategies default to `Rule` family.
    //
    // lab-yahoo-realdata T-C3.4 / simple-strategies-realdata T-B2: when the
    // data_source is a real-data source (YahooCache OR BinanceCache), only show
    // the 4 single-symbol strategies (v0.sma, v0.5.macd, v0.5.rsi, v0.5.bbands).
    // Cross-sectional strategies (v1.*, v2.*) are hidden because they require
    // the multi-symbol universe and reject both real-data sources at the
    // engine level (RunError::UnsupportedDataSource).
    // (Filter list defined at module level: SINGLE_SYMBOL_STRATEGIES.)
    let strategy_ids: Vec<trading_core::StrategyId> = match &model.strategies {
        PanelState::Ready(rows) => rows
            .iter()
            .filter(|r| {
                if is_realdata {
                    SINGLE_SYMBOL_STRATEGIES
                        .iter()
                        .any(|s| r.id.0.as_str() == *s)
                } else {
                    true
                }
            })
            .map(|r| r.id.clone())
            .collect(),
        _ => Vec::new(),
    };
    // Build a minimal family map: all Rule at Phase A (R4.1 — family pill
    // requires a registry lookup which ships in Phase B). This is the
    // Wave 1 stub; Phase B wires the real family map.
    let families: std::collections::HashMap<trading_core::StrategyId, StrategyFamily> =
        strategy_ids
            .iter()
            .map(|id| (id.clone(), StrategyFamily::default()))
            .collect();
    let strategy_row_chips = strategy_chip::row(
        &strategy_ids,
        &families,
        model.lab_state.strategy.as_ref(),
        model.lab_state.compare_set(),
        mode,
    );

    // lab-polish-round-2 R2 — SMA param editor (fast / slow window length).
    // Visible when the active strategy's run reads the windows (bug-log #276:
    // every alias of the engine's SMA arm, `SmaWindows::read_by`; it was
    // `v0.sma` only, which hid the windows a Compare press on `sma_crossover`
    // or an Inspect on `v0.sma_cross_ls` still ran). Two text inputs dispatch
    // `LabSetSmaFast(s)` / `LabSetSmaSlow(s)`, which commit through
    // `sma_window_after` in state.rs (only an empty field resets to the
    // (20, 50) default hardcoded in sma_composed_run.rs).
    let active_reads_sma_windows = model
        .lab_state
        .strategy
        .as_ref()
        .is_some_and(|s| crate::lab::SmaWindows::read_by(&s.0));
    let strategy_row: iced::Element<'_, _> = if active_reads_sma_windows {
        let fast_input =
            iced::widget::text_input("fast (default 20)", &model.lab_state.sma_fast_input)
                .on_input(Message::LabSetSmaFast)
                .size(text::SMALL)
                .width(Length::Fixed(160.0));
        let slow_input =
            iced::widget::text_input("slow (default 50)", &model.lab_state.sma_slow_input)
                .on_input(Message::LabSetSmaSlow)
                .size(text::SMALL)
                .width(Length::Fixed(160.0));
        Row::new()
            .spacing(space::S)
            .push(strategy_row_chips)
            .push(
                Text::new("SMA")
                    .size(text::MICRO)
                    .color(color::FG_3.current(mode)),
            )
            .push(fast_input)
            .push(
                Text::new("/")
                    .size(text::MICRO)
                    .color(color::FG_3.current(mode)),
            )
            .push(slow_input)
            .width(Length::Fill)
            .into()
    } else {
        strategy_row_chips
    };

    // ── Phase A top-bar row 3: date-range picker (T-D-7 / T-D-8) ───────
    // lab-yahoo-realdata T-C3.4: when the data source is a REAL-data source,
    // append a cadence badge derived from the source's actual bar cadence
    // (simple-strategies-realdata review patch 7 — previously Yahoo-only,
    // leaving Binance's 60×-coarser hourly bars unsignalled next to the 1m
    // synthetic default; SMA 20/50 windows are bar-counts, so the cadence
    // changes their meaning).
    //   - Yahoo: adaptive cadence from the selected range (1m / 1h / 1d).
    //   - Binance: PINNED hourly (Q-tf) — always "1h" regardless of range.
    // bug-log #230: the picker is built once, with the Custom editor's draft, and pushed into
    // either row, so one call site wires the draft for both.
    let picker = date_range::view(
        &model.lab_state.range,
        model.lab_state.custom_draft.as_ref(),
        None, // narrowed_from badge is M2 (equity_loader)
        mode,
    );
    let range_row = if is_realdata {
        let cadence = if is_binance {
            cadence_badge::CadenceLabel::Hours1
        } else {
            // Derive cadence from the current (committed) date range for the badge, as the
            // tuple does; the clock is read here and passed in (bug-log #230).
            let now_ms = time::OffsetDateTime::now_utc().unix_timestamp() * 1_000;
            let (start_ms, end_ms) = derive_range_ms_for_badge(&model.lab_state.range, now_ms);
            cadence_badge::CadenceLabel::derive_from_range(start_ms, end_ms)
        };
        Row::new()
            .spacing(space::S)
            .push(picker)
            .push(cadence_badge::view(cadence, mode))
            .width(Length::Fill)
    } else {
        Row::new()
            .spacing(space::S)
            .push(picker)
            .width(Length::Fill)
    };
    // Keep `range_picker` for the column push below.
    let range_picker = range_row;

    // ── Phase A top-bar row 4: Run button (T-D-14b) + delta badge (T-D-N13) ─
    // F10 (lab-end-to-end-v2 Wave D-1.1): use the selection-gated variant so
    // the button is Disabled until BOTH pair AND strategy are selected.
    tracing::trace!(
        target: "lab.view",
        strategy = ?model.lab_state.strategy,
        pair = ?model.lab_state.pair,
        last_run_on_screen = model.lab_state.last_run_on_screen().is_some(),
        "lab::view selection gate"
    );
    // F10's selection gate, Bug #54's Failed / Completed and bug-log #215's Cancelled, each keyed
    // to the tuple the last run was requested for (bug-log #274): one definition, `run_state`.
    let run_state = run_state(model);
    // T-D-N13: show delta badge when both last + prev reports are present
    // and share the same selection (strategy, pair, range, source; bug-log
    // `#276`: whatever SMA windows each ran, so an SMA A/B is a pair), and the
    // last is the run on screen (bug-log `#246`).
    let delta_badge = if let (Some(last), Some(prev)) = (
        model.lab_state.last_run_on_screen(),
        model.lab_state.prev_run_report.as_ref(),
    ) {
        if last.tuple.same_selection(&prev.tuple) {
            Some(crate::widgets::run_delta_badge::view(last, prev, mode))
        } else {
            None
        }
    } else {
        None
    };
    // T-D3.4 (lab-end-to-end-v2 R6.3) — Stop button rendered when Running.
    // Dispatches `Message::LabRunStopRequested` which the binary-side wrapper
    // in `cockpit_live.rs` handles by dropping `lab_state.run_cancel`.
    let mut run_button_row = Row::new()
        .spacing(crate::theme::space::M)
        .push(run_button::view(&run_state, model.lab_run_inflight, mode));

    // advisor-param-tuning (ADR-0069) — the Lab entry point into the Tune editor.
    // The Lab is the natural home for SMA fast/slow A/B (it already exposes the
    // sma_fast/slow inputs), so a quiet GHOST "Tune…" button opens the gate-tied
    // sweep for the SMA family on the Lab's current coin (falling back to the
    // bake-off default). Hidden while a Lab run is in flight to avoid a busy row.
    if !model.lab_run_inflight {
        run_button_row = run_button_row.push(tune_entry_button(model, mode));
    }

    // Stop button — rendered when Running.
    if model.lab_run_inflight {
        use iced::widget::button;
        let stop_btn = button(
            Text::new(crate::strings::LAB_STOP_BUTTON)
                .size(text::SMALL)
                .color(color::FG_1.current(mode)),
        )
        .padding([crate::theme::space::S as u16, crate::theme::space::L as u16])
        .style(move |_t: &iced::Theme, _s| button::Style {
            background: Some(color::PANEL.current(mode).into()),
            border: iced::Border {
                color: color::BORDER_1.current(mode),
                width: 1.0,
                radius: crate::theme::radius::R4.into(),
            },
            text_color: color::FG_1.current(mode),
            ..Default::default()
        })
        .on_press(Message::LabRunStopRequested);
        run_button_row = run_button_row.push(stop_btn);

        // T-D4.7 (lab-end-to-end-v2 R9.4) — Progress bar + spinner
        // next to the Stop button. Spinner stays per Q5=(a).
        run_button_row = run_button_row.push(throttled_spinner::view(mode));

        #[allow(clippy::cast_precision_loss)]
        let progress_pct = model
            .lab_state
            .run_progress
            .as_ref()
            .filter(|p| p.total_bars > 0)
            .map(|p| {
                let ratio = p.current_bar as f32 / p.total_bars as f32;
                ratio.clamp(0.0, 1.0)
            });
        #[allow(clippy::cast_precision_loss)]
        let label = model.lab_state.run_progress.as_ref().map(|p| {
            format!(
                "{} / {} bars · {:.1}s",
                p.current_bar,
                p.total_bars,
                p.elapsed_ms as f32 / 1000.0
            )
        });
        run_button_row =
            run_button_row.push(progress_bar::view(progress_pct, label.as_deref(), mode));
    }

    if let Some(badge) = delta_badge {
        run_button_row = run_button_row.push(badge);
    }
    // Bug #54 — surface the engine error message next to the Run button
    // when the last run failed. Without this, errors like "load momentum
    // config" or "YahooCache cache miss" disappear silently and the
    // operator sees "nothing happens" after clicking Run.
    if let Some(err) = model.lab_state.last_run_error_on_screen() {
        let error_text = Text::new(format!("⚠ {err}"))
            .size(text::SMALL)
            .color(color::DOWN_500.current(mode));
        run_button_row = run_button_row.push(error_text);
    }
    // lab-yahoo-empty-range-ux v0.1.0 — D-ER-3 (M-DEV.10 / Q3=(a)):
    // No-data NOTICE rendered in a neutral/muted style. Sibling to the red
    // error branch above (R-NR.2 — the error branch is BYTE-IDENTICAL).
    // Uses FG_2 (muted neutral, existing Lumen token — R-NR.4 / M-DEV.20).
    // `run_state`'s `last_run_ok` treats this as a clean terminal
    // (notice ⇒ last_run_error.is_none() ⇒ Run button NOT Failed, R3).
    if let Some(notice) = model.lab_state.last_run_notice_on_screen() {
        let notice_text = Text::new(format!("Note: {notice}"))
            .size(text::SMALL)
            .color(color::FG_2.current(mode));
        run_button_row = run_button_row.push(notice_text);
    }
    let run_button_row = run_button_row.width(Length::Fill);

    // Compute the per-active-symbol slices once.
    // D-2.5 (cross-sectional per-pair exposure, v0.2.0): when a cross-
    // sectional strategy runs, the merged_bars + all_fills are interleaved
    // across the top-N universe. Filter to the operator's active symbol so
    // the chart shows ONLY that symbol's bars + buy/sell triangles. For
    // single-symbol scenarios this filter is a no-op (all bars/fills share
    // one symbol). For cross-sectional this is the operator-visible win.
    let active_symbol_ref = active.as_ref().map(|(_, s)| s.clone());
    // bug-log #275 (ADR-0055 D10.9): a Lab run's fills are drawn only with its result.
    let all_markers: Vec<FillView> = model.chart_markers_on_screen().to_vec();
    let active_markers: Vec<FillView> = if let Some(sym) = active_symbol_ref.as_ref() {
        all_markers
            .into_iter()
            .filter(|f| &f.symbol == sym)
            .collect()
    } else {
        all_markers
    };
    // bug-log #351 (ADR-0055 D10.12): the live strategy's signals are drawn only while no
    // run's result is on screen; a run carries none of its own.
    let active_signals = model.chart_signals_on_screen().to_vec();
    // bug-log #352 (ADR-0055 D10.13): the paper loop's open position is drawn only while no
    // run's result is on screen; a run carries no position row of its own.
    let active_position = position_tile(model, active.as_ref().map(|(_, sym)| sym));
    // Prefer the last run's bars, while its tuple is on screen (bug-log `#246`), so fill
    // triangle markers anchor correctly even when the live chart_buffer is empty
    // (e.g. Yahoo or synthetic-2023 runs whose timestamps don't overlap with
    // the current live-feed window). Fall back to chart_buffer for live-mode
    // streams that arrive before any Lab run has completed.
    let bars: Vec<trading_core::Bar> = {
        let raw_bars: Vec<trading_core::Bar> =
            if let Some(mirror) = model.lab_state.last_run_on_screen() {
                if mirror.bars.is_empty() {
                    active
                        .as_ref()
                        .map(|(v, s)| model.chart_buffer.bars(*v, s).cloned().collect::<Vec<_>>())
                        .unwrap_or_default()
                } else {
                    mirror.bars.as_ref().clone()
                }
            } else {
                active
                    .as_ref()
                    .map(|(v, s)| model.chart_buffer.bars(*v, s).cloned().collect::<Vec<_>>())
                    .unwrap_or_default()
            };
        // D-2.5 — filter to the active symbol so cross-sectional runs (which
        // surface merged top-N interleaved bars) show only the operator's
        // selected pair. Single-symbol scenarios are no-ops. If filtering
        // would empty the chart (e.g. cross-sectional with the user's pair
        // not in the universe) fall back to all bars rather than show
        // nothing — that way the operator at least sees portfolio context.
        if let Some(sym) = active_symbol_ref.as_ref() {
            let filtered: Vec<_> = raw_bars
                .iter()
                .filter(|b| &b.symbol == sym)
                .cloned()
                .collect();
            if filtered.is_empty() {
                raw_bars
            } else {
                filtered
            }
        } else {
            raw_bars
        }
    };
    let bins = compute_volume_bins(&active_markers, &bars);

    // Status strip — three-tile cumulative volume + open-position mirror.
    let totals = compute_window_volume(&active_markers);
    let status_strip = Row::new()
        .spacing(space::M)
        .push(volume_tile(&totals, mode))
        .push(position_mirror(&active_position, mode))
        .width(Length::Fill);

    // Lab single-run KPI strip (lab-end-to-end-v2 Wave D-1.1 F8).
    // Renders absolute KPIs from the most-recent completed run.
    // When there is no last run on screen (no run yet, or one of another tuple, bug-log
    // `#246`), renders placeholder em-dashes so the visual structure is stable.
    let lab_kpi_strip =
        kpi_strip::view_for_lab(model.lab_state.last_run_on_screen().map(|m| &m.kpis), mode);

    // Chart canvas — full width, fills remaining vertical space.
    // T-D-N11: route equity overlay from in-memory last_run_report first,
    // then fall through to EquityCache (Phase A behaviour). Uses interior
    // mutability (RefCell) so `view` can stay `&Cockpit` (immutable).
    // F9 tracing (lab-end-to-end-v2 Wave D-1.1): trace! level so these only
    // appear when RUST_LOG=trace — kept opt-in per the brief.
    // bug-log #246 (ADR-0055 D10.3): the tuple on screen has one definition,
    // `LabState::tuple`, which the last run's gate reads too.
    let equity_overlay = if let Some(current_tuple) = model.lab_state.tuple() {
        // lab-run-save-compare T4 / R4 / Q4 — read the two-root union
        // (`lab-runs/` FIRST, then `evidence/`) so a persisted Lab run repaints the
        // curve from disk on the next boot / tuple-select (the cold path), not
        // only from the in-memory `last_run_report` mirror. The roots were
        // resolved once, into `Cockpit::lab_report_roots` (bug-log #208).
        let roots = &model.lab_report_roots;
        let mut cache = model.equity_cache.borrow_mut();
        let overlay = route_equity_overlay(&model.lab_state, &mut cache, &current_tuple, roots);
        tracing::trace!(
            target: "lab.equity_overlay",
            strategy = %current_tuple.strategy,
            symbol = %current_tuple.symbol,
            overlay_present = overlay.is_some(),
            samples_count = overlay.as_ref().map_or(0, |o| o.samples.len()),
            bars_in_chart = bars.len(),
            "lab::view equity overlay route result"
        );
        overlay
    } else {
        tracing::trace!(
            target: "lab.equity_overlay",
            "lab::view equity overlay skipped: strategy or pair is None"
        );
        None
    };
    // lab-buy-sell-overlay-align — the chart reserves a WIDE right gutter for
    // the equity Y-axis only when its equity axis paints: at least two of the
    // overlay's samples inside the bar window (`chart::equity_axis_shown`, the
    // gate the chart itself paints with; `compare` is always empty here). An
    // overlay whose samples all miss the bars — a committed start/end-only
    // report's ordinal `0`/`1` timestamps, a persisted run from another
    // period — leaves the chart full width (bug-log #207), and so does one
    // with a single in-window sample, such as an hourly run over the seeded
    // one-minute-bar hour (bug-log #211). The volume histogram below must mirror
    // that choice so its plot area stays horizontally aligned with the
    // chart's — i.e. each per-bar volume bar sits directly beneath its
    // buy/sell triangle. It asks the helper with exactly what the chart is
    // given: with no `active` pair the chart gets no bars and no overlay
    // (below), so no gutter. Captured here BEFORE `bars` and `equity_overlay`
    // are moved into `chart::view`.
    let chart_has_equity_axis =
        active.is_some() && chart::equity_axis_shown(&bars, equity_overlay.as_ref(), &[]);
    // Bug #54 diagnostic — log what the chart actually receives. If the
    // operator reports "no triangles" or "empty chart" we want immediate
    // visibility into bars/markers/overlay counts without a debugger.
    // Info-level so a default RUST_LOG surfaces it. `equity_overlay_drawn`
    // separates "an overlay resolved" from "it draws over these bars"
    // (bug-log #207).
    tracing::info!(
        target: "lab.chart",
        active_pair = ?active.as_ref().map(|(_, s)| s.0.as_str()),
        bars_count = bars.len(),
        markers_count = active_markers.len(),
        signals_count = active_signals.len(),
        equity_overlay_present = equity_overlay.is_some(),
        equity_overlay_drawn = chart_has_equity_axis,
        first_bar_ts = bars.first().map(|b| b.open_ts.unix_millis()),
        last_bar_ts = bars.last().map(|b| b.close_ts.unix_millis()),
        first_marker_ts = active_markers.first().map(|m| m.venue_ts.unix_millis()),
        last_run_on_screen = model.lab_state.last_run_on_screen().is_some(),
        "lab::view chart inputs"
    );
    let chart_body = if let Some((_, _)) = active {
        chart::view(
            bars,
            active_markers,
            active_signals,
            model.chart_tooltip.clone(),
            equity_overlay,
            vec![], // compare curves — Phase B
            mode,
        )
    } else {
        chart::view(Vec::new(), Vec::new(), Vec::new(), None, None, vec![], mode)
    };

    // Histogram below the chart — fixed 80 px tall.
    let histogram_label = Text::new(CHART_VOLUME_HISTOGRAM_LABEL)
        .size(text::MICRO)
        .color(color::FG_3.current(mode));
    let histogram_canvas = Container::new(volume_histogram::view_aligned(
        bins,
        chart_has_equity_axis,
        mode,
    ))
    .width(Length::Fill)
    .height(Length::Fixed(HISTOGRAM_HEIGHT_PX));
    let histogram = Column::new()
        .spacing(space::XXS)
        .push(histogram_label)
        .push(histogram_canvas);

    // lab-polish-round-2 R1 — Position-curve strip between chart and histogram.
    // Shows the operator-selected pair's base-asset position quantity over time
    // as a stepped polyline. Filtered to the active symbol (D-2.5 pattern) by
    // runner.rs before building RunSummary → RunReportMirror.
    let position_curve_points: Vec<(i64, Decimal)> = model
        .lab_state
        .last_run_on_screen()
        .map(|m| m.position_curve.as_ref().clone())
        .unwrap_or_default();
    let position_curve_label = Text::new(LAB_POSITION_CURVE_LABEL)
        .size(text::MICRO)
        .color(color::FG_3.current(mode));
    let position_curve_canvas = Container::new(position_curve::view(position_curve_points, mode))
        .width(Length::Fill)
        .height(Length::Fixed(POSITION_CURVE_HEIGHT_PX));
    let position_curve_strip = Column::new()
        .spacing(space::XXS)
        .push(position_curve_label)
        .push(position_curve_canvas);

    Column::new()
        .padding(space::L as u16)
        .spacing(space::M)
        // lab-yahoo-realdata v0.1.2 T-DU4 — Lab toolbar row (Q2 lock).
        // FIRST child; right-aligned aggregate cache-state summary badge.
        .push(cache_summary_toolbar_row)
        .push(chip_row)
        .push(source_toggle_row)
        .push(strategy_row)
        .push(range_picker)
        .push(run_button_row)
        .push(status_strip)
        // F8 (lab-end-to-end-v2 Wave D-1.1) — Lab single-run KPI strip.
        // Inserted between the status strip and the chart so the operator
        // sees absolute run KPIs without needing to click a second run
        // (that would show zero deltas in the run-delta-badge).
        .push(lab_kpi_strip)
        // T2032 — defensive `.width(Length::Fill)` on the chart-body
        // container.
        //
        // **Corrected rationale (M6.2 fixup, 2026-05-11).**  The M6.2
        // ship comment here claimed `Container::new(content)` defaults
        // its width to `Length::Shrink`, collapsing the `Fill`-width
        // canvas child to zero.  Reading the iced 0.14 source shows
        // that diagnosis was wrong: `Container::new(content)` calls
        // `content.size_hint()` and applies `Length::fluid()` (see
        // [iced 0.14 container.rs:94-108](https://github.com/iced-rs/iced/blob/0.14.0/widget/src/container.rs#L94-L108)),
        // which preserves `Fill` from `Fill` children and only
        // collapses `Shrink` / `Fixed` children to `Shrink`.  So a
        // bare `Container::new(chart_body)` wrapping a Fill-width
        // canvas *should* already propagate `Fill`.  The actual
        // Shrink-default trap lives in `Row::new()` and
        // `Column::new()` ([row.rs:80-81](https://github.com/iced-rs/iced/blob/0.14.0/widget/src/row.rs#L80-L81),
        // [column.rs:83-84](https://github.com/iced-rs/iced/blob/0.14.0/widget/src/column.rs#L83-L84))
        // — those default to `Length::Shrink` on both axes and would
        // collapse Fill children to zero.  The original M6.2 fix
        // probably worked via a different mechanism (cache
        // invalidation from re-typing the container, or simply the
        // forced relayout pass triggered by editing this code path) —
        // not via the Shrink-default story the in-source comment told.
        //
        // We keep the explicit `.width(Length::Fill).height(Length::Fill)`
        // here as **defensive intent**: it documents that the
        // chart-body container must own its full allocation on both
        // axes, and survives future refactors that might wrap this
        // node in a `Row::new()` / `Column::new()` (Shrink-default)
        // or swap the child for a `Shrink`-defaulting widget.  The
        // unit test `chart_canvas_height_grows_with_body_height`
        // remains the load-bearing regression guard for the budget
        // arithmetic; this `.width(Length::Fill)` is belt-and-braces.
        .push(
            Container::new(chart_body)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        // lab-polish-round-2 R1 — position-curve strip above histogram.
        .push(position_curve_strip)
        .push(histogram)
        // cockpit-training-control T-D-N3 — Training panel (collapsed by
        // default per R1.2 / Q4). Always rendered; collapsed = header-chip
        // only (~32 px); expanded = header chip + log + status strip (~240 px).
        .push(training_panel(model, mode))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

// ── advisor-param-tuning (ADR-0069) — the Lab entry point into the Tune editor ─

/// A quiet GHOST "Tune…" button on the Lab run row that opens the gate-tied
/// hyperparameter sweep editor for the SMA family on the Lab's current coin.
///
/// The Lab is the natural home for SMA fast/slow A/B (it already exposes the
/// `sma_fast`/`sma_slow` inputs), so the Tune editor — which sweeps that exact
/// grid — is one drill-down away. Dispatches `Message::OpenTuneEditor` preseeded
/// with the family + the Lab's coin (the pair's `Symbol`, falling back to the
/// bake-off default coin when no pair is selected) + the `H1_2024` lookback (the
/// corpus-covered default the Tune state cold-starts with). A `GHOST`-style
/// secondary affordance (soft `PANEL` fill + `BORDER_1`, an `FG_2` label) so it
/// reads as optional next to the primary Run button — and so it never leaks
/// `ACCENT` into the Lab's pixel guards.
// The `space::* as u16` padding cast is bounded + safe (the same per-`view`
// allow-pattern at line 172; this helper is a separate fn so it needs its own).
#[allow(clippy::cast_possible_truncation)]
fn tune_entry_button(model: &Cockpit, mode: ThemeMode) -> crate::Element<'static> {
    use iced::widget::button;
    // The Lab's coin (the pair's Symbol), or the bake-off default when none.
    let coin = model.lab_state.pair.as_ref().map_or_else(
        || Symbol::new(crate::leaderboard::runner::DEFAULT_BAKEOFF_COIN),
        |(_, sym)| sym.clone(),
    );
    button(
        Text::new(crate::strings::TUNE_OPEN_AFFORDANCE)
            .size(text::SMALL)
            .color(color::FG_2.current(mode)),
    )
    .padding([crate::theme::space::S as u16, crate::theme::space::L as u16])
    .style(move |_t: &iced::Theme, _s| button::Style {
        background: Some(color::PANEL.current(mode).into()),
        border: iced::Border {
            color: color::BORDER_1.current(mode),
            width: 1.0,
            radius: crate::theme::radius::R4.into(),
        },
        text_color: color::FG_2.current(mode),
        ..Default::default()
    })
    .on_press(Message::OpenTuneEditor {
        family: crate::tune::TuneFamily::Sma,
        coin,
        lookback: crate::leaderboard::LeaderboardLookback::H1_2024,
    })
    .into()
}

// ── lab-yahoo-realdata T-C3.4 — cadence badge helper ────────────────────────

/// Derive `(start_ms, end_ms)` UTC epoch-millis from a `DateRange` for the
/// cadence badge. Uses fixed calendar boundaries for `H1_2024`/`H2_2024`;
/// uses `now_ms` (the caller's wall-clock read, bug-log `#230`) for rolling
/// presets (`Last30d`/`Last90d`) and for a Custom bound that does not parse.
/// A Custom bound is read by the run's own parse, `lab::runner::custom_bound_ms`.
///
/// This is view-layer only — does not affect the engine or anchors.
fn derive_range_ms_for_badge(range: &crate::lab::state::DateRange, now_ms: i64) -> (i64, i64) {
    use crate::lab::state::{DateRange, Preset};
    const MS_PER_DAY: i64 = 86_400_000;
    match range {
        DateRange::Preset(Preset::Last30d) => (now_ms - 30 * MS_PER_DAY, now_ms),
        DateRange::Preset(Preset::Last90d) => (now_ms - 90 * MS_PER_DAY, now_ms),
        DateRange::Preset(Preset::H1_2024) => (1_704_067_200_000, 1_719_792_000_000),
        DateRange::Preset(Preset::H2_2024) => (1_719_792_000_000, 1_735_689_600_000),
        DateRange::Custom { start_raw, end_raw } => {
            // bug-log #230: the run's own bound parse; each bound still falls back on its own.
            let fallback = now_ms - 90 * MS_PER_DAY;
            let start_ms = crate::lab::runner::custom_bound_ms(start_raw).unwrap_or(fallback);
            let end_ms = crate::lab::runner::custom_bound_ms(end_raw).unwrap_or(fallback);
            (start_ms, end_ms)
        }
    }
}

// ── Training panel (cockpit-training-control T-D-N3) ─────────────────────────

/// Render the Training panel.
///
/// Collapsed (default): a single header chip "Train ▶" dispatching
/// `Message::TrainingPanelToggled`. Height ≈ 32 px.
///
/// Expanded: header chip + status strip + log + buttons.
/// Height ≈ 240 px (fixed by `TRAINING_PANEL_EXPANDED_HEIGHT_PX`).
///
/// Buttons (R3.4):
/// - **Train** — primary; disabled when `training_inflight.is_some()`.
/// - **Cancel** — visible only when in-flight.
/// - **Clear log** — always visible when expanded.
///
/// Status strip (R3.5, Tier 1; bug-log `#285`):
/// [`LabState::training_status`](crate::lab::state::LabState::training_status): "Training…"
/// while a run is held, else how the last run ended ("Done", "Failed: <reason>",
/// "Cancelled"), else "Idle".
#[must_use]
#[allow(clippy::too_many_lines)]
fn training_panel(model: &Cockpit, mode: ThemeMode) -> crate::Element<'_> {
    use crate::strings;
    use crate::widgets::training_log;

    let collapsed = model.lab_state.training_panel_collapsed;
    let inflight = model.lab_state.training_inflight.is_some();

    let accent = color::ACCENT.current(mode);
    let fg1 = color::FG_1.current(mode);
    let fg3 = color::FG_3.current(mode);

    // Header chip: shows "Train ▼" (expanded) or "Train ▶" (collapsed).
    let arrow = if collapsed { " ▶" } else { " ▼" };
    let header_label = format!("{}{arrow}", strings::TRAINING_PANEL_HEADER);
    let header_chip =
        iced::widget::button(iced::widget::text(header_label).size(12).style(move |_| {
            iced::widget::text::Style {
                color: Some(accent),
            }
        }))
        .on_press(Message::TrainingPanelToggled)
        .padding([4, 10])
        .style(move |_theme, _status| iced::widget::button::Style {
            background: Some(iced::Background::Color(color::PANEL.current(mode))),
            border: iced::Border {
                color: color::BORDER_1.current(mode),
                width: 1.0,
                radius: 4.0.into(),
            },
            text_color: accent,
            ..Default::default()
        });

    if collapsed {
        // Collapsed: just the header chip.
        iced::widget::row![header_chip]
            .width(Length::Fill)
            .height(Length::Fixed(TRAINING_PANEL_COLLAPSED_HEIGHT_PX))
            .into()
    } else {
        // Status strip (R3.5 Tier 1, bug-log #285): "Training…" while a run is held, else the
        // last run's end ("Done", "Failed: <reason>", "Cancelled"), else "Idle".
        let status = model.lab_state.training_status();
        let status_color = match status {
            TrainingStatus::Running => accent,
            TrainingStatus::Failed(_) => color::DOWN_500.current(mode),
            TrainingStatus::Done => color::FG_2.current(mode),
            TrainingStatus::Idle | TrainingStatus::Cancelled => fg3,
        };

        let status_strip =
            iced::widget::text(status.text())
                .size(11)
                .style(move |_| iced::widget::text::Style {
                    color: Some(status_color),
                });

        // Buttons row.
        let train_btn = {
            let mut b = iced::widget::button(
                iced::widget::text(strings::TRAINING_BUTTON_TRAIN)
                    .size(12)
                    .style(move |_| iced::widget::text::Style { color: Some(fg1) }),
            )
            .padding([4, 12])
            .style(move |_theme, _status| iced::widget::button::Style {
                background: Some(iced::Background::Color(color::ACCENT.current(mode))),
                border: iced::Border::default(),
                text_color: color::FG_ON_ACCENT.current(mode),
                ..Default::default()
            });
            if !inflight {
                b = b.on_press(Message::TrainingPressed);
            }
            b
        };

        let clear_btn = iced::widget::button(
            iced::widget::text(strings::TRAINING_BUTTON_CLEAR_LOG)
                .size(12)
                .style(move |_| iced::widget::text::Style { color: Some(fg3) }),
        )
        .on_press(Message::TrainingClearLog)
        .padding([4, 10])
        .style(move |_theme, _status| iced::widget::button::Style {
            background: Some(iced::Background::Color(color::PANEL.current(mode))),
            border: iced::Border {
                color: color::BORDER_1.current(mode),
                width: 1.0,
                radius: 4.0.into(),
            },
            text_color: fg3,
            ..Default::default()
        });

        let mut btn_row = iced::widget::row![train_btn, clear_btn].spacing(space::XS);

        if inflight {
            let cancel_btn = iced::widget::button(
                iced::widget::text(strings::TRAINING_BUTTON_CANCEL)
                    .size(12)
                    .style(move |_| iced::widget::text::Style {
                        color: Some(color::DOWN_400.current(mode)),
                    }),
            )
            .on_press(Message::TrainingCancelPressed)
            .padding([4, 10])
            .style(move |_theme, _status| iced::widget::button::Style {
                background: Some(iced::Background::Color(color::PANEL.current(mode))),
                border: iced::Border {
                    color: color::DOWN_400.current(mode),
                    width: 1.0,
                    radius: 4.0.into(),
                },
                text_color: color::DOWN_400.current(mode),
                ..Default::default()
            });
            btn_row = btn_row.push(cancel_btn);
        }

        // Log widget.
        let log = training_log::view(
            &model.lab_state.training_log,
            model.lab_state.training_log_anchored,
            mode,
        );

        iced::widget::column![header_chip, status_strip, btn_row, log,]
            .spacing(space::XS)
            .width(Length::Fill)
            .height(Length::Fixed(TRAINING_PANEL_EXPANDED_HEIGHT_PX))
            .into()
    }
}

// ── Tile + mirror widget helpers (T2022, T2024) ─────────────────────────────

/// Cumulative-window-volume summary: derived from the markers the Lab
/// draws (`Cockpit::chart_markers_on_screen`, coin-filtered) at compose
/// time. Pure function for testability.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WindowVolumeTotals {
    pub buys_usdt: Decimal,
    pub sells_usdt: Decimal,
    pub net_usdt: Decimal,
    pub buy_count: usize,
    pub sell_count: usize,
}

/// T2022 (V6) — cumulative buys/sells/net in USDT for the visible marker
/// window. Pure function, deterministic by construction (Decimal
/// arithmetic, no floats).
#[must_use]
pub fn compute_window_volume(markers: &[FillView]) -> WindowVolumeTotals {
    let mut totals = WindowVolumeTotals::default();
    for f in markers {
        let notional = f.price.get().saturating_mul(f.qty.get());
        match f.side {
            Side::Buy => {
                totals.buys_usdt += notional;
                totals.buy_count += 1;
            }
            Side::Sell => {
                totals.sells_usdt += notional;
                totals.sell_count += 1;
            }
        }
    }
    totals.net_usdt = totals.buys_usdt - totals.sells_usdt;
    totals
}

/// T2024 — filter `model.positions` to the active symbol, returning the
/// first matching `PositionView` (positions are unique per symbol per
/// venue, so at most one match). `None` when no position exists.
#[must_use]
pub fn position_for_symbol(model: &Cockpit, symbol: &Symbol) -> Option<PositionView> {
    if let PanelState::Ready(positions) = &model.positions {
        positions
            .iter()
            .find(|p| &p.symbol == symbol && !p.base_qty.is_zero())
            .cloned()
    } else {
        None
    }
}

/// What the Lab's "Open position" tile draws (bug-log `#352`, ADR-0055 D10.13).
#[derive(Debug, Clone)]
pub enum PositionTile {
    /// A run's result is on screen: `KPI_DASH_PLACEHOLDER`, the Lab's marked-absent em-dash.
    /// A Lab run carries no position row of its own (its `RunReportMirror` holds a size
    /// series, drawn as the position strip, but no entry price, mark or P&L), and the
    /// paper loop's position is not the run's.
    RunResult,
    /// No run's result on screen: the paper loop's open position on the chart's coin
    /// ([`position_for_symbol`]), or none (`CHART_POSITION_MIRROR_NONE`).
    Paper(Option<PositionView>),
}

/// The Lab's "Open position" tile (bug-log `#352`, ADR-0055 D10.13), gated by the result on
/// screen (`LabState::last_run_on_screen`) as the fills (D10.11) and the signals (D10.12) are:
/// [`PositionTile::RunResult`] while there is one, whatever `model.positions` holds; with
/// none, the paper loop's position on `coin`, the chart's ([`chart_pair`]). It writes
/// nothing, so the paper loop's position is drawn again when the result goes (a tuple writer
/// drops it) or while an SMA edit hides it (D10.10), and the Live screen keeps it. A first run
/// in flight, failed, stopped or with no data has no result on screen; a re-run keeps the
/// earlier one. [`view`] draws it.
#[must_use]
pub fn position_tile(model: &Cockpit, coin: Option<&Symbol>) -> PositionTile {
    if model.lab_state.last_run_on_screen().is_some() {
        return PositionTile::RunResult;
    }
    PositionTile::Paper(coin.and_then(|sym| position_for_symbol(model, sym)))
}

/// T2023 — aggregate the drawn markers into one `VolumeBin` per `Bar`. Each
/// bin sums the fills whose `venue_ts` falls inside the bar's
/// `[open_ts, close_ts]` window. Bars with zero fills become
/// `VolumeBin::default()` (R7.6 — empty bins still render as a slot so
/// the time axis stays continuous).
#[must_use]
pub fn compute_volume_bins(markers: &[FillView], bars: &[trading_core::Bar]) -> Vec<VolumeBin> {
    if bars.is_empty() {
        return Vec::new();
    }
    let mut bins: Vec<VolumeBin> = vec![VolumeBin::default(); bars.len()];
    for fill in markers {
        let ts = fill.venue_ts.unix_millis();
        // Linear scan — N <= 60 bars × <= ~50 markers = 3 000 ops per
        // repaint. Acceptable; bsearch is overkill at this scale.
        for (i, bar) in bars.iter().enumerate() {
            let open_ms = bar.open_ts.unix_millis();
            let close_ms = bar.close_ts.unix_millis();
            if ts >= open_ms && ts <= close_ms {
                let notional = fill.price.get().saturating_mul(fill.qty.get());
                match fill.side {
                    Side::Buy => bins[i].buys_usdt += notional,
                    Side::Sell => bins[i].sells_usdt += notional,
                }
                break;
            }
        }
    }
    bins
}

/// Three-cell card: Buys / Sells / Net. Sibling shape of `widgets::kpi_strip`
/// `card()` — labels in `MICRO/FG_3`, values in `H2` with sentiment colour.
fn volume_tile<'a>(totals: &WindowVolumeTotals, mode: ThemeMode) -> crate::Element<'a> {
    let buys_value = format!(
        "{}  ({} {})",
        fmt_usdt_signed(totals.buys_usdt),
        totals.buy_count,
        CHART_VOLUME_TILE_TRADES_SUFFIX
    );
    let sells_value = format!(
        "{}  ({} {})",
        fmt_usdt_signed(-totals.sells_usdt),
        totals.sell_count,
        CHART_VOLUME_TILE_TRADES_SUFFIX
    );
    let net_value = fmt_usdt_signed(totals.net_usdt);

    let buys_cell = number_card(
        CHART_VOLUME_TILE_BUYS_LABEL,
        buys_value,
        color::UP_500.current(mode),
        mode,
    );
    let sells_cell = number_card(
        CHART_VOLUME_TILE_SELLS_LABEL,
        sells_value,
        color::DOWN_500.current(mode),
        mode,
    );
    let net_cell = number_card(
        CHART_VOLUME_TILE_NET_LABEL,
        net_value,
        color_for_delta(totals.net_usdt),
        mode,
    );

    #[allow(clippy::cast_precision_loss)]
    // space::M = 12, which is exactly representable as f32
    let padding_m = space::M as f32;
    Container::new(
        Row::new()
            .spacing(space::M)
            .push(buys_cell)
            .push(sells_cell)
            .push(net_cell),
    )
    .padding(padding_m)
    .width(Length::FillPortion(2))
    .style(move |_t: &iced::Theme| container::Style {
        background: Some(color::PANEL.current(mode).into()),
        border: Border {
            color: color::BORDER_1.current(mode),
            width: 1.0,
            radius: radius::R4.into(),
        },
        ..Default::default()
    })
    .into()
}

fn number_card(
    label: &str,
    value: String,
    value_color: iced::Color,
    mode: ThemeMode,
) -> crate::Element<'_> {
    let lbl = Text::new(label)
        .size(text::SMALL)
        .color(color::FG_3.current(mode));
    let val = Text::new(value).size(text::H2).color(value_color);
    Column::new().spacing(space::XS).push(lbl).push(val).into()
}

/// T2024 — open-position mirror filtered to the active symbol. Renders one
/// row with the same column shape as `widgets::positions` so the operator
/// reads the same visual contract regardless of where the position
/// appears. Beside a run's result it draws `KPI_DASH_PLACEHOLDER`, the Lab's
/// marked-absent em-dash ([`PositionTile::RunResult`], bug-log `#352`).
fn position_mirror<'a>(tile: &PositionTile, mode: ThemeMode) -> crate::Element<'a> {
    let label = Text::new(CHART_POSITION_MIRROR_LABEL)
        .size(text::SMALL)
        .color(color::FG_3.current(mode));

    let body: crate::Element<'a> = match tile {
        PositionTile::Paper(Some(pos)) => {
            let pnl_color = color_for_delta(pos.pnl.amount());
            let pnl_pct_color = color_for_delta(pos.pnl_pct);
            Row::new()
                .spacing(space::M)
                .push(
                    Text::new(pos.symbol.0.to_string())
                        .size(text::BODY)
                        .color(color::FG_1.current(mode)),
                )
                .push(
                    Text::new(fmt_qty(pos.base_qty))
                        .size(text::BODY)
                        .color(color::FG_1.current(mode)),
                )
                .push(
                    Text::new(fmt_price(pos.cost_basis.amount()))
                        .size(text::BODY)
                        .color(color::FG_2.current(mode)),
                )
                .push(
                    Text::new(fmt_price(pos.last_mark.get()))
                        .size(text::BODY)
                        .color(color::FG_2.current(mode)),
                )
                .push(
                    Text::new(fmt_usdt_signed(pos.pnl.amount()))
                        .size(text::BODY)
                        .color(pnl_color),
                )
                .push(
                    Text::new(fmt_pct(pos.pnl_pct))
                        .size(text::BODY)
                        .color(pnl_pct_color),
                )
                .into()
        }
        PositionTile::Paper(None) => Text::new(CHART_POSITION_MIRROR_NONE)
            .size(text::BODY)
            .color(color::FG_3.current(mode))
            .into(),
        PositionTile::RunResult => Text::new(KPI_DASH_PLACEHOLDER)
            .size(text::BODY)
            .color(color::FG_3.current(mode))
            .into(),
    };

    #[allow(clippy::cast_precision_loss)]
    // space::M = 12, exactly representable as f32
    let padding_m2 = space::M as f32;
    Container::new(Column::new().spacing(space::XS).push(label).push(body))
        .padding(padding_m2)
        .width(Length::FillPortion(3))
        .style(move |_t: &iced::Theme| container::Style {
            background: Some(color::PANEL.current(mode).into()),
            border: Border {
                color: color::BORDER_1.current(mode),
                width: 1.0,
                radius: radius::R4.into(),
            },
            ..Default::default()
        })
        .into()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
#[allow(non_snake_case)] // double-underscore test names are a local snapshot-panel naming convention
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use smol_str::SmolStr;
    use trading_core::{FeeTier, Money, Price, Quantity, Timestamp};

    fn fixed_ts(offset: i64) -> Timestamp {
        let dt = time::OffsetDateTime::from_unix_timestamp(1_700_000_000 + offset)
            .unwrap_or(time::OffsetDateTime::UNIX_EPOCH);
        Timestamp::new(dt)
    }

    fn fill(side: Side, price: rust_decimal::Decimal, qty: rust_decimal::Decimal) -> FillView {
        FillView {
            symbol: Symbol::new("BTCUSDT"),
            side,
            price: Price::new(price).unwrap(),
            qty: Quantity::new(qty).unwrap(),
            fee: Money::from_decimal(dec!(0.5)),
            fee_tier: FeeTier::Taker,
            venue_ts: fixed_ts(0),
            transaction_id: SmolStr::new("tx-1"),
        }
    }

    /// T2022 V6 — three buys at $10k each + two sells at $10k each →
    /// `buys_usdt = $30,000`, `sells_usdt = $20,000`, `net = $10,000`,
    /// `buy_count = 3`, `sell_count = 2`.
    #[test]
    fn chart_counter_tile_sums() {
        let markers = vec![
            fill(Side::Buy, dec!(100), dec!(100)),
            fill(Side::Buy, dec!(100), dec!(100)),
            fill(Side::Buy, dec!(100), dec!(100)),
            fill(Side::Sell, dec!(100), dec!(100)),
            fill(Side::Sell, dec!(100), dec!(100)),
        ];
        let t = compute_window_volume(&markers);
        assert_eq!(t.buys_usdt, dec!(30_000));
        assert_eq!(t.sells_usdt, dec!(20_000));
        assert_eq!(t.net_usdt, dec!(10_000));
        assert_eq!(t.buy_count, 3);
        assert_eq!(t.sell_count, 2);
    }

    /// T2022 V6 — empty marker slice → zero everything.
    #[test]
    fn chart_counter_tile_empty_slice_zero_totals() {
        let t = compute_window_volume(&[]);
        assert_eq!(t.buys_usdt, Decimal::ZERO);
        assert_eq!(t.sells_usdt, Decimal::ZERO);
        assert_eq!(t.net_usdt, Decimal::ZERO);
        assert_eq!(t.buy_count, 0);
        assert_eq!(t.sell_count, 0);
    }

    /// T2032 — chart canvas height MUST grow with body height.
    #[test]
    fn chart_canvas_height_grows_with_body_height() {
        let h_720 = chart_canvas_height_for_body(720.0);
        let h_1080 = chart_canvas_height_for_body(1080.0);
        assert!(
            h_1080 > h_720,
            "chart canvas height MUST grow with body height: 720 → {h_720}, 1080 → {h_1080}"
        );
        assert!(
            h_720 > 0.0,
            "chart canvas must have non-zero allocation at the 720-px floor: got {h_720}"
        );
        let delta = h_1080 - h_720;
        assert!(
            (delta - 360.0).abs() < f32::EPSILON,
            "delta should equal body-height delta (1080-720=360); got {delta}"
        );
    }

    /// T2024 — `position_for_symbol` returns the matching position when
    /// present, `None` otherwise.
    #[test]
    fn position_mirror_filters_to_active_symbol() {
        use trading_core::asset::Usdt;
        let btc = PositionView {
            symbol: Symbol::new("BTCUSDT"),
            base_qty: dec!(0.5),
            cost_basis: Money::<Usdt>::from_decimal(dec!(20_000)),
            last_mark: Price::new(dec!(41_000)).unwrap(),
            pnl: Money::<Usdt>::from_decimal(dec!(500)),
            pnl_pct: dec!(2.5),
            exposure_pct: dec!(10),
        };
        let eth = PositionView {
            symbol: Symbol::new("ETHUSDT"),
            base_qty: dec!(2.0),
            cost_basis: Money::<Usdt>::from_decimal(dec!(5_000)),
            last_mark: Price::new(dec!(2_500)).unwrap(),
            pnl: Money::<Usdt>::from_decimal(dec!(-100)),
            pnl_pct: dec!(-2.0),
            exposure_pct: dec!(5),
        };
        let cockpit = Cockpit {
            positions: PanelState::Ready(vec![btc.clone(), eth.clone()]),
            ..Default::default()
        };

        let m = position_for_symbol(&cockpit, &Symbol::new("BTCUSDT"));
        assert!(m.is_some());
        assert_eq!(m.unwrap().symbol, btc.symbol);

        let m_none = position_for_symbol(&cockpit, &Symbol::new("SOLUSDT"));
        assert!(m_none.is_none());
    }

    /// T-D-2 — default screen is Lab per R1.2.
    #[test]
    fn default_screen_is_lab() {
        use crate::state::Screen;
        assert_eq!(Screen::default(), Screen::Lab);
    }

    // ── T-D-N14 — orphan annotation rendering tests ──────────────────────────

    /// Orphan annotation renders when the pid is alive (current process).
    ///
    /// We test the `pid_alive` helper directly (the rendering itself is snapshot-
    /// tested in T-D-N18). This verifies the liveness-check path that controls
    /// whether we show `ORPHAN_LIVE_FMT` or `ORPHAN_DEAD_FMT`.
    #[test]
    fn orphan_annotation_renders_when_pid_alive() {
        use crate::lab::pid_alive::pid_alive;
        let my_pid = i64::from(std::process::id());
        assert!(
            pid_alive(my_pid),
            "orphan annotation path: pid_alive must return true for current process"
        );
        // The rendered string would use ORPHAN_LIVE_FMT.
        // We test the string-building logic directly (not the iced element).
        let run_prefix = "run-001";
        let annotation = crate::strings::ORPHAN_LIVE_FMT.replace("{}", run_prefix);
        assert!(
            annotation.contains("run-001"),
            "annotation must contain run_id prefix"
        );
    }

    /// Orphan annotation renders "dead" when the pid is nonexistent.
    #[test]
    fn orphan_annotation_renders_dead_when_pid_dead() {
        use crate::lab::pid_alive::pid_alive;
        let impossible_pid = i64::from(i32::MAX);
        assert!(
            !pid_alive(impossible_pid),
            "orphan annotation path: impossible pid must be dead"
        );
        let run_prefix = "run-001";
        let annotation = crate::strings::ORPHAN_DEAD_FMT.replace("{}", run_prefix);
        assert!(
            annotation.contains("run-001"),
            "dead annotation must contain run_id prefix"
        );
    }

    /// T-D-8 — snapshot: `lab__top_bar_xrp_first`.
    ///
    /// Records the XRP-first pair ordering pinned from
    /// `lab::universe::XRP_FIRST_UNIVERSE`. Since iced elements are opaque
    /// structs, we snapshot the ordered pair labels as a descriptor — the
    /// order comes from the `XRP_FIRST_UNIVERSE` const slice, not the
    /// element. Any re-ordering of the universe breaks this snapshot
    /// deliberately, surfacing the change for review.
    #[test]
    fn lab__top_bar_xrp_first() {
        use crate::lab::universe::XRP_FIRST_UNIVERSE;
        let pairs: Vec<&str> = XRP_FIRST_UNIVERSE.iter().map(|(_, s)| *s).collect();
        let summary = format!(
            "top_bar pairs=[{}] first={} second={} third={}",
            pairs.join(", "),
            pairs[0],
            pairs[1],
            pairs[2],
        );
        insta::assert_snapshot!("lab__top_bar_xrp_first", summary);
    }

    // ── bug-log #230: the cadence badge reads a Custom bound with the run's parse ──

    fn custom_230(start: &str, end: &str) -> crate::lab::state::DateRange {
        crate::lab::state::DateRange::Custom {
            start_raw: SmolStr::new(start),
            end_raw: SmolStr::new(end),
        }
    }

    /// 2026-01-01T00:00:00Z: a fixed `now`, so the fallback rows are literals.
    const NOW_2026: i64 = 1_767_225_600_000;

    /// G1 — a Custom range with a time: the start is 12:00, not midnight, so a parse that drops
    /// the time would move the ms. At HEAD both bounds fell back to now − 90 d.
    #[test]
    fn the_cadence_badge_reads_a_custom_range_with_a_time() {
        let got = derive_range_ms_for_badge(
            &custom_230("2024-01-01T12:00:00Z", "2024-01-31T00:00:00Z"),
            NOW_2026,
        );
        assert_eq!(got, (1_704_110_400_000, 1_706_659_200_000));
        assert_eq!(
            cadence_badge::CadenceLabel::derive_from_range(got.0, got.1),
            cadence_badge::CadenceLabel::Hours1
        );
    }

    /// G2 — G1's twin, date-only (green at HEAD's parse too).
    #[test]
    fn the_cadence_badge_reads_a_date_only_custom_range() {
        let got = derive_range_ms_for_badge(&custom_230("2024-01-01", "2024-01-31"), NOW_2026);
        assert_eq!(got, (1_704_067_200_000, 1_706_659_200_000));
        assert_eq!(
            cadence_badge::CadenceLabel::derive_from_range(got.0, got.1),
            cadence_badge::CadenceLabel::Hours1
        );
    }

    /// G3 — each bound falls back on its own to now − 90 d (2025-10-03, `1_759_449_600_000`);
    /// the two rows differ in which bound fails and expect different outcomes (#161).
    #[test]
    fn the_cadence_badge_falls_back_per_bound() {
        assert_eq!(
            derive_range_ms_for_badge(&custom_230("2024-01-01", ""), NOW_2026),
            (1_704_067_200_000, 1_759_449_600_000)
        );
        assert_eq!(
            derive_range_ms_for_badge(&custom_230("", "2024-01-31"), NOW_2026),
            (1_759_449_600_000, 1_706_659_200_000)
        );
    }
}
