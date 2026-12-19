//! Match feature: start on a court, dispatch, score, correct, forfeit. Use cases
//! on [`App`]; the `match_cmd` dispatcher and shared read helpers stay on [`crate`].

use domain::ids::{CourtId, MatchId, TeamId, TournamentId};
use domain::matches::MatchCommand;
use domain::scheduling::{decide_dispatch, plan, SchedStatus};
use domain::score::{ScoringRule, SetScore};
use domain::tournament::TournamentCommand;

use crate::{App, AppError, DispatchReport};

impl App {
    /// Start a match on a court, refusing if another match is already in progress
    /// on that court (avoids two live matches on one terrain).
    ///
    /// # Errors
    /// Returns [`AppError`] if the court is busy, or on a command/store failure.
    pub async fn start_match(&self, match_id: MatchId, court_id: CourtId) -> Result<(), AppError> {
        self.refuse_closing_court(match_id, court_id).await?;
        let projection = self.match_projection_around(match_id).await?;
        let views = projection.views();
        if views.iter().any(|v| {
            v.court == Some(court_id) && v.status == SchedStatus::Playing && v.id != match_id
        }) {
            return Err(AppError::Command("terrain déjà occupé".into()));
        }
        // A team cannot play two matches at once: refuse if either side is
        // already on court in another live match.
        if let Some(me) = views.iter().find(|v| v.id == match_id) {
            let busy = views.iter().any(|v| {
                v.id != match_id
                    && v.status == SchedStatus::Playing
                    && (v.team_a == me.team_a
                        || v.team_a == me.team_b
                        || v.team_b == me.team_a
                        || v.team_b == me.team_b)
            });
            if busy {
                return Err(AppError::Command(
                    "une équipe joue déjà sur un autre terrain".into(),
                ));
            }
        }
        self.match_cmd(match_id, MatchCommand::Start { court_id })
            .await
            .map_err(|e| AppError::Command(e.to_string()))
    }

    /// Move a live match to another court (incident, better court freed up),
    /// refusing if another live match already occupies the target court.
    ///
    /// # Errors
    /// Returns [`AppError`] if the court is busy, the match is not in progress,
    /// or on a command/store failure.
    pub async fn move_match(&self, match_id: MatchId, court_id: CourtId) -> Result<(), AppError> {
        self.refuse_closing_court(match_id, court_id).await?;
        let projection = self.match_projection_around(match_id).await?;
        if projection.views().iter().any(|v| {
            v.court == Some(court_id) && v.status == SchedStatus::Playing && v.id != match_id
        }) {
            return Err(AppError::Command("terrain déjà occupé".into()));
        }
        self.match_cmd(match_id, MatchCommand::Move { court_id })
            .await
            .map_err(|e| AppError::Command(e.to_string()))?;
        self.close_freed_courts_around(match_id).await
    }

    /// Undo a mistaken start: a live match goes back to the pending queue and
    /// releases its court (e.g. it was dispatched onto a team already playing).
    ///
    /// # Errors
    /// Returns [`AppError`] if the match is not in progress, or on a store failure.
    pub async fn unstart_match(&self, match_id: MatchId) -> Result<(), AppError> {
        self.match_cmd(match_id, MatchCommand::Unstart)
            .await
            .map_err(|e| AppError::Command(e.to_string()))?;
        self.close_freed_courts_around(match_id).await
    }

    /// Close a court during the event: its live match, if any, goes back to the
    /// queue ahead of later matches, and dispatch stops using the court.
    ///
    /// # Errors
    /// Returns [`AppError`] if the tournament refuses (unknown or last court,
    /// finished tournament), or on a database / command failure.
    pub async fn close_court(
        &self,
        tournament_id: TournamentId,
        court_id: CourtId,
    ) -> Result<(), AppError> {
        self.tournament(tournament_id, TournamentCommand::CloseCourt { court_id })
            .await
            .map_err(|e| AppError::Command(e.to_string()))?;
        let projection = self.match_projection(tournament_id).await?;
        let stranded = projection.views().into_iter().filter(|view| {
            view.tournament == tournament_id
                && view.status == SchedStatus::Playing
                && view.court == Some(court_id)
        });
        for view in stranded {
            self.unstart_match(view.id).await?;
        }
        Ok(())
    }

    /// A team is late: the live match leaves its court and goes behind every
    /// waiting match, so the court takes the next one.
    ///
    /// # Errors
    /// Returns [`AppError`] if the match is not in progress, or on a store failure.
    pub async fn postpone_match(&self, match_id: MatchId) -> Result<(), AppError> {
        self.match_cmd(match_id, MatchCommand::Postpone)
            .await
            .map_err(|e| AppError::Command(e.to_string()))?;
        self.close_freed_courts_around(match_id).await
    }

    /// Close a court once its live match ends; a free court closes at once.
    /// Meanwhile the court takes no new match.
    ///
    /// # Errors
    /// Returns [`AppError`] if the tournament refuses (unknown or last open
    /// court, finished tournament), or on a database / command failure.
    pub async fn close_court_after_match(
        &self,
        tournament_id: TournamentId,
        court_id: CourtId,
    ) -> Result<(), AppError> {
        self.tournament(
            tournament_id,
            TournamentCommand::RequestCourtClosing { court_id },
        )
        .await
        .map_err(|e| AppError::Command(e.to_string()))?;
        self.close_freed_courts(tournament_id).await
    }

    /// Choose how strictly scores follow the BWF rules, at any time.
    ///
    /// # Errors
    /// Returns [`AppError`] on a database / command failure.
    pub async fn set_scoring_rule(
        &self,
        tournament_id: TournamentId,
        rule: ScoringRule,
    ) -> Result<(), AppError> {
        self.tournament(tournament_id, TournamentCommand::SetScoringRule { rule })
            .await
            .map_err(|e| AppError::Command(e.to_string()))
    }

    async fn scoring_rule_of(&self, match_id: MatchId) -> Result<ScoringRule, AppError> {
        let projection = self.match_projection_around(match_id).await?;
        let tournament_id = projection
            .get(match_id)
            .ok_or(AppError::NotFound("match"))?
            .tournament;
        Ok(self
            .tournament_view(tournament_id)
            .await?
            .map_or(ScoringRule::Bwf, |view| view.scoring_rule))
    }

    /// Keep a court that was set to close after its match.
    ///
    /// # Errors
    /// Returns [`AppError`] on a database / command failure.
    pub async fn cancel_court_closing(
        &self,
        tournament_id: TournamentId,
        court_id: CourtId,
    ) -> Result<(), AppError> {
        self.tournament(
            tournament_id,
            TournamentCommand::CancelCourtClosing { court_id },
        )
        .await
        .map_err(|e| AppError::Command(e.to_string()))
    }

    /// Close every court set to close that no live match holds any more.
    async fn close_freed_courts(&self, tournament_id: TournamentId) -> Result<(), AppError> {
        let closing = self
            .tournament_view(tournament_id)
            .await?
            .map(|view| view.closing_courts)
            .unwrap_or_default();
        if closing.is_empty() {
            return Ok(());
        }
        let views = self.match_projection(tournament_id).await?.views();
        for court_id in closing {
            let in_use = views
                .iter()
                .any(|view| view.court == Some(court_id) && view.status == SchedStatus::Playing);
            if !in_use {
                self.tournament(tournament_id, TournamentCommand::CloseCourt { court_id })
                    .await
                    .map_err(|e| AppError::Command(e.to_string()))?;
            }
        }
        Ok(())
    }

    async fn close_freed_courts_around(&self, match_id: MatchId) -> Result<(), AppError> {
        match self.tournament_of(match_id).await? {
            Some(tournament_id) => self.close_freed_courts(tournament_id).await,
            None => Ok(()),
        }
    }

    async fn refuse_closing_court(
        &self,
        match_id: MatchId,
        court_id: CourtId,
    ) -> Result<(), AppError> {
        let Some(tournament_id) = self.tournament_of(match_id).await? else {
            return Ok(());
        };
        let closing = self
            .tournament_view(tournament_id)
            .await?
            .is_some_and(|view| {
                !view.courts.contains(&court_id) || view.closing_courts.contains(&court_id)
            });
        if closing {
            return Err(AppError::Command("terrain fermé ou en fermeture".into()));
        }
        Ok(())
    }

    /// Scheduling process manager (pull-based): plan this tournament's courts and
    /// start the suggested next match on every free court. Forced back-to-back
    /// suggestions are left for manual confirmation.
    ///
    /// # Errors
    /// Returns [`AppError`] on a database, deserialization or command failure.
    pub async fn dispatch_courts(
        &self,
        tournament_id: TournamentId,
    ) -> Result<DispatchReport, AppError> {
        let courts = self.tournament_courts(tournament_id).await?;
        if courts.is_empty() {
            return Ok(DispatchReport::default());
        }
        let projection = self.match_projection(tournament_id).await?;
        let views: Vec<_> = projection
            .views()
            .into_iter()
            .filter(|v| v.tournament == tournament_id)
            .collect();

        let map = self.pool_court_map(tournament_id).await?;
        let decision = decide_dispatch(&plan(&views, &courts, &map), &views);

        let mut started = Vec::with_capacity(decision.to_start.len());
        for (match_id, court_id) in decision.to_start {
            self.match_cmd(match_id, MatchCommand::Start { court_id })
                .await
                .map_err(|e| AppError::Command(e.to_string()))?;
            started.push(match_id);
        }
        Ok(DispatchReport {
            started,
            resting: decision.resting,
        })
    }

    /// Record a set, then — for a bracket match — advance the draw so any match
    /// whose two teams are now known is scheduled immediately.
    ///
    /// # Errors
    /// Returns [`AppError`] on a command or database failure.
    pub async fn record_set(&self, match_id: MatchId, a: u8, b: u8) -> Result<(), AppError> {
        self.match_cmd(match_id, MatchCommand::RecordSet { a, b })
            .await
            .map_err(|e| AppError::Command(e.to_string()))?;
        self.after_match_end(match_id).await
    }

    /// End a match by forfeit / retirement (`winner` takes it), then advance the
    /// bracket if it was a bracket match.
    ///
    /// # Errors
    /// Returns [`AppError`] on a command or store failure.
    pub async fn concede_match(&self, match_id: MatchId, winner: TeamId) -> Result<(), AppError> {
        self.match_cmd(match_id, MatchCommand::Concede { winner })
            .await
            .map_err(|e| AppError::Command(e.to_string()))?;
        self.after_match_end(match_id).await
    }

    /// A match may have ended: advance the bracket for a bracket match, and
    /// close its court if it was set to close.
    async fn after_match_end(&self, match_id: MatchId) -> Result<(), AppError> {
        let projection = self.match_projection_around(match_id).await?;
        let Some(view) = projection.get(match_id) else {
            return Ok(());
        };
        if view.pool.is_none() {
            self.advance_bracket(view.tournament).await?;
        }
        self.close_freed_courts(view.tournament).await
    }

    /// Forfeit (withdraw) a whole team after the draft: record the forfeit badge
    /// on the tournament, then concede every not-yet-finished match the team is
    /// in (the opponent wins, keeping any sets already played) and advance the
    /// bracket so the draw moves on.
    ///
    /// # Errors
    /// Returns [`AppError`] if the tournament is still in draft, the team is
    /// unknown, or on a command / store failure.
    pub async fn forfeit_team(
        &self,
        tournament_id: TournamentId,
        team_id: TeamId,
    ) -> Result<(), AppError> {
        // Record the badge first — this validates phase + team membership.
        self.tournament(tournament_id, TournamentCommand::ForfeitTeam { team_id })
            .await
            .map_err(|e| AppError::Command(e.to_string()))?;

        // Concede each pending / in-progress match the team is part of.
        let to_concede: Vec<_> = self
            .match_projection(tournament_id)
            .await?
            .views()
            .into_iter()
            .filter(|v| {
                v.tournament == tournament_id
                    && v.status != SchedStatus::Done
                    && (v.team_a == team_id || v.team_b == team_id)
            })
            .collect();

        let mut touched_bracket = false;
        for v in to_concede {
            let winner = if v.team_a == team_id {
                v.team_b
            } else {
                v.team_a
            };
            self.match_cmd(v.id, MatchCommand::Concede { winner })
                .await
                .map_err(|e| AppError::Command(e.to_string()))?;
            if v.pool.is_none() {
                touched_bracket = true;
            }
        }
        if touched_bracket {
            self.advance_bracket(tournament_id).await?;
        }
        self.close_freed_courts(tournament_id).await
    }

    /// Record a live score from the board: a BWF-valid score follows the normal
    /// set-recording path. A non-BWF one is most likely a typo, so it is refused
    /// with [`AppError::NeedsConfirmation`]; once confirmed, it goes through
    /// [`App::submit_forced_score`].
    ///
    /// # Errors
    /// Returns [`AppError::NeedsConfirmation`] on a non-BWF score, or
    /// [`AppError`] on a command / store failure.
    pub async fn submit_score(&self, match_id: MatchId, a: u8, b: u8) -> Result<(), AppError> {
        if SetScore::new(a, b).is_err() {
            if self.scoring_rule_of(match_id).await? == ScoringRule::Free {
                return self.submit_forced_score(match_id, a, b).await;
            }
            return Err(AppError::NeedsConfirmation(
                "hors règles BWF ; le forcer termine le match (abandon ou score partiel)".into(),
            ));
        }
        self.record_set(match_id, a, b).await
    }

    /// Record a confirmed score as-is on a live match: a BWF-valid score is a
    /// normal set, an invalid one ends the match as a forced / partial score
    /// (flagged irregular). A finished match is corrected, never re-entered.
    ///
    /// # Errors
    /// Returns [`AppError`] if the match is already finished, on a tie, or on a
    /// command / store failure.
    pub async fn submit_forced_score(
        &self,
        match_id: MatchId,
        a: u8,
        b: u8,
    ) -> Result<(), AppError> {
        if SetScore::new(a, b).is_ok() {
            return self.record_set(match_id, a, b).await;
        }
        let projection = self.match_projection_around(match_id).await?;
        let view = projection
            .get(match_id)
            .ok_or(AppError::NotFound("match"))?;
        if view.status == SchedStatus::Done {
            return Err(AppError::Command(
                "match terminé : utiliser la correction du score".into(),
            ));
        }
        self.force_score(match_id, a, b).await
    }

    /// Correct a completed/live score. When the correction changes a bracket
    /// winner and started or finished matches downstream would be wiped, it is
    /// refused with [`AppError::NeedsConfirmation`]; once confirmed, it goes
    /// through [`App::resubmit_score_cascading`].
    ///
    /// # Errors
    /// Returns [`AppError::NeedsConfirmation`] when played matches would be
    /// lost, or [`AppError`] on a tie or a command / store failure.
    pub async fn resubmit_score(&self, match_id: MatchId, a: u8, b: u8) -> Result<(), AppError> {
        let wiped = self.played_matches_invalidated_by(match_id, a, b).await?;
        if wiped > 0 {
            return Err(AppError::NeedsConfirmation(format!(
                "cette correction change le vainqueur : {wiped} match(s) déjà commencé(s) ou joué(s) en aval seront supprimés"
            )));
        }
        self.resubmit_score_cascading(match_id, a, b).await
    }

    /// Correct a completed/live score (a BWF-valid score is a normal rescore,
    /// an invalid one is stored verbatim as a forced / partial score), then
    /// redraw the downstream bracket, wiping matches that no longer apply.
    ///
    /// # Errors
    /// Returns [`AppError`] on a tie, or on a command / store failure.
    pub async fn resubmit_score_cascading(
        &self,
        match_id: MatchId,
        a: u8,
        b: u8,
    ) -> Result<(), AppError> {
        let correction = if SetScore::new(a, b).is_ok() {
            MatchCommand::Rescore { a, b }
        } else {
            MatchCommand::ForceScore { a, b }
        };
        self.match_cmd(match_id, correction)
            .await
            .map_err(|e| AppError::Command(e.to_string()))?;
        let projection = self.match_projection_around(match_id).await?;
        let Some(view) = projection.get(match_id) else {
            return Ok(());
        };
        if view.pool.is_none() {
            self.reconcile_bracket(view.tournament).await?;
        }
        self.close_freed_courts(view.tournament).await
    }

    /// Store a non-BWF score verbatim (higher side wins), then advance the
    /// bracket if it was a bracket match.
    async fn force_score(&self, match_id: MatchId, a: u8, b: u8) -> Result<(), AppError> {
        self.match_cmd(match_id, MatchCommand::ForceScore { a, b })
            .await
            .map_err(|e| AppError::Command(e.to_string()))?;
        self.after_match_end(match_id).await
    }
}
