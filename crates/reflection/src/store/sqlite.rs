//! `SqliteReflectionStore` — default impl backed by sqlx + sqlite.
//!
//! - A file opens with `journal_mode=WAL`, `synchronous=NORMAL`.
//! - `:memory:` (tests only) opens one shared-cache in-memory database per
//!   store, held open by a connection outside the pool for the store's whole
//!   life (bug-log #281).
//! - Runs the single migration `001_lesson_cards.sql`.
//! - `top_k` does a deterministic linear scan in-process (R7.2 sized
//!   for the v1 ≤500-card budget).

use std::cmp::Ordering;
use std::path::Path;
use std::time::Duration;

use async_trait::async_trait;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::ConnectOptions;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use trading_core::{Money, PairKey, StrategyId, Symbol, Timestamp, Usdt};

use crate::embedding::{EMBEDDING_DIM, cosine, embed};
use crate::outcome::OutcomeClass;
use crate::regime::RegimeTag;
use crate::store::{ReflectionStore, ReflectionStoreError};
use crate::types::{LessonCard, RetrievalQuery, SymbolOrPair};

/// Default sqlite store.
pub struct SqliteReflectionStore {
    pool: sqlx::SqlitePool,
    /// bug-log #281 — `Some` for a `:memory:` store only: one connection to its
    /// database, opened before the pool from the same parsed options, never
    /// queried and never pooled. An in-memory `SQLite` database exists while ANY
    /// connection to it is open, and the pool cannot promise one: a connection on
    /// its way back to the pool lives in a task on the runtime that dropped it and
    /// dies with that runtime (sqlx-core 0.8.6 `pool/connection.rs:199-211`,
    /// bug-log #280), and a closed pooled connection, the idle reaper and the
    /// lifetime cap can each empty the pool too. This one goes with the store, and
    /// dropping it needs no runtime (`SqliteConnection` has no spawning `Drop`). No
    /// `Arc`: the store is not `Clone`; callers share it as
    /// `Arc<SqliteReflectionStore>` or `Arc<dyn ReflectionStore>`. Never read:
    /// holding it is its whole job.
    #[allow(dead_code)]
    memory_db_keeper: Option<sqlx::SqliteConnection>,
}

impl SqliteReflectionStore {
    /// Open (or create) the reflection store at `path` and run the
    /// embedded migrations.  WAL mode for safe concurrent
    /// reader / writer access. `:memory:` opens an in-memory store for
    /// tests (see [`Self::in_memory`]).
    ///
    /// # Errors
    ///
    /// Returns [`ReflectionStoreError::Database`] on connection or
    /// migration failure.
    pub async fn open(path: &Path) -> Result<Self, ReflectionStoreError> {
        let path_str = path.to_string_lossy().into_owned();
        if path_str == ":memory:" {
            return Self::open_in_memory().await;
        }
        // A file-backed store holds no keeper and keeps its pool as before #281:
        // its cards are on disk and cannot evaporate with a connection.
        let opts = SqliteConnectOptions::new()
            .filename(&path_str)
            .create_if_missing(true)
            .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal)
            .synchronous(sqlx::sqlite::SqliteSynchronous::Normal)
            .disable_statement_logging();
        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .acquire_timeout(Duration::from_secs(10))
            .connect_with(opts)
            .await
            .map_err(|e| ReflectionStoreError::Database(e.to_string()))?;
        run_migrations(&pool).await?;
        Ok(Self {
            pool,
            memory_db_keeper: None,
        })
    }

    /// The `:memory:` branch of [`SqliteReflectionStore::open`] (bug-log #281).
    async fn open_in_memory() -> Result<Self, ReflectionStoreError> {
        // ONE parse is ONE database: sqlx-sqlite 0.8.6 names every parse of
        // `sqlite::memory:` `file:sqlx-in-memory-<n>` with a fresh `n` and a shared
        // cache (`options/parse.rs:20-24`). So the keeper and every pooled
        // connection come from this one value, and two stores never share a
        // database. Before #281 the options named the file `:memory:` through
        // `SqliteConnectOptions::filename`, which gives every connection a private
        // database that no keeper could hold for the pool.
        let options = "sqlite::memory:"
            .parse::<SqliteConnectOptions>()
            .map_err(|e| ReflectionStoreError::Database(e.to_string()))?
            .disable_statement_logging();
        // The keeper first: the database is created by it and lives at least as long.
        let keeper = options
            .connect()
            .await
            .map_err(|e| ReflectionStoreError::Database(e.to_string()))?;
        // One pooled connection, as before #281: callers were written against a
        // store that runs one statement at a time. Since #281 it is not what keeps
        // the cards (the keeper is; measured by probe P281-6).
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .acquire_timeout(Duration::from_secs(10))
            .connect_with(options)
            .await
            .map_err(|e| ReflectionStoreError::Database(e.to_string()))?;
        run_migrations(&pool).await?;
        Ok(Self {
            pool,
            memory_db_keeper: Some(keeper),
        })
    }

    /// Open an in-memory store for tests: one database per call, private to
    /// this store, freed once the store and its pooled connections are gone
    /// (bug-log #281).
    ///
    /// # Errors
    ///
    /// Returns [`ReflectionStoreError::Database`] on failure.
    pub async fn in_memory() -> Result<Self, ReflectionStoreError> {
        Self::open(Path::new(":memory:")).await
    }
}

/// Run the embedded migrations (`./migrations`, compiled in) on `pool`.
async fn run_migrations(pool: &sqlx::SqlitePool) -> Result<(), ReflectionStoreError> {
    sqlx::migrate!("./migrations")
        .run(pool)
        .await
        .map_err(|e| ReflectionStoreError::Database(e.to_string()))
}

#[cfg(test)]
impl SqliteReflectionStore {
    /// This crate's unit tests only. Never in a non-test build, so this accessor
    /// hands no pool out of the crate (contrast bug-log #282).
    pub(crate) fn pool(&self) -> &sqlx::SqlitePool {
        &self.pool
    }
}

/// Persisted row → `LessonCard` materialisation.
///
/// Phase F (ui-rethink-phase-f-memory-models-assistant T-D-N3):
/// promoted from `struct` to `pub(crate)` so that the sibling
/// `crates/reflection/src/query.rs` module can reuse this type in the
/// `list_recent_lesson_cards` implementation. Additive visibility
/// change only — no behaviour change.
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub(crate) struct PersistedRow {
    card_id: String,
    closed_at: String,
    symbol_or_pair: String,
    strategy_id: String,
    signed_pnl_usdt: String,
    opening_capital_usdt: String,
    holding_period_bars: i64,
    entry_regime: String,
    exit_regime: String,
    outcome_class: String,
    embedding_blob: String,
    note: Option<String>,
}

#[async_trait]
impl ReflectionStore for SqliteReflectionStore {
    async fn upsert(&self, card: &LessonCard) -> Result<bool, ReflectionStoreError> {
        // Idempotency check first — `INSERT OR IGNORE` under SQLite
        // returns no row-affected count we can use without `RETURNING`,
        // and `RETURNING` requires sqlite >= 3.35.  Check explicitly.
        let existing: Option<(String,)> =
            sqlx::query_as("SELECT card_id FROM lesson_cards WHERE card_id = ?")
                .bind(&card.card_id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| ReflectionStoreError::Database(e.to_string()))?;
        if existing.is_some() {
            return Ok(false);
        }

        let closed_at_str = card
            .closed_at
            .inner()
            .format(&Rfc3339)
            .map_err(|e| ReflectionStoreError::Encoding(e.to_string()))?;

        let embedding_arr = embed(card);
        let embedding_blob = encode_embedding(&embedding_arr);

        sqlx::query(
            "INSERT INTO lesson_cards \
             (card_id, closed_at, symbol_or_pair, strategy_id, signed_pnl_usdt, \
              opening_capital_usdt, holding_period_bars, entry_regime, exit_regime, \
              outcome_class, embedding_blob, note) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&card.card_id)
        .bind(&closed_at_str)
        .bind(card.symbol_or_pair.to_string())
        .bind(card.strategy_id.0.as_str())
        .bind(card.signed_pnl.amount().to_string())
        .bind(card.opening_capital.amount().to_string())
        .bind(i64::from(card.holding_period_bars))
        .bind(card.entry_regime.to_string())
        .bind(card.exit_regime.to_string())
        .bind(card.outcome_class.to_string())
        .bind(&embedding_blob)
        .bind(card.note.as_deref())
        .execute(&self.pool)
        .await
        .map_err(|e| ReflectionStoreError::Database(e.to_string()))?;

        Ok(true)
    }

    async fn top_k(
        &self,
        query: &RetrievalQuery,
        k: usize,
    ) -> Result<Vec<LessonCard>, ReflectionStoreError> {
        if k == 0 {
            return Ok(Vec::new());
        }

        let rows: Vec<PersistedRow> = sqlx::query_as::<_, PersistedRow>(
            "SELECT card_id, closed_at, symbol_or_pair, strategy_id, signed_pnl_usdt, \
                    opening_capital_usdt, holding_period_bars, entry_regime, exit_regime, \
                    outcome_class, embedding_blob, note \
             FROM lesson_cards",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| ReflectionStoreError::Database(e.to_string()))?;

        if rows.is_empty() {
            return Ok(Vec::new());
        }

        // Build the query embedding from the query fields.  Use a
        // synthetic "pseudo-card" with neutral scalar slots so the
        // one-hot slots dominate the cosine ranking deterministically.
        let query_card = LessonCard {
            card_id: String::new(),
            closed_at: Timestamp::new(OffsetDateTime::UNIX_EPOCH),
            symbol_or_pair: query.symbol_or_pair.clone(),
            strategy_id: query.strategy_id.clone(),
            signed_pnl: Money::<Usdt>::from_decimal(Decimal::ZERO),
            opening_capital: Money::<Usdt>::from_decimal(Decimal::ZERO),
            holding_period_bars: 0,
            entry_regime: query.current_regime,
            exit_regime: query.current_regime,
            outcome_class: OutcomeClass::Scratch,
            note: None,
        };
        let query_embedding = embed(&query_card);

        let mut scored: Vec<(Decimal, Timestamp, LessonCard)> = Vec::with_capacity(rows.len());
        for row in rows {
            let card = decode_row(row)?;
            let row_embedding = decode_embedding(&card)?;
            let score = cosine(&query_embedding, &row_embedding);
            scored.push((score, card.closed_at, card));
        }

        // Sort: score DESC, closed_at ASC (R3.1 tie-break).
        scored.sort_by(|a, b| match b.0.cmp(&a.0) {
            Ordering::Equal => a.1.cmp(&b.1),
            other => other,
        });
        scored.truncate(k);
        Ok(scored.into_iter().map(|(_, _, c)| c).collect())
    }

    async fn count(&self) -> Result<u64, ReflectionStoreError> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM lesson_cards")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| ReflectionStoreError::Database(e.to_string()))?;
        Ok(u64::try_from(row.0).unwrap_or(0))
    }
}

fn encode_embedding(v: &[Decimal; EMBEDDING_DIM]) -> String {
    let mut s = String::with_capacity(EMBEDDING_DIM * 12);
    for (i, c) in v.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&c.to_string());
    }
    s
}

/// Phase F (ui-rethink-phase-f-memory-models-assistant T-D-N3):
/// promoted to `pub(crate)` so `crates/reflection/src/query.rs` can reuse it.
pub(crate) fn decode_row(row: PersistedRow) -> Result<LessonCard, ReflectionStoreError> {
    let closed_at = OffsetDateTime::parse(&row.closed_at, &Rfc3339)
        .map_err(|e| ReflectionStoreError::Encoding(e.to_string()))?;
    let signed_pnl: Decimal = row
        .signed_pnl_usdt
        .parse()
        .map_err(|_| ReflectionStoreError::Encoding("signed_pnl parse".into()))?;
    let opening_capital: Decimal = row
        .opening_capital_usdt
        .parse()
        .map_err(|_| ReflectionStoreError::Encoding("opening_capital parse".into()))?;

    let entry_regime = parse_regime(&row.entry_regime)?;
    let exit_regime = parse_regime(&row.exit_regime)?;
    let outcome_class = parse_outcome(&row.outcome_class)?;
    let symbol_or_pair = parse_symbol_or_pair(&row.symbol_or_pair)?;
    let strategy_id = StrategyId::new(row.strategy_id);

    Ok(LessonCard {
        card_id: row.card_id,
        closed_at: Timestamp::new(closed_at),
        symbol_or_pair,
        strategy_id,
        signed_pnl: Money::<Usdt>::from_decimal(signed_pnl),
        opening_capital: Money::<Usdt>::from_decimal(opening_capital),
        holding_period_bars: u32::try_from(row.holding_period_bars).unwrap_or(0),
        entry_regime,
        exit_regime,
        outcome_class,
        note: row.note,
    })
}

fn decode_embedding(card: &LessonCard) -> Result<[Decimal; EMBEDDING_DIM], ReflectionStoreError> {
    // Round-trip via `embed` — the stored blob is purely a debug
    // accelerator (TEXT comma-separated).  Re-deriving from the card
    // is byte-stable and keeps the consumer path free of
    // string-parsing edge cases.
    Ok(embed(card))
}

fn parse_regime(s: &str) -> Result<RegimeTag, ReflectionStoreError> {
    match s {
        "bull" => Ok(RegimeTag::Bull),
        "bear" => Ok(RegimeTag::Bear),
        "chop" => Ok(RegimeTag::Chop),
        // Wave B additions (ADR-0049 § D2): Markov-switching classifier
        // emits these two variants; legacy daily seed never emits them.
        "volatile" => Ok(RegimeTag::Volatile),
        "calm" => Ok(RegimeTag::Calm),
        other => Err(ReflectionStoreError::Encoding(format!(
            "unknown regime tag: {other}"
        ))),
    }
}

fn parse_outcome(s: &str) -> Result<OutcomeClass, ReflectionStoreError> {
    match s {
        "Win" => Ok(OutcomeClass::Win),
        "Loss" => Ok(OutcomeClass::Loss),
        "Scratch" => Ok(OutcomeClass::Scratch),
        other => Err(ReflectionStoreError::Encoding(format!(
            "unknown outcome class: {other}"
        ))),
    }
}

fn parse_symbol_or_pair(s: &str) -> Result<SymbolOrPair, ReflectionStoreError> {
    if let Some(inner) = s.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        // PairKey::Display formats as `(a, b)` (with a comma + space).
        let parts: Vec<&str> = inner.splitn(2, ", ").collect();
        if parts.len() == 2 {
            let a = Symbol::new(parts[0]);
            let b = Symbol::new(parts[1]);
            let pair =
                PairKey::new(a, b).map_err(|e| ReflectionStoreError::Encoding(e.to_string()))?;
            return Ok(SymbolOrPair::Pair(pair));
        }
    }
    Ok(SymbolOrPair::Single(Symbol::new(s)))
}

#[cfg(test)]
#[allow(clippy::float_arithmetic)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use sqlx::pool::PoolConnection;
    use sqlx::{Connection as _, Sqlite, SqlitePool};
    use std::time::Instant;
    use trading_core::Symbol;

    #[test]
    fn parse_symbol_or_pair_single() {
        let r = parse_symbol_or_pair("BTCUSDT").unwrap();
        match r {
            SymbolOrPair::Single(s) => assert_eq!(s, Symbol::new("BTCUSDT")),
            SymbolOrPair::Pair(_) => panic!("expected single"),
        }
    }

    #[test]
    fn parse_symbol_or_pair_pair() {
        let r = parse_symbol_or_pair("(BTCUSDT, ETHUSDT)").unwrap();
        match r {
            SymbolOrPair::Pair(p) => {
                assert_eq!(p.a, Symbol::new("BTCUSDT"));
                assert_eq!(p.b, Symbol::new("ETHUSDT"));
            }
            SymbolOrPair::Single(_) => panic!("expected pair"),
        }
    }

    #[test]
    fn encode_decode_embedding_round_trip() {
        let mut v = [Decimal::ZERO; EMBEDDING_DIM];
        v[0] = dec!(1);
        v[5] = dec!(0.5);
        let s = encode_embedding(&v);
        assert!(s.contains(','));
        // Just sanity: the column count is EMBEDDING_DIM.
        assert_eq!(s.matches(',').count(), EMBEDDING_DIM - 1);
    }

    // ── bug-log #281: the in-memory store's database outlives its pool ──────
    //
    // An in-memory `SQLite` database exists while ANY connection to it is open.
    // The pool can reach zero connections (a closed pooled connection, a dropped
    // runtime that held one in transit, the idle reaper, the lifetime cap), so the
    // store holds one connection outside it. G1 and G2 drive the pool to zero and
    // read the sentinel card back; G3 pins that the database goes with the store;
    // I1 that two stores never share one; U1 that only `:memory:` holds a keeper.
    // The why (zero is fatal, a runtime drop takes every in-transit connection) is
    // `audit`'s W1 and W2 (`crates/audit/tests/in_memory_schema_outlives_the_pool.rs`,
    // bug-log #280), run in the same CI step.

    /// bug-log #281 — one card only the database under test holds: reading it back
    /// proves the SAME database survived, not merely that some database has the schema.
    const SENTINEL: &str = "test:sentinel:bug-281";
    /// Every condition wait in these tests is bounded (bug-log #258).
    const DEADLINE: Duration = Duration::from_secs(10);

    fn current_thread_runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("current-thread runtime")
    }

    fn sentinel_card() -> LessonCard {
        LessonCard {
            card_id: SENTINEL.to_owned(),
            closed_at: Timestamp::new(
                OffsetDateTime::from_unix_timestamp(1_700_000_000).expect("sentinel timestamp"),
            ),
            symbol_or_pair: SymbolOrPair::Single(Symbol::new("BTCUSDT")),
            strategy_id: StrategyId::new("sma_crossover"),
            signed_pnl: Money::<Usdt>::from_decimal(dec!(100)),
            opening_capital: Money::<Usdt>::from_decimal(dec!(10000)),
            holding_period_bars: 60,
            entry_regime: RegimeTag::Bull,
            exit_regime: RegimeTag::Chop,
            outcome_class: OutcomeClass::Win,
            note: None,
        }
    }

    /// An in-memory store holding the [`SENTINEL`] card.
    async fn open_with_sentinel() -> SqliteReflectionStore {
        let store = SqliteReflectionStore::in_memory()
            .await
            .expect("open an in-memory store");
        assert!(
            store
                .upsert(&sentinel_card())
                .await
                .expect("upsert the sentinel"),
            "the sentinel card is new to a fresh store"
        );
        store
    }

    /// Every pooled connection, checked out (bug-log #280's helper). Waits (bounded)
    /// until each one is back in the idle queue, then drains the queue with
    /// `try_acquire`, which pops idle connections only and never opens one
    /// (sqlx-core 0.8.6 `pool/mod.rs:366-368`).
    ///
    /// Asserts what it promises (bug-log #187): it holds at least one connection,
    /// all `size()` of them, and none is left idle.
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
        assert!(
            !held.is_empty(),
            "the pool held no connection, so there is nothing to take to zero (bug-log #187)"
        );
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

    /// The ids of the store's ten most recent cards, read through the crate's own
    /// read path.
    async fn ids_of_recent_cards(store: &SqliteReflectionStore) -> Vec<String> {
        crate::query::list_recent_lesson_cards(&store.pool, 10)
            .await
            .expect("list the recent lesson cards (bug-log #281)")
            .into_iter()
            .map(|card| card.card_id)
            .collect()
    }

    /// Connect a fresh probe to the database `options` names and count its
    /// `lesson_cards` table: 1 while the database lives, 0 once it was freed (the
    /// probe then creates a new, empty one, which goes again when the probe closes).
    async fn lesson_cards_tables(options: &SqliteConnectOptions) -> i64 {
        let mut conn = options.connect().await.expect("connect a probe");
        let (count,): (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'lesson_cards'",
        )
        .fetch_one(&mut conn)
        .await
        .expect("count the lesson_cards table");
        conn.close().await.expect("close the probe connection");
        count
    }

    /// **G1** (bug-log #281). Every pooled connection of `in_memory()` closed, and
    /// the sentinel is still there: the keeper holds the database.
    ///
    /// Deterministic: `PoolConnection::close` returns only after the connection's
    /// `SQLite` handle is closed. `min_connections` is 0, so the close spawns no
    /// replacement and the flavour is not load-bearing.
    #[tokio::test(flavor = "current_thread")]
    async fn the_in_memory_store_keeps_its_cards_when_every_pooled_connection_closes() {
        let store = open_with_sentinel().await;
        let held = check_out_every_connection(&store.pool).await;
        for conn in held {
            conn.close().await.expect("close a pooled connection");
        }
        assert_eq!(
            store.pool.size(),
            0,
            "every pooled connection is closed, so only the keeper can be holding the \
             database; if this fails the test measures nothing (bug-log #187)"
        );

        let count = store.count().await.expect(
            "count after every pooled connection closed (bug-log #281: the in-memory \
             store's keeper must hold its database)",
        );
        assert_eq!(count, 1, "the store must still hold exactly the sentinel");
        let ids = ids_of_recent_cards(&store).await;
        assert!(
            ids.iter().any(|id| id == SENTINEL),
            "the sentinel card is gone, so this is not the database the store was \
             built on: {ids:?}"
        );
    }

    /// **G2** (bug-log #281). `t906`'s topology on the store: it is built on a
    /// current-thread runtime whose `block_on` ends with its one pooled connection in
    /// transit, the runtime is dropped (the pool reaches zero, asserted), and the
    /// cards are read back from a multi-thread runtime.
    ///
    /// The 100 ms settle lets the destroyed connection finish closing its `SQLite`
    /// handle on its own worker thread. With the keeper the database survives
    /// either way, so the settle cannot change this guard's verdict; it only makes
    /// a keeper-removed build reliably red here. G1 is that build's deterministic red.
    #[test]
    fn the_in_memory_store_survives_the_runtime_that_built_it() {
        let rt1 = current_thread_runtime();
        let (store, in_transit) = rt1.block_on(async {
            let store = open_with_sentinel().await;
            let held = check_out_every_connection(&store.pool).await;
            let in_transit = held.len();
            drop(held);
            (store, in_transit) // block_on returns with the connection in transit
        });

        assert_eq!(
            (
                usize::try_from(store.pool.size()).expect("size fits usize"),
                store.pool.num_idle()
            ),
            (in_transit, 0),
            "every connection must be in transit (counted, not idle) when block_on returns"
        );
        drop(rt1); // the store's builder runtime goes first
        assert_eq!(
            store.pool.size(),
            0,
            "the runtime drop took the store's pooled connection; else this test \
             measures nothing (bug-log #187)"
        );
        std::thread::sleep(Duration::from_millis(100)); // the settle, see the doc

        let rt2 = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("multi-thread runtime");
        let count = rt2.block_on(store.count()).expect(
            "count on a second runtime after the first took the store's pooled \
             connection (bug-log #281: the in-memory store's keeper must hold its \
             database)",
        );
        assert_eq!(count, 1, "the store must still hold exactly the sentinel");
        let ids = rt2.block_on(ids_of_recent_cards(&store));
        assert!(
            ids.iter().any(|id| id == SENTINEL),
            "the sentinel card is gone, so this is not the database the store was \
             built on: {ids:?}"
        );
    }

    /// **G3** (bug-log #281). The keeper's other end: the database lives while the
    /// store lives and is freed once it drops, so the keeper is not leaked.
    ///
    /// Two-sided (bug-log #161) in the probe: the same probe sees the
    /// `lesson_cards` table while the store lives and stops seeing it after the
    /// drop. The first half also pins the naming: a probe cannot reach a private
    /// database. The pool's reaper holds only a `Weak` to the pool, so it does not
    /// keep a dropped store's idle connection alive.
    #[tokio::test(flavor = "current_thread")]
    async fn dropping_the_in_memory_store_frees_its_database() {
        let store = open_with_sentinel().await;
        let options: SqliteConnectOptions = (*store.pool.connect_options()).clone();
        assert_eq!(
            lesson_cards_tables(&options).await,
            1,
            "the database must live while the store lives"
        );

        drop(store);
        let deadline = Instant::now() + DEADLINE;
        loop {
            if lesson_cards_tables(&options).await == 0 {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "the in-memory database outlived its store by {DEADLINE:?}: its keeper \
                 was leaked (bug-log #281)"
            );
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    /// **I1** (bug-log #281). Each in-memory store is its own database. Two-sided
    /// (bug-log #161): the same `count()` on two stores expects different values.
    /// Guards the switch to NAMED in-memory databases: two stores in one test
    /// (`t1810_score_tie_breaks_on_closed_at_ascending`), or parallel tests in one
    /// binary, must never see each other's cards.
    #[tokio::test]
    async fn two_in_memory_stores_never_share_a_database() {
        let a = open_with_sentinel().await;
        let b = SqliteReflectionStore::in_memory()
            .await
            .expect("open a second in-memory store");
        assert_eq!(
            a.count().await.expect("count the first store"),
            1,
            "the store the sentinel went into holds it"
        );
        assert_eq!(
            b.count().await.expect("count the second store"),
            0,
            "a second in-memory store must not see the first one's card: one parse per \
             store (bug-log #281)"
        );
    }

    /// **U1** (bug-log #281). Structural, two-sided in its one dimension: a
    /// `:memory:` store holds a keeper, a file-backed store holds none. The
    /// behavioural pins cannot see the file side: a file survives zero
    /// connections with or without a keeper.
    #[tokio::test]
    async fn only_an_in_memory_store_holds_a_keeper() {
        let memory = SqliteReflectionStore::in_memory()
            .await
            .expect("open an in-memory store");
        assert!(
            memory.memory_db_keeper.is_some(),
            "SqliteReflectionStore::in_memory() must hold a keeper (bug-log #281)"
        );
        let opened = SqliteReflectionStore::open(Path::new(":memory:"))
            .await
            .expect("open an in-memory store by path");
        assert!(
            opened.memory_db_keeper.is_some(),
            "SqliteReflectionStore::open on `:memory:` must hold a keeper (bug-log #281)"
        );

        let dir = tempfile::tempdir().expect("tempdir");
        let file = SqliteReflectionStore::open(&dir.path().join("reflection.db"))
            .await
            .expect("open a file-backed store");
        assert!(
            file.memory_db_keeper.is_none(),
            "a file-backed store must hold no keeper: its cards are on disk"
        );
        // Close before the `TempDir` drops, so its directory can go on Windows too.
        tokio::time::timeout(DEADLINE, file.pool.close())
            .await
            .expect("the file store's pool did not close within DEADLINE (bug-log #258)");
    }
}
