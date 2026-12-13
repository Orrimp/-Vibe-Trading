---
adr: 0096
title: The cockpit records what it did, with a denominator
status: accepted
date: 2026-09-24
supersedes: none
superseded-by: none
updated: 2026-12-13
---

# ADR-0096: The cockpit records what it did, with a denominator

## Context

Five defects in this repo's bug log shipped past a green suite (`#65`–`#69`). The common
thread is not that the tests were weak in some general way — it is that **nothing
independent of the tests recorded what the software actually did**.

`#66` A.4 is the canonical case. `report::sma` emitted its `strategy:` frontmatter keys
unindented, `compare::cache::parse_frontmatter` filed them top-level, and
`scan_one_root`'s `let Some(..) = fm.get("strategy.id") else { continue }` therefore threw
away **every engine-written report**. The Compare screen rendered perfectly and showed an
empty matrix.

An empty Compare matrix is also what a fresh checkout shows. Nothing in the product could
tell those two states apart, and the defect survived weeks until a code review found it by
reading.

## Decision

**D1 — The unit is an operator-visible action and its outcome, not a tracing line.**
Six events: `session_started`, `screen_opened`, `run_started` (with the inputs that define
the run), `run_finished` (result or error), `scanned`, `artifact_written`. A tracing
firehose is what this repo already had; it did not help, because it records what the code
said rather than what the operator did.

**D2 — `scanned` carries a DENOMINATOR, and that is the whole point.**
`ScanTally { discovered, admitted, rejected: BTreeMap<Rejected, usize> }`. `0 admitted of
0 discovered` says "there was nothing here". `0 admitted of 40 discovered, all
`missing_strategy_id`" says "there was plenty here and I used none of it". Those are
different sentences and until this ADR the product could only say the first.

**D3 — The rejection vocabulary is a CLOSED enum.** `Rejected` names seven reasons. An
open `String` would let a future skip-path be added without anyone deciding it deserves a
name, and an unnamed skip path is exactly how `#66` A.4 stayed invisible: `scan_one_root`
had seven bare `continue`s and no vocabulary for distinguishing them. Naming them is the
substance of this change; the log file is the delivery mechanism.

**D4 — The scanner stays pure; the caller logs.** `scan_report_roots` returns
`(cache, ScanTally)`. It does not know the log exists. This keeps the denominator provable
without installing a sink — the acceptance test asserts on the returned tally — and keeps a
UI concern out of a filesystem scan.

**D5 — Local, plain, and inspectable.** One append-only JSONL file per session under
`$XDG_STATE_HOME/trading/sessions/`, readable with `cat`. **No network call of any kind**:
no telemetry service, no analytics, no crash reporting, no identifier. The directory lives
outside the repository, so there is no `.gitignore` rule to forget. A `README.md` is
written beside the logs on first use, because the person most likely to wonder what those
files are is the person looking at them.

**D6 — Off is structural, not a branch.** The sink is `Option<Arc<dyn SessionSink>>` on the
`Cockpit` — the same switch shape as `lab_state_path` (ADR-0094 D3). Every fixture, gallery
and test leaves it `None`, so none of them can write to the operator's real log, and only
`Cockpit::boot` arms it. `TRADING_SESSION_LOG=0` disarms the binaries. A file that cannot be
opened costs one `warn!` and nothing else: a cockpit that refused to start because it could
not open its own diary would be a worse bug than the one this catches.
*(2026-11-30, bug-log `#259`: "only `Cockpit::boot` arms it" was false for tests, whose
`boot(Some(path))` armed the operator's real log; see "Amendment 2026-11-30" below for D6 as it
now reads.)*

**D7 — The acceptance test is a DISCRIMINATION test.**
`session_log_replays_66_a4.rs` builds a corpus of valid reports the scanner admits none of
and asserts its record **differs** from an empty corpus's, with a positive control proving
the corpus differs from the healthy one by exactly the strategy block. A presence test —
"the log wrote something" — would pass on a log that says "0 cells" for both, which is
precisely the log that would not have caught `#66` A.4.

**D8 — Retention is bounded at 30 sessions and stated where it applies.** A few weeks of
ordinary use at a few KB each. It is not a privacy control; nothing leaves the machine.

## Alternatives considered

- **Structured `tracing` spans with a file subscriber** — rejected. It records what the
  code chose to say, at the granularity the code chose, and this repo already had that
  while `#66` A.4 was live. The `continue`s that dropped forty reports emitted nothing,
  and a subscriber cannot invent a denominator that the scanner never computed.
- **An open `String` reason on rejections** — rejected under D3. It would make the next
  silent skip-path cheap to add, which is the failure mode.
- **Log from inside `scan_one_root`** — rejected under D4: it puts a UI sink behind a
  filesystem walk and makes the denominator unprovable without installing one.
- **On by default with no off-switch** — rejected: AC4 asks for zero cost when off, and
  the `Option` shape gives it structurally rather than by a runtime check.

## Consequences

- `scan_report_roots` returns a tuple; five call sites updated, `scan_spec_tree` discards
  the tally by name.
- The Compare cold-boot scan is the first place in this product that can state emptiness
  with a denominator. Every event in the vocabulary has a producer: `screen_opened` on
  `SwitchScreen`, the Lab `run_started`/`run_finished` pair, `scanned` on the Compare
  cold-boot index, and `artifact_written` on a saved forward-plan export (its failure arm
  logs a `run_finished` with the reason). **No variant ships declared-and-never-raised** —
  that is the shape bug-log `#102` and `#95` punish, and an unused event in a vocabulary
  invented to name things would have been a poor joke.
- **Moral**: "is it tested?" and "can the program say what it did?" are different
  questions. A green suite answers the first; five defects in this log needed the second.

## Amendment 2026-11-30 (bug-log `#259`)

**To D6.** D6 said every test leaves the sink `None` and only `Cockpit::boot` arms it. `boot`
armed it for every caller. Three lib tests call `boot(Some(tempdir path))`, whose override
redirected the Lab file only. So every run of the ui lib tests appended a `session-<secs>.jsonl`
to the operator's real directory and pruned it to 30 (D8). On the dev box, on 2026-11-28, the
directory held exactly 30 session files, each 132 bytes: the size of three 44-byte
`session_started` records, which is what the one file read held (bug-log `#259`).

D6 now reads: **the sink is armed at the operator's directory by `Cockpit::boot(None)`, the
binaries' boot, and by nothing else.**
- `state::session_log_dir(override, off)` is pure. It returns `Some(session_dir(None))` only when
  there is no override and the log is on. An override returns `None` before the operator's
  directory is computed.
- The private `Cockpit::boot_at(lab_state_file, log_dir)` arms exactly the directory it is given.
  `open_session_log(dir)` never chooses one.
- A test that wants a log arms its own sink: a capture, `boot_at` with a tempdir, or `boot` in a
  child process whose XDG homes it redirects.
- The binaries' code is unchanged. `bin/cockpit_live.rs` calls `boot(None)` and records what it
  recorded. `bin/cockpit.rs`'s call sits in a branch its `required-features = ["fixtures"]` never
  builds.

**Rejected.**
- `boot` never arms and the binary arms explicitly: the `#102` shape, and the call is testable
  only at source level.
- `boot` takes the log directory (threading `session_dir`'s unused `override_path` seam, the
  `#259` entry's own proposal): every call site changes, a dead one included, and a test's boot
  still arms a log.
- A source-level pin of `boot`'s body: T5 pins the same edits by behaviour, and a byte-shape pin
  reds on any reformatting of a correct body.

**Residual, declared.**
- A test calling `boot(None)` in its own process reaches the operator's real Lab file and real
  log. ADR-0094 D3 leaves this exposure undeclared for the Lab file; it is declared here for both.
  T5's child is the one sanctioned caller, and it refuses unless both XDG homes lie under its
  parent's tempdir. CI measures the rest through the log such a boot arms: `XDG_STATE_HOME` is
  redirected to `$RUNNER_TEMP/xdg-state` before the ui test steps, and
  `scripts/check_no_session_log_from_ui_tests.sh` (a 15-probe self-test) fails on any entry under
  it, on a `trading/` under either `session_dir` fallback (`$HOME/.local/state`,
  `crates/ui/.local/state`), and as UNMEASURED when the ui test step's log holds no test result.
  The Lab file such a boot might write is not checked in CI.
- In-process checks are vacuous under a developer's `TRADING_SESSION_LOG=0` (the log is off
  whatever `boot` does): T1 and the `#250` target's `launch` assert. T5's "a test's boot" row,
  which sets or removes the variable on its child, is their env-independent twin.
- T2-T4 are lib tests, and the lib's test count is not declared (the `#230` precedent); T5 is the
  counted pin of the arming.

**Pinned by.**
- `session_log_replays_66_a4.rs` (declared 9/9): T1 `a_test_boot_arms_no_session_log`; W1
  `cockpit_live_calls_boot_none_once_and_never_touches_session_log` (the binary's one boot is
  `boot(None)`, plus no `Cockpit::new(` / `Cockpit::default(` / `Cockpit{` and no sink access; a
  lower bound, with a HARNESS assert that the tests module is the file's last item); T5
  `boot_arms_the_operators_session_log_only_for_the_binaries_boot_with_the_log_on`, with a 60 s
  deadline per child on the monotonic clock, and its child `boot_child`.
- `state::tests`: T2 `session_log_dir_names_the_operators_dir_for_no_override_with_the_log_on`, T3
  `a_test_boot_or_the_off_switch_resolves_no_session_dir` (its row 2, both switches set, is a
  consistency row, not a pin), T4 `boot_at_a_session_dir_records_and_prunes_there`.
- `lab_session_saves_navigation.rs`: its `launch` is `boot(Some(path))` and asserts no sink, so
  R1-R4 go red too if a test's boot arms one, unless the developer runs with
  `TRADING_SESSION_LOG=0` (vacuous then; T5's "a test's boot" row is the twin).
- Probes P259-1..17 are in bug-log `#259`.

**Unchanged:** D1-D5, D7, D8, the vocabulary, the file format, the README, retention.

## Amendment 2026-12-12 (bug-log `#279`)

**To D1.** A `LabRunRequested` while a Lab run is in flight is not a run. `state::update` logs no
`run_started` for it and changes nothing, and `cockpit_live` drops it before `update` (ADR-0055
D10's 2026-12-12 note). So the Lab's `run_started` / `run_finished` pair is one per accepted
request; with a strategy and a pair selected (the only state in which the Run button is enabled),
one per run spawned. An accepted request with no selection still logs a `run_started` with no run
(bug-log `#300`, unreachable from the Run button). (2026-12-13: no longer; the amendment below.)
Before, a batched double-click logged two of each, for two runs that cancelled each other.

**Pinned by.** `lab_run_request_guard.rs` D1 and D2 (through `update`) and G1-G3 (in the binary's
order, with a capture as the session log).

**Unchanged:** D2-D8, the vocabulary, the file format, the README, retention.

## Amendment 2026-12-13 (bug-log `#300`)

**To D1.** A `LabRunRequested` no run can be built for is not a run either. `state::update` starts
a Lab run only when no Lab run is in flight and `ui::lab::runner::lab_run_config` builds one,
which needs a strategy and a pair. Otherwise it logs no `run_started` and changes nothing.
`lab_run_config` is the one definition: `cockpit_live` spawns only a run it built with it, and the
fixtures `cockpit` completes only such a run. So the Lab's `run_started` / `run_finished` pair is
one per run built, and the `#279` amendment's exception is gone. Before, a request with no
strategy or no pair (unreachable from the cockpit's Lab Run button, which is disabled then) logged
a `run_started` with `"<none>"` inputs, cleared the last run's outcome and set `lab_run_inflight`
with no run to clear it.

**Pinned by.** `cargo test -p ui --test lab_run_request_guard`: D3
`update_starts_no_run_for_a_request_with_no_strategy_or_no_pair`, G5
`a_request_with_no_strategy_or_no_pair_starts_nothing_and_a_later_request_runs` and W2
`every_run_decider_reads_lab_run_config`. `cargo test -p ui --test lab_run_mirror_render`
(macOS): L10 and L11.

**Unchanged:** D2-D8, the vocabulary, the file format, the README, retention.
