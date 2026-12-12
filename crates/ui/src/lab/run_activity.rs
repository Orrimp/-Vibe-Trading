//! The binary's `LabRun` activity (cockpit-activity-status-bar T-D-N8, approach A: held on the
//! iced side), moved out of `bin/cockpit_live.rs` by bug-log `#224` so that a test drives the
//! code the binary runs (`AppState` cannot be built in a test, ADR-0048 K3 #6). The binary calls
//! [`LabRunActivity::start`] on `LabRunRequested` and [`LabRunActivity::observe`] once per message
//! the door at the top of its `update` admits: every message but a `LabRunRequested` while a Lab
//! run is in flight, which it drops first (bug-log `#279`).
use trading_core::ActivityOutcome;

use crate::lab::runner::{LabRunConfig, LabRunResult, preload_notice};
use crate::state::Message;

/// The in-flight Lab run's `LabRun` activity. `None` when no run is held.
#[derive(Default)]
pub struct LabRunActivity {
    handle: Option<agent::ActivityHandle>,
}

impl LabRunActivity {
    /// Start the run's `LabRun` activity, labelled `Backtest <strategy> · <symbol> · <window>`.
    /// A handle still held is dropped here and ends `Success`, as before `#224`. `cockpit_live`
    /// never calls `start` with one held: it drops a `LabRunRequested` while a run is in flight
    /// before anything reads it (bug-log `#279`). The disabled Run button alone did not ensure
    /// that, because one event batch can deliver a second press before the view is rebuilt.
    pub fn start(&mut self, sender: &agent::activity::ActivitySender, cfg: &LabRunConfig) {
        let label = crate::strings::fmt_lab_run_activity_label(
            &cfg.strategy_id,
            &cfg.symbol,
            &cfg.range_label(),
        );
        self.handle = Some(sender.start(agent::activity::ActivityKind::LabRun, label));
    }

    /// `LabRunProgress` ticks the activity. `LabRunStopRequested` ends it `Cancelled` at the
    /// press (bug-log `#215`). `LabRunCompleted` ends it by the run's classified outcome
    /// ([`preload_notice::activity_outcome`]). Every other message is ignored.
    pub fn observe(&mut self, msg: &Message) {
        match msg {
            Message::LabRunProgress(p) => self.tick(p.current_bar),
            Message::LabRunStopRequested => self.stop(),
            Message::LabRunCompleted(outcome) => self.complete(outcome),
            _ => {}
        }
    }

    /// `true` while a run's activity is held.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.handle.is_some()
    }

    fn tick(&self, current_bar: usize) {
        if let Some(held) = &self.handle {
            held.tick(u64::try_from(current_bar).unwrap_or(u64::MAX));
        }
    }

    fn stop(&mut self) {
        if let Some(stopped) = self.handle.take() {
            stopped.cancel();
        }
    }

    fn complete(&mut self, outcome: &LabRunResult) {
        if let Some(done) = self.handle.take() {
            let end = match outcome {
                Ok(_) => ActivityOutcome::Success,
                Err(e) => preload_notice::activity_outcome(e),
            };
            end_activity(done, end);
        }
    }
}

/// End `handle` with `outcome`: dropping it emits `End(<outcome>)` (ADR-0042 D1.3).
pub(crate) fn end_activity(handle: agent::ActivityHandle, outcome: ActivityOutcome) {
    match outcome {
        ActivityOutcome::Success => {}
        ActivityOutcome::Cancelled => handle.cancel(),
        ActivityOutcome::Failed(reason) => handle.fail(reason),
    }
    drop(handle);
}
