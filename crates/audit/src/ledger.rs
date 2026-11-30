//! `Ledger` — async SQLite-backed double-entry ledger handle.
use std::sync::Arc;

use sqlx::ConnectOptions as _;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use tracing::instrument;
use trading_core::LedgerError;

use tokio::sync::broadcast;
use uuid::Uuid;

use crate::tick::{AuditEvent, AuditTick};

/// Internal tick-bus state pre-seeded at session start (Q5).
/// Cheap to clone — sender is `Arc`-backed; context is two `u32`s + a `Uuid`.
#[derive(Clone)]
pub(crate) struct TickBus {
    pub(crate) sender: broadcast::Sender<AuditTick<AuditEvent>>,
    pub(crate) run_id: Uuid,
    pub(crate) agent_pid: u32,
}

/// The double-entry ledger handle.
/// Backed by `SQLite` via `sqlx`.
#[derive(Clone)]
pub struct Ledger {
    pub(crate) pool: sqlx::SqlitePool,
    /// Pre-seeded tick context. `None` means tee dormant (R2.1 / Q3).
    /// Default `Ledger::open(...)` leaves this `None` so the default boot
    /// path is bit-identical to pre-feature behaviour (H2 anchor preservation).
    pub(crate) tick_bus: Option<TickBus>,
    /// bug-log #280 — `Some` for a `:memory:` ledger only: one connection to its
    /// database, opened before the pool from the same parsed options, never
    /// queried and never pooled, shared by every clone. An in-memory `SQLite`
    /// database exists while ANY connection to it is open, and the pool cannot
    /// promise one: a connection on its way back to the pool lives in a task on
    /// the runtime that dropped it and dies with that runtime (sqlx-core 0.8.6
    /// `pool/connection.rs:198-211`), and `close()` can empty the pool too (and
    /// sqlx's reaper, if #185's settings below are ever dropped; bug-log #185). This
    /// one goes only when the last clone drops, and
    /// dropping it needs no runtime (`SqliteConnection` has no spawning `Drop`).
    /// Never read: holding it is its whole job.
    #[allow(dead_code)]
    memory_db_keeper: Option<Arc<sqlx::SqliteConnection>>,
}

// bug-log #280 — callers share `Arc<Ledger>` across runtimes and threads; the
// keeper must keep `Ledger` Clone + Send + Sync. Checked at the type, not in
// thirty downstream crates.
const _: () = {
    const fn assert_shareable<T: Clone + Send + Sync + 'static>() {}
    assert_shareable::<Ledger>();
};

impl Ledger {
    /// Open (or create) the ledger database at `db_path` and run migrations.
    ///
    /// Default branch — `tick_bus = None`, tee dormant (R2.1).
    ///
    /// # Errors
    ///
    /// Returns [`LedgerError::Database`] if the file cannot be opened or
    /// migrations fail.
    #[instrument(name = "ledger.open", skip_all, fields(db_path))]
    pub async fn open(db_path: &str) -> Result<Self, LedgerError> {
        if db_path == ":memory:" {
            return Self::open_in_memory().await;
        }
        // A file-backed ledger keeps sqlx's pool defaults and holds no keeper: its
        // schema is on disk and cannot evaporate, and pinning or holding production
        // connections would be a production change made for a test-only property.
        let pool = sqlx::SqlitePool::connect(&format!("sqlite://{db_path}?mode=rwc"))
            .await
            .map_err(|e| LedgerError::Database(e.to_string()))?;
        run_migrations(&pool).await?;
        Ok(Self {
            pool,
            tick_bus: None,
            memory_db_keeper: None,
        })
    }

    /// The `:memory:` branch of [`Ledger::open`] (bug-log #185, #280).
    async fn open_in_memory() -> Result<Self, LedgerError> {
        // ONE parse is ONE database: sqlx-sqlite 0.8.6 names every parse of
        // `sqlite::memory:` `file:sqlx-in-memory-<n>` with a fresh `n` and a shared
        // cache (`options/parse.rs:20-24`), so the keeper and every pooled
        // connection must come from this one value.
        let options: SqliteConnectOptions = "sqlite::memory:"
            .parse()
            .map_err(|e: sqlx::Error| LedgerError::Database(e.to_string()))?;
        // The keeper first: the database is created by it and lives at least as long.
        let keeper = options
            .connect()
            .await
            .map_err(|e| LedgerError::Database(e.to_string()))?;
        // #185's floor and disabled reapers stay. Since #280 they are not what keeps
        // the schema (the keeper is; probe P280-5); they only spare the pool
        // needless reconnects.
        let pool = SqlitePoolOptions::new()
            .min_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
            .connect_with(options)
            .await
            .map_err(|e| LedgerError::Database(e.to_string()))?;
        run_migrations(&pool).await?;
        Ok(Self {
            pool,
            tick_bus: None,
            memory_db_keeper: Some(Arc::new(keeper)),
        })
    }

    /// In-memory ledger for tests.
    ///
    /// # Errors
    ///
    /// Returns [`LedgerError::Database`] on connection failure.
    pub async fn in_memory() -> Result<Self, LedgerError> {
        Self::open(":memory:").await
    }

    /// Open (or create) the ledger at `db_path` **and** wire a
    /// `tokio::sync::broadcast` tick bus with the given capacity (R2.2 / Q3 /
    /// Q5). Returns `(Ledger, Sender)` so callers can `.subscribe()` once per
    /// consumer.
    ///
    /// `run_id` defaults to `Uuid::nil()` — call `.with_run_id(uuid)` to stamp
    /// a per-session uuid before handing the ledger to any writer (K4).
    ///
    /// # Errors
    ///
    /// Returns [`LedgerError::Database`] if the underlying `open` fails.
    pub async fn open_with_tick_bus(
        db_path: &str,
        capacity: usize,
    ) -> Result<(Self, broadcast::Sender<AuditTick<AuditEvent>>), LedgerError> {
        let mut ledger = Self::open(db_path).await?;
        let (sender, _) = broadcast::channel(capacity);
        ledger.tick_bus = Some(TickBus {
            sender: sender.clone(),
            run_id: Uuid::nil(), // operator overrides via .with_run_id()
            agent_pid: std::process::id(), // one syscall, session-lifetime (Q5)
        });
        Ok((ledger, sender))
    }

    /// Return a fresh `Ledger` clone with a new `run_id` stamped on its tick
    /// context. The `SQLite` pool and broadcast sender are shared (cheap `Arc`
    /// clone); only `run_id` is updated. Concurrent backtests get distinct
    /// `run_id`s without contending on the same handle (K4 mitigation).
    #[must_use]
    pub fn with_run_id(&self, run_id: Uuid) -> Self {
        let mut next = self.clone();
        if let Some(bus) = next.tick_bus.as_mut() {
            bus.run_id = run_id;
        }
        next
    }

    /// Test helper — override the pre-seeded `agent_pid` for deterministic
    /// assertions in tick tests.
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub fn with_pid(&self, pid: u32) -> Self {
        let mut next = self.clone();
        if let Some(bus) = next.tick_bus.as_mut() {
            bus.agent_pid = pid;
        }
        next
    }

    /// Expose the underlying connection pool (needed for raw SQL in tests /
    /// admin tooling).
    #[must_use]
    pub fn pool(&self) -> &sqlx::SqlitePool {
        &self.pool
    }
}

/// Run every migration under `./migrations` (embedded at compile time).
async fn run_migrations(pool: &sqlx::SqlitePool) -> Result<(), LedgerError> {
    sqlx::migrate!("./migrations")
        .run(pool)
        .await
        .map_err(|e| LedgerError::Database(e.to_string()))
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use std::sync::Arc;

    use uuid::Uuid;

    use super::Ledger;

    /// U1 (bug-log #280) — structural, two-sided in the one dimension that
    /// matters (bug-log #161): every `:memory:` constructor holds a keeper, its
    /// clones share the SAME one, and a file-backed ledger holds none. The
    /// behavioural pins in `tests/in_memory_schema_outlives_the_pool.rs` cannot
    /// see the file side: with or without a keeper, a file survives zero.
    #[tokio::test]
    async fn only_an_in_memory_ledger_holds_a_keeper_and_its_clones_share_it() {
        let mem = Ledger::in_memory().await.expect("open in-memory ledger");
        let keeper = mem
            .memory_db_keeper
            .as_ref()
            .expect("Ledger::in_memory() must hold a keeper (bug-log #280)");
        let clone = mem.with_run_id(Uuid::new_v4());
        let clone_keeper = clone
            .memory_db_keeper
            .as_ref()
            .expect("a clone of an in-memory ledger must carry its keeper");
        assert!(
            Arc::ptr_eq(keeper, clone_keeper),
            "every clone must share the ONE keeper, so the database lives until the \
             last clone drops"
        );

        let (bus, _sender) = Ledger::open_with_tick_bus(":memory:", 4)
            .await
            .expect("open in-memory ledger with a tick bus");
        assert!(
            bus.memory_db_keeper.is_some(),
            "open_with_tick_bus(\":memory:\") must hold a keeper (bug-log #280)"
        );

        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("ledger.db");
        let file = Ledger::open(path.to_str().expect("utf-8 path"))
            .await
            .expect("open file-backed ledger");
        assert!(
            file.memory_db_keeper.is_none(),
            "a FILE-backed ledger must hold no keeper: its schema is on disk, and \
             holding a production connection open would be a production change made \
             for a test-only property"
        );
    }
}
