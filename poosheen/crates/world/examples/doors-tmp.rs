use core_::{Form, Point};
use content::Content;
use pa_world::{Neighbours, Settings, make};
use std::collections::*;
fn main() {
    let content = Content::embedded().unwrap_or_else(|_| panic!());
    let n: Vec<u64> = std::env::args().skip(1).map(|a| a.parse().unwrap()).collect();
    let mats: BTreeSet<u16> = content.roads.iter().map(|r| r.2.ground.index).collect();
    let mut sum: BTreeMap<(bool, String), usize> = BTreeMap::new();
    for seed in n[0]..n[1] {
        let s = Settings { land: land::Settings::sized(480, 360), ..Settings::default() };
        let made = make(seed, s, &content, &Neighbours::default(), &mut |_, _| true).unwrap();
        let a = &made.world.areas[0];
        let road = |p: Point| a.tile(p).map_or(0, |t| t.cells.iter().filter(|c| matches!(c.form, Form::Floor) && mats.contains(&c.material)).count());
        for (i, d) in made.plan.delves.iter().enumerate().filter(|d| !d.1.secret) {
            let home = made.plan.homes.iter().any(|h| h.0 == i);
            for s in d.sites.iter().filter(|s| s.field == 0) {
                let at = road(s.front);
                let near = (1..6).find(|r| (-r..=*r).any(|y: i32| (-r..=*r).any(|x: i32| x.abs().max(y.abs()) == *r && road(Point::new(s.front.x + x, s.front.y + y)) > 0)));
                let key = if at == 4 { "whole".into() } else { format!("{at} of 4, next {near:?}, needs {}", !s.needs.is_empty()) };
                if at != 4 && near.is_some_and(|n| n < 4) { println!("seed {seed} home {home} {key} {},{} {}", s.front.x, s.front.y, content.places[d.place].name); }
                *sum.entry((home, key)).or_default() += 1;
            }
        }
    }
    println!("{sum:#?}");
}
