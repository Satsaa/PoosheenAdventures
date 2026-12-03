//! Port of `demo/src/render/graphics.ts`.
//! Graphics settings: how the map is drawn, never what is generated. Changing one must not
//! regenerate the world. Described by metadata so the settings UI is built from this list.
//! The renderer owns this file: add a def here and it shows up in the UI.
//!
//! A partial settings object (what `normalizeGraphics` accepts: any JS value) is a
//! `serde_json::Value`, as in `pcore::settings`: `null` stands for `undefined`, and a number that is
//! not finite is any non-number (`normalizeGraphics` skips both alike).

use canon::serde_json::{Map, Number, Value};
use canon::{Canon, CV};
use pcore::Record;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GType {
    Int,
    Float,
    Bool,
    Enum,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GOption {
    pub value: &'static str,
    pub label: &'static str,
    pub help: Option<&'static str>,
}

/// `GraphicsDef['default']`
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GDefault {
    Num(f64),
    Bool(bool),
    Str(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GraphicsDef {
    pub key: &'static str,
    pub label: &'static str,
    pub group: &'static str,
    pub ty: GType,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    pub options: Option<&'static [GOption]>,
    /** numbers: the only values allowed; anything else snaps to the nearest */
    pub values: Option<&'static [f64]>,
    pub default: GDefault,
    pub help: &'static str,
    /** extra words the search should match */
    pub keywords: Option<&'static str>,
}

/// One graphics setting's value (`number | boolean | string`).
#[derive(Clone, Debug, PartialEq)]
pub enum GVal {
    Num(f64),
    Bool(bool),
    Str(String),
}

impl GVal {
    fn of(d: GDefault) -> Self {
        match d {
            GDefault::Num(x) => GVal::Num(x),
            GDefault::Bool(b) => GVal::Bool(b),
            GDefault::Str(s) => GVal::Str(s.to_owned()),
        }
    }
    /// as a JSON value (a number that is not finite becomes a string: both are skipped alike)
    pub fn to_json(&self) -> Value {
        match self {
            GVal::Num(x) => Number::from_f64(*x).map_or_else(|| Value::String((*x).to_string()), Value::Number),
            GVal::Bool(b) => Value::Bool(*b),
            GVal::Str(s) => Value::String(s.clone()),
        }
    }
    pub fn num(&self) -> f64 {
        match self {
            GVal::Num(x) => *x,
            _ => panic!("not a number setting"),
        }
    }
    pub fn bool(&self) -> bool {
        match self {
            GVal::Bool(b) => *b,
            _ => panic!("not a boolean setting"),
        }
    }
    pub fn str(&self) -> &str {
        match self {
            GVal::Str(s) => s,
            _ => panic!("not an enum setting"),
        }
    }
}

impl Canon for GVal {
    fn to_cv(&self) -> CV {
        match self {
            GVal::Num(x) => CV::Num(*x),
            GVal::Bool(b) => CV::Bool(*b),
            GVal::Str(s) => CV::Str(s.clone()),
        }
    }
    fn from_cv(v: &Value) -> canon::Result<Self> {
        match v {
            Value::Bool(b) => Ok(GVal::Bool(*b)),
            Value::String(s) => Ok(GVal::Str(s.clone())),
            _ => f64::from_cv(v).map(GVal::Num),
        }
    }
}

pub type GraphicsSettings = Record<GVal>;

const L: &str = "Graphics: light";
const S: &str = "Graphics: shadows";
const DT: &str = "Graphics: detail";
const W: &str = "Graphics: water";
const WL: &str = "Graphics: walls";
const P: &str = "Graphics: post";
const O: &str = "Graphics: overlay";
const C: &str = "Graphics: camera";

/// (the four cliff-height settings are written out, as the TS `map` over the kinds of map makes them)
pub static GRAPHICS_DEFS: &[GraphicsDef] = &[
    GraphicsDef { key: "exposure", label: "Exposure", group: L, ty: GType::Float, min: Some(0.25), max: Some(3.0), step: Some(0.05), options: None, values: None, default: GDefault::Num(1.0), help: "Overall brightness before tone mapping, on top of each scene's own exposure. Lower it where bright scenes wash out.", keywords: Some("brightness tone blown out") },
    GraphicsDef { key: "toneMap", label: "Tone mapping", group: L, ty: GType::Enum, min: None, max: None, step: None, options: Some(&[GOption { value: "filmic", label: "Filmic", help: Some("Soft shoulder, keeps bright skies from clipping") }, GOption { value: "reinhard", label: "Reinhard", help: Some("Gentle, slightly flat") }, GOption { value: "punchy", label: "Punchy", help: Some("Contrasty, clips highlights earlier") }, GOption { value: "none", label: "None (clamp)", help: None }]), values: None, default: GDefault::Str("filmic"), help: "How bright values are squeezed into the screen range.", keywords: Some("tonemap hdr aces curve") },
    GraphicsDef { key: "ambient", label: "Ambient light", group: L, ty: GType::Float, min: Some(0.0), max: Some(2.5), step: Some(0.05), options: None, values: None, default: GDefault::Num(1.0), help: "Strength of the sky / cave fill light that reaches everything.", keywords: Some("fill dark brightness") },
    GraphicsDef { key: "sunStrength", label: "Sun / moon strength", group: L, ty: GType::Float, min: Some(0.0), max: Some(2.0), step: Some(0.05), options: None, values: None, default: GDefault::Num(1.0), help: "Strength of the key light from the sun (or the moon at night).", keywords: Some("key light directional") },
    GraphicsDef { key: "pointLights", label: "Point light intensity", group: L, ty: GType::Float, min: Some(0.0), max: Some(3.0), step: Some(0.05), options: None, values: None, default: GDefault::Num(1.0), help: "Brightness of lanterns, windows, crystals, lava and torches.", keywords: Some("lamps torches glow") },
    GraphicsDef { key: "maxLights", label: "Max point lights", group: L, ty: GType::Int, min: Some(0.0), max: Some(28.0), step: Some(1.0), options: None, values: None, default: GDefault::Num(28.0), help: "How many point lights near the view are evaluated per pixel. Lower is faster.", keywords: Some("performance lights count") },
    GraphicsDef { key: "bloom", label: "Bloom", group: L, ty: GType::Float, min: Some(0.0), max: Some(2.0), step: Some(0.05), options: None, values: None, default: GDefault::Num(1.0), help: "Strength of the glow around bright and emissive pixels.", keywords: Some("glow") },
    GraphicsDef { key: "bloomThreshold", label: "Bloom threshold", group: L, ty: GType::Float, min: Some(0.0), max: Some(2.0), step: Some(0.05), options: None, values: None, default: GDefault::Num(0.85), help: "How bright a pixel must be (after exposure) before it glows.", keywords: Some("glow") },
    GraphicsDef { key: "bloomRadius", label: "Bloom radius", group: L, ty: GType::Float, min: Some(0.5), max: Some(3.0), step: Some(0.1), options: None, values: None, default: GDefault::Num(1.0), help: "How far the glow spreads.", keywords: Some("glow size blur") },
    GraphicsDef { key: "shadows", label: "Shadows", group: S, ty: GType::Enum, min: None, max: None, step: None, options: Some(&[GOption { value: "baked", label: "From models", help: Some("Projected from each sprite's baked 3D height map, for the current sun") }, GOption { value: "flat", label: "Flat", help: Some("A flattened, sheared copy of each sprite's silhouette") }, GOption { value: "off", label: "Off", help: None }]), values: None, default: GDefault::Str("baked"), help: "How things standing on the ground cast shadows. Shadows are computed in world space, so they never depend on what is on screen.", keywords: Some("shade sun") },
    GraphicsDef { key: "shadowStrength", label: "Shadow strength", group: S, ty: GType::Float, min: Some(0.0), max: Some(1.0), step: Some(0.05), options: None, values: None, default: GDefault::Num(0.7), help: "How much of the sun a shadow blocks.", keywords: Some("shade darkness") },
    GraphicsDef { key: "shadowSoftness", label: "Shadow softness", group: S, ty: GType::Float, min: Some(0.0), max: Some(1.0), step: Some(0.05), options: None, values: None, default: GDefault::Num(0.25), help: "Blurs shadow edges by up to a few pixels (0 keeps hard pixel edges).", keywords: Some("shade blur penumbra") },
    GraphicsDef { key: "terrainShadows", label: "Cliff shadows", group: S, ty: GType::Bool, min: None, max: None, step: None, options: None, values: None, default: GDefault::Bool(true), help: "Raised ground and cliffs cast shadows from the tile heights. Independent of \"Shadows\" on purpose: stays on when prop shadows are off.", keywords: Some("shade cliff terrain") },
    GraphicsDef { key: "depthOverworld", label: "Cliff height for light: overworld", group: S, ty: GType::Float, min: Some(1.0), max: Some(4.0), step: Some(0.1), options: None, values: None, default: GDefault::Num(2.5), help: "How tall a level of raised ground counts as for light and shadow in overworld, as a multiple of its lift (one level is 0.4 of a tile; 2.5 makes it a whole tile). Higher: longer cliff shadows. Wall faces cast as upright walls either way.", keywords: Some("cliff shadow depth height layer multiplier") },
    GraphicsDef { key: "depthUnderworld", label: "Cliff height for light: underworld", group: S, ty: GType::Float, min: Some(1.0), max: Some(4.0), step: Some(0.1), options: None, values: None, default: GDefault::Num(2.5), help: "How tall a level of raised ground counts as for light and shadow in underworld, as a multiple of its lift (one level is 0.4 of a tile; 2.5 makes it a whole tile). Higher: longer cliff shadows. Wall faces cast as upright walls either way.", keywords: Some("cliff shadow depth height layer multiplier") },
    GraphicsDef { key: "depthSky", label: "Cliff height for light: sky", group: S, ty: GType::Float, min: Some(1.0), max: Some(4.0), step: Some(0.1), options: None, values: None, default: GDefault::Num(2.5), help: "How tall a level of raised ground counts as for light and shadow in sky, as a multiple of its lift (one level is 0.4 of a tile; 2.5 makes it a whole tile). Higher: longer cliff shadows. Wall faces cast as upright walls either way.", keywords: Some("cliff shadow depth height layer multiplier") },
    GraphicsDef { key: "depthInterior", label: "Cliff height for light: interiors", group: S, ty: GType::Float, min: Some(1.0), max: Some(4.0), step: Some(0.1), options: None, values: None, default: GDefault::Num(2.5), help: "How tall a level of raised ground counts as for light and shadow in interiors, as a multiple of its lift (one level is 0.4 of a tile; 2.5 makes it a whole tile). Higher: longer cliff shadows. Wall faces cast as upright walls either way.", keywords: Some("cliff shadow depth height layer multiplier") },
    GraphicsDef { key: "contactShadows", label: "Contact shadows", group: S, ty: GType::Float, min: Some(0.0), max: Some(1.0), step: Some(0.05), options: None, values: None, default: GDefault::Num(0.4), help: "Darkening where props and walls meet the ground. Independent of \"Shadows\" on purpose (it is ambient occlusion, not sun shadow).", keywords: Some("ao ambient occlusion grounding") },
    GraphicsDef { key: "lightShadows", label: "Point-light shadows", group: S, ty: GType::Enum, min: None, max: None, step: None, options: Some(&[GOption { value: "off", label: "Off", help: None }, GOption { value: "4", label: "Nearest 4", help: None }, GOption { value: "8", label: "Nearest 8", help: None }, GOption { value: "all", label: "All active", help: None }]), values: None, default: GDefault::Str("8"), help: "Walls, props and creatures cast shadows from torches, lanterns and crystals when zoomed in (the strongest lights on screen first). Each light costs about 12 texture reads per pixel.", keywords: Some("torch shadow occlusion lights") },
    GraphicsDef { key: "lightShadowsZoom", label: "Point-light shadows from zoom", group: S, ty: GType::Float, min: Some(4.0), max: Some(64.0), step: Some(1.0), options: None, values: None, default: GDefault::Num(20.0), help: "Pixels per tile above which point-light shadows switch on (faded in over a few px/tile).", keywords: Some("torch shadow zoom threshold") },
    GraphicsDef { key: "lightShadowsSoftness", label: "Point-light shadow softness", group: S, ty: GType::Float, min: Some(0.0), max: Some(1.0), step: Some(0.05), options: None, values: None, default: GDefault::Num(0.3), help: "Soft (1) or hard pixel (0) edges of point-light shadows.", keywords: Some("torch shadow blur") },
    GraphicsDef { key: "detailDistance", label: "Detail distance", group: DT, ty: GType::Float, min: Some(2.0), max: Some(24.0), step: Some(0.5), options: None, values: None, default: GDefault::Num(4.0), help: "Zoom level (pixels per tile) below which the low-resolution overview replaces full-detail tiles and sprites.", keywords: Some("dither lod overview distance") },
    GraphicsDef { key: "detailFade", label: "Detail fade", group: DT, ty: GType::Float, min: Some(0.0), max: Some(12.0), step: Some(0.5), options: None, values: None, default: GDefault::Num(4.0), help: "How many pixels per tile the cross-fade between overview and full detail lasts.", keywords: Some("dither lod") },
    GraphicsDef { key: "terrainBlend", label: "Terrain edge blend", group: DT, ty: GType::Int, min: Some(0.), max: Some(3.), step: Some(1.), options: None, values: None, default: GDefault::Num(3.), help: "Baked contacts between cliff and floor. 0 off, 1 bottom, 2 top, 3 both.", keywords: Some("wall texture lip toe blend") },
    GraphicsDef { key: "spriteResolution", label: "Texture resolution", group: DT, ty: GType::Int, min: Some(16.0), max: Some(128.0), step: Some(16.0), options: None, values: Some(&[16.0, 32.0, 64.0, 128.0]), default: GDefault::Num(16.0), help: "Texels per tile of every texture in the world: ground, wall faces, masks, decals, trees, props, objects, buildings, creatures and characters, with the lighting, shadow and water grids following. 16, 32, 64 or 128. Changing it bakes everything again at the new size (standing sprites as they are needed).", keywords: Some("pixel size sprite texture resolution detail hd bake") },
    GraphicsDef { key: "animationFps", label: "Animation frame rate", group: DT, ty: GType::Int, min: Some(4.0), max: Some(17.0), step: Some(1.0), options: None, values: None, default: GDefault::Num(7.0), help: "Frames per second of creature animations. A walk cycle always lasts the same time; a higher rate draws it in more frames (4 fps: 2 frames, 7: 4, 17: 10), which are baked as they are needed.", keywords: Some("animation fps frames smooth choppy walk cycle") },
    GraphicsDef { key: "mipmaps", label: "Mipmaps", group: DT, ty: GType::Bool, min: None, max: None, step: None, options: None, values: None, default: GDefault::Bool(true), help: "When zoomed out, average the pixels that fall on one screen pixel instead of picking one. Applies to the terrain and to every sprite (trees, props, objects, characters), on colour, shading and glow alike. Stops them shimmering while the view moves; off is crisper but noisier.", keywords: Some("mip aliasing shimmer flicker zoom out filter smooth") },
    GraphicsDef { key: "dither", label: "Dithered fade", group: DT, ty: GType::Bool, min: None, max: None, step: None, options: None, values: None, default: GDefault::Bool(true), help: "Cross-fade with an ordered pixel dither (on) or switch hard at the detail distance (off).", keywords: Some("dither lod transition") },
    GraphicsDef { key: "outlineCreatures", label: "Outline: creatures", group: DT, ty: GType::Enum, min: None, max: None, step: None, options: Some(&[GOption { value: "off", label: "Off", help: None }, GOption { value: "subtle", label: "Subtle", help: None }, GOption { value: "strong", label: "Strong", help: None }]), values: None, default: GDefault::Str("subtle"), help: "A 1 px darker rim (a darker shade of the sprite's own edge colour) around enemies, NPCs, bosses and the start marker.", keywords: Some("outline edge readability enemies npc") },
    GraphicsDef { key: "outlineObjects", label: "Outline: objects", group: DT, ty: GType::Enum, min: None, max: None, step: None, options: Some(&[GOption { value: "off", label: "Off", help: None }, GOption { value: "subtle", label: "Subtle", help: None }, GOption { value: "strong", label: "Strong", help: None }]), values: None, default: GDefault::Str("subtle"), help: "Rim around chests, gates, entrances, sources and stairs.", keywords: Some("outline edge readability chest gate") },
    GraphicsDef { key: "outlineProps", label: "Outline: props", group: DT, ty: GType::Enum, min: None, max: None, step: None, options: Some(&[GOption { value: "off", label: "Off", help: None }, GOption { value: "subtle", label: "Subtle", help: None }, GOption { value: "strong", label: "Strong", help: None }]), values: None, default: GDefault::Str("off"), help: "Rim around trees, rocks and buildings.", keywords: Some("outline edge trees houses") },
    GraphicsDef { key: "renderScale", label: "Render scale", group: DT, ty: GType::Float, min: Some(0.35), max: Some(2.0), step: Some(0.05), options: None, values: None, default: GDefault::Num(1.0), help: "Internal resolution relative to the screen (capped by the device pixel ratio). Lower is faster and chunkier.", keywords: Some("resolution performance pixels dpr") },
    GraphicsDef { key: "maxPixels", label: "Max internal megapixels", group: DT, ty: GType::Float, min: Some(0.3), max: Some(6.0), step: Some(0.1), options: None, values: None, default: GDefault::Num(1.6), help: "Upper bound on the lit renderer's internal resolution, in millions of pixels.", keywords: Some("resolution performance cap") },
    GraphicsDef { key: "particles", label: "Particle density", group: DT, ty: GType::Float, min: Some(0.0), max: Some(2.0), step: Some(0.05), options: None, values: None, default: GDefault::Num(1.0), help: "Fireflies, embers, snow, mist and sparkles.", keywords: Some("effects ambient") },
    GraphicsDef { key: "animation", label: "Creature animation", group: DT, ty: GType::Bool, min: None, max: None, step: None, options: None, values: None, default: GDefault::Bool(true), help: "Animate enemies and NPCs (they always stand still with reduced motion).", keywords: Some("motion wander enemies") },
    GraphicsDef { key: "faceRoom", label: "Wall faces: rooms", group: WL, ty: GType::Float, min: Some(4.0), max: Some(32.0), step: Some(1.0), options: None, values: None, default: GDefault::Num(16.0), help: "Indoors and underground every wall leans away from the floor, so all four show a face. This is how far each face reaches into the wall, in texture pixels (a tile is 16), for a wall one level over its floor: one tile by default. A wall more levels high reaches as far again for every level; the generator leaves room for that.", keywords: Some("dungeon cave room wall face size") },
    GraphicsDef { key: "faceSouth", label: "Wall faces: outdoors, facing south", group: WL, ty: GType::Float, min: Some(0.0), max: Some(32.0), step: Some(1.0), options: None, values: None, default: GDefault::Num(32.0), help: "Outdoors the face that looks toward the camera is the deep one: it reaches two tiles into the raised ground by default, for every level of the step: a cliff of two levels has a face twice as deep.", keywords: Some("cliff castle wall face size overworld bottom") },
    GraphicsDef { key: "faceSide", label: "Wall faces: outdoors, sides", group: WL, ty: GType::Float, min: Some(0.0), max: Some(32.0), step: Some(1.0), options: None, values: None, default: GDefault::Num(16.0), help: "Width of the faces that look east and west outdoors: one tile by default, for every level of the step: a cliff of two levels has a face twice as deep.", keywords: Some("cliff castle wall face size overworld left right") },
    GraphicsDef { key: "faceNorth", label: "Wall faces: outdoors, facing north", group: WL, ty: GType::Float, min: Some(0.0), max: Some(32.0), step: Some(1.0), options: None, values: None, default: GDefault::Num(16.0), help: "How far the face that looks away from the camera reaches into the raised ground outdoors: one tile by default, for every level of the step: a cliff of two levels has a face twice as deep.", keywords: Some("cliff castle wall face size overworld back") },
    GraphicsDef { key: "wallLip", label: "Wall faces: thin bevel", group: WL, ty: GType::Float, min: Some(0.0), max: Some(6.0), step: Some(0.5), options: None, values: None, default: GDefault::Num(1.5), help: "Width of the bevel on walls that show no side faces (low walls, kerbs, water edges).", keywords: Some("lip bevel kerb") },
    GraphicsDef { key: "water", label: "Water animation", group: W, ty: GType::Float, min: Some(0.0), max: Some(2.0), step: Some(0.05), options: None, values: None, default: GDefault::Num(1.0), help: "How strongly water, lava and waterfalls move.", keywords: Some("waves river flow") },
    GraphicsDef { key: "waterFoam", label: "Water foam", group: W, ty: GType::Float, min: Some(0.0), max: Some(2.0), step: Some(0.05), options: None, values: None, default: GDefault::Num(1.0), help: "Amount of drifting foam streaks on the open sea and of flow streaks on rivers (surf along coasts is always drawn).", keywords: Some("whitecaps waves streaks") },
    GraphicsDef { key: "waterGlint", label: "Speculars: brightness", group: W, ty: GType::Float, min: Some(0.0), max: Some(4.0), step: Some(0.05), options: None, values: None, default: GDefault::Num(1.0), help: "How bright the sun and moon glints on water are. 0 switches them off.", keywords: Some("specular sparkle glint sea highlight") },
    GraphicsDef { key: "waterGlintDensity", label: "Speculars: density", group: W, ty: GType::Float, min: Some(0.0), max: Some(8.0), step: Some(0.1), options: None, values: None, default: GDefault::Num(1.0), help: "How many glints there are. 1 is sparse; 8 covers the crests in sparkle.", keywords: Some("specular sparkle glint count amount") },
    GraphicsDef { key: "waterGlintSize", label: "Speculars: size", group: W, ty: GType::Int, min: Some(1.0), max: Some(8.0), step: Some(1.0), options: None, values: None, default: GDefault::Num(4.0), help: "Size of one glint in texture pixels (a tile is 16).", keywords: Some("specular sparkle glint pixel") },
    GraphicsDef { key: "waterGlintCrest", label: "Speculars: crest focus", group: W, ty: GType::Float, min: Some(0.0), max: Some(1.25), step: Some(0.05), options: None, values: None, default: GDefault::Num(1.0), help: "How strictly glints keep to the crests of the swell. 0 scatters them over all water; higher values leave only the tops of the highest waves.", keywords: Some("specular sparkle glint waves swell spread") },
    GraphicsDef { key: "waterGlintLowSun", label: "Speculars: low-sun boost", group: W, ty: GType::Float, min: Some(0.0), max: Some(4.0), step: Some(0.1), options: None, values: None, default: GDefault::Num(1.0), help: "How much brighter glints get when the sun or moon is near the horizon. 0 keeps them the same all day.", keywords: Some("specular sparkle glint sunset dusk dawn time") },
    GraphicsDef { key: "waterGlintLights", label: "Speculars: from lamps", group: W, ty: GType::Float, min: Some(0.0), max: Some(4.0), step: Some(0.05), options: None, values: None, default: GDefault::Num(1.0), help: "Glints that torches, lanterns and other point lights make on water near them.", keywords: Some("specular sparkle glint torch point light cave") },
    GraphicsDef { key: "saturation", label: "Saturation", group: P, ty: GType::Float, min: Some(0.0), max: Some(2.0), step: Some(0.05), options: None, values: None, default: GDefault::Num(1.0), help: "Colour intensity after lighting (1 = each scene's own grade).", keywords: Some("colour grade vivid") },
    GraphicsDef { key: "contrast", label: "Contrast", group: P, ty: GType::Float, min: Some(0.5), max: Some(1.6), step: Some(0.02), options: None, values: None, default: GDefault::Num(1.0), help: "Contrast after lighting (1 = each scene's own grade).", keywords: Some("grade") },
    GraphicsDef { key: "vignette", label: "Vignette", group: P, ty: GType::Float, min: Some(0.0), max: Some(2.0), step: Some(0.05), options: None, values: None, default: GDefault::Num(1.0), help: "Darkening toward the screen corners.", keywords: Some("corners frame") },
    GraphicsDef { key: "fogDarkness", label: "Unreachable darkness", group: P, ty: GType::Float, min: Some(0.0), max: Some(1.0), step: Some(0.05), options: None, values: None, default: GDefault::Num(0.45), help: "How much zones you cannot reach yet are darkened.", keywords: Some("fog of war unreachable") },
    GraphicsDef { key: "fogDesaturation", label: "Unreachable desaturation", group: P, ty: GType::Float, min: Some(0.0), max: Some(1.0), step: Some(0.05), options: None, values: None, default: GDefault::Num(0.8), help: "How much colour zones you cannot reach yet lose.", keywords: Some("fog of war grey") },
    GraphicsDef { key: "integerZoom", label: "Integer zoom", group: C, ty: GType::Bool, min: None, max: None, step: None, options: None, values: None, default: GDefault::Bool(false), help: "When zoomed in past one screen pixel per source pixel, snap the zoom to whole multiples (2x, 3x, ...) so every source pixel is drawn the same size.", keywords: Some("pixel perfect uneven pixels scale") },
    GraphicsDef { key: "pixelSnap", label: "Camera snapping", group: C, ty: GType::Enum, min: None, max: None, step: None, options: Some(&[GOption { value: "world", label: "World pixel", help: Some("The camera moves in whole source (texture) pixels: art never shifts by part of a pixel") }, GOption { value: "screen", label: "Screen pixel", help: Some("Camera position rounded to whole device pixels: no half-pixel shimmer, motion as smooth as the display allows") }, GOption { value: "none", label: "None", help: Some("Unrounded, sub-pixel camera") }]), values: None, default: GDefault::Str("screen"), help: "How the camera position is rounded while panning.", keywords: Some("shimmer crawl jitter pixel snap") },
    GraphicsDef { key: "labels", label: "Region labels", group: O, ty: GType::Bool, min: None, max: None, step: None, options: None, values: None, default: GDefault::Bool(true), help: "Show region and river names when zoomed out.", keywords: Some("names text") },
    GraphicsDef { key: "labelSize", label: "Label size", group: O, ty: GType::Float, min: Some(0.6), max: Some(2.0), step: Some(0.05), options: None, values: None, default: GDefault::Num(1.0), help: "Size of region labels.", keywords: Some("text font") },
    GraphicsDef { key: "pins", label: "Map pins", group: O, ty: GType::Bool, min: None, max: None, step: None, options: None, values: None, default: GDefault::Bool(true), help: "Show pins for objects when zoomed out.", keywords: Some("markers icons") },
    GraphicsDef { key: "pinSize", label: "Pin size", group: O, ty: GType::Float, min: Some(0.5), max: Some(2.0), step: Some(0.05), options: None, values: None, default: GDefault::Num(1.0), help: "Size of the map pins shown when zoomed out.", keywords: Some("markers icons") },
    GraphicsDef { key: "pinDensity", label: "Pin density", group: O, ty: GType::Float, min: Some(0.0), max: Some(2.0), step: Some(0.05), options: None, values: None, default: GDefault::Num(1.0), help: "How many pins are kept when zoomed out (0 = none).", keywords: Some("markers declutter") },
];

pub fn default_graphics() -> GraphicsSettings {
    let mut g = Record::new();
    for d in GRAPHICS_DEFS {
        g.set(d.key, GVal::of(d.default));
    }
    g
}

/// `partial?.[key]` (`None` for `undefined`)
fn prop<'a>(partial: Option<&'a Value>, k: &str) -> Option<&'a Value> {
    partial.and_then(|p| p.get(k)).filter(|v| !v.is_null())
}

pub fn normalize_graphics(partial: Option<&Value>) -> GraphicsSettings {
    let mut g = default_graphics();
    for d in GRAPHICS_DEFS {
        let v = prop(partial, d.key);
        if d.ty == GType::Bool {
            if let Some(Value::Bool(b)) = v {
                g.set(d.key, GVal::Bool(*b));
            }
        } else if d.ty == GType::Enum {
            if let Some(Value::String(s)) = v {
                if d.options.unwrap().iter().any(|o| o.value == s) {
                    g.set(d.key, GVal::Str(s.clone()));
                }
            }
        } else if let Some(v) = v.and_then(Value::as_f64).filter(|x| x.is_finite()) {
            let c = d.min.unwrap().max(d.max.unwrap().min(v));
            let x = match d.values {
                Some(vs) => vs.iter().copied().reduce(|a, b| if (b - c).abs() < (a - c).abs() { b } else { a }).unwrap(),
                None if d.ty == GType::Int => (c + 0.5).floor(),
                None => c,
            };
            g.set(d.key, GVal::Num(x));
        }
    }
    g
}

/// a settings record as the plain object the TS passes around
pub fn graphics_json(g: &GraphicsSettings) -> Value {
    Value::Object(g.entries().into_iter().map(|(k, v)| (k.clone(), v.to_json())).collect::<Map<String, Value>>())
}

/// `toneMap`
#[derive(Canon, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[canon(rename_all = "lowercase")]
pub enum ToneMap {
    #[default]
    Filmic,
    Reinhard,
    Punchy,
    None,
}

/// `shadows`: how standing things cast shadows
#[derive(Canon, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[canon(rename_all = "lowercase")]
pub enum Shadows {
    #[default]
    Baked,
    Flat,
    Off,
}

/// `pixelSnap`: how the camera position is rounded
#[derive(Canon, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[canon(rename_all = "lowercase")]
pub enum PixelSnap {
    World,
    #[default]
    Screen,
    None,
}

/// `outlineCreatures`, `outlineObjects`, `outlineProps`
#[derive(Canon, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[canon(rename_all = "lowercase")]
pub enum Outline {
    #[default]
    Off,
    Subtle,
    Strong,
}

/// `lightShadows`: which point lights cast shadows
#[derive(Canon, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[canon(rename_all = "lowercase")]
pub enum LightShadows {
    Off,
    #[canon(rename = "4")]
    Nearest4,
    #[default]
    #[canon(rename = "8")]
    Nearest8,
    All,
}

/// an enum setting's value as its type (normalized: it is one of the options)
fn option<T: Canon>(v: &GVal) -> T {
    T::from_cv(&Value::String(v.str().to_owned())).expect("one of the setting's options")
}

macro_rules! gfx_ty {
    (num) => { f64 };
    (bool) => { bool };
    ($t:ident) => { $t };
}
macro_rules! gfx_get {
    (num, $v:expr) => { $v.num() };
    (bool, $v:expr) => { $v.bool() };
    ($t:ident, $v:expr) => { option::<$t>($v) };
}
macro_rules! gfx_struct {
    ($($field:ident: $ty:ident = $key:literal),* $(,)?) => {
        /// typed view used by the renderers
        #[derive(Canon, Clone, Debug, PartialEq)]
        pub struct Gfx {
            $(pub $field: gfx_ty!($ty),)*
        }

        pub fn gfx(g: &GraphicsSettings) -> Gfx {
            let n = normalize_graphics(Some(&graphics_json(g)));
            Gfx { $($field: gfx_get!($ty, n.get($key).unwrap()),)* }
        }
    };
}

gfx_struct! {
    exposure: num = "exposure", tone_map: ToneMap = "toneMap", ambient: num = "ambient", sun_strength: num = "sunStrength",
    point_lights: num = "pointLights", max_lights: num = "maxLights",
    bloom: num = "bloom", bloom_threshold: num = "bloomThreshold", bloom_radius: num = "bloomRadius",
    shadows: Shadows = "shadows", shadow_strength: num = "shadowStrength", shadow_softness: num = "shadowSoftness",
    terrain_shadows: bool = "terrainShadows", contact_shadows: num = "contactShadows",
    depth_overworld: num = "depthOverworld", depth_underworld: num = "depthUnderworld", depth_sky: num = "depthSky", depth_interior: num = "depthInterior",
    detail_distance: num = "detailDistance", detail_fade: num = "detailFade", dither: bool = "dither", mipmaps: bool = "mipmaps",
    terrain_blend: num = "terrainBlend", sprite_resolution: num = "spriteResolution", render_scale: num = "renderScale", max_pixels: num = "maxPixels",
    particles: num = "particles", water: num = "water", water_foam: num = "waterFoam", animation: bool = "animation",
    face_room: num = "faceRoom", face_south: num = "faceSouth", face_side: num = "faceSide", face_north: num = "faceNorth", wall_lip: num = "wallLip",
    water_glint: num = "waterGlint", water_glint_density: num = "waterGlintDensity", water_glint_size: num = "waterGlintSize",
    water_glint_crest: num = "waterGlintCrest", water_glint_low_sun: num = "waterGlintLowSun", water_glint_lights: num = "waterGlintLights",
    saturation: num = "saturation", contrast: num = "contrast", vignette: num = "vignette", fog_darkness: num = "fogDarkness", fog_desaturation: num = "fogDesaturation",
    pixel_snap: PixelSnap = "pixelSnap", integer_zoom: bool = "integerZoom",
    animation_fps: num = "animationFps", outline_creatures: Outline = "outlineCreatures", outline_objects: Outline = "outlineObjects", outline_props: Outline = "outlineProps",
    pins: bool = "pins", light_shadows: LightShadows = "lightShadows", light_shadows_zoom: num = "lightShadowsZoom", light_shadows_softness: num = "lightShadowsSoftness",
    labels: bool = "labels", label_size: num = "labelSize", pin_size: num = "pinSize", pin_density: num = "pinDensity",
}
