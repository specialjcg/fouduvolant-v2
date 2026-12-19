use super::*;

async fn exec(
    t: &mut Tournament,
    cmd: TournamentCommand,
) -> Result<Vec<TournamentEvent>, TournamentError> {
    let sink = EventSink::default();
    t.handle(cmd, &(), &sink).await?;
    Ok(sink.collect().await)
}

fn created() -> Tournament {
    let mut t = Tournament::default();
    t.apply(TournamentEvent::Created {
        tournament_id: TournamentId::new(),
        name: "Open".to_string(),
        pool_format: MatchFormat::BestOf1,
        bracket_format: MatchFormat::BestOf3,
    });
    t
}

#[tokio::test]
async fn set_bracket_format_changes_the_format() {
    let mut t = created(); // starts BestOf3
    let events = exec(
        &mut t,
        TournamentCommand::SetBracketFormat {
            format: MatchFormat::BestOf1,
        },
    )
    .await
    .expect("set format");
    assert_eq!(
        events,
        vec![TournamentEvent::BracketFormatSet {
            format: MatchFormat::BestOf1
        }]
    );
    for e in events {
        t.apply(e);
    }
    assert_eq!(t.bracket_format, MatchFormat::BestOf1);
}

#[tokio::test]
async fn cannot_create_twice() {
    let mut t = created();
    let err = exec(
        &mut t,
        TournamentCommand::Create {
            tournament_id: TournamentId::new(),
            name: Name::parse("X").expect("valid name"),
            pool_format: MatchFormat::BestOf1,
            bracket_format: MatchFormat::BestOf3,
        },
    )
    .await
    .unwrap_err();
    assert_eq!(err, TournamentError::AlreadyCreated);
}

#[tokio::test]
async fn rejects_duplicate_team() {
    let mut t = created();
    let id = TeamId::new();
    exec(
        &mut t,
        TournamentCommand::RegisterTeam {
            team_id: id,
            name: Name::parse("A").expect("valid name"),
            player1: "A1".into(),
            player2: "A2".into(),
        },
    )
    .await
    .unwrap();
    let err = exec(
        &mut t,
        TournamentCommand::RegisterTeam {
            team_id: id,
            name: Name::parse("A").expect("valid name"),
            player1: "A1".into(),
            player2: "A2".into(),
        },
    )
    .await
    .unwrap_err();
    assert_eq!(err, TournamentError::DuplicateTeam);
}

#[tokio::test]
async fn pools_must_reference_registered_teams() {
    let mut t = created();
    let err = exec(
        &mut t,
        TournamentCommand::GeneratePools {
            pools: vec![Pool {
                id: PoolId::new(),
                name: "P1".into(),
                teams: vec![TeamId::new()],
            }],
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(err, TournamentError::InvalidPools(_)));
}

#[tokio::test]
async fn start_pool_phase_requires_pools_and_courts() {
    let mut t = created();
    let err = exec(&mut t, TournamentCommand::StartPoolPhase)
        .await
        .unwrap_err();
    assert!(matches!(err, TournamentError::CannotStartPoolPhase(_)));
}

#[tokio::test]
async fn full_setup_flow() {
    let mut t = created();
    let (a, b) = (TeamId::new(), TeamId::new());
    for (id, name) in [(a, "A"), (b, "B")] {
        exec(
            &mut t,
            TournamentCommand::RegisterTeam {
                team_id: id,
                name: Name::parse(name).expect("valid name"),
                player1: String::new(),
                player2: String::new(),
            },
        )
        .await
        .unwrap();
    }
    exec(
        &mut t,
        TournamentCommand::GeneratePools {
            pools: vec![Pool {
                id: PoolId::new(),
                name: "P1".into(),
                teams: vec![a, b],
            }],
        },
    )
    .await
    .unwrap();
    exec(
        &mut t,
        TournamentCommand::ConfigureCourts {
            courts: vec![CourtId::new()],
        },
    )
    .await
    .unwrap();
    exec(&mut t, TournamentCommand::StartPoolPhase)
        .await
        .unwrap();
    assert_eq!(t.phase, Phase::PoolPhase);
}

/// Two-team tournament moved into the pool phase, ready for forfeit tests.
async fn pool_phase(a: TeamId, b: TeamId) -> Tournament {
    let mut t = created();
    for (id, name) in [(a, "A"), (b, "B")] {
        exec(
            &mut t,
            TournamentCommand::RegisterTeam {
                team_id: id,
                name: Name::parse(name).expect("valid name"),
                player1: String::new(),
                player2: String::new(),
            },
        )
        .await
        .unwrap();
    }
    exec(
        &mut t,
        TournamentCommand::GeneratePools {
            pools: vec![Pool {
                id: PoolId::new(),
                name: "P1".into(),
                teams: vec![a, b],
            }],
        },
    )
    .await
    .unwrap();
    exec(
        &mut t,
        TournamentCommand::ConfigureCourts {
            courts: vec![CourtId::new()],
        },
    )
    .await
    .unwrap();
    exec(&mut t, TournamentCommand::StartPoolPhase)
        .await
        .unwrap();
    t
}

#[tokio::test]
async fn regenerating_pools_drops_stale_pins() {
    let mut t = created();
    let (a, b) = (TeamId::new(), TeamId::new());
    for (id, name) in [(a, "A"), (b, "B")] {
        exec(
            &mut t,
            TournamentCommand::RegisterTeam {
                team_id: id,
                name: Name::parse(name).expect("valid name"),
                player1: String::new(),
                player2: String::new(),
            },
        )
        .await
        .unwrap();
    }
    let court = CourtId::new();
    exec(
        &mut t,
        TournamentCommand::ConfigureCourts {
            courts: vec![court],
        },
    )
    .await
    .unwrap();

    let old_pool = PoolId::new();
    for e in exec(
        &mut t,
        TournamentCommand::GeneratePools {
            pools: vec![Pool {
                id: old_pool,
                name: "P1".into(),
                teams: vec![a, b],
            }],
        },
    )
    .await
    .unwrap()
    {
        t.apply(e);
    }
    for e in exec(
        &mut t,
        TournamentCommand::AssignPoolCourt {
            pool_id: old_pool,
            court_id: court,
        },
    )
    .await
    .unwrap()
    {
        t.apply(e);
    }
    assert_eq!(t.pinned_pools(), vec![old_pool], "pin recorded");

    // Regenerate with a brand-new pool id: the old pin must be dropped.
    let new_pool = PoolId::new();
    for e in exec(
        &mut t,
        TournamentCommand::GeneratePools {
            pools: vec![Pool {
                id: new_pool,
                name: "P1".into(),
                teams: vec![a, b],
            }],
        },
    )
    .await
    .unwrap()
    {
        t.apply(e);
    }
    assert!(
        t.pinned_pools().is_empty(),
        "stale pin removed on regeneration"
    );
}

#[tokio::test]
async fn forfeit_in_draft_is_rejected() {
    let mut t = created();
    let a = TeamId::new();
    exec(
        &mut t,
        TournamentCommand::RegisterTeam {
            team_id: a,
            name: Name::parse("A").expect("valid name"),
            player1: String::new(),
            player2: String::new(),
        },
    )
    .await
    .unwrap();
    let err = exec(&mut t, TournamentCommand::ForfeitTeam { team_id: a })
        .await
        .unwrap_err();
    assert_eq!(err, TournamentError::CannotForfeitInDraft);
}

#[tokio::test]
async fn edit_team_emits_event_even_after_draft() {
    // The whole point of EditTeam: fixing a typo once pools are drawn.
    let (a, b) = (TeamId::new(), TeamId::new());
    let mut t = pool_phase(a, b).await;
    let events = exec(
        &mut t,
        TournamentCommand::EditTeam {
            team_id: a,
            name: Name::parse("A corrigé").expect("valid name"),
            player1: "Jean".into(),
            player2: "Marie".into(),
        },
    )
    .await
    .expect("edit team");
    assert_eq!(
        events,
        vec![TournamentEvent::TeamEdited {
            team_id: a,
            name: "A corrigé".into(),
            player1: "Jean".into(),
            player2: "Marie".into(),
        }]
    );
}

#[tokio::test]
async fn edit_unknown_team_is_rejected() {
    let (a, b) = (TeamId::new(), TeamId::new());
    let mut t = pool_phase(a, b).await;
    let err = exec(
        &mut t,
        TournamentCommand::EditTeam {
            team_id: TeamId::new(),
            name: Name::parse("X").expect("valid name"),
            player1: String::new(),
            player2: String::new(),
        },
    )
    .await
    .unwrap_err();
    assert_eq!(err, TournamentError::UnknownTeam);
}

#[tokio::test]
async fn forfeit_unknown_team_is_rejected() {
    let (a, b) = (TeamId::new(), TeamId::new());
    let mut t = pool_phase(a, b).await;
    let err = exec(
        &mut t,
        TournamentCommand::ForfeitTeam {
            team_id: TeamId::new(),
        },
    )
    .await
    .unwrap_err();
    assert_eq!(err, TournamentError::UnknownTeam);
}

#[tokio::test]
async fn forfeit_emits_event_then_is_idempotent() {
    let (a, b) = (TeamId::new(), TeamId::new());
    let mut t = pool_phase(a, b).await;
    let events = exec(&mut t, TournamentCommand::ForfeitTeam { team_id: a })
        .await
        .unwrap();
    assert_eq!(events, vec![TournamentEvent::TeamForfeited { team_id: a }]);
    for e in events {
        t.apply(e);
    }
    // Second forfeit of the same team is a no-op (no new event).
    let again = exec(&mut t, TournamentCommand::ForfeitTeam { team_id: a })
        .await
        .unwrap();
    assert!(again.is_empty());
}

async fn register(t: &mut Tournament, name: &str) -> Result<TeamId, TournamentError> {
    let team_id = TeamId::new();
    for event in exec(
        t,
        TournamentCommand::RegisterTeam {
            team_id,
            name: Name::parse(name).expect("valid name"),
            player1: String::new(),
            player2: String::new(),
        },
    )
    .await?
    {
        t.apply(event);
    }
    Ok(team_id)
}

async fn rename(
    t: &mut Tournament,
    team_id: TeamId,
    name: &str,
) -> Result<Vec<TournamentEvent>, TournamentError> {
    exec(
        t,
        TournamentCommand::EditTeam {
            team_id,
            name: Name::parse(name).expect("valid name"),
            player1: String::new(),
            player2: String::new(),
        },
    )
    .await
}

fn pool_of(teams: &[TeamId]) -> Pool {
    Pool {
        id: PoolId::new(),
        name: "P".into(),
        teams: teams.to_vec(),
    }
}

async fn apply_all(t: &mut Tournament, cmd: TournamentCommand) -> Result<(), TournamentError> {
    for event in exec(t, cmd).await? {
        t.apply(event);
    }
    Ok(())
}

#[tokio::test]
async fn a_team_name_already_taken_is_refused_whatever_the_case() {
    let mut t = created();
    register(&mut t, "Les Fous").await.unwrap();

    let err = register(&mut t, "les   FOUS").await.unwrap_err();

    assert_eq!(err, TournamentError::DuplicateTeamName);
}

#[tokio::test]
async fn a_removed_team_frees_its_name() {
    let mut t = created();
    let gone = register(&mut t, "Les Fous").await.unwrap();
    apply_all(&mut t, TournamentCommand::RemoveTeam { team_id: gone })
        .await
        .unwrap();

    let again = register(&mut t, "Les Fous").await;

    assert!(again.is_ok());
}

#[tokio::test]
async fn renaming_a_team_to_another_teams_name_is_refused() {
    let mut t = created();
    register(&mut t, "Alpha").await.unwrap();
    let bravo = register(&mut t, "Bravo").await.unwrap();

    let err = rename(&mut t, bravo, "ALPHA").await.unwrap_err();

    assert_eq!(err, TournamentError::DuplicateTeamName);
}

#[tokio::test]
async fn a_team_can_change_the_case_of_its_own_name() {
    let mut t = created();
    let alpha = register(&mut t, "alpha").await.unwrap();

    let renamed = rename(&mut t, alpha, "Alpha").await;

    assert!(renamed.is_ok());
}

#[tokio::test]
async fn a_renamed_team_frees_its_old_name() {
    let mut t = created();
    let alpha = register(&mut t, "Alpha").await.unwrap();
    for event in rename(&mut t, alpha, "Zulu").await.unwrap() {
        t.apply(event);
    }

    let again = register(&mut t, "Alpha").await;

    assert!(again.is_ok());
}

#[tokio::test]
async fn up_to_the_maximum_number_of_courts_is_accepted() {
    let mut t = created();
    let courts = (0..MAX_COURTS).map(|_| CourtId::new()).collect();

    let configured = exec(&mut t, TournamentCommand::ConfigureCourts { courts }).await;

    assert!(configured.is_ok());
}

#[tokio::test]
async fn more_courts_than_the_maximum_are_refused() {
    let mut t = created();
    let courts = (0..=MAX_COURTS).map(|_| CourtId::new()).collect();

    let err = exec(&mut t, TournamentCommand::ConfigureCourts { courts })
        .await
        .unwrap_err();

    assert_eq!(err, TournamentError::TooManyCourts);
}

#[tokio::test]
async fn a_pool_of_a_single_team_is_refused() {
    let mut t = created();
    let alpha = register(&mut t, "Alpha").await.unwrap();
    let bravo = register(&mut t, "Bravo").await.unwrap();
    let charlie = register(&mut t, "Charlie").await.unwrap();

    let err = exec(
        &mut t,
        TournamentCommand::GeneratePools {
            pools: vec![pool_of(&[alpha, bravo]), pool_of(&[charlie])],
        },
    )
    .await
    .unwrap_err();

    assert!(matches!(err, TournamentError::InvalidPools(_)));
}

#[tokio::test]
async fn a_pool_of_two_teams_is_accepted() {
    let mut t = created();
    let alpha = register(&mut t, "Alpha").await.unwrap();
    let bravo = register(&mut t, "Bravo").await.unwrap();

    let pooled = exec(
        &mut t,
        TournamentCommand::GeneratePools {
            pools: vec![pool_of(&[alpha, bravo])],
        },
    )
    .await;

    assert!(pooled.is_ok());
}

#[tokio::test]
async fn the_pool_phase_cannot_start_with_a_team_left_out_of_the_pools() {
    let mut t = created();
    let alpha = register(&mut t, "Alpha").await.unwrap();
    let bravo = register(&mut t, "Bravo").await.unwrap();
    apply_all(
        &mut t,
        TournamentCommand::GeneratePools {
            pools: vec![pool_of(&[alpha, bravo])],
        },
    )
    .await
    .unwrap();
    apply_all(
        &mut t,
        TournamentCommand::ConfigureCourts {
            courts: vec![CourtId::new()],
        },
    )
    .await
    .unwrap();
    register(&mut t, "Charlie").await.unwrap();

    let err = exec(&mut t, TournamentCommand::StartPoolPhase)
        .await
        .unwrap_err();

    assert!(matches!(err, TournamentError::CannotStartPoolPhase(_)));
}

#[tokio::test]
async fn a_pool_can_be_pinned_to_a_court_during_the_pool_phase() {
    let mut t = created();
    let alpha = register(&mut t, "Alpha").await.unwrap();
    let bravo = register(&mut t, "Bravo").await.unwrap();
    let pool = pool_of(&[alpha, bravo]);
    let pool_id = pool.id;
    let court = CourtId::new();
    apply_all(
        &mut t,
        TournamentCommand::GeneratePools { pools: vec![pool] },
    )
    .await
    .unwrap();
    apply_all(
        &mut t,
        TournamentCommand::ConfigureCourts {
            courts: vec![court],
        },
    )
    .await
    .unwrap();
    apply_all(&mut t, TournamentCommand::StartPoolPhase)
        .await
        .unwrap();

    let pinned = exec(
        &mut t,
        TournamentCommand::AssignPoolCourt {
            pool_id,
            court_id: court,
        },
    )
    .await;

    assert!(pinned.is_ok(), "{pinned:?}");
}

async fn bracket_phase() -> Tournament {
    let mut t = pool_phase(TeamId::new(), TeamId::new()).await;
    exec(&mut t, TournamentCommand::StartBracketPhase)
        .await
        .unwrap();
    t
}

#[tokio::test]
async fn reopening_the_pool_phase_leaves_the_bracket_phase() {
    let mut t = bracket_phase().await;

    exec(&mut t, TournamentCommand::ReopenPoolPhase)
        .await
        .unwrap();

    assert_eq!(t.phase, Phase::PoolPhase);
}

#[tokio::test]
async fn reopening_the_pool_phase_records_it() {
    let mut t = bracket_phase().await;

    let events = exec(&mut t, TournamentCommand::ReopenPoolPhase)
        .await
        .unwrap();

    assert_eq!(events, vec![TournamentEvent::PoolPhaseReopened]);
}

#[tokio::test]
async fn the_pool_phase_cannot_be_reopened_while_it_is_running() {
    let mut t = pool_phase(TeamId::new(), TeamId::new()).await;

    let reopened = exec(&mut t, TournamentCommand::ReopenPoolPhase).await;

    assert_eq!(reopened, Err(TournamentError::CannotReopenPoolPhase));
}

#[tokio::test]
async fn the_pool_phase_cannot_be_reopened_from_the_draft() {
    let mut t = created();

    let reopened = exec(&mut t, TournamentCommand::ReopenPoolPhase).await;

    assert_eq!(reopened, Err(TournamentError::CannotReopenPoolPhase));
}

#[tokio::test]
async fn the_bracket_phase_can_start_again_after_a_reopening() {
    let mut t = bracket_phase().await;
    exec(&mut t, TournamentCommand::ReopenPoolPhase)
        .await
        .unwrap();

    exec(&mut t, TournamentCommand::StartBracketPhase)
        .await
        .unwrap();

    assert_eq!(t.phase, Phase::BracketPhase);
}

#[test]
fn a_reopening_is_stored_under_its_own_name() {
    use cqrs_es::DomainEvent;

    let event = TournamentEvent::PoolPhaseReopened;

    assert_eq!(event.event_type(), "PoolPhaseReopened");
}

async fn add_court(
    t: &mut Tournament,
    court_id: CourtId,
) -> Result<Vec<TournamentEvent>, TournamentError> {
    exec(t, TournamentCommand::AddCourt { court_id }).await
}

#[tokio::test]
async fn a_court_can_be_added_during_the_pool_phase() {
    let mut t = pool_phase(TeamId::new(), TeamId::new()).await;
    let court_id = CourtId::new();

    let events = add_court(&mut t, court_id).await;

    assert_eq!(events, Ok(vec![TournamentEvent::CourtAdded { court_id }]));
}

#[tokio::test]
async fn a_court_can_be_added_during_the_bracket_phase() {
    let mut t = bracket_phase().await;
    let court_id = CourtId::new();

    let events = add_court(&mut t, court_id).await;

    assert_eq!(events, Ok(vec![TournamentEvent::CourtAdded { court_id }]));
}

#[tokio::test]
async fn a_court_cannot_be_added_to_a_finished_tournament() {
    let mut t = bracket_phase().await;
    t.phase = Phase::Done;

    let added = add_court(&mut t, CourtId::new()).await;

    assert_eq!(added, Err(TournamentError::TournamentFinished));
}

#[tokio::test]
async fn an_added_court_cannot_be_added_again() {
    let mut t = pool_phase(TeamId::new(), TeamId::new()).await;
    let court_id = CourtId::new();
    add_court(&mut t, court_id).await.unwrap();

    let again = add_court(&mut t, court_id).await;

    assert_eq!(
        again,
        Err(TournamentError::InvalidCourts("terrain en double"))
    );
}

#[tokio::test]
async fn a_court_cannot_be_added_beyond_the_maximum() {
    let mut t = created();
    let courts = (0..MAX_COURTS).map(|_| CourtId::new()).collect();
    exec(&mut t, TournamentCommand::ConfigureCourts { courts })
        .await
        .unwrap();

    let added = add_court(&mut t, CourtId::new()).await;

    assert_eq!(added, Err(TournamentError::TooManyCourts));
}

#[tokio::test]
async fn the_last_court_below_the_maximum_can_be_added() {
    let mut t = created();
    let courts = (1..MAX_COURTS).map(|_| CourtId::new()).collect();
    exec(&mut t, TournamentCommand::ConfigureCourts { courts })
        .await
        .unwrap();

    let added = add_court(&mut t, CourtId::new()).await;

    assert!(added.is_ok(), "{added:?}");
}

#[test]
fn an_added_court_is_stored_under_its_own_name() {
    use cqrs_es::DomainEvent;

    let event = TournamentEvent::CourtAdded {
        court_id: CourtId::new(),
    };

    assert_eq!(event.event_type(), "CourtAdded");
}

#[tokio::test]
async fn a_court_cannot_be_added_to_a_tournament_never_created() {
    let mut t = Tournament::default();

    let added = add_court(&mut t, CourtId::new()).await;

    assert_eq!(added, Err(TournamentError::NotCreated));
}

fn late_team(team_id: TeamId, name: &str, pool_id: PoolId) -> TournamentCommand {
    TournamentCommand::RegisterLateTeam {
        team_id,
        name: Name::parse(name).expect("valid name"),
        player1: "L1".into(),
        player2: "L2".into(),
        pool_id,
    }
}

#[tokio::test]
async fn a_late_team_is_registered_into_the_chosen_pool() {
    let mut t = pool_phase(TeamId::new(), TeamId::new()).await;
    let pool_id = t.pools()[0].id;
    let late = TeamId::new();

    let events = exec(&mut t, late_team(late, "Retard", pool_id)).await.unwrap();

    assert_eq!(
        events,
        vec![
            TournamentEvent::TeamRegistered {
                team_id: late,
                name: "Retard".into(),
                player1: "L1".into(),
                player2: "L2".into(),
            },
            TournamentEvent::TeamJoinedPool {
                team_id: late,
                pool_id,
            },
        ]
    );
}

#[tokio::test]
async fn a_late_team_joining_a_pool_appears_in_it() {
    let mut t = pool_phase(TeamId::new(), TeamId::new()).await;
    let pool_id = t.pools()[0].id;
    let late = TeamId::new();

    for event in exec(&mut t, late_team(late, "Retard", pool_id)).await.unwrap() {
        t.apply(event);
    }

    assert!(t.pools()[0].teams.contains(&late));
}

#[tokio::test]
async fn a_late_team_is_refused_while_preparing() {
    let mut t = created();

    let err = exec(&mut t, late_team(TeamId::new(), "Retard", PoolId::new()))
        .await
        .unwrap_err();

    assert_eq!(err, TournamentError::NotInPoolPhase);
}

#[tokio::test]
async fn a_late_team_is_refused_during_the_bracket() {
    let mut t = pool_phase(TeamId::new(), TeamId::new()).await;
    let pool_id = t.pools()[0].id;
    t.apply(TournamentEvent::BracketPhaseStarted);

    let err = exec(&mut t, late_team(TeamId::new(), "Retard", pool_id))
        .await
        .unwrap_err();

    assert_eq!(err, TournamentError::NotInPoolPhase);
}

#[tokio::test]
async fn a_late_team_needs_an_existing_pool() {
    let mut t = pool_phase(TeamId::new(), TeamId::new()).await;

    let err = exec(&mut t, late_team(TeamId::new(), "Retard", PoolId::new()))
        .await
        .unwrap_err();

    assert_eq!(err, TournamentError::UnknownPool);
}

#[tokio::test]
async fn a_late_team_cannot_reuse_a_name() {
    let mut t = pool_phase(TeamId::new(), TeamId::new()).await;
    let pool_id = t.pools()[0].id;

    let err = exec(&mut t, late_team(TeamId::new(), "a", pool_id))
        .await
        .unwrap_err();

    assert_eq!(err, TournamentError::DuplicateTeamName);
}

#[tokio::test]
async fn a_late_team_cannot_reuse_a_team_id() {
    let existing = TeamId::new();
    let mut t = pool_phase(existing, TeamId::new()).await;
    let pool_id = t.pools()[0].id;

    let err = exec(&mut t, late_team(existing, "Retard", pool_id))
        .await
        .unwrap_err();

    assert_eq!(err, TournamentError::DuplicateTeam);
}

async fn close_court(
    t: &mut Tournament,
    court_id: CourtId,
) -> Result<Vec<TournamentEvent>, TournamentError> {
    exec(t, TournamentCommand::CloseCourt { court_id }).await
}

#[tokio::test]
async fn a_court_can_be_closed_during_the_pool_phase() {
    let mut t = pool_phase(TeamId::new(), TeamId::new()).await;
    let court_id = CourtId::new();
    add_court(&mut t, court_id).await.unwrap();

    let events = close_court(&mut t, court_id).await;

    assert_eq!(events, Ok(vec![TournamentEvent::CourtClosed { court_id }]));
}

#[tokio::test]
async fn a_court_can_be_closed_during_the_bracket_phase() {
    let mut t = bracket_phase().await;
    let court_id = CourtId::new();
    add_court(&mut t, court_id).await.unwrap();

    let events = close_court(&mut t, court_id).await;

    assert_eq!(events, Ok(vec![TournamentEvent::CourtClosed { court_id }]));
}

#[tokio::test]
async fn the_last_court_cannot_be_closed() {
    let mut t = pool_phase(TeamId::new(), TeamId::new()).await;
    let last = t.courts()[0];

    let closed = close_court(&mut t, last).await;

    assert_eq!(
        closed,
        Err(TournamentError::InvalidCourts("au moins un terrain est requis"))
    );
}

#[tokio::test]
async fn an_unknown_court_cannot_be_closed() {
    let mut t = pool_phase(TeamId::new(), TeamId::new()).await;

    let closed = close_court(&mut t, CourtId::new()).await;

    assert_eq!(closed, Err(TournamentError::InvalidCourts("terrain inconnu")));
}

#[tokio::test]
async fn a_court_cannot_be_closed_in_a_finished_tournament() {
    let mut t = bracket_phase().await;
    let court_id = CourtId::new();
    add_court(&mut t, court_id).await.unwrap();
    t.phase = Phase::Done;

    let closed = close_court(&mut t, court_id).await;

    assert_eq!(closed, Err(TournamentError::TournamentFinished));
}

#[tokio::test]
async fn a_closed_court_leaves_the_courts_and_drops_its_pool_pins() {
    let mut t = pool_phase(TeamId::new(), TeamId::new()).await;
    let court_id = CourtId::new();
    add_court(&mut t, court_id).await.unwrap();
    let pool_id = t.pools()[0].id;
    exec(&mut t, TournamentCommand::AssignPoolCourt { pool_id, court_id }).await.unwrap();

    close_court(&mut t, court_id).await.unwrap();

    assert_eq!((t.courts().contains(&court_id), t.pinned_pools()), (false, Vec::new()));
}

#[test]
fn a_closed_court_is_stored_under_its_own_name() {
    use cqrs_es::DomainEvent;

    let event = TournamentEvent::CourtClosed { court_id: CourtId::new() };

    assert_eq!(event.event_type(), "CourtClosed");
}

async fn request_closing(
    t: &mut Tournament,
    court_id: CourtId,
) -> Result<Vec<TournamentEvent>, TournamentError> {
    exec(t, TournamentCommand::RequestCourtClosing { court_id }).await
}

async fn cancel_closing(
    t: &mut Tournament,
    court_id: CourtId,
) -> Result<Vec<TournamentEvent>, TournamentError> {
    exec(t, TournamentCommand::CancelCourtClosing { court_id }).await
}

async fn pool_phase_with_extra_court() -> (Tournament, CourtId) {
    let mut t = pool_phase(TeamId::new(), TeamId::new()).await;
    let court_id = CourtId::new();
    add_court(&mut t, court_id).await.unwrap();
    (t, court_id)
}

#[tokio::test]
async fn a_court_can_be_set_to_close_after_its_match() {
    let (mut t, court_id) = pool_phase_with_extra_court().await;

    let events = request_closing(&mut t, court_id).await;

    assert_eq!(
        events,
        Ok(vec![TournamentEvent::CourtClosingRequested { court_id }])
    );
}

#[tokio::test]
async fn a_court_set_to_close_stays_a_court_until_closed() {
    let (mut t, court_id) = pool_phase_with_extra_court().await;

    request_closing(&mut t, court_id).await.unwrap();

    assert_eq!(
        (t.courts().contains(&court_id), t.closing()),
        (true, &[court_id][..])
    );
}

#[tokio::test]
async fn closing_a_court_set_to_close_clears_the_request() {
    let (mut t, court_id) = pool_phase_with_extra_court().await;
    request_closing(&mut t, court_id).await.unwrap();

    close_court(&mut t, court_id).await.unwrap();

    assert_eq!(t.closing(), &[] as &[CourtId]);
}

#[tokio::test]
async fn asking_twice_to_close_a_court_records_it_once() {
    let (mut t, court_id) = pool_phase_with_extra_court().await;
    request_closing(&mut t, court_id).await.unwrap();

    let events = request_closing(&mut t, court_id).await;

    assert_eq!(events, Ok(vec![]));
}

#[tokio::test]
async fn an_unknown_court_cannot_be_set_to_close() {
    let mut t = pool_phase(TeamId::new(), TeamId::new()).await;

    let events = request_closing(&mut t, CourtId::new()).await;

    assert_eq!(
        events,
        Err(TournamentError::InvalidCourts("terrain inconnu"))
    );
}

#[tokio::test]
async fn the_last_open_court_cannot_be_set_to_close() {
    let (mut t, court_id) = pool_phase_with_extra_court().await;
    let other = t.courts()[0];
    request_closing(&mut t, other).await.unwrap();

    let events = request_closing(&mut t, court_id).await;

    assert_eq!(
        events,
        Err(TournamentError::InvalidCourts(
            "au moins un terrain est requis"
        ))
    );
}

#[tokio::test]
async fn the_last_open_court_cannot_be_closed_while_another_is_closing() {
    let (mut t, court_id) = pool_phase_with_extra_court().await;
    let other = t.courts()[0];
    request_closing(&mut t, other).await.unwrap();

    let closed = close_court(&mut t, court_id).await;

    assert_eq!(
        closed,
        Err(TournamentError::InvalidCourts(
            "au moins un terrain est requis"
        ))
    );
}

#[tokio::test]
async fn a_court_cannot_be_set_to_close_in_a_finished_tournament() {
    let (mut t, court_id) = pool_phase_with_extra_court().await;
    t.phase = Phase::Done;

    let events = request_closing(&mut t, court_id).await;

    assert_eq!(events, Err(TournamentError::TournamentFinished));
}

#[tokio::test]
async fn a_closing_can_be_cancelled() {
    let (mut t, court_id) = pool_phase_with_extra_court().await;
    request_closing(&mut t, court_id).await.unwrap();

    let events = cancel_closing(&mut t, court_id).await;

    assert_eq!(
        events,
        Ok(vec![TournamentEvent::CourtClosingCancelled { court_id }])
    );
}

#[tokio::test]
async fn a_cancelled_closing_leaves_the_court_open() {
    let (mut t, court_id) = pool_phase_with_extra_court().await;
    request_closing(&mut t, court_id).await.unwrap();

    cancel_closing(&mut t, court_id).await.unwrap();

    assert_eq!(t.closing(), &[] as &[CourtId]);
}

#[tokio::test]
async fn cancelling_a_closing_never_asked_records_nothing() {
    let (mut t, court_id) = pool_phase_with_extra_court().await;

    let events = cancel_closing(&mut t, court_id).await;

    assert_eq!(events, Ok(vec![]));
}

#[test]
fn closing_events_are_stored_under_their_own_names() {
    use cqrs_es::DomainEvent;
    let court_id = CourtId::new();

    let names = [
        TournamentEvent::CourtClosingRequested { court_id }.event_type(),
        TournamentEvent::CourtClosingCancelled { court_id }.event_type(),
    ];

    assert_eq!(names, ["CourtClosingRequested", "CourtClosingCancelled"]);
}

async fn set_scoring_rule(
    t: &mut Tournament,
    rule: ScoringRule,
) -> Result<Vec<TournamentEvent>, TournamentError> {
    exec(t, TournamentCommand::SetScoringRule { rule }).await
}

#[tokio::test]
async fn a_new_tournament_scores_by_bwf_rules() {
    let mut t = created();

    let events = set_scoring_rule(&mut t, ScoringRule::Bwf).await;

    assert_eq!(events, Ok(vec![]));
}

#[tokio::test]
async fn free_scoring_can_be_switched_on_during_play() {
    let mut t = pool_phase(TeamId::new(), TeamId::new()).await;

    let events = set_scoring_rule(&mut t, ScoringRule::Free).await;

    assert_eq!(
        events,
        Ok(vec![TournamentEvent::ScoringRuleSet { rule: ScoringRule::Free }])
    );
}

#[tokio::test]
async fn switching_back_to_bwf_records_the_change() {
    let mut t = created();
    apply_all(&mut t, TournamentCommand::SetScoringRule { rule: ScoringRule::Free })
        .await
        .unwrap();

    let events = set_scoring_rule(&mut t, ScoringRule::Bwf).await;

    assert_eq!(
        events,
        Ok(vec![TournamentEvent::ScoringRuleSet { rule: ScoringRule::Bwf }])
    );
}

#[tokio::test]
async fn setting_the_current_scoring_rule_again_records_nothing() {
    let mut t = created();
    apply_all(&mut t, TournamentCommand::SetScoringRule { rule: ScoringRule::Free })
        .await
        .unwrap();

    let events = set_scoring_rule(&mut t, ScoringRule::Free).await;

    assert_eq!(events, Ok(vec![]));
}

#[tokio::test]
async fn scoring_rule_needs_a_created_tournament() {
    let mut t = Tournament::default();

    let events = set_scoring_rule(&mut t, ScoringRule::Free).await;

    assert_eq!(events, Err(TournamentError::NotCreated));
}
