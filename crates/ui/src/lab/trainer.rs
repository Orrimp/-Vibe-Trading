//! Lab training runner — cockpit-training-control T-D-N1.
//!
//! Provides the `spawn_training_run` function that launches `train_tcn` as an
//! OS subprocess and streams its stdout/stderr, then its exit, into a bounded
//! mpsc channel.
//!
//! ## Architecture
//!
//! ```text
//! iced update thread
//!   Message::TrainingPressed
//!     └──> trainer::spawn_training_run(rt_handle, cfg, cancel, tx, activity_sender)
//!              └──> trainer::spawn_training_child(rt, Command::new(train_tcn_path), tx)
//!                       ├──> pump_lines(stdout) → TrainingOutput::Line
//!                       ├──> pump_lines(stderr) → TrainingOutput::Line
//!                       └──> await_training_exit → TrainingOutput::Exited (last, bug-log #263)
//!                                └──> SyncSender<TrainingOutput> → TrainingLogRecipe
//!                                       ├──> Message::TrainingLogLine(line)
//!                                       └──> Message::TrainingExited(status)
//! ```
//!
//! A spawn that fails ends the `Training` activity started before it `Failed` with the spawn
//! error, through `training_activity::end_failed_launch`, before `spawn_training_run` returns
//! the `Err` (bug-log `#283`).
//!
//! The `TrainingHandle` is the run's kill switch (bug-log `#263`): the child lives in the
//! run's waiter task, which awaits it. Dropping the handle wakes the waiter, which kills the
//! child (`start_kill`: SIGKILL on Unix, `TerminateProcess` on Windows), reaps it and posts no
//! exit, satisfying the SIGKILL-immediate cancellation contract (ADR-0034 / Operator-decide
//! Q2; § Changelog).
//!
//! Reuses `RunCancelHandle` / `RunCancelReceiver` from `lab::runner` by import,
//! NOT by copy (ADR-0034 § D3).

use std::path::PathBuf;

use smol_str::SmolStr;

pub use super::runner::{RunCancelHandle, RunCancelReceiver, cancellation_pair};

// cockpit-activity-status-bar v0.1.0 T-D-N9 — import ActivitySender/Handle/Kind
// under the `live` feature gate (activity types live in the `agent` crate).
#[cfg(feature = "live")]
use agent::activity::{ActivityHandle, ActivityKind, ActivitySender};

// bug-log #283: a failed spawn's activity ends in the module that applies the run's outcomes.
#[cfg(feature = "live")]
use crate::lab::training_activity::end_failed_launch;

// ── Log-line type ──────────────────────────────────────────────────────────────

/// A single line from the `train_tcn` subprocess's stdout or stderr.
#[derive(Debug, Clone)]
pub struct TrainingLogLine {
    /// The raw log line text.
    pub text: SmolStr,
    /// Whether this line came from stderr (true) or stdout (false).
    pub is_stderr: bool,
}

/// One item on a training run's output channel (bug-log `#263`): a line from the child's
/// stdout or stderr, or the child's exit, which the run's waiter sends last, after every line.
#[derive(Debug, Clone)]
pub enum TrainingOutput {
    /// A line from the child's stdout or stderr.
    Line(TrainingLogLine),
    /// The child's exit status: the run's last item. Not sent when the handle drops before the
    /// child exits; once the waiter has taken the exit branch, a later drop cannot stop it.
    Exited(std::process::ExitStatus),
}

// ── Training handle ────────────────────────────────────────────────────────────

/// In-flight training subprocess handle: the run's kill switch.
///
/// **Drop = SIGKILL** (ADR-0034 Q2; § Changelog, bug-log `#263`): dropping it wakes the run's
/// waiter, which kills the child (`start_kill`: SIGKILL on Unix, `TerminateProcess` on
/// Windows), reaps it and sends no exit. The child itself lives in the waiter, which awaits it.
pub struct TrainingHandle {
    /// The waiter's kill: sent by `Drop`.
    #[cfg(feature = "live")]
    kill: Option<tokio::sync::oneshot::Sender<()>>,
}

impl std::fmt::Debug for TrainingHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TrainingHandle").finish_non_exhaustive()
    }
}

impl Drop for TrainingHandle {
    fn drop(&mut self) {
        // SIGKILL on Drop (ADR-0034 Q2; bug-log #263): wake the run's waiter. A waiter that
        // has already sent the exit has dropped its receiver, so the send fails, harmlessly.
        #[cfg(feature = "live")]
        if let Some(kill) = self.kill.take() {
            let _ = kill.send(());
        }
    }
}

/// The outcome a training run's exit status ends its `Training` activity with (bug-log
/// `#263`; ADR-0042 § Changelog): `Success` for a zero exit; otherwise `Failed` with the
/// exit code, or with "stopped by a signal" when there is no code (Unix).
#[must_use]
pub fn training_exit_outcome(status: std::process::ExitStatus) -> trading_core::ActivityOutcome {
    use trading_core::ActivityOutcome;
    if status.success() {
        ActivityOutcome::Success
    } else {
        ActivityOutcome::Failed(match status.code() {
            Some(code) => crate::strings::fmt_training_exit_code_reason(code),
            None => crate::strings::TRAINING_EXIT_SIGNAL_REASON.to_owned(),
        })
    }
}

// ── Training config ────────────────────────────────────────────────────────────

/// Configuration for a training run spawned by `spawn_training_run`.
#[derive(Debug, Clone)]
pub struct TrainingConfig {
    /// Path to the `train_tcn` binary. Resolved by D10 three-tier precedence.
    pub binary_path: PathBuf,
    /// Path to the `train_tcn.toml` config file.
    pub config_path: PathBuf,
    /// Output directory for checkpoints.
    pub output_dir: PathBuf,
    /// If true, pass `--dry-run` to skip actual training (useful for smoke tests).
    pub dry_run: bool,
    /// Override the number of epochs (passes `--epochs N`). None = config default.
    pub epochs: Option<u32>,
    /// Scenario label, forwarded as `--scenario` arg.
    pub scenario: Option<SmolStr>,
    /// Optional audit-DB path (`--audit-db <PATH>`).
    pub audit_db: Option<PathBuf>,
}

// ── Path resolution — D10 three-tier precedence ───────────────────────────────

/// Resolve the `train_tcn` binary path using D10 three-tier precedence:
/// 1. `current_exe`-relative: look for `train_tcn` next to the running binary.
/// 2. Workspace-relative: look for `target/debug/train_tcn` in the workspace root.
/// 3. Dev fallback: `"train_tcn"` (relies on PATH / dev build).
///
/// Returns the resolved `PathBuf`. The binary may not exist at the returned
/// path if none of the tiers find it — callers should handle the spawn error.
#[must_use]
pub fn resolve_train_tcn_path() -> PathBuf {
    // Tier 1: next to current exe.
    if let Ok(exe) = std::env::current_exe() {
        let sibling = exe.with_file_name("train_tcn");
        if sibling.exists() {
            return sibling;
        }
        // Windows: try .exe extension.
        let sibling_exe = exe.with_file_name("train_tcn.exe");
        if sibling_exe.exists() {
            return sibling_exe;
        }
    }

    // Tier 2: workspace-relative debug build.
    if let Ok(cwd) = std::env::current_dir() {
        // Walk up to find the workspace root (contains target/debug/train_tcn).
        let mut probe = cwd.as_path();
        loop {
            let candidate = probe.join("target").join("debug").join("train_tcn");
            if candidate.exists() {
                return candidate;
            }
            let candidate_exe = probe.join("target").join("debug").join("train_tcn.exe");
            if candidate_exe.exists() {
                return candidate_exe;
            }
            match probe.parent() {
                Some(p) => probe = p,
                None => break,
            }
        }
    }

    // Tier 3: dev fallback — return "train_tcn" and let PATH resolution handle it.
    PathBuf::from("train_tcn")
}

// ── Default config resolver (R3 — cockpit-training-pressed-wiring T-D-N3) ────

/// Build a `TrainingConfig` from the canonical workspace defaults.
///
/// - `config_path`: resolved by walking up from `current_dir` to find
///   `crates/forecast/train_tcn.toml`. Falls back to the literal path
///   if the walk fails. Emits a `tracing::warn!` on fallback (T-AR-3).
/// - `binary_path`: resolved via `resolve_train_tcn_path()` (D10 three-tier).
/// - `output_dir`: `<workspace>/target/training_checkpoints/<timestamp>`.
///   Isolated by timestamp so successive runs don't clobber each other (R3.3).
/// - `dry_run = false`, `epochs = None`, `scenario = None`, `audit_db = None`
///   per analyst R3.5-R3.6 and R3.4.
#[must_use]
pub fn default_training_config() -> TrainingConfig {
    let config_path = resolve_train_tcn_toml_path();
    let binary_path = resolve_train_tcn_path();
    let output_dir = resolve_output_dir();
    TrainingConfig {
        binary_path,
        config_path,
        output_dir,
        dry_run: false,
        epochs: None,
        scenario: None,
        audit_db: None,
    }
}

/// Resolve the `crates/forecast/train_tcn.toml` config path.
///
/// Walks up from `current_dir` looking for a directory that contains the
/// `crates/forecast/train_tcn.toml` sub-path (same pattern as
/// `resolve_train_tcn_path` tier 2). Falls back to the literal relative
/// path with a `tracing::warn!` if the walk exhausts without finding it.
#[must_use]
pub fn resolve_train_tcn_toml_path() -> std::path::PathBuf {
    const RELATIVE: &str = "crates/forecast/train_tcn.toml";

    if let Ok(cwd) = std::env::current_dir() {
        let mut probe = cwd.as_path();
        loop {
            let candidate = probe.join(RELATIVE);
            if candidate.exists() {
                return candidate;
            }
            match probe.parent() {
                Some(p) => probe = p,
                None => break,
            }
        }
    }

    tracing::warn!(
        path = RELATIVE,
        "resolve_train_tcn_toml_path: workspace walk failed — falling back to literal path"
    );
    std::path::PathBuf::from(RELATIVE)
}

/// Resolve the output directory for a new training run.
///
/// Returns `<workspace-root>/target/training_checkpoints/<timestamp>` where
/// `<workspace-root>` is the first parent of `current_dir` that contains a
/// `target/` directory (same walk as tier 2 of `resolve_train_tcn_path`).
/// Falls back to `target/training_checkpoints/<timestamp>` if the walk fails.
#[must_use]
fn resolve_output_dir() -> std::path::PathBuf {
    use std::time::{SystemTime, UNIX_EPOCH};
    // Timestamp for isolation (run-varying — does NOT affect determinism
    // because this is the live binary, not the backtest harness).
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let dir_name = format!("training_checkpoints/{ts}");

    if let Ok(cwd) = std::env::current_dir() {
        let mut probe = cwd.as_path();
        loop {
            let target = probe.join("target");
            if target.exists() && target.is_dir() {
                return target.join(&dir_name);
            }
            match probe.parent() {
                Some(p) => probe = p,
                None => break,
            }
        }
    }

    std::path::PathBuf::from("target").join(dir_name)
}

// ── Spawn ──────────────────────────────────────────────────────────────────────

/// Spawn `train_tcn` as a subprocess and wire its stdout/stderr into the
/// provided channel.
///
/// Returns `Ok((TrainingHandle, Option<ActivityHandle>))` where the
/// `TrainingHandle` must be stashed in `LabState::training_inflight` (dropping
/// it kills the subprocess — SIGKILL-immediate per Q2) and the
/// `ActivityHandle` goes to `lab::training_activity::TrainingActivity::hold`, which
/// ends it on `TrainingCancelPressed` or `TrainingExited` (bug-log `#263`). The
/// child's lines, then its exit, arrive on `line_tx` ([`spawn_training_child`]).
///
/// Returns `Err(SmolStr)` if the subprocess cannot be spawned (binary missing,
/// permissions error, etc.); the `Training` activity it started has then already ended
/// `Failed` with that error (bug-log `#283`). With no runtime handle it returns `Err` before
/// it starts any activity.
///
/// **cockpit-activity-status-bar T-D-N9:** `activity_sender` is `Some` when
/// the bus is available. When present, a `Training` `ActivityHandle` is started
/// before the subprocess spawn. A spawn that succeeds returns it to the caller; one that
/// fails ends it `Failed` through `lab::training_activity::end_failed_launch` before the
/// `Err` returns (bug-log `#283`: the spawn's `?` used to drop it, and Drop ends `Success`).
/// Label: `"Train <binary> · running"`.
///
/// # Errors
/// Returns `Err` if there is no runtime handle, or if `tokio::process::Command::spawn()`
/// fails.
#[cfg(feature = "live")]
#[allow(clippy::needless_pass_by_value)] // activity_sender ownership is part of the public API contract
pub fn spawn_training_run(
    rt_handle: Option<&tokio::runtime::Handle>,
    cfg: &TrainingConfig,
    _cancel: RunCancelReceiver,
    line_tx: std::sync::mpsc::SyncSender<TrainingOutput>,
    activity_sender: Option<ActivitySender>,
) -> Result<(TrainingHandle, Option<ActivityHandle>), SmolStr> {
    let Some(handle) = rt_handle else {
        return Err(SmolStr::new(
            "no tokio runtime handle — cannot spawn training",
        ));
    };

    // T-D-N9 — cockpit-activity-status-bar Training producer wiring.
    // Start the activity handle BEFORE the subprocess spawn (approach A).
    // Label: "Train <binary-name> · running". A spawn that succeeds returns
    // the handle to the caller (iced side), which hands it to
    // `TrainingActivity::hold`; one that fails ends it at the spawn below
    // (bug-log #283).
    let training_label = format!(
        "Train {} · running",
        cfg.binary_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("train_tcn")
    );
    let activity_handle: Option<ActivityHandle> = activity_sender
        .as_ref()
        .map(|s| s.start(ActivityKind::Training, training_label));

    // Build the argument list.
    let mut args: Vec<std::ffi::OsString> = vec![
        "--config".into(),
        cfg.config_path.as_os_str().to_owned(),
        "--output-dir".into(),
        cfg.output_dir.as_os_str().to_owned(),
    ];
    if cfg.dry_run {
        args.push("--dry-run".into());
    }
    if let Some(epochs) = cfg.epochs {
        args.push("--epochs".into());
        args.push(epochs.to_string().into());
    }
    if let Some(ref scenario) = cfg.scenario {
        args.push("--scenario".into());
        args.push(scenario.as_str().into());
    }
    if let Some(ref audit_db) = cfg.audit_db {
        args.push("--audit-db".into());
        args.push(audit_db.as_os_str().to_owned());
    }

    let mut cmd = tokio::process::Command::new(&cfg.binary_path);
    cmd.args(&args);
    // bug-log #283: a spawn the OS refuses ends the activity started above `Failed` with the
    // spawn error before the `Err` returns. A `?` here dropped the handle, and Drop ends it
    // `Success` (ADR-0042 D1.3). Nothing between the Start and this match can fail.
    match spawn_training_child(handle, &mut cmd, line_tx) {
        Ok(training) => Ok((training, activity_handle)),
        Err(e) => {
            if let Some(failed) = activity_handle {
                end_failed_launch(failed, &e);
            }
            Err(e)
        }
    }
}

/// Spawn `cmd` as a training run's child (bug-log `#263`; ADR-0034 § Changelog): stdout and
/// stderr piped, each pumped line by line into `tx` as [`TrainingOutput::Line`], and the child
/// handed to a waiter task on `rt` that sends [`TrainingOutput::Exited`] as `tx`'s last item.
/// The returned handle is the waiter's kill switch. [`spawn_training_run`] calls this with
/// `train_tcn`'s argv; tests call it with a stub child.
///
/// # Errors
/// Returns `Err("spawn failed: …")` when the OS cannot start `cmd`.
#[cfg(feature = "live")]
pub fn spawn_training_child(
    rt: &tokio::runtime::Handle,
    cmd: &mut tokio::process::Command,
    tx: std::sync::mpsc::SyncSender<TrainingOutput>,
) -> Result<TrainingHandle, SmolStr> {
    cmd.stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let mut child = rt
        .block_on(async { cmd.spawn() })
        .map_err(|e| SmolStr::new(format!("spawn failed: {e}")))?;
    let pumps = [
        child
            .stdout
            .take()
            .map(|out| pump_lines(rt, out, false, tx.clone())),
        child
            .stderr
            .take()
            .map(|err| pump_lines(rt, err, true, tx.clone())),
    ];
    let (kill, killed) = tokio::sync::oneshot::channel();
    rt.spawn(await_training_exit(child, killed, pumps, tx));
    Ok(TrainingHandle { kill: Some(kill) })
}

/// Send each line of `pipe` to `tx` until EOF (the waiter awaits this before the exit).
#[cfg(feature = "live")]
fn pump_lines(
    rt: &tokio::runtime::Handle,
    pipe: impl tokio::io::AsyncRead + Unpin + Send + 'static,
    is_stderr: bool,
    tx: std::sync::mpsc::SyncSender<TrainingOutput>,
) -> tokio::task::JoinHandle<()> {
    use tokio::io::{AsyncBufReadExt, BufReader};
    rt.spawn(async move {
        let mut lines = BufReader::new(pipe).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let text = SmolStr::new(&line);
            let _ = tx.send(TrainingOutput::Line(TrainingLogLine { text, is_stderr }));
        }
    })
}

/// Await a training child (bug-log `#263`). Cancel-safe: `Child::wait` is cancel safe, and
/// whichever comes first decides, the handle's kill (checked first, `biased`) or the exit.
/// No deadline: a training run takes as long as it takes; the kill is the way out.
#[cfg(feature = "live")]
async fn await_training_exit(
    mut child: tokio::process::Child,
    killed: tokio::sync::oneshot::Receiver<()>,
    pumps: [Option<tokio::task::JoinHandle<()>>; 2],
    tx: std::sync::mpsc::SyncSender<TrainingOutput>,
) {
    let exited = tokio::select! {
        biased;
        _ = killed => None,
        waited = child.wait() => Some(waited),
    };
    let Some(waited) = exited else {
        // The handle was dropped (a Cancel, a cleared Lab state, the cockpit closing): SIGKILL,
        // reap, and send nothing (bug-log #187: whoever dropped the handle ended the run).
        let _ = child.start_kill();
        let _ = child.wait().await;
        return;
    };
    // The child exited on its own. Each pump ends at its pipe's EOF, so once both are done
    // every line is in `tx`, and the exit goes after them (bug-log #263).
    for pump in pumps.into_iter().flatten() {
        let _ = pump.await;
    }
    match waited {
        Ok(status) => {
            let _ = tx.send(TrainingOutput::Exited(status));
        }
        Err(e) => {
            tracing::warn!(error = %e, "waiting on the training child failed; no exit is posted");
        }
    }
}

/// Non-live stub: always returns `Err` (training requires the `live` feature).
///
/// # Errors
/// Always returns `Err` — training is not supported in non-live fixture builds.
#[cfg(not(feature = "live"))]
pub fn spawn_training_run(
    _rt_handle: Option<()>,
    _cfg: &TrainingConfig,
    _cancel: RunCancelReceiver,
    _line_tx: std::sync::mpsc::SyncSender<TrainingOutput>,
    _activity_sender: Option<()>,
) -> Result<(TrainingHandle, Option<()>), SmolStr> {
    Err(SmolStr::new(
        "training not supported in non-live fixture builds",
    ))
}

// ── Tests ──────────────────────────────────────────────────────────────────────

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)] // test module: panicking on test-setup failure is appropriate
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};

    /// T-D-N1 — cancel handle drop kills child (rewritten by bug-log `#263`).
    ///
    /// In `live` builds the child lives in the run's waiter and the `TrainingHandle` is its
    /// kill switch: this runs `sleep 60` through [`spawn_training_child`], drops the handle,
    /// and expects the run's channel to disconnect within 5 s with no `Exited`, so the
    /// waiter killed and reaped the child and posted nothing.
    ///
    /// In non-live builds (no `TrainingHandle` child) it kills a `std` child directly and
    /// polls `kill -0` until it is gone (within 500 ms).
    #[test]
    #[cfg(unix)]
    fn cancel_handle_drop_kills_child() {
        let rt = tokio::runtime::Runtime::new().unwrap();

        #[cfg(feature = "live")]
        {
            // bug-log #263: the child lives in the run's waiter; the handle is its kill switch.
            let (tx, rx) = std::sync::mpsc::sync_channel::<TrainingOutput>(16);
            let mut cmd = tokio::process::Command::new("sleep");
            cmd.arg("60");
            let handle = spawn_training_child(rt.handle(), &mut cmd, tx)
                .expect("sleep must be available on Unix test hosts");
            drop(handle);
            // `sleep 60` writes nothing and holds both pipes until it dies, so the channel
            // disconnects only once the waiter has killed it; and the waiter sends no exit.
            match rx.recv_timeout(std::time::Duration::from_secs(5)) {
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {}
                other => panic!(
                    "dropping the handle must kill the child and post nothing; got {other:?}"
                ),
            }
        }

        #[cfg(not(feature = "live"))]
        {
            // Use std::process::Command for the non-live path — it has a
            // straightforward kill() method without needing a tokio runtime.
            let mut child = std::process::Command::new("sleep")
                .arg("60")
                .spawn()
                .expect("sleep must be available on Unix test hosts");
            let pid = child.id();
            // Kill the process directly (mirrors Drop impl in live build).
            child.kill().expect("kill must succeed");
            child.wait().ok(); // Reap the zombie.
            assert_exited_within(pid, std::time::Duration::from_millis(500));
        }
    }

    /// Poll `kill -0 <pid>` until the process is gone or the deadline passes.
    #[cfg(all(unix, not(feature = "live")))]
    fn assert_exited_within(pid: u32, timeout: std::time::Duration) {
        let deadline = std::time::Instant::now() + timeout;
        let mut exited = false;
        while std::time::Instant::now() < deadline {
            let probe = std::process::Command::new("kill")
                .args(["-0", &pid.to_string()])
                .output();
            match probe {
                Ok(out) if !out.status.success() => {
                    exited = true;
                    break;
                }
                Err(_) => {
                    exited = true;
                    break;
                }
                _ => {}
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(
            exited,
            "process {pid} should have exited within {timeout:?} after kill"
        );
    }

    /// T-D-N1 — stdout lines pipe to channel.
    ///
    /// Spawns `sh -c 'echo line1; echo line2'` using `std::process::Command`
    /// and reads its stdout through a `BufReader` into a channel, asserting
    /// both lines surface. This tests the pipe-to-channel wiring pattern
    /// without requiring the tokio `live` feature.
    #[test]
    fn stdout_lines_pipe_to_channel() {
        let (tx, rx) = std::sync::mpsc::sync_channel::<TrainingLogLine>(256);

        let mut child = std::process::Command::new("sh")
            .args(["-c", "echo line1; echo line2"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("sh must be available");

        // Drain stdout in the current thread.
        if let Some(stdout) = child.stdout.take() {
            let reader = BufReader::new(stdout);
            for l in reader.lines().map_while(Result::ok) {
                let _ = tx.send(TrainingLogLine {
                    text: SmolStr::new(&l),
                    is_stderr: false,
                });
            }
        }

        child.wait().expect("wait must succeed");

        let mut lines: Vec<String> = Vec::new();
        while let Ok(l) = rx.try_recv() {
            lines.push(l.text.to_string());
        }

        assert!(
            lines.contains(&"line1".to_string()),
            "line1 must be in channel; got: {lines:?}"
        );
        assert!(
            lines.contains(&"line2".to_string()),
            "line2 must be in channel; got: {lines:?}"
        );
    }

    /// T-D-N1 — binary missing returns Err synchronously (no panic, no subprocess).
    ///
    /// Passes a nonsense binary path and asserts it returns `Err(_)`.
    #[test]
    fn binary_missing_returns_err_sync() {
        let cfg = TrainingConfig {
            binary_path: PathBuf::from("/nonexistent/path/to/train_tcn_xyzzy"),
            config_path: PathBuf::from("crates/forecast/train_tcn.toml"),
            output_dir: PathBuf::from("/tmp"),
            dry_run: false,
            epochs: None,
            scenario: None,
            audit_db: None,
        };

        let (_cancel_handle, cancel_rx) = cancellation_pair();
        let (line_tx, _line_rx) = std::sync::mpsc::sync_channel::<TrainingOutput>(256);

        #[cfg(feature = "live")]
        {
            let rt = tokio::runtime::Runtime::new().unwrap();
            // cockpit-activity-status-bar T-D-N9: pass None for activity_sender.
            let result = spawn_training_run(Some(rt.handle()), &cfg, cancel_rx, line_tx, None);
            assert!(
                result.is_err(),
                "spawn with missing binary must return Err, not Ok"
            );
        }

        #[cfg(not(feature = "live"))]
        {
            // cockpit-activity-status-bar T-D-N9: pass None for activity_sender.
            let result = spawn_training_run(None, &cfg, cancel_rx, line_tx, None);
            assert!(
                result.is_err(),
                "non-live build must return Err for training"
            );
        }
    }

    /// T-D-N3 — `default_training_config` resolves `crates/forecast/train_tcn.toml`.
    ///
    /// Asserts that `resolve_train_tcn_toml_path()` returns a path that exists on
    /// disk and ends with `crates/forecast/train_tcn.toml`.  This test pins the
    /// workspace-relative config path so CI catches a moved file immediately.
    #[test]
    fn default_training_config_resolves_train_tcn_toml() {
        let path = resolve_train_tcn_toml_path();
        assert!(
            path.exists(),
            "resolve_train_tcn_toml_path must return a path that exists on disk; got: {}",
            path.display()
        );
        let path_str = path.to_string_lossy();
        assert!(
            path_str.ends_with("crates/forecast/train_tcn.toml"),
            "resolved path must end with crates/forecast/train_tcn.toml; got: {path_str}"
        );
    }

    /// T-D-N3 — `default_training_config` produces a valid `TrainingConfig`.
    ///
    /// Asserts the defaults match the R3 requirements: `dry_run=false`, epochs=None,
    /// scenario=None, `audit_db=None`.
    #[test]
    fn default_training_config_has_correct_defaults() {
        let cfg = default_training_config();
        assert!(!cfg.dry_run, "dry_run must be false (R3.5)");
        assert!(cfg.epochs.is_none(), "epochs must be None (R3.6)");
        assert!(cfg.scenario.is_none(), "scenario must be None (R3.6)");
        assert!(cfg.audit_db.is_none(), "audit_db must be None (R3.4)");
        let output_str = cfg.output_dir.to_string_lossy();
        assert!(
            output_str.contains("training_checkpoints"),
            "output_dir must contain 'training_checkpoints' (R3.3); got: {output_str}"
        );
    }

    // ── bug-log #263: the exit's outcome (U1, U2) and its order (U4) ─────────────────────

    /// An `ExitStatus` whose `code()` is `Some(code)`: a wait status on Unix, an exit code on
    /// Windows (`ExitStatusExt::from_raw` per platform).
    fn exit_with(code: u8) -> std::process::ExitStatus {
        #[cfg(unix)]
        {
            use std::os::unix::process::ExitStatusExt as _;
            std::process::ExitStatus::from_raw(i32::from(code) << 8)
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::ExitStatusExt as _;
            std::process::ExitStatus::from_raw(u32::from(code))
        }
    }

    /// Assert every clause at once, each named `[ok]` or `[RED]`.
    fn assert_clauses(what: &str, clauses: &[(bool, String)]) {
        let report: Vec<String> = clauses
            .iter()
            .map(|(ok, text)| format!("[{}] {text}", if *ok { "ok" } else { "RED" }))
            .collect();
        assert!(
            clauses.iter().all(|(ok, _)| *ok),
            "{what}:\n  {}",
            report.join("\n  ")
        );
    }

    /// U1 (bug-log `#263`) — a zero exit ends the `Training` activity `Success`; a non-zero
    /// exit ends it `Failed` with its code (`training_exit_outcome`, the one mapping).
    #[test]
    fn training_exit_outcome_ends_a_zero_exit_success_and_a_non_zero_exit_failed_with_its_code() {
        use trading_core::ActivityOutcome;
        for n in [0u8, 1, 101] {
            assert_eq!(
                exit_with(n).code(),
                Some(i32::from(n)),
                "HARNESS: exit_with({n}) must carry the code {n}"
            );
        }
        let zero = training_exit_outcome(exit_with(0));
        let one = training_exit_outcome(exit_with(1));
        let libtest = training_exit_outcome(exit_with(101));
        assert_clauses(
            "U1 (bug-log #263): the Training activity ends by the exit status",
            &[
                (
                    matches!(zero, ActivityOutcome::Success),
                    format!("exit 0 -> {zero:?}, want Success"),
                ),
                (
                    matches!(&one, ActivityOutcome::Failed(r) if r == "train_tcn exited with code 1"),
                    format!("exit 1 -> {one:?}, want Failed(\"train_tcn exited with code 1\")"),
                ),
                (
                    matches!(&libtest, ActivityOutcome::Failed(r) if r == "train_tcn exited with code 101"),
                    format!(
                        "exit 101 -> {libtest:?}, want Failed(\"train_tcn exited with code 101\")"
                    ),
                ),
            ],
        );
    }

    /// U2 (bug-log `#263`) — a status with no exit code (a signal, Unix) ends it `Failed`
    /// with "stopped by a signal".
    #[test]
    #[cfg(unix)]
    fn training_exit_outcome_names_a_stop_by_a_signal() {
        use std::os::unix::process::ExitStatusExt as _;
        use trading_core::ActivityOutcome;
        let killed = std::process::ExitStatus::from_raw(9);
        assert_eq!(
            killed.code(),
            None,
            "HARNESS: a wait status of signal 9 carries no exit code"
        );
        let outcome = training_exit_outcome(killed);
        assert!(
            matches!(&outcome, ActivityOutcome::Failed(r) if r == "train_tcn was stopped by a signal"),
            "U2 (bug-log #263): a signal stop must end Failed(\"train_tcn was stopped by a signal\"); \
             got {outcome:?}"
        );
    }

    /// A tokio `Command` for a child that exits 0 at once, writing nothing: `true` on Unix,
    /// `cmd /C exit 0` on Windows.
    #[cfg(feature = "live")]
    fn exited_child() -> tokio::process::Command {
        #[cfg(unix)]
        let mut cmd = tokio::process::Command::new("true");
        #[cfg(windows)]
        let mut cmd = {
            let mut c = tokio::process::Command::new("cmd");
            c.args(["/C", "exit 0"]);
            c
        };
        cmd.stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        cmd
    }

    /// U4 (bug-log `#263`, the deterministic pin of the order) — the run's waiter posts the
    /// exit only after every pump has ended, so a failed run's last stderr lines reach the
    /// log before the exit clears the binary's log channel.
    ///
    /// The child is reaped before the waiter starts (`HARNESS:` exit 0), so the waiter's
    /// `child.wait()` is ready at its first poll; the kill sender is held, so the kill is
    /// never ready. One pump is a task gated on a oneshot: while the gate is held nothing
    /// arrives (1 s), and once it is released the items are the pump's line, then the exit,
    /// then the channel's end, each read within 5 s.
    #[cfg(feature = "live")]
    #[test]
    fn the_waiter_posts_the_exit_only_after_every_pump_has_ended() {
        use std::sync::mpsc::RecvTimeoutError;
        let rt = tokio::runtime::Runtime::new().unwrap();
        let mut child = rt
            .block_on(async { exited_child().spawn() })
            .expect("HARNESS: spawn the child that exits 0");
        let reaped = rt.block_on(child.wait());
        assert!(
            matches!(&reaped, Ok(s) if s.success()),
            "HARNESS: the child exited 0 and was reaped before the waiter starts; got {reaped:?}"
        );
        let (_kill, killed) = tokio::sync::oneshot::channel::<()>();
        let (tx, rx) = std::sync::mpsc::sync_channel::<TrainingOutput>(16);
        let (gate, gated) = tokio::sync::oneshot::channel::<()>();
        let pump_tx = tx.clone();
        let pump = rt.spawn(async move {
            let _ = gated.await;
            let _ = pump_tx.send(TrainingOutput::Line(TrainingLogLine {
                text: SmolStr::new("last words"),
                is_stderr: true,
            }));
        });
        rt.spawn(await_training_exit(child, killed, [Some(pump), None], tx));

        let held = rx.recv_timeout(std::time::Duration::from_secs(1));
        let held_ok = matches!(held, Err(RecvTimeoutError::Timeout));
        let _ = gate.send(());
        let first = rx.recv_timeout(std::time::Duration::from_secs(5));
        let second = rx.recv_timeout(std::time::Duration::from_secs(5));
        let third = rx.recv_timeout(std::time::Duration::from_secs(5));
        assert_clauses(
            "U4 (bug-log #263): the exit goes after every pumped line",
            &[
                (
                    held_ok,
                    format!("while the pump is gated nothing arrives (1 s): {held:?}"),
                ),
                (
                    matches!(&first, Ok(TrainingOutput::Line(l)) if l.text == "last words"),
                    format!("first item is the pump's line: {first:?}"),
                ),
                (
                    matches!(&second, Ok(TrainingOutput::Exited(s)) if s.success()),
                    format!("second item is the exit, a success: {second:?}"),
                ),
                (
                    matches!(third, Err(RecvTimeoutError::Disconnected)),
                    format!("then the channel ends: {third:?}"),
                ),
            ],
        );
    }
}
