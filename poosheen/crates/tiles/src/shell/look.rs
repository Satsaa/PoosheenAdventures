//! What a building's surfaces show: courses, beams, windows, doors, shingles.

use super::cover::Laid;
use super::form::{Block, S, SE, SIDES, SW};
use super::wall::{Built, is_inner};
use super::{Hit, House, Kind, Pane, WindowLight, index, pick};
use crate::bake::{FLAT, Frame, Stock, facing};
use crate::noise::{hash, noise, unit};
use crate::paint::{Ink, MIDDLE, Spot};
use content::{DoorLook, RoofForm};
use core_::{Building, Dir8, Point, Stand, Tri};

/// What a family and a building chose where their shell leaves a choice.
pub struct Choice {
    pub walls: u16,
    upper: u16,
    pub roof: u16,
    tower: u16,
    pub trim: u16,
    pub gate: DoorLook,
    shutters: Option<u16>,
    boxes: Option<u16>,
    cloth: u16,
    sign: bool,
    climber: Option<u16>,
    /// Share of its windows that are ever lit.
    lit: f32,
}

impl Choice {
    pub const fn tower(&self) -> u16 {
        self.tower
    }

    pub const fn upper(&self) -> u16 {
        self.upper
    }

    pub const fn shutters(&self) -> Option<u16> {
        self.shutters
    }

    pub const fn boxes(&self) -> Option<u16> {
        self.boxes
    }

    pub const fn cloth(&self) -> u16 {
        self.cloth
    }

    pub const fn sign(&self) -> bool {
        self.sign
    }

    pub const fn climber(&self) -> Option<u16> {
        self.climber
    }

    #[cfg(test)]
    pub const fn walls(&self) -> (u16, u16) {
        (self.walls, self.upper)
    }

    pub fn of(stock: &Stock, b: &Building) -> Self {
        let shell = &stock.shells[usize::from(b.shell)];
        let family = |n: i32| hash(b.family as i32, n, 0xfa);
        let own = |n: i32| hash(b.seed as i32, n, 0x09);
        // A few in a town do it their own way.
        let mostly = |n: i32| {
            if unit(own(n), 1) < 0.22 {
                own(n)
            } else {
                family(n)
            }
        };
        // The curtain and all its towers hire the same masons. Each craft can
        // borrow separately from another town, with a bias toward local work.
        let local = if b.stands.is_empty() {
            None
        } else {
            stock
                .fortifications
                .iter()
                .find(|f| f.wall.index == b.shell || f.tower.index == b.shell)
        };
        let style = super::run::style(b);
        let craft = |n: u32, borrow: f32| {
            let Some(local) = local else { return shell };
            let of = &stock.fortifications;
            let source = if unit(style, n) < borrow {
                &of[(unit(style, n + 1) * of.len() as f32) as usize]
            } else {
                local
            };
            &stock.shells[usize::from(source.wall.index)]
        };
        let stone = if local.is_some() { style } else { family(1) };
        let walls = index(pick(&craft(10, 0.42).walls, stone));
        let gate = DoorLook {
            head: match craft(12, 0.52).door.head {
                content::Head::Square if unit(style, 19) < 0.55 => content::Head::Arched,
                head => head,
            },
            ..craft(14, 0.4).door
        };
        let maybe = |of: &[(content::Ref<content::Ramp>, f32)], n: i32| {
            let some: f32 = of.iter().map(|b| b.1).sum();
            (unit(own(n), 3) < some.min(1.0)).then(|| index(pick(of, own(n))))
        };
        // A town has a roof of its own and a second one, and once in a while somebody wants another.
        let mut roofs = shell.roof.materials.clone();
        let taste = |m: &_| rank(m, b.family);
        roofs.sort_by(|m, n| taste(n).total_cmp(&taste(m)));
        let roof = match unit(own(3), 2) {
            u if u < 0.04 => index(pick(&roofs, own(3))),
            u if u < 0.3 && roofs.len() > 1 => roofs[1].0.index,
            _ => index(roofs.first().map(|r| r.0)),
        };
        Self {
            walls,
            roof,
            tower: shell
                .towers
                .as_ref()
                .and_then(|t| pick(&t.materials, family(9)))
                .map_or(roof, |m| m.index),
            upper: pick(&shell.upper, family(2)).map_or(walls, |m| m.index),
            trim: index(pick(&craft(16, 0.45).trim, family(4))),
            gate,
            shutters: shell
                .windows
                .as_ref()
                .and_then(|w| pick(&w.shutters, mostly(5)))
                .map(|r| r.index),
            boxes: shell.windows.as_ref().and_then(|w| maybe(&w.boxes, 6)),
            cloth: shell
                .awning
                .as_ref()
                .map_or(0, |a| index(pick(&a.cloths, own(7)))),
            sign: unit(own(8), 0) < shell.sign && b.ruin < 30,
            climber: maybe(&shell.climbers, 12),
            lit: shell
                .windows
                .as_ref()
                .and_then(|w| w.lit)
                .filter(|_| b.ruin == 0)
                .map_or(0.0, |l| (l.share * (0.7 + 0.6 * unit(own(10), 1))).min(1.0)),
        }
    }
}

/// Where a material stands in a family's taste. It depends on nothing but the two and the weight, so shells that
/// share materials come to the same choice.
fn rank((m, weight): &(content::Ref<content::Material>, f32), family: u32) -> f32 {
    let u = unit(hash(family as i32, i32::from(m.index), 0x400f), 0).max(1e-6);
    libm::powf(u, 1.0 / weight.max(0.01))
}

pub const fn plain(ramp: u16, step: f32) -> Ink {
    Ink {
        ramp,
        step,
        lean: [0.0; 2],
        rise: 0.0,
        glow: 0.0,
    }
}

const NORTH: Frame = Frame {
    out: [0.0, 0.8, 0.6],
    along: [1.0, 0.0, 0.0],
    down: [0.0, 0.6, -0.8],
};

/// A [`Hit`] in numbers to reckon with.
pub struct At {
    pub kind: Kind,
    pub block: u8,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub under: i32,
    pub edge: bool,
}

impl From<&Hit> for At {
    fn from(h: &Hit) -> Self {
        Self {
            kind: h.kind,
            block: h.block,
            x: i32::from(h.x),
            y: i32::from(h.y),
            z: i32::from(h.z),
            under: i32::from(h.under),
            edge: h.edge,
        }
    }
}

impl House<'_> {
    /// The ink at a hit, how the surface lies, and the material it counts as. `laid` is what lies on a roof there, and
    /// `built` what a wall is built of.
    pub fn look(
        &self,
        stock: &Stock,
        h: &Hit,
        laid: Option<Laid>,
        built: Option<Built>,
    ) -> (Ink, Frame, u16) {
        let hit = h;
        let h = &At::from(h);
        match h.kind {
            Kind::Wall => {
                let (mut ink, frame, material) = self.wall(stock, h, built);
                // What shines does not mind.
                if ink.glow == 0.0 {
                    ink.step = (ink.step - self.under_eaves(h.block as usize, [h.x, h.y], h.under))
                        .max(0.0);
                }
                (ink, frame, material)
            }
            Kind::Roof => self.shingles(stock, h, laid),
            Kind::Eave => self.eave(h),
            Kind::Foot => self.foot_look(stock, h, built),
            Kind::Parapet => self.parapet(stock, h, built),
            Kind::Chimney => self.stack(stock, h, built),
            Kind::Awning => {
                let [x0, _, line] = self.awning.unwrap_or_default();
                let p = self.px;
                let stripe = ((h.x - x0) as f32 / (p * 0.19)).floor() as i32 % 2 == 0;
                let down = h.y - line;
                let hem = h.under > 0 || down as f32 > 0.34 * p - 3.0;
                let ramp = if stripe {
                    self.choice.cloth
                } else {
                    self.choice.trim
                };
                let step = if hem {
                    MIDDLE - 1.0
                } else if down < 2 {
                    MIDDLE + 2.0
                } else {
                    MIDDLE + 1.0
                };
                (plain(ramp, step), facing(Dir8::S), self.choice.walls)
            }
            Kind::Floor => {
                let spot = self.spot(h.x as f32, h.y as f32);
                let m = self.choice.walls;
                let n = noise(
                    h.x as f32 / self.px,
                    h.y as f32 / self.px,
                    0.22,
                    [64.0; 2],
                    self.b.seed,
                );
                let mut ink = stock.built_ink(self.rubble(), &spot);
                let gloom = self.gloom(self.blocks[h.block as usize].tower, h.x, h.y);
                // What fell lies below where it was.
                if n > 0.68 && gloom < 0.5 {
                    ink = plain(
                        stock.wall_ramp(m),
                        if n > 0.76 { MIDDLE + 1.0 } else { MIDDLE - 1.0 },
                    );
                } else {
                    ink.step -= 1.0;
                }
                ink.step = (ink.step - 2.0 * gloom).max(0.0);
                (ink, FLAT, self.rubble())
            }
            Kind::Thing => self.thing(stock, h, built),
            Kind::Dormer => self.dormer_wall(stock, h, built),
            Kind::Hood => self.hood(stock, h, laid),
            Kind::Leaf => (
                self.door_leaf(h.x as f32 + 0.5, h.y as f32 + 0.5, h.z),
                facing(Dir8::S),
                self.choice.walls,
            ),
            Kind::Bars | Kind::Gloom => (self.arch_look(hit), facing(Dir8::S), self.choice.walls),
            Kind::Rafter => (
                plain(self.beam(), MIDDLE - if h.under > 0 { 2.0 } else { 0.0 }),
                FLAT,
                self.choice.walls,
            ),
        }
    }

    /// What is seen from below of matter that hangs over the ground: the boards of a roof, and the dark side of all else.
    pub fn underside(&self, h: &Hit, ink: Ink) -> Ink {
        match h.kind {
            Kind::Roof | Kind::Eave | Kind::Hood => plain(self.beam(), 1.0),
            _ => Ink { step: 1.0, ..ink },
        }
    }

    pub fn rubble(&self) -> u16 {
        self.shell.plinth.map_or(self.choice.walls, |p| p.0.index)
    }

    /// The ramp of its beams and boards.
    pub fn beam(&self) -> u16 {
        self.shell.door.ramp.index
    }

    fn spot(&self, u: f32, v: f32) -> Spot {
        Spot {
            u: (u + 0.5) / self.px + 8.0,
            v: (v + 0.5) / self.px,
            px: [self.px; 2],
            period: [8.0, 8.0],
            time: 0.0,
            dice: None,
        }
    }

    /// The top of a broken wall.
    pub fn broken_top(&self, h: &At) -> bool {
        h.under <= i32::from(!h.edge) && self.b.ruin > 0
    }

    /// What was built there, or what it is built of where nothing is.
    pub fn made(&self, stock: &Stock, built: Option<Built>, material: u16) -> (Ink, Frame, u16) {
        built.map_or_else(
            || {
                let ink = plain(stock.wall_ramp(material), MIDDLE);
                (ink, facing(Dir8::S), material)
            },
            |b| {
                let (ink, frame) = b.seen();
                (ink, frame, b.material)
            },
        )
    }

    fn wall(&self, stock: &Stock, h: &At, built: Option<Built>) -> (Ink, Frame, u16) {
        let p = self.px;
        let k = &self.blocks[h.block as usize];
        let (fx, fy, z) = (h.x as f32 + 0.5, h.y as f32 + 0.5, h.z as f32 - 0.5);
        if let Some(step) = self.portal(fx, fy).and_then(|g| g.surround(z)) {
            return (
                plain(self.choice.trim, step),
                facing(Dir8::S),
                self.choice.walls,
            );
        }
        if self.broken_top(h) {
            let ink = plain(stock.wall_ramp(self.choice.walls), MIDDLE + 2.0);
            return (ink, FLAT, self.choice.walls);
        }
        let (mut ink, frame, material) = self.made(stock, built, self.choice.walls);
        // Seen through a hole: the inside of the far wall, plain and dark.
        if is_inner(k, fx, fy) {
            ink.step = (ink.step - 1.0 - 2.0 * self.gloom(k.tower, h.x, h.y)).max(0.0);
            return (ink, frame, material);
        }
        let base = self.base(fx, fy);
        if z > base as f32
            && let Some(step) = self.arch_stone(fx, fy, z)
        {
            return (plain(ink.ramp, step), frame, material);
        }
        if z < base as f32 + 1.0 && ink.glow == 0.0 {
            ink.step = 0.0;
        }
        if built.is_some_and(|b| !b.bare) {
            return (ink, frame, material);
        }
        if !self.runs() && self.over <= 0.0 && h.under < (p * 0.09) as i32 {
            ink.step -= 2.0;
        } else if self.b.ruin > 0 {
            // Green creeps up what nobody mends.
            let n = noise(fx / p, z / p, 0.5, [64.0; 2], self.b.seed ^ 77);
            if n > 0.75 {
                ink.step -= 1.0;
            }
        }
        (ink, frame, material)
    }

    /// Steps by which the eaves darken the wall under them: as far down as they reach out, for light that comes from as
    /// high as it is far.
    pub fn under_eaves(&self, block: usize, [px, py]: [i32; 2], under: i32) -> f32 {
        let k = &self.blocks[block];
        let (x, y) = (px as f32 + 0.5, py as f32 + 0.5);
        if matches!(k.roof, RoofForm::Flat { .. })
            || self.over <= 0.0
            || !self.roofed(k.tower, px, py)
        {
            return 0.0;
        }
        let side = k.nearest(x, y).0;
        let falls = if k.slopes(side) {
            self.steep(k, x, y)
        } else {
            0.0
        };
        let slant = if side % 2 == 1 {
            core::f32::consts::SQRT_2
        } else {
            1.0
        };
        let below = under as f32 - self.hung(falls, slant);
        let deep = self.over.max(0.12 * self.px);
        if below < 0.45 * deep {
            2.0
        } else if below < 1.1 * deep {
            1.0
        } else {
            0.0
        }
    }

    /// The board under the ends of the tiles.
    fn eave(&self, h: &At) -> (Ink, Frame, u16) {
        let last = self.board()[1] as i32 - 1;
        let step = if h.under >= last {
            0.0
        } else if h.under == last - 1 {
            MIDDLE - 1.0
        } else if h.under == last - 2 {
            MIDDLE + 1.0
        } else {
            // The tiles keep the light off it.
            MIDDLE - 1.0
        };
        (
            plain(self.choice.trim, step),
            facing(Dir8::S),
            self.choice.roof,
        )
    }

    fn foot_look(&self, stock: &Stock, h: &At, built: Option<Built>) -> (Ink, Frame, u16) {
        let m = self.rubble();
        if h.under == 0 {
            // Beside the house one looks along it, and a bright one would be a line drawn up its side.
            let front = h.y as f32 >= self.blocks[h.block as usize].sides[S];
            let step = if front { MIDDLE + 2.0 } else { MIDDLE - 1.0 };
            return (plain(stock.wall_ramp(m), step), FLAT, m);
        }
        let (mut ink, frame, m) = self.made(stock, built, m);
        let (fx, fy) = (h.x as f32 + 0.5, h.y as f32 + 0.5);
        let high = h.z + h.under;
        let next = |d: f32| self.ledge(fx + d, fy);
        if h.z == self.base(fx, fy) + 1 {
            ink.step = 0.0;
        } else if next(-1.0) < high || next(1.0) < high {
            // The end of a course, before the next one down begins.
            ink.step = MIDDLE - 2.0;
        }
        (ink, frame, m)
    }

    /// The bay as counted from the nearer end of its run, so that fronts are symmetrical.
    pub fn mirrored(&self, bay: i32, (from, to): (f32, f32)) -> i32 {
        let first = (from / self.px).ceil() as i32;
        let last = (to / self.px).floor() as i32 - 1;
        (bay - first).min(last - bay)
    }

    /// Whether a door is in this bay of a wall that looks south, whose foot is on this row of pixels.
    pub fn door_at(&self, foot: i32, bay: i32, floor: u8) -> bool {
        floor == 0
            && self
                .b
                .doors
                .iter()
                .any(|(x, y)| i32::from(*x) == bay && foot / self.px as i32 == i32::from(*y))
    }

    pub fn has_window(&self, bay: i32, floor: u8, run: (f32, f32)) -> bool {
        // Where the walk of a wall leads to a tower there is a door.
        if self.gangway(bay).is_some() {
            return false;
        }
        let Some(w) = &self.shell.windows else {
            return false;
        };
        let (from, to) = run;
        let at = bay as f32 * self.px;
        // Wholly within the wall, with a little room beside it.
        if at < from - 0.5 || at + self.px > to + 0.5 {
            return false;
        }
        let k = self.mirrored(bay, run);
        // Of a house's floors all have theirs at the same places, but for the odd one out.
        let column = unit(hash(k, 0, self.b.seed ^ 0x71d), 1) < w.share;
        let odd = unit(hash(k, i32::from(floor), self.b.seed ^ 0x72d), 1) < 0.12;
        column != odd
    }

    /// Pixels from the ground to where the walk of a wall comes to a tower in this bay of its front.
    pub fn gangway(&self, bay: i32) -> Option<i32> {
        if self.b.stands.is_empty() || self.b.w.min(self.b.h) < 2 {
            return None;
        }
        let s = self.b.stand(bay, i32::from(self.b.h) - 1);
        let leads = (0..i32::from(self.b.w)).contains(&bay) && s.joins & 1 << Tri::S as u8 != 0;
        let up = f32::from(s.walk[1] - s.ground[1]) * self.px / Stand::PARTS as f32;
        (leads && up > 0.0).then_some(up.round() as i32)
    }

    /// A number for each window.
    pub fn pane(&self, bay: i32, floor: u8) -> u32 {
        hash(bay, i32::from(floor), self.b.seed ^ 0x3b)
    }

    /// When a window is lit as more and more of those at home are up: 1 is first, [`Pane::LAST`] last. None for
    /// one that stays dark.
    pub fn wakes(&self, pane: u32) -> Option<u8> {
        let lit = self.choice.lit;
        if lit <= 0.0 {
            return None;
        }
        // Whoever is alone sits by a window that is seen.
        if Some(pane) == self.first {
            return Some(1);
        }
        let last = f32::from(Pane::LAST);
        let u = unit(pane, 7);
        (u < lit).then(|| (u / lit * last).ceil().clamp(1.0, last) as u8)
    }

    /// The windows of the ground floor where nothing of the building stands before them: which pane, and where its
    /// wall meets the ground.
    fn fronts(&self) -> Vec<(u32, f32, f32)> {
        let mut out = Vec::new();
        let p = self.px;
        for (n, k) in self.blocks.iter().enumerate().filter(|k| !k.1.tower) {
            for side in [S, SE, SW].into_iter().filter(|s| k.real[*s]) {
                let run = k.run(side);
                for bay in (run.0 / p).floor() as i32..(run.1 / p).ceil() as i32 {
                    if !self.has_window(bay, 0, run) {
                        continue;
                    }
                    let x = (bay as f32 + 0.5) * p;
                    // Where the side is at this column.
                    let y = (k.sides[side] - x * SIDES[side].0) / SIDES[side].1;
                    let door = self.b.doors.iter().any(|(dx, dy)| {
                        i32::from(*dx) == bay && ((f32::from(*dy) + 1.0) * p - y).abs() < 1.0
                    });
                    // A wing further south hides it as well, if it is as near as it is high.
                    let far = ((self.storey / p + 1.0) * 2.0).ceil() as i32;
                    let free = (0..=far).all(|n| {
                        let y = y + 1.5 + n as f32 * 0.5 * p;
                        self.blocks.iter().all(|o| o.nearest(x, y).1 <= 0.0)
                    });
                    // Neither another block's wall nor behind a tower that stands in it.
                    let own = self.deepest(x, y - 0.5, false).0 == n
                        && self.deepest(x, y - 0.5, true).1 <= 0.0;
                    if own && !door && free {
                        out.push((self.pane(bay, 0), x, y));
                    }
                }
            }
        }
        out
    }

    /// The one that is lit first.
    pub fn first_pane(&self) -> Option<u32> {
        self.fronts().into_iter().map(|f| f.0).min()
    }

    /// Those that are ever lit.
    pub fn lights(&self) -> Vec<WindowLight> {
        let Some(ramp) = self.shell.windows.as_ref().and_then(|w| w.lit) else {
            return Vec::new();
        };
        let p = self.px;
        let lit = |(pane, x, y): (u32, f32, f32)| {
            Some(WindowLight {
                at: Point::new(x as i32, (y + 0.3 * p) as i32),
                up: (0.5 * p) as i32,
                reach: 2.8 * p,
                ramp: ramp.ramp.index,
                wakes: self.wakes(pane)?,
            })
        };
        let mut out: Vec<WindowLight> = self.fronts().into_iter().filter_map(lit).collect();
        out.sort_by_key(|l| (l.at.y, l.at.x));
        out
    }

    fn shingles(&self, stock: &Stock, h: &At, laid: Option<Laid>) -> (Ink, Frame, u16) {
        let p = self.px;
        let k = &self.blocks[h.block as usize];
        let (fx, fy) = (h.x as f32 + 0.5, h.y as f32 + 0.5);
        let material = if k.tower {
            self.choice.tower
        } else {
            self.choice.roof
        };
        let m = stock.material(material);
        if matches!(k.roof, RoofForm::Flat { .. }) {
            let walk = self.shell.roof.top.as_ref().and_then(|t| t.walk);
            let walk = walk.filter(|_| self.walk(k, fx, fy));
            if self.broken_rim(k.tower, h.edge, fx, fy) {
                // Its lip in the light, then how thick it is, and the dark under it.
                let m = walk.map_or(material, |w| w.0.index);
                let step = match h.under {
                    0 => MIDDLE + 2.0,
                    1 => MIDDLE,
                    _ => MIDDLE - 1.0,
                };
                let frame = if h.under > 0 { facing(Dir8::S) } else { FLAT };
                return (plain(stock.wall_ramp(m), step), frame, m);
            }
            if let Some((m, _)) = walk {
                let end = [(0.0, 1.0), (0.0, -1.0), (1.0, 0.0), (-1.0, 0.0)]
                    .iter()
                    .any(|(x, y)| !self.walk(k, fx + x, fy + y));
                let ink = if h.under > 0 {
                    plain(stock.wall_ramp(m.index), MIDDLE - 1.0)
                } else if end {
                    plain(stock.wall_ramp(m.index), MIDDLE + 2.0)
                } else {
                    stock.built_ink(m.index, &self.spot(fx, fy))
                };
                return (
                    ink,
                    if h.under > 0 { facing(Dir8::S) } else { FLAT },
                    m.index,
                );
            }
            let mut ink = stock.built_ink(material, &self.spot(fx, fy));
            if let Some((step, front)) = self.stair(fx, fy, h.under) {
                let frame = if front { facing(Dir8::S) } else { FLAT };
                return (plain(ink.ramp, step.max(0.0)), frame, material);
            }
            if self.runs()
                && h.under == 0
                && let Some((inset, true)) = self.rim(fx, fy)
            {
                // The raised coping casts a narrow shadow on the paving.
                let distance = inset - (0.2 * p).round();
                if distance < 1.0 {
                    ink.step = (ink.step - 2.0).max(0.0);
                } else if distance < 0.12 * p
                    && self.crenel(fx, fy, true).is_some_and(|(gap, _)| !gap)
                {
                    ink.step = (ink.step - 1.0).max(0.0);
                }
            }
            if h.edge && h.under > 0 {
                ink.step = (ink.step - 2.0).max(0.0);
            }
            return (ink, FLAT, material);
        }
        let (side, _, ridge) = k.slope(fx, fy);
        let (end, verge) = k.verge(fx, fy);
        let (dx, dy) = SIDES[side];
        let pitch = self.steep(k, fx, fy);
        let len = (1.0 + pitch * pitch).sqrt();
        let frame = Frame {
            out: [dx * pitch / len, dy * pitch / len, 1.0 / len],
            along: [-dy, dx, 0.0],
            down: [dx / len, dy / len, -pitch / len],
        };
        let board = (p * 0.09).round();
        // Boards along the upright ends, and the edge of the eaves.
        let capped = laid.is_some_and(|l| l.cap);
        if verge < board - self.over && ridge > 0.5 && !capped {
            let a = verge + self.over;
            let step = if a < 1.0 { MIDDLE - 1.0 } else { MIDDLE + 1.0 };
            return (plain(self.choice.trim, step), frame, material);
        }
        if h.edge && h.under > 0 {
            // The ends of the tiles, or the board beside them.
            let ramp = if end == S {
                self.choice.trim
            } else {
                m.ramp.index
            };
            return (
                plain(ramp, if h.under < 2 { MIDDLE - 1.0 } else { 1.0 }),
                NORTH,
                material,
            );
        }
        let (mut ink, frame, material) = match laid {
            Some(l) => {
                let (ink, frame) = l.seen(&frame);
                let ramp = stock.material(l.material).ramp.index;
                (Ink { ramp, ..ink }, frame, l.material)
            }
            // Between the pieces, or where a slope shows too little for any.
            None => (plain(m.ramp.index, MIDDLE - 2.0), frame, material),
        };
        ink.step -= self.under_dormers(fx, fy, h.z as f32);
        // A gutter where two roofs meet.
        if self.valley(h.block as usize, fx, fy) {
            ink.step = 0.0;
        }
        if self.b.ruin > 0
            && [(1, 0), (-1, 0), (0, 1)]
                .iter()
                .any(|(x, y)| !self.roofed(k.tower, h.x + x, h.y + y))
        {
            ink.step = 0.0;
        }
        (ink, frame, material)
    }

    /// Whether another block's roof comes to the same height here and is the higher one beside it.
    fn valley(&self, own: usize, x: f32, y: f32) -> bool {
        let k = &self.blocks[own];
        let higher =
            |o: &Block, x: f32, y: f32| o.walls + self.rise(o, x, y) - k.walls - self.rise(k, x, y);
        self.blocks.iter().enumerate().any(|(i, o)| {
            i != own
                && o.tower == k.tower
                && o.nearest(x, y).1 > -self.over
                && higher(o, x, y).abs() < 1.0
                && o.slope(x, y).0 != k.slope(x, y).0
                && [(3.0, 0.0), (-3.0, 0.0), (0.0, 3.0), (0.0, -3.0)]
                    .iter()
                    .any(|(dx, dy)| higher(o, x + dx, y + dy) > 1.0)
        })
    }

    fn parapet(&self, stock: &Stock, h: &At, built: Option<Built>) -> (Ink, Frame, u16) {
        let ramp = if self.battlement.coping {
            self.choice.trim
        } else {
            stock.wall_ramp(self.choice.walls)
        };
        if self.runs() {
            let (x, y) = (h.x as f32 + 0.5, h.y as f32 + 0.5);
            if let Some((inset, true)) = self.rim(x, y) {
                // In this view the near end of each raised block faces the
                // camera. Shade even short risers, which normally merge into
                // the next slab. Keep both edges of the walk readable.
                let inner = inset >= (0.2 * self.px).round() - 1.0;
                let notch = matches!(
                    self.blocks[h.block as usize].roof,
                    RoofForm::Flat { crenels: true, .. }
                ) && self.crenel(x, y, true).is_some_and(|(gap, _)| gap);
                let step = if h.under > 0 {
                    if h.under == 1 { MIDDLE } else { MIDDLE - 1.0 }
                } else if inner {
                    MIDDLE - 0.5
                } else if notch {
                    MIDDLE
                } else if inset < 1.0 {
                    MIDDLE + 3.0
                } else {
                    MIDDLE + 2.0
                };
                let normal = if h.under > 0 { facing(Dir8::S) } else { FLAT };
                return (plain(ramp, step), normal, self.choice.walls);
            }
        }
        if h.under == 0 || !h.edge {
            return (plain(ramp, MIDDLE + 2.0), FLAT, self.choice.walls);
        }
        let (mut ink, frame, material) = self.made(stock, built, self.choice.walls);
        let k = &self.blocks[h.block as usize];
        if is_inner(k, h.x as f32 + 0.5, h.y as f32 + 0.5) {
            ink.step -= 1.0;
        }
        (ink, frame, material)
    }

    fn stack(&self, stock: &Stock, h: &At, built: Option<Built>) -> (Ink, Frame, u16) {
        let m = index(self.shell.chimney.map(|c| c.0));
        let [x0, y0, x1, y1] = self.chimney.unwrap_or_default();
        let ramp = stock.wall_ramp(m);
        let rim = (self.px * 0.12).round() as i32;
        if h.under == 0 || h.y + 1 < y1 {
            let hole = h.x > x0 + 2 && h.x < x1 - 3 && h.y > y0 + 2 && h.y < y1 - 3;
            return (plain(ramp, if hole { 0.0 } else { MIDDLE + 2.0 }), FLAT, m);
        }
        if h.under <= rim {
            let step = if h.under == rim { 0.0 } else { MIDDLE + 1.0 };
            return (plain(ramp, step), facing(Dir8::S), m);
        }
        self.made(stock, built, m)
    }
}
