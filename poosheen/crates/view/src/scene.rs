//! From an area of a world to what the renderer draws. The looks come from an [`Art`]; everything that follows
//! from the map alone (lamps, particles, what is in view) is worked out here.

use crate::drift::{Around, Ground, Source};
use crate::frame::{CHUNK, Fetch, Lamp, Piece, Pose, Sprite, StripId, Supply};
use crate::kiln::Kiln;
use art::Palette;
use content::mood::Origin;
use content::{Content, Ref};
use core_::{Area, AreaKind, Cell, Form, Placed, Point, Rng, Tri, World};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// How a thing looks and shines.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub strip: StripId,
    /// Where its pivot goes, in pixels from the north-west corner of the tile it was placed at.
    pub at: Point,
    /// See [`Sprite::sort`].
    pub sort: i16,
    pub pose: Pose,
    pub swap: u16,
    pub light: Option<content::Light>,
    /// Where on the picture its light sits: pixels from `at`. How high it hangs is said by the light.
    pub light_at: Point,
}

/// The looks of a world at one density: the one thing a maker of pictures has to provide.
///
/// Called from several threads at once, and must answer the same question the same way.
pub trait Art: Send + Sync {
    /// Pixels per tile.
    fn px(&self) -> i32;
    fn palette(&self) -> &Palette;
    /// Makes a picture. May take its time: windows call it on other threads where there are any.
    fn strip(&self, id: StripId) -> Fetch;
    /// The ground of the tiles from `from` up to but without `to`, placed in pixels of the area.
    fn pieces(&self, area: &Area, from: Point, to: Point) -> Vec<Piece>;
    /// A thing, or `None` for one that is not seen.
    fn body(&self, area: &Area, thing: &Placed) -> Option<Body>;
    fn swap(&self, _id: u16) -> Vec<(u16, u16)> {
        Vec::new()
    }
    /// Tiles a tier is high.
    fn rise(&self, kind: AreaKind) -> i32 {
        if kind == AreaKind::Built { 1 } else { 2 }
    }
    /// Ramp and tone of ground on the overview. Without an answer, the material's own ramp.
    fn dab(&self, _cell: &Cell) -> Option<(u16, u8)> {
        None
    }
    /// The same for things worth seeing from afar, such as trees and houses.
    fn dab_thing(&self, _thing: &Placed) -> Option<(u16, u8)> {
        None
    }
}

struct Standing {
    index: u32,
    body: Body,
    at: Point,
    z: i32,
    ahead: f32,
    seed: u64,
}

/// Pieces of a size needed to cover a length, at least one.
pub fn cuts(length: i32, size: i32) -> i32 {
    ((length + size - 1) / size).max(1)
}

fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// An [`Art`] shared by the areas of a world, with the workers that make its pictures.
#[derive(Clone)]
pub struct Studio {
    pub art: Arc<dyn Art>,
    pub realm: u64,
    kiln: Option<Arc<Kiln>>,
}

impl Studio {
    /// Makes pictures on other threads, where there are threads.
    pub fn new(art: Arc<dyn Art>) -> Self {
        Self {
            kiln: Kiln::new(&art).map(Arc::new),
            ..Self::patient(art)
        }
    }

    /// Makes every picture the moment it is asked for, and waits.
    pub fn patient(art: Arc<dyn Art>) -> Self {
        Self {
            art,
            realm: next_id(),
            kiln: None,
        }
    }
}

/// One area, ready to be looked at.
pub struct Scene {
    pub world: Arc<World>,
    pub index: usize,
    pub studio: Studio,
    content: Arc<Content>,
    land: u64,
    things: Vec<Standing>,
    /// Things by chunk of their spot.
    grid: Vec<Vec<u32>>,
    across: i32,
    falls: Vec<Source>,
    farthest: i32,
}

impl Scene {
    pub fn new(world: Arc<World>, index: usize, studio: Studio, content: Arc<Content>) -> Self {
        let area = &world.areas[index];
        let px = studio.art.px();
        let tier = studio.art.rise(area.kind) * px;
        let across = cuts(area.w, CHUNK);
        let mut grid = vec![Vec::new(); (across * cuts(area.h, CHUNK)) as usize];
        let mut things = Vec::new();
        let mut farthest = 0;
        for (i, t) in area.things.iter().enumerate() {
            let Some(body) = studio.art.body(area, t) else {
                continue;
            };
            let at = Point::new(t.at.x * px + body.at.x, t.at.y * px + body.at.y);
            let chunk = (at.y.div_euclid(px * CHUNK) * across + at.x.div_euclid(px * CHUNK))
                .clamp(0, grid.len() as i32 - 1);
            grid[chunk as usize].push(things.len() as u32);
            if let Some(l) = body.light {
                farthest = farthest.max(((l.reach * 1.5 + l.height) * px as f32) as i32 + 1);
            }
            things.push(Standing {
                index: i as u32,
                body,
                at,
                z: i32::from(t.level) * tier,
                ahead: Rng::new(t.seed).fork("clock").range(0.0, 16.0) as f32,
                seed: t.seed,
            });
        }
        let mut falls = Vec::new();
        for y in 0..area.h {
            for x in 0..area.w {
                let p = Point::new(x, y);
                if let Some(Form::Fall { row: 0, .. }) = area.cell(p, Tri::S).map(|c| c.form) {
                    let level = area.cell(p, Tri::S).map_or(0, |c| c.level);
                    falls.push(Source {
                        at: Point::new(x * px + px / 2, y * px + px),
                        z: i32::from(level) * tier,
                        up: 0,
                        seed: 1,
                    });
                }
            }
        }
        Self {
            index,
            studio,
            content,
            land: next_id(),
            things,
            grid,
            across,
            falls,
            farthest,
            world,
        }
    }

    pub fn area(&self) -> &Area {
        &self.world.areas[self.index]
    }

    /// Things standing in chunks that touch a box of pixels.
    fn near(&self, from: Point, to: Point) -> impl Iterator<Item = &Standing> {
        let side = self.studio.art.px() * CHUNK;
        let down = self.grid.len() as i32 / self.across;
        let ys =
            from.y.div_euclid(side).clamp(0, down - 1)..=to.y.div_euclid(side).clamp(0, down - 1);
        let xs = from.x.div_euclid(side).clamp(0, self.across - 1)
            ..=to.x.div_euclid(side).clamp(0, self.across - 1);
        ys.flat_map(move |y| xs.clone().map(move |x| (y * self.across + x) as usize))
            .flat_map(|c| &self.grid[c])
            .map(|&i| &self.things[i as usize])
    }

    /// Things that may show in a box of pixels.
    pub fn sprites(&self, from: Point, to: Point, out: &mut Vec<Sprite>) {
        // Tall things show above their spot, wide ones beside it.
        let px = self.studio.art.px();
        let (a, b) = (
            Point::new(from.x - 8 * px, from.y - 4 * px),
            Point::new(to.x + 8 * px, to.y + 14 * px),
        );
        out.extend(self.near(a, b).map(|t| Sprite {
            strip: t.body.strip,
            at: t.at,
            z: t.z,
            sort: t.body.sort,
            pose: t.body.pose,
            swap: t.body.swap,
            hold: None,
            ahead: t.ahead,
        }));
    }

    pub fn lamps(&self, from: Point, to: Point, seconds: f64, out: &mut Vec<Lamp>) {
        let px = self.studio.art.px() as f32;
        let f = self.farthest;
        let (a, b) = (
            Point::new(from.x - f, from.y - f),
            Point::new(to.x + f, to.y + f),
        );
        for t in self.near(a, b) {
            let Some(l) = t.body.light else { continue };
            // An unsteady flame changes a few times a second and is held in between.
            let mut own = Rng::new(t.seed).fork("flame");
            let beat = libm::floor(seconds * 9.0 + own.unit());
            let low = own.nth(beat as i64 as u64).unit() as f32 * l.flicker;
            let reach = l.reach * px * (1.0 - 0.12 * low);
            let at = Point::new(t.at.x + t.body.light_at.x, t.at.y + t.body.light_at.y);
            let up = (l.height * px) as i32;
            let r = (reach * 1.5) as i32 + up;
            if at.x + r < from.x || at.x - r > to.x || at.y + r < from.y || at.y - r > to.y {
                continue;
            }
            out.push(Lamp {
                at,
                z: t.z,
                up,
                reach,
                color: [16, 8, 0].map(|s| (l.color >> s & 255) as f32 / 255.0),
                power: l.power * (1.0 - 0.4 * low),
            });
        }
    }

    /// The thing whose spot is nearest to a pixel, within about so many tiles. Its index in the area.
    pub fn thing_near(&self, p: Point, tiles: i32) -> Option<usize> {
        let px = self.studio.art.px();
        let far = |t: &&Standing| {
            // People point at the body, which is drawn above the spot.
            let (dx, dy) = (t.at.x - p.x, t.at.y - px / 2 - p.y);
            dx * dx + dy * dy
        };
        let r = (tiles + 1) * px;
        self.near(Point::new(p.x - r, p.y - r), Point::new(p.x + r, p.y + r))
            .min_by_key(far)
            .filter(|t| far(t) < r * r / 2)
            .map(|t| t.index as usize)
    }

    /// Where a thing is now, in pixels.
    pub fn spot(&self, index: usize) -> Option<Point> {
        let i = self
            .things
            .binary_search_by_key(&(index as u32), |t| t.index)
            .ok()?;
        Some(self.things[i].at)
    }

    /// Puts a thing somewhere else, for whoever moves the living.
    pub fn put(&mut self, index: usize, at: Point, level: i8) {
        let Ok(i) = self
            .things
            .binary_search_by_key(&(index as u32), |t| t.index)
        else {
            return;
        };
        let side = self.studio.art.px() * CHUNK;
        let (across, last) = (self.across, self.grid.len() as i32 - 1);
        let chunk = |p: Point| {
            (p.y.div_euclid(side) * across + p.x.div_euclid(side)).clamp(0, last) as usize
        };
        let (old, new) = (chunk(self.things[i].at), chunk(at));
        if old != new {
            self.grid[old].retain(|&k| k as usize != i);
            self.grid[new].push(i as u32);
        }
        self.things[i].at = at;
        self.things[i].z =
            i32::from(level) * self.studio.art.rise(self.area().kind) * self.studio.art.px();
    }
}

impl Supply for Scene {
    fn realm(&self) -> u64 {
        self.studio.realm
    }

    fn land(&self) -> u64 {
        self.land
    }

    fn px(&self) -> i32 {
        self.studio.art.px()
    }

    fn palette(&self) -> &Palette {
        self.studio.art.palette()
    }

    fn strip(&self, id: StripId) -> Fetch {
        self.studio
            .kiln
            .as_ref()
            .map_or_else(|| self.studio.art.strip(id), |k| k.ask(id))
    }

    fn pieces(&self, chunk: Point) -> Vec<Piece> {
        let area = self.area();
        let from = Point::new((chunk.x * CHUNK).max(0), (chunk.y * CHUNK).max(0));
        let to = Point::new(
            ((chunk.x + 1) * CHUNK).min(area.w),
            ((chunk.y + 1) * CHUNK).min(area.h),
        );
        if from.x >= to.x || from.y >= to.y {
            return Vec::new();
        }
        self.studio.art.pieces(area, from, to)
    }

    fn swap(&self, id: u16) -> Vec<(u16, u16)> {
        self.studio.art.swap(id)
    }
}

impl Around for Scene {
    fn px(&self) -> i32 {
        self.studio.art.px()
    }

    fn ground(&self, at: Point) -> Option<Ground> {
        let px = self.studio.art.px();
        let tile = Point::new(at.x.div_euclid(px), at.y.div_euclid(px));
        let f = |v: i32| (v.rem_euclid(px) as f32 + 0.5) / px as f32;
        let area = self.area();
        let cell = area.cell(tile, Tri::at(f(at.x), f(at.y)))?;
        (cell.form != Form::Void).then(|| Ground {
            z: i32::from(cell.level) * self.studio.art.rise(area.kind) * px,
            liquid: matches!(cell.form, Form::Liquid { .. }),
        })
    }

    fn sources(&self, of: &Origin, from: Point, to: Point, out: &mut Vec<Source>) {
        let inside = |p: Point| p.x >= from.x && p.y >= from.y && p.x <= to.x && p.y <= to.y;
        let px = self.studio.art.px() as f32;
        match of {
            Origin::Air | Origin::Liquid => {}
            Origin::Falls => out.extend(self.falls.iter().filter(|s| inside(s.at))),
            Origin::Flames(least) => out.extend(self.near(from, to).filter_map(|t| {
                let l = t.body.light.filter(|l| l.flicker >= *least)?;
                let at = Point::new(t.at.x + t.body.light_at.x, t.at.y + t.body.light_at.y);
                inside(at).then_some(Source {
                    at,
                    z: t.z,
                    // The particle says how high above a flame of half a tile it starts.
                    up: ((l.height - 0.5) * px) as i32,
                    seed: t.seed,
                })
            })),
            Origin::Things(tag) => {
                let carries = |thing: u16| {
                    usize::from(thing) < self.content.things.len()
                        && self.content.things[Ref::new(thing)]
                            .tags
                            .iter()
                            .any(|t| t.0 == tag.0)
                };
                let area = self.area();
                out.extend(self.near(from, to).filter_map(|t| {
                    (inside(t.at) && carries(area.things[t.index as usize].thing)).then_some(
                        Source {
                            at: t.at,
                            z: t.z,
                            up: 0,
                            seed: t.seed,
                        },
                    )
                }));
            }
        }
    }

    fn open_sky(&self) -> bool {
        self.area().dim.is_none()
    }
}
