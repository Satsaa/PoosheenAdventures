//! How much a building hides of what is behind it.

use crate::{Content, Ref, RoofForm, Shell, Thing};
use core_::{Building, Point};

/// Tiles before a front that are looked after. Nothing that stands farther off rises as high as a window.
const FRONT: i32 = 4;

/// Rows of tiles north of a building that its walls and roof stand before.
pub fn hidden(shell: &Shell, w: u8, h: u8, floors: u8) -> u8 {
    let walls = shell.storey * f32::from(floors);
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
    libm::ceilf(walls + (top + lift).max(towers) - 0.12) as u8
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
        let eaves = shell.storey * f32::from(b.floors) - 2.0 * shell.roof.overhang;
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
                    Some(w) => 0.5 * (shell.storey - w.size.1),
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
