//! Port of `demo/src/gen/stackBase.ts`.
//! Stacked worlds (overworld / underworld / sky) share one tile grid, so a staircase is at the
//! same x,y on both sides. This file: region shapes, borders, and the gated openings in them.
//! (Rivers on the tile grid, `markRivers` and `tidyRivers`, are in `stack_rivers.rs`; the openings,
//! `carveOpenings` and `openCliff`, in `stack_openings.rs`.)
//!
//! Tile indices are `usize`; where the TS reads a typed array at an index that may lie outside it
//! (`undefined`), the reads go through [`get`], which says what the TS would read there.

use indexmap::IndexMap;
use std::collections::HashSet;
use canon::{I16a, I8a, U8a};
use content::{tile, D, T};
use pcore::rng::{child_seed, value_noise, Rng};
use pcore::types::{Dimension, Dir, DimKind, LocId};

pub use crate::stack_openings::carve_openings;
pub use crate::tile_util::{get, map_obj, new_dim, place, style_of, truthy};

use crate::blueprint::{Ctx, RegionBP, StackBP};
use crate::landscape::castle::Castle;
use crate::spatial::{SH, SW, FILL};
use crate::stack_rivers::mark_rivers;

/// A pier that was built: where it ends, which sea, whether a ferryman works there.
#[derive(Clone, Debug)]
pub struct Dock {
    pub region: usize,
    pub filler: usize,
    pub end: usize,
    pub first: usize,
    pub dir: Dir,
    pub ferry: bool,
    pub edge_id: Option<String>,
}

/// What was left on an outcrop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holds {
    Chest,
    Pots,
}

/// A sandbar or cay out at sea that can be walked on: a tile to stand on, the zone id, and what was left there.
#[derive(Clone, Debug)]
pub struct Outcrop {
    pub filler: usize,
    pub tile: usize,
    pub loc: LocId,
    pub holds: Holds,
}

/// An island in a lake that can be walked on: the region that owns it, the tile to stand on (where
/// its slot is filled), its zone, and its open ground.
#[derive(Clone, Debug)]
pub struct Islet {
    pub region: usize,
    pub tile: usize,
    pub loc: LocId,
    pub tiles: Vec<usize>,
}

/// A stretch of a river: a new stretch starts at each waterfall.
#[derive(Clone, Debug)]
pub struct Seg {
    pub river: usize,
    pub seg: f64,
    pub level: f64,
    pub lava: bool,
}

/// Working state of one stacked dimension while it is being realised.
#[derive(Clone, Debug)]
pub struct ST {
    /** its blueprint: `ctx.stacks[si]` */
    pub si: usize,
    pub dim: Dimension,
    pub terrain: Option<Vec<i8>>,
    pub rng: Rng,
    pub w: usize,
    pub h: usize,
    /** the native terrain's cliff faces (overworld only): stairs are cut through these */
    pub wall: Option<Vec<bool>>,
    /** region that owns each tile (rims included), -1 = nothing */
    pub owner: I16a,
    /** scenery density multiplier */
    pub scenery: f64,
    /** how much lava the underworld holds (0 = none) */
    pub lava: f64,
    /** 1 = rim tile (solid edge of a region) */
    pub border: U8a,
    /** river stretch per tile (index into segs, +1), 0 = no river. Bridges keep it: water runs under them */
    pub river: I16a,
    /** 1 = bridge deck over river water */
    pub bridge: U8a,
    /** downstream direction per river tile: 1 n, 2 e, 3 s, 4 w */
    pub flow: U8a,
    /** filler region per tile outside the land (index into bp.fill.list), -1 on land */
    pub fill_at: I16a,
    /** piers that were built: where they end, which sea, whether a ferryman works there */
    pub docks: Vec<Dock>,
    /** sandbars and cays out at sea that can be walked on */
    pub outcrops: Vec<Outcrop>,
    /** islands in lakes that can be walked on (reached by swimming) */
    pub islets: Vec<Islet>,
    /** every stretch of every river: a new stretch starts at each waterfall */
    pub segs: Vec<Seg>,
    /** 1 = something was placed here or wants this tile kept clear */
    pub reserved: U8a,
    /** shuffled interior tiles per region */
    pub interior: Vec<Vec<usize>>,
    /** tiles that separate two zones: tile -> edge id */
    pub barriers: IndexMap<usize, String>,
    pub anchors: IndexMap<usize, LocId>,
    /** tiles where paths should lead (openings, doors), per region */
    pub mouths: Vec<Vec<usize>>,
    pub problems: Vec<String>,
    /** the castles standing on this map: the region each is in, and its plan */
    pub castles: Vec<(usize, Castle)>,
}

impl ST {
    /// the plan of the castle in region `r`, where one stands
    pub fn castle_of(&self, r: usize) -> Option<Castle> {
        self.castles.iter().find(|(k, _)| *k == r).map(|(_, c)| *c)
    }
    /// `st.bp`
    pub fn bp<'a>(&self, ctx: &'a Ctx) -> &'a StackBP {
        &ctx.stacks[self.si]
    }
}

/// How deep a cave's face is for each level it falls, in tiles: the deepest side of the cave wall
/// style (one tile all round).
pub(crate) const CAVE_FACE: i64 = {
    let c = shape::shape::WALL_STYLES.cave;
    let m = if c.south > c.north { c.south } else { c.north };
    (if m > c.side { m } else { c.side }) as i64
};

/// How deep the wall of a cave region at `elev` is on the side toward ground at `below`. Every
/// region's wall stands one level above its own floor, so its face toward its own floor is one level
/// deep; toward lower ground (a lower region's wall, or water) the wall carries the face for the
/// whole drop, `CAVE_FACE` tiles a level. Toward ground as high or higher it carries nothing: that ground's
/// own wall carries the face.
pub(crate) fn cave_drop(elev: f64, below: f64) -> i64 {
    CAVE_FACE * (elev - below).max(0.0) as i64
}

/// `border` of a cave tile that is the edge of its floor over lower water: a ledge, not a wall.
const BANK: u8 = 2;

pub(crate) const N8: [(i64, i64); 8] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)];

#[allow(clippy::too_many_arguments)]
pub fn init_stack(ctx: &Ctx, si: usize, gw: usize, gh: usize, seed: u32, terrain_seed: u32, wobble: f64, scenery: f64, river_width: u32, lava: f64) -> ST {
    let bp = &ctx.stacks[si];
    // Stacked worlds share the overworld's exact tile grid; its last screens may be partial.
    let (w, h) = ctx.landscape.as_deref().map_or((gw * SW, gh * SH), |t| (t.w, t.h));
    let n = w * h;
    let mut dim = new_dim(&bp.id, &bp.name, bp.kind, w, h, SW, SH, Some(bp.stack));
    let physical = ctx.landscape.as_deref().filter(|_| bp.kind == DimKind::Overworld);
    if let Some(t) = physical {
        dim.terrain_tiles = Some(U8a(t.terrain_tiles.clone()));
    }
    let mut st = ST {
        si,
        wall: physical.map(|t| t.wall.clone()),
        terrain: (bp.kind == DimKind::Overworld || bp.kind == DimKind::Underworld && ctx.settings.cave_heights)
            .then(|| crate::pre_region::tile_levels(terrain_seed, w, h, ctx, bp.kind == DimKind::Underworld)),
        dim,
        rng: Rng::new(child_seed(seed, &format!("tiles{}", bp.id))),
        w,
        h,
        scenery,
        lava,
        owner: I16a(vec![-1; n]),
        border: U8a::new(n),
        river: I16a::new(n),
        bridge: U8a::new(n),
        flow: U8a::new(n),
        fill_at: I16a(vec![-1; n]),
        docks: vec![],
        outcrops: vec![],
        islets: vec![],
        segs: vec![],
        reserved: U8a::new(n),
        interior: bp.regions.iter().map(|_| vec![]).collect(),
        barriers: IndexMap::new(),
        anchors: IndexMap::new(),
        mouths: bp.regions.iter().map(|_| vec![]).collect(),
        problems: vec![],
        castles: vec![],
    };
    let cell = |s: usize| bp.part.cell[s];
    let regions: &[RegionBP] = &bp.regions;
    let elev_of = |r: i16| regions[r as usize].elev;

    // 1. organic region shapes: screens, warped by smooth noise. The warp is the same for every
    //    stacked world, so a cave really lies under the land that owns its entrance.
    //    A blocky region (a castle) is not warped: wherever the warp would give a tile to it or
    //    take one from it, the plain screen grid decides, so its border is made of straight lines.
    let a = wobble;
    let mut scr = vec![0usize; n];
    let blocky: Vec<bool> = regions.iter().map(|r| r.blocky.unwrap_or(false)).collect();
    let any_blocky = blocky.iter().any(|&b| b);
    let is_blocky = |s: usize| cell(s) >= 0 && blocky[cell(s) as usize];
    // Outlines are made of straight runs and 45 degree runs only, never a staircase of single tiles:
    // the warp is sampled once per block of Q x Q tiles, which gives outlines of straight pieces at
    // least Q long, and then every corner of a block where the two blocks beside it belong to another
    // region is cut off diagonally, half a block along each side. A corner that sticks out and the
    // corner that goes in next to it are cut the same way, so blocks that step diagonally become one
    // straight 45 degree line, and a shallower slope becomes straight runs joined by 45 degree runs.
    if let Some(t) = physical {
        st.owner.0.clone_from(&t.owner);
    } else {
        const Q: usize = 4;
        let (qw, qh) = (w.div_ceil(Q), h.div_ceil(Q));
        let mut qs = vec![0usize; qw * qh];
        let seed2 = seed ^ 0x51ed;
        for by in 0..qh {
            for bx in 0..qw {
                let x = (w - 1).min(bx * Q + Q / 2) as f64;
                let y = (h - 1).min(by * Q + Q / 2) as f64;
                let wx = x + (value_noise(seed, x / 9.0, y / 9.0) - 0.5) * 2.0 * a;
                let wy = y + (value_noise(seed2, x / 9.0, y / 9.0) - 0.5) * 2.0 * a;
                let sx = ((gw - 1) as f64).min((wx / SW as f64).floor()).max(0.0);
                let sy = ((gh - 1) as f64).min((wy / SH as f64).floor()).max(0.0);
                qs[by * qw + bx] = sy as usize * gw + sx as usize;
            }
        }
        let q_at = |bx: i64, by: i64| qs[(by.clamp(0, qh as i64 - 1) as usize) * qw + bx.clamp(0, qw as i64 - 1) as usize];
        for y in 0..h {
            for x in 0..w {
                let (bx, by) = (x / Q, y / Q);
                let (u, v) = (x - bx * Q, y - by * Q);
                let mut s = q_at(bx as i64, by as i64);
                // the nearest corner of the block, and how far in from it this tile is
                let cx: i64 = if u < Q / 2 { -1 } else { 1 };
                let cy: i64 = if v < Q / 2 { -1 } else { 1 };
                let du = if cx < 0 { u as f64 + 0.5 } else { Q as f64 - u as f64 - 0.5 };
                let dv = if cy < 0 { v as f64 + 0.5 } else { Q as f64 - v as f64 - 0.5 };
                if du + dv < (Q / 2) as f64 {
                    let hs = q_at(bx as i64 + cx, by as i64);
                    let vs = q_at(bx as i64, by as i64 + cy);
                    if cell(hs) == cell(vs) && cell(hs) != cell(s) {
                        s = hs;
                    }
                }
                if any_blocky {
                    let plain = (y / SH) * gw + x / SW;
                    if is_blocky(plain) || is_blocky(s) {
                        s = plain;
                    }
                }
                scr[y * w + x] = s;
                st.owner[y * w + x] = cell(s);
            }
        }
        mark_rivers(ctx, &mut st, &scr, gw, river_width);
    }
    let reg = st.owner.clone();
    let (wi, hi) = (w as i64, h as i64);

    // 2. rims: any tile touching another region (or the map edge) is solid
    for y in 0..hi {
        for x in 0..wi {
            let i = (y * wi + x) as usize;
            if reg[i] < 0 {
                continue;
            }
            for (dx, dy) in N8 {
                let (nx, ny) = (x + dx, y + dy);
                if physical.is_some_and(|t| {
                    nx >= 0 && ny >= 0 && nx < wi && ny < hi && matches!(t.water[(ny * wi + nx) as usize], crate::landscape::LAKE | crate::landscape::RIVER)
                }) {
                    continue;
                }
                if nx < 0 || ny < 0 || nx >= wi || ny >= hi || reg[(ny * wi + nx) as usize] != reg[i] {
                    st.border[i] = 1;
                    break;
                }
            }
            if st.river[i] != 0 {
                st.border[i] = 1; // water is not land: it bounds the walkable area like a rim does
            }
        }
    }
    // Walls get their room here, at the source, so that no later pass has to move an outline tile by
    // tile (which is what turns a straight wall into a row of bumps):
    //  - under the open sky, a region that stands higher than the ground beside it is closed as deep
    //    as its wall there: two tiles where the wall looks south, one elsewhere (the wall table);
    //  - in a cave each region's wall stands one level over its own floor, so its face is two tiles
    //    deep, and a tile of top follows: the wall between two regions on one level is five tiles thick
    //    and the wall against the rock outside two. Between regions of different levels each side keeps
    //    its own wall, and the higher one's face is two tiles deeper for every level it stands over the
    //    lower floor (neighbouring systems differ by at most a level, see `logic_places`);
    //  - a cave floor over a river lower down is a ledge, not a wall: its bank is two tiles a level of
    //    unwalkable floor, the face down to the water.
    // (a river lies on the level of its lower bank: its higher bank is a wall like any other)
    let has_segs = !st.segs.is_empty();
    let mut river_level = I8a(vec![127; if has_segs { n } else { 0 }]);
    if has_segs {
        for y in 0..hi {
            for x in 0..wi {
                let i = (y * wi + x) as usize;
                if st.river[i] == 0 {
                    continue;
                }
                for dy in -2..=2 {
                    for dx in -2..=2 {
                        let (nx, ny) = (x + dx, y + dy);
                        if nx >= 0 && ny >= 0 && nx < wi && ny < hi {
                            let j = (ny * wi + nx) as usize;
                            if st.river[j] != 0 && reg[j] >= 0 && elev_of(reg[j]) < f64::from(river_level[i]) {
                                river_level[i] = elev_of(reg[j]) as i8;
                            }
                        }
                    }
                }
            }
        }
    }
    if bp.kind == DimKind::Underworld {
        for y in 0..hi {
            for x in 0..wi {
                let i = (y * wi + x) as usize;
                if reg[i] < 0 || st.border[i] != 0 {
                    continue;
                }
                let e = elev_of(reg[i]);
                // How far the wall of this region reaches from other ground: its face down to its own
                // floor (one level), then toward another region a tile of top (taken from one side only:
                // toward the right and the bottom) and the face down to that region's lower wall; toward
                // the rock outside, the face alone. Toward water that lies lower there is no wall: the
                // floor ends in a ledge whose face falls to the water, two tiles a level.
                let toward_region = |e2: f64| CAVE_FACE + 1 + cave_drop(e, e2);
                let toward_water = |l: f64| cave_drop(e, l);
                let reach = toward_water(-8.0).max(toward_region(-8.0));
                let mut ledge = false;
                'cave: for dy in -reach..=reach {
                    for dx in -reach..=reach {
                        let (nx, ny) = (x + dx, y + dy);
                        let d = dx.abs().max(dy.abs());
                        // (the box a band of `b` covers between regions: `b` toward the right and the bottom, one less back)
                        let in_box = |b: i64| dx >= -(b - 1) && dx <= b && dy >= -(b - 1) && dy <= b;
                        let hit = if nx < 0 || ny < 0 || nx >= wi || ny >= hi {
                            d <= CAVE_FACE
                        } else {
                            let j = (ny * wi + nx) as usize;
                            if has_segs && st.river[j] != 0 && f64::from(river_level[j]) < e {
                                ledge |= d <= toward_water(f64::from(river_level[j]));
                                false
                            } else {
                                let r2 = reg[j];
                                if r2 == reg[i] {
                                    false
                                } else if r2 < 0 {
                                    // Solid backing rock stands a level over the cave floor beneath
                                    // it (level one without a relief). A higher cavern wall needs its
                                    // inner face, a crest and the drop down to that rock's own floor.
                                    let rock = st.terrain.as_ref().map_or(0.0, |field| f64::from(field[j]));
                                    d <= if e > rock { toward_region(rock) } else { CAVE_FACE }
                                } else if elev_of(r2) == e {
                                    in_box(toward_region(e))
                                } else {
                                    // (walls at two heights: each carries a tile of top of its own)
                                    d <= toward_region(elev_of(r2))
                                }
                            }
                        };
                        if hit {
                            st.border[i] = 1;
                            break 'cave;
                        }
                    }
                }
                if st.border[i] == 0 && ledge {
                    st.border[i] = BANK;
                }
            }
        }
    } else if bp.kind == DimKind::Overworld && physical.is_none() {
        let level_at = |j: usize| -> f64 {
            if st.river[j] != 0 && river_level[j] != 127 {
                f64::from(river_level[j])
            } else if reg[j] >= 0 {
                elev_of(reg[j])
            } else if bp.fill.as_ref().map_or(FILL::OCEAN, |f| f.kind[scr[j]]) == FILL::RANGE {
                4.0
            } else {
                1.0
            }
        };
        let mut border = std::mem::take(&mut st.border);
        for y in 0..hi {
            for x in 0..wi {
                let i = (y * wi + x) as usize;
                if reg[i] < 0 || border[i] != 0 || blocky[reg[i] as usize] {
                    continue;
                }
                let e = elev_of(reg[i]);
                'ow: for dy in -1..=2 {
                    for dx in -1..=1 {
                        let (nx, ny) = (x + dx, y + dy);
                        if nx < 0 || ny < 0 || nx >= wi || ny >= hi {
                            continue;
                        }
                        let j = (ny * wi + nx) as usize;
                        if (reg[j] != reg[i] || st.river[j] != 0) && level_at(j) < e {
                            border[i] = 1;
                            break 'ow;
                        }
                    }
                }
            }
        }
        st.border = border;
    }
    // built walls are thick enough to carry their faces, and every outward corner carries a tower
    if any_blocky && physical.is_none() {
        for y in 0..hi {
            for x in 0..wi {
                let i = (y * wi + x) as usize;
                if reg[i] < 0 || !blocky[reg[i] as usize] || st.border[i] != 0 {
                    continue;
                }
                // (three tiles across and four up and down: a wall face on each side and a tile of top between, the
                // smallest a raised place may be; see the wall table in core/shape.ts)
                'bl: for dy in -4..=4 {
                    for dx in -3..=3 {
                        let (nx, ny) = (x + dx, y + dy);
                        if nx < 0 || ny < 0 || nx >= wi || ny >= hi || reg[(ny * wi + nx) as usize] != reg[i] {
                            st.border[i] = 1;
                            break 'bl;
                        }
                    }
                }
            }
        }
        let same = |s: usize, dx: i64, dy: i64| {
            let x = (s % gw) as i64 + dx;
            let y = (s / gw) as i64 + dy;
            x >= 0 && y >= 0 && x < gw as i64 && y < gh as i64 && bp.part.cell[(y * gw as i64 + x) as usize] == bp.part.cell[s]
        };
        for (k, r) in regions.iter().enumerate() {
            if r.blocky != Some(true) {
                continue;
            }
            for &s in &bp.part.regions[k] {
                for (cx, cy) in [(-1i64, -1i64), (1, -1), (-1, 1), (1, 1)] {
                    if same(s, cx, 0) || same(s, 0, cy) {
                        continue;
                    }
                    let x0 = (s % gw) * SW + if cx < 0 { 0 } else { SW - 4 };
                    let y0 = (s / gw) * SH + if cy < 0 { 0 } else { SH - 4 };
                    for y in y0..(y0 + 4).min(h) {
                        for x in x0..(x0 + 4).min(w) {
                            if reg[y * w + x] == k as i16 {
                                st.border[y * w + x] = 1;
                            }
                        }
                    }
                }
            }
        }
    }

    let mut masonry = vec![false; if physical.is_some() && any_blocky { n } else { 0 }];
    if let Some(t) = physical {
        for (r, _) in regions.iter().enumerate().filter(|(r, _)| blocky[*r]) {
            if let Some(yard) = t.yards[r] {
                st.castles.push((r, Castle::new(yard)));
                for (i, _) in Castle::new(yard).masonry(w) {
                    masonry[i] = true;
                    st.border[i] = 1;
                }
            }
        }
    }

    // 3. each region keeps its largest walkable piece; slivers cut off by the warp become rim
    let mut comp = vec![-1i32; n];
    let mut sizes: Vec<usize> = Vec::new();
    for s in 0..n {
        if reg[s] < 0 || st.border[s] != 0 || comp[s] >= 0 {
            continue;
        }
        let id = sizes.len() as i32;
        let mut size = 0;
        let mut stack = vec![s];
        comp[s] = id;
        while let Some(i) = stack.pop() {
            size += 1;
            for j in [i as i64 - 1, i as i64 + 1, i as i64 - wi, i as i64 + wi] {
                if j < 0 || j >= n as i64 {
                    continue;
                }
                let j = j as usize;
                if comp[j] >= 0 || st.border[j] != 0 || reg[j] != reg[s] {
                    continue;
                }
                if (j + 1 == i || j == i + 1) && j / w != i / w {
                    continue;
                }
                comp[j] = id;
                stack.push(j);
            }
        }
        sizes.push(size);
    }
    let mut best: Vec<i32> = regions.iter().map(|_| -1).collect();
    for i in 0..n {
        if comp[i] >= 0 {
            let r = reg[i] as usize;
            if best[r] < 0 || sizes[comp[i] as usize] > sizes[best[r] as usize] {
                best[r] = comp[i];
            }
        }
    }
    // (an island in a lake is a piece of its own, reached by swimming: where the world has the
    // Flippers its ground level with the lake stays open, a zone of its own, out of the interior)
    let islet_ground = match physical {
        Some(t) if ctx.swims => islet_ground(&t.islets, t, &comp, &best, &st.border, w),
        _ => Vec::new(),
    };
    let on_islet: HashSet<usize> = islet_ground.iter().flatten().copied().collect();
    for i in 0..n {
        if reg[i] < 0 {
            continue;
        }
        let r = reg[i] as usize;
        if st.border[i] == 0 && comp[i] != best[r] && !on_islet.contains(&i) {
            st.border[i] = 1;
        }
        if st.border[i] == 0 && !on_islet.contains(&i) {
            st.interior[r].push(i);
        }
    }
    for tiles in islet_ground {
        // where to stand (and where its slot is filled): the tile deepest inside
        let inside = |i: usize| N8.iter().filter(|(dx, dy)| on_islet.contains(&((i as i64 + dx + dy * wi) as usize))).count();
        let heart = tiles.iter().copied().reduce(|a, b| if inside(b) > inside(a) { b } else { a }).expect("an islet's ground");
        let loc = format!("{}.islet{}", st.dim.id, st.islets.len());
        st.anchors.insert(heart, loc.clone());
        st.reserved[heart] = 1;
        st.islets.push(Islet { region: reg[heart] as usize, tile: heart, loc, tiles });
    }
    for (k, r) in regions.iter().enumerate() {
        let min = if r.barren {
            6
        } else if bp.kind == DimKind::Underworld {
            36
        } else {
            60
        };
        if st.interior[k].len() < min {
            st.problems.push(format!("{} is too small to hold anything", r.name));
        }
        st.interior[k] = st.rng.shuffle(&st.interior[k]);
    }

    // 4. base paint
    for i in 0..n {
        let r = reg[i];
        st.dim.region[i] = r;
        if r < 0 {
            if bp.kind != DimKind::Overworld {
                let sky = bp.kind == DimKind::Sky;
                st.dim.ground[i] = if sky { T::MIST } else { T::CAVEWALL };
                st.dim.elev[i] = if sky { 0 } else { st.terrain.as_ref().map_or(1, |field| field[i] + 1) };
                continue;
            }
            if let Some(t) = physical {
                st.dim.elev[i] = t.elev[i];
                st.fill_at[i] = t.bodies[i];
                st.dim.ground[i] = match t.water[i] {
                    crate::landscape::OCEAN => T::DEEP,
                    crate::landscape::DRY => style_of(t.biome[i]).ground,
                    _ => T::WATER,
                };
                continue;
            }
            // outside the land: whatever filler region this screen belongs to
            let kind = bp.fill.as_ref().map_or(FILL::OCEAN, |f| f.kind[scr[i]]);
            st.fill_at[i] = bp.fill.as_ref().map_or(-1, |f| f.of[scr[i]]);
            if kind == FILL::RANGE {
                let peak = value_noise(seed ^ 0x99, (i % w) as f64 / 5.0, (i / w) as f64 / 5.0);
                // Snow and exposed stone share the underlying rock elevation.
                st.dim.elev[i] = st.terrain.as_ref().map_or(4, |field| field[i]);
                st.dim.ground[i] = if peak > 0.55 { T::SNOW } else { T::STONE };
                if st.rng.chance(0.1) {
                    st.dim.deco[i] = D::ROCK;
                }
            } else if kind == FILL::THICKET {
                // a wall of trees nobody gets through
                st.dim.elev[i] = st.terrain.as_ref().map_or(1, |field| field[i]);
                st.dim.ground[i] = T::GRASS;
                st.dim.deco[i] = if st.rng.chance(0.3) { D::PINE } else { D::TREE };
            } else if kind == FILL::WASTES {
                st.dim.elev[i] = st.terrain.as_ref().map_or(1, |field| field[i]);
                st.dim.ground[i] = T::SAND;
                let roll = st.rng.next();
                if roll < 0.14 {
                    st.dim.deco[i] = D::ROCK;
                } else if roll < 0.2 {
                    st.dim.deco[i] = D::CACTUS;
                } else if roll < 0.23 {
                    st.dim.deco[i] = D::DEADTREE;
                }
            } else {
                st.dim.ground[i] = T::DEEP;
                if st.terrain.is_some() { st.dim.elev[i] = 1; }
            }
            continue;
        }
        let region = &regions[r as usize];
        let sty = style_of(region.biome);
        let floor = st.terrain.as_ref().map_or(region.elev as i8, |field| field[i]);
        st.dim.elev[i] = floor;
        st.dim.ground[i] = sty.ground;
        if st.river[i] != 0 {
            let sg = &st.segs[st.river[i] as usize - 1];
            st.dim.ground[i] = if sg.lava { T::LAVA } else { T::WATER };
            st.dim.elev[i] = st.terrain.as_ref().map_or(sg.level as i8, |field| field[i]);
            continue;
        }
        st.flow[i] = 0;
        if st.border[i] == 0 {
            st.dim.solid[i] = 0;
            continue;
        }
        if st.border[i] == BANK {
            continue; // (a ledge over water: the floor itself, closed)
        }
        paint_rim(&mut st, sty, i, floor, physical.is_some(), physical.is_some() && blocky[r as usize] && !masonry[i]);
    }
    if let Some(t) = physical {
        for i in 0..n {
            if st.owner[i] >= 0
                && !blocky[st.owner[i] as usize]
                && st.dim.ground[i] == style_of(regions[st.owner[i] as usize].biome).ground
                && regions[st.owner[i] as usize].biome != pcore::types::BiomeId::Town
            {
                st.dim.ground[i] = style_of(t.biome[i]).ground;
            }
            // On these boundaries the painted cliff face itself explains the
            // collision. Keep the drawn barrier on level land and built masonry.
            if t.wall[i] && st.border[i] != 0 && !masonry.get(i).copied().unwrap_or(false) && !tile(st.dim.ground[i]).built {
                st.dim.deco[i] = D::NONE;
            }
        }
        // (an island nobody reaches stays closed: its own ground, with a share of its region's rim
        // growth, a plateau or a thicket rather than a wall of rim)
        for &i in t.islets.iter().flatten() {
            if !on_islet.contains(&i) && st.border[i] != 0 && !t.wall[i] && !blocky[st.owner[i] as usize] {
                let rim = style_of(regions[st.owner[i] as usize].biome).rim;
                st.dim.deco[i] = if st.rng.chance(content::waters::LAKE_ISLANDS.growth) { st.rng.pick_opt(rim).copied().unwrap_or(0) } else { 0 };
            }
        }
        crate::landscape::playable::water_reaches(t, &mut st);
        for (i, direction) in st.flow.iter_mut().enumerate() {
            if t.water[i] == crate::landscape::RIVER {
                *direction = t.downstream[i];
            }
        }
    }
    if !st.segs.is_empty() {
        st.dim.flow = Some(st.flow.clone());
    }
    st
}

/// How many levels a region's rim stands above its floor. A cave region's wall stands one level
/// above its own floor: a lower region beside it has its own lower wall, and the step between the
/// two is a face as deep as the levels it falls. Corner towers are part of the wall, at its height:
/// a tower a level higher would be a raised place of its own, too small to carry walls.
pub(crate) fn rim_height(sty: &content::BiomeStyle) -> i8 {
    match sty.rim_rise.filter(|&x| x != 0.0) {
        Some(rise) => rise as i8,
        None => i8::from(sty.rim_ground == Some(T::CAVEWALL)),
    }
}

/// Paint tile `i` as rim of its region, whose ground there stands at `floor`: what closes the
/// region's edge, and ground closed inside it (`dead_ends::stack::close_as_rim`). `native`: the map's look is its
/// landscape's own; `rock`: bare rock stands there (the grounds of a built place, outside its walls).
pub(crate) fn paint_rim(st: &mut ST, sty: &content::BiomeStyle, i: usize, floor: i8, native: bool, rock: bool) {
    if rock {
        st.dim.deco[i] = D::ROCK;
    } else if native && sty.rim_ground == Some(T::DEEP) {
        st.dim.deco[i] = D::REED;
    } else if let Some(rg) = sty.rim_ground {
        st.dim.ground[i] = rg;
        if rim_height(sty) != 0 {
            st.dim.elev[i] = floor + rim_height(sty);
        }
        if rg == T::MIST {
            st.dim.elev[i] = 0;
            st.dim.region[i] = -1; // sky islands simply end
        }
    } else {
        st.dim.deco[i] = st.rng.pick_opt(sty.rim).copied().unwrap_or(0);
    }
}

/// The open ground of each island in a lake: of the island's tiles cut off from their region's main
/// piece, those level with the lake around it, their largest connected piece on its shore, when it is
/// at least as large as the smallest island the lakes raise (`content::waters::LAKE_ISLANDS`).
fn islet_ground(islets: &[Vec<usize>], t: &crate::landscape::playable::PlayableTerrain, comp: &[i32], best: &[i32], border: &U8a, w: usize) -> Vec<Vec<usize>> {
    let n = t.elev.len();
    let mut out = Vec::new();
    for cells in islets {
        let near = |i: usize| [i.checked_sub(1).filter(|_| !i.is_multiple_of(w)), (i % w + 1 < w).then_some(i + 1), i.checked_sub(w), (i + w < n).then_some(i + w)].into_iter().flatten();
        let Some(level) = cells.iter().flat_map(|&i| near(i)).filter(|&j| t.water[j] == crate::landscape::LAKE).map(|j| t.elev[j]).min() else { continue };
        let open: HashSet<usize> = cells
            .iter()
            .copied()
            .filter(|&i| t.elev[i] == level && border[i] == 0 && comp[i] >= 0 && comp[i] != best[t.owner[i] as usize] && !t.wall[i])
            .collect();
        let mut seen: HashSet<usize> = HashSet::new();
        let mut largest: Vec<usize> = Vec::new();
        for &s in cells {
            if !open.contains(&s) || !seen.insert(s) {
                continue;
            }
            let mut piece = vec![s];
            let mut k = 0;
            while k < piece.len() {
                for j in near(piece[k]) {
                    if open.contains(&j) && seen.insert(j) {
                        piece.push(j);
                    }
                }
                k += 1;
            }
            // (its shore: some of it beside the lake, level with it)
            let shore = piece.iter().any(|&i| near(i).any(|j| t.water[j] == crate::landscape::LAKE && t.elev[j] == level));
            if shore && piece.len() > largest.len() {
                largest = piece;
            }
        }
        if largest.len() >= content::waters::LAKE_ISLANDS.min_island {
            largest.sort_unstable();
            out.push(largest);
        }
    }
    out
}
