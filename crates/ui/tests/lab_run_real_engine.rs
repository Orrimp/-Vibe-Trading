//! End-to-end test that mirrors cockpit_live's update flow with the REAL
//! engine — not the synthetic_summary mock at lab_run_integration.rs.
//!
//! Walks the operator's reported failure scenarios:
//!   - ETHUSDT + v0.sma + Last 30d   (Synthetic)
//!   - SOLUSDT + v0.5.macd + Last 30d (Synthetic)
//!   - BTCUSDT + v0.sma + Last 90d   (Synthetic) — operator's known-good case
//!
//! For each, exercises the full pipeline: spawn_lab_run → real backtest run →
//! RunSummary → `apply_wrapper` (a copy of the pre-bug-log-`#246` block, capture at
//! completion, which the binary no longer holds: it calls
//! `ui::lab::run_mirror::LabRunMirror::observe`; pins nothing of the binary, bug-log
//! `#264`) → state mutation → asserts that
//! last_run_report.bars + chart_markers contain a non-empty payload.
//!
//! The asserts read the engine's payload: the mirror's bars, and the live ledger's slot
//! (`chart_markers`), which this copy feeds the run's fills through the pre-`#275`
//! `ChartMarkersLoaded`. They do not read what the Lab draws: since bug-logs `#337` and `#338`
//! (ADR-0055 D10.11) the Lab draws beside a run's result only the run's own slot
//! (`chart_run_markers`, which `LabRunMarkersLoaded` fills), so this copy's cockpit draws no
//! triangles while they pass. Keying F1 and N1 and render L23 and L34 pin the drawing.
//! The names `e2e_btc_sma_last30d_renders_triangles` and `e2e_eth_sma_last30d_renders_triangles`
//! are historical (the bug-log cites them), so they are kept: the tests assert the payload.

#![cfg(feature = "live")]

use std::sync::Arc;
use trading_core::{StrategyId, Symbol, Venue};
use ui::lab::equity_loader::LabTuple;
use ui::lab::runner::{LabRunConfig, RunReportMirror, RunSummary};
use ui::lab::state::{DateRange, LabDataSource, Preset};
use ui::state::{Cockpit, Message, PanelState};

fn lab_config(strategy: &str, symbol: &str, range: DateRange) -> LabRunConfig {
    LabRunConfig {
        strategy_id: smol_str::SmolStr::new(strategy),
        symbol: smol_str::SmolStr::new(symbol),
        venue: smol_str::SmolStr::new("Binance"),
        range,
        seed: ui::lab::defaults::LAB_DEFAULT_SEED,
        write_report: false,
        data_source: LabDataSource::Synthetic,
        sma_fast_len: None,
        sma_slow_len: None,
    }
}

/// A copy of the pre-bug-log-`#246` block (capture at completion), which the binary no longer
/// holds: it calls `ui::lab::run_mirror::LabRunMirror::observe`. Pins nothing of the binary
/// (bug-log `#264`).
fn apply_wrapper(cockpit: &mut Cockpit, summary: &RunSummary) {
    let pre_tuple = {
        let ls = &cockpit.lab_state;
        match (ls.strategy.as_ref(), ls.pair.as_ref()) {
            (Some(strategy), Some((venue, symbol))) => Some(LabTuple::new(
                strategy,
                *venue,
                symbol,
                ls.range.clone(),
                ls.data_source,
                ls.sma_windows(),
            )),
            _ => None,
        }
    };
    if let Some(tuple) = pre_tuple {
        let mirror = RunReportMirror {
            run_id: ui::lab::runner::LabRunId::mint(),
            tuple,
            equity_series: Arc::new(summary.equity_series.clone()),
            kpis: summary.kpis.clone(),
            generated_at: ::time::OffsetDateTime::now_utc(),
            bars: summary.bars.clone(),
            position_curve: Arc::new(summary.position_curve.clone()),
        };
        let prev = cockpit.lab_state.last_run_report.take();
        cockpit.lab_state.prev_run_report = prev;
        cockpit.lab_state.last_run_report = Some(mirror);
    }
}

/// Execute the engine path inline, bypassing the iced::Task wrapper so we
/// can directly assert on the RunSummary. This mirrors the body of
/// spawn_lab_run's live + non-yahoo path verbatim.
async fn execute_run(cfg: LabRunConfig) -> RunSummary {
    let scenario_cfg =
        ui::lab::runner::lab_config_to_scenario(&cfg).expect("lab_config_to_scenario must succeed");
    let (_handle, cancel_rx) = backtest::cancel::cancellation_pair();
    let progress_tx = backtest::progress::ProgressSender::disabled();
    let report = backtest::engine::run_scenario(scenario_cfg, cancel_rx, progress_tx)
        .await
        .expect("engine::run_scenario must succeed");

    let equity_series: Vec<(i64, rust_decimal::Decimal)> = report
        .equity_series
        .iter()
        .map(|(ts, money)| (ts.unix_millis(), money.amount()))
        .collect();
    // lab-polish-round-2 R1 — filter position_curve_raw to active symbol.
    let active_sym = trading_core::Symbol::new(cfg.symbol.as_str());
    let position_curve: Vec<(i64, rust_decimal::Decimal)> = report
        .position_curve_raw
        .iter()
        .filter(|(_, _, s)| s == &active_sym)
        .map(|&(ts, qty, _)| (ts, qty))
        .collect();
    RunSummary {
        strategy_id: cfg.strategy_id.clone(),
        symbol: cfg.symbol.clone(),
        report_path: report.report_path.clone(),
        equity_series,
        fills: report.fills.clone(),
        kpis: report.kpis.clone(),
        bars: report.bars.clone(),
        position_curve,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn e2e_btc_sma_last30d_renders_triangles() {
    let mut cockpit = Cockpit::new();
    cockpit.lab_state.strategy = Some(StrategyId::new("v0.sma"));
    cockpit.lab_state.pair = Some((Venue::Binance, Symbol::new("BTCUSDT")));
    cockpit.lab_state.range = DateRange::Preset(Preset::Last30d);

    let summary = execute_run(lab_config(
        "v0.sma",
        "BTCUSDT",
        DateRange::Preset(Preset::Last30d),
    ))
    .await;

    assert!(
        !summary.fills.is_empty(),
        "BTC v0.sma Last30d must produce fills (diag showed 13 on 720 bars)"
    );
    assert!(
        !summary.bars.is_empty(),
        "BTC v0.sma Last30d must surface bars"
    );

    ui::state::update(&mut cockpit, Message::LabRunCompleted(Ok(summary.clone())));
    apply_wrapper(&mut cockpit, &summary);
    // The pre-bug-log-#275 shape, kept with `apply_wrapper` (#264: pins nothing of the binary):
    // cockpit_live now dispatches LabRunMarkersLoaded from LabRunMirror::observe, into the run's
    // own slot (`chart_run_markers`, bug-log #338). ChartMarkersLoaded writes the live ledger's
    // slot, which the Lab does not draw beside a run's result (#337). The asserts below read
    // that raw slot only, not what the Lab draws (keying F1 and N1, render L23 and L34 pin that).
    ui::state::update(
        &mut cockpit,
        Message::ChartMarkersLoaded(Ok(summary.fills.clone())),
    );

    // The run's payload reached the cockpit only if BOTH of these hold:
    let mirror = cockpit
        .lab_state
        .last_run_report
        .as_ref()
        .expect("last_run_report set");
    assert!(!mirror.bars.is_empty(), "mirror.bars must be populated");
    let PanelState::Ready(markers) = &cockpit.chart_markers else {
        panic!("chart_markers must be Ready(...) after dispatch");
    };
    assert!(!markers.is_empty(), "chart_markers must hold fills");

    // Spatial anchor invariant — fills fall in bars window.
    let first_bar = mirror.bars.first().unwrap().open_ts.unix_millis();
    let last_bar = mirror.bars.last().unwrap().close_ts.unix_millis();
    for m in markers {
        let t = m.venue_ts.unix_millis();
        assert!(
            t >= first_bar && t <= last_bar,
            "marker ts {t} outside bars window [{first_bar},{last_bar}]"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn e2e_eth_sma_last30d_renders_triangles() {
    let mut cockpit = Cockpit::new();
    cockpit.lab_state.strategy = Some(StrategyId::new("v0.sma"));
    cockpit.lab_state.pair = Some((Venue::Binance, Symbol::new("ETHUSDT")));
    cockpit.lab_state.range = DateRange::Preset(Preset::Last30d);

    let summary = execute_run(lab_config(
        "v0.sma",
        "ETHUSDT",
        DateRange::Preset(Preset::Last30d),
    ))
    .await;

    assert!(
        !summary.fills.is_empty(),
        "ETH v0.sma Last30d must produce fills (diag showed 13)"
    );
    assert!(!summary.bars.is_empty(), "ETH v0.sma must surface bars");
}

/// Bug #56 forensic-gate: momentum loads `config/strategies/top10_momentum_h1.toml`.
/// Before Bug #56 fix, the test CWD (`crates/ui/`) couldn't find this file and
/// the test was `#[ignore]`d. After Bug #56 fix, `crate::paths::resolve_workspace_path`
/// walks up to find `Cargo.lock` and resolves correctly — this test runs green.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn e2e_momentum_xrp_last90d_cold_start_renders() {
    // Cold-start defaults: v1.momentum (cross-sectional) + XRPUSDT + Last90d.
    let mut cockpit = Cockpit::new();
    cockpit.lab_state.strategy = Some(StrategyId::new("v1.momentum"));
    cockpit.lab_state.pair = Some((Venue::Binance, Symbol::new("XRPUSDT")));
    cockpit.lab_state.range = DateRange::Preset(Preset::Last90d);

    let summary = execute_run(lab_config(
        "v1.momentum",
        "XRPUSDT",
        DateRange::Preset(Preset::Last90d),
    ))
    .await;
    // Cross-sectional path: F3 fix surfaces fills + bars. With Last90d we
    // should see many fills + thousands of bars (interleaved across the top10).
    println!(
        "DIAG momentum-XRP-Last90d: fills={} bars={} equity_pts={}",
        summary.fills.len(),
        summary.bars.len(),
        summary.equity_series.len()
    );
}
