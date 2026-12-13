//! bug-log #244 (ADR-0060 § D6, ADR-0062 § D4 and ADR-0070 § D4/D6/D11 as amended): a
//! forward plan draws only under the launch it answers.
//!
//! ## What this file pins
//!
//! `update` records every forward launch (a bake-off that crowns a row, by
//! `ui::state::crowned_launch`, or "Use this config") under a ticket, with its
//! provenance, and holds the plan `Loading` until that launch's own plan lands. The
//! binary sends the launch under that ticket (`ui::live::send_forward_launch`); the
//! agent echoes it on the plan (`ForwardPlan::launch_id`, `ForwardLaunchReply::Planned`)
//! or returns it on a refusal (`ForwardLaunchReply::Refused`), which `update` answers by
//! restoring what the newest launch fell back to, under that thing's own provenance, with
//! a Warning toast.
//!
//! - K1 [`a_late_crowned_plan_waits_under_a_fresh_promotion`]: ordering 2 (a crowned launch,
//!   then a promotion while it is in flight). A plan answering ticket 0 (never minted) does
//!   not land; the late crowned plan is held under the promotion and kept as the running
//!   plan; the tuned plan lands. Pair (`#161`): the same crowned view delivered under the
//!   promotion's ticket is shown.
//! - K2 [`a_crowned_launch_holds_the_tuned_plan_until_its_own_plan_lands`]: ordering 1 (a
//!   promotion, then a crowned launch). The crowned launch clears the promotion and holds
//!   `Loading`; a duplicate tuned plan is ignored; the crowned plan lands and exports. Pair:
//!   an uncrowned bake-off records nothing and keeps the tuned plan.
//! - K3 [`a_refused_launch_restores_the_running_plan_with_its_own_provenance`]: (a) ordering 1
//!   refused, (b)/(b′) ordering 2 refused, (c) a superseded refusal, (d) an unknown ticket,
//!   (e) a cold first launch refused (research mode's shape), (f) the newest launch refused
//!   while an older one waits; and the toast copy is registered.
//! - K4 [`an_answer_retires_the_launches_it_outlived`]: an answer retires every older
//!   launch; a late answer to a retired launch is ignored.
//! - K5 [`only_a_crowning_bakeoff_or_a_promotion_records_a_launch`]: what records a launch
//!   and what does not, and `crowned_launch` itself.
//! - K6 [`a_closed_plan_channel_refuses_every_launch_in_flight`] (review round R2): when the
//!   agent side ends, `ForwardLaunchChannelClosed` retires every launch in flight with one
//!   toast; with nothing in flight it changes nothing.
//! - R1 `the_reply_relay_carries_each_echoed_ticket` (cfg `live`): the plan channel's
//!   replies become `ForwardPlanReceived` / `ForwardLaunchRefused` under the echoed ticket,
//!   then one `ForwardLaunchChannelClosed` when the sender drops.
//! - R2 `the_dispatch_sends_only_the_recorded_launch_under_its_ticket` (cfg `live`): the
//!   binary's dispatch sends exactly the launch `update` recorded, stamped with its ticket,
//!   and refuses it through `update` when it cannot be sent.
//! - R3 `a_paper_run_starts_only_when_its_launch_is_sent` (cfg `live`, review round R1):
//!   `ui::live::launch_forward_paper_run` returns `ForwardPaperTradeStarted` only for a sent
//!   launch, so a refused one keeps the running plan's budget and FX note.
//! - W1 [`cockpit_live_sends_forward_launches_only_through_the_dispatch`]: the binary's
//!   wiring (`#190`): two dispatch sites inside `update_inner`, after `update`, by the one
//!   predicate, through the one helper, and no write to the launches or their provenance.
//! - W2 [`the_agent_answers_every_launch_it_cannot_run_with_its_ticket`]: the agent's wiring:
//!   the supervisor sends a refusal for a failed build, sends its plan as `Planned`, and the
//!   research arm spawns the refuser.
//!
//! The pixel layer is LR-244 (`forward_plan_populated_render.rs::
//! a_plan_draws_only_under_the_launch_it_answers`, macOS) and LR-244b
//! (`a_refused_launch_keeps_the_running_plans_budget_line`). The agent's echo is pinned by
//! `crates/agent/tests/forward_launch_echo.rs` A1/A2, the runtime's answers by A3, and the
//! refuser's behaviour by
//! `agent::runtime::tests::research_mode_refuses_every_forward_launch_with_its_ticket`.
//!
//! ## How state is driven
//!
//! Every cockpit starts at `Cockpit::new()` and changes only through `ui::state::update`
//! (R2 through `ui::live::send_forward_launch`, R3 through `launch_forward_paper_run`, which
//! call it). A ticket is read with
//! `latest_ticket()` right after the message that records it, the way the binary reads it,
//! and every such read asserts a `seed:` that the message recorded a new launch. Tests
//! assert correlation outcomes, never ticket values. Expected values are derived from the
//! inputs (the fixture mirror, the grid, the params). No clock is read: R1 sends every reply
//! before it reads and then drops the sender; R2 uses `try_send` / `try_recv`.
//!
//! No `cfg` on the file: K1-K6, W1 and W2 run on both CI legs. R1-R3 sit under
//! `#[cfg(feature = "live")]`, a default ui feature on both legs, so the target lists 11
//! tests there and 8 without `live`; `scripts/ci_test_target_counts.py` declares 11 on each
//! leg, which turns a cfg-dropped R1-R3 into a CI failure.

#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "source_guard/mod.rs"]
mod source_guard;

use smol_str::SmolStr;
use trading_core::{Money, Usdt};
use ui::forward_plan::{
    ForwardLaunch, ForwardLaunchTicket, ForwardPlanView, ForwardRefusal, LandedForwardPlan,
};
use ui::leaderboard::{BakeoffReportMirror, LeaderboardLookback};
use ui::screens::forward_plan::crowned_export_pair;
use ui::state::{Cockpit, ForwardPromotion, Message, PanelState, ToastSeverity, update};
use ui::strings::FORWARD_LAUNCH_REFUSED;
use ui::tune::{PromoteParams, TuneFamily};

// ── Helpers ─────────────────────────────────────────────────────────────────────

/// The stock bake-off: BTCUSDT, 2024 H1, crowned `v0.sma`.
fn stock() -> BakeoffReportMirror {
    ui::fixtures::fake_bakeoff_report_mirror()
}

/// The stock bake-off with no crown: the same rows, `crowned = None`.
fn uncrowned() -> BakeoffReportMirror {
    let mut report = stock();
    report.crowned = None;
    report
}

/// The plan `report`'s crowned launch carries.
fn crowned_view(report: &BakeoffReportMirror) -> ForwardPlanView {
    ui::fixtures::fake_forward_plan_crowned_by(report).expect("the bake-off crowns a row")
}

/// The tuned plan a `Sma{10,20}` promotion lands (`v0.5.sma`, the tuned rules, no
/// confidence): the promoted fixture's `Ready` view.
fn tuned_view() -> ForwardPlanView {
    let PanelState::Ready(view) = ui::fixtures::fake_cockpit_forward_plan_promoted()
        .forward_plan_screen_state
        .plan
    else {
        panic!("fixture: the promoted cockpit carries a Ready tuned plan");
    };
    view
}

/// The SMA grid every promotion here lands, swept on BTCUSDT.
fn grid() -> ui::tune::SweepReportMirror {
    let mut grid = ui::fixtures::fake_sweep_report_mirror();
    grid.coin = SmolStr::new("BTCUSDT");
    grid
}

/// The promotion `promote` makes, derived from what it sends.
fn want_promotion() -> ForwardPromotion {
    ForwardPromotion {
        strategy_id: trading_core::StrategyId::new("v0.5.sma"),
        coin: trading_core::Symbol::new("BTCUSDT"),
        params: PromoteParams::Sma {
            fast_len: 10,
            slow_len: 20,
        },
        window_label: grid().range_label,
    }
}

/// The budget the crowned fixtures are sized for (€200 ≈ 200 USDT).
fn budget() -> Money<Usdt> {
    Money::<Usdt>::from_decimal(rust_decimal::Decimal::from(200))
}

/// Apply `msg`, which must record a NEW launch, and return its ticket (`seed:`).
fn record(c: &mut Cockpit, msg: Message, what: &str) -> ForwardLaunchTicket {
    let before = c.forward_plan_screen_state.latest_ticket();
    update(c, msg);
    let ticket = c
        .forward_plan_screen_state
        .latest_ticket()
        .unwrap_or_else(|| panic!("seed: {what} recorded a launch"));
    assert_ne!(
        Some(ticket),
        before,
        "seed: {what} recorded a NEW launch (the latest ticket moved)"
    );
    ticket
}

/// The stock bake-off lands; its crowned launch is recorded.
fn crown(c: &mut Cockpit) -> ForwardLaunchTicket {
    record(
        c,
        Message::BakeoffRunCompleted(Ok(stock())),
        "the crowned bake-off",
    )
}

/// "Tune…" (SMA, BTCUSDT, 2024 H1), Run, the grid lands, "Use this config" `Sma{10,20}`;
/// the promotion's launch is recorded.
fn promote(c: &mut Cockpit) -> ForwardLaunchTicket {
    update(
        c,
        Message::OpenTuneEditor {
            family: TuneFamily::Sma,
            coin: trading_core::Symbol::new("BTCUSDT"),
            lookback: LeaderboardLookback::H1_2024,
        },
    );
    update(c, Message::SweepRunRequested);
    update(c, Message::SweepRunCompleted(Ok(grid())));
    record(
        c,
        Message::PromoteSweptConfig(PromoteParams::Sma {
            fast_len: 10,
            slow_len: 20,
        }),
        "the promotion",
    )
}

fn land(c: &mut Cockpit, ticket: ForwardLaunchTicket, view: ForwardPlanView) {
    update(c, Message::ForwardPlanReceived(ticket, view));
}

fn refuse(c: &mut Cockpit, ticket: ForwardLaunchTicket) {
    update(c, Message::ForwardLaunchRefused(ticket));
}

fn started(c: &mut Cockpit) {
    update(c, Message::ForwardPaperTradeStarted(budget(), None));
}

fn is_loading(c: &Cockpit) -> bool {
    matches!(c.forward_plan_screen_state.plan, PanelState::Loading)
}

fn is_ready(c: &Cockpit, view: &ForwardPlanView) -> bool {
    matches!(&c.forward_plan_screen_state.plan, PanelState::Ready(v) if v == view)
}

fn is_empty(c: &Cockpit) -> bool {
    matches!(c.forward_plan_screen_state.plan, PanelState::Empty)
}

/// The forward plan as a comparable value (`PanelState` has no `PartialEq`).
fn plan_key(c: &Cockpit) -> (&'static str, Option<ForwardPlanView>) {
    match &c.forward_plan_screen_state.plan {
        PanelState::Empty => ("Empty", None),
        PanelState::Loading => ("Loading", None),
        PanelState::Ready(v) => ("Ready", Some(v.clone())),
        PanelState::Error(_) => ("Error", None),
    }
}

/// A one-line description of the forward plan and its provenance, for failure messages.
fn describe(c: &Cockpit) -> String {
    let plan = match &c.forward_plan_screen_state.plan {
        PanelState::Empty => "Empty".to_string(),
        PanelState::Loading => "Loading".to_string(),
        PanelState::Ready(v) => format!("Ready({} {:?})", v.strategy, v.rule),
        PanelState::Error(e) => format!("Error({e})"),
    };
    format!(
        "plan {plan}, promotion {:?}, in flight {:?}, toasts {}",
        c.pending_forward_promotion
            .as_ref()
            .map(|p| p.strategy_id.0.as_str()),
        tickets(c),
        c.toast_queue.len()
    )
}

fn tickets(c: &Cockpit) -> Vec<ForwardLaunchTicket> {
    c.forward_plan_screen_state
        .in_flight()
        .iter()
        .map(|l| l.ticket)
        .collect()
}

/// Exactly one toast was added since `before`, a Warning reading `FORWARD_LAUNCH_REFUSED`.
fn one_refusal_toast(c: &Cockpit, before: usize) -> bool {
    c.toast_queue.len() == before + 1
        && c.toast_queue.back().is_some_and(|t| {
            t.severity == ToastSeverity::Warning && t.message.as_str() == FORWARD_LAUNCH_REFUSED
        })
}

#[derive(Default)]
struct Fails(Vec<String>);

impl Fails {
    fn check(&mut self, ok: bool, what: impl FnOnce() -> String) {
        if !ok {
            self.0.push(what());
        }
    }

    fn report(self, test: &str) {
        assert!(
            self.0.is_empty(),
            "{test}: {} failure(s):\n  {}",
            self.0.len(),
            self.0.join("\n  ")
        );
    }
}

// ── K1 ──────────────────────────────────────────────────────────────────────────

/// **K1 (bug-log #244, ordering 2).** A crowned launch (`t1`), then "Use this config"
/// while it is in flight (`t2`).
///
/// 1. The crowned launch holds the plan `Loading` under no promotion.
/// 2. A plan answering ticket 0 while `t1` is in flight does not land (no plan, no running
///    plan): 0 is never minted, so an unstamped plan never lands on a real launch.
/// 3. The promotion records `t2 != t1`: `Loading` under the promotion.
/// 4. `t1`'s crowned plan lands late: held (`Loading`, the promotion unchanged, nothing
///    exportable) and kept as the running plan, with no promotion.
/// 5. `t2`'s tuned plan lands: `Ready(tuned)` under the promotion.
///
/// Pair (`#161`): the same steps 1 and 3, then the same crowned view under `t2` instead of
/// `t1`, is shown (`Ready(crowned)` under the promotion, E1 (d)'s identical-view state):
/// only the ticket differs, and the outcome differs.
#[test]
fn a_late_crowned_plan_waits_under_a_fresh_promotion() {
    let mut k = Fails::default();
    let crowned = crowned_view(&stock());
    let tuned = tuned_view();
    let want = Some(want_promotion());

    let mut c = Cockpit::new();
    let t1 = crown(&mut c);
    k.check(
        is_loading(&c) && c.pending_forward_promotion.is_none(),
        || {
            format!(
                "K1 (1) precondition: the crowned launch holds Loading under no promotion; {}",
                describe(&c)
            )
        },
    );
    land(&mut c, ForwardLaunchTicket::from_raw(0), crowned.clone());
    k.check(
        is_loading(&c)
            && c.pending_forward_promotion.is_none()
            && c.forward_plan_screen_state.landed().is_none(),
        || {
            format!(
                "K1 (2): a plan answering ticket 0 (never minted) must not land while t1 is in \
                 flight; {}, landed {:?}",
                describe(&c),
                c.forward_plan_screen_state
                    .landed()
                    .map(|l| &l.view.strategy)
            )
        },
    );
    let t2 = promote(&mut c);
    k.check(t2 != t1, || {
        "K1 (3): the promotion's ticket must differ from t1".into()
    });
    k.check(
        is_loading(&c) && c.pending_forward_promotion == want,
        || format!("K1 (3): Loading under the promotion; {}", describe(&c)),
    );
    land(&mut c, t1, crowned.clone());
    let held = LandedForwardPlan {
        view: crowned.clone(),
        promotion: None,
    };
    k.check(
        is_loading(&c)
            && c.pending_forward_promotion == want
            && crowned_export_pair(&c).is_none()
            && c.forward_plan_screen_state.landed() == Some(&held),
        || {
            format!(
                "K1 (4) #244: t1's late crowned plan must be held under the promotion (Loading, \
                 promotion kept, nothing exportable) and kept as the running plan; {}, landed {:?}",
                describe(&c),
                c.forward_plan_screen_state.landed()
            )
        },
    );
    land(&mut c, t2, tuned.clone());
    k.check(
        is_ready(&c, &tuned) && c.pending_forward_promotion == want,
        || {
            format!(
                "K1 (5): t2's tuned plan lands under the promotion; {}",
                describe(&c)
            )
        },
    );

    // The pair: only the ticket differs.
    let mut d = Cockpit::new();
    let _ = crown(&mut d);
    let u2 = promote(&mut d);
    land(&mut d, u2, crowned.clone());
    k.check(
        is_ready(&d, &crowned) && d.pending_forward_promotion == want,
        || {
            format!(
                "K1 pair: the crowned view under the promotion's own ticket is shown; {}",
                describe(&d)
            )
        },
    );
    k.report("K1");
}

// ── K2 ──────────────────────────────────────────────────────────────────────────

/// **K2 (bug-log #244, ordering 1).** A promotion (`t1`) whose tuned plan landed, then a
/// crowned bake-off (`t2`).
///
/// 2. The crowned launch clears the promotion and holds `Loading`; nothing exportable.
/// 3. A duplicate `t1` tuned plan is ignored.
/// 4. The launch's budget, then `t2`'s crowned plan: `Ready(crowned)`, no promotion,
///    exportable.
///
/// Pair: at step 2, the same bake-off with `crowned = None` records no launch (the latest
/// ticket is unchanged) and keeps `Ready(tuned)` under the promotion.
#[test]
fn a_crowned_launch_holds_the_tuned_plan_until_its_own_plan_lands() {
    let mut k = Fails::default();
    let crowned = crowned_view(&stock());
    let tuned = tuned_view();
    let want = Some(want_promotion());

    let mut c = Cockpit::new();
    let t1 = promote(&mut c);
    land(&mut c, t1, tuned.clone());
    assert!(
        is_ready(&c, &tuned) && c.pending_forward_promotion == want,
        "seed: the tuned plan is on screen under the promotion; {}",
        describe(&c)
    );
    let t2 = crown(&mut c);
    k.check(
        is_loading(&c)
            && c.pending_forward_promotion.is_none()
            && crowned_export_pair(&c).is_none(),
        || {
            format!(
                "K2 (2) #244: the crowned launch must clear the promotion and hold Loading (not \
                 the crowned header over the tuned plan); {}",
                describe(&c)
            )
        },
    );
    land(&mut c, t1, tuned.clone());
    k.check(
        is_loading(&c) && c.pending_forward_promotion.is_none(),
        || {
            format!(
                "K2 (3): a duplicate t1 plan must be ignored; {}",
                describe(&c)
            )
        },
    );
    started(&mut c);
    land(&mut c, t2, crowned.clone());
    k.check(
        is_ready(&c, &crowned)
            && c.pending_forward_promotion.is_none()
            && crowned_export_pair(&c).is_some(),
        || {
            format!(
                "K2 (4): t2's crowned plan lands, no promotion, exportable; {}",
                describe(&c)
            )
        },
    );

    // The pair: an uncrowned bake-off records nothing.
    let mut d = Cockpit::new();
    let u1 = promote(&mut d);
    land(&mut d, u1, tuned.clone());
    let before = d.forward_plan_screen_state.latest_ticket();
    update(&mut d, Message::BakeoffRunCompleted(Ok(uncrowned())));
    k.check(
        d.forward_plan_screen_state.latest_ticket() == before
            && is_ready(&d, &tuned)
            && d.pending_forward_promotion == want,
        || {
            format!(
                "K2 pair: an uncrowned bake-off records no launch and keeps the tuned plan; {}",
                describe(&d)
            )
        },
    );
    k.report("K2");
}

// ── K3 ──────────────────────────────────────────────────────────────────────────

/// **K3 (bug-log #244).** A refused launch restores what the newest launch fell back to,
/// under its own provenance, with one Warning toast reading `FORWARD_LAUNCH_REFUSED`.
///
/// - (a) Ordering 1, refused: the tuned plan landed under the promotion (`t1`), the crowned
///   bake-off (`t2`) refused → `Ready(tuned)` under the promotion, one toast, nothing
///   exportable.
/// - (b) Ordering 2, refused, the held variant: crowned `t1`, promotion `t2`, `t1`'s plan lands
///   (precondition: held), the budget, `t2` refused → `Ready(crowned)`, no promotion, one
///   toast, exportable (the crowned loop runs).
/// - (b′) (b) with `t1`'s plan landed before the promotion: the same outcome.
/// - (c) Superseded: crowned `t1` and promotion `t2` in flight, `t1` refused → still `Loading`
///   under the promotion, no toast; then `t2`'s tuned plan lands under it.
/// - (d) An answered ticket and `from_raw(u64::MAX)` refused: nothing changes, no toast (the
///   pair of (a) on "is the ticket in flight").
/// - (e) A cold first launch refused (research mode's shape) → `Empty`, no promotion, one
///   toast.
/// - (f) The newest refused while an older one waits: crowned `t1`, promotion `t2`, `t2`
///   refused → `Loading` under `t1`'s provenance (none), one toast; then the budget and
///   `t1`'s plan → `Ready(crowned)`, no promotion, exportable.
/// - `strings::all()` registers `FORWARD_LAUNCH_REFUSED`.
#[test]
fn a_refused_launch_restores_the_running_plan_with_its_own_provenance() {
    let mut k = Fails::default();
    let crowned = crowned_view(&stock());
    let tuned = tuned_view();
    let want = Some(want_promotion());

    // (a)
    let mut c = Cockpit::new();
    let t1 = promote(&mut c);
    land(&mut c, t1, tuned.clone());
    assert!(
        is_ready(&c, &tuned) && c.pending_forward_promotion == want,
        "seed (a): the tuned plan is on screen under the promotion; {}",
        describe(&c)
    );
    let t2 = crown(&mut c);
    let toasts = c.toast_queue.len();
    refuse(&mut c, t2);
    k.check(
        is_ready(&c, &tuned)
            && c.pending_forward_promotion == want
            && one_refusal_toast(&c, toasts)
            && crowned_export_pair(&c).is_none(),
        || {
            format!(
                "K3 (a): the refused crowned launch restores the tuned plan under the promotion, \
                 one Warning toast; {}",
                describe(&c)
            )
        },
    );

    // (b)
    let mut c = Cockpit::new();
    let t1 = crown(&mut c);
    let t2 = promote(&mut c);
    land(&mut c, t1, crowned.clone());
    k.check(
        is_loading(&c) && c.pending_forward_promotion == want,
        || format!("K3 (b) precondition: t1's plan is held; {}", describe(&c)),
    );
    started(&mut c);
    let toasts = c.toast_queue.len();
    refuse(&mut c, t2);
    k.check(
        is_ready(&c, &crowned)
            && c.pending_forward_promotion.is_none()
            && one_refusal_toast(&c, toasts)
            && crowned_export_pair(&c).is_some(),
        || {
            format!(
                "K3 (b): the refused promotion restores the running crowned plan, no promotion, \
                 one Warning toast, exportable; {}",
                describe(&c)
            )
        },
    );

    // (b′)
    let mut c = Cockpit::new();
    let t1 = crown(&mut c);
    land(&mut c, t1, crowned.clone());
    let t2 = promote(&mut c);
    started(&mut c);
    let toasts = c.toast_queue.len();
    refuse(&mut c, t2);
    k.check(
        is_ready(&c, &crowned)
            && c.pending_forward_promotion.is_none()
            && one_refusal_toast(&c, toasts)
            && crowned_export_pair(&c).is_some(),
        || format!("K3 (b'): as (b); {}", describe(&c)),
    );

    // (c)
    let mut c = Cockpit::new();
    let t1 = crown(&mut c);
    let t2 = promote(&mut c);
    let toasts = c.toast_queue.len();
    refuse(&mut c, t1);
    k.check(
        is_loading(&c) && c.pending_forward_promotion == want && c.toast_queue.len() == toasts,
        || {
            format!(
                "K3 (c): refusing a superseded launch changes nothing on screen and raises no \
                 toast; {}",
                describe(&c)
            )
        },
    );
    land(&mut c, t2, tuned.clone());
    k.check(
        is_ready(&c, &tuned) && c.pending_forward_promotion == want,
        || {
            format!(
                "K3 (c): t2's tuned plan lands under the promotion; {}",
                describe(&c)
            )
        },
    );

    // (d)
    let mut c = Cockpit::new();
    let t1 = promote(&mut c);
    land(&mut c, t1, tuned.clone());
    let snapshot = |c: &Cockpit| {
        (
            plan_key(c),
            c.pending_forward_promotion.clone(),
            c.toast_queue.len(),
            c.forward_plan_screen_state.in_flight().to_vec(),
            c.forward_plan_screen_state.landed().cloned(),
        )
    };
    let before = snapshot(&c);
    for ticket in [t1, ForwardLaunchTicket::from_raw(u64::MAX)] {
        refuse(&mut c, ticket);
        k.check(snapshot(&c) == before, || {
            format!(
                "K3 (d): refusing {ticket:?}, not in flight, must change nothing; {}",
                describe(&c)
            )
        });
    }

    // (e)
    let mut c = Cockpit::new();
    let t1 = crown(&mut c);
    let toasts = c.toast_queue.len();
    refuse(&mut c, t1);
    k.check(
        is_empty(&c) && c.pending_forward_promotion.is_none() && one_refusal_toast(&c, toasts),
        || {
            format!(
                "K3 (e): a cold first launch refused falls back to Empty, one Warning toast; {}",
                describe(&c)
            )
        },
    );

    // (f)
    let mut c = Cockpit::new();
    let t1 = crown(&mut c);
    let t2 = promote(&mut c);
    let toasts = c.toast_queue.len();
    refuse(&mut c, t2);
    k.check(
        is_loading(&c) && c.pending_forward_promotion.is_none() && one_refusal_toast(&c, toasts),
        || {
            format!(
                "K3 (f) #244: the newest launch refused while t1 waits restores t1's provenance \
                 (none) over Loading, one Warning toast; {}",
                describe(&c)
            )
        },
    );
    started(&mut c);
    land(&mut c, t1, crowned.clone());
    k.check(
        is_ready(&c, &crowned)
            && c.pending_forward_promotion.is_none()
            && crowned_export_pair(&c).is_some(),
        || {
            format!(
                "K3 (f): t1's crowned plan then lands, no promotion, exportable; {}",
                describe(&c)
            )
        },
    );

    k.check(
        ui::strings::all().contains(&("FORWARD_LAUNCH_REFUSED", FORWARD_LAUNCH_REFUSED)),
        || "K3: FORWARD_LAUNCH_REFUSED must be registered in strings::all()".into(),
    );
    k.report("K3");
}

// ── K4 ──────────────────────────────────────────────────────────────────────────

/// **K4 (bug-log #244).** Crowned `t1`, promotion `t2`, crowned `t3`.
///
/// 2. `t2`'s tuned plan lands: still `Loading` under `t3`'s provenance (none), the tuned
///    plan is the running plan under the promotion, and only `t3` is in flight (`t1` was
///    retired by the answer it outlived).
/// 3. `t1`'s late crowned plan is ignored: still `Loading`, the running plan still tuned.
/// 4. `t3` refused: `Ready(tuned)` under the promotion. No toast count is asserted here.
#[test]
fn an_answer_retires_the_launches_it_outlived() {
    let mut k = Fails::default();
    let crowned = crowned_view(&stock());
    let tuned = tuned_view();
    let want = Some(want_promotion());
    let running_tuned = LandedForwardPlan {
        view: tuned.clone(),
        promotion: want.clone(),
    };

    let mut c = Cockpit::new();
    let t1 = crown(&mut c);
    let t2 = promote(&mut c);
    let t3 = crown(&mut c);
    land(&mut c, t2, tuned.clone());
    k.check(
        is_loading(&c)
            && c.pending_forward_promotion.is_none()
            && c.forward_plan_screen_state.landed() == Some(&running_tuned)
            && tickets(&c) == vec![t3],
        || {
            format!(
                "K4 (2): t2's answer is held under t3, recorded as running, and retires t1; {}, \
                 landed {:?}",
                describe(&c),
                c.forward_plan_screen_state.landed()
            )
        },
    );
    land(&mut c, t1, crowned);
    k.check(
        is_loading(&c) && c.forward_plan_screen_state.landed() == Some(&running_tuned),
        || format!("K4 (3): t1's late plan is ignored; {}", describe(&c)),
    );
    refuse(&mut c, t3);
    k.check(
        is_ready(&c, &tuned) && c.pending_forward_promotion == want,
        || {
            format!(
                "K4 (4): t3 refused restores the running tuned plan under the promotion; {}",
                describe(&c)
            )
        },
    );
    k.report("K4");
}

// ── K5 ──────────────────────────────────────────────────────────────────────────

/// **K5 (bug-log #244).** Only a bake-off that crowns a row (`ui::state::crowned_launch`)
/// and a promotion record a launch.
///
/// - No launch (the latest ticket and the in-flight list unchanged): an uncrowned `Ok`
///   bake-off, an `Ok` with no rows, an `Err`, `BakeoffRunRequested`, `OpenTuneEditor`,
///   `SweepRunRequested`, `SweepRunCompleted`, `ForwardPaperTradeStarted`.
/// - One launch each: the stock bake-off (`in_flight == [ForwardLaunch { t, None }]`), and a
///   promotion (`in_flight.last() == ForwardLaunch { t', Some(promotion) }`, `t' > t`).
/// - `crowned_launch` is `Some(mirror)` exactly for the crowning `Ok`, over the same set.
/// - `ForwardLaunchTicket::from_raw(n).raw() == n`.
#[test]
fn only_a_crowning_bakeoff_or_a_promotion_records_a_launch() {
    let mut k = Fails::default();
    let empty_rows = {
        let mut report = stock();
        report.rows.clear();
        report
    };
    let failed: ui::leaderboard::runner::BakeoffRunResult = Err(SmolStr::new("the run failed"));

    let mut c = Cockpit::new();
    for (what, msg) in [
        (
            "an uncrowned bake-off",
            Message::BakeoffRunCompleted(Ok(uncrowned())),
        ),
        (
            "a bake-off with no rows",
            Message::BakeoffRunCompleted(Ok(empty_rows.clone())),
        ),
        (
            "a failed bake-off",
            Message::BakeoffRunCompleted(failed.clone()),
        ),
        ("BakeoffRunRequested", Message::BakeoffRunRequested),
        (
            "OpenTuneEditor",
            Message::OpenTuneEditor {
                family: TuneFamily::Sma,
                coin: trading_core::Symbol::new("BTCUSDT"),
                lookback: LeaderboardLookback::H1_2024,
            },
        ),
        ("SweepRunRequested", Message::SweepRunRequested),
        ("SweepRunCompleted", Message::SweepRunCompleted(Ok(grid()))),
        (
            "ForwardPaperTradeStarted",
            Message::ForwardPaperTradeStarted(budget(), None),
        ),
    ] {
        let before = (c.forward_plan_screen_state.latest_ticket(), tickets(&c));
        update(&mut c, msg);
        let after = (c.forward_plan_screen_state.latest_ticket(), tickets(&c));
        k.check(after == before, || {
            format!("K5: {what} must record no launch; before {before:?}, after {after:?}")
        });
    }
    let t = crown(&mut c);
    k.check(
        c.forward_plan_screen_state.in_flight()
            == [ForwardLaunch {
                ticket: t,
                promotion: None,
            }],
        || {
            format!(
                "K5: the crowning bake-off records one crowned launch; in flight {:?}",
                c.forward_plan_screen_state.in_flight()
            )
        },
    );
    let t2 = record(
        &mut c,
        Message::PromoteSweptConfig(PromoteParams::Sma {
            fast_len: 10,
            slow_len: 20,
        }),
        "the promotion",
    );
    k.check(
        t2 > t
            && c.forward_plan_screen_state.in_flight().last()
                == Some(&ForwardLaunch {
                    ticket: t2,
                    promotion: Some(want_promotion()),
                }),
        || {
            format!(
                "K5: the promotion records one launch with its promotion, after t; in flight {:?}",
                c.forward_plan_screen_state.in_flight()
            )
        },
    );

    let crowning: ui::leaderboard::runner::BakeoffRunResult = Ok(stock());
    let expected = stock();
    k.check(
        ui::state::crowned_launch(&crowning) == Some(&expected),
        || "K5: crowned_launch(Ok(stock)) must be Some(the mirror)".into(),
    );
    for (what, outcome) in [
        ("uncrowned", Ok(uncrowned())),
        ("no rows", Ok(empty_rows)),
        ("Err", failed),
    ] {
        k.check(ui::state::crowned_launch(&outcome).is_none(), || {
            format!("K5: crowned_launch({what}) must be None")
        });
    }
    for n in [1, u64::MAX] {
        k.check(ForwardLaunchTicket::from_raw(n).raw() == n, || {
            format!("K5: from_raw({n}).raw() must be {n}")
        });
    }
    k.report("K5");
}

// ── K6 ──────────────────────────────────────────────────────────────────────────

/// **K6 (bug-log #244, review round R2).** `ForwardLaunchChannelClosed` (the relay's last
/// message when the agent side ends) retires every launch in flight at once.
///
/// - (a) Nothing in flight: a cold cockpit, and one whose crowned plan landed. The message
///   changes nothing (plan, provenance, in-flight list) and raises no toast;
///   `refuse_all()` reads `Unchanged`.
/// - (b) A crowned plan running, then a promotion and a crowned launch in flight: both
///   retired, the crowned plan back with no promotion, ONE Warning toast for the two.
/// - (c) A tuned plan running, then a crowned launch in flight: the tuned plan back under
///   its own promotion, one toast.
/// - (d) A cold cockpit with a crowned launch in flight: `Empty`, no promotion, one toast.
/// - (e) After (b): a launch refused as a closed channel refuses it at the send restores
///   the crowned plan. Pair (`#161`): over (b)'s seed with no `ForwardLaunchChannelClosed`,
///   the same refusal leaves the plan `Loading` on the orphaned launches (what the cockpit
///   did before this message existed).
#[test]
fn a_closed_plan_channel_refuses_every_launch_in_flight() {
    let mut k = Fails::default();
    let crowned = crowned_view(&stock());
    let tuned = tuned_view();
    let closed = |c: &mut Cockpit| update(c, Message::ForwardLaunchChannelClosed);
    let snapshot = |c: &Cockpit| {
        (
            plan_key(c),
            c.pending_forward_promotion.clone(),
            tickets(c),
            c.toast_queue.len(),
        )
    };

    // (a)
    let mut cold = Cockpit::new();
    let mut running = Cockpit::new();
    let t0 = crown(&mut running);
    land(&mut running, t0, crowned.clone());
    assert!(
        is_ready(&running, &crowned) && tickets(&running).is_empty(),
        "seed (a): the crowned plan landed, nothing in flight; {}",
        describe(&running)
    );
    for (what, c) in [("cold", &mut cold), ("running", &mut running)] {
        let before = snapshot(c);
        k.check(
            c.forward_plan_screen_state.clone().refuse_all() == ForwardRefusal::Unchanged,
            || format!("K6 (a) {what}: refuse_all() with nothing in flight reads Unchanged"),
        );
        closed(c);
        let after = snapshot(c);
        k.check(after == before, || {
            format!("K6 (a) {what}: nothing may change; before {before:?}, after {after:?}")
        });
    }

    // (b)
    let seed_b = || {
        let mut c = Cockpit::new();
        let t0 = crown(&mut c);
        land(&mut c, t0, crowned.clone());
        let _ = promote(&mut c);
        let _ = crown(&mut c);
        assert!(
            is_loading(&c) && tickets(&c).len() == 2,
            "seed (b): two launches in flight over the running crowned plan; {}",
            describe(&c)
        );
        c
    };
    let mut b = seed_b();
    let toasts = b.toast_queue.len();
    closed(&mut b);
    k.check(
        is_ready(&b, &crowned)
            && b.pending_forward_promotion.is_none()
            && tickets(&b).is_empty()
            && one_refusal_toast(&b, toasts),
        || {
            format!(
                "K6 (b): both launches retired, the crowned plan back, no promotion, ONE \
                 toast; {}",
                describe(&b)
            )
        },
    );

    // (c)
    let mut c = Cockpit::new();
    let t1 = promote(&mut c);
    land(&mut c, t1, tuned.clone());
    let _ = crown(&mut c);
    let toasts = c.toast_queue.len();
    closed(&mut c);
    k.check(
        is_ready(&c, &tuned)
            && c.pending_forward_promotion == Some(want_promotion())
            && tickets(&c).is_empty()
            && one_refusal_toast(&c, toasts),
        || {
            format!(
                "K6 (c): the tuned plan back under its own promotion, one toast; {}",
                describe(&c)
            )
        },
    );

    // (d)
    let mut d = Cockpit::new();
    let _ = crown(&mut d);
    let toasts = d.toast_queue.len();
    closed(&mut d);
    k.check(
        is_empty(&d)
            && d.pending_forward_promotion.is_none()
            && tickets(&d).is_empty()
            && one_refusal_toast(&d, toasts),
        || format!("K6 (d): Empty, no promotion, one toast; {}", describe(&d)),
    );

    // (e) and its pair.
    let t_late = crown(&mut b);
    refuse(&mut b, t_late);
    k.check(is_ready(&b, &crowned) && tickets(&b).is_empty(), || {
        format!(
            "K6 (e): after the close, a refused launch restores the running plan; {}",
            describe(&b)
        )
    });
    let mut pair = seed_b();
    let t_late = crown(&mut pair);
    refuse(&mut pair, t_late);
    k.check(is_loading(&pair) && tickets(&pair).len() == 2, || {
        format!(
            "K6 (e) pair: with no close, the orphaned launches keep the plan Loading; {}",
            describe(&pair)
        )
    });
    k.report("K6");
}

// ── R1, R2 (cfg live) ───────────────────────────────────────────────────────────

#[cfg(feature = "live")]
mod live_seam {
    use super::{
        Fails, budget, crown, crowned_view, describe, is_loading, is_ready, land,
        one_refusal_toast, stock, uncrowned,
    };
    use futures::StreamExt;
    use rust_decimal_macros::dec;
    use ui::forward_plan::{ForwardLaunchTicket, ForwardPlanView};
    use ui::live::{ForwardLaunchDispatch, ForwardLaunchSendRefusal, send_forward_launch};
    use ui::state::{Cockpit, Message, update};

    /// An agent plan for `strategy`, echoing `launch_id`. No clock: a fixed timestamp.
    fn agent_plan(strategy: &str, launch_id: u64) -> agent::ForwardPlan {
        use trading_core::{Price, Quantity, StrategyId, Symbol, Timestamp};
        agent::ForwardPlan {
            strategy: StrategyId::new(strategy),
            symbol: Symbol::new("BTCUSDT"),
            stance: agent::PlanStance::Flat,
            latest_signal: Some(agent::PlanSignal::Hold),
            rule: agent::PlanRuleKind::SmaCross {
                fast_len: 20,
                slow_len: 50,
            },
            last_close: Price::new(dec!(64000)).unwrap(),
            last_bar_ts: Timestamp::new(
                time::OffsetDateTime::UNIX_EPOCH + time::Duration::seconds(1_700_000_000),
            ),
            budget: super::budget(),
            projected_units: Quantity::new(dec!(0.003125)).unwrap(),
            sizing_capped: false,
            horizon_days: 7,
            confidence: None,
            launch_id,
        }
    }

    /// The message's ticket and view, or `None` for any other message.
    fn plan_msg(msg: &Message) -> Option<(ForwardLaunchTicket, &ForwardPlanView)> {
        match msg {
            Message::ForwardPlanReceived(t, v) => Some((*t, v)),
            _ => None,
        }
    }

    fn refused_msg(msg: &Message) -> Option<ForwardLaunchTicket> {
        match msg {
            Message::ForwardLaunchRefused(t) => Some(*t),
            _ => None,
        }
    }

    /// **R1 (bug-log #244).** Over `forward_plan_stream_impl`, `Planned(plan 7)`,
    /// `Planned(plan 0x0123_4567_89AB_CDEF)` and `Refused { 9 }`, then the sender dropped,
    /// become exactly `ForwardPlanReceived(7, from_plan(p1))`,
    /// `ForwardPlanReceived(0x0123…, from_plan(p2))`, `ForwardLaunchRefused(9)`, one
    /// `ForwardLaunchChannelClosed` (the agent side ended; review round R2) and the end.
    /// `forward_launch_reply_to_message` maps the same replies the same way, and
    /// `ForwardLaunchReply::launch_id` reads 7 and 9.
    #[tokio::test]
    async fn the_reply_relay_carries_each_echoed_ticket() {
        let mut k = Fails::default();
        let big = 0x0123_4567_89AB_CDEF_u64;
        let (p1, p2) = (agent_plan("v0.sma", 7), agent_plan("v0.5.rsi", big));
        let replies = [
            agent::ForwardLaunchReply::Planned(p1.clone()),
            agent::ForwardLaunchReply::Planned(p2.clone()),
            agent::ForwardLaunchReply::Refused { launch_id: 9 },
        ];
        let (tx, rx) = tokio::sync::mpsc::channel::<agent::ForwardLaunchReply>(4);
        let mut stream = ui::live::forward_plan_stream_impl(Some(rx));
        for reply in &replies {
            tx.try_send(reply.clone())
                .expect("seed: the reply entered the channel");
        }
        drop(tx);
        let mut got = Vec::new();
        while let Some(msg) = stream.next().await {
            got.push(msg);
        }
        let (v1, v2) = (
            ForwardPlanView::from_plan(&p1),
            ForwardPlanView::from_plan(&p2),
        );
        let check = |msgs: &[Message]| -> bool {
            msgs.len() == 3
                && plan_msg(&msgs[0]) == Some((ForwardLaunchTicket::from_raw(7), &v1))
                && plan_msg(&msgs[1]) == Some((ForwardLaunchTicket::from_raw(big), &v2))
                && refused_msg(&msgs[2]) == Some(ForwardLaunchTicket::from_raw(9))
        };
        k.check(
            got.len() == 4
                && check(&got[..3])
                && matches!(got[3], Message::ForwardLaunchChannelClosed),
            || {
                format!(
                    "R1: the relay must carry each echoed ticket, in order, then one \
                     ForwardLaunchChannelClosed, then end; got {got:?}"
                )
            },
        );
        let mapped: Vec<Message> = replies
            .iter()
            .cloned()
            .map(ui::live::forward_launch_reply_to_message)
            .collect();
        k.check(check(&mapped), || {
            format!("R1: forward_launch_reply_to_message must map the same; got {mapped:?}")
        });
        k.check(
            replies[0].launch_id() == 7 && replies[2].launch_id() == 9,
            || "R1: ForwardLaunchReply::launch_id must read 7 and 9".into(),
        );
        k.report("R1");
    }

    /// The single command `rx` holds, if exactly one.
    fn only_launch(
        rx: &mut tokio::sync::mpsc::Receiver<agent::ForwardCommand>,
    ) -> Option<agent::ForwardRunConfig> {
        let agent::ForwardCommand::Launch(cfg) = rx.try_recv().ok()?;
        rx.try_recv().is_err().then_some(cfg)
    }

    /// **R2 (bug-log #244).** `send_forward_launch` sends exactly the launch `update`
    /// recorded, stamped with its ticket, and refuses it through `update` when it cannot.
    ///
    /// - (a) The stock bake-off through `update`, its crowned config sent: `Sent(t)` with
    ///   `t == latest_ticket()`; the receiver holds one `Launch` with `launch_id == t` and
    ///   the builder's strategy, symbol and budget; the plan stays `Loading`.
    /// - (a′) Then a promotion through `update`, its promoted config: `Sent(t2)`,
    ///   `launch_id == t2`, an override.
    /// - (b) Over a landed crowned plan, the channel full: `Refused(t, Full)`, the plan
    ///   restored, one Warning toast. (c) The receiver dropped: `Refused(t, Closed)`, one
    ///   toast. (d) No sender: `Refused(t, Unwired)`, one toast. (e) No config:
    ///   `Refused(t, NoConfig)`, one toast, nothing received.
    /// - (f0) A cold cockpit, an uncrowned bake-off, the stock config and a live sender:
    ///   `Idle`, nothing received (the pair of (a) on "a launch was recorded").
    /// - (f1) After (a), drained, so `launch_before` is `Some`: the same uncrowned bake-off
    ///   gives `Idle` and nothing received. The seed is there to make the
    ///   `launch_before == Some(ticket)` guard observable: with no launch ever recorded the
    ///   dispatch returns before it.
    #[test]
    fn the_dispatch_sends_only_the_recorded_launch_under_its_ticket() {
        let mut k = Fails::default();
        let report = stock();
        let crowned_cfg = || ui::live::crowned_forward_run_config(&report, budget());
        let row = report
            .crowned_row()
            .expect("the stock bake-off crowns a row");

        // (a)
        let (tx, mut rx) = tokio::sync::mpsc::channel::<agent::ForwardCommand>(1);
        let mut c = Cockpit::new();
        let before = c.forward_plan_screen_state.latest_ticket();
        update(&mut c, Message::BakeoffRunCompleted(Ok(report.clone())));
        let got = send_forward_launch(&mut c, before, crowned_cfg(), Some(&tx));
        let t = c.forward_plan_screen_state.latest_ticket();
        k.check(
            t.is_some() && got == ForwardLaunchDispatch::Sent(t.unwrap()),
            || format!("R2 (a): Sent(latest ticket {t:?}), got {got:?}"),
        );
        match only_launch(&mut rx) {
            Some(cfg) => k.check(
                Some(cfg.launch_id) == t.map(ForwardLaunchTicket::raw)
                    && cfg.strategy.0.as_str() == row.strategy.as_str()
                    && cfg.symbol.0.as_str() == report.coin.as_str()
                    && cfg.budget == budget(),
                || format!("R2 (a): the sent launch carries t and the crowned config; {cfg:?}"),
            ),
            None => {
                k.0.push("R2 (a): exactly one Launch must be received".into())
            }
        }
        k.check(is_loading(&c), || {
            format!("R2 (a): the plan stays Loading; {}", describe(&c))
        });

        // (a′)
        let before = c.forward_plan_screen_state.latest_ticket();
        let _ = super::promote(&mut c);
        let promoted = ui::live::promoted_forward_run_config(&c, budget());
        let got = send_forward_launch(&mut c, before, promoted, Some(&tx));
        let t2 = c.forward_plan_screen_state.latest_ticket();
        k.check(
            t2 != before && t2.is_some() && got == ForwardLaunchDispatch::Sent(t2.unwrap()),
            || format!("R2 (a'): Sent(the promotion's ticket {t2:?}), got {got:?}"),
        );
        match only_launch(&mut rx) {
            Some(cfg) => k.check(
                Some(cfg.launch_id) == t2.map(ForwardLaunchTicket::raw)
                    && cfg.param_override.is_some(),
                || format!("R2 (a'): the sent launch carries t2 and the override; {cfg:?}"),
            ),
            None => {
                k.0.push("R2 (a'): exactly one Launch must be received".into())
            }
        }

        // (b)-(e): over a landed crowned plan, each refusal restores it with one toast.
        let crowned = crowned_view(&report);
        let base = || {
            let mut c = Cockpit::new();
            let t0 = crown(&mut c);
            land(&mut c, t0, crowned.clone());
            assert!(
                is_ready(&c, &crowned),
                "seed: the crowned plan landed; {}",
                describe(&c)
            );
            c
        };
        let refusal_case = |case: &str,
                            cfg: Option<agent::ForwardRunConfig>,
                            tx: Option<&tokio::sync::mpsc::Sender<agent::ForwardCommand>>,
                            want: ForwardLaunchSendRefusal,
                            k: &mut Fails| {
            let mut c = base();
            let before = c.forward_plan_screen_state.latest_ticket();
            update(&mut c, Message::BakeoffRunCompleted(Ok(report.clone())));
            let t = c
                .forward_plan_screen_state
                .latest_ticket()
                .expect("seed: the bake-off recorded a launch");
            assert_ne!(Some(t), before, "seed: {case}: a new launch was recorded");
            let toasts = c.toast_queue.len();
            let got = send_forward_launch(&mut c, before, cfg, tx);
            k.check(
                got == ForwardLaunchDispatch::Refused(t, want)
                    && is_ready(&c, &crowned)
                    && one_refusal_toast(&c, toasts),
                || {
                    format!(
                        "R2 {case}: Refused(t, {want:?}), the crowned plan restored, one Warning \
                         toast; got {got:?}, {}",
                        describe(&c)
                    )
                },
            );
        };
        let (full_tx, mut full_rx) = tokio::sync::mpsc::channel::<agent::ForwardCommand>(1);
        full_tx
            .try_send(agent::ForwardCommand::Launch(
                crowned_cfg().expect("the stock bake-off builds a config"),
            ))
            .expect("seed: the channel is pre-filled");
        refusal_case(
            "(b)",
            crowned_cfg(),
            Some(&full_tx),
            ForwardLaunchSendRefusal::Full,
            &mut k,
        );
        let _ = full_rx.try_recv();
        let (closed_tx, closed_rx) = tokio::sync::mpsc::channel::<agent::ForwardCommand>(1);
        drop(closed_rx);
        refusal_case(
            "(c)",
            crowned_cfg(),
            Some(&closed_tx),
            ForwardLaunchSendRefusal::Closed,
            &mut k,
        );
        refusal_case(
            "(d)",
            crowned_cfg(),
            None,
            ForwardLaunchSendRefusal::Unwired,
            &mut k,
        );
        let (e_tx, mut e_rx) = tokio::sync::mpsc::channel::<agent::ForwardCommand>(1);
        refusal_case(
            "(e)",
            None,
            Some(&e_tx),
            ForwardLaunchSendRefusal::NoConfig,
            &mut k,
        );
        k.check(e_rx.try_recv().is_err(), || {
            "R2 (e): nothing may be sent".into()
        });

        // (f0)
        let (f_tx, mut f_rx) = tokio::sync::mpsc::channel::<agent::ForwardCommand>(1);
        let mut cold = Cockpit::new();
        let before = cold.forward_plan_screen_state.latest_ticket();
        update(&mut cold, Message::BakeoffRunCompleted(Ok(uncrowned())));
        let got = send_forward_launch(&mut cold, before, crowned_cfg(), Some(&f_tx));
        k.check(
            got == ForwardLaunchDispatch::Idle && f_rx.try_recv().is_err(),
            || format!("R2 (f0): no launch recorded, nothing sent; got {got:?}"),
        );

        // (f1): `c` is (a′)'s cockpit, its receiver drained.
        let before = c.forward_plan_screen_state.latest_ticket();
        assert!(before.is_some(), "seed (f1): a launch was recorded before");
        update(&mut c, Message::BakeoffRunCompleted(Ok(uncrowned())));
        let got = send_forward_launch(&mut c, before, crowned_cfg(), Some(&tx));
        k.check(
            got == ForwardLaunchDispatch::Idle && rx.try_recv().is_err(),
            || format!("R2 (f1): an older recorded launch is not re-sent; got {got:?}"),
        );
        k.report("R2");
    }

    /// **R3 (bug-log #244, review round R1).** `launch_forward_paper_run`, which both of the
    /// binary's dispatch sites return, starts a paper run (`ForwardPaperTradeStarted`) only
    /// for a launch it sent. Each case applies what it returns, as the binary's `Task::done`
    /// does. `run1` (€200 at 1) and `run2` (€300 at 1.25) differ in budget and FX note.
    ///
    /// - (a) Seed: the stock bake-off, sent, returns `ForwardPaperTradeStarted(run1)`; its
    ///   crowned plan lands, so `forward_budget`/`forward_fx` are run1's.
    /// - (b) The bake-off again with run2, the channel full: `None`, the crowned plan
    ///   restored, `forward_budget`/`forward_fx` still run1's. (c) The receiver dropped: the
    ///   same.
    /// - (d) Pair (`#161`): the same launch with a live channel returns
    ///   `ForwardPaperTradeStarted(run2)`, and applied, run2's budget and FX note.
    /// - (e) An uncrowned bake-off records no launch: `None`, nothing sent, run1's kept.
    #[test]
    fn a_paper_run_starts_only_when_its_launch_is_sent() {
        type Tx = tokio::sync::mpsc::Sender<agent::ForwardCommand>;
        let mut k = Fails::default();
        let report = stock();
        let crowned = crowned_view(&report);
        let conv = |eur, rate| {
            trading_core::BudgetConversion::new(eur, trading_core::FxRate::config(rate))
        };
        let (run1, run2) = (conv(dec!(200), dec!(1)), conv(dec!(300), dec!(1.25)));
        assert!(
            run1.usdt() != run2.usdt() && run1.fx_note() != run2.fx_note(),
            "fixture: the two launches differ in budget and FX note"
        );
        let cfg = |run: &trading_core::BudgetConversion| {
            ui::live::crowned_forward_run_config(&report, run.usdt())
        };
        let launch = |c: &mut Cockpit, run: &trading_core::BudgetConversion, tx: &Tx| {
            let before = c.forward_plan_screen_state.latest_ticket();
            update(c, Message::BakeoffRunCompleted(Ok(report.clone())));
            let got = ui::live::launch_forward_paper_run(
                c,
                before,
                cfg(run),
                Some(tx),
                run.usdt(),
                Some(run.fx_note()),
            );
            if let Some(msg) = got.clone() {
                update(c, msg);
            }
            got
        };
        let starts = |got: &Option<Message>, run: &trading_core::BudgetConversion| {
            matches!(got, Some(Message::ForwardPaperTradeStarted(b, f))
                if *b == run.usdt() && f.as_ref() == Some(&run.fx_note()))
        };
        let keeps = |c: &Cockpit, run: &trading_core::BudgetConversion| {
            c.forward_budget == Some(run.usdt()) && c.forward_fx == Some(run.fx_note())
        };

        // (a)
        let (tx, mut rx) = tokio::sync::mpsc::channel::<agent::ForwardCommand>(4);
        let mut base = Cockpit::new();
        let got = launch(&mut base, &run1, &tx);
        k.check(starts(&got, &run1), || {
            format!("R3 (a): a sent launch starts its paper run; got {got:?}")
        });
        let t0 = base
            .forward_plan_screen_state
            .latest_ticket()
            .expect("seed: the bake-off recorded a launch");
        land(&mut base, t0, crowned.clone());
        assert!(
            is_ready(&base, &crowned) && keeps(&base, &run1) && rx.try_recv().is_ok(),
            "seed: the crowned plan landed on run1's budget and FX; {}",
            describe(&base)
        );

        // (b), (c)
        let (full_tx, _full_rx) = tokio::sync::mpsc::channel::<agent::ForwardCommand>(1);
        full_tx
            .try_send(agent::ForwardCommand::Launch(
                cfg(&run1).expect("the stock bake-off builds a config"),
            ))
            .expect("seed: the channel is pre-filled");
        let (closed_tx, closed_rx) = tokio::sync::mpsc::channel::<agent::ForwardCommand>(1);
        drop(closed_rx);
        for (case, tx) in [("(b) full", &full_tx), ("(c) closed", &closed_tx)] {
            let mut c = base.clone();
            let got = launch(&mut c, &run2, tx);
            k.check(
                got.is_none() && is_ready(&c, &crowned) && keeps(&c, &run1),
                || {
                    format!(
                        "R3 {case}: a refused launch starts nothing and keeps run1's budget and \
                         FX; got {got:?}, budget {:?}, fx {:?}, {}",
                        c.forward_budget,
                        c.forward_fx,
                        describe(&c)
                    )
                },
            );
        }

        // (d)
        let mut c = base.clone();
        let got = launch(&mut c, &run2, &tx);
        k.check(
            starts(&got, &run2) && keeps(&c, &run2) && is_loading(&c),
            || {
                format!(
                    "R3 (d): the sent launch starts run2; got {got:?}, {}",
                    describe(&c)
                )
            },
        );
        let _ = rx.try_recv();

        // (e)
        let mut c = base.clone();
        let before = c.forward_plan_screen_state.latest_ticket();
        update(&mut c, Message::BakeoffRunCompleted(Ok(uncrowned())));
        let got = ui::live::launch_forward_paper_run(
            &mut c,
            before,
            cfg(&run2),
            Some(&tx),
            run2.usdt(),
            Some(run2.fx_note()),
        );
        k.check(
            got.is_none() && rx.try_recv().is_err() && keeps(&c, &run1),
            || format!("R3 (e): no launch, nothing starts; got {got:?}"),
        );
        k.report("R3");
    }
}

// ── W1, W2: the wiring (`#190`) ─────────────────────────────────────────────────

/// `src` with comments and literals blanked (`source_guard::code_only`) and EVERY
/// whitespace character removed across the whole file: rustfmt splits a call over lines,
/// so a per-line match would miss it.
fn flat(src: &str) -> String {
    source_guard::code_only(src)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect()
}

/// `flat` cut at its one `mod tests {`, which must be the file's last item: the
/// production code only.
fn production(src: &str, file: &str) -> String {
    let mut flat = flat(src);
    let cuts: Vec<usize> = flat.match_indices("modtests{").map(|(i, _)| i).collect();
    assert_eq!(
        cuts.len(),
        1,
        "HARNESS: {file} holds exactly one `mod tests {{`"
    );
    let open = cuts[0] + "modtests".len();
    let mut depth = 0usize;
    let mut close = None;
    for (i, ch) in flat[open..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(open + i);
                    break;
                }
            }
            _ => {}
        }
    }
    let close = close.unwrap_or_else(|| panic!("HARNESS: {file}'s `mod tests {{` never closes"));
    assert!(
        flat[close + 1..].is_empty(),
        "HARNESS: {file} has code after its `mod tests`; only the part before it is checked"
    );
    flat.truncate(cuts[0]);
    flat
}

fn offsets(hay: &str, needle: &str) -> Vec<usize> {
    hay.match_indices(needle).map(|(i, _)| i).collect()
}

/// **W1 (bug-log #244, `#190` wiring, `#191` citation).** `cockpit_live.rs` sends forward
/// launches only through `ui::live::launch_forward_paper_run` (which sends through
/// `ui::live::send_forward_launch`), from `update_inner` (which W3 of
/// `lab_run_request_guard.rs` proves the iced `update` wrapper calls once per message):
///
/// - `let started = ui::live::launch_forward_paper_run(&mut self.cockpit, launch_before,`
///   and `return started.map_or_else(iced::Task::none, iced::Task::done);` exactly 2 each
///   (the promote block and the crowned block); `send_forward_launch` 0,
///   `ForwardCommand::Launch` 0 (no other send) and `ForwardPaperTradeStarted` 0 (a paper run
///   starts only through the helper, only for a sent launch: review round R1);
/// - `pending_forward_promotion` exactly 1 (the promote block's read) and
///   `forward_plan_screen_state` exactly 1 (the capture): the binary writes neither, under
///   any spelling (`update` owns the launches and their provenance; review round R6);
/// - `crowned_row()` 0 and `ui::state::crowned_launch(outcome)` exactly 2 (the FX fetch and
///   the crowned config decide by the one predicate `update` records by), both before
///   `update`;
/// - the capture once and `ui::live::update_and_dispatch_explain(` once (the binary's
///   `update`);
/// - order: `fn update_inner(` < the capture < `update_and_dispatch_explain(` < dispatch 1 <
///   dispatch 2.
///
/// Prints `W1 MEASURED:` with each count and flat offset (`#187`).
#[test]
fn cockpit_live_sends_forward_launches_only_through_the_dispatch() {
    let src = production(
        include_str!("../src/bin/cockpit_live.rs"),
        "cockpit_live.rs",
    );
    let mut k = Fails::default();
    let header = "fnupdate_inner(&mutself,msg:Message)->iced::Task<Message>{";
    let capture = "letlaunch_before=self.cockpit.forward_plan_screen_state.latest_ticket();";
    let update_call = "ui::live::update_and_dispatch_explain(";
    let dispatch = "letstarted=ui::live::launch_forward_paper_run(&mutself.cockpit,launch_before,";
    let predicate = "ui::state::crowned_launch(outcome)";
    let counts: Vec<(&str, usize, Vec<usize>)> = [
        (header, 1),
        (capture, 1),
        (update_call, 1),
        (dispatch, 2),
        (
            "returnstarted.map_or_else(iced::Task::none,iced::Task::done);",
            2,
        ),
        ("send_forward_launch", 0),
        ("ForwardCommand::Launch", 0),
        ("ForwardPaperTradeStarted", 0),
        ("pending_forward_promotion", 1),
        ("forward_plan_screen_state", 1),
        (predicate, 2),
        ("crowned_row()", 0),
    ]
    .into_iter()
    .map(|(needle, want)| {
        let at = offsets(&src, needle);
        if at.len() != want {
            k.0.push(format!(
                "W1: {needle:?} occurs {} time(s), want {want}",
                at.len()
            ));
        }
        (needle, want, at)
    })
    .collect();
    let first = |needle: &str| offsets(&src, needle).first().copied();
    let dispatches = offsets(&src, dispatch);
    let order = [
        first(header),
        first(capture),
        first(update_call),
        dispatches.first().copied(),
        dispatches.get(1).copied(),
    ];
    k.check(
        order.iter().all(Option::is_some) && order.windows(2).all(|w| w[0] < w[1]),
        || {
            format!(
                "W1: the order update_inner < capture < update < dispatch 1 < dispatch 2 must \
                 hold; offsets {order:?}"
            )
        },
    );
    let update_at = first(update_call);
    k.check(
        update_at.is_some()
            && offsets(&src, predicate)
                .iter()
                .all(|&p| Some(p) < update_at),
        || "W1: both crowned_launch reads must come before update".into(),
    );
    eprintln!("W1 MEASURED: {counts:?}; order {order:?}");
    k.report("W1");
}

/// **W2 (bug-log #244, `#190` wiring).** `crates/agent/src/runtime.rs` (production, before
/// its `mod tests`) answers every launch it cannot run:
///
/// - `match build_registry_for(` exactly once; inside its Err window (from the first
///   `Err(e) => {` after it to the first `continue;` after that), the whole send
///   `if let Some(ref plan_tx_ref) = supervisor_plan_tx && let Err(send_err) =
///   plan_tx_ref.try_send(crate::config::ForwardLaunchReply::refused(&cfg)` exactly once, and
///   nowhere else (the refusal is SENT, on the supervisor's plan channel: review round R7);
/// - `ForwardLaunchReply::Planned(plan)` exactly once, `try_send(plan)` 0;
/// - `crate::config::Mode::Research => {` and `crate::config::Mode::Paper => {` once each,
///   Research first, and
///   `set.spawn(refuse_forward_launches(cmd_rx, plan_tx, cancel.clone()));` exactly once,
///   between them.
///
/// `include_str!` makes `runtime.rs` a build input of this target, so this guard runs in the
/// ui suites beside the binary's W1. The behaviour is pinned in the agent crate: the
/// refuser's by `agent::runtime::tests::research_mode_refuses_every_forward_launch_with_its_ticket`,
/// and the paper supervisor's and the research arm's spawn by `forward_launch_echo.rs` A3 (a
/// real `run`: in paper mode an unknown strategy is `Refused` under its ticket and a
/// buildable one `Planned`; in research mode the buildable one is `Refused`). Prints
/// `W2 MEASURED:` (`#187`).
#[test]
fn the_agent_answers_every_launch_it_cannot_run_with_its_ticket() {
    let src = production(include_str!("../../agent/src/runtime.rs"), "runtime.rs");
    let mut k = Fails::default();
    let build = "matchbuild_registry_for(";
    let refusal = "letSome(refplan_tx_ref)=supervisor_plan_tx&&letErr(send_err)=plan_tx_ref.try_send(crate::config::ForwardLaunchReply::refused(&cfg)";
    let research = "crate::config::Mode::Research=>{";
    let paper = "crate::config::Mode::Paper=>{";
    let spawn = "set.spawn(refuse_forward_launches(cmd_rx,plan_tx,cancel.clone()));";
    let mut measured = Vec::new();
    for (needle, want) in [
        (build, 1),
        (refusal, 1),
        ("ForwardLaunchReply::refused(&cfg)", 1),
        ("ForwardLaunchReply::Planned(plan)", 1),
        ("try_send(plan)", 0),
        (research, 1),
        (paper, 1),
        (spawn, 1),
    ] {
        let at = offsets(&src, needle);
        if at.len() != want {
            k.0.push(format!(
                "W2: {needle:?} occurs {} time(s), want {want}",
                at.len()
            ));
        }
        measured.push((needle, at));
    }
    let window = src.find(build).and_then(|b| {
        let err = b + src[b..].find("Err(e)=>{")?;
        let end = err + src[err..].find("continue;")?;
        Some((err, end))
    });
    let refusals = offsets(&src, refusal);
    k.check(
        window.is_some_and(|(from, to)| {
            refusals.len() == 1 && refusals.iter().all(|&r| from < r && r < to)
        }),
        || {
            format!(
                "W2: the refusal must sit inside the failed build's Err window {window:?}; \
                 refusals at {refusals:?}"
            )
        },
    );
    let (r, p, s) = (src.find(research), src.find(paper), src.find(spawn));
    k.check(
        matches!((r, s, p), (Some(r), Some(s), Some(p)) if r < s && s < p),
        || format!("W2: Research {r:?} < the refuser's spawn {s:?} < Paper {p:?}"),
    );
    eprintln!("W2 MEASURED: {measured:?}; Err window {window:?}");
    k.report("W2");
}
