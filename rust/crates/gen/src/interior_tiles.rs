//! Port of `demo/src/gen/interiorTiles.ts`.
//! Dungeon rooms and their paired wall doors share one map per storey.

use pcore::types::PlaceStyle;
use indexmap::IndexMap;
use std::collections::HashSet;

use content::{interior, is_passage, InteriorDef, MotifId, D, T};
use pcore::rng::{child_seed, Rng};
use pcore::types::{DarkRoom, DimKind, DimPos, Dimension, Dir, GateKind, LocId, ObjKind, RegionInfo, Xy};
use shape::tileset::can_hold;

use crate::blueprint::{InteriorBP, ObjTpl};
use crate::motif_audit;
use crate::motifs::{choose, RoomLogic, Site};
use crate::stack_base::{map_obj, new_dim, place};
use crate::tile_util::{flight_depth, lay_flight};

pub struct InteriorTiles {
    pub dim: Dimension,
    /** tile of the way out, inside the entry room (floors without a way out to the world: -1, -1) */
    pub exit: Xy,
    /** further ways out (a tunnel's other mouth): edge id -> tile inside the room it is in */
    pub exits: IndexMap<String, Xy>,
    /** tiles that separate zones: door tile index -> edge id */
    pub barriers: IndexMap<usize, String>,
    /** anchor tile index -> zone, for the tile/graph consistency check */
    pub anchors: IndexMap<usize, LocId>,
    /** the motif of every room (by room index), where it was given one */
    pub motifs: Vec<Option<MotifId>>,
    /** the motifs rooms were built with first and failed their check with (room index, motif) */
    pub failed: Vec<(usize, MotifId)>,
}

#[derive(Clone, Copy)]
pub(crate) struct Rect {
    pub(crate) x0: i64,
    pub(crate) y0: i64,
    pub(crate) x1: i64,
    pub(crate) y1: i64,
}

impl Rect {
    pub(crate) fn tiles(self, width: usize) -> impl Iterator<Item = usize> {
        (self.y0..=self.y1).flat_map(move |y| {
            let row = y as usize * width;
            row + self.x0 as usize..=row + self.x1 as usize
        })
    }
}

/// The shared grid keeps opposite doors aligned across rooms and across storeys.
/// (Chambers joined by door travel are painted on one level: only a ledge's step is ever painted.)
fn wall_thickness(bp: &InteriorBP) -> i64 {
    let (lo, hi) = if bp.room_portals() { (0.0, 0.0) } else { elev_range(bp) };
    let span = (hi - lo) as i64 + i64::from(bp.style != PlaceStyle::Dungeon && bp.heights == Some(true));
    let per = (shape::shape::DEFAULT_WALLS.room / 16.0) as i64;
    if span == 0 {
        2 * per + 2
    } else {
        per * (2 + span) + 3
    }
}

/// The lowest and the highest floor of the building.
fn elev_range(bp: &InteriorBP) -> (f64, f64) {
    let elev = |r: &crate::blueprint::RoomBP| r.elev.unwrap_or(0.0);
    let hi = bp.rooms.iter().map(elev).fold(0.0, f64::max);
    (bp.rooms.iter().map(elev).fold(hi, f64::min), hi)
}

/// How thick the wall between two neighbouring chambers of a door-travel map is. A door cuts its
/// threshold into the wall on either side, and what is left between the two thresholds is the
/// thinnest wall the tile set draws: a face on either side and one tile of top
/// (`shape::tileset::check_tiles`, "a place of its own").
pub const DOOR_WALL: i64 = 2 + 3;

/// what each style of interior is built of (content/places.ts)
fn style_of(s: PlaceStyle) -> &'static InteriorDef {
    interior(s).or_else(|| interior(PlaceStyle::Dungeon)).unwrap()
}

/// `x` is truthy (a number that is set and not 0)
fn truthy(x: Option<f64>) -> bool {
    x.is_some_and(|v| v != 0.0 && !v.is_nan())
}

/// A map being built: its tiles, and the tiles that must stay clear (door approaches, stairs and
/// what stands on the floor).
pub(crate) struct Build<'a> {
    st: content::interior_themes::InteriorPalette,
    pub(crate) dim: Dimension,
    pub(crate) w: i64,
    pub(crate) taken: HashSet<i64>, // (only asked, never iterated)
    bp: &'a InteriorBP,
}

impl Build<'_> {
    pub(crate) fn at(&self, x: i64, y: i64) -> usize {
        (y * self.w + x) as usize
    }
    pub(crate) fn floor(&mut self, i: usize, e: f64) {
        self.dim.ground[i] = self.st.floor;
        self.dim.elev[i] = e as i8;
        self.dim.solid[i] = 0;
        self.dim.deco[i] = D::NONE;
    }
    pub(crate) fn wall(&mut self, i: usize, e: f64) {
        self.dim.ground[i] = self.st.wall;
        self.dim.elev[i] = (e + 1.0) as i8;
        self.dim.solid[i] = 1;
        self.dim.deco[i] = D::NONE;
    }
    /// The level a room's floor is painted at. Chambers joined by door travel (`room_portals`) all
    /// stand on one base level, so the whole map has one wall height: their logical heights only
    /// say whether a door between them is stairs. Level zero is kept for the floor of a chamber with
    /// a raised ledge, which is sunk one level so its ledge stands at the base.
    pub(crate) fn elev_of(&self, ri: usize) -> f64 {
        if self.bp.room_portals() {
            1.0
        } else {
            self.bp.rooms[ri].elev.unwrap_or(0.0)
        }
    }
    fn threshold(&mut self, ri: usize, x: i64, y: i64, dir: Dir) {
        let i = self.at(x, y);
        self.floor(i, self.elev_of(ri));
        self.dim.region[i] = ri as i16;
        let inward = match dir { Dir::E => -1, Dir::W => 1, Dir::N => self.w, Dir::S => -self.w };
        for step in 0..=2 { self.taken.insert(i as i64 + step * inward); }
        // (the wall on either side, and the floor in front of it, stay as they are: the door stands
        // in a straight run of wall, `Dimension::in_straight_wall`, never beside another)
        let across = if matches!(dir, Dir::E | Dir::W) { self.w } else { 1 };
        for side in [-across, across] {
            self.taken.insert(i as i64 + side);
            self.taken.insert(i as i64 + inward + side);
        }
    }

    fn free_threshold(&mut self, ri: usize, rect: Rect, dir: Dir) -> (i64, i64) {
        let horizontal_wall = matches!(dir, Dir::S | Dir::N);
        let (lo, hi) = if horizontal_wall { (rect.x0, rect.x1) } else { (rect.y0, rect.y1) };
        let point = |k| match dir {
            Dir::E => (rect.x1+1, k), Dir::W => (rect.x0-1, k),
            Dir::N => (k, rect.y0-1), Dir::S => (k, rect.y1+1),
        };
        // (a door stands in a straight run of the wall, off its corners, where there is room)
        let free = |k: i64| { let (x, y) = point(k); !self.taken.contains(&(y * self.w + x)) };
        let inner = (lo + 1..hi).filter(|&k| free(k)).min_by_key(|&k| (2 * k - lo - hi).abs());
        let (x, y) = inner.or_else(|| (lo..=hi).filter(|&k| free(k)).min_by_key(|&k| (2 * k - lo - hi).abs())).map(point).expect("free room threshold");
        self.threshold(ri, x, y, dir);
        (x,y)
    }
    pub(crate) fn free(&self, i: usize) -> bool {
        self.dim.solid[i] == 0 && !self.taken.contains(&(i as i64))
    }
}

/// The tiles of an interior, knowing nothing of the logic (no room holds a treasure for a motif,
/// and only free moves are sure).
pub fn realise_interior(bp: &InteriorBP, seed: u32) -> InteriorTiles {
    realise_interior_with(bp, seed, &RoomLogic::default())
}

/// The tiles of an interior; its rooms' motifs build on what `logic` says about them. A motif never
/// costs the world an attempt: a room whose motif fails its local check
/// ([`motif_audit::room_faults`]) is built again without it, the next motif that fits taking its
/// place, down to plain. Only a fault plain cannot fix is left for the attempt to report.
pub fn realise_interior_with(bp: &InteriorBP, seed: u32, logic: &RoomLogic) -> InteriorTiles {
    let mut banned: Vec<Vec<MotifId>> = vec![Vec::new(); bp.rooms.len()];
    loop {
        let mut it = realise_rooms(bp, seed, logic, &banned);
        let mut again = false;
        for (ri, _) in motif_audit::room_faults(bp, &it, logic) {
            if let Some(m) = it.motifs[ri].filter(|&m| m != MotifId::Plain && !banned[ri].contains(&m)) {
                banned[ri].push(m);
                again = true;
            }
        }
        if !again {
            it.failed = banned.iter().enumerate().flat_map(|(ri, ms)| ms.iter().map(move |&m| (ri, m))).collect();
            return it;
        }
    }
}

fn realise_rooms(bp: &InteriorBP, seed: u32, logic: &RoomLogic, banned: &[Vec<MotifId>]) -> InteriorTiles {
    let mut rng = Rng::new(child_seed(seed, &bp.id));
    let st = content::biome(bp.theme).expect("interior biome").interior.palette(style_of(bp.style).palette);
    let dungeon = bp.rooms.len() > 1;
    let gw = bp.gw;

    // 1. the uneven grid: floor span of every column and row, with one shared wall line between.
    //    Floors of one building draw the same grid, so stairs come out at the same tile on both.
    let mut grid = Rng::new(child_seed(seed, &format!("grid{}", bp.group.as_deref().unwrap_or(&bp.id))));
    let shared_grid = dungeon || bp.group.is_some();
    // (a lone room is 10 by 8; a grotto's hollow is smaller and square, round its pedestal)
    let (lone_w, lone_h) = if bp.rise.is_some() { (7, 7) } else { (10, 8) };
    let col_w: Vec<i64> = (0..bp.gw).map(|_| if shared_grid { i64::from(grid.range(7, 12)) } else { lone_w }).collect();
    let row_h: Vec<i64> = (0..bp.gh).map(|_| if shared_grid { i64::from(grid.range(6, 9)) } else { lone_h }).collect();
    //    Walls are WT tiles thick: every side of a room shows its wall as a face that leans away
    //    from the floor, and a wall needs the depth for a face on either side of it.
    #[allow(non_snake_case)]
    let WT = wall_thickness(bp);
    // Chambers joined by door travel share one wall, a door's thresholds cut into it from either
    // side (see `DOOR_WALL`).
    let divider = if bp.room_portals() { DOOR_WALL } else { WT };
    let (mut col_x, mut row_y) = (Vec::new(), Vec::new());
    let (mut w, mut h) = (WT, WT);
    for &c in &col_w {
        col_x.push(w);
        w += c + divider;
    }
    for &r in &row_h {
        row_y.push(h);
        h += r + divider;
    }
    w -= divider - WT;
    h -= divider - WT;
    let mut b = Build { st, dim: new_dim(&bp.id, &bp.name, DimKind::Interior, w as usize, h as usize, 12, 10, None), w, taken: HashSet::new(), bp };
    b.dim.ground.fill(st.wall);
    b.dim.elev.fill(1);
    let mut anchors: IndexMap<usize, LocId> = IndexMap::new();
    let mut barriers: IndexMap<usize, String> = IndexMap::new();
    let stairs = bp.stairs.as_deref().unwrap_or(&[]);
    let stair_rooms: HashSet<usize> = stairs.iter().map(|x| x.room).collect();
    let mut exit_rooms: HashSet<usize> = if truthy(bp.floor) { HashSet::new() } else { HashSet::from([bp.entry_room]) };
    for x in bp.exits.as_deref().unwrap_or(&[]) {
        exit_rooms.insert(x.room);
    }
    if let Some(g) = bp.group.as_ref().filter(|g| !g.is_empty()) {
        b.dim.group = Some(g.clone());
        b.dim.floor = bp.floor_name.clone();
    }

    // 2. every room: its cell becomes wall, then the room is cut out of it, sometimes inset so the
    //    walls on that side are two or three thick
    //    (on a door-travel map a side a door passes through is never inset: the door goes through
    //    the one shared wall, so the chambers it joins stay close)
    let doored = |ri: usize, dir: Dir| {
        bp.room_portals()
            && bp.doors.iter().any(|d| {
                let (me, other) = if d.a == ri { (d.a, d.b) } else if d.b == ri { (d.b, d.a) } else { return false };
                let (a, o) = (bp.rooms[me].cell, bp.rooms[other].cell);
                match dir {
                    Dir::W => o + 1 == a,
                    Dir::E => a + 1 == o,
                    Dir::N => o + gw == a,
                    Dir::S => a + gw == o,
                }
            })
    };
    let mut rects: Vec<Rect> = Vec::new();
    for (ri, room) in bp.rooms.iter().enumerate() {
        let (cx, cy) = (room.cell % gw, room.cell / gw);
        let (x_, y_, cw, ch) = (col_x[cx], row_y[cy], col_w[cx], row_h[cy]);
        let e = b.elev_of(ri);
        // (how high each wall stands is settled once every floor is laid: `rest_walls`; the floor
        // of a chamber laid before is never walled over)
        for y in y_ - WT..y_ + ch + WT {
            for x in x_ - WT..x_ + cw + WT {
                let i = b.at(x, y);
                if b.dim.ground[i] == st.wall {
                    b.wall(i, e);
                    b.dim.region[i] = ri as i16;
                }
            }
        }
        let mut inset = |dir: Dir| if dungeon && room.far.is_none() && !stair_rooms.contains(&ri) && rng.chance(0.35) && !doored(ri, dir) { i64::from(rng.range(1, 2)) } else { 0 };
        let (mut l, mut r, mut t, mut bt) = (inset(Dir::W), inset(Dir::E), inset(Dir::N), inset(Dir::S));
        if cw - l - r < 5 {
            l = 0;
            r = 0;
        }
        if ch - t - bt < 4 {
            t = 0;
            bt = 0;
        }
        if exit_rooms.contains(&ri) {
            bt = 0; // the way out is in the bottom wall
        }
        let rect = Rect { x0: x_ + l, y0: y_ + t, x1: x_ + cw - 1 - r, y1: y_ + ch - 1 - bt };
        for y in rect.y0..=rect.y1 {
            for x in rect.x0..=rect.x1 {
                let i = b.at(x, y);
                b.floor(i, e);
            }
        }
        if let Some(lit_by) = &room.dark {
            b.dim.dark.get_or_insert_with(Vec::new).push(DarkRoom { room: ri, lit_by: lit_by.clone() });
        }
        b.dim.regions.push(RegionInfo { id: room.loc.clone(), name: room.name.clone(), biome: bp.style.name().into(), elev: e, x: ((rect.x0 + rect.x1) >> 1) as f64, y: ((rect.y0 + rect.y1) >> 1) as f64, color: "#888".into() });
        rects.push(rect);
    }

    // 3. Align paired thresholds on the shared plan.

    for d in &bp.doors {
        let (a_, b_) = (rects[d.a], rects[d.b]);
        let (ca, cb) = (bp.rooms[d.a].cell, bp.rooms[d.b].cell);
        let horizontal = ca / gw == cb / gw;
        let a_first = if horizontal { a_.x0 < b_.x0 } else { a_.y0 < b_.y0 };
        let (p, q) = if a_first { (a_, b_) } else { (b_, a_) }; // P is left / above
        let lo = if horizontal { p.y0.max(q.y0) } else { p.x0.max(q.x0) };
        let hi = if horizontal { p.y1.min(q.y1) } else { p.x1.min(q.x1) };
        // A cave doorway follows the centre of its seeded passage. Keep the same
        // draw order so converting the passage preserves the chamber features.
        let (first, width) = if bp.style == PlaceStyle::Dungeon {
            ((lo + hi) / 2, 1)
        } else {
            let level = bp.rooms[d.a].elev == bp.rooms[d.b].elev;
            let width = if (d.gate == GateKind::Open || is_passage(d.gate)) && level { i64::from(rng.range(2, 3)).min(hi - lo + 1) } else { 1 };
            (i64::from(rng.range(lo as i32, (hi - width + 1) as i32)), width)
        };
        if bp.room_portals() {
            // (off the corners of both rooms where they share more than a corner: a door stands in a
            // straight run of the wall)
            let c = first + (width - 1) / 2;
            let c = if hi - lo >= 2 { c.clamp(lo + 1, hi - 1) } else { c };
            let (left, right) = if a_first { (d.a, d.b) } else { (d.b, d.a) };
            let (first, last) = if horizontal {
                ((p.x1 + 1, c, Dir::E), (q.x0 - 1, c, Dir::W))
            } else {
                ((c, p.y1 + 1, Dir::S), (c, q.y0 - 1, Dir::N))
            };
            for (ri, (x, y, dir), (tx, ty, _)) in [(left, first, last), (right, last, first)] {
                b.threshold(ri, x, y, dir);
                // a dark passage is a plain doorway: the dark is the room behind it
                let passage = is_passage(d.gate);
                let label = if d.gate == GateKind::Open { "Doorway" } else if passage { "Doorway into the dark" } else { &d.label };
                let mut o = map_obj(format!("door.{}.{ri}", d.edge_id), ObjKind::Entrance, x as usize, y as usize, label);
                o.dir = Some(dir);
                o.gate = (!passage).then_some(d.gate);
                o.req = Some(d.req.clone());
                o.edge_id = Some(d.edge_id.clone());
                o.style = Some("room-door".into());
                o.to = Some(DimPos { dim: bp.id.clone(), x: tx as f64, y: ty as f64 });
                b.dim.objects.push(o);
            }
            continue;
        }
        // The gate stands inside the shared wall, leaving a separate stair at either mouth.
        let qc = bp.rooms[if horizontal {
            if a_.x0 < b_.x0 {
                d.b
            } else {
                d.a
            }
        } else if a_.y0 < b_.y0 {
            d.b
        } else {
            d.a
        }]
        .cell;
        let line = if horizontal { col_x[qc % gw] - 1 } else { row_y[qc / gw] - 1 };
        // rooms at different heights: a flight of stairs in the wall right before the gate, as deep as
        // the face of that step, with wall on both sides of it all the way
        let e_p = b.elev_of(if a_first { d.a } else { d.b });
        let e_q = b.elev_of(if a_first { d.b } else { d.a });
        let dir = if horizontal { Dir::E } else { Dir::S };
        let fwd = if horizontal { (1, 0) } else { (0, 1) };
        let up = if e_q > e_p { fwd } else { (-fwd.0, -fwd.1) };
        let depth = if e_p != e_q { flight_depth(&b.dim, up, (e_q - e_p).abs()) } else { 0 };
        // (the passage is at P's level before `split`, at Q's from it on; the flight is the `depth` tiles before the gate)
        let split = if e_q > e_p { line - depth } else { line };
        for k in 0..width {
            let c = first + k;
            let from = if horizontal { p.x1 + 1 } else { p.y1 + 1 };
            let to = if horizontal { q.x0 - 1 } else { q.y0 - 1 };
            for s in from..=to {
                let i = if horizontal { b.at(s, c) } else { b.at(c, s) };
                b.floor(i, if s < split { e_p } else { e_q });
                if d.gate == GateKind::Water {
                    b.dim.ground[i] = T::WATER; // a flooded passage: swim through
                }
                b.taken.insert(i as i64);
            }
            let gate = if horizontal { b.at(line, c) } else { b.at(c, line) };
            barriers.insert(gate, d.edge_id.clone());
            // keep the mouths clear on both sides
            for m in [from - 1, from - 2, to + 1, to + 2] {
                let t = if horizontal { m + c * w } else { c + m * w };
                b.taken.insert(t);
            }
            if e_p != e_q {
                // (its foot: the upper tile right above the step)
                let s = if e_q > e_p { line - depth } else { line - 1 };
                let foot = if horizontal { b.at(s, c) } else { b.at(c, s) };
                lay_flight(&mut b.dim, foot, up, (e_q - e_p).abs(), e_p.max(e_q));
            }
        }
        let mid = first + ((width - 1) >> 1);
        let (x, y) = if horizontal { (line, mid) } else { (mid, line) };
        let mut o = map_obj(format!("g.{}", d.edge_id), ObjKind::Gate, x as usize, y as usize, d.label.clone());
        o.gate = Some(d.gate);
        o.req = Some(d.req.clone());
        o.edge_id = Some(d.edge_id.clone());
        o.dir = Some(dir);
        b.dim.objects.push(o);
    }

    // 4. the ways out: bottom middle of the entry room, and of every other room that has a mouth
    let way_out = |b: &mut Build, ri: usize, pedestal: bool| -> Xy {
        let r = rects[ri];
        if pedestal {
            // a grotto (or any place entered by a hole) has no door: its way out is the pedestal in
            // the middle of the hollow, under the hole, with clear floor all round it. A room that is
            // more than a grotto's hollow (a cave, a tunnel: its middle may hold a river or a motif)
            // has it where its door would be, a tile in from the south wall, on the near bank.
            let y = if bp.rise.is_some() { (r.y0 + r.y1 + 1) >> 1 } else { r.y1 - 1 };
            let x = (r.x0 + r.x1) >> 1;
            for (dx, dy) in (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (dx, dy))) {
                b.taken.insert((y + dy) * w + x + dx);
            }
            return Xy { x: x as f64, y: y as f64 };
        }
        let (x, y) = ((r.x0 + r.x1) >> 1, r.y1);
        if bp.room_portals() {
            let (x, y) = b.free_threshold(ri, r, Dir::S);
            return Xy { x: x as f64, y: y as f64 };
        }
        b.taken.insert(y * w + x);
        b.taken.insert((y - 1) * w + x);
        // the doorway: a gap through the whole south wall, at floor level (not walkable: the door object leads out)
        let e = b.elev_of(ri);
        for yy in y + 1..h {
            let i = b.at(x, yy);
            b.dim.ground[i] = T::PATH;
            b.dim.elev[i] = e as i8;
        }
        Xy { x: x as f64, y: y as f64 }
    };
    let exit = if truthy(bp.floor) { Xy { x: -1.0, y: -1.0 } } else { way_out(&mut b, bp.entry_room, bp.rise.is_some() || bp.sunk.contains(&bp.entrance_edge)) };
    let mut exits: IndexMap<String, Xy> = IndexMap::new();
    for x in bp.exits.as_deref().unwrap_or(&[]) {
        let at = way_out(&mut b, x.room, bp.sunk.contains(&x.edge_id));
        exits.insert(x.edge_id.clone(), at);
    }

    // 4a. a sealed grotto's niches, in the walls of its hollow
    for (k, n) in bp.niches.iter().enumerate() {
        let e = b.elev_of(bp.entry_room);
        crate::grottos::cut_niche(&mut b, &rects[bp.entry_room], k, n, e, &mut anchors, &mut barriers);
    }

    // 4b. Floor-changing doors use an available threshold in the same planned cell on both storeys.
    for sb in stairs {
        let cell = bp.rooms[sb.room].cell;
        let (cx, cy) = (cell % gw, cell / gw);
        let side = if sb.slot != 0.0 { 1 } else { -1 };
        let x = col_x[cx] + (col_w[cx] >> 1) + side;
        let y = row_y[cy] + (row_h[cy] >> 1);
        let dir = if side > 0 { Dir::E } else { Dir::W };
        let (x, y) = if bp.room_portals() { b.free_threshold(sb.room, rects[sb.room], dir) } else { (x, y) };
        for (xx, yy) in [(x, y), (x, y - 1), (x, y + 1), (x + side, y)] {
            b.taken.insert(yy * w + xx);
        }
        let mut o = map_obj(format!("v.{}", sb.edge_id), ObjKind::Entrance, x as usize, y as usize, sb.label.clone());
        if bp.room_portals() { o.dir = Some(dir); }
        o.style = Some(if sb.up { "stairs-up" } else { "stairs-down" }.into());
        o.edge_id = Some(sb.edge_id.clone());
        o.gate = if sb.gate == GateKind::Open || is_passage(sb.gate) { None } else { Some(sb.gate) };
        o.req = Some(sb.req.clone());
        o.to = Some(DimPos { dim: sb.to.clone(), x: x as f64, y: y as f64 });
        b.dim.objects.push(o);
        if sb.home {
            b.dim.parent = Some(DimPos { dim: sb.to.clone(), x: x as f64, y: y as f64 });
        }
    }

    // 5. what is inside each room
    let mut motifs: Vec<Option<MotifId>> = vec![None; bp.rooms.len()];
    for (ri, room) in bp.rooms.iter().enumerate() {
        let r = rects[ri];
        let (rw, rh) = (r.x1 - r.x0 + 1, r.y1 - r.y0 + 1);
        let ps = st.pillars;
        let prop = if ps.len() > 1 {
            if rng.chance(0.5) {
                ps[0]
            } else {
                ps[1]
            }
        } else {
            ps.first().copied().unwrap_or(0)
        };
        let mut river_row = -1;
        let mut payload = None;

        if let Some(far) = &room.far {
            // an underground river crosses the room wall to wall; the whole band is the gate
            river_row = r.y0 + ((rh - 2) >> 1);
            for y in [river_row, river_row + 1] {
                for x in r.x0..=r.x1 {
                    let i = b.at(x, y);
                    b.dim.ground[i] = T::WATER;
                    b.dim.solid[i] = 1;
                    barriers.insert(i, far.edge_id.clone());
                    b.taken.insert(i as i64);
                }
            }
            let mut o = map_obj(format!("g.{}", far.edge_id), ObjKind::Gate, ((r.x0 + r.x1) >> 1) as usize, river_row as usize, "Underground river");
            o.gate = Some(GateKind::Water);
            o.req = Some(far.req.clone());
            o.edge_id = Some(far.edge_id.clone());
            b.dim.objects.push(o);
        } else if !matches!(bp.style, PlaceStyle::Shop | PlaceStyle::House) {
            let moves = logic.moves(&room.loc);
            let near: Vec<MotifId> = bp.doors.iter().filter_map(|d| if d.a == ri { Some(d.b) } else if d.b == ri { Some(d.a) } else { None }).filter_map(|n| motifs[n]).collect();
            let site = Site {
                ri,
                rect: r,
                style: bp.style,
                theme: &content::biome(bp.theme).expect("interior biome").interior,
                lone: !dungeon,
                heights: bp.heights == Some(true),
                stairs: stair_rooms.contains(&ri),
                molten: bp.lava == Some(true),
                treasure: logic.treasure.contains(&room.loc),
                reward: room.objs.iter().any(|o| o.kind == ObjKind::Chest),
                moves: &moves,
                objs: room.objs.len(),
                pillar: prop,
                near: &near,
                banned: &banned[ri],
            };
            let (id, painted) = choose(&site, &mut b, &mut rng);
            motifs[ri] = Some(id);
            payload = painted.payload;
        }

        // anchors name the zones: one on each bank if a river splits the room
        let mut anchor = |b: &mut Build, loc: &LocId, y0: i64, y1: i64| {
            for y in y0..=y1 {
                for x in r.x0..=r.x1 {
                    let i = b.at(x, y);
                    if b.dim.solid[i] == 0 && !barriers.contains_key(&i) {
                        anchors.insert(i, loc.clone());
                        b.taken.insert(i as i64);
                        return;
                    }
                }
            }
        };
        if let Some(far) = &room.far {
            anchor(&mut b, &far.loc, r.y0, river_row - 1);
            anchor(&mut b, &room.loc, river_row + 2, r.y1);
        } else {
            anchor(&mut b, &room.loc, r.y0, r.y1);
        }

        // objects on free floor, not shoulder to shoulder
        let mut drop = |b: &mut Build, tpls: &[ObjTpl], y0: i64, y1: i64| {
            let m = if rw > 4 { 1 } else { 0 };
            for tpl in tpls {
                let small = tpl.kind == ObjKind::Enemy;
                let mut placed = false;
                let mut tries = 0;
                while tries < 200 && !placed {
                    tries += 1;
                    let x = i64::from(rng.range((r.x0 + m) as i32, (r.x1 - m) as i32));
                    let y = i64::from(rng.range(y0 as i32, y1 as i32));
                    let i = b.at(x, y);
                    if !b.free(i) || !can_hold(&b.dim, i, tpl.kind) || (!small && (b.taken.contains(&(i as i64 - 1)) || b.taken.contains(&(i as i64 + 1)))) {
                        continue;
                    }
                    b.taken.insert(i as i64);
                    b.dim.objects.push(place(tpl, x as usize, y as usize));
                    placed = true;
                }
                if !placed && !small {
                    // crowded room: take any free tile rather than lose a chest
                    let mut y = y0;
                    while y <= y1 && !placed {
                        let mut x = r.x0;
                        while x <= r.x1 && !placed {
                            let i = b.at(x, y);
                            if b.free(i) && can_hold(&b.dim, i, tpl.kind) {
                                b.taken.insert(i as i64);
                                b.dim.objects.push(place(tpl, x as usize, y as usize));
                                placed = true;
                            }
                            x += 1;
                        }
                        y += 1;
                    }
                }
            }
        };
        if let Some(far) = &room.far {
            drop(&mut b, &room.objs, river_row + 2, r.y1 - 1);
            drop(&mut b, &far.objs, r.y0, river_row - 1);
        } else {
            // the motif may have decided where the treasure stands
            let mut objs: Vec<ObjTpl> = room.objs.clone();
            if let Some((at, k)) = payload.zip(objs.iter().position(|o| o.kind == ObjKind::Chest)) {
                b.taken.insert(at as i64);
                b.dim.objects.push(place(&objs.remove(k), at % b.dim.w, at / b.dim.w));
            }
            let m = if rh > 3 { 1 } else { 0 };
            drop(&mut b, &objs, r.y0 + m, r.y1 - m);
        }
    }
    if bp.room_portals() {
        let mut sunk = Vec::new();
        for (ri, rect) in rects.iter().enumerate() {
            let base = b.elev_of(ri) as i8;
            if rect.tiles(b.dim.w).any(|i| b.dim.ground[i] != st.wall && b.dim.elev[i] > base) {
                b.dim.regions[ri].elev -= 1.0;
                for i in rect.tiles(b.dim.w) { b.dim.elev[i] -= 1; }
                sunk.push(ri);
            }
        }
        sunk_doors_inward(&mut b, &rects, &sunk);
        // Every threshold is part of its own chamber, including the exterior way out.
        for i in 0..b.dim.ground.len() {
            let ri = b.dim.region[i];
            if ri < 0 || b.dim.ground[i] == st.wall { continue; }
            let r = rects[ri as usize];
            let (x, y) = ((i % b.dim.w) as i64, (i / b.dim.w) as i64);
            if x < r.x0 || x > r.x1 || y < r.y0 || y > r.y1 {
                b.dim.elev[i] = b.dim.regions[ri as usize].elev as i8;
            }
        }
        // A door between chambers is stairs where their logical heights differ (nothing of that is
        // painted), else where it meets a sunk floor.
        let logical = |i: usize| bp.rooms[b.dim.region[i] as usize].elev.unwrap_or(0.0) as i8;
        let rises: Vec<i8> = b.dim.objects.iter().map(|o| {
            let (Some("room-door"), Some(to)) = (o.style.as_deref(), o.to.as_ref()) else { return 0 };
            let (from, to) = (o.y as usize * w as usize + o.x as usize, to.y as usize * w as usize + to.x as usize);
            match logical(to) - logical(from) {
                0 => b.dim.elev[to] - b.dim.elev[from],
                rise => rise,
            }
        }).collect();
        for (o, rise) in b.dim.objects.iter_mut().zip(rises) {
            if o.style.as_deref() != Some("room-door") { continue; }
            if rise != 0 {
                let direction = if rise > 0 { "up" } else { "down" };
                o.label = format!("{} · stairs {direction}", o.label);
                o.style = Some(format!("stairs-{direction}"));
            }
        }
        crate::dungeon_rooms::prepare_floor(&mut b.dim, &rects, st.wall);
        straighten_door_walls(&mut b);
    } else {
        rest_walls(&mut b.dim, st.wall);
    }
    crate::furnishing::furnish(&mut b, bp, &rects, seed);
    InteriorTiles { dim: b.dim, exit, exits, barriers, anchors, motifs, failed: Vec::new() }
}

/// A sunk chamber's walls stand two levels above its floor: their face is too deep for a threshold
/// cut into the one wall it shares with a neighbour (`DOOR_WALL`). Its doors to other chambers
/// stand on the edge of its floor instead, the notch walled up again, and the door on the far
/// side leads to the new spot.
fn sunk_doors_inward(b: &mut Build, rects: &[Rect], sunk: &[usize]) {
    let w = b.dim.w;
    for k in 0..b.dim.objects.len() {
        let o = &b.dim.objects[k];
        let (x, y) = (o.x as i64, o.y as i64);
        let i = y as usize * w + x as usize;
        let ri = b.dim.region[i];
        if o.style.as_deref() != Some("room-door") || ri < 0 || !sunk.contains(&(ri as usize)) {
            continue;
        }
        let r = rects[ri as usize];
        let (nx, ny) = (x.clamp(r.x0, r.x1), y.clamp(r.y0, r.y1));
        let n = b.at(nx, ny);
        if (nx, ny) == (x, y) || b.dim.solid[n] != 0 || f64::from(b.dim.elev[n]) != b.dim.regions[ri as usize].elev {
            continue;
        }
        let e = f64::from(b.dim.elev[n]);
        b.wall(i, e);
        let id = b.dim.id.clone();
        let o = &mut b.dim.objects[k];
        (o.x, o.y) = (nx as f64, ny as f64);
        for o in b.dim.objects.iter_mut().filter(|o| o.style.as_deref() == Some("room-door")) {
            if let Some(to) = o.to.as_mut().filter(|t| t.dim == id && (t.x as i64, t.y as i64) == (x, y)) {
                (to.x, to.y) = (nx as f64, ny as f64);
            }
        }
    }
}

/// A door stands in a straight run of its wall, never where the wall turns
/// (`Dimension::in_straight_wall`). Where a door on the edge of a floor has wall beside it on one
/// side (the floor's corner, or a step in its edge), the floor there is carried on along the wall
/// behind the door, so that wall runs straight past it.
fn straighten_door_walls(b: &mut Build) {
    let (w, h) = (b.dim.w as i64, b.dim.h as i64);
    for k in 0..b.dim.objects.len() {
        let o = &b.dim.objects[k];
        let Some(dir) = b.dim.wall_door(o) else { continue };
        let (x, y) = (o.x as i64, o.y as i64);
        if b.dim.in_straight_wall(x as usize, y as usize, dir) {
            continue;
        }
        let (px, py) = dir.delta();
        let inside = |x: i64, y: i64| x >= 0 && y >= 0 && x < w && y < h;
        if !inside(x + px, y + py) || b.dim.solid[b.at(x + px, y + py)] == 0 {
            continue;
        }
        let i = b.at(x, y);
        let (e, ri) = (f64::from(b.dim.elev[i]), b.dim.region[i]);
        for s in [1, -1] {
            let (sx, sy) = (x + s * py, y + s * px);
            // (only rock the floor's own wall is cut from, with wall behind it too)
            if !inside(sx + px, sy + py) {
                continue;
            }
            let (j, back) = (b.at(sx, sy), b.at(sx + px, sy + py));
            if b.dim.solid[j] != 0 && b.dim.ground[j] == b.st.wall && b.dim.solid[back] != 0 {
                b.floor(j, e);
                b.dim.region[j] = ri;
                b.taken.insert(j as i64);
            }
        }
    }
}

/// Sets the height of every wall tile: one level above the floors it faces. A floor's wall reaches
/// as far as its face, a tile of top, and the face of the step down to the rock beyond (as many
/// tiles as the wall table gives rooms for a level, so many a level); where it reaches from floors
/// at two heights, the higher wins. Rock no floor's wall reaches stands one level above the lowest
/// floor, so a raised room raises only the walls round it. (`wall_thickness` leaves room for both.)
fn rest_walls(dim: &mut Dimension, wall: u8) {
    let (w, h) = (dim.w as i64, dim.h as i64);
    let per = (shape::shape::DEFAULT_WALLS.room / 16.0) as i64;
    let floor = |i: usize| dim.ground[i] != wall;
    let lo = (0..dim.ground.len()).filter(|&i| floor(i)).map(|i| dim.elev[i]).min().unwrap_or(0);
    let mut top = vec![lo + 1; dim.ground.len()];
    for i in (0..dim.ground.len()).filter(|&i| floor(i) && dim.elev[i] > lo) {
        let (x, y) = (i as i64 % w, i as i64 / w);
        let reach = per + 1 + per * i64::from(dim.elev[i] - lo);
        for ny in (y - reach).max(0)..=(y + reach).min(h - 1) {
            for nx in (x - reach).max(0)..=(x + reach).min(w - 1) {
                let j = (ny * w + nx) as usize;
                top[j] = top[j].max(dim.elev[i] + 1);
            }
        }
    }
    for (i, t) in top.into_iter().enumerate() {
        if dim.ground[i] == wall {
            dim.elev[i] = t;
        }
    }
}
