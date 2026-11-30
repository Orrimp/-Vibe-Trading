---
adr: 0094
title: The Lab session persists, and the cockpit says whether it came back
status: accepted
date: 2026-09-24
supersedes: none
superseded-by: none
updated: 2026-11-30
---

# ADR-0094: The Lab session persists, and the cockpit says whether it came back

## Context

Story 3-21's inventory (2026-08-04) named one defect: `lab::persistence::decode`
handles both a schema-version mismatch and any parse error by logging a `warn!` and
returning cold-start defaults, so the operator's saved selection is discarded behind a
line they will never see.

Checking the blast radius before fixing it found a larger one. Nothing called the
feature at all:

```
crates/ui/src/state.rs:1529   Cockpit::boot            <- callers: its own unit tests
crates/ui/src/lab/persistence.rs:307  PersistenceDebouncer
                              :329  flush_if_due       <- callers: its own unit tests
                              :341  force_flush        <- callers: its own unit tests
```

Both shipped binaries built the cockpit with `Cockpit::new()`. The Lab session was
written to disk **never** and read from disk **never**, from `c654f31` (2026-05-17,
ui-rethink-phase-a-lab Wave 2, T-D-17) until this decision. Nine unit tests passed
throughout, because each one calls the API directly — a test that constructs the thing
it tests cannot observe that the product does not construct it. Bug `#54` (`799543a`)
later changed the cold-start default on the belief that the cold-start path was
user-visible; it was, because *every* start was a cold start. Recorded as bug-log
**#102**; the same shape as **#95** (declared at nine sites, read at one) and **#81**
(an arm whose loader never compiled).

## Decision

**D1 — Wire it before fixing it.** `Cockpit::boot` replaces `Cockpit::new` in
`bin/cockpit_live.rs` and in the non-fixtures branch of `bin/cockpit.rs`. A
migrate-or-fail-loud contract on a load that never runs is ceremony.

**D2 — The writer is driven from `ui::state::update`, not from either binary.**
`update` is the one seam both cockpits share; a per-binary subscription would have to
be added twice and could be forgotten once, which is how this got here. `persists_lab_state(&msg)`
marks dirty on the five messages that change something the schema records — an explicit
list, not a `Message::Lab*` prefix match, because run progress and run completion are
transient and would rewrite the file on every progress tick. `update` is split into a
thin wrapper plus `update_state_machine` so the early `return`s in two arms cannot skip
the flush.

**D3 — `lab_state_path: Option<PathBuf>` is the single switch that arms the writer.**
`None` means persistence is off, and every fixture, gallery and test constructor sets it
so. Only `boot` sets `Some`. A demo cockpit therefore cannot write over the operator's
real session file, and that property is visible at each constructor rather than inferred.
*(2026-11-30, bug-log `#259`: a test that calls `boot(None)` in its own process reaches the
operator's real file; ADR-0096 § D6 as amended declares that exposure for both files, and CI
measures it through the session log. And D3's "every … test constructor sets it so" was false: a
test's `boot(Some(path))` sets `Some(path)`, its own tempdir, never the operator's file.)*

**D4 — A file the cockpit cannot use is renamed aside BEFORE the load returns.**
`<name>.unreadable-<unix-seconds>`, best-effort. This is the whole point of the
mechanism: the debounced writer overwrites the path unconditionally ~500 ms after the
next interaction, so without the rescue a load failure would **destroy** the saved
session rather than ignore it. When the rename itself fails the outcome says so, rather
than promising a rescue that did not happen.

**D5 — The outcome is a value, not a log line.** `decode` returns
`Result<LabState, FailureReason>`; `restore` returns `(LabState, RestoreOutcome)` —
`Fresh` / `Restored { saved_at }` / `Failed { reason, preserved_at }`. There is no
migration: version 1 is the only version there has ever been, so every mismatch fails
loudly and names both versions. A future v2 migrates in `decode`, and only then does
that arm narrow.

**D6 — The Lab toolbar renders the outcome, and a render test proves it.**
"Fresh session" / "Restored from &lt;ts&gt;" / the failure and the kept-aside path in
`DOWN_500`. `crates/ui/tests/lab_session_restore_render.rs` asserts the three states
paint differently in a measured band (y 0..60 at 1600×900), that only the failure paints
`DOWN_500` there, and that nothing below the band moves, and that an UNARMED cockpit
paints none of it — with the negative control FIRST: two renders of the SAME outcome must be byte-identical, or every "the frames
differ" assertion after it is satisfied by renderer jitter. That control exists because
bug-log #96's gate passed on a scrollbar thumb.

**D7 — Two limits are stated rather than papered over.**

- **The notice is on the Lab screen, not the Live view.** AC4 said "Live view"; it was
  written before the inventory knew which state was at risk. The state that restores
  from a file is the Lab session. The Live view's paper portfolio restores from the
  ledger — a different mechanism with a different failure mode. A second surfacing for
  the equity hydrate is an open operator call, not built here.
- **There is no flush at window close.** `iced::application(..).run()` consumes the
  application state, and the `app_state` still in scope afterwards is a pre-boot clone,
  so there is no correct place to force a final write. A selection changed in the last
  ~500 ms before the window closes is lost. Stated at the call site and in the runbook.

**D8 — `restore_or_default` is deleted.** After D1 its only callers were its own tests
— the exact condition this ADR exists to correct. Its two tests now exercise `restore`.

## Alternatives considered

- **Fix `decode` as the inventory described and stop** — rejected on the evidence. It
  would have made a fail-loud contract correct inside a module the product never reaches,
  and the story would have shipped claiming durability the operator does not have.
- **Force a flush at shutdown by putting the `Cockpit` behind an `Arc<Mutex<..>>`** —
  rejected. It buys a ~500 ms window at the cost of a lock on the UI state, for a session
  selection whose loss is recoverable in one click. The money side is the ledger, which is
  atomic per fill and proven so by `crates/audit/tests/crash_consistency.rs`.
- **Drive the writer from a dedicated 1 Hz subscription** — rejected as redundant: the
  existing server-time tick already guarantees an `update` at least once a second, so the
  debounce is honoured without a second recipe to keep in sync.
- **Keep the unreadable file in place and just report it** — rejected: the reporting
  would be true for about 500 ms, after which the writer would have overwritten the thing
  the message tells the operator to go and look at.

## Consequences

- The Lab selection now survives a restart. `~/.config/trading/cockpit-lab-state.json`
  is created by the shipped cockpit for the first time.
- **No visual baseline moves — but only because of D6's gate.** The first check for this
  ("no byte-exact baseline renders the Lab screen") was wrong: `render_snapshots`'
  `chart_screen` fixtures ARE the Lab screen under an older name, and the ungated notice
  painted "Fresh session" into 8 of them. The 56-baseline corpus is unchanged in this
  commit; nothing was re-captured, and no operator baseline approval was needed.
- The survival contract for *all* paper state, money side included, is written down once
  in [`docs/runbooks/paper-state-durability.md`](../../../../docs/runbooks/paper-state-durability.md),
  with two facts the inventory had not recorded: the ledger runs SQLite in `delete`
  (rollback-journal) mode, so `ledger.db` alone is not a consistent snapshot while the
  cockpit runs; and `journal::verify_balance` is tolerance-based at 1e-8, so AD-9's
  "exact-cent reconciliation" is an epsilon in code rather than an equality.
- **Moral, recorded in bug-log #102**: "is it tested?" and "is it reachable from `main`?"
  are different questions, and a green suite answers only the first. Ask
  `scripts/callers.sh` of any feature you are about to extend — the extension inherits its
  reachability, not its test count.

## Amendment 2026-11-28 (bug-log #230)

**To § D2.** Of the messages a Lab control sends, `persists_lab_state` still names the same five.
One more, `LabCustomRangeEdited` (one keystroke in a Lab Custom range field, ADR-0105 D3), can
change what the schema records, but only when it commits, and whether it commits depends on the
live range. So the wrapper also asks `commits_custom_range`, which runs the same classifier the
message's arm applies (`LabState::classify_custom_edit`), and a draft keystroke writes nothing.
Not covered by D2's list, then or now: three navigation messages, `OpenStrategyInLab`,
`InspectStrategyFromLeaderboard` and `OpenLabFromCompare`, also write schema-recorded fields
(strategy, pair, range) and mark nothing dirty, so a Lab opened from the registry, the leaderboard
or Compare is not saved until a listed message follows. That gap predates this amendment; it is
filed as bug-log `#250` (open) and not changed here. The mark stays
in the wrapper, so the writer is still driven from `ui::state::update` (this decision), and
`persists_lab_state` stays a pure list of messages. Before this amendment every keystroke was a
`LabSelectRange` and marked the session dirty, so a half-typed date reached the file about
500 ms after the first keystroke (the writer throttles from the first mark). Pinned by
`state::tests` D1, D2, D3 and D8 and `widgets::date_range::tests` K1 and K2. The schema
(`version: 1`) is unchanged; a session written before the amendment loads unchanged
(`lab::persistence::tests`).

## Amendment 2026-11-28 (bug-log `#250`)

**To § D2.** The dirty mark is derived, not listed. `update` takes `lab::persistence::SavedLab`
(strategy, pair, range, compare set, training-panel state) before the state machine runs, and
marks the session dirty when the projection after it differs. `LabStateJson` is built in one
place, `encode_saved`, from that projection alone. So what triggers a save and what it holds name
the same fields by construction. `persistence::tests` SV1 pins it for each listed field, and
its list is complete by construction: it must name every field `lab::state::lab_state_fields`
classifies, and that fn is an exhaustive destructure of `LabState` (no `..`), so a new field
does not compile until it is classified. `persists_lab_state` and `commits_custom_range` are
deleted.

**Why.** The list is the shape of `#250`: three navigation messages (`OpenStrategyInLab`,
`InspectStrategyFromLeaderboard`, `OpenLabFromCompare`) wrote saved fields from D2's first day and
were never listed, so a Lab opened from the registry, the leaderboard or Compare was not saved
until a listed message followed. It is also the shape of `#230`, whose keystroke needed a
state-dependent predicate beside the list. Pinning a list as complete would mean building every
one of about 125 `Message` variants.

**D2's reason still holds.** Against a `Lab*` prefix match: a progress tick changes no saved
field, so it marks nothing. The comparison runs after `update_state_machine` returns, so an arm's
early `return` cannot skip it (D2's split, unchanged).

**To § D4 and § D7.** D4's "~500 ms after the next interaction" reads "at the first flush after
the next change". D7's "the last ~500 ms" reads "the last ~1.5 s". The writer throttles from the
first unsaved change: the write lands at the first `update` at least 500 ms later, and the 1 Hz
tick bounds that. The Alternatives' ~500 ms reads the same way: the shutdown-flush alternative
would buy a window of up to ~1.5 s, and an unreadable file kept in place would be overwritten at
the first flush after the next change.

**Consequences.** A message that changes no saved field no longer rewrites the file or moves its
mtime. Examples: a re-click of the selected preset, pair or strategy chip, a compare toggle at
the cap, opening the Lab on what it shows. So "Restored from <ts>" names the last change. A
re-click of "Custom…" while bounds are set is not such a message: it sends
`LabSelectRange(Custom { "", "" })`, which empties `range`, so it still writes (bug-log `#247`).

**Scope.** Messages through `ui::state::update`. Neither binary writes a saved field outside it
(measured at `e01038d6` and re-measured at `65456a0a`: the only other writes are tests, `decode`
and `cockpit_live`'s `#[cfg(test)]` module), and `boot`'s restore is not a change (pinned:
`boot_restores_persisted_state` asserts the booted session is clean). A future write outside
`update` would be invisible to the rule; no source guard is added. A write that FAILS clears the
mark (`flush_if_due`, unchanged here), so the change is not retried until the next one: bug-log
`#262`, open.

**Cost.** Two projections per message, with no heap allocation.

**Unchanged.** Schema `version: 1` and the file's bytes (PS2, SV2).

**Pinned by.**
- SV1 and SV2, with `lab::state::lab_state_fields` (every `LabState` field classified; only
  `training_inflight`, an OS process handle, has no SV1 row, and says so).
- `state::tests::boot_restores_persisted_state`: a launch is not a change.
- `crates/ui/tests/lab_session_saves_navigation.rs` (declared 19/19):
  - N1-N15, the mark through `update`;
  - R1-R4, `persistence::restore` after `update`'s own flush (the Lab half of `boot`, modelled;
    `boot`'s own call to `restore` is pinned by `state::tests::boot_restores_persisted_state`).
    *(2026-11-30, bug-log `#259`: R1-R4 now boot through `Cockpit::boot(Some(path))` itself,
    which arms no session log; ADR-0096 § D6 as amended.)*
- The `#230` pins D1, D2, D8, K1 and K2. D3, a test of `persists_lab_state`, is deleted with it.

The 2026-11-28 `#230` amendment above keeps its dated text. Its statements that "`persists_lab_state`
stays a pure list of messages" and "Pinned by `state::tests` D1, D2, D3 and D8" are superseded by
this section. Probes P250-1..9 are recorded in bug-log `#250`.
