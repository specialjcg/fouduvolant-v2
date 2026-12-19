//! Board feature: the live court board and the per-court forecast. Use cases on
//! [`App`]; the read folds (`tournament_courts`, …) stay on [`crate`].

use std::collections::HashMap;

use domain::ids::{CourtId, MatchId, TeamId, TournamentId};
use domain::scheduling::{forecast, plan, CourtPlan, MatchView, SchedStatus};

use crate::infrastructure::EventStore;
use crate::{App, AppError, BoardView, ForecastCourt, ForecastMatch, MATCH_MINUTES};

impl App {
    /// Build the live board (court plans + match views) for a tournament.
    ///
    /// # Errors
    /// Returns [`AppError`] on a database or deserialization failure.
    pub async fn board(&self, tournament_id: TournamentId) -> Result<BoardView, AppError> {
        let view = self.tournament_view(tournament_id).await?;
        let all_courts = view
            .as_ref()
            .map(|view| view.courts.clone())
            .unwrap_or_default();
        let closing = view.map(|view| view.closing_courts).unwrap_or_default();
        let courts: Vec<_> = all_courts
            .iter()
            .copied()
            .filter(|court| !closing.contains(court))
            .collect();
        // Start times come from the event store's created_at (the pure event
        // fold has no clock); only live matches show the chrono.
        let start_times: HashMap<String, i64> = self
            .db
            .match_start_times(&tournament_id.to_string())
            .await?
            .into_iter()
            .collect();
        let matches: Vec<MatchView> = self
            .match_projection(tournament_id)
            .await?
            .views()
            .into_iter()
            .map(|mut v| {
                if v.status == domain::scheduling::SchedStatus::Playing {
                    v.started_at = start_times.get(&v.id.to_string()).copied();
                }
                v
            })
            .collect();
        let map = self.pool_court_map(tournament_id).await?;
        let mut plans = plan(&matches, &courts, &map);
        plans.extend(
            closing
                .into_iter()
                .map(|court| closing_lane(court, &matches)),
        );
        plans.sort_by_key(|lane| all_courts.iter().position(|court| *court == lane.court));
        Ok(BoardView {
            courts: plans,
            matches,
        })
    }

    /// Full per-court forecast (prévisionnel) with names and estimated times.
    ///
    /// # Errors
    /// Returns [`AppError`] on a store or deserialization failure.
    pub async fn schedule(
        &self,
        tournament_id: TournamentId,
    ) -> Result<Vec<ForecastCourt>, AppError> {
        let courts = self.tournament_courts(tournament_id).await?;
        let map = self.pool_court_map(tournament_id).await?;
        let views: Vec<MatchView> = self
            .match_projection(tournament_id)
            .await?
            .views()
            .into_iter()
            .collect();
        let by_id: HashMap<MatchId, MatchView> = views.iter().map(|v| (v.id, v.clone())).collect();

        let (team_names, pool_names) = match self.tournament_view(tournament_id).await? {
            Some(view) => (
                view.teams
                    .iter()
                    .map(|t| (t.id, t.name.clone()))
                    .collect::<HashMap<_, _>>(),
                view.pools
                    .iter()
                    .map(|p| (p.id, p.name.clone()))
                    .collect::<HashMap<_, _>>(),
            ),
            None => Default::default(),
        };
        let name = |id: TeamId| team_names.get(&id).cloned().unwrap_or_default();

        Ok(forecast(&views, &courts, &map)
            .into_iter()
            .map(|(court, ids)| ForecastCourt {
                court,
                matches: {
                    // ETA counts only the matches still to play: a finished
                    // match no longer occupies a slot in front of the queue.
                    let mut ahead: u32 = 0;
                    ids.into_iter()
                        .filter_map(|id| by_id.get(&id).map(|v| (id, v)))
                        .map(|(id, v)| {
                            let eta_min = if v.status == domain::scheduling::SchedStatus::Done {
                                0
                            } else {
                                let eta = ahead * MATCH_MINUTES;
                                ahead += 1;
                                eta
                            };
                            ForecastMatch {
                                id,
                                team_a: name(v.team_a),
                                team_b: name(v.team_b),
                                pool: v.pool.and_then(|p| pool_names.get(&p).cloned()),
                                status: v.status,
                                points_a: v.points_a,
                                points_b: v.points_b,
                                eta_min,
                            }
                        })
                        .collect()
                },
            })
            .collect())
    }
}

/// A court set to close, shown with its live match until it ends; it gets no
/// next match.
fn closing_lane(court: CourtId, matches: &[MatchView]) -> CourtPlan {
    CourtPlan {
        court,
        current: matches
            .iter()
            .find(|m| m.court == Some(court) && m.status == SchedStatus::Playing)
            .map(|m| m.id),
        next: None,
        previews: Vec::new(),
    }
}
