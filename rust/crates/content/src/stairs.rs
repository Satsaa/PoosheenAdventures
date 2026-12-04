//! Materials for steps cut into terrain and for freestanding stair flights.
pub struct Finish {
    top: [u8; 3],
    riser: [u8; 3],
    timber: bool,
    block: f64,
}

/// Steps cut into the native cliff rock, in the rock's own tones (`rock`: its mean
/// colour where the flight is cut): its highlight for the treads, its recess for the
/// risers and parapet edges, so a flight is of the wall it climbs.
pub fn cut_rock(rock: [u8; 3]) -> Finish {
    let mix = |by: f64, add: f64| rock.map(|c| (f64::from(c) * by + add).round().clamp(0., 255.) as u8);
    Finish {
        top: mix(1.12, 14.),
        riser: mix(0.62, 0.),
        timber: false,
        block: 16.,
    }
}

/// Steps cut into a ground's own face (a dungeon's walls, a cave's ledges, a built wall), in
/// that ground's colour ramp (`TileDef::ramp`, dark to light): the treads its lit end, the
/// risers and the parapets' edges its dark end, so a flight is of the wall set it climbs.
pub fn of_ramp(ramp: &[[u8; 3]]) -> Finish {
    let last = ramp.len().saturating_sub(1);
    Finish {
        top: ramp[last.saturating_sub(1).max(last.min(1))],
        riser: ramp[last.min(1)],
        timber: false,
        block: 8.,
    }
}

fn shade(c: [u8; 3], by: f64) -> [u8; 3] {
    c.map(|c| (f64::from(c) + by).round().clamp(0., 255.) as u8)
}

impl Finish {
    /// The parapet along a flight's side: `d` from its outer edge (0) to the steps (1), `up`
    /// along the flight in design pixels. A dark outer edge, a lit coping laid in blocks,
    /// and the coping's shadow on the steps.
    pub fn parapet(&self, d: f64, up: f64, grain: f64) -> [u8; 3] {
        if d < 0.28 {
            return shade(self.riser, -40. + grain);
        }
        if d > 0.82 {
            return shade(self.riser, -18. + grain);
        }
        let joint = up.rem_euclid(self.block * 0.5) < 0.7;
        shade(self.top, if joint { -34. } else { 10. } + grain)
    }

    /// The lip of a flight's last step: `t` from the landing's edge (0) inward (1).
    pub fn nosing(&self, t: f64, across: f64, grain: f64) -> [u8; 3] {
        if t < 0.4 {
            return shade(self.riser, -30. + grain);
        }
        let joint = across.rem_euclid(self.block) < 0.62;
        shade(self.top, if joint { -20. } else { 22. } + grain)
    }

    /// The foot of a flight's first step: `t` from the ground's edge (0) inward (1).
    pub fn footing(&self, t: f64, _across: f64, grain: f64) -> [u8; 3] {
        shade(self.riser, if t < 0.5 { -36. } else { -14. } + grain)
    }

    /// A landing's paving, `x` and `y` in design pixels: the treads' stone laid level, in
    /// blocks.
    pub fn paving(&self, x: f64, y: f64, grain: f64) -> [u8; 3] {
        let course = (y / (self.block * 0.5)).floor();
        let joint = (x + course * self.block * 0.5).rem_euclid(self.block) < 0.62 || y.rem_euclid(self.block * 0.5) < 0.62;
        shade(self.top, if joint { -20. } else { 4. } + grain)
    }

    /// Across and up in design pixels, so a wide flight has continuous treads.
    pub fn texel(&self, across: f64, up: f64, grain: f64) -> [u8; 3] {
        let step = up / 4.;
        let phase = step.rem_euclid(1.);
        let joint = (across + step.floor() * self.block * 0.5).rem_euclid(self.block);
        let top = phase > 0.32;
        let base = if top { self.top } else { self.riser };
        let mut shade = if (0.32..0.54).contains(&phase) {
            13.
        } else {
            0.
        };
        if self.timber {
            if top && ((joint - 2.).abs() < 0.5 || (joint - 14.).abs() < 0.5) && phase < 0.68 {
                shade -= 28.;
            }
            shade += (across * 0.8 + phase * 13.).sin() * 2.8;
        } else if joint < 0.62 {
            shade -= 20.;
        }
        base.map(|c| (f64::from(c) + shade + grain).round().clamp(0., 255.) as u8)
    }
}
