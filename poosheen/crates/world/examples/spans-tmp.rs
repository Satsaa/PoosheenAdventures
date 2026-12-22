use core_::{Dir8, Form, Point, Tri};
use content::{Content, Ref, Stands};
use pa_world::{Neighbours, Settings, make};
fn dot(x: i32, y: i32, d: Dir8) -> i32 { let (a, b) = d.delta(); x * a + y * b }
fn main() {
    let content = Content::embedded().unwrap_or_else(|_| panic!());
    let n: Vec<u64> = std::env::args().skip(1).map(|a| a.parse().unwrap()).collect();
    for seed in n[0]..n[1] {
        let s = Settings { land: land::Settings::sized(480, 360), ..Settings::default() };
        let made = make(seed, s, &content, &Neighbours::default(), &mut |_, _| true).unwrap();
        let a = &made.world.areas[0];
        let mut all = 0;
        for t in &a.things {
            if content.grown_of(t.thing).is_some() { continue; }
            let k = &content.things[Ref::new(t.thing)];
            if !matches!(k.stands, Stands::Across | Stands::Up) { continue; }
            all += 1;
            let s = town::Strip::of(t);
            let far = s.long + s.wide + 2;
            let mut ends = [Vec::new(), Vec::new()];
            let mut mid = Vec::new();
            for y in -far..=far { for x in -far..=far { for tri in Tri::ALL {
                let (mx, my) = match tri { Tri::N => (3, 1), Tri::E => (5, 3), Tri::S => (3, 5), Tri::W => (1, 3) };
                let (mx, my) = (6 * x + mx, 6 * y + my);
                let (u, c) = (dot(mx, my, s.facing), dot(mx, my, s.facing.turn(2)));
                if !(0..6 * s.wide).contains(&c) { continue; }
                let cell = a.cell(Point::new(s.from.x + x, s.from.y + y), tri).map(|c| (matches!(c.form, Form::Floor), c.level));
                if (-6..0).contains(&u) { ends[0].push(cell); }
                if (6 * s.long..6 * s.long + 6).contains(&u) { ends[1].push(cell); }
                if (0..6 * s.long).contains(&u) { mid.push(cell); }
            }}}
            let ok = |e: &Vec<Option<(bool, i8)>>| e.iter().all(|c| c.is_some_and(|c| c.0 && Some(c) == e[0]));
            if !ok(&ends[0]) || !ok(&ends[1]) {
                println!("seed {seed}: {} at {:?} span {:?} facing {:?} level {} ends {} {}", k.name, t.at, t.span, t.facing, t.level, ok(&ends[0]), ok(&ends[1]));
            }
        }
        println!("seed {seed}: {all}");
        for t in made.proof.troubles.iter() { println!("  ! {t}"); }
    }
}
