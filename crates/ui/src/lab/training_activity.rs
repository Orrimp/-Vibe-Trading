//! The binary's `Training` activity (cockpit-activity-status-bar T-D-N9, approach A: held on the
//! iced side), moved out of `bin/cockpit_live.rs` by bug-log `#263` so that a test drives the
//! code the binary runs (`AppState` cannot be built in a test, ADR-0048 K3 #6). The binary hands
//! [`TrainingActivity::hold`] the handle `spawn_training_run` started and calls
//! [`TrainingActivity::observe`] once per message.
use crate::lab::run_activity::end_activity;
use crate::lab::trainer::training_exit_outcome;
use crate::state::Message;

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
