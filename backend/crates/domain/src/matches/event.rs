use super::*;

/// Events emitted by the [`Match`] aggregate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchEvent {
    /// The match was created.
    Scheduled {
        /// Identity of the match.
        match_id: MatchId,
        /// Tournament this match belongs to.
        tournament_id: TournamentId,
        /// Match format.
        format: MatchFormat,
        /// First side.
        team_a: TeamId,
        /// Second side.
        team_b: TeamId,
        /// Owning pool, if any.
        pool_id: Option<PoolId>,
    },
    /// The match was placed on a court and play began.
    MatchStarted {
        /// Court the match is played on.
        court_id: CourtId,
    },
    /// A mistaken start was undone: the match returns to scheduled, court freed.
    MatchUnstarted,
    /// A live match was sent back behind every waiting match, court freed.
    MatchPostponed,
    /// A live match was moved to another court.
    MatchMoved {
        /// New court.
        court_id: CourtId,
    },
    /// A finished set was recorded.
    SetRecorded {
        /// The validated set score.
        set: SetScore,
    },
    /// Enough sets were won; the match is decided.
    Completed {
        /// Winning team.
        winner: TeamId,
    },
    /// The score was corrected after the fact (replaces the set, sets the winner).
    Rescored {
        /// The corrected set.
        set: SetScore,
        /// Recomputed winner.
        winner: TeamId,
    },
    /// The match ended by forfeit / retirement; `winner` takes it.
    Conceded {
        /// The team that wins.
        winner: TeamId,
    },
    /// A non-BWF ("forced" / partial) final score was recorded on purpose.
    ScoreForced {
        /// Raw points for side A.
        a: u8,
        /// Raw points for side B.
        b: u8,
        /// The side with more points.
        winner: TeamId,
    },
}

impl DomainEvent for MatchEvent {
    fn event_type(&self) -> String {
        match self {
            MatchEvent::Scheduled { .. } => "MatchScheduled",
            MatchEvent::MatchStarted { .. } => "MatchStarted",
            MatchEvent::MatchUnstarted => "MatchUnstarted",
            MatchEvent::MatchPostponed => "MatchPostponed",
            MatchEvent::MatchMoved { .. } => "MatchMoved",
            MatchEvent::SetRecorded { .. } => "SetRecorded",
            MatchEvent::Completed { .. } => "MatchCompleted",
            MatchEvent::Rescored { .. } => "ScoreCorrected",
            MatchEvent::Conceded { .. } => "Conceded",
            MatchEvent::ScoreForced { .. } => "ScoreForced",
        }
        .to_string()
    }

    fn event_version(&self) -> String {
        "1.0".to_string()
    }
}

/// Errors returned when a [`MatchCommand`] is rejected.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MatchError {
    /// `Schedule` on a match that already exists.
    #[error("match déjà programmé")]
    AlreadyScheduled,
    /// Any command other than `Schedule` before the match exists.
    #[error("match pas encore programmé")]
    NotScheduled,
    /// Scoring before the match was started (placed on a court).
    #[error("match pas encore commencé")]
    NotStarted,
    /// `Start` on a match that is already in progress.
    #[error("match déjà en cours")]
    AlreadyStarted,
    /// Any command after completion.
    #[error("match déjà terminé")]
    AlreadyCompleted,
    /// `Schedule` with identical teams.
    #[error("une équipe ne peut pas jouer contre elle-même")]
    SameTeam,
    /// `Concede` naming a team that is not in this match.
    #[error("le vainqueur désigné ne joue pas ce match")]
    UnknownWinner,
    /// A forced score with equal points has no winner.
    #[error("un score forcé doit désigner un vainqueur : {a}-{b} est une égalité")]
    TiedScore {
        /// Points for side A.
        a: u8,
        /// Points for side B.
        b: u8,
    },
    /// The proposed set score is not a valid finished set.
    #[error(transparent)]
    Score(#[from] ScoreError),
}
