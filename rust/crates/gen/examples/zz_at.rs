//! scratch (not committed)
fn main() {
    if std::env::var("SMALL").is_ok() { pcore::settings::use_small_defaults(); }
    let a: Vec<String> = std::env::args().skip(1).collect();
    let w = gen::index::generate_world(&a[0], Some(&canon::serde_json::json!({}))).unwrap();
    let (x, y): (usize, usize) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    for d in w.dims.iter().filter(|d| d.name == a[1]) {
        println!("{} {}x{}", d.name, d.w, d.h);
        for yy in y.saturating_sub(4)..(y + 5).min(d.h) {
            let row: Vec<String> = (x.saturating_sub(5)..(x + 6).min(d.w))
                .map(|xx| {
                    let i = yy * d.w + xx;
                    format!("{:2}{}{}", d.ground[i], if d.solid[i] != 0 { '#' } else { '.' }, d.elev[i])
                })
                .collect();
            println!("{yy:3} {}", row.join(" "));
        }
        for o in d.objects.iter().filter(|o| (o.x as usize).abs_diff(x) <= 4 && (o.y as usize).abs_diff(y) <= 4) {
            println!("  obj {:?} {} at {},{}", o.kind, o.label, o.x, o.y);
        }
    }
}
