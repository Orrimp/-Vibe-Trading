//! bug-log #238: the shipped `param_robustness_sweep` stops a forged anchored identity at its
//! axis guard, on both generator lanes, before any data step, and writes nothing. Replaces the
//! bin's source scan `main_still_binds_the_axis_guard_to_the_parsed_args`, whose needles
//! occurred in its own text.
//!
//! - AG1/AG2: anchor #86's line with any one pairing axis forged (nine rows: grid, direction,
//!   selection mode, score source, horizon, fee, slippage, N, seed) stops AT the guard with the
//!   lib's own refusal; the line itself stops one step later, at the first data step (#161:
//!   each row differs from AG2's tuple in one field). So `main` hands the guard the parsed
//!   value of every axis it reads.
//! - AG3/AG4: anchor #104's basis line on `gbm-smoke` stops AT the guard's sidecar check; on
//!   `block-bootstrap-real` it reaches the first data step (#161: the generator only).
//!
//! What pins the guard's own reads: each read of a parsed field that decides its verdict is
//! pinned two-sidedly in-process by the bin's CF/CA/CP (probes A1-A13, A10t-A13t). Some of
//! those probes turn this target red too (A1, A4, A6, A10, A13), but it is not what pins them.
//! A `main` that stops calling the guard at all is also a `dead_code` error in CI's
//! `cargo clippy --workspace -- -D warnings`. "Writes nothing" is scoped to the working
//! directory, which holds the data root.
//!
//! T-T4 probes (one edit each, restored byte-identical; red sets MEASURED 2026-11-28 over
//! `cargo test -p backtest --bin param_robustness_sweep --test param_sweep_bin_axis_guard`,
//! the R rows with `--features realdata,candle,yahoo`; CF/CA/CP are the bin's three `cli_*`
//! tests, forges F5/F6 CF's carry and MN cases; "pre" = the tree before AG1's rows and CA's
//! gbm-lane line):
//!
//! | Probe | Edit | Red |
//! |---|---|---|
//! | Step 0 | this file beside the unfixed bin | none: AG 4, bin 42 |
//! | Step 0 + P238-a | delete main's call | AG1, AG3; the old source scan stayed green |
//! | Step 0 + A11 | the guard's `needs_funding()` read off a literal | none: the gap F5 closes |
//! | S1 | none | none: AG 4, bin 41 |
//! | P238-a | delete main's call | AG1, AG3 |
//! | P238-c | the call moved after `load_source_bars` | AG1 |
//! | P238-d | the call's result discarded | AG1, AG3 |
//! | P238-e | the call's error printed, not returned | AG1, AG3 (terminal error) |
//! | P238-f | the call fed re-parsed defaults | AG1, AG3 |
//! | P238-g | the call moved to just before the universe | none (still before any data step) |
//! | P238-h | main sleeps 600 s before the call | AG1-AG4 at the deadline; no process left |
//! | P238-i | the guard's `Ok(())` becomes a bail | AG2, AG4, CA, CP |
//! | P238-j | a refused run creates a dir | AG1, AG3 (snapshot); AG2, AG4 green |
//! | P238-k | main prints to stdout | AG1-AG4 (stdout) |
//! | P238-l | a refused run exits 0 | AG1, AG3 (status) |
//! | P238-m | the call made on the real lane only | AG3 |
//! | P238-n, o | main overwrites the parsed slippage / seed before the call | AG1 (pre: none) |
//! | A1, A4 | `args.grid` / `args.score_source` → a literal | AG1, AG3, AG4, CF, CA, CP |
//! | A2, A3, A5 | `args.direction` / `selection_mode` / `horizon` → a literal | AG1, CA |
//! | A6 | `args.taker_fee_bps` → `4` | AG1, AG3, AG4, CF, CA, CP |
//! | A7, A8, A9 | slippage / paths / the parsed seed → a literal | AG1 and CF / CA, CP / CP |
//! | A10, A13 | the generator comparison / `needs_basis()` → `false` | CF (F4), AG3 |
//! | A11, A12 | `needs_funding()` / `is_mn()` → `false` | CF (F5) / CF (F6) |
//! | A10t | the generator comparison → `true` | AG4, CA, CP |
//! | A11t, A12t, A13t | each sidecar predicate → `true` | CA (pre: none) |
//! | P238-t1, t2, t3 | the forged fee, `DATA_STEP`, the refusal tail | AG1 / AG2, AG4 / AG3 |
//! | R0, R-a | none / delete main's call | none: AG 4, bin 41 / AG1, AG3 |
//! | R-n | the call under `cfg(not(feature = "realdata"))` | AG1, AG3 (none without `realdata`) |
//! | R-t2 | the `realdata` `DATA_STEP` | AG2, AG4 |
use std::fs::File;
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use backtest::resample::Horizon;
use backtest::sweep_harness::{
    ANCHORED_ENSEMBLE_SEED, GridKind, LEGACY_SLIPPAGE_BPS, LEGACY_TAKER_FEE_BPS, SweepDirection,
    SweepScoreSource, SweepSelectionMode, validate_grid_axis_pairing,
};
use clap::ValueEnum;

#[path = "support/sandbox.rs"]
mod sandbox;
use sandbox::snapshot;

/// Forge F1: anchor #86's exact identity at 20 bps (review 1-20). Declared.
const FORGED_TAKER_FEE_BPS: u32 = 20;

/// Anchor #104's rung on the basis ladder {0, 2, 5, 10}. Declared.
const BASIS_TAKER_FEE_BPS: u32 = 5;

/// The bin's own `GeneratorKind` names (`param_robustness_sweep.rs:121`); the enum is not in
/// the lib.
const REAL_LANE: &str = "block-bootstrap-real";
const GBM_LANE: &str = "gbm-smoke";

/// The first data step a run past the guard reaches here (declared, read off the bin at
/// `6b7d3066`): main's own bail (`:1804-1810`), or with `realdata` the loader's
/// `RevisionMissing` under `load_real_bars`' context (`:578`), since `--data-root` does not
/// exist.
#[cfg(not(feature = "realdata"))]
const DATA_STEP: &str =
    "param_robustness_sweep --generator block-bootstrap-real requires --features realdata.";
#[cfg(feature = "realdata")]
const DATA_STEP: &str = "load real bars: ";

/// The last sentence of the guard's sidecar refusal (declared, read off `validate_cli_axes`).
const SIDECAR_REFUSAL_TAIL: &str = "Refusing to emit a zero-signal surface.";

/// A run still alive after this is a hang: every stop comes before any work. 10x the 30 s
/// ceiling bug-log #238's cost rule sets for this whole target; derived, not measured.
const RUN_DEADLINE: Duration = Duration::from_secs(300);

/// The values the guard reads, in `validate_grid_axis_pairing`'s order, plus the lane.
struct Tuple {
    grid: GridKind,
    direction: SweepDirection,
    selection_mode: SweepSelectionMode,
    score_source: SweepScoreSource,
    horizon: Horizon,
    taker_fee_bps: u32,
    slippage_bps: u32,
    paths: usize,
    ensemble_seed: u64,
    generator: &'static str,
}

/// An anchored momentum-lane tuple: every axis but `grid`, `score_source`, the fee and the
/// lane at its locked value.
fn anchored(
    grid: GridKind,
    score_source: SweepScoreSource,
    taker_fee_bps: u32,
    generator: &'static str,
) -> Tuple {
    Tuple {
        grid,
        direction: SweepDirection::Momentum,
        selection_mode: SweepSelectionMode::CrossSectionalTopK,
        score_source,
        horizon: Horizon::OneHour,
        taker_fee_bps,
        slippage_bps: LEGACY_SLIPPAGE_BPS,
        paths: grid.required_paths().expect("an anchored grid pins N"),
        ensemble_seed: ANCHORED_ENSEMBLE_SEED,
        generator,
    }
}

/// Anchor #86's tuple (`--grid tier1`) at `taker_fee_bps`, on the real lane.
fn tier1(taker_fee_bps: u32) -> Tuple {
    anchored(
        GridKind::Tier1,
        SweepScoreSource::VolAdjustedReturn,
        taker_fee_bps,
        REAL_LANE,
    )
}

/// Anchor #104's tuple (`--grid basis-tier1` at 5 bps) on `generator`.
fn basis_tier1(generator: &'static str) -> Tuple {
    anchored(
        GridKind::BasisTier1,
        SweepScoreSource::BasisReversal,
        BASIS_TAKER_FEE_BPS,
        generator,
    )
}

/// The lib's verdict on `t`'s pairing: what the bin's guard must print for the same values.
fn pairing(t: &Tuple) -> Result<(), String> {
    validate_grid_axis_pairing(
        t.grid,
        t.direction,
        t.selection_mode,
        t.score_source,
        t.horizon,
        t.taker_fee_bps,
        t.slippage_bps,
        t.paths,
        t.ensemble_seed,
    )
}

/// `t` as a command line, `--grid` first, every guarded axis spelled by its own clap name.
fn argv(t: &Tuple, data_root: &Path) -> Vec<String> {
    fn name<V: ValueEnum>(v: V) -> String {
        v.to_possible_value()
            .expect("a CLI-visible variant")
            .get_name()
            .to_string()
    }
    let data_root = data_root
        .to_str()
        .expect("a UTF-8 tempdir path")
        .to_string();
    [
        ("--grid", name(t.grid)),
        ("--direction", name(t.direction)),
        ("--selection-mode", name(t.selection_mode)),
        ("--score-source", name(t.score_source)),
        ("--horizon", name(t.horizon)),
        ("--taker-fee-bps", t.taker_fee_bps.to_string()),
        ("--slippage-bps", t.slippage_bps.to_string()),
        ("--paths", t.paths.to_string()),
        ("--ensemble-seed", format!("{:#x}", t.ensemble_seed)),
        ("--generator", t.generator.to_string()),
        ("--data-root", data_root),
    ]
    .into_iter()
    .flat_map(|(flag, value)| [flag.to_string(), value])
    .collect()
}

struct Run {
    status: ExitStatus,
    stdout: String,
    stderr: String,
}

fn read(p: &Path) -> String {
    let bytes = std::fs::read(p).unwrap_or_else(|e| panic!("read {}: {e}", p.display()));
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Run the shipped bin on `t` in a fresh, bare working directory; assert it changed nothing
/// there and printed nothing on stdout (#187); kill, reap and name a run that does not exit.
fn run(t: &Tuple) -> Run {
    let cwd = tempfile::tempdir().expect("working-directory tempdir");
    let logs = tempfile::tempdir().expect("log tempdir");
    let data_root = cwd.path().join("no-data");
    assert!(
        !data_root.exists(),
        "precondition: {} must not exist",
        data_root.display()
    );
    let args = argv(t, &data_root);
    let (out_p, err_p) = (logs.path().join("stdout"), logs.path().join("stderr"));
    let before = snapshot(cwd.path());
    let mut child = Command::new(env!("CARGO_BIN_EXE_param_robustness_sweep"))
        .args(&args)
        .current_dir(cwd.path())
        .env_remove("RUST_LOG")
        .env_remove("RUST_BACKTRACE")
        .env_remove("RUST_LIB_BACKTRACE")
        .stdin(Stdio::null())
        .stdout(File::create(&out_p).expect("create the stdout log"))
        .stderr(File::create(&err_p).expect("create the stderr log"))
        .spawn()
        .expect("spawn param_robustness_sweep");
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if started.elapsed() <= RUN_DEADLINE => {
                std::thread::sleep(Duration::from_millis(20));
            }
            other => {
                let _ = child.kill();
                let _ = child.wait();
                panic!(
                    "param_robustness_sweep {args:?}: killed after {:?} on {other:?} \
                     (deadline {RUN_DEADLINE:?}): it got past every early stop\nstderr: {}",
                    started.elapsed(),
                    read(&err_p)
                );
            }
        }
    };
    let r = Run {
        status,
        stdout: read(&out_p),
        stderr: read(&err_p),
    };
    assert_eq!(
        snapshot(cwd.path()),
        before,
        "the run changed its working directory\nstderr: {}",
        r.stderr
    );
    assert!(
        r.stdout.is_empty(),
        "a run that stops before any work prints no stdout: {}\nstderr: {}",
        r.stdout,
        r.stderr
    );
    r
}

/// The last `Error: ` on stderr, to its end: what `main`'s `Result` printed as it returned.
fn terminal_error(stderr: &str) -> &str {
    let at = stderr
        .rfind("Error: ")
        .unwrap_or_else(|| panic!("no `Error: ` on stderr:\n{stderr}"));
    stderr[at..].trim_end()
}

fn assert_stopped_at_the_data_step(r: &Run) {
    assert!(
        !r.status.success(),
        "with no data the run must stop ({:?})\nstderr: {}",
        r.status,
        r.stderr
    );
    let want = format!("Error: {DATA_STEP}");
    assert!(
        terminal_error(&r.stderr).starts_with(&want),
        "the terminal error must be the first data step's\nwant: {want}\nstderr: {}",
        r.stderr
    );
}

/// Anchor #86's tuple with ONE guarded axis forged, for each axis the pairing check reads, and
/// the axis the lib must name for it. Each row differs from AG2's tuple in that field only, so
/// a `main` that hands the guard anything but the parsed value of that axis lets the row pass
/// the guard (#161: one pair per axis). The forged values are declared.
fn forged_rows() -> Vec<(&'static str, Tuple)> {
    let base = || tier1(LEGACY_TAKER_FEE_BPS);
    vec![
        (
            "--direction",
            Tuple {
                grid: GridKind::MrTier1,
                ..base()
            },
        ),
        (
            "--direction",
            Tuple {
                direction: SweepDirection::Reversion,
                ..base()
            },
        ),
        (
            "--selection-mode",
            Tuple {
                selection_mode: SweepSelectionMode::TimeSeriesLongFlat,
                ..base()
            },
        ),
        (
            "--score-source",
            Tuple {
                score_source: SweepScoreSource::Carry,
                ..base()
            },
        ),
        (
            "--horizon",
            Tuple {
                horizon: Horizon::FourHours,
                ..base()
            },
        ),
        ("--taker-fee-bps", tier1(FORGED_TAKER_FEE_BPS)),
        (
            "--slippage-bps",
            Tuple {
                slippage_bps: 7,
                ..base()
            },
        ),
        (
            "--paths",
            Tuple {
                paths: 10,
                ..base()
            },
        ),
        (
            "--ensemble-seed",
            Tuple {
                ensemble_seed: 0xDEAD_BEEF,
                ..base()
            },
        ),
    ]
}

/// AG1: anchor #86's line with any one guarded axis forged stops AT the guard's pairing check,
/// with the lib's own refusal of that tuple. The grid row is the tuple under `mr-tier1`, which
/// the lib refuses on `--direction`; the fee row is forge F1 (review 1-20).
#[test]
fn sweep_bin_stops_each_forged_anchored_axis_at_the_axis_guard() {
    for (axis, forged) in forged_rows() {
        let refusal = pairing(&forged)
            .expect_err("precondition: the lib refuses anchor #86's tuple with one axis forged");
        let named = format!("offending axis: {axis} (requested ");
        assert!(
            refusal.contains(&named),
            "precondition: the lib refuses the row on {axis}: {refusal}"
        );
        let r = run(&forged);
        assert!(
            !r.status.success(),
            "a forged anchored identity ({axis}) must fail ({:?})\nstderr: {}",
            r.status,
            r.stderr
        );
        assert_eq!(
            terminal_error(&r.stderr),
            format!("Error: {refusal}"),
            "the terminal error must be the guard's refusal of the PARSED tuple \
             ({axis})\nstderr: {}",
            r.stderr
        );
    }
}

/// AG2: AG1's control. Anchor #86's tuple itself passes the guard.
#[test]
fn sweep_bin_takes_anchor_86s_tuple_past_the_axis_guard_to_the_data_step() {
    let anchored = tier1(LEGACY_TAKER_FEE_BPS);
    pairing(&anchored).expect("precondition: the lib accepts anchor #86's tuple");
    assert_stopped_at_the_data_step(&run(&anchored));
}

/// AG3: anchor #104's line on the gbm lane stops AT the guard's sidecar check.
#[test]
fn sweep_bin_stops_a_sidecar_score_on_the_gbm_lane_at_the_axis_guard() {
    let gbm = basis_tier1(GBM_LANE);
    pairing(&gbm).expect("precondition: the lib pairs it, so a refusal is the sidecar check's");
    let r = run(&gbm);
    assert!(
        !r.status.success(),
        "a sidecar score on the gbm lane must fail ({:?})\nstderr: {}",
        r.status,
        r.stderr
    );
    let head = format!(
        "Error: --score-source {:?} requires --generator {REAL_LANE}",
        gbm.score_source
    );
    let t = terminal_error(&r.stderr);
    assert!(
        t.starts_with(&head) && t.ends_with(SIDECAR_REFUSAL_TAIL),
        "the terminal error must be the guard's sidecar refusal\nwant: {head} … \
         {SIDECAR_REFUSAL_TAIL}\nstderr: {}",
        r.stderr
    );
}

/// AG4: AG3's control. The same line on the real lane passes the guard.
#[test]
fn sweep_bin_takes_a_sidecar_score_on_the_real_lane_past_the_axis_guard_to_the_data_step() {
    let real = basis_tier1(REAL_LANE);
    pairing(&real).expect("precondition: the lib accepts anchor #104's tuple");
    assert_stopped_at_the_data_step(&run(&real));
}
