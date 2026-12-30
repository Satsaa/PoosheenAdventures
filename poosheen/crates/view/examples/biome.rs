//! A surface biome at noon, with plant counts for the frame and the entire biome.
//! cargo run --release -p pa_view --example biome -- before.png jungle 1
//! Repeat with the printed X,Y after the seed to lock the camera. Use - for counts alone.
//! CONTENT can name a folder of entries instead of the ones built in.

use content::{Content, Ref};
use core_::Point;
use pa_view::offscreen::{Offscreen, save};
use pa_view::{Maker, Settings, Viewer, Worlds, ZOOMS, Zoom};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

// Odd dimensions put the camera on a tile centre with whole tiles on each side.
const X: i32 = 22;
const Y: i32 = 14;

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let out = args.next().ok_or("OUT.png|- [BIOME [SEED [X,Y]]]")?;
    let name = args.next().unwrap_or_else(|| "jungle".into());
    let seed = args
        .next()
        .unwrap_or_else(|| "1".into())
        .parse()
        .map_err(|_| "invalid seed")?;
    let content = std::env::var("CONTENT")
        .map_or_else(|_| Content::embedded(), |f| Content::folder(Path::new(&f)));
    let content = Arc::new(content.map_err(|p| p.join("\n"))?);
    let biome = content.biomes.find(&name).ok_or("unknown biome")?;
    let maker = Arc::new(Worlds::new(content.clone()));
    let found = maker.make(seed, &|_, _| true).ok_or("no world")?;
    let area = &found.world.areas[0];
    // Use the same triangle as 'view places', including subdivisions of the biome.
    let inside = |p: Point| {
        area.has(p)
            && area
                .owner
                .get(area.index(p))
                .and_then(|o| area.regions.get(usize::from(o[2])))
                .is_some_and(|r| r.biome == biome.index)
    };
    let at = if let Some(pair) = args.next() {
        let (x, y) = pair.split_once(',').ok_or("expected X,Y")?;
        Point::new(
            x.parse().map_err(|_| "invalid X")?,
            y.parse().map_err(|_| "invalid Y")?,
        )
    } else {
        // Sample only the terrain, so changes to planting cannot bias the comparison.
        (Y..area.h - Y)
            .step_by(4)
            .flat_map(|y| (X..area.w - X).step_by(4).map(move |x| Point::new(x, y)))
            .filter(|&p| inside(p))
            .max_by_key(|p| {
                (-Y..=Y)
                    .step_by(4)
                    .flat_map(|dy| {
                        (-X..=X)
                            .step_by(4)
                            .map(move |dx| Point::new(p.x + dx, p.y + dy))
                    })
                    .filter(|&q| inside(q))
                    .count()
            })
            .ok_or_else(|| format!("no {name} centre found for seed {seed}, try another seed"))?
    };
    if !area.has(at) {
        return Err("centre outside surface".into());
    }
    let framed = |p: Point| (p.x - at.x).abs() <= X && (p.y - at.y).abs() <= Y;
    let mut counts = BTreeMap::<_, [usize; 2]>::new();
    for t in &area.things {
        if usize::from(t.thing) >= content.things.len() {
            continue;
        }
        let kind = Ref::new(t.thing);
        let seen = framed(t.at);
        let local = inside(t.at);
        if (seen || local) && content.things[kind].tags.iter().any(|tag| tag.0 == "plant") {
            let count = counts.entry(content.things.name(kind)).or_default();
            count[0] += usize::from(seen);
            count[1] += usize::from(local);
        }
    }
    println!("{name} seed {seed} at {},{} (45x29 tiles)", at.x, at.y);
    let tiles = (0..area.h)
        .flat_map(|y| (0..area.w).map(move |x| Point::new(x, y)))
        .filter(|&p| inside(p));
    let local = tiles.clone().filter(|&p| framed(p)).count();
    println!(
        "{name} tiles in frame {local}, on surface {}",
        tiles.count()
    );
    println!("frame  biome  plant");
    let mut total = [0, 0];
    for (plant, [frame, all]) in counts {
        println!("{frame:5} {all:6}  {plant}");
        total[0] += frame;
        total[1] += all;
    }
    println!("{:5} {:6}  total", total[0], total[1]);
    if out == "-" {
        return Ok(());
    }

    let mut settings = Settings {
        seed,
        hour: 12.0,
        zoom: ZOOMS
            .iter()
            .position(|z| *z == Zoom::Near(1))
            .ok_or("missing zoom")?,
        ..Settings::default()
    };
    settings.graphics.choose("best")?;
    let w = ((2 * X + 1) * settings.density()) as u32;
    let h = ((2 * Y + 1) * settings.density()) as u32;
    let zoom = settings.zoom;
    let mut v = Viewer::new(content, maker, settings);
    v.patient = true;
    v.still = true;
    v.resize(w, h);
    v.wanted();
    v.made(Some(found));
    v.go(0, Some(at));
    v.zoom_to(zoom);
    v.set_seconds(3.0);
    let mut off = Offscreen::new()?;
    let canvas = off.canvas(w, h);
    let view = canvas.create_view(&Default::default());
    v.draw(&mut off.renderer, &view, None).ok_or("no picture")?;
    save(Path::new(&out), w, h, &off.read(&canvas)?)
}
