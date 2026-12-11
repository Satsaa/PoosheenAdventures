//! scratch (not committed): water tiles standing over the land beside them
fn main() {
    if std::env::var("SMALL").is_ok() { pcore::settings::use_small_defaults(); }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (a, b): (usize, usize) = (args[0].parse().unwrap(), args[1].parse().unwrap());
    let show = std::env::var("SHOW").is_ok();
    let mut total = 0;
    for s in a..b {
        let seed = format!("render{s}");
        let w = gen::index::generate_world(&seed, Some(&canon::serde_json::json!({}))).unwrap();
        for d in &w.dims {
            let n = d.w * d.h;
            let lift = |i: usize| shape::shape::lift_at(d, i);
            let liquid = |i: usize| content::tile(d.ground[i]).liquid;
            for i in 0..n {
                if !liquid(i) {
                    continue;
                }
                let x = i % d.w;
                for j in [if x > 0 { i.wrapping_sub(1) } else { usize::MAX }, if x + 1 < d.w { i + 1 } else { usize::MAX }, i.wrapping_sub(d.w), i + d.w] {
                    if j >= n || liquid(j) || d.ground[j] == content::T::VOID {
                        continue;
                    }
                    if lift(j) < lift(i) {
                        total += 1;
                        println!("{seed} {} water {},{} e{} / land {},{} g{} e{} solid {}", d.name, x, i / d.w, d.elev[i], j % d.w, j / d.w, d.ground[j], d.elev[j], d.solid[j]);
                        if show {
                            for o in d.objects.iter().filter(|o| (o.x as usize).abs_diff(x) <= 3 && (o.y as usize).abs_diff(i / d.w) <= 3) { println!("  obj {:?} {} at {},{} style {:?}", o.kind, o.label, o.x, o.y, o.style); }
                            let (cx, cy) = (x as i64, (i / d.w) as i64);
                            for y in cy - 4..=cy + 4 {
                                let row: String = (cx - 8..=cx + 8)
                                    .map(|xx| {
                                        if xx < 0 || y < 0 || xx >= d.w as i64 || y >= d.h as i64 {
                                            return ' ';
                                        }
                                        let k = y as usize * d.w + xx as usize;
                                        let e = char::from_digit(d.elev[k].rem_euclid(10) as u32, 10).unwrap();
                                        if liquid(k) { ['~', 'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i'][d.elev[k].rem_euclid(10) as usize] } else if d.solid[k] != 0 { ['#', 'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I'][d.elev[k].rem_euclid(10) as usize] } else { e }
                                    })
                                    .collect();
                                println!("   {y:3} {row}");
                            }
                        }
                    }
                }
            }
        }
    }
    println!("total {total}");
}
