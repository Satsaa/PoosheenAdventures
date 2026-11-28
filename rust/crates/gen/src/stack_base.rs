//! Port of `demo/src/gen/stackBase.ts`.
//! Stacked worlds (overworld / underworld / sky) share one tile grid, so a staircase is at the
//! same x,y on both sides. This file: region shapes, borders, and the gated openings in them.
//! (Rivers on the tile grid, `markRivers` and `tidyRivers`, are in `stack_rivers.rs`.)
//!
//! Tile indices are `usize`; where the TS reads a typed array at an index that may lie outside it
//! (`undefined`), the reads go through [`get`], which says what the TS would read there.

use canon::{I16a, I32a, I8a, U8a};
use content::{style, BiomeStyle, D, T};
use jsnum::{math, JsMap};
use pcore::rng::{child_seed, value_noise, Rng};
use pcore::types::{Dimension, Dir, DimKind, GateKind, LocId, MapObject, ObjKind};

use crate::blueprint::{Ctx, RegionBP, StackBP};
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
    Nothing,
}

/// A sandbar or cay out at sea that can be walked on: a tile to stand on, the zone id, and what was left there.
#[derive(Clone, Debug)]
pub struct Outcrop {
    pub filler: usize,
    pub tile: usize,
    pub loc: LocId,
    pub holds: Holds,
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
    pub rng: Rng,
    pub w: usize,
    pub h: usize,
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
    /** every stretch of every river: a new stretch starts at each waterfall */
    pub segs: Vec<Seg>,
    /** 1 = something was placed here or wants this tile kept clear */
    pub reserved: U8a,
    /** shuffled interior tiles per region */
    pub interior: Vec<Vec<usize>>,
    /** tiles that separate two zones: tile -> edge id */
    pub barriers: JsMap<usize, String>,
    pub anchors: JsMap<usize, LocId>,
    /** tiles where paths should lead (openings, doors), per region */
    pub mouths: Vec<Vec<usize>>,
    pub problems: Vec<String>,
}

impl ST {
    /// `st.bp`
    pub fn bp<'a>(&self, ctx: &'a Ctx) -> &'a StackBP {
        &ctx.stacks[self.si]
    }
}

/// `a[i]` for an index that may lie outside the array: `None` where the TS reads `undefined`.
pub fn get<T: Copy>(a: &[T], i: i64) -> Option<T> {
    if i < 0 {
        None
    } else {
        a.get(i as usize).copied()
    }
}

/// a typed array's element read as a JS truth value (`undefined` is false)
pub fn truthy<T: Copy + Default + PartialEq>(a: &[T], i: i64) -> bool {
    get(a, i).is_some_and(|x| x != T::default())
}

/// `STYLES[biome]`
pub fn style_of(biome: &str) -> &'static BiomeStyle {
    style(biome).unwrap_or_else(|| panic!("no style for biome {biome}"))
}

/// A map object with only its id, kind, place and label set.
pub fn map_obj(id: impl Into<String>, kind: ObjKind, x: usize, y: usize, label: impl Into<String>) -> MapObject {
    MapObject {
        id: id.into(),
        kind,
        x: x as f64,
        y: y as f64,
        label: label.into(),
        gate: None,
        req: None,
        edge_id: None,
        check_id: None,
        source_id: None,
        to: None,
        dir: None,
        npc_id: None,
        stage: None,
        enemy: None,
        phase: None,
        style: None,
        icon: None,
    }
}

/// `{ ...tpl, x, y } as MapObject`: a template placed on a tile.
pub fn place(tpl: &crate::blueprint::ObjTpl, x: usize, y: usize) -> MapObject {
    let t = tpl.clone();
    MapObject {
        id: t.id,
        kind: t.kind,
        x: x as f64,
        y: y as f64,
        label: t.label,
        gate: t.gate,
        req: t.req,
        edge_id: t.edge_id,
        check_id: t.check_id,
        source_id: t.source_id,
        to: t.to,
        dir: t.dir,
        npc_id: t.npc_id,
        stage: t.stage,
        enemy: t.enemy,
        phase: t.phase,
        style: t.style,
        icon: t.icon,
    }
}

/// A new dimension: every tile solid, nothing in it.
#[allow(clippy::too_many_arguments)]
pub fn new_dim(id: &str, name: &str, kind: DimKind, w: usize, h: usize, sw: f64, sh: f64, stack: Option<f64>) -> Dimension {
    let n = w * h;
    Dimension {
        id: id.into(),
        name: name.into(),
        kind,
        w: w as f64,
        h: h as f64,
        sw,
        sh,
        ground: U8a::new(n),
        deco: U8a::new(n),
        elev: I8a::new(n),
        solid: U8a(vec![1; n]),
        lip: None,
        cut: None,
        flow: None,
        region: I16a(vec![-1; n]),
        zone: I32a(vec![-1; n]),
        zone_loc: vec![],
        regions: vec![],
        objects: vec![],
        structures: None,
        stack,
        parent: None,
        group: None,
        floor: None,
    }
}

pub(crate) const N8: [(i64, i64); 8] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)];

#[allow(clippy::too_many_arguments)]
pub fn init_stack(ctx: &Ctx, si: usize, gw: usize, gh: usize, seed: f64, wobble: f64, scenery: f64, river_width: f64, lava: f64) -> ST {
    let bp = &ctx.stacks[si];
    let (w, h) = (gw * SW, gh * SH);
    let n = w * h;
    let dim = new_dim(&bp.id, &bp.name, bp.kind, w, h, SW as f64, SH as f64, Some(bp.stack));
    let mut st = ST {
        si,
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
        segs: vec![],
        reserved: U8a::new(n),
        interior: bp.regions.iter().map(|_| vec![]).collect(),
        barriers: JsMap::new(),
        anchors: JsMap::new(),
        mouths: bp.regions.iter().map(|_| vec![]).collect(),
        problems: vec![],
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
    const Q: usize = 4;
    let (qw, qh) = (w.div_ceil(Q), h.div_ceil(Q));
    let mut qs = vec![0usize; qw * qh];
    let seed2 = f64::from(jsnum::conv::xor(seed, f64::from(0x51ed)));
    for by in 0..qh {
        for bx in 0..qw {
            let x = (w - 1).min(bx * Q + Q / 2) as f64;
            let y = (h - 1).min(by * Q + Q / 2) as f64;
            let wx = x + (value_noise(seed, x / 9.0, y / 9.0) - 0.5) * 2.0 * a;
            let wy = y + (value_noise(seed2, x / 9.0, y / 9.0) - 0.5) * 2.0 * a;
            let sx = math::max(0.0, math::min((gw - 1) as f64, math::floor(wx / SW as f64)));
            let sy = math::max(0.0, math::min((gh - 1) as f64, math::floor(wy / SH as f64)));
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
    //  - in a cave every wall is two tiles deep on both sides with a tile of top between, so the
    //    wall between two regions is five tiles thick, and the wall against the rock outside two.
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
                                river_level[i] = jsnum::to_i8(elev_of(reg[j]));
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
                // (toward a river that lies lower, the bank is a wall two tiles deep like every wall in a cave)
                if has_segs {
                    'rv: for dy in -2..=2 {
                        for dx in -2..=2 {
                            let (nx, ny) = (x + dx, y + dy);
                            if nx >= 0 && ny >= 0 && nx < wi && ny < hi {
                                let j = (ny * wi + nx) as usize;
                                if st.river[j] != 0 && f64::from(river_level[j]) < elev_of(reg[i]) {
                                    st.border[i] = 1;
                                    break 'rv;
                                }
                            }
                        }
                    }
                }
                if st.border[i] != 0 {
                    continue;
                }
                'cave: for dy in -2..=3i64 {
                    for dx in -2..=3i64 {
                        let (nx, ny) = (x + dx, y + dy);
                        if nx < 0 || ny < 0 || nx >= wi || ny >= hi {
                            if dx <= 2 && dy <= 2 {
                                st.border[i] = 1;
                                break 'cave;
                            }
                            continue;
                        }
                        let r2 = reg[(ny * wi + nx) as usize];
                        if r2 == reg[i] {
                            continue;
                        }
                        // (the third tile only toward another region, and only from one side: 2 + 3 = 5 between them)
                        if if r2 < 0 { dx.abs() <= 2 && dy.abs() <= 2 } else { true } {
                            st.border[i] = 1;
                            break 'cave;
                        }
                    }
                }
            }
        }
    } else if bp.kind == DimKind::Overworld {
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
    if any_blocky {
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
        // (the TS also marks these tiles in a `tower` array it never reads again)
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
                    for y in y0..y0 + 4 {
                        for x in x0..x0 + 4 {
                            if reg[y * w + x] == k as i16 {
                                st.border[y * w + x] = 1;
                            }
                        }
                    }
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
    for i in 0..n {
        if reg[i] < 0 {
            continue;
        }
        let r = reg[i] as usize;
        if st.border[i] == 0 && comp[i] != best[r] {
            st.border[i] = 1;
        }
        if st.border[i] == 0 {
            st.interior[r].push(i);
        }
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
    let cave_top = math::max_n(&regions.iter().map(|r| r.elev).collect::<Vec<_>>()) + 1.0;
    for i in 0..n {
        let r = reg[i];
        st.dim.region[i] = r;
        if r < 0 {
            st.dim.ground[i] = T::VOID;
            if bp.kind != DimKind::Overworld {
                continue;
            }
            // outside the land: whatever filler region this screen belongs to
            let kind = bp.fill.as_ref().map_or(FILL::OCEAN, |f| f.kind[scr[i]]);
            st.fill_at[i] = bp.fill.as_ref().map_or(-1, |f| f.of[scr[i]]);
            if kind == FILL::RANGE {
                let peak = value_noise(f64::from(jsnum::conv::xor(seed, f64::from(0x99))), (i % w) as f64 / 5.0, (i / w) as f64 / 5.0);
                // one height for the whole range (a wall needs room; a height of its own for every tile is a
                // jumble of walls): the peaks are snow on the same rock
                st.dim.elev[i] = 4;
                st.dim.ground[i] = if peak > 0.55 { T::SNOW } else { T::STONE };
                if st.rng.chance(0.1) {
                    st.dim.deco[i] = D::ROCK;
                }
            } else if kind == FILL::THICKET {
                // a wall of trees nobody gets through
                st.dim.elev[i] = 1;
                st.dim.ground[i] = T::GRASS;
                st.dim.deco[i] = if st.rng.chance(0.3) { D::PINE } else { D::TREE };
            } else if kind == FILL::WASTES {
                st.dim.elev[i] = 1;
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
            }
            continue;
        }
        let region = &regions[r as usize];
        let sty = style_of(&region.biome);
        st.dim.elev[i] = jsnum::to_i8(region.elev);
        st.dim.ground[i] = sty.ground;
        if st.river[i] != 0 {
            let sg = &st.segs[st.river[i] as usize - 1];
            st.dim.ground[i] = if sg.lava { T::LAVA } else { T::WATER };
            st.dim.elev[i] = jsnum::to_i8(sg.level);
            continue;
        }
        st.flow[i] = 0;
        if st.border[i] == 0 {
            st.dim.solid[i] = 0;
            continue;
        }
        if let Some(rg) = sty.rim_ground {
            st.dim.ground[i] = rg;
            // (cave walls stand at one height all through a cave, above its highest floor: two regions' walls
            // side by side are then one wall, deep enough for a full face on either side)
            if rg == T::CAVEWALL {
                st.dim.elev[i] = jsnum::to_i8(cave_top);
            }
            // (corner towers are part of the wall, at its height: a tower a level higher would be a raised
            // place of its own, too small to carry walls)
            if let Some(rise) = sty.rim_rise.filter(|&x| x != 0.0) {
                st.dim.elev[i] = jsnum::to_i8(region.elev + rise);
            }
            if content::is_void(rg) {
                st.dim.region[i] = -1; // sky islands simply end
            }
        } else {
            st.dim.deco[i] = st.rng.pick_opt(sty.rim).copied().unwrap_or(0);
        }
    }
    if !st.segs.is_empty() {
        st.dim.flow = Some(st.flow.clone());
    }
    st
}

/// A way cut through two rims: where it starts and ends, the tiles cut, its direction, and the open
/// ground beside it that is walled up.
struct Cand {
    pa: usize,
    pb: usize,
    path: Vec<usize>,
    d: usize,
    walls: Vec<usize>,
}

/// Carve one gated opening per region edge: a straight, one-tile-wide cut through both rims.
pub fn carve_openings(ctx: &mut Ctx, st: &mut ST, drop: &mut dyn FnMut(&mut Ctx, &str)) {
    let (w, h) = (st.w, st.h);
    let (wi, hi) = (w as i64, h as i64);
    let mut carved = U8a::new(w * h);
    let openings = st.bp(ctx).openings.clone();
    for op in &openings {
        let mut cands: Vec<Cand> = Vec::new();
        // First look for a cut whose sides are already solid. If the border runs too diagonally for
        // that, accept a cut with open ground beside it and wall that ground up.
        for force in [false, true] {
            if !cands.is_empty() {
                break;
            }
            for &i in &st.interior[op.a] {
                if st.reserved[i] != 0 {
                    continue;
                }
                let (x, y) = ((i % w) as i64, (i / w) as i64);
                for (dx, dy) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                    let mut path: Vec<usize> = Vec::new();
                    let mut walls: Vec<usize> = Vec::new();
                    let (mut cx, mut cy) = (x + dx, y + dy);
                    let mut ok = true;
                    let mut seen_b = false;
                    while ok && path.len() < 12 {
                        if cx < 1 || cy < 1 || cx >= wi - 1 || cy >= hi - 1 {
                            ok = false;
                            break;
                        }
                        let j = (cy * wi + cx) as usize;
                        let rj = st.owner[j];
                        if st.border[j] == 0 {
                            ok = rj == op.b as i16 && path.len() >= 2 && seen_b && st.reserved[j] == 0;
                            break;
                        }
                        if rj == op.b as i16 {
                            seen_b = true;
                        } else if rj != op.a as i16 || seen_b {
                            ok = false;
                            break;
                        }
                        // both sides of the cut must stay solid, or the gate could be walked around
                        let l = ((cy + dx) * wi + cx + dy) as usize;
                        let r2 = ((cy - dx) * wi + cx - dy) as usize;
                        if carved[l] != 0 || carved[r2] != 0 || carved[j] != 0 {
                            ok = false;
                            break;
                        }
                        for side in [l, r2] {
                            if st.border[side] != 0 {
                                continue;
                            }
                            if !force || st.reserved[side] != 0 || (st.owner[side] != op.a as i16 && st.owner[side] != op.b as i16) {
                                ok = false;
                                break;
                            }
                            walls.push(side);
                        }
                        if !ok {
                            break;
                        }
                        path.push(j);
                        cx += dx;
                        cy += dy;
                    }
                    if ok && path.len() >= 2 && path.len() < 12 && st.border[(cy * wi + cx) as usize] == 0 {
                        let d = if dy != 0 {
                            if dy > 0 {
                                2
                            } else {
                                0
                            }
                        } else if dx > 0 {
                            1
                        } else {
                            3
                        };
                        cands.push(Cand { pa: i, pb: (cy * wi + cx) as usize, path, walls, d });
                    }
                }
            }
        }
        if cands.is_empty() && op.optional == Some(true) {
            drop(ctx, &op.edge_id);
            continue;
        }
        let bp = &ctx.stacks[st.si];
        if cands.is_empty() {
            st.problems.push(format!("no room for {} between {} and {}", op.label, bp.regions[op.a].name, bp.regions[op.b].name));
            continue;
        }
        let min = cands.iter().map(|c| c.path.len()).min().unwrap();
        cands.retain(|k| k.path.len() <= min + 1);
        let fewest = cands.iter().map(|k| k.walls.len()).min().unwrap();
        cands.retain(|k| k.walls.len() == fewest);
        // a way through goes through a straight stretch of wall where there is one: an outward corner
        // of raised ground within reach of it could not be cut at 45 degrees (the way would be in its
        // diagonal's place), and would stay square
        let dim = &st.dim;
        let turns = |k: &Cand| -> usize {
            let mut m = 0;
            let mut seen = std::collections::HashSet::new(); // (only asked, never iterated)
            for &j in std::iter::once(&k.pa).chain(k.path.iter()).chain(std::iter::once(&k.pb)) {
                let (jx, jy) = (j % w, j / w);
                for yy in jy.saturating_sub(3).max(1)..=(h - 2).min(jy + 3) {
                    for xx in jx.saturating_sub(3).max(1)..=(w - 2).min(jx + 3) {
                        let t = yy * w + xx;
                        if !seen.insert(t) {
                            continue;
                        }
                        let e = dim.elev[t];
                        if (dim.elev[t - 1] < e || dim.elev[t + 1] < e) && (dim.elev[t - w] < e || dim.elev[t + w] < e) {
                            m += 1;
                        }
                    }
                }
            }
            m
        };
        if cands.len() > 1 {
            let tv: Vec<usize> = cands.iter().map(turns).collect();
            let least = *tv.iter().min().unwrap();
            let mut k = 0;
            cands.retain(|_| {
                k += 1;
                tv[k - 1] == least
            });
        }
        let c = st.rng.pick(&cands);
        let ra = &bp.regions[op.a];
        let rb = &bp.regions[op.b];
        for &t in &c.walls {
            st.border[t] = 1;
            st.dim.solid[t] = 1;
            let owner = &bp.regions[st.owner[t] as usize];
            let sty = style_of(&owner.biome);
            if let Some(rise) = sty.rim_rise.filter(|&x| x != 0.0) {
                st.dim.ground[t] = sty.rim_ground.unwrap();
                st.dim.elev[t] = jsnum::to_i8(owner.elev + rise);
            } else {
                st.dim.deco[t] = sty.rim.first().copied().unwrap_or(D::ROCK);
            }
        }
        let mut last_a = 0;
        for (k, &j) in c.path.iter().enumerate() {
            let in_a = st.owner[j] == op.a as i16;
            let side = if in_a { ra } else { rb };
            if in_a {
                last_a = k;
            }
            carved[j] = 1;
            st.dim.solid[j] = 0;
            st.dim.deco[j] = D::NONE;
            st.dim.region[j] = st.owner[j];
            st.dim.elev[j] = jsnum::to_i8(side.elev);
            if st.river[j] != 0 {
                st.bridge[j] = 1; // a bridge deck: walkers cross above, swimmers pass below
            }
            // (the deck begins where the water does: a tile of the higher bank with the river below it on
            // either side is deck already, not a path along a bare edge)
            let across = if c.d == 0 || c.d == 2 { 1 } else { w };
            let over_water = [j - across, j + across].iter().any(|&t| st.river[t] != 0 && f64::from(st.dim.elev[t]) < side.elev);
            st.dim.ground[j] = if op.gate == GateKind::Water {
                T::WATER
            } else if st.river[j] != 0 || over_water || bp.kind == DimKind::Sky {
                T::PLANK
            } else if bp.kind == DimKind::Underworld {
                T::CAVE
            } else {
                T::PATH
            };
        }
        let dir = [Dir::N, Dir::E, Dir::S, Dir::W][c.d];
        // A way between two levels through a cliff that faces south becomes an opening in that cliff: a
        // notch two (or one) tiles wider than the way on either side, floored at the lower level, with a
        // flight of stairs as wide across its back. The gate stands one tile wide in the lower region's
        // rim in front of it (moved there from the higher rim when the way is cut from above).
        let climb = ra.elev != rb.elev && op.one_way != Some(true) && last_a + 1 < c.path.len();
        let mut wide: Option<Vec<usize>> = None;
        let mut gate = c.path[last_a];
        let (pa, pb) = (c.pa, c.pb);
        let path = c.path.clone();
        if climb && c.d == 0 && rb.elev > ra.elev {
            wide = open_cliff(st, &rb.biome, &path[last_a + 1..], op.b, ra.elev, &mut carved);
        } else if climb && c.d == 2 && ra.elev > rb.elev {
            let rows: Vec<usize> = path[..=last_a].iter().rev().copied().collect();
            wide = open_cliff(st, &ra.biome, &rows, op.a, rb.elev, &mut carved);
            if wide.is_some() {
                gate = path[last_a + 1];
            }
        }
        st.barriers.set(gate, op.edge_id.clone());
        let mut o = map_obj(format!("g.{}", op.edge_id), if op.one_way == Some(true) { ObjKind::Ledge } else { ObjKind::Gate }, gate % w, gate / w, op.label.clone());
        o.gate = Some(op.gate);
        o.req = Some(op.req.clone());
        o.edge_id = Some(op.edge_id.clone());
        o.dir = Some(dir);
        st.dim.objects.push(o);
        if let Some(wide) = wide {
            for (k, &t) in wide.iter().enumerate() {
                let id = format!("s.{}{}", op.edge_id, if k > 0 { format!(".{k}") } else { String::new() });
                let mut s = map_obj(id, ObjKind::Stairs, t % w, t / w, "Stairs");
                s.dir = Some(dir);
                st.dim.objects.push(s);
            }
        } else if climb {
            let s = path[last_a + 1];
            let mut o = map_obj(format!("s.{}", op.edge_id), ObjKind::Stairs, s % w, s / w, "Stairs");
            o.dir = Some(dir);
            st.dim.objects.push(o);
        }
        for m in [pa, pb] {
            let (mx, my) = (m % w, m / w);
            for yy in my - 1..=my + 1 {
                for xx in mx - 1..=mx + 1 {
                    st.reserved[yy * w + xx] = 1;
                }
            }
        }
        st.mouths[op.a].push(pa);
        st.mouths[op.b].push(pb);
    }
}

/// Widen the cut through region b's rim (the tiles of `rows`, from the lower side northward) into an
/// opening in its cliff: the cut and two (or one) tiles either side of it lowered to the lower
/// region's level, and across its back, on b's open ground right behind the rim, a flight of stairs
/// as wide. Only where the rim is solid all round the opening and b's open ground lies behind it, so
/// the opening is closed on its sides and leads nowhere but up. Returns the stair tiles (the middle
/// one first), or null. (`biome`: region b's.)
fn open_cliff(st: &mut ST, biome: &str, rows: &[usize], b: usize, low_elev: f64, carved: &mut U8a) -> Option<Vec<usize>> {
    let w = st.w as i64;
    if rows.is_empty() {
        return None;
    }
    let ground = style_of(biome).ground;
    let b16 = b as i16;
    let back = rows[rows.len() - 1] as i64 - w;
    for half in [2i64, 1] {
        let mut ok = true;
        {
            let dim = &st.dim;
            let rim = |t: i64| get(&st.owner, t) == Some(b16) && truthy(&st.border, t) && truthy(&dim.solid, t) && !truthy(carved, t) && !truthy(&st.reserved, t) && !truthy(&st.river, t) && !(t >= 0 && st.barriers.has(&(t as usize)));
            for &j in rows {
                let j = j as i64;
                let mut k = 1;
                while k <= half && ok {
                    if !rim(j - k) || !rim(j + k) {
                        ok = false;
                    }
                    k += 1;
                }
                // (closed on both sides)
                if ok && (!truthy(&dim.solid, j - half - 1) || !truthy(&dim.solid, j + half + 1)) {
                    ok = false;
                }
                if !ok {
                    break;
                }
            }
            let mut k = -half;
            while k <= half && ok {
                let t = back + k;
                if truthy(&dim.solid, t) || truthy(&st.border, t) || get(&st.owner, t) != Some(b16) || truthy(&st.river, t) || (t >= 0 && st.barriers.has(&(t as usize))) {
                    ok = false;
                }
                k += 1;
            }
        }
        if !ok {
            continue;
        }
        for &j in rows {
            for k in -half..=half {
                let t = (j as i64 + k) as usize;
                carved[t] = 1;
                st.reserved[t] = 1;
                st.dim.solid[t] = 0;
                st.dim.deco[t] = D::NONE;
                st.dim.region[t] = b16;
                if k != 0 {
                    st.dim.ground[t] = ground;
                }
                st.dim.elev[t] = jsnum::to_i8(low_elev);
            }
        }
        for k in -half..=half {
            st.reserved[(back + k) as usize] = 1;
        }
        let mut out = vec![back as usize];
        for k in 1..=half {
            out.push((back - k) as usize);
            out.push((back + k) as usize);
        }
        return Some(out);
    }
    None
}
