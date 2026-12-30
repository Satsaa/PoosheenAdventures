//! From a design to a creature.

use crate::body::{Body, HIDDEN, UPPER};
use crate::creature::{Chosen, Creature, Going, Stage, Strike};
use crate::design::{Design, choose};
use crate::motion::{Clips, For, Shape, pace, stride};
use crate::species::Species;
use content::creature::{Act, Attack, Feature, Moves, Phase, Showdown, Strikes};
use content::formula::{Scope, Word};
use content::model::{Build, Clip, Form, Grain};
use content::{Content, Kind, Light, Ref, Role};
use core_::Rng;
use std::collections::BTreeSet;

pub fn grow(of: &Species, member: u64, content: &Content) -> Creature {
    let design = Design::new(of, member, content);
    let plan = &content.plans[of.plan];
    let way = &content.ways[of.way];
    let breed = of.breed.map(|b| &content.breeds[b]);
    let variant = of.variant.map(|v| &content.variants[v]);
    let showdown = of.showdown.map(|s| &content.showdowns[s]);
    let kit = design.kit.map(|k| &content.kits[k]);
    let species = design.species();
    let own = design.member();
    let coat = design.coat;

    let mut scope = Scope::default();
    let rank = match of.rank {
        Role::Critter => 0.0,
        Role::Miniboss => 2.0,
        Role::Boss => 3.0,
        _ => 1.0,
    };
    scope.set("rank", rank);
    scope.set("threat", of.threat);
    let mut body = Body::new(design, scope);
    let upper = of.upper(content).map(|p| &content.plans[p]);
    let sham = of.sham(content);
    body.plan(plan, upper, sham);

    // How big.
    let reach = art::measure(&body.model);
    let (tall, wide) = (-reach[1], reach[2] - reach[0]);
    body.scope.set("tall", tall);
    body.scope.set("wide", wide);
    let between = |(a, b): (f32, f32), name: &str| a + (b - a) * species.fork(name).unit() as f32;
    let size = match (showdown, sham) {
        (Some(s), _) => {
            let ranked = if of.rank == Role::Boss { 1.0 } else { 0.55 };
            between(s.tall, "tall") * ranked / tall.max(wide * 0.62).max(0.1)
        }
        // Whoever passes for a thing is as large as that.
        (None, Some(s)) => content.models[s.thing].size,
        (None, None) => {
            let ranked = match of.rank {
                Role::Critter => 0.62,
                Role::Enemy => 0.85 + 0.34 * of.threat,
                _ => 0.94 + 0.16 * of.threat,
            };
            let bred = breed.map_or(1.0, |b| between(b.size, "bred"));
            between(plan.size, "size") * between(way.size, "way-size") * ranked * bred
        }
    };
    let own_size = variant.map_or(1.0, |v| v.size)
        * kit.map_or(1.0, |k| k.size)
        * (1.0 + own.fork("size").normal().clamp(-2.0, 2.0) as f32 * 0.045);
    let size = if sham.is_some() {
        size
    } else {
        size * own_size
    };
    body.model.size = size;
    let grown = body.horns(size);
    refine(&mut body, 0, size);
    body.model.parts.extend(grown);

    // What it does.
    let mut rng = species.fork("gait");
    let gait = breed.and_then(|b| b.gait).or_else(|| {
        choose(
            of.asks,
            &content.gaits,
            &body.design.words,
            &mut rng,
            |r, g| {
                let own = plan.gaits.iter().find(|q| q.0 == r)?;
                Some((&g.fit, f64::from(own.1)))
            },
        )
    });
    let gait = gait.unwrap_or(plan.gaits[0].0);
    let mut seen = vec![Chosen::within(gait, "walk")];
    let gait = &content.gaits[gait];
    body.design.words.all(&gait.words);
    let roles: BTreeSet<u64> = body.joints.iter().map(|j| j.role).collect();
    let attacks = attacks(of, &body, &roles, content);
    let named: BTreeSet<&Word> = content.acts.iter().flat_map(|(.., a)| &a.clips).collect();
    let mut acts: Vec<(&Word, &Act)> = Vec::new();
    for clip in named {
        let mut rng = species.fork("act").fork(&clip.text);
        let main = choose(
            of.asks,
            &content.acts,
            &body.design.words,
            &mut rng,
            |_, a| (!a.layer && a.clips.contains(clip)).then_some((&a.fit, 1.0)),
        );
        seen.extend(main.map(|a| Chosen::within(a, &clip.text)));
        acts.extend(main.map(|a| (clip, &content.acts[a])));
        for (r, name, a) in content
            .acts
            .iter()
            .filter(|(.., a)| a.layer && a.clips.contains(clip))
        {
            // The same layer on every clip it is for, or on none.
            let p = body.design.words.weigh(&a.fit);
            let wanted = of.asks.of::<Act>().any(|a| a == r) && body.design.words.allows(&a.fit);
            if species.fork("layer").fork(name).chance(p) || wanted {
                seen.push(Chosen::within(r, &clip.text));
                acts.push((clip, a));
            }
        }
    }
    let parts = body.model.parts.len();
    let mut brought: Vec<*const Act> = Vec::new();
    for (n, (_, a)) in acts.iter().enumerate() {
        if !brought.contains(&std::ptr::from_ref(*a)) {
            brought.push(*a);
            body.bring(&a.adds, &format!("act{n}."));
        }
    }
    for (n, a) in attacks.iter().enumerate() {
        body.bring(&content.attacks[*a].adds, &format!("hit{n}."));
    }
    if matches!(of.rank, Role::Miniboss | Role::Boss) {
        // All choices are made, so what it gets here changes nothing else about it.
        let weak = showdown
            .iter()
            .flat_map(|s| s.phases.iter().flat_map(|p| &p.weak));
        let spared: Vec<u64> = weak.chain(&way.weakness.at).map(|w| w.key).collect();
        let skins = body.model.skins.len();
        let phases = || showdown.iter().flat_map(|s| s.phases.iter());
        // What is there from the start has to be seen from the start.
        let first = phases().take(1).flat_map(|p| &p.bares);
        let first: Vec<u64> = first.map(|w| w.key).collect();
        let later = phases().skip(1).flat_map(|p| &p.bares).map(|w| w.key);
        let later: Vec<u64> = later.filter(|w| !first.contains(w)).collect();
        body.detail(size, parts, &spared, &later);
        refine(&mut body, skins, size);
    }

    // How it moves.
    body.fists();
    body.scope.set("knees", f32::from(u8::from(body.kneed())));
    let layers = |clip: &str| -> Vec<&Act> {
        let key = Word::key(clip);
        acts.iter()
            .filter(|(w, a)| w.key == key && a.layer)
            .map(|(_, a)| *a)
            .collect()
    };
    let faster = way.speed * variant.map_or(1.0, |v| v.speed) * kit.map_or(1.0, |_| 1.0);
    let mut steps = stride(gait, &body.scope);
    let frames = f32::from(gait.frames);
    if gait.moves == Moves::Walks {
        // Whole pixels for each drawing, so that a foot stays on one.
        let each = steps.length * size / frames * 32.0;
        steps.length = each.round().max(1.0) * frames / 32.0 / size;
    }
    let walk = Shape {
        // Longer legs swing slower, as pendulums do.
        seconds: gait.seconds.of(&body.scope) * libm::sqrtf(size) / faster.max(0.1),
        frames: gait.frames,
        once: false,
        sunk: gait.sunk,
        from: 0.0,
        to: 1.0,
    };
    body.scope.set("stride", steps.length);
    let mut clips: Vec<(String, Clip)> = Vec::new();
    {
        let mut c = Clips::new(body.joints.len());
        c.walk(&body, steps, walk);
        c.lay(&mut body, &gait.tracks, walk, For::Going);
        c.want(&mut body, &gait.goals, walk);
        for a in layers("walk") {
            c.lay(&mut body, &a.tracks, walk, For::Going);
            c.want(&mut body, &a.goals, walk);
        }
        clips.push(("walk".into(), c.finish(&body, walk)));
    }
    for (clip, a) in acts.iter().filter(|(_, a)| !a.layer) {
        let shape = Shape {
            seconds: a.seconds,
            frames: a.frames,
            once: a.once,
            sunk: a.sunk,
            from: 0.0,
            to: 1.0,
        };
        let mut c = Clips::new(body.joints.len());
        c.lay(&mut body, &a.tracks, shape, For::Going);
        c.want(&mut body, &a.goals, shape);
        for a in layers(&clip.text) {
            c.lay(&mut body, &a.tracks, shape, For::Going);
            c.want(&mut body, &a.goals, shape);
        }
        clips.push((clip.text.clone(), c.finish(&body, shape)));
    }
    let mut strikes = Vec::new();
    for (n, r) in attacks.iter().enumerate() {
        let a = &content.attacks[*r];
        let end = if n == 0 {
            String::new()
        } else {
            format!("-{}", n + 1)
        };
        let seconds = [a.seconds.0, a.seconds.1, a.seconds.2];
        let frames = [a.frames.0, a.frames.1, a.frames.2];
        let names = ["windup", "attack", "recover"].map(|w| format!("{w}{end}"));
        let own = Word::key(content.attacks.name(*r));
        let is = |w: &Word| w.key == own || a.words.iter().any(|o| o.key == w.key);
        let over = content.acts.iter().filter(|(.., l)| l.over.iter().any(is));
        let over = over.filter(|(_, name, l)| {
            let p = body.design.words.weigh(&l.fit);
            species.fork("layer").fork(name).chance(p)
        });
        let over: Vec<(Ref<Act>, &Act)> = over.map(|(r, _, l)| (r, l)).collect();
        seen.extend(over.iter().map(|(r, _)| Chosen::within(*r, &names[1])));
        let start = |k: usize| match k {
            0 => 0.0,
            _ => k as f32 + 1.0 / f32::from(frames[k]),
        };
        let moments = names.iter().enumerate();
        body.moments = moments
            .map(|(k, n)| (n.clone(), start(k), k as f32 + 1.0, frames[k]))
            .collect();
        for (k, name) in names.iter().enumerate() {
            // The last drawing of one is not the first of the next: that would be a moment of standing still.
            let from = if k == 0 {
                0.0
            } else {
                1.0 / f32::from(frames[k])
            };
            let shape = Shape {
                // Great ones are slower, and warn longer.
                seconds: seconds[k] * (1.0 + 0.18 * (rank - 1.0).max(0.0)),
                frames: frames[k],
                once: true,
                sunk: over.iter().any(|(_, l)| l.sunk),
                from: k as f32 + from,
                to: k as f32 + 1.0,
            };
            let mut c = Clips::new(body.joints.len());
            c.lay(&mut body, &a.tracks, shape, For::Fighting);
            // Of two that want something of one hand the later has it.
            for l in layers("attack") {
                c.lay(&mut body, &l.tracks, shape, For::Fighting);
                c.want(&mut body, &l.goals, shape);
            }
            c.want(&mut body, &a.goals, shape);
            for (_, l) in &over {
                c.lay(&mut body, &l.tracks, shape, For::Fighting);
                c.want(&mut body, &l.goals, shape);
            }
            let mut clip = c.finish(&body, shape);
            clip.loose = a.loose.iter().any(|w| body.design.words.has(w));
            clips.push((name.clone(), clip));
        }
        let [windup, clip, recover] = names;
        seen.push(Chosen::within(*r, &clip));
        strikes.push(Strike {
            of: *r,
            name: a.name.clone(),
            hits: sized(a.strikes, size),
            windup,
            clip,
            recover,
            hurts: (f32::from(a.hurts) * (0.7 + 0.4 * rank + of.threat * 0.8))
                .round()
                .max(1.0) as u8,
            rests: a.rests,
            shot: None,
        });
    }
    body.model.clips.extend(clips);
    let stage = showdown.map(|s| stage(s, &mut body, &attacks, content));

    let mut model = std::mem::take(&mut body.model);
    let going = Going {
        moves: gait.moves,
        speed: steps.length * size / walk.seconds,
        stride: steps.length * size,
        pace: pace(gait, &mut body.scope),
    };
    let weight = match (of.rank, size) {
        (Role::Critter, _) => 1,
        (Role::Miniboss | Role::Boss, _) => 3,
        _ => plan.weight,
    };
    let hearts = [
        2.0,
        6.0 + 14.0 * of.threat,
        40.0 + 40.0 * of.threat,
        110.0 + 120.0 * of.threat,
    ][rank as usize]
        * [0.6, 1.0, 1.5][usize::from(plan.weight.clamp(1, 3)) - 1];
    let mut drops: Vec<String> = way.drops.iter().map(|w| w.0.clone()).collect();
    if let Some(b) = breed {
        drops.splice(0..0, b.drops.iter().map(|w| w.0.clone()));
    }
    let mut says: Vec<String> = kit.map_or_else(Vec::new, |k| k.says.clone());
    says.extend(breed.into_iter().flat_map(|b| b.says.iter().cloned()));
    let light = body
        .lights
        .iter()
        .max_by(|a, b| a.reach.total_cmp(&b.reach))
        .copied();
    let light = if matches!(of.rank, Role::Miniboss | Role::Boss) {
        let glare = body.design.ramp(&Word::new("glare"));
        aglow(light, tall * size, glare.map(|r| &content.ramps[r]))
    } else {
        light
    };
    let name = name(of, &body, coat, own, content);

    // What it sends flying wears the same colors.
    let names: Vec<_> = attacks.iter().map(|a| &content.attacks[*a]).collect();
    let mut from = std::mem::take(&mut body.design.from);
    // What lies over clips it does not have is not seen.
    let shoots = names.iter().any(|a| a.shot.is_some());
    from.extend(seen.into_iter().filter(|c| {
        let clip = c.clip.as_ref();
        clip.is_none_or(|c| model.clips.contains_key(c) || c == "shot" && shoots)
    }));
    let mut words = of.words.clone();
    // Whoever got wings has them, whatever its species was like before.
    for f in from.iter().filter(|c| c.folder == Feature::FOLDER) {
        words.all(&content.features[Ref::new(f.entry)].words);
    }
    if let Some(c) = coat {
        words.all(&c.words);
    }
    for a in &attacks {
        words.all(&content.attacks[*a].words);
    }
    words.add(going.moves.word());
    words.add(way.temper.word());
    let Body {
        mut design,
        mut scope,
        ..
    } = body;
    for (s, a) in strikes.iter_mut().zip(names) {
        if let Some(sketch) = &a.shot {
            let (d, sc, m) = shot(design, scope, sketch, size, content);
            (design, scope) = (d, sc);
            s.shot = Some(m);
        }
    }
    model.size = size;
    Creature {
        name,
        about: showdown.map_or_else(
            || breed.map_or_else(|| way.about.clone(), |b| b.about.clone()),
            |s| s.about.clone(),
        ),
        girth: wide * 0.36 * size,
        tall: tall * size,
        model,
        rank: of.rank,
        weight,
        hearts: hearts.round() as u16,
        going,
        senses: way.senses,
        temper: way.temper,
        group: if showdown.is_some() {
            (1, 1)
        } else {
            way.group
        },
        strikes,
        weakness: way.weakness.clone(),
        drops,
        light,
        says,
        stage,
        from,
        words,
    }
}

/// The light of a great one: from the middle of its body and as far as that is large, so that its shape and its face
/// are seen in the darkest hall. One that carries none has that of its glare.
fn aglow(own: Option<Light>, tall: f32, glare: Option<&content::Ramp>) -> Option<Light> {
    let from = |r: &content::Ramp| Light {
        color: r.steps[(r.steps.len() / 2 + 1).min(r.steps.len() - 1)],
        reach: 0.0,
        height: 0.0,
        power: 0.75,
        flicker: 0.12,
        dusk: false,
        ends: false,
    };
    let l = own.or_else(|| glare.map(from))?;
    Some(Light {
        height: tall * 0.55,
        reach: l.reach.max(1.6 + tall * 0.9),
        ..l
    })
}

fn shot<'a>(
    design: Design<'a>,
    scope: Scope,
    sketch: &'a content::creature::Sketch,
    size: f32,
    content: &'a Content,
) -> (Design<'a>, Scope, content::Model) {
    let mut body = Body::new(design, scope);
    body.body(sketch);
    let shape = Shape {
        seconds: 0.4,
        frames: 4,
        once: false,
        sunk: false,
        from: 0.0,
        to: 1.0,
    };
    let mut c = Clips::new(body.joints.len());
    let key = Word::key("shot");
    for (.., a) in content
        .acts
        .iter()
        .filter(|(.., a)| a.clips.iter().any(|w| w.key == key))
    {
        c.lay(&mut body, &a.tracks, shape, For::Going);
        c.want(&mut body, &a.goals, shape);
    }
    let clip = c.finish(&body, shape);
    body.model.clips.insert("idle".into(), clip);
    body.model.size = libm::powf(size, 0.7);
    (body.design, body.scope, body.model)
}

/// Hair and scales do not grow as much as who wears them. For the skins from the `first` on.
fn refine(body: &mut Body<'_>, first: usize, size: f32) {
    if size > 1.3 {
        let less = 1.0 / libm::powf(size, 0.65);
        let skins = body.model.skins[first..].iter_mut();
        for g in skins.filter_map(|s| s.grain.as_mut()) {
            *g = finer(*g, less);
        }
    }
}

const fn finer(g: Grain, by: f32) -> Grain {
    match g {
        Grain::Fur(s) => Grain::Fur(s * by),
        Grain::Scales(s) => Grain::Scales(s * by),
        Grain::Wood(s) => Grain::Wood(s * by),
        Grain::Rock(s) => Grain::Rock(s * by),
        Grain::Weave(s) => Grain::Weave(s * by),
        Grain::Planks(s) => Grain::Planks(s * by),
        Grain::Leaves(s) => Grain::Leaves(s * by),
        Grain::Hammered(s) => Grain::Hammered(s * by),
        Grain::Folded(s) => Grain::Folded(s * by),
        Grain::Facets(s) => Grain::Facets(s * by),
        Grain::Leather(s) => Grain::Leather(s * by),
    }
}

fn attacks(
    of: &Species,
    body: &Body<'_>,
    roles: &BTreeSet<u64>,
    content: &Content,
) -> Vec<Ref<Attack>> {
    if matches!(of.rank, Role::Folk | Role::Hero) {
        return Vec::new();
    }
    let settled = of.breed.map_or(&[][..], |b| &content.breeds[b].attacks);
    let mut rng = body.design.species().fork("attacks");
    let (lo, hi) = content.ways[of.way].attacks;
    let more = match of.rank {
        Role::Miniboss => 1,
        Role::Boss => 3,
        _ => 0,
    };
    let many = usize::from(lo) + rng.below(usize::from(hi.saturating_sub(lo)) + 1) + more;
    // What a phase is about, it can do.
    let phases = of
        .showdown
        .map_or(&[][..], |s| &content.showdowns[s].phases);
    // Whoever is an enemy can do something about it.
    let many = many.max(usize::from(of.rank == Role::Enemy && of.breed.is_none()));
    let mut out: Vec<Ref<Attack>> = settled.to_vec();
    if let Some(k) = body.design.kit {
        for &attack in &content.kits[k].attacks {
            if !out.contains(&attack) {
                out.push(attack);
            }
        }
    }
    let words = &body.design.words;
    let can = |a: &Attack| a.with.is_empty() || a.with.iter().any(|w| roles.contains(&w.key));
    while out.len() < many {
        let next = choose(of.asks, &content.attacks, words, &mut rng, |r, a| {
            let wanted = phases.iter().any(|p| names(p, r, content));
            (can(a) && !out.contains(&r)).then_some((&a.fit, if wanted { 12.0 } else { 1.0 }))
        });
        match next {
            Some(a) => out.push(a),
            None => break,
        }
    }
    // And not only in some of them.
    for p in phases {
        if !out.iter().any(|a| names(p, *a, content)) {
            let next = choose(of.asks, &content.attacks, words, &mut rng, |r, a| {
                (can(a) && names(p, r, content)).then_some((&a.fit, 1.0))
            });
            out.extend(next);
        }
    }
    out
}

/// Whether a phase is about an attack.
fn names(p: &Phase, a: Ref<Attack>, content: &Content) -> bool {
    let name = Word::key(content.attacks.name(a));
    let own = &content.attacks[a].words;
    p.attacks
        .iter()
        .any(|w| w.key == name || own.iter().any(|o| o.key == w.key))
}

fn sized(s: Strikes, by: f32) -> Strikes {
    match s {
        Strikes::Reach { far, wide } => Strikes::Reach {
            far: far * by,
            wide: wide * by,
        },
        Strikes::Ring { far } => Strikes::Ring { far: far * by },
        Strikes::Grab { far } => Strikes::Grab { far: far * by },
        Strikes::Lunge { far } => Strikes::Lunge {
            far: far * libm::powf(by, 0.5),
        },
        s => s,
    }
}

/// Phases become forms: what is lost is hidden from then on, what is bared is hidden until then.
fn stage(s: &Showdown, body: &mut Body<'_>, attacks: &[Ref<Attack>], content: &Content) -> Stage {
    let with = |words: &[Word]| -> Vec<bool> {
        let mut on: Vec<bool> = Vec::with_capacity(body.joints.len());
        for (j, b) in body.joints.iter().zip(&body.model.bones) {
            let above = b
                .parent
                .as_ref()
                .and_then(|p| body.model.bones.iter().position(|q| q.name == *p));
            // What the upper half of a joined body wears is called as on any other.
            let own = b.name.strip_prefix(UPPER).unwrap_or(&b.name);
            let named = |w: &Word| w.key == j.role || w.text == own;
            on.push(words.iter().any(named) || above.is_some_and(|p| on[p]));
        }
        on
    };
    let mut lost = vec![false; body.joints.len()];
    let bared: Vec<Vec<bool>> = s.phases.iter().map(|p| with(&p.bares)).collect();
    let mut hidden: Vec<Vec<bool>> = Vec::new();
    for (n, p) in s.phases.iter().enumerate() {
        for (l, now) in lost.iter_mut().zip(with(&p.loses)) {
            *l |= now;
        }
        let covered =
            |b: usize| bared[n + 1..].iter().any(|v| v[b]) && !bared[..=n].iter().any(|v| v[b]);
        let out = bared[..=n].iter().flatten().any(|v| *v);
        let gone = |b: usize| out && body.joints[b].yields;
        hidden.push(
            (0..lost.len())
                .map(|b| lost[b] || covered(b) || gone(b))
                .collect(),
        );
    }
    let strikes = s.phases.iter().zip(&hidden).map(|(p, hidden)| {
        let left = |w: &Word| {
            let mut joints = body.joints.iter().zip(hidden);
            joints.any(|(j, h)| j.role == w.key && !h)
        };
        let can = |n: &usize| {
            let with = &content.attacks[attacks[*n]].with;
            with.is_empty() || with.iter().any(left)
        };
        let able: Vec<usize> = (0..attacks.len()).filter(can).collect();
        let named = able.iter().copied();
        let named: Vec<usize> = named.filter(|n| names(p, attacks[*n], content)).collect();
        if named.is_empty() { able } else { named }
    });
    let strikes = strikes.collect();
    let first = hidden[0].clone();
    for (b, h) in body.model.bones.iter_mut().zip(&first) {
        if *h {
            b.swell = b.swell.map(|v| v + HIDDEN);
        }
    }
    let mut forms = vec![None];
    for (n, h) in hidden.iter().enumerate().skip(1) {
        let bones: Vec<Build> = (0..h.len())
            .filter(|&b| h[b] != first[b])
            .map(|b| Build {
                bone: body.model.bones[b].name.clone(),
                swell: [if h[b] { HIDDEN } else { -HIDDEN }; 3],
                at: [0.0; 3],
            })
            .collect();
        let name = format!("phase-{}", n + 1);
        body.model
            .forms
            .insert(name.clone(), Form { size: 1.0, bones });
        forms.push(Some(name));
    }
    Stage {
        about: s.about.clone(),
        phases: s.phases.clone(),
        forms,
        strikes,
        arena: s.arena.clone(),
    }
}

fn name(
    of: &Species,
    body: &Body<'_>,
    coat: Option<&content::creature::Coat>,
    own: Rng,
    content: &Content,
) -> String {
    let species = body.design.species();
    let pick = |s: &[String], of: &str| species.fork("name").fork(of).pick(s).cloned();
    if of.rank == Role::Folk {
        return person(own.fork("somebody"));
    }
    let kind = of.breed.map_or_else(
        || {
            let sham = of.sham(content).map(|s| &s.nouns);
            let nouns = sham.unwrap_or(&content.plans[of.plan].nouns);
            let noun = pick(nouns, "noun").unwrap_or_default();
            // Named after what is most striking on it, or after its color.
            let color = coat.and_then(|c| pick(&c.names, "coat"));
            let mark = species
                .fork("name")
                .fork("mark")
                .pick(&body.names)
                .map(|s| (*s).to_owned());
            let first = if species.fork("name").chance(0.45) {
                mark.or(color)
            } else {
                color.or(mark)
            };
            first.map_or_else(|| noun.clone(), |f| format!("{f} {noun}"))
        },
        |b| {
            let kit = body
                .design
                .kit
                .map(|k| &content.kits[k].name)
                .filter(|name| !name.is_empty());
            let b = &content.breeds[b].name;
            kit.map_or_else(|| b.clone(), |k| format!("{b} {k}"))
        },
    );
    let varied = of
        .variant
        .and_then(|v| pick(&content.variants[v].names, "variant"));
    let kind = varied.map_or_else(|| kind.clone(), |v| format!("{v} {kind}"));
    let Some(s) = of.showdown else { return kind };
    let title = pick(&content.showdowns[s].titles, "title").unwrap_or_default();
    if of.breed.is_some() {
        return format!("{kind}, {title}");
    }
    format!("{} the {kind}, {title}", person(species.fork("champion")))
}

/// A name for somebody.
fn person(mut rng: Rng) -> String {
    const FIRST: [&str; 20] = [
        "B", "Br", "D", "F", "G", "Gr", "H", "K", "L", "M", "N", "P", "R", "S", "T", "Tr", "V",
        "W", "Z", "J",
    ];
    const VOWEL: [&str; 9] = ["a", "e", "i", "o", "u", "oo", "ee", "au", "y"];
    const MIDDLE: [&str; 14] = [
        "bb", "dd", "l", "ll", "m", "nk", "r", "rr", "sk", "tt", "zz", "mb", "ff", "n",
    ];
    const END: [&str; 12] = [
        "a", "o", "e", "us", "in", "ock", "el", "y", "ip", "um", "ert", "is",
    ];
    let mut one = |of: &[&'static str]| of[rng.below(of.len())];
    format!(
        "{}{}{}{}",
        one(&FIRST),
        one(&VOWEL),
        one(&MIDDLE),
        one(&END)
    )
}
