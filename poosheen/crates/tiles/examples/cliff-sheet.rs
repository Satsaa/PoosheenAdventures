//! Pictures of long cliffs, straight and bending, composed on the CPU: `cargo run --release -p pa_tiles --example
//! cliff-sheet -- <content folder> <out folder> [wall:ground ...]`. Says how many pieces that takes and how long.

use art::preview::Sky;
use content::Content;
use core_::{AreaKind, Form};
use pa_tiles::sketch::{cell, fill, raise};
use pa_tiles::{Layer, Tileset, preview};
use std::path::Path;
use std::time::Instant;

const USUAL: [&str; 6] = [
    "grass:meadow",
    "rock:grass",
    "mossy_rock:forest_floor",
    "badlands:dune",
    "mud:marsh",
    "rock:snow",
];

fn main() {
    let mut args = std::env::args().skip(1);
    let folder = args.next().expect("a content folder");
    let out = args.next().expect("a folder for the pictures");
    let mut pairs: Vec<String> = args.collect();
    if pairs.is_empty() {
        pairs = USUAL.map(String::from).to_vec();
    }
    let content =
        Content::folder(Path::new(&folder)).unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let palette = art::Palette::new(&content.ramps);
    for pair in pairs {
        let (wall, ground) = pair.split_once(':').expect("wall:ground");
        let m = |n: &str| content.materials.find(n).expect("a material").index;
        let mut set = Tileset::new(&content, 32);
        let mut a = core_::Area::new("cliffs", AreaKind::Surface, 30, 17);
        let floor = cell(Form::Floor, 0, m(ground));
        fill(&mut a, &[(0, 0), (30, 0), (30, 17), (0, 17)], floor);
        // Every way a wall can look, corners of both kinds, and a long straight one.
        let toe = [
            (1, 4),
            (4, 1),
            (13, 1),
            (15, 3),
            (18, 3),
            (20, 1),
            (26, 1),
            (29, 4),
            (29, 8),
            (27, 10),
            (27, 13),
            (25, 15),
            (22, 15),
            (19, 12),
            (4, 12),
            (1, 9),
        ];
        raise(&mut a, &toe, 0, m(wall), m(ground));
        let start = Instant::now();
        let c = preview::compose(&mut set, &a, 0.3, Layer::Front);
        println!("{pair}: {} pieces, {:?}", set.len(), start.elapsed());
        let colors = preview::light(&c, &palette, &Sky::DAY);
        let path = Path::new(&out).join(format!("{wall}-{ground}.png"));
        let file = std::fs::File::create(path).expect("a file to write");
        let mut e = png::Encoder::new(std::io::BufWriter::new(file), c.w as u32, c.h as u32);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header()
            .and_then(|mut w| w.write_image_data(colors.as_flattened()))
            .expect("a picture");
    }
}
