//! The map as something to find one's way with: where its marks go in the window, and which of them can have their
//! names beside them.

use crate::guide::{Mark, Sort};
use core_::{Area, Point};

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
    North,
    South,
}

impl Side {
    pub const ALL: [Self; 4] = [Self::East, Self::West, Self::South, Self::North];

    pub const fn name(self) -> &'static str {
        match self {
            Self::East => "east",
            Self::West => "west",
            Self::North => "north",
            Self::South => "south",
        }
    }
}

/// The name of a country, written large across it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Banner {
    /// One word under the other where that suits it better.
    pub lines: Vec<String>,
    /// Its middle.
    pub x: i32,
    pub y: i32,
}

/// How large marks and names are, in window pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Lettering {
    pub letter: (f64, f64),
    /// Side of a mark.
    pub mark: f64,
    /// A letter of the name of a country.
    pub large: (f64, f64),
}

/// A mark that would like to be on the map.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Wish {
    pub mark: usize,
    pub sort: Sort,
    pub letters: usize,
    pub at: (f64, f64),
}

/// A country of an area, and where its name may stand: tiles well inside of it, the best first.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Country {
    pub name: String,
    pub tiles: u32,
    pub spots: Vec<Point>,
}

/// So many tiles may lie under one mark for its sort to be shown. From afar only what one travels to is, and what one
/// would find by the way only from near.
const fn seen_from(sort: Sort) -> f64 {
    match sort {
        Sort::City | Sort::Town => f64::MAX,
        Sort::Dungeon => 40.0,
        Sort::Cave => 11.0,
        Sort::Boss => 7.0,
        Sort::Landmark => 5.0,
    }
}

/// Left, top, right, bottom.
type Rect = [f64; 4];

fn apart(a: &Rect, b: &Rect) -> bool {
    a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1]
}

/// Tiles between two spots where a name may stand.
const RASTER: i32 = 8;
/// So many spots of a country are tried.
const TRIES: usize = 48;

/// The countries of an area, the largest first.
pub fn countries(area: &Area) -> Vec<Country> {
    let top = |r: u16| {
        let mut r = r;
        // As deep as regions ever lie in each other, and an end to it should they go round.
        for _ in 0..4 {
            match area.regions.get(usize::from(r)).map(|i| i.parent) {
                Some(Some(p)) => r = p,
                Some(None) => return Some(r),
                None => return None,
            }
        }
        None
    };
    let tops: Vec<Option<u16>> = (0..area.regions.len() as u16).map(top).collect();
    let of = |p: Point| {
        let own = area.has(p).then(|| area.owner.get(area.index(p)))??;
        tops.get(usize::from(own[0])).copied()?
    };
    let mut spots: Vec<Vec<Point>> = vec![Vec::new(); area.regions.len()];
    for y in (RASTER / 2..area.h).step_by(RASTER as usize) {
        for x in (RASTER / 2..area.w).step_by(RASTER as usize) {
            let p = Point::new(x, y);
            if let Some(r) = of(p) {
                spots[usize::from(r)].push(p);
            }
        }
    }
    let mut out: Vec<Country> = area
        .regions
        .iter()
        .zip(spots)
        .enumerate()
        .filter(|(_, (_, s))| !s.is_empty())
        .map(|(r, (info, mut spots))| {
            // The more of its own land lies to all sides, the better a name stands there, above all to the sides.
            let inside = |p: &Point| {
                let ways = [(1, 0), (2, 0), (3, 0), (4, 0), (0, 1), (0, 2)];
                let both = ways.iter().flat_map(|(x, y)| [(*x, *y), (-x, -y)]);
                let own = both.filter(|(x, y)| {
                    of(Point::new(p.x + x * RASTER, p.y + y * RASTER)) == Some(r as u16)
                });
                own.count()
            };
            let tiles = (spots.len() as i32 * RASTER * RASTER) as u32;
            let (x, y) = (info.label.x, info.label.y);
            spots.sort_by_cached_key(|p| {
                let off = (p.x - x).pow(2) + (p.y - y).pow(2);
                (std::cmp::Reverse(inside(p)), off, p.y, p.x)
            });
            spots.truncate(TRIES);
            Country {
                name: info.name.clone(),
                tiles,
                spots,
            }
        })
        .collect();
    out.sort_by(|a, b| b.tiles.cmp(&a.tiles).then(a.name.cmp(&b.name)));
    out
}

/// A name in one line, or in two of about the same length where it is long and can be parted.
fn parted(name: &str) -> Vec<String> {
    let letters = name.chars().count();
    let half = |(i, _): &(usize, &str)| {
        let before = name[..*i].chars().count();
        before.abs_diff(letters - before)
    };
    match name.match_indices(' ').min_by_key(half) {
        Some((i, _)) if letters > 9 => vec![name[..i].into(), name[i + 1..].into()],
        _ => vec![name.into()],
    }
}

/// Which tile of an area a mark belongs to, if any: from above it is where one goes in.
pub fn spot(m: &Mark, area: usize) -> Option<Point> {
    let of = |at: (u32, Point)| (at.0 as usize == area).then_some(at.1);
    // One does not see from above who lives below.
    let door = m.door.filter(|_| m.sort != Sort::Boss);
    of(m.at).or_else(|| door.and_then(of))
}

/// Lays out a map: the marks of towns and their names first, then the names of countries, then everything else as far
/// as there is room and one is near enough. `scale` is in window pixels per tile, and `at` tells where a tile is.
pub fn lay(
    wishes: impl Iterator<Item = Wish>,
    countries: &[Country],
    (scale, at): (f64, impl Fn(Point) -> (f64, f64)),
    window: (u32, u32),
    how: Lettering,
) -> (Vec<Sign>, Vec<Banner>) {
    let (w, h) = (f64::from(window.0), f64::from(window.1));
    let half = how.mark / 2.0;
    let under = how.mark / scale.max(1e-6);
    let mut taken: Vec<Rect> = Vec::new();
    let mut out: Vec<(Sign, usize)> = Vec::new();
    let mut wishes: Vec<Wish> = wishes
        .filter(|w| under <= seen_from(w.sort))
        .filter(|s| s.at.0 >= 0.0 && s.at.1 >= 0.0 && s.at.0 < w && s.at.1 < h)
        .collect();
    wishes.sort_by_key(|w| (w.sort != Sort::City, w.sort));
    let towns = wishes.partition_point(|w| w.sort.settlement());
    let mut banners = Vec::new();
    for (first, some) in [(true, &wishes[..towns]), (false, &wishes[towns..])] {
        let begin = out.len();
        for s in some {
            let (x, y) = s.at;
            let own = [x - half, y - half, x + half, y + half];
            // Marks may touch a little, as places do. No name is ever covered.
            let near = |o: &(Sign, usize)| {
                (o.0.x - x).abs() < half * 1.4 && (o.0.y - y).abs() < half * 1.4
            };
            let marks = out.len();
            if out.iter().any(near) || taken[marks..].iter().any(|t| !apart(t, &own)) {
                continue;
            }
            // Marks before names, so that a mark and its place in the list go together.
            taken.insert(marks, own);
            let sign = Sign {
                mark: s.mark,
                x,
                y,
                name: None,
            };
            out.push((sign, s.letters));
        }
        // Names only once the marks have their places, so that none lies on one.
        for i in begin..out.len() {
            let (sign, letters) = out[i];
            let r = Side::ALL
                .into_iter()
                .map(|s| (s, beside(&sign, s, letters, how)));
            let fits = |r: &Rect| {
                let inside = r[0] >= 0.0 && r[2] <= w && r[1] >= 0.0 && r[3] <= h;
                let others = taken.iter().enumerate().filter(|(k, _)| *k != i);
                inside && others.into_iter().all(|(_, t)| apart(t, r))
            };
            if let Some((side, r)) = r.into_iter().find(|r| fits(&r.1)) {
                taken.push(r);
                out[i].0.name = Some(side);
            }
        }
        if first {
            banners = name_countries(countries, &mut taken, (scale, &at), (w, h), how);
        }
    }
    (out.into_iter().map(|o| o.0).collect(), banners)
}

/// Where a name lies on a side of its mark.
fn beside(sign: &Sign, side: Side, letters: usize, how: Lettering) -> Rect {
    let long = letters as f64 * how.letter.0 + how.letter.0;
    let (half, high) = (how.mark / 2.0, how.letter.1);
    let (x, y) = (sign.x, sign.y);
    match side {
        Side::East => [x + half, y - high / 2.0, x + half + long, y + high / 2.0],
        Side::West => [x - half - long, y - high / 2.0, x - half, y + high / 2.0],
        Side::North => [x - long / 2.0, y - half - high, x + long / 2.0, y - half],
        Side::South => [x - long / 2.0, y + half, x + long / 2.0, y + half + high],
    }
}

fn name_countries(
    countries: &[Country],
    taken: &mut Vec<Rect>,
    (scale, at): (f64, &impl Fn(Point) -> (f64, f64)),
    (w, h): (f64, f64),
    how: Lettering,
) -> Vec<Banner> {
    let mut out = Vec::new();
    for c in countries {
        let lines = parted(&c.name);
        let most = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
        let (long, high) = (most as f64 * how.large.0, lines.len() as f64 * how.large.1);
        // A name much wider than its country would seem to be that of another.
        if long > f64::from(c.tiles).sqrt() * scale * 1.4 {
            continue;
        }
        let rect = |p: &Point| {
            let (x, y) = at(*p);
            [
                x - long / 2.0,
                y - high / 2.0,
                x + long / 2.0,
                y + high / 2.0,
            ]
        };
        let fits = |r: &Rect| {
            let inside = r[0] >= 0.0 && r[1] >= 0.0 && r[2] <= w && r[3] <= h;
            inside && taken.iter().all(|t| apart(t, r))
        };
        if let Some(r) = c.spots.iter().map(rect).find(fits) {
            out.push(Banner {
                lines,
                x: ((r[0] + r[2]) / 2.0) as i32,
                y: ((r[1] + r[3]) / 2.0) as i32,
            });
            taken.push(r);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOW: Lettering = Lettering {
        letter: (8.0, 16.0),
        mark: 20.0,
        large: (14.0, 24.0),
    };

    fn wish(mark: usize, sort: Sort, at: (f64, f64)) -> Wish {
        Wish {
            mark,
            sort,
            letters: 6,
            at,
        }
    }

    fn plain(p: Point) -> (f64, f64) {
        (f64::from(p.x), f64::from(p.y))
    }

    #[test]
    fn names_are_tried_on_all_sides() {
        let at = [(100.0, 50.0), (130.0, 52.0), (290.0, 50.0), (102.0, 51.0)];
        let wishes = at.into_iter().enumerate();
        let wishes = wishes.map(|(i, p)| wish(i, Sort::Town, p));
        let (signs, _) = lay(wishes, &[], (10.0, plain), (300, 200), HOW);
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
        // Hemmed in from east and west.
        let at = [(150.0, 50.0), (175.0, 50.0), (125.0, 50.0)];
        let wishes = at.into_iter().enumerate();
        let wishes = wishes.map(|(i, p)| wish(i, Sort::Town, p));
        let (signs, _) = lay(wishes, &[], (10.0, plain), (300, 200), HOW);
        assert_eq!(signs[0].name, Some(Side::South));
    }

    /// Whatever else there is, in whatever order it comes.
    #[test]
    fn towns_have_the_first_choice_and_landmarks_are_for_the_near() {
        let wishes = || {
            let marks = (0..40).map(|i| {
                let sort = Sort::ALL[1 + i % 4];
                let at = (
                    f64::from(i as u32 % 8) * 36.0 + 10.0,
                    f64::from(i as u32 / 8) * 36.0 + 10.0,
                );
                wish(i, sort, at)
            });
            marks.chain([wish(99, Sort::Town, (150.0, 100.0))])
        };
        for scale in [0.5, 1.0, 2.0, 5.0, 20.0] {
            let (signs, _) = lay(wishes(), &[], (scale, plain), (300, 200), HOW);
            let town = signs.iter().find(|s| s.mark == 99);
            assert!(town.is_some_and(|t| t.name.is_some()), "at {scale}");
            let landmarks = signs.iter().filter(|s| s.mark % 4 == 3 && s.mark != 99);
            assert_eq!(landmarks.count() > 0, scale >= 5.0, "at {scale}");
        }
    }

    #[test]
    fn nothing_that_is_written_covers_anything_else() {
        let mut rng = core_::Rng::new(4);
        for _ in 0..60 {
            let mut at = || (rng.range(-20.0, 420.0), rng.range(-20.0, 320.0));
            let wishes: Vec<Wish> = (0..50)
                .map(|i| wish(i, Sort::ALL[i % Sort::ALL.len()], at()))
                .collect();
            let countries: Vec<Country> = (0..6)
                .map(|i| Country {
                    name: ["Old Marsh", "Hum", "The Long Cold Shore"][i % 3].into(),
                    tiles: 40_000,
                    spots: (0..20)
                        .map(|_| at())
                        .map(|(x, y)| Point::new(x as i32, y as i32))
                        .collect(),
                })
                .collect();
            let (signs, banners) = lay(
                wishes.into_iter(),
                &countries,
                (6.0, plain),
                (400, 300),
                HOW,
            );
            let names = signs
                .iter()
                .filter_map(|s| Some(beside(s, s.name?, 6, HOW)));
            let large = banners.iter().map(|b| {
                let most = b.lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
                let (w, h) = (most as f64 * 7.0 - 1.0, b.lines.len() as f64 * 12.0 - 1.0);
                let (x, y) = (f64::from(b.x), f64::from(b.y));
                [x - w, y - h, x + w, y + h]
            });
            let all: Vec<Rect> = names.chain(large).collect();
            for (i, a) in all.iter().enumerate() {
                assert!(all[..i].iter().all(|b| apart(a, b)));
                for s in &signs {
                    let own = [s.x - 9.9, s.y - 9.9, s.x + 9.9, s.y + 9.9];
                    assert!(apart(a, &own), "a name on a mark");
                }
            }
        }
    }

    #[test]
    fn what_is_outside_is_left_out() {
        let wishes = [(-1.0, 5.0), (5.0, 500.0)].map(|p| wish(0, Sort::Town, p));
        let (signs, _) = lay(wishes.into_iter(), &[], (10.0, plain), (300, 200), HOW);
        assert!(signs.is_empty());
    }
}
