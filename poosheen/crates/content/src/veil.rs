//! How much a building hides of what is behind it.

use crate::{Content, Ref, RoofForm, Shell, Thing};
use core_::{Building, Point, Stand};

/// Tiles before a front that are looked after. Nothing that stands farther off rises as high as a window.
const FRONT: i32 = 4;

impl Shell {
    /// How high a floor of a building of this size is. A deep house has a large roof, and under one walls as low as
    /// [`Shell::storey`] allows would look crushed: so they show at least a good third of what the roof does.
    pub fn storey_of(&self, w: u8, h: u8, floors: u8) -> f32 {
        /// Of the height that the slope to the south shows, and the most by which floors grow for it.
        const SHARE: f32 = 0.4;
        const MOST: f32 = 1.4;
        let half = (f32::from(w.min(h)) / 2.0).min(2.5);
        let slope = |form: &RoofForm| match form {
            RoofForm::Flat { .. } => 0.0,
            // Its front is an upright end, which makes the wall high enough.
            RoofForm::Gable if h >= w => 0.0,
            _ => (half + self.roof.overhang) * (1.0 + self.roof.pitch),
        };
        let slope = self.roof.forms.iter().map(|f| slope(&f.0));
        let least = SHARE * slope.fold(0.0, f32::max) / f32::from(floors.max(1));
        self.storey.max(least.min(MOST * self.storey))
    }
}

/// Rows of tiles north of a building that its walls and roof stand before.
pub fn hidden(shell: &Shell, w: u8, h: u8, floors: u8) -> u8 {
    libm::ceilf(over(shell, w, h, floors) - 0.12) as u8
}

/// How far a building goes up the picture beyond the north side of its ground, in tiles.
fn over(shell: &Shell, w: u8, h: u8, floors: u8) -> f32 {
    let walls = shell.storey_of(w, h, floors) * f32::from(floors);
    let roof = |form: &RoofForm| match form {
        RoofForm::Flat { parapet, .. } => *parapet,
        // Seen from the south a slope going up toward the north hides itself, but an upright end does not.
        RoofForm::Gable if h >= w => shell.roof.pitch * f32::from(w) / 2.0,
        // How far the roof stands above its own north side, wherever that is most.
        _ => {
            let half = f32::from(w.min(h)) / 2.0;
            let lines = shell.roof.lines.iter();
            lines
                .flat_map(|(line, _)| (0..=8).map(|i| (*line, i as f32 / 8.0)))
                .map(|(line, t)| half * (shell.roof.pitch * line.at(t).0 - t))
                .fold(0.0, f32::max)
        }
    };
    let top = shell
        .roof
        .forms
        .iter()
        .map(|f| roof(&f.0))
        .fold(0.0, f32::max);
    let towers = shell
        .towers
        .as_ref()
        .map_or(0.0, |t| t.over + 0.2 * f32::from(t.wide));
    let lift = shell.roof.overhang * (2.0 + shell.roof.pitch);
    walls + (top + lift).max(towers)
}

impl Content {
    /// The tiles behind a building where one does not see what stands there: north of each column of it.
    pub fn veiled(&self, b: &Building) -> Vec<Point> {
        if usize::from(b.shell) >= self.shells.len() {
            return Vec::new();
        }
        let rows = i32::from(hidden(&self.shells[Ref::new(b.shell)], b.w, b.h, b.floors));
        let columns = (0..i32::from(b.w)).filter_map(|x| {
            let top = (0..i32::from(b.h)).find(|y| b.cell(x, *y) != 0)?;
            Some((x, top))
        });
        columns
            .flat_map(|(x, top)| (top - rows..top).map(move |y| (x, y)))
            .map(|(x, y)| Point::new(b.at.x + x, b.at.y + y))
            .collect()
    }

    /// Whether a building stands before a window or a door of a house. What reaches over no more than a sill does not.
    pub fn hides(&self, b: &Building, house: &Building) -> bool {
        /// Of a window or a door, what may be covered.
        const LITTLE: f32 = 0.15;
        let known = |b: &Building| usize::from(b.shell) < self.shells.len();
        let foot = house.at.y + i32::from(house.h);
        let apart = b.at.x >= house.at.x + i32::from(house.w)
            || house.at.x >= b.at.x + i32::from(b.w)
            || b.at.y + i32::from(b.h) <= house.at.y;
        if apart || !known(b) || !known(house) {
            return false;
        }
        let own = &self.shells[Ref::new(b.shell)];
        let usual = own.storey_of(b.w, b.h, b.floors) * f32::from(b.floors);
        // A wall is higher where it is on its way up a cliff.
        let walk = |s: &Stand| s.walk[0].max(s.walk[1]) - s.ground[0].min(s.ground[1]);
        let walk = b.stands.iter().map(walk).max().unwrap_or(0);
        let more = (f32::from(walk) / Stand::PARTS as f32 - usual).max(0.0);
        let more = if b.w.min(b.h) == 1 { more } else { 0.0 };
        let high = over(own, b.w, b.h, b.floors) + more;
        if (b.at.y - foot) as f32 >= high {
            return false;
        }
        let shell = &self.shells[Ref::new(house.shell)];
        let storey = shell.storey_of(house.w, house.h, house.floors);
        let sill = shell.windows.as_ref().map(|w| 0.5 * (storey - w.size.1));
        (0..i32::from(b.w)).any(|x| {
            let Some(top) = (0..i32::from(b.h)).find(|y| b.cell(x, *y) != 0) else {
                return false;
            };
            let (hx, top) = (b.at.x + x - house.at.x, b.at.y + top - house.at.y);
            // The fronts in this column, of which a house with wings may have several.
            (0..i32::from(house.h).min(top)).any(|y| {
                if house.cell(hx, y) == 0 || house.cell(hx, y + 1) != 0 {
                    return false;
                }
                let door = house.doors.contains(&(hx as u8, y as u8));
                let sill = if door { Some(0.0) } else { sill };
                sill.is_some_and(|sill| high > (top - y - 1) as f32 + sill + LITTLE)
            })
        })
    }

    /// How high a thing goes on the picture above the middle of its tiles, in tiles, whichever of its looks it has.
    pub fn rise(&self, thing: Ref<Thing>) -> f32 {
        let models = self.things[thing].models.iter().map(|m| &self.models[m.0]);
        models
            .map(|m| m.size * crate::reach(m, [0.0, m.front.clamp(0.0, 1.0) - 1.0, 1.0]))
            .fold(0.0, f32::max)
    }

    /// The tiles about a building where not everything can stand, with how high it may rise there: before the
    /// front as far as the sills of the windows and the foot of the door, and at the sides as far as the eaves,
    /// which would hide its top.
    pub fn bounds(&self, b: &Building) -> Vec<(Point, f32)> {
        if usize::from(b.shell) >= self.shells.len() {
            return Vec::new();
        }
        let shell = &self.shells[Ref::new(b.shell)];
        let storey = shell.storey_of(b.w, b.h, b.floors);
        let eaves = storey * f32::from(b.floors) - 2.0 * shell.roof.overhang;
        let (w, h) = (i32::from(b.w), i32::from(b.h));
        let mut out = Vec::new();
        let mut tell = |x: i32, y: i32, high: f32| {
            out.push((Point::new(b.at.x + x, b.at.y + y), high));
        };
        for (x, y) in (0..h).flat_map(|y| (0..w).map(move |x| (x, y))) {
            if b.cell(x, y) == 0 {
                continue;
            }
            if b.cell(x, y + 1) == 0 {
                let door = b.doors.contains(&(x as u8, y as u8));
                let sill = match &shell.windows {
                    _ if door => 0.0,
                    Some(w) => 0.5 * (storey - w.size.1),
                    None => f32::MAX,
                };
                for far in 0..FRONT {
                    tell(x, y + 1 + far, sill + 0.5 + far as f32);
                }
            }
            if shell.roof.overhang <= 0.0 {
                continue;
            }
            for side in [x - 1, x + 1].into_iter().filter(|x| b.cell(*x, y) == 0) {
                // From the tile beside the foot of the wall northward, each a tile nearer to the eaves.
                let foot = (y..h).find(|y| b.cell(x, y + 1) == 0).unwrap_or(y);
                tell(side, y, eaves - 0.5 - (foot - y) as f32);
                if y == 0 || b.cell(x, y - 1) == 0 {
                    let rows = i32::from(hidden(shell, b.w, b.h, b.floors));
                    (1..=rows).for_each(|n| tell(side, y - n, 0.0));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use crate::{Content, RoofForm};

    /// No house looks crushed by its roof, none becomes a tower for it, and a flat roof asks for nothing.
    #[test]
    fn walls_keep_up_with_their_roofs() {
        let c = Content::embedded().unwrap();
        for (_, name, s) in c.shells.iter() {
            let mut hip = s.clone();
            hip.roof.forms = vec![(RoofForm::Hip, 1.0)];
            let mut before = 0.0;
            for n in 2..9 {
                let high = hip.storey_of(n + 1, n, 1);
                assert!(high >= before, "{name}: lower on a larger house");
                assert!(
                    (s.storey..=1.4 * s.storey + 0.001).contains(&high),
                    "{name}"
                );
                assert!(hip.storey_of(n + 1, n, 3) <= high, "{name}");
                before = high;
            }
            if s.roof
                .forms
                .iter()
                .all(|f| matches!(f.0, RoofForm::Flat { .. }))
            {
                assert_eq!(s.storey_of(5, 4, 1), s.storey, "{name}");
            }
        }
    }
}
