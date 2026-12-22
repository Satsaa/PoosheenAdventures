//! Puzzle rooms as text: `cargo run -p pa_graph --example puzzles -- [first seed] [how many]`, each with its
//! solution, or `survey N` for how N of them turn out.

use content::Content;
use pa_graph::puzzle::Kit;
use std::collections::BTreeMap;
use std::time::Instant;

#[path = "shared/rooms.rs"]
mod rooms;
use rooms::{asked, text};

fn survey(kit: &Kit, content: &Content, many: u64) {
    let (mut made, mut worst, mut total) = (0, 0.0f64, 0.0);
    let mut twists: BTreeMap<String, u32> = BTreeMap::new();
    let mut things: BTreeMap<String, u32> = BTreeMap::new();
    let mut hard = Vec::new();
    let mut worths = Vec::new();
    for seed in 0..many {
        let (room, ask, rng) = asked(content, seed);
        let start = Instant::now();
        let p = kit.compose(&room, &ask, &rng);
        let took = start.elapsed().as_secs_f64() * 1e3;
        total += took;
        worst = worst.max(took);
        let Some(p) = p else { continue };
        made += 1;
        for t in &p.twists {
            *twists.entry(t.clone()).or_default() += 1;
        }
        let mut kinds: Vec<_> = p.parts.iter().map(|p| p.thing).collect();
        kinds.sort();
        kinds.dedup();
        for t in kinds {
            *things.entry(content.things[t].name.clone()).or_default() += 1;
        }
        if ask.difficulty > 0.3 {
            hard.push((p.proof.luck, p.proof.fooled, p.proof.steps));
        }
        worths.push(p.worth);
    }
    println!(
        "{made} of {many}, {:.1} ms each, {worst:.1} at worst",
        total / many as f64
    );
    let n = hard.len() as f32;
    println!(
        "above 0.3: luck over 0.1 in {:.0}%, obvious plan fails in {:.0}%, steps {:.1}",
        100.0 * hard.iter().filter(|h| h.0 > 0.1).count() as f32 / n,
        100.0 * hard.iter().filter(|h| h.1 > 0.3).count() as f32 / n,
        hard.iter().map(|h| h.2 as f32).sum::<f32>() / n
    );
    worths.sort_by(f32::total_cmp);
    let d: Vec<f32> = (1..10).map(|i| worths[i * worths.len() / 10]).collect();
    println!("worth {d:.1?}\n{twists:?}\n{things:?}");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize, or| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(or);
    let content = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let kit = Kit::new(&content);
    if args.first().is_some_and(|a| a == "survey") {
        return survey(&kit, &content, number(1, 500));
    }
    let first = number(0, 0);
    for seed in first..first + number(1, 16) {
        let (room, mut ask, rng) = asked(&content, seed);
        // Some tag to see more of.
        ask.theme.extend(args.get(2).map(|t| (t.clone(), 30.0)));
        match kit.compose(&room, &ask, &rng) {
            Some(p) => println!(
                "== {seed}, difficulty {:.2}\n{}",
                ask.difficulty,
                text(&p, &content)
            ),
            None => println!("== {seed}: nothing fits\n"),
        }
    }
}
