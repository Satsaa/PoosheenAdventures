//! What a building's surfaces show: courses, beams, windows, doors, shingles.

use super::cover::Laid;
use super::form::{Block, S, SE, SIDES, SW};
use super::{Hit, House, Kind, Pane, WindowLight, index, pick};
use crate::bake::{FLAT, Frame, Stock, facing};
use crate::noise::{hash, noise, unit};
use crate::paint::{Ink, MIDDLE, Spot, look};
use content::{Head, RoofForm, Shell};
use core_::{Building, Dir8, Point};

/// What a family and a building chose where their shell leaves a choice.
pub struct Choice {
    pub walls: u16,
    upper: u16,
    pub roof: u16,
    tower: u16,
    pub trim: u16,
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

    #[cfg(test)]
    pub const fn walls(&self) -> (u16, u16) {
        (self.walls, self.upper)
    }

    pub fn of(shell: &Shell, b: &Building) -> Self {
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
        let walls = index(pick(&shell.walls, family(1)));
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
            trim: index(pick(&shell.trim, family(4))),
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
    /// The ink at a hit, how the surface lies, and the material it counts as. `laid` is what lies on a roof there.
    pub fn look(&self, stock: &Stock, h: &Hit, laid: Option<Laid>) -> (Ink, Frame, u16) {
        let h = &At::from(h);
        match h.kind {
            Kind::Wall => {
                let (mut ink, frame, material) = self.wall(stock, h);
                // What shines does not mind.
                if ink.glow == 0.0 {
                    ink.step = (ink.step - self.under_eaves(h.block as usize, [h.x, h.y], h.under))
                        .max(0.0);
                }
                (ink, frame, material)
            }
            Kind::Roof => self.shingles(stock, h, laid),
            Kind::Eave => self.eave(h),
            Kind::Foot => self.foot_look(stock, h),
            Kind::Parapet => self.parapet(stock, h),
            Kind::Chimney => self.stack(stock, h),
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
                let mut ink = stock.ground_ink(self.rubble(), &spot);
                if n > 0.68 {
                    ink = plain(
                        stock.wall_ramp(m),
                        if n > 0.76 { MIDDLE + 1.0 } else { MIDDLE - 1.0 },
                    );
                } else {
                    ink.step -= 1.0;
                }
                (ink, FLAT, self.rubble())
            }
            Kind::Thing => self.thing(stock, h),
            Kind::Dormer => self.dormer_wall(stock, h),
            Kind::Hood => self.hood(stock, h, laid),
            Kind::Rafter => (
                plain(self.beam(), MIDDLE - if h.under > 0 { 2.0 } else { 0.0 }),
                FLAT,
                self.choice.walls,
            ),
        }
    }

    fn rubble(&self) -> u16 {
        self.shell.plinth.map_or(self.choice.walls, |p| p.0.index)
    }

    /// The ramp of its beams and boards.
    fn beam(&self) -> u16 {
        self.shell.door.ramp.index
    }

    fn spot(&self, u: f32, v: f32) -> Spot {
        Spot {
            u: (u + 0.5) / self.px + 8.0,
            v: (v + 0.5) / self.px,
            px: [self.px; 2],
            period: [8.0, 8.0],
            time: 0.0,
            flow: None,
            variant: 0,
            lively: 1.0,
            patch: None,
        }
    }

    pub fn masonry(&self, stock: &Stock, material: u16, u: f32, z: f32) -> Ink {
        look(
            stock.wall_look(material),
            stock.material(material),
            &self.spot(u, 512.0 - z),
            9,
        )
    }

    fn wall(&self, stock: &Stock, h: &At) -> (Ink, Frame, u16) {
        let p = self.px;
        let k = &self.blocks[h.block as usize];
        let (fx, fy, z) = (h.x as f32 + 0.5, h.y as f32 + 0.5, h.z as f32 - 0.5);
        // The top of a broken wall.
        if h.under <= i32::from(!h.edge) && self.b.ruin > 0 {
            let ink = plain(stock.wall_ramp(self.choice.walls), MIDDLE + 2.0);
            return (ink, FLAT, self.choice.walls);
        }
        let side = [S, SE, SW]
            .into_iter()
            .filter(|s| k.real[*s])
            .min_by(|a, b| k.depth(*a, fx, fy).total_cmp(&k.depth(*b, fx, fy)))
            .unwrap_or(S);
        let frame = match side {
            SE => facing(Dir8::SE),
            SW => facing(Dir8::SW),
            _ => facing(Dir8::S),
        };
        // Seen through a hole: the inside of the far wall, plain and dark.
        let inner = k.depth(side, fx, fy) > 2.0;
        let storey = self.storey;
        let floor = ((z / storey) as u8).min(if k.tower {
            u8::MAX
        } else {
            self.b.floors.max(1) - 1
        });
        let up = z - f32::from(floor) * storey;
        let material = if floor == 0 || k.tower {
            self.choice.walls
        } else {
            self.choice.upper
        };
        // By the length of the wall itself, which is more than what is seen of it on a slanting side.
        let slants = matches!(side, SE | SW);
        let along = if slants {
            fx * core::f32::consts::SQRT_2
        } else {
            fx
        };
        let mut ink = self.masonry(stock, material, along, z);
        if inner {
            ink.step -= 1.0;
            return (ink, frame, material);
        }
        let (from, to) = k.run(side);
        if let Some((m, high)) = self.shell.plinth
            && z < (high * p).round()
        {
            ink = self.masonry(stock, m.index, along, z);
            if z > (high * p).round() - 1.0 {
                ink = plain(stock.wall_ramp(m.index), MIDDLE + 2.0);
            } else if z < 1.0 {
                ink.step = 0.0;
            }
            // The door goes through it.
            return self
                .opening(h, k.tower, floor, up, (from, to), side)
                .or_else(|| self.climber(fx, z))
                .map_or((ink, frame, m.index), |i| (i, frame, m.index));
        }
        if z < 1.0 {
            ink.step = 0.0;
        }
        if let Some(i) = self.opening(h, k.tower, floor, up, (from, to), side) {
            return (i, frame, material);
        }
        if let Some(i) = self.climber(fx, z) {
            return (i, frame, material);
        }
        if let Some(i) = self.frame(h, floor, up, (from, to), k.tower) {
            return (i, frame, material);
        }
        // A course that says where a floor ends, and a board under the eaves.
        if self.shell.frame.is_none() && floor > 0 && up < (p * 0.09).round() {
            ink = plain(
                self.choice.trim,
                if up < 1.0 { MIDDLE - 2.0 } else { MIDDLE + 1.0 },
            );
        } else if self.over <= 0.0 && h.under < (p * 0.09) as i32 {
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

    fn foot_look(&self, stock: &Stock, h: &At) -> (Ink, Frame, u16) {
        let m = self.rubble();
        if h.under == 0 {
            // Beside the house one looks along it, and a bright one would be a line drawn up its side.
            let front = h.y as f32 >= self.blocks[h.block as usize].sides[S];
            let step = if front { MIDDLE + 2.0 } else { MIDDLE - 1.0 };
            return (plain(stock.wall_ramp(m), step), FLAT, m);
        }
        let mut ink = self.masonry(stock, m, h.x as f32 + 0.5, h.z as f32 - 0.5);
        if h.z == 1 {
            ink.step = 0.0;
        }
        (ink, facing(Dir8::S), m)
    }

    /// Beams between the panels of a wall.
    fn frame(
        &self,
        h: &At,
        floor: u8,
        up: f32,
        (from, to): (f32, f32),
        tower: bool,
    ) -> Option<Ink> {
        let f = self.shell.frame?;
        if tower || (floor == 0 && !f.ground_too) {
            return None;
        }
        let p = self.px;
        let ramp = self.beams;
        let wide = (p * 0.1).round().max(2.0);
        let storey = self.storey;
        let x = h.x as f32 + 0.5;
        let level = |a: f32, wide: f32| {
            let step = if a < 1.0 {
                MIDDLE - 2.0
            } else if a > wide - 1.0 {
                MIDDLE + 1.0
            } else {
                MIDDLE
            };
            plain(ramp, step)
        };
        let upright = |a: f32, wide: f32| {
            let step = if a < 1.0 {
                MIDDLE + 1.0
            } else if a > wide - 1.0 {
                MIDDLE - 2.0
            } else {
                MIDDLE
            };
            plain(ramp, step)
        };
        if up < wide && floor > 0 {
            return Some(level(up, wide));
        }
        let top = h.under as f32;
        if top < wide {
            return Some(level(wide - top - 0.5, wide));
        }
        // Posts at both ends and between the bays.
        if x - from < wide {
            return Some(upright(x - from, wide));
        }
        if to - x < wide {
            return Some(upright(wide - to + x, wide));
        }
        let bay = (x / p).floor();
        let in_bay = x - bay * p;
        let half = wide / 2.0;
        if in_bay < half || p - in_bay < half {
            return Some(upright((in_bay + half).rem_euclid(p), wide));
        }
        if self.has_window(bay as i32, floor, (from, to)) || self.door_at(h, bay as i32, floor) {
            return None;
        }
        // A brace from one corner of the panel to the other.
        let id = hash(
            self.mirrored(bay as i32, (from, to)),
            i32::from(floor),
            self.b.seed ^ 0xb7,
        );
        if unit(id, 1) < f.braces && up < storey {
            let t = in_bay / p;
            let first = (bay * p + p / 2.0) < (from + to) / 2.0;
            let t = if first { t } else { 1.0 - t };
            let d = (up - wide) / (storey - wide) - t;
            let near = d * (storey - wide) * core::f32::consts::FRAC_1_SQRT_2;
            if near.abs() < wide / 2.0 {
                return Some(plain(
                    ramp,
                    if near > wide / 2.0 - 1.0 {
                        MIDDLE + 1.0
                    } else if near < 1.0 - wide / 2.0 {
                        MIDDLE - 2.0
                    } else {
                        MIDDLE
                    },
                ));
            }
        }
        None
    }

    /// The bay as counted from the nearer end of its run, so that fronts are symmetrical.
    fn mirrored(&self, bay: i32, (from, to): (f32, f32)) -> i32 {
        let first = (from / self.px).ceil() as i32;
        let last = (to / self.px).floor() as i32 - 1;
        (bay - first).min(last - bay)
    }

    fn door_at(&self, h: &At, bay: i32, floor: u8) -> bool {
        floor == 0
            && self
                .b
                .doors
                .iter()
                .any(|(x, y)| i32::from(*x) == bay && h.y / self.px as i32 == i32::from(*y))
    }

    fn has_window(&self, bay: i32, floor: u8, run: (f32, f32)) -> bool {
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

    /// Doors and windows, with all that hangs about them.
    fn opening(
        &self,
        h: &At,
        tower: bool,
        floor: u8,
        up: f32,
        run: (f32, f32),
        side: usize,
    ) -> Option<Ink> {
        let p = self.px;
        let x = h.x as f32 + 0.5;
        let bay = (x / p).floor() as i32;
        if side == S && !tower {
            // A door may be wider than its bay leaves room for beside the posts.
            if self.door_at(h, bay, floor)
                && let Some(i) = self.door(x - (bay as f32 + 0.5) * p, up)
            {
                return Some(i);
            }
            if self.choice.sign
                && floor == 0
                && let Some(i) = self.sign(h, x, up, run)
            {
                return Some(i);
            }
            if self.door_at(h, bay, floor) {
                return None;
            }
        }
        // A tower has one above the other, high up.
        let (bay_middle, high) = if tower {
            let (from, to) = run;
            ((from + to) / 2.0, up)
        } else {
            ((bay as f32 + 0.5) * p, up)
        };
        let there = if tower {
            floor > 0
        } else {
            self.has_window(bay, floor, run)
        };
        if !there {
            return None;
        }
        // One window is one, though a tower's lies between two bays.
        let bay = if tower { -1 - i32::from(h.block) } else { bay };
        self.window(x - bay_middle, high, bay, floor, tower)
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

    pub fn window(&self, x: f32, up: f32, bay: i32, floor: u8, tower: bool) -> Option<Ink> {
        let w = self.shell.windows.as_ref()?;
        let p = self.px;
        let storey = self.storey;
        // Whole pixels, and even across so it has a middle.
        let half = (w.size.0 * p / 2.0).round();
        let tall = (w.size.1 * p).round();
        let low = ((storey - tall) * if floor == 0 { 0.52 } else { 0.55 }).round();
        let y = up - low;
        let trim = self.choice.trim;
        let arch = |x: f32, y: f32, grow: f32| {
            // Inside an outline that is `grow` wider all around.
            let (half, top) = (half + grow, tall + grow);
            if x.abs() >= half || y < -grow || y >= top {
                return false;
            }
            match w.head {
                Head::Square => true,
                Head::Arched => {
                    let over = y - (top - half);
                    over <= 0.0 || over * over + x * x <= half * half
                }
                Head::Round => {
                    let (r, up) = (tall / 2.0, y - tall / 2.0);
                    x * x + up * up <= (r + grow) * (r + grow)
                }
            }
        };
        let id = self.pane(bay, floor);
        if self.b.ruin > 0 && arch(x, y, 0.0) {
            // Panes go first.
            return Some(plain(self.beam(), 0.0));
        }
        if arch(x, y, 0.0) {
            let (nx, ny) = w.bars;
            let bar = |v: f32, long: f32, n: u8| {
                (1..=n).any(|i| (v - (long * f32::from(i) / f32::from(n + 1)).round()).abs() < 0.75)
            };
            if bar(x + half, 2.0 * half, nx) || bar(y, tall, ny) {
                return Some(plain(trim, MIDDLE));
            }
            // Dark under the lintel, and a gleam across the panes.
            let gleam = (x + half + y - (0.3 + 0.3 * unit(id, 2)) * (half * 2.0 + tall)).abs();
            let dark = if !arch(x, y + 1.5, 0.0) {
                0.0
            } else if gleam < p * 0.05 {
                MIDDLE + 2.0
            } else if gleam < p * 0.12 {
                MIDDLE
            } else {
                MIDDLE - 1.0
            };
            if let Some((l, wakes)) = w.lit.zip(self.wakes(id)) {
                // Brighter toward the lamp in the room.
                let step = if arch(x, y + 1.5, 0.0) { 0.0 } else { -1.0 };
                let dark = dark as u8;
                return Some(Ink {
                    glow: f32::from(Pane { wakes, dark }.code()) / 255.0,
                    ..plain(
                        l.ramp.index,
                        MIDDLE - 1.0 + step + if y < tall * 0.6 { 1.0 } else { 0.0 },
                    )
                });
            }
            return Some(plain(w.glass.index, dark));
        }
        let frame = (p / 16.0).round().max(1.0);
        // The sill stands out below.
        if (-frame - 1.0..0.0).contains(&y) && x.abs() < half + frame + 1.0 {
            let lit = y >= -1.0;
            return Some(plain(trim, if lit { MIDDLE + 2.0 } else { MIDDLE - 1.0 }));
        }
        if arch(x, y, frame) {
            return Some(plain(
                trim,
                if y >= tall || x < 0.0 {
                    MIDDLE + 1.0
                } else {
                    MIDDLE
                },
            ));
        }
        if arch(x, y, frame + 1.0) && y > 0.0 {
            return Some(plain(trim, 0.0));
        }
        if tower {
            return None;
        }
        if let Some(green) = self.choice.boxes
            && x.abs() < half + frame + 1.0
        {
            let box_top = -frame - 1.0;
            let deep = (p * 0.13).round();
            if (box_top - deep..box_top).contains(&y) {
                let bloom = unit(hash(x.floor() as i32, (y / 2.0).floor() as i32, id), 1);
                return Some(if y < box_top - deep + 2.0 {
                    plain(self.beam(), MIDDLE - 1.0)
                } else if bloom < 0.45 {
                    plain(green, MIDDLE + 1.0)
                } else {
                    plain(
                        index(self.shell.windows.as_ref().and_then(|w| w.leaf)),
                        MIDDLE - if bloom > 0.8 { 1.0 } else { 0.0 },
                    )
                });
            }
        }
        if let Some(ramp) = self.choice.shutters {
            let wide = (p * 0.14).round();
            let d = x.abs() - half - frame;
            if d >= 0.0 && d < wide && y >= 0.0 && y < tall {
                let step = if d < 1.0 || y < 1.0 {
                    MIDDLE - 2.0
                } else if y >= tall - 1.0 || d >= wide - 1.0 {
                    MIDDLE + 1.0
                } else if (y as i32).rem_euclid(3) == 0 {
                    MIDDLE - 1.0
                } else {
                    MIDDLE
                };
                return Some(plain(ramp, step));
            }
        }
        None
    }

    /// Whether a point is within the outline of a door, `half` to each side and `top` high.
    fn door_holds(&self, x: f32, up: f32, half: f32, top: f32) -> bool {
        match self.shell.door.head {
            Head::Square => true,
            Head::Arched => {
                let over = up - (top - half);
                over <= 0.0 || over * over * 1.6 + x * x <= half * half
            }
            // As wide as it gets a little above the ground, which cuts it off.
            Head::Round => {
                let r = top * 0.56;
                let (x, y) = (x / half, (up - (top - r)) / r);
                x * x + y * y <= 1.0
            }
        }
    }

    fn door(&self, x: f32, up: f32) -> Option<Ink> {
        let d = &self.shell.door;
        let p = self.px;
        let half = (d.size.0 * p / 2.0).round();
        let tall = (d.size.1 * p).round();
        let within = |grow: f32| {
            let (half, top) = (half + grow, tall + grow);
            if x.abs() >= half || up >= top {
                return false;
            }
            self.door_holds(x, up, half, top)
        };
        let frame = (p * 0.09).round().max(1.0);
        if within(0.0) {
            if self.b.ruin > 0 {
                return Some(plain(self.beam(), 0.0));
            }
            let ramp = d.ramp.index;
            let plank = (x + half).rem_euclid((p * 0.16).round());
            let hinge = [0.25, 0.75].iter().any(|h| (up - tall * h).abs() < 1.0) && x < half * 0.3;
            let step = if up < 1.0
                || !{
                    let up = up + 2.0;
                    up < tall && self.door_holds(x, up, half, tall)
                } {
                0.0
            } else if hinge {
                MIDDLE - 2.0
            } else if plank < 1.0 {
                MIDDLE - 1.0
            } else if plank < 2.0 {
                MIDDLE + 1.0
            } else {
                MIDDLE
            };
            // The knob.
            if (x - half * 0.6).abs() < 1.1 && (up - tall * 0.45).abs() < 1.1 {
                return Some(plain(d.knob.index, MIDDLE + 2.0));
            }
            return Some(plain(ramp, step));
        }
        if within(frame) {
            // Laid stones or a board around it.
            let joint = (up as i32).rem_euclid((p * 0.22) as i32) == 0 && up < tall - half * 0.6;
            return Some(plain(
                self.choice.trim,
                if joint {
                    MIDDLE - 2.0
                } else if x < 0.0 || up > tall {
                    MIDDLE + 2.0
                } else {
                    MIDDLE
                },
            ));
        }
        within(frame + 1.0).then(|| plain(self.choice.trim, 0.0))
    }

    /// A board that hangs beside the first door.
    fn sign(&self, h: &At, x: f32, up: f32, (from, to): (f32, f32)) -> Option<Ink> {
        let p = self.px;
        let (dx, dy) = *self.b.doors.first()?;
        if h.y / p as i32 != i32::from(dy) {
            return None;
        }
        let middle = (f32::from(dx) + 0.5) * p;
        let away = (self.shell.door.size.0 / 2.0 + 0.34) * p;
        // On the side with more wall.
        let at = if to - middle > middle - from {
            middle + away
        } else {
            middle - away
        };
        let (hx, hy) = ((p * 0.2).round(), (p * 0.17).round());
        let (sx, sy) = (x - at.round(), up - (p * 0.92).round());
        if sx.abs() < hx && sy.abs() < hy {
            let rim = sx.abs() > hx - 1.0 || sy.abs() > hy - 1.0;
            let mark = sx.abs() + sy.abs() * 1.2 < p * 0.09;
            return Some(if rim {
                plain(self.beam(), 0.0)
            } else if mark {
                plain(self.choice.cloth, MIDDLE)
            } else {
                plain(self.beam(), MIDDLE + if sy > hy - 2.5 { 3.0 } else { 2.0 })
            });
        }
        // Its two hooks.
        let hook = (sx.abs() - hx * 0.6).abs() < 0.6 && (hy..hy + 3.0).contains(&sy);
        hook.then(|| plain(self.beam(), 0.0))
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
            if let Some((m, _)) = walk.filter(|_| self.walk(k, fx, fy)) {
                let end = [(0.0, 1.0), (0.0, -1.0), (1.0, 0.0), (-1.0, 0.0)]
                    .iter()
                    .any(|(x, y)| !self.walk(k, fx + x, fy + y));
                let ink = if h.under > 0 {
                    plain(stock.wall_ramp(m.index), MIDDLE - 1.0)
                } else if end {
                    plain(stock.wall_ramp(m.index), MIDDLE + 2.0)
                } else {
                    stock.ground_ink(m.index, &self.spot(fx, fy))
                };
                return (
                    ink,
                    if h.under > 0 { facing(Dir8::S) } else { FLAT },
                    m.index,
                );
            }
            let mut ink = stock.ground_ink(material, &self.spot(fx, fy));
            if h.edge && h.under > 0 {
                ink.step -= 2.0;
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
        let grown = self.grown(stock, h, material).filter(|_| !capped);
        let (mut ink, frame, material) = grown.unwrap_or_else(|| match laid {
            Some(l) => {
                let (ink, frame) = l.seen(&frame);
                let ramp = stock.material(l.material).ramp.index;
                (Ink { ramp, ..ink }, frame, l.material)
            }
            // Between the pieces, or where a slope shows too little for any.
            None => (plain(m.ramp.index, MIDDLE - 2.0), frame, material),
        });
        ink.step -= self.under_dormers(fx, fy, h.z as f32);
        // The shade of what grows farther up.
        let over = || self.moss(k, fx - 1.5 * dx, fy - 1.5 * dy).is_some();
        if !capped && over() && self.moss(k, fx, fy).is_none() {
            ink.step -= 1.0;
        }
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

    /// Leaves on a wall: thick at the ground, thinner the higher they got.
    fn climber(&self, fx: f32, z: f32) -> Option<Ink> {
        let green = self.choice.climber?;
        let p = self.px;
        // Leaves of three pixels, each row set off against the next, so that they make no stripes.
        let leaf = |x: f32, z: f32| {
            let col = (x / 3.0).floor();
            let up = z + 3.0 * unit(hash(col as i32, 5, self.b.seed), 1);
            let row = (up / 3.0).floor();
            (
                hash(col as i32, row as i32, self.b.seed),
                x - col * 3.0,
                up - row * 3.0,
            )
        };
        let here = |x: f32, z: f32| {
            let n = noise(x / p, z / (2.0 * p), 0.9, [64.0; 2], self.b.seed ^ 0x1f7);
            n + 0.18 * unit(leaf(x, z).0, 2) > 0.5 + 0.16 * z / p
        };
        if !here(fx, z) {
            return None;
        }
        // Each is lit from above and the left, and dark where the next one begins.
        let (own, x, up) = leaf(fx, z);
        let tone = 2.0 * (unit(own, 3) - 0.5);
        let step = if !here(fx, z - 1.0) || !here(fx + 1.0, z) || up < 1.0 && x > 1.0 {
            MIDDLE - 2.0
        } else if up >= 2.0 && x < 2.0 {
            MIDDLE + 1.0 + tone
        } else {
            MIDDLE - 0.5 + tone
        };
        Some(plain(green, step))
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

    fn parapet(&self, stock: &Stock, h: &At) -> (Ink, Frame, u16) {
        let ramp = stock.wall_ramp(self.choice.walls);
        if h.under == 0 || !h.edge {
            return (plain(ramp, MIDDLE + 2.0), FLAT, self.choice.walls);
        }
        let mut ink = self.masonry(stock, self.choice.walls, h.x as f32, h.z as f32);
        let k = &self.blocks[h.block as usize];
        let far = k.depth(S, h.x as f32, h.y as f32) > self.px * 0.5;
        if far {
            ink.step -= 1.0;
        }
        (ink, facing(Dir8::S), self.choice.walls)
    }

    fn stack(&self, stock: &Stock, h: &At) -> (Ink, Frame, u16) {
        let m = index(self.shell.chimney.map(|c| c.0));
        let [x0, y0, x1, y1] = self.chimney.unwrap_or_default();
        let ramp = stock.wall_ramp(m);
        let rim = (self.px * 0.12).round() as i32;
        if h.under == 0 || h.y + 1 < y1 {
            let hole = h.x > x0 + 2 && h.x < x1 - 3 && h.y > y0 + 2 && h.y < y1 - 3;
            return (plain(ramp, if hole { 0.0 } else { MIDDLE + 2.0 }), FLAT, m);
        }
        let ink = if h.under <= rim {
            plain(ramp, if h.under == rim { 0.0 } else { MIDDLE + 1.0 })
        } else {
            self.masonry(stock, m, h.x as f32, h.z as f32)
        };
        (ink, facing(Dir8::S), m)
    }
}
