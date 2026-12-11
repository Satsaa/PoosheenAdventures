//! scratch (not committed)
use pcore::types::DimKind;
fn main() {
    let a: Vec<usize> = std::env::args().skip(2).map(|s| s.parse().unwrap()).collect();
    let seed = std::env::args().nth(1).unwrap();
    let w = gen::index::generate_world(&seed, None).unwrap();
    let d = w.dims.iter().find(|d| d.kind == DimKind::Overworld).unwrap();
    for y in a[1]..=a[3] {
        let row: String = (a[0]..=a[2])
            .map(|x| {
                let i = y * d.w + x;
                if content::is_stairs(d.ground[i]) { 'S' } else if content::tile(d.ground[i]).liquid { '~' } else if d.solid[i] != 0 { '#' } else { char::from_digit((d.elev[i].rem_euclid(10)) as u32, 10).unwrap() }
            })
            .collect();
        println!("{y:3} {row}");
    }
    if let (Ok(x), Ok(y)) = (std::env::var("AT_X"), std::env::var("AT_Y")) {
        let (x, y): (usize, usize) = (x.parse().unwrap(), y.parse().unwrap());
        let i = y * d.w + x;
        println!("at {x},{y}: ground {} deco {} solid {} zone {} region {} elev {}", d.ground[i], d.deco[i], d.solid[i], d.zone[i], d.region[i], d.elev[i]);
        for o in d.objects.iter().filter(|o| (o.x as usize).abs_diff(x) <= 1 && (o.y as usize).abs_diff(y) <= 1) { println!("  obj {:?} {} at {},{} style {:?}", o.kind, o.label, o.x, o.y, o.style); }
    }
}
