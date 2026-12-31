//! Pictures for the book, put together without a graphics card from what the game's own bakers make: models in any
//! clip from any side, ground, houses, a corner of the world as it is, and the particles that belong to them.

use crate::drift::{Air, Around, Blaze, Ground, Moment, Source as Spring, drift};
use crate::frame::{Dot, DotShape, Fetch, Light, StripId, Veil};
use crate::guide::Parts;
use crate::looks::Looks;
use crate::scene::{Art, bodies};
use crate::settings::{Graphics, RigSnaps};
use crate::{Mover, Paces};
use art::preview::{Sky, lit};
use art::{Baker, Bitmap, Cover, Fire, Palette};
use content::mood::Origin;
use content::{Content, Model, Mood, Particle, Ref, Role, Stands, Thing};
use core_::{
    Area, AreaKind, Building, Cell, Dir8, Form, Grown, Placed, Point, Rng, Tile, Tri, World,
};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use tiles::sketch::{octagon, raise};
use web_time::Instant;

/// Pixels to a tile of single things, and of whole scenes, which are many pictures.
pub(super) const NEAR: i32 = 32;
const WIDE: i32 = 16;
/// Looks of a plan that are shown, and things of a sort.
const ROW: usize = 8;
/// Tiles of a corner of the world.
const CORNER: (i32, i32) = (12, 9);

/// RGBA, not premultiplied.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Image {
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
    /// Drawings that are still to be made.
    pub waiting: usize,
}

impl Image {
    fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            rgba: vec![0; w * h * 4],
            waiting: 0,
        }
    }

    fn spot(&mut self, x: i32, y: i32) -> Option<&mut [u8]> {
        let (x, y) = (usize::try_from(x).ok()?, usize::try_from(y).ok()?);
        if x >= self.w || y >= self.h {
            return None;
        }
        let i = (y * self.w + x) * 4;
        self.rgba.get_mut(i..i + 4)
    }

    /// Lays a color over a pixel, `glow` of it added rather than covering.
    fn lay(&mut self, x: i32, y: i32, color: [f32; 3], cover: f32, glow: f32) {
        let Some(p) = self.spot(x, y) else { return };
        let under = f32::from(p[3]) / 255.0;
        let hides = cover * (1.0 - glow);
        let all = cover + under * (1.0 - cover);
        if all <= 0.0 {
            return;
        }
        for (own, c) in p[..3].iter_mut().zip(color) {
            let v = c * cover + f32::from(*own) * under * (1.0 - hides);
            *own = (v / all).clamp(0.0, 255.0) as u8;
        }
        p[3] = (all * 255.0).round() as u8;
    }
}

/// The light that small things in the air are seen in.
pub(super) const LIGHT: Light = Light {
    sun: [1.0; 3],
    sun_power: 0.8,
    toward: [0.0, 0.0, 1.0],
    sky: [1.0; 3],
    sky_power: 0.7,
    shift: 0.0,
    lamps: 1.0,
    dusk: 2.0,
    haze: 0.0,
    soak: 1.0,
    own: 0.0,
    deep: 0.0,
    open: true,
    wet: 0.0,
    white: 0.0,
    rain: 0.0,
    shade: ([0.0; 3], 0.0),
    veil: Veil::NONE,
    kindles: 0.0,
};

/// Something to look at.
#[derive(Clone)]
pub enum Source {
    Model {
        mover: Mover,
        model: Arc<Model>,
        light: Option<content::Light>,
        tags: Vec<String>,
    },
    /// Some tiles of an area, from the north-west one, and how many.
    Ground {
        area: Arc<Area>,
        from: Point,
        tiles: (i32, i32),
        /// The tile it is shown for, which is not in the middle at the edge of an area.
        about: Point,
        px: i32,
        /// Seen in this mood at an hour, rather than in plain daylight.
        mood: Option<(Ref<Mood>, f32)>,
    },
    /// Particles by themselves, with how many of them.
    Air(Vec<(Ref<Particle>, f32)>),
}

impl Source {
    fn model(model: Model, mover: Mover) -> Self {
        Self::Model {
            mover,
            model: Arc::new(model),
            light: None,
            tags: Vec::new(),
        }
    }

    fn grown(c: life::Creature) -> Self {
        Self::Model {
            mover: Mover::acts(c.rank),
            model: Arc::new(c.model),
            light: c.light,
            tags: Vec::new(),
        }
    }

    /// The same corner in another light, with what that brings.
    #[must_use]
    pub fn under(mut self, of: Ref<Mood>, hour: f32) -> Self {
        if let Self::Ground { mood, .. } = &mut self {
            *mood = Some((of, hour));
        }
        self
    }

    /// Whether a ramp may be seen on it: for certain on a model, while grounds are not looked through.
    pub fn dyed(&self, ramp: u16) -> bool {
        match self {
            Self::Model { model, .. } => model.skins.iter().any(|s| s.ramp.index == ramp),
            Self::Ground { .. } | Self::Air(_) => true,
        }
    }

    pub fn clips(&self) -> Vec<String> {
        let Self::Model { model, .. } = self else {
            return Vec::new();
        };
        let mut all: Vec<String> = model.clips.keys().cloned().collect();
        all.sort_by_key(|c| c != "idle");
        all
    }

    pub fn views(&self) -> u8 {
        match self {
            Self::Model { model, .. } => model.views,
            _ => 1,
        }
    }

    /// The side it is first shown from. Most tell best what they are from the front. A body that is longer than
    /// it is wide would hide behind its own head there, so that is seen at an angle.
    pub fn best(&self, studio: &Studio) -> Dir8 {
        let Self::Model { model, mover, .. } = self else {
            return Dir8::S;
        };
        let baker = studio.baker(model, *mover, WIDE);
        let wide = |view| i32::from(baker.room("idle", view).w);
        if model.views == 8 && wide(Dir8::E) > wide(Dir8::S) {
            Dir8::SE
        } else {
            Dir8::S
        }
    }
}

/// What pictures are made from.
pub struct Studio {
    content: Arc<Content>,
    palette: Palette,
    grown: Vec<Grown>,
    pub(super) snap: RigSnaps,
    raster: art::Raster,
    paces: Paces,
    /// By pixels to a tile.
    looks: BTreeMap<i32, Arc<Looks>>,
}

impl Studio {
    pub fn new(content: Arc<Content>) -> Self {
        Self {
            palette: Palette::new(&content.ramps),
            content,
            grown: Vec::new(),
            snap: RigSnaps::default(),
            raster: art::Raster::default(),
            paces: Paces::default(),
            looks: BTreeMap::new(),
        }
    }

    pub fn animation(&mut self, graphics: &Graphics) -> bool {
        let next = (graphics.rig_snap(), graphics.raster(), graphics.paces());
        if next == (self.snap, self.raster, self.paces) {
            return false;
        }
        (self.snap, self.raster, self.paces) = next;
        self.looks.clear();
        true
    }

    fn baker<'m>(&self, model: &'m Model, mover: Mover, px: i32) -> Baker<'m> {
        Baker::new(model, px as u16)
            .raster(self.raster)
            .rig_snap(self.snap.at(mover))
            .paced(self.paces.at(mover).times())
    }

    pub fn enter(&mut self, grown: Vec<Grown>) {
        self.grown = grown;
        self.looks.clear();
    }

    fn looks(&mut self, px: i32) -> Arc<Looks> {
        let (content, grown) = (&self.content, &self.grown);
        self.looks
            .entry(px)
            .or_insert_with(|| {
                let mut looks = Looks::of(content.clone(), grown.clone(), px);
                looks.rig_snap(self.snap);
                looks.raster(self.raster);
                Arc::new(looks)
            })
            .clone()
    }

    /// The looks a file says something has.
    pub fn of_file(&self, folder: &str, index: u16) -> Vec<(String, Source)> {
        let c = &self.content;
        let name = |s: &str| s.to_owned();
        let one = |s: Source| vec![(String::new(), s)];
        match folder {
            "things" => self.of_thing(&c.things[Ref::new(index)]),
            "models" => {
                let r = Ref::new(index);
                let all = c.models[r].family().flat_map(joined);
                // As in Things::of, use the last owner when a model is shared.
                let mover = c
                    .things
                    .iter()
                    .filter(|(_, _, t)| t.models.iter().any(|m| m.0 == r) || t.aside == Some(r))
                    .map(|(_, _, t)| Mover::of(t))
                    .last()
                    .unwrap_or(Mover::Clutter);
                all.map(|(n, m)| (name(n), Source::model(m, mover)))
                    .collect()
            }
            "breeds" => {
                let breed = &c.breeds[Ref::new(index)];
                let around = life::Circumstances {
                    rank: breed.ranks.first().copied().unwrap_or(Role::Folk),
                    ..life::Circumstances::default()
                };
                let s = life::Species::of_breed(Ref::new(index), &around, 1, c);
                (0..3)
                    .map(|i| {
                        (
                            String::new(),
                            Source::model(s.member(i, c).model, Mover::acts(around.rank)),
                        )
                    })
                    .collect()
            }
            "plans" => {
                let all = self.of_plan(Ref::new(index)).into_iter();
                let one = |c: life::Creature| (c.name.clone(), Source::grown(c));
                all.map(one).collect()
            }
            "materials" => one(self.patch(index)),
            "shells" => (0..5).map(|i| (String::new(), house(index, i))).collect(),
            "particles" => one(Source::Air(vec![(Ref::new(index), 1.0)])),
            "moods" => {
                let brings = &c.moods[Ref::new(index)].brings;
                if brings.is_empty() {
                    Vec::new()
                } else {
                    one(Source::Air(brings.clone()))
                }
            }
            _ => Vec::new(),
        }
    }

    /// Things made or grown by a file, or that can show it: those first that are `here`, in this world.
    pub fn things_of(
        &self,
        folder: &str,
        index: u16,
        here: &dyn Fn(Ref<Thing>) -> bool,
    ) -> Vec<(Ref<Thing>, String, Source)> {
        let c = &self.content;
        let own = |is: &dyn Fn(&str, &Thing) -> bool| -> Vec<Ref<Thing>> {
            let all = c.things.iter().filter(|(_, name, t)| is(name, t));
            let mut all: Vec<_> = all.map(|t| t.0).collect();
            all.sort_by_key(|r| !here(*r));
            all
        };
        let mut sign = None;
        let (all, many) = match folder {
            "crafts" => {
                let craft = |t: &Thing| t.item.as_ref()?.make.as_ref()?.craft;
                (own(&|_, t| craft(t) == Some(Ref::new(index))), ROW)
            }
            "natures" => {
                let all = own(&|_, t| t.nature == Some(Ref::new(index)));
                let (worn, plain): (Vec<_>, Vec<_>) =
                    (all.into_iter()).partition(|r| !c.things[*r].guises.is_empty());
                // Some room is left for what they look like in other states.
                let mut all: Vec<_> = plain.into_iter().take(ROW - 2).chain(worn).collect();
                all.sort_by_key(|r| !here(*r));
                (all, ROW * 3)
            }
            "guises" => {
                let guise = Ref::new(index);
                let mut all = own(&|_, t| t.guises.contains(&guise));
                // What has only this, or this above all, shows it best.
                all.sort_by_key(|r| (!here(*r), c.things[*r].guises.last() != Some(&guise)));
                (all, ROW * 2)
            }
            "arms" => {
                let arm = &c.arms[Ref::new(index)];
                let sort = |name: &str, t: &Thing| {
                    let sort = t.item.as_ref().and_then(|_| c.arm_of(name, t));
                    sort.is_some_and(|a| std::ptr::eq(a, arm))
                };
                (own(&sort), ROW)
            }
            // On whatever can show any of them.
            "signs" => {
                sign = Some(&c.signs[Ref::new(index)]);
                let shows = |t: &Thing| Some(c.models[t.models.first()?.0].signs.is_some());
                (own(&|_, t| shows(t) == Some(true)), ROW)
            }
            _ => return Vec::new(),
        };
        let look = |r: Ref<Thing>| {
            let t = &c.things[r];
            let (name, source) = match sign {
                Some(sign) => {
                    let model = c.models[t.models.first()?.0].telling(&[sign]);
                    let source = Source::Model {
                        mover: Mover::of(t),
                        model: Arc::new(model),
                        light: t.light.or(t.lit),
                        tags: Vec::new(),
                    };
                    (t.name.clone(), source)
                }
                None => self.first_of(t)?,
            };
            Some((r, name, source))
        };
        all.into_iter().filter_map(look).take(many).collect()
    }

    /// Creatures as unlike each other as their plan has them: of all ranks, from all sorts of countries.
    fn of_plan(&self, plan: Ref<content::creature::Plan>) -> Vec<life::Creature> {
        const RANKS: [Role; 5] = [
            Role::Enemy,
            Role::Critter,
            Role::Miniboss,
            Role::Enemy,
            Role::Boss,
        ];
        const FROM: [&[&str]; 8] = life::COUNTRIES;
        let c = &self.content;
        let fits = |ranks: &[Role]| -> Vec<life::Creature> {
            let all = (0..ranks.len() * FROM.len()).map(|i| life::Circumstances {
                tags: FROM[i % FROM.len()].iter().map(|t| (*t).into()).collect(),
                rank: ranks[i % ranks.len()],
                ..life::Circumstances::default()
            });
            all.enumerate()
                .filter(|(_, a)| a.words().weigh(&c.plans[plan].fit) > 0.0)
                .take(ROW)
                .map(|(i, a)| life::grow(plan, &a, i as u64 + 1, c))
                .collect()
        };
        let all = fits(&RANKS);
        if all.is_empty() {
            fits(&[Role::Folk])
        } else {
            all
        }
    }

    /// The first look of a thing, by the thing's name. Of a family it is one that is grown.
    fn first_of(&self, t: &Thing) -> Option<(String, Source)> {
        let all = self.of_thing(t);
        let n = usize::from(t.nature.is_some() && all.len() > 1);
        Some((t.name.clone(), all.into_iter().nth(n)?.1))
    }

    fn of_thing(&self, t: &Thing) -> Vec<(String, Source)> {
        let models = t
            .models
            .iter()
            .map(|m| m.0)
            .chain(t.beam.filter(|_| t.models.is_empty()));
        let several = t.models.len() > 1;
        let mut out = Vec::new();
        for r in models {
            // All its file makes, in all ways it stands.
            for (how, m) in self.content.models[r].family().flat_map(joined) {
                let source = Source::Model {
                    mover: Mover::of(t),
                    model: Arc::new(m),
                    light: t.light.or(t.lit),
                    tags: t.tags.iter().map(|t| t.0.clone()).collect(),
                };
                let name = if how.is_empty() && several {
                    super::words::plain(self.content.models.name(r))
                } else {
                    how.to_owned()
                };
                out.push((name, source));
            }
        }
        out
    }

    /// Creatures of one kind, then the forms the first of them takes.
    pub fn of_grown(&self, members: &[usize], world: &World) -> Vec<(String, Source)> {
        let grown = members.iter().filter_map(|i| world.grown.get(*i));
        let all: Vec<life::Creature> = grown
            .filter_map(|g| life::creature(g, &self.content))
            .collect();
        let source = |model: Model, light, role| Source::Model {
            mover: Mover::acts(role),
            model: Arc::new(model),
            light,
            tags: Vec::new(),
        };
        let mut forms = Vec::new();
        if let Some(first) = all.first() {
            for name in first.model.forms.keys() {
                let formed = first.model.formed(name);
                let title = super::words::plain(&name.replace('.', " "));
                forms.extend(formed.map(|m| (title, source(m, first.light, first.rank))));
            }
        }
        let own = all
            .into_iter()
            .map(|c| (String::new(), source(c.model, c.light, c.rank)));
        own.chain(forms).collect()
    }

    /// Somebody as they stand in the world, with what they wear.
    pub fn of_placed(&mut self, who: &Placed, world: &World) -> Option<(String, Source)> {
        if let Some(i) = self.content.grown_of(who.thing) {
            return self.of_grown(&[i], world).into_iter().next();
        }
        let content = self.content.clone();
        let (_, _, t) = content.things.iter().nth(usize::from(who.thing))?;
        let weights = t.models.iter().map(|m| f64::from(m.1));
        let pick = Rng::new(who.seed).fork("look").weighted(weights)?;
        let r = t.models[pick].0;
        let mut model = content.models[r].clone();
        if t.actor.as_ref().is_some_and(|a| a.role == Role::Folk) {
            for (bone, other) in self.looks(NEAR).clothes_of(r, who.seed) {
                model = model.wearing(&bone, &content.models[other]);
            }
        }
        Some((String::new(), Source::model(model, Mover::of(t))))
    }

    /// The ground of a material, with a cliff where it has one.
    fn patch(&self, index: u16) -> Source {
        let m = &self.content.materials[Ref::new(index)];
        let mut area = Area::new("", AreaKind::Surface, 16, 14);
        let form = if m.liquid.is_some() {
            Form::Liquid { depth: 1 }
        } else {
            Form::Floor
        };
        let own = Cell {
            form,
            level: 0,
            material: index,
        };
        area.tiles.fill(Tile::all(own));
        let raised = m.wall.is_some() && m.liquid.is_none();
        if raised {
            raise(&mut area, &octagon(4, 1, 10, 8, 1), 0, index, index);
        }
        if m.liquid.is_some() {
            for (i, t) in area.tiles.iter_mut().enumerate() {
                if i as i32 % 16 > 8 {
                    t.cells
                        .iter_mut()
                        .for_each(|c| c.form = Form::Liquid { depth: 3 });
                }
            }
        }
        let from = Point::new(if raised { 2 } else { 5 }, 4);
        Source::Ground {
            area: Arc::new(area),
            from,
            tiles: (7, 6),
            about: Point::new(from.x + 3, from.y + 3),
            px: NEAR,
            mood: None,
        }
    }

    /// A corner of the world as it is.
    pub fn of_spot(&self, world: &World, (a, at): (u32, Point)) -> Option<Source> {
        /// Tiles around it that may reach into it: walls, trees, houses.
        const EDGE: i32 = 6;
        let area = world.areas.get(a as usize)?;
        let (w, h) = (CORNER.0.min(area.w), CORNER.1.min(area.h));
        // Inside the map, where the map is large enough.
        let from = Point::new(
            (at.x - w / 2).clamp(0, area.w - w),
            (at.y - h / 2).clamp(0, area.h - h),
        );
        let corner = Point::new(from.x - EDGE, from.y - EDGE);
        let mut out = Area::new("", area.kind, w + 2 * EDGE, h + 2 * EDGE);
        out.dim = area.dim;
        out.flow = vec![None; out.tiles.len()];
        for y in 0..out.h {
            for x in 0..out.w {
                let p = Point::new(corner.x + x, corner.y + y);
                let i = (y * out.w + x) as usize;
                if let Some(t) = area.tile(p) {
                    out.tiles[i] = *t;
                }
                out.flow[i] = area.flow_at(p);
            }
        }
        let near = |p: Point, more: i32| {
            let (x, y) = (p.x - corner.x, p.y - corner.y);
            x >= -more && y >= -more && x < out.w + more && y < out.h + more
        };
        let shift = |p: Point| Point::new(p.x - corner.x, p.y - corner.y);
        let things = area
            .things
            .iter()
            .filter(|t| near(t.at, 0) || near(t.at, 24) && t.span != (1, 1));
        let things: Vec<Placed> = things
            .map(|t| Placed {
                at: shift(t.at),
                ..t.clone()
            })
            .collect();
        let buildings: Vec<Building> = area
            .buildings
            .iter()
            .filter(|b| near(b.at, 24))
            .map(|b| Building {
                at: shift(b.at),
                ..b.clone()
            })
            .collect();
        out.things = things;
        out.buildings = buildings;
        Some(Source::Ground {
            area: Arc::new(out),
            from: Point::new(EDGE, EDGE),
            tiles: (w, h),
            about: shift(at),
            px: WIDE,
            mood: None,
        })
    }
}

/// A model by itself, and, if it reaches out to its like, in a row and at a corner.
fn joined(m: &Model) -> Vec<(&'static str, Model)> {
    if !m.joins() {
        return vec![("", m.clone())];
    }
    vec![
        ("in a row", m.joined(&[Dir8::E, Dir8::W])),
        ("alone", m.joined(&[])),
        ("corner", m.joined(&[Dir8::E, Dir8::S])),
        ("crossing", m.joined(&[Dir8::N, Dir8::E, Dir8::S, Dir8::W])),
    ]
}

/// A house built this way, each number another.
fn house(shell: u16, n: u32) -> Source {
    let (w, h) = [(5, 3), (4, 4), (7, 4), (6, 3), (4, 3)][n as usize % 5];
    let mut area = Area::new("", AreaKind::Surface, i32::from(w) + 4, i32::from(h) + 10);
    let at = Point::new(2, 8);
    area.buildings.push(Building {
        shell,
        at,
        w,
        h,
        cells: vec![0b1111; usize::from(w) * usize::from(h)],
        floors: 1 + (n % 2) as u8,
        doors: vec![(w / 2, h - 1)],
        level: 0,
        family: n * 7 + 1,
        seed: n * 13 + 1,
        ruin: 0,
        stands: Vec::new(),
    });
    Source::Ground {
        tiles: (area.w, area.h),
        area: Arc::new(area),
        from: Point::new(0, 0),
        about: at,
        px: WIDE,
        mood: None,
    }
}

/// How a mood lights a corner of the world at an hour: as on the map, in the few steps that drawings know here.
fn sky(content: &Content, mood: Ref<Mood>, hour: f32) -> Sky {
    use content::mood::Over;
    let over = content.moods[mood].over;
    let (over, laid) = match over {
        Over::Event => (Over::Sky, vec![(mood, 1.0)]),
        Over::Within => (Over::Under, vec![(mood, 1.0)]),
        over => (over, Vec::new()),
    };
    let l = crate::mood::light(&content.moods, over, hour, &laid);
    let up = l.toward[2].max(0.0);
    // The color goes into the tint, how far sun and shade are apart into the two powers.
    let tint = |k: usize| l.sun[k] * l.sun_power * up + l.sky[k] * l.sky_power;
    let sun = 1.3 * l.sun_power / (l.sun_power + l.sky_power).max(0.01);
    let (color, much) = l.shade;
    Sky {
        toward: l.toward,
        sun,
        fill: 1.0 - sun * up,
        tint: std::array::from_fn(|k| tint(k).clamp(0.08, 1.12)),
        shade: std::array::from_fn(|k| Sky::DAY.shade[k] * (1.0 - much) + color[k] * much),
    }
}

/// A drawing, already lit, as nothing here changes its light.
struct Drawn {
    w: i32,
    h: i32,
    pivot: Point,
    rgba: Vec<[u8; 4]>,
    /// Where it throws its shadow, from the pivot.
    shadow: Vec<(i16, i16)>,
}

impl Drawn {
    fn of(b: &Bitmap, palette: &Palette, sky: &Sky, stands: bool) -> Self {
        let mut shadow = Vec::new();
        let rgba = b
            .texels
            .iter()
            .enumerate()
            .map(|(i, t)| {
                if t.cover == Cover::None {
                    return [0; 4];
                }
                if stands && t.glow < 128 {
                    let (x, y) = (i as i32 % i32::from(b.w), i as i32 / i32::from(b.w));
                    let high = f32::from(t.height);
                    let x = x - b.pivot.x + (high * 0.45) as i32;
                    let y = y - b.pivot.y + (high * 0.72) as i32;
                    shadow.push((x as i16, y as i16));
                }
                let [r, g, b] = lit(t, [0.0; 3], palette, sky, &[]).map(|v| (v * 255.0) as u8);
                [r, g, b, 255]
            })
            .collect();
        shadow.sort_unstable();
        shadow.dedup();
        Self {
            w: i32::from(b.w),
            h: i32::from(b.h),
            pivot: b.pivot,
            rgba,
            shadow,
        }
    }
}

/// The drawings of one motion, as far as they are made.
struct Reel {
    seconds: f32,
    /// Stays a while at its end before it plays again.
    once: bool,
    frames: Vec<Option<Drawn>>,
}

impl Reel {
    fn at(&self, seconds: f64) -> usize {
        /// How long an end is looked at.
        const REST: f64 = 0.7;
        let n = self.frames.len().max(1);
        let long = f64::from(self.seconds.max(0.01));
        if self.once {
            let t = seconds.rem_euclid(long + REST);
            return ((t / long * n as f64) as usize).min(n - 1);
        }
        (seconds.rem_euclid(long) / long * n as f64) as usize % n
    }

    fn drawn(&self, seconds: f64) -> Option<&Drawn> {
        let i = self.at(seconds);
        // Until all are there, the last one before it.
        self.frames[..=i.min(self.frames.len().checked_sub(1)?)]
            .iter()
            .rev()
            .find_map(Option::as_ref)
    }
}

/// One picture on the stage.
struct Laid {
    strip: StripId,
    at: Point,
    ahead: f32,
    /// Throws a shadow and stands among the others.
    stands: bool,
    seed: u64,
    light: Option<content::Light>,
    tags: Vec<String>,
}

/// A stage with something on it.
pub struct Show {
    source: Source,
    sky: Sky,
    clip: String,
    view: Dir8,
    px: i32,
    corner: Point,
    size: (i32, i32),
    laid: Vec<Laid>,
    reels: HashMap<StripId, Option<Reel>>,
    wanted: Vec<StripId>,
    fires: HashMap<StripId, Vec<Vec<Fire>>>,
}

/// The only drawing of a model by itself.
const OWN: StripId = StripId(0);

impl Show {
    pub fn new(source: Source, clip: &str, view: usize, studio: &mut Studio) -> Self {
        let view = Dir8::ALL[view % 8];
        let sky = match &source {
            Source::Ground {
                mood: Some((mood, hour)),
                ..
            } => sky(&studio.content, *mood, *hour),
            _ => Sky::DAY,
        };
        let mut show = Self {
            sky,
            clip: clip.to_owned(),
            view,
            px: NEAR,
            corner: Point::new(0, 0),
            size: (1, 1),
            laid: Vec::new(),
            reels: HashMap::new(),
            wanted: Vec::new(),
            fires: HashMap::new(),
            source,
        };
        show.arrange(studio);
        show
    }

    fn arrange(&mut self, studio: &mut Studio) {
        match &self.source {
            Source::Model {
                model,
                light,
                tags,
                mover,
            } => {
                let baker = studio.baker(model, *mover, self.px);
                let room = baker.room(&self.clip, self.view);
                let fires = baker.fires(&self.clip, self.view);
                let mut from = Point::new(-room.pivot.x, -room.pivot.y);
                let mut to = Point::new(from.x + i32::from(room.w), from.y + i32::from(room.h));
                for f in fires.iter().flatten() {
                    // Flames and smoke rise well above their foot.
                    let (half, high) = (
                        f.half as i32 * 2 + 6,
                        if f.beam {
                            f.high as i32
                        } else {
                            f.half as i32 * 5 + 12
                        },
                    );
                    from = Point::new(from.x.min(f.foot.x - half), from.y.min(f.foot.y - high));
                    to = Point::new(to.x.max(f.foot.x + half), to.y.max(f.foot.y + 4));
                }
                self.corner = Point::new(from.x - 2, from.y - 2);
                self.size = (to.x - from.x + 4, to.y - from.y + 4);
                self.fires.insert(OWN, fires);
                self.laid.push(Laid {
                    strip: OWN,
                    at: Point::new(0, 0),
                    ahead: 0.0,
                    stands: false,
                    seed: 1,
                    light: *light,
                    tags: tags.clone(),
                });
            }
            Source::Ground {
                area,
                from,
                tiles,
                px,
                about: _,
                mood: _,
            } => {
                let looks = studio.looks(*px);
                self.px = *px;
                self.corner = Point::new(from.x * px, from.y * px);
                self.size = (tiles.0 * px, tiles.1 * px);
                let mut order: Vec<((u8, i32, i32), Laid)> = Vec::new();
                let chunks = |v: i32| (v - 1) / tiles::CHUNK;
                for y in 0..=chunks(area.h) {
                    for x in 0..=chunks(area.w) {
                        let mut pieces = looks.pieces(area, Point::new(x, y));
                        looks.pace(&mut pieces, &studio.paces);
                        for (i, p) in pieces.into_iter().enumerate() {
                            let key = match p.stands {
                                Some(by) => (8, p.at.y + i32::from(by), 0),
                                None => (p.layer, 0, i as i32),
                            };
                            let laid = Laid {
                                strip: p.strip,
                                at: p.at,
                                ahead: p.ahead,
                                stands: false,
                                seed: 0,
                                light: None,
                                tags: Vec::new(),
                            };
                            order.push((key, laid));
                        }
                    }
                }
                for (i, t, body) in bodies(area, &*looks, &Parts::new(), &HashMap::new()) {
                    let lies = body.pose == crate::frame::Pose::Lies;
                    let at = Point::new(t.at.x * px + body.at.x, t.at.y * px + body.at.y);
                    let known = studio.content.things.iter().nth(usize::from(t.thing));
                    let wall = known.is_some_and(|k| k.2.stands == Stands::Wall);
                    let mover = Mover::find(&studio.content, &studio.grown, t.thing);
                    let strip = body.strip.paced(studio.paces.at(mover));
                    if let Some(f) = looks.fires(strip) {
                        self.fires.insert(strip, f.frames.clone());
                    }
                    let key = (
                        if lies { 7 } else { 8 },
                        at.y + i32::from(body.sort),
                        i as i32,
                    );
                    let laid = Laid {
                        strip,
                        at: Point::new(at.x, at.y - body.up),
                        ahead: Rng::new(t.seed).fork("clock").range(0.0, 16.0) as f32,
                        stands: !lies && !wall,
                        seed: t.seed,
                        light: body.light,
                        tags: known.map_or_else(Vec::new, |k| {
                            k.2.tags.iter().map(|t| t.0.clone()).collect()
                        }),
                    };
                    order.push((key, laid));
                }
                order.sort_by_key(|o| o.0);
                self.laid = order.into_iter().map(|o| o.1).collect();
            }
            Source::Air(_) => {
                self.corner = Point::new(-2 * self.px, -3 * self.px);
                self.size = (4 * self.px, 4 * self.px);
            }
        }
        // What lies furthest down is wanted first, and only what reaches into the picture.
        let (from, to) = (
            self.corner,
            Point::new(self.corner.x + self.size.0, self.corner.y + self.size.1),
        );
        let far = 6 * self.px;
        for l in self.laid.iter().rev() {
            let near = l.at.x > from.x - far
                && l.at.x < to.x + far
                && l.at.y > from.y - far
                && l.at.y < to.y + 2 * far;
            if near && !self.wanted.contains(&l.strip) {
                self.wanted.push(l.strip);
            }
        }
    }

    pub const fn source(&self) -> &Source {
        &self.source
    }

    pub fn clip(&self) -> &str {
        &self.clip
    }

    pub const fn size(&self) -> (i32, i32) {
        self.size
    }

    /// Makes the next drawing. Whether there is more to do.
    fn make(&mut self, studio: &mut Studio) -> bool {
        let Some(id) = self.wanted.last().copied() else {
            return false;
        };
        let palette = &studio.palette;
        match &self.source {
            Source::Model { model, mover, .. } => {
                let Some(clip) = model.clips.get(&self.clip) else {
                    self.wanted.pop();
                    return false;
                };
                let reel = self.reels.entry(id).or_insert_with(|| {
                    Some(Reel {
                        seconds: clip.seconds,
                        once: clip.once,
                        frames: (0..art::drawings(clip, studio.paces.at(*mover).times()))
                            .map(|_| None)
                            .collect(),
                    })
                });
                let reel = reel.as_mut();
                let next =
                    reel.and_then(|r| r.frames.iter_mut().enumerate().find(|f| f.1.is_none()));
                let Some((i, slot)) = next else {
                    self.wanted.pop();
                    return false;
                };
                let b = studio
                    .baker(model, *mover, self.px)
                    .bake(&self.clip, i as u16, self.view);
                *slot = Some(Drawn::of(&b, palette, &Sky::DAY, false));
            }
            Source::Ground { .. } => {
                self.wanted.pop();
                let stands = self.laid.iter().any(|l| l.strip == id && l.stands);
                let looks = studio.looks(self.px);
                let reel = match looks.strip(id) {
                    Fetch::Ready(s) => Some(Reel {
                        seconds: if s.rate > 0.0 {
                            s.frames.len() as f32 / s.rate
                        } else {
                            1.0
                        },
                        once: false,
                        frames: s
                            .frames
                            .iter()
                            .map(|b| Some(Drawn::of(b, &studio.palette, &self.sky, stands)))
                            .collect(),
                    }),
                    _ => None,
                };
                self.reels.insert(id, reel);
            }
            Source::Air(_) => {
                self.wanted.clear();
            }
        }
        true
    }

    pub fn frame(&mut self, seconds: f64, patience: f64, studio: &mut Studio) -> Image {
        let started = Instant::now();
        while self.make(studio) && started.elapsed().as_secs_f64() * 1e3 < patience {}
        let mut out = Image::new(self.size.0 as usize, self.size.1 as usize);
        out.waiting = self.wanted.len();
        for l in &self.laid {
            let now = seconds + f64::from(l.ahead);
            let Some(d) = self
                .reels
                .get(&l.strip)
                .and_then(Option::as_ref)
                .and_then(|r| r.drawn(now))
            else {
                continue;
            };
            let at = Point::new(l.at.x - self.corner.x, l.at.y - self.corner.y);
            for (x, y) in &d.shadow {
                if let Some(p) = out.spot(at.x + i32::from(*x), at.y + i32::from(*y)) {
                    for (v, by) in p[..3].iter_mut().zip([0.62, 0.56, 0.80]) {
                        *v = (f32::from(*v) * by) as u8;
                    }
                }
            }
            for y in 0..d.h {
                for x in 0..d.w {
                    let c = d.rgba[(y * d.w + x) as usize];
                    if c[3] != 0
                        && let Some(p) = out.spot(at.x - d.pivot.x + x, at.y - d.pivot.y + y)
                    {
                        p.copy_from_slice(&c);
                    }
                }
            }
        }
        self.sprinkle(seconds, studio, &mut out);
        out
    }

    /// Everything small in the air.
    fn sprinkle(&self, seconds: f64, studio: &Studio, out: &mut Image) {
        let content = &studio.content;
        let mut air = Air::default();
        let to = Point::new(self.corner.x + self.size.0, self.corner.y + self.size.1);
        let mut run =
            |around: &Near, hour: f32, brought: &[(Ref<Particle>, f32)], fires: &[Blaze], only| {
                let now = Moment {
                    seconds,
                    hour,
                    light: &LIGHT,
                    brought,
                    spells: &[],
                    fires,
                    share: 1.0,
                    only,
                };
                drift(&content.particles, around, &now, self.corner, to, &mut air);
            };
        let mut around = Near {
            show: self,
            alone: false,
            open: true,
        };
        if let Source::Air(all) = &self.source {
            for (r, many) in all {
                let kind = &content.particles[*r];
                around.alone = true;
                around.open = kind.place != content::mood::Place::Under;
                // In the middle of the hours it is about.
                let hour = kind
                    .hours
                    .map_or(12.0, |(a, b)| (a + (b - a).rem_euclid(24.0) * 0.5) % 24.0);
                let fires: Vec<Blaze> = match &kind.from {
                    Origin::Mark(word) => vec![mark(&word.0, studio)],
                    _ => Vec::new(),
                };
                run(&around, hour, &[(*r, *many)], &fires, Some(*r));
            }
        } else {
            let (mut hour, mut brought) = (12.0, &[][..]);
            if let Source::Ground { area, mood, .. } = &self.source {
                around.open = area.dim.is_none();
                if let Some((mood, at)) = mood {
                    (hour, brought) = (*at, &content.moods[*mood].brings[..]);
                }
            }
            let fires = self.blazes(seconds, studio);
            run(&around, hour, brought, &fires, None);
        }
        for d in &air.dots {
            self.dot(d, seconds, out);
        }
    }

    fn blazes(&self, seconds: f64, studio: &Studio) -> Vec<Blaze> {
        let mut out = Vec::new();
        for l in &self.laid {
            let (Some(fires), Some(Some(reel))) =
                (self.fires.get(&l.strip), self.reels.get(&l.strip))
            else {
                continue;
            };
            let Some(now) = fires.get(reel.at(seconds + f64::from(l.ahead))) else {
                continue;
            };
            for (n, f) in now.iter().enumerate() {
                let Some(colors) = studio.palette.rows.get(usize::from(f.ramp.index)) else {
                    continue;
                };
                out.push(Blaze {
                    from: Spring {
                        at: Point::new(l.at.x + f.foot.x, l.at.y),
                        z: 0,
                        up: -f.foot.y,
                        seed: l.seed.wrapping_add(n as u64),
                    },
                    sheds: f.sheds.as_ref().map(|s| s.0.as_str().into()),
                    half: f.half,
                    beam: f.beam.then_some(f.high),
                    colors: *colors,
                });
            }
        }
        out
    }

    /// Draws one as `dots.wgsl` does.
    fn dot(&self, d: &Dot, seconds: f64, out: &mut Image) {
        let (w, h) = match d.shape {
            DotShape::Row(n) => (i32::from(n), 1),
            DotShape::Post(n) => (1, i32::from(n)),
            DotShape::Fleck(n) => (i32::from(n), i32::from(n)),
            DotShape::Puff(n, _) => (i32::from(n), i32::from(n)),
            DotShape::Spark => (3, 3),
            DotShape::Beam(half, high) => (i32::from(half) * 2 + 1, i32::from(high)),
            DotShape::Streak(east, south) | DotShape::Flake(east, south) => [east, south]
                .map(|v| i32::from(v.unsigned_abs().max(1)))
                .into(),
        };
        let low = if matches!(d.shape, DotShape::Beam(..)) {
            h
        } else {
            h / 2
        };
        let at = Point::new(
            d.at.x - w / 2 - self.corner.x,
            d.at.y - low - d.up - self.corner.y,
        );
        let color = d.color.map(f32::from);
        for y in 0..h {
            for x in 0..w {
                let (mut cover, mut shade) = (d.cover, 1.0);
                match d.shape {
                    DotShape::Row(_) | DotShape::Post(_) => {}
                    DotShape::Spark => match (x - 1).abs() + (y - 1).abs() {
                        0 => {}
                        1 => cover *= 0.35,
                        _ => continue,
                    },
                    DotShape::Fleck(side) => {
                        let own = speck(
                            (at.x + x) * 31 + (at.y + y) * 7919 + (seconds * 12.0) as i32 * 131,
                        );
                        if side >= 3 && x != 1 && y != 1 || side == 2 && x + y != 1 && own < 0.5 {
                            continue;
                        }
                        shade = 0.7 + 0.3 * (own * 3.0).floor() * 0.5;
                    }
                    DotShape::Puff(side, own) => {
                        (cover, shade) = puff((x, y), i32::from(side), i32::from(own), d.cover);
                    }
                    DotShape::Streak(east, south) | DotShape::Flake(east, south) => {
                        let Some(i) = DotShape::line(east, south).position(|p| p == (x, y)) else {
                            continue;
                        };
                        if matches!(d.shape, DotShape::Streak(..)) {
                            cover *= ((i + 1) as f32 / w.max(h) as f32 * 4.0).ceil() / 4.0;
                        } else if i % 2 == 1 {
                            shade = 0.78;
                        }
                    }
                    DotShape::Beam(..) => {
                        let up = 1.0 - (y as f32 + 0.5) / h as f32;
                        let side = (x - w / 2).abs() as f32 / (w as f32 * 0.5 * (1.0 - 0.45 * up));
                        if side >= 1.0 {
                            continue;
                        }
                        let own = speck(x / 2);
                        let climbs = (up * (1.2 + own) - seconds as f32 * (0.25 + 0.35 * own)
                            + own * 7.0)
                            .rem_euclid(1.0);
                        let streak = 0.62
                            + 0.38 * smooth(0.0, 0.25, climbs) * (1.0 - smooth(0.45, 1.0, climbs));
                        let ends = (1.0 - up) * (1.0 - up * (0.4 + 0.6 * own));
                        let core = (1.0 - side * side) * (1.0 - 0.5 * side);
                        let foot = smooth(0.0, 0.16, up + 0.05 * (own - 0.5) - 0.05 * side * side);
                        let loose = speck(x * 31 + (y + (seconds * 9.0) as i32) * 7919);
                        cover *= (core * ends * foot * streak * 9.0 + loose).floor() / 9.0;
                    }
                }
                if cover > 0.0 {
                    out.lay(at.x + x, at.y + y, color.map(|c| c * shade), cover, d.glow);
                }
            }
        }
    }
}

/// What there is of a pixel of a puff, and its shade, as in the shader.
fn puff((x, y): (i32, i32), side: i32, own: i32, much: f32) -> (f32, f32) {
    let at = |v: i32| (v as f32 + 0.5) / side as f32 * 2.0 - 1.0;
    let (mut deep, mut lit) = (0.0, 0.0);
    for i in 0..6 {
        let (sin, cos) = libm::sincosf((i as f32 + 0.7 * speck(own * 13 + i)) * 1.2566);
        let (far, r) = if i == 5 {
            (0.0, 0.52)
        } else {
            (
                0.42 + 0.14 * speck(own * 29 + i),
                0.32 + 0.16 * speck(own * 53 + i),
            )
        };
        let (dx, dy) = ((at(x) - cos * far) / r, (at(y) - sin * far) / r);
        let h = 1.0 - dx * dx - dy * dy;
        if h > 0.0 && h * r > deep {
            deep = h * r;
            lit = -0.4 * dx - 0.7 * dy + 0.59 * h.sqrt();
        }
    }
    let grain = speck((x - side / 2) * 31 + (y - side / 2) * 7919 + own * 131);
    if deep <= (1.0 - much) * 0.3 * (0.35 + 0.65 * grain) {
        return (0.0, 0.0);
    }
    let step = ((lit + 0.1 * grain) * 4.0).floor().clamp(0.0, 3.0);
    (0.2 + 0.5 * much, 0.68 + 0.14 * step)
}

fn smooth(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The same scatter as the shader's.
const fn speck(v: i32) -> f32 {
    let mut h = (v as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add(668_265_263);
    h = (h ^ h >> 13).wrapping_mul(1_274_126_177);
    ((h ^ h >> 16) & 255) as f32 / 255.0
}

/// A mark that gives off what it does somewhere in the content, in the colors it has there.
fn mark(word: &str, studio: &Studio) -> Blaze {
    let skins = studio.content.models.iter().flat_map(|m| &m.2.skins);
    let skin = skins
        .into_iter()
        .find(|s| s.sheds.as_ref().is_some_and(|w| w.0 == word));
    let ramp = skin.map_or(0, |s| usize::from(s.ramp.index));
    Blaze {
        from: Spring {
            at: Point::new(0, 0),
            z: 0,
            up: 0,
            seed: 1,
        },
        sheds: Some(word.into()),
        half: 9.0,
        beam: None,
        colors: studio.palette.rows[ramp],
    }
}

/// What particles find around them on a stage.
struct Near<'a> {
    show: &'a Show,
    /// There is nothing here but what they come from.
    alone: bool,
    open: bool,
}

impl Around for Near<'_> {
    fn px(&self) -> i32 {
        self.show.px
    }

    fn ground(&self, at: Point) -> Option<Ground> {
        if self.alone {
            return Some(Ground { z: 0, liquid: true });
        }
        let Source::Ground { area, .. } = &self.show.source else {
            return None;
        };
        let px = self.show.px;
        let f = |v: i32| (v.rem_euclid(px) as f32 + 0.5) / px as f32;
        let tile = Point::new(at.x.div_euclid(px), at.y.div_euclid(px));
        let cell = area.cell(tile, Tri::at(f(at.x), f(at.y)))?;
        (cell.form != Form::Void).then_some(Ground {
            z: 0,
            liquid: matches!(cell.form, Form::Liquid { .. }),
        })
    }

    fn sources(&self, of: &Origin, _: Point, _: Point, out: &mut Vec<Spring>) {
        if self.alone {
            out.push(Spring {
                at: Point::new(0, 0),
                z: 0,
                up: 0,
                seed: 1,
            });
            return;
        }
        for l in &self.show.laid {
            let spring = |up| Spring {
                at: l.at,
                z: 0,
                up,
                seed: l.seed,
            };
            match of {
                Origin::Things(tag) if l.tags.contains(&tag.0) => out.push(spring(0)),
                Origin::Flames(least) => {
                    let burns = self
                        .show
                        .fires
                        .get(&l.strip)
                        .into_iter()
                        .flatten()
                        .flatten();
                    let burns = burns
                        .into_iter()
                        .any(|f| f.sheds.as_ref().is_some_and(|s| s.0 == "fire"));
                    if let Some(light) = l.light.filter(|l| burns && l.flicker >= *least) {
                        out.push(spring(((light.height - 0.5) * self.show.px as f32) as i32));
                    }
                }
                _ => {}
            }
        }
    }

    fn open_sky(&self) -> bool {
        self.open
    }
}

/// One small picture: a single drawing of a thing, or a few tiles. In the midst of a clip, if one is given.
pub fn thumb(source: Source, clip: &str, studio: &mut Studio) -> Image {
    if let Source::Model { model, mover, .. } = &source
        && let Some(c) = model.clips.get(clip).filter(|_| clip != "idle")
    {
        let frames = art::drawings(c, studio.paces.at(*mover).times());
        let b = studio
            .baker(model, *mover, WIDE)
            .bake(clip, frames * 2 / 5, source.best(studio));
        return portrait(&b, &studio.palette);
    }
    let clip = source.clips().into_iter().next().unwrap_or_default();
    let source = match source {
        Source::Ground {
            area,
            from,
            tiles,
            about,
            px,
            mood,
        } if tiles == CORNER || px == NEAR => Source::Ground {
            from: Point::new(
                (about.x - 2).clamp(from.x, from.x + tiles.0 - 3),
                (about.y - 2).clamp(from.y, from.y + tiles.1 - 3),
            ),
            about,
            area,
            tiles: (3, 3),
            px: WIDE,
            mood,
        },
        s => s,
    };
    let still = matches!(source, Source::Model { .. });
    let view = source.best(studio) as usize;
    let mut show = Show::new(source, &clip, view, studio);
    if still {
        // Half as many pixels say enough at this size.
        show.px = WIDE;
        show.laid.clear();
        show.wanted.clear();
        show.arrange(studio);
        show.make(studio);
        show.wanted.clear();
        return cut(show.frame(0.0, 0.0, studio));
    }
    cut(show.frame(3.0, f64::MAX, studio))
}

/// A drawing as it is in full daylight, for a list.
pub fn portrait(b: &Bitmap, palette: &Palette) -> Image {
    let d = Drawn::of(b, palette, &Sky::DAY, false);
    cut(Image {
        w: usize::from(b.w),
        h: usize::from(b.h),
        rgba: d.rgba.into_flattened(),
        waiting: 0,
    })
}

/// Without its empty edges.
fn cut(image: Image) -> Image {
    let seen = |x: usize, y: usize| image.rgba[(y * image.w + x) * 4 + 3] > 0;
    let rows: Vec<usize> = (0..image.h)
        .filter(|y| (0..image.w).any(|x| seen(x, *y)))
        .collect();
    let columns: Vec<usize> = (0..image.w)
        .filter(|x| (0..image.h).any(|y| seen(*x, y)))
        .collect();
    let (Some(top), Some(low), Some(left), Some(right)) =
        (rows.first(), rows.last(), columns.first(), columns.last())
    else {
        return image;
    };
    let mut out = Image::new(right - left + 1, low - top + 1);
    for y in *top..=*low {
        let from = (y * image.w + left) * 4;
        let to = (y - top) * out.w * 4;
        let n = out.w * 4;
        out.rgba[to..to + n].copy_from_slice(&image.rgba[from..from + n]);
    }
    out
}
