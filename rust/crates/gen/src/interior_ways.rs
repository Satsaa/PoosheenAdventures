//! The ways between the chambers of a room floor (dungeons and caves, `room_portals`): the doorway
//! objects in their walls, and what stands in them.
//!
//! A door (locked, sealed, a boss door, ...) closes its doorway with a shutter. A gate that is a
//! thing standing in the way (`content::GateKindDef::thing`: a bush, a boulder, a guard, water, a
//! chasm, cracked rock) leaves the doorway open and is drawn as itself in the doorway's mouth, on
//! each side: its object on the first tile of floor inside (water and a chasm also lay their ground
//! across the mouth), or, for cracked rock, in the doorway itself. A dark passage is an open
//! doorway: the dark is the chamber behind it.

use content::{gate_thing, is_passage};
use pcore::types::{DimPos, Dir, GateKind, ObjKind, Req};

use crate::blueprint::{DoorBP, InteriorBP, StairBP};
use crate::interior_tiles::Build;
use crate::stack_base::map_obj;

/// What a doorway's object shows of its gate: a door's kind (drawn as a shutter), or nothing.
fn shutter(gate: GateKind) -> Option<GateKind> {
    (gate != GateKind::Open && !is_passage(gate) && gate_thing(gate).is_none()).then_some(gate)
}

impl Build<'_> {
    /// The doorway of chamber `ri` at `(x, y)` (its threshold, in the wall; `dir` out of the
    /// chamber) on the way `d`, leading to `(tx, ty)`.
    pub(crate) fn room_door(&mut self, bp: &InteriorBP, d: &DoorBP, ri: usize, (x, y, dir): (i64, i64, Dir), (tx, ty): (i64, i64)) {
        let label = if d.gate == GateKind::Open || gate_thing(d.gate).is_some() {
            "Doorway"
        } else if is_passage(d.gate) {
            "Doorway into the dark"
        } else {
            &d.label
        };
        let mut o = map_obj(format!("door.{}.{ri}", d.edge_id), ObjKind::Entrance, x as usize, y as usize, label);
        o.dir = Some(dir);
        o.gate = shutter(d.gate);
        o.req = Some(d.req.clone());
        o.edge_id = Some(d.edge_id.clone());
        o.style = Some("room-door".into());
        o.to = Some(DimPos { dim: bp.id.clone(), x: tx as f64, y: ty as f64 });
        self.dim.objects.push(o);
        self.stand_in_way(ri, (x, y, dir), d.gate, &d.req, &d.edge_id, &d.label);
    }

    /// The stairs of chamber `ri` at its threshold `(x, y)` (`dir` out of the chamber) to another floor.
    pub(crate) fn room_stairs(&mut self, sb: &StairBP, (x, y, dir): (i64, i64, Dir)) {
        let mut o = map_obj(format!("v.{}", sb.edge_id), ObjKind::Entrance, x as usize, y as usize, sb.label.clone());
        o.dir = Some(dir);
        o.style = Some(if sb.up { "stairs-up" } else { "stairs-down" }.into());
        o.edge_id = Some(sb.edge_id.clone());
        o.gate = shutter(sb.gate);
        o.req = Some(sb.req.clone());
        o.to = Some(DimPos { dim: sb.to.clone(), x: x as f64, y: y as f64 });
        self.dim.objects.push(o);
        self.stand_in_way(sb.room, (x, y, dir), sb.gate, &sb.req, &sb.edge_id, &sb.label);
    }

    /// A gate that is a thing, in the mouth of chamber `ri`'s doorway at `(x, y)`.
    fn stand_in_way(&mut self, ri: usize, (x, y, dir): (i64, i64, Dir), gate: GateKind, req: &Req, edge_id: &str, label: &str) {
        let Some(thing) = gate_thing(gate) else { return };
        let (ix, iy) = match dir { Dir::E => (-1, 0), Dir::W => (1, 0), Dir::N => (0, 1), Dir::S => (0, -1) };
        let (ox, oy) = if thing.in_wall { (x, y) } else { (x + ix, y + iy) };
        if let Some(ground) = thing.ground {
            // across the mouth: the tile inside the doorway and the floor to either side of it
            for k in -1..=1 {
                let i = self.at(ox + k * iy.abs(), oy + k * ix.abs());
                if self.dim.region[i] == ri as i16 && self.dim.ground[i] == self.st.floor && self.dim.solid[i] == 0 {
                    self.dim.ground[i] = ground;
                    self.taken.insert(i as i64);
                }
            }
        }
        let mut o = map_obj(format!("g.{edge_id}.{ri}"), ObjKind::Gate, ox as usize, oy as usize, label);
        o.gate = Some(gate);
        o.req = Some(req.clone());
        o.edge_id = Some(edge_id.to_owned());
        o.dir = Some(dir);
        self.dim.objects.push(o);
    }

    /// A door between chambers is stairs where their logical heights differ (nothing of that is
    /// painted), else where it meets a sunk floor.
    pub(crate) fn mark_door_stairs(&mut self, bp: &InteriorBP) {
        let w = self.dim.w;
        let logical = |i: usize| bp.rooms[self.dim.region[i] as usize].elev.unwrap_or(0.0) as i8;
        let rises: Vec<i8> = self.dim.objects.iter().map(|o| {
            let (Some("room-door"), Some(to)) = (o.style.as_deref(), o.to.as_ref()) else { return 0 };
            let (from, to) = (o.y as usize * w + o.x as usize, to.y as usize * w + to.x as usize);
            match logical(to) - logical(from) {
                0 => self.dim.elev[to] - self.dim.elev[from],
                rise => rise,
            }
        }).collect();
        for (o, rise) in self.dim.objects.iter_mut().zip(rises) {
            if o.style.as_deref() != Some("room-door") || rise == 0 { continue; }
            let direction = if rise > 0 { "up" } else { "down" };
            o.label = format!("{} · stairs {direction}", o.label);
            o.style = Some(format!("stairs-{direction}"));
        }
    }
}
