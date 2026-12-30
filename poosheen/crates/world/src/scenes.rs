//! Scenes on the land: which come where, and how they are put down. Of each sort the first is the likeliest in a world,
//! so whoever has seen one will rather come upon something else next.

use crate::build::{apart, pool};
use crate::dress::place;
use crate::field::{Field, NONE};
use crate::plan::Plan;
use crate::sketch::Sketch;
use crate::spread::Feet;
use content::{Bit, Content, Ref, Scene, Seat, Stands, Thing, weigh};
use core_::{Building, Cell, Form, Point, Rng, Tri};
use pact::Use;
use std::collections::{BTreeMap, BTreeSet};

/// A scene as it stands in the world.
#[derive(Clone, Debug)]
pub struct Staged {
    pub scene: Ref<Scene>,
    /// What this one is called.
    pub name: String,
    pub field: usize,
    pub zone: u32,
    /// Its middle, or a free tile of it.
    pub at: Point,
    /// Things with something in them, by number in the area.
    pub prizes: Vec<u32>,
    /// Things with an item of the scene's own in them or on them, and that item.
    pub finds: Vec<(u32, Ref<Thing>)>,
    /// Foes to be put, and whether each is a champion. Animals.
    pub foes: Vec<(Point, bool)>,
    pub critters: Vec<Point>,
}

/// For each scene the same one of every magic, itself among them.
fn kin(content: &Content) -> Vec<Vec<usize>> {
    let bare = |name: &str| {
        let own = |(_, magic, _): (_, &str, _)| {
            Some(name.strip_prefix(magic)?.strip_prefix('-')?.to_owned())
        };
        content.magics.iter().find_map(own)
    };
    let all: Vec<Option<String>> = content.scenes.iter().map(|s| bare(s.1)).collect();
    let of = |(i, own): (usize, &Option<String>)| match own {
        None => vec![i],
        Some(_) => (0..all.len()).filter(|k| all[*k] == *own).collect(),
    };
    all.iter().enumerate().map(of).collect()
}

/// Puts scenes on the land, as densely as their files say, and one in every corner that has no other reason to be.
pub fn scenes(plan: &mut Plan, reached: &[bool]) -> Vec<Staged> {
    let mut out = Vec::new();
    let content = plan.content;
    let mut seen = vec![0i32; content.scenes.len()];
    let kin = kin(content);
    for s in &plan.courts {
        seen[usize::from(s.scene.index)] += 1;
    }
    let steps = plan.steps();
    let most = steps
        .iter()
        .copied()
        .filter(|s| *s != u32::MAX)
        .max()
        .unwrap_or(1)
        .max(1);
    // Not from one end of the map to the other, or the first of everything would lie in one corner.
    let mut order: Vec<u32> = (0..plan.zones.len() as u32)
        .filter(|z| reached[*z as usize])
        .collect();
    let mix = plan.rng.fork("scene order");
    order.sort_by_key(|z| mix.nth(u64::from(*z)).next_u64());
    let mut sight: Vec<_> = plan
        .fields
        .iter()
        .map(|_| content::Sightlines::default())
        .collect();
    for z in order {
        let mut rng = plan.rng.fork("scenes").nth(u64::from(z));
        let mut words = plan.words(z);
        if z == plan.home {
            words.push("start".into());
        }
        if steps[z as usize] != u32::MAX && steps[z as usize] * 3 > most * 2 {
            words.push("far".into());
        }
        let small = plan.size(z) < crate::plan::LEDGE;
        // What leads nowhere and holds nothing needs a reason.
        let lonely = plan.anchors[z as usize].len() < 2 && plan.delves_in(z) == 0;
        if small {
            words.push("ledge".into());
        }
        // Ground that one can walk all over may still belong to several countries, each with a magic of its own.
        let f = &plan.fields[plan.zones[z as usize].field];
        let mut lands: BTreeMap<Option<u16>, Vec<Point>> = BTreeMap::new();
        for p in &plan.zones[z as usize].tiles {
            lands
                .entry(f.magic_at(*p).map(|m| m.index))
                .or_default()
                .push(*p);
        }
        words.retain(|w| w != "spellbound" && content::magic::of_land(content, w).is_none());
        let mut lands: Vec<_> = lands.into_iter().collect();
        // The largest first: if something has to be here, it has the most room there.
        lands.sort_by_key(|l| std::cmp::Reverse(l.1.len()));
        for (k, (magic, tiles)) in lands.into_iter().enumerate() {
            let mut words = words.clone();
            if let Some(m) = magic {
                words.push(content::magic::land_word(content, Ref::new(m)));
                words.push("spellbound".into());
            }
            let has = |w: &str| words.iter().any(|x| x == w);
            let first: Vec<f64> = content
                .scenes
                .iter()
                .map(|(_, _, s)| {
                    if s.only.iter().all(|w| has(w)) {
                        f64::from(s.often) * weigh(&s.at, has)
                    } else {
                        0.0
                    }
                })
                .collect();
            let all: f64 = first.iter().sum();
            let area = tiles.len() as f64 / 1000.0;
            let mut many = rng.poisson(area * all * f64::from(plan.settings.scenes));
            if lonely && k == 0 {
                many = many.max(1);
            }
            for n in 0..many {
                let need = lonely && k == 0 && n == 0;
                let mut left: Vec<f64> = content
                    .scenes
                    .iter()
                    .zip(&first)
                    .zip(seen.iter().zip(&kin))
                    .map(|(((_, _, s), w), (own, kin))| {
                        let worth = s.story || s.gives();
                        if need && !worth {
                            return 0.0;
                        }
                        // The same under another magic is half an echo.
                        let all: i32 = kin.iter().map(|k| seen[*k]).sum();
                        w * libm::pow(f64::from(s.again), f64::from(*own + all) / 2.0)
                    })
                    .collect();
                // Where there is little that has not been told, there is less of it: emptiness is better than an echo.
                let fresh = left.iter().sum::<f64>() / all.max(f64::MIN_POSITIVE);
                if !need && !rng.chance(libm::sqrt(fresh)) {
                    continue;
                }
                while let Some(i) = rng.weighted(left.iter().copied()) {
                    left[i] = 0.0;
                    if let Some(s) = stage(
                        plan,
                        Ref::new(i as u16),
                        z,
                        &tiles,
                        &words,
                        &mut rng,
                        &mut sight,
                    ) {
                        out.push(s);
                        seen[i] += 1;
                        break;
                    }
                    if !need {
                        break;
                    }
                }
            }
        }
    }
    out
}

/// Looks for room on some of the ground of a zone, for some drawings of a scene.
fn stage(
    plan: &mut Plan,
    r: Ref<Scene>,
    z: u32,
    tiles: &[Point],
    words: &[String],
    rng: &mut Rng,
    sight: &mut [content::Sightlines],
) -> Option<Staged> {
    /// Drawings made, and places looked at for each.
    const DRAWN: usize = 4;
    const LOOKS: usize = 14;
    let content = plan.content;
    let s = &content.scenes[r];
    let zone = &plan.zones[z as usize];
    let f = &plan.fields[zone.field];
    let sight = &mut sight[zone.field];
    sight.include(content, &f.area.things);
    let mut sketches: Vec<Sketch> = (0..DRAWN).map(|_| Sketch::draw(s, content, rng)).collect();
    let mut spots = Vec::new();
    for (k, sketch) in sketches.iter().enumerate() {
        for _ in 0..(if tiles.len() < 60 { tiles.len() } else { LOOKS }) {
            let p = tiles[rng.below(tiles.len())];
            let at = Point::new(p.x - sketch.w / 2, p.y - sketch.h / 2);
            let near = plan.anchors[z as usize]
                .iter()
                .map(|a| apart(*a, p))
                .min()
                .unwrap_or(40);
            let least = if s.landmark { 9 } else { 4 };
            if (near >= least || zone.tiles.len() < 200) && sketch.fits(f, content, s, z, at) {
                // A large one that fits is worth more, for the small ones fit anywhere.
                let size = libm::sqrt(f64::from(sketch.w * sketch.h));
                // Score the sketch in place. Its members never compete with each other.
                let mut visible = 1_f64;
                for y in 0..sketch.h {
                    for x in 0..sketch.w {
                        let Some(bit) = s.key.get(&sketch.letter(x, y)) else {
                            continue;
                        };
                        let q = Point::new(at.x + x, at.y + y);
                        for t in bit.things(&s.keepsakes) {
                            visible = visible.min(sight.placement(content, t, q, f.level(q)));
                        }
                    }
                }
                spots.push((
                    k,
                    at,
                    (0.2 + f64::from(near.min(30)) / 30.0) * size * visible,
                ));
            }
        }
    }
    let (k, at, _) = spots[rng.weighted(spots.iter().map(|s| s.2))?];
    let sketch = sketches.swap_remove(k);
    Some(lay_out(plan, r, z, at, &sketch, words, rng))
}

/// One of the scene's keepsakes that the world has not seen yet.
fn keepsake(plan: &mut Plan, s: &Scene, rng: &mut Rng) -> Option<Ref<Thing>> {
    let new: Vec<_> = s
        .keepsakes
        .iter()
        .filter(|t| !plan.kept.contains(*t))
        .collect();
    let t = **rng.pick(&new)?;
    plan.kept.insert(t);
    Some(t)
}

/// Puts a scene down where it fits. `words` hold for all of it, beside those of its ground.
pub fn lay_out(
    plan: &mut Plan,
    r: Ref<Scene>,
    z: u32,
    at: Point,
    sketch: &Sketch,
    words: &[String],
    rng: &mut Rng,
) -> Staged {
    let content = plan.content;
    let s = &content.scenes[r];
    let field = plan.zones[z as usize].field;
    let (w, h) = (sketch.w, sketch.h);
    let mut out = Staged {
        scene: r,
        name: String::new(),
        field,
        zone: z,
        at: Point::new(at.x + w / 2, at.y + h / 2),
        prizes: Vec::new(),
        finds: Vec::new(),
        foes: Vec::new(),
        critters: Vec::new(),
    };
    let mut words = words.to_vec();
    words.extend(plan.fields[field].words(content, out.at));
    words.extend(s.tags.iter().map(|t| t.0.clone()));
    let middle = out.at;
    let has = |w: &str| words.iter().any(|x| x == w);
    let bit = |x: i32, y: i32| s.key.get(&sketch.letter(x, y)).and_then(|b| b.here(has));
    let keeps = (0..h).any(|y| (0..w).any(|x| matches!(bit(x, y), Some(Bit::Keepsake))));
    let mut keep = if keeps { keepsake(plan, s, rng) } else { None };
    let ground = s.ground.or_else(|| {
        let i = rng.weighted(s.grounds.iter().map(|g| f64::from(g.1)))?;
        Some(s.grounds[i].0)
    });
    let f = &mut plan.fields[field];
    let water = {
        let biome = f
            .area
            .owner
            .get(f.area.index(out.at))
            .and_then(|o| f.area.regions.get(usize::from(o[2])));
        pool(content, biome.map(|r| r.biome))
    };
    // What stands in water has it under itself too.
    let wet = |x: i32, y: i32| {
        let inside = (0..w).contains(&x) && (0..h).contains(&y);
        let afloat = |t: &Ref<Thing>| content.things[*t].stands == Stands::Liquid;
        inside
            && bit(x, y).is_some_and(|b| {
                matches!(b, Bit::Pool) || b.things(&s.keepsakes).iter().any(afloat)
            })
    };
    let mut free = Vec::new();
    let mut feet = Feet::default();
    for y in 0..h {
        for x in 0..w {
            let c = sketch.letter(x, y);
            let p = Point::new(at.x + x, at.y + y);
            if c == ' ' {
                continue;
            }
            // What is old has lost some of its floor, most of it at the rim.
            let rim = x == 0 || y == 0 || x == w - 1 || y == h - 1;
            let gone = sketch.decay * if rim { 0.7 } else { 0.3 };
            if let (Some(m), Some(t)) = (ground.filter(|_| !rng.chance(gone)), f.area.tile_mut(p)) {
                // Over the edge of a cliff or in water there is none to lay it on.
                let floor = |c: &&mut Cell| c.form == Form::Floor;
                t.cells
                    .iter_mut()
                    .filter(floor)
                    .for_each(|c| c.material = m.index);
            }
            if c == '_' {
                continue;
            }
            // Which of these, if one lives here at all.
            let one = |of: &[(Ref<Thing>, f32)], f: &Field, rng: &mut Rng| {
                let of_: Vec<f64> = of
                    .iter()
                    .map(|o| f64::from(o.1) * f.suits(content, &content.things[o.0], p))
                    .collect();
                rng.weighted(of_).map(|i| of[i].0)
            };
            // What is wide goes the other way in a mirrored one.
            let mut put = |f: &mut Field, t: Ref<Thing>, rng: &mut Rng| {
                let wide = i32::from(content.things[t].size.0) - 1;
                let left = if sketch.mirrored { wide } else { 0 };
                let p = Point::new(p.x - left, p.y);
                let seed = feet.seed(f, &content.things[t], p, &Rng::new(rng.next_u64()));
                let n = place(f, content, t, p, seed);
                f.area.things[n].facing = sketch.face(x, y);
                n as u32
            };
            if wet(x, y) {
                fill(f, p, water, (x, y), wet);
            }
            let stands = match bit(x, y) {
                None => {
                    if f.use_at(p) != Use::Taken {
                        f.set(p, Use::Keep);
                        free.push(p);
                    }
                    continue;
                }
                Some(Bit::Any(of, likely)) => {
                    one(of, f, rng).filter(|_| rng.chance(f64::from(*likely)))
                }
                Some(Bit::Worn(whole, broken)) => {
                    if !rng.chance(sketch.decay) {
                        one(whole, f, rng)
                    } else if rng.chance(0.35 * sketch.decay) {
                        None
                    } else {
                        one(broken, f, rng)
                    }
                }
                Some(Bit::Keepsake) => keep.take(),
                Some(Bit::Prize(of)) => {
                    if let Some(t) = one(of, f, rng) {
                        let n = put(f, t, rng);
                        out.prizes.push(n);
                    }
                    continue;
                }
                Some(b @ (Bit::Foe | Bit::Champion)) => {
                    out.foes.push((p, matches!(b, Bit::Champion)));
                    None
                }
                Some(Bit::Critter) => {
                    out.critters.push(p);
                    None
                }
                Some(Bit::Pool) => continue,
                // `here` never gives one of these.
                Some(Bit::By(_)) => None,
            };
            // Nothing worth taking lies on the bare ground.
            let find = stands.filter(|t| content.things[*t].item.is_some());
            let stands = match find {
                Some(item) => {
                    let seat = if apart(p, middle) <= 1 {
                        Seat::Middle
                    } else {
                        Seat::Aside
                    };
                    content.holder(item, seat, has, rng)
                }
                None => stands,
            };
            match stands {
                Some(t) => {
                    let n = put(f, t, rng);
                    out.finds.extend(find.map(|item| (n, item)));
                }
                None => f.set(p, Use::Keep),
            }
        }
    }
    houses(f, content, s, at, rng);
    // One stands beside what matters.
    if let Some(p) = free.iter().min_by_key(|p| (apart(**p, middle), p.y, p.x)) {
        out.at = *p;
    }
    plan.anchor(z, out.at);
    out
}

/// A tile of a pond. Its corners are cut, as water does.
fn fill(f: &mut Field, p: Point, water: u16, (x, y): (i32, i32), wet: impl Fn(i32, i32) -> bool) {
    let level = f.level(p);
    let wet = |d: core_::Dir8| {
        let (dx, dy) = d.delta();
        wet(x + dx, y + dy)
    };
    if let Some(t) = f.area.tile_mut(p) {
        for k in Tri::ALL {
            let side = k.side();
            let bare = |turn: i32| !wet(side) && !wet(side.turn(turn));
            if !(bare(2) || bare(-2)) {
                t.cells[k as usize] = Cell {
                    form: Form::Liquid { depth: 1 },
                    level,
                    material: water,
                };
            }
        }
    }
    let i = f.area.index(p);
    f.zone[i] = NONE;
    f.uses[i] = Use::Taken;
}

fn houses(f: &mut Field, content: &Content, s: &Scene, at: Point, rng: &mut Rng) {
    for r in &s.ruins {
        let Some(i) = rng.weighted(r.shells.iter().map(|s| f64::from(s.1))) else {
            continue;
        };
        let at = Point::new(at.x + i32::from(r.at.0), at.y + i32::from(r.at.1));
        let b = Building {
            shell: r.shells[i].0.index,
            at,
            w: r.size.0,
            h: r.size.1,
            cells: vec![15; usize::from(r.size.0) * usize::from(r.size.1)],
            floors: 1,
            doors: Vec::new(),
            level: f.level(at),
            family: rng.next_u64() as u32,
            seed: rng.next_u64() as u32,
            ruin: r.ruin.0 + rng.below(usize::from(r.ruin.1 - r.ruin.0) + 1) as u8,
            stands: Vec::new(),
        };
        f.shun_behind(content, &b);
        f.area.buildings.push(b);
        for y in 0..i32::from(r.size.1) {
            for x in 0..i32::from(r.size.0) {
                f.set(Point::new(at.x + x, at.y + y), Use::Taken);
            }
        }
    }
}

/// What a world has only one of.
pub type Kept = BTreeSet<Ref<Thing>>;
