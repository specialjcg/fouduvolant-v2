//! Resilience scenarios: a tournament hit by the things that happen on a real
//! day — a team withdrawing before, during or after its matches, a court added
//! or lost, a match pulled off its court, a score corrected late — played end to
//! end, with the board checked for broken invariants after every step.
//!
//! Ignored by default — it needs a running database. Run with:
//!   DATABASE_URL=postgresql://fouduvolant:fouduvolant@localhost:5432/fouduvolant \
//!     cargo test -p app --test resilience -- --ignored
//!
//! A red test here is a known weakness, listed in `docs/resilience.md`.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use domain::ids::{CourtId, PoolId, TeamId, TournamentId};
use domain::name::Name;
use domain::scheduling::{MatchView, SchedStatus};
use domain::score::MatchFormat;
use domain::tournament::{Pool, TournamentCommand};

use app::App;

fn database_url() -> String {
    std::env::var("DATABASE_URL").expect("set DATABASE_URL to a running PostgreSQL instance")
}

async fn connected_app() -> App {
    let app = App::connect(&database_url()).await;
    app.run_migrations().await.expect("migrations");
    app
}

/// Upper bound on dispatch/score rounds: a tournament still running after it is stuck.
const MAX_ROUNDS: usize = 400;

/// Points of the winning side of a set in these scenarios.
const WINNING_POINTS: u8 = 21;

struct Day {
    t_id: TournamentId,
    teams: Vec<TeamId>,
    pools: Vec<PoolId>,
}

/// A tournament in pool phase: `teams` teams split round-robin into `pools`
/// pools, `courts` courts, every pool match scheduled.
async fn pool_day(app: &App, teams: usize, pools: usize, courts: usize) -> Day {
    let t_id = TournamentId::new();
    app.tournament(
        t_id,
        TournamentCommand::Create {
            tournament_id: t_id,
            name: Name::parse("Imprevus").expect("valid name"),
            pool_format: MatchFormat::BestOf1,
            bracket_format: MatchFormat::BestOf1,
        },
    )
    .await
    .expect("create");
    let team_ids: Vec<TeamId> = (0..teams).map(|_| TeamId::new()).collect();
    for (index, team_id) in team_ids.iter().enumerate() {
        app.tournament(
            t_id,
            TournamentCommand::RegisterTeam {
                team_id: *team_id,
                name: Name::parse(format!("E{index}")).expect("valid name"),
                player1: format!("J{index}a"),
                player2: format!("J{index}b"),
            },
        )
        .await
        .expect("register");
    }
    let pool_ids: Vec<PoolId> = (0..pools).map(|_| PoolId::new()).collect();
    let pool_list = pool_ids
        .iter()
        .enumerate()
        .map(|(pool_index, id)| Pool {
            id: *id,
            name: format!("P{pool_index}"),
            teams: team_ids
                .iter()
                .enumerate()
                .filter(|(team_index, _)| team_index % pools == pool_index)
                .map(|(_, team_id)| *team_id)
                .collect(),
        })
        .collect();
    app.tournament(t_id, TournamentCommand::GeneratePools { pools: pool_list })
        .await
        .expect("pools");
    app.tournament(
        t_id,
        TournamentCommand::ConfigureCourts {
            courts: (0..courts).map(|_| CourtId::new()).collect(),
        },
    )
    .await
    .expect("courts");
    app.tournament(t_id, TournamentCommand::StartPoolPhase)
        .await
        .expect("start pools");
    for pool_id in &pool_ids {
        app.generate_pool_matches(t_id, *pool_id)
            .await
            .expect("pool matches");
    }
    Day {
        t_id,
        teams: team_ids,
        pools: pool_ids,
    }
}

async fn matches(app: &App, t_id: TournamentId) -> Vec<MatchView> {
    app.board(t_id).await.expect("board").matches
}

async fn forfeited_teams(app: &App, t_id: TournamentId) -> HashSet<TeamId> {
    app.tournament_view(t_id)
        .await
        .expect("view")
        .expect("tournament exists")
        .teams
        .iter()
        .filter(|team| team.forfeited)
        .map(|team| team.id)
        .collect()
}

/// Every rule the board must keep whatever happened; returns the broken ones.
async fn broken_invariants(app: &App, t_id: TournamentId) -> Vec<String> {
    let board = matches(app, t_id).await;
    let forfeited = forfeited_teams(app, t_id).await;
    let courts: HashSet<CourtId> = app
        .tournament_view(t_id)
        .await
        .expect("view")
        .expect("tournament exists")
        .courts
        .into_iter()
        .collect();
    let mut broken = Vec::new();
    let mut busy_teams: HashMap<TeamId, usize> = HashMap::new();
    let mut busy_courts: HashMap<CourtId, usize> = HashMap::new();
    for live in board.iter().filter(|m| m.status == SchedStatus::Playing) {
        *busy_teams.entry(live.team_a).or_default() += 1;
        *busy_teams.entry(live.team_b).or_default() += 1;
        match live.court {
            Some(court) => {
                *busy_courts.entry(court).or_default() += 1;
                if !courts.contains(&court) {
                    broken.push(format!("match {} sur un terrain inconnu", live.id.0));
                }
            }
            None => broken.push(format!("match {} en cours sans terrain", live.id.0)),
        }
        if forfeited.contains(&live.team_a) || forfeited.contains(&live.team_b) {
            broken.push(format!("match {} lancé avec une équipe forfait", live.id.0));
        }
    }
    broken.extend(
        busy_teams
            .values()
            .filter(|count| **count > 1)
            .map(|count| format!("une équipe joue {count} matchs à la fois")),
    );
    broken.extend(
        busy_courts
            .values()
            .filter(|count| **count > 1)
            .map(|count| format!("un terrain porte {count} matchs à la fois")),
    );
    broken.extend(
        board
            .iter()
            .filter(|m| m.status == SchedStatus::Done && m.winner.is_none())
            .map(|m| format!("match {} terminé sans vainqueur", m.id.0)),
    );
    broken.extend(
        board
            .iter()
            .filter(|m| m.status == SchedStatus::Pending)
            .filter(|m| forfeited.contains(&m.team_a) || forfeited.contains(&m.team_b))
            .map(|m| format!("match {} en attente avec une équipe forfait", m.id.0)),
    );
    broken.extend(unplayable_proposals(app, t_id).await);
    broken
}

/// A free court must not show first a match whose team is on another court
/// while the plan holds a match it can start now.
async fn unplayable_proposals(app: &App, t_id: TournamentId) -> Vec<String> {
    let board = app.board(t_id).await.expect("board");
    let schedule = app.schedule(t_id).await.expect("schedule");
    let on_court: HashSet<TeamId> = board
        .matches
        .iter()
        .filter(|m| m.status == SchedStatus::Playing)
        .flat_map(|m| [m.team_a, m.team_b])
        .collect();
    board
        .courts
        .iter()
        .filter(|lane| lane.current.is_none() && lane.next.is_some())
        .filter_map(|lane| {
            let first = schedule
                .iter()
                .find(|forecast| forecast.court == lane.court)?
                .matches
                .iter()
                .find(|m| m.status == SchedStatus::Pending)?;
            let shown = board.matches.iter().find(|m| m.id == first.id)?;
            (on_court.contains(&shown.team_a) || on_court.contains(&shown.team_b)).then(|| {
                format!("terrain libre : match {} proposé alors qu'une équipe joue", shown.id.0)
            })
        })
        .collect()
}

/// Score every live match (side A wins, loser at `loser_points`).
async fn finish_live_matches(app: &App, t_id: TournamentId, loser_points: u8) {
    for live in matches(app, t_id)
        .await
        .iter()
        .filter(|m| m.status == SchedStatus::Playing)
    {
        app.submit_score(live.id, WINNING_POINTS, loser_points)
            .await
            .expect("score");
    }
}

fn all_pool_matches_done(board: &[MatchView]) -> bool {
    board
        .iter()
        .filter(|m| m.pool.is_some())
        .all(|m| m.status == SchedStatus::Done)
}

fn bracket_drawn(board: &[MatchView]) -> bool {
    board.iter().any(|m| m.pool.is_none())
}

/// What an organiser does when dispatch starts nothing but matches still wait:
/// launch the first waiting match whose teams are free on the first free court.
async fn start_by_hand(app: &App, t_id: TournamentId) -> bool {
    let board = matches(app, t_id).await;
    let courts = app
        .tournament_view(t_id)
        .await
        .expect("view")
        .expect("tournament exists")
        .courts;
    let live: Vec<&MatchView> = board
        .iter()
        .filter(|m| m.status == SchedStatus::Playing)
        .collect();
    let Some(court) = courts
        .iter()
        .find(|court| live.iter().all(|m| m.court != Some(**court)))
    else {
        return false;
    };
    let busy: HashSet<TeamId> = live.iter().flat_map(|m| [m.team_a, m.team_b]).collect();
    let Some(waiting) = board.iter().find(|m| {
        m.status == SchedStatus::Pending && !busy.contains(&m.team_a) && !busy.contains(&m.team_b)
    }) else {
        return false;
    };
    app.start_match(waiting.id, *court).await.is_ok()
}

/// Outcome of playing a tournament to its end.
#[derive(Debug, Default)]
struct Run {
    broken: Vec<String>,
    stuck: bool,
    started_by_hand: usize,
    stalls: Vec<String>,
}

/// Play the day to its end: dispatch, score, draw the bracket once the pools
/// are over, and call `disrupt` before each round. Falls back to starting by
/// hand when dispatch alone stalls, and counts it.
async fn play_out<F, Fut>(app: &App, t_id: TournamentId, mut disrupt: F) -> Run
where
    F: FnMut(usize) -> Fut,
    Fut: std::future::Future<Output = ()>,
{
    let mut run = Run::default();
    for round in 0..MAX_ROUNDS {
        disrupt(round).await;
        let board = matches(app, t_id).await;
        if all_pool_matches_done(&board) && !bracket_drawn(&board) {
            app.generate_bracket(t_id, 2, None).await.expect("draw");
        }
        let report = app.dispatch_courts(t_id).await.expect("dispatch");
        let started = report.started;
        let board = matches(app, t_id).await;
        let live = board.iter().any(|m| m.status == SchedStatus::Playing);
        let waiting = board.iter().any(|m| m.status == SchedStatus::Pending);
        if started.is_empty() && !live && waiting {
            let waiting_pool = board
                .iter()
                .filter(|m| m.status == SchedStatus::Pending && m.pool.is_some())
                .count();
            let waiting_bracket = board
                .iter()
                .filter(|m| m.status == SchedStatus::Pending && m.pool.is_none())
                .count();
            run.stalls.push(format!(
                "resting={} pool={waiting_pool} bracket={waiting_bracket}",
                report.resting
            ));
            if start_by_hand(app, t_id).await {
                run.started_by_hand += 1;
            } else {
                run.stuck = true;
                break;
            }
        }
        run.broken.extend(broken_invariants(app, t_id).await);
        finish_live_matches(app, t_id, (round % 19) as u8).await;
        let board = matches(app, t_id).await;
        if bracket_drawn(&board) && board.iter().all(|m| m.status == SchedStatus::Done) {
            run.broken.extend(unfinished_bracket_nodes(app, t_id).await);
            return run;
        }
    }
    run.stuck = true;
    run
}

/// Once every match is over, each bracket slot holding two teams has a winner.
async fn unfinished_bracket_nodes(app: &App, t_id: TournamentId) -> Vec<String> {
    app.bracket_view(t_id)
        .await
        .expect("bracket")
        .iter()
        .filter(|node| node.team_a.is_some() && node.team_b.is_some() && node.winner.is_none())
        .map(|node| {
            format!(
                "{:?} tour {} n°{} sans vainqueur",
                node.kind, node.round, node.index
            )
        })
        .collect()
}

fn assert_clean(run: &Run) {
    assert!(!run.stuck, "tournoi bloqué : {run:?}");
    assert_eq!(run.started_by_hand, 0, "terrains vides sans relance à la main : {run:?}");
    assert!(
        run.broken.is_empty(),
        "invariants cassés : {:?}",
        run.broken
    );
}

async fn first_waiting_match_of(app: &App, t_id: TournamentId, team: TeamId) -> MatchView {
    matches(app, t_id)
        .await
        .into_iter()
        .find(|m| m.status == SchedStatus::Pending && (m.team_a == team || m.team_b == team))
        .expect("a waiting match for the team")
}

// --- 0. Baseline -----------------------------------------------------------

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn an_undisturbed_day_plays_to_its_end() {
    let app = connected_app().await;
    let day = pool_day(&app, 8, 2, 3).await;

    let run = play_out(&app, day.t_id, |_| async {}).await;

    assert_clean(&run);
}

// --- 1. Withdrawal before the first match ---------------------------------

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn a_team_withdrawn_before_its_first_match_never_takes_a_court() {
    let app = connected_app().await;
    let day = pool_day(&app, 8, 2, 3).await;
    app.forfeit_team(day.t_id, day.teams[0])
        .await
        .expect("forfeit");

    let run = play_out(&app, day.t_id, |_| async {}).await;

    assert_clean(&run);
}

/// The organiser withdraws a team, then (re)generates the pool matches.
#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn pool_matches_generated_after_a_withdrawal_are_conceded() {
    let app = connected_app().await;
    let day = pool_day(&app, 8, 2, 3).await;
    app.forfeit_team(day.t_id, day.teams[0])
        .await
        .expect("forfeit");

    app.generate_pool_matches(day.t_id, day.pools[0])
        .await
        .expect("regenerate");

    assert_eq!(
        broken_invariants(&app, day.t_id).await,
        Vec::<String>::new()
    );
}

// --- 2. Withdrawal in the middle of a match -------------------------------

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn a_team_quitting_mid_match_frees_its_court_for_the_next_match() {
    let app = connected_app().await;
    let day = pool_day(&app, 8, 2, 2).await;
    app.dispatch_courts(day.t_id).await.expect("dispatch");
    let live = matches(&app, day.t_id)
        .await
        .into_iter()
        .find(|m| m.status == SchedStatus::Playing)
        .expect("a live match");

    app.forfeit_team(day.t_id, live.team_a)
        .await
        .expect("forfeit");
    let restarted = app.dispatch_courts(day.t_id).await.expect("dispatch");

    assert_eq!(restarted.started.len(), 1, "the freed court takes a match");
    assert_clean(&play_out(&app, day.t_id, |_| async {}).await);
}

// --- 3/4. Withdrawal between pools and bracket, and in the bracket ---------

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn a_qualified_team_leaving_before_the_draw_does_not_block_the_bracket() {
    let app = connected_app().await;
    let day = pool_day(&app, 8, 2, 3).await;
    let leaver = day.teams[1];
    let left = Cell::new(false);

    let run = play_out(&app, day.t_id, |_| {
        let (app, left) = (&app, &left);
        async move {
            let board = matches(app, day.t_id).await;
            if !left.get() && all_pool_matches_done(&board) && !bracket_drawn(&board) {
                app.forfeit_team(day.t_id, leaver).await.expect("forfeit");
                left.set(true);
            }
        }
    })
    .await;

    assert!(left.get(), "the team left between pools and draw");
    assert_clean(&run);
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn a_team_leaving_during_the_bracket_lets_the_draw_finish() {
    let app = connected_app().await;
    let day = pool_day(&app, 8, 2, 3).await;

    let run = play_out(&app, day.t_id, |_| {
        let app = &app;
        async move {
            let board = matches(app, day.t_id).await;
            if let Some(bracket_match) = board
                .iter()
                .find(|m| m.pool.is_none() && m.status == SchedStatus::Pending)
            {
                if forfeited_teams(app, day.t_id).await.is_empty() {
                    app.forfeit_team(day.t_id, bracket_match.team_b)
                        .await
                        .expect("forfeit");
                }
            }
        }
    })
    .await;

    assert_clean(&run);
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn two_teams_of_the_same_match_leaving_end_it_without_a_winner_on_court() {
    let app = connected_app().await;
    let day = pool_day(&app, 8, 2, 3).await;
    let waiting = first_waiting_match_of(&app, day.t_id, day.teams[0]).await;

    app.forfeit_team(day.t_id, waiting.team_a)
        .await
        .expect("first forfeit");
    app.forfeit_team(day.t_id, waiting.team_b)
        .await
        .expect("second forfeit");

    assert_clean(&play_out(&app, day.t_id, |_| async {}).await);
}

// --- 5. Court added --------------------------------------------------------

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn a_court_added_during_the_bracket_takes_bracket_matches() {
    let app = connected_app().await;
    let day = pool_day(&app, 8, 2, 1).await;
    let added = Cell::new(None);

    let run = play_out(&app, day.t_id, |_| {
        let (app, added) = (&app, &added);
        async move {
            let board = matches(app, day.t_id).await;
            if added.get().is_none() && bracket_drawn(&board) {
                let court = CourtId::new();
                app.tournament(day.t_id, TournamentCommand::AddCourt { court_id: court })
                    .await
                    .expect("add court");
                added.set(Some(court));
            }
        }
    })
    .await;

    assert_clean(&run);
    let added = added.get().expect("court added once the bracket was drawn");
    assert!(
        matches(&app, day.t_id)
            .await
            .iter()
            .any(|m| m.pool.is_none() && m.court == Some(added)),
        "the added court hosted a bracket match"
    );
}

// --- 6. Court lost ---------------------------------------------------------

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn a_closed_court_hands_its_live_match_back_to_the_queue() {
    let app = connected_app().await;
    let day = pool_day(&app, 8, 2, 3).await;
    app.dispatch_courts(day.t_id).await.expect("dispatch");
    let live = matches(&app, day.t_id)
        .await
        .into_iter()
        .find(|m| m.status == SchedStatus::Playing)
        .expect("a live match");
    let closed = live.court.expect("live match has a court");

    app.close_court(day.t_id, closed).await.expect("close");

    let requeued = matches(&app, day.t_id)
        .await
        .into_iter()
        .find(|m| m.id == live.id)
        .expect("match still exists");
    assert_eq!((requeued.status, requeued.court), (SchedStatus::Pending, None));
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn a_closed_court_receives_no_more_matches() {
    let app = connected_app().await;
    let day = pool_day(&app, 8, 2, 3).await;
    let closed = app
        .tournament_view(day.t_id)
        .await
        .expect("view")
        .expect("tournament exists")
        .courts[2];
    app.close_court(day.t_id, closed).await.expect("close");

    let run = play_out(&app, day.t_id, |_| async {}).await;

    assert_clean(&run);
    assert!(
        matches(&app, day.t_id).await.iter().all(|m| m.court != Some(closed)),
        "a match was sent to the closed court"
    );
}

async fn courts_of(app: &App, t_id: TournamentId) -> (Vec<CourtId>, Vec<CourtId>) {
    let view = app
        .tournament_view(t_id)
        .await
        .expect("view")
        .expect("tournament exists");
    (view.courts, view.closing_courts)
}

async fn live_match(app: &App, t_id: TournamentId) -> MatchView {
    matches(app, t_id)
        .await
        .into_iter()
        .find(|m| m.status == SchedStatus::Playing)
        .expect("a live match")
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn a_court_closing_after_its_match_lets_the_match_finish_there() {
    let app = connected_app().await;
    let day = pool_day(&app, 8, 2, 3).await;
    app.dispatch_courts(day.t_id).await.expect("dispatch");
    let live = live_match(&app, day.t_id).await;
    let court = live.court.expect("live match has a court");

    app.close_court_after_match(day.t_id, court)
        .await
        .expect("close after match");

    let still = matches(&app, day.t_id)
        .await
        .into_iter()
        .find(|m| m.id == live.id);
    assert_eq!(
        still.map(|m| (m.status, m.court)),
        Some((SchedStatus::Playing, Some(court)))
    );
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn a_court_closing_after_its_match_closes_when_the_match_ends() {
    let app = connected_app().await;
    let day = pool_day(&app, 8, 2, 3).await;
    app.dispatch_courts(day.t_id).await.expect("dispatch");
    let live = live_match(&app, day.t_id).await;
    let court = live.court.expect("live match has a court");
    app.close_court_after_match(day.t_id, court)
        .await
        .expect("close after match");

    app.submit_score(live.id, 21, 10).await.expect("score");

    let (courts, closing) = courts_of(&app, day.t_id).await;
    assert_eq!((courts.contains(&court), closing), (false, Vec::new()));
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn a_court_closing_after_its_match_closes_when_the_match_is_postponed() {
    let app = connected_app().await;
    let day = pool_day(&app, 8, 2, 3).await;
    app.dispatch_courts(day.t_id).await.expect("dispatch");
    let live = live_match(&app, day.t_id).await;
    let court = live.court.expect("live match has a court");
    app.close_court_after_match(day.t_id, court)
        .await
        .expect("close after match");

    app.postpone_match(live.id).await.expect("postpone");

    assert!(!courts_of(&app, day.t_id).await.0.contains(&court));
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn a_free_court_asked_to_close_after_its_match_closes_at_once() {
    let app = connected_app().await;
    let day = pool_day(&app, 8, 2, 3).await;
    let court = courts_of(&app, day.t_id).await.0[2];

    app.close_court_after_match(day.t_id, court)
        .await
        .expect("close after match");

    assert!(!courts_of(&app, day.t_id).await.0.contains(&court));
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn a_court_closing_after_its_match_takes_no_new_match() {
    let app = connected_app().await;
    let day = pool_day(&app, 8, 2, 3).await;
    app.dispatch_courts(day.t_id).await.expect("dispatch");
    let live = live_match(&app, day.t_id).await;
    let court = live.court.expect("live match has a court");
    app.close_court_after_match(day.t_id, court)
        .await
        .expect("close after match");

    let run = play_out(&app, day.t_id, |_| async {}).await;

    assert_clean(&run);
    assert!(
        matches(&app, day.t_id)
            .await
            .iter()
            .all(|m| m.court != Some(court) || m.id == live.id),
        "a new match was sent to the closing court"
    );
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn a_cancelled_closing_keeps_the_court_after_its_match() {
    let app = connected_app().await;
    let day = pool_day(&app, 8, 2, 3).await;
    app.dispatch_courts(day.t_id).await.expect("dispatch");
    let live = live_match(&app, day.t_id).await;
    let court = live.court.expect("live match has a court");
    app.close_court_after_match(day.t_id, court)
        .await
        .expect("close after match");

    app.cancel_court_closing(day.t_id, court)
        .await
        .expect("cancel");
    app.submit_score(live.id, 21, 10).await.expect("score");

    assert!(courts_of(&app, day.t_id).await.0.contains(&court));
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn the_board_still_shows_a_closing_court_with_its_live_match() {
    let app = connected_app().await;
    let day = pool_day(&app, 8, 2, 3).await;
    app.dispatch_courts(day.t_id).await.expect("dispatch");
    let live = live_match(&app, day.t_id).await;
    let court = live.court.expect("live match has a court");
    app.close_court_after_match(day.t_id, court)
        .await
        .expect("close after match");

    let board = app.board(day.t_id).await.expect("board");

    let lane = board.courts.iter().find(|lane| lane.court == court);
    assert_eq!(
        lane.map(|lane| (lane.current, lane.next.is_none())),
        Some((Some(live.id), true))
    );
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn a_match_cannot_be_started_on_a_closing_court() {
    let app = connected_app().await;
    let day = pool_day(&app, 8, 2, 3).await;
    app.dispatch_courts(day.t_id).await.expect("dispatch");
    let live = live_match(&app, day.t_id).await;
    let court = live.court.expect("live match has a court");
    app.close_court_after_match(day.t_id, court)
        .await
        .expect("close after match");
    app.submit_score(live.id, 21, 10).await.expect("score");
    let waiting = matches(&app, day.t_id)
        .await
        .into_iter()
        .find(|m| m.status == SchedStatus::Pending)
        .expect("a waiting match");

    let started = app.start_match(waiting.id, court).await;

    assert!(started.is_err(), "a match started on a closed court");
}

// --- 7. Late team: match pulled off its court ------------------------------

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn a_match_postponed_for_a_late_team_is_replaced_on_its_court() {
    let app = connected_app().await;
    let day = pool_day(&app, 8, 2, 2).await;
    app.dispatch_courts(day.t_id).await.expect("dispatch");
    let late = matches(&app, day.t_id)
        .await
        .into_iter()
        .find(|m| m.status == SchedStatus::Playing)
        .expect("a live match");

    app.postpone_match(late.id).await.expect("postpone");
    let replaced = app.dispatch_courts(day.t_id).await.expect("dispatch");

    assert!(
        !replaced.started.contains(&late.id),
        "dispatch relaunches the very match pulled back for a late team"
    );
}

// --- 8. Late score correction ----------------------------------------------

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn a_pool_score_corrected_after_the_draw_keeps_the_day_consistent() {
    let app = connected_app().await;
    let day = pool_day(&app, 8, 2, 3).await;
    let corrected = Cell::new(false);

    let run = play_out(&app, day.t_id, |_| {
        let (app, corrected) = (&app, &corrected);
        async move {
            let board = matches(app, day.t_id).await;
            if !corrected.get() && bracket_drawn(&board) {
                let pool_match = board
                    .iter()
                    .find(|m| m.pool.is_some())
                    .expect("a played pool match");
                app.resubmit_score_cascading(pool_match.id, 5, WINNING_POINTS)
                    .await
                    .expect("correct the score");
                corrected.set(true);
            }
        }
    })
    .await;

    assert!(corrected.get(), "a pool score was corrected after the draw");
    assert_clean(&run);
}

// --- 9. Random chaos ---------------------------------------------------------

/// Small deterministic generator, so a failing seed replays identically.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }
}

/// Number of random days played by the chaos test.
const CHAOS_DAYS: u64 = 50;

/// Chance, out of 100, that a disruption happens before a round.
const DISRUPTION_PERCENT: u64 = 12;

/// The dice thrown before one round, drawn up front so no borrow spans an await.
struct Throw {
    chance: u64,
    kind: u64,
    team: usize,
}

impl Throw {
    fn draw(dice: &mut Dice, teams: usize) -> Self {
        Self {
            chance: dice.roll(100),
            kind: dice.roll(4),
            team: dice.roll(teams as u64) as usize,
        }
    }
}

async fn disrupt_at_random(app: &App, day: &Day, throw: Throw) {
    if throw.chance >= DISRUPTION_PERCENT {
        return;
    }
    let board = matches(app, day.t_id).await;
    match throw.kind {
        0 => {
            let forfeited = forfeited_teams(app, day.t_id).await;
            if forfeited.len() < 2 {
                let team = day.teams[throw.team];
                app.forfeit_team(day.t_id, team).await.expect("forfeit");
            }
        }
        1 => {
            app.tournament(
                day.t_id,
                TournamentCommand::AddCourt {
                    court_id: CourtId::new(),
                },
            )
            .await
            .expect("add court");
        }
        2 => {
            if let Some(live) = board.iter().find(|m| m.status == SchedStatus::Playing) {
                app.unstart_match(live.id).await.expect("unstart");
            }
        }
        _ => {
            if !bracket_drawn(&board) {
                if let Some(done) = board.iter().find(|m| m.status == SchedStatus::Done) {
                    app.resubmit_score_cascading(done.id, 3, WINNING_POINTS)
                        .await
                        .expect("correct");
                }
            }
        }
    }
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL)"]
async fn random_disruptions_never_break_the_day() {
    let app = connected_app().await;
    let mut failures = Vec::new();
    for seed in 1..=CHAOS_DAYS {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let teams = 6 + dice.roll(7) as usize;
        let pools = 2 + dice.roll(2) as usize;
        let courts = 1 + dice.roll(4) as usize;
        let day = pool_day(&app, teams, pools, courts).await;
        let run = play_out(&app, day.t_id, |_| {
            let throw = Throw::draw(&mut dice, teams);
            let (app, day) = (&app, &day);
            async move { disrupt_at_random(app, day, throw).await }
        })
        .await;

        if run.stuck || !run.broken.is_empty() {
            failures.push(format!(
                "seed {seed} ({teams} équipes, {pools} poules, {courts} terrains) : {run:?}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// --- 9. Full days, 6 to 48 teams, matches ending one by one -----------------

/// Team counts swept by the full-day test; `SIM_TEAMS=lo..hi` narrows it.
fn swept_team_counts() -> std::ops::RangeInclusive<usize> {
    std::env::var("SIM_TEAMS")
        .ok()
        .and_then(|range| {
            let (low, high) = range.split_once("..")?;
            Some(low.parse().ok()?..=high.parse().ok()?)
        })
        .unwrap_or(6..=48)
}

/// `SIM_COURTS=n` plays every day on exactly `n` courts: no court is added
/// or closed by an incident.
fn fixed_court_count() -> Option<usize> {
    std::env::var("SIM_COURTS").ok()?.parse().ok()
}

/// Rounds allowed for one full day: every match ends on its own round.
const STAGGERED_ROUNDS: usize = 3000;

/// Chance, out of 100, that an incident happens before a match ends.
const INCIDENT_PERCENT: u64 = 6;

async fn incident(app: &App, day: &Day, dice: &mut Dice) {
    if dice.roll(100) >= INCIDENT_PERCENT {
        return;
    }
    let mut kind = dice.roll(6);
    if fixed_court_count().is_some() && (kind == 1 || kind == 4) {
        kind = 2;
    }
    let team = day.teams[dice.roll(day.teams.len() as u64) as usize];
    let pick = dice.roll(1000) as usize;
    let board = matches(app, day.t_id).await;
    let live: Vec<&MatchView> = board
        .iter()
        .filter(|m| m.status == SchedStatus::Playing)
        .collect();
    let (courts, closing) = courts_of(app, day.t_id).await;
    match kind {
        0 => {
            if forfeited_teams(app, day.t_id).await.len() < day.teams.len() / 8 + 1 {
                app.forfeit_team(day.t_id, team).await.expect("forfeit");
            }
        }
        1 => {
            app.tournament(
                day.t_id,
                TournamentCommand::AddCourt {
                    court_id: CourtId::new(),
                },
            )
            .await
            .expect("add court");
        }
        2 => {
            if let Some(m) = live.get(pick % live.len().max(1)) {
                app.unstart_match(m.id).await.expect("unstart");
            }
        }
        3 => {
            if let Some(m) = live.get(pick % live.len().max(1)) {
                app.postpone_match(m.id).await.expect("postpone");
            }
        }
        4 => {
            let open = courts.len() - closing.len();
            if let (true, Some(m)) = (open > 1, live.get(pick % live.len().max(1))) {
                let court = m.court.expect("live match has a court");
                if !closing.contains(&court) {
                    app.close_court_after_match(day.t_id, court)
                        .await
                        .expect("close after match");
                }
            }
        }
        _ => {
            if !bracket_drawn(&board) {
                let done: Vec<&MatchView> = board
                    .iter()
                    .filter(|m| m.status == SchedStatus::Done && m.pool.is_some())
                    .collect();
                if let Some(m) = done.get(pick % done.len().max(1)) {
                    app.resubmit_score_cascading(m.id, 3, WINNING_POINTS)
                        .await
                        .expect("correct");
                }
            }
        }
    }
}

/// Play a whole day where live matches end one at a time, the oldest first, as
/// in a real hall; rules are checked before and after every dispatch.
async fn play_staggered(app: &App, day: &Day, dice: &mut Dice) -> Run {
    let t_id = day.t_id;
    let mut run = Run::default();
    for round in 0..STAGGERED_ROUNDS {
        incident(app, day, dice).await;
        let board = matches(app, t_id).await;
        if all_pool_matches_done(&board) && !bracket_drawn(&board) {
            app.generate_bracket(t_id, 2, None).await.expect("draw");
        }
        run.broken.extend(broken_invariants(app, t_id).await);
        let report = app.dispatch_courts(t_id).await.expect("dispatch");
        let board = matches(app, t_id).await;
        let live: Vec<&MatchView> = board
            .iter()
            .filter(|m| m.status == SchedStatus::Playing)
            .collect();
        let waiting = board.iter().any(|m| m.status == SchedStatus::Pending);
        if report.started.is_empty() && live.is_empty() && waiting {
            run.stalls.push(format!("round {round} resting={}", report.resting));
            if start_by_hand(app, t_id).await {
                run.started_by_hand += 1;
            } else {
                run.stuck = true;
                return run;
            }
        }
        run.broken.extend(broken_invariants(app, t_id).await);
        let board = matches(app, t_id).await;
        if let Some(oldest) = board
            .iter()
            .filter(|m| m.status == SchedStatus::Playing)
            .min_by_key(|m| m.started_at.unwrap_or(i64::MAX))
        {
            app.submit_score(oldest.id, WINNING_POINTS, (round % 19) as u8)
                .await
                .expect("score");
        }
        let board = matches(app, t_id).await;
        if bracket_drawn(&board) && board.iter().all(|m| m.status == SchedStatus::Done) {
            run.broken.extend(unfinished_bracket_nodes(app, t_id).await);
            return run;
        }
    }
    run.stuck = true;
    run
}

#[tokio::test]
#[ignore = "requires a running PostgreSQL (set DATABASE_URL); several minutes"]
async fn full_days_from_6_to_48_teams_keep_every_rule() {
    let app = connected_app().await;
    let mut failures = Vec::new();
    for teams in swept_team_counts() {
        let mut dice = Dice((teams as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let pools = teams.div_ceil(6);
        let courts = fixed_court_count().unwrap_or((teams / 4).clamp(2, 10));
        let day = pool_day(&app, teams, pools, courts).await;
        let run = play_staggered(&app, &day, &mut dice).await;
        let mut broken = run.broken.clone();
        broken.sort();
        broken.dedup();
        eprintln!(
            "{teams} équipes, {pools} poules, {courts} terrains : bloqué={} relances={} règles cassées={}",
            run.stuck,
            run.started_by_hand,
            broken.len()
        );
        if run.stuck || run.started_by_hand > 0 || !broken.is_empty() {
            failures.push(format!(
                "{teams} équipes ({pools} poules, {courts} terrains) : bloqué={} relances={} {:?} {:?}",
                run.stuck,
                run.started_by_hand,
                run.stalls.iter().take(3).collect::<Vec<_>>(),
                broken.iter().take(5).collect::<Vec<_>>()
            ));
        }
        app.delete_tournament(day.t_id).await.expect("cleanup");
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
