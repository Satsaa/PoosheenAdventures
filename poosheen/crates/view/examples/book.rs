//! Looks things up in the book of a world: `cargo run --release -p pa_view --example book -- 1 out things/torch`.
//! Prints what the pages say and writes their pictures into a folder. Without ids it only says how long all takes.
//! `labels` in place of an id lists every label with the first entry that has it, to find those that need a better word.
//! Ids may name a look, a clip and a view: `creature/3:1:walk:4`.

use pa_view::Maker;
use pa_view::Worlds;
use pa_view::book::{Book, Image};
use std::sync::Arc;
use std::time::Instant;

fn save(i: &Image, to: &str) {
    let file = std::fs::File::create(to).expect("a folder to write to");
    let mut e = png::Encoder::new(file, i.w as u32, i.h as u32);
    e.set_color(png::ColorType::Rgba);
    e.write_header()
        .and_then(|mut w| w.write_image_data(&i.rgba))
        .expect("a picture");
}

fn labels(book: &mut Book) {
    let ids: Vec<String> = book.ids().map(str::to_owned).collect();
    let mut seen = std::collections::BTreeSet::new();
    for id in ids {
        let folder = id.split('/').next().unwrap_or_default().to_owned();
        let page: Option<serde_json::Value> = book
            .entry(&id, 12.0)
            .and_then(|t| serde_json::from_str(&t).ok());
        let facts = page.map(|p| p["facts"].clone());
        for f in facts.iter().filter_map(|f| f.as_array()).flatten() {
            if seen.insert((folder.clone(), f[0].to_string())) {
                println!("{id} {} {}", f[0], f[1]);
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let seed = args.first().and_then(|a| a.parse().ok()).unwrap_or(1);
    let started = Instant::now();
    let mut last = started;
    let mut took = |what: &str| {
        println!("{what}: {} ms", last.elapsed().as_millis());
        last = Instant::now();
    };
    let files = content::Content::embedded_files();
    let mut book = Book::new(files, &|c| Arc::new(Worlds::new(c)))
        .unwrap_or_else(|p| panic!("{}", p.join("\n")));
    took("files");
    let maker = Worlds::new(Arc::new(
        content::Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n"))),
    ));
    let found = maker.make(seed, &|_, _| true).expect("a world");
    took("the world");
    book.open(found);
    took("opened");
    for (step, what) in ["places", "creatures", "people"].iter().enumerate() {
        let text = book.index(step).unwrap_or_default();
        took(&format!("{what} ({} bytes)", text.len()));
    }
    println!("{} entries", book.ids().count());
    let Some(out) = args.get(1) else { return };
    for id in &args[2..] {
        if id == "labels" {
            labels(&mut book);
            continue;
        }
        let mut how = id.split(':');
        let id = how.next().unwrap_or_default();
        println!(
            "{}",
            book.entry(id, 17.5).unwrap_or_else(|| format!("no {id}"))
        );
        took("told");
        let variant = how.next().and_then(|v| v.parse().ok()).unwrap_or(0);
        let clip = how.next().unwrap_or_default();
        let view = how.next().and_then(|v| v.parse().ok()).unwrap_or(4);
        println!("{:?}", book.show(id, variant, clip, view));
        took("shown");
        let name = id.replace('/', "-");
        if let Some(i) = book.frame(2.3, 60_000.0) {
            save(&i, &format!("{out}/{name}.png"));
        }
        took("drawn");
        if let Some(i) = book.thumb(id) {
            save(&i, &format!("{out}/{name}-small.png"));
        }
        took("small");
    }
}
