//! What can be asked of the land. Densities and tendencies: 1 is usual, 0 none, 2 twice as much on
//! average. Sliders go from 0 to 1.

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Settings {
    /// Tiles.
    pub w: i32,
    pub h: i32,
    /// Slider: one mainland to many islands.
    pub islandiness: f32,
    /// Slider: winding outlines to long straight and diagonal ones.
    pub straightness: f32,
    /// Slider: how strongly the kind of country shapes its land.
    pub influence: f32,
    pub hilliness: f32,
    pub water_depth: f32,
    /// Lakes and ponds per area, their size, and how much sizes differ.
    pub waters: f32,
    pub water_size: f32,
    pub water_variety: f32,
    /// Springs per area, the water they give, and how much that differs.
    pub rivers: f32,
    pub river_size: f32,
    pub river_variety: f32,
    pub region_size: f32,
    pub region_variety: f32,
    pub part_size: f32,
    pub part_variety: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            w: 480,
            h: 360,
            islandiness: 0.15,
            straightness: 0.35,
            influence: 0.6,
            hilliness: 1.0,
            water_depth: 1.0,
            waters: 1.0,
            water_size: 1.0,
            water_variety: 1.0,
            rivers: 1.0,
            river_size: 1.0,
            river_variety: 1.0,
            region_size: 1.0,
            region_variety: 1.0,
            part_size: 1.0,
            part_variety: 1.0,
        }
    }
}

impl Settings {
    pub fn sized(w: i32, h: i32) -> Self {
        Self {
            w,
            h,
            ..Self::default()
        }
    }

    /// The nearest settings that mean something.
    pub fn sane(mut self) -> Self {
        let fix = |v: &mut f32, low: f32, high: f32| {
            *v = if v.is_nan() { 1.0 } else { v.clamp(low, high) };
        };
        self.w = self.w.clamp(64, 16_000);
        self.h = self.h.clamp(64, 16_000);
        for v in [
            &mut self.islandiness,
            &mut self.straightness,
            &mut self.influence,
        ] {
            fix(v, 0.0, 1.0);
        }
        for v in [
            &mut self.hilliness,
            &mut self.water_depth,
            &mut self.waters,
            &mut self.water_variety,
            &mut self.rivers,
            &mut self.river_variety,
            &mut self.region_variety,
            &mut self.part_variety,
        ] {
            fix(v, 0.0, 10.0);
        }
        for v in [
            &mut self.water_size,
            &mut self.river_size,
            &mut self.region_size,
            &mut self.part_size,
        ] {
            fix(v, 0.1, 10.0);
        }
        self
    }
}
