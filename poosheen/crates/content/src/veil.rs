//! How much a building hides of what is behind it.

use crate::{Content, Ref, RoofForm, Shell};
use core_::{Building, Point};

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
