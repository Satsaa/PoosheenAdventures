//! The pieces of the transition table (`content::transitions::Piece`) as the sheet keys they read,
//! and what is drawn where ground ends over something lower or past the map (`Relation::Void`,
//! `Relation::MapEdge`): the cloud's fringe over open sky, the faces going down into a pit, and the
//! mass past a map's edge. All of it lies off the ground's own tile, which is drawn whole
//! (`content::WHOLE_TILE`). The composer draws with these, and the coverage check (`cli test edges`)
//! asks for the same keys.

use crate::compose::{InstBuf, Layout, TileRect, P};
use crate::flat_material::phase;
use bake::drops::{cloud_billow_key, cloud_rim_key, pit_key, pit_side_key, PitSide, CLOUD_EDGE, PIT_LIP, PIT_ROWS};
use bake::Frame;
use content::{is_drop, pieces, rule, tile, Piece, Rule, TileIs, Underside};
use indexmap::IndexMap;
use pcore::types::Dimension;
use shape::cloud_edge::blob;

/// The sheet keys piece set `piece` reads for ground `g` (every one must be in the sheet).
pub fn piece_keys(piece: Piece, g: u8) -> Vec<String> {
    let face = format!("wall:{}", tile(g).face_ground.unwrap_or(g));
    match piece {
        Piece::WallFace => vec![face],
        Piece::StairFace => bake::index::stair_grounds().into_iter().flat_map(|f| std::iter::once(format!("stairs:{f}")).chain((0..8).map(move |k| format!("stairs-end:{f}:{}:{}", k / 2, k % 2)))).collect(),
        Piece::Rims => (0..4).flat_map(|c| [format!("w:{g}:oc{c}"), format!("w:{g}:ic{c}")]).collect(),
        Piece::CloudEdge => [CLOUD_EDGE.into(), cloud_rim_key(g)].into_iter().chain(tile(g).underside.map(|_| cloud_billow_key(g))).collect(),
        Piece::PitFace => vec![pit_key(g), pit_side_key(g)],
        Piece::Doorway => tile(g).doorway.map_or_else(Vec::new, bake::doorway::keys),
    }
}

/// Is the piece set seen on a boundary of ground `g` whose drops are `mask` (8 neighbours, as
/// `shape::boundary`), of which `open` are open (`content::TileDef::open`: nothing under them)? A
/// face going down into a pit is seen where the pit is below it on the screen; a wall's face fades
/// into the pit on every side of it (a flat floor ends beside and above a pit in its rim, and only
/// its south face falls), except over open sky, where there is nothing for a face to run down along
/// (`Drops::pit`).
pub fn seen(piece: Piece, g: u8, mask: u8, open: u8) -> bool {
    piece != Piece::PitFace || mask & 4 != 0 || tile(g).is == TileIs::Wall && mask & !open & (1 | 2 | 8) != 0
}

/// Which of the 8 neighbours of (x, y) are drops (`content::is_drop`); off the map is not.
pub fn drop_mask(ground_at: impl Fn(i64, i64) -> Option<u8>, x: i64, y: i64) -> u8 {
    shape::boundary::N8.iter().enumerate().fold(0, |m, (k, &(dx, dy))| if ground_at(x + i64::from(dx), y + i64::from(dy)).is_some_and(is_drop) { m | 1 << k } else { m })
}

/// Does ground `g` end over open sky in the cloud's fringe?
pub fn clouded(g: u8) -> bool {
    tile(g).edges.void == pieces(Piece::CloudEdge)
}

/// The grounds that hang a body below them where they end over open sky, each with its body.
pub fn bodies() -> impl Iterator<Item = (u8, &'static Underside)> {
    content::GROUND_IDS.iter().filter(|&&g| clouded(g)).filter_map(|&g| tile(g).underside.as_ref().map(|u| (g, u)))
}

/// Draws what lies over a drop, beside the ground that ends there.
pub struct Drops<'a> {
    atlas: &'a IndexMap<String, Vec<Frame>>,
}

impl<'a> Drops<'a> {
    pub fn new(atlas: &'a IndexMap<String, Vec<Frame>>) -> Self {
        Drops { atlas }
    }

    fn frame(&self, key: &str, i: usize) -> Option<Frame> {
        self.atlas.get(key).and_then(|fs| fs.get(i)).copied()
    }

    /// The cloud's fringe on open tile (x, y) at screen (px, py), bulging out of the cloud beside
    /// it: the cloud's ground through the fringe's mask, then its rim and the underside below it, at
    /// the cloud's lift. `ground_at` is the map's ground (None off it), `lift_at` its lift (px).
    #[allow(clippy::too_many_arguments)]
    pub fn cloud_fringe(&self, inst: &mut InstBuf, ground_at: impl Fn(i64, i64) -> Option<u8>, lift_at: impl Fn(i64, i64) -> f64, seed: f64, x: i64, y: i64, px: f64, py: f64) {
        let mut mask = 0u8;
        let mut cloud: Option<(u8, f64)> = None;
        for (k, &(dx, dy)) in shape::boundary::N8.iter().enumerate() {
            let (nx, ny) = (x + i64::from(dx), y + i64::from(dy));
            if let Some(g) = ground_at(nx, ny).filter(|&g| clouded(g)) {
                mask |= 1 << k;
                let l = lift_at(nx, ny);
                if cloud.is_none_or(|(_, cl)| l > cl) {
                    cloud = Some((g, l));
                }
            }
        }
        let (Some(b), Some((g, l))) = (blob(mask), cloud) else { return };
        let (xf, yf) = (x as f64, y as f64);
        if let (Some(m), Some(frames)) = (self.frame(CLOUD_EDGE, b), self.atlas.get(&format!("g:{g}"))) {
            let f = frames[phase(x, y, seed, frames.len())];
            inst.push(px, py, P, P, f.x, f.y, m.x, m.y, l / P, xf, yf, 0.0, 1.0, 1.0, 1.0, 1.0);
        }
        if let Some(f) = self.frame(&cloud_rim_key(g), b) {
            inst.push(px, py, P, P, f.x, f.y, -1.0, 0.0, l / P, xf, yf, 0.0, 1.0, 1.0, 1.0, 1.0);
        }
    }

    /// The body hanging over open tile (x, y) at screen (px, py) from the ground that ends over the
    /// sky above it (`content::Underside`, each ground's own): this tile's part of every billow that
    /// reaches it (`shape::cloud_body::over`), each at the lift of the tile it hangs from. Drawn
    /// before the tile's fringe, which bulges out over the top of it.
    pub fn cloud_body(&self, inst: &mut InstBuf, ground_at: impl Fn(i64, i64) -> Option<u8>, lift_at: impl Fn(i64, i64) -> f64, x: i64, y: i64, px: f64, py: f64) {
        for (g, body) in bodies() {
            self.body_of(inst, g, body, &ground_at, &lift_at, x, y, px, py);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn body_of(&self, inst: &mut InstBuf, g: u8, body: &Underside, ground_at: &impl Fn(i64, i64) -> Option<u8>, lift_at: &impl Fn(i64, i64) -> f64, x: i64, y: i64, px: f64, py: f64) {
        let cloud = |cx: i64, cy: i64| ground_at(cx, cy) == Some(g);
        let (x0, y0) = (x as f64 * P, y as f64 * P);
        let key = cloud_billow_key(g);
        for b in shape::cloud_body::over(body, &cloud, x, y) {
            let Some(f) = self.frame(&key, b.frame(body)) else { continue };
            // the billow's square, and the part of it on this tile
            let (s, h) = (b.size(body), b.size(body) / 2.0);
            let (bx, by) = (b.x - h, b.y - h);
            let (ax0, ay0) = (bx.max(x0), by.max(y0));
            let (ax1, ay1) = ((bx + s).min(x0 + P), (by + s).min(y0 + P));
            let k = f.w / s;
            let l = lift_at(b.from.0, b.from.1);
            inst.push(px + ax0 - x0, py + ay0 - y0, ax1 - ax0, ay1 - ay0, f.x + (ax0 - bx) * k, f.y + (ay0 - by) * k, -1.0, 0.0, l / P, x as f64, y as f64, 0.0, 1.0, 1.0, 1.0, 1.0);
        }
    }

    /// The faces going down into pit tile (x, y) at screen (px, py): the face of the ground on the
    /// pit's north side running down the screen through the first [`PIT_ROWS`] tiles of the pit,
    /// darker the deeper, and the faces of the walls on its west, east and south sides fading into
    /// it ([`PitSide`]). Over open sky (`open`) only the north face's lip, as thick as the ground. `rim_at` is the
    /// ground and lift (px) of a tile, on the map or past its edge (None: a drop, or nothing there).
    pub fn pit(&self, inst: &mut InstBuf, rim_at: impl Fn(i64, i64) -> Option<(u8, f64)>, open: bool, x: i64, y: i64, px: f64, py: f64) {
        let (xf, yf) = (x as f64, y as f64);
        let faces = |g: u8| tile(g).edges.void == pieces(Piece::PitFace);
        // the north face: the first ground up the column, if it is near enough to be seen down here
        for row in 0..if open { 1 } else { PIT_ROWS } {
            let Some((g, l)) = rim_at(x, y - 1 - row as i64) else { continue };
            if faces(g) {
                if let Some(f) = self.frame(&pit_key(g), if open { PIT_LIP } else { row }) {
                    inst.push(px, py, P, P, f.x, f.y, -1.0, 0.0, l / P - row as f64 - 1.0, xf, yf, 0.0, 1.0, 1.0, 1.0, 1.0);
                }
            }
            break;
        }
        if open {
            return;
        }
        // (from the other sides only a wall's faces show, fading into the pit: a flat floor beside
        // or below the pit ends in its rim, and only its south face falls)
        for side in PitSide::ALL {
            let (dx, dy) = side.offset();
            if let Some((g, l)) = rim_at(x + dx, y + dy).filter(|&(g, _)| faces(g) && tile(g).is == TileIs::Wall) {
                if let Some(f) = self.frame(&pit_side_key(g), side as usize) {
                    inst.push(px, py, P, P, f.x, f.y, -1.0, 0.0, l / P - 1.0, xf, yf, 0.0, 1.0, 1.0, 1.0, 1.0);
                }
            }
        }
    }
}

/// What the lighting pass shows where nothing is drawn on a map of this kind (its `uBeyond`), from
/// what the transition table says continues past its edge: 1 the surroundings, 2 open sky, 3 the
/// mass at the edge (drawn by [`mass_beyond`]; the pass shows its own dark past where that reaches).
pub fn beyond_mode(kind: pcore::types::DimKind) -> f64 {
    match content::map_edge(kind) {
        content::Treatment::Rule { rule: Rule::Surroundings } => 1.0,
        content::Treatment::Rule { rule: Rule::Sky } => 2.0,
        content::Treatment::Rule { rule: Rule::Mass } => 3.0,
        _ => 0.0,
    }
}

/// The mass past the edge of a map whose edge is mass (`Rule::Mass`): which ground and lift (px) it
/// is at tile (x, y) off the map (None on the map, or on a map whose edge is not mass). It is the
/// wall at the edge, carried straight out: from the edge tile nearest the point, or where that is not
/// a wall (a passage out, water) the wall nearest it along the edge.
pub struct Mass<'a> {
    dim: &'a Dimension,
    lift_px: &'a [i16],
}

impl<'a> Mass<'a> {
    pub fn of(dim: &'a Dimension, lay: &'a Layout) -> Option<Self> {
        (content::map_edge(dim.kind) == rule(Rule::Mass)).then_some(Mass { dim, lift_px: &lay.lift_px })
    }

    fn wall(&self, x: i64, y: i64) -> Option<(u8, f64)> {
        let (w, h) = (self.dim.w as i64, self.dim.h as i64);
        if x < 0 || y < 0 || x >= w || y >= h {
            return None;
        }
        let i = (y * w + x) as usize;
        let g = self.dim.ground[i];
        (tile(g).is == TileIs::Wall).then(|| (g, f64::from(self.lift_px[i])))
    }

    /// The mass at tile (x, y), or the map's own ground and lift there if it is on the map and not a
    /// drop (None: a drop, or no wall along that edge).
    pub fn at(&self, x: i64, y: i64) -> Option<(u8, f64)> {
        let (w, h) = (self.dim.w as i64, self.dim.h as i64);
        if x >= 0 && y >= 0 && x < w && y < h {
            let i = (y * w + x) as usize;
            let g = self.dim.ground[i];
            return (!is_drop(g)).then(|| (g, f64::from(self.lift_px[i])));
        }
        let (cx, cy) = (x.clamp(0, w - 1), y.clamp(0, h - 1));
        // along the edge it is past: up and down the column past a side, along the row past the top
        // or bottom (a corner looks both ways)
        let (side, end) = (x != cx, y != cy);
        (0..w.max(h)).find_map(|k| {
            [-k, k].into_iter().find_map(|s| side.then(|| self.wall(cx, cy + s)).flatten().or_else(|| end.then(|| self.wall(cx + s, cy)).flatten()))
        })
    }
}

/// How far (tiles) past a map's edge its mass is drawn: past that the lighting pass's dark shows.
pub const MASS_REACH: f64 = 64.0;

/// The sprite instances of the mass past the edge of a map whose edge is mass, over the tiles of
/// `rect` that are off the map (at most [`MASS_REACH`] tiles out): the top of the wall it continues,
/// each tile the variant the ground's tiling gives it there, as on the map, at the wall's lift. Its
/// tile ids are the edge tile's (its fog and light are the edge's).
pub fn mass_beyond(dim: &Dimension, lay: &Layout, atlas: &IndexMap<String, Vec<Frame>>, seed: f64, rect: &TileRect, out: &mut InstBuf) {
    out.n = 0;
    let Some(mass) = Mass::of(dim, lay) else { return };
    let (w, h) = (dim.w as f64, dim.h as f64);
    let x0 = rect.x0.max(-MASS_REACH).floor() as i64;
    let x1 = rect.x1.min(w + MASS_REACH).ceil() as i64;
    let y0 = rect.y0.max(-MASS_REACH).floor() as i64;
    let y1 = rect.y1.min(h + MASS_REACH).ceil() as i64;
    let (wi, hi) = (dim.w as i64, dim.h as i64);
    for y in y0..y1 {
        for x in x0..x1 {
            if x >= 0 && y >= 0 && x < wi && y < hi {
                continue;
            }
            let Some((g, l)) = mass.at(x, y) else { continue };
            let Some(frames) = atlas.get(&format!("g:{g}")) else { continue };
            let f = frames[phase(x, y, seed, frames.len())];
            let (cx, cy) = (x.clamp(0, wi - 1) as f64, y.clamp(0, hi - 1) as f64);
            out.push(x as f64 * P, lay.top + y as f64 * P, P, P, f.x, f.y, -1.0, 0.0, l / P, cx, cy, 0.0, 1.0, 1.0, 1.0, 1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use content::T;
    use pcore::types::DimKind;

    /// A map of `rows` ('#' a cave wall, '.' cave floor, ' ' a chasm, 'f' floating rock, 'c' cloud,
    /// '~' open sky), of `kind`, laid out flat.
    fn map(kind: DimKind, rows: &[&str]) -> (Dimension, Layout) {
        let (w, h) = (rows[0].len(), rows.len());
        let mut d = gen::tile_util::new_dim("t", "t", kind, w, h, 1, 1, None);
        for (i, c) in rows.concat().bytes().enumerate() {
            d.ground[i] = match c {
                b'#' => T::CAVEWALL,
                b'.' => T::CAVE,
                b'c' => T::CLOUD,
                b'f' => T::FLOATSTONE,
                b'~' => T::MIST,
                _ => T::CHASM,
            };
        }
        let lay = crate::compose::layout(&d, &vec![0.0; w * h], 0.0);
        (d, lay)
    }

    /// The (frame x, frame y, mask x) of each instance tile (x, y) owns, composed on the game's sheet.
    fn owned(d: &Dimension, lay: &Layout, x: usize, y: usize) -> Vec<(f32, f32, f32)> {
        let st = crate::compose::build_static(d, lay, &bake::bake_atlas(1.0), 1.0, None, None);
        (0..st.inst.n).map(|k| &st.inst.f[k * crate::compose::FLOATS..][..crate::compose::FLOATS]).filter(|f| f[9] == x as f32 && f[10] == y as f32).map(|f| (f[4], f[5], f[6])).collect()
    }

    fn has(atlas: &IndexMap<String, Vec<Frame>>, key: &str, i: (f32, f32)) -> bool {
        atlas.get(key).is_some_and(|l| l.iter().any(|f| (f.x as f32, f.y as f32) == i))
    }

    #[test]
    fn a_chasm_shows_the_faces_going_down_into_it() {
        let atlas = bake::bake_atlas(1.0).frames;
        let (d, lay) = map(DimKind::Interior, &["#####", "#...#", "#. .#", "#. .#", "#...#", "#####"]);
        // under the floor's north edge: its face, the near row of it
        let top = owned(&d, &lay, 2, 2);
        assert!(top.iter().any(|&(x, y, _)| has(&atlas, &pit_key(T::CAVE), (x, y))), "the north face");
        // a floor beside it shows no face into it (only its border): a floating flat tile
        // falls away to the south alone
        assert!(!top.iter().any(|&(x, y, _)| has(&atlas, &pit_side_key(T::CAVE), (x, y))), "a floor's side");
        // a wall beside it runs on down the pit
        let (dw, lw) = map(DimKind::Interior, &["#####", "#...#", "## ##", "## ##", "#...#", "#####"]);
        let side = owned(&dw, &lw, 2, 2);
        let wall_side = |tiles: &[(f32, f32, f32)]| tiles.iter().any(|&(x, y, _)| atlas.iter().any(|(k, l)| k.starts_with("pit-side:") && l.iter().any(|f| (f.x as f32, f.y as f32) == (x, y))));
        assert!(wall_side(&side), "a wall's side");
        // a wall south of the pit fades into it too, and the floor's south face above it still shows
        let (ds, ls) = map(DimKind::Interior, &["#####", "#...#", "#. .#", "#.#.#", "#####"]);
        let both = owned(&ds, &ls, 2, 2);
        assert!(wall_side(&both), "a wall's face south of the pit");
        assert!(both.iter().any(|&(x, y, _)| has(&atlas, &pit_key(T::CAVE), (x, y))), "the floor's face above it");
        // further down, the face's next row, darker
        let f0 = atlas[&pit_key(T::CAVE)][0];
        let f1 = atlas[&pit_key(T::CAVE)][1];
        assert!(owned(&d, &lay, 2, 3).iter().any(|&(x, y, _)| (x, y) == (f1.x as f32, f1.y as f32)));
        assert!(top.iter().any(|&(x, y, _)| (x, y) == (f0.x as f32, f0.y as f32)));
    }

    #[test]
    fn a_floating_rock_is_a_whole_tile_with_its_face_going_down_below_it() {
        let atlas = bake::bake_atlas(1.0).frames;
        let (d, lay) = map(DimKind::Interior, &["#####", "#...#", "#   #", "# f #", "#   #", "#...#", "#####"]);
        // its own ground, unmasked
        let tops = &atlas[&format!("g:{}", T::FLOATSTONE)];
        let rock = owned(&d, &lay, 2, 3);
        assert!(rock.iter().any(|&(x, y, mx)| mx < 0.0 && tops.iter().any(|t| (t.x as f32, t.y as f32) == (x, y))));
        assert!(rock.iter().all(|&(_, _, mx)| mx < 0.0));
        // its face on the chasm below it
        assert!(owned(&d, &lay, 2, 4).iter().any(|&(x, y, _)| has(&atlas, &pit_key(T::FLOATSTONE), (x, y))));
    }

    #[test]
    fn a_cloud_is_drawn_whole_with_its_fringe_out_over_the_sky() {
        let atlas = bake::bake_atlas(1.0).frames;
        let (d, lay) = map(DimKind::Sky, &["~~~~~", "~ccc~", "~ccc~", "~~~~~"]);
        // the cloud's own tiles: unmasked tops
        for (x, y) in [(1, 1), (2, 1), (3, 2)] {
            let o = owned(&d, &lay, x, y);
            assert!(!o.is_empty() && o.iter().all(|&(_, _, mx)| mx < 0.0), "cloud ({x}, {y}) is whole");
        }
        // the sky beside it: the fringe, through the cloud edge masks
        for (x, y) in [(0, 1), (2, 0), (4, 2), (2, 3), (0, 0)] {
            assert!(owned(&d, &lay, x, y).iter().any(|&(_, _, mx)| mx >= 0.0 && atlas[CLOUD_EDGE].iter().any(|f| f.x as f32 == mx)), "fringe at ({x}, {y})");
        }
    }

    #[test]
    fn a_cloud_hangs_its_body_below_it_and_never_on_itself() {
        let atlas = bake::bake_atlas(1.0).frames;
        let (d, lay) = map(DimKind::Sky, &["~~~~~", "~ccc~", "~ccc~", "~~~~~", "~~~~~", "~~~~~", "~~~~~"]);
        let billows = &atlas[&cloud_billow_key(T::CLOUD)];
        // (a billow's instance reads a part of its frame)
        let body = |x: usize, y: usize| owned(&d, &lay, x, y).iter().filter(|&&(sx, sy, _)| billows.iter().any(|f| f64::from(sx) >= f.x && f64::from(sy) >= f.y && f64::from(sx) < f.x + f.w && f64::from(sy) < f.y + f.h)).count();
        // as deep as its entry's body reaches, on the open tiles below it, and no deeper
        let (_, u) = bodies().find(|&(g, _)| g == T::CLOUD).expect("the cloud has a body");
        let reach = shape::cloud_body::reach(u) as usize;
        assert!(reach >= 2, "the body is more than a tile deep");
        for dy in 1..=reach {
            assert!(body(2, 2 + dy) > 0, "body {dy} below the cloud");
        }
        assert_eq!(body(2, 3 + reach), 0);
        // nothing of it on the cloud, nor above it
        for (x, y) in [(1, 1), (2, 1), (3, 1), (1, 2), (2, 2), (3, 2), (2, 0)] {
            assert_eq!(body(x, y), 0, "no body at ({x}, {y})");
        }
    }

    #[test]
    fn the_mass_runs_on_past_the_edge_as_the_wall_at_the_edge() {
        let (d, lay) = map(DimKind::Interior, &["#..#", "#..#", "####"]);
        let m = Mass::of(&d, &lay).expect("an interior's edge is mass");
        // straight out from a wall at the edge
        assert_eq!(m.at(-1, 0).map(|a| a.0), Some(T::CAVEWALL));
        assert_eq!(m.at(1, 5).map(|a| a.0), Some(T::CAVEWALL));
        // past a passage out the top, the wall nearest it along the edge
        assert_eq!(m.at(1, -3).map(|a| a.0), Some(T::CAVEWALL));
        // on the map: its own ground
        assert_eq!(m.at(1, 1).map(|a| a.0), Some(T::CAVE));
    }

    #[test]
    fn no_mass_past_an_open_edge() {
        let (d, lay) = map(DimKind::Sky, &["#..#", "####"]);
        assert!(Mass::of(&d, &lay).is_none());
    }

    #[test]
    fn the_mass_is_whole_wall_tops_tiled_on_off_the_map() {
        let (d, lay) = map(DimKind::Interior, &["###", "#.#", "###"]);
        let atlas = bake::bake_atlas(1.0).frames;
        let mut out = InstBuf::default();
        mass_beyond(&d, &lay, &atlas, 7.0, &TileRect { x0: -2.0, y0: -2.0, x1: 5.0, y1: 5.0 }, &mut out);
        // every tile of the 7 x 7 rect but the map's own 3 x 3
        assert_eq!(out.n, 49 - 9);
        let tops = &atlas[&format!("g:{}", T::CAVEWALL)];
        let mut variants = std::collections::BTreeSet::new();
        for k in 0..out.n {
            let f = &out.f[k * crate::compose::FLOATS..][..crate::compose::FLOATS];
            // unmasked, a whole tile, a top of the wall's ground
            assert_eq!((f[2], f[3], f[6]), (16.0, 16.0, -1.0));
            assert!(tops.iter().any(|t| t.x as f32 == f[4] && t.y as f32 == f[5]));
            variants.insert((f[4] as i32, f[5] as i32));
        }
        // tiled as the ground tiles, not one tile repeated or a mirror of the map
        assert!(variants.len() > 1 || tops.len() == 1);
    }
}
