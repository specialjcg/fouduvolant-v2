//! Persistence adapter (driven side of the hexagon): every event-store SQL query
//! lives here. The application layer ([`crate::App`]) depends on this adapter's
//! interface — the [`EventStore`] port — and never touches `sqlx` directly.
//!
//! Reads return raw JSON payloads; folding events into domain views is an
//! application concern and stays in [`crate`].

use serde_json::Value;
use sqlx::{Pool, Postgres, Row};

use crate::AppError;

/// Aggregate ids of the matches scheduled in the tournament bound to `$1`.
/// Served by the `idx_events_match_tournament` partial index.
const TOURNAMENT_MATCH_IDS: &str = "SELECT aggregate_id FROM events \
     WHERE aggregate_type = 'Match' AND event_type = 'MatchScheduled' \
     AND payload->'Scheduled'->>'tournament_id' = $1";

/// The port the application needs from persistence: read raw event payloads and
/// hard-delete aggregate streams. Implemented by [`Db`] over PostgreSQL.
#[allow(async_fn_in_trait)]
pub trait EventStore {
    /// Payloads of one aggregate's events, in sequence order.
    async fn events_for(&self, agg_type: &str, agg_id: &str) -> Result<Vec<Value>, AppError>;
    /// `(aggregate_id, payload)` of every event of one aggregate type, each
    /// aggregate's events in sequence order.
    async fn events_of_type(&self, agg_type: &str) -> Result<Vec<(String, Value)>, AppError>;
    /// `(aggregate_id, payload)` of every event of one tournament's matches,
    /// in global commit order.
    async fn tournament_match_events(
        &self,
        tournament_id: &str,
    ) -> Result<Vec<(String, Value)>, AppError>;
    /// Id of the tournament a match was scheduled in, if the match exists.
    async fn match_tournament(&self, match_id: &str) -> Result<Option<String>, AppError>;
    /// `(aggregate_id, epoch seconds)` of the LATEST `MatchStarted` event of each
    /// of one tournament's matches — wall-clock start time of live matches
    /// (chrono "en cours depuis").
    async fn match_start_times(&self, tournament_id: &str) -> Result<Vec<(String, i64)>, AppError>;
    /// Ids of tournaments that have been created, in global order.
    async fn created_tournaments(&self) -> Result<Vec<(String, u64)>, AppError>;
    /// Hard-delete one aggregate's events and snapshots.
    async fn delete_aggregate(&self, agg_type: &str, agg_id: &str) -> Result<(), AppError>;
    /// Hard-delete every `Match` stream belonging to a tournament.
    async fn delete_tournament_matches(&self, tournament_id: &str) -> Result<(), AppError>;
    /// Hard-delete every aggregate keyed by this id (Tournament + Bracket).
    async fn delete_by_id(&self, id: &str) -> Result<(), AppError>;
}

/// PostgreSQL-backed [`EventStore`], wrapping the shared `sqlx` pool.
#[derive(Clone)]
pub struct Db {
    pool: Pool<Postgres>,
}

impl Db {
    /// Wrap a connection pool.
    #[must_use]
    pub fn new(pool: Pool<Postgres>) -> Self {
        Self { pool }
    }

    /// The underlying pool — needed to build the `postgres-es` CQRS framework.
    #[must_use]
    pub fn pool(&self) -> &Pool<Postgres> {
        &self.pool
    }

    /// Apply the (idempotent) event-store schema.
    ///
    /// # Errors
    /// Returns any `sqlx` error from executing the schema statements.
    pub async fn run_migrations(&self, schema_sql: &str) -> Result<(), sqlx::Error> {
        sqlx::raw_sql(schema_sql).execute(&self.pool).await?;
        Ok(())
    }
}

impl EventStore for Db {
    async fn events_for(&self, agg_type: &str, agg_id: &str) -> Result<Vec<Value>, AppError> {
        let rows = sqlx::query(
            "SELECT payload FROM events \
             WHERE aggregate_type = $1 AND aggregate_id = $2 \
             ORDER BY sequence",
        )
        .bind(agg_type)
        .bind(agg_id)
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            out.push(row.try_get::<Value, _>("payload")?);
        }
        Ok(out)
    }

    async fn events_of_type(&self, agg_type: &str) -> Result<Vec<(String, Value)>, AppError> {
        let rows = sqlx::query(
            "SELECT aggregate_id, payload FROM events \
             WHERE aggregate_type = $1 \
             ORDER BY aggregate_id, sequence",
        )
        .bind(agg_type)
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            out.push((row.try_get::<String, _>("aggregate_id")?, row.try_get::<Value, _>("payload")?));
        }
        Ok(out)
    }

    async fn tournament_match_events(
        &self,
        tournament_id: &str,
    ) -> Result<Vec<(String, Value)>, AppError> {
        let rows = sqlx::query(&format!(
            "SELECT aggregate_id, payload FROM events \
             WHERE aggregate_type = 'Match' AND aggregate_id IN ({TOURNAMENT_MATCH_IDS}) \
             ORDER BY global_seq"
        ))
        .bind(tournament_id)
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            out.push((
                row.try_get::<String, _>("aggregate_id")?,
                row.try_get::<Value, _>("payload")?,
            ));
        }
        Ok(out)
    }

    async fn match_tournament(&self, match_id: &str) -> Result<Option<String>, AppError> {
        let tournament_id = sqlx::query_scalar(
            "SELECT payload->'Scheduled'->>'tournament_id' FROM events \
             WHERE aggregate_type = 'Match' AND aggregate_id = $1 \
             AND event_type = 'MatchScheduled'",
        )
        .bind(match_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(tournament_id)
    }

    async fn match_start_times(&self, tournament_id: &str) -> Result<Vec<(String, i64)>, AppError> {
        let rows = sqlx::query(&format!(
            "SELECT aggregate_id, \
                    EXTRACT(EPOCH FROM MAX(created_at))::bigint AS started_at \
             FROM events \
             WHERE aggregate_type = 'Match' AND event_type = 'MatchStarted' \
             AND aggregate_id IN ({TOURNAMENT_MATCH_IDS}) \
             GROUP BY aggregate_id"
        ))
        .bind(tournament_id)
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            out.push((
                row.try_get::<String, _>("aggregate_id")?,
                row.try_get::<i64, _>("started_at")?,
            ));
        }
        Ok(out)
    }

    async fn created_tournaments(&self) -> Result<Vec<(String, u64)>, AppError> {
        let rows = sqlx::query(
            "SELECT aggregate_id, EXTRACT(EPOCH FROM created_at)::bigint AS created_at FROM events \
             WHERE aggregate_type = 'Tournament' AND event_type = 'TournamentCreated' \
             ORDER BY global_seq",
        )
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let created_at = row.try_get::<i64, _>("created_at")?;
            out.push((
                row.try_get::<String, _>("aggregate_id")?,
                u64::try_from(created_at).unwrap_or_default(),
            ));
        }
        Ok(out)
    }

    async fn delete_aggregate(&self, agg_type: &str, agg_id: &str) -> Result<(), AppError> {
        for table in ["events", "snapshots"] {
            sqlx::query(&format!(
                "DELETE FROM {table} WHERE aggregate_type = $1 AND aggregate_id = $2"
            ))
            .bind(agg_type)
            .bind(agg_id)
            .execute(&self.pool)
            .await?;
        }
        Ok(())
    }

    async fn delete_tournament_matches(&self, tournament_id: &str) -> Result<(), AppError> {
        // Snapshots first (their selection depends on the events still existing).
        for table in ["snapshots", "events"] {
            sqlx::query(&format!(
                "DELETE FROM {table} WHERE aggregate_type = 'Match' \
                 AND aggregate_id IN ({TOURNAMENT_MATCH_IDS})"
            ))
            .bind(tournament_id)
            .execute(&self.pool)
            .await?;
        }
        Ok(())
    }

    async fn delete_by_id(&self, id: &str) -> Result<(), AppError> {
        for table in ["events", "snapshots"] {
            sqlx::query(&format!("DELETE FROM {table} WHERE aggregate_id = $1"))
                .bind(id)
                .execute(&self.pool)
                .await?;
        }
        Ok(())
    }
}
