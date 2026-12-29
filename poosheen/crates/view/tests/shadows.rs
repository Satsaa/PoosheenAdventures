//! What must hold for shadows, glows and reflections: they are of the size of what throws them, and what is in view
//! does not depend on where the view ends.

use art::sheet::Cover;
use art::{Bitmap, Palette, Part};
use content::Content;
use core_::Point;
use pa_view::demo::Demo;
use pa_view::knobs::{Knob, Knobs};
use pa_view::offscreen::Offscreen;
use pa_view::{
    Fetch, Frame, Lamp, Light, Maker, Piece, Settings, Shades, Sprite, Strip, StripId, Supply,
    Switches, Veil, Viewer, ZOOMS, Zoom,
};
use std::collections::BTreeSet;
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
    /// Whether the block is a piece of the land, and not a thing that stands on it.
    land: bool,
    /// Whether the ground is the top of a wall, in a room without a sky.
    top: bool,
}

impl Supply for Plain {
    fn realm(&self) -> u64 {
        let [w, h, up, deep] = self.block.map(|v| v as u64);
        1 + w
            + (h << 10)
            + (up << 20)
            + (deep << 30)
            + (u64::from(self.land) << 40)
            + (u64::from(self.top) << 41)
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
        if !ground && !self.land {
            let [w, h, up, deep] = self.block.map(|v| v as f32);
            let (middle, half) = (
                [0.0, -deep / 2.0, up + h / 2.0],
                [w / 2.0, deep / 2.0, h / 2.0],
            );
            b.parts = vec![Part::block(middle, half)];
            // In its second drawing it bows down.
            let mut low = b.clone();
            low.parts = vec![Part::block(
                [0.0, -deep / 2.0, up + h / 8.0],
                [w / 2.0, deep / 2.0, h / 8.0],
            )];
            return Fetch::Ready(Strip {
                frames: vec![Arc::new(b), Arc::new(low)],
                rate: 1.0,
            });
        }
        Fetch::Ready(Strip::still(b))
    }
    fn pieces(&self, chunk: Point) -> Vec<Piece> {
        let piece = |id, at, layer| Piece {
            strip: StripId(id),
            at,
            z: 0,
            layer,
            stands: None,
            ahead: 0.0,
            surface: if self.top && id == 0 {
                tiles::Surface::OUTSIDE
            } else {
                0
            },
            house: None,
        };
        let mut out = vec![piece(0, Point::new(chunk.x * SIDE, chunk.y * SIDE), 0)];
        if self.land && chunk == Point::new(0, 0) {
            out.push(piece(1, FOOT, 1));
        }
        out
    }
}

/// A block in the light of the sun, `up` above the horizon in the east, or of a lamp.
struct Scene {
    block: [i32; 4],
    land: bool,
    top: bool,
    up: f32,
    lamp: Option<Lamp>,
    seconds: f64,
    hold: Option<u16>,
    knobs: Knobs,
}

/// Which pixels lie in the shadow of a block.
fn shaded(off: &mut Offscreen, block: [i32; 4], up: f32) -> Vec<Point> {
    darkened(off, &in_sun(block, up))
}

/// A block alone in the sun, with everything as usual.
fn in_sun(block: [i32; 4], up: f32) -> Scene {
    Scene {
        block,
        land: false,
        top: false,
        up,
        lamp: None,
        seconds: 0.0,
        hold: None,
        knobs: Knobs::default(),
    }
}

const FOOT: Point = Point { x: 200, y: 130 };

fn darkened(off: &mut Offscreen, scene: &Scene) -> Vec<Point> {
    let (with, without) = with_and_without(off, scene);
    darker(&with, &without, 1)
}

/// Less than this, of 255, nobody sees, not even of nine pixels in a square together.
const SEEN: i32 = 4;

/// Where a picture is darker or lighter than another one for the eye, which takes a pixel together with those around it.
fn dimmed(with: &Rgba, without: &Rgba) -> Vec<Point> {
    let (w, h) = (SIZE.0 as i32, SIZE.1 as i32);
    let off: Vec<i32> = with
        .iter()
        .zip(without)
        .map(|(a, b)| (0..3).map(|c| i32::from(a[c].abs_diff(b[c]))).max())
        .map(Option::unwrap_or_default)
        .collect();
    let all = |p: &Point| -> i32 {
        (0..9)
            .map(|i| (p.x + i % 3 - 1, p.y + i / 3 - 1))
            .filter(|(x, y)| (0..w).contains(x) && (0..h).contains(y))
            .map(|(x, y)| off[(y * w + x) as usize])
            .sum()
    };
    (0..w * h)
        .map(|i| Point::new(i % w, i / w))
        .filter(|p| all(p) >= 9 * SEEN)
        .collect()
}

/// Where two pictures differ by so much or more.
fn darker(with: &Rgba, without: &Rgba, least: u8) -> Vec<Point> {
    (0..with.len())
        .filter(|i| {
            let (a, b) = (with[*i], without[*i]);
            (0..3).any(|c| a[c].abs_diff(b[c]) >= least)
        })
        .map(|i| Point::new(i as i32 % SIZE.0 as i32, i as i32 / SIZE.0 as i32))
        .collect()
}

/// The picture with shadows, and the same without.
fn with_and_without(off: &mut Offscreen, scene: &Scene) -> (Rgba, Rgba) {
    with_and_without_at(off, scene, FOOT, 0)
}

/// The same with the block on ground that is `z` high, and there on the picture.
fn with_and_without_at(off: &mut Offscreen, scene: &Scene, foot: Point, z: i32) -> (Rgba, Rgba) {
    let &Scene {
        block,
        land,
        top,
        up,
        lamp,
        seconds,
        hold,
        knobs,
    } = scene;
    let content = content();
    let plain = Plain {
        palette: Palette::new(&content.ramps),
        block,
        land,
        top,
    };
    let sprites = [Sprite {
        girth: 6.0,
        hold,
        ..Sprite::new(StripId(1), foot, z)
    }];
    let lamps: Vec<Lamp> = lamp.into_iter().collect();
    // No land stands in the way.
    let shades = Shades {
        rows: vec![[u8::MAX; 256]; lamps.len()],
        unit: 16,
        made: 0,
    };
    let mut draw = |shadows: bool| {
        let canvas = off.canvas(SIZE.0, SIZE.1);
        let (sin, cos) = up.to_radians().sin_cos();
        off.renderer.render(
            &Frame {
                supply: &plain,
                soon: &[],
                corner: Point::new(0, 0),
                sight: (Point::new(0, 0), SIZE),
                zoom: 1,
                seconds,
                light: Light {
                    sun: [1.0; 3],
                    sun_power: if lamp.is_some() { 0.0 } else { 0.6 },
                    toward: [cos * 0.95, cos * (1.0f32 - 0.95 * 0.95).sqrt(), sin],
                    sky: [1.0; 3],
                    sky_power: 0.4,
                    shift: 0.0,
                    lamps: 1.0,
                    dusk: 0.0,
                    haze: 0.0,
                    soak: 0.0,
                    own: 0.0,
                    deep: 0.0,
                    open: !top,
                    wet: 0.0,
                    white: 0.0,
                    rain: 0.0,
                    shade: ([0.0; 3], 0.0),
                    veil: Veil::NONE,
                    kindles: 0.0,
                },
                sprites: if land { &[] } else { &sprites },
                lamps: &lamps,
                shades: shadows.then_some(&shades),
                snow: None,
                dots: &[],
                guides: 0,
                spells: &[],
                switches: Switches {
                    lamps: lamp.is_some(),
                    shadows,
                    ..Switches::of(knobs)
                },
                open: false,
                overlay: None,
                sheets: None,
            },
            &canvas.create_view(&Default::default()),
            SIZE,
        );
        pixels(&off.read(&canvas).expect("a picture"))
    };
    (draw(true), draw(false))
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

/// Whether all of these hang together, and with what stands at [`FOOT`].
fn is_one(shadow: &[Point], [w, h, up, _]: [i32; 4]) -> bool {
    let (left, top) = (FOOT.x - w / 2, FOOT.y - up - h + 1);
    let own = (0..w * h).map(|i| Point::new(left + i % w, top + i / w));
    let mut left: BTreeSet<Point> = shadow.iter().copied().chain(own).collect();
    let mut next = vec![FOOT];
    while let Some(p) = next.pop() {
        if left.remove(&p) {
            next.extend((0..9).map(|i| Point::new(p.x + i % 3 - 1, p.y + i / 3 - 1)));
        }
    }
    left.is_empty()
}

#[test]
fn a_shadow_is_whole_and_begins_at_the_foot() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    // Lower, one of this height would be longer than sight and pale away.
    for up in [16.0f32, 20.0, 35.0, 60.0] {
        for w in [2, 3, 8] {
            let block = [w, 40, 0, w];
            for soft in [false, true] {
                let mut scene = in_sun(block, up);
                if !soft {
                    scene.knobs.set(Knob::ShadowBlur, 0.0);
                    scene.knobs.set(Knob::ShadowSpread, 0.0);
                }
                let (with, without) = with_and_without(&mut off, &scene);
                // Nobody sees a lone pixel that is one step darker at the rim of a soft one, but streaks and holes.
                let s = if soft {
                    dimmed(&with, &without)
                } else {
                    darker(&with, &without, 1)
                };
                assert!(!s.is_empty(), "none of {w} at {up}, soft: {soft}");
                assert!(
                    is_one(&s, block),
                    "torn: {w} wide with the sun at {up}, soft: {soft}"
                );
            }
        }
    }
}

/// From high up a shadow falls much farther than from level ground, and is seen where nothing else of its thing is.
#[test]
fn what_stands_high_and_out_of_view_throws_its_shadow_into_it() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let scene = Scene {
        block: [8, 20, 0, 8],
        land: false,
        top: false,
        up: 22.0,
        lamp: None,
        seconds: 0.0,
        hold: None,
        knobs: Knobs::default(),
    };
    // Four steps up, and its shadow falls 300 to 350 pixels to the west.
    let foot = Point::new(SIZE.0 as i32 + 325, 130);
    let (with, without) = with_and_without_at(&mut off, &scene, foot, 128);
    let dark = (0..with.len()).filter(|i| with[*i] != without[*i]).count();
    assert!(dark > 50, "only {dark} pixels are in its shadow");
}

#[test]
fn a_shadow_moves_with_the_drawing_that_shows() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let mut at = |seconds, hold| {
        darkened(
            &mut off,
            &Scene {
                block: [6, 40, 0, 6],
                land: false,
                top: false,
                up: 30.0,
                lamp: None,
                seconds,
                hold,
                knobs: Knobs::default(),
            },
        )
    };
    let (tall, low) = (at(0.0, None), at(1.0, None));
    assert!(tall.len() > low.len() * 2 && !low.is_empty());
    assert_eq!(at(1.0, Some(0)), tall);
    assert_eq!(at(0.0, Some(1)), low);
}

#[test]
fn a_lamp_throws_shadows_away_from_itself() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let block = [8, 30, 0, 8];
    for (x, y) in [(-40, 0), (40, 0), (-30, 30), (30, -30)] {
        let s = darkened(
            &mut off,
            &Scene {
                block,
                land: false,
                top: false,
                up: 30.0,
                lamp: Some(Lamp {
                    moves: false,
                    before: 0,
                    at: Point::new(FOOT.x + x, FOOT.y + y),
                    z: 0,
                    up: 24,
                    reach: 150.0,
                    steady: 150.0,
                    color: [1.0; 3],
                    power: 1.0,
                }),
                seconds: 0.0,
                hold: None,
                knobs: Knobs::default(),
            },
        );
        // What lies on the ground, and not on the block itself.
        let on_block = |p: &&Point| (p.x - FOOT.x).abs() <= 5 && p.y > FOOT.y - 40 && p.y <= FOOT.y;
        let ground: Vec<&Point> = s.iter().filter(|p| !on_block(p)).collect();
        assert!(ground.len() > 20, "only {} from {x} {y}", ground.len());
        for p in ground {
            let away = (p.x - FOOT.x) * x + (p.y - FOOT.y) * y;
            assert!(away < 12 * 40, "{p:?} is toward the lamp at {x} {y}");
        }
    }
}

#[test]
fn shadows_do_what_the_settings_say() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let mut many = |lit: bool, knob: Knob, value: f32| {
        let mut knobs = Knobs::default();
        knobs.set(knob, value);
        let lamp = Lamp {
            moves: false,
            before: 0,
            at: Point::new(FOOT.x - 40, FOOT.y),
            z: 0,
            up: 24,
            reach: 150.0,
            steady: 150.0,
            color: [1.0; 3],
            power: 1.0,
        };
        let scene = Scene {
            block: [8, 40, 0, 8],
            land: false,
            top: false,
            up: 20.0,
            lamp: lit.then_some(lamp),
            seconds: 0.0,
            hold: None,
            knobs,
        };
        darkened(&mut off, &scene).len()
    };
    assert_eq!(many(true, Knob::LampShadowStrength, 0.0), 0);
    let (short, long) = (
        many(true, Knob::LampShadowLength, 0.5),
        many(true, Knob::LampShadowLength, 2.0),
    );
    assert!(long > short && short > 0, "{long} after {short}");
    let (short, long) = (
        many(false, Knob::ShadowLength, 20.0),
        many(false, Knob::ShadowLength, 150.0),
    );
    assert!(long > short && short > 0, "{long} after {short}");
    // At its end one that fades is gone.
    let fades = many(false, Knob::ShadowFade, 1.0);
    assert!(fades > 0 && fades <= long);
}

/// Where sight ends a shadow has grown pale, so that none ends in a straight cut, whoever throws it.
#[test]
fn a_shadow_too_long_to_be_whole_pales_to_its_end() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    for (land, length) in [(false, 48.0), (true, 48.0), (false, 90.0), (true, 90.0)] {
        let mut knobs = Knobs::default();
        knobs.set(Knob::ShadowLength, length);
        let scene = Scene {
            block: [20, 100, 0, 20],
            land,
            top: false,
            up: 20.0,
            lamp: None,
            seconds: 0.0,
            hold: None,
            knobs,
        };
        let (with, without) = with_and_without(&mut off, &scene);
        // How much darker each column of the ground west of the block is at its darkest, from the block on.
        let columns: Vec<i32> = (0..FOOT.x - 12)
            .rev()
            .map(|x| {
                let at = |y: u32| (y * SIZE.0) as usize + x as usize;
                (0..SIZE.1)
                    .map(|y| i32::from(without[at(y)][1]) - i32::from(with[at(y)][1]))
                    .max()
                    .unwrap_or(0)
            })
            .collect();
        let full = columns[0];
        let end = columns.iter().rposition(|d| *d > 0).expect("a shadow");
        assert!(full > 20, "land {land}, {length}: only {full} darker");
        assert!(
            end as f32 > length * 0.6 && end as f32 <= length + 2.0,
            "land {land}, {length}: it ends at {end}"
        );
        assert!(
            columns[end] * 2 < full && columns[end / 2] == full,
            "land {land}, {length}: {columns:?}"
        );
    }
}

/// Nothing in a room is higher than its walls, so whatever stands about, no shadow lies on top of them: not of the light of
/// any hour, nor of any lamp.
#[test]
fn no_shadow_lies_on_the_top_of_a_wall_indoors() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let block = [8, 30, 0, 8];
    let mut on_ground = |land: bool, top: bool, up: f32, lamp: Option<(i32, i32)>| {
        let lamp = lamp.map(|(x, y)| Lamp {
            moves: false,
            before: 0,
            at: Point::new(FOOT.x + x, FOOT.y + y),
            z: 0,
            up: 24,
            reach: 150.0,
            steady: 150.0,
            color: [1.0; 3],
            power: 1.0,
        });
        let all = darkened(
            &mut off,
            &Scene {
                block,
                land,
                top,
                up,
                lamp,
                seconds: 0.0,
                hold: None,
                knobs: Knobs::default(),
            },
        );
        let on_block = |p: &&Point| (p.x - FOOT.x).abs() <= 5 && p.y > FOOT.y - 31 && p.y <= FOOT.y;
        all.iter().filter(|p| !on_block(p)).count()
    };
    for land in [false, true] {
        for up in [8.0, 20.0, 45.0, 80.0] {
            assert_eq!(on_ground(land, true, up, None), 0, "land {land}, {up}");
        }
        // The same is not so of the ground.
        assert!(on_ground(land, false, 20.0, None) > 20, "land {land}");
    }
    for at in [(-40, 0), (40, 0), (-30, 30), (30, -30)] {
        assert_eq!(on_ground(false, true, 30.0, Some(at)), 0, "{at:?}");
    }
}
