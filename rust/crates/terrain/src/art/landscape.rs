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

fn palette(material: u8) -> [f64; 3] {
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
    pub dir: u8,
    pub pool: u32,
    pub impact: u8,
    pub bank: u8,
    pub has_water: bool,
    /// Region boundaries on the north, east, south and west edges (bits 0..3).
    pub boundary: u8,
    /// The region's tint step, -5..=5 (the Regions view adds `tint * .014` to its shade).
    pub tint: i8,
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

/// The playground's recipe key: edges, boundary, direction (wet only), pool, impact, tint.
type ArtKey = ([u8; 9], u8, u8, u32, u8, i64);

const OFFSETS: [[i64; 2]; 9] = [[-1, -1], [0, -1], [1, -1], [-1, 0], [0, 0], [1, 0], [-1, 1], [0, 1], [1, 1]];

/// `landscapeArt(map, regions)`, one recipe per tile. As in the playground, tiles
/// whose keys agree share the first such tile's recipe (its flow direction too).
pub fn landscape_art(map: &Map) -> Vec<Art> {
    let (w, h) = (map.w, map.h);
    let n = map.water.len();
    let materials: Vec<u8> = (0..n).map(|i| if map.water[i] != 0 { map.water[i] } else { LAND_START + map.biome[i] }).collect();
    let (bed, flat): (Vec<f32>, Vec<bool>) = map.tiles.iter().map(bed_flat).unzip();
    let mut catalog: HashMap<ArtKey, Art> = HashMap::new();
    let mut recipes = Vec::with_capacity(n);
    for i in 0..n {
        let (x, y) = ((i % w) as i64, (i / w) as i64);
        let edges = OFFSETS.map(|[dx, dy]| materials[((y + dy).clamp(0, h as i64 - 1) * w as i64 + (x + dx).clamp(0, w as i64 - 1)) as usize]);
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
        let dir = if map.flow[i] < 0 {
            0
        } else if delta == 1 {
            1
        } else if delta == w as i64 {
            2
        } else if delta == -1 {
            3
        } else {
            4
        };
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
        let mut splash = 0u8;
        for (k, &j) in adj.iter().enumerate() {
            if j >= 0 && map.water[j as usize] == water::FALLS && map.flow[j as usize] == i as i32 {
                splash |= 1 << k;
            }
        }
        let impact = if center == water::FALLS { 0 } else { splash };
        // Neighboring named regions can share a biome. A small tint difference
        // keeps them visible on the whole-map Regions view at low zoom; it is
        // part of the playground's recipe key, so it is kept here.
        let tint = if wet(center) { 0 } else { ((map.regions[i] * 7) % 11) as i64 - 5 };
        let key = (edges, boundary, if wet(center) { dir } else { 0 }, pool, impact, tint);
        let art = *catalog.entry(key).or_insert_with(|| Art {
            edges,
            dir,
            pool,
            impact,
            bank: edges.iter().copied().find(|&c| !wet(c)).unwrap_or(LAND_START),
            has_water: edges.iter().any(|&c| wet(c)),
            boundary,
            tint: tint as i8,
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
        (b[1] >> 5, b[0] as f64 + (b[1] & 31) as f64 / STEPS as f64)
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
            let watered = pooled || (shore >= line && (!wall || center == water::FALLS));
            if watered {
                let water = if pooled {
                    water::POND
                } else if wet(center) {
                    center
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
                // Water bakes flat, in its colour: its swell, ripples and current are drawn where
                // the scene is lit, in the world's own terms, so they run on from tile to tile
                // whichever way each tile's water flows. A fall keeps its strands: it runs one way.
                let mut tone: f64 = 0.0;
                if water == water::FALLS {
                    // downstream and across the fall
                    let (along, across) = match art.dir {
                        2 => (v, u),
                        3 => (1.0 - u, v),
                        4 => (1.0 - v, u),
                        _ => (u, v),
                    };
                    let strand = libm::cos(tau * (3.0 * across + 0.15 * libm::sin(tau * (along + across))));
                    // the lip the water pours over, where it leaves level water
                    let above = edges[[4, 3, 1, 5, 7][art.dir as usize]];
                    tone = if wet(above) && above != water::FALLS && along < 0.1 + 0.03 * noise {
                        39.0
                    } else if strand > 0.80 {
                        39.0
                    } else if strand < -0.45 {
                        -23.0
                    } else {
                        0.0
                    };
                }
                if !pooled && water != water::FALLS && shore < line + 0.075 {
                    tone += 31.0;
                }
                if art.impact != 0 {
                    // foam where a fall lands: a band along the edge it lands at, breaking up outwards
                    let reach = 0.17 + 0.08 * libm::sin(tau * (u + v)) + 0.03 * noise;
                    let mut from = f64::INFINITY;
                    for (bit, d) in [(1, v), (2, 1.0 - u), (4, 1.0 - v), (8, u)] {
                        if art.impact & bit != 0 {
                            from = crate::js::min(from, d);
                        }
                    }
                    let (xi, yi) = (libm::floor(u * 16.0) as i64, libm::floor(v * 16.0) as i64);
                    if from < reach {
                        texel.0 = info::IMPACT;
                        tone += 58.0;
                    } else if from < reach + 0.14 && (xi * 5 + yi * 3) % 7 == 0 {
                        tone += 30.0;
                    }
                }
                // white water flecks mark rapids, whichever way they run
                if water == water::RAPIDS {
                    let fleck = (libm::floor(u * 16.0) as i64 * 7 + libm::floor(v * 16.0) as i64 * 5) % 41;
                    if fleck < 2 {
                        tone += 45.0;
                    }
                }
                if water == water::ROCKS && (u - 0.48) * (u - 0.48) / 0.052 + (v - 0.57) * (v - 0.57) / 0.027 < 1.0 {
                    tone = if v < 0.53 { 43.0 } else { -39.0 };
                }
                if water == water::HOLE {
                    tone -= 24.0 * crate::js::max(0.0, 1.0 - 2.0 * hypot(u - 0.5, v - 0.5));
                }
                // Waters of different kinds run into one another over the tile's half beside each,
                // in steps, so a pond, its outflow and a fall are one body, not squares of colour.
                let color = if pooled || (horiz == center && vert == center && corner == center) {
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
            }
            if let Some(out) = out.as_deref_mut() {
                out[2 * (y * size + x)..][..2].copy_from_slice(&info::encode(texel.0, texel.1));
            }
            if watered {
                // (painted above)
            } else if terrain && ((!wall && !contact) || floor_on_wall) {
                let mut material = if wet(center) { art.bank } else { center };
                let fringe = 0.09 + 0.055 * noise;
                if !wet(horiz) && horiz > material && 0.5 - dx < fringe {
                    material = horiz;
                }
                if !wet(vert) && vert > material && 0.5 - dy < fringe {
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
        Art { edges, dir, pool: 0, impact: 0, bank: LAND_START, has_water: true, boundary: 0, tint: 0 }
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
        let river = painted(&art([water::RIVER; 9], 1));
        let flat: Vec<u8> = (0..256).flat_map(|_| [0x42, 0x94, 0xb9, 255]).collect();
        assert_eq!(river, flat, "open river is its colour, no pattern");
    }

    /// A pond and the river leaving it meet half way at the tiles' shared edge, in steps.
    #[test]
    fn neighbouring_waters_run_into_one_another() {
        let mut edges = [water::RIVER; 9];
        edges[3] = water::POND;
        let px = painted(&art(edges, 1));
        let (river, pond) = (palette(water::RIVER), palette(water::POND));
        let at = |x: usize, y: usize| [0, 1, 2].map(|c| px[4 * (y * 16 + x) + c] as f64);
        assert_eq!(at(15, 8), river, "its own colour away from the pond");
        assert_eq!(at(0, 8), [0, 1, 2].map(|c| clamp8((river[c] + pond[c]) / 2.0) as f64), "half way at the shared edge");
        let steps: std::collections::BTreeSet<[u8; 3]> = (0..16).map(|x| at(x, 8).map(|c| c as u8)).collect();
        assert!(steps.len() >= 3 && steps.len() <= 5, "stepped, not a ramp: {steps:?}");
    }

    /// A fall has a bright lip only where it leaves level water, and its foam only where it lands:
    /// the storeys between are one sheet.
    #[test]
    fn a_fall_is_lit_at_its_lip_and_foams_where_it_lands() {
        let (falls, pond) = (palette(water::FALLS), palette(water::POND));
        let row = |px: &[u8], y: usize| -> Vec<u8> { (0..16).map(|x| px[4 * (y * 16 + x)]).collect() };
        // falling south, with the pond above it / with more of the fall above it
        let mut lip = [water::FALLS; 9];
        lip[..3].fill(water::POND);
        let (lip, inside) = (painted(&art(lip, 2)), painted(&art([water::FALLS; 9], 2)));
        assert_eq!(row(&lip, 0), vec![clamp8((falls[0] + pond[0]) / 2.0 + 39.0); 16], "a lip under the pond, the pond's colour running into it");
        assert!(row(&inside, 0).iter().filter(|&&r| r as f64 > falls[0]).count() < 8, "only strands inside the fall");
        assert_eq!(row(&lip, 15), row(&inside, 15), "and below the lip");
        // the river the fall lands in from the north
        let mut land = art([water::RIVER; 9], 2);
        land.edges[1] = water::FALLS;
        land.impact = 1;
        let px = painted(&land);
        let river = palette(water::RIVER);
        assert!(px[4 * 8] as f64 > river[0] + 40.0, "foam along the edge it lands at");
        assert_eq!(px[4 * (15 * 16 + 8)] as f64, river[0], "and none across the tile");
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
