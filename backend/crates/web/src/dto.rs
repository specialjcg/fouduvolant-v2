//! Request and response bodies for the HTTP API. Field visibility is
//! `pub(crate)` so the handler modules can build and read them.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use domain::ids::{CourtId, MatchId};
use domain::score::{MatchFormat, ScoringRule};

#[derive(Deserialize)]
pub(crate) struct CreateTournament {
    pub(crate) name: String,
    pub(crate) pool_format: MatchFormat,
    pub(crate) bracket_format: MatchFormat,
}

#[derive(Deserialize)]
pub(crate) struct LateTeamBody {
    #[serde(flatten)]
    pub(crate) team: TeamBody,
    pub(crate) pool_id: Uuid,
}

#[derive(Deserialize)]
pub(crate) struct TeamBody {
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) player1: String,
    #[serde(default)]
    pub(crate) player2: String,
}

#[derive(Deserialize)]
pub(crate) struct ImportTeams {
    #[serde(alias = "names")]
    pub(crate) lines: Vec<String>,
}

#[derive(Serialize)]
pub(crate) struct ImportResult {
    pub(crate) created: usize,
}

#[derive(Deserialize)]
pub(crate) struct PoolInput {
    pub(crate) name: String,
    pub(crate) teams: Vec<Uuid>,
}

#[derive(Deserialize)]
pub(crate) struct GeneratePools {
    pub(crate) pools: Vec<PoolInput>,
}

#[derive(Deserialize)]
pub(crate) struct ConfigureCourts {
    pub(crate) count: usize,
}

#[derive(Deserialize)]
pub(crate) struct AssignCourt {
    pub(crate) court_id: Uuid,
}

#[derive(Deserialize)]
pub(crate) struct ScheduleMatch {
    pub(crate) format: MatchFormat,
    pub(crate) team_a: Uuid,
    pub(crate) team_b: Uuid,
    pub(crate) pool_id: Option<Uuid>,
}

#[derive(Deserialize)]
pub(crate) struct StartMatch {
    pub(crate) court_id: Uuid,
}

#[derive(Deserialize)]
pub(crate) struct RecordSetBody {
    pub(crate) a: u8,
    pub(crate) b: u8,
    /// The operator confirmed a non-BWF score.
    #[serde(default)]
    pub(crate) force: bool,
}

#[derive(Deserialize)]
pub(crate) struct RescoreBody {
    pub(crate) a: u8,
    pub(crate) b: u8,
    /// The operator confirmed wiping played downstream bracket matches.
    #[serde(default)]
    pub(crate) cascade: bool,
}

#[derive(Deserialize)]
pub(crate) struct SetFormatBody {
    pub(crate) format: MatchFormat,
}

#[derive(Deserialize)]
pub(crate) struct SetScoringRuleBody {
    pub(crate) rule: ScoringRule,
}

#[derive(Deserialize)]
pub(crate) struct SetRoundFormatBody {
    pub(crate) round_size: u16,
    pub(crate) format: MatchFormat,
}

#[derive(Deserialize)]
pub(crate) struct ConcedeBody {
    pub(crate) winner: Uuid,
}

#[derive(Serialize)]
pub(crate) struct IdResponse {
    pub(crate) id: Uuid,
}

#[derive(Serialize)]
pub(crate) struct CourtsResponse {
    pub(crate) courts: Vec<CourtId>,
}

#[derive(Serialize)]
pub(crate) struct DispatchResponse {
    pub(crate) started: Vec<MatchId>,
    /// Ready matches held back because a team must rest.
    pub(crate) resting: usize,
}

#[derive(Serialize)]
pub(crate) struct CreatedResponse {
    pub(crate) created: Vec<MatchId>,
}

#[derive(Deserialize)]
pub(crate) struct GenerateBracket {
    pub(crate) per_pool: usize,
    /// Optional target size: top up with the best remaining teams across
    /// pools (repêchage des meilleurs 2e/3e). Never truncates below top-N.
    #[serde(default)]
    pub(crate) total_qualified: Option<usize>,
    /// Draw even though pool matches remain unplayed (confirmed by the organiser).
    #[serde(default)]
    pub(crate) force: bool,
}
