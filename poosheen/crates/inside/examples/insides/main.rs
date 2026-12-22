//! Pictures and words about places that were built, to be looked at.
//!
//! `insides [brief,...|all] [seeds, as 3 or 4..9] [--out folder] [--text]`

mod briefs;
mod draw;

use content::Content;
use std::path::PathBuf;
use std::time::Instant;

fn main() {
    let content = Content::embedded().unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let mut names: Vec<String> = briefs::ALL.map(String::from).to_vec();
    let mut seeds = 0..3;
    for a in std::env::args().skip(1) {
        if let Some((x, y)) = a.split_once("..") {
            seeds = x.parse().unwrap_or(0)..y.parse().unwrap_or(1);
        } else if a != "all" && !a.starts_with("--") && !a.contains('/') {
            names = a.split(',').map(String::from).collect();
        }
    }
    let out = std::env::args()
        .skip_while(|a| a != "--out")
        .nth(1)
        .map_or(PathBuf::from("out/inside"), PathBuf::from);
    let text = std::env::args().any(|a| a == "--text");
    let mut studio = draw::Studio::new(&content, 16);
    std::fs::create_dir_all(&out).expect("a folder for the pictures");
    let brief_only = std::env::args().any(|a| a == "--short");
    for name in &names {
        for seed in seeds.clone() {
            let brief = briefs::brief(&content, name, seed);
            let start = Instant::now();
            let (inside, plan) = pa_inside::build_with_plan(&brief, &content, seed);
            let ms = start.elapsed().as_secs_f64() * 1e3;
            if brief_only {
                println!(
                    "{name} {seed}: {} rooms, {} floors, {} riddles, {ms:.1} ms, idea {}, {:?}",
                    inside.rooms.len(),
                    inside.areas.len(),
                    inside.riddles.len(),
                    content.ideas.name(inside.idea),
                    inside.verdict.troubles
                );
            } else {
                if !text {
                    for k in 0..inside.areas.len() {
                        let file =
                            |what: &str| out.join(format!("{name}-{seed}-{}{what}.png", k + 1));
                        studio.draw(&inside, k).save(&file(""));
                        draw::plan(&content, &brief, &inside, k).save(&file("-plan"));
                    }
                }
                println!("== {name} {seed}, {ms:.1} ms");
                println!("{}", inside.describe(&brief, &content, &plan));
            }
        }
    }
}
