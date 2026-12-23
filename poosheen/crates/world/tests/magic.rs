//! Magic in finished worlds.

use content::{Content, Ref};
use core_::Point;
use pa_world::{Made, Neighbours, Settings, make};
use std::sync::LazyLock;

static CONTENT: LazyLock<Content> =
    LazyLock::new(|| Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n"))));

static WORLDS: LazyLock<Vec<Made<'static>>> = LazyLock::new(|| {
    let of = |seed: u64| {
        let settings = Settings {
            land: land::Settings::sized(200, 150),
            ..Settings::default()
        };
        make(
            seed,
            settings,
            &CONTENT,
            &Neighbours::default(),
            &mut |_, _| true,
        )
        .unwrap()
    };
    std::thread::scope(|s| {
        let all: Vec<_> = (30..30 + core_::trials(8))
            .map(|n| s.spawn(move || of(n)))
            .collect();
        all.into_iter().map(|w| w.join().unwrap()).collect()
    })
});

fn apart(a: Point, b: Point) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

/// Magic is somewhere, not everywhere, and only where the country has it.
#[test]
fn magic_keeps_to_its_countries() {
    let (mut places, mut free) = (0, 0);
    for made in WORLDS.iter() {
        for f in &made.plan.fields {
            for t in f
                .area
                .things
                .iter()
                .filter(|t| usize::from(t.thing) < CONTENT.things.len())
            {
                let Some(a) = CONTENT.things[Ref::new(t.thing)].aura else {
                    continue;
                };
                // Lines may cross a border on their way from one place to the next.
                let near = (-14..=14).any(|y| {
                    (-14..=14).any(|x| f.magic_at(Point::new(t.at.x + x, t.at.y + y)) == Some(a.of))
                });
                let line = CONTENT
                    .scenes
                    .iter()
                    .any(|(.., s)| s.line.is_some_and(|l| l.of.index == t.thing));
                assert!(
                    near || line,
                    "{} at {:?}",
                    CONTENT.things[Ref::new(t.thing)].name,
                    t.at
                );
                places += 1;
            }
            free += f.magic.iter().filter(|m| m.is_none()).count();
        }
    }
    assert!(places > 0 && free > 0);
}

/// Whoever follows a line comes to one of the places it belongs to.
#[test]
fn lines_lead_somewhere() {
    for made in WORLDS.iter() {
        for (k, f) in made.plan.fields.iter().enumerate() {
            for (r, _, s) in CONTENT.scenes.iter() {
                let Some(line) = s.line else { continue };
                let same = |r: Ref<content::Scene>| {
                    CONTENT.scenes[r].line.is_some_and(|l| l.of == line.of)
                };
                let ends: Vec<Point> = made
                    .staged
                    .iter()
                    .filter(|s| s.field == k && same(s.scene))
                    .map(|s| s.at)
                    .collect();
                for t in f.area.things.iter().filter(|t| t.thing == line.of.index) {
                    let far = ends.iter().map(|e| apart(*e, t.at)).min();
                    assert!(
                        far.is_some_and(|d| d <= i32::from(line.far)),
                        "{} at {:?}",
                        CONTENT.scenes.name(r),
                        t.at
                    );
                }
            }
        }
    }
}
