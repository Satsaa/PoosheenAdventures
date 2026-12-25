//! Of what make a road is, piece by piece: its own, or that of the streets where it leads through a town. What
//! lies between two such pieces, or between one and a meeting of roads, may be no more than a few steps. Laid as
//! the road is elsewhere that would be a scrap of paving that hangs on nothing, so it is made as what it leads to.

use crate::route::Line;
use content::Ref;
use content::settle::Road;
use core_::Point;
use std::collections::BTreeMap;

/// Steps of road of one make that are too few to be seen as a road.
pub const SCRAP: usize = 12;

/// A part of a stretch of road that a town lays as a street of its own.
pub struct Claim {
    /// The stretch, by number.
    pub of: usize,
    /// Its first and last corner.
    pub ends: [Point; 2],
    pub made: Ref<Road>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    /// The stretch, by number, and the corners of it where this begins and ends.
    pub of: usize,
    pub from: usize,
    pub to: usize,
    pub ends: [Point; 2],
    pub made: Ref<Road>,
    /// Laid by a town.
    pub town: bool,
}

/// Every stretch, with the make it has by itself, taken apart where towns lay it. Of two towns the later one lies on
/// top. Stretches without a make are left out.
pub fn split<'a>(
    stretches: impl IntoIterator<Item = (&'a Line, Option<Ref<Road>>)>,
    claims: &[Claim],
) -> Vec<Piece> {
    let mut out = Vec::new();
    for (of, (line, own)) in stretches.into_iter().enumerate() {
        let Some(own) = own.filter(|_| line.at.len() > 1) else {
            continue;
        };
        let mut steps = vec![(own, false); line.at.len() - 1];
        for c in claims.iter().filter(|c| c.of == of) {
            let [a, b] = c.ends.map(|e| line.at.iter().position(|p| *p == e));
            if let (Some(a), Some(b)) = (a, b) {
                steps[a.min(b)..a.max(b)].fill((c.made, true));
            }
        }
        let mut from = 0;
        for to in 1..=steps.len() {
            if steps.get(to) == Some(&steps[from]) {
                continue;
            }
            let (made, town) = steps[from];
            out.push(Piece {
                of,
                from,
                to,
                ends: [line.at[from], line.at[to]],
                made,
                town,
            });
            from = to;
        }
    }
    out
}

/// Makes scraps as what they lead to. `look` tells the ground of a make and for how much travel it is made.
pub fn join(pieces: &mut [Piece], look: impl Fn(Ref<Road>) -> (u16, f32)) {
    // Each time a group becomes part of another one, so this ends.
    loop {
        let now: &[Piece] = pieces;
        let groups = groups(now, &look);
        let scrap = groups.iter().find_map(|own| {
            let steps: usize = own.iter().map(|i| now[*i].to - now[*i].from).sum();
            if steps >= SCRAP || own.iter().any(|i| now[*i].town) {
                return None;
            }
            let ends: Vec<Point> = own.iter().flat_map(|i| now[*i].ends).collect();
            let others = (0..now.len()).filter(|i| !own.contains(i));
            let beside: Vec<(Point, &Piece)> = others
                .flat_map(|i| now[i].ends.map(|e| (e, &now[i])))
                .filter(|(e, _)| ends.contains(e))
                .collect();
            let (at, most) = *beside.iter().max_by_key(|b| b.1.to - b.1.from)?;
            // A lesser way that turns off to something near is no scrap.
            let between = beside.iter().any(|b| b.0 != at);
            let better = look(now[own[0]].made).1 > look(most.made).1;
            (between || better).then(|| (own.clone(), most.made))
        });
        let Some((own, made)) = scrap else {
            return;
        };
        for i in own {
            pieces[i].made = made;
        }
    }
}

/// Pieces of one ground that hang together, by number.
fn groups(pieces: &[Piece], look: &impl Fn(Ref<Road>) -> (u16, f32)) -> Vec<Vec<usize>> {
    let mut at: BTreeMap<(Point, u16), Vec<usize>> = BTreeMap::new();
    for (i, p) in pieces.iter().enumerate() {
        for e in p.ends {
            at.entry((e, look(p.made).0)).or_default().push(i);
        }
    }
    let mut seen = vec![false; pieces.len()];
    let mut out = Vec::new();
    for begin in 0..pieces.len() {
        if std::mem::replace(&mut seen[begin], true) {
            continue;
        }
        let mut own = vec![begin];
        let mut n = 0;
        while n < own.len() {
            let p = &pieces[own[n]];
            for e in p.ends {
                for j in &at[&(e, look(p.made).0)] {
                    if !std::mem::replace(&mut seen[*j], true) {
                        own.push(*j);
                    }
                }
            }
            n += 1;
        }
        out.push(own);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRAIL: u16 = 0;
    const HIGHWAY: u16 = 1;
    const STREET: u16 = 2;

    /// A trail and the streets are of earth, a highway is paved.
    fn look(made: Ref<Road>) -> (u16, f32) {
        match made.index {
            HIGHWAY => (7, 45.0),
            TRAIL => (3, 0.1),
            _ => (3, 0.0),
        }
    }

    fn line(from: i32, to: i32) -> Line {
        Line {
            at: (from..=to).map(|x| Point::new(x, 0)).collect(),
            leaps: Vec::new(),
        }
    }

    fn claim(of: usize, from: i32, to: i32) -> Claim {
        Claim {
            of,
            ends: [Point::new(from, 0), Point::new(to, 0)],
            made: Ref::new(STREET),
        }
    }

    /// Stretches from west to east by where they begin and end and their make, and the makes in the end.
    fn made(of: &[(i32, i32, u16)], claims: &[Claim]) -> Vec<(usize, usize, u16)> {
        let lines: Vec<Line> = of.iter().map(|s| line(s.0, s.1)).collect();
        let own = of.iter().map(|s| Some(Ref::new(s.2)));
        let mut pieces = split(lines.iter().zip(own), claims);
        join(&mut pieces, look);
        let all = pieces.iter().map(|p| (p.from, p.to, p.made.index));
        all.collect()
    }

    #[test]
    fn what_is_left_between_streets_is_made_like_them() {
        let two = [(0, 40, HIGHWAY), (40, 80, TRAIL)];
        // A town ends three steps before the meeting of the two, and another one begins behind it.
        let left = made(&two, &[claim(0, 20, 37), claim(1, 42, 60)]);
        let want = [
            (0, 20, HIGHWAY),
            (20, 37, STREET),
            (37, 40, STREET),
            (0, 2, TRAIL),
            (2, 20, STREET),
            (20, 40, TRAIL),
        ];
        assert_eq!(left, want);
        // The same between two towns on one road.
        let left = made(&[(0, 60, HIGHWAY)], &[claim(0, 14, 25), claim(0, 45, 30)]);
        let of: Vec<u16> = left.iter().map(|p| p.2).collect();
        assert_eq!(of, [HIGHWAY, STREET, STREET, STREET, HIGHWAY]);
    }

    #[test]
    fn a_few_steps_that_many_share_are_no_highway() {
        let all = made(&[(0, 30, TRAIL), (30, 34, HIGHWAY), (34, 60, TRAIL)], &[]);
        assert!(all.iter().all(|p| p.2 == TRAIL), "{all:?}");
    }

    #[test]
    fn roads_stay_what_they_are() {
        // Short pieces of one long highway.
        let long = [(0, 8, HIGHWAY), (8, 16, HIGHWAY), (16, 40, TRAIL)];
        let of: Vec<u16> = made(&long, &[]).iter().map(|p| p.2).collect();
        assert_eq!(of, [HIGHWAY, HIGHWAY, TRAIL]);
        // A trail that turns off to something near.
        let off = [(0, 30, HIGHWAY), (30, 34, TRAIL)];
        let of: Vec<u16> = made(&off, &[]).iter().map(|p| p.2).collect();
        assert_eq!(of, [HIGHWAY, TRAIL]);
    }
}
