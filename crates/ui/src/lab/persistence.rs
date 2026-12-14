//! Lab state persistence — ui-rethink-phase-a-lab T-D-17.
//!
//! Writes `LabState` as a JSON blob to the XDG config path
//! `~/.config/trading/cockpit-lab-state.json` (Design § 5.2) with a
//! 500 ms debounce to avoid disk-thrash during rapid chip selection.
//!
//! ## Design choices (Design § 5 / R6)
//!
//! - **JSON via `serde_json`** — machine-written, machine-read, human-inspectable.
//!   Pretty-printed for operator readability (< 1 KB file, 10 ms cost at
//!   most per write — Design § 5.3).
//! - **Atomic replace** (bug-log `#271`) — a write goes to `<name>.tmp` beside the file, is
//!   flushed and renamed over the file, so a write that fails part-way or is killed leaves the
//!   last write that landed. A flush error refuses the write unless the filesystem cannot flush at
//!   all. Not covered: a write error that a network or write-back filesystem reports only at
//!   close, which std drops. A write killed before its rename leaves `<name>.tmp`, which nothing
//!   reads and the next write truncates and reuses when it can open it. The flush (`F_FULLFSYNC`
//!   on macOS) can cost more than Design § 5.3's 10 ms.
//! - **XDG path** — `$XDG_CONFIG_HOME/trading/cockpit-lab-state.json`, defaulting
//!   to `~/.config/trading/`. macOS keeps the same path (not `~/Library/…`)
//!   for symmetry with Linux (Design § 5.2).
//! - **Corruption → cold-start, and the operator is TOLD** — never panic on a
//!   malformed state file (R6.3), but never swallow it either. `restore`
//!   returns a [`RestoreOutcome`] alongside the state, and a file it could not
//!   use is renamed out of the writer's path first, because the writer would
//!   otherwise overwrite it with defaults at the first flush after the next
//!   change (story 3-21 AC3/AC4, bug-log #102).
//! - **`version: 1` schema** — `params: null` reserved for Phase B; `compare_set`
//!   as an array so Phase B can extend additively (Design § 5.1).
//!
//! ## Thread safety
//!
//! Everything here runs on the iced thread. `state::update` calls `mark_dirty`
//! and `flush_if_due`, and a due flush writes the file synchronously
//! (`write_sync`: under 1 KB, one flush, one rename). Nothing is spawned.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use smol_str::SmolStr;
use tracing::{debug, info, warn};

use crate::lab::defaults::{
    LAB_COLD_START_RANGE, LAB_COLD_START_VENUE, cold_start_strategy, cold_start_symbol,
};
use crate::lab::state::{COMPARE_SET_CAP, DateRange, LabState, Preset};

// ── JSON schema (version: 1) ──────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistRange {
    kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    preset: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    start: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    end: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistPair {
    venue: String,
    symbol: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LabStateJson {
    version: u32,
    #[serde(default)]
    strategy: Option<String>,
    #[serde(default)]
    pair: Option<PersistPair>,
    range: PersistRange,
    params: Option<serde_json::Value>,
    #[serde(default)]
    compare_set: Vec<String>,
    /// cockpit-training-control T-D-N5 — Training panel collapsed state.
    /// Defaults to `true` (collapsed) when loading a pre-feature JSON file
    /// that doesn't have this field (R8.1 / Q4 — panel stays closed on cold
    /// start and on upgrade from a pre-feature cockpit state file).
    #[serde(default = "default_training_panel_collapsed")]
    training_panel_collapsed: bool,
}

/// What the session file records, and nothing else (bug-log `#250`, ADR-0094 § D2 as amended).
/// `LabStateJson` is built in one place, `encode_saved`, from this projection alone, and
/// `state::update` marks the session dirty exactly when a message changes it. So what triggers a
/// save and what the save holds name the same fields by construction. `tests` SV1 pins it for
/// each listed field, and its list is complete by construction: it must name every field that
/// `lab::state::lab_state_fields` (an exhaustive destructure of `LabState`) classifies.
#[derive(Debug, PartialEq, Eq)]
pub struct SavedLab {
    strategy: Option<trading_core::StrategyId>,
    pair: Option<(trading_core::Venue, trading_core::Symbol)>,
    range: DateRange,
    compare_set: [Option<trading_core::StrategyId>; COMPARE_SET_CAP],
    training_panel_collapsed: bool,
}

impl SavedLab {
    /// No heap allocation: each string is a `SmolStr` clone (inline, or an `Arc` bump).
    #[must_use]
    pub fn of(state: &LabState) -> Self {
        let set = state.compare_set();
        Self {
            strategy: state.strategy.clone(),
            pair: state.pair.clone(),
            range: state.range.clone(),
            compare_set: std::array::from_fn(|i| set.get(i).cloned().flatten()),
            training_panel_collapsed: state.training_panel_collapsed,
        }
    }
}

/// Default function for `#[serde(default)]` on `training_panel_collapsed`.
/// Returns `true` so that pre-feature JSON files (missing this field) load
/// with the panel collapsed (R8.1 / Q4 contract).
const fn default_training_panel_collapsed() -> bool {
    true
}

// ── Path resolution ───────────────────────────────────────────────────────────

/// Resolve the lab-state file path per XDG / Design § 5.2.
///
/// `override_path` is used by tests to redirect writes to a temp dir.
#[must_use]
pub fn lab_state_path(override_path: Option<&Path>) -> PathBuf {
    if let Some(p) = override_path {
        return p.to_path_buf();
    }
    let base = std::env::var("XDG_CONFIG_HOME").map_or_else(
        |_| dirs_home_dir().map_or_else(|| PathBuf::from(".config"), |h| h.join(".config")),
        PathBuf::from,
    );
    base.join("trading").join("cockpit-lab-state.json")
}

fn dirs_home_dir() -> Option<PathBuf> {
    // Minimal home-dir resolution without the `dirs` crate dep.
    std::env::var("HOME")
        .ok()
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or({
            #[cfg(windows)]
            {
                std::env::var("USERPROFILE").ok().map(PathBuf::from)
            }
            #[cfg(not(windows))]
            {
                None
            }
        })
}

// ── Serialization ─────────────────────────────────────────────────────────────

fn range_to_json(r: &DateRange) -> PersistRange {
    match r {
        DateRange::Preset(p) => PersistRange {
            kind: "preset".to_string(),
            preset: Some(
                match p {
                    Preset::Last30d => "Last30d",
                    Preset::Last90d => "Last90d",
                    Preset::H1_2024 => "H1_2024",
                    Preset::H2_2024 => "H2_2024",
                }
                .to_string(),
            ),
            start: None,
            end: None,
        },
        DateRange::Custom { start_raw, end_raw } => PersistRange {
            kind: "custom".to_string(),
            preset: None,
            start: Some(start_raw.to_string()),
            end: Some(end_raw.to_string()),
        },
    }
}

fn range_from_json(r: &PersistRange) -> DateRange {
    if r.kind == "preset" {
        let preset = match r.preset.as_deref() {
            Some("Last30d") => Preset::Last30d,
            Some("H1_2024") => Preset::H1_2024,
            Some("H2_2024") => Preset::H2_2024,
            // "Last90d" and unknown/missing values all fall back to Last90d.
            _ => Preset::Last90d,
        };
        DateRange::Preset(preset)
    } else {
        DateRange::Custom {
            start_raw: SmolStr::new(r.start.as_deref().unwrap_or("")),
            end_raw: SmolStr::new(r.end.as_deref().unwrap_or("")),
        }
    }
}

// ── Encode / decode ───────────────────────────────────────────────────────────

/// Serialize a `LabState` to a pretty-printed JSON string.
///
/// # Errors
/// Returns a `serde_json` error if serialization fails (should not happen in
/// practice — all types are trivially serializable).
pub fn encode(state: &LabState) -> Result<String, serde_json::Error> {
    encode_saved(&SavedLab::of(state))
}

/// The only place `LabStateJson` is built. It sees no `LabState`, only the projection, so a
/// schema field added to `LabStateJson` has to come from `SavedLab`, which the dirty check
/// compares (bug-log `#250`): the two move together by construction, and SV1 pins it for each
/// listed field.
fn encode_saved(s: &SavedLab) -> Result<String, serde_json::Error> {
    let json = LabStateJson {
        version: SCHEMA_VERSION,
        strategy: s.strategy.as_ref().map(|id| id.0.to_string()),
        pair: s.pair.as_ref().map(|(v, sym)| PersistPair {
            venue: format!("{v:?}"),
            symbol: sym.0.to_string(),
        }),
        range: range_to_json(&s.range),
        params: None,
        compare_set: s
            .compare_set
            .iter()
            .flatten()
            .map(|id| id.0.to_string())
            .collect(),
        // cockpit-training-control T-D-N5 — persist training panel collapsed state.
        training_panel_collapsed: s.training_panel_collapsed,
    };
    serde_json::to_string_pretty(&json)
}

/// The only lab-state schema version this cockpit writes and understands.
pub const SCHEMA_VERSION: u32 = 1;

/// Why a saved lab session could not be restored.
///
/// Story 3-21 AC3: a version we do not understand, or bytes we cannot parse,
/// fails LOUDLY with something actionable. It does not drop the operator's
/// saved selection behind a `tracing` line they will never see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailureReason {
    /// Written by a cockpit with a different schema. No migration exists yet —
    /// version 1 is the only version there has ever been, so every mismatch is
    /// a fail-loud. A future v2 migrates HERE, and only then may this arm shrink.
    UnsupportedVersion { found: u32, supported: u32 },
    /// The file is not the JSON this schema expects.
    Corrupt { detail: String },
    /// The file could not be read at all — permissions, or an I/O error.
    Unreadable { detail: String },
}

impl std::fmt::Display for FailureReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedVersion { found, supported } => write!(
                f,
                "saved by schema version {found}; this cockpit reads version {supported}"
            ),
            Self::Corrupt { detail } => write!(f, "the file is not valid lab-state JSON: {detail}"),
            Self::Unreadable { detail } => write!(f, "the file could not be read: {detail}"),
        }
    }
}

/// A saved session that existed and could not be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreFailure {
    /// What went wrong.
    pub reason: FailureReason,
    /// Where the unusable file was moved so the debounced writer cannot
    /// overwrite it with cold-start defaults. `None` means the rescue itself
    /// failed — the message says so rather than promising one that did not happen.
    pub preserved_at: Option<PathBuf>,
}

/// What happened when the cockpit last tried to restore the saved lab session.
///
/// This is part of the contract, not a log line. A failed load leaves the
/// operator looking at cold-start defaults that are indistinguishable from
/// their own saved selection — which is the whole of bug-log #102's second
/// half, and what story 3-21 AC4 asks to be made legible.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum RestoreOutcome {
    /// No state file yet — first launch on this machine. Not a failure.
    #[default]
    Fresh,
    /// The saved session came back. `saved_at` is the file's modification time.
    Restored {
        saved_at: Option<std::time::SystemTime>,
    },
    /// A state file existed and could not be used; cold-start defaults are
    /// on screen instead.
    Failed(RestoreFailure),
}

impl RestoreOutcome {
    /// The one line the operator reads (AC4). Never empty: "fresh session" is
    /// an answer, and an unexplained reset is the thing being fixed.
    #[must_use]
    pub fn headline(&self) -> String {
        match self {
            Self::Fresh => "Fresh session".to_owned(),
            Self::Restored { saved_at } => saved_at.map_or_else(
                || "Restored from your last session".to_owned(),
                |t| format!("Restored from {}", stamp(t)),
            ),
            Self::Failed(_) => "Fresh session — your saved one could not be read".to_owned(),
        }
    }

    /// The actionable half: what happened and where the old file went.
    /// `None` when nothing is wrong.
    #[must_use]
    pub fn detail(&self) -> Option<String> {
        let Self::Failed(f) = self else { return None };
        Some(match &f.preserved_at {
            Some(to) => format!("{} — kept at {}", f.reason, to.display()),
            None => format!(
                "{} — and it could NOT be moved aside, so it may be overwritten",
                f.reason
            ),
        })
    }

    /// Did a saved session exist and fail to load?
    #[must_use]
    pub const fn is_failure(&self) -> bool {
        matches!(self, Self::Failed(_))
    }
}

/// `2026-09-24 14:32 UTC` — minute resolution is what a restart notice needs.
fn stamp(t: std::time::SystemTime) -> String {
    let dt = time::OffsetDateTime::from(t);
    format!("{} {:02}:{:02} UTC", dt.date(), dt.hour(), dt.minute())
}

/// Deserialize a `LabState` from a JSON string.
///
/// # Errors
/// Returns the [`FailureReason`] rather than silently cold-starting: the caller
/// owns what the operator sees (story 3-21 AC3, bug-log #102).
pub fn decode(json: &str, source_hint: &str) -> Result<LabState, FailureReason> {
    let j: LabStateJson = serde_json::from_str(json).map_err(|e| {
        warn!(path = source_hint, error = %e, "lab-state JSON did not parse");
        FailureReason::Corrupt {
            detail: e.to_string(),
        }
    })?;
    if j.version != SCHEMA_VERSION {
        warn!(
            path = source_hint,
            version = j.version,
            "unsupported lab-state schema version"
        );
        return Err(FailureReason::UnsupportedVersion {
            found: j.version,
            supported: SCHEMA_VERSION,
        });
    }
    Ok(lab_state_from_json(&j))
}

fn lab_state_from_json(j: &LabStateJson) -> LabState {
    use trading_core::{StrategyId, Symbol, Venue};

    let strategy = j.strategy.as_deref().map(|s| StrategyId(SmolStr::new(s)));

    let pair = j.pair.as_ref().and_then(|p| {
        let venue = match p.venue.as_str() {
            "Binance" => Venue::Binance,
            "Yahoo" => Venue::Yahoo,
            _ => return None,
        };
        Some((venue, Symbol::new(&p.symbol)))
    });

    let range = range_from_json(&j.range);

    let mut state = LabState::with_selection(strategy, pair, range);

    for id_str in j.compare_set.iter().take(COMPARE_SET_CAP) {
        let id = StrategyId(SmolStr::new(id_str));
        let _ = state.toggle_compare(id); // no-op if cap reached
    }

    // cockpit-training-control T-D-N5 — restore training panel collapsed state.
    state.training_panel_collapsed = j.training_panel_collapsed;

    state
}

/// Build the cold-start `LabState` per Q-A3.
#[must_use]
pub fn cold_start_defaults() -> LabState {
    LabState::with_selection(
        Some(cold_start_strategy()),
        Some((LAB_COLD_START_VENUE, cold_start_symbol())),
        LAB_COLD_START_RANGE,
    )
}

// ── Disk I/O helpers ──────────────────────────────────────────────────────────

/// A write's temporary file is the saved file's name plus this, beside it (bug-log `#271`).
const TEMP_SUFFIX: &str = ".tmp";

/// Write `state` to `path` synchronously and atomically (bug-log `#271`).
///
/// The JSON goes to `<name>.tmp` beside `path`, is flushed to the device, and the temporary file
/// is renamed over `path`. So a write that fails part-way (a full disk, reported by the write or
/// by the flush) or a process killed during it leaves the previous session where it was. A flush
/// error refuses the write unless it says the filesystem cannot flush at all
/// (`flush_refusal_is_best_effort`). Not covered: a write error that a network or write-back
/// filesystem reports only when the file is closed, because std drops `close(2)` errors; such a
/// write can still publish a short file. Creates parent directories if they don't exist.
///
/// # Errors
/// Returns `std::io::Error` on filesystem failures. `path` is then as it was, and the temporary
/// file is removed; should that removal fail too, the next write truncates and reuses its name.
/// A `<name>.tmp` that `File::create` cannot open (a directory, a read-only file, a file another
/// user owns) refuses every write until it is removed by hand; `#262` retries, and nothing on
/// screen says so (bug-log `#270`).
pub fn write_sync(state: &LabState, path: &Path) -> std::io::Result<()> {
    let json = encode(state)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?;
    replace_atomically(path, json.as_bytes(), write_and_sync)
}

/// The production body writer: every byte, then `sync_all` (`F_FULLFSYNC` on macOS, `fsync` on
/// other Unix, `FlushFileBuffers` on Windows), so the rename never names data the disk does not
/// hold yet (bug-log `#271`).
fn write_and_sync(file: &mut std::fs::File, bytes: &[u8]) -> std::io::Result<()> {
    write_then_flush(file, bytes, std::fs::File::sync_all)
}

/// Every byte, then `flush`. A flush error is returned, so the write is refused, the temporary
/// file removed and `path` left as it was: `EIO`, `ENOSPC` and `EDQUOT` from `fsync` are how a
/// network or write-back filesystem reports a write the disk refused after `write` succeeded into
/// its cache (bug-log `#271`, review R1). Only a filesystem that cannot flush at all
/// (`flush_refusal_is_best_effort`) is logged at `debug!` and the write goes on: std has no
/// fallback when a filesystem refuses `F_FULLFSYNC`, and the writer before bug-log `#271` never
/// flushed. `flush` is the seam the tests fail.
fn write_then_flush(
    file: &mut std::fs::File,
    bytes: &[u8],
    flush: impl FnOnce(&std::fs::File) -> std::io::Result<()>,
) -> std::io::Result<()> {
    use std::io::Write as _;
    file.write_all(bytes)?;
    match flush(file) {
        Err(e) if flush_refusal_is_best_effort(&e) => {
            debug!(error = %e, "lab-state flush not supported here; replacing without it");
            Ok(())
        }
        other => other,
    }
}

/// Raw `errno` values that say the filesystem cannot flush (bug-log `#271`, review R1), from the
/// `libc` crate: `ENOTSUP` and `EOPNOTSUPP` (macOS 45 and 102, Linux 95 for both). std maps only
/// `EOPNOTSUPP` to `ErrorKind::Unsupported`, so macOS's `ENOTSUP` needs the raw check. Windows
/// reports Win32 codes, not `errno`, so it lists none and relies on the `ErrorKind`s.
#[cfg(unix)]
const FLUSH_UNSUPPORTED_ERRNO: [i32; 2] = [libc::ENOTSUP, libc::EOPNOTSUPP];
/// See the Unix definition: Windows reports Win32 codes, so only the `ErrorKind`s apply there.
#[cfg(not(unix))]
const FLUSH_UNSUPPORTED_ERRNO: [i32; 0] = [];

/// Does this flush error say the filesystem cannot flush at all, so the write may go on without
/// it? `ErrorKind::Unsupported`, a raw `ENOTSUP` / `EOPNOTSUPP`, and `ErrorKind::InvalidInput`
/// (`EINVAL`: a file that cannot be synced) are. Anything else, `EIO`, `ENOSPC` (`StorageFull`)
/// and `EDQUOT` (`QuotaExceeded`) above all, is a write the disk refused (bug-log `#271`, review
/// R1). Pure, so the policy is pinned without a filesystem that fails.
fn flush_refusal_is_best_effort(e: &std::io::Error) -> bool {
    use std::io::ErrorKind;
    let unsupported_errno = e
        .raw_os_error()
        .is_some_and(|code| FLUSH_UNSUPPORTED_ERRNO.contains(&code));
    let best_effort_kind = matches!(e.kind(), ErrorKind::Unsupported | ErrorKind::InvalidInput);
    best_effort_kind || unsupported_errno
}

/// `<name>.tmp` beside `path`, or `InvalidInput` when `path` has no file name. One fixed name: a
/// write that could not remove it, or was killed before its rename, leaves at most this one file,
/// which nothing reads and the next write truncates and reuses, if `File::create` can open it.
fn temp_path(path: &Path) -> std::io::Result<PathBuf> {
    let Some(name) = path.file_name() else {
        return Err(std::io::Error::from(std::io::ErrorKind::InvalidInput));
    };
    let mut temp = name.to_os_string();
    temp.push(TEMP_SUFFIX);
    Ok(path.with_file_name(temp))
}

/// Replace `path` with `bytes` in one step (bug-log `#271`). `write_body` writes them to
/// `temp_path(path)`; only if it succeeds is the closed temporary file renamed over `path`
/// (`std::fs::rename`, which replaces an existing file on both legs: `rename(2)` on Unix,
/// `MoveFileExW` with `MOVEFILE_REPLACE_EXISTING` on Windows in std 1.94.1). On any failure after
/// the temporary file exists it is removed, so a refused write leaves `path` as it was and
/// nothing beside it (`#187`), and the write's own error is returned. The temporary file's name
/// is computed first, so a path without a file name refuses before any directory is created.
/// `write_body` is the seam the tests fail part-way; production passes `write_and_sync`. The file
/// is closed by `drop`, which discards any `close(2)` error.
fn replace_atomically(
    path: &Path,
    bytes: &[u8],
    write_body: impl FnOnce(&mut std::fs::File, &[u8]) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let temp = temp_path(path)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = std::fs::File::create(&temp)?;
    let written = write_body(&mut file, bytes);
    drop(file); // closed before the rename, and before any removal
    let replaced = written.and_then(|()| std::fs::rename(&temp, path));
    if replaced.is_err() {
        // Best-effort: should the removal fail too, the next write truncates and reuses this
        // name if it can open it, and nothing ever reads it.
        let _ = std::fs::remove_file(&temp);
    }
    replaced
}

/// Read and decode a `LabState` from `path`, reporting what happened.
///
/// A file this function could not use is MOVED ASIDE before it returns. That is
/// not tidiness: the writer overwrites `path` with the whole state at the first
/// flush after the next change to a saved field, so without the rescue a load failure
/// would DESTROY the operator's saved session rather than merely ignore it
/// (bug-log #102, story 3-21 AC3).
#[must_use]
pub fn restore(path: &Path) -> (LabState, RestoreOutcome) {
    match std::fs::read_to_string(path) {
        Ok(content) => match decode(&content, &path.display().to_string()) {
            Ok(state) => {
                let saved_at = std::fs::metadata(path).and_then(|m| m.modified()).ok();
                (state, RestoreOutcome::Restored { saved_at })
            }
            Err(reason) => (cold_start_defaults(), preserve_and_report(path, reason)),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // First launch on this machine — cold start is the correct answer,
            // and the only one that is not a failure.
            (cold_start_defaults(), RestoreOutcome::Fresh)
        }
        Err(e) => (
            cold_start_defaults(),
            preserve_and_report(
                path,
                FailureReason::Unreadable {
                    detail: e.to_string(),
                },
            ),
        ),
    }
}

/// Move a file we could not use out of the writer's way, then report it.
fn preserve_and_report(path: &Path, reason: FailureReason) -> RestoreOutcome {
    warn!(path = %path.display(), reason = %reason, "could not restore lab state");
    let preserved_at = preserve(path);
    if let Some(to) = &preserved_at {
        warn!(from = %path.display(), to = %to.display(), "lab-state file kept aside");
    } else {
        warn!(
            path = %path.display(),
            "lab-state file could NOT be kept aside; it may be overwritten"
        );
    }
    RestoreOutcome::Failed(RestoreFailure {
        reason,
        preserved_at,
    })
}

/// Best-effort rename to `<name>.unreadable-<unix-seconds>`.
///
/// Returns `None` when the rename fails — including the case where the file was
/// unreadable because the directory itself is not writable. The caller reports
/// the `None` honestly instead of claiming a rescue that did not happen.
fn preserve(path: &Path) -> Option<PathBuf> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    let mut name = path.file_name()?.to_os_string();
    name.push(format!(".unreadable-{stamp}"));
    let to = path.with_file_name(name);
    std::fs::rename(path, &to).ok().map(|()| to)
}

// ── Debounce state ────────────────────────────────────────────────────────────

/// 500 ms debounce period (Design § 5.3).
pub const DEBOUNCE_MS: u64 = 500;

/// Lightweight debounce tracker held in the `Cockpit` struct.
///
/// Driven by `ui::state::update` and nothing else (ADR-0094 § D2, as amended by bug-log `#250`
/// and `#262`). `update` calls `mark_dirty()` when a message changes [`SavedLab`], whichever
/// message it is (a Lab control, or opening the Lab from the registry, the leaderboard or
/// Compare), and calls `flush_if_due(state, path)` after a message when a write is due
/// ([`Self::is_due`]) and the writer is armed (`Cockpit::lab_state_path` is `Some`). The write
/// lands at the first `update` at least [`DEBOUNCE_MS`] after the first unsaved change, and the
/// 1 Hz server-time tick bounds that at about 1.5 s.
///
/// Only a write that lands clears the mark. A write that fails keeps it, re-stamped when the
/// attempt ended, so the first `update` at least [`DEBOUNCE_MS`] later retries it with the whole
/// current state: at most once per [`DEBOUNCE_MS`] while the failure lasts (about every 0.5 to
/// 1 s in `cockpit_live`, whose 500 ms toast tick is always on), never on every message (bug-log
/// `#262`). The first failure of a streak is a `warn!`, later ones are `debug!`, and the write
/// that ends the streak is an `info!`. Nothing on screen says a save is failing (ADR-0094 § D5
/// covers loading only; bug-log `#270`). There is no flush at window close (ADR-0094 § D7), so a
/// change still pending then is lost.
#[derive(Debug, Clone, Default)]
pub struct PersistenceDebouncer {
    /// `Some(instant)` while a write is pending: the first unsaved change, or the end of the
    /// last failed attempt (bug-log `#262`).
    dirty_since: Option<std::time::Instant>,
    /// Failed writes since the last one that landed (bug-log `#262`). It chooses the log line
    /// only (`write_log`).
    failed_writes: u32,
}

/// The line one write attempt logs (bug-log `#262`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WriteLog {
    /// The first failure of a streak: a `warn!`.
    FirstFailure,
    /// A later failure of the same streak: a `debug!`, off under `cockpit_live`'s `ui=info`.
    StillFailing,
    /// The write that ends a streak: an `info!` naming how many failed.
    Recovered,
}

/// What a write attempt logs, from the failures before it and whether it landed; a healthy
/// write logs nothing. Pure, so the policy is pinned without capturing tracing (bug-log `#262`
/// L3).
fn write_log(failures_before: u32, landed: bool) -> Option<WriteLog> {
    match (landed, failures_before) {
        (true, 0) => None,
        (true, _) => Some(WriteLog::Recovered),
        (false, 0) => Some(WriteLog::FirstFailure),
        (false, _) => Some(WriteLog::StillFailing),
    }
}

impl PersistenceDebouncer {
    /// Mark the state as dirty (a mutation occurred). The first mark sets the instant and later
    /// ones keep it, so the writer throttles from the first unsaved change, and a change made
    /// while a write is failing does not postpone the retry (bug-log `#262`).
    pub fn mark_dirty(&mut self) {
        self.mark_dirty_at(std::time::Instant::now());
    }

    /// `mark_dirty` at an injected instant (ADR-0046 K5), so tests seed fixed instants.
    fn mark_dirty_at(&mut self, at: std::time::Instant) {
        if self.dirty_since.is_none() {
            self.dirty_since = Some(at);
        }
    }

    /// Returns `true` if a write is due (dirty for ≥ 500 ms). Reads no clock while nothing is
    /// pending, so `update`'s call on every message is an `Option` check when clean and one
    /// `Instant` compare while a write is pending, as before bug-log `#262`.
    #[must_use]
    pub fn is_due(&self) -> bool {
        self.is_dirty() && self.is_due_at(std::time::Instant::now())
    }

    /// `is_due` at an injected instant (ADR-0046 K5).
    #[must_use]
    fn is_due_at(&self, now: std::time::Instant) -> bool {
        self.dirty_since.is_some_and(|t| {
            now.saturating_duration_since(t).as_millis() >= u128::from(DEBOUNCE_MS)
        })
    }

    /// Write `state` to `path` if the debounce deadline has passed. Only a write that lands
    /// clears the mark; a failed one keeps it, re-stamped when the attempt ended, so the retry is
    /// one debounce away (bug-log `#262`).
    pub fn flush_if_due(&mut self, state: &LabState, path: &Path) {
        if !self.is_dirty() {
            return; // nothing pending: no clock read
        }
        let now = std::time::Instant::now();
        // `Instant::now` as the end-of-attempt clock is pinned by no test (declared, bug-log
        // `#262` P262-13): a closure returning `now` would re-stamp before a slow attempt.
        self.flush_if_due_at(state, path, now, std::time::Instant::now);
    }

    /// `flush_if_due` at injected instants (ADR-0046 K5). `now` decides whether a write is due.
    /// `attempt_ended` is read only after a write fails, and re-stamps the mark, so a failing
    /// write that is slow still leaves a full debounce before the retry.
    fn flush_if_due_at(
        &mut self,
        state: &LabState,
        path: &Path,
        now: std::time::Instant,
        attempt_ended: impl FnOnce() -> std::time::Instant,
    ) {
        if !self.is_due_at(now) {
            return;
        }
        match write_sync(state, path) {
            Ok(()) => {
                if write_log(self.failed_writes, true) == Some(WriteLog::Recovered) {
                    info!(
                        path = %path.display(),
                        failed_writes = self.failed_writes,
                        "lab state persisted after failed writes"
                    );
                }
                self.failed_writes = 0;
                self.dirty_since = None;
            }
            Err(e) => {
                if write_log(self.failed_writes, false) == Some(WriteLog::FirstFailure) {
                    warn!(
                        path = %path.display(),
                        error = %e,
                        "failed to persist lab state; retrying while the cockpit runs"
                    );
                } else {
                    debug!(
                        path = %path.display(),
                        error = %e,
                        failed_before = self.failed_writes,
                        "lab state still not persisted"
                    );
                }
                self.failed_writes = self.failed_writes.saturating_add(1);
                // Keep the mark, re-stamped when this attempt ended: the next due `update`
                // retries a full debounce later, never on every message (bug-log `#262`).
                self.dirty_since = Some(attempt_ended());
            }
        }
    }

    /// Is there a pending write?
    #[must_use]
    pub fn is_dirty(&self) -> bool {
        self.dirty_since.is_some()
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use trading_core::{StrategyId, Symbol, Venue};

    fn make_test_state() -> LabState {
        use crate::lab::state::DateRange;
        let mut s = LabState::with_selection(
            Some(StrategyId(SmolStr::new("v1.momentum"))),
            Some((Venue::Binance, Symbol::new("XRPUSDT"))),
            DateRange::Preset(Preset::Last90d),
        );
        let _ = s.toggle_compare(StrategyId(SmolStr::new("v0.sma")));
        s
    }

    /// T-D-17 — encode → decode round-trip preserves strategy, pair, range,
    /// and compare set.
    #[test]
    fn encode_decode_roundtrip() {
        let original = make_test_state();
        let json = encode(&original).unwrap();
        let restored = decode(&json, "test").expect("round-trip must decode");

        assert_eq!(
            restored.strategy.as_ref().map(|s| s.0.as_str()),
            original.strategy.as_ref().map(|s| s.0.as_str()),
        );
        assert_eq!(restored.pair, original.pair);
        assert_eq!(restored.range, original.range);
        assert_eq!(restored.compare_len(), original.compare_len());
    }

    /// 3-21 AC3 — corrupted JSON is REPORTED, not swallowed. The old contract
    /// ("returns cold-start defaults") is still honoured by `restore`, but the
    /// reason now reaches the caller so the operator can be told.
    #[test]
    fn decode_corrupted_reports_the_reason() {
        let bad = r#"{"version": 1, "range": NOTJSON}"#;
        match decode(bad, "test") {
            Err(FailureReason::Corrupt { detail }) => assert!(
                !detail.is_empty(),
                "the reason must carry something actionable"
            ),
            other => panic!("expected Corrupt, got {other:?}"),
        }
    }

    /// 3-21 AC3 — a schema version we do not understand fails loudly and names
    /// both versions. No migration exists yet; when one does, it lands here.
    #[test]
    fn decode_unsupported_version_fails_loudly() {
        let future =
            r#"{"version": 99, "range": {"kind": "preset", "preset": "Last90d"}, "params": null}"#;
        match decode(future, "test") {
            Err(FailureReason::UnsupportedVersion { found, supported }) => {
                assert_eq!(found, 99);
                assert_eq!(supported, SCHEMA_VERSION);
            }
            other => panic!("expected UnsupportedVersion, got {other:?}"),
        }
    }

    /// 3-21 AC3 — the rescue. A file we could not read is moved aside BEFORE
    /// the writer can overwrite it, and the outcome says where it went.
    #[test]
    fn restore_preserves_a_file_it_cannot_use() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("cockpit-lab-state.json");
        std::fs::write(&path, r#"{"version": 99}"#).unwrap();

        let (state, outcome) = restore(&path);

        assert_eq!(
            state.strategy.as_ref().map(|s| s.0.as_str()),
            Some("v0.sma"),
            "cold-start defaults still stand in (Bug #54: v0.sma, not v1.momentum)"
        );
        let RestoreOutcome::Failed(f) = &outcome else {
            panic!("expected Failed, got {outcome:?}")
        };
        let kept = f.preserved_at.as_ref().expect("the file must be kept");
        assert!(kept.exists(), "the kept-aside file must be on disk");
        assert!(
            !path.exists(),
            "the original path must be free for the writer"
        );
        assert!(
            outcome
                .detail()
                .unwrap()
                .contains(&kept.display().to_string()),
            "the operator must be told WHERE it went"
        );
    }

    /// 3-21 AC4 — a good file restores and reports when it was saved.
    #[test]
    fn restore_reports_when_the_session_was_saved() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("cockpit-lab-state.json");
        write_sync(&make_test_state(), &path).unwrap();

        let (state, outcome) = restore(&path);

        assert_eq!(state.pair, make_test_state().pair);
        let RestoreOutcome::Restored { saved_at } = outcome else {
            panic!("expected Restored, got {outcome:?}")
        };
        assert!(saved_at.is_some(), "a file on disk has a modification time");
        assert!(
            RestoreOutcome::Restored { saved_at }
                .headline()
                .starts_with("Restored from 20"),
            "AC4 wants a timestamp the operator can read"
        );
    }

    /// 3-21 AC4 — a first launch is an ANSWER, not a silence.
    #[test]
    fn restore_absent_file_reads_as_fresh() {
        let tmp = tempfile::tempdir().unwrap();
        let (_, outcome) = restore(&tmp.path().join("nope.json"));
        assert_eq!(outcome, RestoreOutcome::Fresh);
        assert_eq!(outcome.headline(), "Fresh session");
        assert_eq!(outcome.detail(), None);
        assert!(!outcome.is_failure());
    }

    /// T-D-17 — `write_sync` creates the file and parent dirs.
    #[test]
    fn write_sync_creates_file() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("sub").join("cockpit-lab-state.json");
        let state = cold_start_defaults();
        write_sync(&state, &path).unwrap();
        assert!(path.exists());
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("version"), "expected 'version' in JSON");
    }

    /// T-D-17 — an absent file yields cold-start state.
    #[test]
    fn restore_absent_file_returns_cold_start() {
        let (state, _) = restore(Path::new("/tmp/nonexistent-lab-state-999.json"));
        assert_eq!(
            state.strategy.as_ref().map(|s| s.0.as_str()),
            Some("v0.sma"),
            "absent file must yield cold-start strategy (Bug #54: v0.sma)"
        );
    }

    /// T-D-17 — write then restore produces the same state.
    #[test]
    fn write_then_restore_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("cockpit-lab-state.json");
        let original = make_test_state();
        write_sync(&original, &path).unwrap();
        let (restored, _) = restore(&path);
        assert_eq!(
            restored.strategy.as_ref().map(|s| s.0.as_str()),
            original.strategy.as_ref().map(|s| s.0.as_str()),
        );
        assert_eq!(restored.pair, original.pair);
        assert_eq!(restored.range, original.range);
        assert_eq!(restored.compare_len(), original.compare_len());
    }

    /// T-D-17 — debouncer: `mark_dirty` then `is_due` (before deadline) = false.
    #[test]
    fn debouncer_not_due_immediately() {
        let mut d = PersistenceDebouncer::default();
        d.mark_dirty();
        // Immediately after marking dirty, deadline not reached.
        assert!(!d.is_due(), "debounce not due immediately after mark_dirty");
        assert!(d.is_dirty());
    }

    /// T-D-17 — debouncer: no write without `mark_dirty`.
    #[test]
    fn debouncer_no_flush_when_clean() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("state.json");
        let state = cold_start_defaults();
        let mut d = PersistenceDebouncer::default();
        d.flush_if_due(&state, &path);
        assert!(!path.exists(), "no file should be written when not dirty");
    }

    /// bug-log `#262` L1 — a failed write keeps the mark, re-stamped when the attempt ended, so the
    /// retry waits one full debounce (a change made meanwhile does not postpone it, a slow failure
    /// does not shorten it) and then writes the whole state; the streak counter goes 1, 2, 0.
    #[test]
    fn a_failed_write_keeps_the_mark_re_stamped_and_the_retry_writes() {
        use std::time::{Duration, Instant};
        let ms = Duration::from_millis;
        let tmp = tempfile::tempdir().unwrap();
        let blocker = tmp.path().join("not-a-dir");
        std::fs::write(&blocker, b"a regular file where the config dir should be").unwrap();
        let path = blocker.join("state.json");
        let state = make_test_state(); // not the cold start, so a Fresh read-back fails
        // CLOCK-OK: an origin only; every instant below is t0 plus a fixed offset (ADR-0046 K5).
        let t0 = Instant::now();
        let mut d = PersistenceDebouncer::default();
        d.mark_dirty_at(t0);
        assert!(
            !d.is_due_at(t0 + ms(DEBOUNCE_MS - 1)),
            "not due before the deadline"
        );
        let t1 = t0 + ms(DEBOUNCE_MS);
        assert!(d.is_due_at(t1), "due at the deadline");
        d.flush_if_due_at(&state, &path, t1, || t1); // a fast failure: it ends when it starts
        assert!(
            blocker.is_file() && !path.exists(),
            "witness: the write could not land"
        );
        assert!(d.is_dirty(), "a failed write keeps the mark (bug-log #262)");
        assert_eq!(d.failed_writes, 1, "the first failure of a streak");
        assert!(
            !d.is_due_at(t1 + ms(DEBOUNCE_MS - 1)),
            "re-stamped: no retry before a full debounce"
        );
        d.mark_dirty_at(t1 + ms(DEBOUNCE_MS - 100)); // a change made during the streak
        let t2 = t1 + ms(DEBOUNCE_MS);
        assert!(
            d.is_due_at(t2),
            "the retry is due one debounce after the failure"
        );
        let t3 = t2 + ms(700); // a slow failure: the attempt ends 700 ms after it starts
        d.flush_if_due_at(&state, &path, t2, || t3);
        assert!(d.is_dirty(), "a second failure keeps the mark");
        assert_eq!(d.failed_writes, 2, "and counts");
        assert!(
            !d.is_due_at(t3 + ms(DEBOUNCE_MS - 1)),
            "a slow failure is re-stamped when it ended"
        );
        let t4 = t3 + ms(DEBOUNCE_MS);
        std::fs::remove_file(&blocker).unwrap();
        d.flush_if_due_at(&state, &path, t4, || t4);
        assert!(!d.is_dirty(), "the write that lands clears the mark");
        assert_eq!(d.failed_writes, 0, "and ends the streak");
        let (back, outcome) = restore(&path);
        assert!(
            matches!(outcome, RestoreOutcome::Restored { .. }),
            "got {outcome:?}"
        );
        assert_eq!(back.strategy, state.strategy);
        assert_eq!(back.pair, state.pair);
        assert_eq!(back.compare_len(), state.compare_len());
    }

    /// bug-log `#262` L2, L1's twin on a writable path — one instant before the deadline nothing is
    /// written and the mark stays (the refusing path writes nothing, `#187`); at the deadline the
    /// write lands and clears the mark. Replaces `debouncer_force_flush_writes`, deleted with
    /// `force_flush`.
    #[test]
    fn a_due_write_lands_at_the_deadline_not_before_and_clears_the_mark() {
        use std::time::{Duration, Instant};
        let ms = Duration::from_millis;
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("state.json");
        let state = make_test_state();
        // CLOCK-OK: an origin only; every instant below is t0 plus a fixed offset (ADR-0046 K5).
        let t0 = Instant::now();
        let mut d = PersistenceDebouncer::default();
        d.mark_dirty_at(t0);
        let early = t0 + ms(DEBOUNCE_MS - 1);
        d.flush_if_due_at(&state, &path, early, || early);
        assert!(!path.exists(), "not due: nothing written (#187)");
        assert!(d.is_dirty(), "not due: the mark stays");
        let t1 = t0 + ms(DEBOUNCE_MS);
        d.flush_if_due_at(&state, &path, t1, || t1);
        assert!(path.is_file(), "due: the write lands");
        assert!(!d.is_dirty(), "a write that lands clears the mark");
        assert_eq!(d.failed_writes, 0, "no failure was counted");
        let (back, outcome) = restore(&path);
        assert!(
            matches!(outcome, RestoreOutcome::Restored { .. }),
            "got {outcome:?}"
        );
        assert_eq!(back.strategy, state.strategy);
        assert_eq!(back.pair, state.pair);
    }

    /// bug-log `#262` L3 — the log policy, pinned without capturing tracing: a healthy write logs
    /// nothing, the first failure of a streak warns, later ones do not, and the write that ends a
    /// streak is reported. Two-sided in both inputs (`#161`).
    #[test]
    fn a_failure_streak_warns_once_and_its_end_is_reported() {
        assert_eq!(write_log(0, true), None, "a healthy write logs nothing");
        assert_eq!(
            write_log(0, false),
            Some(WriteLog::FirstFailure),
            "the first failure warns"
        );
        assert_eq!(
            write_log(1, false),
            Some(WriteLog::StillFailing),
            "the second does not"
        );
        assert_eq!(
            write_log(41, false),
            Some(WriteLog::StillFailing),
            "nor any later one"
        );
        assert_eq!(
            write_log(1, true),
            Some(WriteLog::Recovered),
            "the write that ends a streak is reported"
        );
        assert_eq!(
            write_log(u32::MAX, true),
            Some(WriteLog::Recovered),
            "however long it was"
        );
    }

    /// T-D-17 — proptest placeholder: rapid mutations result in ≤1 write per
    /// 500 ms. The full proptest is in `tests/lab_persistence_proptest.rs`.
    /// This unit-level test verifies the debouncer never writes more than once
    /// per `DEBOUNCE_MS` period.
    #[test]
    fn debouncer_coalesces_multiple_marks() {
        let mut d = PersistenceDebouncer::default();
        // Mark dirty 100 times — only one dirty instant is stored.
        for _ in 0..100 {
            d.mark_dirty();
        }
        assert!(d.is_dirty());
        // Still only one pending write (the instant was set on the first mark).
        assert!(!d.is_due()); // not 500 ms yet in a unit test
    }

    /// T-D-17 — version: 1 schema shape is preserved.
    #[test]
    fn json_schema_version_1() {
        let state = cold_start_defaults();
        let json = encode(&state).unwrap();
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["version"].as_u64(), Some(1), "version must be 1");
        assert!(
            v.get("strategy").is_some(),
            "strategy field must be present"
        );
        assert!(v.get("pair").is_some(), "pair field must be present");
        assert!(v.get("range").is_some(), "range field must be present");
        assert!(
            v.get("compare_set").is_some(),
            "compare_set must be present"
        );
        assert!(
            v.get("params").is_some(),
            "params field must be present (reserved)"
        );
    }

    /// T-D-17 / Bug #54 — cold-start defaults encode cleanly and decode back
    /// to the post-Bug-#54 tuple (v0.sma × BTCUSDT instead of v1.momentum
    /// × XRPUSDT — momentum had a CWD-relative config path that broke
    /// non-workspace-root launches).
    #[test]
    fn cold_start_encode_decode_qa3() {
        let state = cold_start_defaults();
        let json = encode(&state).unwrap();
        let restored = decode(&json, "test").expect("round-trip must decode");
        assert_eq!(
            restored.strategy.as_ref().map(|s| s.0.as_str()),
            Some("v0.sma")
        );
        assert_eq!(
            restored.pair.as_ref().map(|(_, s)| s.0.as_str()),
            Some("BTCUSDT")
        );
    }

    // ── cockpit-training-control T-D-N5 ─────────────────────────────────────

    /// T-D-N5 — `training_panel_collapsed` roundtrips through encode/decode.
    ///
    /// The field must survive a write → read cycle for both `true` (collapsed)
    /// and `false` (expanded) values.
    #[test]
    fn training_panel_collapsed_roundtrips() {
        // Collapsed = true (default).
        let mut state = cold_start_defaults();
        state.training_panel_collapsed = true;
        let json = encode(&state).unwrap();
        let restored = decode(&json, "test-collapsed").expect("must decode");
        assert!(
            restored.training_panel_collapsed,
            "collapsed=true must roundtrip"
        );

        // Expanded = false (operator opened the panel, then saved state).
        state.training_panel_collapsed = false;
        let json = encode(&state).unwrap();
        let restored = decode(&json, "test-expanded").expect("must decode");
        assert!(
            !restored.training_panel_collapsed,
            "collapsed=false must roundtrip"
        );
    }

    /// T-D-N5 — a pre-feature JSON file (missing `training_panel_collapsed`)
    /// loads with `training_panel_collapsed = true` per R8.1 / Q4 contract.
    ///
    /// This simulates upgrading from a cockpit state file written before
    /// this feature landed: the missing field defaults to `true` (collapsed).
    #[test]
    fn pre_feature_json_loads_collapsed_true() {
        // Construct a v1 JSON blob WITHOUT the `training_panel_collapsed` field.
        let pre_feature_json = r#"{
            "version": 1,
            "strategy": "v1.momentum",
            "pair": { "venue": "Binance", "symbol": "XRPUSDT" },
            "range": { "kind": "preset", "preset": "Last90d" },
            "params": null,
            "compare_set": []
        }"#;
        let restored = decode(pre_feature_json, "pre-feature-test").expect("must decode");
        assert!(
            restored.training_panel_collapsed,
            "pre-feature JSON must load with training_panel_collapsed=true (R8.1 / Q4)"
        );
    }

    // ── bug-log #230: a session written before the fix still loads ────────────
    //
    // The schema is unchanged (`version: 1`, ADR-0105 D6); this literal is the file a pre-#230
    // cockpit writes for a Custom range saved MID-TYPING (the old dispatch committed every
    // keystroke, so a half-typed end bound could reach the file). Written by hand from the
    // schema above, not captured from `encode`.
    const PRE_230_SESSION: &str = r#"{
  "version": 1,
  "strategy": "v0.sma",
  "pair": {
    "venue": "Binance",
    "symbol": "BTCUSDT"
  },
  "range": {
    "kind": "custom",
    "start": "2024-01-01T00:00:00Z",
    "end": "2024-02-0"
  },
  "params": null,
  "compare_set": [],
  "training_panel_collapsed": true
}"#;

    /// #230 / ADR-0105 D6 — a pre-#230 session loads as typed: the half-typed pair is the
    /// committed range, with no draft; the fields show it, Run runs it, and the mapper refuses it
    /// naming the typed bound, as the old cockpit did.
    #[test]
    fn a_session_saved_before_230_loads_as_typed_and_runs_what_it_shows() {
        use crate::lab::state::DateRange;
        let state = decode(PRE_230_SESSION, "test").expect("a pre-#230 session must load");
        let saved = DateRange::Custom {
            start_raw: SmolStr::new("2024-01-01T00:00:00Z"),
            end_raw: SmolStr::new("2024-02-0"),
        };
        assert_eq!(state.range, saved);
        assert!(state.custom_draft.is_none(), "a draft is never loaded");
        assert_eq!(state.run_range(), saved);
        let cfg = crate::lab::runner::lab_run_config(&state).expect("strategy and pair saved");
        let err = crate::lab::runner::lab_config_to_scenario(&cfg)
            .expect_err("a half-typed end bound does not parse");
        assert!(
            err.contains("'2024-02-0'"),
            "names the bound as typed: {err}"
        );
    }

    /// #230 / ADR-0105 D6 — the file format is unchanged and never holds the draft: the loaded
    /// pre-#230 session re-encodes byte for byte, with or without an uncommitted edit over it;
    /// a different committed range does not (the encoder is not blind to `range`, #161).
    #[test]
    fn the_session_file_is_unchanged_by_230_and_never_holds_the_draft() {
        use crate::lab::state::{CustomRangeDraft, DateRange};
        let mut state = decode(PRE_230_SESSION, "test").expect("a pre-#230 session must load");
        assert_eq!(
            encode(&state).unwrap(),
            PRE_230_SESSION,
            "the format is unchanged"
        );
        state.custom_draft = Some(CustomRangeDraft {
            base: state.range.clone(),
            start_raw: SmolStr::new("2024-01-01T00:00:00Z"),
            end_raw: SmolStr::new("2024-02-01T00"),
        });
        assert!(
            state
                .custom_fields()
                .is_some_and(|(_, e)| e == "2024-02-01T00")
        );
        assert_eq!(
            encode(&state).unwrap(),
            PRE_230_SESSION,
            "the draft is never saved"
        );
        state.set_range(DateRange::Custom {
            start_raw: SmolStr::new("2024-01-01"),
            end_raw: SmolStr::new("2024-02-01"),
        });
        assert_ne!(
            encode(&state).unwrap(),
            PRE_230_SESSION,
            "a commit is saved"
        );
    }

    // ── bug-log #250: `encode` builds the file from `SavedLab` ────────────────
    //
    // Written by hand from the schema (`LabStateJson`'s field order, `range_to_json`'s preset
    // form, serde_json's pretty print: each array element on its own line), not captured from
    // `encode`. A non-empty compare set and an open panel: the two paths PS2's literal (an
    // empty set and `true`) does not reach.
    const SESSION_250: &str = r#"{
  "version": 1,
  "strategy": "v0.5.macd",
  "pair": {
    "venue": "Yahoo",
    "symbol": "BTC-USD"
  },
  "range": {
    "kind": "preset",
    "preset": "H2_2024"
  },
  "params": null,
  "compare_set": [
    "v0.sma",
    "v1.momentum"
  ],
  "training_panel_collapsed": false
}"#;

    /// SV1's base: `make_test_state` (v1.momentum × (Binance, XRPUSDT), compare set [v0.sma],
    /// panel collapsed) over a committed Custom range, so that a draft over it is visible to
    /// `run_range`.
    fn sv1_base() -> LabState {
        let mut s = make_test_state();
        s.set_range(DateRange::Custom {
            start_raw: SmolStr::new("2024-01-15"),
            end_raw: SmolStr::new("2024-02-01"),
        });
        s
    }

    /// One SV1 row: the field (or `+`-joined fields) it moves, a one-field mutation of
    /// `sv1_base()`, and a witness that the field now differs from the base (false on the base,
    /// true after the mutation).
    type Sv1Row = (&'static str, fn(&mut LabState), fn(&LabState) -> bool);

    /// SV1's SAVED rows: each must move both `SavedLab` and the bytes.
    fn sv1_saved_rows() -> Vec<Sv1Row> {
        vec![
            (
                "strategy",
                |s| s.strategy = Some(StrategyId(SmolStr::new("v0.5.macd"))),
                |s| s.strategy.as_ref().is_some_and(|x| x.0 == "v0.5.macd"),
            ),
            (
                "pair",
                |s| s.pair = Some((Venue::Yahoo, Symbol::new("BTC-USD"))),
                |s| s.pair == Some((Venue::Yahoo, Symbol::new("BTC-USD"))),
            ),
            (
                "range",
                |s| s.set_range(DateRange::Preset(Preset::H2_2024)),
                |s| s.range == DateRange::Preset(Preset::H2_2024),
            ),
            (
                "compare_buf+compare_len",
                |s| {
                    let _ = s.toggle_compare(StrategyId(SmolStr::new("v0.5.macd")));
                },
                |s| s.is_in_compare_set(&StrategyId(SmolStr::new("v0.5.macd"))),
            ),
            (
                "training_panel_collapsed",
                |s| s.training_panel_collapsed = !s.training_panel_collapsed,
                |s| !s.training_panel_collapsed,
            ),
        ]
    }

    /// SV1's UNSAVED rows: each must move neither `SavedLab` nor the bytes.
    #[allow(clippy::too_many_lines)] // one row per field; splitting it hides the list
    fn sv1_unsaved_rows() -> Vec<Sv1Row> {
        use crate::lab::state::{CustomRangeDraft, LabDataSource, TrainingStatus};
        #[allow(unused_mut)] // `mut` is used only under `live` (`training_events`)
        let mut rows: Vec<Sv1Row> = vec![
            (
                "custom_draft",
                |s| {
                    s.custom_draft = Some(CustomRangeDraft {
                        base: s.range.clone(),
                        start_raw: SmolStr::new("2024-01-1"),
                        end_raw: SmolStr::new("2024-02-01"),
                    });
                },
                |s| s.custom_fields().is_some_and(|(a, _)| a == "2024-01-1"),
            ),
            ("params", |s| s.params = Some(()), |s| s.params.is_some()),
            (
                "data_source",
                |s| s.data_source = LabDataSource::YahooCache,
                |s| s.data_source == LabDataSource::YahooCache,
            ),
            (
                "sma_fast_len",
                |s| s.sma_fast_len = Some(10),
                |s| s.sma_fast_len == Some(10),
            ),
            (
                "sma_slow_len",
                |s| s.sma_slow_len = Some(60),
                |s| s.sma_slow_len == Some(60),
            ),
            (
                "sma_fast_input",
                |s| s.sma_fast_input = "10".to_owned(),
                |s| s.sma_fast_input == "10",
            ),
            (
                "sma_slow_input",
                |s| s.sma_slow_input = "60".to_owned(),
                |s| s.sma_slow_input == "60",
            ),
            (
                "training_log",
                |s| s.training_log.push_back(SmolStr::new("epoch 1")),
                |s| s.training_log.len() == 1,
            ),
            (
                "training_log_anchored",
                |s| s.training_log_anchored = false,
                |s| !s.training_log_anchored,
            ),
            (
                "last_run_report",
                |s| s.last_run_report = Some(crate::fixtures::fake_run_report_mirror_pair().0),
                |s| s.last_run_report.is_some(),
            ),
            (
                "prev_run_report",
                |s| s.prev_run_report = Some(crate::fixtures::fake_run_report_mirror_pair().1),
                |s| s.prev_run_report.is_some(),
            ),
            (
                "last_run_error",
                |s| s.last_run_error = Some(SmolStr::new("boom")),
                |s| s.last_run_error.is_some(),
            ),
            (
                "last_run_notice",
                |s| s.last_run_notice = Some(SmolStr::new("no data")),
                |s| s.last_run_notice.is_some(),
            ),
            (
                "last_run_cancelled",
                |s| s.last_run_cancelled = true,
                |s| s.last_run_cancelled,
            ),
            (
                "last_run_tuple",
                |s| s.last_run_tuple = Some(crate::fixtures::fake_run_report_mirror_pair().0.tuple),
                |s| s.last_run_tuple.is_some(),
            ),
            (
                "training_last_outcome",
                |s| s.training_launch_failed("spawn failed: sv1"),
                |s| s.training_status() != TrainingStatus::Idle,
            ),
            (
                "run_cancel",
                |s| s.run_cancel = Some(crate::lab::runner::cancellation_pair().0),
                |s| s.run_cancel.is_some(),
            ),
            (
                "training_cancel",
                |s| s.training_cancel = Some(crate::lab::runner::cancellation_pair().0),
                |s| s.training_cancel.is_some(),
            ),
            (
                "run_progress",
                |s| {
                    s.run_progress = Some(backtest::progress::Progress {
                        current_bar: 3,
                        total_bars: 10,
                        elapsed_ms: 7,
                    });
                },
                |s| s.run_progress.is_some(),
            ),
            (
                "cache_summary",
                |s| s.cache_summary = Some(crate::lab::cache_state::CacheSummary::empty()),
                |s| s.cache_summary.is_some(),
            ),
        ];
        #[cfg(feature = "live")]
        rows.push((
            "training_events",
            |s| {
                s.training_events
                    .push_back(trading_core::views::TrainingEventRow {
                        id: SmolStr::new("row-1"),
                        ts: SmolStr::new("2024-01-01T00:00:00.000000Z"),
                        run_id: SmolStr::new("run-1"),
                        kind: SmolStr::new("start"),
                        epoch: None,
                        total_epochs: None,
                        train_loss: None,
                        val_loss: None,
                        wall_clock_ms: None,
                        model_revision: None,
                        scenario: SmolStr::new("s"),
                        seed: 1,
                        pid: None,
                        error_message: None,
                    });
            },
            |s| s.training_events.len() == 1,
        ));
        rows
    }

    /// SV1 (bug-log `#250`) — the dirty trigger (`SavedLab`) and the file (`encode`) see the
    /// same fields, for each listed field and on both sides (`#161`): every SAVED row moves BOTH,
    /// and every UNSAVED row moves NEITHER. A row whose mutation changes nothing fails its
    /// witness, so no row passes vacuously. The rows are complete by construction: they must name
    /// exactly the fields `lab::state::lab_state_fields` (an exhaustive destructure of
    /// `LabState`) classifies as saved or unsaved, so a new field fails here until it has its
    /// row. All failures are collected and reported once.
    #[test]
    fn saved_lab_and_the_file_change_together_field_by_field() {
        use crate::lab::state::{FieldClass, lab_state_fields};
        let (saved, unsaved) = (sv1_saved_rows(), sv1_unsaved_rows());
        let mut failures = Vec::new();

        let mut listed: Vec<(&str, FieldClass)> = Vec::new();
        for (class, rows) in [(FieldClass::Saved, &saved), (FieldClass::Unsaved, &unsaved)] {
            for (name, _, _) in rows {
                listed.extend(name.split('+').map(|f| (f, class)));
            }
        }
        listed.sort_unstable();
        let mut classified: Vec<(&str, FieldClass)> = lab_state_fields()
            .into_iter()
            .filter(|(_, c)| *c != FieldClass::UnsavedNoRow)
            .collect();
        classified.sort_unstable();
        for f in &classified {
            if !listed.contains(f) {
                failures.push(format!("{f:?}: classified, but SV1 has no such row"));
            }
        }
        for f in &listed {
            if !classified.contains(f) {
                failures.push(format!("{f:?}: an SV1 row, but not so classified"));
            }
        }

        let base = sv1_base();
        let (base_saved, base_bytes) = (SavedLab::of(&base), encode(&base).unwrap());
        for (is_saved, rows) in [(true, &saved), (false, &unsaved)] {
            for (name, mutate, witness) in rows {
                if witness(&base) {
                    failures.push(format!("{name}: the witness is already true on the base"));
                }
                let mut s = sv1_base();
                mutate(&mut s);
                if !witness(&s) {
                    failures.push(format!("{name}: the mutation changed nothing (vacuous)"));
                }
                let projection_moved = SavedLab::of(&s) != base_saved;
                let bytes_moved = encode(&s).unwrap() != base_bytes;
                if is_saved && !(projection_moved && bytes_moved) {
                    failures.push(format!(
                        "{name} (saved): SavedLab moved {projection_moved}, bytes moved {bytes_moved}"
                    ));
                }
                if !is_saved && (projection_moved || bytes_moved) {
                    failures.push(format!(
                        "{name} (unsaved): SavedLab moved {projection_moved}, bytes moved {bytes_moved}"
                    ));
                }
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    /// SV2 (bug-log `#250`) — a session with a compare set and an open training panel
    /// re-encodes byte for byte: the byte pin for `encode`'s compare-set and panel paths.
    #[test]
    fn a_session_with_a_compare_set_and_an_open_panel_re_encodes_byte_for_byte() {
        let state = decode(SESSION_250, "test").expect("the literal is a version-1 session");
        assert_eq!(state.compare_len(), 2, "precondition: the set loaded");
        assert!(
            !state.training_panel_collapsed,
            "precondition: the panel loaded open"
        );
        assert_eq!(encode(&state).unwrap(), SESSION_250);
    }

    /// bug-log `#271` — the names in `dir`, sorted: what a write leaves beside the saved file.
    fn names_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// bug-log `#271` A1 — a write refused part-way (the body writer stops after half the bytes with
    /// the error a full disk gives, `StorageFull`). While it is in flight the bytes go to one
    /// temporary file beside the saved one, `<name>.tmp`. After the refusal the saved file is
    /// byte-identical, no temporary file is left (`#187`), the write's own error is returned, and
    /// `restore` still reads the old session. A2 is its twin: the same layout and bytes, a writer that
    /// lands.
    #[test]
    fn a_write_refused_part_way_leaves_the_old_file_byte_identical_and_no_temp() {
        use std::io::Write as _;
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("cockpit-lab-state.json");
        let old = make_test_state();
        write_sync(&old, &path).expect("the first write lands");
        let old_bytes = std::fs::read(&path).unwrap();
        let new_bytes = encode(&cold_start_defaults()).unwrap().into_bytes();
        assert_ne!(
            old_bytes, new_bytes,
            "precondition: the two sessions differ"
        );
        let mut wrote = 0;
        let mut in_flight = Vec::new();
        let result = replace_atomically(&path, &new_bytes, |file, bytes| {
            let half = &bytes[..bytes.len() / 2];
            file.write_all(half)?;
            wrote = half.len();
            in_flight = names_in(tmp.path()); // what a kill at this moment would leave
            Err(std::io::Error::from(std::io::ErrorKind::StorageFull))
        });
        assert!(
            (1..new_bytes.len()).contains(&wrote),
            "witness: the write failed part-way, not before it began"
        );
        assert_eq!(
            in_flight,
            ["cockpit-lab-state.json", "cockpit-lab-state.json.tmp"],
            "the write in flight goes to one temporary file beside the saved one, `<name>.tmp` (bug-log #271)"
        );
        assert_eq!(
            std::fs::read(&path).unwrap(),
            old_bytes,
            "the old file is byte-identical after a write refused part-way (bug-log #271)"
        );
        assert_eq!(
            names_in(tmp.path()),
            ["cockpit-lab-state.json"],
            "a refused write leaves no temporary file (#187)"
        );
        assert_eq!(
            result.map_err(|e| e.kind()),
            Err(std::io::ErrorKind::StorageFull),
            "the write's own error is returned"
        );
        let (back, outcome) = restore(&path);
        assert!(
            matches!(outcome, RestoreOutcome::Restored { .. }),
            "got {outcome:?}"
        );
        assert_eq!(
            back.strategy, old.strategy,
            "the next launch restores the old session"
        );
    }

    /// bug-log `#271` A2, A1's twin — the same saved file and bytes, the production body writer: the
    /// write lands, replaces the file whole, and leaves nothing beside it.
    #[test]
    fn a_write_that_lands_replaces_the_old_file_whole_and_leaves_no_temp() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("cockpit-lab-state.json");
        write_sync(&make_test_state(), &path).expect("the first write lands");
        let new = cold_start_defaults();
        let new_bytes = encode(&new).unwrap().into_bytes();
        assert_ne!(
            std::fs::read(&path).unwrap(),
            new_bytes,
            "precondition: the two sessions differ"
        );
        replace_atomically(&path, &new_bytes, write_and_sync)
            .expect("a write that lands returns Ok");
        assert_eq!(
            std::fs::read(&path).unwrap(),
            new_bytes,
            "a write that lands replaces the file whole"
        );
        assert_eq!(
            names_in(tmp.path()),
            ["cockpit-lab-state.json"],
            "and leaves no temporary file"
        );
        let (back, outcome) = restore(&path);
        assert!(
            matches!(outcome, RestoreOutcome::Restored { .. }),
            "got {outcome:?}"
        );
        assert_eq!(
            back.strategy, new.strategy,
            "the next launch restores the new session"
        );
    }

    /// bug-log `#271` A3 — `write_sync` replaces the saved file rather than rewriting it in place: a
    /// hard link taken to the old file before the write still reads the old bytes after it, while
    /// the path reads the new ones. HEAD's `std::fs::write` truncated that same file, so the link
    /// read the new bytes (red at Step 0). Hard links exist on APFS and NTFS, so both legs run it.
    #[test]
    fn write_sync_replaces_the_saved_file_and_never_rewrites_it_in_place() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("cockpit-lab-state.json");
        let new = cold_start_defaults();
        write_sync(&make_test_state(), &path).expect("the first write lands");
        let old_bytes = std::fs::read(&path).unwrap();
        let new_bytes = encode(&new).unwrap().into_bytes();
        assert_ne!(
            old_bytes, new_bytes,
            "precondition: the two sessions differ"
        );
        let held = tmp.path().join("held-link");
        std::fs::hard_link(&path, &held).expect("a second name for the old file itself");
        write_sync(&new, &path).expect("the second write lands");
        assert_eq!(
            std::fs::read(&path).unwrap(),
            new_bytes,
            "the path holds the new session whole"
        );
        assert_eq!(
            std::fs::read(&held).unwrap(),
            old_bytes,
            "the old file is untouched: replaced, not rewritten in place (bug-log #271)"
        );
        assert_eq!(
            names_in(tmp.path()),
            ["cockpit-lab-state.json", "held-link"],
            "and nothing else is beside it"
        );
    }

    /// bug-log `#271` A4 — `#262`'s retry over the atomic writer's own late failure: the rename is
    /// refused (the saved path is a non-empty directory), so the attempt fails AFTER its temporary
    /// file was written. The temporary file is removed (`#187`) and the mark kept; once the path is
    /// free the retry one debounce later lands and leaves only the saved file.
    #[test]
    fn a_refused_rename_leaves_no_temp_and_the_retry_lands() {
        use std::time::{Duration, Instant};
        let ms = Duration::from_millis;
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("cockpit-lab-state.json");
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("keep"), b"makes the directory non-empty").unwrap();
        let state = make_test_state();
        // CLOCK-OK: an origin only; every instant below is t0 plus a fixed offset (ADR-0046 K5).
        let t0 = Instant::now();
        let mut d = PersistenceDebouncer::default();
        d.mark_dirty_at(t0);
        let t1 = t0 + ms(DEBOUNCE_MS);
        d.flush_if_due_at(&state, &path, t1, || t1);
        assert!(
            path.join("keep").is_file(),
            "witness: the rename was refused, the directory stands"
        );
        assert!(
            d.is_dirty(),
            "a refused rename keeps the mark (bug-log #262)"
        );
        assert_eq!(d.failed_writes, 1, "and counts as a failed write");
        assert_eq!(
            names_in(tmp.path()),
            ["cockpit-lab-state.json"],
            "a refused rename leaves no temporary file (bug-log #271, #187)"
        );
        std::fs::remove_dir_all(&path).unwrap();
        let t2 = t1 + ms(DEBOUNCE_MS);
        d.flush_if_due_at(&state, &path, t2, || t2);
        assert!(!d.is_dirty(), "the retry lands and clears the mark");
        assert_eq!(
            names_in(tmp.path()),
            ["cockpit-lab-state.json"],
            "and leaves only the saved file"
        );
        let (back, outcome) = restore(&path);
        assert!(
            matches!(outcome, RestoreOutcome::Restored { .. }),
            "got {outcome:?}"
        );
        assert_eq!(back.strategy, state.strategy);
    }

    /// bug-log `#271` A5 — a path with no file name is refused with `InvalidInput` before anything is
    /// created: the temporary file's name is computed before any directory is made (`#187`). HEAD
    /// created the parent directory first, then failed (red at Step 0).
    #[test]
    fn a_path_with_no_file_name_is_refused_before_anything_is_created() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("sub").join("..");
        assert!(
            path.file_name().is_none(),
            "precondition: the path has no file name"
        );
        let result = write_sync(&make_test_state(), &path);
        assert!(
            names_in(tmp.path()).is_empty(),
            "a path with no file name is refused before anything is created (bug-log #271, #187)"
        );
        assert_eq!(
            result.map_err(|e| e.kind()),
            Err(std::io::ErrorKind::InvalidInput),
            "refused as invalid input"
        );
    }

    /// bug-log `#271` A6 — a first write killed before its rename leaves only `<name>.tmp`, here
    /// longer than the next write (a whole session plus 4 KiB that is not JSON). `restore` reads a
    /// fresh session, never a failure and never the leftover; the next write truncates and reuses
    /// that name, so only the saved file is left, it holds exactly the new bytes (review R3: a
    /// reuse without truncation would leave the leftover's tail), and it restores.
    #[test]
    fn a_killed_writes_leftover_is_never_read_and_the_next_write_reuses_it() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("cockpit-lab-state.json");
        let saved = make_test_state();
        let new_bytes = encode(&saved).unwrap().into_bytes();
        let mut leftover = new_bytes.clone();
        leftover.extend(std::iter::repeat_n(b'#', 4096));
        assert!(
            leftover.len() > new_bytes.len(),
            "precondition: the leftover is longer than the next write"
        );
        std::fs::write(tmp.path().join("cockpit-lab-state.json.tmp"), &leftover).unwrap();
        let (_, outcome) = restore(&path);
        assert_eq!(
            outcome,
            RestoreOutcome::Fresh,
            "a killed first write reads as a fresh session, never a failure"
        );
        write_sync(&saved, &path).expect("the next write lands over a killed write's leftover");
        assert_eq!(
            names_in(tmp.path()),
            ["cockpit-lab-state.json"],
            "and reuses its name: only the saved file is left (bug-log #271)"
        );
        assert_eq!(
            std::fs::read(&path).unwrap(),
            new_bytes,
            "the reused name was truncated: the saved file is exactly the new session (bug-log #271 R3)"
        );
        let (back, outcome) = restore(&path);
        assert!(
            matches!(outcome, RestoreOutcome::Restored { .. }),
            "got {outcome:?}"
        );
        assert_eq!(back.strategy, saved.strategy);
    }

    /// bug-log `#271` A7 (review R1) — which flush errors let a write go on without the flush:
    /// only a filesystem that cannot flush at all (`Unsupported`, a raw `ENOTSUP` / `EOPNOTSUPP`,
    /// `InvalidInput`). A full disk or quota (`StorageFull`, `QuotaExceeded`), a raw `EIO` and any
    /// other error refuse the write. Two-sided in the error (`#161`).
    #[test]
    fn only_a_flush_the_filesystem_cannot_do_is_best_effort() {
        use std::io::{Error, ErrorKind};
        for kind in [ErrorKind::Unsupported, ErrorKind::InvalidInput] {
            assert!(
                flush_refusal_is_best_effort(&Error::from(kind)),
                "{kind:?}: a flush this filesystem cannot do is best-effort"
            );
        }
        for code in FLUSH_UNSUPPORTED_ERRNO {
            assert!(
                flush_refusal_is_best_effort(&Error::from_raw_os_error(code)),
                "raw errno {code} (ENOTSUP / EOPNOTSUPP) is best-effort"
            );
        }
        for kind in [
            ErrorKind::StorageFull,
            ErrorKind::QuotaExceeded,
            ErrorKind::Other,
        ] {
            assert!(
                !flush_refusal_is_best_effort(&Error::from(kind)),
                "{kind:?}: a flush that reports a refused write refuses the write (bug-log #271 R1)"
            );
        }
        #[cfg(unix)]
        for code in [libc::EIO, libc::ENOSPC, libc::EDQUOT] {
            assert!(
                !flush_refusal_is_best_effort(&Error::from_raw_os_error(code)),
                "raw errno {code} (EIO / ENOSPC / EDQUOT) refuses the write (bug-log #271 R1)"
            );
        }
        #[cfg(target_vendor = "apple")]
        assert_ne!(
            Error::from_raw_os_error(libc::ENOTSUP).kind(),
            ErrorKind::Unsupported,
            "witness: std does not map macOS ENOTSUP to Unsupported, so the raw check accepts it"
        );
    }

    /// bug-log `#271` A8 (review R1) — through `replace_atomically` and the production
    /// `write_then_flush`, with the flush injected: every byte written, then a flush that reports a
    /// full disk (`StorageFull`) refuses the write, leaves the old file byte-identical and no
    /// temporary file. Its twin, the same bytes and a flush the filesystem cannot do
    /// (`Unsupported`), lands the write whole.
    #[test]
    fn a_flush_error_refuses_the_write_unless_the_filesystem_cannot_flush() {
        use std::io::{Error, ErrorKind};
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("cockpit-lab-state.json");
        write_sync(&make_test_state(), &path).expect("the first write lands");
        let old_bytes = std::fs::read(&path).unwrap();
        let new_bytes = encode(&cold_start_defaults()).unwrap().into_bytes();
        assert_ne!(
            old_bytes, new_bytes,
            "precondition: the two sessions differ"
        );
        let full = replace_atomically(&path, &new_bytes, |file, bytes| {
            write_then_flush(file, bytes, |_| Err(Error::from(ErrorKind::StorageFull)))
        });
        assert_eq!(
            full.map_err(|e| e.kind()),
            Err(ErrorKind::StorageFull),
            "a flush that reports a full disk refuses the write (bug-log #271 R1)"
        );
        assert_eq!(
            std::fs::read(&path).unwrap(),
            old_bytes,
            "the old file is byte-identical after a refused flush (bug-log #271 R1)"
        );
        assert_eq!(
            names_in(tmp.path()),
            ["cockpit-lab-state.json"],
            "a refused flush leaves no temporary file (#187)"
        );
        let unsupported = replace_atomically(&path, &new_bytes, |file, bytes| {
            write_then_flush(file, bytes, |_| Err(Error::from(ErrorKind::Unsupported)))
        });
        assert!(
            unsupported.is_ok(),
            "a flush the filesystem cannot do is best-effort: the write lands, got {unsupported:?}"
        );
        assert_eq!(
            std::fs::read(&path).unwrap(),
            new_bytes,
            "and replaces the file whole"
        );
        assert_eq!(
            names_in(tmp.path()),
            ["cockpit-lab-state.json"],
            "and leaves no temporary file"
        );
    }
}
