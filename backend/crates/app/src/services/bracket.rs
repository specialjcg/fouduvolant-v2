//! Bracket feature: draw, advance, reconcile and reset the elimination tree.
//! Use cases on [`App`]; shared read/store helpers live on the [`crate`] façade.

use std::collections::{HashMap, HashSet};

use cqrs_es::AggregateError;
use domain::bracket::{
    BracketCommand, BracketError, BracketKind, BracketNode, Entrant, build_bracket, spread_pools,
};
use domain::generation::round_robin_pairs;
use domain::ids::{MatchId, TeamId, TournamentId};
use domain::matches::MatchCommand;
use domain::scheduling::{MatchView, SchedStatus};
use domain::score::MatchFormat;
use domain::tournament::{Phase, TournamentCommand};

use crate::infrastructure::EventStore;
use crate::{App, AppError, BracketNodeView};

impl App {
    /// Draw the bracket from current pool standings: the top `per_pool` of each
    /// pool seed the main draw (rank-major, pools interleaved); the rest seed the
    /// consolation draw. Then schedules the first playable matches.
    ///
    /// Idempotent: re-running with unchanged seeds just advances; with changed
    /// seeds it wipes the stale draw and redraws.
    ///
    /// Asks for confirmation ([`AppError::NeedsConfirmation`]) while pool matches
    /// remain unplayed: the draw would rest on provisional standings.
    ///
    /// # Errors
    /// Returns [`AppError`] on unplayed pool matches, an out-of-range total, too
    /// few qualified teams or a store/command failure.
    pub async fn generate_bracket(
        &self,
        tournament_id: TournamentId,
        per_pool: usize,
        total_qualified: Option<usize>,
    ) -> Result<Vec<MatchId>, AppError> {
        let unplayed = self.unplayed_pool_matches(tournament_id).await?;
        if unplayed > 0 {
            return Err(AppError::NeedsConfirmation(format!(
                "{unplayed} match(s) de poule non joué(s) : le tableau partira d'un classement provisoire"
            )));
        }
        self.generate_bracket_from_current_standings(tournament_id, per_pool, total_qualified)
            .await
    }

    /// [`Self::generate_bracket`] without the unplayed-matches check: the
    /// organiser confirmed drawing from the current, possibly provisional, standings.
    ///
    /// # Errors
    /// Returns [`AppError`] on an out-of-range total, too few qualified teams or
    /// a store/command failure.
    pub async fn generate_bracket_from_current_standings(
        &self,
        tournament_id: TournamentId,
        per_pool: usize,
        total_qualified: Option<usize>,
    ) -> Result<Vec<MatchId>, AppError> {
        let created = self
            .draw_bracket(tournament_id, per_pool, total_qualified)
            .await?;
        self.enter_bracket_phase(tournament_id).await?;
        Ok(created)
    }

    /// Move a tournament still in its pool stage to the bracket stage; a redraw
    /// finds it already there and changes nothing.
    async fn enter_bracket_phase(&self, tournament_id: TournamentId) -> Result<(), AppError> {
        if self.phase(tournament_id).await? != Some(Phase::PoolPhase) {
            return Ok(());
        }
        self.tournament(tournament_id, TournamentCommand::StartBracketPhase)
            .await
            .map_err(|e| AppError::Command(e.to_string()))
    }

    /// Send a tournament whose bracket was wiped back to its pool stage.
    async fn reopen_pool_phase(&self, tournament_id: TournamentId) -> Result<(), AppError> {
        if self.phase(tournament_id).await? != Some(Phase::BracketPhase) {
            return Ok(());
        }
        self.tournament(tournament_id, TournamentCommand::ReopenPoolPhase)
            .await
            .map_err(|e| AppError::Command(e.to_string()))
    }

    async fn phase(&self, tournament_id: TournamentId) -> Result<Option<Phase>, AppError> {
        Ok(self
            .tournament_view(tournament_id)
            .await?
            .map(|view| view.phase))
    }

    async fn draw_bracket(
        &self,
        tournament_id: TournamentId,
        per_pool: usize,
        total_qualified: Option<usize>,
    ) -> Result<Vec<MatchId>, AppError> {
        let forfeited: HashSet<TeamId> = self
            .tournament_view(tournament_id)
            .await?
            .map(|view| {
                view.teams
                    .iter()
                    .filter(|team| team.forfeited)
                    .map(|team| team.id)
                    .collect()
            })
            .unwrap_or_default();
        let standings = self.standings(tournament_id).await?;
        let mut main: Vec<(u32, usize, TeamId)> = Vec::new();
        let mut cons: Vec<ConsEntry> = Vec::new();
        for (pool_idx, ps) in standings.iter().enumerate() {
            for row in &ps.rows {
                if (row.rank as usize) <= per_pool {
                    main.push((row.rank, pool_idx, row.team));
                } else {
                    cons.push((row.rank, pool_idx, row.team, row.wins, row.diff));
                }
            }
        }
        if let Some(total) = total_qualified {
            let still_playing = main
                .iter()
                .map(|entry| entry.2)
                .chain(cons.iter().map(|entry| entry.2))
                .filter(|team| !forfeited.contains(team))
                .count();
            check_total_qualified(total, main.len(), still_playing)?;
            promote_best_remaining(&mut main, &mut cons, total);
        }
        // Rank-major ordering keeps pools apart in the seeding.
        main.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
        cons.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
        let entrant = |rank: u32, pool_idx: usize, team: TeamId| Entrant {
            team,
            tier: rank,
            pool: pool_idx + 1,
        };
        let main_entrants: Vec<Entrant> =
            main.into_iter().map(|(r, p, t)| entrant(r, p, t)).collect();
        let cons_entrants: Vec<Entrant> = cons
            .into_iter()
            .map(|(r, p, t, _, _)| entrant(r, p, t))
            .collect();
        // Same-pool teams meet as late as the draw allows.
        let main_seeds = spread_pools(&main_entrants);
        let consolation_seeds = spread_pools(&cons_entrants);

        if main_seeds.len() < 2 {
            return Err(AppError::Command(
                "il faut au moins deux équipes qualifiées".into(),
            ));
        }

        // Compare freshly-computed seeds with the stored draw: identical → keep
        // (just advance); different → the stored draw is stale, wipe it (incl.
        // already-scored garbage) and redraw.
        if let Some((old_main, old_cons)) = self.bracket_seeds(tournament_id).await? {
            if old_main == main_seeds && old_cons == consolation_seeds {
                return self.advance_bracket(tournament_id).await;
            }
            let finals: Vec<MatchView> = self
                .match_projection(tournament_id)
                .await?
                .views()
                .into_iter()
                .filter(|v| v.tournament == tournament_id && v.pool.is_none())
                .collect();
            for v in &finals {
                self.delete_match(v.id).await?;
            }
            self.delete_bracket(tournament_id).await?;
        }

        match self
            .bracket(
                tournament_id,
                BracketCommand::Draw {
                    main_seeds,
                    consolation_seeds,
                },
            )
            .await
        {
            Ok(()) => {}
            // Already drawn (race) → fall through and just advance.
            Err(AggregateError::UserError(BracketError::AlreadyDrawn)) => {}
            Err(e) => return Err(AppError::Command(e.to_string())),
        }

        self.advance_bracket(tournament_id).await
    }

    /// Schedule every bracket match whose teams are now known and not yet
    /// scheduled, conceding at once any match a forfeited team is drawn into
    /// (which may in turn make further matches known). Pull-based, idempotent —
    /// safe to call after each result.
    ///
    /// # Errors
    /// Returns [`AppError`] on a store or command failure.
    pub async fn advance_bracket(
        &self,
        tournament_id: TournamentId,
    ) -> Result<Vec<MatchId>, AppError> {
        let mut created = Vec::new();
        loop {
            created.extend(self.schedule_known_bracket_matches(tournament_id).await?);
            if !self
                .concede_forfeited_bracket_matches(tournament_id)
                .await?
            {
                return Ok(created);
            }
        }
    }

    /// Concede every unfinished bracket match involving a forfeited team to
    /// its opponent. Returns whether anything was conceded.
    async fn concede_forfeited_bracket_matches(
        &self,
        tournament_id: TournamentId,
    ) -> Result<bool, AppError> {
        let Some(view) = self.tournament_view(tournament_id).await? else {
            return Ok(false);
        };
        let forfeited: HashSet<TeamId> = view
            .teams
            .iter()
            .filter(|t| t.forfeited)
            .map(|t| t.id)
            .collect();
        if forfeited.is_empty() {
            return Ok(false);
        }
        let walkovers: Vec<(MatchId, TeamId)> = self
            .match_projection(tournament_id)
            .await?
            .views()
            .into_iter()
            .filter(|v| {
                v.tournament == tournament_id && v.pool.is_none() && v.status != SchedStatus::Done
            })
            .filter_map(|v| {
                if forfeited.contains(&v.team_a) {
                    Some((v.id, v.team_b))
                } else if forfeited.contains(&v.team_b) {
                    Some((v.id, v.team_a))
                } else {
                    None
                }
            })
            .collect();
        for &(match_id, winner) in &walkovers {
            self.match_cmd(match_id, MatchCommand::Concede { winner })
                .await
                .map_err(|e| AppError::Command(e.to_string()))?;
        }
        Ok(!walkovers.is_empty())
    }

    async fn schedule_known_bracket_matches(
        &self,
        tournament_id: TournamentId,
    ) -> Result<Vec<MatchId>, AppError> {
        let Some((main_seeds, consolation_seeds)) = self.bracket_seeds(tournament_id).await? else {
            return Ok(Vec::new());
        };
        let Some(view) = self.tournament_view(tournament_id).await? else {
            return Ok(Vec::new());
        };

        let bracket_matches: Vec<MatchView> = self
            .match_projection(tournament_id)
            .await?
            .views()
            .into_iter()
            .filter(|v| v.tournament == tournament_id && v.pool.is_none())
            .collect();

        let unordered = |a: TeamId, b: TeamId| if a <= b { (a, b) } else { (b, a) };
        let results: Vec<(TeamId, TeamId, TeamId)> = bracket_matches
            .iter()
            .filter_map(|v| v.winner.map(|w| (v.team_a, v.team_b, w)))
            .collect();
        let mut existing: HashSet<(TeamId, TeamId)> = bracket_matches
            .iter()
            .map(|v| unordered(v.team_a, v.team_b))
            .collect();

        let tree = build_bracket(&main_seeds, &consolation_seeds, &results);
        // Largest round per bracket (final), to turn a round into a team count.
        let max_round_of = |kind: BracketKind| {
            tree.iter()
                .filter(|n| n.kind == kind && n.round != 0 && n.round != 255)
                .map(|n| n.round)
                .max()
                .unwrap_or(1)
        };
        let (max_main, max_cons) = (
            max_round_of(BracketKind::Main),
            max_round_of(BracketKind::Consolation),
        );
        let format_of = |node: &BracketNode| -> MatchFormat {
            let max_r = if node.kind == BracketKind::Main {
                max_main
            } else {
                max_cons
            };
            let size: u16 = match node.round {
                0 => 1u16 << max_r,
                255 => 2,
                r => 1u16 << (max_r - r + 1),
            };
            view.bracket_round_formats
                .get(&size)
                .copied()
                .unwrap_or(view.bracket_format)
        };

        let mut created = Vec::new();
        for node in &tree {
            if !node.is_playable() {
                continue;
            }
            let (a, b) = (
                node.team_a.expect("playable has team_a"),
                node.team_b.expect("playable has team_b"),
            );
            if !existing.insert(unordered(a, b)) {
                continue;
            }
            let match_id = MatchId::new();
            self.match_cmd(
                match_id,
                MatchCommand::Schedule {
                    match_id,
                    tournament_id,
                    format: format_of(node),
                    team_a: a,
                    team_b: b,
                    pool_id: None,
                },
            )
            .await
            .map_err(|e| AppError::Command(e.to_string()))?;
            created.push(match_id);
        }
        Ok(created)
    }

    /// Reset the whole bracket: drop every finals match (main + consolation) and
    /// the draw itself, returning to the "not drawn" state. Pools untouched.
    ///
    /// # Errors
    /// Returns [`AppError`] on a store failure.
    pub async fn reset_bracket(&self, tournament_id: TournamentId) -> Result<(), AppError> {
        let finals: Vec<MatchView> = self
            .match_projection(tournament_id)
            .await?
            .views()
            .into_iter()
            .filter(|v| v.tournament == tournament_id && v.pool.is_none())
            .collect();
        for v in &finals {
            self.delete_match(v.id).await?;
        }
        self.delete_bracket(tournament_id).await?;
        self.reopen_pool_phase(tournament_id).await
    }

    /// Reset a single bracket match so it can be replayed: drop its stream then
    /// reconcile (it is re-created fresh; downstream matches that used its result
    /// are dropped). Pool matches are rejected.
    ///
    /// # Errors
    /// Returns [`AppError`] if the match is unknown, is a pool match, or fails.
    pub async fn reset_bracket_match(&self, match_id: MatchId) -> Result<(), AppError> {
        let Some(view) = self
            .match_projection_around(match_id)
            .await?
            .get(match_id)
            .cloned()
        else {
            return Err(AppError::NotFound("match"));
        };
        if view.pool.is_some() {
            return Err(AppError::Command(
                "seul un match de bracket peut être réinitialisé".into(),
            ));
        }
        self.delete_match(match_id).await?;
        self.reconcile_bracket(view.tournament).await?;
        Ok(())
    }

    /// Drop bracket matches whose pairing is no longer part of the recomputed
    /// tree (e.g. after a re-score flipped an earlier-round winner), then
    /// re-advance to schedule the correct matches.
    pub(crate) async fn reconcile_bracket(
        &self,
        tournament_id: TournamentId,
    ) -> Result<(), AppError> {
        let Some((main_seeds, consolation_seeds)) = self.bracket_seeds(tournament_id).await? else {
            return Ok(());
        };
        let bracket_matches = self.bracket_matches(tournament_id).await?;
        let results = bracket_results(&bracket_matches, None);
        for stale in stale_matches(&main_seeds, &consolation_seeds, &bracket_matches, &results) {
            self.delete_match(stale.id).await?;
        }
        self.advance_bracket(tournament_id).await?;
        Ok(())
    }

    /// How many started or finished bracket matches would be wiped if
    /// `match_id` were re-scored `a`-`b` (higher side wins). `0` for a pool
    /// match or a correction that keeps the same winner.
    pub(crate) async fn played_matches_invalidated_by(
        &self,
        match_id: MatchId,
        a: u8,
        b: u8,
    ) -> Result<usize, AppError> {
        let projection = self.match_projection_around(match_id).await?;
        let Some(target) = projection.get(match_id) else {
            return Ok(0);
        };
        let new_winner = if a > b { target.team_a } else { target.team_b };
        if target.pool.is_some() || a == b || target.winner == Some(new_winner) {
            return Ok(0);
        }
        let Some((main_seeds, consolation_seeds)) = self.bracket_seeds(target.tournament).await?
        else {
            return Ok(0);
        };
        let bracket_matches = self.bracket_matches(target.tournament).await?;
        let results = bracket_results(&bracket_matches, Some((match_id, new_winner)));
        Ok(
            stale_matches(&main_seeds, &consolation_seeds, &bracket_matches, &results)
                .filter(|v| v.status != SchedStatus::Pending)
                .count(),
        )
    }

    /// Pool matches still to be played: a full round robin per pool, minus the
    /// pool matches already finished (played or conceded).
    async fn unplayed_pool_matches(&self, tournament_id: TournamentId) -> Result<usize, AppError> {
        let view = self
            .tournament_view(tournament_id)
            .await?
            .ok_or(AppError::NotFound("tournoi"))?;
        let expected: usize = view
            .pools
            .iter()
            .map(|pool| round_robin_pairs(&pool.teams).len())
            .sum();
        let finished = self
            .match_projection(tournament_id)
            .await?
            .views()
            .iter()
            .filter(|view| view.pool.is_some() && view.status == SchedStatus::Done)
            .count();
        Ok(expected.saturating_sub(finished))
    }

    async fn bracket_matches(
        &self,
        tournament_id: TournamentId,
    ) -> Result<Vec<MatchView>, AppError> {
        Ok(self
            .match_projection(tournament_id)
            .await?
            .views()
            .into_iter()
            .filter(|v| v.tournament == tournament_id && v.pool.is_none())
            .collect())
    }

    /// The bracket tree (main + consolation) with team names resolved.
    ///
    /// # Errors
    /// Returns [`AppError`] on a store or deserialization failure.
    pub async fn bracket_view(
        &self,
        tournament_id: TournamentId,
    ) -> Result<Vec<BracketNodeView>, AppError> {
        let Some((main_seeds, consolation_seeds)) = self.bracket_seeds(tournament_id).await? else {
            return Ok(Vec::new());
        };
        let names: HashMap<TeamId, String> = self
            .tournament_view(tournament_id)
            .await?
            .map(|v| v.teams.into_iter().map(|t| (t.id, t.name)).collect())
            .unwrap_or_default();
        let name = |t: Option<TeamId>| t.and_then(|id| names.get(&id).cloned());

        let bracket_matches: Vec<MatchView> = self
            .match_projection(tournament_id)
            .await?
            .views()
            .into_iter()
            .filter(|v| v.tournament == tournament_id && v.pool.is_none())
            .collect();
        let unordered = |a: TeamId, b: TeamId| if a <= b { (a, b) } else { (b, a) };
        let results: Vec<(TeamId, TeamId, TeamId)> = bracket_matches
            .iter()
            .filter_map(|v| v.winner.map(|w| (v.team_a, v.team_b, w)))
            .collect();
        // Index the materialized matches by team pair so each playable node can
        // carry its match id + live score for inline entry in the bracket box.
        let by_pair: HashMap<(TeamId, TeamId), &MatchView> = bracket_matches
            .iter()
            .map(|v| (unordered(v.team_a, v.team_b), v))
            .collect();

        Ok(build_bracket(&main_seeds, &consolation_seeds, &results)
            .into_iter()
            .map(|n| {
                let m = match (n.team_a, n.team_b) {
                    (Some(a), Some(b)) => by_pair.get(&unordered(a, b)).copied(),
                    _ => None,
                };
                BracketNodeView {
                    kind: n.kind,
                    round: n.round,
                    index: n.index,
                    team_a: name(n.team_a),
                    team_b: name(n.team_b),
                    winner: name(n.winner),
                    feeds: n.feeds,
                    match_id: m.map(|v| v.id),
                    points_a: m.map(|v| v.points_a).unwrap_or(0),
                    points_b: m.map(|v| v.points_b).unwrap_or(0),
                    sets: m.map(|v| v.sets.clone()).unwrap_or_default(),
                    irregular: m.is_some_and(|v| v.irregular),
                }
            })
            .collect())
    }

    /// Replay the bracket aggregate's draw, if any.
    pub(crate) async fn bracket_seeds(
        &self,
        tournament_id: TournamentId,
    ) -> Result<Option<(Vec<TeamId>, Vec<TeamId>)>, AppError> {
        let mut seeds = None;
        for payload in self
            .db
            .events_for("Bracket", &tournament_id.to_string())
            .await?
        {
            let domain::bracket::BracketEvent::Drawn {
                main_seeds,
                consolation_seeds,
            } = serde_json::from_value(payload)?;
            seeds = Some((main_seeds, consolation_seeds));
        }
        Ok(seeds)
    }

    /// Hard-delete a tournament's bracket draw so it can be re-seeded.
    pub(crate) async fn delete_bracket(&self, tournament_id: TournamentId) -> Result<(), AppError> {
        self.db
            .delete_aggregate("Bracket", &tournament_id.to_string())
            .await
    }
}

/// A non-qualified team: (rank, pool index, team, wins, points diff).
/// Wins/diff carry the cross-pool comparison for the best-remaining top-up.
type ConsEntry = (u32, usize, TeamId, u32, i32);

/// Top up `main` to `total` teams with the best of `cons` across pools
/// (the old app's "meilleurs 2e/3e"): better in-pool rank first, then more
/// wins, then better points diff; pool index last for determinism (never
/// tied — one team per (pool, rank)). `total` only ever ADDS teams: when it
/// is at or below the top-N count it is a no-op, never a truncation.
/// Decided bracket results, with `overridden` (a match and its new winner)
/// replacing what the store holds.
fn bracket_results(
    bracket_matches: &[MatchView],
    overridden: Option<(MatchId, TeamId)>,
) -> Vec<(TeamId, TeamId, TeamId)> {
    bracket_matches
        .iter()
        .filter_map(|v| {
            let winner = match overridden {
                Some((id, winner)) if id == v.id => Some(winner),
                _ => v.winner,
            };
            winner.map(|w| (v.team_a, v.team_b, w))
        })
        .collect()
}

/// Bracket matches whose pairing no longer appears in the tree rebuilt from
/// `results`.
fn stale_matches<'m>(
    main_seeds: &[TeamId],
    consolation_seeds: &[TeamId],
    bracket_matches: &'m [MatchView],
    results: &[(TeamId, TeamId, TeamId)],
) -> impl Iterator<Item = &'m MatchView> {
    let unordered = |x: TeamId, y: TeamId| if x <= y { (x, y) } else { (y, x) };
    let valid: HashSet<(TeamId, TeamId)> = build_bracket(main_seeds, consolation_seeds, results)
        .into_iter()
        .filter_map(|n| match (n.team_a, n.team_b) {
            (Some(x), Some(y)) => Some(unordered(x, y)),
            _ => None,
        })
        .collect();
    bracket_matches
        .iter()
        .filter(move |v| !valid.contains(&unordered(v.team_a, v.team_b)))
}

/// A repêchage total must lie between the teams already qualified per pool
/// and the teams still in the tournament.
fn check_total_qualified(
    total: usize,
    qualified_per_pool: usize,
    still_playing: usize,
) -> Result<(), AppError> {
    if (qualified_per_pool..=still_playing).contains(&total) {
        return Ok(());
    }
    Err(AppError::Command(format!(
        "total de qualifiés entre {qualified_per_pool} et {still_playing}"
    )))
}

fn promote_best_remaining(
    main: &mut Vec<(u32, usize, TeamId)>,
    cons: &mut Vec<ConsEntry>,
    total: usize,
) {
    let missing = total.saturating_sub(main.len()).min(cons.len());
    if missing == 0 {
        return;
    }
    cons.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(b.3.cmp(&a.3))
            .then(b.4.cmp(&a.4))
            .then(a.1.cmp(&b.1))
    });
    for (rank, pool_idx, team, _, _) in cons.drain(..missing) {
        main.push((rank, pool_idx, team));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tid(n: u8) -> TeamId {
        TeamId(uuid::Uuid::from_u128(u128::from(n)))
    }

    #[test]
    fn total_between_qualified_and_still_playing_is_accepted() {
        assert!(check_total_qualified(4, 4, 6).is_ok());
        assert!(check_total_qualified(6, 4, 6).is_ok());
    }

    #[test]
    fn total_below_the_qualified_per_pool_is_refused() {
        let refused = check_total_qualified(3, 4, 6);

        assert!(
            matches!(refused, Err(AppError::Command(m)) if m == "total de qualifiés entre 4 et 6")
        );
    }

    #[test]
    fn total_above_the_teams_still_playing_is_refused() {
        assert!(check_total_qualified(7, 4, 6).is_err());
    }

    #[test]
    fn promotes_best_thirds_by_wins_then_diff() {
        // 2 qualified, target 4: the two best 3rds (by wins, then diff) move up.
        let mut main = vec![(1, 0, tid(1)), (1, 1, tid(2))];
        let mut cons = vec![
            (3, 0, tid(3), 1, -2),
            (3, 1, tid(4), 2, 5),
            (3, 2, tid(5), 1, 3),
            (4, 0, tid(6), 3, 10), // worse rank never beats a better rank
        ];
        promote_best_remaining(&mut main, &mut cons, 4);
        let promoted: Vec<TeamId> = main[2..].iter().map(|e| e.2).collect();
        assert_eq!(promoted, vec![tid(4), tid(5)]);
        assert_eq!(
            cons.iter().map(|e| e.2).collect::<Vec<_>>(),
            vec![tid(3), tid(6)]
        );
    }

    #[test]
    fn total_at_or_below_topn_is_a_noop() {
        let mut main = vec![(1, 0, tid(1)), (1, 1, tid(2))];
        let mut cons = vec![(2, 0, tid(3), 1, 0)];
        promote_best_remaining(&mut main, &mut cons, 2);
        assert_eq!(main.len(), 2);
        assert_eq!(cons.len(), 1);
    }

    #[test]
    fn total_beyond_available_takes_everyone() {
        let mut main = vec![(1, 0, tid(1))];
        let mut cons = vec![(2, 0, tid(2), 0, 0)];
        promote_best_remaining(&mut main, &mut cons, 10);
        assert_eq!(main.len(), 2);
        assert!(cons.is_empty());
    }
}
