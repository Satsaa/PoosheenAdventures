//! Port of `demo/src/gen/interiorTiles.ts`.
//! Dungeon rooms share a floor plan. Their aligned thresholds become paired portals before
//! each room is cropped into its own map. Other interiors retain their walkable passages.

use pcore::types::PlaceStyle;
use indexmap::IndexMap;
use std::collections::HashSet;

use content::{interior, InteriorDef, D, T};
use pcore::rng::{child_seed, Rng};
use pcore::types::{DimKind, DimPos, Dimension, Dir, GateKind, LocId, ObjKind, RegionInfo, Xy};
use shape::tileset::can_hold;

use crate::blueprint::{InteriorBP, ObjTpl};
use crate::stack_base::{map_obj, new_dim, place};
use crate::tile_util::{flight_depth, lay_flight};

pub struct InteriorTiles {
    pub dim: Dimension,
    pub(crate) rects: Vec<Rect>,
    /** tile of the way out, inside the entry room (floors without a way out to the world: -1, -1) */
    pub exit: Xy,
    /** further ways out (a tunnel's other mouth): edge id -> tile inside the room it is in */
    pub exits: IndexMap<String, Xy>,
    /** tiles that separate zones: door tile index -> edge id */
    pub barriers: IndexMap<usize, String>,
    /** anchor tile index -> zone, for the tile/graph consistency check */
    pub anchors: IndexMap<usize, LocId>,
}

#[derive(Clone, Copy)]
pub(crate) struct Rect {
    pub(crate) x0: i64,
    pub(crate) y0: i64,
    pub(crate) x1: i64,
    pub(crate) y1: i64,
}

impl Rect {
    fn tiles(self, width: usize) -> impl Iterator<Item = usize> {
        (self.y0..=self.y1).flat_map(move |y| {
            let row = y as usize * width;
            row + self.x0 as usize..=row + self.x1 as usize
        })
    }
}

/// The shared grid keeps opposite doors aligned across rooms and across storeys.
fn wall_thickness(bp: &InteriorBP) -> i64 {
    let (lo, hi) = elev_range(bp);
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

/// what each style of interior is built of (content/places.ts)
fn style_of(s: PlaceStyle) -> &'static InteriorDef {
    interior(s).or_else(|| interior(PlaceStyle::Dungeon)).unwrap()
}

/// `x` is truthy (a number that is set and not 0)
fn truthy(x: Option<f64>) -> bool {
    x.is_some_and(|v| v != 0.0 && !v.is_nan())
}

struct Build<'a> {
    st: &'static InteriorDef,
    dim: Dimension,
    w: i64,
    taken: HashSet<i64>, // (only asked, never iterated)
    bp: &'a InteriorBP,
}

impl Build<'_> {
    fn at(&self, x: i64, y: i64) -> usize {
        (y * self.w + x) as usize
    }
    fn floor(&mut self, i: usize, e: f64) {
        self.dim.ground[i] = self.st.floor;
        self.dim.elev[i] = e as i8;
        self.dim.solid[i] = 0;
        self.dim.deco[i] = D::NONE;
    }
    fn wall(&mut self, i: usize, e: f64) {
        self.dim.ground[i] = self.st.wall;
        self.dim.elev[i] = (e + 1.0) as i8;
        self.dim.solid[i] = 1;
        self.dim.deco[i] = D::NONE;
    }
    fn elev_of(&self, ri: usize) -> f64 {
        // Reserve level zero for the floor of a chamber with a raised ledge.
        self.bp.rooms[ri].elev.unwrap_or(0.0) + f64::from(self.bp.room_portals())
    }
    fn threshold(&mut self, ri: usize, x: i64, y: i64, dir: Dir) {
        let i = self.at(x, y);
        self.floor(i, self.elev_of(ri));
        self.dim.region[i] = ri as i16;
        let inward = match dir { Dir::E => -1, Dir::W => 1, Dir::N => self.w, Dir::S => -self.w };
        for step in 0..=2 { self.taken.insert(i as i64 + step * inward); }
    }

    fn free_threshold(&mut self, ri: usize, rect: Rect, dir: Dir) -> (i64, i64) {
        let horizontal_wall = matches!(dir, Dir::S | Dir::N);
        let (lo, hi) = if horizontal_wall { (rect.x0, rect.x1) } else { (rect.y0, rect.y1) };
        let point = |k| match dir {
            Dir::E => (rect.x1+1, k), Dir::W => (rect.x0-1, k),
            Dir::N => (k, rect.y0-1), Dir::S => (k, rect.y1+1),
        };
        let (x, y) = (lo..=hi).filter(|&k| {
            let (x,y) = point(k);
            !self.taken.contains(&(y*self.w + x))
        }).min_by_key(|&k| (2*k-lo-hi).abs()).map(point).expect("free room threshold");
        self.threshold(ri, x, y, dir);
        (x,y)
    }
    fn free(&self, i: usize) -> bool {
        self.dim.solid[i] == 0 && !self.taken.contains(&(i as i64))
    }
}

pub fn realise_interior(bp: &InteriorBP, seed: u32) -> InteriorTiles {
    let mut rng = Rng::new(child_seed(seed, &bp.id));
    let st = style_of(bp.style);
    let dungeon = bp.rooms.len() > 1;
    let gw = bp.gw;

    // 1. the uneven grid: floor span of every column and row, with one shared wall line between.
    //    Floors of one building draw the same grid, so stairs come out at the same tile on both.
    let mut grid = Rng::new(child_seed(seed, &format!("grid{}", bp.group.as_deref().unwrap_or(&bp.id))));
    let shared_grid = dungeon || bp.group.is_some();
    let col_w: Vec<i64> = (0..bp.gw).map(|_| if shared_grid { i64::from(grid.range(7, 12)) } else { 10 }).collect();
    let row_h: Vec<i64> = (0..bp.gh).map(|_| if shared_grid { i64::from(grid.range(6, 9)) } else { 8 }).collect();
    //    Walls are WT tiles thick: every side of a room shows its wall as a face that leans away
    //    from the floor, and a wall needs the depth for a face on either side of it.
    #[allow(non_snake_case)]
    let WT = wall_thickness(bp);
    let (mut col_x, mut row_y) = (Vec::new(), Vec::new());
    let (mut w, mut h) = (WT, WT);
    for &c in &col_w {
        col_x.push(w);
        w += c + WT;
    }
    for &r in &row_h {
        row_y.push(h);
        h += r + WT;
    }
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
    let mut rects: Vec<Rect> = Vec::new();
    for (ri, room) in bp.rooms.iter().enumerate() {
        let (cx, cy) = (room.cell % gw, room.cell / gw);
        let (x_, y_, cw, ch) = (col_x[cx], row_y[cy], col_w[cx], row_h[cy]);
        let e = b.elev_of(ri);
        // (how high each wall stands is settled once every floor is laid: `rest_walls`)
        for y in y_ - WT..y_ + ch + WT {
            for x in x_ - WT..x_ + cw + WT {
                let i = b.at(x, y);
                b.wall(i, e);
                b.dim.region[i] = ri as i16;
            }
        }
        let mut inset = || if dungeon && room.far.is_none() && !stair_rooms.contains(&ri) && rng.chance(0.35) { i64::from(rng.range(1, 2)) } else { 0 };
        let (mut l, mut r, mut t, mut bt) = (inset(), inset(), inset(), inset());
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
        b.dim.regions.push(RegionInfo { id: room.loc.clone(), name: String::new(), biome: bp.style.name().into(), elev: e, x: ((rect.x0 + rect.x1) >> 1) as f64, y: ((rect.y0 + rect.y1) >> 1) as f64, color: "#888".into() });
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
            let level = b.elev_of(d.a) == b.elev_of(d.b);
            let width = if d.gate == GateKind::Open && level { i64::from(rng.range(2, 3)).min(hi - lo + 1) } else { 1 };
            (i64::from(rng.range(lo as i32, (hi - width + 1) as i32)), width)
        };
        if bp.room_portals() {
            let c = first + (width - 1) / 2;
            let (left, right) = if a_first { (d.a, d.b) } else { (d.b, d.a) };
            let (first, last) = if horizontal {
                ((p.x1 + 1, c, Dir::E), (q.x0 - 1, c, Dir::W))
            } else {
                ((c, p.y1 + 1, Dir::S), (c, q.y0 - 1, Dir::N))
            };
            for (ri, (x, y, dir), (tx, ty, _)) in [(left, first, last), (right, last, first)] {
                b.threshold(ri, x, y, dir);
                let label = if d.gate == GateKind::Open { "Doorway" } else { &d.label };
                let mut o = map_obj(format!("door.{}.{ri}", d.edge_id), ObjKind::Entrance, x as usize, y as usize, label);
                o.dir = Some(dir);
                o.gate = Some(d.gate);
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
    let way_out = |b: &mut Build, ri: usize| -> Xy {
        let r = rects[ri];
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
    let exit = if truthy(bp.floor) { Xy { x: -1.0, y: -1.0 } } else { way_out(&mut b, bp.entry_room) };
    let mut exits: IndexMap<String, Xy> = IndexMap::new();
    for x in bp.exits.as_deref().unwrap_or(&[]) {
        let at = way_out(&mut b, x.room);
        exits.insert(x.edge_id.clone(), at);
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
        o.gate = if sb.gate == GateKind::Open { None } else { Some(sb.gate) };
        o.req = Some(sb.req.clone());
        o.to = Some(DimPos { dim: sb.to.clone(), x: x as f64, y: y as f64 });
        b.dim.objects.push(o);
        if sb.home {
            b.dim.parent = Some(DimPos { dim: sb.to.clone(), x: x as f64, y: y as f64 });
        }
    }

    // 5. what is inside each room
    for (ri, room) in bp.rooms.iter().enumerate() {
        let r = rects[ri];
        let (rw, rh) = (r.x1 - r.x0 + 1, r.y1 - r.y0 + 1);
        let ps = style_of(bp.style).pillars;
        let prop = if ps.len() > 1 {
            if rng.chance(0.5) {
                ps[0]
            } else {
                ps[1]
            }
        } else {
            ps.first().copied().unwrap_or(0)
        };
        let block = |b: &mut Build, i: usize| {
            b.dim.solid[i] = 1;
            b.dim.deco[i] = prop;
            b.taken.insert(i as i64);
        };
        let mut river_row = -1;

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
            room_feature(&mut b, &mut rng, ri, r, dungeon, stair_rooms.contains(&ri), &block);
        }

        // anchors name the zones: one on each bank if a river splits the room
        let mut anchor = |b: &mut Build, loc: &LocId, y0: i64, y1: i64| {
            for y in y0..=y1 {
                for x in r.x0..=r.x1 {
                    let i = b.at(x, y);
                    if b.dim.solid[i] == 0 {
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
            let m = if rh > 3 { 1 } else { 0 };
            drop(&mut b, &room.objs, r.y0 + m, r.y1 - m);
        }
    }
    let dungeon_floor = bp.room_portals().then(|| {
        for (ri, rect) in rects.iter().enumerate() {
            let base = b.elev_of(ri) as i8;
            if rect.tiles(b.dim.w).any(|i| b.dim.ground[i] != st.wall && b.dim.elev[i] > base) {
                b.dim.regions[ri].elev -= 1.0;
                for i in rect.tiles(b.dim.w) { b.dim.elev[i] -= 1; }
            }
        }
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
        for o in &mut b.dim.objects {
            if o.style.as_deref() != Some("room-door") { continue; }
            let to = o.to.as_ref().unwrap();
            let rise = b.dim.elev[to.y as usize * w as usize + to.x as usize] -
                b.dim.elev[o.y as usize * w as usize + o.x as usize];
            if rise != 0 {
                let direction = if rise > 0 { "up" } else { "down" };
                o.label = format!("{} · stairs {direction}", o.label);
                o.style = Some(format!("stairs-{direction}"));
            }
        }
        elev_range(bp).0 as i8 + 1
    });
    rest_walls(&mut b.dim, st.wall, dungeon_floor);
    InteriorTiles { dim: b.dim, exit, exits, barriers, anchors, rects }
}

/// Sets the height of every wall tile: one level above the floors it faces. A floor's wall reaches
/// as far as its face, a tile of top, and the face of the step down to the rock beyond (as many
/// tiles as the wall table gives rooms for a level, so many a level); where it reaches from floors
/// at two heights, the higher wins. Rock no floor's wall reaches stands one level above the lowest
/// floor, so a raised room raises only the walls round it. (`wall_thickness` leaves room for both.)
fn rest_walls(dim: &mut Dimension, wall: u8, dungeon_floor: Option<i8>) {
    let (w, h) = (dim.w as i64, dim.h as i64);
    let per = (shape::shape::DEFAULT_WALLS.room / 16.0) as i64;
    let floor = |i: usize| dim.ground[i] != wall;
    let lo = (0..dim.ground.len()).filter(|&i| floor(i)).map(|i| dim.elev[i]).min().unwrap_or(0);
    // The masonry extends all the way to the map boundary. A recessed room changes
    // the floor inside its walls. Its depth must not create a second outline in the masonry.
    let base = dungeon_floor.unwrap_or(lo);
    let mut top = vec![base + 1; dim.ground.len()];
    for i in (0..dim.ground.len()).filter(|&i| floor(i) && dim.elev[i] > base) {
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

/// Carve an archipelago between the room's existing door approaches.
fn flower_platforms(b: &mut Build, rng: &mut Rng, ri: usize, r: Rect, horizontal: bool) -> bool {
    let (width, height) = ((r.x1 - r.x0 + 1) as usize, (r.y1 - r.y0 + 1) as usize);
    let (w, h) = if horizontal { (width, height) } else { (height, width) };
    let tiles: Vec<_> = (0..h * w)
        .map(|i| {
            let (u, v) = ((i % w) as i64, (i / w) as i64);
            if horizontal {
                b.at(r.x0 + u, r.y0 + v)
            } else {
                b.at(r.x0 + v, r.y0 + u)
            }
        })
        .collect();
    let free: Vec<_> = tiles.iter().map(|&i| b.free(i)).collect();
    let Some(plan) = crate::flowers::chasm_layout(w, h, false, &free, rng) else {
        return false;
    };
    let capacity = (0..tiles.len())
        .filter(|&k| {
            let y = tiles[k] as i64 / b.w;
            free[k] && plan.cells[k] >= 0 && !plan.flowers.contains(&k) && y > r.y0 && y < r.y1
        })
        .count();
    if capacity < b.bp.rooms[ri].objs.len() + 1 {
        return false;
    }
    crate::flowers::paint_chasm(&mut b.dim, &tiles, &plan);
    for site in plan.flowers {
        b.taken.insert(tiles[site] as i64);
    }
    true
}

/// The feature of a room with no river through it: pillars, rows of them, a pool or a pit, a
/// raised ledge at its back, or cut corners.
#[allow(clippy::too_many_arguments)]
fn room_feature(b: &mut Build, rng: &mut Rng, ri: usize, r: Rect, dungeon: bool, stair_room: bool, block: &dyn Fn(&mut Build, usize)) {
    let bp = b.bp;
    let (rw, rh) = (r.x1 - r.x0 + 1, r.y1 - r.y0 + 1);
    let cave = bp.style == PlaceStyle::Cave;
    let roomy = rw >= 7 && rh >= 6 && !stair_room;
    let heights = bp.heights == Some(true);
    if roomy && (cave || bp.style == PlaceStyle::Dungeon) && rng.chance(0.40) {
        let horizontal = rng.chance(0.5);
        if flower_platforms(b, rng, ri, r, horizontal) || flower_platforms(b, rng, ri, r, !horizontal) {
            return;
        }
    }
    const KINDS: [&str; 8] = ["notch", "plain", "pillars", "pool", "pit", "corners", "rows", "ledge"];
    let kind = *rng.weighted(&KINDS, |&k| match k {
        "notch" => if bp.style == PlaceStyle::Dungeon && rw >= 6 && rh >= 5 { 5.0 } else { 0.0 },
        "plain" => 2.0,
        "pillars" => 3.0,
        "rows" => {
            if rw >= 8 {
                2.0
            } else {
                0.0
            }
        }
        "corners" => 2.0,
        "ledge" => {
            if heights && roomy {
                if cave {
                    3.0
                } else {
                    1.5
                }
            } else {
                0.0
            }
        }
        "pool" => {
            if roomy && (dungeon || cave) {
                if cave {
                    2.5
                } else {
                    1.5
                }
            } else {
                0.0
            }
        }
        _ => {
            if roomy && dungeon && !cave {
                1.5
            } else {
                0.0
            }
        }
    });
    match kind {
        "pillars" => {
            for (px, py) in [(r.x0 + 2, r.y0 + 1), (r.x1 - 2, r.y0 + 1), (r.x0 + 2, r.y1 - 1), (r.x1 - 2, r.y1 - 1)] {
                let i = b.at(px, py);
                if b.free(i) {
                    block(b, i);
                }
            }
        }
        "rows" => {
            let mut x = r.x0 + 2;
            while x <= r.x1 - 2 {
                for y in [r.y0 + 1, r.y1 - 1] {
                    let i = b.at(x, y);
                    if b.free(i) && rh >= 5 {
                        block(b, i);
                    }
                }
                x += 2;
            }
        }
        "pool" | "pit" => {
            // a pool or pit in the middle, with at least two tiles of floor all the way round
            for y in r.y0 + 2..=r.y1 - 2 {
                for x in r.x0 + 2..=r.x1 - 2 {
                    let i = b.at(x, y);
                    b.dim.solid[i] = 1;
                    b.taken.insert(i as i64);
                    b.dim.ground[i] = if bp.lava == Some(true) {
                        T::LAVA
                    } else if kind == "pit" {
                        T::DEEP
                    } else {
                        T::WATER
                    };
                }
            }
        }
        "ledge" => {
            // the back of the room is a ledge one step up. Its edge is a row that cannot be walked
            // (a height step never lies between two walkable tiles) with a gap for the stairs. Only
            // where no door or stair comes in at that height, so every passage still meets level floor.
            // (the edge is as deep as the face the ledge shows into the room, which looks south: the wall table's depth for one level)
            let deep = flight_depth(&b.dim, (0, -1), 1.0);
            let mut clear = true;
            for y in r.y0..=r.y0 + 1 + deep {
                for x in r.x0..=r.x1 {
                    if b.taken.contains(&(y * b.w + x)) {
                        clear = false;
                    }
                }
            }
            if clear {
                let e = b.elev_of(ri);
                let sx = i64::from(rng.range((r.x0 + 1) as i32, (r.x1 - 1) as i32));
                // (two rows of top, then the edge)
                let edge = r.y0 + 2;
                let foot = edge + deep - 1;
                for y in r.y0..=foot {
                    for x in r.x0..=r.x1 {
                        let i = b.at(x, y);
                        b.dim.elev[i] = (e + 1.0) as i8;
                    }
                }
                for ey in edge..=foot {
                    for x in r.x0..=r.x1 {
                        let i = b.at(x, ey);
                        b.dim.solid[i] = 1;
                        b.taken.insert(i as i64);
                    }
                }
                // the stairs: a flight down through the edge, laid over the face it would have (all its rows),
                // at the ledge's own height, so the ledge's top stays whole behind them and the edge beside
                // them has no face into them; they come down to the floor at their foot.
                let foot_i = b.at(sx, foot);
                lay_flight(&mut b.dim, foot_i, (0, -1), 1.0, e + 1.0);
                b.taken.insert((edge - 1) * b.w + sx);
                b.taken.insert((foot + 1) * b.w + sx);
            }
        }
        "notch" => {
            // One or two corner cutouts leave an L or a T, with straight walls at the recess.
            let (cx, sx) = if rng.chance(0.5) { (r.x0, 1) } else { (r.x1, -1) };
            let (cy, sy) = if rng.chance(0.5) { (r.y0, 1) } else { (r.y1, -1) };
            let ends = if rng.chance(0.35) { 2 } else { 1 };
            for end in 0..ends {
                let (x, dx) = if end == 0 { (cx, sx) } else { (r.x0 + r.x1 - cx, -sx) };
                let cells: Vec<_> = (0..rh/2).flat_map(|j| (0..rw/3).map(move |k| (x+dx*k, cy+sy*j))).map(|(x,y)| b.at(x,y)).collect();
                if cells.iter().all(|&i| b.free(i)) {
                    for i in cells { b.wall(i, b.elev_of(ri)); }
                }
            }
        }
        "corners" => {
            // cut corners make an eight-sided room
            for (cx, cy, sx, sy) in [(r.x0, r.y0, 1, 1), (r.x1, r.y0, -1, 1), (r.x0, r.y1, 1, -1), (r.x1, r.y1, -1, -1)] {
                for (ox, oy) in [(0, 0), (1, 0), (0, 1)] {
                    let i = b.at(cx + ox * sx, cy + oy * sy);
                    if b.free(i) {
                        let e = b.elev_of(ri);
                        b.wall(i, e);
                    }
                }
            }
        }
        _ => {}
    }
}
