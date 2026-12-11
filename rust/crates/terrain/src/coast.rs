//! A world shape set by hand: which sides of the map are open sea, how wide
//! that sea is, and islands out on it. The playground has no such controls;
//! without a [`Coast`] the terrain is exactly the playground's.
//!
//! The shape acts on the physical terrain only, before any region exists:
//! the contour field drops to the lowest floor along sea sides, then the
//! watershed floods that floor from those sides and leaves islands dry.
use pcore::rng::{child_seed, hash_str_from, value_noise, Rng};
use std::collections::VecDeque;

/// Sea sides in the order north, east, south, west.
pub type Sides = [bool; 4];

#[derive(Clone, Debug, PartialEq)]
pub struct Coast {
    /// The chance that a side is land: 0 is always a full island, 1 has no ocean.
    pub landlocked: f64,
    /// How far the sea reaches in from an east or west side, and from a north
    /// or south side, in tiles.
    pub margin: [f64; 2],
    /// Islands to raise out at sea, and the typical area of one in tiles.
    pub islands: usize,
    pub island_area: usize,
}

/// Tiles of sea between an island and other land, and between it and the map's edge.
const STRAIT: usize = 3;
const OFFING: usize = 2;
/// The most of the map's width or height one side's sea may take, so that a
/// mainland always stays between opposite seas.
const MOST: f64 = 0.3;
/// The smallest island, in tiles: still a region of its own.
const LEAST: f64 = 180.0;

impl Coast {
    pub fn from_settings(s: &pcore::settings::GenSettings) -> Option<Self> {
        if s.coast_from_seed {
            return None;
        }
        // A screen is 12 by 10 tiles; the sea is narrower where more land is wanted.
        let scale = 0.6 * (1.0 + (0.8 - s.land_coverage) * 2.0).clamp(0.0, 2.0);
        let size = f64::from(s.ocean_size) * s.sea_weight;
        Some(Self {
            landlocked: s.landlocked,
            margin: [size * 12.0 * scale, size * 10.0 * scale],
            islands: pcore::settings::nearest(s, pcore::settings::SettingKey::IslandDensity) as usize,
            island_area: s.island_size as usize * 120,
        })
    }

    /// The sides that open onto the sea, drawn from the world seed.
    pub fn sides(&self, seed: u32) -> Sides {
        let mut rng = Rng::new(child_seed(seed, "shape"));
        [(); 4].map(|_| rng.next() >= self.landlocked)
    }

    /// How deep into its sea band a point lies: below 1 is within the reach of
    /// the nearest sea side, `INFINITY` with no sea side.
    pub fn depth(&self, sides: Sides, w: f64, h: f64, x: f64, y: f64) -> f64 {
        let distances = [y, w - x, h - y, x];
        (0..4)
            .filter(|&k| sides[k])
            .map(|k| {
                let across = if k % 2 == 0 { h } else { w };
                let margin = self.margin[usize::from(k % 2 == 0)].min(across * MOST);
                if margin <= 0.0 {
                    f64::INFINITY
                } else {
                    distances[k].max(0.0) / margin
                }
            })
            .fold(f64::INFINITY, f64::min)
    }

    /// Sub-storey coastal relief. Below zero is submerged; small positive
    /// elevations are beach or island without an entire cliff storey.
    pub fn shore_heights(&self, seed: u32, w: usize, h: usize, floor: impl Fn(usize) -> bool) -> Vec<f32> {
        let sides = self.sides(seed);
        let mut heights: Vec<_> = (0..w * h).map(|i| {
            if !floor(i) { return 0.0; }
            let (x, y) = ((i % w) as f64, (i / w) as f64);
            let swing = 0.3 * (value_noise(seed ^ 0x2c1f, x / 9.0, y / 9.0) - 0.5);
            let shore = self.depth(sides, w as f64, h as f64, x + 0.5, y + 0.5);
            ((shore - (1.0 + swing)) * 0.375).clamp(-0.45, 0.0) as f32
        }).collect();
        if self.islands > 0 && heights.iter().any(|&z| z < 0.0) {
            self.raise_islands(seed, w, h, &mut heights);
        }
        heights
    }

    /// The sea reaches only submerged tiles connected to an open edge.
    pub fn flood(&self, seed: u32, w: usize, h: usize, bed: &[f32], water: &mut [u8], ocean: u8) -> Vec<usize> {
        let sides = self.sides(seed);
        let n = w * h;
        let mut queue: Vec<usize> = (0..n).filter(|&i| {
            let (x, y) = (i % w, i / w);
            bed[i] < 0.0 && ((sides[0] && y == 0) || (sides[1] && x + 1 == w)
                || (sides[2] && y + 1 == h) || (sides[3] && x == 0))
        }).collect();
        for &i in &queue { water[i] = ocean; }
        let mut cursor = 0;
        while cursor < queue.len() {
            for j in around(queue[cursor], w, n) {
                if water[j] == 0 && bed[j] < 0.0 {
                    water[j] = ocean;
                    queue.push(j);
                }
            }
            cursor += 1;
        }
        queue
    }

    /// Grow each island tile by tile from a point far enough from all other
    /// land, then raise its ground before the watershed runs.
    fn raise_islands(&self, seed: u32, w: usize, h: usize, heights: &mut [f32]) {
        let n = w * h;
        let mut rng = Rng::new(hash_str_from("islands", seed));
        // Which island each raised tile belongs to, and how far out at sea each was raised.
        let mut owner = vec![usize::MAX; n];
        let mut offshore = Vec::new();
        let radius = (self.island_area as f64 / std::f64::consts::PI).sqrt();
        let mut tries = 0;
        while offshore.len() < self.islands && tries < 3 * self.islands {
            tries += 1;
            // Sea distance to the nearest land, islands already raised included,
            // and to the nearest of those islands alone.
            let (far, _) = spread(w, h, |i| heights[i] >= 0.0, |_| 0);
            let (isle, nearest) = spread(w, h, |i| owner[i] != usize::MAX, |i| owner[i]);
            let offing = |i: usize| (i % w).min(w - 1 - i % w).min(i / w).min(h - 1 - i / w);
            let room = |i: usize| heights[i] < 0.0 && far[i] > STRAIT && offing(i) >= OFFING;
            // An island lies nearer the mainland than any other island, and so
            // does its nearest neighbour: each crossing is to the mainland, never
            // island to island.
            let apart = |i: usize| isle[i] == usize::MAX || isle[i] > far[i].max(offshore[nearest[i]]) + STRAIT;
            let fits = |i: usize, reach: f64| {
                room(i) && far[i] as f64 >= reach + STRAIT as f64 && offing(i) as f64 >= reach + OFFING as f64 && apart(i)
            };
            // Prefer a site with room for the whole island round it; on a narrow
            // or crowded sea, a smaller one that grows along the channel instead.
            let Some((scale, sites)) = [1.0, 0.8, 0.65, 0.5, 0.35, 0.2]
                .into_iter()
                .map(|k| (k, (0..n).filter(|&i| fits(i, radius * k)).collect::<Vec<_>>()))
                .find(|(_, sites)| !sites.is_empty())
            else {
                break;
            };
            let centre = sites[rng.int(sites.len())];
            let island = offshore.len();
            let area = (self.island_area as f64 * scale * scale).max(LEAST * 1.25) * (0.75 + 0.5 * rng.next());
            let area = area.round() as usize;
            let (cx, cy) = ((centre % w) as f64, (centre / w) as f64);
            let mut frontier = vec![centre];
            let mut taken = vec![false; n];
            taken[centre] = true;
            let mut footprint = Vec::with_capacity(area.min(n));
            while footprint.len() < area && !frontier.is_empty() {
                // The tile nearest the centre, give or take, keeps the island whole and rounded.
                let pick = (0..frontier.len())
                    .map(|k| {
                        let i = frontier[k];
                        let d = ((i % w) as f64 - cx).hypot((i / w) as f64 - cy);
                        (d + 2.5 * rng.next(), k)
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .unwrap()
                    .1;
                let i = frontier.swap_remove(pick);
                footprint.push(i);
                for j in around(i, w, n) {
                    if !taken[j] && room(j) {
                        taken[j] = true;
                        frontier.push(j);
                    }
                }
            }
            if footprint.len() < LEAST as usize {
                continue;
            }
            offshore.push(far[centre]);
            let reach = (radius * scale).max(1.0);
            for i in footprint {
                owner[i] = island;
                let distance = ((i % w) as f64 - cx).hypot((i / w) as f64 - cy);
                heights[i] = (0.03 + 0.32 * (1.0 - distance / reach).max(0.0)) as f32;
            }
        }
    }
}

/// Steps from each tile to the nearest `source` tile (`usize::MAX` with none),
/// and that tile's `label`.
fn spread(w: usize, h: usize, source: impl Fn(usize) -> bool, label: impl Fn(usize) -> usize) -> (Vec<usize>, Vec<usize>) {
    let n = w * h;
    let mut dist = vec![usize::MAX; n];
    let mut tag = vec![0; n];
    let mut queue: VecDeque<usize> = (0..n).filter(|&i| source(i)).collect();
    for &i in &queue {
        dist[i] = 0;
        tag[i] = label(i);
    }
    while let Some(i) = queue.pop_front() {
        for j in around(i, w, n) {
            if dist[j] == usize::MAX {
                dist[j] = dist[i] + 1;
                tag[j] = tag[i];
                queue.push_back(j);
            }
        }
    }
    (dist, tag)
}

fn around(i: usize, w: usize, n: usize) -> impl Iterator<Item = usize> {
    let (x, y) = (i % w, i / w);
    [
        (y > 0).then(|| i - w),
        (x + 1 < w).then_some(i + 1),
        (i + w < n).then_some(i + w),
        (x > 0).then(|| i - 1),
    ]
    .into_iter()
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geography::watershed::water::OCEAN;

    fn world(seed: &str, json: canon::serde_json::Value) -> (usize, usize, crate::geography::Geography) {
        let s = pcore::settings::normalize_settings(Some(&json));
        let (w, h) = s.tile_dimensions();
        let o = crate::Options::from_settings(&s);
        let hashed = pcore::rng::hash_str(seed);
        let scene = crate::contour::generate(hashed, w, h, &o);
        let sectors: Vec<_> = crate::geometry::compile(&scene).iter().map(|t| t.sectors).collect();
        (w, h, crate::geography::generate(hashed, &scene, &sectors, &o))
    }

    /// Dry landmasses (4-connected) of at least `least` tiles: (area, touches the map's edge).
    fn landmasses(w: usize, h: usize, water: &[u8], least: usize) -> Vec<(usize, bool)> {
        let mut seen = vec![false; w * h];
        let mut out = Vec::new();
        for start in 0..w * h {
            if water[start] != 0 || seen[start] {
                continue;
            }
            seen[start] = true;
            let (mut stack, mut area, mut edge) = (vec![start], 0, false);
            while let Some(i) = stack.pop() {
                area += 1;
                let (x, y) = (i % w, i / w);
                edge |= x == 0 || y == 0 || x + 1 == w || y + 1 == h;
                for j in around(i, w, w * h) {
                    if water[j] == 0 && !seen[j] {
                        seen[j] = true;
                        stack.push(j);
                    }
                }
            }
            if area >= least {
                out.push((area, edge));
            }
        }
        out
    }

    #[test]
    fn the_playground_shape_has_no_coast() {
        let s = pcore::settings::normalize_settings(None);
        assert!(s.coast_from_seed);
        assert_eq!(crate::Options::from_settings(&s).coast, None);
    }

    #[test]
    fn a_landlocked_world_has_no_ocean() {
        for seed in ["coast0", "coast1"] {
            let (_, _, g) = world(seed, canon::serde_json::json!({ "coastFromSeed": false, "landlocked": 1 }));
            assert!(!g.water.contains(&OCEAN), "{seed}: ocean in a landlocked world");
        }
    }

    #[test]
    fn a_full_island_is_ringed_by_sea_with_islands_offshore() {
        for seed in ["coast0", "coast1", "coast2"] {
            let json = canon::serde_json::json!({ "coastFromSeed": false, "landlocked": 0, "islands": 3 });
            let (w, h, g) = world(seed, json);
            let ring = (0..w).flat_map(|x| [w + x, (h - 2) * w + x]).chain((0..h).flat_map(|y| [y * w + 1, y * w + w - 2]));
            let dry = ring.filter(|&i| g.water[i] == 0).count();
            assert_eq!(dry, 0, "{seed}: land on the map's edge");
            let lands = landmasses(w, h, &g.water, 150);
            assert!(lands.iter().all(|&(_, edge)| !edge), "{seed}: a landmass touches the edge");
            assert!(lands.len() >= 3, "{seed}: {lands:?} — a mainland and islands");
            let sea = g.water.iter().filter(|&&k| k == OCEAN).count();
            assert!(sea * 3 > w * h, "{seed}: only {sea} ocean tiles");
        }
    }

    #[test]
    fn sea_weight_controls_manual_coast_reach() {
        let count = |weight| {
            let options = canon::serde_json::json!({
                "coastFromSeed": false, "landlocked": 0, "islands": 0, "seaWeight": weight
            });
            let (_, _, g) = world("tide", options);
            g.water.iter().filter(|&&kind| kind == OCEAN).count()
        };
        let narrow = count(0.5);
        assert!(narrow > 0 && narrow < count(1.0));
        assert_eq!(count(0.0), 0);
    }

    #[test]
    fn islands_keep_their_distance() {
        let coast = Coast { landlocked: 0.0, margin: [30.0, 30.0], islands: 4, island_area: 200 };
        let (w, h) = (120, 90);
        let mut water = vec![0u8; w * h];
        let bed = coast.shore_heights(7, w, h, |_| true);
        let ocean = coast.flood(7, w, h, &bed, &mut water, OCEAN);
        assert!(bed.iter().any(|&z| z > 0.25));
        assert!(ocean.iter().all(|&i| bed[i] < 0.0));
        let lands = landmasses(w, h, &water, 1);
        // the mainland in the middle and every island apart from it and from each other
        assert!(lands.len() >= 3, "{lands:?}");
        assert!(lands.iter().all(|&(area, edge)| !edge && area >= LEAST as usize), "{lands:?}");
        assert!(ocean.iter().all(|&i| water[i] == OCEAN));
        // label each landmass, then spread the labels over the sea: where two
        // labels meet, the strait between those landmasses is that wide
        let mut label = vec![usize::MAX; w * h];
        let mut next = 0;
        for start in 0..w * h {
            if water[start] != 0 || label[start] != usize::MAX {
                continue;
            }
            let mut stack = vec![start];
            label[start] = next;
            while let Some(i) = stack.pop() {
                for j in around(i, w, w * h) {
                    if water[j] == 0 && label[j] == usize::MAX {
                        label[j] = next;
                        stack.push(j);
                    }
                }
            }
            next += 1;
        }
        let (dist, tag) = spread(w, h, |i| water[i] == 0, |i| label[i]);
        for i in 0..w * h {
            for j in around(i, w, w * h) {
                if tag[i] != tag[j] {
                    assert!(dist[i] + dist[j] + 1 > STRAIT, "landmasses {} and {} within a strait", tag[i], tag[j]);
                }
            }
        }
    }
}
