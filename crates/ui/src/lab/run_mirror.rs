//! A Lab run's in-memory result (`RunReportMirror`), keyed to the tuple the run was REQUESTED for
//! (bug-log `#246`, ADR-0055 D10). Moved out of `bin/cockpit_live.rs`, which keyed it to the tuple
//! on screen when the run COMPLETED, so that a test drives the code the binary runs (`AppState`
//! cannot be built in a test, ADR-0048 K3 #6; the bug-log `#224` `run_activity` shape). The
//! binary calls [`LabRunMirror::observe`] once per message the door at the top of its `update`
//! admits (every message but a `LabRunRequested` while a Lab run is in flight, which it drops
//! first; bug-log `#279`), before `state::update`, and dispatches the message it returns.
use std::sync::Arc;

use time::OffsetDateTime;

use crate::lab::equity_loader::LabTuple;
use crate::lab::runner::{LabRunId, RunReportMirror, RunSummary};
use crate::lab::state::LabState;
use crate::state::Message;

/// The tuple of the Lab run in flight: captured at `LabRunRequested`, released at its
/// `LabRunCompleted`. `None` when no run is held.
#[derive(Debug, Default)]
pub struct LabRunMirror {
    requested: Option<LabTuple>,
}

impl LabRunMirror {
    /// `LabRunRequested` captures the tuple on screen ([`LabState::tuple`]) from the `LabState`
    /// `runner::lab_run_config` builds the run from. `LabRunCompleted(Ok)` stores the run's result
    /// under that tuple, whatever is on screen now: the last result becomes the previous one
    /// (lab-end-to-end-v2 T-AR-1), and the Lab draws the new one only while its tuple is on
    /// screen ([`LabState::last_run_on_screen`]). It returns `LabRunMarkersLoaded` (the fills
    /// and the result's [`LabRunId`]) for the caller to dispatch (T-D1.5) when the run has
    /// fills and its selection is on screen (its tuple, whatever SMA windows: bug-log `#276`,
    /// `LabTuple::same_selection`); the Lab draws those markers only while this result is the
    /// one on screen (`Cockpit::chart_markers_on_screen`, bug-log `#275`), so a run completed
    /// under other windows of its selection draws its fills when its windows come back.
    /// `LabRunCompleted(Err)` stores nothing (R2.3).
    /// Both completions release the tuple; a completion with none stores nothing. Every other
    /// message is ignored. `now` is called only when a result is stored.
    ///
    /// One tuple is held, and a second `LabRunRequested` before a completion would overwrite it
    /// with the tuple on screen at that message; the first completion to arrive would take it.
    /// `cockpit_live` never passes one: it drops a `LabRunRequested` while a run is in flight
    /// before calling `observe` (`runner::is_lab_run_request_while_in_flight`, bug-log `#279`),
    /// so the held tuple is the in-flight run's from its request to its completion.
    #[must_use]
    pub fn observe(
        &mut self,
        lab: &mut LabState,
        msg: &Message,
        now: impl FnOnce() -> OffsetDateTime,
    ) -> Option<Message> {
        match msg {
            Message::LabRunRequested => {
                self.requested = lab.tuple();
                None
            }
            Message::LabRunCompleted(outcome) => {
                let requested = self.requested.take();
                match (outcome, requested) {
                    (Ok(summary), Some(tuple)) => store_result(lab, summary, tuple, now()),
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

/// Store `summary` under `tuple` with a new [`LabRunId`] (prev ← last, last ← the new mirror);
/// return its fills with that id as `LabRunMarkersLoaded` when it has some and `tuple`'s
/// selection is on screen (bug-log `#275`; `#276`: an SMA window edit made while the run was in
/// flight hides the result but does not lose its fills, which the run-id gate hides with it and
/// shows again when the windows come back). The fills go to the run's own slot and leave the
/// live ledger's (`Cockpit::chart_run_markers`, bug-log `#338`). A run with no fills returns
/// nothing: while its result is on screen the gate draws no fills, not the ledger's and not an
/// earlier run's (`Cockpit::chart_markers_on_screen`, bug-log `#337`, ADR-0055 D10.11).
fn store_result(
    lab: &mut LabState,
    summary: &RunSummary,
    tuple: LabTuple,
    generated_at: OffsetDateTime,
) -> Option<Message> {
    let of_selection = lab.tuple().is_some_and(|t| t.same_selection(&tuple));
    let run_id = LabRunId::mint();
    let mirror = RunReportMirror {
        run_id,
        tuple,
        equity_series: Arc::new(summary.equity_series.clone()),
        kpis: summary.kpis.clone(),
        generated_at,
        bars: Arc::clone(&summary.bars),
        // lab-polish-round-2 R1: already filtered to the run's symbol by the runner.
        position_curve: Arc::new(summary.position_curve.clone()),
    };
    lab.prev_run_report = lab.last_run_report.replace(mirror);
    (of_selection && !summary.fills.is_empty()).then(|| Message::LabRunMarkersLoaded {
        run: run_id,
        fills: summary.fills.clone(),
    })
}
