use super::*;

/// Events emitted by the [`Tournament`] aggregate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TournamentEvent {
    /// The tournament was created.
    Created {
        /// Identity of the tournament.
        tournament_id: TournamentId,
        /// Display name.
        name: String,
        /// Format for pool matches.
        pool_format: MatchFormat,
        /// Format for bracket matches.
        bracket_format: MatchFormat,
    },
    /// A team was registered.
    TeamRegistered {
        /// Team identity.
        team_id: TeamId,
        /// Team display name.
        name: String,
        /// First player.
        player1: String,
        /// Second player.
        player2: String,
    },
    /// A team's name and/or players were corrected.
    TeamEdited {
        /// Team that was edited.
        team_id: TeamId,
        /// New team display name.
        name: String,
        /// New first player.
        player1: String,
        /// New second player.
        player2: String,
    },
    /// A team was removed.
    TeamRemoved {
        /// Team that was removed.
        team_id: TeamId,
    },
    /// A team forfeited (withdrew / no-show) after the draft.
    TeamForfeited {
        /// Team that forfeited.
        team_id: TeamId,
    },
    /// The pool composition was set.
    PoolsGenerated {
        /// Full set of pools.
        pools: Vec<Pool>,
    },
    /// A late team joined a pool during the pool phase.
    TeamJoinedPool {
        /// The late team.
        team_id: TeamId,
        /// The pool it joins.
        pool_id: PoolId,
    },
    /// The available courts were declared.
    CourtsConfigured {
        /// Court identities.
        courts: Vec<CourtId>,
    },
    /// One court was added to the existing ones.
    CourtAdded {
        /// Identity of the new court.
        court_id: CourtId,
    },
    /// A court was closed; pools pinned to it lose their pin.
    CourtClosed {
        /// Identity of the closed court.
        court_id: CourtId,
    },
    /// A court will close once its live match ends; it takes no new match.
    CourtClosingRequested {
        /// Identity of the court to close.
        court_id: CourtId,
    },
    /// A court set to close after its match stays open.
    CourtClosingCancelled {
        /// Identity of the court kept.
        court_id: CourtId,
    },
    /// The scoring rule changed.
    ScoringRuleSet {
        /// Rule applied to the scores entered from now on.
        rule: ScoringRule,
    },
    /// A pool was pinned to a court.
    PoolCourtAssigned {
        /// Pool assigned.
        pool_id: PoolId,
        /// Court it plays on.
        court_id: CourtId,
    },
    /// The pool stage began.
    PoolPhaseStarted,
    /// The bracket stage began.
    BracketPhaseStarted,
    /// The bracket was reset: back to the pool stage.
    PoolPhaseReopened,
    /// The tournament was reset to draft.
    DraftReopened,
    /// The bracket match format was changed.
    BracketFormatSet {
        /// New format for bracket matches.
        format: MatchFormat,
    },
    /// The format for one bracket round (by team count) was set.
    BracketRoundFormatSet {
        /// Number of teams in the round.
        round_size: u16,
        /// Format for that round.
        format: MatchFormat,
    },
}

impl DomainEvent for TournamentEvent {
    fn event_type(&self) -> String {
        match self {
            TournamentEvent::Created { .. } => "TournamentCreated",
            TournamentEvent::TeamRegistered { .. } => "TeamRegistered",
            TournamentEvent::TeamEdited { .. } => "TeamEdited",
            TournamentEvent::TeamRemoved { .. } => "TeamRemoved",
            TournamentEvent::TeamForfeited { .. } => "TeamForfeited",
            TournamentEvent::PoolsGenerated { .. } => "PoolsGenerated",
            TournamentEvent::TeamJoinedPool { .. } => "TeamJoinedPool",
            TournamentEvent::CourtsConfigured { .. } => "CourtsConfigured",
            TournamentEvent::CourtAdded { .. } => "CourtAdded",
            TournamentEvent::CourtClosed { .. } => "CourtClosed",
            TournamentEvent::CourtClosingRequested { .. } => "CourtClosingRequested",
            TournamentEvent::CourtClosingCancelled { .. } => "CourtClosingCancelled",
            TournamentEvent::ScoringRuleSet { .. } => "ScoringRuleSet",
            TournamentEvent::PoolCourtAssigned { .. } => "PoolCourtAssigned",
            TournamentEvent::PoolPhaseStarted => "PoolPhaseStarted",
            TournamentEvent::BracketPhaseStarted => "BracketPhaseStarted",
            TournamentEvent::PoolPhaseReopened => "PoolPhaseReopened",
            TournamentEvent::DraftReopened => "DraftReopened",
            TournamentEvent::BracketFormatSet { .. } => "BracketFormatSet",
            TournamentEvent::BracketRoundFormatSet { .. } => "BracketRoundFormatSet",
        }
        .to_string()
    }

    fn event_version(&self) -> String {
        "1.0".to_string()
    }
}

/// Errors returned when a [`TournamentCommand`] is rejected.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TournamentError {
    /// `Create` on a tournament that already exists.
    #[error("tournoi déjà créé")]
    AlreadyCreated,
    /// A command on a tournament that was never created.
    #[error("tournoi inconnu")]
    NotCreated,
    /// A setup command issued outside the `Draft` phase.
    #[error("le tournoi n'est plus en préparation : la configuration ne peut plus changer")]
    NotInDraft,
    /// A late team can only join while the pools are being played.
    #[error("inscription tardive possible seulement pendant les poules")]
    NotInPoolPhase,
    /// A referenced pool does not exist.
    #[error("poule inconnue")]
    UnknownPool,
    /// A team id was registered twice.
    #[error("équipe déjà inscrite")]
    DuplicateTeam,
    /// Another team already uses this name (case and spacing ignored).
    #[error("une équipe porte déjà ce nom")]
    DuplicateTeamName,
    /// A referenced team is not registered.
    #[error("équipe inconnue")]
    UnknownTeam,
    /// A forfeit was requested during draft (remove the team instead).
    #[error("forfait impossible en préparation : supprimer l'équipe")]
    CannotForfeitInDraft,
    /// Pool composition is invalid.
    #[error("poules invalides : {0}")]
    InvalidPools(&'static str),
    /// Court list is invalid.
    #[error("terrains invalides : {0}")]
    InvalidCourts(&'static str),
    /// More courts than [`MAX_COURTS`].
    #[error("terrains invalides : {MAX_COURTS} terrains au plus")]
    TooManyCourts,
    /// Pool→court assignment is invalid.
    #[error("affectation de la poule au terrain impossible : {0}")]
    CannotAssign(&'static str),
    /// Cannot start the pool phase yet.
    #[error("lancement des poules impossible : {0}")]
    CannotStartPoolPhase(&'static str),
    /// Cannot start the bracket phase from the current phase.
    #[error("lancement de la phase finale impossible : la phase de poules doit être en cours")]
    CannotStartBracketPhase,
    /// The tournament is over: nothing can change any more.
    #[error("le tournoi est terminé")]
    TournamentFinished,
    /// Only a tournament in its bracket stage can go back to the pool stage.
    #[error("retour à la phase de poules impossible : la phase finale doit être en cours")]
    CannotReopenPoolPhase,
}
