//! Who lives where: species by region and by place, in packs along the way, and champions in their arenas.

use crate::build::apart;
use crate::deep::Deep;
use crate::magic::Touch;
use crate::plan::Plan;
use crate::scenes::Staged;
use content::{Content, Role};
use core_::{Dir8, Form, Grown, Placed, Point, Rng, World};
use inside::Slot;
use life::{Circumstances, Species};
use pact::{Town, Use};
use std::collections::BTreeMap;

/// Creatures of the world, each design and member once.
#[derive(Default)]
pub struct Cast {
    pub grown: Vec<Grown>,
    known: BTreeMap<(u64, u16, Option<u16>, u64, Option<u16>, u8), u16>,
    recent: BTreeMap<(u64, u16), [u8; 3]>,
}

/// Bound the number of pictures needed per species.
const FACES: usize = 3;

impl Cast {
    /// Mixed packs share a larger wardrobe. Discourage repeats among neighbours
    /// without ruling out matching outfits or generating art for every spawn.
    fn member(&mut self, s: &Species, rng: &mut Rng, content: &Content) -> u64 {
        let Some(breed) = s
            .breed
            .filter(|&b| s.rank == Role::Enemy && content.breeds[b].mixed)
        else {
            return rng.below(FACES) as u64;
        };
        let last = self
            .recent
            .entry((s.seed, breed.index))
            .or_insert([u8::MAX; 3]);
        let id = rng
            .weighted((0..6u8).map(|id| if last.contains(&id) { 0.045 } else { 1.0 }))
            .unwrap_or(0) as u8;
        last.rotate_right(1);
        last[0] = id;
        u64::from(id)
    }

    /// The number of one of a species in the map.
    fn one(&mut self, s: &Species, member: u64, content: &Content) -> u16 {
        let g = s.grown(member);
        let key = (g.seed, g.plan, g.breed, member, g.variant, g.rank);
        let i = *self.known.entry(key).or_insert_with(|| {
            self.grown.push(g);
            self.grown.len() as u16 - 1
        });
        content.grown(usize::from(i))
    }
}

fn placed(thing: u16, at: Point, level: i8, rng: &mut Rng) -> Placed {
    Placed {
        thing,
        at,
        level,
        // Mostly to where one sees their faces.
        facing: [Dir8::S, Dir8::S, Dir8::SE, Dir8::SW, Dir8::E, Dir8::W][rng.below(6)],
        span: (1, 1),
        seed: rng.next_u64(),
        role: None,
    }
}

fn soil(content: &Content, area: &core_::Area, at: Point) -> bool {
    area.tile(at).is_some_and(|t| content.burrowable(t))
}

/// Species of one country.
struct Folk {
    /// With how many of them go together.
    foes: Vec<(Species, (u8, u8))>,
    animals: Vec<(Species, (u8, u8))>,
    swimmers: Vec<Species>,
    threat: f32,
    /// What its foes were asked for by.
    grim: Vec<String>,
}

/// How far foes keep from the outermost houses of a town. They stray from home, and are not to end up in a street.
pub const PEACE: i32 = 12;

/// Whether people have this ground to themselves: a town and what lies around it. In ruined ones nobody minds.
pub fn peaceful(towns: &[Town], field: usize, p: Point) -> bool {
    field == 0
        && towns.iter().any(|t| {
            let (x, y, w, h) = t.bounds;
            !t.tags.iter().any(|t| t == "ruined")
                && (x - PEACE..x + w + PEACE).contains(&p.x)
                && (y - PEACE..y + h + PEACE).contains(&p.y)
        })
}

/// Fills the open land. Areas are those of the plan's fields.
pub fn settle(plan: &Plan, staged: &[Staged], towns: &[Town], cast: &mut Cast, world: &mut World) {
    let content = plan.content;
    let root = plan.rng.fork("life");
    let magic: Vec<Touch> = (0..plan.fields.len())
        .map(|k| Touch::of(&world.areas[k], content))
        .collect();
    // Every region that has ground one can get to, with a tile of it and how far along it lies.
    let mut regions: BTreeMap<(usize, u16), (Point, f32, usize)> = BTreeMap::new();
    for (z, zone) in plan.zones.iter().enumerate() {
        let Some(stage) = plan.stage[z] else { continue };
        let along = plan.share(stage);
        for p in &zone.tiles {
            if let Some(r) = plan.fields[zone.field].habitat(*p) {
                let e = regions.entry((zone.field, r)).or_insert((*p, along, 0));
                e.1 = e.1.min(along);
                e.2 += 1;
            }
        }
    }
    let list: Vec<_> = regions.into_iter().collect();
    let folk: Vec<Folk> = land::par::map(list.len(), |i| {
        let ((field, region), (at, along, _)) = list[i];
        let f = &plan.fields[field];
        let mut rng = root
            .fork("region")
            .nth(u64::from(region) + ((field as u64) << 32));
        let tags = f.words(content, at);
        let threat = ((0.08 + 0.8 * along) * plan.settings.threat).min(1.0);
        let of = |rank, tags: Vec<String>, many, seed| {
            let c = Circumstances {
                tags,
                rank,
                threat,
                ..Circumstances::default()
            };
            if rank == Role::Enemy {
                life::packs(&c, many, seed, content)
            } else {
                life::region(&c, many, seed, content)
            }
        };
        let mut wet = tags.clone();
        wet.push("water".into());
        // Animals are the same everywhere. Those one has to fight show how far from the start they live.
        let tier = content.tier(along, &mut rng.fork("tier"));
        let hard = tier.map(|t| content.tiers.name(t).to_owned());
        let grim: Vec<String> = tags.iter().cloned().chain(hard).collect();
        let mut foes = of(Role::Enemy, Vec::clone(&grim), 2.4, rng.next_u64());
        let more: Vec<Species> = foes
            .iter()
            .filter_map(|s| s.relative(&mut rng, content))
            .collect();
        foes.extend(more);
        let packs = |all: Vec<Species>| -> Vec<(Species, (u8, u8))> {
            all.into_iter()
                .map(|s| {
                    let group = s.member(0, content).group;
                    (s, group)
                })
                .collect()
        };
        Folk {
            foes: packs(foes),
            animals: packs(of(Role::Critter, tags, 2.0, rng.next_u64())),
            swimmers: of(Role::Critter, wet, 1.2, rng.next_u64()),
            threat,
            grim,
        }
    });
    // Index gravestones once. Only packs already allowed to spawn here
    // change species, so graveyards in inhabited towns remain peaceful.
    let graves: Vec<_> = plan
        .fields
        .iter()
        .map(|f| {
            let mut near = std::collections::BTreeSet::new();
            for t in &f.area.things {
                if usize::from(t.thing) < content.things.len()
                    && content.things[content::Ref::new(t.thing)]
                        .tags
                        .iter()
                        .any(|tag| tag.0 == "grave")
                {
                    for dy in -7..=7 {
                        for dx in -7..=7 {
                            if dx * dx + dy * dy <= 49 {
                                near.insert(Point::new(t.at.x + dx, t.at.y + dy));
                            }
                        }
                    }
                }
            }
            near
        })
        .collect();
    let at: BTreeMap<(usize, u16), usize> =
        list.iter().enumerate().map(|(i, r)| (r.0, i)).collect();
    let home = |field: usize, p: Point| {
        plan.fields[field]
            .habitat(p)
            .and_then(|r| at.get(&(field, r)))
            .map(|i| &folk[*i])
    };
    for (z, zone) in plan.zones.iter().enumerate() {
        if plan.stage[z].is_none() {
            continue;
        }
        let f = &plan.fields[zone.field];
        let mut rng = root.fork("zone").nth(z as u64);
        let mut taken: Vec<Point> = Vec::new();
        let anchors = &plan.anchors[z];
        // Packs of foes keep off doors, stairs and people.
        let foes = f64::from(plan.settings.foes);
        for (often, foe, much) in [(150.0, true, foes), (190.0, false, 1.0)] {
            for _ in 0..rng.poisson(zone.tiles.len() as f64 / often * much) {
                let p = zone.tiles[rng.below(zone.tiles.len())];
                let Some(folk) = home(zone.field, p) else {
                    continue;
                };
                let near = anchors.iter().map(|a| apart(*a, p)).min().unwrap_or(99);
                let from_start = if zone.field == 0 {
                    apart(plan.start, p)
                } else {
                    99
                };
                if foe
                    && (near < 6
                        || from_start < 22
                        || rng.chance(0.45 * (1.0 - f64::from(folk.threat))))
                {
                    continue;
                }
                let kinds = if foe { &folk.foes } else { &folk.animals };
                let Some((s, group)) = rng.pick(kinds) else {
                    continue;
                };
                let local = if foe && graves[zone.field].contains(&p) {
                    let mut tags = folk.grim.clone();
                    tags.push("grave".into());
                    let c = Circumstances {
                        tags,
                        rank: Role::Enemy,
                        threat: s.threat,
                        ..Default::default()
                    };
                    life::local_enemy(&c, &mut rng.fork("burial").at(p.x, p.y), content)
                } else {
                    None
                };
                let s = local.as_ref().unwrap_or(s);
                let n = usize::from(group.0)
                    + rng.below(usize::from(group.1.saturating_sub(group.0)) + 1);
                let mut n = n.clamp(1, 6);
                if foe {
                    // The first member anchors the group. Companions become
                    // less likely as the cost of each member increases.
                    let mut size = rng.fork("companions").at(p.x, p.y);
                    let chance = life::pack_density(s.threat) / life::pack_density(0.);
                    n = 1 + (1..n).filter(|_| size.chance(chance)).count();
                }
                let digs = life::burrows(s.words.keys());
                for _ in 0..n {
                    let q =
                        Point::new(p.x + rng.below(7) as i32 - 3, p.y + rng.below(7) as i32 - 3);
                    let free = f.zone_at(q) == z as u32
                        && f.use_at(q) != Use::Taken
                        && anchors.iter().all(|a| apart(*a, q) > 2)
                        && !(foe && peaceful(towns, zone.field, q))
                        && taken.iter().all(|t| apart(*t, q) > 1)
                        && (!digs || soil(content, &world.areas[zone.field], q));
                    if free {
                        taken.push(q);
                        let mut own = root.fork("touched").at(q.x, q.y);
                        let other = magic[zone.field].on(s, q, &mut own, content);
                        let who = other.as_ref().unwrap_or(s);
                        let member = cast.member(who, &mut rng, content);
                        let t = cast.one(who, member, content);
                        world.areas[zone.field]
                            .things
                            .push(placed(t, q, zone.level, &mut rng));
                    }
                }
            }
        }
    }
    waters(plan, home, cast, world, &root);
    for (i, s) in staged.iter().enumerate() {
        let mut rng = root.fork("scene").nth(i as u64);
        let Some(folk) = home(s.field, s.at) else {
            continue;
        };
        let level = plan.zones[s.zone as usize].level;
        let words = &content.scenes[s.scene].foes;
        // The champion and its followers share a species. If one stands on paving,
        // select a whole group that can fight there.
        let hard = s
            .foes
            .iter()
            .any(|(p, _)| !soil(content, &world.areas[s.field], *p));
        let foe = rng.pick(&folk.foes).map(|f| &f.0);
        let replace = hard && foe.is_some_and(|f| life::burrows(f.words.keys()));
        let own = (replace || !words.is_empty() && !s.foes.is_empty()).then(|| {
            let mut tags: Vec<_> = folk.grim.iter().chain(words).cloned().collect();
            if hard {
                tags.push("hard".into());
            }
            let c = Circumstances {
                tags,
                rank: Role::Enemy,
                threat: folk.threat,
                ..Circumstances::default()
            };
            life::region(&c, 1.0, rng.fork("own").next_u64(), content)
        });
        let foe = own
            .as_ref()
            .and_then(|o| o.first())
            .or(foe.filter(|_| !replace));
        let lord = foe.map(|f| f.champion(content));
        let foes = s.foes.iter();
        for (p, champion) in foes.filter(|f| !peaceful(towns, s.field, f.0)) {
            let who = if *champion { lord.as_ref() } else { foe };
            if let Some(who) = who {
                let mut own = root.fork("touched").at(p.x, p.y);
                let other = magic[s.field].on(who, *p, &mut own, content);
                let who = other.as_ref().unwrap_or(who);
                let member = if *champion {
                    0
                } else {
                    cast.member(who, &mut rng, content)
                };
                let t = cast.one(who, member, content);
                world.areas[s.field]
                    .things
                    .push(placed(t, *p, level, &mut rng));
            }
        }
        for p in &s.critters {
            if let Some((who, _)) = rng.pick(&folk.animals)
                && (!life::burrows(who.words.keys()) || soil(content, &world.areas[s.field], *p))
            {
                let t = cast.one(who, rng.below(FACES) as u64, content);
                world.areas[s.field]
                    .things
                    .push(placed(t, *p, level, &mut rng));
            }
        }
    }
}

/// Fish and the like, near shores where they are seen.
fn waters<'a>(
    plan: &Plan,
    home: impl Fn(usize, Point) -> Option<&'a Folk>,
    cast: &mut Cast,
    world: &mut World,
    root: &Rng,
) {
    let drops = root.fork("water");
    for (k, f) in plan.fields.iter().enumerate() {
        let drops = drops.nth(k as u64);
        for y in 1..f.area.h - 1 {
            for x in 1..f.area.w - 1 {
                let p = Point::new(x, y);
                let mut rng = drops.at(x, y);
                if !rng.chance(0.012) {
                    continue;
                }
                let wet = |p: Point| {
                    let c = f.area.tile(p).and_then(crate::field::whole);
                    c.filter(|c| matches!(c.form, Form::Liquid { .. }))
                };
                let Some(c) =
                    wet(p).filter(|_| Dir8::ALL.iter().all(|d| wet(p.step(*d)).is_some()))
                else {
                    continue;
                };
                let swims = plan.content.materials[content::Ref::new(c.material)]
                    .liquid
                    .is_some_and(|l| l.swimmable);
                let near = |r: i32| {
                    Dir8::ALL
                        .iter()
                        .find_map(|d| home(k, Point::new(x + d.delta().0 * r, y + d.delta().1 * r)))
                };
                let Some(folk) = near(3).or_else(|| near(6)).filter(|_| swims) else {
                    continue;
                };
                // Under a bridge nobody sees them, and beside a dock lies the boat.
                let bare = |t: &Placed| {
                    let (w, h) = (i32::from(t.span.0), i32::from(t.span.1));
                    !(t.at.x - 1..t.at.x + w + 1).contains(&x)
                        || !(t.at.y - 1..t.at.y + h + 1).contains(&y)
                };
                if let Some(s) = rng.pick(&folk.swimmers)
                    && !life::burrows(s.words.keys())
                    && f.area.things.iter().all(bare)
                {
                    let t = cast.one(s, rng.below(FACES) as u64, plan.content);
                    world.areas[k].things.push(placed(t, p, c.level, &mut rng));
                }
            }
        }
    }
}

/// Fills the places below with those they asked for.
pub fn haunt(plan: &Plan, deep: &Deep, cast: &mut Cast, world: &mut World) {
    let content = plan.content;
    let root = plan.rng.fork("haunt");
    // All of one place that are wanted alike are of a few kinds.
    // Share designs between rooms of similar strength. A deep room must
    // never raise every encounter of the same theme to its own strength.
    let mut groups: BTreeMap<(usize, Role, Vec<String>, u8), Vec<&Slot>> = BTreeMap::new();
    // Check the finished floor. A paved accent or a path may differ from
    // the room's main material. Keep every encounter and its signal.
    let mut known = Vec::new();
    for (index, (i, s)) in deep.slots.iter().enumerate() {
        let dig = soil(content, &world.areas[s.area as usize], s.at);
        if let Some(g) = &s.who
            && (dig || !life::burrows(&g.words))
        {
            known.push((index, s, g));
            continue;
        }
        let mut wants = s.wants.clone();
        if !dig {
            wants.push("hard".into());
        }
        groups
            .entry((*i, s.rank, wants, (s.strength * 5.).round() as u8))
            .or_default()
            .push(s);
    }
    let list: Vec<_> = groups.into_iter().collect();
    let made: Vec<Vec<Species>> = land::par::map(list.len(), |n| {
        let ((i, rank, wants, _), slots) = &list[n];
        let d = &plan.delves[*i];
        let mut tags = wants.clone();
        tags.extend(content.places[d.place].tags.iter().map(|t| t.0.clone()));
        tags.extend(d.tags.iter().filter(|t| *t != "open").cloned());
        // Each kind by its own chance: not all in a black hall are black.
        let mut chance = root.fork("tier").nth(n as u64);
        let tier = plan.hard(d).and_then(|h| content.tier(h, &mut chance));
        tags.extend(tier.map(|t| content.tiers.name(t).to_owned()));
        let strong = slots.iter().map(|s| s.strength).sum::<f32>() / slots.len() as f32;
        let c = Circumstances {
            tags,
            rank: *rank,
            threat: strong,
            ..Circumstances::default()
        };
        let seed = root.nth(n as u64).next_u64();
        let many = if matches!(rank, Role::Boss | Role::Miniboss) {
            1.0
        } else {
            (slots.len() as f64 / 5.0).clamp(1.0, 3.0)
        };
        life::region(&c, many, seed, content)
    });
    for (n, ((_, rank, _, _), slots)) in list.iter().enumerate() {
        for (k, s) in slots.iter().enumerate() {
            let mut rng = root.fork("one").nth(n as u64).nth(k as u64);
            // Those that wait together are of a kind.
            let mut pack = root.fork("pack").nth(n as u64).nth(u64::from(s.node));
            let Some(who) = pack.pick(&made[n]) else {
                continue;
            };
            let lord = matches!(rank, Role::Boss | Role::Miniboss);
            let member = if lord {
                0
            } else {
                cast.member(who, &mut rng, content)
            };
            let t = cast.one(who, member, content);
            wait(t, s, world, &mut rng);
        }
    }
    for (i, s, g) in known {
        if let Some(who) = Species::of(g, content) {
            let t = cast.one(&who, 0, content);
            wait(t, s, world, &mut root.fork("lord").nth(i as u64));
        }
    }
}

/// Puts somebody where they are waited for.
fn wait(thing: u16, s: &Slot, world: &mut World, rng: &mut Rng) {
    let area = &mut world.areas[s.area as usize];
    let level = area.tile(s.at).map_or(0, |t| t.cells[2].level);
    let mut p = placed(thing, s.at, level, rng);
    p.role = s.signal;
    if matches!(s.rank, Role::Boss | Role::Miniboss) {
        p.facing = Dir8::S;
    }
    area.things.push(p);
}
