---
adr: 0097
title: One real-data figure reproduces from a fresh clone
status: accepted
date: 2026-09-25
supersedes: none
superseded-by: none
updated: 2026-11-28
---

# ADR-0097: One real-data figure reproduces from a fresh clone

## Context

Product review 2026-08-04, finding 8: **every pinned corpus is machine-local and
gitignored, so no second party can reproduce a single real-data claim.** The 119 anchored
bodies verify from the repo alone — `verify_anchors.sh` hashes committed text — but the
*runs behind them* were re-executable only by the operator, on the operator's disks.
"Honest" meant honestly-intended rather than verifiable-by-someone-else.

## Decision

**D1 — Commit one slice, and only one.** `data/yahoo-sample/BTC-USD/1d/2024/`: twelve
daily parquets, **96 KB**, plain git, no LFS. Every sibling corpus keeps its
manifest-only `.gitignore` treatment; this is the single exception and the
`.gitignore` comment says why. `the_sample_stays_small` asserts 12 files under 200 KB, so
widening it has to be a decision rather than a drift.

**D2 — Reproduce `btc-yahoo-2024-1d-sma-cross`, because it has an expected value already.**
Body-SHA `076929bb…`, locked 2026-05-28. Choosing a figure with a committed anchor rather
than baselining a new one means the gate compares against something written before this
story existed and with no knowledge of it.

**D3 — The gate runs the BINARY and hashes with the repo's own script.** It would be
easier to call `sma_composed_run::run` and assert on the returned value. That test would
keep passing if `run_yahoo_sma` drifted away from the library, at which point the
runbook's documented command and the gate would be testing different things. Likewise the
body hash comes from `scripts/hash_report.py` — the function `verify_anchors.sh` uses —
rather than a re-implementation that could agree with itself while disagreeing with the
gate.

**D4 — Corpus integrity and figure reproduction are SEPARATE tests.** "The bytes are
intact" and "the engine still computes the same answer from them" are different claims,
and one test mixing them could pass for the wrong reason.
`reproducibility_sample_corpus` (no feature flag, no engine, runs everywhere) owns the
first; `reproducibility_sample_figure` (`yahoo` feature) owns the second.

**D5 — The aggregate SHA is pinned TWICE.** In the sample's `REVISION.toml` and again as a
constant in the test. `read_and_verify_revision_manifest` recomputes the aggregate and
compares it to the manifest's own claim, so a hand-edited manifest agreeing with
hand-edited parquets would verify. The constant sits outside that loop.

**D6 — CI runs it on the ubuntu leg only.** Reproducibility from committed bytes is a
property of the data and the engine, not of the operating system; three legs would triple
the cost of the `yahoo` feature build to re-assert one fact. If cross-OS float determinism
is ever in question that is a separate, measured decision — the same one ADR-0057 D2 made
for the pixel gates.

**D7 — The runbook states what this is NOT, at length.** A committed sample invites the
reader to assume more than it proves. It reproduces ONE claim; the full corpora stay
machine-local; the anchored bodies were already verifiable and it is the *runs* that were
not; and — the sharp one — **several other anchored scenarios do not currently reproduce
at all** (bug-log `#93`, measured: the `btc-2023-1m-*` family now emits hourly bars over
two years where the evidence records minute bars over one). This gate is green precisely
because it covers the scenario that still holds.

## Alternatives considered

- **A Binance slice (one symbol × one month, 26 KB)** — smaller, and rejected. No
  already-asserted single-symbol Binance figure exists, and `main.rs`'s `span()` offers no
  sub-year window, so the realistic floor there is ten symbols × twelve months ≈ 2.6 MB.
  The Yahoo ticker-year is 2.2× the Binance month and buys a figure with a committed
  anchor.
- **Follow `data/binance/`'s `.gitignore` style, as AC1 said** — impossible as written.
  That style commits only `REVISION.toml`; `git ls-files data/` returns 13 files, all
  manifests, and **zero** parquets. The AC's premise was wrong and D1 replaces it.
- **LFS** — not warranted at 96 KB, and `.gitattributes` has no `*.parquet` rule today.
- **Assert a float within a tolerance, per AC2's wording** — rejected. The anchored body
  SHA is exact and already exists; inventing a tolerance would be a weaker claim than the
  one available for free. The human-readable figure is quoted in the runbook instead.

## Consequences

- The repository now contains 96 KB of real market data, tracked, for the first time.
- A prerequisite had to be fixed first and shipped separately: bug-log **#106** —
  `run_yahoo_sma` did not pin the wall-clock it prints into the hashed body, so the anchor
  was reproducible only on hardware fast enough to finish inside 50 ms. Fixed in
  `bb3be261`; without it this gate would have been flaky by construction.
- **The gate's failure message forbids re-pinning the constant.** Making a drifted anchor
  green by updating the expected value is bug-log `#77`'s failure mode and would convert
  the one thing this story delivers into its opposite.
- **Moral**: byte-immutability proves a document has not changed. It says nothing about
  whether anyone can still produce it. Those are different guarantees and this repo had
  only the first.

## Amendment 2026-11-28 (bug-log `#233`: the producer witnesses of rows 69 and 70)

### Context

`crates/backtest/tests/run_yahoo_sma_ticker_flag.rs` holds the two tests that re-run the
producer of anchor rows 69 (`btc-yahoo-2024-1d-sma-cross`) and 70
(`eth-yahoo-2024-1d-sma-cross`), and CI runs that target on the macOS leg (bug-log `#184`).
Both tests read `data/yahoo/`, which D1 leaves manifest-only: `.gitignore:37` ignores
everything under it but `REVISION.toml`. On every CI checkout both returned early on the
missing parquet, and libtest counted the two skips as two passes, under a ci.yml comment that
said they re-ran the producer on this slice. So from `#184` until `#233` no CI run of THAT
target re-derived either row. Row 69 was re-derived only by D2's gate, which passes
`--ticker BTC-USD` explicitly; its default-ticker path (ADR-0040's v0.1.2 clause) and row 70
were re-derived by nothing. Row 69 needed no new data: bug-log `#182` had measured that it
reproduces identically from this slice and from the full cache.

### Decision

**D8 — This slice's producer witnesses read only tracked bytes, and the row they cannot
re-derive is declared, never skipped.** Scoped to this slice and to rows 69 and 70.

- The anchor-69 witness (`btc_default_sha_matches_anchor_69`) runs the bin's DEFAULT
  invocation (no `--ticker`) on this slice. ADR-0040's v0.1.2 clause makes the default
  byte-identical to anchor 69, so the witness complements D2's gate, which passes
  `--ticker BTC-USD` explicitly. Two pins hold it. G1
  (`anchor_69_witness_reads_only_tracked_bytes`) requires every file the default window
  reads to exist and be tracked. N1 (`anchor_witness_on_ci_shaped_cache_fails_and_writes_nothing`)
  runs the bin on two caches derived from `git ls-files` that hold a manifest and no parquet
  (`data/yahoo/` as a CI checkout holds it, and this slice minus its parquets), and requires a
  cache-miss refusal, exit 1, and nothing written. CI runs the target with
  `--show-output`, requires exactly one `MEASURED` line from the witness and the target's
  result count, and reports the row as a `::notice::`.
- Row 70 has no tracked slice, and D1 stands. Its witness is an `#[ignore]` whose reason starts
  `UNMEASURED`. Asked for with `--ignored` on a box without `data/yahoo/ETH-USD/1d/2024`, it
  fails; it does not skip. CI requires that declared-ignored line and reports row 70 as
  UNMEASURED on every run.
- The witness keeps its own hasher (`strip_frontmatter` plus SHA-256, in the test). D3 binds
  D2's gate, the one that stands for the runbook's recipe. A re-implementation that disagreed
  with `scripts/hash_report.py` could only go red against the reconciled constant, never green.

**Rejected.**

- A tracked ETH slice (about 96 KB more market data). It reverses D1, and that is the
  operator's data decision, not a bug fix.
- A branch on the `CI` environment variable. The same test would then mean different things on
  two boxes: a gate that fails outside its subject (bug-log `#189`).
- Un-ignoring the ETH witness and passing `--skip` in ci.yml. Every fresh clone outside CI
  would then fail it.

**To § D2.** Row 69's body SHA is `135edd9b…` since 2026-11-08 (bug-log `#182`, ADR-0038
§ D6.c), superseding `076929bb…`. The figure is unchanged; the body gained the buy-and-hold
rows (bug-log `#151`).

**To § D6.** CI runs this gate, and the D8 witness, on the macOS leg since 2026-11-09
(ADR-0102), not the ubuntu leg. D6's ground, that reproducibility is a property of the data
and the engine and not of the OS, is unchanged.

### Consequences

- Anchor 69 is re-derived twice per CI run, by D2's gate and by the D8 witness. Anchor 70 is
  declared UNMEASURED in every run's annotations.
- A fresh clone runs the target as `10 passed; 1 ignored`; the operator's box runs
  `11 passed` with `--include-ignored`.
- The ETH witness no longer runs by default anywhere. On the operator box it is opt-in with
  `--ignored`. It never re-derived row 70 in CI: the test ran there and returned early.
- The result count in ci.yml is a maintenance pin: a test added to the target changes it in
  the same commit, and the step's error says so.
- No anchor, report or engine code moves; 119/119.

## Changelog

- 2026-11-28 — Amended by bug-log `#233`: D8 added; dated notes to D2 (the row's body SHA)
  and D6 (the CI leg).
