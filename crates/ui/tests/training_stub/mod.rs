//! The stub training child (bug-log `#263`): this test binary, re-run as its own `#[ignore]`d
//! child test, exits with a code its parent chooses, or holds until its stdin closes.
//!
//! NOT a cargo target: cargo auto-discovers `tests/*.rs` and `tests/*/main.rs` only, so this
//! `mod.rs` is compiled into each test binary that includes it with
//! `#[path = "training_stub/mod.rs"] mod training_stub;` (precedent:
//! `tests/yahoo_arm_support/mod.rs`). The module name is load-bearing: it is the first
//! segment of [`STUB_CHILD`], the test path the child runs. Included by
//! `activity_tape_training_run.rs` and `training_exit_render.rs`.
//!
//! **Why a re-run of the test binary.** `spawn_training_run`'s argv always starts with
//! `--config`, which libtest rejects with exit 101 (`stub_child_is_rejected_by_libtest`), so
//! no other exit code is reachable through it. The parent calls the PRODUCTION
//! `spawn_training_child` with a `Command` of its own: this binary with the argv
//! `[STUB_CHILD, "--exact", "--ignored", "--nocapture", "--test-threads", "1"]` and
//! [`STUB_MODE_ENV`] set (precedent: `bidi_paragraph_separators.rs`'s and
//! `session_log_replays_66_a4.rs`'s `#[ignore]`d children). No shell, no `sleep`, no PATH
//! tool, so it runs the same on CI's Windows leg.
//!
//! **Modes.** `"hold"` reads its stdin to EOF, then exits 0: it exits once its parent closes
//! the pipe [`spawn_stub`] gives it, or when it is killed. If the parent dies, the OS closes
//! the pipe and the child exits, so nothing is orphaned. Any other mode is the exit code.
//!
//! **Clocks.** This module calls no clock (a `NAMED_FILES` entry of
//! `scripts/check_no_clocks_in_ui_tests.sh`): every wait is a `recv_timeout` with
//! [`STUB_DEADLINE`].
//!
//! **No child outlives a test.** A held `TrainingHandle` is dropped on unwind, so the run's
//! waiter kills the child; a held stdin is dropped too, so a `"hold"` child exits; and the
//! runtime's drop kills a parked child (`kill_on_drop`).

#![allow(dead_code)]

use std::io::{Read as _, Write as _};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use futures::StreamExt as _;
use ui::lab::trainer::{TrainingHandle, TrainingOutput, spawn_training_child};
use ui::state::Message;

/// The child's test path (this module's name, then the test's).
pub const STUB_CHILD: &str = "training_stub::training_stub_child";
/// The environment variable that carries the child's mode; set only in a child.
pub const STUB_MODE_ENV: &str = "UI_TRAINING_STUB_MODE";
/// What the child prints on stdout and on stderr before it exits or holds.
pub const STUB_MARKER: &str = "training-stub: started";
/// The label the tests give the `Training` activity they start themselves.
pub const STUB_LABEL: &str = "Train stub · running";
/// Every wait on a stub run: a channel that stays open this long is a subject failure.
pub const STUB_DEADLINE: Duration = Duration::from_secs(30);

/// The stub child. It returns at once unless [`STUB_MODE_ENV`] is set, so an in-process
/// `cargo test -- --ignored` does nothing. The marker's leading newline matters: under
/// `--nocapture` libtest has already printed `test <name> ... ` without one
/// (`bidi_paragraph_separators.rs`'s `leave_child`).
#[test]
#[ignore = "the stub training child; its parent sets UI_TRAINING_STUB_MODE (bug-log #263)"]
fn training_stub_child() {
    let Some(mode) = std::env::var_os(STUB_MODE_ENV) else {
        return;
    };
    let mode = mode.to_string_lossy().into_owned();
    println!("\n{STUB_MARKER}");
    eprintln!("{STUB_MARKER}");
    let _ = std::io::stdout().flush();
    if mode == "hold" {
        let _ = std::io::stdin().read_to_end(&mut Vec::new());
        std::process::exit(0);
    }
    let code: i32 = mode
        .parse()
        .expect("the stub's mode is \"hold\" or an exit code");
    std::process::exit(code);
}

/// A stub run: the production kill switch, the run's output channel, and the write end of
/// the child's stdin (dropping it lets a `"hold"` child exit).
pub struct StubRun {
    pub handle: TrainingHandle,
    pub rx: Receiver<TrainingOutput>,
    pub stdin: std::io::PipeWriter,
}

/// Spawn the stub child in `mode` through the PRODUCTION `spawn_training_child`.
pub fn spawn_stub(rt: &tokio::runtime::Runtime, mode: &str) -> StubRun {
    assert!(
        std::env::var_os(STUB_MODE_ENV).is_none(),
        "HARNESS: {STUB_MODE_ENV} is set in this process, so it is a stub child, and a stub \
         child must never spawn another (the recursion guard)"
    );
    let (reader, writer) = std::io::pipe().expect("HARNESS: create the stub's stdin pipe");
    let (tx, rx) = std::sync::mpsc::sync_channel::<TrainingOutput>(256);
    let exe = std::env::current_exe().expect("HARNESS: the test binary's own path");
    let mut cmd = tokio::process::Command::new(exe);
    cmd.args([
        STUB_CHILD,
        "--exact",
        "--ignored",
        "--nocapture",
        "--test-threads",
        "1",
    ])
    .env(STUB_MODE_ENV, mode)
    .stdin(reader);
    let handle =
        spawn_training_child(rt.handle(), &mut cmd, tx).expect("HARNESS: spawn the stub child");
    StubRun {
        handle,
        rx,
        stdin: writer,
    }
}

/// Every item of a run's channel, read until it closes. A channel still open after
/// [`STUB_DEADLINE`] is a subject failure: the child was neither killed nor exited.
pub fn drain_items(rx: &Receiver<TrainingOutput>) -> Vec<TrainingOutput> {
    let mut items = Vec::new();
    loop {
        match rx.recv_timeout(STUB_DEADLINE) {
            Ok(item) => items.push(item),
            Err(RecvTimeoutError::Disconnected) => return items,
            Err(RecvTimeoutError::Timeout) => panic!(
                "the run's channel did not close within {STUB_DEADLINE:?}: its child was \
                 neither killed nor exited; items so far {items:?}"
            ),
        }
    }
}

/// Every message the PRODUCTION `ui::lab::training_log::stream_impl` relays for a run's
/// channel, polled on a thread with no tokio context (bug-log `#196`'s topology), read until
/// the stream ends. A stream still open after [`STUB_DEADLINE`] is a subject failure.
pub fn drain_messages(rx: Receiver<TrainingOutput>) -> Vec<Message> {
    let (out_tx, out_rx) = std::sync::mpsc::channel::<Message>();
    std::thread::Builder::new()
        .name("training-stub-relay".into())
        .spawn(move || {
            let mut stream = ui::lab::training_log::stream_impl(Some(rx));
            while let Some(msg) = futures::executor::block_on(stream.next()) {
                if out_tx.send(msg).is_err() {
                    break;
                }
            }
        })
        .expect("HARNESS: spawn the relay's polling thread");
    let mut msgs = Vec::new();
    loop {
        match out_rx.recv_timeout(STUB_DEADLINE) {
            Ok(msg) => msgs.push(msg),
            Err(RecvTimeoutError::Disconnected) => return msgs,
            Err(RecvTimeoutError::Timeout) => panic!(
                "the run's relayed stream did not end within {STUB_DEADLINE:?}: its child was \
                 neither killed nor exited; messages so far {msgs:?}"
            ),
        }
    }
}

/// An `ExitStatus` whose `code()` is `Some(code)`: a wait status on Unix, an exit code on
/// Windows (`ExitStatusExt::from_raw` per platform).
pub fn exit_with(code: u8) -> std::process::ExitStatus {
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
