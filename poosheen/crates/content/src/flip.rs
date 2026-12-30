//! The same model left for right, so that things of one kind do not all look the same way. Made before it is drawn, so
//! light falls on it as on any other.

use crate::limb::Limb;
use crate::model::{Mark, Model, Motion, Part, V3};

/// A place or a way.
const fn across([x, y, z]: V3) -> V3 {
    [-x, y, z]
}

/// Degrees about x, y and z.
const fn turned([x, y, z]: V3) -> V3 {
    [x, -y, -z]
}

impl Model {
    /// Left for right, in every clip.
    pub fn mirrored(&self) -> Self {
        let mut model = self.clone();
        for b in &mut model.bones {
            (b.at, b.turn) = (across(b.at), turned(b.turn));
        }
        for Part {
            shape, at, turn, ..
        } in &mut model.parts
        {
            (*shape, *at, *turn) = (shape.across(), across(*at), turned(*turn));
        }
        for Mark {
            shape, at, turn, ..
        } in &mut model.marks
        {
            (*shape, *at, *turn) = (shape.across(), across(*at), turned(*turn));
        }
        model.limbs.iter_mut().for_each(Limb::mirror);
        for g in model.clips.values_mut().flat_map(|c| &mut c.goals) {
            g.mirror();
        }
        for t in model.clips.values_mut().flat_map(|c| &mut c.tracks) {
            let way = match t.of {
                Motion::Move | Motion::Tread => across,
                Motion::Turn => turned,
                Motion::Swell => continue,
            };
            for w in &mut t.waves {
                w.amount = way(w.amount);
            }
            for k in &mut t.keys {
                k.1 = way(k.1);
            }
        }
        model
    }
}
