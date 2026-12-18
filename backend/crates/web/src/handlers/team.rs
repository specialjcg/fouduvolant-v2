use std::sync::Arc;

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use uuid::Uuid;

use app::{App, LateTeam};
use domain::ids::{PoolId, TeamId, TournamentId};
use domain::name::{Name, first_taken_name};
use domain::team_line::TeamLine;
use domain::tournament::{TournamentCommand, TournamentError::DuplicateTeamName};

use crate::dto::*;
use crate::error::ApiError;

pub(crate) async fn register_team(
    State(app): State<Arc<App>>,
    Path(id): Path<Uuid>,
    Json(body): Json<TeamBody>,
) -> Result<Response, ApiError> {
    let team_id = TeamId::new();
    app.tournament(
        TournamentId(id),
        TournamentCommand::RegisterTeam {
            team_id,
            name: Name::parse(&body.name)?,
            player1: body.player1,
            player2: body.player2,
        },
    )
    .await?;
    Ok((StatusCode::CREATED, Json(IdResponse { id: team_id.0 })).into_response())
}

pub(crate) async fn register_late_team(
    State(app): State<Arc<App>>,
    Path(id): Path<Uuid>,
    Json(body): Json<LateTeamBody>,
) -> Result<Response, ApiError> {
    let team_id = TeamId::new();
    app.register_late_team(
        TournamentId(id),
        LateTeam {
            team_id,
            name: Name::parse(&body.team.name)?,
            player1: body.team.player1,
            player2: body.team.player2,
            pool_id: PoolId(body.pool_id),
        },
    )
    .await?;
    Ok((StatusCode::CREATED, Json(IdResponse { id: team_id.0 })).into_response())
}

pub(crate) async fn import_teams(
    State(app): State<Arc<App>>,
    Path(id): Path<Uuid>,
    Json(body): Json<ImportTeams>,
) -> Result<Response, ApiError> {
    let lines = body
        .lines
        .iter()
        .filter(|raw| !raw.trim().is_empty())
        .map(|raw| TeamLine::parse(raw).map_err(|error| ApiError::from(error).about(raw.trim())))
        .collect::<Result<Vec<_>, _>>()?;
    let names: Vec<Name> = lines.iter().map(|line| line.name.clone()).collect();
    let existing: Vec<String> = app
        .tournament_view(TournamentId(id))
        .await?
        .map(|view| view.teams.into_iter().map(|team| team.name).collect())
        .unwrap_or_default();
    if let Some(taken) = first_taken_name(&existing, &names) {
        return Err(ApiError::unprocessable(DuplicateTeamName.to_string()).about(taken.as_str()));
    }
    let mut created = 0;
    for TeamLine {
        name,
        player1,
        player2,
    } in lines
    {
        let label = name.as_str().to_owned();
        app.tournament(
            TournamentId(id),
            TournamentCommand::RegisterTeam {
                team_id: TeamId::new(),
                name,
                player1,
                player2,
            },
        )
        .await
        .map_err(|error| ApiError::from(error).about(&label))?;
        created += 1;
    }
    Ok((StatusCode::CREATED, Json(ImportResult { created })).into_response())
}

/// Correct a team's name/players. Allowed in any phase (display-only change).
pub(crate) async fn edit_team(
    State(app): State<Arc<App>>,
    Path((id, team_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<TeamBody>,
) -> Result<Response, ApiError> {
    app.tournament(
        TournamentId(id),
        TournamentCommand::EditTeam {
            team_id: TeamId(team_id),
            name: Name::parse(&body.name)?,
            player1: body.player1,
            player2: body.player2,
        },
    )
    .await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub(crate) async fn remove_team(
    State(app): State<Arc<App>>,
    Path((id, team_id)): Path<(Uuid, Uuid)>,
) -> Result<Response, ApiError> {
    app.tournament(
        TournamentId(id),
        TournamentCommand::RemoveTeam {
            team_id: TeamId(team_id),
        },
    )
    .await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// Forfeit a team after the draft: the team withdraws, its pending matches are
/// conceded to the opponents and the bracket advances.
pub(crate) async fn forfeit_team(
    State(app): State<Arc<App>>,
    Path((id, team_id)): Path<(Uuid, Uuid)>,
) -> Result<Response, ApiError> {
    app.forfeit_team(TournamentId(id), TeamId(team_id)).await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}
