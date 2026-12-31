//! Pictures of the content's things, baked from their models. An [`Art`](crate::Art) hands its things on to this and
//! only has to know the ground.

use crate::about::capital;
use crate::frame::{Fetch, Fires, Pose, Strip, StripId};
use crate::recipe::{Look, Recipe};
use crate::scene::{Acts, Body, Once};
use crate::shade::girth;
use crate::snow::crown;
use crate::tempo::{Mover, Pace};
use crate::work;
use art::{Baker, Bitmap, Measured, drawings};
use content::storeys::Leads;
use content::ways::{Face, Opening, Seen};
use content::{Biome, Content, Model, Ramp, Ref, Stands, Thing};
use core_::geom::Dir8;
use core_::wire::write;
use core_::{Grown, Placed, Point, Rng};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use web_time::Instant;

/// Clips one model can have.
const CLIPS: u32 = 64;
const VIEWS: u32 = 8;

/// Where an item is on a stand, which look of it, how big in hundredths, and whether upright.
type Shown = (String, Ref<Model>, u16, bool);

/// A model as it is seen: what it wears, on which bone, and where its like stands beside it.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Outfit {
    pub model: Ref<Model>,
    /// Which of its family.
    pub member: u8,
    /// The country whose colors it has, if it has any.
    pub home: Option<Ref<Biome>>,
    /// Ways to neighbours it reaches out to. Only for models that join.
    pub beside: Vec<Dir8>,
    pub wears: Vec<(String, Ref<Model>)>,
    /// What lies on it to be seen.
    pub shows: Vec<Shown>,
    /// Signs it shows, by their numbers. Only for models that have room for them.
    pub signs: Vec<u8>,
    /// The wall it goes through or stands in the doorway of: how high that is in hundredths of a tile and how many
    /// hundredths of it are open, how wide it may be in tenths, and how it is seen there.
    pub set: Option<((u8, u8), (u8, Seen))>,
    /// Where its opening leads, and what is seen in it is of.
    pub way: Option<(Leads, Option<Ref<Ramp>>)>,
    /// Left for right.
    pub flipped: bool,
}

#[derive(Default)]
struct Wardrobe {
    names: BTreeMap<(Mover, Outfit), u32>,
    movers: Vec<Mover>,
    /// By number among the grown creatures of the world: where its model is, and what else is seen of it.
    /// And in which form: see [`Clip::named`](crate::Clip::named).
    grown: BTreeMap<(usize, String), Option<Guest>>,
    models: Vec<Arc<Model>>,
    /// How to come by each of them again.
    looks: Vec<Look>,
    /// Those that were made for a recipe, by its look.
    asked: HashMap<Vec<u8>, Option<Arc<Model>>>,
}

impl Wardrobe {
    fn push(&mut self, model: Model, look: Look, mover: Mover) {
        self.movers.push(mover);
        self.models.push(Arc::new(model));
        self.looks.push(look);
    }
}

#[derive(Clone, Copy)]
struct Guest {
    model: u32,
    light: Option<content::Light>,
    /// How far before its feet the light hangs, in dots.
    front: i32,
    /// See [`girth`].
    girth: f32,
    snow: f32,
}

/// How much of the snow that falls on somebody stays there: they are warm, and shake it off.
const LIVING: f32 = 0.45;

pub struct Things {
    content: Arc<Content>,
    grown: Vec<Grown>,
    px: i32,
    pub(crate) snap: crate::settings::RigSnaps,
    pub(crate) raster: art::Raster,
    movers: Vec<Mover>,
    /// How each model of the content stands in the light of lamps, for each of its family.
    girths: Vec<Vec<f32>>,
    /// How far what is over one's head reaches, of each of them, in tiles.
    crowns: Vec<Vec<f32>>,
    /// Beams of light, by model and the ways they go, a bit each by [`Dir8`].
    beams: BTreeMap<(u16, u8), u32>,
    /// Models put together on the way. They are numbered after those of the content.
    made: Mutex<Wardrobe>,
    fires: Mutex<HashMap<StripId, Option<Arc<Fires>>>>,
    rooms: Mutex<HashMap<StripId, Option<[i32; 4]>>>,
    /// Of those that are not known yet, how far that got.
    measured: Mutex<HashMap<StripId, Measured>>,
}

impl Things {
    /// Ids below this are pictures of things; the rest are free for others.
    pub const IDS: u32 = 1 << 31;

    pub fn new(content: Arc<Content>, px: i32) -> Self {
        Self::of(content, Vec::new(), px)
    }

    pub fn of(content: Arc<Content>, grown: Vec<Grown>, px: i32) -> Self {
        // Light bends as it pleases, so all it can look like is there from the start.
        let mut made = Wardrobe::default();
        let mut beams = BTreeMap::new();
        for model in content.things.iter().filter_map(|t| t.2.beam) {
            for ways in 1..=u8::MAX {
                let all = ways_of(ways);
                if all.iter().any(|d| d.diagonal()) || beams.contains_key(&(model.index, ways)) {
                    continue;
                }
                beams.insert((model.index, ways), made.models.len() as u32);
                made.push(
                    content.models[model].joined(&all),
                    Look::Beam { model, ways },
                    Mover::Works,
                );
            }
        }
        let mut movers = vec![Mover::Clutter; content.models.len()];
        for (_, _, thing) in content.things.iter() {
            for model in thing.models.iter().map(|m| m.0).chain(thing.aside) {
                movers[usize::from(model.index)] = Mover::of(thing);
            }
        }
        Self {
            movers,
            grown,
            beams,
            girths: content
                .models
                .iter()
                .map(|m| m.2.family().map(girth).collect())
                .collect(),
            crowns: content
                .models
                .iter()
                .map(|m| m.2.family().map(crown).collect())
                .collect(),
            content,
            px,
            snap: Default::default(),
            raster: Default::default(),
            made: Mutex::new(made),
            fires: Mutex::default(),
            rooms: Mutex::default(),
            measured: Mutex::default(),
        }
    }

    fn known(&self, thing: u16) -> Option<&Thing> {
        let t = &self.content.things;
        (usize::from(thing) < t.len()).then(|| &t[Ref::new(thing)])
    }

    /// A model in a clip, seen from a side. A clip it does not have is its idle.
    pub fn id(&self, model: Ref<Model>, clip: &str, facing: Dir8) -> StripId {
        number(
            u32::from(model.index),
            &self.content.models[model],
            clip,
            facing,
        )
    }

    /// The same for a model with something on, or with neighbours.
    pub fn dressed(&self, outfit: &Outfit, clip: &str, facing: Dir8) -> StripId {
        self.dressed_for(
            outfit,
            clip,
            facing,
            self.movers[usize::from(outfit.model.index)],
        )
    }

    fn dressed_for(&self, outfit: &Outfit, clip: &str, facing: Dir8, mover: Mover) -> StripId {
        let base = self.content.models[outfit.model].member(usize::from(outfit.member));
        let plain = outfit.member == 0 && outfit.home.is_none();
        let bare = outfit.wears.is_empty() && outfit.shows.is_empty();
        if plain
            && self.movers[usize::from(outfit.model.index)] == mover
            && bare
            && outfit.signs.is_empty()
            && !base.joins()
            && outfit.set.is_none()
            && outfit.way.is_none()
            && !outfit.flipped
        {
            return self.id(outfit.model, clip, facing);
        }
        let mut made = self.made.lock().unwrap_or_else(PoisonError::into_inner);
        let next = made.models.len() as u32;
        // An identical base model may be used for a prop and an actor.
        // Never let one borrow the baked movement of another category.
        let key = (mover, outfit.clone());
        let i = made.names.get(&key).copied().unwrap_or_else(|| {
            made.push(self.put_on(outfit), Look::Dressed(outfit.clone()), mover);
            made.names.insert(key, next);
            next
        });
        let first = self.content.models.len() as u32;
        number(first + i, &made.models[i as usize], clip, facing)
    }

    fn put_on(&self, outfit: &Outfit) -> Model {
        let base = self.content.models[outfit.model].member(usize::from(outfit.member));
        let all = self.content.signs.len() as u16;
        let signs = outfit.signs.iter().filter(|_| all > 0);
        let signs: Vec<_> = signs
            .map(|s| &self.content.signs[Ref::new(u16::from(*s) % all)])
            .collect();
        let mut m = base.telling(&signs);
        if outfit.flipped {
            m = m.mirrored();
        }
        if let Some(home) = outfit.home {
            m = m.at_home(&self.content.biomes[home].dyes);
        }
        if m.joins() {
            m = m.joined(&outfit.beside);
        }
        for (bone, other) in &outfit.wears {
            m = m.wearing(bone, &self.content.models[*other]);
        }
        for (bone, other, size, upright) in &outfit.shows {
            let mut other = self.content.models[*other].clone();
            if *upright {
                other = other.upright();
            }
            m = m.showing(bone, &other, f32::from(*size) / 100.0);
        }
        if let Some((leads, of)) = outfit.way {
            m = self.content.filled(&m, leads, of);
        }
        if let Some(((wall, reach), (wide, view))) = outfit.set {
            let o = Opening {
                wall: f32::from(wall) / 100.0,
                reach: f32::from(reach) / 100.0,
                wide: f32::from(wide) / 10.0,
                view,
            };
            m = m.set_in(art::measure_way(&m), &o);
        }
        m
    }

    /// Of what a picture is made: see [`Recipe`].
    pub fn recipe(&self, id: StripId) -> Option<Recipe> {
        if id.is_mirrored() {
            return Some(Recipe::Mirrored(Box::new(self.recipe(id.upright())?)));
        }
        if id.pace() != Pace::USUAL {
            return Some(Recipe::Paced {
                pace: id.pace(),
                of: Box::new(self.recipe(id.bare())?),
            });
        }
        let clip = self.with(id, |m| m.clips.keys().nth(clip_of(id)).cloned())??;
        let model = model_of(id) as usize;
        let look = match model.checked_sub(self.content.models.len()) {
            None => Look::Plain(Ref::new(model as u16)),
            Some(i) => {
                let made = self.made.lock().unwrap_or_else(PoisonError::into_inner);
                made.looks.get(i)?.clone()
            }
        };
        Some(Recipe::Model {
            look,
            clip,
            view: view_of(id),
        })
    }

    /// See [`Supply::told`](crate::Supply::told).
    pub fn told(&self, id: StripId) -> (String, Vec<(&'static str, String)>) {
        let Some(Recipe::Model { look, clip, view }) = self.recipe(id.bare()) else {
            return Default::default();
        };
        let c = &self.content;
        let spoken = |name: &str| capital(&name.replace('-', " "));
        let (name, kind) = match look {
            Look::Plain(m) => (spoken(c.models.name(m)), "Thing"),
            Look::Dressed(o) => (spoken(c.models.name(o.model)), "Thing or somebody"),
            Look::Beam { model, .. } => (spoken(c.models.name(model)), "Light"),
            Look::Grown { who, .. } => (spoken(c.plans.name(Ref::new(who.plan))), "Creature"),
        };
        let facts = vec![
            ("Kind", kind.to_owned()),
            ("Motion", spoken(&clip)),
            ("Looks", toward(view).to_owned()),
        ];
        (name, facts)
    }

    /// The picture of a recipe. It is the same as the one whose recipe it is.
    pub fn bake(&self, look: &Look, clip: &str, view: Dir8, how: How) -> Fetch {
        let lock = || self.made.lock().unwrap_or_else(PoisonError::into_inner);
        let key = write(look);
        let known = lock().asked.get(&key).cloned();
        let model = known.unwrap_or_else(|| {
            let model = match look {
                Look::Plain(m) => Some(self.content.models[*m].clone()),
                Look::Dressed(outfit) => Some(self.put_on(outfit)),
                Look::Beam { model, ways } => {
                    Some(self.content.models[*model].joined(&ways_of(*ways)))
                }
                Look::Grown { who, form } => {
                    life::creature(who, &self.content).map(|c| formed(c, form))
                }
            };
            let model = model.map(Arc::new);
            lock().asked.insert(key, model.clone());
            model
        });
        model.map_or(Fetch::Never, |m| self.baked(&m, clip, view, how))
    }

    /// How many models were made for recipes.
    pub fn remembers(&self) -> usize {
        let made = self.made.lock().unwrap_or_else(PoisonError::into_inner);
        made.asked.len()
    }

    /// A creature of the world, by its number there.
    pub fn grown(&self, i: usize, facing: Dir8, clip: &str) -> Option<Body> {
        let (clip, form) = clip.split_once('@').unwrap_or((clip, ""));
        let key = (i, form.to_owned());
        let known = |w: &Wardrobe| w.grown.get(&key).copied();
        let lock = || self.made.lock().unwrap_or_else(PoisonError::into_inner);
        let had = known(&lock());
        let guest = had.unwrap_or_else(|| {
            // Growing takes a moment, and others want their pictures meanwhile.
            let who = self.grown.get(i)?;
            // Resolve the form before making the recipe so a background baker
            // receives exactly the same design as the foreground renderer.
            if form == "mist" {
                let model = life::shift::rule(who, &self.content)?.mist;
                let mut made = lock();
                if let Some(g) = known(&made) {
                    return g;
                }
                made.push(
                    self.content.models[model].clone(),
                    Look::Plain(model),
                    Mover::grown(who),
                );
                let guest = Guest {
                    model: (made.models.len() - 1) as u32,
                    light: None,
                    front: 0,
                    girth: 0.0,
                    snow: 0.0,
                };
                made.grown.insert(key.clone(), Some(guest));
                return Some(guest);
            }
            let other = (form == "other")
                .then(|| life::shift::other(who, &self.content))
                .flatten();
            let who = other.as_ref().unwrap_or(who);
            let form = if form == "other" { "" } else { form };
            let creature = life::creature(who, &self.content);
            // What flies off it leaves its lantern behind.
            let light = creature.as_ref().and_then(|c| c.light);
            let light = light.filter(|_| !form.starts_with(SHOT));
            let girth = creature.as_ref().map_or(0.0, |c| c.girth);
            // It makes a difference only where there is much of it.
            let front = if girth > 0.7 {
                (girth * self.px as f32) as i32
            } else {
                0
            };
            let mut made = lock();
            if let Some(g) = known(&made) {
                return g;
            }
            let guest = creature.map(|c| {
                let snow = c.model.snow.unwrap_or(LIVING);
                let look = Look::Grown {
                    who: who.clone(),
                    form: form.to_owned(),
                };
                made.push(formed(c, form), look, Mover::grown(who));
                let model = made.models.len() - 1;
                Guest {
                    model: model as u32,
                    light,
                    front,
                    girth: crate::shade::girth(&made.models[model]),
                    snow,
                }
            });
            made.grown.insert(key.clone(), guest);
            guest
        })?;
        let model = lock().models[guest.model as usize].clone();
        let px = self.px;
        Some(Body {
            strip: number(
                self.content.models.len() as u32 + guest.model,
                &model,
                clip,
                facing,
            ),
            at: Point::new(px / 2, px / 2),
            up: 0,
            sort: 0,
            pose: Pose::Stands,
            swap: 0,
            light: guest.light,
            lit: None,
            // In front of the body, not within it, or it would light only what is behind.
            light_at: Point::new(0, guest.front),
            casts: guest.light.is_none().then_some(guest.girth),
            crown: 0.0,
            snow: guest.snow,
            floats: false,
        })
    }

    /// The model a picture is of, by the number in its name.
    fn with<T>(&self, id: StripId, tell: impl FnOnce(&Model) -> T) -> Option<T> {
        let model = model_of(id) as usize;
        let first = self.content.models.len();
        if model < first {
            return Some(tell(&self.content.models[Ref::new(model as u16)]));
        }
        let made = {
            let all = self.made.lock().unwrap_or_else(PoisonError::into_inner);
            all.models.get(model - first).cloned()?
        };
        Some(tell(&made))
    }

    /// How whatever a picture is of gets into a state, is in it, and leaves it.
    pub fn states(&self, id: StripId, state: &str) -> Option<Acts> {
        self.with(id, |m| {
            let s = m.states.get(state)?;
            let name = |clip: &String| number(model_of(id), m, clip, view_of(id)).paced(id.pace());
            let once = |clip: &Option<String>| {
                let clip = clip.as_ref()?;
                let c = m.clips.get(clip)?;
                Some(Once {
                    strip: name(clip),
                    frames: drawings(c, id.pace().times()),
                    seconds: c.seconds,
                })
            };
            Some(Acts {
                enters: once(&s.enters),
                stays: s.stays.as_ref().map(name),
                leaves: once(&s.leaves),
            })
        })?
    }

    /// The same picture with an item peeping out of it. None if one cannot see into it.
    pub fn filled(&self, id: StripId, item: Ref<Thing>) -> Option<StripId> {
        const INSIDE: &str = "inside";
        if !self.with(id, |m| m.bones.iter().any(|b| b.name == INSIDE))? {
            return None;
        }
        let model = model_of(id) as usize;
        let mut outfit = match model.checked_sub(self.content.models.len()) {
            None => Outfit {
                model: Ref::new(model as u16),
                member: 0,
                home: None,
                beside: Vec::new(),
                wears: Vec::new(),
                shows: Vec::new(),
                signs: Vec::new(),
                set: None,
                way: None,
                flipped: false,
            },
            Some(i) => {
                let made = self.made.lock().unwrap_or_else(PoisonError::into_inner);
                match made.looks.get(i)? {
                    Look::Dressed(o) => o.clone(),
                    _ => return None,
                }
            }
        };
        let of = self.content.things[item].models.first()?.0;
        outfit.shows.push((INSIDE.into(), of, 70, true));
        let filled = self.dressed_for(&outfit, "idle", view_of(id), self.mover(id));
        Some(filled.paced(id.pace()))
    }

    /// Light on a tile, from what a thing sends out.
    pub fn beam(&self, thing: u16, ways: u8) -> Option<StripId> {
        let model = self.known(thing)?.beam?;
        let made = self.beams.get(&(model.index, ways))?;
        let first = self.content.models.len() as u32;
        self.with(StripId((first + made) * CLIPS * VIEWS), |m| {
            number(first + made, m, "idle", Dir8::S)
        })
    }

    /// Drawings and seconds of a picture that need not be made yet.
    pub fn lasts(&self, id: StripId) -> Option<(u16, f32)> {
        self.with(id, |m| {
            let clip = m.clips.values().nth(clip_of(id))?;
            Some((drawings(clip, id.pace().times()), clip.seconds))
        })?
    }

    /// Whether water shows it as it is from below: see [`Model::underside`].
    pub fn mirrored(&self, id: StripId, deep: bool) -> Option<StripId> {
        let below = self.with(id, |m| m.underside.unwrap_or(deep))?;
        below.then(|| id.mirrored())
    }

    pub(crate) fn mover(&self, id: StripId) -> Mover {
        let model = model_of(id.upright()) as usize;
        if let Some(mover) = self.movers.get(model) {
            return *mover;
        }
        let made = self.made.lock().unwrap_or_else(PoisonError::into_inner);
        made.movers
            .get(model - self.movers.len())
            .copied()
            .unwrap_or(Mover::Clutter)
    }

    pub(crate) fn retain(&self, keep: impl Fn(StripId) -> bool) {
        self.rooms
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|id, _| keep(*id));
        self.measured
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|id, _| keep(*id));
        self.fires
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|id, _| keep(*id));
    }

    pub(crate) fn snap_for(&self, id: StripId) -> art::pose::RigSnap {
        self.snap.at(self.mover(id))
    }

    fn how(&self, id: StripId) -> How {
        How {
            snap: self.snap_for(id),
            raster: self.raster,
            ..How::of(id)
        }
    }

    pub fn strip(&self, id: StripId) -> Fetch {
        let baked = self.with(id, |m| {
            let clip = m.clips.keys().nth(clip_of(id))?;
            Some(self.baked(m, clip, view_of(id), self.how(id)))
        });
        baked.flatten().unwrap_or(Fetch::Never)
    }

    /// How far a picture reaches from its pivot: left, up, right, down. It follows from the bones as well.
    pub fn room(&self, id: StripId) -> Option<[i32; 4]> {
        if id.0 >= Self::IDS {
            return None;
        }
        let known = || self.rooms.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(r) = known().get(&id) {
            return *r;
        }
        let _watch = work::watch(work::Part::Room);
        let found = self.with(id, |m| {
            let name = m.clips.keys().nth(clip_of(id))?;
            let view = view_of(id);
            let r = self.baker(m, self.how(id.upright())).room(name, view);
            let (x, y) = (r.pivot.x, r.pivot.y);
            Some([x, y, i32::from(r.w) - x, i32::from(r.h) - y])
        });
        let found = found.flatten();
        known().insert(id, found);
        found
    }

    /// The same for who has only so much time. `None` when that was not enough: then it is known sooner the next time.
    pub fn room_soon(&self, id: StripId, patience: Duration) -> Option<Option<[i32; 4]>> {
        if id.0 >= Self::IDS {
            return Some(None);
        }
        let known = || self.rooms.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(r) = known().get(&id) {
            return Some(*r);
        }
        let _watch = work::watch(work::Part::Room);
        let started = Instant::now();
        if patience.is_zero() {
            return None;
        }
        let mut under_way = self.measured.lock().unwrap_or_else(PoisonError::into_inner);
        let mut so_far = under_way.remove(&id).unwrap_or_default();
        let found = self.with(id, |m| {
            let Some(name) = m.clips.keys().nth(clip_of(id)) else {
                return Some(None);
            };
            let baker = self.baker(m, self.how(id.upright()));
            while started.elapsed() < patience {
                if let Some(r) = baker.room_soon(name, view_of(id), &mut so_far) {
                    let (x, y) = (r.pivot.x, r.pivot.y);
                    return Some(Some([x, y, i32::from(r.w) - x, i32::from(r.h) - y]));
                }
            }
            None
        });
        let found = found.unwrap_or(Some(None));
        match found {
            Some(r) => {
                known().insert(id, r);
            }
            None => {
                under_way.insert(id, so_far);
            }
        }
        found
    }

    /// What burns on a picture. It follows from the bones alone, so it is there at once.
    pub fn fires(&self, id: StripId) -> Option<Arc<Fires>> {
        if id.0 >= Self::IDS {
            return None;
        }
        let known = || self.fires.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(f) = known().get(&id) {
            return f.clone();
        }
        let _watch = work::watch(work::Part::Room);
        let found = self.with(id, |m| {
            let (name, clip) = m.clips.iter().nth(clip_of(id))?;
            let view = view_of(id);
            let frames = self.baker(m, self.how(id.upright())).fires(name, view);
            let any = frames.iter().any(|f| !f.is_empty());
            any.then(|| {
                Arc::new(Fires {
                    rate: frames.len() as f32 / clip.seconds.max(0.01),
                    frames,
                })
            })
        });
        let found = found.flatten();
        known().insert(id, found.clone());
        found
    }

    fn baker<'a>(&self, model: &'a Model, how: How) -> Baker<'a> {
        let baker = if how.under {
            Baker::mirrored(model, self.px as u16)
        } else {
            Baker::new(model, self.px as u16)
        };
        baker
            .raster(how.raster)
            .rig_snap(how.snap)
            .paced(how.pace.times())
    }

    fn baked(&self, model: &Model, name: &str, view: Dir8, how: How) -> Fetch {
        let Some(clip) = model.clips.get(name) else {
            return Fetch::Never;
        };
        let baked = self.baker(model, how).strip(name, view);
        // Drawings that are the same share their room on the card, and if all are, one is enough: what moves may be
        // only its fire.
        let mut frames: Vec<Arc<Bitmap>> = Vec::with_capacity(baked.len());
        for b in baked {
            let same = |a: &&Arc<Bitmap>| {
                (a.w, a.h, a.pivot) == (b.w, b.h, b.pivot) && a.texels == b.texels
            };
            let known = frames.iter().find(same).cloned();
            frames.push(known.unwrap_or_else(|| Arc::new(b)));
        }
        let moves = frames.iter().any(|f| !Arc::ptr_eq(f, &frames[0]));
        Fetch::Ready(Strip {
            rate: if moves {
                frames.len() as f32 / clip.seconds.max(0.01)
            } else {
                frames.truncate(1);
                0.0
            },
            frames,
        })
    }

    /// `beside` says on which sides another of its kind stands.
    pub fn body(&self, placed: &Placed, beside: &[Dir8]) -> Option<Body> {
        self.body_in(placed, None, None, beside, None, Vec::new(), &[], "idle")
    }

    /// The same in a country, wearing something. `wall`: the one that its tile is part of, or whose doorway it stands in.
    /// `way`: where its opening leads, and what is seen in it is of.
    pub fn body_in(
        &self,
        placed: &Placed,
        wall: Option<Face>,
        way: Option<(Leads, Option<Ref<Ramp>>)>,
        beside: &[Dir8],
        home: Option<Ref<Biome>>,
        wears: Vec<(String, Ref<Model>)>,
        signs: &[u8],
        clip: &str,
    ) -> Option<Body> {
        let thing = self.known(placed.thing)?;
        let walled = wall.is_some();
        let weights = thing.models.iter().map(|m| f64::from(m.1));
        let pick = Rng::new(placed.seed).fork("look").weighted(weights)?;
        let aside = thing.aside.filter(|_| walled && placed.facing != Dir8::S);
        let model = aside.unwrap_or(thing.models[pick].0);
        let px = self.px;
        let (w, h) = (i32::from(thing.size.0), i32::from(thing.size.1));
        let shown = self.shown(thing, placed);
        let family = &self.content.models[model];
        let member = Rng::new(placed.seed)
            .fork("member")
            .below(family.kin.len() + 1);
        let look = family.member(member);
        let flat = look.front <= 0.0;
        // What bars a doorway fills it, and a way through a wall fits into that, whatever model it has.
        let bars = walled && thing.stands == Stands::Floor && thing.bars();
        let set = wall.filter(|_| bars || thing.is_way()).map(|on| {
            let high = on.high;
            let view = match (bars, aside) {
                (true, _) if placed.facing == Dir8::S => Seen::Between,
                _ if placed.facing == Dir8::S => Seen::Upright,
                // Some have a model of their own for this.
                (_, Some(_)) => Seen::Lying,
                (true, None) => Seen::LaidDown,
                _ => Seen::Upright,
            };
            let wide = if bars {
                high.clamp(1.0, 1.3)
            } else {
                // The higher the wall, the more room there is beside it for what belongs to it.
                f32::from(thing.size.0) + 0.6 + 1.5 * (high - 1.0).clamp(0.0, 2.0)
            };
            // Outside, a cliff is much higher than whatever is put in the way of its door.
            let high = if bars { high.min(1.5) } else { high };
            let share = |v: f32| (v * 100.0).round() as u8;
            ((share(high), share(on.reach)), ((wide * 10.0) as u8, view))
        });
        let laid = bars && set.is_some_and(|s| !matches!(s.1.1, Seen::Upright | Seen::Between));
        let on_wall = laid || thing.stands == Stands::Wall && (aside.is_some() || flat);
        let before = walled && placed.facing == Dir8::S;
        // What is set into a wall stands at its foot, unless it is seen from above and lies on it; everything else in the
        // middle of its tiles.
        let south = if (thing.stands == Stands::Wall || before) && !on_wall {
            h * px
        } else {
            h * px / 2
        };
        // The stones of a wall rise to a tile above its foot, and hide what is lower.
        let up = if walled && (on_wall || !before) {
            px
        } else {
            0
        };
        let outfit = Outfit {
            model,
            member: member as u8,
            home: home.filter(|h| {
                let dyes = &self.content.biomes[*h].dyes;
                let takes = |i: &usize| dyes.iter().any(|(from, _)| *from == look.skins[*i].ramp);
                look.local.iter().any(takes)
            }),
            beside: beside.to_vec(),
            wears,
            shows: shown.iter().map(|s| s.0.clone()).collect(),
            signs: match look.signs {
                Some(_) => signs.to_vec(),
                None => Vec::new(),
            },
            set,
            way,
            flipped: !walled && thing.turns_over(look, placed.facing, placed.seed),
        };
        // A wall whose foot has come nearer has what is on it that much nearer too. And the stones of a wild one stand out
        // from it, or lie before it: a doorway there stands before them, or they would hide its posts.
        const OUT: f32 = 0.125;
        // Some stand out by more than that, and lay across its opening. It is taken to be so much nearer than it is seen.
        const CLEAR: f32 = 0.25;
        let wild = set.is_some() && before && wall.is_some_and(|w| w.reach >= 1.0);
        let clear = if wild { (CLEAR * px as f32) as i16 } else { 0 };
        let nearer = wall.map_or(0, |w| {
            let out = if wild { OUT } else { 0.0 };
            ((w.foot + out) * px as f32).round() as i32
        });
        let joins = look.joins();
        // A model seen from straight above that one can walk over is part of the floor.
        let floor = thing.stands == Stands::Floor && !thing.solid;
        let lies = on_wall || floor && flat && !joins;
        // Whole pixels, and less toward the viewer than aside, as the ground is seen.
        let astray = {
            let [x, y] = thing
                .astray(placed.seed)
                .map(|v| (v * px as f32).round() as i32);
            Point::new(x, y)
        };
        Some(Body {
            strip: self.dressed_for(&outfit, clip, placed.facing, Mover::of(thing)),
            at: Point::new(w * px / 2 + astray.x, south + up + astray.y + nearer),
            up,
            // What is set into a wall shows before it, though both stand on the same line. So does what bars a doorway
            // before its frame.
            sort: clear
                + match thing.stands {
                    Stands::Wall => 1,
                    _ if before || laid => 2,
                    _ if thing.backed && matches!(placed.facing, Dir8::N | Dir8::NE | Dir8::NW) => {
                        1
                    }
                    _ => 0,
                },
            pose: if lies { Pose::Lies } else { Pose::Stands },
            swap: 0,
            light: thing.light.or_else(|| shown.iter().find_map(|s| s.1)),
            lit: thing.lit.map(|l| {
                let all = self.content.signs.len() as u16;
                let sign = signs.first().filter(|_| all > 0 && look.signs.is_some());
                let sign = sign.map(|s| &self.content.signs[Ref::new(u16::from(*s) % all)]);
                let color = sign.map_or(l.color, |s| {
                    let steps = &self.content.ramps[s.ramp].steps;
                    steps[steps.len() * 2 / 3]
                });
                content::Light { color, ..l }
            }),
            // Out of the wall, or it would light nothing of it but the stones it is set into.
            light_at: Point::new(
                0,
                if thing.stands == Stands::Wall {
                    px / 3
                } else {
                    0
                },
            ),
            casts: {
                let low = !(thing.solid || thing.actor.is_some());
                let shines = thing.light.is_some() || thing.lit.is_some();
                let none = low || shines || thing.stands == Stands::Wall || walled;
                (!none).then_some(self.girths[usize::from(model.index)][member])
            },
            crown: if thing.stands == Stands::Floor {
                self.crowns[usize::from(model.index)][member]
            } else {
                0.0
            },
            snow: {
                let usual = if thing.actor.is_some() { LIVING } else { 1.0 };
                self.content.models[model].snow.unwrap_or(usual)
            },
            floats: thing.stands == Stands::Liquid,
        })
    }

    /// Items that lie on a thing to be seen, always the same on the same one, and the light each gives.
    fn shown(&self, thing: &Thing, placed: &Placed) -> Vec<(Shown, Option<content::Light>)> {
        // What mirrors another has its seed, to look like it. It need not offer the same.
        let spot = u64::from(placed.at.x as u32) << 32 | u64::from(placed.at.y as u32);
        let rng = Rng::new(placed.seed).fork("shows").nth(spot);
        let place = |(i, s): (usize, &content::Shows)| {
            let mut rng = rng.nth(i as u64);
            if !rng.chance(f64::from(s.chance)) {
                return None;
            }
            let fits = |t: &Thing| {
                let asked = t.tags.iter().any(|t| s.any.iter().any(|w| w.0 == t.0));
                t.item.is_some() && !t.models.is_empty() && asked
            };
            let all = self.content.things.iter().map(|t| t.2);
            let all: Vec<_> = all.filter(|t| fits(t)).collect();
            let item = rng.pick(&all)?;
            let look = rng.weighted(item.models.iter().map(|m| f64::from(m.1)))?;
            let size = (s.size * 100.0).round() as u16;
            let shown = (s.bone.clone(), item.models[look].0, size, s.upright);
            Some((shown, item.light))
        };
        thing.shows.iter().enumerate().filter_map(place).collect()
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

/// What the names of forms begin with that are no form of its own body, but what an attack sends flying.
const SHOT: &str = "shot-";

/// A creature as it is in one of its forms. One it does not have is its first.
fn formed(c: life::Creature, form: &str) -> Model {
    let shot = form
        .strip_prefix(SHOT)
        .and_then(|n| n.parse::<usize>().ok());
    let shot = shot.and_then(|n| c.strikes.get(n.checked_sub(1)?)?.shot.clone());
    match shot {
        Some(model) => model,
        None => c.model.formed(form).unwrap_or(c.model),
    }
}

/// Which of the pictures of one motion are asked for.
#[derive(Clone, Copy, Debug)]
pub struct How {
    /// As water at its foot shows it.
    pub under: bool,
    pub pace: Pace,
    pub snap: art::pose::RigSnap,
    pub raster: art::Raster,
}

impl How {
    pub fn of(id: StripId) -> Self {
        Self {
            snap: Default::default(),
            raster: Default::default(),
            under: id.is_mirrored(),
            pace: id.pace(),
        }
    }
}

const fn model_of(id: StripId) -> u32 {
    id.bare().0 / (CLIPS * VIEWS)
}

const fn clip_of(id: StripId) -> usize {
    (id.0 / VIEWS % CLIPS) as usize
}

const fn view_of(id: StripId) -> Dir8 {
    Dir8::ALL[(id.0 % VIEWS) as usize]
}

const fn toward(d: Dir8) -> &'static str {
    match d {
        Dir8::N => "North",
        Dir8::NE => "North-east",
        Dir8::E => "East",
        Dir8::SE => "South-east",
        Dir8::S => "South",
        Dir8::SW => "South-west",
        Dir8::W => "West",
        Dir8::NW => "North-west",
    }
}

/// Ways, from a bit for each.
fn ways_of(bits: u8) -> Vec<Dir8> {
    let all = Dir8::ALL.into_iter();
    all.filter(|d| bits & 1 << *d as u8 != 0).collect()
}

fn number(model: u32, m: &Model, clip: &str, facing: Dir8) -> StripId {
    let clips = || m.clips.keys();
    let clip = clips()
        .position(|c| c == clip)
        .or_else(|| clips().position(|c| c == "idle"))
        .unwrap_or(0) as u32;
    let view = if m.views == 1 { Dir8::S } else { facing } as u32;
    StripId((model * CLIPS + clip.min(CLIPS - 1)) * VIEWS + view)
}
