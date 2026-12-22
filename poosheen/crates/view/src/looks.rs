//! The looks of a world as its content says: ground from [`tiles`], things from their models.

use crate::frame::{Fetch, Piece, Strip, StripId};
use crate::scene::{Art, Body};
use crate::things::Things;
use art::{Bitmap, Cover, Palette};
use content::{Content, Model, Ref, Role, Stands};
use core_::geom::Dir8;
use core_::{Area, Building, Form, Grown, Placed, Point, Rng, Tri};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use tiles::{CHUNK, Instance, Key, Layer, Tileset, span_height};

/// A building whose picture may be wanted, and that picture by its rows.
struct Lot {
    building: Building,
    rows: OnceLock<Vec<Bitmap>>,
}

pub struct Looks {
    content: Arc<Content>,
    px: i32,
    palette: Palette,
    things: Things,
    /// Lays chunks and names their pieces. Its lock is never held while something is baked.
    set: Mutex<Tileset>,
    /// Bakes by name, and never learns one.
    baker: Tileset,
    /// By the number of its plan. Names of buildings mean something only to tiles that have laid them.
    lots: Mutex<HashMap<u32, Arc<Lot>>>,
    /// What can be worn: the bone it goes on, and its model.
    clothes: Vec<(String, Ref<Model>)>,
}

/// The number that stands for a span in [`Placed::thing`] where no thing of the content is made of it.
pub fn span_thing(content: &Content, name: &str) -> Option<u16> {
    Some(content.bare_span(content.spans.find(name)?))
}

impl Looks {
    pub fn new(content: Arc<Content>, px: i32) -> Self {
        Self::of(content, Vec::new(), px)
    }

    /// With the creatures of a world. Each is grown when it is first looked at.
    pub fn of(content: Arc<Content>, grown: Vec<Grown>, px: i32) -> Self {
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
            things: Things::of(content.clone(), grown, px),
            set: Mutex::new(set),
            baker: Tileset::new(&content, px as u16),
            lots: Mutex::default(),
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

    /// Pixels a bridge raises whoever stands on a spot of the map, given in pixels.
    fn deck(&self, area: &Area, at: Point) -> i32 {
        let px = self.px as f32;
        let (x, y) = (at.x as f32 / px, at.y as f32 / px);
        // Decks lie over gaps. Most things stand on firm ground, and need no look at all the bridges.
        let tile = Point::new(x.floor() as i32, y.floor() as i32);
        let ground = area.cell(tile, Tri::at(x - x.floor(), y - y.floor()));
        if ground.is_none_or(|c| matches!(c.form, Form::Floor)) {
            return 0;
        }
        for s in &area.things {
            let Some(span) = self.span(s.thing) else {
                continue;
            };
            let strip = tiles::Strip::of(s);
            let (fx, fy) = strip.facing.delta();
            let (x, y) = (x - strip.from.x as f32, y - strip.from.y as f32);
            // In tiles, or in tile diagonals for one that runs diagonally, which is how those are measured.
            let along = x * fx as f32 + y * fy as f32;
            let across = y * fx as f32 - x * fy as f32;
            let (long, wide) = (strip.long as f32, strip.wide as f32);
            if (0.0..long).contains(&along) && (0.0..wide).contains(&across) {
                let step = strip.step();
                return (span_height(span, long * step, along * step) * px).round() as i32;
            }
        }
        0
    }

    /// A body on the deck under it, if there is one.
    fn raised(&self, area: &Area, thing: &Placed, body: Body) -> Option<Body> {
        let grown = self.content.grown_of(thing.thing).is_some();
        let on_floor = grown || self.content.things[Ref::new(thing.thing)].stands == Stands::Floor;
        let foot = Point::new(
            thing.at.x * self.px + body.at.x,
            thing.at.y * self.px + body.at.y,
        );
        let up = if on_floor {
            self.deck(area, foot)
        } else {
            0
        };
        Some(Body { up, ..body })
    }

    /// Rows of a building that show in a chunk. A picture may reach over several, and is then laid with each.
    fn rows(&self, b: &Building, chunk: Point) -> impl Iterator<Item = u8> + use<> {
        let shell = self.content.shells.iter().nth(usize::from(b.shell));
        let high = shell.map_or(0.0, |(_, _, s)| {
            let towers = s.towers.as_ref();
            let towers = towers.map_or(0.0, |t| t.over + 1.6 * f32::from(t.wide));
            let roof = f32::from(b.w.max(b.h)) / 2.0 * s.roof.pitch;
            s.storey * f32::from(b.floors.max(1)) + 1.0 + towers + roof
        });
        let high = high.ceil() as i32;
        let (from, to) = (
            Point::new(chunk.x * CHUNK, chunk.y * CHUNK),
            Point::new((chunk.x + 1) * CHUNK, (chunk.y + 1) * CHUNK),
        );
        let (at, w) = (b.at, i32::from(b.w));
        let beside = at.x > to.x || at.x + w < from.x;
        (0..b.h).filter(move |r| {
            let y = at.y + i32::from(*r);
            !beside && y - high < to.y && y + 2 > from.y
        })
    }

    fn building(&self, plan: u32, row: u8) -> Option<Bitmap> {
        let lot = {
            let lots = self.lots.lock().unwrap_or_else(PoisonError::into_inner);
            lots.get(&plan)?.clone()
        };
        // All rows are drawn together, each as large as the whole. So they are drawn once and kept small.
        let rows = lot.rows.get_or_init(|| {
            let mut set = Tileset::new(&self.content, self.px as u16);
            set.lay(&alone(&lot.building), Point::new(0, 0));
            (0..lot.building.h)
                // It is the only plan these tiles know.
                .filter_map(|row| set.picture(&Key::Shell { plan: 0, row }).frames.pop())
                .map(|b| trimmed(&b))
                .collect()
        });
        rows.get(usize::from(row)).cloned()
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

/// An area with nothing but one building, at its corner.
fn alone(b: &Building) -> Area {
    let mut area = Area::new("", core_::AreaKind::Surface, 0, 0);
    area.buildings.push(Building {
        at: Point::new(0, 0),
        level: 0,
        ..b.clone()
    });
    area
}

/// Without the empty rows and columns around what is drawn. Each row of a building comes as large as all of it.
fn trimmed(b: &Bitmap) -> Bitmap {
    let w = usize::from(b.w).max(1);
    let (mut x0, mut y0, mut x1, mut y1) = (w, usize::from(b.h), 0, 0);
    for (i, t) in b.texels.iter().enumerate() {
        if t.cover != Cover::None {
            let (x, y) = (i % w, i / w);
            (x0, x1) = (x0.min(x), x1.max(x + 1));
            (y0, y1) = (y0.min(y), y1.max(y + 1));
        }
    }
    if x1 == 0 {
        return Bitmap::new(1, 1, Point::new(0, 0));
    }
    Bitmap {
        w: (x1 - x0) as u16,
        h: (y1 - y0) as u16,
        pivot: Point::new(b.pivot.x - x0 as i32, b.pivot.y - y0 as i32),
        texels: (y0..y1)
            .flat_map(|y| &b.texels[y * w + x0..y * w + x1])
            .copied()
            .collect(),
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
        if let Some(Key::Shell { plan, row }) = key {
            return self
                .building(plan, row)
                .map_or(Fetch::Never, |b| Fetch::Ready(Strip::still(b)));
        }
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
        let of_span = |set: &Tileset, i: &Instance| matches!(set.key(i.piece), Some(Key::Span(_)));
        let mut all = set.lay(area, chunk);
        all.retain(|i| !matches!(set.key(i.piece), Some(Key::Shell { .. })));
        for b in &area.buildings {
            let rows = self.rows(b, chunk);
            let mut parts = Vec::new();
            for row in rows {
                if parts.is_empty() {
                    parts = set.lay(&alone(b), Point::new(0, 0));
                }
                for i in &parts {
                    if let Some(Key::Shell { plan, row: r }) = set.key(i.piece)
                        && *r == row
                    {
                        let mut lots = self.lots.lock().unwrap_or_else(PoisonError::into_inner);
                        lots.entry(*plan).or_insert_with(|| {
                            Arc::new(Lot {
                                building: b.clone(),
                                rows: OnceLock::new(),
                            })
                        });
                        all.push(Instance {
                            x: i.x + b.at.x * self.px,
                            y: i.y + b.at.y * self.px,
                            order: i.order + b.at.y * self.px,
                            level: b.level,
                            ..*i
                        });
                    }
                }
            }
        }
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
        if let Some(i) = self.content.grown_of(thing.thing) {
            return self.raised(area, thing, self.things.grown(i, thing.facing)?);
        }
        if usize::from(thing.thing) >= self.content.things.len() {
            return None;
        }
        let kind = &self.content.things[Ref::new(thing.thing)];
        let folk = kind
            .actor
            .as_ref()
            .is_some_and(|a| matches!(a.role, Role::Hero | Role::Folk));
        if !folk {
            return self.raised(area, thing, self.things.body(thing, beside)?);
        }
        let model = kind.models.first()?.0;
        let wears = self.clothes_of(model, thing.seed);
        self.raised(area, thing, self.things.body_in(thing, beside, wears)?)
    }

    fn lift(&self, area: &Area, at: Point) -> i32 {
        self.deck(area, at)
    }

    fn dab_thing(&self, thing: &Placed) -> Option<(u16, u8)> {
        self.things.dab(thing)
    }
}
