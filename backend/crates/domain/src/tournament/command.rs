use super::*;

/// Commands accepted by the [`Tournament`] aggregate.
#[derive(Debug, Clone)]
pub enum TournamentCommand {
    /// Create the tournament.
    Create {
        /// Identity of the tournament.
        tournament_id: TournamentId,
        /// Display name.
        name: Name,
        /// Format for pool matches.
        pool_format: MatchFormat,
        /// Format for bracket matches.
        bracket_format: MatchFormat,
    },
    /// Register a team during draft.
    RegisterTeam {
        /// Team identity.
        team_id: TeamId,
        /// Team display name.
        name: Name,
        /// First player.
        player1: String,
        /// Second player.
        player2: String,
    },
    /// Register a team that arrives once the pools are under way, straight
    /// into the pool the organiser chose.
    RegisterLateTeam {
        /// Team identity.
        team_id: TeamId,
        /// Team display name.
        name: Name,
        /// First player.
        player1: String,
        /// Second player.
        player2: String,
        /// Pool the team joins.
        pool_id: PoolId,
    },
    /// Correct a team's name and/or players. Allowed in any phase: matches,
    /// pools and bracket all reference the `TeamId`, so a rename is pure
    /// display and safe after the draw.
    EditTeam {
        /// Team to edit.
        team_id: TeamId,
        /// New team display name.
        name: Name,
        /// New first player.
        player1: String,
        /// New second player.
        player2: String,
    },
    /// Remove a previously registered team during draft.
    RemoveTeam {
        /// Team to remove.
        team_id: TeamId,
    },
    /// Declare a team forfeited (withdrawn / no-show) after the draft. Records
    /// the forfeit badge; an application service concedes the team's matches.
    ForfeitTeam {
        /// Team that forfeits.
        team_id: TeamId,
    },
    /// Replace the pool composition (computed by an application service).
    GeneratePools {
        /// Full set of pools.
        pools: Vec<Pool>,
    },
    /// Declare the available courts.
    ConfigureCourts {
        /// Court identities.
        courts: Vec<CourtId>,
    },
    /// Add one court to a running tournament (a hall frees up mid-event).
    AddCourt {
        /// Identity of the new court.
        court_id: CourtId,
    },
    /// Close a court during the event (net broken, hall lost).
    CloseCourt {
        /// Court to close.
        court_id: CourtId,
    },
    /// Close a court once its live match ends: it takes no new match meanwhile.
    RequestCourtClosing {
        /// Court to close.
        court_id: CourtId,
    },
    /// Keep a court that was set to close after its match.
    CancelCourtClosing {
        /// Court to keep.
        court_id: CourtId,
    },
    /// Choose how strictly scores follow the BWF rules; allowed in any phase.
    SetScoringRule {
        /// Rule applied to the scores entered from now on.
        rule: ScoringRule,
    },
    /// Pin a pool to a specific court (manual scheduling).
    AssignPoolCourt {
        /// Pool to assign.
        pool_id: PoolId,
        /// Court it should play on.
        court_id: CourtId,
    },
    /// Lock setup and begin the pool stage.
    StartPoolPhase,
    /// Begin the elimination bracket stage.
    StartBracketPhase,
    /// Go back from the bracket stage to the pool stage (bracket reset).
    ReopenPoolPhase,
    /// Reopen the draft (after a reset) to allow editing teams/pools again.
    ReopenDraft,
    /// Change the bracket (finals) match format — e.g. switch finals between a
    /// single set and best-of-3. Takes effect on the next bracket draw.
    SetBracketFormat {
        /// New format for bracket matches.
        format: MatchFormat,
    },
    /// Set the format for one bracket round, by team count (2 = final, 4 = semis,
    /// 8 = quarters, …). Takes effect on the next draw.
    SetBracketRoundFormat {
        /// Number of teams in the round.
        round_size: u16,
        /// Format for that round.
        format: MatchFormat,
    },
}
