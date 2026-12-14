//! Lab screen state — ui-rethink-phase-a-lab T-D-4.
//!
//! Defines `LabState` (T-D-4 / Design § 5.1) — the per-session state
//! for the Lab screen: selected strategy, selected pair, date range,
//! params slot, and the comparison set (≤4 strategies).
//!
//! Also defines `StrategyFamily` (for the `strategy_chip` family pill),
//! `DateRange` + `Preset` (for the `date_range` picker), and the
//! update-handler helpers for the `Message::Lab*` variants.
//!
//! **No persistence here** — persistence lives in `lab::persistence`
//! (M-FINAL). This module is pure state + pure-function transitions.
//!
//! **No I/O, no `SystemTime`, no `Instant`** — pure Rust, easily
//! unit-testable.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};
use smol_str::SmolStr;
use trading_core::{ActivityOutcome, StrategyId, Symbol, Venue};

use crate::widgets::training_log::RingBuffer;

/// Data source toggle for the Lab screen (lab-yahoo-realdata T-C3.1 / R3.1).
///
/// `Synthetic` (default) — GBM-generated bars as in all pre-v0.1.0 runs.
/// `YahooCache` — bars loaded from `data/yahoo/<TICKER>/<INTERVAL>/…` parquet
/// cache via `data::yahoo::YahooBarSource::load_cached`.
/// `BinanceCache` — bars loaded from the pinned `data/binance/<SYM>USDT/<YEAR>/
/// <MM>.parquet` corpus (revision `3a8b96c4…`, 1h bars) via
/// `data::ReplayFeed::merge_symbols` at `Timeframe::OneHour`
/// (simple-strategies-realdata T0.2 / R3 — the third real-data source,
/// added ALONGSIDE Yahoo per the operator's three-way-toggle decision).
///
/// The enum is `#[serde(…)]`-ready so it can round-trip through the Lab
/// persistence schema (version: 1) without breaking existing saved state
/// (unknown string → falls back to `Synthetic` via `#[serde(default)]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LabDataSource {
    /// GBM synthetic bars — byte-identical to pre-v0.1.0 default (H5).
    #[default]
    Synthetic,
    /// Yahoo Finance parquet cache — real historical OHLCV data.
    YahooCache,
    /// Pinned Binance hourly parquet corpus — real BTC/ETH/… 1h OHLCV.
    /// Maps to `backtest::engine::ScenarioDataSource::BinanceCache`.
    /// Single-symbol strategies only at v0.1.0 (cross-sectional arms reject it).
    BinanceCache,
}

/// Operator-facing strategy family labels (Design § 2.2 family pill).
/// Four-char badge rendered on the strategy chip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StrategyFamily {
    /// Rule-based strategy.
    #[default]
    Rule,
    /// Composed strategy (ensemble).
    Composed,
    /// Large-language-model-driven strategy.
    Llm,
    /// Deep-learning model strategy.
    Dl,
    /// Hybrid (rule + model) strategy.
    Hybrid,
}

impl StrategyFamily {
    /// Four-char uppercase badge rendered on the chip.
    #[must_use]
    pub const fn badge_label(self) -> &'static str {
        match self {
            StrategyFamily::Rule => "RULE",
            StrategyFamily::Composed => "COMP",
            StrategyFamily::Llm => "LLM",
            StrategyFamily::Dl => "DL",
            StrategyFamily::Hybrid => "HYBR",
        }
    }
}

/// Date-range preset labels (Design § 2.3 / R5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Hash)]
pub enum Preset {
    /// Last 30 calendar days.
    Last30d,
    /// Last 90 calendar days.
    #[default]
    Last90d,
    /// First half of 2024 (2024-01-01 → 2024-06-30).
    H1_2024,
    /// Second half of 2024 (2024-07-01 → 2024-12-31).
    H2_2024,
}

impl Preset {
    /// Human-readable label rendered in the dropdown.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Preset::Last30d => "Last 30d",
            Preset::Last90d => "Last 90d",
            Preset::H1_2024 => "2024 H1",
            Preset::H2_2024 => "2024 H2",
        }
    }
}

/// Date range selected in the Lab (Design § 2.3 / R5.2).
///
/// `Custom` is reserved for Phase A (Design § 2.3 — no calendar widget
/// at Phase A; custom field editing lands in Phase B/C). The discriminant
/// is `serde`-aware for the persistence schema (`version: 1`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DateRange {
    /// One of the named presets.
    Preset(Preset),
    /// Operator-entered date pair (Phase A: text fields, no calendar widget): RFC 3339 or
    /// `YYYY-MM-DD` bounds, as typed; a committed pair may still be unparseable (the Custom
    /// chip's empty pair, a session restored from an older cockpit). Every reader parses a
    /// bound with `lab::runner::custom_bound_ms` (bug-log `#230`).
    Custom {
        /// The start bound, as typed.
        start_raw: SmolStr,
        /// The end bound, as typed.
        end_raw: SmolStr,
    },
}

impl Default for DateRange {
    fn default() -> Self {
        DateRange::Preset(Preset::default())
    }
}

/// The Custom editor's text while it differs from the committed range (bug-log `#230`). It
/// never parses: a parsing new pair commits instead (`LabState::apply_custom_edit`). `base` is
/// the committed range the edit started from. Every production write of `range` drops the
/// draft (`LabState::set_range`); `base` is the belt for a direct write (tests): a draft whose
/// `base` is no longer `range` is neither shown nor run. NOT serialized.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomRangeDraft {
    /// The committed range the edit started from.
    pub base: DateRange,
    /// The start field's text, as shown.
    pub start_raw: SmolStr,
    /// The end field's text, as shown.
    pub end_raw: SmolStr,
}

/// What one keystroke in a Custom range field does (bug-log `#230`, ADR-0105 D3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomEdit {
    /// A pair that differs from the committed `range` and whose two bounds parse: it becomes
    /// `range`.
    Commit,
    /// Any other pair that differs from the committed one: kept as the editor's text only.
    Draft,
    /// The committed pair itself, or a keystroke from a frame drawn before a preset was chosen
    /// in the same event batch: no draft is kept.
    Clear,
}

/// The two texts the Custom editor shows: the draft while it edits `range`, else the committed
/// bounds; `None` while `range` is a preset.
#[must_use]
pub fn custom_fields<'a>(
    range: &'a DateRange,
    draft: Option<&'a CustomRangeDraft>,
) -> Option<(&'a SmolStr, &'a SmolStr)> {
    match (range, draft) {
        (DateRange::Preset(_), _) => None,
        (_, Some(d)) if d.base == *range => Some((&d.start_raw, &d.end_raw)),
        (DateRange::Custom { start_raw, end_raw }, _) => Some((start_raw, end_raw)),
    }
}

/// What the Train panel's status strip says (ADR-0034 R3.5 Tier 1; bug-log `#285`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrainingStatus<'a> {
    /// No run is held and none has ended this session: "Idle".
    Idle,
    /// A run is held: "Training…", whatever the last run's end.
    Running,
    /// The last run exited 0: "Done".
    Done,
    /// The last run failed: "Failed: <reason>", the reason its `Training` activity ended with.
    Failed(&'a str),
    /// The last run was cancelled: "Cancelled".
    Cancelled,
}

impl TrainingStatus<'_> {
    /// The strip's text, from `crate::strings`.
    #[must_use]
    pub fn text(&self) -> String {
        match self {
            Self::Idle => crate::strings::TRAINING_STATUS_IDLE.to_owned(),
            Self::Running => crate::strings::TRAINING_STATUS_RUNNING.to_owned(),
            Self::Done => crate::strings::TRAINING_STATUS_DONE.to_owned(),
            Self::Failed(reason) => crate::strings::fmt_training_status_failed(reason),
            Self::Cancelled => crate::strings::TRAINING_STATUS_CANCELLED.to_owned(),
        }
    }
}

/// [`LabState::training_status`]'s rule, pure so it can be tested without a spawned run (the
/// [`custom_fields`] shape; bug-log `#285`): a held run is `Running` whatever `last` is;
/// otherwise `last`, the last run's end, or `Idle` if no run has ended.
#[must_use]
pub fn training_status(held: bool, last: Option<&ActivityOutcome>) -> TrainingStatus<'_> {
    if held {
        return TrainingStatus::Running;
    }
    match last {
        None => TrainingStatus::Idle,
        Some(ActivityOutcome::Success) => TrainingStatus::Done,
        Some(ActivityOutcome::Failed(reason)) => TrainingStatus::Failed(reason),
        Some(ActivityOutcome::Cancelled) => TrainingStatus::Cancelled,
    }
}

/// Maximum number of strategies in the comparison set (R8.1 / R8.2).
pub const COMPARE_SET_CAP: usize = 4;

/// Lab screen per-session state (Design § 5.1 / R6.1).
///
/// All fields are `Option` where the UI can be in a "not-yet-selected"
/// cold-start state. The field `compare_set` is a fixed-capacity array
/// with a tracked `len` so the 4-cap is enforced at the type level —
/// no heap allocation, no `SmallVec` dep needed.
///
/// `params` is reserved-but-empty at Phase A (Design § 5.1 / R6.4).
///
/// Note: derives removed in cockpit-training-control T-D-N4 because
/// `TrainingHandle` (an OS process handle) is neither `Clone` nor `PartialEq`.
/// Manual impls below cover the fields that are comparable / cloneable.
pub struct LabState {
    /// Currently selected primary strategy. `None` on cold start.
    pub strategy: Option<StrategyId>,
    /// Currently selected `(Venue, Symbol)` pair. `None` on cold start.
    pub pair: Option<(Venue, Symbol)>,
    /// Selected date range. Defaults to `Last90d` per Q-A3. Production code writes it only
    /// through [`LabState::set_range`] (bug-log `#230`).
    pub range: DateRange,
    /// The Custom editor's uncommitted text (bug-log `#230`); cloned (a UI selection, like
    /// `range` and `data_source`); NOT serialized.
    pub custom_draft: Option<CustomRangeDraft>,
    /// Reserved for Phase B param sheet — always `None` at Phase A.
    pub params: Option<()>,
    /// Comparison set — up to 4 additional strategies (R8.1).
    /// Length is separately tracked because Rust arrays don't carry a
    /// dynamic length.
    compare_buf: [Option<StrategyId>; COMPARE_SET_CAP],
    /// Number of occupied slots in `compare_buf`.
    compare_len: usize,

    // ── Training panel — cockpit-training-control T-D-N4 ─────────────────────
    /// In-flight training subprocess handle. Held by `LabState`; dropping it
    /// SIGKILLs the subprocess: the run's waiter kills and reaps it (ADR-0034 / Q2 /
    /// R2.4; bug-log `#263`).
    /// `None` when no training run is in flight.
    ///
    /// The `TrainingHandle` is not `Clone` or `PartialEq` — `LabState` derives
    /// `PartialEq` only for the non-training fields; training state is excluded.
    #[allow(dead_code)] // Populated in T-D-N4; read in view/update.
    pub training_inflight: Option<crate::lab::trainer::TrainingHandle>,

    /// How the last training run ended (bug-log `#285`): the outcome its `Training` activity
    /// ends with, recorded at the first end of the held run (`TrainingExited` →
    /// `lab::trainer::training_exit_outcome`, `TrainingCancelPressed` → `Cancelled`) or at a
    /// launch the OS refused (`Failed`, the spawn error). Written only by
    /// [`LabState::end_training_run`] and [`LabState::training_launch_failed`], read only
    /// through [`LabState::training_status`]. Replaced by the next run's end, never cleared;
    /// NOT cloned (`LabState::clone` sets `None`, the `#215` carve-out of the Lab run's outcome
    /// fields) and NOT saved (a cold start says "Idle").
    training_last_outcome: Option<ActivityOutcome>,

    /// Ring buffer of training log lines (most-recent-at-back).
    /// Populated by `Message::TrainingLogLine` via `push_line`.
    pub training_log: RingBuffer,

    /// Whether the training log scroll is anchored to the bottom (auto-scroll).
    /// `true` by default. Frozen by `Message::TrainingLogClicked`.
    pub training_log_anchored: bool,

    /// Whether the Training panel is collapsed (header-chip only) or expanded.
    /// `true` = collapsed (default at cold start per R1.2 / Q4).
    pub training_panel_collapsed: bool,

    /// Ring buffer of audit training-event rows delivered by the 1 Hz poller
    /// (T-D-N11). Capacity 1024 per ADR-0034 § D6.
    /// Only available with `--features live` (audit crate dependency).
    #[cfg(feature = "live")]
    pub training_events: std::collections::VecDeque<trading_core::views::TrainingEventRow>,

    // ── Phase B — Lab run results (ui-rethink-phase-b-lab-run T-D-N10) ──────
    /// Most-recent completed run result mirror, keyed to the tuple its run was REQUESTED for
    /// (bug-log `#246`). `None` on cold start. A tuple change (`LabSelect*`, a committing Custom
    /// edit, Open in Lab, Inspect, Open from Compare) clears it, except an SMA window edit, which
    /// changes the tuple and clears nothing: the result is not drawn until its windows come back
    /// (bug-log `#276`, ADR-0055 D10.10). A run that completes after
    /// such a change sets it again under its requested tuple, where it is not drawn: the Lab's
    /// readers draw through [`LabState::last_run_on_screen`], except the equity overlay's hot
    /// path (`lab::equity_loader::route_equity_overlay`), which reads this field and draws it only
    /// when its tuple equals the `current_tuple` the view passes, [`LabState::tuple`] (ADR-0055
    /// D10.3).
    /// NOT cloned (set to `None` in `LabState::clone`) and NOT serialized
    /// (schema stays `version: 1`).
    pub last_run_report: Option<crate::lab::runner::RunReportMirror>,
    /// The previous completed run result (enables `run_delta_badge`). Rotated from
    /// `last_run_report` by every stored result; the delta badge pairs the two only when they
    /// are of one selection, whatever SMA windows each ran (`LabTuple::same_selection`, bug-log
    /// `#276`). Same carve-out rules as `last_run_report`.
    pub prev_run_report: Option<crate::lab::runner::RunReportMirror>,

    /// Error message from the most-recent `LabRunCompleted(Err(_))`, or `None`
    /// after a successful run / cold-start. Drives the Run button's `Failed`
    /// state and the error banner next to the Run button so engine errors
    /// (e.g. `load momentum config` or `YahooCache cache miss`) are surfaced
    /// to the operator instead of disappearing silently.
    ///
    /// NOT cloned (`LabState::clone` sets to None) and NOT serialized.
    /// Cleared by an accepted `LabRunRequested` and on `LabRunCompleted(Ok)`.
    /// Drawn only while [`LabState::last_run_tuple`] is on screen (bug-log `#274`).
    pub last_run_error: Option<smol_str::SmolStr>,

    /// Operator-facing NOTICE from the most-recent run — a non-error, expected
    /// outcome (currently: Yahoo has no data for the requested window). Rendered
    /// in a neutral/muted style, NOT the red ⚠ error treatment. Mutually
    /// exclusive with `last_run_error` in practice (a run produces one or the
    /// other). Same carve-out as `last_run_error`: NOT cloned (`LabState::clone`
    /// sets `None`) and NOT serialized (schema stays `version: 1`). Cleared by
    /// an accepted `LabRunRequested`.
    /// Drawn only while [`LabState::last_run_tuple`] is on screen (bug-log `#274`).
    ///
    /// lab-yahoo-empty-range-ux v0.1.0 — D-ER-3 (Q3=(a) / M-DEV.8).
    pub last_run_notice: Option<smol_str::SmolStr>,

    /// The most-recent run ended on an operator Stop (bug-log `#215`): its
    /// `LabRunCompleted(Err(_))` carried `preload_notice::CANCELLED_TAG`.
    /// Drives `RunState::Cancelled` ("Cancelled — Run again") through
    /// `RunState::with_cancelled`; a Stop sets neither `last_run_error` nor
    /// `last_run_notice`. Cleared by an accepted `LabRunRequested` and on any other
    /// completion. Same carve-out as `last_run_error`: NOT cloned
    /// (`LabState::clone` sets `false`) and NOT serialized (schema stays
    /// `version: 1`).
    /// Drawn only while [`LabState::last_run_tuple`] is on screen (bug-log `#274`).
    pub last_run_cancelled: bool,

    /// The tuple of the run `update` last accepted a `LabRunRequested` for (bug-log `#274`,
    /// ADR-0055 D10.8): [`LabState::tuple`] at that request, the definition and the moment
    /// `lab::run_mirror::LabRunMirror` captures the run's result under (D10.1).
    /// `last_run_error`, `last_run_notice` and `last_run_cancelled` are that run's outcome, and
    /// the Lab draws them only while this tuple is on screen
    /// ([`LabState::last_run_error_on_screen`] and its two siblings). Kept after the completion,
    /// so an outcome of another tuple is drawn again when its tuple comes back, until the next
    /// accepted request; `None` on cold start and after a completion with no run in flight.
    /// NOT cloned (`None` in `LabState::clone`, like the outcome it keys) and NOT serialized
    /// (schema stays `version: 1`).
    pub last_run_tuple: Option<crate::lab::equity_loader::LabTuple>,

    // lab-polish-round-2 R2 — SMA param overrides ────────────────────────
    /// Optional override for the fast SMA window length (`None` → 20 default).
    /// Set by the SMA editor, drawn for every strategy whose run reads the windows
    /// (`equity_loader::SmaWindows::read_by`, bug-log `#276`): the last window typed that parses,
    /// `None` after an empty field (`state::sma_window_after`).
    /// Plumbed into `SmaComposedRunInput.sma_fast_len` at run time.
    /// NOT serialized — resets to None on cockpit restart (Phase A simplicity).
    /// Part of a run's key with `sma_slow_len` (bug-log `#276`, [`LabState::sma_windows`]).
    pub sma_fast_len: Option<usize>,
    /// Optional override for the slow SMA window length (`None` → 50 default).
    pub sma_slow_len: Option<usize>,
    /// Raw text the operator is currently typing into the fast input.
    /// Kept separately from `sma_fast_len` so partial / invalid input
    /// (e.g. "1" while typing "10") doesn't immediately reset to None: such a
    /// draft keeps the committed window, and only an empty field resets it
    /// (bug-log `#276`, `state::sma_window_after`).
    pub sma_fast_input: String,
    /// Raw text for the slow input. Same rationale as `sma_fast_input`.
    pub sma_slow_input: String,

    // ── lab-yahoo-realdata v0.1.0 — data source toggle (T-C3.1 / R3.1) ──────
    /// Data source for the next Run. `Synthetic` (default) preserves the
    /// pre-v0.1.0 byte-identical behaviour (H5 / R-NR.8).
    /// `YahooCache` loads bars from the local parquet cache.
    pub data_source: LabDataSource,

    // ── Wave D-3 — Stop button (lab-end-to-end-v2 T-D3.1 / R6.1) ──────────
    /// In-flight run cancellation handle. `Some` while a backtest is running;
    /// `None` otherwise. Dropping the handle closes the cancel channel so
    /// the receiver returns `Disconnected` at the next poll boundary.
    ///
    /// Populated by the binary-side `cockpit_live.rs::update` wrapper at
    /// `LabRunRequested` and cleared on `LabRunCompleted` / `LabRunStopRequested`.
    #[allow(dead_code)]
    pub run_cancel: Option<backtest::cancel::RunCancelHandle>,

    // ── cockpit-training-pressed-wiring v0.1.0 T-D-N1 ────────────────────────
    /// In-flight training subprocess cancellation handle. `Some` while training
    /// is running; `None` otherwise. Dropping the handle closes the cancel
    /// channel. The SIGKILL itself is fired by the run's waiter, which
    /// `TrainingHandle::drop` wakes when `training_inflight` is dropped (bug-log `#263`).
    ///
    /// Populated by the binary-side `cockpit_live.rs::update` wrapper at
    /// `TrainingPressed` and cleared on `TrainingExited` / `TrainingCancelPressed`.
    #[allow(dead_code)]
    pub training_cancel: Option<crate::lab::trainer::RunCancelHandle>,

    // ── Wave D-4 — Progress (lab-end-to-end-v2 T-D4.6 / R9) ───────────────
    /// Most-recent progress event from the in-flight backtest. `None` when
    /// no run is in-flight or the engine hasn't emitted yet.
    pub run_progress: Option<backtest::progress::Progress>,

    // ── lab-yahoo-realdata v0.1.2 — aggregate cache summary (T-DU3.5 / D-V0.1.2-1) ──
    /// Cached aggregate Yahoo cache summary for the Lab toolbar's
    /// `cache_state_summary_badge`. `None` = invalidated (next render
    /// will populate); `Some(_)` = cached (per-frame read).
    ///
    /// Invalidated to `None` on TWO events only (D-V0.1.2-1):
    ///   1. `LabSelectDataSource` (`Synthetic` ↔ `YahooCache` toggle).
    ///   2. `LabRunCompleted` (any backtest finish on the Lab dispatch path).
    ///
    /// NOT cloned (`LabState::clone` sets to None) and NOT serialized —
    /// it's a pure filesystem-derived view, recomputed on demand.
    pub cache_summary: Option<crate::lab::cache_state::CacheSummary>,
}

/// Manual `Clone` for `LabState` — `TrainingHandle` (an OS process handle)
/// is not `Clone`, so we exclude it. Cloning `LabState` resets
/// `training_inflight` to `None` (the in-flight handle stays in the original;
/// this clone is used only for snapshot/persistence operations).
impl Clone for LabState {
    fn clone(&self) -> Self {
        Self {
            strategy: self.strategy.clone(),
            pair: self.pair.clone(),
            range: self.range.clone(),
            custom_draft: self.custom_draft.clone(),
            params: self.params,
            compare_buf: self.compare_buf.clone(),
            compare_len: self.compare_len,
            // Training handle is NOT cloned — the clone starts with no handle.
            training_inflight: None,
            // bug-log #285: NOT cloned, like the Lab run's outcome fields (#215).
            training_last_outcome: None,
            training_log: self.training_log.clone(),
            training_log_anchored: self.training_log_anchored,
            training_panel_collapsed: self.training_panel_collapsed,
            #[cfg(feature = "live")]
            training_events: self.training_events.clone(),
            // T-D-N10: run report mirrors are NOT cloned (large Arc allocation;
            // only needed in the live session instance, not in snapshots/persistence clones).
            last_run_report: None,
            prev_run_report: None,
            last_run_error: None,
            // lab-yahoo-empty-range-ux v0.1.0 — D-ER-3 (Caution #3): NOT cloned.
            last_run_notice: None,
            // bug-log #215: NOT cloned, like the error and the notice.
            last_run_cancelled: false,
            last_run_tuple: None,
            sma_fast_len: None,
            sma_slow_len: None,
            sma_fast_input: String::new(),
            sma_slow_input: String::new(),
            // data_source IS cloned — it's a UI selection, not an in-flight resource.
            data_source: self.data_source,
            // Cancel handle is NOT cloned — the clone starts without an in-flight run.
            run_cancel: None,
            // Progress is NOT cloned — the clone starts clean.
            run_progress: None,
            // Training cancel handle is NOT cloned.
            training_cancel: None,
            // Cache summary is NOT cloned — recomputed lazily on next read.
            cache_summary: None,
        }
    }
}

impl std::fmt::Debug for LabState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LabState")
            .field("strategy", &self.strategy)
            .field("pair", &self.pair)
            .field("range", &self.range)
            .field("custom_draft", &self.custom_draft)
            .field("compare_buf", &self.compare_buf)
            .field("compare_len", &self.compare_len)
            .field("training_inflight", &self.training_inflight)
            .field("training_log_len", &self.training_log.len())
            .field("training_log_anchored", &self.training_log_anchored)
            .field("training_panel_collapsed", &self.training_panel_collapsed)
            .field(
                "last_run_report",
                &self.last_run_report.as_ref().map(|_| "<RunReportMirror>"),
            )
            .field(
                "prev_run_report",
                &self.prev_run_report.as_ref().map(|_| "<RunReportMirror>"),
            )
            .field("data_source", &self.data_source)
            .field("run_cancel_present", &self.run_cancel.is_some())
            .field("run_progress", &self.run_progress)
            .finish_non_exhaustive()
    }
}

impl Default for LabState {
    fn default() -> Self {
        Self {
            strategy: None,
            pair: None,
            range: DateRange::default(),
            custom_draft: None,
            params: None,
            compare_buf: [const { None }; COMPARE_SET_CAP],
            compare_len: 0,
            training_inflight: None,
            training_last_outcome: None,
            training_log: VecDeque::new(),
            training_log_anchored: true,
            training_panel_collapsed: true,
            #[cfg(feature = "live")]
            training_events: std::collections::VecDeque::new(),
            last_run_report: None,
            prev_run_report: None,
            last_run_error: None,
            last_run_notice: None,
            last_run_cancelled: false,
            last_run_tuple: None,
            sma_fast_len: None,
            sma_slow_len: None,
            sma_fast_input: String::new(),
            sma_slow_input: String::new(),
            data_source: LabDataSource::default(),
            run_cancel: None,
            run_progress: None,
            training_cancel: None,
            cache_summary: None,
        }
    }
}

impl LabState {
    /// Construct a `LabState` with the given fields and empty compare set.
    ///
    /// Used by `persistence::lab_state_from_json` and `persistence::cold_start_defaults`
    /// to build a state without accessing private fields across module boundaries.
    #[must_use]
    pub fn with_selection(
        strategy: Option<trading_core::StrategyId>,
        pair: Option<(trading_core::Venue, trading_core::Symbol)>,
        range: DateRange,
    ) -> Self {
        Self {
            strategy,
            pair,
            range,
            custom_draft: None,
            params: None,
            compare_buf: [const { None }; COMPARE_SET_CAP],
            compare_len: 0,
            training_inflight: None,
            training_last_outcome: None,
            training_log: VecDeque::new(),
            training_log_anchored: true,
            training_panel_collapsed: true,
            #[cfg(feature = "live")]
            training_events: std::collections::VecDeque::new(),
            last_run_report: None,
            prev_run_report: None,
            last_run_error: None,
            last_run_notice: None,
            last_run_cancelled: false,
            last_run_tuple: None,
            sma_fast_len: None,
            sma_slow_len: None,
            sma_fast_input: String::new(),
            sma_slow_input: String::new(),
            data_source: LabDataSource::default(),
            run_cancel: None,
            run_progress: None,
            training_cancel: None,
            cache_summary: None,
        }
    }
}

impl LabState {
    /// The two texts the Custom editor shows (see the free [`custom_fields`]).
    #[must_use]
    pub fn custom_fields(&self) -> Option<(&SmolStr, &SmolStr)> {
        custom_fields(&self.range, self.custom_draft.as_ref())
    }

    /// What the next Run runs (bug-log `#230`): what the range fields show. A draft never
    /// parses, so a Run from a draft is refused by the mapper naming the bound as typed, which
    /// is HEAD's behaviour for an invalid field. The session log still records `range`
    /// (6-11 AC1).
    #[must_use]
    pub fn run_range(&self) -> DateRange {
        self.custom_fields().map_or_else(
            || self.range.clone(),
            |(s, e)| DateRange::Custom {
                start_raw: s.clone(),
                end_raw: e.clone(),
            },
        )
    }

    /// Every production write of `range` goes through here (bug-log `#230`): the fields then
    /// show the new range, so an uncommitted edit is dropped, even when the new range equals the
    /// one the edit started from (an Inspect or a Compare cell re-opening the same window).
    pub fn set_range(&mut self, range: DateRange) {
        self.range = range;
        self.custom_draft = None;
    }

    /// The tuple on screen (bug-log `#246`): the selected strategy, the pair's symbol, the
    /// committed `range` (never the Custom editor's draft, ADR-0105 D3), `data_source` and the
    /// SMA windows its run reads ([`LabState::sma_windows`], bug-log `#276`). `None`
    /// until a strategy and a pair are selected. The one definition a Lab run's result is keyed to
    /// (`lab::run_mirror::LabRunMirror` captures it at `LabRunRequested`) and drawn under
    /// ([`LabState::last_run_on_screen`], and the equity overlay's hot path); and the one its
    /// outcome is keyed to (`last_run_tuple`, captured by `update` at the accepted request,
    /// bug-log `#274`).
    #[must_use]
    pub fn tuple(&self) -> Option<crate::lab::equity_loader::LabTuple> {
        let (strategy, (venue, symbol)) = (self.strategy.as_ref()?, self.pair.as_ref()?);
        Some(crate::lab::equity_loader::LabTuple::new(
            strategy,
            *venue,
            symbol,
            self.range.clone(),
            self.data_source,
            self.sma_windows(),
        ))
    }

    /// The SMA windows a run of the selected strategy reads (bug-log `#276`, ADR-0055 D10.10):
    /// the committed `sma_fast_len` / `sma_slow_len`, each `None` resolved to the default, never
    /// the editor's text (a keystroke that does not parse is a draft and commits nothing,
    /// `state::sma_window_after`); `None` without a strategy or for one whose run reads none
    /// (`equity_loader::SmaWindows::keyed`). The one definition [`LabState::tuple`] keys a run by
    /// and `lab::runner::lab_run_config` runs.
    #[must_use]
    pub fn sma_windows(&self) -> Option<crate::lab::equity_loader::SmaWindows> {
        crate::lab::equity_loader::SmaWindows::keyed(
            &self.strategy.as_ref()?.0,
            self.sma_fast_len,
            self.sma_slow_len,
        )
    }

    /// The last completed run's result while the tuple it was REQUESTED for is the one on screen,
    /// else `None` (bug-log `#246`, ADR-0055 D10). The Lab's readers of the result draw from here:
    /// the KPI strip, the Run button's "Re-run", the delta badge's `last`, the chart's bars and
    /// the position curve (`screens::lab::view`), and a run's chart markers
    /// (`Cockpit::chart_markers_on_screen`, bug-log `#275`); the equity overlay's hot path reads
    /// the field and compares its tuple with [`LabState::tuple`], the same definition. A result of
    /// another tuple stays stored and is not drawn.
    #[must_use]
    pub fn last_run_on_screen(&self) -> Option<&crate::lab::runner::RunReportMirror> {
        self.last_run_report
            .as_ref()
            .filter(|last| self.tuple().as_ref() == Some(&last.tuple))
    }

    /// Whether the last accepted run's outcome belongs to the tuple on screen (bug-log `#274`,
    /// ADR-0055 D10.8): [`LabState::last_run_tuple`] equals [`LabState::tuple`], the definition
    /// [`LabState::last_run_on_screen`] gates the result by.
    fn run_outcome_on_screen(&self) -> bool {
        self.last_run_tuple
            .as_ref()
            .is_some_and(|run| self.tuple().as_ref() == Some(run))
    }

    /// The last run's error while the tuple it was requested for is on screen, else `None`
    /// (bug-log `#274`). The Run button's "Retry" and the red `⚠` line read it here.
    #[must_use]
    pub fn last_run_error_on_screen(&self) -> Option<&smol_str::SmolStr> {
        self.last_run_error
            .as_ref()
            .filter(|_| self.run_outcome_on_screen())
    }

    /// The last run's no-data notice while its tuple is on screen, else `None` (bug-log `#274`).
    #[must_use]
    pub fn last_run_notice_on_screen(&self) -> Option<&smol_str::SmolStr> {
        self.last_run_notice
            .as_ref()
            .filter(|_| self.run_outcome_on_screen())
    }

    /// Whether the last run ended on a Stop and its tuple is on screen (bug-log `#274`).
    #[must_use]
    pub fn last_run_cancelled_on_screen(&self) -> bool {
        self.last_run_cancelled && self.run_outcome_on_screen()
    }

    /// What the Train panel's status strip says (bug-log `#285`): [`training_status`] of
    /// whether a run is held and how the last one ended.
    #[must_use]
    pub fn training_status(&self) -> TrainingStatus<'_> {
        training_status(
            self.training_inflight.is_some(),
            self.training_last_outcome.as_ref(),
        )
    }

    /// End the held training run with `outcome` (bug-log `#285`): drop its handle (the run's
    /// waiter SIGKILLs and reaps a child that still runs, bug-log `#263`) and record `outcome`
    /// for the status strip. Only the first end of a held run is recorded, the rule
    /// `TrainingActivity` follows for the activity: with no run held (an exit relayed after a
    /// Cancel, bug-log `#263`'s residual, or a stray message) nothing changes.
    pub fn end_training_run(&mut self, outcome: ActivityOutcome) {
        if self.training_inflight.take().is_some() {
            self.training_last_outcome = Some(outcome);
        }
    }

    /// Record a training launch the OS refused (bug-log `#285`): `Failed` with the reason its
    /// `Training` activity ends with (`strings::fmt_training_launch_failed_reason`, as
    /// `lab::training_activity::end_failed_launch` builds it). `cockpit_live`'s `TrainingPressed`
    /// intercept calls it first on `spawn_training_run`'s `Err`, beside its Danger toast; no run
    /// is held then.
    pub fn training_launch_failed(&mut self, error: &str) {
        self.training_last_outcome = Some(ActivityOutcome::Failed(
            crate::strings::fmt_training_launch_failed_reason(error),
        ));
    }

    /// Classify one keystroke against the LIVE `range` (bug-log `#230`, ADR-0105 D3). iced
    /// applies a whole batch of messages built from one view before it draws again, so a
    /// decision taken in the view can be stale when the message lands; this one cannot. Pure;
    /// `apply_custom_edit` applies it. The dirty mark no longer asks it, because a commit changes
    /// `range` (bug-log `#250`).
    #[must_use]
    pub fn classify_custom_edit(&self, start_raw: &str, end_raw: &str) -> CustomEdit {
        match &self.range {
            DateRange::Preset(_) => CustomEdit::Clear,
            DateRange::Custom {
                start_raw: s,
                end_raw: e,
            } if s.as_str() == start_raw && e.as_str() == end_raw => CustomEdit::Clear,
            DateRange::Custom { .. }
                if crate::lab::runner::custom_range_ms(start_raw, end_raw).is_ok() =>
            {
                CustomEdit::Commit
            }
            DateRange::Custom { .. } => CustomEdit::Draft,
        }
    }

    /// Apply one keystroke: commit it (through `set_range`), keep it as the draft, or clear the
    /// draft.
    pub fn apply_custom_edit(&mut self, start_raw: SmolStr, end_raw: SmolStr) -> CustomEdit {
        let edit = self.classify_custom_edit(&start_raw, &end_raw);
        match edit {
            CustomEdit::Commit => self.set_range(DateRange::Custom { start_raw, end_raw }),
            CustomEdit::Draft => {
                self.custom_draft = Some(CustomRangeDraft {
                    base: self.range.clone(),
                    start_raw,
                    end_raw,
                });
            }
            CustomEdit::Clear => self.custom_draft = None,
        }
        edit
    }

    /// Returns a read-only slice of the current comparison set.
    #[must_use]
    pub fn compare_set(&self) -> &[Option<StrategyId>] {
        &self.compare_buf[..self.compare_len]
    }

    /// Number of strategies in the comparison set.
    #[must_use]
    pub fn compare_len(&self) -> usize {
        self.compare_len
    }

    /// Returns `true` if `id` is in the comparison set.
    #[must_use]
    pub fn is_in_compare_set(&self, id: &StrategyId) -> bool {
        self.compare_buf[..self.compare_len]
            .iter()
            .any(|slot| slot.as_ref() == Some(id))
    }

    /// Toggle `id` in the comparison set (Design § 2.2 / R4.2 / R8.1).
    ///
    /// - If `id` is already in the set, it is removed (idempotent
    ///   second press → removes).
    /// - If `id` is not in the set AND `compare_len < COMPARE_SET_CAP`,
    ///   it is added.
    /// - If the set is full (4 strategies), the toggle is a no-op and
    ///   the function returns `false` to signal the caller to emit a
    ///   toast.
    ///
    /// Returns `true` on any state change, `false` when the set is full
    /// and `id` is not already present (cap-hit no-op).
    pub fn toggle_compare(&mut self, id: StrategyId) -> bool {
        // Check if already present — if so, remove it.
        for i in 0..self.compare_len {
            if self.compare_buf[i].as_ref() == Some(&id) {
                // Shift remaining slots left.
                for j in i..self.compare_len.saturating_sub(1) {
                    self.compare_buf[j] = self.compare_buf[j + 1].take();
                }
                if self.compare_len > 0 {
                    self.compare_buf[self.compare_len - 1] = None;
                    self.compare_len -= 1;
                }
                return true;
            }
        }
        // Not present — add if capacity allows.
        if self.compare_len >= COMPARE_SET_CAP {
            return false; // cap hit — caller emits toast
        }
        self.compare_buf[self.compare_len] = Some(id);
        self.compare_len += 1;
        true
    }
}

/// Whether the session file records a `LabState` field (bug-log `#250` review).
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum FieldClass {
    /// In `lab::persistence::SavedLab` and the file; `persistence::tests` SV1 has a SAVED row.
    Saved,
    /// Not saved; SV1 has an UNSAVED row, which must move neither `SavedLab` nor the bytes.
    Unsaved,
    /// Not saved, and no SV1 row: a value of the field cannot be built in a unit test.
    UnsavedNoRow,
}

/// Every `LabState` field and whether the session file records it (bug-log `#250` review).
///
/// The fields are private outside this module, so this is the one place that can name them all.
/// The destructure below has no `..`: a field added to `LabState` fails to compile here
/// (`E0027`, "pattern does not mention field") until it is named, and `deny(unused_variables)`
/// makes a named field without its entry a hard error too. `lab::persistence::tests` SV1 then
/// fails until a classified field has its row (a SAVED field must also join
/// `persistence::SavedLab`, or its row fails).
#[cfg(test)]
#[deny(unused_variables)]
pub(crate) fn lab_state_fields() -> Vec<(&'static str, FieldClass)> {
    use FieldClass::{Saved, Unsaved, UnsavedNoRow};
    fn c<T>(name: &'static str, class: FieldClass, _field: &T) -> (&'static str, FieldClass) {
        (name, class)
    }
    let LabState {
        strategy,
        pair,
        range,
        custom_draft,
        params,
        compare_buf,
        compare_len,
        training_inflight,
        training_last_outcome,
        training_log,
        training_log_anchored,
        training_panel_collapsed,
        #[cfg(feature = "live")]
        training_events,
        last_run_report,
        prev_run_report,
        last_run_error,
        last_run_notice,
        last_run_cancelled,
        last_run_tuple,
        sma_fast_len,
        sma_slow_len,
        sma_fast_input,
        sma_slow_input,
        data_source,
        run_cancel,
        training_cancel,
        run_progress,
        cache_summary,
    } = LabState::default();
    #[allow(unused_mut)] // `mut` is used only under `live` (`training_events`)
    let mut fields = vec![
        c("strategy", Saved, &strategy),
        c("pair", Saved, &pair),
        c("range", Saved, &range),
        c("custom_draft", Unsaved, &custom_draft),
        c("params", Unsaved, &params),
        c("compare_buf", Saved, &compare_buf),
        c("compare_len", Saved, &compare_len),
        // An OS process handle (`TrainingHandle`: a spawned `train_tcn` under `live`).
        c("training_inflight", UnsavedNoRow, &training_inflight),
        c("training_last_outcome", Unsaved, &training_last_outcome),
        c("training_log", Unsaved, &training_log),
        c("training_log_anchored", Unsaved, &training_log_anchored),
        c("training_panel_collapsed", Saved, &training_panel_collapsed),
        c("last_run_report", Unsaved, &last_run_report),
        c("prev_run_report", Unsaved, &prev_run_report),
        c("last_run_error", Unsaved, &last_run_error),
        c("last_run_notice", Unsaved, &last_run_notice),
        c("last_run_cancelled", Unsaved, &last_run_cancelled),
        c("last_run_tuple", Unsaved, &last_run_tuple),
        c("sma_fast_len", Unsaved, &sma_fast_len),
        c("sma_slow_len", Unsaved, &sma_slow_len),
        c("sma_fast_input", Unsaved, &sma_fast_input),
        c("sma_slow_input", Unsaved, &sma_slow_input),
        c("data_source", Unsaved, &data_source),
        c("run_cancel", Unsaved, &run_cancel),
        c("training_cancel", Unsaved, &training_cancel),
        c("run_progress", Unsaved, &run_progress),
        c("cache_summary", Unsaved, &cache_summary),
    ];
    #[cfg(feature = "live")]
    fields.push(c("training_events", Unsaved, &training_events));
    fields
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn id(s: &str) -> StrategyId {
        StrategyId(smol_str::SmolStr::new(s))
    }

    // ── bug-log #285 — the Train panel's status strip ───────────────────────────────

    /// The non-zero exit reason the U tests use (`training_exit_outcome`'s for code 1).
    const EXIT_1: &str = "train_tcn exited with code 1";

    /// U1 (bug-log `#285`) — a held run is `Running` whatever the last run's end.
    #[test]
    fn training_status_is_running_while_a_run_is_held_whatever_the_last_end() {
        let failed = ActivityOutcome::Failed(EXIT_1.to_owned());
        for last in [
            None,
            Some(&ActivityOutcome::Success),
            Some(&failed),
            Some(&ActivityOutcome::Cancelled),
        ] {
            assert_eq!(
                training_status(true, last),
                TrainingStatus::Running,
                "a held run says Training whatever the last end ({last:?})"
            );
        }
    }

    /// U2 (bug-log `#285`; U1's twin, only `held` differs) — with no run held the strip is the
    /// last run's end, or `Idle` if none has ended.
    #[test]
    fn training_status_is_the_last_end_when_no_run_is_held() {
        let failed = ActivityOutcome::Failed(EXIT_1.to_owned());
        for (last, want) in [
            (None, TrainingStatus::Idle),
            (Some(&ActivityOutcome::Success), TrainingStatus::Done),
            (Some(&failed), TrainingStatus::Failed(EXIT_1)),
            (Some(&ActivityOutcome::Cancelled), TrainingStatus::Cancelled),
        ] {
            assert_eq!(
                training_status(false, last),
                want,
                "with no run held the strip is the last end ({last:?})"
            );
        }
    }

    /// U3 (bug-log `#285`) — each status's text is the registered string, the reason included.
    #[test]
    fn training_status_text_is_the_registered_strings() {
        for (status, want) in [
            (TrainingStatus::Idle, "Idle"),
            (TrainingStatus::Running, "Training\u{2026}"),
            (TrainingStatus::Done, "Done"),
            (TrainingStatus::Cancelled, "Cancelled"),
            (
                TrainingStatus::Failed(EXIT_1),
                "Failed: train_tcn exited with code 1",
            ),
        ] {
            assert_eq!(status.text(), want, "the strip's text for {status:?}");
        }
    }

    /// U4 (bug-log `#285`) — a refused launch records `Failed` with the reason its `Training`
    /// activity ends with: the literal prefix, then the spawn error.
    #[test]
    fn a_refused_launch_records_failed_with_the_activitys_reason() {
        let mut state = LabState::default();
        state.training_launch_failed("spawn failed: No such file or directory (os error 2)");
        assert_eq!(
            state.training_status(),
            TrainingStatus::Failed(
                "train_tcn failed to launch: spawn failed: No such file or directory (os error 2)"
            ),
        );
    }

    /// U5 (bug-log `#285`, `#187`: the refusing path writes nothing) — ending a training run
    /// with none held records nothing, from no end and from a recorded one.
    #[test]
    fn ending_a_training_run_with_none_held_records_nothing() {
        let mut state = LabState::default();
        state.end_training_run(ActivityOutcome::Success);
        assert_eq!(
            state.training_status(),
            TrainingStatus::Idle,
            "an end with no run held and no end recorded leaves Idle"
        );
        state.training_launch_failed("x");
        state.end_training_run(ActivityOutcome::Cancelled);
        assert_eq!(
            state.training_status(),
            TrainingStatus::Failed("train_tcn failed to launch: x"),
            "an end with no run held leaves the recorded end"
        );
    }

    /// T-D-4 — `toggle_compare` is idempotent: adding then removing an id
    /// leaves the set unchanged.
    #[test]
    fn toggle_compare_is_idempotent_add_remove() {
        let mut state = LabState::default();
        let s = id("v1.momentum");

        // First add.
        assert!(state.toggle_compare(s.clone()), "first add should succeed");
        assert_eq!(state.compare_len(), 1);
        assert!(state.is_in_compare_set(&s));

        // Second toggle removes.
        assert!(
            state.toggle_compare(s.clone()),
            "second toggle (remove) should return true"
        );
        assert_eq!(state.compare_len(), 0);
        assert!(!state.is_in_compare_set(&s));

        // Set is now empty — same as initial state.
        assert_eq!(state.compare_set().len(), 0);
    }

    /// T-D-4 — `toggle_compare` enforces the 4-cap. The 5th add is a
    /// no-op and returns `false`.
    #[test]
    fn toggle_compare_enforces_4_cap() {
        let mut state = LabState::default();
        for i in 0..4 {
            let added = state.toggle_compare(id(&format!("strat-{i}")));
            assert!(added, "add #{i} should succeed");
        }
        assert_eq!(state.compare_len(), 4);

        // 5th add is cap-hit no-op.
        let cap_hit = !state.toggle_compare(id("strat-overflow"));
        assert!(cap_hit, "5th add should be a cap-hit no-op (return false)");
        assert_eq!(state.compare_len(), 4, "compare set must not grow beyond 4");
    }

    /// T-D-4 — compare set preserves insertion order when an element is
    /// removed from the middle.
    #[test]
    fn toggle_compare_preserves_order_on_mid_remove() {
        let mut state = LabState::default();
        let a = id("a");
        let b = id("b");
        let c = id("c");

        state.toggle_compare(a.clone());
        state.toggle_compare(b.clone());
        state.toggle_compare(c.clone());
        assert_eq!(state.compare_len(), 3);

        // Remove middle element b.
        state.toggle_compare(b.clone());
        assert_eq!(state.compare_len(), 2);

        let slots: Vec<&StrategyId> = state.compare_set().iter().flatten().collect();
        assert_eq!(slots, &[&a, &c], "a and c must remain, in order");
    }

    /// T-D-4 — all Preset labels are non-empty.
    #[test]
    fn preset_labels_non_empty() {
        for p in [
            Preset::Last30d,
            Preset::Last90d,
            Preset::H1_2024,
            Preset::H2_2024,
        ] {
            assert!(!p.label().is_empty(), "empty label for {p:?}");
        }
    }

    /// T-D-4 — all `StrategyFamily` badge labels are non-empty and ≤4 chars.
    #[test]
    fn strategy_family_badges_valid() {
        for f in [
            StrategyFamily::Rule,
            StrategyFamily::Composed,
            StrategyFamily::Llm,
            StrategyFamily::Dl,
            StrategyFamily::Hybrid,
        ] {
            let badge = f.badge_label();
            assert!(!badge.is_empty(), "empty badge for {f:?}");
            assert!(badge.len() <= 4, "badge too long: {f:?} = {badge:?}");
        }
    }

    // ── T-C3.1 — LabDataSource enum ──────────────────────────────────────────

    /// T-C3.1 — Default is Synthetic (H5 / R-NR.8 byte-identity).
    #[test]
    fn lab_data_source_default_is_synthetic() {
        assert_eq!(LabDataSource::default(), LabDataSource::Synthetic);
        let state = LabState::default();
        assert_eq!(state.data_source, LabDataSource::Synthetic);
    }

    /// T-C3.1 / simple-strategies-realdata T0.2 — `LabDataSource` serde
    /// round-trip via JSON (now three-way: Synthetic / Yahoo / Binance).
    #[test]
    fn lab_data_source_serde_round_trip() {
        let cases = [
            (LabDataSource::Synthetic, "\"synthetic\""),
            (LabDataSource::YahooCache, "\"yahoo_cache\""),
            (LabDataSource::BinanceCache, "\"binance_cache\""),
        ];
        for (variant, expected_json) in cases {
            let json = serde_json::to_string(&variant).unwrap();
            assert_eq!(json, expected_json, "wrong JSON for {variant:?}");
            let parsed: LabDataSource = serde_json::from_str(&json).unwrap();
            assert_eq!(parsed, variant, "serde round-trip mismatch for {variant:?}");
        }
    }

    /// T-C3.1 — Clone preserves `data_source` (it is a UI selection, not a handle).
    #[test]
    fn lab_state_clone_preserves_data_source() {
        let state = LabState {
            data_source: LabDataSource::YahooCache,
            ..Default::default()
        };
        let cloned = state.clone();
        assert_eq!(cloned.data_source, LabDataSource::YahooCache);
    }

    // ── bug-log #230: the Custom editor's draft and its commit rule ──────────

    fn custom(start: &str, end: &str) -> DateRange {
        DateRange::Custom {
            start_raw: SmolStr::new(start),
            end_raw: SmolStr::new(end),
        }
    }

    /// A Lab whose committed range is `range`, with no draft.
    fn lab_over(range: DateRange) -> LabState {
        LabState {
            range,
            ..Default::default()
        }
    }

    /// Seed a draft over the committed range directly (not through the classifier), so a probe
    /// of the classifier does not redden the tests whose subject is something else.
    fn seed_draft(lab: &mut LabState, start: &str, end: &str) {
        lab.custom_draft = Some(CustomRangeDraft {
            base: lab.range.clone(),
            start_raw: SmolStr::new(start),
            end_raw: SmolStr::new(end),
        });
    }

    fn shown(lab: &LabState) -> Option<(String, String)> {
        lab.custom_fields()
            .map(|(s, e)| (s.to_string(), e.to_string()))
    }

    fn pair(s: &str, e: &str) -> (String, String) {
        (s.to_owned(), e.to_owned())
    }

    /// S1 — an uncommitted edit is what the fields show and what a Run runs; `range` stays.
    #[test]
    fn an_uncommitted_edit_is_what_the_fields_show_and_what_runs() {
        let committed = custom("2024-01-15", "2024-02-01");
        let mut lab = lab_over(committed.clone());
        let edit = lab.apply_custom_edit(SmolStr::new("2024-01-1"), SmolStr::new("2024-02-01"));
        assert_eq!(edit, CustomEdit::Draft);
        assert_eq!(shown(&lab), Some(pair("2024-01-1", "2024-02-01")));
        assert_eq!(lab.run_range(), custom("2024-01-1", "2024-02-01"));
        assert_eq!(lab.range, committed);
    }

    /// S2 — the `base` belt: a draft of another range is neither shown nor run.
    #[test]
    fn an_edit_of_another_range_is_not_shown() {
        let mut lab = lab_over(custom("2024-01-15", "2024-02-01"));
        seed_draft(&mut lab, "2024-01-1", "2024-02-01");
        assert_eq!(
            shown(&lab),
            Some(pair("2024-01-1", "2024-02-01")),
            "precondition: shown"
        );
        lab.range = custom("2023-01-01", "2023-07-01");
        assert_eq!(shown(&lab), Some(pair("2023-01-01", "2023-07-01")));
        assert_eq!(lab.run_range(), custom("2023-01-01", "2023-07-01"));
    }

    /// S3 — typing back to the committed pair is Clear, and leaves no draft.
    #[test]
    fn an_edit_back_to_the_committed_pair_is_clear() {
        let mut lab = lab_over(custom("2024-01-15", "2024-02-01"));
        assert_eq!(
            lab.classify_custom_edit("2024-01-15", "2024-02-01"),
            CustomEdit::Clear
        );
        seed_draft(&mut lab, "2024-01-1", "2024-02-01");
        assert!(
            lab.custom_draft.is_some(),
            "precondition: an edit is pending"
        );
        let edit = lab.apply_custom_edit(SmolStr::new("2024-01-15"), SmolStr::new("2024-02-01"));
        assert_eq!(edit, CustomEdit::Clear);
        assert!(lab.custom_draft.is_none());
    }

    /// S4 — a keystroke that lands while a preset is selected (a frame drawn before a chip
    /// click in the same batch) is Clear and keeps no draft.
    #[test]
    fn a_keystroke_with_a_preset_selected_leaves_no_draft() {
        let mut lab = lab_over(DateRange::Preset(Preset::H1_2024));
        let edit = lab.apply_custom_edit(SmolStr::new("2024-01-1"), SmolStr::new("2024-02-01"));
        assert_eq!(edit, CustomEdit::Clear);
        assert!(lab.custom_draft.is_none());
        assert_eq!(lab.range, DateRange::Preset(Preset::H1_2024));
    }

    /// S5 — a cloned `LabState` keeps the uncommitted edit (a UI selection, like `range`).
    #[test]
    fn a_cloned_lab_state_keeps_the_uncommitted_edit() {
        let mut lab = lab_over(custom("2024-01-15", "2024-02-01"));
        seed_draft(&mut lab, "2024-01-1", "2024-02-01");
        assert!(
            lab.custom_draft.is_some(),
            "precondition: an edit is pending"
        );
        let cloned = lab.clone();
        assert_eq!(cloned.custom_draft, lab.custom_draft);
        assert_eq!(shown(&cloned), Some(pair("2024-01-1", "2024-02-01")));
    }

    /// S6 — a keystroke commits only a new pair whose two bounds parse.
    #[test]
    fn a_keystroke_commits_only_a_new_pair_whose_bounds_both_parse() {
        let end = "2024-02-01";
        let committed = custom("2024-01-01", end);
        // (start typed, outcome, range after, draft after)
        let rows = [
            ("2024-01-1", CustomEdit::Draft, committed.clone(), true),
            (
                "2024-01-15",
                CustomEdit::Commit,
                custom("2024-01-15", end),
                false,
            ),
            (
                "2024-01-01T00:00:00Z",
                CustomEdit::Commit,
                custom("2024-01-01T00:00:00Z", end),
                false,
            ),
            ("2024-02-30", CustomEdit::Draft, committed.clone(), true),
            ("2024-01-01", CustomEdit::Clear, committed.clone(), false),
        ];
        for (start, outcome, range_after, draft_after) in rows {
            let mut lab = lab_over(committed.clone());
            let edit = lab.apply_custom_edit(SmolStr::new(start), SmolStr::new(end));
            assert_eq!(edit, outcome, "{start:?}: outcome");
            assert_eq!(lab.range, range_after, "{start:?}: range after");
            assert_eq!(
                lab.custom_draft.is_some(),
                draft_after,
                "{start:?}: draft after"
            );
        }
    }

    /// S7 — `set_range` drops an uncommitted edit, even for the range the edit started from.
    #[test]
    fn set_range_drops_an_uncommitted_edit_even_for_the_same_range() {
        let mut lab = lab_over(custom("2024-01-15", "2024-02-01"));
        seed_draft(&mut lab, "2024-01-1", "2024-02-01");
        assert_eq!(
            shown(&lab),
            Some(pair("2024-01-1", "2024-02-01")),
            "precondition: shown"
        );
        lab.set_range(lab.range.clone());
        assert!(lab.custom_draft.is_none());
        assert_eq!(shown(&lab), Some(pair("2024-01-15", "2024-02-01")));
    }

    // ── T-D-16 proptest: cap holds under randomised add/remove sequences ──────
    //
    // proptest generates 100 random sequences of 0/1 operations (0 = toggle
    // the strategy at `index % 4`, 1 = toggle a random other strategy) and
    // verifies the compare set never exceeds `COMPARE_SET_CAP`.
    //
    // Using deterministic `prop_compose!` + `just`-seeded generation keeps
    // CI bit-identical across hosts (no OS RNG).

    proptest::proptest! {
        /// T-D-16 — compare set length never exceeds COMPARE_SET_CAP under
        /// up to 100 random toggle operations on a universe of 8 strategy IDs.
        #[test]
        fn prop_compare_set_never_exceeds_cap(
            ops in proptest::collection::vec(0usize..8usize, 0..100usize),
        ) {
            let strategies: Vec<StrategyId> = (0..8)
                .map(|i| id(&format!("strat-{i}")))
                .collect();
            let mut state = LabState::default();
            for strat_idx in ops {
                let _ = state.toggle_compare(strategies[strat_idx].clone());
                proptest::prop_assert!(
                    state.compare_len() <= COMPARE_SET_CAP,
                    "compare set exceeded cap: len={} cap={}",
                    state.compare_len(),
                    COMPARE_SET_CAP
                );
            }
        }
    }
}
