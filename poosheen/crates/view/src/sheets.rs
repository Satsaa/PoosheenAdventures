//! The pages of the atlas, looked at by themselves: which of them, how large, and which of what they hold. All of this
//! has nothing to do with how the world is seen, so one can go close to a picture without moving in the world.

use crate::atlas::{Key, PAGE};
use crate::frame::Supply;
use crate::render::Renderer;
use bytemuck::{Pod, Zeroable};
use serde::Serialize;

/// Texels between two pages. As in `sheets.wgsl`.
const GAP: u32 = 16;
const CELL: u32 = PAGE + GAP;
/// Window pixels to a texel, and texels to a window pixel: always whole ones.
const SCALES: [(i32, i32); 16] = [
    (1, 16),
    (1, 12),
    (1, 8),
    (1, 6),
    (1, 4),
    (1, 3),
    (1, 2),
    (1, 1),
    (2, 1),
    (3, 1),
    (4, 1),
    (6, 1),
    (8, 1),
    (12, 1),
    (16, 1),
    (24, 1),
];
/// Pictures drawn before it is counted anew how full the pages are.
const COUNTS: u32 = 16;

/// What the pages hold for each pixel, in the order of the cases in `sheets.wgsl`: what it is called, and what the
/// colors mean.
pub const LAYERS: [(&str, &str); 7] = [
    (
        "Colors",
        "What each pixel is painted with, before any light.",
    ),
    (
        "Tone",
        "The step of each pixel in its row of colors. Lines are red.",
    ),
    (
        "Facing",
        "Which way each pixel looks. Red is east, green toward the viewer, blue up.",
    ),
    (
        "Height",
        "How high each pixel is. Every tile of height has a color of its own.",
    ),
    (
        "Shine",
        "Red is how strongly it mirrors light, green how finely it is polished.",
    ),
    ("Glow", "How much each pixel shines by itself."),
    (
        "Thickness",
        "How far it goes on behind what is seen. Black has no end.",
    ),
];

/// Of what the shader draws. Its fields are those of `Sheets` in `sheets.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug, PartialEq, Eq)]
pub struct Laid {
    /// Where in the window the first page begins.
    pub origin: [i32; 2],
    pub up: i32,
    pub down: i32,
    pub across: i32,
    pub first: i32,
    pub count: i32,
    pub layer: i32,
    /// Corners of the picture that has a frame around it, counted from the first page. All 0 for none.
    pub framed: [i32; 4],
}

/// Where a drawing lies, and what is known of its picture.
#[derive(Clone, Copy, Debug)]
pub struct Drawn {
    pub page: usize,
    pub at: (u32, u32),
    pub size: (u32, u32),
    pub drawings: usize,
    /// Of them a second.
    pub rate: f32,
    pub seen: bool,
}

/// What there is to be told of the picture that was picked.
#[derive(Serialize, Clone, PartialEq, Eq, Debug)]
pub struct Told {
    pub name: String,
    pub facts: Vec<(&'static str, String)>,
}

/// What a panel shows.
#[derive(Serialize, Debug)]
pub struct Panel<'a> {
    /// None for all of them.
    page: Option<usize>,
    /// How full each is, in hundredths.
    full: &'a [u8],
    pictures: usize,
    /// In hundredths.
    zoom: i32,
    fits: bool,
    layers: [(&'static str, &'static str); LAYERS.len()],
    layer: usize,
    picked: Option<&'a Told>,
}

type At = (f64, f64);

#[derive(Default)]
pub struct Sheets {
    page: Option<usize>,
    layer: usize,
    /// One of [`SCALES`] and the texel in the middle. None while all is to fit.
    held: Option<(usize, At)>,
    /// How much of the window lies under something else: left, top, right, bottom.
    under: [u32; 4],
    window: (u32, u32),
    /// Where somebody tapped, until it is known what is there.
    tapped: Option<At>,
    picked: Option<(Key, usize)>,
    told: Option<Told>,
    full: Vec<u8>,
    pictures: usize,
    /// Until it is counted again.
    rest: u32,
}

impl Sheets {
    /// How many pages are shown, and how many of them side by side.
    fn grid(&self) -> (u32, u32) {
        let n = if self.page.is_some() {
            1
        } else {
            self.full.len().max(1) as u32
        };
        let (w, h) = self.free();
        // As large as they can be, and of layouts just as large the narrowest.
        let large = |across: &u32| {
            let size = self.extent(n, *across);
            (w / size.0).min(h / size.1)
        };
        let best = (1..=n).rev().max_by(|a, b| large(a).total_cmp(&large(b)));
        (n, best.unwrap_or(1))
    }

    fn extent(&self, n: u32, across: u32) -> At {
        let size = |cells: u32| f64::from(cells * CELL - GAP);
        (size(across), size(n.div_ceil(across)))
    }

    /// Size of what nothing lies over.
    fn free(&self) -> At {
        let [l, t, r, b] = self.under;
        let left = |all: u32, less: u32| f64::from(all.saturating_sub(less).max(1));
        (left(self.window.0, l + r), left(self.window.1, t + b))
    }

    fn middle(&self) -> At {
        let (w, h) = self.free();
        (
            f64::from(self.under[0]) + w / 2.0,
            f64::from(self.under[1]) + h / 2.0,
        )
    }

    /// The number of the scale and the texel in the middle.
    fn view(&self) -> (usize, At) {
        self.held.unwrap_or_else(|| {
            let (n, across) = self.grid();
            let (size, free) = (self.extent(n, across), self.free());
            let fits = |s: &(i32, i32)| {
                let by = f64::from(s.0) / f64::from(s.1);
                size.0 * by <= free.0 && size.1 * by <= free.1
            };
            let scale = SCALES.iter().rposition(fits).unwrap_or(0);
            (scale, (size.0 / 2.0, size.1 / 2.0))
        })
    }

    fn by(scale: usize) -> f64 {
        let (up, down) = SCALES[scale];
        f64::from(up) / f64::from(down)
    }

    /// Where in the window the first page begins, in whole pixels.
    fn origin(&self) -> (i32, i32) {
        let (scale, at) = self.view();
        let (middle, by) = (self.middle(), Self::by(scale));
        (
            (middle.0 - at.0 * by).round() as i32,
            (middle.1 - at.1 * by).round() as i32,
        )
    }

    /// The texel under a window pixel, counted from the first page.
    fn texel(&self, x: f64, y: f64) -> At {
        let (from, by) = (self.origin(), Self::by(self.view().0));
        ((x - f64::from(from.0)) / by, (y - f64::from(from.1)) / by)
    }

    fn hold(&mut self, scale: usize, at: At) {
        let (n, across) = self.grid();
        let size = self.extent(n, across);
        self.held = Some((scale, (at.0.clamp(0.0, size.0), at.1.clamp(0.0, size.1))));
    }

    pub fn drag(&mut self, dx: f64, dy: f64) {
        let (scale, at) = self.view();
        let by = Self::by(scale);
        self.hold(scale, (at.0 - dx / by, at.1 - dy / by));
    }

    /// Whole steps in or out, keeping what is under a window pixel where it is.
    pub fn step(&mut self, steps: i32, x: f64, y: f64) {
        let (from, under) = (self.view().0, self.texel(x, y));
        let to = (from as i32 + steps).clamp(0, SCALES.len() as i32 - 1) as usize;
        if to == from {
            return;
        }
        let (middle, by) = (self.middle(), Self::by(to));
        let off = |under: f64, at: f64, middle: f64| under - (at - middle) / by;
        self.hold(to, (off(under.0, x, middle.0), off(under.1, y, middle.1)));
    }

    /// The same about the middle of what is seen.
    pub fn step_here(&mut self, steps: i32) {
        let (x, y) = self.middle();
        self.step(steps, x, y);
    }

    pub const fn fit(&mut self) {
        self.held = None;
    }

    /// Shows one page, or all.
    pub fn turn_to(&mut self, page: Option<usize>) {
        self.page = page.filter(|p| *p < self.full.len());
        self.held = None;
    }

    pub fn choose(&mut self, layer: usize) {
        self.layer = layer.min(LAYERS.len() - 1);
    }

    /// Says how much of the window something lies over: left, top, right, bottom.
    pub const fn covered(&mut self, under: [u32; 4]) {
        self.under = under;
    }

    pub const fn tap(&mut self, x: f64, y: f64) {
        self.tapped = Some((x, y));
    }

    pub fn let_go(&mut self) {
        self.picked = None;
        self.told = None;
    }

    /// The page at a texel, and where in it.
    fn spot(&self, (x, y): At) -> Option<(usize, u32, u32)> {
        if x < 0.0 || y < 0.0 {
            return None;
        }
        let (x, y) = (x as u32, y as u32);
        let (n, across) = self.grid();
        let (col, row) = (x / CELL, y / CELL);
        let page = row.checked_mul(across)? + col;
        let (x, y) = (x % CELL, y % CELL);
        (col < across && page < n && x < PAGE && y < PAGE)
            .then(|| (self.page.unwrap_or(0) + page as usize, x, y))
    }

    /// The picture that has a frame around it, as [`Laid`] has it.
    fn framed(&self, d: &Drawn) -> Option<[i32; 4]> {
        let (n, across) = self.grid();
        let i = d.page.checked_sub(self.page.unwrap_or(0))? as u32;
        if i >= n {
            return None;
        }
        let (x, y) = (i % across * CELL + d.at.0, i / across * CELL + d.at.1);
        Some([x, y, x + d.size.0, y + d.size.1].map(|v| v as i32))
    }

    /// What to draw in a window, for a part of it that begins at `from`. Learns from the renderer what is on the pages.
    pub fn lay(
        &mut self,
        renderer: &Renderer,
        supply: &dyn Supply,
        window: (u32, u32),
        from: (u32, u32),
    ) -> Laid {
        self.window = window;
        if self.rest == 0 || self.full.len() != renderer.page_count() {
            self.rest = COUNTS;
            (self.pictures, self.full) = renderer.fullness();
            self.page = self.page.filter(|p| *p < self.full.len());
        }
        self.rest -= 1;
        if let Some((x, y)) = self.tapped.take() {
            let found = self.spot(self.texel(x, y));
            self.picked = found.and_then(|(p, x, y)| renderer.picture_at(p, x, y));
        }
        let drawn = self.picked.and_then(|(key, i)| renderer.drawn(key, i));
        // It may have made room for another meanwhile.
        self.picked = self.picked.filter(|_| drawn.is_some());
        self.told = self.picked.zip(drawn).map(|((key, i), d)| {
            let (mut name, mut facts) = if key.0 == supply.realm() {
                supply.told(key.1)
            } else {
                Default::default()
            };
            if name.is_empty() {
                name = "A picture of another view".into();
            }
            facts.push(("Size", format!("{} × {} pixels", d.size.0, d.size.1)));
            if d.drawings > 1 {
                facts.push(("Drawing", format!("{} of {}", i + 1, d.drawings)));
                facts.push(("Speed", format!("{:.0} drawings a second", d.rate)));
            }
            facts.push(("Page", (d.page + 1).to_string()));
            facts.push(("In use", if d.seen { "Yes" } else { "Not now" }.into()));
            Told { name, facts }
        });
        let (n, across) = self.grid();
        let (up, down) = SCALES[self.view().0];
        let origin = self.origin();
        Laid {
            origin: [origin.0 - from.0 as i32, origin.1 - from.1 as i32],
            up,
            down,
            across: across as i32,
            first: self.page.unwrap_or(0) as i32,
            count: n as i32,
            layer: self.layer as i32,
            framed: drawn.and_then(|d| self.framed(&d)).unwrap_or_default(),
        }
    }

    pub fn panel(&self) -> Panel<'_> {
        Panel {
            page: self.page,
            full: &self.full,
            pictures: self.pictures,
            zoom: (Self::by(self.view().0) * 100.0).round() as i32,
            fits: self.held.is_none(),
            layers: LAYERS,
            layer: self.layer,
            picked: self.told.as_ref(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn four(window: (u32, u32)) -> Sheets {
        Sheets {
            window,
            full: vec![50; 4],
            ..Sheets::default()
        }
    }

    #[test]
    fn all_pages_fit_in_what_is_free() {
        for (window, across) in [((1280, 800), 2), ((400, 1800), 1), ((3000, 400), 4)] {
            let mut s = four(window);
            assert_eq!(s.grid(), (4, across), "{window:?}");
            s.covered([10, 50, 30, 200]);
            let (n, across) = s.grid();
            let (size, by, from) = (s.extent(n, across), Sheets::by(s.view().0), s.origin());
            assert!(from.0 >= 10 && from.1 >= 50, "{window:?} {from:?}");
            assert!(f64::from(from.0) + size.0 * by <= f64::from(window.0) - 29.0);
            assert!(f64::from(from.1) + size.1 * by <= f64::from(window.1) - 199.0);
        }
    }

    #[test]
    fn what_is_under_the_pointer_stays_there() {
        let mut s = four((1280, 800));
        for steps in [1, 3, 4, -2, -1] {
            let before = s.texel(500.0, 300.0);
            s.step(steps, 500.0, 300.0);
            let after = s.texel(500.0, 300.0);
            let off = (before.0 - after.0).abs().max((before.1 - after.1).abs());
            assert!(off * Sheets::by(s.view().0) <= 1.0, "{before:?} {after:?}");
        }
        s.step(99, 0.0, 0.0);
        assert_eq!(s.view().0, SCALES.len() - 1);
        s.fit();
        assert!(s.panel().fits);
    }

    #[test]
    fn a_drag_moves_it_as_far_as_the_finger() {
        let mut s = four((1280, 800));
        s.step(6, 640.0, 400.0);
        let before = s.origin();
        s.drag(30.0, -12.0);
        assert_eq!(s.origin(), (before.0 + 30, before.1 - 12));
    }

    #[test]
    fn a_spot_is_found_on_its_page() {
        let mut s = four((1280, 800));
        let at = |x: u32, y: u32| (f64::from(x) + 0.5, f64::from(y) + 0.5);
        assert_eq!(s.spot(at(5, 6)), Some((0, 5, 6)));
        assert_eq!(s.spot(at(CELL + 5, CELL + 6)), Some((3, 5, 6)));
        assert_eq!(s.spot(at(PAGE + 2, 6)), None);
        assert_eq!(s.spot((-1.0, 6.0)), None);
        s.turn_to(Some(2));
        assert_eq!(s.spot(at(5, 6)), Some((2, 5, 6)));
        assert_eq!(s.spot(at(CELL + 5, 6)), None);
    }

    #[test]
    fn each_layer_has_a_case() {
        let text = include_str!("sheets.wgsl");
        for i in 1..LAYERS.len() {
            assert_eq!(text.matches(&format!("case {i}: ")).count(), 1, "{i}");
        }
        assert!(!text.contains(&format!("case {}: ", LAYERS.len())));
        assert!(text.contains(&format!("const GAP = {GAP};")));
    }
}
