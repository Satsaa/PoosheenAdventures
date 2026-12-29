//! How high a town wall stands along its line: where its foot is and where its top, tile by tile.
//!
//! Its top is as high above the ground as ever wherever that keeps to one tier for long enough. Where it only rises a
//! little on the way, the top goes on level and just the foot comes up, so the wall is that much lower there, and over
//! a small dip the foot goes down. On the way from one tier to another there are steps.

/// Parts of a tile in which heights are counted.
pub const PARTS: i32 = 16;

/// What a tile of the line lies on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Under {
    /// Ground or water of a tier.
    Tier(i8),
    /// The side of a cliff, on the way from one tier to another.
    Cliff,
}

/// How a tile of the wall stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rise {
    /// The tier whose wall it is: that is where its top belongs.
    pub tier: i8,
    /// How far its foot is above where it would be on that tier, in [`PARTS`] of a tile. Less than 0 in a dip.
    pub foot: i8,
    /// Its top leads from this tier to that of the next tile that is higher.
    pub steps: bool,
}

impl Rise {
    /// Heights of foot and top, in [`PARTS`], of a wall so high.
    #[cfg(test)]
    fn stands(self, high: i32) -> (i32, i32) {
        let ground = i32::from(self.tier) * PARTS;
        (ground + i32::from(self.foot), ground + high)
    }
}

/// How each tile of a closed line stands. `long` is how many tiles in a row ground has to keep to its tier for the top
/// to go there with it, and `lift` how far a foot moves where it does not, in [`PARTS`].
pub fn rises(line: &[Under], long: usize, lift: i8) -> Vec<Rise> {
    let n = line.len();
    let mut out = vec![Rise::default(); n];
    // It is cut open where one stretch ends, so that none goes across the end.
    let Some(cut) = (0..n).find(|k| line[*k] != line[(k + n - 1) % n]) else {
        if let Some(Under::Tier(t)) = line.first() {
            out.fill(Rise {
                tier: *t,
                ..Rise::default()
            });
        }
        return out;
    };
    let at = |k: usize| (cut + k) % n;
    // Stretches of one tier: where each begins, how long it is and its tier.
    let mut runs: Vec<(usize, usize, i8)> = Vec::new();
    for k in 0..n {
        let Under::Tier(t) = line[at(k)] else {
            continue;
        };
        match runs.last_mut() {
            Some(r) if r.0 + r.1 == k && r.2 == t => r.1 += 1,
            _ => runs.push((k, 1, t)),
        }
    }
    let m = runs.len();
    if m == 0 {
        return out;
    }
    // If all of it goes up and down, the longest stretch says how high the wall is.
    let most = runs.iter().map(|r| r.1).max().unwrap_or(1).min(long.max(1));
    let tiers: Vec<i8> = (0..m)
        .map(|i| {
            let of = |j: usize| Some(runs[j % m]).filter(|r| r.1 >= most).map(|r| r.2);
            if let Some(t) = of(i) {
                return t;
            }
            let before = (1..=m).find_map(|j| of(i + m - j)).unwrap_or_default();
            let after = (1..=m).find_map(|j| of(i + j)).unwrap_or_default();
            // On a stair of terraces each is a step on the way.
            runs[i].2.clamp(before.min(after), before.max(after))
        })
        .collect();
    for (i, (from, many, t)) in runs.iter().enumerate() {
        let tier = tiers[i];
        let foot = (t - tier).signum() * lift;
        for k in *from..from + many {
            out[at(k)] = Rise {
                tier,
                foot,
                steps: false,
            };
        }
        // Up or down the cliff to the next.
        let next = if i + 1 < m {
            runs[i + 1].0
        } else {
            runs[0].0 + n
        };
        let to = tiers[(i + 1) % m];
        let (first, gap) = (from + many, (next - from - many) as i32);
        let falls = i32::from(to) - i32::from(tier);
        for k in 0..gap {
            // Each tile of it belongs to the lower of the two tiers it leads between.
            let of = |k: i32| i32::from(tier) + (falls * k).div_euclid(gap);
            out[at(first + k as usize)] = Rise {
                tier: of(k).min(of(k + 1)) as i8,
                foot: 0,
                steps: of(k) != of(k + 1),
            };
        }
        // Where there is no cliff between two tiers, the lower ground has the steps.
        if gap == 0 && falls != 0 {
            let k = if falls > 0 { from + many - 1 } else { next % n };
            out[at(k)].steps = true;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use Under::{Cliff, Tier};

    const HIGH: i32 = 19;
    const LONG: usize = 5;
    const LIFT: i8 = 8;

    fn line(of: &[(Under, usize)]) -> Vec<Under> {
        let all = of.iter().flat_map(|(u, n)| std::iter::repeat_n(*u, *n));
        all.collect()
    }

    /// No hole, no lost height, and no step of the top without a stair.
    fn holds(line: &[Under], rises: &[Rise]) {
        let n = line.len();
        assert_eq!(rises.len(), n);
        for k in 0..n {
            let (a, b) = (rises[k], rises[(k + 1) % n]);
            let ((foot, top), (next_foot, next)) = (a.stands(HIGH), b.stands(HIGH));
            assert!(top > foot, "nothing stands at {k}: {line:?}");
            // Both share some height, or one would look through between them.
            assert!(
                top.min(next) > foot.max(next_foot) || a.steps || b.steps,
                "a hole at {k}: {line:?}"
            );
            assert!((top - next).abs() <= PARTS, "a leap at {k}: {line:?}");
            if top != next {
                let lower = if top < next { a } else { b };
                assert!(lower.steps, "no steps at {k}: {line:?} {rises:?}");
            }
        }
    }

    #[test]
    fn a_long_rise_takes_the_top_with_it() {
        let l = line(&[(Tier(0), 9), (Cliff, 2), (Tier(1), LONG), (Cliff, 1)]);
        let r = rises(&l, LONG, LIFT);
        holds(&l, &r);
        assert!(r[..9].iter().all(|r| *r == Rise::default()));
        assert!(r[11..16].iter().all(|r| (r.tier, r.foot) == (1, 0)));
        assert_eq!(r.iter().filter(|r| r.steps).count(), 2);
    }

    #[test]
    fn a_short_rise_only_lifts_the_foot() {
        for (tier, foot) in [(1, LIFT), (-1, -LIFT)] {
            let short = LONG - 1;
            let l = line(&[(Tier(0), 9), (Cliff, 1), (Tier(tier), short), (Cliff, 2)]);
            let r = rises(&l, LONG, LIFT);
            holds(&l, &r);
            assert!(r.iter().all(|r| r.tier == 0 && !r.steps), "{r:?}");
            assert!(r[10..10 + short].iter().all(|r| r.foot == foot));
            let level = r.iter().all(|r| r.stands(HIGH).1 == HIGH);
            assert!(level, "the top goes on level");
        }
    }

    #[test]
    fn terraces_are_climbed_one_by_one() {
        let l = line(&[
            (Tier(0), 9),
            (Cliff, 2),
            (Tier(1), 2),
            (Cliff, 2),
            (Tier(2), 9),
            (Cliff, 4),
        ]);
        let r = rises(&l, LONG, LIFT);
        holds(&l, &r);
        assert!(r[11..13].iter().all(|r| (r.tier, r.foot) == (1, 0)));
    }

    /// Whatever the ground does.
    #[test]
    fn it_holds_over_any_ground() {
        let mut rng = core_::Rng::new(7);
        for _ in 0..4000 {
            let mut l = Vec::new();
            let mut tier = 0i8;
            for _ in 0..=rng.below(9) {
                l.extend(std::iter::repeat_n(Tier(tier), 1 + rng.below(9)));
                let to = rng.below(4) as i8;
                // A cliff is a tile deep at least for each tier.
                let deep = usize::from(to.abs_diff(tier));
                l.extend(std::iter::repeat_n(Cliff, deep + rng.below(3)));
                tier = to;
            }
            l.extend(std::iter::repeat_n(Cliff, usize::from(tier.abs_diff(0))));
            holds(&l, &rises(&l, LONG, LIFT));
        }
    }
}
