//! The shaders of the TS renderer, from the shared files `parity/ts/shaders.ts` writes (one source
//! for both engines), and its numeric constants (checked against consts.txt below).

/// (Rust only: the baked terrain tiles, which the TS renderer never had)
pub const ART_FS: &str = include_str!("../shaders/ART_FS.glsl");
/// what shows where nothing is drawn: spliced into LIGHT_FS at its `// #include BEYOND` line
pub const BEYOND: &str = include_str!("../shaders/BEYOND.glsl");
pub const BLIT_FS: &str = include_str!("../shaders/BLIT_FS.glsl");
pub const BLUR_FS: &str = include_str!("../shaders/BLUR_FS.glsl");
pub const BRIGHT_FS: &str = include_str!("../shaders/BRIGHT_FS.glsl");
pub const CASTBLIT_FS: &str = include_str!("../shaders/CASTBLIT_FS.glsl");
pub const CASTER_FS: &str = include_str!("../shaders/CASTER_FS.glsl");
pub const COMPOSITE_FS: &str = include_str!("../shaders/COMPOSITE_FS.glsl");
pub const FULL_VS: &str = include_str!("../shaders/FULL_VS.glsl");
pub const LIGHT_FS: &str = include_str!("../shaders/LIGHT_FS.glsl");
pub const POINT_FS: &str = include_str!("../shaders/POINT_FS.glsl");
pub const POINT_VS: &str = include_str!("../shaders/POINT_VS.glsl");
pub const QUAD_VS: &str = include_str!("../shaders/QUAD_VS.glsl");
pub const SPRITE_FS: &str = include_str!("../shaders/SPRITE_FS.glsl");
pub const SPRITE_VS: &str = include_str!("../shaders/SPRITE_VS.glsl");
pub const SUNSHADOW_FS: &str = include_str!("../shaders/SUNSHADOW_FS.glsl");

/// A shader's source: the built-in one, unless the page was handed an edited copy of that file in
/// `globalThis.__poosheenShaders[file]` (the dev page, `node build.mjs --rust --dev`, loads every
/// `shaders/*.glsl` from disk that way), so a shader change is tried with a page reload, no build.
pub fn source(file: &str, built_in: &'static str) -> std::borrow::Cow<'static, str> {
    #[cfg(target_arch = "wasm32")]
    {
        let over = js_sys::Reflect::get(&js_sys::global(), &"__poosheenShaders".into())
            .ok()
            .filter(|o| o.is_object())
            .and_then(|o| js_sys::Reflect::get(&o, &file.into()).ok())
            .and_then(|v| v.as_string());
        if let Some(text) = over {
            return std::borrow::Cow::Owned(text);
        }
    }
    let _ = file;
    std::borrow::Cow::Borrowed(built_in)
}

/// The lighting pass's source: LIGHT_FS with BEYOND spliced in (each from `source`).
pub fn light_fs() -> String {
    source("LIGHT_FS", LIGHT_FS).replacen("// #include BEYOND", &source("BEYOND", BEYOND), 1)
}

/// lights the lighting pass takes
pub const MAX_LIGHTS: usize = 32;
/// caster height units per level
pub const CU: f64 = 20.0;

#[cfg(test)]
mod tests {
    #[test]
    fn consts_match_the_ts() {
        let text = include_str!("../shaders/consts.txt");
        assert_eq!(text, format!("CU {}\nMAX_LIGHTS {}\n", super::CU, super::MAX_LIGHTS));
    }
}
