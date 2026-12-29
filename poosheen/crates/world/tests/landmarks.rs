//! Landmarks and names: nothing twice that should be there once, and doors that one can see and get to.

use content::{Content, Ref, Stands};
use pa_world::{Made, Neighbours, Settings, make};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

static CONTENT: LazyLock<Content> =
    LazyLock::new(|| Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n"))));

static WORLDS: LazyLock<Vec<Made<'static>>> = LazyLock::new(|| {
    let settings = Settings {
        land: land::Settings::sized(300, 220),
        ..Settings::default()
    };
    let one = |seed| {
        make(
            seed,
            settings,
            &CONTENT,
            &Neighbours::default(),
            &mut |_, _| true,
        )
    };
    [5, 9]
        .into_iter()
        .map(|s| one(s).expect("nobody said to stop"))
        .collect()
});

#[test]
fn no_name_is_given_twice() {
    for made in WORLDS.iter() {
        let mut names: Vec<&str> = made.facts.iter().map(|f| f.name.as_str()).collect();
        let areas = made.world.areas.iter();
        names.extend(areas.flat_map(|a| &a.regions).map(|r| r.name.as_str()));
        names.retain(|n| !n.is_empty());
        let mut seen = BTreeSet::new();
        for n in names {
            assert!(seen.insert(n.to_lowercase()), "\"{n}\" twice");
            assert!(!n.contains(['{', '}']), "\"{n}\" was never filled in");
        }
        for f in &made.facts {
            let own = !content::naming::repeats(&f.name);
            assert!(own, "\"{}\" says a thing twice", f.name);
        }
    }
}

#[test]
fn keepsakes_are_kept_once() {
    for made in WORLDS.iter() {
        let kept: BTreeSet<_> = CONTENT.scenes.iter().flat_map(|s| &s.2.keepsakes).collect();
        let mut seen: BTreeMap<_, u32> = BTreeMap::new();
        for t in &made.world.areas[0].things {
            if usize::from(t.thing) < CONTENT.things.len() {
                *seen.entry(Ref::new(t.thing)).or_default() += 1;
            }
        }
        let many: Vec<_> = kept
            .into_iter()
            .filter(|t| seen.get(*t).is_some_and(|n| *n > 1))
            .map(|t| CONTENT.things.name(*t))
            .collect();
        assert!(many.is_empty(), "more than one of {many:?}");
    }
}

/// Few of each, and many sorts: whoever has seen one landmark comes upon another next.
#[test]
fn landmarks_differ() {
    for made in WORLDS.iter() {
        let mut many: BTreeMap<u16, usize> = BTreeMap::new();
        for s in &made.staged {
            *many.entry(s.scene.index).or_default() += 1;
        }
        let all: usize = many.values().sum();
        assert!(many.len() * 5 >= all * 2, "{} sorts for {all}", many.len());
    }
}

/// A mouth in a cliff is no use with a stair built across it.
#[test]
fn nothing_is_built_over_a_way_in() {
    for made in WORLDS.iter() {
        let kind = |t: &core_::Placed| {
            let own = usize::from(t.thing) < CONTENT.things.len();
            own.then(|| &CONTENT.things[Ref::new(t.thing)])
        };
        let all = &made.world.areas[0].things;
        let of = |stands: Stands| {
            let such = move |t: &&core_::Placed| kind(t).is_some_and(|k| k.stands == stands);
            all.iter().filter(such)
        };
        let stairs: Vec<_> = of(Stands::Up).map(|t| t.at).collect();
        for t in of(Stands::Wall) {
            let clear = |dy| !stairs.contains(&core_::Point::new(t.at.x, t.at.y + dy));
            assert!(
                clear(0) && clear(1),
                "a stair over the way in at {:?}",
                t.at
            );
        }
    }
}

/// What is hard to get to is black more often than what is not. Where the odds come from is tested where themes are drawn.
#[test]
fn black_places_are_mostly_far_along_the_way() {
    // Of the easier half and the harder one: black ones, and all.
    let mut half = [(0, 0); 2];
    for made in WORLDS.iter() {
        for b in &made.deep.built {
            let Some(hard) = made.plan.hard(&made.plan.delves[b.delve]) else {
                continue;
            };
            let tags = &CONTENT.themes[b.theme].tags;
            let of = &mut half[usize::from(hard >= 0.5)];
            of.0 += i32::from(tags.iter().any(|t| t.0 == "black"));
            of.1 += 1;
        }
    }
    let [easy, late] = half;
    assert!(
        late.0 * easy.1 > 3 * easy.0 * late.1 && late.0 < late.1,
        "black: {easy:?} of the easy ones, {late:?} of the hard ones"
    );
}

#[test]
fn what_keeps_apart_has_nobody_of_its_kind_near() {
    for made in WORLDS.iter() {
        let spoken: BTreeSet<_> = made
            .deep
            .treasures
            .iter()
            .map(|t| (t.area, t.inside))
            .collect();
        for (a, area) in (0u32..).zip(&made.world.areas) {
            let mut seen: BTreeMap<u16, Vec<core_::Point>> = BTreeMap::new();
            for (n, t) in (0u32..).zip(&area.things) {
                if usize::from(t.thing) >= CONTENT.things.len() || spoken.contains(&(a, n)) {
                    continue;
                }
                let kind = &CONTENT.things[Ref::new(t.thing)];
                let Some(fits) = kind.fits.as_ref().filter(|_| t.role.is_none()) else {
                    continue;
                };
                let near = seen.entry(t.thing).or_default();
                for p in near.iter() {
                    let far = (p.x - t.at.x).abs().max((p.y - t.at.y).abs());
                    assert!(
                        far >= i32::from(fits.apart),
                        "two of \"{}\" at {p:?} in {}",
                        kind.name,
                        area.name
                    );
                }
                near.push(t.at);
            }
        }
    }
}
