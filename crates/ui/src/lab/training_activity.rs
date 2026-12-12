//! The binary's `Training` activity (cockpit-activity-status-bar T-D-N9, approach A: held on the
//! iced side), moved out of `bin/cockpit_live.rs` by bug-log `#263` so that a test drives the
//! code the binary runs (`AppState` cannot be built in a test, ADR-0048 K3 #6). The binary hands
//! [`TrainingActivity::hold`] the handle `spawn_training_run` started and calls
//! [`TrainingActivity::observe`] once per message the door at the top of its `update` admits:
//! every message but a `LabRunRequested` while a Lab run is in flight, which it drops first
//! (bug-log `#279`).
//!
//! A launch the OS refuses never reaches `hold`: `spawn_training_run` ends the activity it
//! started through `end_failed_launch` before it returns the `Err` (bug-log `#283`). So every
//! outcome this crate chooses for the `Training` activity is applied here; Drop's own defaults
//! (a panic, a holder dropped while it holds a handle) stay `agent`'s (ADR-0042 D1.3).
use crate::lab::run_activity::end_activity;
use crate::lab::trainer::training_exit_outcome;
use crate::state::Message;
use trading_core::ActivityOutcome;

/// The in-flight training run's `Training` activity. `None` when no run is held.
#[derive(Default)]
pub struct TrainingActivity {
    handle: Option<agent::ActivityHandle>,
    /// Training-event rows seen since [`TrainingActivity::hold`]: the tick's `current`.
    events: u64,
}

impl TrainingActivity {
    /// Hold the `Training` activity `spawn_training_run` started for a new run (`None` when no
    /// bus was given). A handle still held is dropped here and ends `Success`; that is
    /// unreachable, because the binary spawns only while `training_inflight` is `None` and every
    /// path that clears it ends the activity first.
    pub fn hold(&mut self, handle: Option<agent::ActivityHandle>) {
        self.handle = handle;
        self.events = 0;
    }

    /// `TrainingEventsRefreshed` ticks the activity with the run's cumulative row count.
    /// `TrainingCancelPressed` ends it `Cancelled` at the press. `TrainingExited` ends it by the
    /// exit status ([`training_exit_outcome`]). The first end takes the handle, so a Cancel and
    /// a natural exit never end one run twice (bug-log `#263`). Other messages are ignored.
    pub fn observe(&mut self, msg: &Message) {
        match msg {
            Message::TrainingEventsRefreshed(rows) => self.tick(rows.len()),
            Message::TrainingCancelPressed => self.cancel(),
            Message::TrainingExited(status) => self.exit(*status),
            _ => {}
        }
    }

    /// `true` while a run's activity is held.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.handle.is_some()
    }

    fn tick(&mut self, rows: usize) {
        if rows == 0 {
            return;
        }
        if let Some(held) = &self.handle {
            self.events = self
                .events
                .saturating_add(u64::try_from(rows).unwrap_or(u64::MAX));
            held.tick(self.events);
        }
    }

    fn cancel(&mut self) {
        if let Some(cancelled) = self.handle.take() {
            cancelled.cancel();
        }
    }

    fn exit(&mut self, status: std::process::ExitStatus) {
        if let Some(exited) = self.handle.take() {
            end_activity(exited, training_exit_outcome(status));
        }
    }
}

/// End the `Training` activity of a launch the OS refused (bug-log `#283`; ADR-0042
/// § Changelog): `Failed` with the spawn error
/// ([`crate::strings::fmt_training_launch_failed_reason`]). `spawn_training_run` calls this on
/// its spawn's `Err`, before it returns the `Err`, so a failed launch is never held and never
/// ends `Success` (Drop's default, ADR-0042 D1.3).
pub(crate) fn end_failed_launch(launch: agent::ActivityHandle, error: &str) {
    let reason = crate::strings::fmt_training_launch_failed_reason(error);
    end_activity(launch, ActivityOutcome::Failed(reason));
}
