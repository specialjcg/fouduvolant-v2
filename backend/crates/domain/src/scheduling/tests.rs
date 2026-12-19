    use super::*;

    fn court(n: u128) -> CourtId {
        CourtId(uuid::Uuid::from_u128(n))
    }
    fn pool(n: u128) -> PoolId {
        PoolId(uuid::Uuid::from_u128(n))
    }
    fn team(n: u128) -> TeamId {
        TeamId(uuid::Uuid::from_u128(n))
    }

    fn tourney() -> TournamentId {
        TournamentId(uuid::Uuid::from_u128(999))
    }

    fn pending_match(seq: u32, p: PoolId, a: TeamId, b: TeamId) -> MatchView {
        MatchView {
            id: MatchId::new(),
            tournament: tourney(),
            seq,
            pool: Some(p),
            team_a: a,
            team_b: b,
            status: SchedStatus::Pending,
            court: None,
            manual_court: None,
            done_order: None,
            winner: None,
            points_a: 0,
            points_b: 0,
            sets: Vec::new(),
            conceded: false,
                        irregular: false,
                        started_at: None,
        }
    }

    #[test]
    fn one_pool_per_court_when_enough_courts() {
        let (p1, p2) = (pool(1), pool(2));
        let matches = vec![
            pending_match(0, p1, team(10), team(11)),
            pending_match(1, p1, team(12), team(13)),
            pending_match(2, p2, team(20), team(21)),
            pending_match(3, p2, team(22), team(23)),
        ];
        let courts = vec![court(1), court(2)];
        let map = assign_pools_to_courts(&matches, &courts);
        assert_eq!(map.len(), 2);
        assert_ne!(map[&p1], map[&p2], "distinct pools get distinct courts");
    }

    #[test]
    fn overflow_pools_share_lightest_courts() {
        // 3 pools, 2 courts. Biggest pool alone, the two smaller share.
        let (p1, p2, p3) = (pool(1), pool(2), pool(3));
        let mut matches = vec![
            pending_match(0, p1, team(10), team(11)),
            pending_match(1, p1, team(12), team(13)),
            pending_match(2, p1, team(14), team(15)),
        ];
        matches.push(pending_match(3, p2, team(20), team(21)));
        matches.push(pending_match(4, p3, team(30), team(31)));
        let courts = vec![court(1), court(2)];
        let map = assign_pools_to_courts(&matches, &courts);
        // p1 (3 matches) lands alone; p2 and p3 land on the other court.
        assert_eq!(map[&p2], map[&p3]);
        assert_ne!(map[&p1], map[&p2]);
    }

    #[test]
    fn anti_btb_prefers_rested_team() {
        // Court just finished a match with teams 10/11. The next suggestion on a
        // free court must avoid both, even though their pool is least complete.
        let p = pool(1);
        let courts = vec![court(1)];
        let just_done = MatchView {
            id: MatchId::new(),
            tournament: tourney(),
            seq: 0,
            pool: Some(p),
            team_a: team(10),
            team_b: team(11),
            status: SchedStatus::Done,
            court: Some(court(1)),
            manual_court: None,
            done_order: Some(1),
            winner: Some(team(10)),
            points_a: 21,
            points_b: 11,
            sets: vec![(21, 11)],
            conceded: false,
                        irregular: false,
                        started_at: None,
        };
        let btb = pending_match(1, p, team(10), team(20)); // reuses team 10
        let fresh = pending_match(2, p, team(30), team(31));
        let matches = vec![just_done, btb.clone(), fresh.clone()];
        let plans = plan(&matches, &courts, &HashMap::new());
        let next = plans[0].next.as_ref().unwrap();
        assert_eq!(next.match_id, fresh.id);
        assert!(!next.needs_rest);
    }

    #[test]
    fn anti_btb_relaxes_when_unavoidable() {
        // Only one pending match and it reuses a team that just played.
        let p = pool(1);
        let courts = vec![court(1)];
        let just_done = MatchView {
            id: MatchId::new(),
            tournament: tourney(),
            seq: 0,
            pool: Some(p),
            team_a: team(10),
            team_b: team(11),
            status: SchedStatus::Done,
            court: Some(court(1)),
            manual_court: None,
            done_order: Some(1),
            winner: Some(team(10)),
            points_a: 21,
            points_b: 11,
            sets: vec![(21, 11)],
            conceded: false,
                        irregular: false,
                        started_at: None,
        };
        let only = pending_match(1, p, team(10), team(20));
        let matches = vec![just_done, only.clone()];
        let plans = plan(&matches, &courts, &HashMap::new());
        let next = plans[0].next.as_ref().unwrap();
        assert_eq!(next.match_id, only.id);
        assert!(next.needs_rest, "unavoidable btb is flagged");
    }

    #[test]
    fn weave_spreads_small_pool_across_time() {
        // Court hosts a big pool (p1: 4 matches) and a small one (p2: 2). Across
        // the next+previews (3 slots) the small pool must not be exhausted first;
        // a balanced weave interleaves them.
        let (p1, p2) = (pool(1), pool(2));
        let courts = vec![court(1)];
        let matches = vec![
            pending_match(0, p1, team(10), team(11)),
            pending_match(1, p1, team(12), team(13)),
            pending_match(2, p1, team(14), team(15)),
            pending_match(3, p1, team(16), team(17)),
            pending_match(4, p2, team(20), team(21)),
            pending_match(5, p2, team(22), team(23)),
        ];
        let mut map = HashMap::new();
        map.insert(p1, court(1));
        map.insert(p2, court(1));
        let plans = plan(&matches, &courts, &map);
        let chosen: Vec<Option<PoolId>> = std::iter::once(plans[0].next.as_ref().unwrap().match_id)
            .chain(plans[0].previews.iter().map(|s| s.match_id))
            .map(|id| matches.iter().find(|m| m.id == id).unwrap().pool)
            .collect();
        // Least-complete-pool-first picks p2 at least once within the first 3.
        assert!(chosen.contains(&Some(p2)), "small pool woven in early: {chosen:?}");
    }

    #[test]
    fn manual_move_targets_its_court_without_stealing() {
        // Explicit map: pool 1 → court 1. A pool-1 match is manually pinned to
        // court 2 (which owns no pool). Court 2 must take it; court 1 must not.
        let p1 = pool(1);
        let courts = vec![court(1), court(2)];
        let mut map = HashMap::new();
        map.insert(p1, court(1));

        let normal = pending_match(0, p1, team(10), team(11));
        let mut pinned = pending_match(1, p1, team(12), team(13));
        pinned.manual_court = Some(court(2));
        let matches = vec![normal.clone(), pinned.clone()];

        let plans = plan(&matches, &courts, &map);
        let c1 = plans.iter().find(|p| p.court == court(1)).unwrap();
        let c2 = plans.iter().find(|p| p.court == court(2)).unwrap();
        assert_eq!(c1.next.as_ref().unwrap().match_id, normal.id);
        assert_eq!(c2.next.as_ref().unwrap().match_id, pinned.id);
    }

    #[test]
    fn idle_court_with_explicit_map_makes_no_suggestion() {
        // Court 2 owns no pool, has no pin and no history → no suggestion.
        let p1 = pool(1);
        let courts = vec![court(1), court(2)];
        let mut map = HashMap::new();
        map.insert(p1, court(1));
        let matches = vec![pending_match(0, p1, team(10), team(11))];
        let plans = plan(&matches, &courts, &map);
        let c2 = plans.iter().find(|p| p.court == court(2)).unwrap();
        assert!(c2.next.is_none());
    }

    #[test]
    fn a_free_court_takes_the_only_waiting_match_before_a_busy_court() {
        let p1 = pool(1);
        let mut playing = pending_match(0, p1, team(1), team(2));
        playing.status = SchedStatus::Playing;
        playing.court = Some(court(1));
        let waiting = pending_match(1, p1, team(3), team(4));
        let matches = vec![playing, waiting.clone()];
        let courts = vec![court(1), court(2)];

        let plans = plan(&matches, &courts, &HashMap::new());

        let free_court_next = plans[1].next.as_ref().map(|s| s.match_id);
        assert_eq!(free_court_next, Some(waiting.id));
    }

    #[test]
    fn a_team_is_never_suggested_on_two_courts_at_once() {
        // m1 and m2 share team X; m3 is independent. With two free courts, the
        // two simultaneous `next` picks must never both involve X.
        let p1 = pool(1);
        let (x, y, z, w, v) = (team(1), team(2), team(3), team(4), team(5));
        let m1 = pending_match(0, p1, x, y);
        let m2 = pending_match(1, p1, x, z);
        let m3 = pending_match(2, p1, w, v);
        let matches = vec![m1.clone(), m2.clone(), m3.clone()];
        let courts = vec![court(1), court(2)];
        let map = HashMap::new(); // no explicit map: any court serves any match

        let plans = plan(&matches, &courts, &map);
        let next_ids: Vec<MatchId> = plans
            .iter()
            .filter_map(|p| p.next.as_ref().map(|s| s.match_id))
            .collect();

        // Both free courts get a suggestion (m1 + m3 are conflict-free).
        assert_eq!(next_ids.len(), 2, "both free courts get a suggestion");

        let teams_of = |id: MatchId| {
            let m = matches.iter().find(|m| m.id == id).unwrap();
            [m.team_a, m.team_b]
        };
        let a = teams_of(next_ids[0]);
        let b = teams_of(next_ids[1]);
        assert!(
            !a.iter().any(|t| b.contains(t)),
            "no team plays two courts at once: {a:?} vs {b:?}"
        );
        // Concretely: the two X-sharing matches are never started together.
        assert!(
            !(next_ids.contains(&m1.id) && next_ids.contains(&m2.id)),
            "team X is not double-booked"
        );
    }

    #[test]
    fn forecast_includes_pending_when_pins_are_stale() {
        // Pools were regenerated: the only pin references a pool id that no
        // longer has matches. The current pool's pending match must still be
        // forecast (greedy fallback), not dropped.
        let current = pool(1);
        let stale = pool(999);
        let courts = vec![court(1)];
        let mut map = HashMap::new();
        map.insert(stale, court(1));

        let m = pending_match(0, current, team(10), team(11));
        let fc = forecast(std::slice::from_ref(&m), &courts, &map);
        let court1 = fc.iter().find(|(c, _)| *c == court(1)).unwrap();
        assert!(
            court1.1.contains(&m.id),
            "pending match is forecast despite a stale pin"
        );
    }

    #[test]
    fn plan_suggests_when_pins_are_stale() {
        // Same stale-pin situation: a free court must still get a suggestion
        // instead of being silenced by idle-to-rest on a dead map.
        let current = pool(1);
        let stale = pool(999);
        let courts = vec![court(1)];
        let mut map = HashMap::new();
        map.insert(stale, court(1));

        let m = pending_match(0, current, team(10), team(11));
        let plans = plan(std::slice::from_ref(&m), &courts, &map);
        let c1 = plans.iter().find(|p| p.court == court(1)).unwrap();
        assert_eq!(
            c1.next.as_ref().map(|s| s.match_id),
            Some(m.id),
            "a free court still gets a suggestion"
        );
    }

    fn court_plan(court_id: CourtId, current: Option<MatchId>, next: Option<(MatchId, bool)>) -> CourtPlan {
        CourtPlan {
            court: court_id,
            current,
            next: next.map(|(match_id, needs_rest)| Suggestion { match_id, needs_rest }),
            previews: Vec::new(),
        }
    }

    #[test]
    fn a_team_playing_on_a_court_left_out_of_the_plan_is_not_proposed_elsewhere() {
        let p = pool(1);
        let mut live = pending_match(0, p, team(10), team(11));
        live.status = SchedStatus::Playing;
        live.court = Some(court(2));
        let with_busy_team = pending_match(1, p, team(10), team(12));
        let free_teams = pending_match(2, p, team(13), team(14));

        let plans = plan(
            &[live, with_busy_team, free_teams.clone()],
            &[court(1)],
            &HashMap::new(),
        );

        assert_eq!(
            plans[0].next.as_ref().map(|next| next.match_id),
            Some(free_teams.id)
        );
    }

    #[test]
    fn a_free_court_is_forecast_a_match_it_can_start_now() {
        let p = pool(1);
        let mut live = pending_match(0, p, team(10), team(11));
        live.status = SchedStatus::Playing;
        live.court = Some(court(2));
        let with_busy_team = pending_match(1, p, team(10), team(12));
        let free_teams = pending_match(2, p, team(13), team(14));
        let matches = [live, with_busy_team, free_teams.clone()];

        let lanes = forecast(&matches, &[court(1), court(2)], &HashMap::new());

        let first_on_free_court = lanes
            .iter()
            .find(|(c, _)| *c == court(1))
            .and_then(|(_, ids)| ids.first().copied());
        assert_eq!(first_on_free_court, Some(free_teams.id));
    }

    #[test]
    fn a_free_court_starts_its_next_match() {
        let ready = pending_match(0, pool(1), team(10), team(11));
        let plans = [court_plan(court(1), None, Some((ready.id, false)))];

        let decision = decide_dispatch(&plans, std::slice::from_ref(&ready));

        assert_eq!(decision, DispatchDecision { to_start: vec![(ready.id, court(1))], resting: 0 });
    }

    #[test]
    fn a_busy_court_starts_nothing() {
        let live = pending_match(0, pool(1), team(10), team(11));
        let ready = pending_match(1, pool(1), team(12), team(13));
        let plans = [court_plan(court(1), Some(live.id), Some((ready.id, false)))];

        let decision = decide_dispatch(&plans, &[live, ready]);

        assert_eq!(decision, DispatchDecision::default());
    }

    #[test]
    fn a_match_needing_rest_is_held_back_and_counted() {
        let mut live = pending_match(0, pool(2), team(20), team(21));
        live.status = SchedStatus::Playing;
        let tired = pending_match(1, pool(1), team(10), team(11));
        let plans = [
            court_plan(court(1), None, Some((tired.id, true))),
            court_plan(court(2), Some(live.id), None),
        ];

        let decision = decide_dispatch(&plans, &[live, tired]);

        assert_eq!(decision, DispatchDecision { to_start: Vec::new(), resting: 1 });
    }

    #[test]
    fn rest_is_waived_when_no_court_is_playing() {
        let tired = pending_match(0, pool(1), team(10), team(11));
        let plans = [court_plan(court(1), None, Some((tired.id, true)))];

        let decision = decide_dispatch(&plans, std::slice::from_ref(&tired));

        assert_eq!(decision, DispatchDecision { to_start: vec![(tired.id, court(1))], resting: 0 });
    }

    #[test]
    fn rest_holds_when_a_rested_match_starts_in_the_same_pass() {
        let fresh = pending_match(0, pool(1), team(10), team(11));
        let tired = pending_match(1, pool(2), team(20), team(21));
        let plans = [
            court_plan(court(1), None, Some((fresh.id, false))),
            court_plan(court(2), None, Some((tired.id, true))),
        ];

        let decision = decide_dispatch(&plans, &[fresh.clone(), tired]);

        assert_eq!(decision, DispatchDecision { to_start: vec![(fresh.id, court(1))], resting: 1 });
    }

    #[test]
    fn a_team_already_on_court_is_not_started_twice() {
        let mut live = pending_match(0, pool(1), team(10), team(11));
        live.status = SchedStatus::Playing;
        let clash = pending_match(1, pool(2), team(10), team(20));
        let plans = [court_plan(court(2), None, Some((clash.id, false)))];

        let decision = decide_dispatch(&plans, &[live, clash]);

        assert_eq!(decision, DispatchDecision::default());
    }

    #[test]
    fn two_courts_never_start_the_same_team_in_one_pass() {
        let first = pending_match(0, pool(1), team(10), team(11));
        let second = pending_match(1, pool(2), team(11), team(20));
        let plans = [
            court_plan(court(1), None, Some((first.id, false))),
            court_plan(court(2), None, Some((second.id, false))),
        ];

        let decision = decide_dispatch(&plans, &[first.clone(), second]);

        assert_eq!(decision.to_start, vec![(first.id, court(1))]);
    }

    fn pending_per_court(forecast: &[(CourtId, Vec<MatchId>)], matches: &[MatchView]) -> Vec<usize> {
        forecast
            .iter()
            .map(|(_, ids)| {
                ids.iter()
                    .filter(|id| {
                        matches
                            .iter()
                            .any(|m| m.id == **id && m.status == SchedStatus::Pending)
                    })
                    .count()
            })
            .collect()
    }

    fn waiting_matches(seqs: std::ops::Range<u32>, pool_of: impl Fn(u32) -> PoolId) -> Vec<MatchView> {
        seqs.map(|seq| {
            let first_team = u128::from(seq) * 10;
            pending_match(seq, pool_of(seq), team(first_team), team(first_team + 1))
        })
        .collect()
    }

    #[test]
    fn forecast_spreads_waiting_matches_over_every_court_without_pins() {
        let courts = vec![court(1), court(2), court(3)];
        let matches = waiting_matches(0..6, |seq| pool(u128::from(seq % 2) + 1));

        let fc = forecast(&matches, &courts, &HashMap::new());

        assert_eq!(pending_per_court(&fc, &matches), vec![2, 2, 2]);
    }

    #[test]
    fn forecast_keeps_pinned_pools_on_their_court() {
        let courts = vec![court(1), court(2), court(3)];
        let matches = waiting_matches(0..4, |_| pool(1));
        let pins = HashMap::from([(pool(1), court(2))]);

        let fc = forecast(&matches, &courts, &pins);

        assert_eq!(pending_per_court(&fc, &matches), vec![0, 4, 0]);
    }

    #[test]
    fn forecast_counts_the_match_in_progress_when_spreading() {
        let courts = vec![court(1), court(2)];
        let mut playing = pending_match(0, pool(1), team(1), team(2));
        playing.status = SchedStatus::Playing;
        playing.court = Some(court(1));
        let matches: Vec<MatchView> = std::iter::once(playing)
            .chain(waiting_matches(1..4, |_| pool(1)))
            .collect();

        let fc = forecast(&matches, &courts, &HashMap::new());

        assert_eq!(pending_per_court(&fc, &matches), vec![1, 2]);
    }

    #[test]
    fn forecast_breaks_ties_in_favour_of_the_pool_home_court() {
        // The big pool gets court 1 by default, the small one court 2: the first
        // match, from the small pool, goes home to court 2 when both are empty.
        let courts = vec![court(1), court(2)];
        let matches = waiting_matches(0..4, |seq| if seq == 0 { pool(2) } else { pool(1) });

        let fc = forecast(&matches, &courts, &HashMap::new());

        let court2 = fc.iter().find(|(c, _)| *c == court(2)).expect("court 2");
        assert!(court2.1.contains(&matches[0].id));
    }

    #[test]
    fn forecast_leaves_a_waiting_match_already_sent_to_a_court_there() {
        let courts = vec![court(1), court(2)];
        let mut sent = pending_match(0, pool(1), team(1), team(2));
        sent.court = Some(court(2));

        let fc = forecast(std::slice::from_ref(&sent), &courts, &HashMap::new());

        assert_eq!(pending_per_court(&fc, &[sent]), vec![0, 1]);
    }

    #[test]
    fn forecast_spreads_matches_when_the_only_pin_is_stale() {
        let courts = vec![court(1), court(2)];
        let matches = waiting_matches(0..2, |_| pool(1));
        let stale_pin = HashMap::from([(pool(999), court(1))]);

        let fc = forecast(&matches, &courts, &stale_pin);

        assert_eq!(pending_per_court(&fc, &matches), vec![1, 1]);
    }
