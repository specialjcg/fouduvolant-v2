use super::*;

/// Most courts a tournament can declare: well above the largest halls, low
/// enough to catch a typo.
pub const MAX_COURTS: usize = 40;

/// Fewest teams in a pool: one team alone would play no match.
pub const MIN_POOL_TEAMS: usize = 2;

/// Lifecycle phase of a tournament.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Phase {
    /// No `Create` event applied yet.
    #[default]
    NotCreated,
    /// Setup: registering teams, forming pools, declaring courts.
    Draft,
    /// Pool (group) stage in progress.
    PoolPhase,
    /// Elimination bracket stage in progress.
    BracketPhase,
    /// Tournament finished.
    Done,
}

/// A pool (group-stage group) and its members.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pool {
    /// Pool identity.
    pub id: PoolId,
    /// Display name (e.g. "Poule 1").
    pub name: String,
    /// Teams assigned to this pool.
    pub teams: Vec<TeamId>,
}

/// The tournament aggregate state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Tournament {
    pub(super) phase: Phase,
    name: String,
    teams: Vec<TeamId>,
    /// Comparison key ([`name_key`]) of each team's current name.
    #[serde(default)]
    team_name_keys: std::collections::HashMap<TeamId, String>,
    /// Teams that forfeited after the draft (kept in `teams`; badged out).
    forfeited: Vec<TeamId>,
    pools: Vec<Pool>,
    courts: Vec<CourtId>,
    /// Courts that close once their live match ends.
    #[serde(default)]
    closing: Vec<CourtId>,
    #[serde(default)]
    scoring_rule: ScoringRule,
    pool_courts: Vec<(PoolId, CourtId)>,
    pool_format: MatchFormat,
    pub(super) bracket_format: MatchFormat,
    /// Per-round bracket format override, keyed by the number of teams in the
    /// round (2 = final, 4 = semis, 8 = quarters, 16 = round of 16, …). Rounds
    /// not present fall back to `bracket_format`.
    bracket_round_formats: std::collections::HashMap<u16, MatchFormat>,
}

impl Aggregate for Tournament {
    const TYPE: &'static str = "Tournament";
    type Command = TournamentCommand;
    type Event = TournamentEvent;
    type Error = TournamentError;
    type Services = ();

    async fn handle(
        &mut self,
        command: Self::Command,
        _services: &Self::Services,
        sink: &EventSink<Self>,
    ) -> Result<(), Self::Error> {
        use TournamentCommand as C;
        use TournamentError as E;

        match command {
            C::Create {
                tournament_id,
                name,
                pool_format,
                bracket_format,
            } => {
                if self.phase != Phase::NotCreated {
                    return Err(E::AlreadyCreated);
                }
                sink.write(
                    TournamentEvent::Created {
                        tournament_id,
                        name: name.into(),
                        pool_format,
                        bracket_format,
                    },
                    self,
                )
                .await;
            }

            C::RegisterTeam {
                team_id,
                name,
                player1,
                player2,
            } => {
                self.require_draft()?;
                if self.teams.contains(&team_id) {
                    return Err(E::DuplicateTeam);
                }
                if self.name_taken(&name, None) {
                    return Err(E::DuplicateTeamName);
                }
                sink.write(
                    TournamentEvent::TeamRegistered {
                        team_id,
                        name: name.into(),
                        player1,
                        player2,
                    },
                    self,
                )
                .await;
            }

            C::RegisterLateTeam {
                team_id,
                name,
                player1,
                player2,
                pool_id,
            } => {
                if self.phase != Phase::PoolPhase {
                    return Err(E::NotInPoolPhase);
                }
                if !self.pools.iter().any(|pool| pool.id == pool_id) {
                    return Err(E::UnknownPool);
                }
                if self.teams.contains(&team_id) {
                    return Err(E::DuplicateTeam);
                }
                if self.name_taken(&name, None) {
                    return Err(E::DuplicateTeamName);
                }
                sink.write(
                    TournamentEvent::TeamRegistered {
                        team_id,
                        name: name.into(),
                        player1,
                        player2,
                    },
                    self,
                )
                .await;
                sink.write(TournamentEvent::TeamJoinedPool { team_id, pool_id }, self)
                    .await;
            }

            C::EditTeam {
                team_id,
                name,
                player1,
                player2,
            } => {
                // No phase guard on purpose: fixing a typo must stay possible
                // after the draw. Everything references the TeamId.
                if !self.teams.contains(&team_id) {
                    return Err(E::UnknownTeam);
                }
                if self.name_taken(&name, Some(team_id)) {
                    return Err(E::DuplicateTeamName);
                }
                sink.write(
                    TournamentEvent::TeamEdited {
                        team_id,
                        name: name.into(),
                        player1,
                        player2,
                    },
                    self,
                )
                .await;
            }

            C::RemoveTeam { team_id } => {
                self.require_draft()?;
                if !self.teams.contains(&team_id) {
                    return Err(E::UnknownTeam);
                }
                sink.write(TournamentEvent::TeamRemoved { team_id }, self)
                    .await;
            }

            C::ForfeitTeam { team_id } => {
                if self.phase == Phase::Draft {
                    return Err(E::CannotForfeitInDraft);
                }
                if !self.teams.contains(&team_id) {
                    return Err(E::UnknownTeam);
                }
                // Idempotent: a second forfeit is a no-op.
                if !self.forfeited.contains(&team_id) {
                    sink.write(TournamentEvent::TeamForfeited { team_id }, self)
                        .await;
                }
            }

            C::GeneratePools { pools } => {
                self.require_draft()?;
                self.validate_pools(&pools)?;
                sink.write(TournamentEvent::PoolsGenerated { pools }, self)
                    .await;
            }

            C::SetBracketFormat { format } => {
                sink.write(TournamentEvent::BracketFormatSet { format }, self)
                    .await;
            }

            C::SetBracketRoundFormat { round_size, format } => {
                sink.write(
                    TournamentEvent::BracketRoundFormatSet { round_size, format },
                    self,
                )
                .await;
            }

            C::ConfigureCourts { courts } => {
                self.require_draft()?;
                if courts.is_empty() {
                    return Err(E::InvalidCourts("au moins un terrain est requis"));
                }
                if courts.len() > MAX_COURTS {
                    return Err(E::TooManyCourts);
                }
                let mut seen = courts.clone();
                seen.sort();
                seen.dedup();
                if seen.len() != courts.len() {
                    return Err(E::InvalidCourts("terrain en double"));
                }
                sink.write(TournamentEvent::CourtsConfigured { courts }, self)
                    .await;
            }

            C::AddCourt { court_id } => {
                match self.phase {
                    Phase::NotCreated => return Err(E::NotCreated),
                    Phase::Done => return Err(E::TournamentFinished),
                    Phase::Draft | Phase::PoolPhase | Phase::BracketPhase => {}
                }
                if self.courts.contains(&court_id) {
                    return Err(E::InvalidCourts("terrain en double"));
                }
                if self.courts.len() >= MAX_COURTS {
                    return Err(E::TooManyCourts);
                }
                sink.write(TournamentEvent::CourtAdded { court_id }, self)
                    .await;
            }

            C::CloseCourt { court_id } => {
                self.require_court_can_go(court_id)?;
                sink.write(TournamentEvent::CourtClosed { court_id }, self)
                    .await;
            }

            C::RequestCourtClosing { court_id } => {
                self.require_court_can_go(court_id)?;
                if !self.closing.contains(&court_id) {
                    sink.write(TournamentEvent::CourtClosingRequested { court_id }, self)
                        .await;
                }
            }

            C::CancelCourtClosing { court_id } => {
                if self.closing.contains(&court_id) {
                    sink.write(TournamentEvent::CourtClosingCancelled { court_id }, self)
                        .await;
                }
            }

            C::SetScoringRule { rule } => {
                if self.phase == Phase::NotCreated {
                    return Err(E::NotCreated);
                }
                if self.scoring_rule != rule {
                    sink.write(TournamentEvent::ScoringRuleSet { rule }, self)
                        .await;
                }
            }

            C::AssignPoolCourt { pool_id, court_id } => {
                if self.phase != Phase::Draft && self.phase != Phase::PoolPhase {
                    return Err(E::CannotAssign(
                        "seulement en préparation ou en phase de poules",
                    ));
                }
                if !self.pools.iter().any(|p| p.id == pool_id) {
                    return Err(E::CannotAssign("poule inconnue"));
                }
                if !self.courts.contains(&court_id) {
                    return Err(E::CannotAssign("terrain inconnu"));
                }
                sink.write(
                    TournamentEvent::PoolCourtAssigned { pool_id, court_id },
                    self,
                )
                .await;
            }

            C::StartPoolPhase => {
                self.require_draft()?;
                if self.pools.is_empty() {
                    return Err(E::CannotStartPoolPhase("aucune poule"));
                }
                if self.courts.is_empty() {
                    return Err(E::CannotStartPoolPhase("aucun terrain"));
                }
                if !self.every_team_is_pooled() {
                    return Err(E::CannotStartPoolPhase(
                        "des équipes ne sont dans aucune poule",
                    ));
                }
                sink.write(TournamentEvent::PoolPhaseStarted, self).await;
            }

            C::StartBracketPhase => {
                if self.phase != Phase::PoolPhase {
                    return Err(E::CannotStartBracketPhase);
                }
                sink.write(TournamentEvent::BracketPhaseStarted, self).await;
            }

            C::ReopenPoolPhase => {
                if self.phase != Phase::BracketPhase {
                    return Err(E::CannotReopenPoolPhase);
                }
                sink.write(TournamentEvent::PoolPhaseReopened, self).await;
            }

            C::ReopenDraft => {
                if self.phase != Phase::NotCreated {
                    sink.write(TournamentEvent::DraftReopened, self).await;
                }
            }
        }
        Ok(())
    }

    fn apply(&mut self, event: Self::Event) {
        match event {
            TournamentEvent::Created {
                name,
                pool_format,
                bracket_format,
                ..
            } => {
                self.phase = Phase::Draft;
                self.name = name;
                self.pool_format = pool_format;
                self.bracket_format = bracket_format;
            }
            TournamentEvent::TeamRegistered { team_id, name, .. } => {
                self.teams.push(team_id);
                self.team_name_keys.insert(team_id, name_key(&name));
            }
            TournamentEvent::TeamEdited { team_id, name, .. } => {
                self.team_name_keys.insert(team_id, name_key(&name));
            }
            TournamentEvent::TeamRemoved { team_id } => {
                self.teams.retain(|t| *t != team_id);
                self.team_name_keys.remove(&team_id);
            }
            TournamentEvent::TeamForfeited { team_id } => {
                if !self.forfeited.contains(&team_id) {
                    self.forfeited.push(team_id);
                }
            }
            TournamentEvent::PoolsGenerated { pools } => {
                // Regenerating pools drops pins for pools that no longer exist,
                // so stale pool→court assignments never linger.
                let ids: std::collections::HashSet<PoolId> = pools.iter().map(|p| p.id).collect();
                self.pool_courts.retain(|(p, _)| ids.contains(p));
                self.pools = pools;
            }
            TournamentEvent::TeamJoinedPool { team_id, pool_id } => {
                if let Some(pool) = self.pools.iter_mut().find(|pool| pool.id == pool_id) {
                    pool.teams.push(team_id);
                }
            }
            TournamentEvent::CourtsConfigured { courts } => {
                self.closing.retain(|court| courts.contains(court));
                self.courts = courts;
            }
            TournamentEvent::CourtAdded { court_id } => {
                self.courts.push(court_id);
            }
            TournamentEvent::CourtClosed { court_id } => {
                self.courts.retain(|court| *court != court_id);
                self.closing.retain(|court| *court != court_id);
                self.pool_courts.retain(|(_, court)| *court != court_id);
            }
            TournamentEvent::CourtClosingRequested { court_id } => {
                self.closing.push(court_id);
            }
            TournamentEvent::CourtClosingCancelled { court_id } => {
                self.closing.retain(|court| *court != court_id);
            }
            TournamentEvent::ScoringRuleSet { rule } => {
                self.scoring_rule = rule;
            }
            TournamentEvent::PoolCourtAssigned { pool_id, court_id } => {
                self.pool_courts.retain(|(p, _)| *p != pool_id);
                self.pool_courts.push((pool_id, court_id));
            }
            TournamentEvent::PoolPhaseStarted => {
                self.phase = Phase::PoolPhase;
            }
            TournamentEvent::BracketPhaseStarted => {
                self.phase = Phase::BracketPhase;
            }
            TournamentEvent::PoolPhaseReopened => {
                self.phase = Phase::PoolPhase;
            }
            TournamentEvent::DraftReopened => {
                self.phase = Phase::Draft;
            }
            TournamentEvent::BracketFormatSet { format } => {
                self.bracket_format = format;
            }
            TournamentEvent::BracketRoundFormatSet { round_size, format } => {
                self.bracket_round_formats.insert(round_size, format);
            }
        }
    }
}

impl Tournament {
    #[cfg(test)]
    pub(super) fn pools(&self) -> &[Pool] {
        &self.pools
    }

    #[cfg(test)]
    pub(super) fn courts(&self) -> &[CourtId] {
        &self.courts
    }

    #[cfg(test)]
    pub(super) fn closing(&self) -> &[CourtId] {
        &self.closing
    }

    /// A court may close (now or after its match) while another court stays open.
    fn require_court_can_go(&self, court_id: CourtId) -> Result<(), TournamentError> {
        match self.phase {
            Phase::NotCreated => return Err(TournamentError::NotCreated),
            Phase::Done => return Err(TournamentError::TournamentFinished),
            Phase::Draft | Phase::PoolPhase | Phase::BracketPhase => {}
        }
        if !self.courts.contains(&court_id) {
            return Err(TournamentError::InvalidCourts("terrain inconnu"));
        }
        let another_stays_open = self
            .courts
            .iter()
            .any(|court| *court != court_id && !self.closing.contains(court));
        if !another_stays_open {
            return Err(TournamentError::InvalidCourts(
                "au moins un terrain est requis",
            ));
        }
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn pinned_pools(&self) -> Vec<PoolId> {
        self.pool_courts.iter().map(|(p, _)| *p).collect()
    }

    fn require_draft(&self) -> Result<(), TournamentError> {
        if self.phase == Phase::Draft {
            Ok(())
        } else {
            Err(TournamentError::NotInDraft)
        }
    }

    fn name_taken(&self, name: &Name, renamed_team: Option<TeamId>) -> bool {
        let key = name.key();
        self.team_name_keys
            .iter()
            .any(|(team, taken)| Some(*team) != renamed_team && *taken == key)
    }

    fn every_team_is_pooled(&self) -> bool {
        self.teams
            .iter()
            .all(|team| self.pools.iter().any(|pool| pool.teams.contains(team)))
    }

    fn validate_pools(&self, pools: &[Pool]) -> Result<(), TournamentError> {
        use TournamentError::InvalidPools;
        if pools.is_empty() {
            return Err(InvalidPools("au moins une poule est requise"));
        }
        let mut seen: Vec<TeamId> = Vec::new();
        for pool in pools {
            if pool.teams.len() < MIN_POOL_TEAMS {
                return Err(InvalidPools("une poule compte moins de 2 équipes"));
            }
            for team in &pool.teams {
                if !self.teams.contains(team) {
                    return Err(InvalidPools("une poule contient une équipe non inscrite"));
                }
                if seen.contains(team) {
                    return Err(InvalidPools("une équipe est dans plusieurs poules"));
                }
                seen.push(*team);
            }
        }
        Ok(())
    }
}
