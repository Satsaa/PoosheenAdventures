//! What test-render.ts counts on one world: its terrain composed as the renderer composes it
//! (`buildStatic` on the atlas), and the pieces checked against the rules for walls, diagonals and
//! water. (The `SPECK` and `BODY` printouts, debugging aids, are left out.)

use bake::AssetSheet;
use content::{tile, T};
use pcore::types::{DimKind, Dimension, World};
use render::compose::{build_static, layout, FLOATS};
use render::terrain::compute_ve;
use render::terrain_art::{ArtMask, Drawn};
use shape::shape::{wall_cut_at, field_of, kind_at, lift_at, lows_of, over_info, surface, thin_at, Field, KIND};
use std::collections::{HashMap, HashSet};

macro_rules! tot {
    ($($f:ident),* $(,)?) => {
        /// the TS `tot` counters
        #[derive(Clone, Copy, Default)]
        pub struct Tot { $(pub $f: f64,)* }
        impl Tot {
            pub fn add(&mut self, o: &Tot) { $(self.$f += o.$f;)* }
        }
    };
}

tot!(
    wall_tiles, wall_baked, wall_live, face_fog_own, face_fog_lower, cut_tiles, cut_with_half, corners, corners_cut, shore_corners, shore_diag, rigid_shores, rigid_square, jambs, jambs_cut, narrow, narrow_cut, specks,
    specks_void, shore_pairs, shore_flush, shore_wall, bodies, bodies_flush, bodies_enclosed, water_steps, waterfall_steps, river_seams, crossings, trenches,
    art_steps, art_steps_walled,
);

/// One world's counts: `tot`, the corners by kind of map (`all`, `uncut`, in first-seen order) and
/// the wall frame, fog and shoreline counts.
#[derive(Default)]
pub struct WorldTot {
    pub tot: Tot,
    pub all: Vec<(String, f64)>,
    pub uncut: Vec<(String, f64)>,
}

pub fn bump(m: &mut Vec<(String, f64)>, k: &str, n: f64) {
    match m.iter_mut().find(|e| e.0 == k) {
        Some(e) => e.1 += n,
        None => m.push((k.to_string(), n)),
    }
}

/// `f.y * 65536 + f.x` as a set key (SameValueZero: -0 is 0)
fn key(v: f64) -> u64 {
    (v + 0.0).to_bits()
}

fn frames_of(sheet: &AssetSheet, prefix: &str) -> HashSet<u64> {
    sheet.frames.iter().filter(|(k, _)| k.starts_with(prefix)).flat_map(|(_, fs)| fs.iter().map(|f| key(f.y * 65536.0 + f.x))).collect()
}

/// The baked terrain tiles of a dimension that has them, as the renderer reads them: who draws each
/// tile (`ArtMask`) and the native landform under it (`pterrain::art::Layer`).
struct Art {
    layer: pterrain::art::Layer,
    mask: ArtMask,
}

impl Art {
    fn of(dim: &Dimension) -> Option<Self> {
        let bytes = dim.terrain_tiles.as_ref()?;
        let layer = pterrain::art::Layer::decode(bytes).unwrap_or_else(|e| panic!("{}: baked terrain tiles: {e}", dim.name));
        assert_eq!((layer.w(), layer.h()), (dim.w, dim.h), "{}: baked terrain tiles cover the map", dim.name);
        Some(Self { layer, mask: ArtMask::of(dim) })
    }
    fn recipe(&self, i: i64) -> &pterrain::art::Recipe {
        self.layer.recipe(self.layer.tile_id(i as usize))
    }
    /// the art, not the composer, draws this tile's faces and corners
    fn draws(&self, i: i64) -> bool {
        self.mask.at(i as usize) != Drawn::All
    }
    /// a tile with any part of a native cliff face
    fn wall(&self, i: i64) -> bool {
        self.recipe(i).tile.sectors.iter().any(|s| s.wall)
    }
    /// a cliff face of the tile turned 45 degrees (its facing is diagonal: `'NE'`, `'SW'`, ...)
    fn diagonal(&self, i: i64) -> bool {
        self.recipe(i).tile.sectors.iter().any(|s| s.wall && s.nx != 0 && s.ny != 0)
    }
    /// the art paints water on the neighbour `(dx, dy)` of tile i (its 3x3 materials: water first)
    fn wet(&self, i: i64, dx: i64, dy: i64) -> bool {
        let c = self.recipe(i).art.edges[(4 + dx + 3 * dy) as usize];
        c > 0 && c < pterrain::art::LAND_START
    }
    fn wet_corner(&self, tile: usize, dir: usize) -> bool {
        use pterrain::art::info;
        let (_, texels) = self.layer.bake_tile_info(self.layer.tile_id(tile), 16, 0);
        let class = |pixel: usize| info::decode([texels[2 * pixel], texels[2 * pixel + 1]]).0;
        let corner = [15, 255, 240, 0][dir]; // NE, SE, SW, NW
        (info::STILL..=info::IMPACT).contains(&class(corner)) && class(8 * 16 + 8) == info::GROUND
    }
}

fn liquid(g: u8) -> bool {
    tile(g).liquid
}

/// The map's grounds as the composer draws them: an open ground (open sky) is drawn as nothing, its
/// border the ground's beside it (`content::Edges::void`, checked by the edges suite), so here it is
/// the void, never water with a shore.
fn drawn_grounds(dim: &Dimension) -> Vec<u8> {
    dim.ground.iter().map(|&g| if tile(g).open { T::VOID } else { g }).collect()
}

fn kind_name(k: DimKind) -> String {
    super::name_of(&k)
}

/// Compose on the same immutable game atlas used by the renderer.
pub fn measure(world: &World, sheet: &AssetSheet) -> WorldTot {
    let mut out = WorldTot::default();
    for dim in &world.dims { measure_dim(dim,sheet,&mut out); }
    out
}

fn measure_dim(dim: &Dimension, sheet: &AssetSheet, out: &mut WorldTot) {
    let tot = &mut out.tot;
    let (w, h) = (dim.w as i64, dim.h as i64);
    let n = w * h;
    let ve = compute_ve(dim);
    let lay = layout(dim, &ve.ve, ve.void_elev);
    let st = build_static(dim, &lay, sheet, 1.0, None, None);
    let art = Art::of(dim);
    let art_draws = |i: i64| art.as_ref().is_some_and(|a| a.draws(i));

    let dg = frames_of(sheet, "dg:");
    let lkind = lay.kind.as_ref().expect("the layout's kinds");
    let g = &drawn_grounds(dim);
    let lift = |i: i64| lift_at(dim, i as usize);
    let cut = |i: i64| dim.cut.as_ref().is_some_and(|c| c[i as usize] != 0);
    let mut wall_at: HashMap<i64, [f64; 2]> = HashMap::new();
    let field = Field::of_arrays(w as i32, h as i32, &lay.lift_px, lkind, lay.walls.unwrap());
    let fits = lay.fits.as_ref().unwrap();
    let mut half_at = HashSet::new();
    let mut ground_frames: HashMap<u64,u8> = content::GROUND_IDS.iter().flat_map(|&g| {
        sheet.frames[&format!("g:{g}")].iter().map(move |fr| (key(fr.y*65536.0 + fr.x), g))
    }).collect();
    for (name, frames) in &sheet.frames {
        if name.starts_with("stairs:") {
            for fr in frames { ground_frames.insert(key(fr.y*65536.0 + fr.x), T::STAIRS); }
        }
    }
    let mut wall_shapes = HashSet::new();
    let mut cut_cells = HashSet::new();
    for (name,frames) in &sheet.frames {
        if !name.starts_with("wall:") { continue; }
        for (variant, f) in frames.iter().enumerate() {
            wall_shapes.insert((key(f.y*65536.+f.x),variant));
            if variant >= 24 || f.w != 32. { continue; }
            for y in (0..f.h as usize).step_by(16) {
                for x in (0..f.w as usize).step_by(16) {
                    cut_cells.insert((key((f.y+y as f64*f.s)*65536.+f.x+x as f64*f.s),variant));
                }
            }
        }
    }
    let mut bases = vec![T::VOID;n as usize];
    let mut dry_wedges = vec![0u8;n as usize];
    let f = &st.inst.f;
    for k in 0..st.inst.n {
        let o = k * FLOATS;
        let v = |q: usize| f64::from(f[o + q]);
        let x = (v(0) / 16.0 + 0.5).floor();
        let y = ((v(1) - lay.top) / 16.0 + 0.5).floor();
        if x < 0.0 || y < 0.0 || x >= dim.w as f64 || y >= dim.h as f64 { continue; }
        let t = (y * dim.w as f64 + x) as i64;
        let wall_flag = f64::from(render::compose::auto::WALLFACE);
        let wall_flags = v(11) - wall_flag;
        if (0.0..f64::from(4 << 15)).contains(&wall_flags) {
            let ends = (wall_flags as usize) >> 15;
            let chart = (v(15).abs() as usize) >> 22;
            let tall = usize::from(v(15) < 0.);
            let joined = usize::from(v(7) < 0.);
            let rotation = ((v(15).abs() as usize) >> 20) & 3;
            let shape = if chart >= 2 && tall != 0 { 24 + chart - 2 + 2*(rotation % 2) }
                else if ends == 0 { chart + 4*tall + 6*joined }
                else { 12 + (ends-1)*4 + tall + 2*joined };
            let origin = key((v(5)%8192.)*65536.+(v(4)%8192.));
            let origins = if v(2) < 0. { &cut_cells } else { &wall_shapes };
            if origins.contains(&(origin, shape)) {
                wall_at.insert(t,[v(9)%4096.,v(10)%4096.]);
            } else {tot.wall_live+=1.0;}
            continue;
        }
        if v(6) == -3.0 { tot.wall_live+=1.0; }
        if v(2) != 16.0 || v(3) != 16.0 {continue;}
        if let Some(&material) = ground_frames.get(&key(v(5)*65536.0 + v(4))) {
            if bases[t as usize] == T::VOID { bases[t as usize] = material; }
            if v(6) <= -4.0 && v(7) >= 0.0 && ((-4.0-v(6)) as i32 >> 12) & 3 == 0 && !liquid(material) {
                let receiver = (-4.0-v(6)) as u32 >> 20;
                dry_wedges[t as usize] |= ((v(7) as u32 >> 4) & receiver & 15) as u8;
            }
        }
        if v(6) >= 0.0 && dg.contains(&key(v(7) * 65536.0 + v(6))) && (v(9) != x || v(10) != y) {
            half_at.insert(t);
        }
    }
    for i in 0..n {
        let (x, y) = (i % w, i / w);
        let l = lift(i);
        let k = lkind[i as usize];
        // Each visible slope requires an authored wall frame. The flat low half of a cut belongs to its ground.
        // (Where the baked terrain art draws the tile, its faces are the landform's, checked below;
        // a flight of steps is drawn flat, as its treads, never as a face.)
        if k & KIND::SLOPED != 0 && k & 3 == 0 && !art_draws(i) && dim.ground[i as usize] != T::STAIRS {
            if !wall_at.contains_key(&i) {
                let j = i as usize;
                let lows = lows_of(&field, x as i32, y as i32);
                let (sx, sy) = (f64::from(fits[2*j])/255.0, f64::from(fits[2*j+1])/255.0);
                let top = f64::from(lay.lift_px[j]);
                if (0..16).any(|py| (0..16).any(|px| {
                    let sample = over_info(top, &lows, f64::from(px)+0.5, f64::from(py)+0.5, sx, sy);
                    sample.h > sample.low_l + 0.0001 && sample.h < top - 0.0001
                })) {
                    tot.wall_live += 1.0;
                }
            }
            if let Some(at) = wall_at.get(&i) {
                tot.wall_baked += 1.0;
                let j = at[1] * dim.w as f64 + at[0];
                let lj = if j >= 0.0 && j < n as f64 && j.fract() == 0.0 { lift(j as i64) } else { f64::NAN };
                if j != i as f64 && lj < l {
                    tot.face_fog_lower += 1.0;
                } else {
                    tot.face_fog_own += 1.0;
                }
            }
        }
        // ---- 45 degrees, walls: every outward corner of ground whose kind of wall is cut
        let iu = i as usize;
        if dim.solid[iu] != 0 && kind_at(dim, iu) & 3 == 0 && wall_cut_at(dim, iu) {
            // a corner at a gap one tile wide is the jamb of a doorway or a gateway, and those stay upright
            let jamb = [1, -1, w, -w].iter().any(|d| {
                let (t, u) = (i + d, i + 2 * d);
                t >= 0 && u >= 0 && t < n && u < n && g[t as usize] != T::VOID && lift(t) < l && g[u as usize] != T::VOID && lift(u) >= l
            });
            if jamb {
                tot.jambs += 1.0;
                if cut(i) {
                    tot.jambs_cut += 1.0;
                }
            } else if thin_at(dim, iu, 1.0) {
                // raised ground no wider there than its walls and one tile of top: diagonals would leave the top no whole tile
                tot.narrow += 1.0;
                if cut(i) {
                    tot.narrow_cut += 1.0;
                }
            } else {
                tot.corners += 1.0;
                let kn = kind_name(dim.kind);
                bump(&mut out.all, &kn, 1.0);
                // (a corner the art draws is cut where the landform's own cliff turns 45 degrees there)
                let art_cut = art.as_ref().is_some_and(|a| a.draws(i) && a.diagonal(i));
                if cut(i) || art_cut {
                    tot.corners_cut += 1.0;
                } else {
                    bump(&mut out.uncut, &kn, 1.0);
                }
            }
        }
        if cut(i) && dim.solid[iu] != 0 {
            tot.cut_tiles += 1.0;
            if half_at.contains(&i) {
                tot.cut_with_half += 1.0;
            }
        }
        // ---- 45 degrees, ground: land with water on its own level on two sides that meet (and land on the other two)
        if !liquid(g[iu]) && g[iu] != T::VOID && x > 0 && y > 0 && x < w - 1 && y < h - 1 {
            let wet = |j: i64| liquid(g[j as usize]) && lift(j) == l;
            let dry = |j: i64| !liquid(g[j as usize]) && g[j as usize] != T::VOID;
            for (dir,[a,b,c,d]) in [[i-w,i+1,i+w,i-1],[i+1,i+w,i-1,i-w],[i+w,i-1,i-w,i+1],[i-1,i-w,i+1,i+w]].into_iter().enumerate() {
                if wet(a) && wet(b) && g[a as usize] == g[b as usize] && dry(c) && dry(d) {
                    let cliff_stair = art.as_ref().is_some_and(|t| t.mask.at(iu) == Drawn::Art && t.recipe(i).stairs.is_some());
                    if tile(g[iu]).prio < 0.0 && !cliff_stair {
                        tot.rigid_shores += 1.0;
                        if bases[iu] == g[iu] && dry_wedges[iu] == 0 { tot.rigid_square += 1.0; }
                    } else {
                        tot.shore_corners += 1.0;
                        let land = 15 ^ ((1<<dir) | (1<<((dir+1)%4)));
                        // (on a tile the art draws, its shore is the art's: a waterline across the tile
                        // between the two wet sides, where the art's water is the game's on every side)
                        let art_shore = art.as_ref().is_some_and(|t| {
                            t.mask.at(iu) == Drawn::Art
                                && (!cliff_stair || t.wet_corner(iu, dir))
                                && !t.wet(i, 0, 0)
                                && [a, b, c, d].iter().all(|&j| {
                                    let native_water = t.wet(i, j % w - x, j / w - y);
                                    if native_water && g[j as usize] == T::PLANK && t.mask.at(j as usize) == Drawn::Top {
                                        // A pier covers the water beside the beach. Check the actual beach
                                        // texels where the two exposed wet sides meet and at its dry centre.
                                        t.wet_corner(iu, dir)
                                    } else {
                                        native_water == liquid(g[j as usize])
                                    }
                                })
                        });
                        if (bases[iu] == g[a as usize] && dry_wedges[iu] == land) || art_shore { tot.shore_diag += 1.0; }
                    }
                    break;
                }
            }
        }
    }
    if let Some(a) = &art {
        art_steps(dim, a, tot);
    }
    specks(dim, lkind, tot);
    water(dim, tot);
    for i in 0..n as usize {
        if lkind[i] & KIND::SLOPED != 0 && lkind[i] & 3 == 0 && dim.solid[i] != 0 {
            tot.wall_tiles += 1.0;
        }
    }
}

/// Steps on ground the art draws: the native landform separates two storeys by at least one tile of
/// cliff face, so every step between two tiles whose upper side the art draws has a cliff tile on
/// one side or the other (`Native::wall`). One without is a height step drawn with no face at all.
/// (Water steps are the water's business, and a deck has no wall under it.)
fn art_steps(dim: &Dimension, art: &Art, tot: &mut Tot) {
    let (w, n) = (dim.w as i64, (dim.w * dim.h) as i64);
    let g = |i: i64| dim.ground[i as usize];
    for i in 0..n {
        for j in [if (i + 1) % w != 0 { i + 1 } else { n }, i + w] {
            if j >= n || g(i) == T::VOID || g(j) == T::VOID || dim.elev[i as usize] == dim.elev[j as usize] {
                continue;
            }
            let (hi, lo) = if dim.elev[i as usize] > dim.elev[j as usize] { (i, j) } else { (j, i) };
            if !art.draws(hi) || liquid(g(hi)) || tile(g(hi)).bridge {
                continue;
            }
            tot.art_steps += 1.0;
            if art.wall(hi) || art.wall(lo) {
                tot.art_steps_walled += 1.0;
            } else {
                tot.wall_live += 1.0;
            }
        }
    }
}

/// specks: a patch of top smaller than a tile, cut off from any ground one can stand on
fn specks(dim: &Dimension, lkind: &[u8], tot: &mut Tot) {
    let (w, h) = (dim.w, dim.h);
    let (w4, h4) = (w * 4, h * 4);
    let f = field_of(dim);
    let mut top = vec![-1i16; w4 * h4];
    let mut walk = vec![0u8; w4 * h4];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let k = kind_at(dim, i);
            if k & 3 != 0 {
                continue;
            }
            let l = lift_at(dim, i);
            for b in 0..4 {
                for a2 in 0..4 {
                    let q = (y * 4 + b) * w4 + x * 4 + a2;
                    if k & KIND::WALK != 0 {
                        top[q] = l as i16;
                        walk[q] = 1;
                    } else if lkind[i] & KIND::SLOPED == 0 || surface(&f, x as i32, y as i32, (a2 * 4 + 2) as f64, (b * 4 + 2) as f64) >= l - 0.3 {
                        top[q] = l as i16;
                    }
                }
            }
        }
    }
    let mut seen = vec![false; w4 * h4];
    for s0 in 0..w4 * h4 {
        if seen[s0] || top[s0] < 0 {
            continue;
        }
        let mut q = vec![s0];
        seen[s0] = true;
        let (mut has_walk, mut edge, mut by_void) = (false, false, false);
        let mut k = 0;
        while k < q.len() {
            let c = q[k];
            k += 1;
            let (x, y) = (c % w4, c / w4);
            if walk[c] != 0 {
                has_walk = true;
            }
            if x < 8 || y < 8 || x >= w4 - 8 || y >= h4 - 8 {
                edge = true;
            }
            let c = c as i64;
            let (w4i, n4) = (w4 as i64, (w4 * h4) as i64);
            for t in [if x > 0 { c - 1 } else { -1 }, if x < w4 - 1 { c + 1 } else { -1 }, c - w4i, c + w4i] {
                if t < 0 || t >= n4 {
                    continue;
                }
                let t = t as usize;
                if dim.ground[((t / w4) >> 2) * w + ((t % w4) >> 2)] == T::VOID {
                    by_void = true;
                }
                if !seen[t] && top[t] == top[s0] {
                    seen[t] = true;
                    q.push(t);
                }
            }
        }
        if !has_walk && !edge && q.len() < 16 {
            if by_void {
                tot.specks_void += 1.0;
            } else {
                tot.specks += 1.0;
            }
        }
    }
}

/// water lies on the level of the land beside it; no trench from bank to bank
fn water(dim: &Dimension, tot: &mut Tot) {
    let (w, n) = (dim.w as i64, (dim.w * dim.h) as i64);
    let grounds = drawn_grounds(dim);
    let g = |i: i64| grounds[i as usize];
    let lift = |i: i64| lift_at(dim, i as usize);
    let flow = |i: i64| dim.flow.as_ref().map_or(0, |f| f[i as usize]);
    let mut seen = vec![false; n as usize];
    for s0 in 0..n {
        if seen[s0 as usize] || !liquid(g(s0)) {
            continue;
        }
        let mut body = vec![s0];
        seen[s0 as usize] = true;
        let (mut flush, mut enclosed, mut shore) = (false, true, 0);
        let mut q = 0;
        while q < body.len() {
            let i = body[q];
            q += 1;
            let (x, li) = (i % w, lift(i));
            for j in [if x > 0 { i - 1 } else { -1 }, if x < w - 1 { i + 1 } else { -1 }, i - w, i + w] {
                if j < 0 || j >= n || g(j) == T::VOID {
                    continue;
                }
                if liquid(g(j)) {
                    if lift(j) != li {
                        if j > i {
                            tot.water_steps += 1.0;
                            if flow(i) != 0 || flow(j) != 0 {
                                tot.waterfall_steps += 1.0;
                            }
                            // a step that runs along the river (its two sides lie across the flow) is no waterfall: it is a wall in the water
                            let across = |f: u8| f > 0 && if j - i == 1 { f == 1 || f == 3 } else { f == 2 || f == 4 };
                            if across(flow(i)) && across(flow(j)) {
                                tot.river_seams += 1.0;
                            }
                        }
                        continue;
                    }
                    if !seen[j as usize] {
                        seen[j as usize] = true;
                        body.push(j);
                    }
                    continue;
                }
                shore += 1;
                tot.shore_pairs += 1.0;
                let dl = lift(j) - li;
                enclosed &= dl > 0.0;
                if dl == 0.0 {
                    tot.shore_flush += 1.0;
                    flush = true;
                } else if dl > 0.0 {
                    tot.shore_wall += 1.0;
                }
            }
        }
        if shore > 0 {
            tot.bodies += 1.0;
            if flush {
                tot.bodies_flush += 1.0;
            } else if enclosed {
                tot.bodies_enclosed += 1.0;
            }
        }
    }
    // ---- no trench: from bank to bank, water lies on the level of the lower bank
    for i in 0..n {
        if liquid(g(i)) || g(i) == T::VOID {
            continue;
        }
        for d in [1, w] {
            let (mut j, mut k) = (i + d, 0);
            if j >= n || (d == 1 && j % w == 0) || !liquid(g(j)) {
                continue;
            }
            let lw = lift(j);
            while k < 8 && j < n && (d != 1 || j % w != 0) && liquid(g(j)) && lift(j) == lw {
                j += d;
                k += 1;
            }
            if j >= n || (d == 1 && j % w == 0) || liquid(g(j)) || g(j) == T::VOID {
                continue;
            }
            tot.crossings += 1.0;
            if lift(i) > lw && lift(j) > lw {
                tot.trenches += 1.0;
            }
        }
    }
}
