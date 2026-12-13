//! bug-log #244 (ADR-0062 § D4 and ADR-0060 § D6 as amended): every plan the agent builds,
//! and every refusal it sends, carries the ticket of the launch it answers.
//!
//! - A1 [`every_plan_path_echoes_its_launch_ticket`]: `build_forward_plan_from_registry`, on
//!   the crowned paths (`v0.sma`, `v0.buyhold`) and the override paths (`Sma`, `Macd`, `Rsi`,
//!   `Bollinger`), returns `ForwardPlan::launch_id == cfg.launch_id` for two tickets; the two
//!   plans of a path differ in `launch_id` and agree in strategy, symbol and rule. Every path
//!   returns through `build_forward_plan`, the single `ForwardPlan` constructor, which copies
//!   the ticket.
//! - A2 [`a_refusal_echoes_its_launch_ticket`]: `ForwardLaunchReply::refused(&cfg)` is
//!   `Refused { launch_id: cfg.launch_id }` for the same two tickets, and
//!   `ForwardLaunchReply::launch_id` reads the ticket of a `Planned` and a `Refused` reply.
//!
//! - A3 [`the_runtime_answers_each_launch_under_its_ticket`] (review round R7): the real
//!   `agent::runtime::run`, booted as the cockpit boots it (`forward_rx` and `plan_tx`
//!   wired). In paper mode the supervisor answers an unknown strategy with
//!   `Refused { launch_id }` (its build fails, the old loop keeps running) and `v0.sma` with
//!   `Planned` echoing its ticket; in research mode, where no supervisor runs, the same
//!   `v0.sma` launch is `Refused`. Two-sided on both axes: the same id differs by mode, and
//!   in one paper run the two ids differ by whether they build. After `cancel` the plan
//!   channel closes with nothing more on it: one answer per launch.
//!
//! The cockpit's side (the relay, the dispatch, `update`) is pinned by
//! `crates/ui/tests/forward_launch_ticket.rs`; the research-mode refuser by
//! `agent::runtime::tests::research_mode_refuses_every_forward_launch_with_its_ticket`.
//! A1 and A2 are in-memory only: no disk TOML is read by these paths' `Config::default()` /
//! override generators, and no clock (a fixed timestamp). A3 boots a runtime over a temp
//! dir (ledger, halt file, an empty data root) with every wait bounded; its paper feed
//! points at `ws://127.0.0.1:9`, so nothing leaves the machine (the feed's failure to
//! connect does not touch the supervisor, which reads only the command channel).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use agent::{
    ForwardLaunchReply, build_forward_plan_from_registry,
    config::{ForwardParamOverride, ForwardRunConfig},
};
use rust_decimal_macros::dec;
use time::OffsetDateTime;
use trading_core::{Money, Price, StrategyId, Symbol, Timestamp, Usdt};

/// The two tickets every case is run with: a small one and one using all 64 bits.
const TICKETS: [u64; 2] = [3, 0x0123_4567_89AB_CDEF];

fn cfg(
    strategy: &str,
    param_override: Option<ForwardParamOverride>,
    launch_id: u64,
) -> ForwardRunConfig {
    ForwardRunConfig {
        strategy: StrategyId::new(strategy),
        symbol: Symbol::new("BTCUSDT"),
        budget: Money::<Usdt>::from_decimal(dec!(200)),
        lookback: None,
        param_override,
        confidence: None,
        launch_id,
    }
}

fn ts() -> Timestamp {
    Timestamp::new(OffsetDateTime::UNIX_EPOCH + time::Duration::seconds(1_700_000_000))
}

/// The plan paths A1 runs: the crowned ones (no override) and each override family.
fn paths() -> Vec<(&'static str, &'static str, Option<ForwardParamOverride>)> {
    vec![
        ("v0.sma (crowned)", "v0.sma", None),
        ("v0.buyhold (crowned)", "v0.buyhold", None),
        (
            "Sma{10,20} override",
            "v0.5.sma",
            Some(ForwardParamOverride::Sma {
                fast_len: 10,
                slow_len: 20,
            }),
        ),
        (
            "Macd{8,21,5} override",
            "v0.5.macd",
            Some(ForwardParamOverride::Macd {
                fast: 8,
                slow: 21,
                signal: 5,
            }),
        ),
        (
            "Rsi{14,30} override",
            "v0.5.rsi",
            Some(ForwardParamOverride::Rsi {
                period: 14,
                oversold: 30,
            }),
        ),
        (
            "Bollinger{20,20} override",
            "v0.5.bbands",
            Some(ForwardParamOverride::Bollinger {
                period: 20,
                k_tenths: 20,
            }),
        ),
    ]
}

/// **A1 (bug-log #244).** Every plan path echoes its launch's ticket.
#[test]
fn every_plan_path_echoes_its_launch_ticket() {
    let config = agent::config::Config::default();
    let price = Price::new(dec!(64000)).unwrap();
    let mut fails = Vec::new();
    for (path, strategy, param_override) in paths() {
        let plans: Vec<_> = TICKETS
            .iter()
            .map(|&launch_id| {
                let fwd = cfg(strategy, param_override.clone(), launch_id);
                let plan = build_forward_plan_from_registry(&config, &fwd, price, ts(), 7)
                    .unwrap_or_else(|| panic!("seed: {path}: the agent resolves a plan"));
                if plan.launch_id != launch_id {
                    fails.push(format!(
                        "{path}: the plan for launch {launch_id:#x} echoes {:#x}",
                        plan.launch_id
                    ));
                }
                plan
            })
            .collect();
        let (a, b) = (&plans[0], &plans[1]);
        if a.launch_id == b.launch_id
            || a.strategy != b.strategy
            || a.symbol != b.symbol
            || a.rule != b.rule
        {
            fails.push(format!(
                "{path}: the two plans must differ in launch_id only (of strategy, symbol, rule \
                 and launch_id): {:?} / {:?}",
                (&a.strategy, &a.symbol, &a.rule, a.launch_id),
                (&b.strategy, &b.symbol, &b.rule, b.launch_id)
            ));
        }
    }
    assert!(
        fails.is_empty(),
        "A1: {} failure(s):\n  {}",
        fails.len(),
        fails.join("\n  ")
    );
}

/// **A2 (bug-log #244).** A refusal echoes its launch's ticket, and `launch_id()` reads the
/// ticket of either reply.
#[test]
fn a_refusal_echoes_its_launch_ticket() {
    let config = agent::config::Config::default();
    let price = Price::new(dec!(64000)).unwrap();
    let mut fails = Vec::new();
    for launch_id in TICKETS {
        let fwd = cfg("v0.sma", None, launch_id);
        let refused = ForwardLaunchReply::refused(&fwd);
        if !matches!(refused, ForwardLaunchReply::Refused { launch_id: id } if id == launch_id) {
            fails.push(format!(
                "refused(&cfg {launch_id:#x}) must be Refused {{ launch_id: {launch_id:#x} }}, got \
                 {refused:?}"
            ));
        }
        if refused.launch_id() != launch_id {
            fails.push(format!(
                "Refused {launch_id:#x}: launch_id() reads {:#x}",
                refused.launch_id()
            ));
        }
        let plan = build_forward_plan_from_registry(&config, &fwd, price, ts(), 7)
            .expect("seed: the agent resolves a v0.sma plan");
        let planned = ForwardLaunchReply::Planned(plan);
        if planned.launch_id() != launch_id {
            fails.push(format!(
                "Planned {launch_id:#x}: launch_id() reads {:#x}",
                planned.launch_id()
            ));
        }
    }
    assert!(
        fails.is_empty(),
        "A2: {} failure(s):\n  {}",
        fails.len(),
        fails.join("\n  ")
    );
}

/// Boot `agent::runtime::run` in `mode` with the cockpit's forward channels wired, send each
/// launch in `launches` and read one reply per launch, then cancel and read the plan channel
/// to its end. Returns the replies and what followed them (`None` = the channel closed, as
/// it must once the runtime has ended). Every wait is bounded, so a launch left unanswered
/// fails the test instead of hanging it.
async fn answers(
    mode: agent::config::Mode,
    launches: &[ForwardRunConfig],
) -> (Vec<ForwardLaunchReply>, Option<ForwardLaunchReply>) {
    use std::sync::Arc;
    use std::time::Duration;

    let temp = tempfile::tempdir().expect("tempdir");
    let mut config = agent::config::Config {
        mode,
        ..Default::default()
    };
    config.audit.ledger_db_path = temp.path().join("ledger.db").to_string_lossy().into_owned();
    config.kill_switch.halt_file = temp.path().join(".halt").to_string_lossy().into_owned();
    config.data.historical.parquet_root =
        temp.path().join("binance").to_string_lossy().into_owned();
    // Nothing listens on the discard port: the paper feed fails to connect, locally.
    config.data.sources.binance.ws_url = "ws://127.0.0.1:9".to_string();

    let ledger = Arc::new(
        audit::Ledger::open(&config.audit.ledger_db_path)
            .await
            .expect("ledger"),
    );
    audit::bootstrap::chart_of_accounts(&ledger)
        .await
        .expect("chart");
    let spawner: Arc<dyn agent::IncidentSpawner> = Arc::new(agent::MockIncidentSpawner::new());
    let kill_switch = Arc::new(agent::KillSwitch::with_audit(
        &config.kill_switch.halt_file,
        32,
        Arc::clone(&ledger),
        spawner,
    ));
    let boot_id = uuid::Uuid::new_v4().to_string();
    audit::journal::open_uptime_interval(&ledger, &boot_id, None)
        .await
        .expect("uptime");

    let (cmd_tx, cmd_rx) = tokio::sync::mpsc::channel::<agent::ForwardCommand>(4);
    let (plan_tx, mut plan_rx) = tokio::sync::mpsc::channel::<ForwardLaunchReply>(4);
    let handles = agent::RunHandles {
        config: Arc::new(config),
        ledger: Arc::clone(&ledger),
        bus: Arc::new(agent::EventBus::new(&agent::config::BusConfig::default())),
        kill_switch,
        registry: Arc::new(strategy::StrategyRegistry::new()),
        boot_id,
        equity_store: None,
        reflection_writer: None,
        forward_rx: Some(cmd_rx),
        plan_tx: Some(plan_tx),
        narration_request_rx: None,
        narration_outcome_tx: None,
        llm_provider: None,
    };
    let cancel = tokio_util::sync::CancellationToken::new();
    let runtime = tokio::spawn(agent::runtime::run(handles, cancel.clone()));

    let mut replies = Vec::with_capacity(launches.len());
    for launch in launches {
        let id = launch.launch_id;
        let send = cmd_tx.send(agent::ForwardCommand::Launch(launch.clone()));
        match tokio::time::timeout(Duration::from_secs(20), send).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) => panic!("launch {id}: the command channel closed"),
            Err(_) => panic!("launch {id}: not taken within 20 s"),
        }
        match tokio::time::timeout(Duration::from_secs(20), plan_rx.recv()).await {
            Ok(Some(reply)) => replies.push(reply),
            Ok(None) => panic!("launch {id}: the plan channel closed before its answer"),
            Err(_) => panic!("launch {id}: no answer within 20 s"),
        }
    }

    cancel.cancel();
    let _ = tokio::time::timeout(Duration::from_secs(15), runtime).await;
    let after = match tokio::time::timeout(Duration::from_secs(15), plan_rx.recv()).await {
        Ok(next) => next,
        Err(_) => {
            panic!("the plan channel stayed open 15 s after cancel (the runtime never ended)")
        }
    };
    (replies, after)
}

/// **A3 (bug-log #244, review round R7).** The runtime answers each launch it receives under
/// its ticket: paper mode `Refused` for a strategy it cannot build and `Planned` for one it
/// can, research mode `Refused` for the same buildable one; then nothing more.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_runtime_answers_each_launch_under_its_ticket() {
    let mut fails = Vec::new();
    let unknown = cfg("v0.not_a_strategy", None, 41);
    let sma = cfg("v0.sma", None, 42);

    let (paper, after) = answers(agent::config::Mode::Paper, &[unknown, sma.clone()]).await;
    if !matches!(
        paper.first(),
        Some(ForwardLaunchReply::Refused { launch_id: 41 })
    ) {
        fails.push(format!(
            "paper: the unknown strategy (41) must be Refused {{ 41 }}, got {:?}",
            paper.first()
        ));
    }
    match paper.get(1) {
        Some(ForwardLaunchReply::Planned(plan))
            if plan.launch_id == 42 && plan.strategy == sma.strategy => {}
        other => fails.push(format!(
            "paper: v0.sma (42) must be Planned with launch_id 42, got {other:?}"
        )),
    }
    if after.is_some() {
        fails.push(format!(
            "paper: one answer per launch, then the end; got also {after:?}"
        ));
    }

    let research_sma = cfg("v0.sma", None, 43);
    let (research, after) = answers(agent::config::Mode::Research, &[research_sma]).await;
    if !matches!(
        research.first(),
        Some(ForwardLaunchReply::Refused { launch_id: 43 })
    ) {
        fails.push(format!(
            "research: v0.sma (43) must be Refused {{ 43 }}, got {:?}",
            research.first()
        ));
    }
    if after.is_some() {
        fails.push(format!(
            "research: one answer per launch, then the end; got also {after:?}"
        ));
    }
    eprintln!(
        "A3 MEASURED: paper {:?}; research {:?}",
        paper
            .iter()
            .map(ForwardLaunchReply::launch_id)
            .collect::<Vec<_>>(),
        research
            .iter()
            .map(ForwardLaunchReply::launch_id)
            .collect::<Vec<_>>()
    );
    assert!(
        fails.is_empty(),
        "A3: {} failure(s):\n  {}",
        fails.len(),
        fails.join("\n  ")
    );
}
