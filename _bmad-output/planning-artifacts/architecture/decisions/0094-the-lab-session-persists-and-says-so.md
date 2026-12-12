---
adr: 0094
title: The Lab session persists, and the cockpit says whether it came back
status: accepted
date: 2026-09-24
supersedes: none
superseded-by: none
updated: 2026-12-12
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
`#262`, open. *(2026-11-30, bug-log `#262`: superseded; a failed write keeps the mark and is
retried, see the `#262` amendment below.)*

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

## Amendment 2026-11-30 (bug-log `#262`)

**To § D2 (the writer).** Only a write that lands clears the dirty mark. A write that fails keeps
it, re-stamped when the attempt ended, so the first `update` at least `DEBOUNCE_MS` later retries
it with the whole current state. That is at most once per `DEBOUNCE_MS` while the failure lasts
(about every 0.5 to 1 s in `cockpit_live`, whose 500 ms toast tick is always on), never on every
message. A change made during the failure does not postpone the retry, and a failing write that is
slow does not shorten the pause after it. Before this amendment a failed write cleared the mark:
the change was dropped with one `warn!` and not retried until the next change to a saved field.

**Logging.** The first failure of a streak is a `warn!` naming the path and the error. Later ones
are `debug!`, which is off under `cockpit_live`'s `ui=info` filter. `cockpit_live` shows them with
`RUST_LOG=ui::lab::persistence=debug`: the binary adds its `ui=info` on top of `RUST_LOG`, and the
more specific target wins, whereas `RUST_LOG=ui=debug` is replaced by the added `ui=info`. (The
fixtures-only `cockpit` never arms the writer.) The write that ends the streak is an `info!`
naming how many failed. So a failure that lasts writes one warning, not one or two a second. The
policy is the pure `write_log`.

**`force_flush` is deleted.** It had no production caller (§ D7 rules out a flush at close), and
it cleared the mark on a failed write too.

**To § D5 (scope, declared).** "The outcome is a value, not a log line" still covers loading only.
A save that keeps failing is a pending mark and one log line. Nothing on screen says so, and a
change still pending at window close is lost (§ D7). On a full disk the failed write may already
have truncated the saved file (`write_sync` overwrites it in place, bug-log `#271`), so a close
during the failure can lose the previous session too. *(2026-12-12, bug-log `#271`: superseded; a
write no longer touches the saved file in place, see the `#271` amendment below.)* Surfacing a
failing save is bug-log `#270`, open, and needs its own pixel proof (AD-10).

**Cost, declared.** While a write keeps failing, the iced thread makes one attempt per debounce. A
filesystem that takes D to fail therefore blocks the UI for D out of every D + 0.5 to 1 s; before
this amendment it blocked for D once per change. That the config directory is local is a premise,
not a check: a network-mounted `$XDG_CONFIG_HOME` with a long timeout would block the UI for that
timeout once per retry. Accepted, not checked (paper/sim); backoff was not adopted.

**Unchanged.** What is saved and when the first write lands (the `#250` amendment), the schema and
the file's bytes. No view reads the writer, so no pixel moves.

**Pinned by.**
- `lab::persistence::tests` at injected instants (ADR-0046 K5: the private twins `mark_dirty_at`,
  `is_due_at` and `flush_if_due_at`):
  - L1 `a_failed_write_keeps_the_mark_re_stamped_and_the_retry_writes`;
  - L2 `a_due_write_lands_at_the_deadline_not_before_and_clears_the_mark`;
  - L3 `a_failure_streak_warns_once_and_its_end_is_reported` (the log policy, without capturing
    tracing).
- `crates/ui/tests/lab_session_retries_a_failed_save.rs` (declared 2/2 on both legs):
  - U1, through `update` on a cockpit armed under a regular file where the config directory
    should be: the mark survives the failed flush, and once the file is removed the next due tick
    writes what `restore` reads back;
  - U2, its twin on a writable path.
- Not pinned: which macro each `WriteLog` value calls (no ui test captures tracing), and the
  `flush_if_due` wrapper's choice of `Instant::now` as the end-of-attempt clock (L1 drives the
  private twin; a wrapper closure returning the pre-attempt instant stays green, probe P262-13).

The `#250` amendment's sentence "A write that FAILS clears the mark … bug-log `#262`, open" (in
its **Scope** paragraph) is superseded by this section. Probes P262-1..13 and H1 are recorded in
bug-log `#262`.

## Amendment 2026-12-12 (bug-log `#271`)

**To § D2 (how a write lands).** `write_sync` no longer writes the saved file in place.
- It writes the encoded session to `<name>.tmp` beside the file, opened with `File::create`
  (truncating), so a write reuses a name an earlier attempt could not remove or a kill left
  behind, as long as `File::create` can open it (below).
- It flushes that file (`sync_all`: `F_FULLFSYNC` on macOS, `fsync` on other Unix,
  `FlushFileBuffers` on Windows), closes it, and renames it over the saved file.
- A flush error refuses the write: the temporary file is removed, the saved file stays as it was,
  and `#262` retries. `EIO`, `ENOSPC` and `EDQUOT` from `fsync` are how a network or write-back
  filesystem (NFS, SMB) reports a write the disk refused after `write` succeeded into its cache, and
  renaming then would publish a short file. Only a filesystem that cannot flush at all is
  best-effort: `ErrorKind::Unsupported`, a raw `ENOTSUP` / `EOPNOTSUPP` (from the `libc` crate:
  macOS 45 and 102, Linux 95; std maps only `EOPNOTSUPP` to `Unsupported`), and
  `ErrorKind::InvalidInput` (`EINVAL`: a file that cannot be synced). Those are logged at `debug!`
  and the write goes on: std 1.94.1 has no fallback when a filesystem refuses `F_FULLFSYNC`
  (`library/std/src/sys/fs/unix.rs:1381-1393`), and the writer before this amendment never
  flushed. The policy is the pure private `flush_refusal_is_best_effort`.
- `std::fs::rename` replaces an existing file on both legs in the pinned std. On Unix that is
  `rename(2)`. On Windows it is `MoveFileExW` with `MOVEFILE_REPLACE_EXISTING`, falling back on
  `ERROR_ACCESS_DENIED` to `SetFileInformationByHandle(FileRenameInfoEx)` with
  `FILE_RENAME_FLAG_REPLACE_IF_EXISTS | FILE_RENAME_FLAG_POSIX_SEMANTICS`
  (`library/std/src/sys/fs/windows.rs:1311-1379`).

So a write that fails part-way, whether the write or the flush reports it, or a process killed
during it, leaves the last write that landed. Every failure after the temporary file exists removes
it (best-effort), and the write's own error is returned. `#262`'s retry is unchanged. A path with no
file name is refused with `InvalidInput` before any directory is created.

**Not covered, declared.** std closes the file by `drop` and discards any `close(2)` error. A
network or write-back filesystem that reports a refused write only at close (after a flush it
accepted, or one it cannot do) can still have a short file renamed into place. On a local disk a
full disk is reported by the write itself (REASONED).

**To § D4 (restore), by consequence only.** `restore` is unchanged and reads only the saved file.
A write killed before its rename leaves `<name>.tmp`, which is never read: the session that comes
back is the last write that landed. A first write killed mid-way therefore reads as "Fresh
session" where it read as "could not be read"; both are pixel-pinned states (§ D6).

**Durability, declared.**
- Where the flush succeeds, a power loss or OS crash cannot leave the name pointing at data that
  never reached the disk.
- The directory is not flushed. After an OS crash the rename itself can be rolled back, which
  restores the previous save: the loss § D7 already accepts at a close, never a partial file. std
  offers no directory flush on Windows.
- Where the filesystem cannot flush (an SMB mount on macOS that refuses `F_FULLFSYNC` with
  `ENOTSUP`, REASONED), durability after a power loss is what it was before this amendment.

**Cost, declared.** One `sync_all` per write on the iced thread, at most once per `DEBOUNCE_MS`
and only after a change. On macOS that is `F_FULLFSYNC`, which flushes the device's whole write
cache, so its cost tracks other processes' pending writes. Measured on the macOS dev box (20
consecutive writes of a cold-start session into a temporary directory, min / median / max): idle
4.6 / 5.2 / 30.0 ms, and 4.7 / 9.1 / 148.9 ms under a concurrent `dd` write load, against 0.045 /
0.061 / 0.240 ms idle and 0.046 / 0.088 / 0.550 ms loaded before this amendment. The idle figure
is not a bound. Design § 5.3's "10 ms at most per write" predates this amendment.

**Behaviour changes, declared; none is a supported use.**
- Each save is a new file: a hard link to the saved file keeps the old bytes.
- A symlink at the path is replaced by a regular file (a dotfiles-managed symlink stops pointing
  at its target).
- The file's permissions are the process default, not the old file's.
- A saved file in a directory the cockpit cannot create files in (a writable file in a read-only
  directory; on Windows an ACL that allows writing the file but not creating one) is no longer
  saved: every write is refused and retried (`#262`), and nothing on screen says so (`#270`).
- A `<name>.tmp` that `File::create` cannot open (a directory, a read-only file, a file another
  user owns, say from a killed `sudo` run) refuses every save the same way until it is removed by
  hand.
- A saved file mounted on its own (a bind mount) is no longer saved: the rename fails
  (`EXDEV`/`EBUSY`), with the same retry.
- On Unix a read-only saved file in a writable directory is now replaced. On Windows this is
  UNMEASURED: std's fallback comment says it moves the file "while ignoring the readonly
  attribute" (`windows.rs:1314-1315`), but the flags it sets are only
  `FILE_RENAME_FLAG_REPLACE_IF_EXISTS | FILE_RENAME_FLAG_POSIX_SEMANTICS` (`:1345-1346`).
- On Windows the rename needs every other opener of the saved file to allow `FILE_SHARE_DELETE`
  (the in-place write needed `FILE_SHARE_WRITE`), so a backup or sync agent or an antivirus that
  holds it with `FILE_SHARE_READ` only makes the save fail, and `#262` retries. The cockpit cannot
  block itself: `restore` closes the file before any write (REASONED; UNMEASURED on Windows).
- The replace needs room for a second copy while the old file is still allocated, so on a
  100%-full disk without copy-on-write a save the in-place write would have landed is refused: the
  old file stays intact, and a change still pending at close is lost (§ D7; REASONED).
- Two `cockpit_live` processes on one config directory share `<name>.tmp`. Their race on the saved
  file existed before, but its window is now wider: the flush sits between one process's
  truncating `File::create(<name>.tmp)` and its rename, so the other's `File::create` can empty
  the temporary file just before it is renamed, and after the rename the other's open handle
  writes into the published file. The window is the whole replace, about 85 times the in-place
  write at the median (M1: 5.2 ms against 0.061 ms idle; 9.1 ms against 0.088 ms under load).
  Bug-log `#293`.

**Unchanged.** The schema and the bytes, when a write lands, the `#262` retry and its logging,
`restore`, and the three restore outcomes and their pixels (§ D6).

**Pinned by** `lab::persistence::tests`:
- A1 `a_write_refused_part_way_leaves_the_old_file_byte_identical_and_no_temp`: the body writer is
  injected through the private `replace_atomically` and stops after half the bytes with
  `StorageFull`; while in flight exactly one `<name>.tmp` is beside the file.
- A2 `a_write_that_lands_replaces_the_old_file_whole_and_leaves_no_temp`, A1's twin.
- A3 `write_sync_replaces_the_saved_file_and_never_rewrites_it_in_place`: a hard link taken before
  the write keeps the old bytes, so `write_sync` is wired to the replace.
- A4 `a_refused_rename_leaves_no_temp_and_the_retry_lands`: `#262`'s retry over a failure after the
  temporary file was written.
- A5 `a_path_with_no_file_name_is_refused_before_anything_is_created`.
- A6 `a_killed_writes_leftover_is_never_read_and_the_next_write_reuses_it`: the leftover is longer
  than the next write, so the reuse is pinned to truncate.
- A7 `only_a_flush_the_filesystem_cannot_do_is_best_effort`: the classifier, two-sided
  (`Unsupported`, `InvalidInput` and the raw `ENOTSUP` / `EOPNOTSUPP` best-effort; `StorageFull`,
  `QuotaExceeded`, `Other` and the raw `EIO` / `ENOSPC` / `EDQUOT` not).
- A8 `a_flush_error_refuses_the_write_unless_the_filesystem_cannot_flush`: through
  `replace_atomically` with the flush injected, a `StorageFull` flush leaves the old file
  byte-identical and no temporary file; an `Unsupported` flush lands the write.

Not pinned: that production passes `sync_all` itself (probe P271-5 stays green; a flush is
unobservable without a power loss), the `close(2)` errors std drops, and closing the file before
the rename. Probes P271-1..15 and H1 are recorded in bug-log `#271`.
