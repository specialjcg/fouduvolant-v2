use super::*;

/// Default pool→court assignment by greedy bin-packing.
///
/// Pools are discovered in first-appearance order (by `seq`), sorted by match
/// count descending (stable, so ties keep first-appearance order), then each is
/// placed on the court with the least load so far. With pools ≤ courts every
/// pool gets its own court; with more pools, the busiest pools spread first and
/// later pools share the lightest courts.
#[must_use]
pub fn assign_pools_to_courts(
    matches: &[MatchView],
    courts: &[CourtId],
) -> HashMap<PoolId, CourtId> {
    let mut map = HashMap::new();
    if courts.is_empty() {
        return map;
    }

    let mut order: Vec<MatchView> = matches.to_vec();
    order.sort_by_key(|m| m.seq);

    let mut pool_ids: Vec<PoolId> = Vec::new();
    let mut count: HashMap<PoolId, usize> = HashMap::new();
    for m in &order {
        if let Some(p) = m.pool {
            if !count.contains_key(&p) {
                pool_ids.push(p);
            }
            *count.entry(p).or_default() += 1;
        }
    }

    // Stable sort by count descending keeps first-appearance order on ties.
    pool_ids.sort_by(|a, b| count[b].cmp(&count[a]));

    let mut load = vec![0usize; courts.len()];
    for p in pool_ids {
        let idx = load
            .iter()
            .enumerate()
            .min_by_key(|(_, l)| **l)
            .map(|(i, _)| i)
            .unwrap_or(0);
        map.insert(p, courts[idx]);
        load[idx] += count[&p];
    }
    map
}

/// Phase ordering for dispatch priority: pool matches first, bracket last.
fn phase(m: &MatchView) -> u8 {
    match m.pool {
        Some(_) => 0,
        None => 1,
    }
}

/// Completion fraction of a pool, counting matches already assigned this round.
fn pool_fraction(
    pool: Option<PoolId>,
    total: &HashMap<PoolId, usize>,
    done: &HashMap<PoolId, usize>,
    assigned: &HashMap<PoolId, usize>,
) -> f64 {
    let Some(p) = pool else {
        return 1.0; // bracket matches carry no pool weave weight
    };
    let t = (*total.get(&p).unwrap_or(&1)).max(1);
    let d = done.get(&p).copied().unwrap_or(0) + assigned.get(&p).copied().unwrap_or(0);
    d as f64 / t as f64
}

/// Outcome of picking a match for one court slot.
struct Pick {
    match_id: MatchId,
    pool: Option<PoolId>,
    teams: [TeamId; 2],
    needs_rest: bool,
}

/// Select the best pending match for a court slot, applying the legacy cascade.
///
/// `recent` is the soft anti-back-to-back set (teams that just played); `busy`
/// is the hard set (teams playing right now — never selectable). The cascade
/// prefers, in order: a manually pinned match, a preferred-pool rested match,
/// a preferred-pool match (relaxing rest), then — only without an explicit map —
/// any rested match, then any match.
#[allow(clippy::too_many_arguments)]
fn pick_for_court(
    pending: &[&MatchView],
    taken: &HashSet<MatchId>,
    court: CourtId,
    preferred: &HashSet<PoolId>,
    recent: &HashSet<TeamId>,
    busy: &HashSet<TeamId>,
    has_explicit_map: bool,
    total: &HashMap<PoolId, usize>,
    done: &HashMap<PoolId, usize>,
    assigned: &HashMap<PoolId, usize>,
) -> Option<Pick> {
    let available = |m: &&MatchView| -> bool {
        !taken.contains(&m.id)
            && m.manual_court.is_none_or(|c| c == court)
            && m.teams().iter().all(|t| !busy.contains(t))
    };
    let rested = |m: &&MatchView| m.teams().iter().all(|t| !recent.contains(t));
    let preferred_pool = |m: &&MatchView| m.pool.is_some_and(|p| preferred.contains(&p));

    // Order-sensitive helper: among candidates, pick the least-complete pool,
    // breaking ties by creation order.
    let best = |cands: Vec<&MatchView>| -> Option<MatchId> {
        cands
            .into_iter()
            .min_by(|a, b| {
                let fa = pool_fraction(a.pool, total, done, assigned);
                let fb = pool_fraction(b.pool, total, done, assigned);
                fa.total_cmp(&fb).then(a.seq.cmp(&b.seq))
            })
            .map(|m| m.id)
    };

    let to_pick = |id: MatchId, needs_rest: bool| -> Pick {
        let m = pending.iter().find(|m| m.id == id).expect("id from pending");
        Pick {
            match_id: id,
            pool: m.pool,
            teams: m.teams(),
            needs_rest,
        }
    };

    // 1. Manual override pinned to this court (prefer rested, else allow).
    let manual: Vec<&MatchView> = pending
        .iter()
        .copied()
        .filter(|m| m.manual_court == Some(court) && available(m))
        .collect();
    if !manual.is_empty() {
        if let Some(id) = best(manual.iter().copied().filter(rested).collect()) {
            return Some(to_pick(id, false));
        }
        // Manual choice wins even back-to-back: the user asked for it.
        if let Some(id) = best(manual) {
            return Some(to_pick(id, true));
        }
    }

    // 2. Preferred pool, rested.
    if let Some(id) = best(
        pending
            .iter()
            .copied()
            .filter(|m| available(m) && preferred_pool(m) && rested(m))
            .collect(),
    ) {
        return Some(to_pick(id, false));
    }
    // 3. Preferred pool, relax rest.
    if let Some(id) = best(
        pending
            .iter()
            .copied()
            .filter(|m| available(m) && preferred_pool(m))
            .collect(),
    ) {
        return Some(to_pick(id, true));
    }

    // Without an explicit map, courts may serve any pool (idle-to-rest off).
    if !has_explicit_map {
        // 4. Any rested match.
        if let Some(id) = best(
            pending
                .iter()
                .copied()
                .filter(|m| available(m) && rested(m))
                .collect(),
        ) {
            return Some(to_pick(id, false));
        }
        // 5. Any match.
        if let Some(id) = best(pending.iter().copied().filter(available).collect()) {
            return Some(to_pick(id, true));
        }
    }

    None
}

/// Full forecast: the ordered list of every match each court will host.
///
/// A match goes to the court it played/plays on if known, otherwise to the court
/// of its pool (explicit `pool_court_map`, else the greedy default). Within a
/// court, finished matches come first (by completion order), then the one in
/// progress, then the pending ones in creation order — giving the "prévisionnel".
/// The match the court plan picks next for a court leads that court's waiting
/// list, so a free court is always shown a match it can start now.
#[must_use]
pub fn forecast(
    matches: &[MatchView],
    courts: &[CourtId],
    pool_court_map: &HashMap<PoolId, CourtId>,
) -> Vec<(CourtId, Vec<MatchId>)> {
    // Greedy base covers every current pool; live pins (for pools that still
    // exist, on courts that still exist) override it. Stale pins left over from
    // a previous pool generation are ignored, so upcoming matches are never
    // dropped from the forecast.
    let present: HashSet<PoolId> = matches.iter().filter_map(|m| m.pool).collect();
    let court_set: HashSet<CourtId> = courts.iter().copied().collect();
    let mut map: HashMap<PoolId, CourtId> = assign_pools_to_courts(matches, courts);
    for (&p, &c) in pool_court_map {
        if present.contains(&p) && court_set.contains(&c) {
            map.insert(p, c);
        }
    }

    let has_pins = pool_court_map
        .iter()
        .any(|(p, c)| present.contains(p) && court_set.contains(c));
    let home_court = |m: &MatchView| -> Option<CourtId> {
        m.court.or_else(|| m.pool.and_then(|p| map.get(&p).copied()))
    };
    // A match already sent to a court stays there.
    let sent: HashSet<MatchId> = matches
        .iter()
        .filter(|m| m.court.is_some())
        .map(|m| m.id)
        .collect();
    let planned_next: HashMap<MatchId, CourtId> = plan(matches, courts, pool_court_map)
        .into_iter()
        .filter_map(|lane| lane.next.map(|next| (next.match_id, lane.court)))
        .filter(|(match_id, _)| !sent.contains(match_id))
        .collect();
    let spread = if has_pins {
        HashMap::new()
    } else {
        spread_unplaced_matches(matches, courts, &home_court, &planned_next)
    };
    let court_of = |m: &MatchView| -> Option<CourtId> {
        planned_next
            .get(&m.id)
            .or_else(|| spread.get(&m.id))
            .copied()
            .or_else(|| home_court(m))
    };
    let rank = |m: &MatchView| -> (u8, u32) {
        match m.status {
            SchedStatus::Done => (0, m.done_order.unwrap_or(0)),
            SchedStatus::Playing => (1, m.seq),
            SchedStatus::Pending if planned_next.contains_key(&m.id) => (2, m.seq),
            SchedStatus::Pending => (3, m.seq),
        }
    };

    courts
        .iter()
        .map(|&court| {
            let mut ms: Vec<&MatchView> =
                matches.iter().filter(|m| court_of(m) == Some(court)).collect();
            ms.sort_by_key(|m| rank(m));
            (court, ms.into_iter().map(|m| m.id).collect())
        })
        .collect()
}

/// Without pinned pools any free court serves any pool, so the waiting matches
/// not yet tied to a court go, in creation order, to the court with the
/// shortest queue (the match in progress included); ties prefer the pool's
/// home court, then court order. Matches already planned next on a court count
/// in that court's queue.
fn spread_unplaced_matches(
    matches: &[MatchView],
    courts: &[CourtId],
    home_court: &impl Fn(&MatchView) -> Option<CourtId>,
    planned_next: &HashMap<MatchId, CourtId>,
) -> HashMap<MatchId, CourtId> {
    let mut queue_length: HashMap<CourtId, usize> = courts.iter().map(|&c| (c, 0)).collect();
    for m in matches {
        if let (Some(c), false) = (m.court, m.status == SchedStatus::Done) {
            if let Some(length) = queue_length.get_mut(&c) {
                *length += 1;
            }
        }
    }
    for c in planned_next.values() {
        if let Some(length) = queue_length.get_mut(c) {
            *length += 1;
        }
    }

    let mut unplaced: Vec<&MatchView> = matches
        .iter()
        .filter(|m| {
            m.status == SchedStatus::Pending
                && m.court.is_none()
                && !planned_next.contains_key(&m.id)
        })
        .collect();
    unplaced.sort_by_key(|m| m.seq);

    let mut spread = HashMap::new();
    for m in unplaced {
        let home = home_court(m);
        let shortest = courts
            .iter()
            .enumerate()
            .min_by_key(|&(position, c)| (queue_length[c], Some(*c) != home, position))
            .map(|(_, &c)| c);
        if let Some(c) = shortest {
            *queue_length.entry(c).or_default() += 1;
            spread.insert(m.id, c);
        }
    }
    spread
}

/// Compute the dispatch plan for every court.
///
/// `pool_court_map` may be empty, in which case a greedy default is computed and
/// the idle-to-rest rule is disabled (any court may serve any pool). When it is
/// non-empty, a court only proposes matches from its assigned pools — unless a
/// match is manually pinned to it, or it already has history there.
#[must_use]
pub fn plan(
    matches: &[MatchView],
    courts: &[CourtId],
    pool_court_map: &HashMap<PoolId, CourtId>,
) -> Vec<CourtPlan> {
    // Only pins for pools and courts that still exist count as an explicit map.
    // Stale pins (from a previous pool generation) are ignored so courts don't
    // fall silent under idle-to-rest against a dead map.
    let present: HashSet<PoolId> = matches.iter().filter_map(|m| m.pool).collect();
    let court_set: HashSet<CourtId> = courts.iter().copied().collect();
    let live_pins: HashMap<PoolId, CourtId> = pool_court_map
        .iter()
        .filter(|(p, c)| present.contains(p) && court_set.contains(c))
        .map(|(&p, &c)| (p, c))
        .collect();
    let has_explicit_map = !live_pins.is_empty();
    let owned_map;
    let map: &HashMap<PoolId, CourtId> = if has_explicit_map {
        &live_pins
    } else {
        owned_map = assign_pools_to_courts(matches, courts);
        &owned_map
    };

    // Pool weave bookkeeping.
    let mut total: HashMap<PoolId, usize> = HashMap::new();
    let mut done: HashMap<PoolId, usize> = HashMap::new();
    for m in matches {
        if let Some(p) = m.pool {
            *total.entry(p).or_default() += 1;
            if m.status != SchedStatus::Pending {
                *done.entry(p).or_default() += 1;
            }
        }
    }
    let mut assigned: HashMap<PoolId, usize> = HashMap::new();

    // Per-court current match and most-recent finish.
    let mut current: HashMap<CourtId, &MatchView> = HashMap::new();
    let mut last_done: HashMap<CourtId, &MatchView> = HashMap::new();
    for m in matches {
        let Some(c) = m.court else { continue };
        match m.status {
            SchedStatus::Playing => {
                current.insert(c, m);
            }
            SchedStatus::Done => {
                let better = last_done
                    .get(&c)
                    .is_none_or(|p| m.done_order.unwrap_or(0) >= p.done_order.unwrap_or(0));
                if better {
                    last_done.insert(c, m);
                }
            }
            SchedStatus::Pending => {}
        }
    }

    // Hard-busy teams (playing now) and the anti-btb "recent" set: per court the
    // teams of the current match if playing, else of the last finished match.
    // A court left out of `courts` (closing after its match) still keeps its
    // teams busy.
    let busy: HashSet<TeamId> = current.values().flat_map(|m| m.teams()).collect();
    let mut recent: HashSet<TeamId> = busy.clone();
    for c in courts {
        if current.contains_key(c) {
            continue;
        }
        if let Some(m) = last_done.get(c) {
            recent.extend(m.teams());
        }
    }

    // Pending matches, deterministically ordered.
    let mut pending: Vec<&MatchView> = matches
        .iter()
        .filter(|m| m.status == SchedStatus::Pending)
        .collect();
    pending.sort_by(|a, b| {
        phase(a)
            .cmp(&phase(b))
            .then(a.seq.cmp(&b.seq))
    });

    let mut taken: HashSet<MatchId> = HashSet::new();

    // Per-court static facts.
    struct Slot {
        court: CourtId,
        current: Option<MatchId>,
        preferred: HashSet<PoolId>,
        skip: bool,
    }
    let slots: Vec<Slot> = courts
        .iter()
        .map(|&court| {
            let preferred: HashSet<PoolId> = map
                .iter()
                .filter(|(_, &c)| c == court)
                .map(|(&p, _)| p)
                .collect();
            // Idle-to-rest: with an explicit map, a court with no assigned pool,
            // no pinned match and no history here makes no suggestion.
            let has_pin = pending.iter().any(|m| m.manual_court == Some(court));
            let has_history =
                last_done.contains_key(&court) || current.contains_key(&court);
            let skip = has_explicit_map && preferred.is_empty() && !has_pin && !has_history;
            Slot {
                court,
                current: current.get(&court).map(|m| m.id),
                preferred,
                skip,
            }
        })
        .collect();

    let mut pick_slot =
        |court, preferred: &HashSet<PoolId>, soft: &HashSet<TeamId>, hard: &HashSet<TeamId>| {
            pick_for_court(
                &pending, &taken, court, preferred, soft, hard, has_explicit_map, &total, &done,
                &assigned,
            )
            .inspect(|p| {
                taken.insert(p.match_id);
                if let Some(pl) = p.pool {
                    *assigned.entry(pl).or_default() += 1;
                }
            })
        };

    // Phase 1 — allocate every court's `next` first, so a court's preview
    // look-ahead can never starve another court's real assignment.
    // Free courts pick first: a match they can start now must not be held as a
    // busy court's `next`.
    let mut nexts: Vec<Option<Suggestion>> = vec![None; slots.len()];
    let mut blocks: Vec<HashSet<TeamId>> = vec![HashSet::new(); slots.len()];
    let mut free_first: Vec<usize> = (0..slots.len()).collect();
    free_first.sort_by_key(|&index| slots[index].current.is_some());
    // Teams already allocated as another court's `next` this round. A team cannot
    // play two matches at once, so these are hard-excluded from later courts.
    let mut next_teams: HashSet<TeamId> = HashSet::new();
    for index in free_first {
        let slot = &slots[index];
        let mut soft = recent.clone();
        let mut hard = busy.clone();
        hard.extend(next_teams.iter().copied());
        let next = if slot.skip {
            None
        } else {
            pick_slot(slot.court, &slot.preferred, &soft, &hard).map(|p| {
                soft.extend(p.teams);
                next_teams.extend(p.teams);
                Suggestion {
                    match_id: p.match_id,
                    needs_rest: p.needs_rest,
                }
            })
        };
        nexts[index] = next;
        blocks[index] = soft;
    }

    // Phase 2 — fill each court's previews (look-ahead) from what remains.
    let mut plans = Vec::with_capacity(slots.len());
    for (i, slot) in slots.iter().enumerate() {
        let mut previews = Vec::new();
        if !slot.skip {
            let mut blocked = blocks[i].clone();
            for _ in 0..PREVIEW_DEPTH {
                let Some(p) = pick_slot(slot.court, &slot.preferred, &blocked, &busy) else {
                    break;
                };
                blocked.extend(p.teams);
                previews.push(Suggestion {
                    match_id: p.match_id,
                    needs_rest: p.needs_rest,
                });
            }
        }
        plans.push(CourtPlan {
            court: slot.court,
            current: slot.current,
            next: nexts[i].clone(),
            previews,
        });
    }

    plans
}


/// What one automatic dispatch pass does with the court plans.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DispatchDecision {
    /// Matches to start now, with their court.
    pub to_start: Vec<(MatchId, CourtId)>,
    /// Matches ready on a free court but held back because a team must rest.
    pub resting: usize,
}

/// Decide which planned matches start now: a free court starts its next match
/// unless a team needs rest or is already on court (including a match started
/// earlier in the same pass). Rest is waived when no court would be playing
/// otherwise, so the day never stalls with every court idle.
#[must_use]
pub fn decide_dispatch(plans: &[CourtPlan], views: &[MatchView]) -> DispatchDecision {
    let decision = start_free_courts(plans, views, RestRule::Enforce);
    let anything_playing = views.iter().any(|view| view.status == SchedStatus::Playing);
    if decision.to_start.is_empty() && !anything_playing {
        return start_free_courts(plans, views, RestRule::Waive);
    }
    decision
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RestRule {
    Enforce,
    Waive,
}

fn start_free_courts(plans: &[CourtPlan], views: &[MatchView], rest: RestRule) -> DispatchDecision {
    let mut on_court: HashSet<TeamId> = views
        .iter()
        .filter(|view| view.status == SchedStatus::Playing)
        .flat_map(|view| [view.team_a, view.team_b])
        .collect();
    let mut decision = DispatchDecision::default();
    for court_plan in plans.iter().filter(|court_plan| court_plan.current.is_none()) {
        let Some(next) = &court_plan.next else {
            continue;
        };
        if next.needs_rest && rest == RestRule::Enforce {
            decision.resting += 1;
            continue;
        }
        let Some(view) = views.iter().find(|view| view.id == next.match_id) else {
            continue;
        };
        if on_court.contains(&view.team_a) || on_court.contains(&view.team_b) {
            continue;
        }
        on_court.extend([view.team_a, view.team_b]);
        decision.to_start.push((next.match_id, court_plan.court));
    }
    decision
}
