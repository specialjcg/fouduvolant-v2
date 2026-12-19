//! Application layer: wires the pure [`domain`] aggregates to a PostgreSQL event
//! store via `postgres-es`.
//!
//! The CQRS framework is generic over a single aggregate, so each aggregate gets
//! its own `PostgresCqrs`; they share one connection pool. [`App`] is the façade
//! that owns both and exposes typed command entry points.
//!
//! Read-model persistence (projections as `cqrs_es::Query` backed by view tables)
//! is intentionally not wired here — see `docs/ARCHITECTURE.md`. The query vector
//! is empty for now.

pub use cqrs_es::AggregateError;
use postgres_es::{default_postgress_pool, postgres_snapshot_cqrs, PostgresCqrs};
use serde::{Deserialize, Serialize};
use sqlx::{Pool, Postgres};

pub mod infrastructure;
use infrastructure::{Db, EventStore};

mod services;

use domain::bracket::{Bracket, BracketCommand, BracketError, BracketKind};
use domain::ids::{CourtId, MatchId, PoolId, TeamId, TournamentId};
use domain::matches::{Match, MatchCommand, MatchError, MatchEvent};
use domain::projections::MatchProjection;
use domain::scheduling::{CourtPlan, MatchView, SchedStatus};
use domain::score::{MatchFormat, ScoringRule};
use domain::tournament::{Phase, Pool as DomainPool, Tournament, TournamentEvent};

/// A team arriving once the pools are under way, and the pool it joins.
#[derive(Debug, Clone)]
pub struct LateTeam {
    pub team_id: TeamId,
    pub name: domain::name::Name,
    pub player1: String,
    pub player2: String,
    pub pool_id: PoolId,
}

/// A tournament list entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TournamentSummary {
    /// Tournament id.
    pub id: TournamentId,
    /// Display name.
    pub name: String,
    /// Current phase.
    pub phase: Phase,
    /// Creation time, in seconds since the Unix epoch.
    pub created_at: u64,
}

/// A team within a tournament view.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamView {
    /// Team id.
    pub id: TeamId,
    /// Team display name.
    pub name: String,
    /// First player.
    pub player1: String,
    /// Second player.
    pub player2: String,
    /// Team forfeited (withdrew / no-show) after the draft.
    pub forfeited: bool,
}

/// A pool pinned to a court (manual scheduling).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoolCourtView {
    /// Pool id.
    pub pool: PoolId,
    /// Court id.
    pub court: CourtId,
}

/// Courts that may still take a new match.
fn open_courts(view: TournamentView) -> Vec<CourtId> {
    view.courts
        .into_iter()
        .filter(|court| !view.closing_courts.contains(court))
        .collect()
}

/// Full read view of a tournament, folded from its event stream.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TournamentView {
    /// Tournament id.
    pub id: TournamentId,
    /// Display name.
    pub name: String,
    /// Current phase.
    pub phase: Phase,
    /// Registered teams.
    pub teams: Vec<TeamView>,
    /// Pools (empty until generated).
    pub pools: Vec<DomainPool>,
    /// Configured courts.
    pub courts: Vec<CourtId>,
    /// Courts that close once their live match ends; they take no new match.
    #[serde(default)]
    pub closing_courts: Vec<CourtId>,
    /// How strictly entered scores must follow the BWF rules.
    #[serde(default)]
    pub scoring_rule: ScoringRule,
    /// Manual pool→court assignments.
    pub pool_courts: Vec<PoolCourtView>,
    /// Pool match format.
    pub pool_format: MatchFormat,
    /// Bracket match format (default for rounds without an override).
    pub bracket_format: MatchFormat,
    /// Per-round bracket format override, keyed by team count (2 = final, …).
    pub bracket_round_formats: std::collections::HashMap<u16, MatchFormat>,
}

/// One row of a pool's ranked standings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StandingRow {
    /// Team id.
    pub team: TeamId,
    /// Team display name.
    pub name: String,
    /// Final rank within the pool (1-based).
    pub rank: u32,
    /// Matches played.
    pub played: u32,
    /// Matches won.
    pub wins: u32,
    /// Points scored.
    pub points_for: u32,
    /// Points conceded.
    pub points_against: u32,
    /// Point difference.
    pub diff: i32,
}

/// A pool's ranked standings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoolStandingsView {
    /// Pool id.
    pub pool_id: PoolId,
    /// Pool display name.
    pub name: String,
    /// Ranked rows.
    pub rows: Vec<StandingRow>,
}

/// One match in a court's forecast, with names + estimated start offset.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForecastMatch {
    /// Match id.
    pub id: MatchId,
    /// First side name.
    pub team_a: String,
    /// Second side name.
    pub team_b: String,
    /// Pool name (None for bracket).
    pub pool: Option<String>,
    /// Scheduling status.
    pub status: SchedStatus,
    /// Points side A.
    pub points_a: u16,
    /// Points side B.
    pub points_b: u16,
    /// Estimated start, minutes from the start of this court's schedule.
    pub eta_min: u32,
}

/// A court's full forecast (prévisionnel).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForecastCourt {
    /// Court id.
    pub court: CourtId,
    /// Ordered matches.
    pub matches: Vec<ForecastMatch>,
}

/// Average match duration (minutes) used for the forecast.
pub(crate) const MATCH_MINUTES: u32 = 15;

/// The live board for a tournament: court plans plus the underlying matches.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoardView {
    /// Per-court plan (current / next / previews).
    pub courts: Vec<CourtPlan>,
    /// All match views for the tournament.
    pub matches: Vec<MatchView>,
}

/// Outcome of an automatic dispatch pass.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DispatchReport {
    /// Matches started, one per freed court.
    pub started: Vec<MatchId>,
    /// Ready matches held back because a team must rest.
    pub resting: usize,
}

/// One node of a bracket tree, with team names resolved.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BracketNodeView {
    /// Main or consolation.
    pub kind: BracketKind,
    /// Round, 1-based.
    pub round: u8,
    /// Index within the round, 0-based.
    pub index: u16,
    /// First side name (`None` = bye / unknown).
    pub team_a: Option<String>,
    /// Second side name.
    pub team_b: Option<String>,
    /// Winner name once decided.
    pub winner: Option<String>,
    /// For a preliminary (round 0) node: the round-1 match index it feeds.
    pub feeds: Option<u16>,
    /// The materialized match id once the pairing is scheduled (`None` = bye or
    /// not yet playable). Lets the bracket box record a score inline.
    pub match_id: Option<MatchId>,
    /// Points side A in the materialized match (0 if none).
    pub points_a: u16,
    /// Points side B.
    pub points_b: u16,
    /// Recorded sets `(a, b)` for the materialized match, in play order.
    pub sets: Vec<(u16, u16)>,
    /// True when the recorded score does not follow the BWF rules.
    pub irregular: bool,
}

/// Idempotent event-store schema, applied by [`App::run_migrations`].
const MIGRATION_SQL: &str = include_str!("../../../db/init.sql");

/// Take an aggregate snapshot every N events (rehydration reads the snapshot
/// plus the events since, rather than the whole stream).
const SNAPSHOT_EVERY: usize = 20;

/// Top-level application: one event store, one CQRS framework per aggregate.
pub struct App {
    db: Db,
    tournaments: PostgresCqrs<Tournament>,
    matches: PostgresCqrs<Match>,
    brackets: PostgresCqrs<Bracket>,
}

impl App {
    /// Connect to PostgreSQL and build the framework. Does not create tables —
    /// call [`App::run_migrations`] once at startup.
    ///
    /// # Panics
    /// Panics if the connection pool cannot be established (mirrors
    /// `postgres-es`'s own `default_postgress_pool`).
    pub async fn connect(database_url: &str) -> Self {
        let pool = default_postgress_pool(database_url).await;
        Self::from_pool(pool)
    }

    /// Build the framework over an existing pool (useful for tests).
    #[must_use]
    pub fn from_pool(pool: Pool<Postgres>) -> Self {
        // Snapshot store: rehydrate from a periodic snapshot + the events since,
        // instead of replaying the whole stream on every command.
        let tournaments = postgres_snapshot_cqrs(pool.clone(), vec![], SNAPSHOT_EVERY, ());
        let matches = postgres_snapshot_cqrs(pool.clone(), vec![], SNAPSHOT_EVERY, ());
        let brackets = postgres_snapshot_cqrs(pool.clone(), vec![], SNAPSHOT_EVERY, ());
        Self {
            db: Db::new(pool),
            tournaments,
            matches,
            brackets,
        }
    }

    /// Create the event-store tables if they do not already exist.
    ///
    /// # Errors
    /// Returns any `sqlx` error from executing the schema statements.
    pub async fn run_migrations(&self) -> Result<(), sqlx::Error> {
        self.db.run_migrations(MIGRATION_SQL).await
    }

    /// Execute a command against a match aggregate.
    ///
    /// # Errors
    /// Returns [`AggregateError`] if the command is rejected or persistence fails.
    pub async fn match_cmd(
        &self,
        id: MatchId,
        command: MatchCommand,
    ) -> Result<(), AggregateError<MatchError>> {
        self.matches.execute(&id.to_string(), command).await
    }

    /// Fold a tournament's event stream into a [`TournamentView`].
    /// Returns `None` if the tournament does not exist.
    ///
    /// # Errors
    /// Returns [`AppError`] on a database or deserialization failure.
    pub async fn tournament_view(
        &self,
        id: TournamentId,
    ) -> Result<Option<TournamentView>, AppError> {
        let events = self.tournament_events(id).await?;
        Ok(fold_tournament_view(id, events))
    }

    /// Manual pool→court assignments, folded from the tournament events.
    async fn pool_court_map(
        &self,
        tournament_id: TournamentId,
    ) -> Result<std::collections::HashMap<PoolId, CourtId>, AppError> {
        let view = self.tournament_view(tournament_id).await?;
        Ok(view
            .map(|view| view.pool_courts.into_iter().map(|pin| (pin.pool, pin.court)).collect())
            .unwrap_or_default())
    }

    /// Execute a command against a tournament's bracket aggregate.
    ///
    /// # Errors
    /// Returns [`AggregateError`] if the command is rejected or persistence fails.
    pub async fn bracket(
        &self,
        id: TournamentId,
        command: BracketCommand,
    ) -> Result<(), AggregateError<BracketError>> {
        self.brackets.execute(&id.to_string(), command).await
    }

    /// Hard-delete a single match's event stream.
    async fn delete_match(&self, match_id: MatchId) -> Result<(), AppError> {
        self.db
            .delete_aggregate("Match", &match_id.to_string())
            .await
    }

    /// Replay a tournament's events in sequence order.
    async fn tournament_events(&self, id: TournamentId) -> Result<Vec<TournamentEvent>, AppError> {
        let mut events = Vec::new();
        for payload in self.db.events_for("Tournament", &id.to_string()).await? {
            events.push(serde_json::from_value(payload)?);
        }
        Ok(events)
    }

    /// A tournament's courts open to new matches (closing courts left out).
    async fn tournament_courts(
        &self,
        tournament_id: TournamentId,
    ) -> Result<Vec<CourtId>, AppError> {
        let view = self.tournament_view(tournament_id).await?;
        Ok(view.map(open_courts).unwrap_or_default())
    }

    /// Tournament a match was scheduled in, or `None` for an unknown match.
    async fn tournament_of(&self, match_id: MatchId) -> Result<Option<TournamentId>, AppError> {
        self.db
            .match_tournament(&match_id.to_string())
            .await?
            .map(|id| id.parse().map(TournamentId).map_err(AppError::BadId))
            .transpose()
    }

    /// Projection of the tournament a match belongs to; empty for an unknown match.
    async fn match_projection_around(
        &self,
        match_id: MatchId,
    ) -> Result<MatchProjection, AppError> {
        match self.tournament_of(match_id).await? {
            Some(tournament_id) => self.match_projection(tournament_id).await,
            None => Ok(MatchProjection::new()),
        }
    }

    /// Replay one tournament's `Match` events in global commit order into a projection.
    async fn match_projection(
        &self,
        tournament_id: TournamentId,
    ) -> Result<MatchProjection, AppError> {
        let mut projection = MatchProjection::new();
        for (id_str, payload) in self
            .db
            .tournament_match_events(&tournament_id.to_string())
            .await?
        {
            let id = MatchId(id_str.parse().map_err(AppError::BadId)?);
            let event: MatchEvent = serde_json::from_value(payload)?;
            projection.apply(id, &event);
        }
        Ok(projection)
    }
}

/// Errors from store replay, reads and the scheduling dispatcher.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// A database query failed.
    #[error(transparent)]
    Db(#[from] sqlx::Error),
    /// An event payload could not be deserialized.
    #[error("événement illisible : {0}")]
    Json(#[from] serde_json::Error),
    /// An aggregate id in the store was not a valid UUID.
    #[error("identifiant invalide : {0}")]
    BadId(uuid::Error),
    /// A referenced entity does not exist.
    #[error("{0} introuvable")]
    NotFound(&'static str),
    /// Issuing a command failed.
    #[error("{0}")]
    Command(String),
    /// The command is legal but destructive or unusual: the caller must
    /// confirm it explicitly before it is carried out.
    #[error("{0}")]
    NeedsConfirmation(String),
}

/// Fold a tournament's event stream into a [`TournamentView`];
/// `None` when the stream is empty (no such tournament).
pub(crate) fn fold_tournament_view(id: TournamentId, events: Vec<TournamentEvent>) -> Option<TournamentView> {
    if events.is_empty() {
        return None;
    }
    let mut view = TournamentView {
        id,
        name: String::new(),
        phase: Phase::NotCreated,
        teams: Vec::new(),
        pools: Vec::new(),
        courts: Vec::new(),
        closing_courts: Vec::new(),
        scoring_rule: ScoringRule::Bwf,
        pool_courts: Vec::new(),
        pool_format: MatchFormat::BestOf1,
        bracket_format: MatchFormat::BestOf3,
        bracket_round_formats: std::collections::HashMap::new(),
    };
    for ev in events {
        match ev {
            TournamentEvent::Created {
                name,
                pool_format,
                bracket_format,
                ..
            } => {
                view.name = name;
                view.phase = Phase::Draft;
                view.pool_format = pool_format;
                view.bracket_format = bracket_format;
            }
            TournamentEvent::TeamRegistered {
                team_id,
                name,
                player1,
                player2,
            } => {
                view.teams.push(TeamView {
                    id: team_id,
                    name,
                    player1,
                    player2,
                    forfeited: false,
                });
            }
            TournamentEvent::TeamEdited {
                team_id,
                name,
                player1,
                player2,
            } => {
                if let Some(t) = view.teams.iter_mut().find(|t| t.id == team_id) {
                    t.name = name;
                    t.player1 = player1;
                    t.player2 = player2;
                }
            }
            TournamentEvent::TeamRemoved { team_id } => {
                view.teams.retain(|t| t.id != team_id);
            }
            TournamentEvent::TeamForfeited { team_id } => {
                if let Some(t) = view.teams.iter_mut().find(|t| t.id == team_id) {
                    t.forfeited = true;
                }
            }
            TournamentEvent::PoolsGenerated { pools } => {
                // Regenerating pools drops pins for pools that no longer exist.
                let ids: std::collections::HashSet<_> = pools.iter().map(|p| p.id).collect();
                view.pool_courts.retain(|pc| ids.contains(&pc.pool));
                view.pools = pools;
            }
            TournamentEvent::TeamJoinedPool { team_id, pool_id } => {
                if let Some(pool) = view.pools.iter_mut().find(|pool| pool.id == pool_id) {
                    pool.teams.push(team_id);
                }
            }
            TournamentEvent::CourtsConfigured { courts } => {
                view.closing_courts.retain(|court| courts.contains(court));
                view.courts = courts;
            }
            TournamentEvent::CourtAdded { court_id } => view.courts.push(court_id),
            TournamentEvent::CourtClosed { court_id } => {
                view.courts.retain(|court| *court != court_id);
                view.closing_courts.retain(|court| *court != court_id);
                view.pool_courts.retain(|pin| pin.court != court_id);
            }
            TournamentEvent::CourtClosingRequested { court_id } => {
                view.closing_courts.push(court_id);
            }
            TournamentEvent::CourtClosingCancelled { court_id } => {
                view.closing_courts.retain(|court| *court != court_id);
            }
            TournamentEvent::ScoringRuleSet { rule } => {
                view.scoring_rule = rule;
            }
            TournamentEvent::PoolCourtAssigned { pool_id, court_id } => {
                view.pool_courts.retain(|pc| pc.pool != pool_id);
                view.pool_courts.push(PoolCourtView {
                    pool: pool_id,
                    court: court_id,
                });
            }
            TournamentEvent::PoolPhaseStarted => view.phase = Phase::PoolPhase,
            TournamentEvent::BracketPhaseStarted => view.phase = Phase::BracketPhase,
            TournamentEvent::PoolPhaseReopened => view.phase = Phase::PoolPhase,
            TournamentEvent::DraftReopened => view.phase = Phase::Draft,
            TournamentEvent::BracketFormatSet { format } => view.bracket_format = format,
            TournamentEvent::BracketRoundFormatSet { round_size, format } => {
                view.bracket_round_formats.insert(round_size, format);
            }
        }
    }
    Some(view)
}
