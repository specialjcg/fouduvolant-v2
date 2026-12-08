
use super::*;

fn team(n: u128) -> TeamId {
    TeamId(uuid::Uuid::from_u128(n))
}

#[test]
fn preliminary_feeds_point_to_the_match_holding_their_winner() {
    // 6 seeds → size 4, extra 2, direct 2: two barrages, their winners fill
    // the remaining round-1 slots. Each barrage's `feeds` must name the
    // round-1 match its winner actually plays in.
    let t: Vec<TeamId> = (1..=6).map(team).collect();
    // Decide each barrage: seeds[2]>seeds[5], seeds[3]>seeds[4].
    let results: Vec<Result3> = vec![(t[2], t[5], t[2]), (t[3], t[4], t[3])];
    let nodes = build_bracket(&t, &[], &results);

    let prelims: Vec<&BracketNode> = nodes
        .iter()
        .filter(|n| n.kind == BracketKind::Main && n.round == 0)
        .collect();
    assert_eq!(prelims.len(), 2, "two preliminary matches");

    for p in prelims {
        let feeds = p.feeds.expect("a preliminary node carries a feeds index");
        let target = nodes
            .iter()
            .find(|n| n.kind == BracketKind::Main && n.round == 1 && n.index == feeds)
            .expect("feeds points at an existing round-1 match");
        let w = p.winner.expect("barrage decided");
        assert!(
            target.team_a == Some(w) || target.team_b == Some(w),
            "barrage winner must appear in the round-1 match it feeds"
        );
    }
}

#[test]
fn bracket_size_floors_to_power_of_two() {
    assert_eq!(bracket_size(2), 2);
    assert_eq!(bracket_size(3), 2);
    assert_eq!(bracket_size(4), 4);
    assert_eq!(bracket_size(5), 4);
    assert_eq!(bracket_size(8), 8);
    assert_eq!(bracket_size(9), 8);
    assert_eq!(bracket_size(12), 8);
    assert_eq!(bracket_size(16), 16);
}

#[test]
fn seed_slots_keeps_top_seeds_apart() {
    assert_eq!(seed_slots(2), vec![1, 2]);
    assert_eq!(seed_slots(4), vec![1, 4, 2, 3]);
    assert_eq!(seed_slots(8), vec![1, 8, 4, 5, 2, 7, 3, 6]);
}

#[test]
fn four_seeds_pair_one_vs_four() {
    let t: Vec<TeamId> = (1..=4).map(team).collect();
    let nodes = build_bracket(&t, &[], &[]);
    let r1: Vec<&BracketNode> = nodes
        .iter()
        .filter(|n| n.kind == BracketKind::Main && n.round == 1)
        .collect();
    assert_eq!(r1.len(), 2);
    // slot order [1,4,2,3] → matches (1v4) and (2v3)
    assert_eq!((r1[0].team_a, r1[0].team_b), (Some(t[0]), Some(t[3])));
    assert_eq!((r1[1].team_a, r1[1].team_b), (Some(t[1]), Some(t[2])));
}

#[test]
fn three_seeds_use_a_preliminary_round() {
    // 3 seeds → floor size 2, extra 1, direct 1. Seeds 2 and 3 play a
    // preliminary; its winner meets seed 1 in the final. No byes.
    let t: Vec<TeamId> = (1..=3).map(team).collect();
    let nodes = build_bracket(&t, &[], &[]);
    let prelim: Vec<&BracketNode> = nodes
        .iter()
        .filter(|n| n.kind == BracketKind::Main && n.round == 0)
        .collect();
    assert_eq!(prelim.len(), 1);
    assert_eq!(
        (prelim[0].team_a, prelim[0].team_b),
        (Some(t[1]), Some(t[2]))
    );

    // Final exists but its play-in side is unknown (not a bye → undecided).
    let final_node = nodes
        .iter()
        .find(|n| n.kind == BracketKind::Main && n.round == 1)
        .unwrap();
    assert!(final_node.team_a == Some(t[0]) || final_node.team_b == Some(t[0]));
    assert_eq!(final_node.winner, None);

    // Play the preliminary: seed 2 wins → it fills the final slot.
    let nodes2 = build_bracket(&t, &[], &[(t[1], t[2], t[1])]);
    let final2 = nodes2
        .iter()
        .find(|n| n.kind == BracketKind::Main && n.round == 1)
        .unwrap();
    let teams = [final2.team_a, final2.team_b];
    assert!(teams.contains(&Some(t[0])) && teams.contains(&Some(t[1])));
}

#[test]
fn five_seeds_one_barrage() {
    // 5 → size 4, extra 1, direct 3. Seeds 4 and 5 play the barrage.
    let t: Vec<TeamId> = (1..=5).map(team).collect();
    let nodes = build_bracket(&t, &[], &[]);
    let prelim: Vec<&BracketNode> = nodes
        .iter()
        .filter(|n| n.kind == BracketKind::Main && n.round == 0)
        .collect();
    assert_eq!(prelim.len(), 1);
    assert_eq!(
        (prelim[0].team_a, prelim[0].team_b),
        (Some(t[3]), Some(t[4]))
    );
    let r1 = nodes
        .iter()
        .filter(|n| n.kind == BracketKind::Main && n.round == 1)
        .count();
    assert_eq!(r1, 2, "size-4 bracket has two first-round matches");
}

#[test]
fn advancement_fills_final_from_results() {
    let t: Vec<TeamId> = (1..=4).map(team).collect();
    // 1 beats 4, 2 beats 3 → final 1 vs 2
    let results = vec![(t[0], t[3], t[0]), (t[1], t[2], t[1])];
    let nodes = build_bracket(&t, &[], &results);
    let final_node = nodes
        .iter()
        .find(|n| n.kind == BracketKind::Main && n.round == 2)
        .unwrap();
    assert_eq!(
        (final_node.team_a, final_node.team_b),
        (Some(t[0]), Some(t[1]))
    );
}

#[test]
fn consolation_is_its_own_bracket_of_non_qualified() {
    let main: Vec<TeamId> = (1..=4).map(team).collect();
    let cons: Vec<TeamId> = (5..=8).map(team).collect();
    let nodes = build_bracket(&main, &cons, &[]);
    let cons_r1: Vec<&BracketNode> = nodes
        .iter()
        .filter(|n| n.kind == BracketKind::Consolation && n.round == 1)
        .collect();
    assert_eq!(cons_r1.len(), 2, "4 non-qualified → 2 first-round matches");
    // consolation seeded independently: (5 v 8), (6 v 7)
    assert_eq!(
        (cons_r1[0].team_a, cons_r1[0].team_b),
        (Some(cons[0]), Some(cons[3]))
    );
}

#[test]
fn third_place_for_four_plus_not_two() {
    let count = |seeds: &[TeamId]| {
        build_bracket(seeds, &[], &[])
            .iter()
            .filter(|n| n.round == THIRD_PLACE_ROUND)
            .count()
    };
    // 2 entrants = just a final, no semifinals -> no petite finale.
    let two: Vec<TeamId> = (1..=2).map(team).collect();
    assert_eq!(count(&two), 0);
    // 4 entrants = two semifinals -> a petite finale exists (losers TBD).
    let four: Vec<TeamId> = (1..=4).map(team).collect();
    assert_eq!(count(&four), 1);
    let eight: Vec<TeamId> = (1..=8).map(team).collect();
    assert_eq!(count(&eight), 1);
}

#[test]
fn third_place_holds_semifinal_losers() {
    let t: Vec<TeamId> = (1..=8).map(team).collect();
    // Lower seed index always wins.
    let results = vec![
        (t[0], t[7], t[0]),
        (t[3], t[4], t[3]),
        (t[1], t[6], t[1]),
        (t[2], t[5], t[2]),
        (t[0], t[3], t[0]),
        (t[1], t[2], t[1]),
    ];
    let nodes = build_bracket(&t, &[], &results);
    let third = nodes.iter().find(|n| n.round == THIRD_PLACE_ROUND).unwrap();
    let teams = [third.team_a, third.team_b];
    assert!(teams.contains(&Some(t[3])) && teams.contains(&Some(t[2])));
}

#[test]
fn no_consolation_when_everyone_qualifies() {
    let main: Vec<TeamId> = (1..=4).map(team).collect();
    let nodes = build_bracket(&main, &[], &[]);
    assert!(nodes.iter().all(|n| n.kind == BracketKind::Main));
}

/// Play the draw out with `first` and `second` always winning, and report
/// the round where they face each other.
fn simulated_meeting(field: usize, first: usize, second: usize) -> u8 {
    let seeds: Vec<TeamId> = (1..=field as u128).map(team).collect();
    let (x, y) = (seeds[first], seeds[second]);
    let holds = |node: &BracketNode, t: TeamId| node.team_a == Some(t) || node.team_b == Some(t);
    let mut results: Vec<Result3> = Vec::new();
    loop {
        let nodes = build_bracket(&seeds, &[], &results);
        if let Some(node) = nodes
            .iter()
            .find(|node| node.round != THIRD_PLACE_ROUND && holds(node, x) && holds(node, y))
        {
            return node.round;
        }
        let playable: Vec<&BracketNode> = nodes
            .iter()
            .filter(|node| node.round != THIRD_PLACE_ROUND && node.is_playable())
            .collect();
        assert!(
            !playable.is_empty(),
            "draw finished before {first} met {second}"
        );
        for node in playable {
            let (a, b) = (node.team_a.unwrap(), node.team_b.unwrap());
            let winner = if b == x || b == y { b } else { a };
            results.push((a, b, winner));
        }
    }
}

#[test]
fn meeting_round_matches_the_played_out_draw() {
    for field in 2..=20 {
        for first in 0..field {
            for second in first + 1..field {
                assert_eq!(
                    meeting_round(field, first, second),
                    simulated_meeting(field, first, second),
                    "field {field}, seeds {first} and {second}"
                );
            }
        }
    }
}

/// Pool standings as seeded entrants: rank-major, pools in order.
fn pool_entrants(pools: usize, per_pool: u32) -> Vec<Entrant> {
    (1..=per_pool)
        .flat_map(|rank| {
            (1..=pools).map(move |pool| Entrant {
                team: team((pool * 100) as u128 + u128::from(rank)),
                tier: rank,
                pool,
            })
        })
        .collect()
}

fn earliest_same_pool_meeting(entrants: &[Entrant], order: &[TeamId]) -> Option<u8> {
    let pool_of = |t: TeamId| entrants.iter().find(|e| e.team == t).map(|e| e.pool);
    (0..order.len())
        .flat_map(|first| (first + 1..order.len()).map(move |second| (first, second)))
        .filter(|&(first, second)| pool_of(order[first]) == pool_of(order[second]))
        .map(|(first, second)| meeting_round(order.len(), first, second))
        .min()
}

#[test]
fn pool_winner_and_runner_up_only_meet_in_the_final() {
    for pools in 1..=8 {
        let entrants = pool_entrants(pools, 2);

        let order = spread_pools(&entrants);

        let final_round = bracket_size(order.len()).trailing_zeros() as u8;
        assert_eq!(
            earliest_same_pool_meeting(&entrants, &order),
            Some(final_round),
            "{pools} pools: same-pool teams meet before the final"
        );
    }
}

#[test]
fn three_per_pool_never_meet_in_their_first_match() {
    // Two pools of three fill both halves with only two pools: a clash is
    // unavoidable there, so the guarantee starts at three pools.
    for pools in 3..=8 {
        let entrants = pool_entrants(pools, 3);

        let order = spread_pools(&entrants);

        let earliest = earliest_same_pool_meeting(&entrants, &order).unwrap();
        assert!(
            earliest >= 2,
            "{pools} pools: same-pool teams meet in round {earliest}"
        );
    }
}

#[test]
fn spreading_only_trades_places_within_a_tier() {
    for pools in 1..=8 {
        for per_pool in 1..=4 {
            let entrants = pool_entrants(pools, per_pool);

            let order = spread_pools(&entrants);

            let tier_of = |t: TeamId| entrants.iter().find(|e| e.team == t).unwrap().tier;
            let tiers: Vec<u32> = order.iter().map(|&t| tier_of(t)).collect();
            let expected: Vec<u32> = entrants.iter().map(|e| e.tier).collect();
            assert_eq!(tiers, expected, "{pools} pools x {per_pool}");
        }
    }
}

#[test]
fn spreading_keeps_the_order_without_pool_clashes() {
    let entrants: Vec<Entrant> = (1..=6)
        .map(|n| Entrant {
            team: team(n),
            tier: 1,
            pool: 0,
        })
        .collect();

    let order = spread_pools(&entrants);

    let expected: Vec<TeamId> = entrants.iter().map(|e| e.team).collect();
    assert_eq!(order, expected);
}

#[tokio::test]
async fn cannot_draw_twice() {
    let mut b = Bracket::default();
    b.apply(BracketEvent::Drawn {
        main_seeds: vec![team(1), team(2)],
        consolation_seeds: vec![],
    });
    let sink = EventSink::default();
    let err = b
        .handle(
            BracketCommand::Draw {
                main_seeds: vec![team(1), team(2)],
                consolation_seeds: vec![],
            },
            &(),
            &sink,
        )
        .await
        .unwrap_err();
    assert_eq!(err, BracketError::AlreadyDrawn);
}
