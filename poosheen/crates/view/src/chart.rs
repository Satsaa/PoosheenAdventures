//! The map as something to find one's way with: where its marks go in the window, and which of them can have their
//! names beside them.

use crate::guide::{Mark, Sort};
use core_::Point;

/// A mark in the window, in its pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sign {
    /// By its number in the guide.
    pub mark: usize,
    pub x: f64,
    pub y: f64,
    /// Whether there is room for its name, and on which side of it.
    pub name: Option<Side>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    East,
    West,
}

/// How large marks and names are, in window pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Lettering {
    pub letter: (f64, f64),
    /// Side of a mark.
    pub mark: f64,
}

/// Left, top, right, bottom.
type Rect = [f64; 4];

fn apart(a: &Rect, b: &Rect) -> bool {
    a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1]
}

/// Which tile of an area a mark belongs to, if any: from above it is where one goes in.
pub fn spot(m: &Mark, area: usize) -> Option<Point> {
    let of = |at: (u32, Point)| (at.0 as usize == area).then_some(at.1);
    // One does not see from above who lives below.
    let door = m.door.filter(|_| m.sort != Sort::Boss);
    of(m.at).or_else(|| door.and_then(of))
}

/// Lays out marks at spots of the window. The first ones have the first choice; one that would cover another is left
/// out until there is more room.
pub fn lay(
    spots: impl Iterator<Item = (usize, usize, (f64, f64))>,
    window: (u32, u32),
    how: Lettering,
) -> Vec<Sign> {
    let (w, h) = (f64::from(window.0), f64::from(window.1));
    let half = how.mark / 2.0;
    let mut taken: Vec<Rect> = Vec::new();
    let mut out: Vec<(Sign, usize)> = Vec::new();
    for (mark, letters, (x, y)) in spots {
        let own = [x - half, y - half, x + half, y + half];
        let seen = x >= 0.0 && y >= 0.0 && x < w && y < h;
        // They may touch a little, as places do.
        let near =
            |o: &(Sign, usize)| (o.0.x - x).abs() < half * 1.4 && (o.0.y - y).abs() < half * 1.4;
        if !seen || out.iter().any(near) {
            continue;
        }
        taken.push(own);
        out.push((
            Sign {
                mark,
                x,
                y,
                name: None,
            },
            letters,
        ));
    }
    // Names only once all marks have their places, so that none lies on a mark.
    for (i, (sign, letters)) in out.iter_mut().enumerate() {
        let long = *letters as f64 * how.letter.0 + how.letter.0;
        let (top, foot) = (sign.y - how.letter.1 / 2.0, sign.y + how.letter.1 / 2.0);
        for side in [Side::East, Side::West] {
            let r = match side {
                Side::East => [sign.x + half, top, sign.x + half + long, foot],
                Side::West => [sign.x - half - long, top, sign.x - half, foot],
            };
            let inside = r[0] >= 0.0 && r[2] <= w;
            if inside
                && taken
                    .iter()
                    .enumerate()
                    .all(|(k, t)| k == i || apart(t, &r))
            {
                taken.push(r);
                sign.name = Some(side);
                break;
            }
        }
    }
    out.into_iter().map(|o| o.0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOW: Lettering = Lettering {
        letter: (8.0, 16.0),
        mark: 20.0,
    };

    #[test]
    fn names_keep_clear_of_each_other_and_of_the_edge() {
        let at = [(100.0, 50.0), (130.0, 52.0), (290.0, 50.0), (102.0, 51.0)];
        let spots = at.into_iter().enumerate().map(|(i, p)| (i, 6, p));
        let signs = lay(spots, (300, 200), HOW);
        let names: Vec<_> = signs.iter().map(|s| (s.mark, s.name)).collect();
        // The first has a mark to its east, the third the edge; the fourth lies on the first.
        assert_eq!(
            names,
            [
                (0, Some(Side::West)),
                (1, Some(Side::East)),
                (2, Some(Side::West))
            ]
        );
    }

    #[test]
    fn what_is_outside_is_left_out() {
        let spots = [(0, 4, (-1.0, 5.0)), (1, 4, (5.0, 500.0))];
        assert!(lay(spots.into_iter(), (300, 200), HOW).is_empty());
    }
}
