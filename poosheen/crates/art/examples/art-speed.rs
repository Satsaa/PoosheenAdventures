//! How long a drawing takes on one core: `art-speed [model,model]`, of `CONTENT=folder` if that is given.

use content::Content;
use core_::geom::Dir8;
use pa_art::Baker;
use std::path::Path;
use std::time::Instant;

fn main() {
    let content = std::env::var_os("CONTENT")
        .map_or_else(Content::embedded, |f| Content::folder(Path::new(&f)))
        .unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let only = std::env::args().nth(1);
    let mut rows = Vec::new();
    for (_, name, model) in content.models.iter() {
        if only
            .as_ref()
            .is_some_and(|o| !o.split(',').any(|o| o == name))
        {
            continue;
        }
        let ms = [16, 32].map(|px| {
            let baker = Baker::new(model, px);
            // The best of several, as other programs take their share of the machine.
            (0..12)
                .map(|_| {
                    let start = Instant::now();
                    let n = std::hint::black_box(baker.strip("idle", Dir8::SE)).len();
                    start.elapsed().as_secs_f64() * 1e3 / n as f64
                })
                .fold(f64::MAX, f64::min)
        });
        rows.push((
            ms[1],
            format!("{name:16} {:.3} ms at 16   {:.3} ms at 32", ms[0], ms[1]),
        ));
    }
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    rows.iter().for_each(|r| println!("{}", r.1));
}
