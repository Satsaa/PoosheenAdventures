//! Flights of steps cut into the cliff rock. A flight is a straight, axis-aligned
//! rectangle of tiles that climbs one way (north, east, south or west); each of its
//! tiles is stepped whole, in the cliff's own rock, with a parapet along both long
//! sides and a marked first and last step.
use super::{info, is_water, Layer, Recipe};
use std::collections::HashMap;

// The order doubles as the compact on-disk direction code.
pub(super) const DIRECTIONS: [(i32, i32); 8] = [
    (0, -1),
    (1, -1),
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
];

/// The flight's edge on the left of the way up runs along this tile: a parapet stands there.
pub const RAIL_LEFT: u8 = 1;
/// The flight's edge on the right of the way up runs along this tile.
pub const RAIL_RIGHT: u8 = 2;
/// The flight's last step up is on this tile.
pub const TOP: u8 = 4;
/// The flight's first step is on this tile.
pub const BOTTOM: u8 = 8;
/// A landing, where a way turns from one flight into the next: paved level, with a parapet
/// along each side (the four bits above, then north, east, south and west) that no step meets.
pub const LANDING: u8 = 16;

/// The parapet's width and the end steps' lip, in design pixels of a 16 px tile.
const RAIL: f64 = 2.5;
const LIP: f64 = 1.5;

impl Layer {
    /// Fit one cardinal way up to each connected staircase from the faces it is cut
    /// through (old saves only marked the footprint), and lay it with [`Layer::set_flights`].
    pub fn apply_stairs(&mut self, stairs: &[bool]) {
        let flights = self.fit_flights(stairs);
        self.set_flights(&flights, &vec![false; flights.len()]);
    }

    /// Whether tile `i` is a landing between two flights ([`LANDING`]).
    pub fn is_landing(&self, i: usize) -> bool {
        self.recipe(self.tile_id(i)).flight_edges & LANDING != 0
    }

    /// [`Layer::apply_stairs`]'s ways up, without laying them.
    pub fn fit_flights(&self, stairs: &[bool]) -> Vec<Option<(i32, i32)>> {
        assert_eq!(stairs.len(), self.ids.len());
        let mut flights = vec![None; stairs.len()];
        super::landscape::each_component(
            self.w,
            stairs.len(),
            |i| stairs[i] && !is_water(self.material(i)),
            |cells| {
                // Sum the faces' ways up (a wall sector's normal points uphill) over the whole
                // crossing; the larger axis wins. A crossing that goes up one face and down the
                // next (over a ridge, through a dip) is a flight per face instead: each tile
                // climbs its own face's way, and a tile with no face of its own the way of the
                // nearest tile that has one.
                let sum = |cells: &mut dyn Iterator<Item = usize>| {
                    let (mut sx, mut sy) = (0i64, 0i64);
                    for i in cells {
                        for face in self.recipe(self.tile_id(i)).tile.sectors.iter().filter(|s| s.wall) {
                            let (nx, ny) = face.facing();
                            sx += i64::from(nx);
                            sy += i64::from(ny);
                        }
                    }
                    if sx == 0 && sy == 0 {
                        None
                    } else if sx.abs() > sy.abs() {
                        Some((sx.signum() as i32, 0))
                    } else {
                        Some((0, sy.signum() as i32))
                    }
                };
                let own: Vec<Option<(i32, i32)>> = cells.iter().map(|&i| sum(&mut std::iter::once(i))).collect();
                let turns = own.iter().flatten().any(|&(x, y)| own.contains(&Some((-x, -y))));
                if !turns {
                    let up = sum(&mut cells.iter().copied());
                    for &i in cells {
                        flights[i] = up;
                    }
                    return;
                }
                let at: std::collections::HashMap<usize, usize> = cells.iter().enumerate().map(|(k, &i)| (i, k)).collect(); // (only asked)
                let mut up = own.clone();
                let mut queue: std::collections::VecDeque<usize> = (0..cells.len()).filter(|&k| up[k].is_some()).collect();
                while let Some(k) = queue.pop_front() {
                    let i = cells[k];
                    let (x, w) = (i % self.w, self.w);
                    let near = [(x > 0).then(|| i - 1), (x + 1 < w).then_some(i + 1), i.checked_sub(w), Some(i + w)];
                    for j in near.into_iter().flatten() {
                        if let Some(&m) = at.get(&j) {
                            if up[m].is_none() {
                                up[m] = up[k];
                                queue.push_back(m);
                            }
                        }
                    }
                }
                for (k, &i) in cells.iter().enumerate() {
                    flights[i] = up[k];
                }
            },
        );
        flights
    }

    /// Lay flights of steps: per tile, the way its flight climbs (north, east, south or
    /// west), or `None`. Tiles of one flight are the 4-connected tiles climbing the same way;
    /// each learns which of its sides are the flight's edges, for its parapets and end steps.
    /// `landings`: the tiles of `flights` that are landings where a way turns (their way up is
    /// the flight's they are reached from). Two flights never meet in an L or head-on: a step
    /// with a step climbing another way beside or before it is a landing too.
    pub fn set_flights(&mut self, flights: &[Option<(i32, i32)>], landings: &[bool]) {
        assert_eq!(flights.len(), self.ids.len());
        assert_eq!(landings.len(), self.ids.len());
        let (w, h) = (self.w as i64, self.h as i64);
        let inside = |x: i64, y: i64| x >= 0 && y >= 0 && x < w && y < h;
        let mut landings = landings.to_vec();
        for i in 0..flights.len() {
            let Some((ux, uy)) = flights[i].filter(|_| !landings[i]) else { continue };
            let (x, y) = (i as i64 % w, i as i64 / w);
            landings[i] = [(0, -1), (1, 0), (0, 1), (-1, 0)].into_iter().any(|(dx, dy)| {
                let j = ((y + dy) * w + x + dx) as usize;
                inside(x + dx, y + dy) && !landings[j] && flights[j].is_some_and(|v| v != (ux, uy))
            });
        }
        let landings = &landings[..];
        let same = |x: i64, y: i64, up: (i32, i32)| {
            inside(x, y) && flights[(y * w + x) as usize] == Some(up) && !landings[(y * w + x) as usize]
        };
        let mut changed = HashMap::new();
        for (i, &flight) in flights.iter().enumerate() {
            let landing = flight.is_some() && landings[i];
            let edges = if landing {
                // (a parapet along each side no step or landing meets)
                let (x, y) = (i as i64 % w, i as i64 / w);
                [(0, -1), (1, 0), (0, 1), (-1, 0)].into_iter().enumerate().fold(LANDING, |e, (k, (dx, dy))| {
                    let open = inside(x + dx, y + dy) && flights[((y + dy) * w + x + dx) as usize].is_some();
                    if open { e } else { e | 1 << k }
                })
            } else {
                flight.map_or(0, |(ux, uy)| {
                assert!((ux == 0) != (uy == 0), "a flight climbs north, east, south or west");
                let (x, y) = (i as i64 % w, i as i64 / w);
                let (ux, uy) = (i64::from(ux), i64::from(uy));
                // (left of the way up: the way up turned a quarter anticlockwise on the map)
                let (lx, ly) = (uy, -ux);
                let up = flight.unwrap();
                let mut e = 0;
                if !same(x + lx, y + ly, up) {
                    e |= RAIL_LEFT;
                }
                if !same(x - lx, y - ly, up) {
                    e |= RAIL_RIGHT;
                }
                if !same(x + ux, y + uy, up) {
                    e |= TOP;
                }
                if !same(x - ux, y - uy, up) {
                    e |= BOTTOM;
                }
                e
            })
            };
            let id = self.ids[i];
            let recipe = &self.recipes[id as usize];
            if recipe.stairs == flight && recipe.flight_edges == edges {
                continue;
            }
            self.ids[i] = *changed.entry((id, flight, edges)).or_insert_with(|| {
                let mut recipe = self.recipes[id as usize].clone();
                recipe.stairs = flight;
                recipe.flight_edges = edges;
                self.recipes.push(recipe);
                (self.recipes.len() - 1) as u32
            });
        }
        if !changed.is_empty() {
            self.overview.clear();
        }
    }
}

pub(super) fn paint(recipe: &Recipe, size: usize, pixels: &mut [u8], samples: Option<&[u8]>) {
    // (the rock the flight is cut into, for its tones)
    let (mut sum, mut count) = ([0u64; 3], 0u64);
    for i in 0..size * size {
        if samples.is_none_or(|s| s[2 * i + 1] >> 5 == info::GROUND) {
            for (k, total) in sum.iter_mut().enumerate() {
                *total += u64::from(pixels[4 * i + k]);
            }
            count += 1;
        }
    }
    let rock = sum.map(|t| (t / count.max(1)) as u8);
    let material = &content::stairs::cut_rock(rock);
    let (nx, ny) = recipe.stairs.expect("a baked flight has an uphill direction");
    let (nx, ny) = (f64::from(nx), f64::from(ny));
    let edges = recipe.flight_edges;
    let landing = edges & LANDING != 0;
    for y in 0..size {
        for x in 0..size {
            let i = y * size + x;
            if samples.is_some_and(|s| s[2 * i + 1] >> 5 != info::GROUND) {
                continue;
            }
            let (u, v) = ((x as f64 + 0.5) / size as f64, (y as f64 + 0.5) / size as f64);
            // The whole tile is stepped, so the flight is a rectangle whatever way the
            // rock it is cut into runs. Whole tiles span four complete courses, so the
            // phase agrees at every seam.
            let up = (nx * u + ny * v) * 16.;
            let across = (ny * u - nx * v) * 16.;
            // Design pixels to the tile's left, right, upper and lower sides (seen climbing).
            let along = |a: f64, s: f64| if s > 0. { (1. - a) * 16. } else { a * 16. };
            let (to_left, to_right) = if nx == 0. {
                (along(u, ny), along(u, -ny))
            } else {
                (along(v, -nx), along(v, nx))
            };
            let (to_top, to_bottom) = if nx == 0. {
                (along(v, ny), along(v, -ny))
            } else {
                (along(u, nx), along(u, -nx))
            };
            let grain = (f64::from(pixels[4 * i] % 9) - 4.) * 0.7;
            let rail = [(RAIL_LEFT, to_left), (RAIL_RIGHT, to_right)]
                .into_iter()
                .find(|&(bit, d)| edges & bit != 0 && d < RAIL)
                .map(|(_, d)| d);
            // (a landing: paved level, a parapet along each side no step meets)
            let (to_n, to_e, to_s, to_w) = (v * 16., (1. - u) * 16., (1. - v) * 16., u * 16.);
            let landing_rail = [(1, to_n), (2, to_e), (4, to_s), (8, to_w)].into_iter().filter(|&(bit, d)| edges & bit != 0 && d < RAIL).map(|(_, d)| d).reduce(f64::min);
            let rgb = if landing {
                match landing_rail {
                    Some(d) => material.parapet(d / RAIL, (u + v) * 16., grain),
                    None => material.paving(u * 16., v * 16., grain),
                }
            } else if let Some(d) = rail {
                material.parapet(d / RAIL, up, grain)
            } else if edges & TOP != 0 && to_top < LIP {
                material.nosing(to_top / LIP, across, grain)
            } else if edges & BOTTOM != 0 && to_bottom < LIP {
                material.footing(to_bottom / LIP, across, grain)
            } else {
                material.texel(across, up, grain)
            };
            pixels[4 * i..4 * i + 3].copy_from_slice(&rgb);
        }
    }
}
