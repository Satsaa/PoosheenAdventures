//! The mask of shadows from one picture to the next. Most of what throws shadows and most of what they fall on stands
//! still, so only the squares of it are drawn anew where something changed or came into view. It holds the world by its
//! pixels, each at its place modulo the size of the mask, so nothing in it moves when the view does.

use crate::quick::Map;
use crate::room::Rect;

/// Side of a square in pixels. Less than what is drawn around what is lit, or those at the edge would be drawn again and
/// again.
pub const SQUARE: i32 = 16;
/// So many squares that need it not are drawn anew as well where that makes one rectangle of two.
const SPARE: i32 = 3;
/// Of all layers.
pub const ALL: u8 = u8::MAX;
/// In place of a layer: the shadows of land, which are kept as well, in a picture of their own. See [`Held::land`].
pub const LAND: u8 = 1 << 7;
/// The highest layer of the mask leaves that one free.
const _: () = assert!(crate::throw::MOST_LAYERS < 7);

/// Left, top, right and bottom in pixels of the world, the latter two excluded.
pub type Span = [i32; 4];

pub fn meet(a: Span, b: Span) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// One number for several, another one for others.
pub fn key(parts: impl IntoIterator<Item = u64>) -> u64 {
    parts.into_iter().fold(1, |n: u64, v| {
        (n ^ v).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(23)
    })
}

/// Something that shows in the mask: a shadow, or what one may fall on.
#[derive(Clone, Copy, Debug)]
pub struct Item {
    /// The same for as long as it stays as it is.
    pub key: u64,
    pub span: Span,
    /// A bit for each layer.
    pub layers: u8,
    /// Whether it is no shadow, but what one may fall on. Where none does it changes nothing.
    pub below: bool,
}

#[derive(Default)]
pub struct Held {
    /// What all of it was made for.
    of: Option<u64>,
    /// Squares across and down.
    size: [i32; 2],
    /// Squares of the world that it holds, as a [`Span`] counts pixels.
    holds: Span,
    /// For each of its own squares a bit for each layer that has to be drawn anew.
    stale: Vec<u8>,
    /// By their keys.
    items: Vec<Item>,
    /// Whether the ground is as low everywhere as when their spans were made.
    level: bool,
    /// Where each shape of a shadow lies and the lowest ground there, by the key of that, for as long as that is so.
    shapes: Map<u64, Box<[(Span, i32)]>>,
    /// The way to the sun that its shadows were laid for.
    way: Option<[f32; 3]>,
    /// What the shadows of land are kept for, if they are.
    land: Option<u64>,
    /// What was lit when they were found.
    lit: Span,
    /// Where the picture itself changed since [`Held::boxes`] was asked, and what of it had been drawn then.
    news: Vec<Span>,
    drawn: Span,
}

/// Size of the mask for a picture: larger, as squares may lie half in it. Where the card's largest, `most`, leaves no room
/// for that, the squares at opposite edges share a place, which each fills in part and in every picture.
pub fn size((w, h): (u32, u32), most: u32) -> (u32, u32) {
    let whole = |v: u32| (v.next_multiple_of(SQUARE as u32) + SQUARE as u32).min(most);
    (whole(w), whole(h))
}

impl Held {
    /// Begins a picture. All that is held is lost where `of` is another one than before. `level` says that the ground is as
    /// low everywhere as in the last one.
    pub fn begin(&mut self, of: u64, (w, h): (u32, u32), level: bool) {
        let size = [w as i32 / SQUARE, h as i32 / SQUARE];
        if self.of != Some(of) || self.size != size {
            self.of = Some(of);
            self.size = size;
            self.holds = [0; 4];
            self.items.clear();
            self.shapes.clear();
            self.way = None;
            self.drawn = [0; 4];
            self.stale.clear();
            self.stale.resize((size[0] * size[1]) as usize, ALL);
        }
        if !level {
            self.level = false;
            self.shapes.clear();
        }
    }

    /// Forgets all, as the mask is another one now.
    pub fn forget(&mut self) {
        self.of = None;
    }

    /// The way to the sun for shadows of up to `most` steps. It goes on all the time, but the old one will do for as long
    /// as no shadow would end half a pixel elsewhere.
    pub fn way(&mut self, way: [f32; 3], most: f32) -> [f32; 3] {
        let flat = |[x, y, z]: [f32; 3]| [x, y].map(|v| v / z.max(0.01));
        let same = self.way.filter(|old| {
            let ([a, b], [c, d]) = (flat(*old), flat(way));
            (a - c).abs().max((b - d).abs()) * way[2].max(0.01) * most < 0.5
        });
        *self.way.insert(same.unwrap_or(way))
    }

    /// Where something of the last picture was, if that is still true.
    pub fn span(&self, key: u64) -> Option<Span> {
        let i = self.items.binary_search_by_key(&key, |i| i.key).ok()?;
        self.level.then(|| self.items[i].span)
    }

    /// Where the shapes of a shadow lie, reckoned only once by `make`.
    pub fn shapes(
        &mut self,
        key: u64,
        make: impl FnOnce() -> Box<[(Span, i32)]>,
    ) -> &[(Span, i32)] {
        self.shapes.entry(key).or_insert_with(make)
    }

    fn slot(&self, x: i32, y: i32) -> usize {
        let [w, h] = self.size;
        (y.rem_euclid(h) * w + x.rem_euclid(w)) as usize
    }

    /// Says that something changed there.
    pub fn stain(&mut self, span: Span, layers: u8) {
        if layers & LAND != 0 {
            self.news.push(span);
        }
        for i in self.under(span) {
            self.stale[i] |= layers;
        }
    }

    /// What the shadows of land are kept for in this picture, but for all that shows in what `land.wgsl` finds, or `None`
    /// if they are not. For something else than before all of them are lost.
    pub fn lies(&mut self, of: Option<u64>) {
        if self.land != of {
            self.land = of;
            for s in &mut self.stale {
                *s |= LAND;
            }
        }
    }

    /// The squares of the mask, line by line, in which pixels changed, or came into what is `lit`, that shadows of land may
    /// fall on, 255 for each, and takes them for done. Comes after [`Held::anew`]. Where only what throws them changed
    /// `soft.wgsl` finds out.
    pub fn land(&mut self, lit: Rect) -> Vec<u8> {
        let mut out = vec![0; self.stale.len()];
        if self.land.is_none() {
            return out;
        }
        let now = [lit.from.x, lit.from.y, lit.to.x, lit.to.y];
        let was = std::mem::replace(&mut self.lit, now);
        let [left, up, right, down] = self.holds;
        for (x, y) in (up..down).flat_map(|y| (left..right).map(move |x| (x, y))) {
            let i = self.slot(x, y);
            let [a, b, c, d] = [x, y, x + 1, y + 1].map(|v| v * SQUARE);
            let [a, b, c, d] = [a.max(now[0]), b.max(now[1]), c.min(now[2]), d.min(now[3])];
            // Where only a part of it was lit the rest is still to come.
            let known = a >= was[0] && b >= was[1] && c <= was[2] && d <= was[3];
            if a < c && b < d && (self.stale[i] & LAND != 0 || !known) {
                out[i] = u8::MAX;
            }
            self.stale[i] &= !LAND;
        }
        out
    }

    /// The squares of what is `drawn`, by their numbers in the world, in which the picture is another one than when this
    /// was asked before, or was not drawn whole. Comes after [`Held::anew`].
    pub fn boxes(&mut self, drawn: Rect) -> Vec<[i32; 2]> {
        let now = [drawn.from.x, drawn.from.y, drawn.to.x, drawn.to.y];
        let was = std::mem::replace(&mut self.drawn, now);
        let first = [now[0], now[1]].map(|v| v.div_euclid(SQUARE));
        let last = [now[2], now[3]].map(|v| -(-v).div_euclid(SQUARE));
        let wide = (last[0] - first[0]).max(0);
        let mut news = vec![false; (wide * (last[1] - first[1]).max(0)) as usize];
        for s in self.news.drain(..) {
            let from = |k: usize| s[k].div_euclid(SQUARE).max(first[k]);
            let to = |k: usize| (-(-s[k + 2]).div_euclid(SQUARE)).min(last[k]);
            for y in from(1)..to(1) {
                for x in from(0)..to(0) {
                    news[((y - first[1]) * wide + x - first[0]) as usize] = true;
                }
            }
        }
        let all = (first[1]..last[1]).flat_map(|y| (first[0]..last[0]).map(move |x| [x, y]));
        all.zip(news)
            .filter(|([x, y], new)| {
                let [a, b] = [x * SQUARE, y * SQUARE];
                *new || a.max(now[0]) < was[0]
                    || b.max(now[1]) < was[1]
                    || (a + SQUARE).min(now[2]) > was[2]
                    || (b + SQUARE).min(now[3]) > was[3]
            })
            .map(|b| b.0)
            .collect()
    }

    /// The slots of all squares that something touches.
    fn under(&self, span: Span) -> impl Iterator<Item = usize> + use<> {
        let [left, up, right, down] = self.holds;
        let from = |v: i32, least: i32| v.div_euclid(SQUARE).max(least);
        let to = |v: i32, most: i32| (-(-v).div_euclid(SQUARE)).min(most);
        let across = from(span[0], left)..to(span[2], right);
        let [w, h] = self.size;
        (from(span[1], up)..to(span[3], down)).flat_map(move |y| {
            let row = y.rem_euclid(h) * w;
            across
                .clone()
                .map(move |x| (row + x.rem_euclid(w)) as usize)
        })
    }

    /// What has to be drawn anew in each of so many layers, now that these items are all there is. No span goes over the
    /// edge of the mask, nor beyond what is drawn, and it is taken for done.
    pub fn anew(
        &mut self,
        mut items: Vec<Item>,
        room: (Rect, Rect),
        layers: usize,
    ) -> Vec<Vec<Span>> {
        items.sort_unstable_by_key(|i| i.key);
        let old = std::mem::take(&mut self.items);
        let mut changed: Vec<Item> = Vec::new();
        let (mut a, mut b) = (old.iter().peekable(), items.iter().peekable());
        loop {
            let other = match (a.peek(), b.peek()) {
                (Some(x), Some(y)) if x.key == y.key => {
                    a.next();
                    b.next();
                    continue;
                }
                (Some(x), Some(y)) if x.key < y.key => a.next(),
                (Some(_), None) => a.next(),
                _ => b.next(),
            };
            let Some(i) = other else { break };
            changed.push(*i);
        }
        // Which layers have a shadow in which square, now or before: what comes, goes or moves elsewhere changes none.
        let mut shaded = Vec::new();
        if changed.iter().any(|i| i.below) {
            shaded.resize(self.stale.len(), 0);
            for s in old.iter().chain(&items).filter(|s| !s.below) {
                for i in self.under(s.span) {
                    shaded[i] |= s.layers;
                }
            }
        }
        for c in changed {
            if c.below && c.layers & LAND != 0 {
                self.news.push(c.span);
            }
            for i in self.under(c.span) {
                // Whether land throws a shadow there is not known here.
                self.stale[i] |= c.layers & if c.below { shaded[i] | LAND } else { !LAND };
            }
        }
        self.items = items;
        self.level = true;
        // What moves leaves some behind with every step.
        if self.shapes.len() > 2 * self.items.len() + 64 {
            let items = &self.items;
            self.shapes
                .retain(|k, _| items.binary_search_by_key(k, |i| i.key).is_ok());
        }

        let (lit, drawn) = room;
        let had = self.holds;
        self.holds = [
            lit.from.x.div_euclid(SQUARE),
            lit.from.y.div_euclid(SQUARE),
            -(-lit.to.x).div_euclid(SQUARE),
            -(-lit.to.y).div_euclid(SQUARE),
        ];
        let [left, up, right, down] = self.holds;
        for (x, y) in (up..down).flat_map(|y| (left..right).map(move |x| (x, y))) {
            if !meet(had, [x, y, x + 1, y + 1]) {
                let i = self.slot(x, y);
                self.stale[i] = ALL;
            }
        }
        let edge = [drawn.from.x, drawn.from.y, drawn.to.x, drawn.to.y];
        let out = (0..layers)
            .map(|l| {
                let all = self.stained(1 << l).into_iter();
                all.map(|s| {
                    let [a, b, c, d] = s.map(|v| v * SQUARE);
                    let [e, f, g, h] = edge;
                    [a.max(e), b.max(f), c.min(g), d.min(h)]
                })
                .collect()
            })
            .collect();
        for (x, y) in (up..down).flat_map(|y| (left..right).map(move |x| (x, y))) {
            // Where only a part of it is drawn the rest is still to come.
            let [a, b, c, d] = [x, y, x + 1, y + 1].map(|v| v * SQUARE);
            if a >= edge[0] && b >= edge[1] && c <= edge[2] && d <= edge[3] {
                let i = self.slot(x, y);
                self.stale[i] &= LAND | ALL << layers;
            }
        }
        out
    }

    /// The squares of a layer that wait, in rectangles.
    fn stained(&self, layer: u8) -> Vec<Span> {
        let [left, up, right, down] = self.holds;
        let [w, h] = self.size;
        let stale = |x: i32, y: i32| self.stale[self.slot(x, y)] & layer != 0;
        let mut out: Vec<Span> = Vec::new();
        for y in up..down {
            let mut x = left;
            while x < right {
                let from = x;
                while x < right && stale(x, y) && (x == from || x.rem_euclid(w) != 0) {
                    x += 1;
                }
                if x == from {
                    x += 1;
                    continue;
                }
                let above = out
                    .iter_mut()
                    .find(|s| (s[0], s[2], s[3]) == (from, x, y) && y.rem_euclid(h) != 0);
                match above {
                    Some(s) => s[3] = y + 1,
                    None => out.push([from, y, x, y + 1]),
                }
            }
        }
        // Each is work for whoever records the picture, and a shadow that lies in several is laid in each.
        let area = |s: &Span| (s[2] - s[0]) * (s[3] - s[1]);
        let cell = |s: &Span| [s[0].div_euclid(w), s[1].div_euclid(h)];
        let mut i = 0;
        while i < out.len() {
            let a = out[i];
            let joined = (i + 1..out.len()).find_map(|k| {
                let b = out[k];
                let both = [
                    a[0].min(b[0]),
                    a[1].min(b[1]),
                    a[2].max(b[2]),
                    a[3].max(b[3]),
                ];
                (cell(&a) == cell(&b) && area(&both) <= area(&a) + area(&b) + SPARE)
                    .then_some((k, both))
            });
            match joined {
                Some((k, both)) => {
                    out[i] = both;
                    out.swap_remove(k);
                }
                None => i += 1,
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_::Point;

    const DRAWN: (u32, u32) = (320, 240);

    fn room(x: i32, y: i32) -> (Rect, Rect) {
        let rect = |more: i32| Rect {
            from: Point::new(x + 32 - more, y + 32 - more),
            to: Point::new(x + 320 - 32 + more, y + 240 - 32 + more),
        };
        (rect(0), rect(32))
    }

    fn item(name: u64, span: Span) -> Item {
        Item {
            key: key([name]),
            span,
            layers: ALL,
            below: false,
        }
    }

    fn pixels(all: &[Vec<Span>]) -> i32 {
        let one = |s: &Span| (s[2] - s[0]) * (s[3] - s[1]);
        all.iter().flatten().map(one).sum()
    }

    #[test]
    fn what_stands_still_is_not_drawn_again() {
        let mut held = Held::default();
        let mut next = |items: &[Item], at: (i32, i32)| {
            held.begin(1, size(DRAWN, 8192), true);
            held.anew(items.to_vec(), room(at.0, at.1), 2)
        };
        let [tree, folk] = [item(1, [80, 80, 100, 120]), item(2, [200, 100, 210, 110])];
        let all = pixels(&next(&[tree, folk], (0, 0)));
        assert!(all >= 2 * 256 * 176);
        // In any order.
        assert_eq!(pixels(&next(&[folk, tree], (0, 0))), 0);
        // One that moves is drawn where it was and where it is.
        let moved = item(3, [201, 100, 211, 110]);
        let some = next(&[tree, moved], (0, 0));
        assert_eq!(some[0], [[192, 96, 224, 112]]);
        assert_eq!(some[0], some[1]);
        // A view that moves shows a strip that is new, and most steps none.
        let steps: Vec<i32> = (1..=32)
            .map(|x| pixels(&next(&[tree, moved], (x, 0))))
            .collect();
        assert_eq!(steps.iter().filter(|s| **s > 0).count(), 2, "{steps:?}");
        assert!(steps.iter().all(|s| *s <= 2 * 16 * 192));
    }

    #[test]
    fn who_walks_where_no_shadow_lies_changes_none() {
        let mut held = Held::default();
        let mut next = |items: &[Item]| {
            held.begin(1, size(DRAWN, 8192), true);
            held.anew(items.to_vec(), room(0, 0), 2)
        };
        let shadow = Item {
            layers: 2,
            ..item(1, [80, 80, 100, 120])
        };
        let folk = |name, x| Item {
            below: true,
            ..item(name, [x, 100, x + 10, 110])
        };
        next(&[shadow, folk(2, 200)]);
        assert_eq!(pixels(&next(&[shadow, folk(3, 180)])), 0);
        let there = next(&[shadow, folk(4, 95)]);
        assert!(there[0].is_empty() && !there[1].is_empty(), "{there:?}");
        // And where one was.
        assert_eq!(next(&[shadow, folk(5, 200)]), there);
    }

    #[test]
    fn no_rectangle_goes_over_the_edge_of_the_mask() {
        let (w, h) = size(DRAWN, 8192);
        for (x, y) in [(0, 0), (-333, 77), (5000, -1234)] {
            let mut held = Held::default();
            held.begin(1, (w, h), true);
            let (lit, drawn) = room(x, y);
            let all = held.anew(Vec::new(), (lit, drawn), 1);
            let mut seen = vec![false; (w * h) as usize];
            for s in &all[0] {
                for (px, py) in (s[1]..s[3]).flat_map(|y| (s[0]..s[2]).map(move |x| (x, y))) {
                    let at = py.rem_euclid(h as i32) * w as i32 + px.rem_euclid(w as i32);
                    assert!(!std::mem::replace(&mut seen[at as usize], true));
                }
                let side =
                    |a: i32, b: i32, n: u32| a.div_euclid(n as i32) == (b - 1).div_euclid(n as i32);
                assert!(side(s[0], s[2], w) && side(s[1], s[3], h), "{s:?}");
            }
            for (px, py) in
                (lit.from.y..lit.to.y).flat_map(|y| (lit.from.x..lit.to.x).map(move |x| (x, y)))
            {
                let at = py.rem_euclid(h as i32) * w as i32 + px.rem_euclid(w as i32);
                assert!(seen[at as usize], "{px},{py} is missing");
            }
        }
    }

    /// Each place of the mask holds that pixel of the world which is asked of it.
    #[test]
    fn a_mask_no_larger_than_the_picture_holds_all_of_it() {
        let side = 320;
        let (w, h) = size((side, side), side);
        assert_eq!((w, h), (side, side));
        let side = side as i32;
        let mut held = Held::default();
        let mut mask = vec![None; (w * h) as usize];
        let place = |x: i32, y: i32| (y.rem_euclid(side) * side + x.rem_euclid(side)) as usize;
        for (x, y) in [(0, 0), (5, 3), (6, 3), (22, -9), (-7, -9), (-7, 16)] {
            let all = Rect {
                from: Point::new(x, y),
                to: Point::new(x + side, y + side),
            };
            held.begin(1, (w, h), true);
            for s in &held.anew(Vec::new(), (all, all), 1)[0] {
                for (px, py) in (s[1]..s[3]).flat_map(|y| (s[0]..s[2]).map(move |x| (x, y))) {
                    mask[place(px, py)] = Some((px, py));
                }
            }
            for (px, py) in (y..y + side).flat_map(|y| (x..x + side).map(move |x| (x, y))) {
                assert_eq!(mask[place(px, py)], Some((px, py)), "seen from {x},{y}");
            }
        }
    }

    #[test]
    fn shadows_of_land_are_kept_where_nothing_changes() {
        let mut held = Held::default();
        let (w, h) = size(DRAWN, 8192);
        let mut next = |of: Option<u64>, items: &[Item], at: i32| {
            held.begin(1, (w, h), true);
            held.lies(of);
            let (lit, drawn) = room(at, 0);
            held.anew(items.to_vec(), (lit, drawn), 1);
            held.land(lit)
        };
        let many = |marks: &[u8]| marks.iter().filter(|m| **m > 0).count();
        let is_in = |marks: &[u8], x: i32, y: i32| marks[(y * (w as i32 / 16) + x) as usize] > 0;
        let folk = |name, x| Item {
            below: true,
            ..item(name, [x, 100, x + 10, 110])
        };
        let all = many(&next(Some(1), &[folk(2, 200)], 0));
        assert_eq!(all, 256 * 176 / 256);
        assert_eq!(many(&next(Some(1), &[folk(2, 200)], 0)), 0);
        // Whoever walks, where they were and where they are, and no shadow of a thing.
        let some = next(Some(1), &[folk(3, 220), item(4, [90, 90, 99, 99])], 0);
        assert!(is_in(&some, 200 / 16, 6) && is_in(&some, 220 / 16, 6));
        assert_eq!(many(&some), 3);
        // A strip that comes into view.
        let there = [folk(3, 220), item(4, [90, 90, 99, 99])];
        let strip = many(&next(Some(1), &there, 8));
        assert_eq!(strip, 176 / 16);
        assert_eq!(many(&next(Some(1), &there, 16)), 176 / 16);
        assert_eq!(many(&next(Some(1), &there, 16)), 0);
        // For something else, and when they are asked for again.
        assert_eq!(many(&next(Some(2), &there, 16)), all);
        assert_eq!(many(&next(None, &there, 16)), 0);
        assert_eq!(many(&next(Some(2), &there, 16)), all);
        assert_eq!(many(&next(Some(2), &there, 16)), 0);
    }

    #[test]
    fn only_what_changed_of_the_picture_is_looked_at_anew() {
        let mut held = Held::default();
        let (w, h) = size(DRAWN, 8192);
        let mut next = |of: u64, items: &[Item], at: i32| {
            held.begin(of, (w, h), true);
            let (lit, drawn) = room(at, 0);
            held.anew(items.to_vec(), (lit, drawn), 1);
            let boxes = held.boxes(drawn);
            // Each has a place of its own.
            let (w, h) = (w as i32 / SQUARE, h as i32 / SQUARE);
            let mut places: Vec<_> = boxes
                .iter()
                .map(|b| (b[0].rem_euclid(w), b[1].rem_euclid(h)))
                .collect();
            places.sort_unstable();
            places.dedup();
            assert_eq!(places.len(), boxes.len());
            boxes
        };
        let folk = |name, x| Item {
            below: true,
            layers: LAND,
            ..item(name, [x, 100, x + 10, 110])
        };
        let there = [folk(3, 220), item(4, [90, 90, 99, 99])];
        let all = next(1, &[folk(2, 200)], 0).len();
        assert!(all > 100);
        assert_eq!(next(1, &[folk(2, 200)], 0).len(), 0);
        // Where it was and where it is, but not the shadow of a thing.
        assert_eq!(next(1, &there, 0), [[12, 6], [13, 6], [14, 6]]);
        // What was half in view and all that is new.
        let strip = next(1, &there, 24);
        assert!(!strip.is_empty() && strip.len() < all / 4);
        assert_eq!(next(1, &there, 24).len(), 0);
        assert!(next(2, &there, 24).len() >= all);
    }

    #[test]
    fn the_sun_moves_its_shadows_by_half_pixels() {
        let mut held = Held::default();
        let way = |i: i32| [1.0, i as f32 * 0.0001, 0.8];
        let first = held.way(way(0), 150.0);
        assert_eq!(first, way(0));
        let mut turns = 0;
        for i in 1..=1000 {
            let was = held.way;
            let now = held.way(way(i), 150.0);
            assert!((now[1] - way(i)[1]).abs() * 150.0 < 0.5);
            turns += usize::from(was != Some(now));
        }
        assert!((20..50).contains(&turns), "{turns}");
    }
}
