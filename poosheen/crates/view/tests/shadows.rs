//! What must hold for shadows, glows and reflections: they are of the size of what throws them, and what is in view
//! does not depend on where the view ends.

use art::sheet::Cover;
use art::{Bitmap, Palette};
use content::Content;
use core_::Point;
use pa_view::demo::Demo;
use pa_view::offscreen::Offscreen;
use pa_view::{
    Fetch, Frame, Light, Maker, Piece, Settings, Sprite, Strip, StripId, Supply, Switches, Veil,
    Viewer, ZOOMS, Zoom,
};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

/// Software drawing already uses every core, so pictures take turns.
static TURN: Mutex<()> = Mutex::new(());

type Rgba = Vec<[u8; 4]>;

/// Read once for all tests, as nobody changes it.
fn content() -> Arc<Content> {
    static CONTENT: LazyLock<Arc<Content>> =
        LazyLock::new(|| Arc::new(Content::embedded().expect("content")));
    CONTENT.clone()
}

fn pixels(bytes: &[u8]) -> Rgba {
    bytes.chunks(4).map(|c| [c[0], c[1], c[2], c[3]]).collect()
}

/// Parts of a view, each drawn as if there were nothing else, are the same to the pixel as the view drawn whole.
#[test]
fn nothing_in_view_depends_on_where_the_view_ends() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let content = content();
    let maker = Arc::new(Demo {
        content: content.clone(),
    });
    let whole = (400u32, 260u32);
    let mut settings = Settings {
        zoom: ZOOMS.iter().position(|z| *z == Zoom::Near(1)).expect("it"),
        ..Settings::default()
    };
    settings.graphics.choose("best").expect("it");
    let mut v = Viewer::new(content, maker.clone(), settings);
    v.patient = true;
    v.resize(whole.0, whole.1);
    v.wanted();
    v.made(maker.make(1, &|_, _| true));
    let mut draw = |v: &mut Viewer, (w, h): (u32, u32)| {
        let canvas = off.canvas(w, h);
        let view = canvas.create_view(&Default::default());
        v.draw(&mut off.renderer, &view, None).expect("a world");
        pixels(&off.read(&canvas).expect("a picture"))
    };
    // Sun from either side and low, moon, and a place without either.
    for (area, hour) in [(0, 6.8), (0, 18.2), (0, 23.0), (2, 12.0)] {
        v.go(area, None);
        v.set_hour(hour);
        v.set_seconds(3.0);
        v.part = None;
        let all = draw(&mut v, whole);
        // At odd places, so that nothing hangs on a grid of the picture's own.
        for (from, size) in [((0, 0), (161, 113)), ((233, 141), (167, 119))] {
            v.part = Some((from, size));
            let got = draw(&mut v, size);
            let differ: Vec<(u32, u32)> = (0..size.0 * size.1)
                .map(|i| (i % size.0, i / size.0))
                .filter(|(x, y)| {
                    let there = ((from.1 + y) * whole.0 + from.0 + x) as usize;
                    got[(y * size.0 + x) as usize] != all[there]
                })
                .collect();
            assert!(
                differ.is_empty(),
                "area {area} at {hour}: {} pixels of the part at {from:?} differ, first {:?}",
                differ.len(),
                &differ[..differ.len().min(8)]
            );
        }
    }
}

const SIDE: i32 = 1024;
const SIZE: (u32, u32) = (320, 200);

/// Level ground, and over it a block so many pixels wide, tall on the picture, high above the ground and deep.
struct Plain {
    palette: Palette,
    block: [i32; 4],
}

impl Supply for Plain {
    fn realm(&self) -> u64 {
        let [w, h, up, deep] = self.block.map(|v| v as u64);
        1 + w + (h << 10) + (up << 20) + (deep << 30)
    }
    fn land(&self) -> u64 {
        self.realm()
    }
    fn px(&self) -> i32 {
        32
    }
    fn palette(&self) -> &Palette {
        &self.palette
    }
    fn strip(&self, id: StripId) -> Fetch {
        let [w, h, up, deep] = self.block;
        let ground = id.0 == 0;
        let (w, h, pivot) = if ground {
            (SIDE, SIDE, Point::new(0, 0))
        } else {
            (w, h, Point::new(w / 2, up + h - 1))
        };
        let mut b = Bitmap::new(w as u16, h as u16, pivot);
        for (i, t) in b.texels.iter_mut().enumerate() {
            t.cover = Cover::Full;
            t.tone = 128;
            t.normal = [128, 128, 255];
            if !ground {
                t.height = (up + h - 1 - i as i32 / w) as u8;
                t.deep = deep as u8;
            }
        }
        Fetch::Ready(Strip::still(b))
    }
    fn pieces(&self, chunk: Point) -> Vec<Piece> {
        vec![Piece {
            strip: StripId(0),
            at: Point::new(chunk.x * SIDE, chunk.y * SIDE),
            z: 0,
            layer: 0,
            stands: None,
            ahead: 0.0,
            surface: 0,
            house: None,
        }]
    }
}

/// How many pixels of the ground lie in the shadow of a block, the sun standing `up` above the horizon in the east.
fn shaded(off: &mut Offscreen, block: [i32; 4], up: f32) -> Vec<Point> {
    let content = content();
    let plain = Plain {
        palette: Palette::new(&content.ramps),
        block,
    };
    let sprites = [Sprite::new(StripId(1), Point::new(200, 130), 0)];
    let mut draw = |shadows| {
        let canvas = off.canvas(SIZE.0, SIZE.1);
        let (sin, cos) = up.to_radians().sin_cos();
        off.renderer.render(
            &Frame {
                supply: &plain,
                soon: &[],
                corner: Point::new(0, 0),
                sight: (Point::new(0, 0), SIZE),
                zoom: 1,
                seconds: 0.0,
                light: Light {
                    sun: [1.0; 3],
                    sun_power: 0.6,
                    toward: [cos * 0.95, cos * (1.0f32 - 0.95 * 0.95).sqrt(), sin],
                    sky: [1.0; 3],
                    sky_power: 0.4,
                    rim: [1.0; 3],
                    rim_power: 0.0,
                    shift: 0.0,
                    lamps: 0.0,
                    dusk: 0.0,
                    haze: 0.0,
                    soak: 0.0,
                    own: 0.0,
                    deep: 0.0,
                    open: true,
                    wet: 0.0,
                    white: 0.0,
                    rain: 0.0,
                    shade: ([0.0; 3], 0.0),
                    veil: Veil::NONE,
                    kindles: 0.0,
                },
                sprites: &sprites,
                lamps: &[],
                shades: None,
                snow: None,
                dots: &[],
                spells: &[],
                switches: Switches {
                    lamps: false,
                    shadows,
                    ..Switches::default()
                },
                open: false,
                overlay: None,
            },
            &canvas.create_view(&Default::default()),
            SIZE,
        );
        pixels(&off.read(&canvas).expect("a picture"))
    };
    let (with, without) = (draw(true), draw(false));
    (0..with.len())
        .filter(|i| with[*i] != without[*i])
        .map(|i| Point::new(i as i32 % SIZE.0 as i32, i as i32 / SIZE.0 as i32))
        .collect()
}

#[test]
fn a_shadow_is_as_large_as_what_throws_it() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let wide = |s: &[Point]| {
        let xs = || s.iter().map(|p| p.x);
        xs().max().zip(xs().min()).map_or(0, |(a, b)| a - b + 1)
    };
    for up in [15.0f32, 25.0, 40.0] {
        // Lower light draws every height out by this much.
        let drawn_out = 1.0 / up.to_radians().tan();
        for size in [1, 2, 3, 5] {
            let s = shaded(&mut off, [size, size, 24, size], up);
            let most = size as f32 + (size as f32 * 2.0 + 1.0) * drawn_out + 2.0;
            assert!(
                (wide(&s) as f32) <= most,
                "a drop of {size} has a shadow {} wide with the sun at {up}",
                wide(&s)
            );
        }
        let small = shaded(&mut off, [6, 6, 24, 6], up).len();
        let deep = shaded(&mut off, [6, 6, 24, 20], up).len();
        assert!(small > 6, "a shadow of only {small} at {up}");
        assert!(deep > small, "depth makes no difference at {up}");
    }
}
