//! Tile-scale landforms shared by world generation and the terrain texture baker.
pub mod art;
pub mod coast;
pub mod contour;
pub mod geography;
pub mod geometry;
mod js;

pub type Point = [i32; 2];
#[derive(Clone, Debug)]
pub struct Contour {
    pub level: i32,
    pub hole: bool,
    pub closed: bool,
    pub toe: Vec<Point>,
    pub crest: Vec<Point>,
}
#[derive(Clone, Debug)]
pub struct Scene {
    pub w: usize,
    pub h: usize,
    pub contours: Vec<Contour>,
    pub local_terraces: bool,
}
#[derive(Clone, Debug)]
pub struct Options {
    pub levels: i32,
    pub relief: f64,
    pub north: f64,
    pub shelves: f64,
    pub ridges: usize,
    pub ridge_width: f64,
    pub variation: f64,
    pub detail: f64,
    pub jogged: bool,
    pub local_terraces: bool,
    pub attached: bool,
    pub river_weight: f64,
    pub sea_weight: f64,
    pub regions: usize,
    pub beach_weight: f64,
    pub marsh_weight: f64,
    /// How many standard maps the map holds (see `pcore::settings::map_scale`): a larger map is more
    /// of the same landscape, with more hills and stretches of open plain. 1 is the playground's own.
    pub scale: f64,
    /// The world's own water rules (`content::waters`): no stub courses, lakes where courses begin
    /// and end, islands in the larger ones, standing water too small to be a lake dried up, and a
    /// waterfall's whole face falling. Off, the watershed is the playground's own.
    pub waters: bool,
    /// A world shape set by hand; `None` is the playground's own.
    pub coast: Option<coast::Coast>,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            levels: 6,
            relief: 1.,
            north: 2.4,
            shelves: 2.,
            ridges: 0,
            ridge_width: 15.,
            variation: 0.1,
            detail: 2.,
            jogged: true,
            local_terraces: true,
            attached: true,
            river_weight: 1.,
            sea_weight: 1.,
            regions: 18,
            beach_weight: 2.,
            marsh_weight: 0.5,
            scale: 1.,
            waters: false,
            coast: None,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Sector {
    pub wall: bool,
    pub level: i32,
    pub nx: i32,
    pub ny: i32,
    pub offset: i32,
    pub depth: i32,
    pub joined_top: bool,
    pub joined_bottom: bool,
}

impl Options {
    pub fn from_settings(s: &pcore::settings::GenSettings) -> Self {
        Self {
            // The legacy High relief switch also controls peak height. Relief itself
            // only scales the noise and still allows the full configured range.
            levels: if s.cliffs { s.levels } else { (s.levels * 2).div_ceil(3) } as i32,
            relief: s.relief * if s.cliffs { 1. } else { 0.6 },
            north: s.north,
            shelves: s.shelves,
            ridges: pcore::settings::nearest(s, pcore::settings::SettingKey::RidgeDensity) as usize,
            ridge_width: s.ridge_width,
            variation: s.variation,
            detail: s.detail,
            jogged: s.cliff_jogs,
            local_terraces: s.local_terraces,
            attached: s.cliff_clusters,
            river_weight: s.river_weight,
            sea_weight: if !s.coast_from_seed && s.landlocked >= 1. {
                0.
            } else {
                s.sea_weight * f64::from(s.ocean_size) / 4. * (1. + (0.8 - s.land_coverage) * 5.)
            },
            regions: pcore::settings::region_target(s),
            beach_weight: s.beach_frequency,
            marsh_weight: s.marsh_frequency,
            scale: {
                let (w, h) = s.tile_dimensions();
                pcore::settings::map_scale(w, h)
            },
            waters: true,
            coast: coast::Coast::from_settings(s),
        }
    }
}
