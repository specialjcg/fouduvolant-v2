//! End-to-end persistence test against a real PostgreSQL instance.
//!
//! Ignored by default — it needs a running database. Run with:
//!   DATABASE_URL=postgresql://fouduvolant:fouduvolant@localhost:5432/fouduvolant \
//!     cargo test -p app -- --ignored
//!
//! Each run uses fresh UUIDs, so events never collide on the primary key.

use domain::bracket::BracketKind;
use domain::ids::{CourtId, MatchId, PoolId, TeamId, TournamentId};
use domain::matches::MatchCommand;
use domain::name::Name;
use domain::scheduling::SchedStatus;
use domain::score::{MatchFormat, ScoringRule};
use domain::tournament::{Phase, Pool, TournamentCommand};

use app::{App, AppError, LateTeam};

fn database_url() -> String {
    std::env::var("DATABASE_URL").expect("set DATABASE_URL to a running PostgreSQL instance")
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn full_tournament_and_match_flow_persists() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");

    // --- Tournament setup ---
    let t_id = TournamentId::new();
    let (a, b) = (TeamId::new(), TeamId::new());

    app.tournament(
        t_id,
        TournamentCommand::Create {
            tournament_id: t_id,
            name: Name::parse("Integration Open").expect("valid name"),
            pool_format: MatchFormat::BestOf1,
            bracket_format: MatchFormat::BestOf3,
        },
    )
    .await
    .expect("create");

    for (id, name) in [(a, "A"), (b, "B")] {
        app.tournament(
            t_id,
            TournamentCommand::RegisterTeam {
                team_id: id,
                name: Name::parse(name).expect("valid name"),
                player1: String::new(),
                player2: String::new(),
            },
        )
        .await
        .expect("register");
    }

    let pool = PoolId::new();
    app.tournament(
        t_id,
        TournamentCommand::GeneratePools {
            pools: vec![Pool {
                id: pool,
                name: "P1".into(),
                teams: vec![a, b],
            }],
        },
    )
    .await
    .expect("pools");

    let court = CourtId::new();
    app.tournament(
        t_id,
        TournamentCommand::ConfigureCourts {
            courts: vec![court],
        },
    )
    .await
    .expect("courts");

    app.tournament(t_id, TournamentCommand::StartPoolPhase)
        .await
        .expect("start pool phase");

    // Re-create on the same id must be rejected (state was rehydrated from store).
    let dup = app
        .tournament(
            t_id,
            TournamentCommand::Create {
                tournament_id: t_id,
                name: Name::parse("dup").expect("valid name"),
                pool_format: MatchFormat::BestOf1,
                bracket_format: MatchFormat::BestOf3,
            },
        )
        .await;
    assert!(dup.is_err(), "duplicate create rejected after rehydration");

    // --- Match flow ---
    let m_id = MatchId::new();
    app.match_cmd(
        m_id,
        MatchCommand::Schedule {
            match_id: m_id,
            tournament_id: t_id,
            format: MatchFormat::BestOf1,
            team_a: a,
            team_b: b,
            pool_id: Some(pool),
        },
    )
    .await
    .expect("schedule");

    app.match_cmd(m_id, MatchCommand::Start { court_id: court })
        .await
        .expect("start");

    // BO1: one set finishes the match.
    app.match_cmd(m_id, MatchCommand::RecordSet { a: 21, b: 15 })
        .await
        .expect("record set");

    // Scoring again must be rejected — match completed and rehydrated.
    let after = app
        .match_cmd(m_id, MatchCommand::RecordSet { a: 21, b: 0 })
        .await;
    assert!(after.is_err(), "completed match rejects more scoring");
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn dispatch_courts_starts_free_courts() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");

    // Tournament with two courts (no pool phase needed for dispatch).
    let t_id = TournamentId::new();
    app.tournament(
        t_id,
        TournamentCommand::Create {
            tournament_id: t_id,
            name: Name::parse("Dispatch").expect("valid name"),
            pool_format: MatchFormat::BestOf1,
            bracket_format: MatchFormat::BestOf3,
        },
    )
    .await
    .expect("create");

    let courts = [CourtId::new(), CourtId::new()];
    app.tournament(
        t_id,
        TournamentCommand::ConfigureCourts {
            courts: courts.to_vec(),
        },
    )
    .await
    .expect("courts");

    // Three pending matches, all-distinct teams (so anti-btb never blocks).
    let pool = PoolId::new();
    let mut match_ids = Vec::new();
    for _ in 0..3 {
        let m = MatchId::new();
        match_ids.push(m);
        app.match_cmd(
            m,
            MatchCommand::Schedule {
                match_id: m,
                tournament_id: t_id,
                format: MatchFormat::BestOf1,
                team_a: TeamId::new(),
                team_b: TeamId::new(),
                pool_id: Some(pool),
            },
        )
        .await
        .expect("schedule");
    }

    // Two free courts → two matches started.
    let first = app.dispatch_courts(t_id).await.expect("dispatch 1").started;
    assert_eq!(first.len(), 2, "both courts filled");

    // Both courts busy now → nothing more starts.
    let none = app.dispatch_courts(t_id).await.expect("dispatch 2").started;
    assert!(none.is_empty(), "no free court");

    // Finish one started match → its court frees.
    app.match_cmd(first[0], MatchCommand::RecordSet { a: 21, b: 0 })
        .await
        .expect("finish one");

    // One free court → the third match starts.
    let third = app.dispatch_courts(t_id).await.expect("dispatch 3").started;
    assert_eq!(third.len(), 1, "freed court gets the last match");
    assert!(!first.contains(&third[0]), "a different match started");
}

/// Regression: a bracket drawn *before* pool results exist freezes its seeding
/// on empty (all-zero) standings, which rank teams by id. Re-clicking "Générer"
/// after the scores are entered must re-seed from the now-correct standings —
/// previously it was a no-op (AlreadyDrawn) and the wrong teams stayed qualified.
#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn regenerate_bracket_reseeds_after_pool_scores() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");

    let t_id = TournamentId::new();
    app.tournament(
        t_id,
        TournamentCommand::Create {
            tournament_id: t_id,
            name: Name::parse("Reseed").expect("valid name"),
            pool_format: MatchFormat::BestOf1,
            bracket_format: MatchFormat::BestOf1,
        },
    )
    .await
    .expect("create");

    // Two pools of three. In each pool the winner is the MAX team id, so the
    // empty-standings draw (which ranks by id ascending) qualifies the WRONG
    // team — making the bug deterministic.
    let mut p1 = [TeamId::new(), TeamId::new(), TeamId::new()];
    let mut p2 = [TeamId::new(), TeamId::new(), TeamId::new()];
    p1.sort();
    p2.sort();
    let (p1_la, p1_lb, p1_win) = (p1[0], p1[1], p1[2]);
    let (p2_la, p2_lb, p2_win) = (p2[0], p2[1], p2[2]);

    let names = [
        (p1_win, "P1_WIN"),
        (p1_la, "P1_A"),
        (p1_lb, "P1_B"),
        (p2_win, "P2_WIN"),
        (p2_la, "P2_A"),
        (p2_lb, "P2_B"),
    ];
    for (id, name) in names {
        app.tournament(
            t_id,
            TournamentCommand::RegisterTeam {
                team_id: id,
                name: Name::parse(name).expect("valid name"),
                player1: String::new(),
                player2: String::new(),
            },
        )
        .await
        .expect("register");
    }

    let (pool1, pool2) = (PoolId::new(), PoolId::new());
    app.tournament(
        t_id,
        TournamentCommand::GeneratePools {
            pools: vec![
                Pool {
                    id: pool1,
                    name: "P1".into(),
                    teams: vec![p1_la, p1_lb, p1_win],
                },
                Pool {
                    id: pool2,
                    name: "P2".into(),
                    teams: vec![p2_la, p2_lb, p2_win],
                },
            ],
        },
    )
    .await
    .expect("pools");

    let court = CourtId::new();
    app.tournament(
        t_id,
        TournamentCommand::ConfigureCourts {
            courts: vec![court],
        },
    )
    .await
    .expect("courts");
    app.tournament(t_id, TournamentCommand::StartPoolPhase)
        .await
        .expect("start pools");

    // Draw the bracket EARLY — no scores yet, standings all zero.
    app.generate_bracket_from_current_standings(t_id, 1, None)
        .await
        .expect("early draw");

    // Now play the pool matches: each winner (team_a) beats both opponents on a
    // single court, sequentially — BO1 completes and frees the court each time.
    for (a, b, pool) in [
        (p1_win, p1_la, pool1),
        (p1_win, p1_lb, pool1),
        (p2_win, p2_la, pool2),
        (p2_win, p2_lb, pool2),
    ] {
        let m = MatchId::new();
        app.match_cmd(
            m,
            MatchCommand::Schedule {
                match_id: m,
                tournament_id: t_id,
                format: MatchFormat::BestOf1,
                team_a: a,
                team_b: b,
                pool_id: Some(pool),
            },
        )
        .await
        .expect("schedule pool match");
        app.match_cmd(m, MatchCommand::Start { court_id: court })
            .await
            .expect("start");
        app.match_cmd(m, MatchCommand::RecordSet { a: 21, b: 0 })
            .await
            .expect("record");
    }

    // Re-generate — must re-seed from the real standings.
    app.generate_bracket_from_current_standings(t_id, 1, None)
        .await
        .expect("regenerate");

    let view = app.bracket_view(t_id).await.expect("bracket view");
    let main_names: std::collections::HashSet<String> = view
        .iter()
        .filter(|n| matches!(n.kind, BracketKind::Main))
        .flat_map(|n| [n.team_a.clone(), n.team_b.clone()])
        .flatten()
        .collect();
    let cons_names: std::collections::HashSet<String> = view
        .iter()
        .filter(|n| matches!(n.kind, BracketKind::Consolation))
        .flat_map(|n| [n.team_a.clone(), n.team_b.clone()])
        .flatten()
        .collect();

    assert!(
        main_names.contains("P1_WIN"),
        "pool 1 winner is in the main draw"
    );
    assert!(
        main_names.contains("P2_WIN"),
        "pool 2 winner is in the main draw"
    );
    assert!(
        !main_names.contains("P1_A") && !main_names.contains("P1_B"),
        "pool 1 losers not in main"
    );
    assert!(
        cons_names.contains("P1_A"),
        "pool 1 loser is in the consolation draw"
    );
}

/// Regression (TDD): the early garbage draw schedules finals matches that the
/// dispatcher can auto-start (a court gets assigned) before any score exists.
/// Re-clicking "Générer" must still re-seed in that state — a *started but
/// unscored* finals match is itself garbage and safe to drop. Only a finals
/// match with a recorded winner should block the re-seed.
#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn regenerate_bracket_reseeds_even_if_garbage_final_started() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");

    let t_id = TournamentId::new();
    app.tournament(
        t_id,
        TournamentCommand::Create {
            tournament_id: t_id,
            name: Name::parse("ReseedStarted").expect("valid name"),
            pool_format: MatchFormat::BestOf1,
            bracket_format: MatchFormat::BestOf1,
        },
    )
    .await
    .expect("create");

    let mut p1 = [TeamId::new(), TeamId::new(), TeamId::new()];
    let mut p2 = [TeamId::new(), TeamId::new(), TeamId::new()];
    p1.sort();
    p2.sort();
    let (p1_la, p1_lb, p1_win) = (p1[0], p1[1], p1[2]);
    let (p2_la, p2_lb, p2_win) = (p2[0], p2[1], p2[2]);

    for (id, name) in [
        (p1_win, "P1_WIN"),
        (p1_la, "P1_A"),
        (p1_lb, "P1_B"),
        (p2_win, "P2_WIN"),
        (p2_la, "P2_A"),
        (p2_lb, "P2_B"),
    ] {
        app.tournament(
            t_id,
            TournamentCommand::RegisterTeam {
                team_id: id,
                name: Name::parse(name).expect("valid name"),
                player1: String::new(),
                player2: String::new(),
            },
        )
        .await
        .expect("register");
    }

    let (pool1, pool2) = (PoolId::new(), PoolId::new());
    app.tournament(
        t_id,
        TournamentCommand::GeneratePools {
            pools: vec![
                Pool {
                    id: pool1,
                    name: "P1".into(),
                    teams: vec![p1_la, p1_lb, p1_win],
                },
                Pool {
                    id: pool2,
                    name: "P2".into(),
                    teams: vec![p2_la, p2_lb, p2_win],
                },
            ],
        },
    )
    .await
    .expect("pools");

    // Two courts: one for the (garbage) final, one for pool matches.
    let (c_pool, c_final) = (CourtId::new(), CourtId::new());
    app.tournament(
        t_id,
        TournamentCommand::ConfigureCourts {
            courts: vec![c_pool, c_final],
        },
    )
    .await
    .expect("courts");
    app.tournament(t_id, TournamentCommand::StartPoolPhase)
        .await
        .expect("start pools");

    // Early draw on empty standings → returns the scheduled garbage final(s).
    let early = app
        .generate_bracket_from_current_standings(t_id, 1, None)
        .await
        .expect("early draw");
    assert!(!early.is_empty(), "early draw schedules a final");
    // Start AND SCORE the garbage final — mimics prod, where the bad draw's
    // finals were auto-dispatched and even played before anyone noticed.
    app.match_cmd(early[0], MatchCommand::Start { court_id: c_final })
        .await
        .expect("start garbage final");
    app.match_cmd(early[0], MatchCommand::RecordSet { a: 21, b: 0 })
        .await
        .expect("score garbage final");

    // Play the pools so the real winners emerge.
    for (a, b, pool) in [
        (p1_win, p1_la, pool1),
        (p1_win, p1_lb, pool1),
        (p2_win, p2_la, pool2),
        (p2_win, p2_lb, pool2),
    ] {
        let m = MatchId::new();
        app.match_cmd(
            m,
            MatchCommand::Schedule {
                match_id: m,
                tournament_id: t_id,
                format: MatchFormat::BestOf1,
                team_a: a,
                team_b: b,
                pool_id: Some(pool),
            },
        )
        .await
        .expect("schedule pool match");
        app.match_cmd(m, MatchCommand::Start { court_id: c_pool })
            .await
            .expect("start");
        app.match_cmd(m, MatchCommand::RecordSet { a: 21, b: 0 })
            .await
            .expect("record");
    }

    // Re-generate must succeed (started-but-unscored garbage final dropped).
    app.generate_bracket_from_current_standings(t_id, 1, None)
        .await
        .expect("regenerate after started garbage final");

    let view = app.bracket_view(t_id).await.expect("bracket view");
    let main_names: std::collections::HashSet<String> = view
        .iter()
        .filter(|n| matches!(n.kind, BracketKind::Main))
        .flat_map(|n| [n.team_a.clone(), n.team_b.clone()])
        .flatten()
        .collect();
    assert!(
        main_names.contains("P1_WIN"),
        "pool 1 winner in main after re-seed"
    );
    assert!(
        main_names.contains("P2_WIN"),
        "pool 2 winner in main after re-seed"
    );
    assert!(!main_names.contains("P1_A"), "pool 1 loser not in main");
}

/// Safety: re-clicking "Générer" when the qualifiers are unchanged must NOT wipe
/// a real, in-progress bracket — its recorded finals results have to survive.
#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn regenerate_bracket_preserves_results_when_seeds_unchanged() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");

    let t_id = TournamentId::new();
    app.tournament(
        t_id,
        TournamentCommand::Create {
            tournament_id: t_id,
            name: Name::parse("Preserve").expect("valid name"),
            pool_format: MatchFormat::BestOf1,
            bracket_format: MatchFormat::BestOf1,
        },
    )
    .await
    .expect("create");

    let (a, b, c, d) = (TeamId::new(), TeamId::new(), TeamId::new(), TeamId::new());
    for (id, name) in [(a, "A"), (b, "B"), (c, "C"), (d, "D")] {
        app.tournament(
            t_id,
            TournamentCommand::RegisterTeam {
                team_id: id,
                name: Name::parse(name).expect("valid name"),
                player1: String::new(),
                player2: String::new(),
            },
        )
        .await
        .expect("register");
    }

    let (pool1, pool2) = (PoolId::new(), PoolId::new());
    app.tournament(
        t_id,
        TournamentCommand::GeneratePools {
            pools: vec![
                Pool {
                    id: pool1,
                    name: "P1".into(),
                    teams: vec![a, b],
                },
                Pool {
                    id: pool2,
                    name: "P2".into(),
                    teams: vec![c, d],
                },
            ],
        },
    )
    .await
    .expect("pools");

    let court = CourtId::new();
    app.tournament(
        t_id,
        TournamentCommand::ConfigureCourts {
            courts: vec![court],
        },
    )
    .await
    .expect("courts");
    app.tournament(t_id, TournamentCommand::StartPoolPhase)
        .await
        .expect("start pools");

    // Score the pools first: A wins P1, C wins P2.
    for (x, y, pool) in [(a, b, pool1), (c, d, pool2)] {
        let m = MatchId::new();
        app.match_cmd(
            m,
            MatchCommand::Schedule {
                match_id: m,
                tournament_id: t_id,
                format: MatchFormat::BestOf1,
                team_a: x,
                team_b: y,
                pool_id: Some(pool),
            },
        )
        .await
        .expect("schedule pool");
        app.match_cmd(m, MatchCommand::Start { court_id: court })
            .await
            .expect("start");
        app.match_cmd(m, MatchCommand::RecordSet { a: 21, b: 0 })
            .await
            .expect("record");
    }

    // Correct draw → final A vs C; play it (A wins).
    let created = app.generate_bracket(t_id, 1, None).await.expect("draw");
    let final_id = *created.first().expect("a final was scheduled");
    app.match_cmd(final_id, MatchCommand::Start { court_id: court })
        .await
        .expect("start final");
    app.match_cmd(final_id, MatchCommand::RecordSet { a: 21, b: 0 })
        .await
        .expect("score final");

    // Re-generate with the same per_pool → seeds identical → result preserved.
    app.generate_bracket(t_id, 1, None)
        .await
        .expect("regenerate same seeds");

    let view = app.bracket_view(t_id).await.expect("view");
    let final_winner = view
        .iter()
        .filter(|n| matches!(n.kind, BracketKind::Main))
        .find_map(|n| n.winner.clone());
    assert_eq!(
        final_winner.as_deref(),
        Some("A"),
        "real finals result survives a re-Générer"
    );
}

/// Guarantee: the `per_pool` argument actually changes who qualifies — more
/// per pool ⇒ a bigger main draw. Locks the behaviour behind the "2 ou 3 ne
/// change rien" report (which was stale client JS, not the backend).
#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn per_pool_changes_the_qualified_count() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");

    let t_id = TournamentId::new();
    app.tournament(
        t_id,
        TournamentCommand::Create {
            tournament_id: t_id,
            name: Name::parse("PerPool").expect("valid name"),
            pool_format: MatchFormat::BestOf1,
            bracket_format: MatchFormat::BestOf1,
        },
    )
    .await
    .expect("create");

    // Two pools of three with a clear 1/2/3 ranking each.
    let p1 = [TeamId::new(), TeamId::new(), TeamId::new()];
    let p2 = [TeamId::new(), TeamId::new(), TeamId::new()];
    for (i, id) in p1.iter().chain(p2.iter()).enumerate() {
        app.tournament(
            t_id,
            TournamentCommand::RegisterTeam {
                team_id: *id,
                name: Name::parse(format!("T{i}")).expect("valid name"),
                player1: String::new(),
                player2: String::new(),
            },
        )
        .await
        .expect("register");
    }

    let (pool1, pool2) = (PoolId::new(), PoolId::new());
    app.tournament(
        t_id,
        TournamentCommand::GeneratePools {
            pools: vec![
                Pool {
                    id: pool1,
                    name: "P1".into(),
                    teams: p1.to_vec(),
                },
                Pool {
                    id: pool2,
                    name: "P2".into(),
                    teams: p2.to_vec(),
                },
            ],
        },
    )
    .await
    .expect("pools");

    let court = CourtId::new();
    app.tournament(
        t_id,
        TournamentCommand::ConfigureCourts {
            courts: vec![court],
        },
    )
    .await
    .expect("courts");
    app.tournament(t_id, TournamentCommand::StartPoolPhase)
        .await
        .expect("start pools");

    // In each pool: teams[0] wins both, teams[1] beats teams[2].
    for p in [&p1, &p2] {
        for (a, b) in [(p[0], p[1]), (p[0], p[2]), (p[1], p[2])] {
            let m = MatchId::new();
            app.match_cmd(
                m,
                MatchCommand::Schedule {
                    match_id: m,
                    tournament_id: t_id,
                    format: MatchFormat::BestOf1,
                    team_a: a,
                    team_b: b,
                    pool_id: Some(if p.as_ptr() == p1.as_ptr() {
                        pool1
                    } else {
                        pool2
                    }),
                },
            )
            .await
            .expect("schedule");
            app.match_cmd(m, MatchCommand::Start { court_id: court })
                .await
                .expect("start");
            app.match_cmd(m, MatchCommand::RecordSet { a: 21, b: 0 })
                .await
                .expect("record");
        }
    }

    let main_count = |view: &[app::BracketNodeView]| -> usize {
        let mut s = std::collections::HashSet::new();
        for n in view {
            if matches!(n.kind, BracketKind::Main) {
                for t in [n.team_a.clone(), n.team_b.clone()].into_iter().flatten() {
                    s.insert(t);
                }
            }
        }
        s.len()
    };

    app.generate_bracket(t_id, 1, None)
        .await
        .expect("draw per_pool=1");
    let one = main_count(&app.bracket_view(t_id).await.expect("view1"));

    app.generate_bracket(t_id, 2, None)
        .await
        .expect("draw per_pool=2");
    let two = main_count(&app.bracket_view(t_id).await.expect("view2"));

    assert_eq!(one, 2, "per_pool=1 → 1 team per pool in the main draw");
    assert_eq!(two, 4, "per_pool=2 → 2 teams per pool in the main draw");
    assert!(two > one, "raising per_pool enlarges the main draw");
}

/// A bracket match becomes playable as soon as both its teams are known —
/// recording a result must schedule the next round automatically, so the
/// operator can launch any match without first clicking "Avancer".
#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn recording_a_bracket_result_auto_advances() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");

    let t_id = TournamentId::new();
    app.tournament(
        t_id,
        TournamentCommand::Create {
            tournament_id: t_id,
            name: Name::parse("AutoAdvance").expect("valid name"),
            pool_format: MatchFormat::BestOf1,
            bracket_format: MatchFormat::BestOf1,
        },
    )
    .await
    .expect("create");

    // Two pools of three; in each, t0 beats both and t1 beats t2 → ranks 1/2/3.
    let p1 = [TeamId::new(), TeamId::new(), TeamId::new()];
    let p2 = [TeamId::new(), TeamId::new(), TeamId::new()];
    for (i, id) in p1.iter().chain(p2.iter()).enumerate() {
        app.tournament(
            t_id,
            TournamentCommand::RegisterTeam {
                team_id: *id,
                name: Name::parse(format!("T{i}")).expect("valid name"),
                player1: String::new(),
                player2: String::new(),
            },
        )
        .await
        .expect("register");
    }
    let (pool1, pool2) = (PoolId::new(), PoolId::new());
    app.tournament(
        t_id,
        TournamentCommand::GeneratePools {
            pools: vec![
                Pool {
                    id: pool1,
                    name: "P1".into(),
                    teams: p1.to_vec(),
                },
                Pool {
                    id: pool2,
                    name: "P2".into(),
                    teams: p2.to_vec(),
                },
            ],
        },
    )
    .await
    .expect("pools");
    let court = CourtId::new();
    app.tournament(
        t_id,
        TournamentCommand::ConfigureCourts {
            courts: vec![court],
        },
    )
    .await
    .expect("courts");
    app.tournament(t_id, TournamentCommand::StartPoolPhase)
        .await
        .expect("start pools");

    for (a, b, pool) in [
        (p1[0], p1[1], pool1),
        (p1[0], p1[2], pool1),
        (p2[0], p2[1], pool2),
        (p2[0], p2[2], pool2),
    ] {
        let m = MatchId::new();
        app.match_cmd(
            m,
            MatchCommand::Schedule {
                match_id: m,
                tournament_id: t_id,
                format: MatchFormat::BestOf1,
                team_a: a,
                team_b: b,
                pool_id: Some(pool),
            },
        )
        .await
        .expect("schedule");
        app.match_cmd(m, MatchCommand::Start { court_id: court })
            .await
            .expect("start");
        app.match_cmd(m, MatchCommand::RecordSet { a: 21, b: 0 })
            .await
            .expect("record");
    }

    // 2 qualified/pool → main draw of 4 (two semis + a final).
    app.generate_bracket_from_current_standings(t_id, 2, None)
        .await
        .expect("draw");

    // Play every playable bracket match via the auto-advancing path, never
    // calling advance_bracket. If auto-advance works, the final gets scheduled
    // and played; otherwise the loop runs dry after the semis.
    let mut rounds = 0;
    loop {
        let board = app.board(t_id).await.expect("board");
        let pending: Vec<MatchId> = board
            .matches
            .iter()
            .filter(|m| m.pool.is_none() && m.status == SchedStatus::Pending)
            .map(|m| m.id)
            .collect();
        if pending.is_empty() {
            break;
        }
        for id in pending {
            app.match_cmd(id, MatchCommand::Start { court_id: court })
                .await
                .expect("start bracket");
            app.record_set(id, 21, 0).await.expect("record bracket");
        }
        rounds += 1;
        assert!(rounds < 6, "bracket should converge");
    }

    // The main final exists, is decided, and was reached without a manual advance.
    let view = app.bracket_view(t_id).await.expect("view");
    let final_node = view
        .iter()
        .find(|n| matches!(n.kind, BracketKind::Main) && n.round == 2);
    let final_node = final_node.expect("a main final exists");
    assert!(
        final_node.team_a.is_some() && final_node.team_b.is_some(),
        "final has both teams"
    );
    assert!(
        final_node.winner.is_some(),
        "final was played thanks to auto-advance"
    );
    assert!(
        rounds >= 2,
        "took at least a semis round then a final round"
    );
}

/// Resetting a bracket match drops its result so it can be replayed: the match
/// is re-created fresh (teams still known) and any downstream match that used
/// its result is reconciled away.
#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn reset_bracket_match_clears_result_for_replay() {
    use domain::bracket::BracketCommand;

    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");

    let t_id = TournamentId::new();
    app.tournament(
        t_id,
        TournamentCommand::Create {
            tournament_id: t_id,
            name: Name::parse("Reset").expect("valid name"),
            pool_format: MatchFormat::BestOf1,
            bracket_format: MatchFormat::BestOf1,
        },
    )
    .await
    .expect("create");

    let teams = [TeamId::new(), TeamId::new(), TeamId::new(), TeamId::new()];
    for (i, id) in teams.iter().enumerate() {
        app.tournament(
            t_id,
            TournamentCommand::RegisterTeam {
                team_id: *id,
                name: Name::parse(format!("T{i}")).expect("valid name"),
                player1: String::new(),
                player2: String::new(),
            },
        )
        .await
        .expect("register");
    }
    let court = CourtId::new();
    app.tournament(
        t_id,
        TournamentCommand::ConfigureCourts {
            courts: vec![court],
        },
    )
    .await
    .expect("courts");

    // Draw a 4-team main bracket (two semis + final) and schedule the semis.
    app.bracket(
        t_id,
        BracketCommand::Draw {
            main_seeds: teams.to_vec(),
            consolation_seeds: vec![],
        },
    )
    .await
    .expect("draw");
    app.advance_bracket(t_id).await.expect("advance");

    // Play one semi.
    let semi = {
        let board = app.board(t_id).await.expect("board");
        board
            .matches
            .iter()
            .find(|m| m.pool.is_none() && m.status == SchedStatus::Pending)
            .map(|m| m.id)
            .expect("a semi is scheduled")
    };
    app.match_cmd(semi, MatchCommand::Start { court_id: court })
        .await
        .expect("start");
    app.record_set(semi, 21, 0).await.expect("record");

    let won = app
        .bracket_view(t_id)
        .await
        .expect("view")
        .iter()
        .filter(|n| matches!(n.kind, BracketKind::Main) && n.round == 1 && n.winner.is_some())
        .count();
    assert_eq!(won, 1, "one semi decided after playing it");

    // Reset the played semi.
    let done_id = {
        let board = app.board(t_id).await.expect("board");
        board
            .matches
            .iter()
            .find(|m| m.pool.is_none() && m.status == SchedStatus::Done)
            .map(|m| m.id)
            .expect("the played semi is done")
    };
    app.reset_bracket_match(done_id).await.expect("reset");

    // No semi is decided anymore, and both semis are pending again.
    let view = app.bracket_view(t_id).await.expect("view");
    let still_won = view
        .iter()
        .filter(|n| matches!(n.kind, BracketKind::Main) && n.round == 1 && n.winner.is_some())
        .count();
    assert_eq!(still_won, 0, "reset cleared the result");

    let board = app.board(t_id).await.expect("board");
    let pending = board
        .matches
        .iter()
        .filter(|m| m.pool.is_none() && m.status == SchedStatus::Pending)
        .count();
    assert_eq!(pending, 2, "both semis playable again after reset");

    // A pool match cannot be reset.
    let pm = MatchId::new();
    let pool = PoolId::new();
    app.match_cmd(
        pm,
        MatchCommand::Schedule {
            match_id: pm,
            tournament_id: t_id,
            format: MatchFormat::BestOf1,
            team_a: teams[0],
            team_b: teams[1],
            pool_id: Some(pool),
        },
    )
    .await
    .expect("schedule pool");
    assert!(
        app.reset_bracket_match(pm).await.is_err(),
        "pool match reset rejected"
    );
}

/// The bracket view carries each materialized node's match id and live score so
/// the operator can record a score straight in the bracket box (no detour via
/// the board).
#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn bracket_view_carries_match_id_and_live_score() {
    use domain::bracket::BracketCommand;

    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");

    let t_id = TournamentId::new();
    app.tournament(
        t_id,
        TournamentCommand::Create {
            tournament_id: t_id,
            name: Name::parse("Inline").expect("valid name"),
            pool_format: MatchFormat::BestOf1,
            bracket_format: MatchFormat::BestOf1,
        },
    )
    .await
    .expect("create");

    let teams = [TeamId::new(), TeamId::new(), TeamId::new(), TeamId::new()];
    for (i, id) in teams.iter().enumerate() {
        app.tournament(
            t_id,
            TournamentCommand::RegisterTeam {
                team_id: *id,
                name: Name::parse(format!("T{i}")).expect("valid name"),
                player1: String::new(),
                player2: String::new(),
            },
        )
        .await
        .expect("register");
    }
    let court = CourtId::new();
    app.tournament(
        t_id,
        TournamentCommand::ConfigureCourts {
            courts: vec![court],
        },
    )
    .await
    .expect("courts");

    app.bracket(
        t_id,
        BracketCommand::Draw {
            main_seeds: teams.to_vec(),
            consolation_seeds: vec![],
        },
    )
    .await
    .expect("draw");
    app.advance_bracket(t_id).await.expect("advance");

    // Both semis are materialized: each round-1 node carries a match id and an
    // empty (0-0, no sets) score.
    let view = app.bracket_view(t_id).await.expect("view");
    let semis: Vec<_> = view
        .iter()
        .filter(|n| matches!(n.kind, BracketKind::Main) && n.round == 1)
        .collect();
    assert_eq!(semis.len(), 2, "two semis drawn");
    for n in &semis {
        assert!(n.match_id.is_some(), "semi carries its match id");
        assert_eq!((n.points_a, n.points_b), (0, 0), "no score yet");
        assert!(n.sets.is_empty(), "no sets yet");
    }

    // Score one semi straight from its bracket node id: the same node now shows
    // the winner and the recorded set.
    let target = semis
        .iter()
        .find_map(|n| n.match_id)
        .expect("a semi match id");
    app.match_cmd(target, MatchCommand::Start { court_id: court })
        .await
        .expect("start");
    app.record_set(target, 21, 0).await.expect("record");

    let scored = app
        .bracket_view(t_id)
        .await
        .expect("view")
        .into_iter()
        .find(|n| n.match_id == Some(target))
        .expect("scored node present");
    assert!(scored.winner.is_some(), "winner shown in the box");
    assert_eq!(scored.sets, vec![(21, 0)], "recorded set shown in the box");
    assert_eq!((scored.points_a, scored.points_b), (21, 0), "points shown");
    assert!(!scored.irregular, "BWF-valid score not flagged");
}

/// A full bracket reset drops every finals match and the draw, returning to the
/// "not drawn" state; pool data is untouched and "Générer" can re-seed.
#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn reset_bracket_clears_the_whole_draw() {
    use domain::bracket::BracketCommand;

    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");

    let t_id = TournamentId::new();
    app.tournament(
        t_id,
        TournamentCommand::Create {
            tournament_id: t_id,
            name: Name::parse("ResetAll").expect("valid name"),
            pool_format: MatchFormat::BestOf1,
            bracket_format: MatchFormat::BestOf1,
        },
    )
    .await
    .expect("create");

    let teams = [TeamId::new(), TeamId::new(), TeamId::new(), TeamId::new()];
    for (i, id) in teams.iter().enumerate() {
        app.tournament(
            t_id,
            TournamentCommand::RegisterTeam {
                team_id: *id,
                name: Name::parse(format!("T{i}")).expect("valid name"),
                player1: String::new(),
                player2: String::new(),
            },
        )
        .await
        .expect("register");
    }
    app.bracket(
        t_id,
        BracketCommand::Draw {
            main_seeds: teams.to_vec(),
            consolation_seeds: vec![],
        },
    )
    .await
    .expect("draw");
    app.advance_bracket(t_id).await.expect("advance");
    assert!(
        !app.bracket_view(t_id).await.expect("view").is_empty(),
        "bracket drawn"
    );

    app.reset_bracket(t_id).await.expect("reset bracket");

    assert!(
        app.bracket_view(t_id).await.expect("view").is_empty(),
        "bracket cleared"
    );
    let finals = app
        .board(t_id)
        .await
        .expect("board")
        .matches
        .iter()
        .filter(|m| m.pool.is_none())
        .count();
    assert_eq!(finals, 0, "no finals matches remain");

    // Re-draw works after a reset.
    app.bracket(
        t_id,
        BracketCommand::Draw {
            main_seeds: teams.to_vec(),
            consolation_seeds: vec![],
        },
    )
    .await
    .expect("redraw after reset");
}

/// Per-round bracket format: setting the final (size 2) to best-of-3 makes a
/// final need two sets — one recorded set leaves it in progress.
#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn per_round_format_makes_the_final_best_of_3() {
    use domain::bracket::BracketCommand;

    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");

    let t_id = TournamentId::new();
    app.tournament(
        t_id,
        TournamentCommand::Create {
            tournament_id: t_id,
            name: Name::parse("RoundFmt").expect("valid name"),
            pool_format: MatchFormat::BestOf1,
            bracket_format: MatchFormat::BestOf1, // default 1 set
        },
    )
    .await
    .expect("create");

    let (a, b) = (TeamId::new(), TeamId::new());
    for (i, id) in [a, b].iter().enumerate() {
        app.tournament(
            t_id,
            TournamentCommand::RegisterTeam {
                team_id: *id,
                name: Name::parse(format!("T{i}")).expect("valid name"),
                player1: String::new(),
                player2: String::new(),
            },
        )
        .await
        .expect("register");
    }
    let court = CourtId::new();
    app.tournament(
        t_id,
        TournamentCommand::ConfigureCourts {
            courts: vec![court],
        },
    )
    .await
    .expect("courts");

    // Final (2 teams) is best-of-3.
    app.tournament(
        t_id,
        TournamentCommand::SetBracketRoundFormat {
            round_size: 2,
            format: MatchFormat::BestOf3,
        },
    )
    .await
    .expect("set round format");

    app.bracket(
        t_id,
        BracketCommand::Draw {
            main_seeds: vec![a, b],
            consolation_seeds: vec![],
        },
    )
    .await
    .expect("draw");
    app.advance_bracket(t_id).await.expect("advance");

    let final_id = {
        let board = app.board(t_id).await.expect("board");
        board
            .matches
            .iter()
            .find(|m| m.pool.is_none() && m.status == SchedStatus::Pending)
            .map(|m| m.id)
            .expect("final scheduled")
    };
    app.match_cmd(final_id, MatchCommand::Start { court_id: court })
        .await
        .expect("start");
    app.record_set(final_id, 21, 0).await.expect("set 1");

    // best-of-3 → one set is not enough; still playing.
    let still_playing = app
        .board(t_id)
        .await
        .expect("board")
        .matches
        .iter()
        .any(|m| m.id == final_id && m.status == SchedStatus::Playing);
    assert!(still_playing, "BO3 final still in progress after one set");

    app.record_set(final_id, 21, 0).await.expect("set 2");
    let done = app
        .board(t_id)
        .await
        .expect("board")
        .matches
        .iter()
        .any(|m| m.id == final_id && m.status == SchedStatus::Done);
    assert!(done, "BO3 final completes after the second set");
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn forfeit_team_concedes_pending_matches_and_badges_the_team() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");

    let t_id = TournamentId::new();
    let (a, b) = (TeamId::new(), TeamId::new());

    app.tournament(
        t_id,
        TournamentCommand::Create {
            tournament_id: t_id,
            name: Name::parse("Forfeit Open").expect("valid name"),
            pool_format: MatchFormat::BestOf1,
            bracket_format: MatchFormat::BestOf3,
        },
    )
    .await
    .expect("create");

    for (id, name) in [(a, "A"), (b, "B")] {
        app.tournament(
            t_id,
            TournamentCommand::RegisterTeam {
                team_id: id,
                name: Name::parse(name).expect("valid name"),
                player1: String::new(),
                player2: String::new(),
            },
        )
        .await
        .expect("register");
    }

    let pool = PoolId::new();
    app.tournament(
        t_id,
        TournamentCommand::GeneratePools {
            pools: vec![Pool {
                id: pool,
                name: "P1".into(),
                teams: vec![a, b],
            }],
        },
    )
    .await
    .expect("pools");

    app.tournament(
        t_id,
        TournamentCommand::ConfigureCourts {
            courts: vec![CourtId::new()],
        },
    )
    .await
    .expect("courts");

    app.tournament(t_id, TournamentCommand::StartPoolPhase)
        .await
        .expect("start pool phase");

    // A pending pool match A vs B.
    let m_id = MatchId::new();
    app.match_cmd(
        m_id,
        MatchCommand::Schedule {
            match_id: m_id,
            tournament_id: t_id,
            format: MatchFormat::BestOf1,
            team_a: a,
            team_b: b,
            pool_id: Some(pool),
        },
    )
    .await
    .expect("schedule");

    // Team A forfeits: its pending match is conceded to B, A is badged.
    app.forfeit_team(t_id, a).await.expect("forfeit");

    let board = app.board(t_id).await.expect("board");
    let m = board
        .matches
        .iter()
        .find(|m| m.id == m_id)
        .expect("match present");
    assert_eq!(m.status, SchedStatus::Done, "conceded match is done");

    let view = app
        .tournament_view(t_id)
        .await
        .expect("view")
        .expect("exists");
    let team_a = view.teams.iter().find(|t| t.id == a).expect("team A");
    assert!(team_a.forfeited, "forfeited team is badged");
    let team_b = view.teams.iter().find(|t| t.id == b).expect("team B");
    assert!(!team_b.forfeited, "opponent is not badged");
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn a_team_cannot_be_started_on_two_courts_at_once() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");

    let t_id = TournamentId::new();
    // Team A is shared by both matches; B and C are the opponents.
    let (a, b, c) = (TeamId::new(), TeamId::new(), TeamId::new());

    app.tournament(
        t_id,
        TournamentCommand::Create {
            tournament_id: t_id,
            name: Name::parse("Clash Open").expect("valid name"),
            pool_format: MatchFormat::BestOf1,
            bracket_format: MatchFormat::BestOf3,
        },
    )
    .await
    .expect("create");

    for (id, name) in [(a, "A"), (b, "B"), (c, "C")] {
        app.tournament(
            t_id,
            TournamentCommand::RegisterTeam {
                team_id: id,
                name: Name::parse(name).expect("valid name"),
                player1: String::new(),
                player2: String::new(),
            },
        )
        .await
        .expect("register");
    }

    let pool = PoolId::new();
    app.tournament(
        t_id,
        TournamentCommand::GeneratePools {
            pools: vec![Pool {
                id: pool,
                name: "P1".into(),
                teams: vec![a, b, c],
            }],
        },
    )
    .await
    .expect("pools");

    let (court1, court2) = (CourtId::new(), CourtId::new());
    app.tournament(
        t_id,
        TournamentCommand::ConfigureCourts {
            courts: vec![court1, court2],
        },
    )
    .await
    .expect("courts");

    app.tournament(t_id, TournamentCommand::StartPoolPhase)
        .await
        .expect("start pool phase");

    // m1: A vs B, m2: A vs C — both need team A.
    let (m1, m2) = (MatchId::new(), MatchId::new());
    for (id, opp) in [(m1, b), (m2, c)] {
        app.match_cmd(
            id,
            MatchCommand::Schedule {
                match_id: id,
                tournament_id: t_id,
                format: MatchFormat::BestOf1,
                team_a: a,
                team_b: opp,
                pool_id: Some(pool),
            },
        )
        .await
        .expect("schedule");
    }

    app.start_match(m1, court1).await.expect("m1 starts");

    // A is now on court1; starting m2 (also A) on court2 must be refused.
    let clash = app.start_match(m2, court2).await;
    assert!(
        clash.is_err(),
        "a team cannot play two courts simultaneously"
    );
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn partial_score_is_recorded_and_flagged_irregular() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");

    let t_id = TournamentId::new();
    let (a, b, c, d) = (TeamId::new(), TeamId::new(), TeamId::new(), TeamId::new());

    app.tournament(
        t_id,
        TournamentCommand::Create {
            tournament_id: t_id,
            name: Name::parse("Partial Open").expect("valid name"),
            pool_format: MatchFormat::BestOf1,
            bracket_format: MatchFormat::BestOf3,
        },
    )
    .await
    .expect("create");

    for (id, name) in [(a, "A"), (b, "B"), (c, "C"), (d, "D")] {
        app.tournament(
            t_id,
            TournamentCommand::RegisterTeam {
                team_id: id,
                name: Name::parse(name).expect("valid name"),
                player1: String::new(),
                player2: String::new(),
            },
        )
        .await
        .expect("register");
    }

    let pool = PoolId::new();
    app.tournament(
        t_id,
        TournamentCommand::GeneratePools {
            pools: vec![Pool {
                id: pool,
                name: "P1".into(),
                teams: vec![a, b, c, d],
            }],
        },
    )
    .await
    .expect("pools");

    let (court1, court2) = (CourtId::new(), CourtId::new());
    app.tournament(
        t_id,
        TournamentCommand::ConfigureCourts {
            courts: vec![court1, court2],
        },
    )
    .await
    .expect("courts");

    app.tournament(t_id, TournamentCommand::StartPoolPhase)
        .await
        .expect("start pool phase");

    // m1 gets a partial / non-BWF score, m2 a regular one.
    let (m1, m2) = (MatchId::new(), MatchId::new());
    for (id, ta, tb) in [(m1, a, b), (m2, c, d)] {
        app.match_cmd(
            id,
            MatchCommand::Schedule {
                match_id: id,
                tournament_id: t_id,
                format: MatchFormat::BestOf1,
                team_a: ta,
                team_b: tb,
                pool_id: Some(pool),
            },
        )
        .await
        .expect("schedule");
    }
    app.start_match(m1, court1).await.expect("m1 starts");
    app.start_match(m2, court2).await.expect("m2 starts");

    // 15-10 is not a valid BWF set, but the operator records it on purpose.
    app.submit_forced_score(m1, 15, 10)
        .await
        .expect("partial score");
    // 21-12 is valid: it must NOT be flagged.
    app.submit_score(m2, 21, 12).await.expect("regular score");

    let board = app.board(t_id).await.expect("board");
    let v1 = board.matches.iter().find(|m| m.id == m1).expect("m1");
    assert_eq!(v1.status, SchedStatus::Done, "forced score ends the match");
    assert!(v1.irregular, "non-BWF score is flagged");
    assert_eq!(v1.winner, Some(a), "higher side wins");
    assert_eq!((v1.points_a, v1.points_b), (15, 10));

    let v2 = board.matches.iter().find(|m| m.id == m2).expect("m2");
    assert!(!v2.irregular, "a valid BWF score is not flagged");

    // A tie cannot be forced.
    let m3 = MatchId::new();
    app.match_cmd(
        m3,
        MatchCommand::Schedule {
            match_id: m3,
            tournament_id: t_id,
            format: MatchFormat::BestOf1,
            team_a: a,
            team_b: c,
            pool_id: Some(pool),
        },
    )
    .await
    .expect("schedule m3");
    app.start_match(m3, court1).await.expect("m3 starts");
    assert!(
        app.submit_forced_score(m3, 12, 12).await.is_err(),
        "a tie is rejected"
    );
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn regenerating_pools_keeps_the_forecast_and_board_alive() {
    // Regression: regenerating pools leaves the old pool→court pins in the event
    // stream. Those stale pins must not silence the board nor empty the forecast
    // (the bug that hid every upcoming match behind a dead map).
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");

    let t_id = TournamentId::new();
    let (a, b, c, d) = (TeamId::new(), TeamId::new(), TeamId::new(), TeamId::new());

    app.tournament(
        t_id,
        TournamentCommand::Create {
            tournament_id: t_id,
            name: Name::parse("Reseed Forecast").expect("valid name"),
            pool_format: MatchFormat::BestOf1,
            bracket_format: MatchFormat::BestOf3,
        },
    )
    .await
    .expect("create");

    for (id, name) in [(a, "A"), (b, "B"), (c, "C"), (d, "D")] {
        app.tournament(
            t_id,
            TournamentCommand::RegisterTeam {
                team_id: id,
                name: Name::parse(name).expect("valid name"),
                player1: String::new(),
                player2: String::new(),
            },
        )
        .await
        .expect("register");
    }

    let (court1, court2) = (CourtId::new(), CourtId::new());
    app.tournament(
        t_id,
        TournamentCommand::ConfigureCourts {
            courts: vec![court1, court2],
        },
    )
    .await
    .expect("courts");

    // First pool generation, pinned to a court.
    let old_pool = PoolId::new();
    app.tournament(
        t_id,
        TournamentCommand::GeneratePools {
            pools: vec![Pool {
                id: old_pool,
                name: "P1".into(),
                teams: vec![a, b, c, d],
            }],
        },
    )
    .await
    .expect("pools v1");
    app.tournament(
        t_id,
        TournamentCommand::AssignPoolCourt {
            pool_id: old_pool,
            court_id: court1,
        },
    )
    .await
    .expect("pin old pool");

    // Regenerate: a brand-new pool id. The pin for `old_pool` is now stale.
    let new_pool = PoolId::new();
    app.tournament(
        t_id,
        TournamentCommand::GeneratePools {
            pools: vec![Pool {
                id: new_pool,
                name: "P1".into(),
                teams: vec![a, b, c, d],
            }],
        },
    )
    .await
    .expect("pools v2");

    app.tournament(t_id, TournamentCommand::StartPoolPhase)
        .await
        .expect("start pool phase");

    // A pending match in the *current* pool.
    let m1 = MatchId::new();
    app.match_cmd(
        m1,
        MatchCommand::Schedule {
            match_id: m1,
            tournament_id: t_id,
            format: MatchFormat::BestOf1,
            team_a: a,
            team_b: b,
            pool_id: Some(new_pool),
        },
    )
    .await
    .expect("schedule m1");

    // Forecast must still list the upcoming match despite the stale pin.
    let forecast = app.schedule(t_id).await.expect("schedule");
    let in_forecast = forecast
        .iter()
        .flat_map(|c| c.matches.iter())
        .any(|m| m.id == m1);
    assert!(in_forecast, "stale pins must not hide upcoming matches");

    // The board must still suggest the match on a free court.
    let board = app.board(t_id).await.expect("board");
    let suggested = board
        .courts
        .iter()
        .filter_map(|c| c.next.as_ref())
        .any(|s| s.match_id == m1);
    assert!(suggested, "stale pins must not silence the board");

    // The stale pin is cleaned up at regeneration: the view exposes no pin for
    // the dropped pool.
    let view = app
        .tournament_view(t_id)
        .await
        .expect("view")
        .expect("exists");
    assert!(
        !view.pool_courts.iter().any(|pc| pc.pool == old_pool),
        "stale pin removed at pool regeneration"
    );
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn forecast_eta_skips_finished_matches() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");

    let t_id = TournamentId::new();
    app.tournament(
        t_id,
        TournamentCommand::Create {
            tournament_id: t_id,
            name: Name::parse("ETA Open").expect("valid name"),
            pool_format: MatchFormat::BestOf1,
            bracket_format: MatchFormat::BestOf3,
        },
    )
    .await
    .expect("create");

    let (a, b, c) = (TeamId::new(), TeamId::new(), TeamId::new());
    for (id, name) in [(a, "A"), (b, "B"), (c, "C")] {
        app.tournament(
            t_id,
            TournamentCommand::RegisterTeam {
                team_id: id,
                name: Name::parse(name).expect("valid name"),
                player1: String::new(),
                player2: String::new(),
            },
        )
        .await
        .expect("register");
    }

    let pool = PoolId::new();
    app.tournament(
        t_id,
        TournamentCommand::GeneratePools {
            pools: vec![Pool {
                id: pool,
                name: "P1".into(),
                teams: vec![a, b, c],
            }],
        },
    )
    .await
    .expect("pools");

    let court = CourtId::new();
    app.tournament(
        t_id,
        TournamentCommand::ConfigureCourts {
            courts: vec![court],
        },
    )
    .await
    .expect("courts");

    app.tournament(t_id, TournamentCommand::StartPoolPhase)
        .await
        .expect("start pool phase");

    let (m1, m2, m3) = (MatchId::new(), MatchId::new(), MatchId::new());
    for (m_id, ta, tb) in [(m1, a, b), (m2, a, c), (m3, b, c)] {
        app.match_cmd(
            m_id,
            MatchCommand::Schedule {
                match_id: m_id,
                tournament_id: t_id,
                format: MatchFormat::BestOf1,
                team_a: ta,
                team_b: tb,
                pool_id: Some(pool),
            },
        )
        .await
        .expect("schedule");
    }

    // Play m1 to completion: it must stop occupying a forecast slot.
    app.match_cmd(m1, MatchCommand::Start { court_id: court })
        .await
        .expect("start m1");
    app.match_cmd(m1, MatchCommand::RecordSet { a: 21, b: 15 })
        .await
        .expect("score m1");

    let forecast = app.schedule(t_id).await.expect("schedule");
    let eta_of = |id: MatchId| {
        forecast
            .iter()
            .flat_map(|fc| fc.matches.iter())
            .find(|m| m.id == id)
            .map(|m| (m.status, m.eta_min))
            .expect("match in forecast")
    };

    assert_eq!(
        eta_of(m1),
        (SchedStatus::Done, 0),
        "finished match has no ETA"
    );
    assert_eq!(
        eta_of(m2),
        (SchedStatus::Pending, 0),
        "next match plays now — the finished one no longer counts ahead"
    );
    assert_eq!(
        eta_of(m3),
        (SchedStatus::Pending, 15),
        "one remaining match ahead, not two"
    );

    // A live match occupies slot 0; the pending one queues right behind it.
    app.match_cmd(m2, MatchCommand::Start { court_id: court })
        .await
        .expect("start m2");
    let forecast = app.schedule(t_id).await.expect("schedule");
    let eta_of = |id: MatchId| {
        forecast
            .iter()
            .flat_map(|fc| fc.matches.iter())
            .find(|m| m.id == id)
            .map(|m| (m.status, m.eta_min))
            .expect("match in forecast")
    };
    assert_eq!(eta_of(m2), (SchedStatus::Playing, 0));
    assert_eq!(eta_of(m3), (SchedStatus::Pending, 15));
}

/// Two pools of three, pool phase played: in each pool `t[0]` beats both and
/// `t[1]` beats `t[2]`, so ranks are 1/2/3.
struct TwoPools {
    t_id: TournamentId,
    p1: [TeamId; 3],
    court: CourtId,
}

async fn two_pools_played(app: &App, format: MatchFormat) -> TwoPools {
    two_pools_with_results(app, format, POOL_MATCHES).await
}

/// Six pool matches over two pools of three.
const POOL_MATCHES: usize = 6;

/// Two pools of three, of which only the first `results` matches are played.
async fn two_pools_with_results(app: &App, format: MatchFormat, results: usize) -> TwoPools {
    let mut left_to_play = results;
    let t_id = TournamentId::new();
    app.tournament(
        t_id,
        TournamentCommand::Create {
            tournament_id: t_id,
            name: Name::parse("TwoPools").expect("valid name"),
            pool_format: MatchFormat::BestOf1,
            bracket_format: format,
        },
    )
    .await
    .expect("create");
    let p1 = [TeamId::new(), TeamId::new(), TeamId::new()];
    let p2 = [TeamId::new(), TeamId::new(), TeamId::new()];
    for (i, id) in p1.iter().chain(p2.iter()).enumerate() {
        app.tournament(
            t_id,
            TournamentCommand::RegisterTeam {
                team_id: *id,
                name: Name::parse(format!("T{i}")).expect("valid name"),
                player1: String::new(),
                player2: String::new(),
            },
        )
        .await
        .expect("register");
    }
    let (pool1, pool2) = (PoolId::new(), PoolId::new());
    app.tournament(
        t_id,
        TournamentCommand::GeneratePools {
            pools: vec![
                Pool {
                    id: pool1,
                    name: "P1".into(),
                    teams: p1.to_vec(),
                },
                Pool {
                    id: pool2,
                    name: "P2".into(),
                    teams: p2.to_vec(),
                },
            ],
        },
    )
    .await
    .expect("pools");
    let court = CourtId::new();
    app.tournament(
        t_id,
        TournamentCommand::ConfigureCourts {
            courts: vec![court],
        },
    )
    .await
    .expect("courts");
    app.tournament(t_id, TournamentCommand::StartPoolPhase)
        .await
        .expect("start pools");
    for (pool_teams, pool) in [(p1, pool1), (p2, pool2)] {
        for (winner, loser) in [(0, 1), (0, 2), (1, 2)] {
            let m = MatchId::new();
            app.match_cmd(
                m,
                MatchCommand::Schedule {
                    match_id: m,
                    tournament_id: t_id,
                    format: MatchFormat::BestOf1,
                    team_a: pool_teams[winner],
                    team_b: pool_teams[loser],
                    pool_id: Some(pool),
                },
            )
            .await
            .expect("schedule");
            if left_to_play == 0 {
                continue;
            }
            left_to_play -= 1;
            app.match_cmd(m, MatchCommand::Start { court_id: court })
                .await
                .expect("start");
            app.record_set(m, 21, 0).await.expect("record");
        }
    }
    TwoPools { t_id, p1, court }
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn forfeited_team_concedes_its_bracket_matches_as_they_are_drawn() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");
    let fx = two_pools_played(&app, MatchFormat::BestOf1).await;
    app.forfeit_team(fx.t_id, fx.p1[0]).await.expect("forfeit");

    app.generate_bracket(fx.t_id, 2, None).await.expect("draw");

    let board = app.board(fx.t_id).await.expect("board");
    let forfeited: Vec<_> = board
        .matches
        .iter()
        .filter(|m| m.pool.is_none() && (m.team_a == fx.p1[0] || m.team_b == fx.p1[0]))
        .collect();
    assert_eq!(
        forfeited.len(),
        1,
        "the forfeited team's semifinal is drawn"
    );
    assert_eq!(
        forfeited[0].status,
        SchedStatus::Done,
        "and conceded at once"
    );
    assert_ne!(forfeited[0].winner, Some(fx.p1[0]), "to the opponent");
}

async fn live_semifinal(app: &App, fx: &TwoPools) -> MatchId {
    app.generate_bracket(fx.t_id, 2, None).await.expect("draw");
    let semi = app
        .board(fx.t_id)
        .await
        .expect("board")
        .matches
        .iter()
        .find(|m| m.pool.is_none() && m.status == SchedStatus::Pending)
        .expect("a pending semifinal")
        .id;
    app.start_match(semi, fx.court).await.expect("start semi");
    semi
}

async fn status_of(app: &App, fx: &TwoPools, id: MatchId) -> SchedStatus {
    app.board(fx.t_id)
        .await
        .expect("board")
        .matches
        .iter()
        .find(|m| m.id == id)
        .expect("match on board")
        .status
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn out_of_rules_score_asks_for_confirmation_and_keeps_the_match_live() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");
    let fx = two_pools_played(&app, MatchFormat::BestOf3).await;
    let semi = live_semifinal(&app, &fx).await;

    let outcome = app.submit_score(semi, 21, 20).await;

    assert!(
        matches!(outcome, Err(AppError::NeedsConfirmation(_))),
        "got {outcome:?}"
    );
    assert_eq!(status_of(&app, &fx, semi).await, SchedStatus::Playing);
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn confirmed_out_of_rules_score_ends_the_match() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");
    let fx = two_pools_played(&app, MatchFormat::BestOf3).await;
    let semi = live_semifinal(&app, &fx).await;

    app.submit_forced_score(semi, 15, 3)
        .await
        .expect("forced score");

    assert_eq!(status_of(&app, &fx, semi).await, SchedStatus::Done);
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn free_scoring_ends_the_match_on_an_out_of_rules_score_without_asking() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");
    let fx = two_pools_played(&app, MatchFormat::BestOf3).await;
    let semi = live_semifinal(&app, &fx).await;
    app.set_scoring_rule(fx.t_id, ScoringRule::Free)
        .await
        .expect("free scoring");

    app.submit_score(semi, 0, 9).await.expect("free score");

    assert_eq!(status_of(&app, &fx, semi).await, SchedStatus::Done);
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn back_to_bwf_scoring_asks_again_for_an_out_of_rules_score() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");
    let fx = two_pools_played(&app, MatchFormat::BestOf3).await;
    let semi = live_semifinal(&app, &fx).await;
    app.set_scoring_rule(fx.t_id, ScoringRule::Free).await.expect("free");
    app.set_scoring_rule(fx.t_id, ScoringRule::Bwf).await.expect("bwf");

    let outcome = app.submit_score(semi, 0, 9).await;

    assert!(
        matches!(outcome, Err(AppError::NeedsConfirmation(_))),
        "got {outcome:?}"
    );
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn tournament_view_shows_the_scoring_rule() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");
    let fx = two_pools_played(&app, MatchFormat::BestOf1).await;
    app.set_scoring_rule(fx.t_id, ScoringRule::Free).await.expect("free");

    let view = app.tournament_view(fx.t_id).await.expect("view").expect("exists");

    assert_eq!(view.scoring_rule, ScoringRule::Free);
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn forced_score_cannot_overwrite_a_finished_match() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");
    let fx = two_pools_played(&app, MatchFormat::BestOf1).await;
    let semi = live_semifinal(&app, &fx).await;
    app.submit_score(semi, 21, 5).await.expect("regular score");

    let outcome = app.submit_forced_score(semi, 3, 15).await;

    assert!(
        outcome.is_err(),
        "a finished match is corrected, not re-entered"
    );
}

/// Start and win (side A, 21-0) every pending bracket match, round after round,
/// until `rounds` rounds have been played.
async fn play_bracket_rounds(app: &App, fx: &TwoPools, rounds: usize) {
    for _ in 0..rounds {
        let pending: Vec<MatchId> = app
            .board(fx.t_id)
            .await
            .expect("board")
            .matches
            .iter()
            .filter(|m| m.pool.is_none() && m.status == SchedStatus::Pending)
            .map(|m| m.id)
            .collect();
        for id in pending {
            app.start_match(id, fx.court).await.expect("start");
            app.submit_score(id, 21, 0).await.expect("score");
        }
    }
}

async fn main_match(app: &App, fx: &TwoPools, round: u8) -> Option<MatchId> {
    app.bracket_view(fx.t_id)
        .await
        .expect("bracket")
        .iter()
        .find(|n| n.kind == BracketKind::Main && n.round == round)
        .and_then(|n| n.match_id)
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn flipping_a_semifinal_after_the_final_was_played_asks_for_confirmation() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");
    let fx = two_pools_played(&app, MatchFormat::BestOf1).await;
    app.generate_bracket(fx.t_id, 2, None).await.expect("draw");
    play_bracket_rounds(&app, &fx, 2).await;
    let semi = main_match(&app, &fx, 1).await.expect("semi");
    let final_match = main_match(&app, &fx, 2).await.expect("final");

    let outcome = app.resubmit_score(semi, 5, 21).await;

    assert!(
        matches!(outcome, Err(AppError::NeedsConfirmation(_))),
        "got {outcome:?}"
    );
    assert_eq!(
        main_match(&app, &fx, 2).await,
        Some(final_match),
        "final kept"
    );
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn confirmed_flip_replaces_the_played_final() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");
    let fx = two_pools_played(&app, MatchFormat::BestOf1).await;
    app.generate_bracket(fx.t_id, 2, None).await.expect("draw");
    play_bracket_rounds(&app, &fx, 2).await;
    let semi = main_match(&app, &fx, 1).await.expect("semi");
    let final_match = main_match(&app, &fx, 2).await.expect("final");

    app.resubmit_score_cascading(semi, 5, 21)
        .await
        .expect("confirmed flip");

    let replayed = main_match(&app, &fx, 2)
        .await
        .expect("a new final is drawn");
    assert_ne!(replayed, final_match);
    assert_eq!(status_of(&app, &fx, replayed).await, SchedStatus::Pending);
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn flipping_a_semifinal_before_the_final_starts_needs_no_confirmation() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");
    let fx = two_pools_played(&app, MatchFormat::BestOf1).await;
    app.generate_bracket(fx.t_id, 2, None).await.expect("draw");
    play_bracket_rounds(&app, &fx, 1).await;
    let semi = main_match(&app, &fx, 1).await.expect("semi");

    app.resubmit_score(semi, 5, 21).await.expect("flip");

    let final_match = main_match(&app, &fx, 2).await.expect("final redrawn");
    assert_eq!(
        status_of(&app, &fx, final_match).await,
        SchedStatus::Pending
    );
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn forced_correction_also_redraws_the_downstream_bracket() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");
    let fx = two_pools_played(&app, MatchFormat::BestOf1).await;
    app.generate_bracket(fx.t_id, 2, None).await.expect("draw");
    play_bracket_rounds(&app, &fx, 1).await;
    let semi = main_match(&app, &fx, 1).await.expect("semi");
    let stale_final = main_match(&app, &fx, 2).await.expect("final");

    app.resubmit_score(semi, 3, 15).await.expect("forced flip");

    let final_match = main_match(&app, &fx, 2).await.expect("final redrawn");
    assert_ne!(final_match, stale_final, "the stale final is replaced");
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn board_only_shows_the_matches_of_its_own_tournament() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");
    let own = two_pools_played(&app, MatchFormat::BestOf1).await;
    two_pools_played(&app, MatchFormat::BestOf1).await;

    let board = app.board(own.t_id).await.expect("board");

    assert_eq!(
        board.matches.len(),
        6,
        "the six pool matches of this tournament"
    );
    assert!(board.matches.iter().all(|m| m.tournament == own.t_id));
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn standings_only_count_the_matches_of_their_own_tournament() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");
    let own = two_pools_played(&app, MatchFormat::BestOf1).await;
    two_pools_played(&app, MatchFormat::BestOf1).await;

    let standings = app.standings(own.t_id).await.expect("standings");

    let played: u32 = standings
        .iter()
        .flat_map(|pool| pool.rows.iter())
        .map(|row| row.played)
        .sum();
    assert_eq!(played, 12, "six matches, two teams each");
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn drawing_with_unplayed_pool_matches_asks_for_confirmation() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");
    let fx = two_pools_with_results(&app, MatchFormat::BestOf1, POOL_MATCHES - 1).await;

    let refused = app.generate_bracket(fx.t_id, 2, None).await;

    assert!(
        matches!(refused, Err(AppError::NeedsConfirmation(ref m)) if m.starts_with("1 match(s)")),
        "{refused:?}"
    );
    let board = app.board(fx.t_id).await.expect("board");
    assert!(
        board.matches.iter().all(|m| m.pool.is_some()),
        "nothing drawn"
    );
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn confirmed_draw_uses_the_provisional_standings() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");
    let fx = two_pools_with_results(&app, MatchFormat::BestOf1, POOL_MATCHES - 1).await;

    let drawn = app
        .generate_bracket_from_current_standings(fx.t_id, 2, None)
        .await;

    assert!(drawn.is_ok(), "{drawn:?}");
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn repechage_total_outside_the_teams_still_playing_is_refused() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");
    let fx = two_pools_played(&app, MatchFormat::BestOf1).await;

    let refused = app.generate_bracket(fx.t_id, 2, Some(7)).await;

    assert!(
        matches!(refused, Err(AppError::Command(ref m)) if m == "total de qualifiés entre 4 et 6"),
        "{refused:?}"
    );
}

async fn phase_of(app: &App, t_id: TournamentId) -> Phase {
    app.tournament_view(t_id)
        .await
        .expect("view")
        .expect("tournament exists")
        .phase
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn drawing_the_bracket_starts_the_bracket_phase() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");
    let fx = two_pools_played(&app, MatchFormat::BestOf1).await;

    app.generate_bracket(fx.t_id, 2, None).await.expect("draw");

    assert_eq!(phase_of(&app, fx.t_id).await, Phase::BracketPhase);
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn redrawing_the_bracket_keeps_the_bracket_phase() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");
    let fx = two_pools_played(&app, MatchFormat::BestOf1).await;
    app.generate_bracket(fx.t_id, 2, None).await.expect("draw");

    let redrawn = app.generate_bracket(fx.t_id, 2, None).await;

    assert!(redrawn.is_ok(), "{redrawn:?}");
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn resetting_the_bracket_reopens_the_pool_phase() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");
    let fx = two_pools_played(&app, MatchFormat::BestOf1).await;
    app.generate_bracket(fx.t_id, 2, None).await.expect("draw");

    app.reset_bracket(fx.t_id).await.expect("reset bracket");

    assert_eq!(phase_of(&app, fx.t_id).await, Phase::PoolPhase);
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn a_pool_can_be_pinned_again_after_a_bracket_reset() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");
    let fx = two_pools_played(&app, MatchFormat::BestOf1).await;
    app.generate_bracket(fx.t_id, 2, None).await.expect("draw");
    app.reset_bracket(fx.t_id).await.expect("reset bracket");
    let view = app
        .tournament_view(fx.t_id)
        .await
        .expect("view")
        .expect("exists");

    let pinned = app
        .tournament(
            fx.t_id,
            TournamentCommand::AssignPoolCourt {
                pool_id: view.pools[0].id,
                court_id: fx.court,
            },
        )
        .await;

    assert!(pinned.is_ok(), "{pinned:?}");
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn resetting_a_bracket_never_drawn_leaves_the_pool_phase() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");
    let fx = two_pools_played(&app, MatchFormat::BestOf1).await;

    let reset = app.reset_bracket(fx.t_id).await;

    assert!(reset.is_ok(), "{reset:?}");
    assert_eq!(phase_of(&app, fx.t_id).await, Phase::PoolPhase);
}

async fn tournament_with_one_court(app: &App) -> TournamentId {
    let t_id = TournamentId::new();
    app.tournament(
        t_id,
        TournamentCommand::Create {
            tournament_id: t_id,
            name: Name::parse("Terrain en plus").expect("valid name"),
            pool_format: MatchFormat::BestOf1,
            bracket_format: MatchFormat::BestOf3,
        },
    )
    .await
    .expect("create");
    app.tournament(
        t_id,
        TournamentCommand::ConfigureCourts {
            courts: vec![CourtId::new()],
        },
    )
    .await
    .expect("courts");
    t_id
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn an_added_court_takes_the_next_waiting_match() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");
    let t_id = tournament_with_one_court(&app).await;
    // One match plays on the single court, one waits: the added court takes it.
    for _ in 0..2 {
        let m = MatchId::new();
        app.match_cmd(
            m,
            MatchCommand::Schedule {
                match_id: m,
                tournament_id: t_id,
                format: MatchFormat::BestOf1,
                team_a: TeamId::new(),
                team_b: TeamId::new(),
                pool_id: Some(PoolId::new()),
            },
        )
        .await
        .expect("schedule");
    }
    app.dispatch_courts(t_id)
        .await
        .expect("dispatch on one court");
    app.tournament(
        t_id,
        TournamentCommand::AddCourt {
            court_id: CourtId::new(),
        },
    )
    .await
    .expect("add court");

    let started = app.dispatch_courts(t_id).await.expect("dispatch").started;

    assert_eq!(started.len(), 1, "the added court starts the waiting match");
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn an_added_court_shows_in_the_tournament() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");
    let t_id = tournament_with_one_court(&app).await;
    let added = CourtId::new();

    app.tournament(t_id, TournamentCommand::AddCourt { court_id: added })
        .await
        .expect("add court");

    let view = app
        .tournament_view(t_id)
        .await
        .expect("view")
        .expect("exists");
    assert_eq!(view.courts.last(), Some(&added));
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn tournament_list_gives_each_creation_date() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");
    let t_id = TournamentId::new();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock after 1970")
        .as_secs();
    app.tournament(
        t_id,
        TournamentCommand::Create {
            tournament_id: t_id,
            name: Name::parse("Dated Open").expect("valid name"),
            pool_format: MatchFormat::BestOf1,
            bracket_format: MatchFormat::BestOf3,
        },
    )
    .await
    .expect("create");

    let listed = app.list_tournaments().await.expect("list");

    let entry = listed.iter().find(|t| t.id == t_id).expect("listed");
    assert!(
        entry.created_at.abs_diff(now) < 120,
        "created_at {} should be close to now {now}",
        entry.created_at
    );
    app.delete_tournament(t_id).await.expect("cleanup");
}

#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn tournament_list_agrees_with_each_tournament_view() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");

    let listed = app.list_tournaments().await.expect("list");

    for summary in listed {
        let view = app
            .tournament_view(summary.id)
            .await
            .expect("view")
            .expect("listed tournament exists");
        assert_eq!(
            (summary.name.as_str(), summary.phase),
            (view.name.as_str(), view.phase),
            "tournament {}",
            summary.id
        );
    }
}

async fn late_team_in_first_pool(app: &App) -> (TwoPools, PoolId, TeamId) {
    let fx = two_pools_with_results(app, MatchFormat::BestOf1, 0).await;
    let view = app.tournament_view(fx.t_id).await.expect("view").expect("exists");
    let pool_id = view
        .pools
        .iter()
        .find(|pool| pool.teams.contains(&fx.p1[0]))
        .expect("first pool")
        .id;
    let late = TeamId::new();
    app.register_late_team(
        fx.t_id,
        LateTeam {
            team_id: late,
            name: Name::parse("Retardataires").expect("valid name"),
            player1: "Alice".into(),
            player2: "Bob".into(),
            pool_id,
        },
    )
    .await
    .expect("late team");
    (fx, pool_id, late)
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn a_late_team_shows_in_its_pool() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");

    let (fx, pool_id, late) = late_team_in_first_pool(&app).await;

    let view = app.tournament_view(fx.t_id).await.expect("view").expect("exists");
    let pool = view.pools.iter().find(|pool| pool.id == pool_id).expect("pool");
    assert!(pool.teams.contains(&late));
    app.delete_tournament(fx.t_id).await.expect("cleanup");
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn a_late_team_gets_a_match_against_each_team_of_its_pool() {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");

    let (fx, pool_id, late) = late_team_in_first_pool(&app).await;

    let mut opponents: Vec<TeamId> = app
        .board(fx.t_id)
        .await
        .expect("board")
        .matches
        .into_iter()
        .filter(|m| m.pool == Some(pool_id) && (m.team_a == late || m.team_b == late))
        .map(|m| if m.team_a == late { m.team_b } else { m.team_a })
        .collect();
    opponents.sort();
    let mut expected = fx.p1.to_vec();
    expected.sort();
    assert_eq!(opponents, expected);
    app.delete_tournament(fx.t_id).await.expect("cleanup");
}
