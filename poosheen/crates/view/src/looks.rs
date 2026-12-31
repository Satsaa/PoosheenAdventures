//! The looks of a world as its content says: ground from [`tiles`], things from their models.

use crate::about::capital;
use crate::drift::Source;
use crate::frame::{Fetch, Fires, Home, Lamp, Piece, Strip, StripId, dusk};
use crate::guide::Part;
use crate::recipe::Recipe;
use crate::scene::{Acts, Art, Body, Clip, Ember};
use crate::tempo::{Pace, Paces};
use crate::things::{How, Things};
use art::{Bitmap, Palette};
use content::storeys::{self, Climb, Leads};
use content::ways::{Face, REACH};
use content::{Content, Effect, Model, Ramp, Ref, Role, Stands, Thing};
use core_::geom::Dir8;
use core_::wire::write;
use core_::{Area, AreaKind, Building, Form, Grown, Placed, Point, Rng, Tile, Tri};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tiles::{CHUNK, Instance, Key, Layer, Laying, Plan, Tileset, span_height};

/// Where an opening leads, and of what that is which is seen in it: the wall around it, or the floor before it.
type Way = (Leads, Option<Ref<Ramp>>);

pub struct Looks {
    content: Arc<Content>,
    px: i32,
    palette: Palette,
    things: Things,
    /// Lays chunks and names their pieces. Its lock is never held while something is baked.
    set: Mutex<Tileset>,
    /// The chunk that is laid bit by bit, and of which ground it is. Locked before `set` where both are.
    laying: Mutex<Option<((u64, Point), Laying)>>,
    /// Bakes by name, and never learns one.
    baker: Tileset,
    /// By the number of its plan. Names of buildings mean something only to tiles that have laid them.
    lots: Mutex<HashMap<u32, Arc<Plan>>>,
    /// Buildings that recipes asked for, the last at the end.
    built: Mutex<Vec<Arc<Plan>>>,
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
        let mut palette = Palette::new(&content.ramps);
        palette.scum = (content.materials.iter())
            .filter_map(|(_, _, m)| Some((m.ramp.index, m.liquid?.scum?.index)))
            .collect();
        Self {
            px,
            palette,
            things: Things::of(content.clone(), grown, px),
            set: Mutex::new(set),
            laying: Mutex::default(),
            baker: Tileset::new(&content, px as u16),
            lots: Mutex::default(),
            built: Mutex::default(),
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

    fn piece(&self, i: &Instance, set: &Tileset, house: Option<Home>) -> Piece {
        Piece {
            strip: StripId(Things::IDS + i.piece),
            at: Point::new(i.x, i.y),
            z: i32::from(i.level) * self.px - set.below(i.piece),
            layer: i.layer as u8,
            stands: (i.layer == Layer::Front).then_some((i.order - i.y) as i16),
            ahead: f32::from(i.ahead) / 64.0,
            surface: set.surface(i.piece),
            house,
        }
    }

    /// All of a chunk whose tiles are laid.
    fn finished(
        &self,
        set: &mut Tileset,
        area: &Area,
        chunk: Point,
        laying: Laying,
        walls: &BTreeMap<usize, Building>,
    ) -> Vec<Piece> {
        let home = |i: &Instance| {
            let side = CHUNK * self.px;
            Point::new(i.x.div_euclid(side), i.y.div_euclid(side)) == chunk
        };
        let of_span = |set: &Tileset, i: &Instance| matches!(set.key(i.piece), Some(Key::Span(_)));
        let mut all = set.finish(area, laying);
        all.retain(|i| !matches!(set.key(i.piece), Some(Key::Shell { .. })));
        let mut houses: HashMap<(u32, i32, i32), Home> = HashMap::new();
        for (index, b) in area.buildings.iter().enumerate() {
            let b = walls.get(&index).unwrap_or(b);
            let rows = self.rows(b, chunk);
            let mut parts = Vec::new();
            for row in rows {
                if parts.is_empty() {
                    parts = set.lay(&alone(b), Point::new(0, 0));
                }
                for i in &parts {
                    if let Some(Key::Shell { plan, row: r, .. }) = set.key(i.piece)
                        && *r == row
                    {
                        let mut lots = self.lots.lock().unwrap_or_else(PoisonError::into_inner);
                        lots.entry(*plan)
                            .or_insert_with(|| Arc::new(Plan::new(Plan::of(b))));
                        let (x, y) = (i.x + b.at.x * self.px, i.y + b.at.y * self.px);
                        let home = Home {
                            index: index as u16,
                            dusk: dusk(u64::from(b.seed)),
                        };
                        houses.insert((i.piece, x, y), home);
                        all.push(Instance {
                            x,
                            y,
                            order: i.order + b.at.y * self.px,
                            level: b.level + i.level,
                            ..*i
                        });
                    }
                }
            }
        }
        // A bridge is laid whole with the chunk it begins in. Its parts go to the chunks they lie in, or a long
        // one would vanish as soon as its beginning is out of view.
        all.retain(|i| !of_span(set, i));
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
            all.extend(parts.into_iter().filter(|i| of_span(set, i) && home(i)));
        }
        all.sort_by_key(|i| (i.layer, i.order));
        all.iter()
            .map(|i| self.piece(i, set, houses.get(&(i.piece, i.x, i.y)).copied()))
            .collect()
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
        let up = if on_floor { self.deck(area, foot) } else { 0 };
        Some(Body {
            up: body.up + up,
            ..body
        })
    }

    /// Bars by themselves run from east to west. In a gap that is open to the east and the west they have to run
    /// the other way to shut it.
    fn set_in(&self, area: &Area, thing: &Placed, beside: &[Dir8]) -> Option<Vec<Dir8>> {
        let known = beside.is_empty() && usize::from(thing.thing) < self.content.things.len();
        let kind = known.then(|| &self.content.things[Ref::new(thing.thing)])?;
        if !self.content.models[kind.models.first()?.0].runs {
            return None;
        }
        let open = |d: Dir8| {
            let tile = area.tile(thing.at.step(d));
            tile.is_some_and(|t| t.cells.iter().any(|c| c.form == Form::Floor))
        };
        let across = (open(Dir8::E) || open(Dir8::W)) && !open(Dir8::N) && !open(Dir8::S);
        across.then(|| vec![Dir8::N, Dir8::S])
    }

    /// How high the wall is that a thing is set in, if it is in one. The doors of houses are no taller than a storey lets
    /// them be, nor are those in the foot of something large.
    fn wall_at(&self, area: &Area, thing: &Placed) -> Option<Face> {
        /// So high that what bars such a door fills it: see [`REACH`].
        const HOUSE: Face = Face {
            high: 1.5,
            reach: REACH,
            foot: 0.0,
        };
        if let Some(Form::Wall { face, .. }) = area.tile(thing.at)?.whole().map(|c| c.form) {
            // Of a wall that looks elsewhere no more is seen than the tile it takes, and outside less of one that looks
            // straight away.
            let low = area.kind == AreaKind::Surface && face == Dir8::N;
            let foot = if low { tiles::LOST } else { 0.0 };
            return Some(Face {
                high: f32::from(area.wall_depth(face)) - foot,
                reach: if area.home { REACH } else { 1.0 },
                foot,
            });
        }
        let bars = |t: &Placed| {
            let known = usize::from(t.thing) < self.content.things.len();
            known && self.content.things[Ref::new(t.thing)].bars()
        };
        if !bars(thing) {
            return None;
        }
        let within = |at: Point, w: i32, h: i32| {
            (0..w).contains(&(thing.at.x - at.x)) && (0..h).contains(&(thing.at.y - at.y))
        };
        let house = area
            .buildings
            .iter()
            .any(|b| b.cell(thing.at.x - b.at.x, thing.at.y - b.at.y) != 0);
        let body = || {
            area.things.iter().any(|t| {
                usize::from(t.thing) < self.content.things.len()
                    && self.content.things[Ref::new(t.thing)].solid
                    && t.span.0 > 1
                    && !bars(t)
                    && within(t.at, i32::from(t.span.0), i32::from(t.span.1))
            })
        };
        (house || body()).then_some(HOUSE)
    }

    /// Where the opening of a thing leads, if it has one that shows it, and what is seen in it is of. `leads` is
    /// what is known of that: what nobody has joined to anything tells by itself, or goes to the next room.
    fn way(&self, area: &Area, thing: &Placed, leads: Option<Leads>) -> Option<Way> {
        let known = usize::from(thing.thing) < self.content.things.len();
        let kind = known.then(|| &self.content.things[Ref::new(thing.thing)])?;
        let leads = leads.or_else(|| storeys::told(kind)).unwrap_or_default();
        // What one climbs in a house is drawn as a whole.
        let climb = |t: &str| Climb::ALL.iter().any(|c| c.tag(leads) == Some(t));
        if kind.tags.iter().any(|t| climb(&t.0)) {
            return None;
        }
        let cell = area.tile(thing.at).and_then(Tile::whole);
        // A hole in the floor is of what the floor is. Under the sky a mouth is of its own stuff, or it would be of the turf
        // that hangs over it, and so is what stands free.
        let hole = kind.stands == Stands::Floor && kind.shows_way() && !kind.bars();
        let walled =
            |form: Form| matches!(form, Form::Wall { .. }) && area.kind != AreaKind::Surface;
        let of = cell.filter(|c| walled(c.form) || hole && !kind.solid && c.form == Form::Floor);
        // To the next room runs the floor one stands on before the door.
        let of = of.map(|c| {
            let before = area.tile(thing.at.step(thing.facing));
            let floor = before.and_then(Tile::whole);
            let floor = floor.filter(|f| leads == Leads::Level && f.form == Form::Floor);
            floor.unwrap_or(c)
        });
        let of = of.filter(|c| usize::from(c.material) < self.content.materials.len());
        let of = of.map(|c| self.content.materials[Ref::new(c.material)].ramp);
        kind.shows_way().then_some((leads, of))
    }

    /// A thing by itself, on a wall or anywhere else.
    fn seen(
        &self,
        thing: &Placed,
        wall: Option<Face>,
        way: Option<Way>,
        beside: &[Dir8],
        home: Option<Ref<content::Biome>>,
        signs: &[u8],
        clip: &str,
    ) -> Option<Body> {
        if let Some(i) = self.content.grown_of(thing.thing) {
            return self.things.grown(i, thing.facing, clip);
        }
        if usize::from(thing.thing) >= self.content.things.len() {
            return None;
        }
        let kind = &self.content.things[Ref::new(thing.thing)];
        // The hero wears what he finds, and has found nothing yet.
        let folk = kind.actor.as_ref().is_some_and(|a| a.role == Role::Folk);
        let wears = if folk {
            self.clothes_of(kind.models.first()?.0, thing.seed)
        } else {
            Vec::new()
        };
        self.things
            .body_in(thing, wall, way, beside, home, wears, signs, clip)
    }

    /// How far above a row of tiles its picture may reach, in tiles.
    pub(crate) fn height(content: &Content, b: &Building) -> i32 {
        let shell = content.shells.iter().nth(usize::from(b.shell));
        let high = shell.map_or(0.0, |(_, _, s)| {
            let towers = s.towers.as_ref();
            let towers = towers.map_or(0.0, |t| t.over + 1.6 * f32::from(t.wide));
            let roof = f32::from(b.w.max(b.h)) / 2.0 * s.roof.pitch;
            s.storey_of(b.w, b.h, b.floors) * f32::from(b.floors.max(1)) + 1.0 + towers + roof
        });
        high.ceil() as i32
    }

    /// Rows of a building that show in a chunk. A picture may reach over several, and is then laid with each.
    fn rows(&self, b: &Building, chunk: Point) -> impl Iterator<Item = u8> + use<> {
        let high = Self::height(&self.content, b);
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

    fn key(&self, piece: u32) -> Option<Key> {
        let set = self.set.lock().unwrap_or_else(PoisonError::into_inner);
        set.key(piece).copied()
    }

    fn lot(&self, plan: u32) -> Option<Arc<Plan>> {
        let lots = self.lots.lock().unwrap_or_else(PoisonError::into_inner);
        lots.get(&plan).cloned()
    }

    /// Makes a picture from its recipe alone.
    pub fn bake(&self, recipe: &Recipe) -> Fetch {
        let how = How {
            under: false,
            pace: Pace::USUAL,
            snap: Default::default(),
            raster: Default::default(),
        };
        self.bake_so(recipe, how)
    }

    fn bake_so(&self, recipe: &Recipe, how: How) -> Fetch {
        match recipe {
            Recipe::Tile(key) => self.tile(key, how),
            Recipe::House { like, row, part } => self.house(&self.plan(like), *row, *part, how),
            Recipe::Model { look, clip, view } => self.things.bake(look, clip, *view, how),
            Recipe::Mirrored(_) if how.under => Fetch::Never,
            Recipe::Mirrored(of) => self.bake_so(of, How { under: true, ..how }),
            Recipe::Paced { pace, of } => self.bake_so(of, How { pace: *pace, ..how }),
            Recipe::Rasterized { raster, of } => self.bake_so(
                of,
                How {
                    raster: *raster,
                    ..how
                },
            ),
            Recipe::Snapped {
                degrees,
                pixels,
                of,
            } => {
                let snap = art::pose::RigSnap {
                    degrees: *degrees,
                    pixels: *pixels,
                };
                self.bake_so(of, How { snap, ..how })
            }
        }
    }

    pub const fn density(&self) -> i32 {
        self.px
    }

    /// See [`Things::remembers`].
    pub fn remembers(&self) -> usize {
        self.things.remembers()
    }

    /// The plan of a building, kept for a while: its strips are asked for one after the other.
    fn plan(&self, like: &Building) -> Arc<Plan> {
        const KEPT: usize = 8;
        let mut built = self.built.lock().unwrap_or_else(PoisonError::into_inner);
        let known = built.iter().position(|p| p.building == *like);
        let plan = known.map_or_else(|| Arc::new(Plan::new(like.clone())), |i| built.remove(i));
        built.push(plan.clone());
        if built.len() > KEPT {
            built.remove(0);
        }
        plan
    }

    fn tile(&self, key: &Key, how: How) -> Fetch {
        let pace = how.pace.times();
        let baked = if how.under {
            self.baker.mirrored(key, pace)
        } else {
            Some(self.baker.paced(key, pace))
        };
        let Some(baked) = baked else {
            return Fetch::Never;
        };
        Fetch::Ready(Strip {
            rate: if baked.frames.len() > 1 {
                baked.frames.len() as f32 / baked.seconds
            } else {
                0.0
            },
            frames: baked.frames.into_iter().map(Arc::new).collect(),
        })
    }

    fn house(&self, plan: &Plan, row: u8, part: u8, how: How) -> Fetch {
        let made = self.building(plan, row, part, how);
        made.map_or(Fetch::Never, |b| Fetch::Ready(Strip::still(b)))
    }

    /// One strip of a building is made at a time, and all its rows with it.
    fn building(&self, plan: &Plan, row: u8, part: u8, how: How) -> Option<Bitmap> {
        let mut out = self
            .baker
            .building_with(plan, row, part, how.under, how.raster)?;
        // A pane somebody sits behind shines at night only. A pixel has one color, so the other goes beside it.
        let shells = &self.content.shells;
        let shell = usize::from(plan.building.shell);
        let windows =
            (shell < shells.len()).then(|| shells[Ref::new(plan.building.shell)].windows.as_ref());
        if let Some((w, lit)) = windows.flatten().and_then(|w| Some((w, w.lit?)))
            && let Some(glass) = u8::try_from(w.glass.index + 1).ok()
        {
            let lit = lit.ramp.index.to_le_bytes();
            let panes = out
                .texels
                .iter_mut()
                .filter(|t| t.glow > 0 && t.ramp == lit);
            panes.for_each(|t| t.deep = glass);
        }
        Some(out)
    }

    /// Something of what fits, for one in two of the folk, always the same for the same one.
    pub(crate) fn clothes_of(&self, model: Ref<Model>, seed: u64) -> Vec<(String, Ref<Model>)> {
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

/// The number of a piece of ground, if a picture is of one.
fn piece_of(id: StripId) -> Option<u32> {
    id.bare().0.checked_sub(Things::IDS)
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

impl Art for Looks {
    fn rig_snap(&mut self, snap: crate::settings::RigSnaps) {
        self.things.snap = snap;
    }

    fn raster(&mut self, raster: art::Raster) {
        self.things.raster = raster;
    }

    fn px(&self) -> i32 {
        self.px
    }

    fn palette(&self) -> &Palette {
        &self.palette
    }

    fn strip(&self, id: StripId) -> Fetch {
        let Some(piece) = piece_of(id) else {
            return self.things.strip(id);
        };
        let how = How {
            raster: self.things.raster,
            ..How::of(id)
        };
        match self.key(piece) {
            None => Fetch::Never,
            Some(Key::Shell { plan, row, part }) => self
                .lot(plan)
                .map_or(Fetch::Never, |p| self.house(&p, row, part, how)),
            Some(key) => self.tile(&key, how),
        }
    }

    fn mirrored(&self, id: StripId, deep: bool) -> Option<StripId> {
        let Some(piece) = piece_of(id) else {
            return self.things.mirrored(id, deep);
        };
        let set = self.set.lock().unwrap_or_else(PoisonError::into_inner);
        set.mirrors(piece).then(|| id.mirrored())
    }

    fn decks(&self, area: &Area, chunk: Point) -> Vec<Point> {
        let spans = area.things.iter().filter(|s| {
            let span = self.span(s.thing);
            span.is_some_and(|s| !tiles::climbs(s))
        });
        let home = |p: &Point| Point::new(p.x.div_euclid(CHUNK), p.y.div_euclid(CHUNK)) == chunk;
        let tiles = |s: &Placed| tiles::Strip::of(s).tiles();
        spans.flat_map(tiles).map(|t| t.0).filter(home).collect()
    }

    fn recipe(&self, id: StripId) -> Option<Vec<u8>> {
        let mirrored = id.is_mirrored();
        let id = id.upright();
        let recipe = match piece_of(id) {
            None => {
                let recipe = self.things.recipe(id)?.raster(self.things.raster);
                let snap = self.things.snap_for(id);
                if snap == art::pose::RigSnap::default() {
                    recipe
                } else {
                    Recipe::Snapped {
                        degrees: snap.degrees,
                        pixels: snap.pixels,
                        of: Box::new(recipe),
                    }
                }
            }
            Some(piece) => match self.key(piece)? {
                Key::Shell { plan, row, part } => Recipe::House {
                    like: self.lot(plan)?.building.clone(),
                    row,
                    part,
                }
                .raster(self.things.raster),
                key if id.pace() != Pace::USUAL => Recipe::Paced {
                    pace: id.pace(),
                    of: Box::new(Recipe::Tile(key)),
                },
                key => Recipe::Tile(key),
            },
        };
        Some(write(&if mirrored {
            Recipe::Mirrored(Box::new(recipe))
        } else {
            recipe
        }))
    }

    fn told(&self, id: StripId) -> (String, Vec<(&'static str, String)>) {
        let mirrored = id.is_mirrored().then(|| ("Seen", "In water".into()));
        let Some(piece) = piece_of(id) else {
            let (name, mut facts) = self.things.told(id);
            facts.extend(mirrored);
            return (name, facts);
        };
        let c = &self.content;
        let of = |i: u16| capital(&c.materials.name(Ref::new(i)).replace(['-', '_'], " "));
        let (name, what) = match self.key(piece) {
            None => return Default::default(),
            Some(Key::Ground { material, .. }) => (of(material), "Ground"),
            Some(Key::Strew { material, .. }) => (of(material), "Loose things on the ground"),
            Some(Key::Scrap { material, .. }) => (of(material), "Patch of ground"),
            Some(Key::Liquid { material, .. }) => (of(material), "Liquid"),
            Some(Key::Fall { material, .. }) => (of(material), "Waterfall"),
            Some(Key::Wall(w)) => (of(w.material), "Wall"),
            Some(Key::Cap { material, .. }) => (of(material), "Top of rock"),
            Some(Key::Skirt(s)) => (of(s.material), "Below an edge"),
            Some(Key::Hang(_)) => ("Edge".into(), "Below an edge"),
            Some(Key::Band(_)) => ("Edge".into(), "Where two grounds meet"),
            Some(Key::Stair(s)) => (of(s.material), "Stairs"),
            Some(Key::Span(_)) => ("Bridge or stairs".into(), "Part of it"),
            Some(Key::Shell { .. }) => ("Building".into(), "One strip of it"),
        };
        let mut facts = vec![("Kind", what.to_owned())];
        facts.extend(mirrored);
        (name, facts)
    }

    fn kin(&self, id: StripId) -> Option<u64> {
        // A strip of a building is worked out as a whole, whichever of its rows is asked for.
        match self.key(piece_of(id)?)? {
            Key::Shell { plan, part, .. } => Some(u64::from(plan) << 8 | u64::from(part)),
            _ => None,
        }
    }

    fn room_soon(&self, id: StripId, patience: Duration) -> Option<Option<[i32; 4]>> {
        if id.is_mirrored() || id.0 >= Things::IDS {
            return Some(self.room(id));
        }
        self.things.room_soon(id, patience)
    }

    fn room(&self, id: StripId) -> Option<[i32; 4]> {
        if id.is_mirrored() {
            return None;
        }
        let Some(piece) = piece_of(id) else {
            return self.things.room(id);
        };
        let set = self.set.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(&Key::Shell { plan, part, .. }) = set.key(piece) else {
            return None;
        };
        drop(set);
        let lots = self.lots.lock().unwrap_or_else(PoisonError::into_inner);
        let plan = lots.get(&plan)?.clone();
        drop(lots);
        Some(self.baker.building_room(&plan, part))
    }

    fn wades(&self, id: StripId) -> bool {
        let set = self.set.lock().unwrap_or_else(PoisonError::into_inner);
        let key = piece_of(id).and_then(|p| set.key(p)).cloned();
        drop(set);
        let Some(Key::Shell { plan, row, part }) = key else {
            return false;
        };
        let lots = self.lots.lock().unwrap_or_else(PoisonError::into_inner);
        lots.get(&plan).is_some_and(|p| p.wades(row, part))
    }

    fn fires(&self, id: StripId) -> Option<Arc<Fires>> {
        self.things.fires(id)
    }

    fn pieces(&self, area: &Area, chunk: Point) -> Vec<Piece> {
        let mut set = self.set.lock().unwrap_or_else(PoisonError::into_inner);
        let mut laying = set.begin(area, chunk);
        set.go_on(area, &mut laying, CHUNK);
        self.finished(&mut set, area, chunk, laying, &BTreeMap::new())
    }

    fn some_pieces(&self, area: &Area, land: u64, chunk: Point, rows: i32) -> Option<Vec<Piece>> {
        self.with_walls(area, land, chunk, rows, &BTreeMap::new())
    }

    fn with_walls(
        &self,
        area: &Area,
        land: u64,
        chunk: Point,
        rows: i32,
        walls: &BTreeMap<usize, Building>,
    ) -> Option<Vec<Piece>> {
        let mut under_way = self.laying.lock().unwrap_or_else(PoisonError::into_inner);
        let mut set = self.set.lock().unwrap_or_else(PoisonError::into_inner);
        let all = rows >= CHUNK;
        let mut laying = match under_way.take_if(|l| l.0 == (land, chunk)) {
            Some((_, l)) => l,
            None => {
                let begun = set.begin(area, chunk);
                if !all {
                    *under_way = Some(((land, chunk), begun));
                    return None;
                }
                begun
            }
        };
        if !laying.is_over() {
            set.go_on(area, &mut laying, rows);
            if !all {
                *under_way = Some(((land, chunk), laying));
                return None;
            }
        }
        Some(self.finished(&mut set, area, chunk, laying, walls))
    }

    fn pace(&self, pieces: &mut [Piece], paces: &Paces) {
        if paces.ground() == 0 {
            return;
        }
        let set = self.set.lock().unwrap_or_else(PoisonError::into_inner);
        for p in pieces {
            let stirs = piece_of(p.strip).and_then(|i| set.stirs(i));
            paces.give(p, stirs);
        }
    }

    fn current(&self, strip: StripId, paces: Paces) -> bool {
        let pace = match piece_of(strip) {
            Some(i) => {
                let set = self.set.lock().unwrap_or_else(PoisonError::into_inner);
                paces.tile(set.stirs(i))
            }
            None => paces.at(self.things.mover(strip)),
        };
        strip.pace() == pace
    }

    fn retire(&self, paces: Paces) {
        self.things.retain(|id| self.current(id, paces));
    }

    fn meets(&self, thing: &Placed, way: Dir8, other: &Placed) -> bool {
        let kind = |t: &Placed| {
            let known = usize::from(t.thing) < self.content.things.len();
            known.then(|| &self.content.things[Ref::new(t.thing)])
        };
        // What one goes through has its sides left and right of the way it looks.
        let side = || {
            let ((x, y), (dx, dy)) = (way.delta(), other.facing.delta());
            x * dx + y * dy == 0
        };
        let joins = |t: &Thing| t.models.iter().any(|m| self.content.models[m.0].joins());
        thing.thing == other.thing
            || kind(other).is_some_and(|o| o.flanked) && side() && kind(thing).is_some_and(joins)
    }

    fn body(
        &self,
        area: &Area,
        thing: &Placed,
        beside: &[Dir8],
        signs: &[u8],
        leads: Option<Leads>,
    ) -> Option<Body> {
        let way = self.way(area, thing, leads);
        let wall = self.wall_at(area, thing);
        // In a doorway it goes from side to side of it, whichever way that looks.
        let turned = match wall {
            Some(_) => Some(Vec::new()),
            None => self.set_in(area, thing, beside),
        };
        let beside = turned.as_ref().map_or(beside, |b| &b[..]);
        let home = area
            .has(thing.at)
            .then(|| area.owner.get(area.index(thing.at)))
            .flatten()
            .and_then(|o| area.regions.get(usize::from(o[2])))
            .filter(|r| usize::from(r.biome) < self.content.biomes.len())
            .map(|r| Ref::new(r.biome));
        self.raised(
            area,
            thing,
            self.seen(thing, wall, way, beside, home, signs, "idle")?,
        )
    }

    fn spread(&self, thing: &Placed, part: Option<&Part>) -> Vec<Point> {
        let own = || vec![part.and_then(|p| p.at).unwrap_or(thing.at)];
        let known = usize::from(thing.thing) < self.content.things.len();
        let Some(kind) = known.then(|| &self.content.things[Ref::new(thing.thing)]) else {
            return own();
        };
        let does = |e| kind.mechanism.iter().any(|m| m.does.contains(&e));
        if kind.span.is_some() || !(does(Effect::Spans) || does(Effect::Opens)) {
            return own();
        }
        let tiles = part.map(|p| &p.tiles).filter(|t| !t.is_empty());
        if let Some(tiles) = tiles {
            return tiles.clone();
        }
        let steps = |all: u16, one: u8| (0..i32::from(all)).step_by(usize::from(one.max(1)));
        steps(thing.span.1.max(1), kind.size.1)
            .flat_map(|y| {
                steps(thing.span.0.max(1), kind.size.0)
                    .map(move |x| Point::new(thing.at.x + x, thing.at.y + y))
            })
            .collect()
    }

    fn states(&self, strip: StripId, state: &str) -> Option<Acts> {
        (strip.0 < Things::IDS)
            .then(|| self.things.states(strip, state))
            .flatten()
    }

    fn filled(&self, strip: StripId, item: Ref<content::Thing>) -> Option<StripId> {
        (strip.0 < Things::IDS)
            .then(|| self.things.filled(strip, item))
            .flatten()
    }

    fn lasts(&self, strip: StripId) -> Option<(u16, f32)> {
        (strip.0 < Things::IDS)
            .then(|| self.things.lasts(strip))
            .flatten()
    }

    fn beam(&self, lamp: &Placed, ways: u8) -> Option<StripId> {
        self.things.beam(lamp.thing, ways)
    }

    fn actor(&self, thing: &Placed, clip: Clip) -> Option<Body> {
        self.seen(thing, None, None, &[], None, &[], clip.name())
    }

    fn lift(&self, area: &Area, at: Point) -> i32 {
        self.deck(area, at)
    }

    fn chimneys(&self, area: &Area) -> Vec<(u16, Source)> {
        let all = area.buildings.iter().enumerate();
        all.filter_map(|(i, b)| {
            let (at, up) = self.baker.chimney(b)?;
            let source = Source {
                at,
                z: i32::from(b.level) * self.px,
                up,
                seed: u64::from(b.seed),
            };
            Some((i as u16, source))
        })
        .collect()
    }

    fn lamps(&self, area: &Area) -> Vec<Ember> {
        let mut out = Vec::new();
        for (i, b) in area.buildings.iter().enumerate() {
            let home = Home {
                index: i as u16,
                dusk: dusk(u64::from(b.seed)),
            };
            out.extend(self.baker.window_lights(b).into_iter().filter_map(|l| {
                let color = self.palette.rows.get(usize::from(l.ramp))?[4];
                let lamp = Lamp {
                    at: l.at,
                    z: i32::from(b.level) * self.px,
                    up: l.up,
                    reach: l.reach,
                    steady: l.reach,
                    color: [0, 1, 2].map(|i| f32::from(color[i]) / 255.0),
                    power: 0.7,
                    moves: false,
                    before: 0,
                };
                Some(Ember {
                    lamp,
                    house: Some((home, l.wakes)),
                })
            }));
        }
        out
    }

    fn dab_thing(&self, thing: &Placed) -> Option<(u16, u8)> {
        self.things.dab(thing)
    }
}
