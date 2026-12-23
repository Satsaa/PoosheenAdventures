//! How much a building hides of what is behind it.

use crate::{Content, Ref, RoofForm, Shell};
use core_::{Building, Point};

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
}
