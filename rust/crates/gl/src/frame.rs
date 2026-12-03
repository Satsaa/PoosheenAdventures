//! What the page gives the renderer each frame: `LitFrame`, `ObjDraw`, `Actor` (renderer.ts), and
//! the parts of `Gfx` (graphics.ts) and `Particles` (particles.ts) it reads.

use crate::sources::{DimMetaIn, Light, Sun};
use canon::Canon;
use pcore::types::Dir;
use render::graphics::{LightShadows, Outline, PixelSnap, Shadows, ToneMap};
use render::particles::PKind;
use render::util::Rgb;

/// `ObjDraw`
pub struct ObjDraw<'a, O> {
    pub o: &'a O,
    pub done: bool,
    pub attach: bool,
    /// 0..1 fade (hidden / done changes)
    pub alpha: f64,
}

/// `Actor`: an animated character (NPCs, enemies, the player marker)
#[derive(Canon, Clone, Debug, PartialEq)]
pub struct Actor {
    /// creature kind (see bake/creatures.ts)
    pub kind: String,
    /// world position in tiles (may be fractional while wandering) and the tile it stands on
    pub x: f64,
    pub y: f64,
    pub tile: f64,
    pub dir: Dir,
    pub clip: Clip,
    /// animation time in seconds
    pub at: f64,
    pub tint: Rgb,
    /// emissive scale
    pub e: f64,
    /// 0..1 fade
    pub alpha: f64,
}

/// `'idle' | 'walk'`
#[derive(Canon, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[canon(rename_all = "lowercase")]
pub enum Clip {
    #[default]
    Idle,
    Walk,
}

impl From<Clip> for bake::creatures::ClipName {
    fn from(c: Clip) -> Self {
        match c {
            Clip::Idle => Self::Idle,
            Clip::Walk => Self::Walk,
        }
    }
}

/// A particle (`P` in particles.ts), the fields the renderer reads.
#[derive(Canon, Clone, Debug, PartialEq)]
pub struct Particle {
    pub k: PKind,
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
    pub tone_map: ToneMap,
    pub ambient: f64,
    pub sun_strength: f64,
    pub point_lights: f64,
    pub max_lights: f64,
    pub bloom: f64,
    pub bloom_threshold: f64,
    pub bloom_radius: f64,
    pub shadows: Shadows,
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
    pub pixel_snap: PixelSnap,
    pub animation_fps: f64,
    pub outline_creatures: Outline,
    pub outline_objects: Outline,
    pub outline_props: Outline,
    pub light_shadows: LightShadows,
    pub light_shadows_zoom: f64,
    pub light_shadows_softness: f64,
    /// how baked terrain tiles blend their cliff edges, 0 off, 1 bottom, 2 top, 3 both
    /// (`terrain_art::blend_of`; None: leave it as it is, both at first)
    pub terrain_blend: Option<f64>,
}

impl From<&render::graphics::Gfx> for Gfx {
    fn from(g: &render::graphics::Gfx) -> Self {
        Self {
            exposure: g.exposure, tone_map: g.tone_map, ambient: g.ambient, sun_strength: g.sun_strength, point_lights: g.point_lights, max_lights: g.max_lights,
            bloom: g.bloom, bloom_threshold: g.bloom_threshold, bloom_radius: g.bloom_radius, shadows: g.shadows, shadow_strength: g.shadow_strength, shadow_softness: g.shadow_softness,
            terrain_shadows: g.terrain_shadows, contact_shadows: g.contact_shadows, depth_overworld: g.depth_overworld, depth_underworld: g.depth_underworld, depth_sky: g.depth_sky, depth_interior: g.depth_interior,
            detail_distance: g.detail_distance, detail_fade: g.detail_fade, dither: g.dither, mipmaps: g.mipmaps, render_scale: g.render_scale, max_pixels: g.max_pixels,
            water: g.water, water_foam: g.water_foam, water_glint: g.water_glint, water_glint_density: g.water_glint_density, water_glint_size: g.water_glint_size, water_glint_crest: g.water_glint_crest,
            water_glint_low_sun: g.water_glint_low_sun, water_glint_lights: g.water_glint_lights, saturation: g.saturation, contrast: g.contrast, vignette: g.vignette, fog_darkness: g.fog_darkness,
            fog_desaturation: g.fog_desaturation, pixel_snap: g.pixel_snap, animation_fps: g.animation_fps, outline_creatures: g.outline_creatures, outline_objects: g.outline_objects, outline_props: g.outline_props,
            light_shadows: g.light_shadows, light_shadows_zoom: g.light_shadows_zoom, light_shadows_softness: g.light_shadows_softness,
            terrain_blend: Some(g.terrain_blend),
        }
    }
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

#[cfg(test)]
mod tests {
    use render::graphics::{default_graphics, gfx, GVal};

    /// The `terrainBlend` setting reaches the renderer with every frame's graphics.
    #[test]
    fn the_terrain_blend_setting_reaches_the_frame() {
        let mut g = default_graphics();
        assert_eq!(super::Gfx::from(&gfx(&g)).terrain_blend, Some(3.0));
        g.set("terrainBlend", GVal::Num(1.0));
        assert_eq!(super::Gfx::from(&gfx(&g)).terrain_blend, Some(1.0));
    }
}
