//! The looks of a world as its content says: ground from [`tiles`], things from their models.

use crate::frame::{Fetch, Piece, Strip, StripId};
use crate::scene::{Art, Body};
use crate::things::Things;
use art::Palette;
use content::{Content, Model, Ref, Role};
use core_::geom::Dir8;
use core_::{Area, Placed, Point, Rng};
use std::sync::{Arc, Mutex, PoisonError};
use tiles::{CHUNK, Instance, Layer, Tileset, span_height};

pub struct Looks {
    content: Arc<Content>,
    px: i32,
    palette: Palette,
    things: Things,
    /// Lays chunks and names their pieces. Its lock is never held while something is baked.
    set: Mutex<Tileset>,
    /// Bakes by name, and never learns one.
    baker: Tileset,
    /// What can be worn: the bone it goes on, and its model.
    clothes: Vec<(String, Ref<Model>)>,
}

/// The number that stands for a span in [`Placed::thing`] where no thing of the content is made of it.
pub fn span_thing(content: &Content, name: &str) -> Option<u16> {
    let span = content.spans.find(name)?;
    Some(content.things.len() as u16 + span.index)
}

impl Looks {
    pub fn new(content: Arc<Content>, px: i32) -> Self {
        let mut set = Tileset::new(&content, px as u16);
        for (span, ..) in content.spans.iter() {
            set.stand_in(span);
        }
        let clothes = content
            .things
            .iter()
            .filter_map(|(_, _, t)| {
                let bone = t.item.as_ref()?.worn.clone()?;
                Some((bone, t.models.first()?.0))
            })
            .collect();
        Self {
            px,
            palette: Palette::new(&content.ramps),
            things: Things::new(content.clone(), px),
            set: Mutex::new(set),
            baker: Tileset::new(&content, px as u16),
            clothes,
            content,
        }
    }

    fn span(&self, thing: u16) -> Option<&content::Span> {
        let known = self.content.things.len();
        let span = match usize::from(thing).checked_sub(known) {
            None => self.content.things[Ref::new(thing)].span?,
            Some(i) if i < self.content.spans.len() => Ref::new(i as u16),
            Some(_) => return None,
        };
        Some(&self.content.spans[span])
    }

    fn piece(&self, i: &Instance) -> Piece {
        Piece {
            strip: StripId(Things::IDS + i.piece),
            at: Point::new(i.x, i.y),
            z: i32::from(i.level) * self.px,
            layer: i.layer as u8,
            stands: (i.layer == Layer::Front).then_some((i.order - i.y) as i16),
            ahead: 0.0,
        }
    }

    /// Pixels a bridge raises whoever stands on this tile.
    fn lift(&self, area: &Area, at: Point) -> i32 {
        for s in &area.things {
            // Spans along a diagonal are left out: hardly any of them climbs.
            if s.span == (1, 1) || s.facing.diagonal() {
                continue;
            }
            let Some(span) = self.span(s.thing) else {
                continue;
            };
            let level = tiles::Strip::of(s);
            let long = if matches!(s.facing, Dir8::E | Dir8::W) {
                at.x - s.at.x
            } else {
                at.y - s.at.y
            };
            let wide = if matches!(s.facing, Dir8::E | Dir8::W) {
                at.y - s.at.y
            } else {
                at.x - s.at.x
            };
            if (0..level.long).contains(&long) && (0..level.wide).contains(&wide) {
                let up = span_height(span, level.long as f32, long as f32 + 0.5);
                return (up * self.px as f32) as i32;
            }
        }
        0
    }

    /// Something of what fits, for one in two of the folk, always the same for the same one.
    fn clothes_of(&self, model: Ref<Model>, seed: u64) -> Vec<(String, Ref<Model>)> {
        let mut rng = Rng::new(seed).fork("clothes");
        let has = |bone: &str| {
            self.content.models[model]
                .bones
                .iter()
                .any(|b| b.name == bone)
        };
        let fits: Vec<_> = self.clothes.iter().filter(|(b, _)| has(b)).collect();
        if rng.chance(0.5) {
            rng.pick(&fits).map(|f| (*f).clone()).into_iter().collect()
        } else {
            Vec::new()
        }
    }
}

impl Art for Looks {
    fn px(&self) -> i32 {
        self.px
    }

    fn palette(&self) -> &Palette {
        &self.palette
    }

    fn strip(&self, id: StripId) -> Fetch {
        let Some(piece) = id.0.checked_sub(Things::IDS) else {
            return self.things.strip(id);
        };
        let key = {
            let set = self.set.lock().unwrap_or_else(PoisonError::into_inner);
            set.key(piece).copied()
        };
        key.map_or(Fetch::Never, |k| {
            let baked = self.baker.picture(&k);
            Fetch::Ready(Strip {
                rate: if baked.frames.len() > 1 {
                    baked.frames.len() as f32 / baked.seconds
                } else {
                    0.0
                },
                frames: baked.frames.into_iter().map(Arc::new).collect(),
            })
        })
    }

    fn pieces(&self, area: &Area, chunk: Point) -> Vec<Piece> {
        let mut set = self.set.lock().unwrap_or_else(PoisonError::into_inner);
        let home = |i: &Instance| {
            let side = CHUNK * self.px;
            Point::new(i.x.div_euclid(side), i.y.div_euclid(side)) == chunk
        };
        let of_span =
            |set: &Tileset, i: &Instance| matches!(set.key(i.piece), Some(tiles::Key::Span(_)));
        let mut all = set.lay(area, chunk);
        // A bridge is laid whole with the chunk it begins in. Its parts go to the chunks they lie in, or a long
        // one would vanish as soon as its beginning is out of view.
        all.retain(|i| !of_span(&set, i));
        for s in &area.things {
            if self.span(s.thing).is_none() {
                continue;
            }
            let start = Point::new(s.at.x.div_euclid(CHUNK), s.at.y.div_euclid(CHUNK));
            let far = i32::from(s.span.0.max(s.span.1)) / CHUNK + 1;
            if (start.x - chunk.x).abs() > far || (start.y - chunk.y).abs() > far {
                continue;
            }
            let mut alone = Area::new("", area.kind, 0, 0);
            alone.things.push(s.clone());
            let parts = set.lay(&alone, start);
            all.extend(parts.into_iter().filter(|i| of_span(&set, i) && home(i)));
        }
        all.sort_by_key(|i| (i.layer, i.order));
        all.iter().map(|i| self.piece(i)).collect()
    }

    fn body(&self, area: &Area, thing: &Placed, beside: &[Dir8]) -> Option<Body> {
        if usize::from(thing.thing) >= self.content.things.len() {
            return None;
        }
        let kind = &self.content.things[Ref::new(thing.thing)];
        let folk = kind
            .actor
            .as_ref()
            .is_some_and(|a| matches!(a.role, Role::Hero | Role::Folk));
        if !folk {
            return self.things.body(thing, beside);
        }
        let model = kind.models.first()?.0;
        let wears = self.clothes_of(model, thing.seed);
        let mut body = self.things.body_in(thing, beside, wears)?;
        body.up = self.lift(area, thing.at);
        Some(body)
    }

    fn dab_thing(&self, thing: &Placed) -> Option<(u16, u8)> {
        self.things.dab(thing)
    }
}
