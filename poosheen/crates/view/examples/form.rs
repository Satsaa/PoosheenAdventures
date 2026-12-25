//! Pictures of models as bodies, without a screen: `form FOLDER [turn=30] [down=20] [near=1] [seconds=0.4] [clip=walk]
//! [size=640] ENTRY...`, where an entry is a page of the book, such as `things/campfire`. `SHADERS` works as for the viewer.

use content::Content;
use pa_view::Worlds;
use pa_view::book::{Book, Turned};
use pa_view::form::Easel;
use pa_view::offscreen::{Offscreen, save};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let folder = args.next().ok_or("where to?")?;
    let mut how = Turned {
        seconds: 0.4,
        turn: 25.0,
        down: None,
        near: 1.0,
    };
    let (mut clip, mut size, mut variant) = (String::new(), 640, 0);
    let card = Offscreen::new()?;
    println!("{} ({:?})", card.adapter.name, card.adapter.backend);
    let (device, queue) = (
        card.renderer.device().clone(),
        card.renderer.queue().clone(),
    );
    let mut easel = Easel::new(device, queue, wgpu::TextureFormat::Rgba8Unorm);
    let mut book = Book::new(Content::embedded_files(), &|c| Arc::new(Worlds::new(c)))
        .map_err(|p| p.join("\n"))?;
    for a in args {
        let number = |v: &str| v.parse::<f32>().map_err(|e| format!("{v}: {e}"));
        match a.split_once('=') {
            Some(("turn", v)) => how.turn = number(v)?,
            Some(("down", v)) => how.down = Some(number(v)?),
            Some(("near", v)) => how.near = number(v)?,
            Some(("seconds", v)) => how.seconds = number(v)?.into(),
            Some(("size", v)) => size = number(v)? as u32,
            Some(("variant", v)) => variant = number(v)? as usize,
            Some(("clip", v)) => clip = v.to_owned(),
            Some(_) => return Err(format!("what is {a}?")),
            None => {
                let Some(told) = book.show(&a, variant, &clip, 4) else {
                    println!("{a}: nothing to see");
                    continue;
                };
                let canvas = card.canvas(size, size);
                let to = canvas.create_view(&Default::default());
                let began = Instant::now();
                let first = book.solid(&mut easel, &to, (size, size), &how);
                if first.is_none() {
                    println!("{a}: no model");
                    continue;
                }
                let rgba = card.read(&canvas)?;
                let made = began.elapsed();
                let began = Instant::now();
                for i in 1..=10 {
                    let later = Turned {
                        seconds: how.seconds + f64::from(i) * 0.01,
                        ..how
                    };
                    book.solid(&mut easel, &to, (size, size), &later);
                }
                let told_in = began.elapsed() / 10;
                card.read(&canvas)?;
                let drawn = began.elapsed() / 10;
                println!(
                    "{a}: first {made:.0?}, then {drawn:.1?} each, {told_in:.1?} of it posing; {told}"
                );
                let name = a.replace('/', "-");
                save(
                    &Path::new(&folder).join(format!("{name}-3d.png")),
                    size,
                    size,
                    &rgba,
                )?;
                if let Some(p) = book.frame(how.seconds, f64::MAX) {
                    let path = Path::new(&folder).join(format!("{name}-pixels.png"));
                    save(&path, p.w as u32, p.h as u32, &p.rgba)?;
                }
            }
        }
    }
    Ok(())
}
