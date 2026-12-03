//! Connected same-level terrain. Four triangles from a tile's centre to its sides describe
//! full tiles and either 45-degree half. Adjacent receivers read the same source triangles.
use bake::ground::GROUND_VARIANTS;
use content::{tile, T};
use std::cmp::Ordering;

const DIR: [(i64, i64); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

const NEAR_PATH: u32 = 0x739c0; // central 3x3 of a 5x5 bit field

pub fn phase(x: i64, y: i64, seed: f64, count: usize) -> usize {
    if count < GROUND_VARIANTS {
        let n = if count >= 4 { 2 } else { 1 };
        let seed = seed.floor() as i64;
        return ((x + seed).rem_euclid(n) + n * (y + seed.div_euclid(n)).rem_euclid(n)) as usize;
    }
    let seed = seed.floor() as i64 as u32;
    let vertex = |x: i64, y: i64| {
        let mut h = seed ^ (x as u32).wrapping_mul(0x85ebca6b) ^ (y as u32).wrapping_mul(0x27d4eb2d);
        h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
        h = (h ^ (h >> 15)).wrapping_mul(0x846ca68b);
        (h >> 31) as usize
    };
    vertex(x, y) | (vertex(x + 1, y) << 1) | (vertex(x, y + 1) << 2) | (vertex(x + 1, y + 1) << 3)
}

fn priority(a: u8, b: u8) -> Ordering {
    tile(a).prio.total_cmp(&tile(b).prio).then(a.cmp(&b))
}

pub struct FlatField {
    x0: i64,
    y0: i64,
    w: usize,
    h: usize,
    wedges: Vec<[u8; 4]>,
    paths: Vec<u32>,
}

impl FlatField {
    pub fn new(x0: i64, y0: i64, x1: i64, y1: i64, ground: impl Fn(i64, i64) -> u8, lift: impl Fn(i64, i64) -> f64) -> Self {
        // Include one tile outside the draw rect so drawing in chunks gives the same connections.
        let (x0, y0) = (x0 - 1, y0 - 1);
        let (w, h) = ((x1 + 1 - x0).max(0) as usize, (y1 + 1 - y0).max(0) as usize);
        let mut wedges = Vec::with_capacity(w * h);
        let mut paths = Vec::with_capacity(w * h);
        let substrate = |x, y| {
            let g = ground(x, y);
            if g == T::RAMP_PATH { return T::RAMP; }
            if g == T::PATH {
                for (dx, dy) in DIR.into_iter().chain([(-1, -1), (1, -1), (1, 1), (-1, 1)]) {
                    let a = ground(x + dx, y + dy);
                    if a != T::PATH && tile(a).is == content::TileIs::Floor && tile(a).prio >= 0.0 && lift(x + dx, y + dy) == lift(x, y) {
                        return a;
                    }
                }
            }
            g
        };
        let pitch = w + 4;
        let mut routes = vec![false; pitch * (h + 4)];
        for y in -2..h as i64 + 2 {
            for x in -2..w as i64 + 2 {
                let (px, py) = (x0 + x, y0 + y);
                let g = ground(px, py);
                let entry = (tile(g).bridge || (tile(g).built && tile(g).is == content::TileIs::Floor))
                    && DIR
                        .iter()
                        .any(|&(dx, dy)| ground(px + dx, py + dy) == T::PATH && lift(px + dx, py + dy) == lift(px, py));
                routes[(y + 2) as usize * pitch + (x + 2) as usize] = matches!(g, T::PATH | T::RAMP_PATH) || entry;
            }
        }
        for y in y0..y0 + h as i64 {
            for x in x0..x0 + w as i64 {
                let g = substrate(x, y);
                let mut path = 0;
                if tile(g).is == content::TileIs::Floor && tile(g).prio >= 0.0 {
                    let center = (y - y0 + 2) * pitch as i64 + x - x0 + 2;
                    let level = lift(x, y);
                    for dy in -2..=2 {
                        for dx in -2..=2 {
                            if !routes[(center + dy * pitch as i64 + dx) as usize] {
                                continue;
                            }
                            let at_grade = lift(x + dx, y + dy) == level;
                            let across_opening = if at_grade {
                                false
                            } else if dx.abs().max(dy.abs()) <= 1 {
                                content::is_opening(ground(x, y)) || ground(x + dx, y + dy) == T::RAMP_PATH
                            } else {
                                // A distant bit may cross a height boundary only
                                // via a real road in this two-step neighbourhood.
                                let (mx, my) = (dx / 2, dy / 2);
                                let mid = ground(x + mx, y + my);
                                matches!(mid, T::PATH | T::RAMP_PATH)
                                    && (lift(x + mx, y + my) == level || content::is_opening(ground(x, y)) || mid == T::RAMP_PATH)
                                    && (lift(x + mx, y + my) == lift(x + dx, y + dy)
                                        || mid == T::RAMP_PATH
                                        || ground(x + dx, y + dy) == T::RAMP_PATH)
                            };
                            if at_grade || across_opening {
                                path |= 1 << ((dy + 2) * 5 + dx + 2);
                            }
                        }
                    }
                }
                paths.push(path);
                let mut sides = [g; 4];
                if tile(g).prio >= 0.0 && !tile(g).liquid {
                    let level = lift(x, y);
                    let neighbors = DIR.map(|(dx, dy)| if lift(x + dx, y + dy) == level { substrate(x + dx, y + dy) } else { T::VOID });
                    for dir in 0..4 {
                        let other = neighbors[dir];
                        let next = (dir + 1) % 4;
                        if other != T::VOID
                            && other != g
                            && other == neighbors[next]
                            && other != neighbors[(dir + 2) % 4]
                            && other != neighbors[(dir + 3) % 4]
                            && (tile(other).liquid || tile(other).prio > tile(g).prio)
                        {
                            sides[dir] = other;
                            sides[next] = other;
                        }
                    }
                }
                wedges.push(sides);
            }
        }
        Self { x0, y0, w, h, wedges, paths }
    }

    fn at(&self, x: i64, y: i64) -> [u8; 4] {
        let (x, y) = ((x - self.x0) as usize, (y - self.y0) as usize);
        if x >= self.w || y >= self.h {
            return [T::VOID; 4];
        }
        self.wedges[y * self.w + x]
    }

    pub fn base(&self, x: i64, y: i64) -> u8 {
        *self.at(x, y).iter().min_by(|&&a, &&b| priority(a, b)).unwrap()
    }

    pub fn substrates(&self, x: i64, y: i64) -> impl Iterator<Item = (u8, u32)> {
        let sides = self.at(x, y);
        sides.into_iter().enumerate().filter_map(move |(d, g)| {
            if sides[..d].contains(&g) {
                return None;
            }
            let mask = sides.iter().enumerate().fold(0, |m, (i, &v)| if v == g { m | (1 << i) } else { m });
            Some((g, mask))
        })
    }

    /// Only the stroke of the paths on this tile and the tiles around it at its level (the last of
    /// [`FlatField::layers`]), if one reaches it.
    pub fn path_layer(&self, x: i64, y: i64) -> Option<Layer> {
        let path = self.paths[((y - self.y0) as usize) * self.w + (x - self.x0) as usize];
        (path & NEAR_PATH != 0).then_some(Layer { ground: T::PATH, shore: false, rows: [0; 3], path })
    }

    /// Whether a path's diagonal link crosses a corner of this tile, which is not on the path: two
    /// path tiles beside it, at its level, meet only at a corner of theirs it shares (the tile across
    /// that corner from it not on the path either), so their stroke runs over that corner.
    pub fn crosses_corner(&self, x: i64, y: i64) -> bool {
        let path = self.paths[((y - self.y0) as usize) * self.w + (x - self.x0) as usize];
        let on = |dx: i64, dy: i64| path & (1 << ((dy + 2) * 5 + dx + 2)) != 0;
        !on(0, 0) && [(-1, -1), (1, -1), (1, 1), (-1, 1)].into_iter().any(|(dx, dy)| on(dx, 0) && on(0, dy) && !on(dx, dy))
    }

    pub fn layers(&self, x: i64, y: i64, base: u8, on_level: impl Fn(i64, i64) -> bool) -> Vec<Layer> {
        let p = tile(base);
        let mut layers: Vec<Layer> = Vec::new();
        if p.prio < 0.0 {
            return layers;
        }
        let mut shore = Layer {
            ground: base,
            shore: true,
            path: 0,
            rows: [0; 3],
        };
        for dy in -1..=1 {
            for dx in -1..=1 {
                if !on_level(x + dx, y + dy) {
                    continue;
                }
                if dx != 0 && dy != 0 {
                    let open = |nx, ny| on_level(nx, ny) && tile(self.at(nx, ny)[0]).prio >= 0.0;
                    if !open(x + dx, y) || !open(x, y + dy) {
                        continue;
                    }
                }
                let sides = self.at(x + dx, y + dy);
                if sides == [base; 4] {
                    continue;
                }
                let row = (dy + 1) as usize;
                for (d, g) in sides.into_iter().enumerate() {
                    if g == T::VOID || g == base {
                        continue;
                    }
                    let q = tile(g);
                    let bit = 1 << ((dx + 1) * 4 + d as i64);
                    if p.liquid && !q.liquid {
                        shore.rows[row] |= bit;
                    }
                    if q.prio <= p.prio || (p.liquid && q.liquid) {
                        continue;
                    }
                    let i = layers.iter().position(|v| v.ground == g).unwrap_or_else(|| {
                        layers.push(Layer {
                            ground: g,
                            shore: false,
                            path: 0,
                            rows: [0; 3],
                        });
                        layers.len() - 1
                    });
                    layers[i].rows[row] |= bit;
                }
            }
        }
        layers.sort_by(|a, b| priority(a.ground, b.ground));
        if shore.rows != [0; 3] {
            layers.insert(0, shore);
        }
        layers.extend(self.path_layer(x, y));
        layers
    }
}

pub struct Layer {
    pub ground: u8,
    pub shore: bool,
    rows: [u32; 3],
    path: u32,
}
impl Layer {
    /// Ordinary layers carry three rows of four-bit wedge sets. A negative second word
    /// encodes the 5x5 path neighbourhood. Both forms fit exactly in instance floats.
    pub fn mask(&self) -> (f64, f64) {
        if self.path != 0 {
            return (-4.0 - f64::from(self.path & 4095), -1.0 - f64::from(self.path >> 12));
        }
        let mode = if !self.shore {
            0
        } else if tile(self.ground).molten {
            2
        } else {
            1
        };
        (-4.0 - f64::from(self.rows[0] + (mode << 12)), f64::from(self.rows[1] | (self.rows[2] << 12)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seeded_flat_fields_break_patch_repetition_and_share_edge_colours() {
        use bake::ground::ground_tile;
        let seed = 0xff81_2a00u32 as f64;
        for g in [T::WATER, T::DEEP, T::SAND, T::SNOW, T::GRASS, T::SWAMP, T::PLANK] {
            let frames: Vec<_> = (0..GROUND_VARIANTS).map(|v| ground_tile(g, v as f64, 1.0)).collect();
            let tile_at = |x, y, seed| phase(x, y, seed, frames.len());
            let mut changed = [0; 5];
            let mut used = [false; GROUND_VARIANTS];
            for y in -12..12 {
                for x in -18..18 {
                    let v = tile_at(x, y, seed);
                    used[v] = true;
                    assert_eq!((v & 10) >> 1, tile_at(x + 1, y, seed) & 5);
                    assert_eq!((v & 12) >> 2, tile_at(x, y + 1, seed) & 3);
                    for (i, (dx, dy, s)) in [(4, 0, seed), (0, 4, seed), (9, 0, seed), (0, 9, seed), (0, 0, seed + 1.0)].into_iter().enumerate() {
                        let other = tile_at(x + dx, y + dy, s);
                        changed[i] += usize::from(frames[v].alb != frames[other].alb);
                    }
                }
            }
            assert!(used.iter().all(|&v| v));
            assert!(changed.iter().all(|&n| n > 36 * 24 * 4 / 5), "ground {g} repeated across the field: {changed:?}");
        }
    }

    #[test]
    fn shore_shape_and_material_masks_agree_across_chunks() {
        // Water north and east of a sand tile makes a 45-degree shore. Marsh south of
        // the sand supplies a higher priority beside the diagonal's southern endpoint.
        let ground = |x, y| {
            if y < 0 || x > 0 {
                T::WATER
            } else if y > 0 {
                T::SWAMP
            } else {
                T::SAND
            }
        };
        let scene = FlatField::new(-3, -3, 3, 3, ground, |_, _| 0.0);
        let chunk = FlatField::new(0, 0, 1, 1, ground, |_, _| 0.0);
        for f in [scene, chunk] {
            assert_eq!(f.base(0, 0), T::WATER);
            let layers = f.layers(0, 0, T::WATER, |_, _| true);
            assert_eq!(
                layers.iter().map(|l| (l.ground, l.shore)).collect::<Vec<_>>(),
                [(T::WATER, true), (T::SAND, false), (T::SWAMP, false)]
            );
            assert_eq!((layers[1].rows[1] >> 4) & 15, 12); // south and west
            assert_eq!((layers[2].rows[2] >> 4) & 15, 15); // unbroken marsh south
            assert_eq!(layers[1].mask().1 as u32 & 4095, layers[1].rows[1]);
        }
    }

    #[test]
    fn traversed_ramp_keeps_the_road_stroke_across_each_change_in_level() {
        let ground = |x, y| match (x, y) {
            (0, 0) | (3, 0) => T::PATH,
            (1, 0) | (2, 0) => T::RAMP_PATH,
            (_, 1) => T::RAMP,
            _ => T::SAND,
        };
        let field = FlatField::new(-1, -1, 5, 3, ground, |x, _| {
            if x <= 1 {
                24.
            } else if x == 2 {
                16.
            } else {
                8.
            }
        });
        for x in 0..=3 {
            let path = field.path_layer(x, 0).unwrap().path;
            assert_ne!(path & (1 << 12), 0, "the gravel covers ramp tile {x}");
            if x > 0 {
                assert_ne!(path & (1 << 11), 0, "missing west link {x}");
            }
            if x < 3 {
                assert_ne!(path & (1 << 13), 0, "missing east link {x}");
            }
            assert_eq!(
                field.path_layer(x, 1).unwrap().path & (1 << 12),
                0,
                "entire width of ramp was paved"
            );
        }
    }

    #[test]
    fn path_packets_connect_only_same_level_walkable_entries() {
        let ground = |x, y| match (x, y) {
            (0, 0) | (1, 0) | (1, 1) | (2, 1) => T::PATH,
            (1, -1) => T::STAIRS,
            (-1, 0) => T::PLANK,
            (0, 1) => T::WALL,
            _ => T::GRASS,
        };
        let level = |x, y| if (x, y) == (2, 1) { 16.0 } else { 0.0 };
        let whole = FlatField::new(-4, -4, 4, 4, ground, level);
        let chunk = FlatField::new(0, 0, 1, 1, ground, level);
        for f in [whole, chunk] {
            let layers = f.layers(0, 0, f.base(0, 0), |x, y| level(x, y) == 0.0);
            let path = layers.iter().find(|l| l.path != 0).unwrap();
            let (lo, hi) = path.mask();
            let mask = (-4.0 - lo) as u32 | (((-1.0 - hi) as u32) << 12);
            let mut expected = 0;
            for (dx, dy) in [(0, 0), (1, 0), (1, 1), (1, -1), (-1, 0)] {
                expected |= 1 << ((dy + 2) * 5 + dx + 2);
            }
            assert_eq!(mask, expected);
        }
    }

    #[test]
    fn void_walls_cliffs_and_unlike_liquids_do_not_bleed() {
        let ground = |x, y| match (x, y) {
            (1, 0) => T::PLANK,
            (0, 1) => T::LAVA,
            (-1, -1) => T::SWAMP,
            (_, -1) | (-1, _) => T::VOID,
            _ => T::WATER,
        };
        let field = FlatField::new(-2, -2, 3, 3, ground, |_, _| 0.0);
        assert!(field.layers(0, 0, T::WATER, |x, y| ground(x, y) != T::VOID).iter().all(|l| l.shore));
        let high = |x, _| if x > 0 { T::SWAMP } else { T::SAND };
        let field = FlatField::new(-2, -2, 3, 3, high, |x, _| if x > 0 { 6.0 } else { 0.0 });
        assert!(field.layers(0, 0, T::SAND, |x, _| x <= 0).is_empty());
    }
}
