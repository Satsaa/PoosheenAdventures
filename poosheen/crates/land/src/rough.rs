//! The rough land: a coast fitted into the map and a height for every place, before any tile is cut.

use crate::{
    noise::{Field, Noise},
    par,
    settings::Settings,
};
use core_::Rng;

/// Tiles between samples. Fine enough for the smallest hill.
const PITCH: i32 = 2;

/// Sea within the land is a sea of its own from this many tiles on. Less is a puddle at which rivers
/// would end, and lakes are made elsewhere.
pub const POOL: i32 = 900;

pub struct Rough {
    /// Above 0 is land.
    pub shore: Field,
    /// Tiles to the sea, 0 in it.
    pub inland: Field,
    /// In tiers: ground at the sea is 0 to 1, hollows are below 0.
    pub height: Field,
    /// How rugged the wider country is, 0 to 1.
    pub rugged: Field,
}

struct Coast {
    s: Settings,
    warp: [Noise; 2],
    shelf: Noise,
    inlet: Noise,
    broken: [Noise; 2],
    mood: Noise,
    /// Shifts of the whole coast, by size: bays and headlands, coves and spits, nicks.
    shift: [[Noise; 2]; 3],
    turn: (f32, f32),
    /// Wavelength of the largest features, and how often they halve.
    wave: f32,
    octaves: u32,
    /// How much of the middle is safe from the falling edge.
    flat: f32,
}

impl Coast {
    fn new(rng: &Rng, s: &Settings) -> Self {
        let n = |name: &str| Noise::new(rng.fork(name));
        let span = s.w.min(s.h) as f32;
        let scale = (span / 360.0).max(1.0);
        // A bigger world gets more lands, not one land drawn bigger: the largest features grow slower
        // than the map.
        let wave = span / (1.15 * libm::powf(scale, 0.38));
        let turn = rng.fork("turn").range(0.0, core::f64::consts::TAU);
        Self {
            s: *s,
            warp: [n("warp x"), n("warp y")],
            shelf: n("shelf"),
            inlet: n("inlet"),
            broken: [n("ridges"), n("banks")],
            mood: n("mood"),
            shift: [
                [n("bays x"), n("bays y")],
                [n("coves x"), n("coves y")],
                [n("nicks x"), n("nicks y")],
            ],
            turn: (libm::cos(turn) as f32, libm::sin(turn) as f32),
            wave,
            octaves: (libm::log2f(wave / 14.0).ceil().max(2.0)) as u32,
            flat: 1.0 - 1.0 / libm::powf(scale, 0.7),
        }
    }

    /// How much this place wants to be land. Coordinates are tiles of an unfitted map, which may lie
    /// outside of it.
    fn at(&self, x: f32, y: f32) -> f32 {
        // Whatever the coast does at large, it is pushed about on the scales one walks along it. Some
        // stretches much, some hardly.
        let (px, py) = (x, y);
        let calm = self.mood.fbm(x / 120.0 + 71.0, y / 120.0, 1);
        let much = (1.3 - self.s.straightness) * (0.35 + 2.2 * (calm - 0.25).clamp(0.0, 0.6));
        let (mut x, mut y) = (x, y);
        for ([a, b], (wave, far)) in
            self.shift
                .iter()
                .zip([(66.0, 40.0), (27.0, 19.0), (12.0, 7.0)])
        {
            x += much * far * (a.fbm(px / wave, py / wave, 1) - 0.5);
            y += much * far * (b.fbm(px / wave, py / wave, 1) - 0.5);
        }
        let (w, h) = (self.s.w as f32, self.s.h as f32);
        let (ex, ey) = (2.0 * x / w - 1.0, 2.0 * y / h - 1.0);
        let r2 = ex * ex + ey * ey;
        // Toward the edge the land thins out. Large worlds stay open until late.
        let fall = 0.85 * (r2 * (1.0 - self.flat) + r2 * r2 * self.flat * 0.8);
        let rim = (r2 - 1.35).max(0.0) * 3.0;
        let (u, v) = (x / self.wave, y / self.wave);
        let (u, v) = (
            u * self.turn.0 + v * self.turn.1,
            v * self.turn.0 - u * self.turn.1,
        );
        let bend = |n: Noise| 1.5 * (n.fbm(u * 0.9, v * 0.9, 3) - 0.5);
        let (a, b) = (u + bend(self.warp[0]), v + bend(self.warp[1]));
        let mood = self.mood.fbm(x / 230.0 + 5.0, y / 230.0, 2);
        // Some coasts are smooth and some ragged: the fine octaves come and go.
        let broad = self.shelf.fbm(a, b, 2) - 0.5;
        let fine = self.shelf.fbm(
            a * 4.0 + 31.0,
            b * 4.0,
            self.octaves.saturating_sub(2).max(1),
        ) - 0.5;
        let ragged = ((mood - 0.35) * 4.0).clamp(0.25, 1.6);
        let mut land = 2.6 * broad + 0.75 * ragged * fine;
        // Winding arms of the sea, of a width that stays the same in worlds of any size.
        let c = self.inlet.fbm(x / 74.0 + a, y / 74.0 + b, 3);
        let arm = (1.0 - 9.0 * (c - 0.5).abs()).max(0.0);
        land -= 0.42 * arm * arm * ((mood - 0.42) * 6.0).clamp(0.0, 1.0);
        // A drowned range: ridges stay above the water as islands, saddles become straits.
        let drowned =
            (self.s.islandiness + 0.9 * ((mood - 0.62) * 5.0).clamp(0.0, 1.0) * self.flat).min(1.0);
        if drowned > 0.0 {
            let d = libm::powf(drowned, 0.75);
            let ridge = self.broken[0].fbm(x / 88.0 + 0.5 * a, y / 66.0 + 0.5 * b, 3) - 0.5;
            let bank = self.broken[1].fbm(x / 240.0, y / 240.0, 2) - 0.5;
            land = land * (1.0 - 0.75 * d) + d * (2.3 * ridge + 0.9 * bank);
        }
        land - fall - rim
    }
}

/// Distance to the nearest sample not in `inside`, in tiles, by two sweeps.
pub fn distance(like: &Field, inside: impl Fn(usize) -> bool) -> Vec<f32> {
    let (w, h, p) = (like.w, like.h, like.pitch as f32);
    let diag = p * core::f32::consts::SQRT_2;
    let mut d: Vec<f32> = (0..w * h)
        .map(|i| if inside(i) { 1e9 } else { 0.0 })
        .collect();
    for back in [false, true] {
        for j in 0..h {
            for i in 0..w {
                let k = if back {
                    w * h - 1 - (j * w + i)
                } else {
                    j * w + i
                };
                if d[k] == 0.0 {
                    continue;
                }
                let at = |n: usize| if back { d[k + n] } else { d[k - n] };
                let mut best = d[k];
                if i > 0 {
                    best = best.min(at(1) + p);
                }
                if j > 0 {
                    best = best.min(at(w) + p);
                    if i > 0 {
                        best = best.min(at(w + 1) + diag);
                    }
                    if i + 1 < w {
                        best = best.min(at(w - 1) + diag);
                    }
                }
                d[k] = best;
            }
        }
    }
    d
}

/// The coast, moved and sized so that all land keeps a margin of a twentieth to every side.
fn fitted(rng: &Rng, s: &Settings) -> Field {
    let coast = Coast::new(rng, s);
    let (w, h) = (s.w as f32, s.h as f32);
    // Look at a wider sheet than the map, coarsely.
    let n = 256usize.min(s.w.max(s.h) as usize);
    const WIDE: f32 = 1.7;
    let place =
        |i: usize, size: f32| ((i as f32 + 0.5) / n as f32 - 0.5) * WIDE * size + 0.5 * size;
    let mut sheet = vec![0f32; n * n];
    par::chunks(&mut sheet, n, |j, row| {
        for (i, v) in row.iter_mut().enumerate() {
            *v = coast.at(place(i, w), place(j, h));
        }
    });
    // The sea rises until the wanted share of a map is land, so there is always some.
    let mut draw = rng.fork("share");
    let share = draw.range(0.36, 0.56) as f32 * (1.0 - 0.3 * s.islandiness);
    let mut sorted = sheet.clone();
    sorted.sort_unstable_by(f32::total_cmp);
    let above = ((share / (WIDE * WIDE)) * (n * n) as f32) as usize;
    let sea = sorted[(n * n - 1).saturating_sub(above)];
    let (mut left, mut right, mut top, mut low) = (n, 0, n, 0);
    for (k, v) in sheet.iter().enumerate() {
        if *v > sea {
            (left, right) = (left.min(k % n), right.max(k % n));
            (top, low) = (top.min(k / n), low.max(k / n));
        }
    }
    let ends = |a: usize, b: usize, size: f32| {
        let cell = WIDE * size / n as f32;
        (place(a, size) - 0.5 * cell, place(b, size) + 0.5 * cell)
    };
    let ((x0, x1), (y0, y1)) = (ends(left, right, w), ends(top, low, h));
    let scale = ((x1 - x0) / (0.9 * w)).max((y1 - y0) / (0.9 * h));
    let (cx, cy) = (0.5 * (x0 + x1), 0.5 * (y0 + y1));
    // The room left over goes to one side as often as the other.
    let slack =
        |size: f32, a: f32, b: f32, t: f64| (0.9 * size - (b - a) / scale) * (t as f32 - 0.5);
    let sx = slack(w, x0, x1, draw.range(0.2, 0.8));
    let sy = slack(h, y0, y1, draw.range(0.2, 0.8));
    let (mx, my) = (0.05 * w, 0.05 * h);
    Field::new(s.w, s.h, PITCH, |_, x, y| {
        let v = coast.at(
            cx + (x - 0.5 * w - sx) * scale,
            cy + (y - 0.5 * h - sy) * scale,
        ) - sea;
        // Rocks too small for the coarse look may lie outside. They sink.
        let out = (mx - x).max(x - (w - mx)).max(my - y).max(y - (h - my));
        if out > 0.0 { v.min(-0.01 * out) } else { v }
    })
}

/// Lifts what sea lies within the land in puddles.
fn no_pools(shore: &mut Field) {
    let (w, h) = (shore.w, shore.h);
    let most = (POOL / (PITCH * PITCH)) as usize;
    let mut seen: Vec<bool> = shore.data.iter().map(|v| *v > 0.0).collect();
    let mut pool = Vec::new();
    for k in 0..w * h {
        if seen[k] {
            continue;
        }
        seen[k] = true;
        pool.clear();
        pool.push(k);
        let mut done = 0;
        while done < pool.len() {
            let k = pool[done];
            done += 1;
            let (x, y) = (k % w, k / w);
            let beside = [
                (x > 0).then(|| k - 1),
                (x + 1 < w).then(|| k + 1),
                (y > 0).then(|| k - w),
                (y + 1 < h).then(|| k + w),
            ];
            for n in beside.into_iter().flatten() {
                if !seen[n] {
                    seen[n] = true;
                    pool.push(n);
                }
            }
        }
        if pool.len() < most {
            for k in &pool {
                shore.data[*k] = 0.01;
            }
        }
    }
}

pub fn make(rng: &Rng, s: &Settings) -> Rough {
    let mut shore = fitted(&rng.fork("coast"), s);
    no_pools(&mut shore);
    let far = distance(&shore, |i| shore.data[i] > 0.0);
    let inland = shore.like(|i, _, _| far[i]);

    let n = |name: &str| Noise::new(rng.fork(name));
    let (bend, fold, mass, spur, uplift, rock, wide, plain) = (
        n("bend"),
        n("fold"),
        n("mass"),
        n("spur"),
        n("uplift"),
        n("rock"),
        n("rugged"),
        n("plain"),
    );
    let angle = rng.fork("belt").range(0.0, core::f64::consts::PI);
    let (co, si) = (libm::cos(angle) as f32, libm::sin(angle) as f32);
    let span = s.w.min(s.h) as f32;
    let wave = (0.55 * span).clamp(45.0, 190.0);
    let many = 1.0 - (360.0 / span).min(1.0);
    // Wide lands have mountain countries and plains, not hills evenly everywhere.
    let ranges = n("ranges");
    let broad = 1.0 - (583.0 / span).min(1.0);
    let rugged = shore.like(|_, x, y| {
        let v = wide.fbm(x / 520.0, y / 520.0, 2);
        let range = ranges.fbm(x / (0.27 * span), y / (0.27 * span), 2) - 0.5;
        (0.5 + (v - 0.5) * (1.2 + 1.8 * many) + 2.0 * broad * range).clamp(0.0, 1.0)
    });
    // Belts of upland with a crest, spurs that branch off and a low side.
    let mut height = shore.like(|i, x, y| {
        let d = inland.data[i];
        if d == 0.0 {
            return 0.2;
        }
        let (along, across) = ((x * co + y * si) / wave, (y * co - x * si) / wave);
        let b = bend.fbm(along * 0.68, across * 0.43, 3) - 0.5;
        let f = fold.fbm(along * 0.4, across * 0.4, 3) - 0.5;
        let belt = across * 0.73 + b * 2.2 + 0.16 + 5.0 * many * f;
        let half = belt - 2.0 * (belt * 0.5).floor();
        let crest = 1.0 - libm::sinf(core::f32::consts::PI * half).abs();
        let m = mass.fbm(along * 0.88, across * 0.91, 3);
        let sp = spur.fbm(along * 2.7 + b, across * 2.1, 3);
        let up = uplift.fbm(along * 0.7, across * 0.7, 3);
        let r = rugged.data[i];
        // In rocky stretches the heights go on to the water and end in a cliff.
        let taper = (d / (0.32 * wave).min(32.0)).min(1.0);
        let bare = ((rock.fbm(x / 49.0, y / 49.0, 3) - 0.545) * 6.0).clamp(0.0, 1.0);
        let reach = taper + (1.0 - taper) * bare * bare;
        let level = plain.fbm(x / 160.0, y / 160.0, 2);
        let rise = 0.15
            + 2.6 * m * m
            + libm::powf(crest, 1.25) * (1.1 + 2.9 * sp)
            + 0.8 * (sp - 0.5)
            + 13.0 * libm::powf(up, 2.5) * libm::powf(crest, 1.6);
        0.05 + 0.16 * sp + reach * rise * (0.35 + 1.3 * r) * (0.6 + 0.8 * level)
    });
    features(rng, s, angle, &inland, &mut height);
    Rough {
        shore,
        inland,
        height,
        rugged,
    }
}

/// Knolls, short ridges and hollows, so many per area.
fn features(rng: &Rng, s: &Settings, belt: f64, inland: &Field, height: &mut Field) {
    let rng = rng.fork("features");
    let count = rng.nth(0).poisson(f64::from(s.w) * f64::from(s.h) / 1300.0);
    for n in 0..count {
        let mut r = rng.nth(n as u64 + 1);
        let kind = r.unit();
        let low = kind < 0.2;
        // Of a few places take the one that suits best: hills on high ground, hollows in low.
        let mut best = None;
        for _ in 0..3 {
            let (x, y) = (
                r.range(0.0, f64::from(s.w)) as f32,
                r.range(0.0, f64::from(s.h)) as f32,
            );
            if inland.at(x, y) < 4.0 {
                continue;
            }
            let z = height.at(x, y);
            let z = if low { -z } else { z };
            if best.is_none_or(|(b, _, _)| z > b) {
                best = Some((z, x, y));
            }
        }
        let (length, breadth) = (r.range(8.0, 25.0) as f32, r.range(4.0, 10.0) as f32);
        let turn = belt + (r.unit() - 0.5) * 1.8;
        let (co, si) = (libm::cos(turn) as f32, libm::sin(turn) as f32);
        let odd = r.unit() as f32;
        let amount = (0.5 + r.unit() as f32) * if low { -1.1 } else { 1.0 + 1.5 * odd * odd };
        let Some((_, x, y)) = best else { continue };
        let p = height.pitch as f32;
        let reach = 1.3 * length;
        let range = |c: f32, n: usize| {
            ((c - reach) / p).max(0.0) as usize..=(((c + reach) / p) as usize + 1).min(n - 1)
        };
        for j in range(y, height.h) {
            for i in range(x, height.w) {
                let k = j * height.w + i;
                let d = inland.data[k];
                let (dx, dy) = (i as f32 * p - x, j as f32 * p - y);
                let u = (dx * co + dy * si) / length;
                let v = (dy * co - dx * si) / breadth + 0.4 * libm::sinf(3.0 * u);
                let f = (1.0 - u * u - v * v).max(0.0);
                if f > 0.0 && d > 0.0 {
                    // Hollows keep off the shore, or the sea would stand in them.
                    let keep = if low {
                        ((d - 5.0) / 6.0).clamp(0.0, 1.0)
                    } else {
                        (d / 5.0).min(1.0)
                    };
                    height.data[k] += amount * f * f * keep;
                }
            }
        }
    }
}
