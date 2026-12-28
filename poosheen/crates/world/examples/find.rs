//! Where things of a kind stand: `cargo run -p pa_world --example find -- [seed=1] ladder-up giant-skull`, by the names
//! of their files, their tags or how they stand (`Up`, `Across`), and creatures by their plan. The folder
//! CONTENT names is read instead of the entries built in.

use content::{Content, Ref};
use pa_world::{Neighbours, Settings, make};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (set, words): (Vec<_>, Vec<_>) = args.iter().partition(|a| a.contains('='));
    let seed = set.iter().find_map(|a| a.strip_prefix("seed="));
    let seed = seed.map_or(1, |s| s.parse().expect("a number"));
    let content = std::env::var("CONTENT").map_or_else(
        |_| Content::embedded(),
        |f| Content::folder(std::path::Path::new(&f)),
    );
    let content = content.unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let made = make(
        seed,
        Settings::default(),
        &content,
        &Neighbours::default(),
        &mut |_, _| true,
    )
    .expect("nobody said to stop");
    for (area, a) in made.world.areas.iter().enumerate() {
        for p in &a.things {
            if let Some(g) = content.grown_of(p.thing) {
                let plan = content.plans.name(Ref::new(made.world.grown[g].plan));
                if words.iter().any(|w| plan == w.as_str()) {
                    println!("{plan} --area {area} --at {},{}", p.at.x, p.at.y);
                }
            }
            if usize::from(p.thing) >= content.things.len() {
                continue;
            }
            let own = Ref::new(p.thing);
            let (name, t) = (content.things.name(own), &content.things[own]);
            let stands = format!("{:?}", t.stands);
            let asked = |w: &&String| {
                name == w.as_str() || stands == w.as_str() || t.tags.iter().any(|t| t.0 == **w)
            };
            if words.iter().any(asked) {
                println!(
                    "{name} --area {area} --at {},{} {:?} {:?}",
                    p.at.x, p.at.y, p.facing, p.span
                );
            }
        }
    }
}
