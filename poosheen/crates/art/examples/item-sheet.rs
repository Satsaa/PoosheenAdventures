//! Every item there is, in every look it has, to be looked at side by side.
//!
//! `item-sheet [folder] [--content folder] [--only word,word] [--times 3] [--wide 20] [--night]`
//!
//! One picture for each size, 16 and 32 pixels to a tile. An item with several looks shows them one after the other.
//! `--only` keeps those with the word in their name or among their tags. The names go to the terminal, row by row.

use content::{Content, Model};
use core_::geom::Dir8;
use pa_art::preview::{Canvas, Lamp, Sky};
use pa_art::{Baker, Palette};
use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};

const DUSK: Sky = Sky {
    tint: [0.74, 0.72, 0.84],
    shade: [0.78, 0.74, 0.98],
    ..Sky::DAY
};

fn main() {
    let mut out = PathBuf::from("out/items");
    let mut root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let (mut only, mut times, mut wide, mut night) = (Vec::new(), 3, 16, false);
    let mut words = std::env::args().skip(1);
    while let Some(w) = words.next() {
        let mut next = || words.next().expect("a value after the option");
        match w.as_str() {
            "--content" => root = next().into(),
            "--only" => only = next().split(',').map(str::to_owned).collect::<Vec<_>>(),
            "--times" => times = next().parse().expect("a whole number"),
            "--wide" => wide = next().parse().expect("a whole number"),
            "--night" => night = true,
            _ => out = w.into(),
        }
    }
    let content = Content::folder(&root).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let palette = Palette::new(&content.ramps);
    std::fs::create_dir_all(&out).expect("a folder to write to");
    let kept = |n: &str, tags: &[content::Tag]| {
        only.is_empty()
            || only
                .iter()
                .any(|o| n.contains(o.as_str()) || tags.iter().any(|t| t.0 == *o))
    };
    let looks: Vec<(&str, &Model)> = content
        .things
        .iter()
        .filter(|(_, n, t)| t.item.is_some() && kept(n, &t.tags))
        .flat_map(|(_, n, t)| {
            t.models
                .iter()
                .map(|m| (n, &content.models[m.0]))
                .collect::<Vec<_>>()
        })
        .collect();
    for row in looks.chunks(wide) {
        println!("{}", row.iter().map(|l| l.0).collect::<Vec<_>>().join(" "));
    }
    for (name, m) in &looks {
        let low = -content::reach(m, [0.0, 0.0, -1.0]) * m.size;
        if low.abs() > 0.04 {
            println!("{name} rests {low:.2} above the ground");
        }
    }
    for px in [16_usize, 32] {
        let cell = px * 5 / 4;
        let (w, h) = (wide * cell, looks.len().div_ceil(wide) * cell);
        let mut c = Canvas::new(w, h, [0.21, 0.30, 0.28]);
        let (sky, lamps) = if night {
            let every = cell * 5;
            let lamps = (0..=h / every)
                .flat_map(|y| (0..=w / every).map(move |x| (x, y)))
                .map(|(x, y)| Lamp {
                    at: [x * every + every / 2, y * every + every / 2, px].map(|v| v as f32),
                    reach: px as f32 * 4.5,
                    color: [0.95, 0.66, 0.30],
                })
                .collect();
            (Sky::NIGHT, lamps)
        } else {
            (DUSK, Vec::new())
        };
        c.light(&sky, &lamps);
        for (i, (_, m)) in looks.iter().enumerate() {
            let b = Baker::new(m, px as u16).bake("idle", 0, Dir8::S);
            // In the middle of its cell, wherever its foot is.
            let (x, y) = (i % wide * cell, i / wide * cell);
            let x = x as i32 + (cell as i32 - i32::from(b.w)) / 2 + b.pivot.x;
            let y = y as i32 + (cell as i32 - i32::from(b.h)) / 2 + b.pivot.y;
            c.put(&b, x, y, &palette, &sky, &lamps);
        }
        let times = if px == 16 { times * 2 } else { times };
        let path = out.join(format!("items-{px}.png"));
        let file = BufWriter::new(File::create(&path).expect("a file to write"));
        let mut e = png::Encoder::new(file, (w * times) as u32, (h * times) as u32);
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        e.write_header()
            .and_then(|mut w| w.write_image_data(&c.bytes(times)))
            .expect("a picture");
        println!("{}", path.display());
    }
}
