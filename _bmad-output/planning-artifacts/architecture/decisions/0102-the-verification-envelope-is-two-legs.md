---
adr: 0102
title: The verification envelope is two legs, and Linux is now unbuilt anywhere
status: accepted
date: 2026-11-10
supersedes: none
superseded-by: none
updated: 2026-12-12
---

# ADR-0102: The verification envelope is two legs, and Linux is now unbuilt anywhere

## Context

On 2026-11-09 the operator asked for the Ubuntu CI leg removed and CI made faster. It was
done the same evening in commit `4777982f` — and **without an ADR**, which is what this
document repairs. AD-18 is explicit that a non-trivial decision is a numbered ADR plus its
Registry row *in the same commit*, and that divergence from the architecture spine is
either a spine update or a handoff, never both missing. This one diverged in the strongest
possible way: **AD-13's Rule reads "the 3-OS (Linux/Windows/macOS) matrix is active"**, and
from `4777982f` onward that sentence was simply false.

The decision itself is the operator's and is not re-litigated here. What needs recording is
what it *cost*, because the leg was not a third copy of the same steps. **Eleven steps
carried `if: matrix.os == 'ubuntu-latest'` and ran NOWHERE else** — the entire governance
block (`verify_anchors.sh`, `spec_lint.py`, and the five other gates, each with its
`--self-test`), the repository's **only** clippy invocation, the `--no-default-features`
build, the ADR-0097 figure reproduction, and all four feature-gated backtest/forecast test
steps. Deleting the leg as literally asked would have removed AD-2's only remote
enforcement while the matrix went on reporting green.

Measured per-step from run `42575316185`, the last all-green 3-OS run: ubuntu 51.1 min,
macOS 59.4, Windows 82.5.

## Decision

**D1 — The matrix is `{macos-latest, windows-latest}`, and macOS is the canonical leg.**
It runs the full `cargo test -p ui` including all 56 visual baselines, every repo-governance
gate, and every feature-gated cargo invocation whose subject is the *code* rather than the
operating system. Windows runs build + non-visual `cargo test -p ui` + the workspace tests.

*Amendment 2026-12-12 (bug-log `#256`), to D1.* A step whose subject is each leg's own tools,
not the code, runs on **both** legs, because the canonical leg cannot measure the other
leg's tools. The instance is `ci_run_annotated.sh self-test (bug-log #256)` (`if: always()`,
no OS condition, after `Test workspace (non-ui crates)`): `scripts/ci_run_annotated.sh`
annotates every red cargo step through the leg's `sed`, `grep`, `awk` and `sort`, BSD on
macOS and GNU under Git Bash on Windows. With it the Windows leg runs: build, the workspace
tests, the annotator self-test, the `#259` session-log redirect and check (both legs since
`4bfbb71a`), the non-visual `cargo test -p ui`, and story 2-63's Windows test-target counts
(since `408fb46e`). D1's sentence above predates the `#259` steps and the 2-63 counts and
was not updated when they landed; this note records them rather than rewriting D1.

**D2 — Nine steps were re-homed to macOS; three died, and the reasons live in `ci.yml`
itself, not only in a diff.** The three: `Install Linux system deps` (apt + xvfb — nothing
left to install for); `Test ui (headless, Linux)` (an xvfb smoke of winit/tiny-skia on X11 —
a Linux property with no Linux leg; it took no *test* with it, because
`crates/ui/src/lib.rs` declares `pub mod fixtures;` unconditionally, so `--features
fixtures` gated only the `[[bin]]` targets and macOS runs all 116 integration targets);
`Report corpus-gated skips (informational)` (`|| true` on both commands and no assertion —
**it could not fail**, and its premise was false besides, since `data/binance` has been
tracked since 2026-09-27). Bug-log `#172` loses its subject and is annotated
CLOSED-BY-DELETION: retired, not diagnosed.

**D3 — Linux is now built nowhere, and the guard on that is a comment.** This is the one
property genuinely lost. `crates/ui/Cargo.toml` carries `x11` + `wayland` on iced with
`default-features = false`; with both off, `softbuffer`'s Linux backends are never selected
and the build fails with **25 errors** (task `#11`, 2026-08-15, reproduced in a
`rust:latest` container). macOS uses the Cocoa backend, so the dev box cannot see it and
never could — the ubuntu leg was the only thing that ever compiled that dependency graph.
Dropping either feature now produces **a clean CI and a broken build for anyone on Linux**.
The Cargo.toml comment says so in those words, and is labelled as what it is: *"a comment,
not a gate."*

**D4 — Dependency caching, which this file had refused since its first commit.**
`Swatinem/rust-cache@v2`, `save-if` restricted to `refs/heads/main` so PR runs restore but
never evict main's entry. The measurement that justifies it: `Build ui (fixtures)` cost
17.80 min on macOS and 18.22 on Windows from cold, nearly all third-party dependency
compilation, because the workspace root optimizes **all** dependencies at `opt-level = 3`
even in dev. Removing the fastest leg saves runner-minutes, **not wall clock** — Windows
paces the matrix either way, so the wall-clock win has to come from the cache.

**D5 — Runs serialize per ref.** A `concurrency` group of
`${{ github.workflow }}-${{ github.ref }}`, with `cancel-in-progress` true **for pull
requests only**: a superseded PR run is pure waste, but a `main` run is the record — it
carries the governance verdict and it writes the cache. Named trade-off: GitHub keeps one
running and one pending run per group, so three quick pushes supersede the middle one
without a verdict of its own. Acceptable because the newest commit is still verified and
the skipped one is its ancestor; `workflow_dispatch` is the lever when a specific
intermediate commit needs its own run.

**D6 — The governance interpreter is pinned and asserted.** `spec_lint.py` and
`check_determinism_anchors.py` import `tomllib` (3.11+) and declare `requires-python` in a
PEP-723 header that bare `python3` does not read. On Ubuntu the image shipped 3.12 and it
never came up; on one leg carrying the whole constitutional block, an inherited runner-image
property is not good enough. `actions/setup-python@v5` pinned to `3.12` (the interpreter
`uv` selects locally, so the hook and the job agree), plus `assert sys.version_info >= (3,
11)` as the step's first line so the pin's *removal* fails on the version instead of on
`ModuleNotFoundError` three commands later (bug-log `#189`).

**D7 — What this does NOT change.** ADR-0057's visual baselines stay **macOS-canonical**
and keep their in-source `#![cfg(target_os="macos")]` gate; this ADR neither supersedes nor
amends it. ADR-0097 § D6 reads *"CI runs it on the ubuntu leg only"* on the ground that
reproducibility is a property of the data and the engine rather than of the operating
system — that ground is unchanged and the step simply moved to the canonical leg, but see
Consequences for what is still **pending** rather than verified.

**D8 — Every leg, and every step that runs cargo, has a ceiling derived from measured times
(2026-12-12, bug-log `#258`).** Until then nothing in `ci.yml` set `timeout-minutes`, so
GitHub's default of 360 minutes applied. A hung command held a leg for six hours, and because
`ci_run_annotated.sh` annotates only after its command returns, a non-admin (logs are 403)
saw a cancelled job with nothing named.

- *The inputs are measured*: the step timestamps of run `48976307988` (`b01b0536`,
  2026-12-12, its cache cold after 12 days), read by the orchestrator. Its legs took 114.4 min
  (windows-latest) and 84.7 (macos-latest); a warm run the same day (`48998533985`,
  `b2d2f38f`) took 34.8 and 23.3. A ceiling must hold the cold run, so the cold figures are
  the inputs.
- *The job*, `build-and-test`: **240**, twice the slowest cold leg (windows-latest, 114.4)
  rounded up to 30.
- *Each step whose `run:` invokes cargo* (16 on adoption): twice its slowest cold time on
  either leg, rounded up to 15. The floor is **60**: twice the cold dependency build
  (`Build ui (fixtures)`, 23.9 min on windows-latest) rounded up to 15, which any cargo step
  pays when the cache misses and an earlier step was skipped. A new cargo step takes the
  floor until it is measured.
  - On adoption: `Test workspace (non-ui crates)` **150** (69.4 min on windows-latest, 35.8
    on macos-latest). The other fifteen take the floor, **60**: `Build ui (fixtures)` 23.9
    (macOS 16.1), `Test ui (non-visual, Windows)` 16.2, `Test ui (full suite, macOS
    canonical gate)` 7.9, `Clippy (libs + bins)` 7.0, the figure reproduction 6.7, `forecast
    candle-gated tests` 2.8, `Clippy (ui test targets)` 1.7, the three realdata-gated steps
    0.9, 0.7 and 1.1, the minimal build 0.9, the yahoo ticker-flag step 4 s, rustfmt 3 s,
    and the two ui test-target count steps 3 s (macOS) and 5 s (Windows).
- *The rule*: a ceiling measures no speed. When a leg or step is measured over half its
  ceiling, raise it, by this derivation, in the commit that records the measurement. On
  adoption the nearest are the Windows leg (114.4 of 240) and the workspace step (69.4 of
  150).
- *Headroom* (REASONED arithmetic): with one step at its ceiling and the others at their cold
  times, windows-latest ends at about 150 + 45.0 = 195 min and macos-latest at about 150 +
  48.9 = 199, each under 240.
- *What it bounds*:
  - One hang per leg fails its step under the step's name, and the `always()` steps after
    it still run (REASONED from GitHub's semantics).
  - Hangs in several steps can sum past 240. GitHub then cancels the job, and whether
    `always()` steps run after that is unmeasured.
  - The steps that run no cargo (the governance block, the annotator self-test, the
    session-log check) have no ceiling; a hang there reaches 240.
- *At test level*: the 11 spawns of a `CARGO_BIN_EXE_` binary in the `backtest` and
  `reports` test targets that had no deadline wait at most 1800 s
  (`crates/backtest/tests/support/bin_deadline.rs`); the one other,
  `param_sweep_bin_axis_guard.rs:228`, keeps `#238`'s own 300 s `RUN_DEADLINE`. So one hang
  there is named at its own test. A hang in every spawn under the 1800 s deadline outlasts
  the workspace step's 150 first, and is named at the step only.
- *The design's numbers were replaced before adoption.* The `#258` design derived 210 for the
  job, 105 for the workspace step and a 45 floor from the pre-cache figures written in
  `ci.yml` (run `42575316185`) and estimates. Run `48976307988` put three of them over their
  own half rule (the Windows leg 114.4 against 105, the workspace step 69.4 against 52.5,
  `Build ui` 23.9 against 22.5), so this derivation was re-applied to the measurement.
- **Enforced by:** `python3 scripts/ci_ceilings_check.py` and `python3
  scripts/ci_ceilings_check.py --self-test`, in `ci.yml`'s step "Governance — CI ceilings
  (bug-log #258)" on `macos-latest`. It requires every job to have a ceiling, and every step
  whose `run:` invokes cargo to have one below its job's. A cargo word in command position
  counts (`cargo`, `cargo.exe`, `$CARGO`, `${CARGO}`, through a path or a wrapper, whatever
  follows it). It reads `ci.yml` in its one shape and fails closed: a line under `jobs:` it
  cannot place is a violation, and so is finding fewer cargo steps than its floor, 16 (the
  `#258` review round). The values are enforced by the GitHub Actions runner reading
  `timeout-minutes`; nothing checks the numbers against this derivation. Not in
  `.githooks/pre-commit`: a deleted ceiling can still be saved after a push, because the run
  that carries the deletion is red (bug-log `#190`'s split).

## Alternatives considered

- **Keep three legs** — rejected: the operator asked for the leg gone, and runner-minutes
  on the only leg nobody was reading are the cheapest thing to give up.
- **Delete the eleven steps along with the leg, as literally asked** — rejected: it removes
  AD-2's only remote enforcement, the ADR-0082 triad lint, and all of clippy, while the
  matrix keeps reporting green. That is the defect shape this repository's bug-log is
  mostly about.
- **Re-home the governance block to Windows instead** — rejected: the gates are bash +
  Python (`verify_anchors.sh` is a shell script), and Windows is the leg that paces the
  matrix at 82.5 min, so a constitutional failure would cost an hour instead of seconds.
- **A build-only Linux leg (`cargo check -p ui --features fixtures`, no tests)** — rejected
  *for now*, and deliberately costed here rather than lost: this is the **only** mechanism
  that would restore the D3 guard, it would have caught the `#11` failure, and on run
  `42575316185` the whole ubuntu leg was 51.1 min of which `Install Linux system deps` was
  0.23 — a check-only leg is a small fraction of that. It is not added because the operator
  asked for Ubuntu removed, not reduced. A future reader who wants the x11/wayland features
  guarded by something other than a paragraph should start here.
- **`cancel-in-progress: true` on `main` as well** — rejected: it would cancel the run that
  holds the governance verdict and writes the cache, which is the opposite of what D4 is for.

## Consequences

- AD-13 is amended by this ADR: the envelope is two legs, macOS canonical. Every
  current-state "3-OS" claim in the planning artifacts is corrected in the same commit;
  **historical** references in the bug-log, in other ADRs' incident narratives, and in story
  files are left alone, because rewriting them would falsify the record.
- A Linux regression in the `ui` dependency graph is now invisible until a human builds on
  Linux. D3 names the exposure and the alternatives section names the fix.
- **RESOLVED the same day — `macos-latest` finished 19/19, zero failures** (run
  `42762269706` on `4777982f`). Every re-homed step is green on the leg that now owns it:
  the governance block; **clippy**, for the first time ever on macOS; `Check ui minimal
  build (--no-default-features)`; `Test workspace`; the three feature-gated backtest steps;
  `forecast candle-gated tests`; and `Test ui` in full, including all 56 visual baselines.

  **The one that mattered was the figure reproduction** (`story 6-12` / ADR-0097). It hashes
  a body produced by *running the binary* and it had **only ever run on Ubuntu**, so nothing
  had demonstrated that an anchored body-SHA reproduces on a different operating system —
  the single genuine risk in the whole narrowing, and the reason the paragraph this replaces
  refused to claim the move was free. **It is green.** ADR-0097 § D6's ground — that
  reproducibility is a property of the data and the engine rather than of the OS — now has a
  second OS behind it instead of an argument.

  Recorded this way deliberately: the sentence above replaces a *"pending, not verified"*
  bullet rather than overwriting a claim, because the ADR was accepted while the answer was
  genuinely unknown and the honest version of that is a dated correction, not a tidy history.
  `windows-latest` was on its final step (`Test ui (non-visual, Windows)`), 15/18 complete,
  zero failures, when this was written.

## Changelog

- 2026-11-10 — accepted. Records the 2026-11-09 operator-directed narrowing shipped in
  `4777982f`, adds D5/D6 from the 2026-11-10 follow-ups, and amends AD-13.
- 2026-11-10 (same day, later) — the Consequences section's *"pending, not verified"* bullet
  **resolved against run `42762269706`**: `macos-latest` 19/19, zero failures, the ADR-0097
  figure reproduction among them. No decision changed; an unknown became a measurement.
- 2026-12-12 — amended by the bug-log `#256` fix (no new ADR): D1's dated note puts a step
  whose subject is each leg's own tools on both legs (the annotator self-test) and records
  the Windows steps D1's sentence predates (`#259`'s two, story 2-63's counts).
- 2026-12-12 — D8 added (bug-log `#258`, no new ADR): ceilings for the leg (240) and the 16
  steps that run cargo (150 on the workspace tests, 60 on the rest), derived from run
  `48976307988`'s cold step times, plus the governance step that fails a missing one, reads
  the file fail-closed and holds a floor of 16 cargo steps. No other step's commands change.
