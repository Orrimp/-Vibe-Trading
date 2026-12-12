//! Integration tests for `run_yahoo_sma` `--ticker` flag extension.
//!
//! lab-yahoo-realdata v0.1.2 — T-D9
//!
//! Tests:
//! (a) T1, anchor 69's producer witness: the bin's DEFAULT invocation (no `--ticker`) on the
//!     committed `data/yahoo-sample/` slice (ADR-0097 D1, D8), its body hashed against
//!     row 69. It runs on every box, CI included, with no early return (bug-log #233).
//! (b) T2, anchor 70's producer witness (`--ticker ETH-USD`), `#[ignore]`d as UNMEASURED:
//!     its corpus, `data/yahoo/ETH-USD/1d/2024`, is git-ignored and operator-local
//!     (ADR-0097 D1, D8). Run it with `-- --ignored` where that cache is. Asked for
//!     without it, it FAILS; it never skips.
//! (c) Cross-crate pinned-table test: `ALLOWED_YAHOO_TICKERS` mirror matches
//!     `data::yahoo::binance_to_yahoo_ticker` RHS (D-V0.1.2-2 drift gate).
//! (d) T5: unknown-ticker `--ticker FOO-USD` exits non-zero with exit code 2.
//! (e) bug-log #227 (ADR-0104 D7) WY1-WY3: where the bin writes when `--reports-dir`
//!     is absent (`backtest-runs/lab-yahoo-realdata/reports`, git-ignored, never
//!     `evidence/`), and that an explicit value is the way into `evidence/`. They read
//!     the committed `data/yahoo-sample/` corpus, so they never skip; the probe table
//!     is in `tests/research_bin_report_paths.rs`.
//! (f) bug-log #233: G1 pins that every file (a) reads exists AND is tracked, so a CI
//!     checkout has it. N1 runs the bin on two caches derived from `git ls-files` that
//!     hold a manifest and no parquet: `data/yahoo/` as a CI checkout holds it, and the
//!     sample minus its parquets (a constructed partner of (a)). Both must refuse with a
//!     `cache miss`, exit 1, and write nothing.
//!
//! CI runs this target with `--show-output` (ci.yml, the yahoo ticker-flag step, macOS)
//! and requires exactly one of (a)'s `MEASURED` lines, (b)'s declared-ignored line and a
//! `10 passed; 0 failed; 1 ignored` result line.
//!
//! Until bug-log #233, (a) and (b) read `data/yahoo/`, of which git tracks only
//! `REVISION.toml`, and returned early on the missing parquet: every CI run counted two
//! skips as two passes.
//!
//! T-T4 probes (one edit each; red sets MEASURED 2026-11-28, see bug-log #233). "CP" is
//! the CI step's postcondition, run on the `--show-output` log; it is red whenever any
//! test here is red, and is listed only where it is the sole catcher. Each edit was
//! restored byte-identical (SHA-256 checked):
//!
//! | Probe | Edit | Red |
//! |---|---|---|
//! | P233-1 | `anchor_69_corpus` returns `data/yahoo` (HEAD's corpus) | G1; CP (the line says `corpus=data/yahoo `). T1 stays green on a box with the cache; red on CI (REASONED) |
//! | P233-2 | `return;` as T1's first statement | CP only (`n69=0`): the bug's exact shape |
//! | P233-3 | `anchor_69_corpus` returns an absent `data/yahoo-sample-absent-233` | T1 (`REVISION.toml not found`), G1, N1 (no manifest) |
//! | P233-4 | the bin's `--ticker` default becomes `ETH-USD` | T1, N1, WY1, WY2, WY3; `reproducibility_sample_figure` stays green |
//! | P233-5 | the bin writes `reports/probe-233.md` before it loads | T1, N1, WY1, WY2, WY3; `reproducibility_sample_figure` stays green |
//! | P233-6 | delete T2's `#[ignore = …]` | CP only (`11 passed; 0 failed; 0 ignored`) on a box with the cache |
//! | P233-7 | T2's corpus is an absent dir, run with `--ignored` | T2 (the UNMEASURED panic); the default run and CP stay green |
//! | P233-8 | N1 runs the bin on the real sample instead of its fixture | N1 (exit 0) |
//! | P233-9 | `tracked_files` lists `--others` only (under-reports) | G1, N1; `cli_report_paths`, `research_bin_report_paths` stay green |
//! | P233-10 | the bin's unknown-ticker exit becomes 3 | T5 |
//! | P233-11 | `tracked_files` lists `--cached --others` (over-reports) | N1 (exit 0) on a box with untracked data; nothing on CI, which has none (REASONED) |
//! | P233-12 | the bin creates its reports dir before it loads | N1 (`reports dir created: true`) |
//! | P233-13 | G1's cfg becomes `feature = "yaho"` | CP only (`9 passed; 0 failed; 1 ignored`) |
//! | P233-14 | N1's fixture files hold `[not toml` | N1, at the `cache miss` needle (`REVISION.toml parse error`) |

#![allow(clippy::unwrap_used)]

use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "support/sandbox.rs"]
mod sandbox;

// ── Body-hash helper (mirrors scripts/hash_report.py) ────────────────────────

/// Strip YAML front-matter (`---\n...\n---\n`) and return the body.
fn strip_frontmatter(text: &str) -> &str {
    // Front-matter is bounded by `---\n` pairs.
    if !text.starts_with("---\n") {
        return text;
    }
    // Find the closing `---` after the opening.
    let after_open = &text[4..]; // skip first `---\n`
    if let Some(pos) = after_open.find("\n---\n") {
        &after_open[pos + 5..] // skip `\n---\n`
    } else {
        text
    }
}

fn body_sha256(path: &Path) -> String {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
    let body = strip_frontmatter(&text);
    let mut hasher = Sha256::new();
    hasher.update(body.as_bytes());
    format!("{:x}", hasher.finalize())
}

// ── (c) Cross-crate pinned-table test (no binary required) ───────────────────

/// The 10-row ALLOWED_YAHOO_TICKERS mirror (RHS of `data::yahoo::binance_to_yahoo_ticker`).
/// This MUST stay in sync with the const in `crates/backtest/src/bin/run_yahoo_sma.rs`.
/// If they drift, the binary and this test will disagree — caught by cargo test.
const EXPECTED_YAHOO_TICKERS: &[&str] = &[
    "BTC-USD", "ETH-USD", "BNB-USD", "SOL-USD", "XRP-USD", "ADA-USD", "DOGE-USD", "AVAX-USD",
    "DOT-USD", "LINK-USD",
];

/// The 10 Binance symbols that map to the Yahoo tickers above.
const BINANCE_SYMBOLS: &[&str] = &[
    "BTCUSDT", "ETHUSDT", "BNBUSDT", "SOLUSDT", "XRPUSDT", "ADAUSDT", "DOGEUSDT", "AVAXUSDT",
    "DOTUSDT", "LINKUSDT",
];

#[cfg(feature = "yahoo")]
#[test]
fn pinned_table_allowed_yahoo_tickers_matches_data_crate() {
    // Verify that EXPECTED_YAHOO_TICKERS (which mirrors ALLOWED_YAHOO_TICKERS in the binary)
    // is byte-identical to the RHS of `data::yahoo::binance_to_yahoo_ticker` for all 10 pairs.
    // This is the D-V0.1.2-2 drift gate.
    use smol_str::SmolStr;
    use trading_core::Symbol;

    assert_eq!(
        BINANCE_SYMBOLS.len(),
        EXPECTED_YAHOO_TICKERS.len(),
        "table length mismatch"
    );

    for (binance, expected_yahoo) in BINANCE_SYMBOLS.iter().zip(EXPECTED_YAHOO_TICKERS.iter()) {
        let sym = Symbol::new(*binance);
        let actual: SmolStr = data::yahoo::binance_to_yahoo_ticker(&sym).unwrap_or_else(|e| {
            panic!("binance_to_yahoo_ticker({binance}) failed: {e}");
        });
        assert_eq!(
            actual.as_str(),
            *expected_yahoo,
            "ticker mismatch for {binance}: data crate returns '{}', ALLOWED_YAHOO_TICKERS has '{}'",
            actual,
            expected_yahoo
        );
    }
}

// ── (a), (b): the two anchored body SHAs ─────────────────────────────────────

/// Anchor 69's body SHA (`btc-yahoo-2024-1d-sma-cross`, namespace
/// `lab-yahoo-realdata-v0.1.1`): `135edd9b…`, re-emitted 2026-11-08 under ADR-0038 § D6.c
/// when `report/sma.rs`, the writer the yahoo path shares, gained the buy-and-hold rows
/// (bug-log #151, #182). It supersedes `076929bb…` (2026-05-28: the v0.1.3 body→frontmatter
/// migration, D-V0.1.3-1, moved `rev=` out of the body) and `8045623b…` (the v0.1.1 lock).
///
/// The two machine-readable lines below are read by `scripts/check_determinism_anchors.py`
/// (bug-log #131). This const sits at file scope, away from the call that uses it, so the
/// reconciler cannot infer the scenario from adjacency — it is DECLARED. Note
/// `reproducibility_sample_figure.rs` pins this same body-SHA; the reconciler is what keeps
/// the two copies and the anchors.toml row from drifting apart.
// anchor-scenario: btc-yahoo-2024-1d-sma-cross
// anchor-ns: lab-yahoo-realdata-v0.1.1
const BTC_ANCHOR_SHA: &str = "135edd9b19943ee3214fba8c4c8730ed9df3ba7480924d86c4aa0f99f076d10f";

/// Anchor 70's body SHA (`eth-yahoo-2024-1d-sma-cross`, namespace
/// `lab-yahoo-realdata-v0.1.3`): `1370f415…`, from the same 2026-11-08 ADR-0038 § D6.c
/// re-emission (bug-log #151, #182). It supersedes `c854ff2b…` (the 2026-09-28 § D6.b
/// re-emission, bug-log #118, commit `b079822f`, which retired a row that had carried the
/// v0.1.2 body for four months) and `e59a5f87…` (that v0.1.2 body, before the v0.1.3
/// body→frontmatter migration). The superseded bodies stay linked from the anchors.toml
/// comment block rather than deleted.
///
/// Machine-readable declaration for `scripts/check_determinism_anchors.py` (bug-log #131) —
/// this const is at file scope, so its scenario is declared, not inferred.
// anchor-scenario: eth-yahoo-2024-1d-sma-cross
// anchor-ns: lab-yahoo-realdata-v0.1.3
const ETH_ANCHOR_SHA: &str = "1370f4154f284bfa3f9d0d7a6d168d0d48177c933e2de67085ddd91648d9eabe";

// ── Anchor witnesses: re-run the producer (bug-log #184, #233) ────────────────

/// The committed `data/yahoo-sample/` slice (ADR-0097 D1), absolute from the compile-time
/// root. Not `data/yahoo/`: `.gitignore:37` ignores all of it but `REVISION.toml`, so on a
/// CI checkout the witness that read it returned early, as a pass (bug-log #233).
#[cfg(feature = "yahoo")]
fn anchor_69_corpus(ws: &Path) -> PathBuf {
    ws.join("data").join("yahoo-sample")
}

/// What one producer run left behind.
#[cfg(feature = "yahoo")]
struct Rerun {
    out: std::process::Output,
    /// Whether `<tempdir>/reports` exists after the run. It did not before, so a refusing
    /// run that creates it is visible (bug-log #187).
    reports_dir_created: bool,
    /// Every file under the run's tempdir, relative to it.
    written: BTreeSet<PathBuf>,
    /// `(path relative to the tempdir, body SHA-256)` of each `.md` among `written`.
    reports: Vec<(PathBuf, String)>,
}

/// The real bin on `cache_root`, with `--ticker` when given, reporting into `<tempdir>/reports`,
/// a dir that does not exist yet. There is no "skipped" outcome: a corpus the bin cannot
/// read is a failed `out.status` (bug-log #233).
#[cfg(feature = "yahoo")]
fn rerun_producer(cache_root: &Path, ticker: Option<&str>) -> Rerun {
    let dir = tempfile::tempdir().expect("tempdir");
    let reports_dir = dir.path().join("reports");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_run_yahoo_sma"));
    if let Some(t) = ticker {
        cmd.arg("--ticker").arg(t);
    }
    cmd.arg("--cache-root")
        .arg(cache_root)
        .arg("--reports-dir")
        .arg(&reports_dir);
    let out = sandbox::run_serialised(&mut cmd);
    let written = sandbox::files_under(dir.path());
    let reports = written
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e == "md"))
        .map(|p| (p.clone(), body_sha256(&dir.path().join(p))))
        .collect();
    Rerun {
        out,
        reports_dir_created: reports_dir.is_dir(),
        written,
        reports,
    }
}

/// The body SHA of the one report a successful run wrote, at `reports/backtest-*-<scenario>.md`.
#[cfg(feature = "yahoo")]
fn the_one_report<'r>(run: &'r Rerun, what: &str, scenario: &str) -> &'r str {
    assert!(
        run.out.status.success(),
        "{what}: run_yahoo_sma exited {}: {}",
        run.out.status,
        String::from_utf8_lossy(&run.out.stderr)
    );
    let ([(rel, sha)], 1) = (run.reports.as_slice(), run.written.len()) else {
        panic!(
            "{what}: the run must write exactly its report, wrote {:?}",
            run.written
        );
    };
    let name = rel
        .file_name()
        .and_then(|n| n.to_str())
        .expect("utf-8 file name");
    assert!(
        rel.parent() == Some(Path::new("reports"))
            && name.starts_with("backtest-")
            && name.ends_with(&format!("-{scenario}.md")),
        "{what}: report {} is not reports/backtest-*-{scenario}.md",
        rel.display()
    );
    sha
}

/// (a) Anchor 69's producer witness: the DEFAULT invocation (no `--ticker`; ADR-0040's
/// v0.1.2 clause: byte-identical to anchor 69) on the committed sample. It runs on every
/// box, CI included, with no early return. `reproducibility_sample_figure` covers an
/// explicit `--ticker BTC-USD`; this one goes red if the default drifts (P233-4).
#[cfg(feature = "yahoo")]
#[test]
fn btc_default_sha_matches_anchor_69() {
    let ws = sandbox::workspace_root();
    let corpus = anchor_69_corpus(&ws);
    let run = rerun_producer(&corpus, None);
    let sha = the_one_report(&run, "anchor 69 (default ticker)", BTC_SCENARIO);
    assert_eq!(
        sha,
        BTC_ANCHOR_SHA,
        "the producer no longer reproduces anchor 69 ({BTC_SCENARIO}, lab-yahoo-realdata-v0.1.1) \
         from {}.\nExpected: {BTC_ANCHOR_SHA}\nActual:   {sha}\nIf reproducibility_sample_figure \
         (same corpus, explicit --ticker BTC-USD) is green, the default-ticker path diverged. Do \
         NOT re-pin this constant (bug-log #77); an engine change re-emits the row under \
         ADR-0038 § D6.b/c.",
        corpus.display()
    );
    let rel = corpus
        .strip_prefix(&ws)
        .expect("the corpus is under the workspace");
    // `/` on every OS, so the line CI greps for is the same everywhere.
    let rel = rel
        .components()
        .map(|c| c.as_os_str().to_str().expect("utf-8 path"))
        .collect::<Vec<_>>()
        .join("/");
    // bug-log #233: the success path is OBSERVABLE. This is the last statement, reached only
    // after every assert held. CI runs this target with `--show-output` and fails unless its
    // log holds exactly one such line.
    println!("MEASURED anchor-witness {BTC_SCENARIO} corpus={rel} body_sha={sha}");
}

/// (b) Anchor 70's producer witness, `#[ignore]`d with its reason (bug-log #233, ADR-0097
/// D8). `data/yahoo/ETH-USD/1d/2024` is git-ignored and no tracked slice holds ETH, so no
/// CI checkout can re-derive row 70 (the limit evidence/anchors.toml states). Asked for
/// with `--ignored` on a box without that corpus, it FAILS: UNMEASURED is not passed.
#[cfg(feature = "yahoo")]
#[test]
#[ignore = "UNMEASURED off the operator box (bug-log #233): needs data/yahoo/ETH-USD/1d/2024, \
            which is git-ignored, so no CI checkout has it; run it where that cache is, with \
            -- --ignored"]
fn eth_ticker_sha_matches_anchor_70() {
    let ws = sandbox::workspace_root();
    let corpus = ws.join("data").join("yahoo");
    let first = corpus
        .join("ETH-USD")
        .join("1d")
        .join("2024")
        .join("01.parquet");
    assert!(
        first.is_file(),
        "UNMEASURED, not passed: the anchor-70 witness needs the operator's Yahoo cache and {} \
         is absent. It is #[ignore]d for exactly this; --ignored asks for the measurement \
         (bug-log #233).",
        first.display()
    );
    let run = rerun_producer(&corpus, Some("ETH-USD"));
    let sha = the_one_report(&run, "anchor 70 (--ticker ETH-USD)", ETH_SCENARIO);
    assert_eq!(
        sha,
        ETH_ANCHOR_SHA,
        "the producer no longer reproduces anchor 70 ({ETH_SCENARIO}, lab-yahoo-realdata-v0.1.3) \
         from {}.\nExpected: {ETH_ANCHOR_SHA}\nActual:   {sha}\nDo NOT re-pin (bug-log #77); \
         re-emit under ADR-0038 § D6.b/c.",
        corpus.display()
    );
    println!("MEASURED anchor-witness {ETH_SCENARIO} corpus=data/yahoo body_sha={sha}");
}

/// G1: the anchor-69 witness reads only bytes a CI checkout has. Every file the default
/// window needs exists AND is tracked. The window is DEFAULT_START_MS..DEFAULT_END_MS
/// (run_yahoo_sma.rs:118, :121), 2024-01-01 .. 2024-12-31T23:59:59Z, which `months_in_range`
/// (data/src/yahoo.rs:1030) maps to all twelve months. That set is declared here, not
/// measured off the bin (bug-log #161). There is no `ignored` check: a tracked file is
/// checked out whatever .gitignore says, so that check would fail outside its subject (#189).
#[cfg(feature = "yahoo")]
#[test]
fn anchor_69_witness_reads_only_tracked_bytes() {
    let ws = sandbox::workspace_root();
    let corpus = anchor_69_corpus(&ws);
    let rel = corpus
        .strip_prefix(&ws)
        .expect("the corpus is under the workspace");
    let tracked = sandbox::tracked_files(&ws, rel);
    let months = (1..=12).map(|m| {
        Path::new("BTC-USD")
            .join("1d")
            .join("2024")
            .join(format!("{m:02}.parquet"))
    });
    let needed: Vec<PathBuf> = std::iter::once(PathBuf::from("REVISION.toml"))
        .chain(months)
        .collect();
    let bad: Vec<String> = needed
        .iter()
        .filter_map(|f| {
            let exists = corpus.join(f).is_file();
            let is_tracked = tracked.contains(f);
            if exists && is_tracked {
                None
            } else {
                Some(format!(
                    "{} (exists={exists}, tracked={is_tracked})",
                    rel.join(f).display()
                ))
            }
        })
        .collect();
    assert!(
        bad.is_empty(),
        "the anchor-69 witness reads bytes a CI checkout does not have (bug-log #233): {bad:?}"
    );
}

/// N1: the refusing path, on two caches that hold a manifest and no parquet. Each fixture
/// is DERIVED from `git ls-files`, never hard-coded (#188):
///   (i)  every tracked file of data/yahoo/, which is exactly what a CI checkout's data/yahoo/
///        holds. HEAD's witnesses only looked for one parquet there and returned; they never
///        ran the bin on it;
///   (ii) the sample's tracked files minus its parquets, which is T1's corpus with only the
///        parquet dimension changed. That makes it T1's one-dimension partner (#161).
/// Both must refuse for the absent parquet (`cache miss`, not some other load error) and
/// write nothing: no file, and no reports dir (bug-log #187).
#[cfg(feature = "yahoo")]
#[test]
fn anchor_witness_on_ci_shaped_cache_fails_and_writes_nothing() {
    let ws = sandbox::workspace_root();
    let sample = anchor_69_corpus(&ws);
    let sample_rel = sample
        .strip_prefix(&ws)
        .expect("under the workspace")
        .to_path_buf();
    let cases = [
        (
            "data/yahoo as a CI checkout holds it",
            Path::new("data").join("yahoo"),
            true,
        ),
        (
            "the sample's tracked files minus its parquets",
            sample_rel,
            false,
        ),
    ];
    for (what, rel, keep_parquets) in cases {
        let files: BTreeSet<PathBuf> = sandbox::tracked_files(&ws, &rel)
            .into_iter()
            .filter(|f| keep_parquets || f.extension().is_none_or(|e| e != "parquet"))
            .collect();
        assert!(
            files.contains(Path::new("REVISION.toml")),
            "precondition ({what}): the fixture must hold a manifest, got {files:?}"
        );
        let cache = tempfile::tempdir().expect("tempdir");
        for f in &files {
            let dst = cache.path().join(f);
            std::fs::create_dir_all(dst.parent().expect("a parent")).expect("mkdir fixture");
            std::fs::copy(ws.join(&rel).join(f), &dst)
                .unwrap_or_else(|e| panic!("copy {}: {e}", f.display()));
        }
        let before = sandbox::snapshot(cache.path());
        let run = rerun_producer(cache.path(), None);
        let stderr = String::from_utf8_lossy(&run.out.stderr);
        assert_eq!(
            run.out.status.code(),
            Some(1),
            "{what}: want main's Err (1), not clap's 2: {stderr}"
        );
        assert!(
            stderr.contains("Failed to load BTC-USD 1d bars"),
            "{what}: {stderr}"
        );
        assert!(
            stderr.contains("cache miss for (BTC-USD, 1d, 2024-01-01 .. 2024-12-31)"),
            "{what}: the refusal must be the absent parquet, not another load error: {stderr}"
        );
        assert!(
            !run.reports_dir_created && run.written.is_empty(),
            "{what}: the refusing run wrote {:?} (reports dir created: {})",
            run.written,
            run.reports_dir_created
        );
        assert_eq!(
            sandbox::snapshot(cache.path()),
            before,
            "{what}: the refusing run changed its cache"
        );
    }
}

// ── (d) Unknown-ticker exits non-zero ────────────────────────────────────────

#[cfg(feature = "yahoo")]
#[test]
fn unknown_ticker_exits_nonzero() {
    // R4.3: unknown ticker --ticker FOO-USD must exit non-zero (code 2).

    let output = sandbox::bin_deadline::output_within(
        Command::new(env!("CARGO_BIN_EXE_run_yahoo_sma"))
            .arg("--ticker")
            .arg("FOO-USD"),
        sandbox::bin_deadline::BIN_DEADLINE,
    );

    assert!(
        !output.status.success(),
        "expected non-zero exit for unknown ticker FOO-USD, got: {}",
        output.status
    );

    // Should exit with code 2 per Clap InvalidValue convention.
    if let Some(code) = output.status.code() {
        assert_eq!(
            code, 2,
            "expected exit code 2 for unknown ticker, got {code}"
        );
    }

    // Stderr should mention the unknown ticker.
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("FOO-USD"),
        "expected 'FOO-USD' in error message, got: {stderr}"
    );
}

// ── Scenario-name derivation unit-level sanity (no binary required) ──────────

#[test]
fn scenario_name_format_btc() {
    // Mirrors the unit tests in run_yahoo_sma.rs — independent witness.
    fn scenario_name(ticker: &str) -> String {
        let base = ticker.strip_suffix("-USD").unwrap_or(ticker);
        format!("{}-yahoo-2024-1d-sma-cross", base.to_lowercase())
    }
    assert_eq!(scenario_name("BTC-USD"), "btc-yahoo-2024-1d-sma-cross");
}

#[test]
fn scenario_name_format_eth() {
    fn scenario_name(ticker: &str) -> String {
        let base = ticker.strip_suffix("-USD").unwrap_or(ticker);
        format!("{}-yahoo-2024-1d-sma-cross", base.to_lowercase())
    }
    assert_eq!(scenario_name("ETH-USD"), "eth-yahoo-2024-1d-sma-cross");
}

// ── (e) bug-log #227: the default report dir (WY1-WY3) ───────────────────────

/// The scenario the default (no `--ticker`) run emits.
const BTC_SCENARIO: &str = "btc-yahoo-2024-1d-sma-cross";

/// The scenario `--ticker ETH-USD` emits (anchor 70).
const ETH_SCENARIO: &str = "eth-yahoo-2024-1d-sma-cross";

/// Run the real `run_yahoo_sma` on the committed `data/yahoo-sample/` corpus (absolute,
/// so the cache resolves the same from any working directory) with `cwd` and `extra`.
#[cfg(feature = "yahoo")]
fn run_on_sample(ws: &Path, cwd: &Path, extra: &[&str]) -> std::process::Output {
    sandbox::run_serialised(
        Command::new(env!("CARGO_BIN_EXE_run_yahoo_sma"))
            .arg("--cache-root")
            .arg(ws.join("data").join("yahoo-sample"))
            .args(extra)
            .current_dir(cwd),
    )
}

#[cfg(feature = "yahoo")]
fn assert_success(out: &std::process::Output) -> String {
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        out.status.success(),
        "exit {:?}\nstdout: {stdout}\nstderr: {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    stdout
}

#[cfg(feature = "yahoo")]
fn assert_btc_report_name(p: &Path) {
    let name = p
        .file_name()
        .and_then(|n| n.to_str())
        .expect("utf-8 file name");
    assert!(
        name.starts_with("backtest-") && name.ends_with(&format!("-{BTC_SCENARIO}.md")),
        "report file name {name} is not backtest-*-{BTC_SCENARIO}.md"
    );
}

/// WY1 — no `--reports-dir`, from a working directory with no `Cargo.lock` above it
/// (the bin's walk falls back to the cwd): the report lands at the relative
/// `backtest-runs/lab-yahoo-realdata/reports/…`, git ignores it, it is the one file
/// the run wrote, and `evidence/` is untouched.
#[cfg(feature = "yahoo")]
#[test]
fn default_run_writes_under_backtest_runs_not_evidence() {
    let ws = sandbox::workspace_root();
    let tmp = sandbox::research_sandbox(&ws);
    let before_ev = sandbox::snapshot(&tmp.path().join("evidence"));
    let before_all = sandbox::files_under(tmp.path());
    let out = run_on_sample(&ws, tmp.path(), &[]);
    let stdout = assert_success(&out);
    let rel = sandbox::printed_path(&stdout, "Report");
    let expected_dir = Path::new("backtest-runs")
        .join("lab-yahoo-realdata")
        .join("reports");
    assert!(
        !rel.is_absolute() && rel.starts_with(&expected_dir),
        "report {} is not under {}",
        rel.display(),
        expected_dir.display()
    );
    assert_btc_report_name(&rel);
    assert!(
        sandbox::ignored(&ws, &rel),
        "the path the bin wrote, {}, is not git-ignored",
        rel.display()
    );
    let new: std::collections::BTreeSet<_> = sandbox::files_under(tmp.path())
        .difference(&before_all)
        .cloned()
        .collect();
    assert_eq!(
        new,
        std::collections::BTreeSet::from([rel.clone()]),
        "the run must have written exactly its report"
    );
    assert_eq!(
        sandbox::snapshot(&tmp.path().join("evidence")),
        before_ev,
        "a default run changed the sandbox's evidence/ tree (names, sizes or mtimes)"
    );
}

/// WY2 — WY1's two-sided partner on the flag: an explicit
/// `--reports-dir evidence/v1/lab-yahoo-realdata/reports` writes exactly there, git
/// does not ignore it, and no `backtest-runs/` appears.
#[cfg(feature = "yahoo")]
#[test]
fn explicit_reports_dir_into_evidence_writes_there() {
    let ws = sandbox::workspace_root();
    let tmp = sandbox::research_sandbox(&ws);
    let before_all = sandbox::files_under(tmp.path());
    let explicit = Path::new("evidence/v1/lab-yahoo-realdata/reports");
    let out = run_on_sample(
        &ws,
        tmp.path(),
        &["--reports-dir", explicit.to_str().expect("utf-8")],
    );
    let stdout = assert_success(&out);
    let rel = sandbox::printed_path(&stdout, "Report");
    assert_btc_report_name(&rel);
    assert_eq!(
        rel,
        explicit.join(rel.file_name().expect("file name")),
        "an explicit --reports-dir must be used verbatim"
    );
    let new: std::collections::BTreeSet<_> = sandbox::files_under(tmp.path())
        .difference(&before_all)
        .cloned()
        .collect();
    assert_eq!(
        new,
        std::collections::BTreeSet::from([rel.clone()]),
        "the run must have written exactly its report"
    );
    assert!(
        !sandbox::ignored(&ws, &rel),
        "{} is git-ignored, but an explicit emission into evidence/ must stay visible",
        rel.display()
    );
    assert!(
        !tmp.path().join("backtest-runs").exists(),
        "an explicit --reports-dir run created backtest-runs/"
    );
}

/// WY3 — the production branch: no `--reports-dir`, from a sub-directory of a tree
/// whose root holds a `Cargo.lock` (how the operator runs it inside the workspace).
/// The walk resolves the default against that root, so the report lands at
/// `<root>/backtest-runs/lab-yahoo-realdata/reports/…` (absolute), never under the
/// cwd and never under `evidence/`. Two-sided with WY1 on "a workspace marker above
/// the cwd".
#[cfg(feature = "yahoo")]
#[test]
fn default_run_from_inside_a_workspace_lands_at_its_root() {
    let ws = sandbox::workspace_root();
    let tmp = sandbox::research_sandbox(&ws);
    std::fs::write(tmp.path().join("Cargo.lock"), b"# stub workspace marker\n")
        .expect("write stub Cargo.lock");
    let sub = tmp.path().join("sub");
    std::fs::create_dir(&sub).expect("mkdir sub");
    let before_ev = sandbox::snapshot(&tmp.path().join("evidence"));
    let before_all = sandbox::files_under(tmp.path());
    let out = run_on_sample(&ws, &sub, &[]);
    let stdout = assert_success(&out);
    let printed = sandbox::printed_path(&stdout, "Report");
    assert!(
        printed.is_absolute(),
        "the walk must resolve the default to an absolute path, got {}",
        printed.display()
    );
    // macOS reports `/private/var/…` as the cwd of a `/var/…` tempdir: compare both
    // sides canonicalised.
    let root = std::fs::canonicalize(tmp.path()).expect("canonicalize sandbox");
    let got = std::fs::canonicalize(&printed)
        .unwrap_or_else(|e| panic!("canonicalize {}: {e}", printed.display()));
    let expected_dir = root
        .join("backtest-runs")
        .join("lab-yahoo-realdata")
        .join("reports");
    assert!(
        got.starts_with(&expected_dir),
        "report {} is not under {}",
        got.display(),
        expected_dir.display()
    );
    assert_btc_report_name(&got);
    let r = got
        .strip_prefix(&root)
        .expect("under the sandbox")
        .to_path_buf();
    assert!(
        sandbox::ignored(&ws, &r),
        "the path the bin wrote, {}, is not git-ignored",
        r.display()
    );
    let new: std::collections::BTreeSet<_> = sandbox::files_under(tmp.path())
        .difference(&before_all)
        .cloned()
        .collect();
    assert_eq!(
        new,
        std::collections::BTreeSet::from([r.clone()]),
        "the run must have written exactly its report"
    );
    assert!(
        !sub.join("backtest-runs").exists(),
        "the default resolved against the cwd, not the workspace root"
    );
    assert_eq!(
        sandbox::snapshot(&tmp.path().join("evidence")),
        before_ev,
        "a default run changed the sandbox's evidence/ tree (names, sizes or mtimes)"
    );
}
