//! Materials for steps cut into terrain and for freestanding stair flights.
use crate::BiomeId;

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

pub fn finish(biome: BiomeId) -> Finish {
    use BiomeId::*;
    match biome {
        Plains => Finish {
            top: [165, 151, 110],
            riser: [102, 91, 67],
            timber: false,
            block: 8.,
        },
        Forest => Finish {
            top: [155, 123, 80],
            riser: [89, 68, 46],
            timber: true,
            block: 16.,
        },
        Mountain => Finish {
            top: [151, 152, 151],
            riser: [86, 88, 94],
            timber: false,
            block: 8.,
        },
        Lake => Finish {
            top: [143, 142, 106],
            riser: [83, 87, 67],
            timber: true,
            block: 16.,
        },
        Desert => Finish {
            top: [215, 177, 115],
            riser: [146, 104, 68],
            timber: false,
            block: 16.,
        },
        Snow => Finish {
            top: [212, 224, 225],
            riser: [116, 140, 153],
            timber: false,
            block: 8.,
        },
        Badlands => Finish {
            top: [191, 131, 98],
            riser: [122, 76, 63],
            timber: false,
            block: 8.,
        },
        Beach => Finish {
            top: [209, 195, 155],
            riser: [148, 129, 97],
            timber: false,
            block: 16.,
        },
        Cavern => Finish {
            top: [146, 132, 142],
            riser: [79, 70, 83],
            timber: false,
            block: 8.,
        },
        Flooded => Finish {
            top: [126, 149, 139],
            riser: [69, 89, 87],
            timber: true,
            block: 16.,
        },
        Crystal => Finish {
            top: [171, 157, 196],
            riser: [97, 83, 125],
            timber: false,
            block: 8.,
        },
        Magma => Finish {
            top: [135, 105, 98],
            riser: [74, 62, 69],
            timber: false,
            block: 8.,
        },
        Castle => Finish {
            top: [165, 157, 174],
            riser: [92, 84, 106],
            timber: false,
            block: 8.,
        },
        Town => Finish {
            top: [178, 149, 119],
            riser: [110, 89, 72],
            timber: false,
            block: 8.,
        },
        Sky => Finish {
            top: [213, 221, 238],
            riser: [132, 149, 178],
            timber: false,
            block: 16.,
        },
        River => Finish {
            top: [161, 145, 111],
            riser: [94, 82, 62],
            timber: true,
            block: 16.,
        },
        Ocean => Finish {
            top: [164, 154, 131],
            riser: [96, 91, 79],
            timber: true,
            block: 16.,
        },
        Range => Finish {
            top: [159, 148, 140],
            riser: [85, 79, 80],
            timber: false,
            block: 8.,
        },
        Thicket => Finish {
            top: [128, 107, 73],
            riser: [73, 61, 44],
            timber: true,
            block: 16.,
        },
        Wastes => Finish {
            top: [169, 136, 104],
            riser: [99, 79, 65],
            timber: false,
            block: 8.,
        },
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
