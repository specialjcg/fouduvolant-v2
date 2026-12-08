use super::*;

/// A seeded entrant, with what pool separation needs to know about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entrant {
    /// The team.
    pub team: TeamId,
    /// Seeding tier (pool rank): entrants only trade places within a tier.
    pub tier: u32,
    /// Pool of origin; `0` means none and never clashes.
    pub pool: usize,
}

/// Where a seed enters the draw: its preliminary match (if any) and the
/// round-1 slot it (or its preliminary's winner) occupies.
#[derive(Debug, Clone, Copy)]
struct Entry {
    play_in: Option<usize>,
    slot: usize,
}

/// Entry points of every seed of a `field`-team draw, mirroring the layout of
/// [`build_bracket`]: top seeds go straight in, the rest pair up best-vs-worst
/// in preliminary matches whose winners take the remaining seed numbers.
struct Layout {
    entries: Vec<Entry>,
    final_round: u8,
}

impl Layout {
    fn new(field: usize) -> Self {
        let size = bracket_size(field);
        let extra = field - size;
        let direct = size - extra;
        let slots = seed_slots(size);
        let slot_of = |seed_number: usize| {
            slots
                .iter()
                .position(|&s| s == seed_number)
                .expect("every seed number has a slot")
        };
        let entries = (0..field)
            .map(|seed| {
                let play_in = (seed >= direct).then(|| {
                    if seed < direct + extra {
                        seed - direct
                    } else {
                        field - 1 - seed
                    }
                });
                let seed_number = play_in.map_or(seed + 1, |barrage| direct + barrage + 1);
                Entry {
                    play_in,
                    slot: slot_of(seed_number),
                }
            })
            .collect();
        Self {
            entries,
            final_round: size.trailing_zeros() as u8,
        }
    }

    fn meet(&self, first: usize, second: usize) -> u8 {
        let (a, b) = (self.entries[first], self.entries[second]);
        if a.play_in.is_some() && a.play_in == b.play_in {
            return 0;
        }
        (usize::BITS - (a.slot ^ b.slot).leading_zeros()) as u8
    }

    /// Number of same-pool pairs meeting in each round, earliest round first:
    /// lexicographically smaller is better.
    fn clashes(&self, order: &[Entrant]) -> Vec<usize> {
        let pairs = (0..order.len())
            .flat_map(|first| (first + 1..order.len()).map(move |second| (first, second)));
        pairs
            .filter(|&(first, second)| {
                order[first].pool != 0 && order[first].pool == order[second].pool
            })
            .fold(
                vec![0; usize::from(self.final_round) + 1],
                |mut per_round, (first, second)| {
                    per_round[usize::from(self.meet(first, second))] += 1;
                    per_round
                },
            )
    }

    /// The single within-tier swap that most reduces clashes, if any does.
    fn best_swap(
        &self,
        order: &[Entrant],
        current: &[usize],
    ) -> Option<(Vec<usize>, usize, usize)> {
        let swappable = (0..order.len())
            .flat_map(|first| (first + 1..order.len()).map(move |second| (first, second)))
            .filter(|&(first, second)| {
                order[first].tier == order[second].tier && order[first].pool != order[second].pool
            });
        swappable
            .map(|(first, second)| {
                let mut candidate = order.to_vec();
                candidate.swap(first, second);
                (self.clashes(&candidate), first, second)
            })
            .filter(|(clashes, _, _)| clashes.as_slice() < current)
            .min_by(|left, right| left.0.cmp(&right.0))
    }
}

/// Round in which seeds `first` and `second` (0-based) of a `field`-team draw
/// would meet if both kept winning: `0` for a shared preliminary match.
#[must_use]
pub fn meeting_round(field: usize, first: usize, second: usize) -> u8 {
    Layout::new(field).meet(first, second)
}

/// Reorder seeded entrants so teams from the same pool meet as late as
/// possible (fewest round-0 clashes, then round-1, …). Entrants only trade
/// places within their tier, so a pool winner never loses its seeding to a
/// runner-up; an order without clashes is returned untouched.
#[must_use]
pub fn spread_pools(entrants: &[Entrant]) -> Vec<TeamId> {
    let mut order = entrants.to_vec();
    if order.len() >= 2 {
        let layout = Layout::new(order.len());
        let mut current = layout.clashes(&order);
        while let Some((clashes, first, second)) = layout.best_swap(&order, &current) {
            order.swap(first, second);
            current = clashes;
        }
    }
    order.into_iter().map(|entrant| entrant.team).collect()
}
