#![allow(clippy::unwrap_used, clippy::expect_used)]
//! bug-log #185, #280 — an in-memory `Ledger`'s schema must not be able to evaporate.
//!
//! ## The property
//!
//! An in-memory SQLite database exists only while at least one connection to it
//! is open. `Ledger::open(":memory:")` runs the migrations once at construction
//! and never again, so if every connection to the database closes, the database
//! is destroyed and every later query reports
//! `no such table: journal_transactions` — the intermittent CI failure in
//! `crates/ui/tests/cockpit_live_kill_button_writes_audit.rs`
//! (`t906_stitch_kill_confirmed_via_state_update_writes_both_audit_rows`), seen
//! on the Windows leg twice (bug-log #185, then #280).
//!
//! ## The why: W1, W2
//!
//! [`a_pool_that_reaches_zero_connections_loses_the_schema`] (W1) shows that
//! zero is fatal, on a plain sqlx pool reaped to zero.
//!
//! [`a_runtime_drop_takes_every_pooled_connection_despite_a_floor`] (W2) shows
//! that a pool reaches zero despite #185's `min_connections(1)` floor: a
//! connection on its way back to the pool lives inside a task on the runtime
//! that dropped it, and dropping that runtime destroys the task and the
//! connection with it. That is the path `t906` takes (its ledger is built on a
//! throwaway current-thread runtime that is then dropped), and no pool setting
//! can close it. If sqlx ever stops behaving this way, W1 or W2 turns red first
//! and says why the guards below exist.
//!
//! ## The guards: G1, G2, G3
//!
//! Since #280 an in-memory `Ledger` holds one connection to its database outside
//! its pool, for as long as any clone of it lives (the keeper).
//! [`the_in_memory_ledger_keeps_its_data_when_every_pooled_connection_closes`]
//! (G1) and [`the_in_memory_ledger_survives_the_runtime_that_built_it`] (G2)
//! drive the production constructor's pool to zero, by `close()` and by a
//! runtime drop, assert that zero was reached, and read back a sentinel row only
//! that database holds. [`dropping_the_last_in_memory_ledger_frees_its_database`]
//! (G3) is the other end of the keeper's lifetime: the database is gone once the
//! last `Ledger` is.
//!
//! ## The file-backed half: F1
//!
//! [`a_file_backed_ledger_keeps_sqlx_pool_defaults`]: a file-backed ledger's
//! schema is on disk and cannot evaporate, so it keeps sqlx's pool defaults.

use std::time::{Duration, Instant};

use audit::query::{account_list, all_transaction_ids};
use audit::{Ledger, bootstrap};
use sqlx::pool::PoolConnection;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{ConnectOptions, Connection, Sqlite, SqlitePool};
use uuid::Uuid;

/// One row only the database under test holds: reading it back proves the SAME
/// database survived, not merely that some database with the schema exists.
const SENTINEL: &str = "test:sentinel:bug-280";

/// Every wait in this file is bounded (bug-log #258).
const DEADLINE: Duration = Duration::from_secs(10);

fn current_thread_runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("current-thread runtime")
}

/// An in-memory ledger, bootstrapped, plus the [`SENTINEL`] account row.
async fn open_with_sentinel() -> Ledger {
    let ledger = Ledger::in_memory().await.expect("open in-memory ledger");
    bootstrap::chart_of_accounts(&ledger)
        .await
        .expect("bootstrap chart of accounts");
    sqlx::query("INSERT INTO accounts (id, kind, currency) VALUES (?, 'asset', 'USDT')")
        .bind(SENTINEL)
        .execute(ledger.pool())
        .await
        .expect("insert the sentinel row");
    ledger
}

/// Every pooled connection, checked out. Waits (bounded) until each one is back
/// in the idle queue, then drains the queue with `try_acquire`, which pops idle
/// connections only and never opens one (sqlx-core 0.8.6 `pool/mod.rs:366-368`).
///
/// Asserts what it promises (bug-log #187): it holds `size()` connections and
/// none is left idle.
async fn check_out_every_connection(pool: &SqlitePool) -> Vec<PoolConnection<Sqlite>> {
    let deadline = Instant::now() + DEADLINE;
    while pool.num_idle() < usize::try_from(pool.size()).expect("size fits usize") {
        assert!(
            Instant::now() < deadline,
            "the pool's connections did not all come back to its idle queue within \
             {DEADLINE:?}: size {}, idle {}",
            pool.size(),
            pool.num_idle()
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let size = usize::try_from(pool.size()).expect("size fits usize");
    let mut held = Vec::with_capacity(size);
    while let Some(conn) = pool.try_acquire() {
        held.push(conn);
    }
    assert_eq!(
        held.len(),
        size,
        "check_out_every_connection must hold every pooled connection"
    );
    assert_eq!(
        pool.num_idle(),
        0,
        "check_out_every_connection must leave no connection idle"
    );
    held
}

/// Connect a fresh probe to the database `options` names and count its
/// `accounts` table: 1 while the database lives, 0 once it was freed (the probe
/// then creates a new, empty one, which goes again when the probe closes).
async fn accounts_tables(options: &SqliteConnectOptions) -> i64 {
    let mut probe = options.connect().await.expect("connect a probe");
    let (count,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'accounts'",
    )
    .fetch_one(&mut probe)
    .await
    .expect("count the accounts table");
    probe.close().await.expect("close the probe");
    count
}

/// **W1, the why.** A pool allowed to reap to zero loses an in-memory schema.
#[tokio::test]
async fn a_pool_that_reaches_zero_connections_loses_the_schema() {
    let pool = SqlitePoolOptions::new()
        .min_connections(0)
        .idle_timeout(Duration::from_millis(50))
        .connect("sqlite::memory:")
        .await
        .expect("connect");

    sqlx::query("CREATE TABLE journal_transactions (id TEXT PRIMARY KEY)")
        .execute(&pool)
        .await
        .expect("create table");

    for _ in 0..40 {
        tokio::time::sleep(Duration::from_millis(50)).await;
        if pool.size() == 0 {
            break;
        }
    }
    assert_eq!(
        pool.size(),
        0,
        "the idle reaper did not empty the pool, so this test cannot demonstrate \
         the destruction it exists to demonstrate — it would then pass while \
         measuring nothing"
    );

    let after = sqlx::query("SELECT COUNT(*) FROM journal_transactions")
        .fetch_one(&pool)
        .await;
    let err = after
        .err()
        .map(|e| e.to_string())
        .unwrap_or_else(|| "<query unexpectedly succeeded>".to_owned());
    assert!(
        err.contains("no such table"),
        "reaching zero connections must destroy the in-memory database. If this \
         now SUCCEEDS, sqlx no longer ties the database's lifetime to an open \
         connection and the guard below may be relaxed. Got: {err}"
    );
}

/// **W2, the why.** A runtime drop takes every pooled connection that is on its
/// way back to the pool, and #185's floor (`min_connections(1)`, both reapers
/// off) does not stop it.
///
/// Deterministic: every connection is checked out and dropped as the LAST
/// statement of a current-thread `block_on`, so each one's return task is
/// spawned and none runs before `block_on` returns; dropping the runtime then
/// destroys them all. It asserts the pool's accounting only, around one event:
/// `size()` n → 0 across `drop(rt1)`.
#[test]
fn a_runtime_drop_takes_every_pooled_connection_despite_a_floor() {
    let rt1 = current_thread_runtime();
    let (pool, n) = rt1.block_on(async {
        let pool = SqlitePoolOptions::new()
            .min_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
            .connect("sqlite::memory:")
            .await
            .expect("connect");
        sqlx::query("CREATE TABLE journal_transactions (id TEXT PRIMARY KEY)")
            .execute(&pool)
            .await
            .expect("create table");
        let held = check_out_every_connection(&pool).await;
        let n = held.len();
        drop(held);
        (pool, n)
    });

    assert!(n >= 1, "the pool held no connection to put in transit");
    assert_eq!(
        (
            usize::try_from(pool.size()).expect("size fits usize"),
            pool.num_idle()
        ),
        (n, 0),
        "every connection must be in transit (counted, not idle) when block_on returns"
    );
    drop(rt1); // destroys every return task, and the connection inside it
    assert_eq!(
        pool.size(),
        0,
        "bug-log #280: dropping the runtime no longer takes the in-transit \
         connections. sqlx now returns connections without a task, or the floor \
         survives a runtime drop — re-read #280's mechanism before relaxing the \
         keeper in `Ledger::open_in_memory`"
    );
}

/// **G1, the guard.** Every pooled connection of `Ledger::in_memory()` closed,
/// and the data is still there: the keeper holds the database.
///
/// Deterministic: `close()` returns only after the connection's `SQLite` handle
/// is closed. The current-thread flavour is load-bearing: the `min_connections`
/// task the last close spawns cannot run before the `size() == 0` precondition.
#[tokio::test(flavor = "current_thread")]
async fn the_in_memory_ledger_keeps_its_data_when_every_pooled_connection_closes() {
    let ledger = open_with_sentinel().await;
    let held = check_out_every_connection(ledger.pool()).await;
    for conn in held {
        conn.close().await.expect("close");
    }
    assert_eq!(
        ledger.pool().size(),
        0,
        "every pooled connection is closed, so only the keeper can be holding the \
         database; if this fails the test measures nothing (bug-log #187)"
    );

    let accounts = account_list(&ledger).await.expect(
        "account_list after every pooled connection closed (bug-log #280: the \
         in-memory ledger's keeper must hold its database)",
    );
    assert!(
        accounts.iter().any(|id| id == SENTINEL),
        "the sentinel row is gone, so this is not the database the ledger was \
         built on: {accounts:?}"
    );
}

/// **G2, the guard.** `t906`'s topology, made deterministic: the ledger is built
/// on a current-thread runtime whose `block_on` ends with every connection in
/// transit, the runtime is dropped (the pool reaches zero, asserted), and the
/// data is read back from a multi-thread runtime.
///
/// The 100 ms settle lets the destroyed connections finish closing their
/// `SQLite` handles on their own worker threads. With the keeper the database
/// survives either way, so the settle cannot change this guard's verdict; it
/// only makes a keeper-removed build reliably red here. G1 is that build's
/// deterministic red.
#[test]
fn the_in_memory_ledger_survives_the_runtime_that_built_it() {
    let rt1 = current_thread_runtime();
    let (ledger, n) = rt1.block_on(async {
        let ledger = open_with_sentinel().await;
        let held = check_out_every_connection(ledger.pool()).await;
        let n = held.len();
        drop(held);
        (ledger, n)
    });

    assert_eq!(
        (
            usize::try_from(ledger.pool().size()).expect("size fits usize"),
            ledger.pool().num_idle()
        ),
        (n, 0),
        "every connection must be in transit (counted, not idle) when block_on returns"
    );
    drop(rt1); // t906's `drop(bootstrap_rt)`
    assert_eq!(
        ledger.pool().size(),
        0,
        "the runtime drop took every pooled connection; else this test measures \
         nothing (bug-log #187)"
    );
    std::thread::sleep(Duration::from_millis(100)); // the settle, see the doc

    let rt2 = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("multi-thread runtime");
    let accounts = rt2.block_on(account_list(&ledger)).expect(
        "account_list on a second runtime after the first took every pooled \
         connection (bug-log #280: the in-memory ledger's keeper must hold its \
         database)",
    );
    assert!(
        accounts.iter().any(|id| id == SENTINEL),
        "the sentinel row is gone, so this is not the database the ledger was \
         built on: {accounts:?}"
    );
    rt2.block_on(all_transaction_ids(&ledger))
        .expect("all_transaction_ids (t906's failing query)");
}

/// **G3, the guard's other end.** The database lives while any clone of the
/// ledger lives and is freed once the last one drops: the keeper is not leaked.
///
/// Two-sided (bug-log #161) in the probe only: the same probe sees the `accounts`
/// table while a clone lives and stops seeing it after the last `Ledger` drops.
/// The "while a clone lives" half would hold through the pool's idle connection
/// alone, so it validates the probe, not the keeper; that clones share the keeper
/// is pinned structurally, by `ledger::tests` U1's `Arc::ptr_eq`.
#[tokio::test(flavor = "current_thread")]
async fn dropping_the_last_in_memory_ledger_frees_its_database() {
    let ledger = open_with_sentinel().await;
    let clone = ledger.with_run_id(Uuid::new_v4());
    let options: SqliteConnectOptions = (*ledger.pool().connect_options()).clone();
    drop(ledger);

    assert_eq!(
        accounts_tables(&options).await,
        1,
        "the database must live while a clone of the ledger lives"
    );

    drop(clone);
    let deadline = Instant::now() + DEADLINE;
    loop {
        if accounts_tables(&options).await == 0 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the in-memory database outlived the last Ledger by {DEADLINE:?}: its \
             keeper was leaked (bug-log #280)"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

/// **F1, the file-backed half.** A file-backed ledger keeps sqlx's pool
/// defaults: its schema is on disk and cannot evaporate, so pinning connections
/// open there would be a production change made to fix a test-only property.
#[tokio::test]
async fn a_file_backed_ledger_keeps_sqlx_pool_defaults() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("ledger.db");
    let file = Ledger::open(path.to_str().expect("utf-8 path"))
        .await
        .expect("open file-backed ledger");
    let fopts = file.pool().options();
    assert!(
        fopts.get_idle_timeout().is_some() || fopts.get_max_lifetime().is_some(),
        "a FILE-backed ledger must keep sqlx's defaults — its schema is on disk and \
         cannot evaporate, so pinning connections open there would be a production \
         change made to fix a test-only property"
    );
}
