//! Connected chambers share a plan. Each chamber becomes its own renderable map.
//! Door pairs retain their plan coordinates until both rooms (or both storeys) have been built.
use crate::blueprint::InteriorBP;
use crate::interior_tiles::InteriorTiles;
use crate::tile_util::new_dim;
use crate::tiles::{Layer, Layers};
use canon::U8a;
use pcore::types::{DimPos, Dimension};
use std::collections::HashMap;

struct Frame {
    id: String,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}

impl Frame {
    fn contains(&self, x: usize, y: usize) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }
}

#[derive(Default)]
pub(crate) struct Rooms {
    floors: HashMap<String, Vec<Frame>>,
    home_doors: HashMap<String, (String, String)>,
}

impl Rooms {
    pub fn split(&mut self, bp: &InteriorBP, it: InteriorTiles, layers: &mut Vec<Layer>) {
        let d = &it.dim;
        let mut frames = Vec::new();
        for (ri, r) in it.rects.iter().enumerate() {
            let frame = Frame {
                id: if ri == bp.entry_room {
                    bp.id.clone()
                } else {
                    bp.rooms[ri].loc.clone()
                },
                x: (r.x0 - 2) as usize,
                y: (r.y0 - 2) as usize,
                w: (r.x1 - r.x0 + 5) as usize,
                h: (r.y1 - r.y0 + 5) as usize,
            };
            let name = &d.regions[ri].name;
            let mut room = new_dim(&frame.id, name, d.kind, frame.w, frame.h, d.sw, d.sh, None);
            room.room_origin = Some(pcore::types::Xy { x: frame.x as f64, y: frame.y as f64 });
            room.floor.clone_from(&d.floor);
            room.group = Some(d.group.as_ref().unwrap_or(&bp.id).clone());
            room.parent.clone_from(&d.parent);
            room.region.fill(0);
            let mut region = d.regions[ri].clone();
            region.x -= frame.x as f64;
            region.y -= frame.y as f64;
            room.regions.push(region);
            let indices =
                (0..room.w * room.h).map(|i| (frame.y + i / frame.w) * d.w + frame.x + i % frame.w);
            // Each chamber owns its enclosing rock. The shared plan may contain a
            // higher neighbouring chamber whose wall heights reach into this crop.
            let wall = content::interior(bp.style).unwrap().wall;
            let ceiling = indices
                .clone()
                .filter(|&j| d.ground[j] != wall)
                .map(|j| d.elev[j])
                .max()
                .unwrap_or(room.regions[0].elev as i8)
                + 1;
            let mut barriers = indexmap::IndexMap::new();
            let mut anchors = indexmap::IndexMap::new();
            for (i, j) in indices.clone().enumerate() {
                room.ground[i] = d.ground[j];
                room.elev[i] = if d.ground[j] == wall {
                    ceiling
                } else {
                    d.elev[j]
                };
                room.deco[i] = d.deco[j];
                room.solid[i] = d.solid[j];
                if let Some(edge) = it.barriers.get(&j) {
                    barriers.insert(i, edge.clone());
                }
                if let Some(loc) = it.anchors.get(&j) {
                    anchors.insert(i, loc.clone());
                }
            }
            let crop = |a: &U8a| U8a(indices.clone().map(|j| a[j]).collect());
            room.cut = d.cut.as_ref().map(crop);
            room.lip = d.lip.as_ref().map(crop);
            for o in &d.objects {
                if frame.contains(o.x as usize, o.y as usize) {
                    let mut o = o.clone();
                    o.x -= frame.x as f64;
                    o.y -= frame.y as f64;
                    room.objects.push(o);
                }
            }
            if let Some(exit) = room
                .objects
                .iter()
                .find(|o| o.style.as_deref() == Some("exit"))
            {
                room.parent.clone_from(&exit.to);
            }
            layers.push(Layer {
                dim: room,
                anchors,
                barriers,
            });
            frames.push(frame);
        }
        if let Some(home) = d
            .objects
            .iter()
            .find(|o| o.id.starts_with("v.") && o.to == d.parent)
        {
            let from = frames
                .iter()
                .find(|f| f.contains(home.x as usize, home.y as usize))
                .unwrap();
            for frame in &frames {
                self.home_doors
                    .insert(frame.id.clone(), (home.id.clone(), from.id.clone()));
            }
        }
        self.floors.insert(d.id.clone(), frames);
    }

    fn local(&self, p: &mut DimPos) {
        let Some(floor) = self.floors.get(&p.dim) else {
            return;
        };
        let frame = floor
            .iter()
            .find(|f| f.contains(p.x as usize, p.y as usize))
            .expect("door lands in a dungeon room");
        p.dim.clone_from(&frame.id);
        p.x -= frame.x as f64;
        p.y -= frame.y as f64;
    }

    pub fn connect(&self, layers: &mut Layers) {
        // A storey can have a different footprint or an occupied doorway on the adjoining floor.
        // Match the actual endpoints by the planned edge, independent of their local coordinates.
        let mut vertical = HashMap::<_, Vec<_>>::new();
        for l in &layers.ins {
            if !l.dim.is_dungeon_room() {
                continue;
            }
            for o in l.dim.objects.iter().filter(|o| o.id.starts_with("v.")) {
                vertical.entry(o.id.clone()).or_default().push(DimPos {
                    dim: l.dim.id.clone(),
                    x: o.x,
                    y: o.y,
                });
            }
        }
        let redirect = |d: &mut Dimension| {
            if let Some((door, from)) = self.home_doors.get(&d.id) {
                d.parent = vertical[door].iter().find(|p| &p.dim != from).cloned();
            } else if let Some(p) = &mut d.parent {
                self.local(p);
            }
            for o in &mut d.objects {
                if let Some(p) = &mut o.to {
                    if let Some(pair) = vertical.get(&o.id) {
                        *p = pair
                            .iter()
                            .find(|p| p.dim != d.id)
                            .expect("paired storey door")
                            .clone();
                    } else {
                        self.local(p);
                    }
                }
            }
        };
        for st in &mut layers.sts {
            redirect(&mut st.dim);
        }
        for l in &mut layers.ins {
            redirect(&mut l.dim);
        }
    }
}
