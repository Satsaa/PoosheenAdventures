//! Pictures of the content's things, baked from their models. An [`Art`](crate::Art) hands its things on to this and
//! only has to know the ground.

use crate::frame::{Fetch, Pose, Strip, StripId};
use crate::scene::Body;
use art::Baker;
use content::{Content, Model, Ref, Stands, Thing};
use core_::geom::Dir8;
use core_::{Placed, Point, Rng};
use std::sync::Arc;

/// Clips one model can have.
const CLIPS: u32 = 64;
const VIEWS: u32 = 8;

pub struct Things {
    content: Arc<Content>,
    px: i32,
}

impl Things {
    pub const fn new(content: Arc<Content>, px: i32) -> Self {
        Self { content, px }
    }

    /// Ids from 0 up to but without this are pictures of things; the rest are free for others.
    pub fn ids(&self) -> u32 {
        self.content.models.len() as u32 * CLIPS * VIEWS
    }

    fn known(&self, thing: u16) -> Option<&Thing> {
        let t = &self.content.things;
        (usize::from(thing) < t.len()).then(|| &t[Ref::new(thing)])
    }

    /// A model in a clip, seen from a side. A clip it does not have is its idle.
    pub fn id(&self, model: Ref<Model>, clip: &str, facing: Dir8) -> StripId {
        let m = &self.content.models[model];
        let clips = || m.clips.keys();
        let clip = clips()
            .position(|c| c == clip)
            .or_else(|| clips().position(|c| c == "idle"))
            .unwrap_or(0) as u32;
        let view = if m.views == 1 { Dir8::S } else { facing } as u32;
        StripId((u32::from(model.index) * CLIPS + clip.min(CLIPS - 1)) * VIEWS + view)
    }

    pub fn strip(&self, id: StripId) -> Fetch {
        if id.0 >= self.ids() {
            return Fetch::Never;
        }
        let model = &self.content.models[Ref::new((id.0 / (CLIPS * VIEWS)) as u16)];
        let Some((name, clip)) = model.clips.iter().nth((id.0 / VIEWS % CLIPS) as usize) else {
            return Fetch::Never;
        };
        let view = Dir8::ALL[(id.0 % VIEWS) as usize];
        let frames = Baker::new(model, self.px as u16).strip(name, view);
        Fetch::Ready(Strip {
            rate: frames.len() as f32 / clip.seconds.max(0.01),
            frames: frames.into_iter().map(Arc::new).collect(),
        })
    }

    pub fn body(&self, placed: &Placed) -> Option<Body> {
        let thing = self.known(placed.thing)?;
        let weights = thing.models.iter().map(|m| f64::from(m.1));
        let pick = Rng::new(placed.seed).fork("look").weighted(weights)?;
        let model = thing.models[pick].0;
        let px = self.px;
        let (w, h) = (i32::from(thing.size.0), i32::from(thing.size.1));
        // What is set into a wall stands at its foot; everything else in the middle of its tiles.
        let south = if thing.stands == Stands::Wall {
            h * px
        } else {
            h * px / 2
        };
        // A model seen from straight above that one can walk over is part of the floor.
        let floor = thing.stands == Stands::Floor && !thing.solid;
        let lies = floor && self.content.models[model].front <= 0.0;
        Some(Body {
            strip: self.id(model, "idle", placed.facing),
            at: Point::new(w * px / 2, south),
            sort: 0,
            pose: if lies { Pose::Lies } else { Pose::Stands },
            swap: 0,
            light: thing.light,
            light_at: Point::new(0, 0),
        })
    }

    /// Ramp and tone of trees on the overview: their most seen skin.
    pub fn dab(&self, placed: &Placed) -> Option<(u16, u8)> {
        let thing = self.known(placed.thing)?;
        let model = &self.content.models[thing.models.first()?.0];
        let last = model.parts.last()?;
        (thing.solid && thing.stands == Stands::Floor)
            .then(|| (model.skins[last.skin].ramp.index, 85))
    }
}
