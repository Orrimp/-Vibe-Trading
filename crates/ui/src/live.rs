//! Live broadcast-bus subscription — T32.
//!
//! This module wires the cockpit's `Subscription` against the real
//! `agent::EventBus` (the broadcast bus the developer shipped in T31). It
//! replaces the `ui::fixtures`-backed stream used during Week 1.
//!
//! ### Design — same-process, shared-Arc
//!
//! Per the handoff contract in
//! `evidence/v1/v0-paper-sma/reports/dev-week2-broadcast-api-2026-04-18.md`, v0 uses the
//! **same-process** model: the cockpit imports `agent` as a library
//! dependency and subscribes to the running agent's `EventBus` via a
//! shared `Arc<EventBus>`. No IPC (domain sockets / TCP) is involved.
//! When the cockpit is launched as a standalone binary without a bus
//! handed in, it constructs its own empty bus — every panel stays in
//! `Loading` because nothing publishes.
//!
//! ### Backpressure
//!
//! Each channel is a bounded `tokio::sync::broadcast`. A slow cockpit
//! receiver sees `RecvError::Lagged(n)` and we drop + log + continue
//! (the agent never blocks on the cockpit). `RecvError::Closed` means
//! the agent dropped the sender (crash / shutdown) — we emit a typed
//! error `Message` into the panel's error state so the operator sees
//! `CONNECTION_CHANNEL_CLOSED` copy instead of a frozen panel.
//!
//! ### Conversion
//!
//! The bus carries `core::Fill` / `core::Position`; the UI state uses
//! `core::FillView` / `core::PositionView`. Thin `From`-style adapters
//! live here (not in `core`, which stays free of UI concerns).
//!
//! Positions arrive one-symbol-at-a-time, but `Message::PositionsRefreshed`
//! expects the full list; we keep a per-subscription `HashMap<Symbol,
//! PositionView>` and re-emit the whole snapshot on each update.

#![cfg(feature = "live")]

use std::collections::HashMap;
use std::sync::Arc;

use agent::AgentMode as AgentBusMode;
use agent::EventBus;
use async_stream::stream;
use futures::Stream;
use futures::stream::BoxStream;
use iced::advanced::subscription::{EventStream, Hasher, Recipe, from_recipe};
use rust_decimal::Decimal;
use smol_str::SmolStr;
use tokio::sync::broadcast::error::RecvError;
use tracing::{debug, warn};
use trading_core::{Fill, FillView, Position, PositionView, RiskTelemetry};

use agent::ActivityEvent;

use crate::state::{AgentMode, Message, RiskState};
use crate::strings;

// ── Public entry point ──────────────────────────────────────────────────────

/// Build a `Subscription` that emits cockpit `Message`s from every bus
/// channel the cockpit cares about.
///
/// Call from `cockpit::subscription()` under `#[cfg(feature = "live")]`.
pub fn subscription(bus: Arc<EventBus>) -> iced::Subscription<Message> {
    iced::Subscription::batch(vec![
        subscription_for(Channel::Fills, Arc::clone(&bus)),
        subscription_for(Channel::Positions, Arc::clone(&bus)),
        subscription_for(Channel::Pnl, Arc::clone(&bus)),
        subscription_for(Channel::Ticks, Arc::clone(&bus)),
        subscription_for(Channel::Bars, Arc::clone(&bus)),
        subscription_for(Channel::Mode, Arc::clone(&bus)),
        subscription_for(Channel::StrategyLoaded, Arc::clone(&bus)),
        subscription_for(Channel::StrategySwapped, Arc::clone(&bus)),
        subscription_for(Channel::StrategyError, Arc::clone(&bus)),
        // T1508 — market-health watchdog channel (v1.5b contract).
        subscription_for(Channel::MarketHealth, Arc::clone(&bus)),
        // T1707 — risk-telemetry publisher (Phase 3 Q3).
        subscription_for(Channel::RiskTelemetry, bus),
    ])
}

/// Which bus channel a recipe is wired to. Used both to pick the stream
/// builder and to give the `Recipe` a stable identity hash so iced doesn't
/// duplicate or drop it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Channel {
    Fills,
    Positions,
    Pnl,
    Ticks,
    Bars,
    Mode,
    /// v0.5 — strategy registry: an initial load / reload of a strategy TOML.
    StrategyLoaded,
    /// v0.5 — strategy registry: a hot-swap of an existing strategy.
    StrategySwapped,
    /// v0.5 — strategy registry: a parse / typecheck rejection.
    StrategyError,
    /// T1508 — market-health watchdog (v1.5b). Per-venue freshness events.
    MarketHealth,
    /// T1707 — risk-telemetry publisher (Phase 3 Q3). 1 Hz risk-engine snapshot.
    RiskTelemetry,
}

fn subscription_for(channel: Channel, bus: Arc<EventBus>) -> iced::Subscription<Message> {
    from_recipe(BusRecipe { channel, bus })
}

// ── Recipe ──────────────────────────────────────────────────────────────────

/// A single bus channel rendered as an iced `Recipe`. One recipe per
/// channel — batched by `subscription()`.
struct BusRecipe {
    channel: Channel,
    bus: Arc<EventBus>,
}

impl Recipe for BusRecipe {
    type Output = Message;

    fn hash(&self, state: &mut Hasher) {
        use std::any::TypeId;
        use std::hash::Hash;
        TypeId::of::<Self>().hash(state);
        self.channel.hash(state);
    }

    fn stream(self: Box<Self>, _input: EventStream) -> BoxStream<'static, Self::Output> {
        let BusRecipe { channel, bus } = *self;
        // Eagerly subscribe each channel before the stream is first polled.
        // Each `stream_*` function only needs `&EventBus` to call `bus.fills()`
        // etc. — those methods return an owned `broadcast::Receiver<T>` that
        // doesn't borrow from `bus`. The receiver keeps the underlying
        // `broadcast::Sender` alive via the bus's internal Weak<->Strong
        // wiring, so dropping `bus` after subscription is safe. The returned
        // `impl Stream + 'static` only captures `rx`, never `bus`.
        match channel {
            Channel::Fills => Box::pin(stream_fills(&bus)),
            Channel::Positions => Box::pin(stream_positions(&bus)),
            Channel::Pnl => Box::pin(stream_pnl(&bus)),
            Channel::Ticks => Box::pin(stream_ticks(&bus)),
            Channel::Bars => Box::pin(stream_bars(&bus)),
            Channel::Mode => Box::pin(stream_mode(&bus)),
            Channel::StrategyLoaded => Box::pin(stream_strategy_loaded(&bus)),
            Channel::StrategySwapped => Box::pin(stream_strategy_swapped(&bus)),
            Channel::StrategyError => Box::pin(stream_strategy_error(&bus)),
            Channel::MarketHealth => Box::pin(stream_market_health(&bus)),
            Channel::RiskTelemetry => Box::pin(stream_risk_telemetry(&bus)),
        }
    }
}

// ── Per-channel streams ─────────────────────────────────────────────────────

/// Fills → `FillReceived` + closure → `TapeError`.
///
/// Subscribes to the broadcast channel **synchronously** before returning
/// the async stream. This is critical: if we only subscribed inside the
/// `stream!` body, events published before the first `.next().await`
/// would be lost. Eager subscription closes that race.
pub fn stream_fills(bus: &EventBus) -> impl Stream<Item = Message> + Send + use<> + 'static {
    let mut rx = bus.fills();
    stream! {
        loop {
            match rx.recv().await {
                Ok(fill) => yield Message::FillReceived(fill_to_view(&fill)),
                Err(RecvError::Lagged(n)) => {
                    warn!(channel = "fills", skipped = n, "broadcast lagged");
                    // Continue — lag is not fatal; the user sees a brief
                    // gap in the tape. A future patch could surface a
                    // "fell behind" banner via a dedicated message.
                }
                Err(RecvError::Closed) => {
                    yield Message::TapeError(SmolStr::new(strings::CONNECTION_CHANNEL_CLOSED));
                    break;
                }
            }
        }
    }
}

/// Positions → stateful `PositionsRefreshed(Vec<PositionView>)` — keeps a
/// per-subscription `HashMap` so the UI always sees the full snapshot.
pub fn stream_positions(bus: &EventBus) -> impl Stream<Item = Message> + Send + use<> + 'static {
    let mut rx = bus.positions();
    stream! {
        let mut book: HashMap<trading_core::Symbol, PositionView> = HashMap::new();
        loop {
            match rx.recv().await {
                Ok(pos) => {
                    if pos.is_flat() {
                        book.remove(&pos.symbol);
                    } else {
                        book.insert(pos.symbol.clone(), position_to_view(&pos));
                    }
                    let snapshot: Vec<PositionView> = book.values().cloned().collect();
                    yield Message::PositionsRefreshed(snapshot);
                }
                Err(RecvError::Lagged(n)) => {
                    warn!(channel = "positions", skipped = n, "broadcast lagged");
                }
                Err(RecvError::Closed) => {
                    yield Message::PositionsError(SmolStr::new(
                        strings::CONNECTION_CHANNEL_CLOSED,
                    ));
                    break;
                }
            }
        }
    }
}

/// P&L → `PnlRefreshed`, `PnlError` on close.
pub fn stream_pnl(bus: &EventBus) -> impl Stream<Item = Message> + Send + use<> + 'static {
    let mut rx = bus.pnl();
    stream! {
        loop {
            match rx.recv().await {
                Ok(snap) => yield Message::PnlRefreshed(snap),
                Err(RecvError::Lagged(n)) => {
                    warn!(channel = "pnl", skipped = n, "broadcast lagged");
                }
                Err(RecvError::Closed) => {
                    yield Message::PnlError(SmolStr::new(strings::CONNECTION_CHANNEL_CLOSED));
                    break;
                }
            }
        }
    }
}

/// Ticks → `TickReceived` (drives latency badge). Lag is routine on the
/// tick channel (8192-deep) — debug-log only, never surface an error.
pub fn stream_ticks(bus: &EventBus) -> impl Stream<Item = Message> + Send + use<> + 'static {
    let mut rx = bus.ticks();
    stream! {
        loop {
            match rx.recv().await {
                Ok(tick) => yield Message::TickReceived(tick),
                Err(RecvError::Lagged(n)) => {
                    debug!(channel = "ticks", skipped = n, "broadcast lagged");
                }
                Err(RecvError::Closed) => {
                    // Ticks are informational for latency; closing the
                    // channel is not a fatal error — the latency badge
                    // simply stays on its last reading.
                    debug!(channel = "ticks", "broadcast closed");
                    break;
                }
            }
        }
    }
}

/// Bars → `BarClose(close_ts)` + `BarReceived(bar)`. Both messages are
/// emitted so the state machine's `last_bar_ts` and panel refresh triggers
/// stay in sync.
pub fn stream_bars(bus: &EventBus) -> impl Stream<Item = Message> + Send + use<> + 'static {
    let mut rx = bus.bars();
    stream! {
        loop {
            match rx.recv().await {
                Ok(bar) => {
                    let ts = bar.close_ts;
                    yield Message::BarReceived(bar);
                    yield Message::BarClose(ts);
                }
                Err(RecvError::Lagged(n)) => {
                    warn!(channel = "bars", skipped = n, "broadcast lagged");
                }
                Err(RecvError::Closed) => {
                    debug!(channel = "bars", "broadcast closed");
                    break;
                }
            }
        }
    }
}

/// Agent mode → `AgentModeChanged` or `AgentHaltedExternally` when the
/// kill switch trips outside the cockpit (e.g. `.halt` file on disk).
pub fn stream_mode(bus: &EventBus) -> impl Stream<Item = Message> + Send + use<> + 'static {
    let mut rx = bus.mode();
    stream! {
        loop {
            match rx.recv().await {
                Ok(mode) => yield mode_to_message(&mode),
                Err(RecvError::Lagged(n)) => {
                    warn!(channel = "mode", skipped = n, "broadcast lagged");
                }
                Err(RecvError::Closed) => {
                    // If the mode channel closes, the agent is gone; surface
                    // it as an "externally halted" event with a recognisable
                    // reason string.
                    yield Message::AgentHaltedExternally(SmolStr::new(
                        strings::CONNECTION_CHANNEL_CLOSED,
                    ));
                    break;
                }
            }
        }
    }
}

// ── Strategy-registry streams (v0.5 T526) ───────────────────────────────────
//
// Three channels — one per lifecycle event — match the pattern established by
// `stream_fills` / `stream_positions`: subscribe synchronously before yielding
// (eager-subscribe avoids the publish-before-subscribe race when events fire
// between `stream()` being called and the first `.next().await`), then loop
// on `recv`. Lagged receivers warn + continue; a closed channel flips the
// whole panel into its error state by yielding `StrategiesError` with the
// shared `CONNECTION_CHANNEL_CLOSED` copy (the widget prepends
// `STRATEGIES_ERROR_PREFIX` when rendering).
//
// Whereas the fills channel has its own `TapeError` and positions has
// `PositionsError`, all three strategy-registry channels funnel their
// `Closed` state into the single `StrategiesError` variant — the operator
// sees one panel-wide "Can't read strategies: agent disconnected" rather
// than three simultaneous red stripes saying the same thing.

/// `strategy_loaded` → `Message::StrategyLoaded`.
pub fn stream_strategy_loaded(
    bus: &EventBus,
) -> impl Stream<Item = Message> + Send + use<> + 'static {
    let mut rx = bus.strategy_loaded();
    stream! {
        loop {
            match rx.recv().await {
                Ok(event) => yield Message::StrategyLoaded(event),
                Err(RecvError::Lagged(n)) => {
                    warn!(channel = "strategy_loaded", skipped = n, "broadcast lagged");
                }
                Err(RecvError::Closed) => {
                    yield Message::StrategiesError(SmolStr::new(
                        strings::CONNECTION_CHANNEL_CLOSED,
                    ));
                    break;
                }
            }
        }
    }
}

/// `strategy_swapped` → `Message::StrategySwapped`.
pub fn stream_strategy_swapped(
    bus: &EventBus,
) -> impl Stream<Item = Message> + Send + use<> + 'static {
    let mut rx = bus.strategy_swapped();
    stream! {
        loop {
            match rx.recv().await {
                Ok(event) => yield Message::StrategySwapped(event),
                Err(RecvError::Lagged(n)) => {
                    warn!(channel = "strategy_swapped", skipped = n, "broadcast lagged");
                }
                Err(RecvError::Closed) => {
                    yield Message::StrategiesError(SmolStr::new(
                        strings::CONNECTION_CHANNEL_CLOSED,
                    ));
                    break;
                }
            }
        }
    }
}

/// `strategy_error` → `Message::StrategyLoadError`. The per-row error path
/// (`Reject` event) uses `StrategyLoadError`; the panel-wide closed-channel
/// path still yields `StrategiesError`.
pub fn stream_strategy_error(
    bus: &EventBus,
) -> impl Stream<Item = Message> + Send + use<> + 'static {
    let mut rx = bus.strategy_error();
    stream! {
        loop {
            match rx.recv().await {
                Ok(event) => yield Message::StrategyLoadError(event),
                Err(RecvError::Lagged(n)) => {
                    warn!(channel = "strategy_error", skipped = n, "broadcast lagged");
                }
                Err(RecvError::Closed) => {
                    yield Message::StrategiesError(SmolStr::new(
                        strings::CONNECTION_CHANNEL_CLOSED,
                    ));
                    break;
                }
            }
        }
    }
}

// ── T1508 — Market-health watchdog stream ───────────────────────────────────
//
// Subscribes to `bus.market_health()` (the v1.5b watchdog channel) and
// converts each `MarketHealth` bus event into a `Message::MarketHealthUpdated`.
//
// Closed-channel semantics differ from fills/positions/pnl: the watchdog
// channel closing is not a fatal cockpit error (no operator-facing panel
// to flip into error state). We log at `warn` level and stop the stream;
// the connection dot in the status bar will show the last known state.

/// `market_health` → `Message::MarketHealthUpdated`.
pub fn stream_market_health(
    bus: &EventBus,
) -> impl Stream<Item = Message> + Send + use<> + 'static {
    let mut rx = bus.market_health();
    stream! {
        loop {
            match rx.recv().await {
                Ok(event) => yield Message::MarketHealthUpdated(event),
                Err(RecvError::Lagged(n)) => {
                    warn!(channel = "market_health", skipped = n, "broadcast lagged");
                }
                Err(RecvError::Closed) => {
                    warn!(channel = "market_health", "broadcast closed");
                    break;
                }
            }
        }
    }
}

// ── T1707 — Risk-telemetry publisher stream (Phase 3 Q3) ────────────────────
//
// Subscribes to `bus.risk_telemetry()` (1 Hz risk-engine snapshot) and
// converts each `RiskTelemetry` bus event into a
// `Message::RiskStateRefreshed(RiskState)` via the
// `RiskTelemetry → RiskState` reduction (identical field shape; the UI
// type is decoupled so a future `core::RiskTelemetry` rename does not
// ripple `state.rs`).
//
// Closed-channel semantics mirror `market_health`: the publisher
// closing is not a fatal cockpit error (the Risk screen falls back to
// `Loading`); we log at `warn` and stop the stream.

/// `risk_telemetry` → `Message::RiskStateRefreshed`.
pub fn stream_risk_telemetry(
    bus: &EventBus,
) -> impl Stream<Item = Message> + Send + use<> + 'static {
    let mut rx = bus.risk_telemetry();
    stream! {
        loop {
            match rx.recv().await {
                Ok(event) => yield Message::RiskStateRefreshed(risk_telemetry_to_state(&event)),
                Err(RecvError::Lagged(n)) => {
                    warn!(channel = "risk_telemetry", skipped = n, "broadcast lagged");
                }
                Err(RecvError::Closed) => {
                    warn!(channel = "risk_telemetry", "broadcast closed");
                    break;
                }
            }
        }
    }
}

/// Convert a bus-side `RiskTelemetry` snapshot into the cockpit's
/// `RiskState` mirror. Identical field shape — the conversion is
/// straightforward field copying. The seam exists so a future
/// `core::RiskTelemetry` schema change ripples here, not into
/// `state.rs`.
#[must_use]
pub fn risk_telemetry_to_state(t: &RiskTelemetry) -> RiskState {
    RiskState {
        per_symbol_exposure: t.per_symbol_exposure.clone(),
        per_symbol_caps: t.per_symbol_caps.clone(),
        daily_loss_used_pct: t.daily_loss_used_pct,
        daily_loss_cap_pct: t.daily_loss_cap_pct,
        heartbeat_age_ms: t.heartbeat_age_ms,
        heartbeat_timeout_ms: t.heartbeat_timeout_ms,
    }
}

// ── Conversions — bus types → UI view types ─────────────────────────────────

/// Convert an `agent::AgentMode` bus message into a cockpit `Message`. A
/// `Halted` bus event is treated as an external halt (not operator-initiated)
/// so the kill-switch banner shows "AGENT HALTED" with the reason.
#[must_use]
pub fn mode_to_message(m: &AgentBusMode) -> Message {
    match m {
        AgentBusMode::Running => Message::AgentModeChanged(AgentMode::Paper),
        AgentBusMode::Halted { reason } => {
            Message::AgentHaltedExternally(SmolStr::new(reason.as_str()))
        }
    }
}

/// live-equity-history-durable (T7 / A4 / A2) — boot-site gate: should
/// `cockpit_live` issue the durable-equity hydrate task at boot?
///
/// **Yes in paper/live mode; no in research.** Research replay restarts the
/// 2023 series from scratch each boot, so its `bar_ts` ranges repeat;
/// hydrating them would overlap/duplicate a meaningless curve. The persistence
/// writer is gated `mode != Research` at the mint site, so the durable table
/// only ever holds paper/live rows — but research must ALSO not *read* a
/// (possibly stale, cross-deployment) tail, so the hydrate is skipped at the
/// boot site too. In research mode the Live curve stays session-scoped (R6).
///
/// Factored out of the `cockpit_live` boot closure so the mode gate is a
/// named, directly-testable seam (the boot closure itself is not unit-testable).
///
/// Takes `&Mode` (not by value) because `agent::config::Mode` is not `Copy` and
/// the boot is a `move` closure that iced requires to be `Fn` (re-entrant) — a
/// by-value call would move the captured mode out and make the closure `FnOnce`.
#[must_use]
pub fn should_hydrate_equity_on_boot(mode: &agent::config::Mode) -> bool {
    *mode != agent::config::Mode::Research
}

/// Convert a full `Fill` (bus) to a `FillView` (UI).
#[must_use]
pub fn fill_to_view(fill: &Fill) -> FillView {
    FillView {
        symbol: fill.symbol.clone(),
        side: fill.side,
        price: fill.price,
        qty: fill.qty,
        fee: fill.fee,
        fee_tier: fill.fee_tier,
        venue_ts: fill.venue_ts,
        transaction_id: fill.transaction_id.clone().unwrap_or_default(),
    }
}

/// Convert a `Position` (bus) to a `PositionView` (UI). The view type
/// carries `pnl_pct` and `exposure_pct`, both of which depend on
/// account-wide equity and can't be derived from one `Position` alone —
/// leave them at zero for now and let a future P&L snapshot refresh
/// replace them. The absolute `pnl` field aggregates realized + unrealized.
#[must_use]
pub fn position_to_view(pos: &Position) -> PositionView {
    PositionView {
        symbol: pos.symbol.clone(),
        base_qty: pos.base_qty,
        cost_basis: pos.cost_basis,
        last_mark: pos.last_mark,
        // Summed for scannability; kept explicit so an empty field is never shown.
        pnl: trading_core::Money::from_decimal(
            pos.realized_pnl.amount() + pos.unrealized_pnl.amount(),
        ),
        pnl_pct: Decimal::ZERO,
        exposure_pct: Decimal::ZERO,
    }
}

// ── Phase D+ — Trail-mirror Subscription bridge (ui-rethink-phase-d-trail-followup) ─
//
// R1.1: `trail_mirror_subscription` builds an iced `Subscription` wrapping the
// `TrailMirrorHandle::tick_tx` broadcast sender.  Mirrors `BusRecipe` above.
//
// R1.2: The `From<reflection::trail_mirror::TrailMirrorTick> for TrailMirrorUiTick`
// conversion lives here (under `#[cfg(feature = "live")]`) so `state.rs` (the
// `Message` API) never sees a `reflection` import.

use crate::state::{ReconstructedTrailUi, TrailMirrorUiTick, TrailStageUi};
use crate::widgets::trail_node::{TrailNode, TrailNodeKind};
use reflection::trail_mirror::TrailMirrorHandle;

/// Build an iced `Subscription` that delivers `Message::TrailMirrorTick`
/// messages from the trail-mirror's broadcast channel.
///
/// Returns `iced::Subscription::none()` if the handle is `None` (mirror not
/// armed — e.g. `tick_bus_capacity = 0` in config).
pub fn trail_mirror_subscription(handle: TrailMirrorHandle) -> iced::Subscription<Message> {
    iced::advanced::subscription::from_recipe(TrailMirrorRecipe { handle })
}

/// iced `Recipe` wrapping the `TrailMirrorHandle::tick_tx` broadcast sender.
/// One recipe, batched alongside `BusRecipe` + `ServerTimeRecipe`.
struct TrailMirrorRecipe {
    handle: TrailMirrorHandle,
}

impl Recipe for TrailMirrorRecipe {
    type Output = Message;

    fn hash(&self, state: &mut Hasher) {
        use std::any::TypeId;
        use std::hash::Hash;
        // Stable identity: one recipe per subscription batch.
        TypeId::of::<Self>().hash(state);
        // Static discriminant so iced never merges this with BusRecipe.
        0xD0_05u16.hash(state);
    }

    fn stream(self: Box<Self>, _input: EventStream) -> BoxStream<'static, Self::Output> {
        // Subscribe eagerly (before the stream is first polled) to avoid the
        // publish-before-subscribe race — mirrors BusRecipe's pattern.
        let rx = self.handle.tick_tx.subscribe();
        trail_mirror_stream_impl(rx)
    }
}

/// Inner stream logic for `TrailMirrorRecipe`, extracted so integration tests
/// can drive it directly without needing a running iced application or an
/// `EventStream`.
///
/// - Loops on `rx.recv()`, converting each `TrailMirrorTick` to
///   `Message::TrailMirrorTick(TrailMirrorUiTick::from(tick))`.
/// - On `Lagged(n)`: logs a warning and continues (R1.5 drop-on-lag policy).
/// - On `Closed`: logs at debug level and terminates the stream cleanly.
///
/// The caller (i.e. `Recipe::stream`) is responsible for subscribing eagerly
/// before passing `rx` here, to avoid the publish-before-subscribe race.
#[must_use]
pub fn trail_mirror_stream_impl(
    mut rx: tokio::sync::broadcast::Receiver<reflection::trail_mirror::TrailMirrorTick>,
) -> BoxStream<'static, Message> {
    Box::pin(async_stream::stream! {
        loop {
            match rx.recv().await {
                Ok(tick) => yield Message::TrailMirrorTick(TrailMirrorUiTick::from(tick)),
                Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                    warn!(channel = "trail_mirror", skipped = n, "broadcast lagged — dropping");
                    // Continue: lag is not fatal; the cockpit re-fetches on
                    // the next visible chevron click (R1.5 drop-on-lag policy).
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                    // Mirror task exited (agent shutdown or config disabled).
                    debug!(channel = "trail_mirror", "broadcast closed — stopping recipe");
                    break;
                }
            }
        }
    })
}

/// Crate-boundary conversion: `reflection::trail_mirror::TrailMirrorTick`
/// → `crate::state::TrailMirrorUiTick`.
///
/// Lives here (under `#[cfg(feature = "live")]`) so `state.rs` never imports
/// `reflection::*` types (Q2 (b) resolution).
impl From<reflection::trail_mirror::TrailMirrorTick> for TrailMirrorUiTick {
    fn from(tick: reflection::trail_mirror::TrailMirrorTick) -> Self {
        match tick {
            reflection::trail_mirror::TrailMirrorTick::TrailReady(boxed) => {
                let fill = trail_stage_to_ui(&boxed.fill);
                let signal = trail_stage_to_ui(&boxed.signal);
                let forecast = trail_stage_to_ui(&boxed.forecast);
                let debate = trail_stage_to_ui(&boxed.debate);
                // Pre-build TrailNode structs (upstream-first: Forecast, LlmDebate, Signal, Fill)
                // so screens::trail::view can borrow &TrailNode with the Cockpit's lifetime
                // (trail_node::view<'a>(node: &'a TrailNode) -> Element<'a>).
                let nodes = vec![
                    TrailNode {
                        kind: TrailNodeKind::Forecast,
                        timestamp: forecast.timestamp.clone(),
                        actor: forecast.actor.clone(),
                        headline: forecast.headline.clone(),
                    },
                    TrailNode {
                        kind: TrailNodeKind::LlmDebate,
                        timestamp: debate.timestamp.clone(),
                        actor: debate.actor.clone(),
                        headline: debate.headline.clone(),
                    },
                    TrailNode {
                        kind: TrailNodeKind::Signal,
                        timestamp: signal.timestamp.clone(),
                        actor: signal.actor.clone(),
                        headline: signal.headline.clone(),
                    },
                    TrailNode {
                        kind: TrailNodeKind::Fill,
                        timestamp: fill.timestamp.clone(),
                        actor: fill.actor.clone(),
                        headline: fill.headline.clone(),
                    },
                ];
                TrailMirrorUiTick::TrailReady(Box::new(ReconstructedTrailUi {
                    audit_id: SmolStr::new(&boxed.audit_id),
                    fill,
                    signal,
                    forecast,
                    debate,
                    nodes,
                }))
            }
            reflection::trail_mirror::TrailMirrorTick::TrailUpdated(s) => {
                TrailMirrorUiTick::TrailUpdated(SmolStr::new(s))
            }
        }
    }
}

fn trail_stage_to_ui(stage: &reflection::trail_mirror::TrailStage) -> TrailStageUi {
    // TrailStageUi fields are Option<String> (not SmolStr) so trail.rs can
    // borrow them from model with the Cockpit's lifetime (avoids E0515).
    TrailStageUi {
        timestamp: stage.timestamp.clone(),
        actor: stage.actor.clone(),
        headline: stage.headline.clone(),
        raw_payload: stage.raw_payload.clone(),
    }
}

// ── cockpit-activity-status-bar v0.1.0 — ActivityRecipe (T-D-N5) ────────────
//
// Subscribes to `bus.activity()` (the broadcast channel added to `EventBus`
// in Wave A) and emits one `Message::ActivityEventReceived(event)` per
// `ActivityEvent`. Lag is handled the same way as every other BusRecipe
// channel: warn + continue; Closed ends the stream cleanly.
//
// `stream_impl` is extracted (mirror of `lab/progress.rs`) so integration
// tests can drive it directly without needing a running iced application.

/// iced `Recipe` that subscribes to the activity broadcast channel and
/// emits `Message::ActivityEventReceived` messages into the cockpit loop.
///
/// Always in the batch [`subscription_batch`] builds (`SubscriptionVariant::Activity`).
pub struct ActivityRecipe {
    pub bus: Arc<EventBus>,
}

impl Recipe for ActivityRecipe {
    type Output = Message;

    fn hash(&self, state: &mut Hasher) {
        use std::any::TypeId;
        use std::hash::Hash;
        TypeId::of::<Self>().hash(state);
        // Static discriminant so iced never merges this with BusRecipe.
        0xAC71_u16.hash(state);
    }

    fn stream(self: Box<Self>, _input: EventStream) -> BoxStream<'static, Self::Output> {
        // Subscribe eagerly (before the stream is first polled) to avoid
        // the publish-before-subscribe race — mirrors BusRecipe pattern.
        let rx = self.bus.activity().subscribe();
        activity_stream_impl(rx)
    }
}

/// Inner stream logic for `ActivityRecipe`, extracted so integration tests
/// can drive it directly without needing a running iced application.
///
/// - Loops on `rx.recv()`, yielding `Message::ActivityEventReceived(event)`.
/// - On `Lagged(n)`: logs a warning and continues (display-only; no replay).
/// - On `Closed`: logs at debug level and terminates the stream cleanly.
#[must_use]
pub fn activity_stream_impl(
    mut rx: tokio::sync::broadcast::Receiver<ActivityEvent>,
) -> BoxStream<'static, Message> {
    Box::pin(async_stream::stream! {
        loop {
            match rx.recv().await {
                Ok(event) => yield Message::ActivityEventReceived(event),
                Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                    warn!(
                        target: "ui.activity",
                        lagged = n,
                        "ActivityRecipe missed events — display may be briefly stale"
                    );
                    // Continue: lag is not fatal. The tape may show stale
                    // state until the next event lands (R6.3 contract).
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                    debug!(target: "ui.activity", "activity broadcast closed — stopping recipe");
                    break;
                }
            }
        }
    })
}

// ── subscription-pipe-server-time-template — ServerTimeRecipe helper ─────────
//
// Extracted so integration tests can drive the stream directly without
// constructing a running iced application or an `EventStream`.
//
// See `crates/ui/tests/server_time_recipe_stream.rs` for the test suite.
//
// ## K8 mitigation (same as `LabProgressRecipe` / `TrailMirrorRecipe`)
//
// `tokio::time::interval()` must be created inside the tokio runtime
// context. The `rt_handle.enter()` guard is scoped to a `{ ... }` block
// that ends **before** `Box::pin(...)`, so the `EnterGuard` (which is
// `!Send`) does not leak into the returned `BoxStream<'static, Message>`
// (which must be `Send + 'static` on native per iced_futures contract).

/// Inner stream logic for `ServerTimeRecipe`, extracted so integration tests
/// can drive it directly without needing a running iced application or an
/// `EventStream`.
///
/// Emits `Message::ServerTimeTick(Timestamp::now())` once per second.
/// The first (immediate) tick from `tokio::time::interval` is skipped so
/// the clock shows the time ~1 s after subscription, not immediately at boot.
///
/// The stream never terminates — `ServerTimeRecipe` is a process-lifetime
/// always-on recipe (K2 contract). The only way to stop it is to drop the
/// `BoxStream` (i.e. iced removes the subscription).
///
/// ## Runtime context
///
/// `rt_handle` must be the agent-runtime `Handle` (the multi-thread tokio
/// runtime spawned in `cockpit_live::main`). On iced's `futures::ThreadPool`
/// executor there is no tokio reactor context; this helper enters it via
/// `rt_handle.enter()` so `tokio::time::interval` finds the time driver.
/// The guard is dropped before `Box::pin` per K8.
#[must_use]
pub fn server_time_stream_impl(rt_handle: &tokio::runtime::Handle) -> BoxStream<'static, Message> {
    use std::time::Duration;
    use trading_core::Timestamp;

    let mut interval = {
        let _guard = rt_handle.enter();
        tokio::time::interval(Duration::from_secs(1))
    };
    Box::pin(async_stream::stream! {
        // Skip the first (immediate) tick so the first ServerTimeTick
        // arrives ~1 s after subscription, not immediately at boot.
        interval.tick().await;
        loop {
            interval.tick().await;
            yield Message::ServerTimeTick(Timestamp::now());
        }
    })
}

// ── subscription-pipe-toast-dismiss-template — ToastDismissRecipe helper ─────
//
// Extracted so integration tests can drive the stream directly without
// constructing a running iced application or an `EventStream`.
//
// Mirrors `server_time_stream_impl` (above) pattern: tokio interval inside
// `rt_handle.enter()` guard, guard dropped before `Box::pin(...)` so the
// `EnterGuard` (`!Send`) does not leak into the `BoxStream<'static, Message>`.
//
// See `ServerTimeRecipe` / `server_time_stream_impl` for the full K8 rationale.

/// Inner stream logic for `ToastDismissRecipe`, extracted for test reachability.
///
/// Emits `Message::ToastTick(Instant::now())` every 500 ms.
/// The first tick from `tokio::time::interval` is skipped so the first
/// `ToastTick` arrives ~500 ms after subscription.
///
/// The stream never terminates — `ToastDismissRecipe` is an always-on
/// process-lifetime recipe (same as `ServerTimeRecipe`).
///
/// ## Runtime context
///
/// `rt_handle` must be the agent-runtime `Handle`. Entered via `rt_handle.enter()`
/// before `tokio::time::interval` is called; guard dropped before `Box::pin`.
#[must_use]
pub fn toast_dismiss_stream_impl(
    rt_handle: &tokio::runtime::Handle,
) -> BoxStream<'static, Message> {
    use std::time::{Duration, Instant};

    let mut interval = {
        let _guard = rt_handle.enter();
        tokio::time::interval(Duration::from_millis(500))
    };
    Box::pin(async_stream::stream! {
        // Skip the first (immediate) tick so the first ToastTick arrives
        // ~500 ms after subscription, not immediately at boot.
        interval.tick().await;
        loop {
            interval.tick().await;
            yield Message::ToastTick(Instant::now());
        }
    })
}

// ── F6 forward-plan recipe (advisor-forward-plan v0.1.0 / ADR-0062 § D4) ─────
//
// The agent supervisor sends a `core`-typed `agent::ForwardLaunchReply` over the
// `RunHandles.plan_tx` channel for each `ForwardCommand::Launch` (bug-log #244: the
// launch's plan, or its refusal, under the launch's ticket); the iced thread holds
// the matching `mpsc::Receiver`. THIS recipe is the "last mile": it drains that
// receiver, mirrors each plan into the pure-`ui` `ForwardPlanView` at the recipe
// boundary (the existing `#[cfg(feature = "live")]` adapter — the engine/agent type
// never reaches iced state), and emits `Message::ForwardPlanReceived(ticket, view)`
// or `Message::ForwardLaunchRefused(ticket)` (`forward_launch_reply_to_message`).
// Without it, `plan_rx` is never consumed and the live Plan screen stays Empty (the
// gap this wiring closes).
//
// mpsc precedent: `LabProgressRecipe` (tokio mpsc in `Arc<Mutex<Option<_>>>`,
// taken once in `stream()`). The Plan channel is process-lifetime (one cockpit,
// one launch supervisor) so no salt is needed — a single take is correct.

/// iced `Recipe` that drains the F6 forward-plan return channel and emits one
/// message per `agent::ForwardLaunchReply` (bug-log #244).
///
/// Batched by [`subscription_batch`] while `SubscriptionCtx::forward_plan` is `Some`.
/// Mirrors `LabProgressRecipe`'s tokio-mpsc-in-`Mutex` ownership: the receiver
/// is `take()`-n from the `Arc<Mutex<Option<_>>>` in `stream()`.
pub struct ForwardPlanRecipe {
    pub rt_handle: tokio::runtime::Handle,
    pub rx: Arc<std::sync::Mutex<Option<tokio::sync::mpsc::Receiver<agent::ForwardLaunchReply>>>>,
}

impl Recipe for ForwardPlanRecipe {
    type Output = Message;

    fn hash(&self, state: &mut Hasher) {
        use std::any::TypeId;
        use std::hash::Hash;
        TypeId::of::<Self>().hash(state);
        // Static discriminant so iced never merges this with another recipe.
        0xF6_F6u16.hash(state);
    }

    fn stream(self: Box<Self>, _input: EventStream) -> BoxStream<'static, Self::Output> {
        // K8 — enter the tokio runtime context to safely take the
        // `tokio::sync::mpsc::Receiver`, then drop the guard before `Box::pin`
        // so the returned `BoxStream` stays `Send + 'static`.
        let rx_opt = {
            let _guard = self.rt_handle.enter();
            self.rx
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take()
        };
        forward_plan_stream_impl(rx_opt)
    }
}

/// Inner stream logic for `ForwardPlanRecipe`, extracted so the relay
/// integration test can drive it directly without a running iced application or
/// an `EventStream`. THIS is the function the relay test exercises — proving the
/// channel→`Message` "last mile" the fixture render tests bypass.
///
/// - `Some(rx)`: maps each received `agent::ForwardLaunchReply` through
///   [`forward_launch_reply_to_message`] (a plan to
///   `Message::ForwardPlanReceived(ticket, ForwardPlanView::from_plan(&plan))`, a
///   refusal to `Message::ForwardLaunchRefused(ticket)`, bug-log #244) until the
///   sender drops; then yields `Message::ForwardLaunchChannelClosed` once (the agent
///   side ended, so no launch in flight will be answered: bug-log #244, the
///   `BakeoffNarrationTaskEnded` precedent of bug-log #202) and ends.
/// - `None` (double-`stream()` after the receiver was already taken): yields
///   nothing.
#[must_use]
pub fn forward_plan_stream_impl(
    rx_opt: Option<tokio::sync::mpsc::Receiver<agent::ForwardLaunchReply>>,
) -> BoxStream<'static, Message> {
    Box::pin(async_stream::stream! {
        if let Some(mut rx) = rx_opt {
            while let Some(reply) = rx.recv().await {
                // The ONE place `ui` reads the agent plan type (the INVARIANT
                // seam) — mirror at the recipe boundary so iced state stays pure.
                yield forward_launch_reply_to_message(reply);
            }
            debug!(channel = "forward_plan", "plan channel closed — stopping recipe");
            yield Message::ForwardLaunchChannelClosed;
        }
        // If rx_opt was None: yields nothing (double-stream() after .take()).
    })
}

/// Map one agent reply into the message that lands it (bug-log #244): the echoed
/// `launch_id` becomes the [`ForwardLaunchTicket`](crate::forward_plan::ForwardLaunchTicket)
/// it may land on.
#[must_use]
pub fn forward_launch_reply_to_message(reply: agent::ForwardLaunchReply) -> Message {
    match reply {
        agent::ForwardLaunchReply::Planned(plan) => Message::ForwardPlanReceived(
            crate::forward_plan::ForwardLaunchTicket::from_raw(plan.launch_id),
            crate::forward_plan::ForwardPlanView::from_plan(&plan),
        ),
        agent::ForwardLaunchReply::Refused { launch_id } => Message::ForwardLaunchRefused(
            crate::forward_plan::ForwardLaunchTicket::from_raw(launch_id),
        ),
    }
}

// ── F9 narration-outcome recipe (advisor-llm-narration / ADR-0064 § D3) ──────
//
// Symmetric with F6's plan recipe. The agent narration task sends a `core`-clean
// `agent::NarrationReply { request_id, outcome }` over the
// `RunHandles.narration_outcome_tx` channel; the iced thread holds the matching
// `mpsc::Receiver`. THIS recipe drains it, maps each outcome into the pure-`ui`
// `crate::leaderboard::NarrationOutcome` at the single adapter (below), and emits
// `BakeoffNarrationCompleted(ticket, outcome)` (bug-log #202). Without it, the channel
// is never consumed and "Explain" can only ever show the templated fallback.

/// iced `Recipe` that drains the F9 narration-outcome return channel and emits
/// `Message::BakeoffNarrationCompleted` per `agent::NarrationReply`.
///
/// Batched by [`subscription_batch`] while `SubscriptionCtx::narration_outcome` is
/// `Some`. Same tokio-mpsc-in-`Mutex` ownership as `ForwardPlanRecipe`.
pub struct NarrationOutcomeRecipe {
    pub rt_handle: tokio::runtime::Handle,
    pub rx: Arc<std::sync::Mutex<Option<tokio::sync::mpsc::Receiver<agent::NarrationReply>>>>,
}

impl Recipe for NarrationOutcomeRecipe {
    type Output = Message;

    fn hash(&self, state: &mut Hasher) {
        use std::any::TypeId;
        use std::hash::Hash;
        TypeId::of::<Self>().hash(state);
        // Static discriminant so iced never merges this with another recipe.
        0xF9_F9u16.hash(state);
    }

    fn stream(self: Box<Self>, _input: EventStream) -> BoxStream<'static, Self::Output> {
        // K8 — same guard discipline as ForwardPlanRecipe.
        let rx_opt = {
            let _guard = self.rt_handle.enter();
            self.rx
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take()
        };
        narration_outcome_stream_impl(rx_opt)
    }
}

/// Inner stream logic for `NarrationOutcomeRecipe`, extracted so the relay
/// integration test can drive it directly. Maps each `agent::NarrationReply`
/// to `Message::BakeoffNarrationCompleted` via [`narration_reply_to_message`];
/// when the sender drops, yields `BakeoffNarrationTaskEnded` once (bug-log #202).
#[must_use]
pub fn narration_outcome_stream_impl(
    rx_opt: Option<tokio::sync::mpsc::Receiver<agent::NarrationReply>>,
) -> BoxStream<'static, Message> {
    Box::pin(async_stream::stream! {
        if let Some(mut rx) = rx_opt {
            while let Some(outcome) = rx.recv().await {
                yield narration_reply_to_message(outcome);
            }
            debug!(channel = "narration_outcome", "narration channel closed — stopping recipe");
            yield Message::BakeoffNarrationTaskEnded;
        }
        // If rx_opt was None: yields nothing (double-stream() after .take()).
    })
}

/// The ONE place `ui` reads `agent::NarrationOutcome`: map it into the pure-`ui`
/// `crate::leaderboard::NarrationOutcome` (the `ForwardPlanView::from_plan`
/// discipline). Both enums are `{ Ready(SmolStr) | FellBack }`; exhaustive so a
/// future agent variant fails to compile here until mapped.
#[must_use]
pub fn narration_outcome_to_ui(
    outcome: agent::NarrationOutcome,
) -> crate::leaderboard::NarrationOutcome {
    match outcome {
        agent::NarrationOutcome::Ready(prose) => crate::leaderboard::NarrationOutcome::Ready(prose),
        agent::NarrationOutcome::FellBack => crate::leaderboard::NarrationOutcome::FellBack,
    }
}

// ── Bake-off progress recipe (advisor-bakeoff-progress — the headline ask) ───
//
// The candidate-granularity sibling of `lab::progress::LabProgressRecipe`. The
// bake-off runs on the side-thread runtime (`leaderboard::runner::spawn_bakeoff`
// → `rt.spawn(run_bakeoff(...))`); `run_bakeoff` emits one
// `backtest::progress::BakeoffProgress { done, total, current_id }` over a
// `BakeoffProgressSender` immediately BEFORE each candidate's `run_scenario`.
// THIS recipe is the "last mile": the iced thread holds the matching
// `mpsc::Receiver<BakeoffProgress>` (in an `Arc<Mutex<Option<_>>>`), this recipe
// `take()`s it in `stream()`, drains it, and emits
// `Message::BakeoffProgress(progress)` → the leaderboard's determinate progress
// bar. Without it the channel is built but never consumed and the bar would stay
// on the indeterminate spinner — the exact "channel built but no recipe consumes
// it" gap that has bitten this project repeatedly. The relay test
// (`bakeoff_progress_relay.rs`) is the verification the fixture render can't give.
//
// Salt-bumped per `BakeoffRunRequested` (the `LabProgressRecipe` pattern) so iced
// sees a fresh identity each run and calls `stream()` again rather than reusing
// the prior (now-closed) stream.

/// iced `Recipe` that drains the bake-off candidate-progress return channel and
/// emits `Message::BakeoffProgress` per `backtest::progress::BakeoffProgress`.
///
/// Batched by [`subscription_batch`] while `SubscriptionCtx::bakeoff_progress` is
/// `Some`. Same tokio-mpsc-in-`Mutex` ownership + per-run salt as
/// [`crate::lab::progress::LabProgressRecipe`].
pub struct BakeoffProgressRecipe {
    /// Agent-runtime handle — entered before `take()` so the `!Send` guard never
    /// leaks into the returned `BoxStream` (K8).
    pub rt_handle: tokio::runtime::Handle,
    /// The receiver, taken once in `stream()`.
    pub rx: Arc<
        std::sync::Mutex<Option<tokio::sync::mpsc::Receiver<backtest::progress::BakeoffProgress>>>,
    >,
    /// Per-run salt (incremented on `BakeoffRunRequested`) so iced treats each
    /// run as a distinct subscription.
    pub salt: u64,
}

impl Recipe for BakeoffProgressRecipe {
    type Output = Message;

    fn hash(&self, state: &mut Hasher) {
        use std::any::TypeId;
        use std::hash::Hash;
        TypeId::of::<Self>().hash(state);
        // Per-run salt (NOT a static discriminant) — a fresh identity each run.
        self.salt.hash(state);
    }

    fn stream(self: Box<Self>, _input: EventStream) -> BoxStream<'static, Self::Output> {
        // K8 — enter the tokio runtime context to safely take the receiver, then
        // drop the guard before `Box::pin` so the `BoxStream` stays `Send + 'static`.
        let rx_opt = {
            let _guard = self.rt_handle.enter();
            self.rx
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take()
        };
        bakeoff_progress_stream_impl(rx_opt)
    }
}

/// Inner stream logic for [`BakeoffProgressRecipe`], extracted so the relay
/// integration test can drive it directly without a running iced application or
/// an `EventStream`. THIS is the function the relay test exercises — proving the
/// channel→`Message` "last mile" the fixture render tests bypass.
///
/// - `Some(rx)`: maps each received `BakeoffProgress` to
///   `Message::BakeoffProgress(progress)` until the sender drops (channel
///   closed → stream ends cleanly; the binary clears `progress` on
///   `BakeoffRunCompleted`, so no terminal "Done" message is needed).
/// - `None` (double-`stream()` after the receiver was already taken): yields
///   nothing (the `lab_progress_recipe_stream.rs` silent-empty guard).
#[must_use]
pub fn bakeoff_progress_stream_impl(
    rx_opt: Option<tokio::sync::mpsc::Receiver<backtest::progress::BakeoffProgress>>,
) -> BoxStream<'static, Message> {
    Box::pin(async_stream::stream! {
        if let Some(mut rx) = rx_opt {
            while let Some(progress) = rx.recv().await {
                yield Message::BakeoffProgress(progress);
            }
            debug!(channel = "bakeoff_progress", "progress channel closed — stopping recipe");
        }
        // If rx_opt was None: yields nothing (double-stream() after .take()).
    })
}

// ── advisor-param-tuning (ADR-0069 T10) — the sweep cell-progress recipe ───────

/// iced `Recipe` that drains the sweep cell-progress return channel and emits
/// `Message::SweepProgress` per `backtest::progress::BakeoffProgress` (the sweep
/// reuses the bake-off progress wire type). A 1:1 sibling of
/// [`BakeoffProgressRecipe`] — same tokio-mpsc-in-`Mutex` ownership + per-run
/// salt — but its stream yields `Message::SweepProgress`, driving the Tune
/// screen's DETERMINATE progress bar.
///
/// Batched by [`subscription_batch`] while `SubscriptionCtx::sweep_progress` is
/// `Some`. THIS is the wiring whose absence would leave the Tune bar stuck on
/// the indeterminate spinner.
pub struct SweepProgressRecipe {
    /// Agent-runtime handle — entered before `take()` so the `!Send` guard never
    /// leaks into the returned `BoxStream` (K8).
    pub rt_handle: tokio::runtime::Handle,
    /// The receiver, taken once in `stream()`.
    pub rx: Arc<
        std::sync::Mutex<Option<tokio::sync::mpsc::Receiver<backtest::progress::BakeoffProgress>>>,
    >,
    /// Per-run salt (incremented on `SweepRunRequested`) so iced treats each run
    /// as a distinct subscription.
    pub salt: u64,
}

impl Recipe for SweepProgressRecipe {
    type Output = Message;

    fn hash(&self, state: &mut Hasher) {
        use std::any::TypeId;
        use std::hash::Hash;
        TypeId::of::<Self>().hash(state);
        self.salt.hash(state);
    }

    fn stream(self: Box<Self>, _input: EventStream) -> BoxStream<'static, Self::Output> {
        // K8 — enter the tokio runtime context to safely take the receiver, then
        // drop the guard before `Box::pin` so the `BoxStream` stays `Send + 'static`.
        let rx_opt = {
            let _guard = self.rt_handle.enter();
            self.rx
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take()
        };
        sweep_progress_stream_impl(rx_opt)
    }
}

/// Inner stream logic for [`SweepProgressRecipe`], extracted so a relay test can
/// drive it directly without a running iced application. Maps each received
/// `BakeoffProgress` to `Message::SweepProgress(progress)` until the sender
/// drops (channel closed → stream ends cleanly; the binary clears `progress` on
/// `SweepRunCompleted`). `None` (double-`stream()`) yields nothing.
#[must_use]
pub fn sweep_progress_stream_impl(
    rx_opt: Option<tokio::sync::mpsc::Receiver<backtest::progress::BakeoffProgress>>,
) -> BoxStream<'static, Message> {
    Box::pin(async_stream::stream! {
        if let Some(mut rx) = rx_opt {
            while let Some(progress) = rx.recv().await {
                yield Message::SweepProgress(progress);
            }
            debug!(channel = "sweep_progress", "sweep progress channel closed — stopping recipe");
        }
        // If rx_opt was None: yields nothing (double-stream() after .take()).
    })
}

/// Build the F9 [`agent::narration::NarrationRequest`] for the "Explain" request
/// `ticket` from the on-screen `BakeoffReportMirror`, the request
/// [`update_and_dispatch_explain`] sends over `narration_request_tx` (bug-log #202).
///
/// This is the iced→agent direction of the narration seam: it names
/// `agent::narration::*` ONLY here, under `#[cfg(feature = "live")]`, never
/// through a `view` fn. The load-bearing prompt facts — winner id, candidate
/// ids, outcome, robustness, reason codes — are mirrored faithfully from the
/// mirror's `RecommendationMirror` + `LeaderRow`s.
///
/// ## Sortino / Calmar fidelity
///
/// `LeaderRow` carries `sortino` and `calmar` (mirrored from `CandidateKpis` in
/// `BakeoffReportMirror::from_report`) so the P3 allowed-number set includes all
/// 6 KPIs: the LLM can faithfully cite Sortino/Calmar and the post-check accepts.
#[must_use]
pub fn narration_request_from_mirror(
    mirror: &crate::leaderboard::BakeoffReportMirror,
    ticket: crate::leaderboard::NarrationTicket,
) -> agent::narration::NarrationRequest {
    use crate::leaderboard::{OutcomeKind, RobustnessLabel};
    use agent::narration::{
        CandidateKpiStrings, NarrationFacts, NarrationOutcome_, NarrationRequest,
    };

    fn outcome_(kind: OutcomeKind) -> NarrationOutcome_ {
        match kind {
            OutcomeKind::ActiveWins => NarrationOutcome_::ActiveWins,
            OutcomeKind::BenchmarkWins => NarrationOutcome_::BenchmarkWins,
            OutcomeKind::AllFragile => NarrationOutcome_::AllFragile,
        }
    }
    fn robustness_str(label: RobustnessLabel) -> SmolStr {
        match label {
            RobustnessLabel::Robust => SmolStr::new("robust"),
            RobustnessLabel::Marginal => SmolStr::new("marginal"),
            RobustnessLabel::Fragile => SmolStr::new("fragile"),
            RobustnessLabel::NotChecked => SmolStr::new("not checked"),
        }
    }

    let rec = &mirror.recommendation;
    let candidate_ids: Vec<SmolStr> = mirror.rows.iter().map(|r| r.strategy.clone()).collect();
    // Canonical KPI strings in the forms `agent::narration::render_kpi_strings`
    // emits (4 dp ratios; plain integer) so P3's exact-string match holds. Both
    // percents go through the agent's own FRACTION × 100 fns, so the two builders
    // cannot drift apart and the digits are the leaderboard's (bug-log #198).
    let candidate_kpi_strings: Vec<CandidateKpiStrings> = mirror
        .rows
        .iter()
        .map(|r| CandidateKpiStrings {
            strategy_id: r.strategy.clone(),
            sharpe: fmt_ratio4(r.sharpe),
            sortino: fmt_ratio4(r.sortino),
            calmar: fmt_ratio4(r.calmar),
            total_return_pct: agent::narration::kpi_return_pct(r.total_return_pct),
            max_drawdown: fmt_pct2(r.max_drawdown),
            trade_count: r.trade_count.to_string(),
        })
        .collect();
    let reason_codes: Vec<SmolStr> = rec.reasons.iter().map(|c| reason_code_str(*c)).collect();

    NarrationRequest {
        request_id: ticket.raw(),
        facts: NarrationFacts {
            outcome: outcome_(rec.outcome),
            winner_id: rec.winner.clone(),
            candidate_ids,
            candidate_kpi_strings,
            winner_robustness_label: rec.winner_robustness.map(robustness_str),
            reason_codes,
        },
    }
}

/// 4-dp ratio formatter — mirrors `agent::narration::render_kpi_strings`'
/// `fmt_ratio4` (Sharpe/Sortino/Calmar canonical form) so P3 exact-match holds.
fn fmt_ratio4(v: f64) -> String {
    use rust_decimal::prelude::FromPrimitive;
    let d = Decimal::from_f64(v).unwrap_or(Decimal::ZERO);
    pad_fractional_kpi(&d.round_dp(4).to_string(), 4)
}

/// The drawdown percent (bug-log #198): `agent::narration::kpi_drawdown_pct`, unsigned.
fn fmt_pct2(d: Decimal) -> String {
    agent::narration::kpi_drawdown_pct(d)
}

/// Pad a decimal string to exactly `places` fractional digits — mirrors
/// `agent::narration::pad_fractional_kpi`.
fn pad_fractional_kpi(raw: &str, places: usize) -> String {
    match raw.split_once('.') {
        Some((int, frac)) if frac.len() >= places => format!("{int}.{}", &frac[..places]),
        Some((int, frac)) => format!("{int}.{frac}{}", "0".repeat(places - frac.len())),
        None => format!("{raw}.{}", "0".repeat(places)),
    }
}

/// Human-readable reason string for a `ui` `ReasonLabel` — mirrors the reason
/// copy `NarrationFacts::from_report` derives from `backtest::ReasonCode`.
fn reason_code_str(label: crate::leaderboard::ReasonLabel) -> SmolStr {
    use crate::leaderboard::ReasonLabel;
    match label {
        ReasonLabel::HighestRobustSharpe => SmolStr::new("highest Sharpe among robust candidates"),
        ReasonLabel::BeatBenchmarkSharpe => SmolStr::new("Sharpe beat the benchmark"),
        ReasonLabel::BenchmarkUndefeated => SmolStr::new("no active strategy beat buy-and-hold"),
        ReasonLabel::AllCandidatesFragile => {
            SmolStr::new("all candidates flagged fragile under resampling")
        }
        ReasonLabel::TieBrokenByReturn => SmolStr::new("Sharpe tie broken by total return"),
        ReasonLabel::TieBrokenByDrawdown => {
            SmolStr::new("Sharpe and return tie broken by lower drawdown")
        }
    }
}

// ── SubscriptionBatchDescriptor seam (Wave C — ADR-0048 v0.2.0; story 2-63) ─
//
// `build_subscription_batch_descriptor_from` returns a `Vec<SubscriptionVariant>`
// listing every recipe the cockpit's batch includes for one set of inputs,
// without constructing any `iced::Subscription`. `subscription_batch` (below)
// turns that same descriptor, variant by variant, into the real batch, and
// `cockpit_live::subscription()` returns it (story 2-63 Wave C1).
//
// Until Wave C1 the bin converted the descriptor itself and pushed five more
// recipes outside it, and no test executed a single conversion arm. The v0.2
// tests asserted descriptor membership only, so a diverging conversion could
// never turn them red (bug-log `#203`).
//
// `crates/ui/tests/subscription_batch_inclusion.rs` now pins the descriptor
// over all 256 input combinations, `SubscriptionCtx::inputs` field by field,
// and the batch's unit count per context against written-out literals AND
// against the descriptor. Its module doc carries the T-T4 probe table, by
// symbol and quoted line.
//
// The 3-arg `build_subscription_batch_descriptor` stays for API compatibility
// (story 2-63 decision 5) and delegates; production no longer calls it.

/// Identifies one recipe variant in the iced subscription batch.
///
/// Each variant is one arm of the private, exhaustive `variant_subscription`: a
/// `Recipe` in `ui::live` or `ui::lab`, `Bus`'s 11-unit batch, or (`ModalEsc`)
/// one `listen_with` unit. Four are always on; the inputs gate the other eight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubscriptionVariant {
    /// `BusRecipe` — live broadcast bus for fills, positions, and portfolio state.
    Bus,
    /// `ServerTimeRecipe` — 1 Hz ticker for the status-bar clock.
    ServerTime,
    /// `TrailMirrorRecipe` — trail-mirror broadcast bridge (present only when
    /// the handle is `Some`).
    Trail,
    /// `LabProgressRecipe` — lab run progress receiver (present only when a run
    /// is in-flight, i.e. `lab_progress_rx` is `Some`).
    LabProgress,
    /// `ActivityRecipe` — activity broadcast channel (always-on).
    Activity,
    /// `TrainingLogRecipe` — training log receiver (present only when a
    /// training run is in-flight, i.e. `training_log_rx` is `Some`).
    TrainingLog,
    /// `ToastDismissRecipe` — 500 ms auto-dismiss ticker (always-on). Also the
    /// activity tape's only purge tick (bug-log `#217`): gating this recipe
    /// stops the purge.
    ToastDismiss,
    /// `ForwardPlanRecipe` — F6 plan return channel (while `plan_rx` is held).
    ForwardPlan,
    /// `NarrationOutcomeRecipe` — F9 narration return channel (while held).
    NarrationOutcome,
    /// `BakeoffProgressRecipe` — bake-off candidate progress (while a run holds it).
    BakeoffProgress,
    /// `SweepProgressRecipe` — sweep cell progress (while a sweep holds it).
    SweepProgress,
    /// `listen_with(esc_closes_modal)` — `Esc` closes the tape-row audit modal
    /// (only while the modal is open).
    ModalEsc,
}

/// Ordered list of recipe variants that the subscription batch includes.
///
/// [`build_subscription_batch_descriptor_from`] produces one, and
/// [`subscription_batch`] turns each variant into its real `iced::Subscription`.
/// Nothing else converts a descriptor.
pub type SubscriptionBatchDescriptor = Vec<SubscriptionVariant>;

/// The v0.2 three-input descriptor, kept for API compatibility only (story 2-63
/// decision 5). Production calls [`subscription_batch`], never this.
///
/// Delegates to [`build_subscription_batch_descriptor_from`] with the five v0.3
/// inputs (`forward_plan`, `narration_outcome`, `bakeoff_progress`,
/// `sweep_progress`, `modal_esc`) at [`Held::No`], so it returns exactly the
/// v0.2 lists. `legacy_three_arg_descriptor_is_pinned_to_its_literal_order`
/// pins it against written-out rows: a compatibility pin, not a wiring pin.
///
/// # Parameters
///
/// - `has_trail`: the trail-mirror handle is held.
/// - `has_lab_progress`: a Lab run's progress receiver is held.
/// - `has_training_log`: a training run's log receiver is held.
///
/// There is no screen parameter: no recipe is gated on the active screen.
#[must_use]
pub fn build_subscription_batch_descriptor(
    has_trail: bool,
    has_lab_progress: bool,
    has_training_log: bool,
) -> SubscriptionBatchDescriptor {
    build_subscription_batch_descriptor_from(SubscriptionBatchInputs {
        trail: has_trail.into(),
        lab_progress: has_lab_progress.into(),
        training_log: has_training_log.into(),
        ..SubscriptionBatchInputs::default()
    })
}

// ── v0.3 subscription batch (story 2-63 Wave C1; ADR-0048 row at its Close) ──
//
// `subscription_batch` IS the cockpit's subscription: `cockpit_live::subscription()`
// only maps `AppState` fields into a `SubscriptionCtx`. The batch tests in
// `tests/subscription_batch_inclusion.rs` call this same function. Each
// inclusion flag (`SubscriptionCtx::inputs`) is meant to read the same OUTER
// `Option` its arm consumes. Nothing enforces that by construction: `inputs()`
// and `variant_subscription` are separate code, so a mis-keyed flag lists a
// variant whose arm then returns `Subscription::none()`. The agreement is pinned
// by `ctx_inputs_key_each_field_on_its_own_option` and
// `subscription_batch_units_match_descriptor`.
// Keying on the outer `Option` is load-bearing: a take-once recipe whose inner
// receiver is already gone must stay batched, because a frame without it makes
// iced's tracker drop the running stream, and the only receiver with it.

/// The F6 plan return channel as `cockpit_live` holds it; [`ForwardPlanRecipe`]
/// takes the receiver once.
pub type ForwardPlanCell =
    Arc<std::sync::Mutex<Option<tokio::sync::mpsc::Receiver<agent::ForwardLaunchReply>>>>;

/// The F9 narration return channel; [`NarrationOutcomeRecipe`] takes it once.
pub type NarrationOutcomeCell =
    Arc<std::sync::Mutex<Option<tokio::sync::mpsc::Receiver<agent::NarrationReply>>>>;

/// The bake-off AND the sweep progress channel: both carry `BakeoffProgress`, so
/// a swapped field in a `SubscriptionCtx` literal compiles (documented residual).
pub type BakeoffProgressCell =
    Arc<std::sync::Mutex<Option<tokio::sync::mpsc::Receiver<backtest::progress::BakeoffProgress>>>>;

/// The Lab run progress channel; `LabProgressRecipe` takes it once.
pub type LabProgressCell =
    Arc<std::sync::Mutex<Option<tokio::sync::mpsc::Receiver<backtest::progress::Progress>>>>;

/// The training-output channel (a std receiver: a run's log lines, then its exit, bug-log
/// `#263`); `TrainingLogRecipe` takes it once.
pub type TrainingLogCell =
    Arc<std::sync::Mutex<Option<std::sync::mpsc::Receiver<crate::lab::trainer::TrainingOutput>>>>;

/// Whether the cockpit holds one recipe's input (its receiver cell or handle).
///
/// An enum, not a `bool`: [`SubscriptionBatchInputs`] has eight of these, and the
/// crate's `warn(clippy::pedantic)` plus CI's `-D warnings` rejects a struct with
/// more than three `bool`s (`struct_excessive_bools`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Held {
    /// The input is present, so the recipe joins the batch.
    Yes,
    /// The input is absent, so the recipe stays out of the batch.
    #[default]
    No,
}

impl From<bool> for Held {
    fn from(held: bool) -> Self {
        if held { Self::Yes } else { Self::No }
    }
}

/// Which optional recipes the batch includes. The four always-on recipes (`Bus`,
/// `ServerTime`, `Activity`, `ToastDismiss`) have no field: they are never gated.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SubscriptionBatchInputs {
    pub trail: Held,
    pub lab_progress: Held,
    pub training_log: Held,
    pub forward_plan: Held,
    pub narration_outcome: Held,
    pub bakeoff_progress: Held,
    pub sweep_progress: Held,
    pub modal_esc: Held,
}

/// Build the subscription-batch descriptor from every input.
///
/// The order is the batch order `cockpit_live` has always used: the seven v0.2
/// variants, then `ForwardPlan`, `NarrationOutcome`, `BakeoffProgress`,
/// `SweepProgress`, `ModalEsc`. iced keys running streams by recipe hash, so the
/// order is not behaviour; it is pinned so a reorder is a visible decision.
#[must_use]
pub fn build_subscription_batch_descriptor_from(
    inputs: SubscriptionBatchInputs,
) -> SubscriptionBatchDescriptor {
    let mut desc = Vec::with_capacity(12);
    desc.push(SubscriptionVariant::Bus);
    desc.push(SubscriptionVariant::ServerTime);
    if inputs.trail == Held::Yes {
        desc.push(SubscriptionVariant::Trail);
    }
    if inputs.lab_progress == Held::Yes {
        desc.push(SubscriptionVariant::LabProgress);
    }
    desc.push(SubscriptionVariant::Activity);
    if inputs.training_log == Held::Yes {
        desc.push(SubscriptionVariant::TrainingLog);
    }
    desc.push(SubscriptionVariant::ToastDismiss);
    if inputs.forward_plan == Held::Yes {
        desc.push(SubscriptionVariant::ForwardPlan);
    }
    if inputs.narration_outcome == Held::Yes {
        desc.push(SubscriptionVariant::NarrationOutcome);
    }
    if inputs.bakeoff_progress == Held::Yes {
        desc.push(SubscriptionVariant::BakeoffProgress);
    }
    if inputs.sweep_progress == Held::Yes {
        desc.push(SubscriptionVariant::SweepProgress);
    }
    if inputs.modal_esc == Held::Yes {
        desc.push(SubscriptionVariant::ModalEsc);
    }
    desc
}

/// Everything [`subscription_batch`] reads, borrowed from `cockpit_live`'s `AppState`.
///
/// Each `Option` is the bin's OUTER `Option` (`Some` while the cockpit holds the
/// cell), never the inner receiver: see [`SubscriptionCtx::inputs`].
#[derive(Clone, Copy)]
pub struct SubscriptionCtx<'a> {
    pub rt_handle: &'a tokio::runtime::Handle,
    pub bus: &'a Arc<EventBus>,
    pub trail: Option<&'a TrailMirrorHandle>,
    pub lab_progress: Option<(&'a LabProgressCell, u64)>,
    pub training_log: Option<(&'a TrainingLogCell, u64)>,
    pub forward_plan: Option<&'a ForwardPlanCell>,
    pub narration_outcome: Option<&'a NarrationOutcomeCell>,
    pub bakeoff_progress: Option<(&'a BakeoffProgressCell, u64)>,
    pub sweep_progress: Option<(&'a BakeoffProgressCell, u64)>,
    pub tape_audit_modal_open: bool,
}

impl SubscriptionCtx<'_> {
    /// The inclusion flags, each from the OUTER `Option` its arm consumes.
    #[must_use]
    pub fn inputs(&self) -> SubscriptionBatchInputs {
        SubscriptionBatchInputs {
            trail: self.trail.is_some().into(),
            lab_progress: self.lab_progress.is_some().into(),
            training_log: self.training_log.is_some().into(),
            forward_plan: self.forward_plan.is_some().into(),
            narration_outcome: self.narration_outcome.is_some().into(),
            bakeoff_progress: self.bakeoff_progress.is_some().into(),
            sweep_progress: self.sweep_progress.is_some().into(),
            modal_esc: self.tape_audit_modal_open.into(),
        }
    }
}

/// The cockpit's whole subscription batch: the descriptor for `ctx.inputs()`,
/// each variant turned into its `iced::Subscription`.
pub fn subscription_batch(ctx: &SubscriptionCtx<'_>) -> iced::Subscription<Message> {
    iced::Subscription::batch(
        build_subscription_batch_descriptor_from(ctx.inputs())
            .into_iter()
            .map(|variant| variant_subscription(ctx, variant)),
    )
}

/// One descriptor variant as a real `iced::Subscription`. Exhaustive (no `_ =>`),
/// so a new variant cannot compile without an arm.
fn variant_subscription(
    ctx: &SubscriptionCtx<'_>,
    variant: SubscriptionVariant,
) -> iced::Subscription<Message> {
    match variant {
        SubscriptionVariant::Bus => subscription(Arc::clone(ctx.bus)),
        SubscriptionVariant::ServerTime => from_recipe(ServerTimeRecipe {
            rt_handle: ctx.rt_handle.clone(),
        }),
        SubscriptionVariant::Trail => match ctx.trail {
            Some(handle) => trail_mirror_subscription(handle.clone()),
            None => iced::Subscription::none(),
        },
        SubscriptionVariant::LabProgress => match ctx.lab_progress {
            Some((rx, salt)) => from_recipe(crate::lab::progress::LabProgressRecipe {
                rt_handle: ctx.rt_handle.clone(),
                rx: Arc::clone(rx),
                salt,
            }),
            None => iced::Subscription::none(),
        },
        SubscriptionVariant::Activity => from_recipe(ActivityRecipe {
            bus: Arc::clone(ctx.bus),
        }),
        SubscriptionVariant::TrainingLog => match ctx.training_log {
            Some((rx, salt)) => from_recipe(crate::lab::training_log::TrainingLogRecipe {
                rt_handle: ctx.rt_handle.clone(),
                rx: Arc::clone(rx),
                salt,
            }),
            None => iced::Subscription::none(),
        },
        SubscriptionVariant::ToastDismiss => from_recipe(ToastDismissRecipe {
            rt_handle: ctx.rt_handle.clone(),
        }),
        SubscriptionVariant::ForwardPlan => match ctx.forward_plan {
            Some(rx) => from_recipe(ForwardPlanRecipe {
                rt_handle: ctx.rt_handle.clone(),
                rx: Arc::clone(rx),
            }),
            None => iced::Subscription::none(),
        },
        SubscriptionVariant::NarrationOutcome => match ctx.narration_outcome {
            Some(rx) => from_recipe(NarrationOutcomeRecipe {
                rt_handle: ctx.rt_handle.clone(),
                rx: Arc::clone(rx),
            }),
            None => iced::Subscription::none(),
        },
        SubscriptionVariant::BakeoffProgress => match ctx.bakeoff_progress {
            Some((rx, salt)) => from_recipe(BakeoffProgressRecipe {
                rt_handle: ctx.rt_handle.clone(),
                rx: Arc::clone(rx),
                salt,
            }),
            None => iced::Subscription::none(),
        },
        SubscriptionVariant::SweepProgress => match ctx.sweep_progress {
            Some((rx, salt)) => from_recipe(SweepProgressRecipe {
                rt_handle: ctx.rt_handle.clone(),
                rx: Arc::clone(rx),
                salt,
            }),
            None => iced::Subscription::none(),
        },
        SubscriptionVariant::ModalEsc => {
            iced::event::listen_with(crate::widgets::journal_transaction_modal::esc_closes_modal)
        }
    }
}

/// iced `Recipe` for the 1 Hz status-bar clock (`Message::ServerTimeTick`).
///
/// Moved here from `bin/cockpit_live.rs` (story 2-63 Wave C1) so the batch the
/// tests build is the batch production builds. The stream is
/// [`server_time_stream_impl`]: it enters `rt_handle` only while it creates the
/// `tokio::time::interval`, and drops the guard BEFORE `Box::pin` (K8). No guard
/// is held while the stream runs.
pub struct ServerTimeRecipe {
    /// Agent-runtime handle, entered only to build the interval.
    pub rt_handle: tokio::runtime::Handle,
}

impl Recipe for ServerTimeRecipe {
    type Output = Message;

    fn hash(&self, state: &mut Hasher) {
        use std::any::TypeId;
        use std::hash::Hash;
        TypeId::of::<Self>().hash(state);
    }

    fn stream(self: Box<Self>, _input: EventStream) -> BoxStream<'static, Self::Output> {
        server_time_stream_impl(&self.rt_handle)
    }
}

/// iced `Recipe` for the 500 ms toast auto-dismiss ticker (`Message::ToastTick`).
///
/// Moved here from `bin/cockpit_live.rs` with [`ServerTimeRecipe`]; the stream is
/// [`toast_dismiss_stream_impl`], with the same K8 guard discipline.
///
/// Also the activity tape's only purge tick: the `ToastTick` arm calls
/// `ActivityTape::purge(now)` (bug-log `#217`). Gating this recipe stops the
/// purge, so it stays always-on.
pub struct ToastDismissRecipe {
    /// Agent-runtime handle, entered only to build the interval.
    pub rt_handle: tokio::runtime::Handle,
}

impl Recipe for ToastDismissRecipe {
    type Output = Message;

    fn hash(&self, state: &mut Hasher) {
        use std::any::TypeId;
        use std::hash::Hash;
        TypeId::of::<Self>().hash(state);
    }

    fn stream(self: Box<Self>, _input: EventStream) -> BoxStream<'static, Self::Output> {
        toast_dismiss_stream_impl(&self.rt_handle)
    }
}

// ── F9 "Explain" dispatch (bug-log #202) ───────────────────────────────────

/// Why an "Explain" request could not be queued for the narration task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplainRefusal {
    /// The request channel is full (its four slots hold queued requests).
    Full,
    /// The narration task has ended (e.g. a kill-switch halt): nothing receives.
    Closed,
    /// No request channel is wired (`narration_request_tx` is `None`).
    Unwired,
}

/// What [`update_and_dispatch_explain`] did after applying its message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplainDispatch {
    /// The message started no new request: nothing was sent.
    Idle,
    /// The new request was queued for the narration task.
    Sent,
    /// The new request was refused, and the narration landed `FellBack`.
    Refused(ExplainRefusal),
}

/// Map one agent reply into the message that lands it: the echoed `request_id`
/// becomes the [`NarrationTicket`](crate::leaderboard::NarrationTicket) the
/// answer may land on, and the outcome goes through [`narration_outcome_to_ui`].
#[must_use]
pub fn narration_reply_to_message(reply: agent::NarrationReply) -> Message {
    Message::BakeoffNarrationCompleted(
        crate::leaderboard::NarrationTicket::from_raw(reply.request_id),
        narration_outcome_to_ui(reply.outcome),
    )
}

/// Apply `msg` with [`crate::state::update`], then send the "Explain" request
/// it started, if any (bug-log #202). The live binary calls this in place of
/// `update`, so the request carries the ticket `update` just minted.
///
/// `msg` started a request when, after `update`, the narration is `InFlight`
/// under a ticket it was not in flight under before, with a `Ready` result on
/// screen. That request goes to `tx` with `try_send`. When the send is refused
/// (`Full`, `Closed`) or there is no channel, the narration lands `FellBack`
/// through `update` (ADR-0064 § D6), so the panel never spins on a request
/// nothing will answer.
#[allow(clippy::result_large_err)] // tokio's TrySendError hands the unsent request back
pub fn update_and_dispatch_explain(
    cockpit: &mut crate::state::Cockpit,
    msg: Message,
    tx: Option<&tokio::sync::mpsc::Sender<agent::narration::NarrationRequest>>,
) -> ExplainDispatch {
    use tokio::sync::mpsc::error::TrySendError;

    let before = cockpit
        .leaderboard_screen_state
        .narration
        .in_flight_ticket();
    crate::state::update(cockpit, msg);
    let st = &cockpit.leaderboard_screen_state;
    let Some(ticket) = st.narration.in_flight_ticket() else {
        return ExplainDispatch::Idle;
    };
    if before == Some(ticket) {
        return ExplainDispatch::Idle;
    }
    let crate::state::PanelState::Ready(mirror) = &st.result else {
        return ExplainDispatch::Idle;
    };
    let refusal = match tx.map(|tx| tx.try_send(narration_request_from_mirror(mirror, ticket))) {
        Some(Ok(())) => {
            tracing::info!(
                winner = %mirror.recommendation.winner,
                request_id = ticket.raw(),
                "F9-NARRATION: NarrationRequest sent to agent task"
            );
            return ExplainDispatch::Sent;
        }
        Some(Err(TrySendError::Full(_))) => ExplainRefusal::Full,
        Some(Err(TrySendError::Closed(_))) => ExplainRefusal::Closed,
        None => ExplainRefusal::Unwired,
    };
    warn!(
        ?refusal,
        "F9-NARRATION: Explain could not be queued — FellBack (bug-log #202)"
    );
    crate::state::update(
        cockpit,
        Message::BakeoffNarrationCompleted(ticket, crate::leaderboard::NarrationOutcome::FellBack),
    );
    ExplainDispatch::Refused(refusal)
}

// ── Forward launch dispatch (bug-log #244) ─────────────────────────────────

/// Why a forward launch `update` recorded could not be sent to the agent's supervisor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForwardLaunchSendRefusal {
    /// No launch config could be built for it.
    NoConfig,
    /// The launch channel is full (its four slots hold queued launches).
    Full,
    /// The agent side has ended: nothing receives.
    Closed,
    /// No launch channel is wired (`forward_tx` is `None`).
    Unwired,
}

/// What [`send_forward_launch`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForwardLaunchDispatch {
    /// The message recorded no new launch: nothing was sent.
    Idle,
    /// The launch was sent under its ticket.
    Sent(crate::forward_plan::ForwardLaunchTicket),
    /// The launch could not be sent; `update` landed `ForwardLaunchRefused` for it.
    Refused(
        crate::forward_plan::ForwardLaunchTicket,
        ForwardLaunchSendRefusal,
    ),
}

/// Send the forward launch `update` just recorded, if any, under its ticket (bug-log #244).
/// `launch_before` is `latest_ticket()` read before `update`; a launch was recorded when the
/// latest ticket differs now. `update` decides what is a launch; this never does. A launch that
/// cannot be sent lands `ForwardLaunchRefused` through `update`, which restores the fallback.
#[allow(clippy::result_large_err)] // tokio's TrySendError hands the unsent launch back
pub fn send_forward_launch(
    cockpit: &mut crate::state::Cockpit,
    launch_before: Option<crate::forward_plan::ForwardLaunchTicket>,
    cfg: Option<agent::ForwardRunConfig>,
    tx: Option<&tokio::sync::mpsc::Sender<agent::ForwardCommand>>,
) -> ForwardLaunchDispatch {
    use tokio::sync::mpsc::error::TrySendError;
    let Some(ticket) = cockpit.forward_plan_screen_state.latest_ticket() else {
        return ForwardLaunchDispatch::Idle;
    };
    if launch_before == Some(ticket) {
        return ForwardLaunchDispatch::Idle;
    }
    let refusal = match (cfg, tx) {
        (None, _) => ForwardLaunchSendRefusal::NoConfig,
        (Some(_), None) => ForwardLaunchSendRefusal::Unwired,
        (Some(cfg), Some(tx)) => {
            let (strategy, symbol) = (cfg.strategy.clone(), cfg.symbol.clone());
            match tx.try_send(agent::ForwardCommand::Launch(agent::ForwardRunConfig {
                launch_id: ticket.raw(),
                ..cfg
            })) {
                Ok(()) => {
                    tracing::info!(
                        strategy = %strategy.0,
                        symbol = %symbol.0,
                        launch_id = ticket.raw(),
                        "F5-LAUNCH: ForwardCommand::Launch sent (bug-log #244)"
                    );
                    return ForwardLaunchDispatch::Sent(ticket);
                }
                Err(TrySendError::Full(_)) => ForwardLaunchSendRefusal::Full,
                Err(TrySendError::Closed(_)) => ForwardLaunchSendRefusal::Closed,
            }
        }
    };
    warn!(
        ?refusal,
        launch_id = ticket.raw(),
        "F5-LAUNCH: forward launch not sent — ForwardLaunchRefused (bug-log #244)"
    );
    crate::state::update(cockpit, Message::ForwardLaunchRefused(ticket));
    ForwardLaunchDispatch::Refused(ticket, refusal)
}

/// Send the forward launch `update` just recorded ([`send_forward_launch`]) and return the
/// message that starts its paper run on screen: `ForwardPaperTradeStarted(budget, fx_note)`
/// only when the launch was sent (bug-log #244). The binary's two dispatch sites (the
/// promotion and the crowned bake-off) both return this, so they cannot differ in when a
/// paper run starts. A refused launch, or no launch, starts nothing: `forward_budget` and
/// `forward_fx` keep the values of the run still going, which the Live P/L, the restored
/// plan's budget line and its export read.
#[must_use]
pub fn launch_forward_paper_run(
    cockpit: &mut crate::state::Cockpit,
    launch_before: Option<crate::forward_plan::ForwardLaunchTicket>,
    cfg: Option<agent::ForwardRunConfig>,
    tx: Option<&tokio::sync::mpsc::Sender<agent::ForwardCommand>>,
    budget: trading_core::Money<trading_core::Usdt>,
    fx_note: Option<trading_core::FxNote>,
) -> Option<Message> {
    match send_forward_launch(cockpit, launch_before, cfg, tx) {
        ForwardLaunchDispatch::Sent(_) => Some(Message::ForwardPaperTradeStarted(budget, fx_note)),
        ForwardLaunchDispatch::Idle | ForwardLaunchDispatch::Refused(..) => None,
    }
}

// ── Forward launch configs (ADR-0060 D6, ADR-0070 D4/D11, bug-log #213) ─────
//
// The two `agent::ForwardRunConfig`s the live binary sends as
// `ForwardCommand::Launch`: one when a bake-off crowns a row, one when "Use this
// config" promotes a tuned Tune config. They were built inline in
// `cockpit_live.rs`, which no integration test can link, so nothing could pin
// which scorecard each carried (bug-log #213). `crates/ui/tests/forward_launch_config.rs`
// pins both, and its source guard keeps the binary from building one of its own.

/// The bake-off's scorecard projected as a plan's confidence check (P0-3,
/// ADR-0075): the four facts of the mirror's `ScorecardView` as the
/// `backtest::bakeoff::ScorecardSummary` the agent copies into
/// `ForwardPlan.confidence`. `None` when the bake-off computed no scorecard.
fn bakeoff_confidence(
    mirror: &crate::leaderboard::BakeoffReportMirror,
) -> Option<backtest::bakeoff::ScorecardSummary> {
    mirror
        .scorecard
        .map(|sc| backtest::bakeoff::ScorecardSummary {
            n_candidates: sc.n_candidates,
            deflated_sharpe: sc.deflated_sharpe,
            crown_clears_dsr: sc.crown_clears_dsr,
            min_btl_years: sc.min_btl_years,
        })
}

/// The launch config for a bake-off that crowned a row (F5-LAUNCH, ADR-0060 § D6):
/// the crowned strategy on the bake-off's coin, `budget` (the F7 EUR→USDT
/// conversion), real-time only (`lookback: None`), the crowned params from
/// `Config` or disk (`param_override: None`, anchor-safe), and that bake-off's own
/// scorecard as the plan's confidence check. `None` when nothing was crowned.
///
/// The binary passes the mirror the `BakeoffRunCompleted(Ok(mirror))` message
/// carries, so the coin, the crown and the scorecard all come from one run.
#[must_use]
pub fn crowned_forward_run_config(
    mirror: &crate::leaderboard::BakeoffReportMirror,
    budget: trading_core::Money<trading_core::Usdt>,
) -> Option<agent::ForwardRunConfig> {
    let row = mirror.crowned_row()?;
    Some(agent::ForwardRunConfig {
        strategy: trading_core::StrategyId::new(row.strategy.as_str()),
        symbol: trading_core::Symbol::new(mirror.coin.as_str()),
        budget,
        lookback: None,
        param_override: None,
        confidence: bakeoff_confidence(mirror),
        launch_id: 0, // the dispatch stamps the launch's ticket (send_forward_launch, bug-log #244)
    })
}

/// The launch config for a promoted Tune config (ADR-0070 § D4): the promotion's
/// strategy on the promotion's coin (the landed grid's, § D10), `budget`,
/// real-time only, and the tuned params as the override. `None` when nothing is
/// promoted. It reads only `cockpit.pending_forward_promotion`, and does not take
/// it: the forward plan's provenance strip reads it too (§ D6).
///
/// `confidence` is `None` whatever bake-off is on the leaderboard (bug-log #213,
/// ADR-0070 § D11). That scorecard's deflated Sharpe and trial count describe
/// the bake-off's slate and crown: the slate's best Sharpe, deflated by the
/// slate's search, with the crown's return shape. A tuned config is not that
/// crown, even on the same coin and family, and its sweep cells are not counted.
#[must_use]
pub fn promoted_forward_run_config(
    cockpit: &crate::state::Cockpit,
    budget: trading_core::Money<trading_core::Usdt>,
) -> Option<agent::ForwardRunConfig> {
    let promotion = cockpit.pending_forward_promotion.as_ref()?;
    Some(agent::ForwardRunConfig {
        strategy: promotion.strategy_id.clone(),
        symbol: promotion.coin.clone(),
        budget,
        lookback: None,
        param_override: Some(promote_params_to_override(&promotion.params)),
        confidence: None,
        launch_id: 0, // the dispatch stamps the launch's ticket (send_forward_launch, bug-log #244)
    })
}

/// The single UI→agent params map (ADR-0070 § D4): the UI-owned
/// [`PromoteParams`](crate::tune::PromoteParams) to the agent-owned
/// `agent::ForwardParamOverride`, the same numbers in the same fields. `k_tenths`
/// carries through verbatim; the agent converts tenths to `Decimal` where it builds
/// the in-memory TOML. It moved here from `cockpit_live.rs` with the launch configs
/// (bug-log #213); this module is `live`-only and already names `agent`, so
/// `cargo tree -p ui` is unchanged (ADR-0070 § D9).
#[must_use]
pub fn promote_params_to_override(
    params: &crate::tune::PromoteParams,
) -> agent::ForwardParamOverride {
    use crate::tune::PromoteParams;
    match *params {
        PromoteParams::Sma { fast_len, slow_len } => {
            agent::ForwardParamOverride::Sma { fast_len, slow_len }
        }
        PromoteParams::Macd { fast, slow, signal } => {
            agent::ForwardParamOverride::Macd { fast, slow, signal }
        }
        PromoteParams::Rsi { period, oversold } => {
            agent::ForwardParamOverride::Rsi { period, oversold }
        }
        PromoteParams::Bollinger { period, k_tenths } => {
            agent::ForwardParamOverride::Bollinger { period, k_tenths }
        }
    }
}

// ── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use agent::config::BusConfig;
    use futures::StreamExt;
    use rust_decimal_macros::dec;
    use trading_core::{
        FeeTier, Liquidity, Money, OrderId, PnlSnapshot, Price, Quantity, Side, Symbol, Timestamp,
    };

    fn make_fill() -> Fill {
        Fill {
            id: trading_core::FillId::new(),
            order_id: OrderId::new(),
            symbol: Symbol::new("BTCUSDT"),
            side: Side::Buy,
            qty: Quantity::new(dec!(0.1)).unwrap(),
            price: Price::new(dec!(40_008)).unwrap(),
            fee: Money::from_decimal(dec!(1.6003)),
            fee_tier: FeeTier::Taker,
            venue_ts: Timestamp::now(),
            local_ts: Timestamp::now(),
            liquidity: Liquidity::Taker,
            transaction_id: None,
        }
    }

    fn make_position(qty: Decimal) -> Position {
        Position {
            symbol: Symbol::new("BTCUSDT"),
            base_qty: qty,
            cost_basis: Money::from_decimal(dec!(10_000)),
            last_mark: Price::new(dec!(40_050)).unwrap(),
            realized_pnl: Money::from_decimal(dec!(5)),
            unrealized_pnl: Money::from_decimal(dec!(7.5)),
        }
    }

    fn make_pnl() -> PnlSnapshot {
        PnlSnapshot {
            cash: Money::from_decimal(dec!(90_000)),
            unrealized: Money::from_decimal(dec!(250)),
            realized: Money::from_decimal(dec!(-120.50)),
            total_equity: Money::from_decimal(dec!(90_129.50)),
            daily_return: Money::from_decimal(dec!(129.50)),
            as_of: Timestamp::now(),
            bar_ts: None,
        }
    }

    #[tokio::test]
    async fn fills_stream_emits_fill_received() {
        let bus = Arc::new(EventBus::new(&BusConfig::default()));
        let mut s = Box::pin(stream_fills(&bus));
        // Give the subscriber a tick to register.
        tokio::task::yield_now().await;
        bus.publish_fill(make_fill());
        let msg = tokio::time::timeout(std::time::Duration::from_secs(2), s.next())
            .await
            .expect("within 2s")
            .expect("stream yielded");
        assert!(matches!(msg, Message::FillReceived(_)), "got {msg:?}");
    }

    #[tokio::test]
    async fn pnl_stream_emits_pnl_refreshed() {
        let bus = Arc::new(EventBus::new(&BusConfig::default()));
        let mut s = Box::pin(stream_pnl(&bus));
        tokio::task::yield_now().await;
        bus.publish_pnl(make_pnl());
        let msg = tokio::time::timeout(std::time::Duration::from_secs(2), s.next())
            .await
            .expect("within 2s")
            .expect("stream yielded");
        assert!(matches!(msg, Message::PnlRefreshed(_)), "got {msg:?}");
    }

    #[tokio::test]
    async fn positions_stream_aggregates_into_full_snapshot() {
        let bus = Arc::new(EventBus::new(&BusConfig::default()));
        let mut s = Box::pin(stream_positions(&bus));
        tokio::task::yield_now().await;
        bus.publish_position(make_position(dec!(0.25)));
        let msg = tokio::time::timeout(std::time::Duration::from_secs(2), s.next())
            .await
            .expect("within 2s")
            .expect("stream yielded");
        match msg {
            Message::PositionsRefreshed(v) => assert_eq!(v.len(), 1),
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[tokio::test]
    async fn positions_stream_removes_flat() {
        let bus = Arc::new(EventBus::new(&BusConfig::default()));
        let mut s = Box::pin(stream_positions(&bus));
        tokio::task::yield_now().await;
        bus.publish_position(make_position(dec!(0.25)));
        let _first = tokio::time::timeout(std::time::Duration::from_secs(2), s.next())
            .await
            .expect("first within 2s");
        bus.publish_position(make_position(Decimal::ZERO));
        let second = tokio::time::timeout(std::time::Duration::from_secs(2), s.next())
            .await
            .expect("second within 2s")
            .expect("second snapshot");
        match second {
            Message::PositionsRefreshed(v) => assert!(v.is_empty()),
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[tokio::test]
    async fn mode_stream_maps_halted_to_external_halt() {
        let bus = Arc::new(EventBus::new(&BusConfig::default()));
        let mut s = Box::pin(stream_mode(&bus));
        tokio::task::yield_now().await;
        bus.publish_mode(AgentBusMode::Halted {
            reason: "halt file detected".into(),
        });
        let msg = tokio::time::timeout(std::time::Duration::from_secs(2), s.next())
            .await
            .expect("within 2s")
            .expect("stream yielded");
        assert!(
            matches!(msg, Message::AgentHaltedExternally(ref r) if r.as_str() == "halt file detected"),
            "got {msg:?}"
        );
    }

    #[test]
    fn fill_conversion_preserves_fields() {
        let f = make_fill();
        let v = fill_to_view(&f);
        assert_eq!(v.symbol, f.symbol);
        assert_eq!(v.price.get(), f.price.get());
        assert_eq!(v.qty.get(), f.qty.get());
    }

    #[test]
    fn position_conversion_sums_pnl() {
        let p = make_position(dec!(0.25));
        let v = position_to_view(&p);
        assert_eq!(v.pnl.amount(), dec!(12.5));
        assert_eq!(v.base_qty, dec!(0.25));
    }

    // ── live-equity-history-durable (T7) — boot hydrate mode-gate seam ──

    /// **T7 seam (A4 / A2).** The boot equity-hydrate gate is issued in
    /// paper/live mode and skipped in research. This is the exact predicate the
    /// `cockpit_live` boot closure branches on (`Task::perform` when true,
    /// `Task::none()` when false), factored out here so the mode gate is a
    /// named, directly-testable seam. Research replay restarts the 2023 series
    /// each boot, so hydrating it would overlap/duplicate a meaningless curve —
    /// research stays session-scoped (R6).
    #[test]
    fn equity_hydrate_gate_issued_in_paper_skipped_in_research() {
        use agent::config::Mode;
        // Paper/live → hydrate is issued.
        assert!(
            should_hydrate_equity_on_boot(&Mode::Paper),
            "paper mode must issue the boot equity hydrate"
        );
        // Research → hydrate is skipped (the duplication-prevention gate).
        assert!(
            !should_hydrate_equity_on_boot(&Mode::Research),
            "research mode must NOT issue the boot equity hydrate (session-scoped)"
        );
    }

    // ── T-D-N5 — ActivityRecipe stream tests ─────────────────────────────────

    fn make_activity_event(id: u64) -> ActivityEvent {
        ActivityEvent {
            id: agent::ActivityId(id),
            kind: agent::ActivityKind::YahooPreload,
            label: format!("test {id}"),
            phase: agent::ActivityPhase::Start { total_units: None },
            ts_ms: 0,
        }
    }

    /// T-D-N5 test 1 — `activity_stream_impl` emits `ActivityEventReceived`
    /// messages in order for 3 events pushed through a fake broadcast.
    #[tokio::test]
    async fn activity_recipe_emits_messages() {
        use tokio::sync::broadcast;

        let (tx, rx) = broadcast::channel::<ActivityEvent>(64);
        let mut stream = activity_stream_impl(rx);

        // Push 3 events.
        for i in 1..=3u64 {
            tx.send(make_activity_event(i)).expect("send ok");
        }

        // Collect 3 messages.
        let mut received = Vec::new();
        for _ in 0..3 {
            let msg = tokio::time::timeout(std::time::Duration::from_secs(2), stream.next())
                .await
                .expect("within 2s")
                .expect("stream yielded");
            received.push(msg);
        }

        assert_eq!(received.len(), 3, "expected 3 messages");
        for (i, msg) in received.iter().enumerate() {
            let id = i as u64 + 1;
            assert!(
                matches!(msg, Message::ActivityEventReceived(e) if e.id == agent::ActivityId(id)),
                "message {i} wrong: {msg:?}"
            );
        }
    }

    /// T-D-N5 test 2 — `activity_stream_impl` swallows `Lagged` errors and
    /// continues (does not panic; stream remains open).
    #[tokio::test]
    async fn activity_recipe_handles_lag() {
        use tokio::sync::broadcast;

        // Small channel (capacity 4) so we can force a lag easily.
        let (tx, rx) = broadcast::channel::<ActivityEvent>(4);

        // Fill the channel completely before the consumer reads — this
        // forces the next send to overflow and the consumer to get Lagged.
        for i in 0..4u64 {
            tx.send(make_activity_event(i)).expect("fill send ok");
        }
        // One more send causes the oldest to be evicted — consumer will see Lagged.
        tx.send(make_activity_event(99)).expect("overflow send ok");

        let mut stream = activity_stream_impl(rx);

        // The stream must NOT panic; it must swallow Lagged and yield the
        // surviving messages. We just verify it produces at least one message
        // after the lagged gap without hanging.
        let msg = tokio::time::timeout(std::time::Duration::from_secs(2), stream.next())
            .await
            .expect("within 2s")
            .expect("stream yielded at least one message after lag");

        assert!(
            matches!(msg, Message::ActivityEventReceived(_)),
            "expected ActivityEventReceived after lag, got {msg:?}"
        );
    }
}
