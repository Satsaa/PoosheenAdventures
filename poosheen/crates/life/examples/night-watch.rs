//! Render daily changes and their actual clock schedule for the art review.
//! night-watch <directory> [seed] [--pairs]    CONTENT can name a different content tree.
use art::preview::{Canvas, Sky};
use art::{Baker, Palette};
use content::{Content, Model, Role};
use core_::{Dir8, Rng};
use pa_life::{Circumstances, Species, creature, shift};
use std::path::Path;

fn strip(model: &Model, motion: &str, file: &Path, palette: &Palette) {
    let baker = Baker::new(model, 32);
    let clip = &model.clips[motion];
    let mut image = Canvas::new(96 * usize::from(clip.frames), 88 * 8, [0.20, 0.19, 0.31]);
    image.light(&Sky::DAY, &[]);
    for view in 0..8 {
        for f in 0..clip.frames {
            let frame = baker.bake(motion, f, Dir8::S.turn(-view));
            image.put(
                &frame,
                48 + 96 * i32::from(f),
                68 + 88 * view,
                palette,
                &Sky::DAY,
                &[],
            );
        }
    }
    save(image, file);
}

fn save(image: Canvas, file: &Path) {
    let file = std::io::BufWriter::new(std::fs::File::create(file).unwrap());
    let mut enc = png::Encoder::new(file, image.w as u32, image.h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .unwrap()
        .write_image_data(&image.bytes(1))
        .unwrap();
}

/// Compare the same individuals after their actual transformation. Each column
/// keeps the seed and member used by the world, even for the alternate breed.
fn pairs(s: &Species, c: &Content, file: &Path, palette: &Palette) {
    let mut image = Canvas::new(96 * 7, 88 * 2 * 8, [0.20, 0.19, 0.31]);
    image.light(&Sky::DAY, &[]);
    for member in 0..7 {
        let g = s.grown(member);
        let other = shift::other(&g, c).unwrap();
        for (row, form) in [&g, &other].into_iter().enumerate() {
            let m = creature(form, c).unwrap();
            let baker = Baker::new(&m.model, 32);
            for view in 0..8 {
                let frame = baker.bake("idle", 0, Dir8::S.turn(-view));
                image.put(
                    &frame,
                    48 + 96 * member as i32,
                    69 + 88 * (view * 2 + row as i32),
                    palette,
                    &Sky::DAY,
                    &[],
                );
            }
        }
    }
    save(image, file);
}

fn main() {
    let folder = std::env::args().nth(1).expect("an output folder");
    let dir = Path::new(&folder);
    std::fs::create_dir_all(dir).unwrap();
    let seed = std::env::args()
        .nth(2)
        .map(|s| s.parse().unwrap())
        .unwrap_or(1);
    let c = std::env::var_os("CONTENT")
        .map_or_else(Content::embedded, |p| Content::folder(Path::new(&p)))
        .unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let palette = Palette::new(&c.ramps);
    let context = Circumstances {
        rank: Role::Enemy,
        threat: 0.4,
        ..Default::default()
    };
    for (r, name, breed) in c.breeds.iter() {
        let Some(rule) = &breed.shift else { continue };
        let mut rng = Rng::new(seed).fork(name);
        let s = Species::of_breed(r, &context, rng.next_u64(), &c);
        if std::env::args().any(|a| a == "--pairs") {
            pairs(&s, &c, &dir.join(format!("{name}-pairs.png")), &palette);
            continue;
        }
        let g = s.grown(0);
        let day = s.member(0, &c);
        let other = creature(&shift::other(&g, &c).unwrap(), &c).unwrap();
        strip(
            &day.model,
            "walk",
            &dir.join(format!("{name}-day.png")),
            &palette,
        );
        strip(
            &other.model,
            "walk",
            &dir.join(format!("{name}-night.png")),
            &palette,
        );
        strip(
            &c.models[rule.mist],
            "idle",
            &dir.join(format!("{name}-mist.png")),
            &palette,
        );
        // Select an individual who actually changes during this particular evening.
        let (id, times) = (0..256)
            .find_map(|id| {
                let times: String = (0..1440)
                    .map(
                        |minute| match shift::at(rule, id, 12. + f64::from(minute) / 60.) {
                            shift::Shape::Usual => 'd',
                            shift::Shape::Changing(t) => char::from(b'0' + (t * 7.).round() as u8),
                            shift::Shape::Other => 'n',
                        },
                    )
                    .collect();
                times.contains('n').then_some((id, times))
            })
            .expect("a night with an outing");
        println!(
            "{name} {id} {} {} {times}",
            day.model.clips["walk"].seconds, other.model.clips["walk"].seconds
        );
    }
}
