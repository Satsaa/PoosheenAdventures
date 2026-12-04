//! `landscape-art.js`: water, shores and biome ground baked into the terrain
//! tile, Terrain view.
use super::texel::Surface;
use crate::geography::{water, WATER_NAMES};
use crate::geometry::{Ground, Tile};
use crate::js::{bit, clamp8, hypot};
use content::biomes::BIOMES;
use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::{LazyLock, OnceLock};

const WATER_COLORS: [&str; 8] = ["", "#316f9d", "#4c98a9", "#253a54", "#4294b9", "#589fb6", "#647e88", "#376e95"];
/// `landStart`: materials from here on are biomes, in `BIOMES` order.
pub const LAND_START: u8 = WATER_COLORS.len() as u8;
/// `biomeLabel`, in `BIOMES` order.
const BIOME_LABELS: [&str; 8] = ["Plains", "Forest", "Mountain", "Marsh", "Desert", "Snow", "Badlands", "Beach"];

/// A material's colour in the playground's Regions and Rivers legends.
pub fn material_color(material: u8) -> [u8; 3] {
    palette(material).map(|c| c as u8)
}

/// A material's name in the playground (`waterNames`, `biomeLabel`).
pub fn material_name(material: u8) -> &'static str {
    let m = material as usize;
    if m < WATER_NAMES.len() {
        WATER_NAMES[m]
    } else {
        BIOME_LABELS.get(m - WATER_NAMES.len()).copied().unwrap_or("Land")
    }
}

/// Whether a material is water (`wet`).
pub fn is_water(material: u8) -> bool {
    wet(material)
}

fn rgb(hex: &str) -> [f64; 3] {
    if hex.is_empty() {
        return [0.0; 3];
    }
    let c = |k: usize| u8::from_str_radix(&hex[k..k + 2], 16).unwrap() as f64;
    [c(1), c(3), c(5)]
}

pub(super) fn palette(material: u8) -> [f64; 3] {
    static COLORS: LazyLock<Vec<[f64; 3]>> = LazyLock::new(|| {
        WATER_COLORS.iter().copied().chain(BIOMES.iter().map(|b| b.color)).map(rgb).collect()
    });
    COLORS[material as usize]
}

fn wet(c: u8) -> bool {
    c > 0 && c < LAND_START
}

fn blend(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// The playground's views of the landscape (`paintLandscape`'s `mode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum View {
    /// The game's terrain: ground, shores and water over the rock.
    #[default]
    Terrain,
    /// Every cell in its region's colour (the biome's, or its water's), boundaries darkened.
    Regions,
    /// Water as in Terrain, everything else a grey height ramp.
    Rivers,
}

/// A landscape recipe (`landscapeArt`), one per playground recipe key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Art {
    /// Materials of the 3x3 neighbourhood, row by row (clamped at the map's edge).
    pub edges: [u8; 9],
    /// At a cliff between biomes, elevations of the dry land samples (−1 for wall or water).
    pub land_levels: Option<[i32; 9]>,
    pub dir: u8,
    /// Tile coordinates modulo 16 for seamless water features (zero on uniform ground).
    pub pattern: u8,
    pub pool: u32,
    pub impact: u8,
    pub bank: u8,
    pub has_water: bool,
    /// Region boundaries on the north, east, south and west edges (bits 0..3).
    pub boundary: u8,
    /// The region's tint step, -5..=5 (the Regions view adds `tint * .014` to its shade).
    pub tint: i8,
    /// A waterfall tile blocked by a boulder on its face (`content::waters::BOULDERS`).
    pub boulder: bool,
}

/// `neighbours(i, w, n)`: north, east, south, west, -1 off the map.
fn neighbours(i: usize, w: usize, n: usize) -> [i64; 4] {
    let i = i as i64;
    let (w, n) = (w as i64, n as i64);
    [if i >= w { i - w } else { -1 }, if i % w + 1 < w { i + 1 } else { -1 }, if i + w < n { i + w } else { -1 }, if i % w != 0 { i - 1 } else { -1 }]
}

/// The watershed's `bed` and `flat` of one tile.
fn bed_flat(tile: &Tile) -> (f32, bool) {
    let s = tile.sectors[0];
    let bed = if s.wall { s.level as f64 - 1.0 + (s.offset as f64 + s.nx as f64 * 0.5 + s.ny as f64 * 0.5) / s.depth as f64 } else { s.level as f64 } as f32;
    (bed, tile.sectors.iter().all(|p| !p.wall && p.level as f64 == bed as f64))
}

pub struct Map<'a> {
    pub w: usize,
    pub h: usize,
    pub tiles: &'a [Tile],
    pub water: &'a [u8],
    pub flow: &'a [i32],
    pub basin_floor: &'a [u8],
    pub biome: &'a [u8],
    pub regions: &'a [usize],
}

/// Visit each four-connected component once.
pub fn each_component(w: usize, n: usize, includes: impl Fn(usize) -> bool, mut visit: impl FnMut(&[usize])) {
    let mut seen = vec![false; n];
    let mut sheet = Vec::new();
    for start in 0..n {
        if seen[start] || !includes(start) { continue; }
        seen[start] = true;
        sheet.clear();
        sheet.push(start);
        let mut at = 0;
        while at < sheet.len() {
            for j in neighbours(sheet[at], w, n).into_iter().filter_map(|j| usize::try_from(j).ok()) {
                if !seen[j] && includes(j) {
                    seen[j] = true;
                    sheet.push(j);
                }
            }
            at += 1;
        }
        visit(&sheet);
    }
}

/// Orient a connected sheet by its descent, including lanes that take a sideways step at
/// a bank. Extend each actual outlet along the wet front at the lowest receiving level.
fn waterfall_sheets(map: &Map, flat: &[bool], bed: &[f32]) -> (Vec<u8>, Vec<u8>) {
    let (w, n) = (map.w, map.water.len());
    let mut dirs = vec![0; n];
    let mut impact = vec![0; n];
    let mut checked = vec![0; n];
    each_component(w, n, |i| map.water[i] == water::FALLS, |sheet| {
        let mut exits = Vec::new();
        let (mut dx, mut dy, mut foot) = (0.0, 0.0, f32::INFINITY);
        let mut crest = bed[sheet[0]];
        for &i in sheet {
            for near in neighbours(i, w, n).into_iter().filter_map(|near| usize::try_from(near).ok()) {
                if map.flow[near] == i as i32 { crest = crest.max(bed[near]); }
            }
            let Ok(j) = usize::try_from(map.flow[i]) else { continue };
            let drop = f64::from((bed[i] - bed[j]).max(0.0));
            dx += ((j % w) as f64 - (i % w) as f64) * drop;
            dy += ((j / w) as f64 - (i / w) as f64) * drop;
            if map.water[j] != 0 && flat[j] {
                foot = foot.min(bed[j]);
                exits.push((i, j));
            }
        }
        let dir = if dx.abs() > dy.abs() { if dx > 0.0 { 1 } else { 3 } } else if dy < 0.0 { 4 } else { 2 };
        for &i in sheet { dirs[i] = dir; }
        if crest - foot < 1.0 { return; }
        for (i, j) in exits {
            if bed[j] != foot { continue; }
            let Some(side) = neighbours(j, w, n).iter().position(|&k| k == i as i64) else { continue };
            for turn in [3, 1] {
                let mut landing = j;
                loop {
                    let adj = neighbours(landing, w, n);
                    let upstream = adj[side];
                    if upstream < 0 || dirs[upstream as usize] != dir || !flat[landing] || map.water[landing] == 0 || bed[landing] != foot { break; }
                    if landing != j && checked[landing] & (1 << side) != 0 { break; }
                    checked[landing] |= 1 << side;
                    // A short shelf feeding another drop is still part of the cascade.
                    let next = usize::try_from(map.flow[landing]).ok();
                    let after = next.and_then(|k| usize::try_from(map.flow[k]).ok());
                    if ![next, after].into_iter().flatten().any(|k| map.water[k] == water::FALLS) {
                        impact[landing] |= 1 << side;
                    }
                    let Ok(k) = usize::try_from(adj[(side + turn) % 4]) else { break };
                    landing = k;
                }
            }
        }
    });
    (dirs, impact)
}

/// The playground's recipe key: edges, boundary, direction (wet only), pool, impact, tint.
type ArtKey = ([u8; 9], Option<[i32; 9]>, u8, u8, u32, u8, i64, u8, bool);

const OFFSETS: [[i64; 2]; 9] = [[-1, -1], [0, -1], [1, -1], [-1, 0], [0, 0], [1, 0], [-1, 1], [0, 1], [1, 1]];

fn neighbourhood(w: usize, h: usize, i: usize) -> [usize; 9] {
    let (x, y) = ((i % w) as i64, (i / w) as i64);
    OFFSETS.map(|[dx, dy]| ((y + dy).clamp(0, h as i64 - 1) * w as i64 + (x + dx).clamp(0, w as i64 - 1)) as usize)
}

fn mixed_land(edges: &[u8; 9]) -> bool {
    let mut land = edges.iter().filter(|&&m| !wet(m));
    let first = land.next();
    land.any(|m| Some(m) != first)
}

fn landing_levels(near: [usize; 9], edges: &[u8; 9], flat: &[bool], bed: &[f32]) -> Option<[i32; 9]> {
    if !mixed_land(edges) || near.iter().all(|&j| flat[j]) { return None; }
    Some(std::array::from_fn(|k| {
        let j = near[k];
        if flat[j] && !wet(edges[k]) { bed[j] as i32 } else { -1 }
    }))
}

/// Older layers shared some recipes between walls with different landings. Split
/// those recipes before a worker can cache the first cell's pixels for both.
pub(super) fn restore_landings(layer: &mut super::Layer) {
    if layer.recipes.iter().any(|r| r.art.land_levels.is_some())
        || !layer.recipes.iter().any(|r| mixed_land(&r.art.edges)) { return; }
    let (bed, flat): (Vec<_>, Vec<_>) = layer.ids.iter().map(|&id| bed_flat(&layer.recipes[id as usize].tile)).unzip();
    let mut split = HashMap::new();
    for (i, id) in layer.ids.iter_mut().enumerate() {
        let recipe = &layer.recipes[*id as usize];
        let Some(levels) = landing_levels(neighbourhood(layer.w, layer.h, i), &recipe.art.edges, &flat, &bed) else { continue };
        *id = *split.entry((*id, levels)).or_insert_with(|| {
            let mut r = layer.recipes[*id as usize].clone();
            r.art.land_levels = Some(levels);
            layer.recipes.push(r);
            (layer.recipes.len() - 1) as u32
        });
    }
    if !split.is_empty() { layer.overview.clear(); }
}

/// `landscapeArt(map, regions)`, one recipe per tile. As in the playground, tiles
/// whose keys agree share the first such tile's recipe (its flow direction too).
pub fn landscape_art(map: &Map) -> Vec<Art> {
    let (w, h) = (map.w, map.h);
    let n = map.water.len();
    let materials: Vec<u8> = (0..n).map(|i| if map.water[i] != 0 { map.water[i] } else { LAND_START + map.biome[i] }).collect();
    let (bed, flat): (Vec<f32>, Vec<bool>) = map.tiles.iter().map(bed_flat).unzip();
    let (sheets, impacts) = waterfall_sheets(map, &flat, &bed);
    let mut catalog: HashMap<ArtKey, Art> = HashMap::new();
    let mut recipes = Vec::with_capacity(n);
    for i in 0..n {
        let (x, y) = ((i % w) as i64, (i / w) as i64);
        let near = neighbourhood(w, h, i);
        let edges = near.map(|j| materials[j]);
        let land_levels = landing_levels(near, &edges, &flat, &bed);
        let center = edges[4];
        let mut boundary = 0u8;
        for (d, k) in [1, 5, 7, 3].into_iter().enumerate() {
            let [dx, dy] = OFFSETS[k];
            if x + dx >= 0 && x + dx < w as i64 && y + dy >= 0 && y + dy < h as i64 {
                let j = (i as i64 + dy * w as i64 + dx) as usize;
                if map.regions[i] != map.regions[j] {
                    boundary |= 1 << d;
                }
            }
        }
        let delta = map.flow[i] as i64 - i as i64;
        let near_fall = || OFFSETS.iter().find_map(|&[dx, dy]| {
            let index = ((y + dy).clamp(0, h as i64 - 1) * w as i64 + (x + dx).clamp(0, w as i64 - 1)) as usize;
            (sheets[index] != 0).then_some(sheets[index])
        }).unwrap_or(0);
        let dir = if !wet(center) && edges.contains(&water::FALLS) { near_fall() } else if sheets[i] != 0 { sheets[i] } else if map.flow[i] < 0 { 0 }
            else if delta == w as i64 { 2 } else if delta == -(w as i64) { 4 } else if delta == 1 { 1 } else { 3 };
        let adj = neighbours(i, w, n);
        // Flat sectors of a diagonal toe belong to the lake at that elevation.
        // The other sectors keep their exposed rock face.
        let mut basin_levels = if map.basin_floor[i] != 0 { bit(bed[i] as i32) } else { 0 };
        for &j in &adj {
            if j >= 0 && map.basin_floor[j as usize] != 0 {
                basin_levels |= bit(bed[j as usize] as i32);
            }
        }
        let pool = if map.basin_floor[i] != 0 || !flat[i] { basin_levels } else { 0 };
        let impact = impacts[i];
        // Neighboring named regions can share a biome. A small tint difference
        // keeps them visible on the whole-map Regions view at low zoom; it is
        // part of the playground's recipe key, so it is kept here.
        let tint = if wet(center) { 0 } else { ((map.regions[i] * 7) % 11) as i64 - 5 };
        // (the odd tile of a fall is blocked by a boulder: picked by the tile and the region it is in)
        let boulder = center == water::FALLS && unit_hash(x, y, map.regions[i] as i64) < content::waters::BOULDERS.on_falls;
        let varied = boulder || edges.contains(&water::ROCKS) || wet(center) && edges.iter().any(|&m| wet(m) && m != center && m != water::FALLS);
        let pattern = if varied { ((x & 15) | ((y & 15) << 4)) as u8 } else { 0 };
        let key = (edges, land_levels, boundary, if wet(center) || edges.contains(&water::FALLS) { dir } else { 0 }, pool, impact, tint, pattern, boulder);
        let art = *catalog.entry(key).or_insert_with(|| Art {
            edges,
            land_levels,
            dir,
            pattern,
            pool,
            impact,
            bank: edges.iter().copied().find(|&c| !wet(c)).unwrap_or(LAND_START),
            has_water: edges.iter().any(|&c| wet(c)),
            boundary,
            tint: tint as i8,
            boulder,
        });
        recipes.push(art);
    }
    recipes
}

/// What each texel of a baked tile is, for lighting: its class and height.
pub mod info {
    /// land, a cliff face included
    pub const GROUND: u8 = 0;
    /// a pond, a river hole, water pooled on a ledge
    pub const STILL: u8 = 1;
    /// a river, its rocky shallows and rapids
    pub const RIVER: u8 = 2;
    pub const FALLS: u8 = 3;
    pub const OCEAN: u8 = 4;
    /// Fast surface current and the edge where a waterfall lands.
    pub const RAPIDS: u8 = 5;
    pub const IMPACT: u8 = 6;
    /// steps of a storey in a texel's height
    pub const STEPS: i32 = 32;
    /// Two bytes per texel: the storey under it, then its class (top 3 bits) and how far above that
    /// storey it is in 1/32 storeys (low 5 bits). Floors are at their level; a cliff face rises from
    /// the level below it at its toe to its own level at its crest, as the art draws it.
    pub fn encode(class: u8, height: f64) -> [u8; 2] {
        let q = (height.max(0.0) * STEPS as f64).round() as i32;
        [(q / STEPS).min(255) as u8, (class << 5) | (q % STEPS) as u8]
    }
    /// (class, height in storeys)
    pub fn decode(b: [u8; 2]) -> (u8, f64) {
        (b[1] >> 5, f64::from(b[0]) + f64::from(b[1] & 31) / f64::from(STEPS))
    }
}

/// The shoreline offset depends only on the sample position within a tile.
fn shore_noise(u: f64, v: f64) -> f64 {
    let tau = PI * 2.0;
    0.52 * libm::sin(tau * (2.0 * u + 0.18 * libm::sin(tau * v))) + 0.48 * libm::cos(tau * (3.0 * v + u))
}

fn cached_shore_noise(size: usize) -> Option<&'static [f64]> {
    static TABLES: [OnceLock<Vec<f64>>; 5] = [const { OnceLock::new() }; 5];
    if !size.is_power_of_two() || !(8..=128).contains(&size) {
        return None;
    }
    let table = &TABLES[size.ilog2() as usize - 3];
    Some(table.get_or_init(|| (0..size * size).map(|p| {
        let u = ((p % size) as f64 + 0.5) / size as f64;
        let v = ((p / size) as f64 + 0.5) / size as f64;
        shore_noise(u, v)
    }).collect()))
}

/// At the centres of three successive rows, find where water meets rock on each bank.
/// Interpolating bank positions between the rows cuts real diagonal tile pieces when a lane
/// ends. The same edge can pass through the adjoining dry cliff tile. Open water at a lip
/// or foot does not pull the banks apart.
#[derive(Clone, Copy)]
struct SheetBanks {
    rows: [(f64, f64); 3],
    vertical: bool,
}

impl SheetBanks {
    fn new(edges: &[u8; 9], dir: u8) -> Option<Self> {
        if dir == 0 || !edges.contains(&water::FALLS) {
            return None;
        }
        let vertical = matches!(dir, 2 | 4);
        let (along, across) = if vertical { (3, 1) } else { (1, 3) };
        let row = |r: usize| {
            let at = 4isize + (r as isize - 1) * along;
            let cells = [-1, 0, 1].map(|d| edges[(at + d * across) as usize]);
            let first = cells.iter().position(|&m| m == water::FALLS)?;
            let last = cells.iter().rposition(|&m| m == water::FALLS)?;
            if first == 0 && last == 2 && !wet(cells[1]) {
                return None;
            }
            let left = if first == 0 || wet(cells[first - 1]) { -1.0 } else { first as f64 - 1.0 };
            let right = if last == 2 || wet(cells[last + 1]) { 2.0 } else { last as f64 };
            Some((left, right))
        };
        let mid = row(1)?;
        Some(Self { rows: [row(0).unwrap_or(mid), mid, row(2).unwrap_or(mid)], vertical })
    }

    fn distance(self, u: f64, v: f64, along: f64, height: f64) -> f64 {
        let (side, row) = if self.vertical { (u, v) } else { (v, u) };
        let (a, b) = if row < 0.5 { (self.rows[0], self.rows[1]) } else { (self.rows[1], self.rows[2]) };
        let f = if row < 0.5 { row + 0.5 } else { row - 0.5 };
        let edge = (side - blend(a.0, b.0, f)).min(blend(a.1, b.1, f) - side);
        if edge > 0.25 {
            return edge;
        }
        let tau = PI * 2.0;
        edge - (0.057 + 0.033 * libm::sin(tau * along + 4.3 * height) + 0.018 * libm::cos(2.0 * tau * along - 2.7 * height))
    }
}

/// Stones are scattered from lattice cells in world space. A neighbouring cell samples
/// the same stone at its own texels, even when a large boulder straddles the boundary.
#[derive(Clone, Copy)]
struct Rock {
    x: f64,
    y: f64,
    rx: f64,
    ry: f64,
    slant: f64,
}

/// A number in 0..1 from three integers, the same wherever it is asked for.
fn unit_hash(x: i64, y: i64, z: i64) -> f64 {
    let mut state = ((x & 0xffff) as u32 | ((y & 0xffff) as u32) << 16).wrapping_mul(0x9e37_79b9) ^ (z as u32).wrapping_mul(0x85eb_ca6b);
    state ^= state >> 15;
    state = state.wrapping_mul(0x2c1b_3c6d);
    state ^= state >> 12;
    f64::from(state >> 8) / 16_777_216.0
}

fn scatter_rocks(edges: &[u8; 9], pattern: u8) -> Vec<Rock> {
    let b = content::waters::BOULDERS;
    let mut rocks = Vec::new();
    for (k, &[ox, oy]) in OFFSETS.iter().enumerate() {
        if edges[k] != water::ROCKS {
            continue;
        }
        let x = (i64::from(pattern & 15) + ox) & 15;
        let y = (i64::from(pattern >> 4) + oy) & 15;
        let mut state = ((x + 16 * y + 1) as u32).wrapping_mul(0x9e3779b9);
        let mut unit = || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            f64::from(state >> 8) / 16777216.0
        };
        let count = (unit() * b.per_tile) as usize;
        for _ in 0..count {
            let cx = ox as f64 + unit();
            let cy = oy as f64 + unit();
            let rx = b.radius[0] + (b.radius[1] - b.radius[0]) * unit();
            let ry = rx * (b.squash[0] + (b.squash[1] - b.squash[0]) * unit());
            let slant = (unit() - 0.5) * 0.6;
            let reach = 1.4 * (1.0 + 1.3 * b.foam);
            if cx + reach * rx >= 0.0 && cx - reach * rx <= 1.0 && cy + reach * rx >= 0.0 && cy - reach * rx <= 1.0 {
                rocks.push(Rock { x: cx, y: cy, rx, ry, slant });
            }
        }
    }
    rocks
}

/// The boulder blocking a waterfall tile: one, on the middle of its face.
fn blockage(pattern: u8) -> Rock {
    let b = content::waters::BOULDERS;
    let (x, y) = (i64::from(pattern & 15), i64::from(pattern >> 4));
    let unit = |k: i64| unit_hash(x, y, 7 + k);
    let rx = b.falls_radius[0] + (b.falls_radius[1] - b.falls_radius[0]) * unit(0);
    Rock { x: 0.42 + 0.16 * unit(1), y: 0.4 + 0.2 * unit(2), rx, ry: rx * (b.squash[0] + (b.squash[1] - b.squash[0]) * unit(3)), slant: (unit(4) - 0.5) * 0.4 }
}

/// What stands in the water at a texel: a boulder's rock, or the foam around its foot.
enum Stone {
    /// the rock's colour
    Rock([f64; 3]),
    /// the foam's strength, 0..1
    Foam(f64),
}

/// The boulders' rock and foam at (`u`, `v`). (Level water bakes the same whichever way it runs:
/// the current over it is the shader's.)
fn stone_at(rocks: &[Rock], u: f64, v: f64) -> Option<Stone> {
    let b = content::waters::BOULDERS;
    let mut foam: f64 = 0.0;
    for s in rocks {
        let dy = (v - s.y) / s.ry;
        let dx = (u - s.x) / s.rx + dy * s.slant;
        let r2 = dx * dx + dy * dy + 0.16 * dx.abs();
        if r2 < 1.0 {
            // a dome lit from the upper left, in the cliffs' stone
            let lit = -(0.62 * dx + 0.78 * dy) / r2.sqrt().max(0.2);
            let shade = if r2 < 0.35 && lit > 0.3 { 5 } else if lit > 0.25 { 3 } else if lit > -0.3 { 2 } else if r2 < 0.8 { 1 } else { 0 };
            return Some(Stone::Rock(super::texel::ROCK[shade]));
        }
        // a ragged ring of foam round its foot
        let r = (dx * dx + dy * dy).sqrt();
        let ring = 1.0 + b.foam * (1.0 + 0.3 * libm::sin(7.0 * libm::atan2(dy, dx) + 40.0 * s.rx));
        if r < ring {
            foam = foam.max(1.0 - (r - 1.0) / (ring - 1.0));
        }
    }
    (foam > 0.0).then_some(Stone::Foam(foam))
}

// Baked boundaries between flat water materials. Warp the sampling point in world space,
// then combine weights for equal kinds. This rounds the corner of an inlet and the game
// shades each side using the material of that texel.
fn water_material(edges: &[u8; 9], pattern: u8, u: f64, v: f64, noise: f64) -> (u8, bool) {
    let tau = 2.0 * PI;
    let x = f64::from(pattern & 15) + u;
    let y = f64::from(pattern >> 4) + v;
    let a = u - 0.5 + 0.16 * libm::sin(tau * y / 4.0) + 0.045 * noise;
    let b = v - 0.5 + 0.14 * libm::sin(tau * x / 4.0) - 0.036 * noise;
    let (ix, iy) = (if a < 0.0 { -1 } else { 1 }, if b < 0.0 { -3 } else { 3 });
    let (a, b) = (a.abs(), b.abs());
    let mut weights = [0.0; 8];
    let mut total = 0.0;
    for (i, weight) in [(4, (1.0 - a) * (1.0 - b)), (4 + ix, a * (1.0 - b)), (4 + iy, (1.0 - a) * b), (4 + ix + iy, a * b)] {
        let m = edges[i as usize];
        if wet(m) && m != water::FALLS {
            weights[m as usize] += weight;
            total += weight;
        }
    }
    let mut best = 0;
    for m in 1..8 {
        if weights[m] > weights[best] {
            best = m;
        }
    }
    let sea = weights[water::OCEAN as usize];
    (best as u8, sea > 0.0 && (2.0 * sea - total).abs() < 0.085 * total)
}

/// `paintLandscape(pixels, size, tile, art, view, overlay)`. Bake the
/// intersecting shore into the same square as its terrain. Corners use the four
/// incident tile centers, so both sides agree on the waterline.
/// Each texel's [`info`] (two bytes per texel) is written to `out` where given; the pixels are the
/// same either way.
pub fn paint_landscape(pixels: &mut [u8], mut out: Option<&mut [u8]>, size: usize, tile: &Tile, art: &Art, view: View, overlay: Option<&[u8]>) {
    let edges = art.edges;
    let center = edges[4];
    let tau = PI * 2.0;
    let terrain = view == View::Terrain;
    let banks = if !wet(center) || center == water::FALLS { SheetBanks::new(&edges, art.dir) } else { None };
    let rocks = if art.boulder { vec![blockage(art.pattern)] } else { scatter_rocks(&edges, art.pattern) };
    let transitions = wet(center) && center != water::FALLS && edges.iter().any(|&m| wet(m) && m != center && m != water::FALLS);
    let offsets = if view == View::Regions { None } else { cached_shore_noise(size) };
    for y in 0..size {
        for x in 0..size {
            let u = (x as f64 + 0.5) / size as f64;
            let v = (y as f64 + 0.5) / size as f64;
            let p = 4 * (y * size + x);
            let Surface { s, band } = super::texel::surface_of(tile, u, v);
            let wall = s.wall;
            let original = pixels[p] as f64;
            let contact = overlay.is_some_and(|o| o[p + 3] != 0);
            // The existing border bake carries either rock onto the landing or
            // adjoining floor onto the cliff. Recolor only the floor material.
            let floor_on_wall = wall && contact;
            let grassy = if floor_on_wall { pixels[p + 1] as f64 > original } else { s.lower() && tile.low == Ground::Grass };
            let grain = original - if grassy { 91.0 } else { 185.0 };
            let height = if wall { s.level as f64 - 1.0 + ((s.offset as f64 + s.nx as f64 * u + s.ny as f64 * v) / s.depth as f64).clamp(0.0, 1.0) } else { s.level as f64 };
            let mut texel = (info::GROUND, height);
            if view == View::Regions {
                if let Some(out) = out.as_deref_mut() {
                    out[2 * (y * size + x)..][..2].copy_from_slice(&info::encode(texel.0, texel.1));
                }
                let b = art.boundary;
                let on_edge = (b & 1 != 0 && y == 0) || (b & 2 != 0 && x == size - 1) || (b & 4 != 0 && y == size - 1) || (b & 8 != 0 && x == 0);
                let base = palette(center);
                let shade = (if on_edge {
                    0.67
                } else if wall {
                    0.85 + band as f64 * 0.008
                } else {
                    1.0
                }) + art.tint as f64 * 0.014;
                for c in 0..3 {
                    pixels[p + c] = clamp8(base[c] * shade);
                }
                continue;
            }
            let ix: i64 = if u < 0.5 { -1 } else { 1 };
            let iy: i64 = if v < 0.5 { -3 } else { 3 };
            let dx = (u - 0.5).abs();
            let dy = (v - 0.5).abs();
            let horiz = edges[(4 + ix) as usize];
            let vert = edges[(4 + iy) as usize];
            let corner = edges[(4 + ix + iy) as usize];
            let noise = offsets.map_or_else(|| shore_noise(u, v), |table| table[y * size + x]);
            let wf = |c: u8| if wet(c) { 1.0 } else { 0.0 };
            let shore = if art.has_water { blend(blend(wf(center), wf(horiz), dx), blend(wf(vert), wf(corner), dx), dy) } else { 0.0 };
            let line = 0.495 + 0.045 * noise;
            let pooled = if wall { floor_on_wall && band < 8 && art.pool & bit(s.level - 1) != 0 } else { art.pool & bit(s.level) != 0 };
            let along = match art.dir { 2 => v, 3 => 1.0 - u, 4 => 1.0 - v, _ => u };
            let bank = banks.map_or(-1.0, |b| b.distance(u, v, along, height));
            let sheet = banks.is_some() && bank >= 0.0 && (center == water::FALLS || wall);
            let surface = center != water::FALLS && shore >= line && !wall;
            let watered = pooled || sheet || surface;
            if watered {
                let (material, surf) = if transitions { water_material(&edges, art.pattern, u, v, noise) } else { (center, false) };
                let water = if pooled { water::POND } else if sheet { water::FALLS } else if wet(material) {
                    material
                } else {
                    [horiz, vert, corner].into_iter().find(|&c| wet(c)).expect("a shore has water")
                };
                texel = match water {
                    // water pooled on a ledge lies flat at the foot of the face it is on
                    _ if pooled => (info::STILL, if wall { s.level as f64 - 1.0 } else { height }),
                    water::POND | water::HOLE => (info::STILL, height),
                    water::FALLS => (info::FALLS, height),
                    water::RAPIDS => (info::RAPIDS, height),
                    1 => (info::OCEAN, height),
                    _ => (info::RIVER, height),
                };
                // Terrain has one blue albedo. The world-space shader adds current, swell and light.
                // Inspection views retain the colours of the hydrological classes.
                let mut tone: f64 = if surf && !terrain { 21.0 } else { 0.0 };
                if water == water::FALLS {
                    let above = edges[[4, 3, 1, 5, 7][art.dir as usize]];
                    if wet(above) && above != water::FALLS {
                        let from_lip = along - 0.026 * noise;
                        tone = if terrain {
                            14.0 * (1.0 - from_lip.max(0.0) / 0.16).max(0.0)
                        } else if from_lip < 0.085 {
                            36.0
                        } else if from_lip < 0.17 {
                            -18.0
                        } else if from_lip < 0.23 {
                            -8.0
                        } else {
                            0.0
                        };
                    }
                    if bank < 0.11 { tone -= if bank < 0.045 { 28.0 } else { 12.0 }; }
                }
                if !pooled && water != water::FALLS && shore < line + 0.075 {
                    tone += 31.0;
                }
                if art.impact != 0 {
                    // foam where a fall lands: a band along the edge it lands at, breaking up outwards
                    let reach = 0.28 + 0.035 * libm::sin(tau * (u + v)) + 0.025 * noise;
                    let mut from = f64::INFINITY;
                    for (bit, d) in [(1, v), (2, 1.0 - u), (4, 1.0 - v), (8, u)] {
                        if art.impact & bit != 0 {
                            from = crate::js::min(from, d);
                        }
                    }
                    if from < reach {
                        texel.0 = info::IMPACT;
                        tone += if terrain { 26.0 * (1.0 - from / reach) } else if from < reach * 0.45 { 74.0 } else { 48.0 };
                    }
                }
                // boulders: real rock rising out of the water, foam at their foot
                let mut rock = None;
                if !rocks.is_empty() && (water != water::FALLS || art.boulder) && !pooled {
                    match stone_at(&rocks, u, v) {
                        Some(Stone::Rock(color)) => rock = Some(color),
                        Some(Stone::Foam(f)) => {
                            // (on a fall the foam is the falling sheet's own white water)
                            if water != water::FALLS {
                                texel.0 = info::IMPACT;
                            }
                            tone += if terrain { 60.0 * f } else { 48.0 * f };
                        }
                        None => {}
                    }
                }
                if water == water::HOLE {
                    tone -= 24.0 * crate::js::max(0.0, 1.0 - 2.0 * hypot(u - 0.5, v - 0.5));
                }
                // Rivers inspection colours blend near a change of water kind.
                let color = if terrain {
                    palette(water::OCEAN)
                } else if pooled || (horiz == center && vert == center && corner == center) {
                    palette(water)
                } else {
                    let of = |c: u8| palette(if wet(c) { c } else { water });
                    let step = |t: f64| crate::js::min(4.0, crate::js::max(0.0, libm::floor((t + 0.03 * noise) * 8.0 + 0.5))) / 8.0;
                    let (mx, my) = (step(dx), step(dy));
                    let (c0, c1, c2, c3) = (of(center), of(horiz), of(vert), of(corner));
                    [0, 1, 2].map(|k| blend(blend(c0[k], c1[k], mx), blend(c2[k], c3[k], mx), my))
                };
                for c in 0..3 {
                    pixels[p + c] = clamp8(color[c] + tone);
                }
                if let Some(stone) = rock {
                    // (lit as ground at the water's surface: the tile's own levels bound its height)
                    texel.0 = info::GROUND;
                    let grain = (original - 185.0) * 0.5;
                    for c in 0..3 {
                        pixels[p + c] = clamp8(stone[c] + grain);
                    }
                }
            }
            if let Some(out) = out.as_deref_mut() {
                out[2 * (y * size + x)..][..2].copy_from_slice(&info::encode(texel.0, texel.1));
            }
            if watered {
                // (painted above)
            } else if terrain && ((!wall && !contact) || floor_on_wall) {
                // A biome assigned to the centre of a wall cell belongs to neither
                // landing. Sample actual floor at the height exposed by this pixel.
                let level = if wall && band < 8 { s.level - 1 } else { s.level };
                let accepts = |k: usize| art.land_levels.as_ref().is_none_or(|levels| levels[k] == level);
                let mut material = if wet(center) { art.bank } else { center };
                if !accepts(4) {
                    let mut best = f64::INFINITY;
                    for (k, [ox, oy]) in OFFSETS.iter().enumerate() {
                        if !accepts(k) { continue; }
                        let x = u - 0.5 - *ox as f64;
                        let y = v - 0.5 - *oy as f64;
                        let dist = x*x + y*y;
                        if dist < best { best = dist; material = edges[k]; }
                    }
                }
                let fringe = 0.09 + 0.055 * noise;
                if accepts((4 + ix) as usize) && !wet(horiz) && horiz > material && 0.5 - dx < fringe {
                    material = horiz;
                }
                if accepts((4 + iy) as usize) && !wet(vert) && vert > material && 0.5 - dy < fringe {
                    material = vert;
                }
                let color = palette(material);
                let edge = if shore > line - 0.04 { -9.0 } else { 0.0 };
                for c in 0..3 {
                    pixels[p + c] = clamp8(color[c] + grain * 0.8 + edge);
                }
            } else if !terrain {
                let z = if wall { s.level as f64 - 0.7 } else { s.level as f64 };
                pixels[p] = clamp8(102.0 + z * 13.0);
                pixels[p + 1] = clamp8(111.0 + z * 13.0);
                pixels[p + 2] = clamp8(92.0 + z * 13.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pixels of a flat tile of `art`.
    fn painted(art: &Art) -> Vec<u8> {
        let scene = crate::Scene { w: 1, h: 1, contours: vec![], local_terraces: false };
        let tile = &crate::geometry::compile(&scene)[0];
        let mut pixels = super::super::texel::bake_base(tile, 16);
        paint_landscape(&mut pixels, None, 16, tile, art, View::Terrain, None);
        pixels
    }

    fn art(edges: [u8; 9], dir: u8) -> Art {
        Art { edges, land_levels: None, dir, pattern: 0, pool: 0, impact: 0, bank: LAND_START, has_water: true, boundary: 0, tint: 0, boulder: false }
    }

    /// The way a tile's water runs is drawn where the scene is lit, across tiles. Baked into the
    /// tile it turned the pattern a right angle from one tile to the next.
    #[test]
    fn level_water_bakes_the_same_whichever_way_it_runs() {
        for water in [water::RIVER, water::RAPIDS, water::ROCKS, water::POND] {
            let east = painted(&art([water; 9], 1));
            for dir in [0, 2, 3, 4] {
                assert_eq!(painted(&art([water; 9], dir)), east, "water {water} running {dir}");
            }
        }
        let sea = painted(&art([water::OCEAN; 9], 0));
        for w in [water::RIVER, water::RAPIDS, water::POND] {
            assert_eq!(painted(&art([w; 9], 2)), sea, "one base colour for water {w}");
        }
    }

    #[test]
    fn adjoining_waters_share_a_surface_colour_at_every_material_boundary() {
        let sea = painted(&art([water::OCEAN; 9], 0));
        for a in [water::OCEAN, water::POND, water::RIVER, water::RAPIDS] {
            for b in [water::OCEAN, water::POND, water::RIVER, water::RAPIDS] {
                assert_eq!(painted(&art([a,a,b, a,a,b, a,a,b], 2)), sea, "water {a} meets {b}");
            }
        }
    }

    /// A fall has a bright lip only where it leaves level water, and its foam only where it lands:
    /// the storeys between are one sheet.
    #[test]
    fn a_fall_is_lit_at_its_lip_and_foams_where_it_lands() {
        let falls = palette(water::OCEAN);
        let row = |px: &[u8], y: usize| -> Vec<u8> { (0..16).map(|x| px[4 * (y * 16 + x)]).collect() };
        // falling south, with the pond above it / with more of the fall above it
        let mut lip = [water::FALLS; 9];
        lip[..3].fill(water::POND);
        let (lip, inside) = (painted(&art(lip, 2)), painted(&art([water::FALLS; 9], 2)));
        assert!(row(&lip, 0).into_iter().all(|v| f64::from(v) > falls[0] && f64::from(v) <= falls[0] + 14.0), "the crest highlights the same blue");
        assert!(inside.as_chunks::<4>().0.iter().all(|p| p[..3] == falls.map(clamp8)), "interior bakes uniformly for the continuous shader");
        assert_eq!(row(&lip, 15), row(&inside, 15), "and below the lip");
        // the river the fall lands in from the north
        let mut land = art([water::RIVER; 9], 2);
        land.edges[1] = water::FALLS;
        land.impact = 1;
        let px = painted(&land);
        let river = palette(water::OCEAN);
        assert!(px[4 * 8] as f64 > river[0] + 17.0, "foam along the edge it lands at");
        assert_eq!(px[4 * (15 * 16 + 8)] as f64, river[0], "and none across the tile");
    }

    #[test]
    fn old_layers_keep_one_shader_direction_across_sideways_steps() {
        use super::super::Layer;
        let scene = crate::Scene { w: 1, h: 4, contours: vec![], local_terraces: false };
        let mut layer = Layer::new(1, 4, crate::geometry::compile(&scene),
            &[water::FALLS, water::FALLS, water::FALLS, water::POND], &[1, 2, 3, -1], &[0; 4], &[0; 4], &[0; 4]);
        // In the old format this row's recipe kept the lane's own downstream step.
        let i = layer.tile_id(1);
        layer.recipes[i].art.dir = 1;
        layer.clear_regions();
        let legacy = layer.encode();
        assert_eq!(&legacy[..4], b"PTL2");
        assert_eq!(Layer::decode(&legacy).unwrap().fall_directions(), [3, 3, 3, 0]);
        layer.recipes[i].art.dir = 7;
        assert!(Layer::decode(&layer.encode()).is_err());
    }

    #[test]
    fn rocky_water_varies_and_rocks_cross_tile_edges() {
        let edges = [water::ROCKS; 9];
        let mut shapes = std::collections::BTreeSet::new();
        let mut cross_edge = 0;
        // 0 open water, 1 rock, 2 foam
        let kind = |rocks: &[Rock], u: f64, v: f64| match stone_at(rocks, u, v) {
            None => 0,
            Some(Stone::Rock(color)) => {
                assert!(color[0] > color[2], "a boulder is rock, not tinted water");
                1
            }
            Some(Stone::Foam(_)) => 2,
        };
        for y in 1..8 {
            for x in 1..8 {
                let pattern = (y << 4) + x;
                let here = scatter_rocks(&edges, pattern);
                let next = scatter_rocks(&edges, pattern + 1);
                let mut shape = vec![];
                for row in 0..32 {
                    let v = (row as f64 + 0.5) / 32.0;
                    let a = kind(&here, 1.0, v);
                    let b = kind(&next, 0.0, v);
                    assert_eq!(a, b, "a boulder must continue across ({x},{y})");
                    cross_edge += usize::from(a == 1);
                    for column in 0..32 {
                        shape.push(kind(&here, (column as f64 + 0.5) / 32.0, v));
                    }
                }
                shapes.insert(shape);
            }
        }
        assert!(shapes.len() > 25 && cross_edge > 30, "variety {} and edge pixels {cross_edge}", shapes.len());
    }

    #[test]
    fn mouth_and_rapids_cross_the_grid_at_their_shared_material_contour() {
        for other in [water::OCEAN, water::RAPIDS] {
            let here = [water::RIVER,water::RIVER,other, water::RIVER,water::RIVER,other, water::RIVER,water::RIVER,other];
            let next = [water::RIVER,other,other, water::RIVER,other,other, water::RIVER,other,other];
            let mut inside = [false; 2];
            for y in 0..4 {
                for j in 0..32 {
                    let v = (j as f64 + 0.5) / 32.0;
                    let a = water_material(&here, y*16, 1.0, v, shore_noise(1.0,v));
                    let b = water_material(&next, y*16+1, 0.0, v, shore_noise(0.0,v));
                    assert_eq!(a, b, "both recipes must agree at the shore");
                    inside[usize::from(a.0 == other)] = true;
                }
            }
            assert_eq!(inside, [true; 2], "the transition warps onto both sides of the grid");
        }
    }

    #[test]
    fn current_round_trips_with_and_without_region_names() {
        use super::super::Layer;
        let scene = crate::Scene { w: 1, h: 4, contours: vec![], local_terraces: false };
        let mut layer = Layer::new(1, 4, crate::geometry::compile(&scene),
            &[water::RIVER; 4], &[1, 2, 3, -1], &[0; 4], &[0; 4], &[0; 4]);
        assert!(Layer::decode(&layer.encode()).unwrap().surface_current().is_empty());
        layer.set_surface_current(vec![3,3,6,2]);
        layer.name_regions(vec!["Brook".to_owned()]);
        let bytes = layer.encode();
        assert_eq!(&bytes[..4], b"PTL5");
        let decoded = Layer::decode(&bytes).unwrap();
        assert_eq!(decoded.surface_current(), [3,3,6,2]);
        assert_eq!(decoded.region(1), Some((0, Some("Brook"))));
        layer.clear_regions();
        let mut bytes = layer.encode();
        assert_eq!(Layer::decode(&bytes).unwrap().surface_current(), [3,3,6,2]);
        *bytes.last_mut().unwrap() = 9;
        assert!(Layer::decode(&bytes).is_err());
    }

    #[test]
    fn old_layers_recover_the_landings_before_using_cached_overview_pixels() {
        let w = 3;
        let scene = crate::Scene { w, h: 1, contours: vec![], local_terraces: false };
        let mut tiles = crate::geometry::compile(&scene);
        tiles[1].sectors.fill(crate::Sector {
            wall: true, nx: 1, offset: 0, depth: 1, level: 1, ..Default::default()
        });
        tiles[2].sectors.fill(crate::Sector { level: 1, ..Default::default() });
        let mut expected = super::super::Layer::new(w, 1, tiles, &[0; 3], &[-1; 3], &[0; 3], &[0,4,4], &[0; 3]);
        expected.prepare_overview();
        let mut old = expected.clone();
        for r in &mut old.recipes { r.art.land_levels = None; }
        old.overview.fill([255,0,255]);
        let mut restored = super::super::Layer::decode(&old.encode()).unwrap();
        restored.prepare_overview();
        for i in 0..w {
            let a = expected.tile_id(i);
            let b = restored.tile_id(i);
            assert_eq!(expected.recipe(a), restored.recipe(b));
            assert_eq!(expected.overview[16*a..16*a+16], restored.overview[16*b..16*b+16]);
        }
    }

    #[test]
    fn labels_follow_the_biome_order() {
        assert_eq!(BIOMES.len(), BIOME_LABELS.len());
        for (b, label) in BIOMES.iter().zip(BIOME_LABELS) {
            let id = format!("{:?}", b.id).to_lowercase();
            assert_eq!(if id == "lake" { "marsh".to_string() } else { id }, label.to_lowercase());
        }
        assert_eq!(material_name(LAND_START + 3), "Marsh");
        assert_eq!(material_color(water::FALLS), [0x58, 0x9f, 0xb6]);
    }
}
