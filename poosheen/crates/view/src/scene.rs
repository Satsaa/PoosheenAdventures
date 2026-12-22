//! From an area of a world to what the renderer draws. The looks come from an [`Art`]; everything that follows
//! from the map alone (lamps, particles, what is in view) is worked out here.

use crate::away::{Asked, Away};
use crate::drift::{Around, Ground, Source};
use crate::frame::{CHUNK, Fetch, Lamp, Piece, Pose, Sprite, StripId, Supply};
use crate::kiln::Kiln;
use crate::shade::{self, Caster, Memory, Shades, Spot};
use art::Palette;
use content::mood::Origin;
use content::{Content, Ref};
use core_::{Area, Cell, Dir8, Form, Placed, Point, Rng, Tile, Tri, World};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// How a thing looks and shines.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub strip: StripId,
    /// Where its pivot goes, in pixels from the north-west corner of the tile it was placed at.
    pub at: Point,
    /// Pixels it is raised above its level, as on a bridge.
    pub up: i32,
    /// See [`Sprite::sort`].
    pub sort: i16,
    pub pose: Pose,
    pub swap: u16,
    pub light: Option<content::Light>,
    /// Where on the picture its light sits: pixels from `at`. How high it hangs is said by the light.
    pub light_at: Point,
    /// How wide from its middle and how high it stands in the light of lamps, in pixels. What shines itself, or
    /// is only looked at, throws no shadow.
    pub casts: Option<(f32, f32)>,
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
    /// The ground of a chunk of [`CHUNK`] tiles, placed in pixels of the area.
    fn pieces(&self, area: &Area, chunk: Point) -> Vec<Piece>;
    /// A thing, or `None` for one that is not seen. `beside` says on which sides another of its kind stands.
    fn body(&self, area: &Area, thing: &Placed, beside: &[Dir8]) -> Option<Body>;
    fn swap(&self, _id: u16) -> Vec<(u16, u16)> {
        Vec::new()
    }
    /// Pixels a bridge raises whoever stands on a spot, given in pixels of the area.
    fn lift(&self, _area: &Area, _at: Point) -> i32 {
        0
    }
    /// Steady lamps that are no things, such as lit windows, placed in pixels of the area.
    fn lamps(&self, _area: &Area) -> Vec<Lamp> {
        Vec::new()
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
    /// Has been moved, and may be again.
    roams: bool,
}

/// Pieces of a size needed to cover a length, at least one.
pub fn cuts(length: i32, size: i32) -> i32 {
    ((length + size - 1) / size).max(1)
}

/// The light a tile of glowing ground gives, with its reach in tiles.
fn ember(content: &Content, palette: &Palette, cell: &Cell) -> Option<Lamp> {
    if cell.form == Form::Void || usize::from(cell.material) >= content.materials.len() {
        return None;
    }
    let m = &content.materials[Ref::new(cell.material)];
    let color = palette.rows.get(usize::from(m.ramp.index))?[4];
    (m.glow > 0.5).then(|| Lamp {
        at: Point::new(0, 0),
        z: 0,
        up: 0,
        reach: 3.6,
        color: [0, 1, 2].map(|i| f32::from(color[i]) / 255.0),
        power: m.glow * 0.6,
    })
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
    pub away: Option<Arc<Away>>,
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
            away: None,
        }
    }

    /// Leaves all pictures to someone else: see [`Away`].
    pub fn away(art: Arc<dyn Art>) -> Self {
        Self {
            away: Some(Arc::default()),
            ..Self::patient(art)
        }
    }

    fn note(&self, asked: Asked) {
        if let Some(a) = &self.away {
            a.note(asked);
        }
    }
}

/// Everything that is seen of an area's things, with its index there.
pub fn bodies<'a>(
    area: &'a Area,
    art: &'a dyn Art,
) -> impl Iterator<Item = (usize, &'a Placed, Body)> {
    let spots: HashMap<(Point, i8), u16> = area
        .things
        .iter()
        .map(|t| ((t.at, t.level), t.thing))
        .collect();
    area.things.iter().enumerate().filter_map(move |(i, t)| {
        let beside: Vec<Dir8> = Dir8::ALL
            .into_iter()
            .filter(|d| {
                let (dx, dy) = d.delta();
                let next = Point::new(t.at.x + dx, t.at.y + dy);
                !d.diagonal() && spots.get(&(next, t.level)) == Some(&t.thing)
            })
            .collect();
        Some((i, t, art.body(area, t, &beside)?))
    })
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
    /// Light that glowing ground and lit windows give, sorted by row.
    embers: Vec<Lamp>,
    farthest: i32,
    /// The things that roam.
    roaming: Vec<u32>,
    memory: Memory,
}

impl Scene {
    pub fn new(world: Arc<World>, index: usize, studio: Studio, content: Arc<Content>) -> Self {
        let area = &world.areas[index];
        let px = studio.art.px();
        // The pictures of walls are a tile high for each tier, however deep they lie.
        let tier = px;
        let across = cuts(area.w, CHUNK);
        let mut grid = vec![Vec::new(); (across * cuts(area.h, CHUNK)) as usize];
        let mut things = Vec::new();
        let mut farthest = 0;
        studio.note(Asked::Things(index as u32));
        for (i, t, body) in bodies(area, &*studio.art) {
            let at = Point::new(t.at.x * px + body.at.x, t.at.y * px + body.at.y - body.up);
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
                z: i32::from(t.level) * tier + body.up,
                ahead: Rng::new(t.seed).fork("clock").range(0.0, 16.0) as f32,
                seed: t.seed,
                roams: false,
            });
        }
        let mut falls = Vec::new();
        let mut embers = Vec::new();
        for y in 0..area.h {
            for x in 0..area.w {
                let p = Point::new(x, y);
                // One lamp for a few tiles of lava is enough, as they reach over each other.
                if (x + y / 2 * 2) % 4 == 0
                    && y % 2 == 0
                    && let Some(l) = area
                        .tile(p)
                        .and_then(Tile::whole)
                        .and_then(|c| ember(&content, studio.art.palette(), &c))
                {
                    let l = Lamp {
                        at: Point::new(x * px + px / 2, y * px + px / 2),
                        reach: l.reach * px as f32,
                        up: px / 2,
                        z: area
                            .cell(p, Tri::S)
                            .map_or(0, |c| i32::from(c.level) * tier),
                        ..l
                    };
                    farthest = farthest.max((l.reach * 1.5) as i32 + px);
                    embers.push(l);
                }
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
        for l in studio.art.lamps(area) {
            farthest = farthest.max((l.reach * 1.5) as i32 + px);
            embers.push(l);
        }
        embers.sort_by_key(|l| (l.at.y, l.at.x));
        Self {
            index,
            studio,
            content,
            land: next_id(),
            things,
            grid,
            across,
            falls,
            embers,
            farthest,
            roaming: Vec::new(),
            memory: Memory::default(),
            world,
        }
    }

    /// Whether the land hangs in the sky, so that one sees that around it.
    pub fn floats(&self) -> bool {
        let area = self.area();
        let corner = area.cell(Point::new(0, 0), Tri::N).map(|c| c.form);
        area.dim.is_none() && corner == Some(Form::Void)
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
        let first = self
            .embers
            .partition_point(|l| l.at.y < from.y - self.farthest);
        out.extend(
            self.embers[first..]
                .iter()
                .take_while(|l| l.at.y <= to.y + self.farthest)
                .filter(|l| {
                    let r = l.reach as i32;
                    l.at.x + r >= from.x && l.at.x - r <= to.x
                }),
        );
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

    /// Works out the shadows of lamps as [`Scene::lamps`] gave them. Those nearest to the middle of a box come first,
    /// and if there are too many the rest has none.
    pub fn shade(&mut self, from: Point, to: Point, lamps: &mut [Lamp], out: &mut Shades) {
        let px = self.studio.art.px();
        out.clear(px);
        let middle = Point::new((from.x + to.x) / 2, (from.y + to.y) / 2);
        let off = |l: &Lamp| (l.at.x - middle.x).pow(2) + (l.at.y - middle.y).pow(2);
        lamps.sort_by_key(|l| (off(l), l.at.y, l.at.x));
        // Only lamps that move have to be found out about, as all others are remembered.
        let roaming = || self.roaming.iter().map(|&i| &self.things[i as usize]);
        let carried: Vec<Point> = roaming()
            .filter(|t| t.body.light.is_some())
            .map(|t| Point::new(t.at.x + t.body.light_at.x, t.at.y + t.body.light_at.y))
            .collect();
        let casts = |t: &Standing, l: &Lamp, r: i32| {
            let (radius, height) = t.body.casts?;
            let near = (t.z - l.z).abs() < px / 2
                && (t.at.x - l.at.x).abs() < r
                && (t.at.y - l.at.y).abs() < r;
            near.then_some(Caster {
                at: (t.at.x as f32, (t.at.y + t.z) as f32),
                radius,
                height,
            })
        };
        let mut memory = std::mem::take(&mut self.memory);
        for l in lamps.iter().take(shade::MOST) {
            let spot = Spot {
                at: l.at,
                z: l.z,
                up: l.up,
            };
            // Flames shrink by an eighth at most, see above.
            let far = l.reach * 1.15 + 1.0;
            let r = far as i32 + px;
            let still = || {
                let (a, b) = (
                    Point::new(l.at.x - r, l.at.y - r),
                    Point::new(l.at.x + r, l.at.y + r),
                );
                self.near(a, b)
                    .filter(|t| !t.roams)
                    .filter_map(|t| casts(t, l, r))
                    .collect()
            };
            let stays = !carried.contains(&l.at);
            let moving: Vec<Caster> = roaming().filter_map(|t| casts(t, l, r)).collect();
            let row = memory.row(self.area(), px, (spot, far, stays), still, &moving);
            out.rows.push(row);
        }
        self.memory = memory;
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

    /// Puts a thing on another spot of the map, for whoever moves the living.
    pub fn put(&mut self, index: usize, at: Point, level: i8) {
        let Ok(i) = self
            .things
            .binary_search_by_key(&(index as u32), |t| t.index)
        else {
            return;
        };
        let up = self.studio.art.lift(self.area(), at);
        let at = Point::new(at.x, at.y - up);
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
        if !std::mem::replace(&mut self.things[i].roams, true) {
            self.roaming.push(i as u32);
            self.memory.forget();
        }
        self.things[i].at = at;
        self.things[i].z = i32::from(level) * self.studio.art.px() + up;
    }
}

impl Supply for Scene {
    fn realm(&self) -> u64 {
        self.studio.realm
    }

    fn land(&self) -> u64 {
        self.land
    }

    fn gloom(&self) -> Option<(u32, &[f32])> {
        let a = self.area();
        (!a.shade.is_empty()).then_some((a.w as u32, &a.shade))
    }

    fn px(&self) -> i32 {
        self.studio.art.px()
    }

    fn palette(&self) -> &Palette {
        self.studio.art.palette()
    }

    fn strip(&self, id: StripId) -> Fetch {
        let s = &self.studio;
        match (&s.away, &s.kiln) {
            (Some(a), _) => a.ask(id),
            (_, Some(k)) => k.ask(id),
            _ => s.art.strip(id),
        }
    }

    fn pieces(&self, chunk: Point) -> Vec<Piece> {
        let area = self.area();
        let some =
            chunk.x >= 0 && chunk.y >= 0 && chunk.x * CHUNK < area.w && chunk.y * CHUNK < area.h;
        if some {
            self.studio.note(Asked::Ground(self.index as u32, chunk));
            self.studio.art.pieces(area, chunk)
        } else {
            Vec::new()
        }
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
            z: i32::from(cell.level) * px,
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
