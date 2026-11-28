//! What the page gives the renderer each frame: `LitFrame`, `ObjDraw`, `Actor` (renderer.ts), and
//! the parts of `Gfx` (graphics.ts) and `Particles` (particles.ts) it reads.

use crate::sources::{DimMetaIn, Light, Sun};
use canon::Canon;

/// `ObjDraw`
pub struct ObjDraw<'a, O> {
    pub o: &'a O,
    pub done: bool,
    pub attach: bool,
    /// 0..1 fade (hidden / done changes)
    pub alpha: f64,
}

/// `Actor`: an animated character (NPCs, enemies, the player marker)
#[derive(Canon, Clone, Debug, Default, PartialEq)]
pub struct Actor {
    /// creature kind (see bake/creatures.ts)
    pub kind: String,
    /// world position in tiles (may be fractional while wandering) and the tile it stands on
    pub x: f64,
    pub y: f64,
    pub tile: f64,
    /// `Dir | 'w'`
    pub dir: String,
    /// `'idle' | 'walk'`
    pub clip: String,
    /// animation time in seconds
    pub at: f64,
    pub tint: Vec<f64>,
    /// emissive scale
    pub e: f64,
    /// 0..1 fade
    pub alpha: f64,
}

/// A particle (`P` in particles.ts), the fields the renderer reads.
#[derive(Canon, Clone, Debug, Default, PartialEq)]
pub struct Particle {
    pub k: String,
    pub x: f64,
    pub y: f64,
    pub life: f64,
    pub max: f64,
    pub size: f64,
    pub col: String,
    pub ph: f64,
}

/// The camera: centre in tiles, css px per tile.
#[derive(Canon, Clone, Debug, Default, PartialEq)]
pub struct Cam {
    pub x: f64,
    pub y: f64,
    pub s: f64,
}

/// `Gfx` (graphics.ts): the graphics settings the renderer reads.
#[derive(Canon, Clone, Debug, Default, PartialEq)]
pub struct Gfx {
    pub exposure: f64,
    pub tone_map: String,
    pub ambient: f64,
    pub sun_strength: f64,
    pub point_lights: f64,
    pub max_lights: f64,
    pub bloom: f64,
    pub bloom_threshold: f64,
    pub bloom_radius: f64,
    /// `'baked' | 'flat' | 'off'`
    pub shadows: String,
    pub shadow_strength: f64,
    pub shadow_softness: f64,
    pub terrain_shadows: bool,
    pub contact_shadows: f64,
    pub depth_overworld: f64,
    pub depth_underworld: f64,
    pub depth_sky: f64,
    pub depth_interior: f64,
    pub detail_distance: f64,
    pub detail_fade: f64,
    pub dither: bool,
    pub mipmaps: bool,
    pub render_scale: f64,
    pub max_pixels: f64,
    pub water: f64,
    pub water_foam: f64,
    pub water_glint: f64,
    pub water_glint_density: f64,
    pub water_glint_size: f64,
    pub water_glint_crest: f64,
    pub water_glint_low_sun: f64,
    pub water_glint_lights: f64,
    pub saturation: f64,
    pub contrast: f64,
    pub vignette: f64,
    pub fog_darkness: f64,
    pub fog_desaturation: f64,
    /// `'world' | 'screen' | 'none'`
    pub pixel_snap: String,
    pub animation_fps: f64,
    /// `'off' | 'subtle' | 'strong'`
    pub outline_creatures: String,
    pub outline_objects: String,
    pub outline_props: String,
    /// `'off' | '4' | '8' | 'all'`
    pub light_shadows: String,
    pub light_shadows_zoom: f64,
    pub light_shadows_softness: f64,
}

/// `LitFrame`
pub struct LitFrame<'a, D, O> {
    pub dim: &'a D,
    pub meta: DimMetaIn<'a>,
    pub cam: Cam,
    pub css_w: f64,
    pub css_h: f64,
    pub dpr: f64,
    pub t: f64,
    /// seconds since the last frame
    pub dt: f64,
    pub motion: bool,
    pub ghost: Option<(&'a D, DimMetaIn<'a>)>,
    /// objects near the view (already culled by the caller)
    pub objs: Vec<ObjDraw<'a, O>>,
    pub lights: &'a [Light],
    /// `particles.list` (None: no particles)
    pub particles: Option<&'a [Particle]>,
    pub fresh: f64,
    /// animated characters (NPCs, enemies, the player marker)
    pub actors: &'a [Actor],
    pub gfx: &'a Gfx,
    /// time-of-day sun; applied to outdoor moods only
    pub sun: Option<&'a Sun>,
    /// fixed internal resolution scale (integer zoom: device pixels / an integer)
    pub rs_fix: Option<f64>,
}
