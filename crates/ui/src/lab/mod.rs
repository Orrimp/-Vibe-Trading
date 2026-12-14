//! Lab feature module — ui-rethink-phase-a-lab.
//!
//! Houses all Lab-screen-specific logic that is not a widget or a screen
//! view: state shape, cold-start defaults, persistence (M-FINAL), equity
//! loader (M2), and the backtest runner glue (M2.5).
//!
//! Module layout per Design § 1:
//!
//! ```text
//! lab/
//! ├── mod.rs           — this file, re-exports
//! ├── state.rs         — LabState struct + ops (T-D-4)
//! ├── universe.rs      — XRP-first pair ordering (T-D-8)
//! ├── equity_loader.rs — cached-report scanner (M2 / T-D-10)
//! ├── defaults.rs      — cold-start constant (M-FINAL / T-D-17)
//! ├── persistence.rs   — JSON read/write + debounce (M-FINAL / T-D-17)
//! ├── run_activity.rs  — the binary's `LabRun` activity lifecycle (`live`; bug-log `#224`)
//! ├── run_mirror.rs    — a Lab run's result, keyed to the tuple it was requested for (bug-log `#246`)
//! ├── runner.rs        — ADR-0030 invocation glue (M2.5 / T-D-14)
//! └── training_activity.rs — the binary's `Training` activity lifecycle (`live`; bug-log `#263`)
//! ```

/// cockpit-activity-status-bar v0.1.0 Wave B (T-D-N4) — UI-side activity tape.
/// Tracks in-flight background ops; consumed by `widgets::activity_tape`.
pub mod activity;
/// lab-yahoo-realdata Wave D-followup (T-D2) — Yahoo cache freshness probe.
pub mod cache_state;
pub mod defaults;
pub mod equity_loader;
pub mod persistence;
/// cockpit-training-control T-D-N14 — cross-platform PID liveness check.
pub mod pid_alive;
/// lab-end-to-end-v2 Wave D-4 T-AR-6 — LabProgressRecipe subscription.
/// Streams backtest progress events from tokio mpsc into the iced update loop.
pub mod progress;
/// cockpit-activity-status-bar T-D-N8 / bug-log `#224` — the binary's `LabRun` activity:
/// started on `LabRunRequested`, then ticked, cancelled or ended by the run's classified outcome.
/// Gated behind `live` because the handle is `agent`'s.
#[cfg(feature = "live")]
pub mod run_activity;
/// bug-log `#246` (ADR-0055 D10) — a Lab run's in-memory result, keyed to the tuple the run was
/// requested for; the binary calls `LabRunMirror::observe` once per message but a
/// `LabRunRequested` while a Lab run is in flight (bug-log `#279`). Ungated.
pub mod run_mirror;
pub mod runner;
pub mod state;
pub mod trainer;
/// cockpit-activity-status-bar T-D-N9 / bug-log `#263` — the binary's `Training` activity:
/// handed the handle `spawn_training_run` started, then ticked, cancelled or ended by the
/// exit status, or, for a spawn that fails, ended `Failed` by `end_failed_launch` (bug-log
/// `#283`). Gated behind `live` because the handle is `agent`'s.
#[cfg(feature = "live")]
pub mod training_activity;
/// cockpit-training-pressed-wiring v0.1.0 T-D-N3 — TrainingLogRecipe subscription.
/// Streams a training run's output (`TrainingOutput`: its log lines, then its exit) into the
/// iced update loop.
pub mod training_log;
/// cockpit-training-control T-D-N11 — 1 Hz audit-DB poller subscription.
/// Gated behind `live` because it requires the `audit` crate + `async-stream`.
#[cfg(feature = "live")]
pub mod training_subscription;
pub mod universe;

pub use equity_loader::{
    EquityCache, EquityLoadError, Fidelity, LabEquitySeries, LabTuple, SmaWindows,
};
pub use state::{COMPARE_SET_CAP, DateRange, LabState, Preset, StrategyFamily};
