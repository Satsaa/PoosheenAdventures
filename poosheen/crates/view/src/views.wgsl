// What the light works with, shown as it is, for whoever looks for a fault: goes with light.wgsl, whose names it uses.
// Each view is an entry in views.rs, which has the words for it, and the case here that has its number. What only is
// there after the light is in look.wgsl.

// What light.wgsl knows of a pixel when it is done.
struct Told {
    kind: i32,
    z: i32,
    n: vec3<f32>,
    shine: f32,
    polish: f32,
    glow: f32,
    // How much of a shadow of the sun or moon lies here.
    dark: f32,
    light: vec3<f32>,
    // Steps along the ramp.
    moved: f32,
    rim: vec3<f32>,
    lamps: vec3<f32>,
    haze: vec3<f32>,
    free: f32,
    sea: Depth,
    snow: Fallen,
    damp: f32,
    pool: bool,
    brim: bool,
    spell: vec3<f32>,
};

// Six colors easily told apart.
fn sixth(i: i32) -> vec3<f32> {
    var c = array<vec3<f32>, 6>(
        vec3<f32>(0.95, 0.30, 0.25), vec3<f32>(0.95, 0.65, 0.20), vec3<f32>(0.85, 0.90, 0.30),
        vec3<f32>(0.30, 0.80, 0.40), vec3<f32>(0.25, 0.60, 0.95), vec3<f32>(0.70, 0.45, 0.95),
    );
    return c[((i % 6) + 6) % 6];
}

// A height: a color for each tile of it, brighter toward the next.
fn tiers(z: i32) -> vec3<f32> {
    let at = f32(z) / max(l.soil.w, 1.0);
    return sixth(i32(floor(at))) * (0.35 + 0.65 * fract(at));
}

// From nothing to very much: black, blue, green, yellow, red.
fn heat(v: f32) -> vec3<f32> {
    let x = clamp(v, 0.0, 1.0) * 4.0;
    if x < 1.0 {
        return vec3<f32>(0.0, 0.1, 0.9) * x;
    }
    if x < 2.0 {
        return mix(vec3<f32>(0.0, 0.1, 0.9), vec3<f32>(0.1, 0.8, 0.2), x - 1.0);
    }
    if x < 3.0 {
        return mix(vec3<f32>(0.1, 0.8, 0.2), vec3<f32>(1.0, 0.9, 0.1), x - 2.0);
    }
    return mix(vec3<f32>(1.0, 0.9, 0.1), vec3<f32>(1.0, 0.1, 0.1), x - 3.0);
}

fn sort_color(k: i32) -> vec3<f32> {
    if (k & 32) != 0 {
        let alive = (k & 31) >= 1 && (k & 31) <= 16;
        return select(vec3<f32>(0.60, 0.40, 0.90), vec3<f32>(1.0, 0.45, 0.70), alive);
    }
    let s = k & 31;
    if s >= 1 && s <= 8 {
        // Each of the eight ways it can look has a gray of its own.
        return vec3<f32>(0.30 + 0.05 * f32(s));
    }
    if s == WATER || s == MIRE {
        return select(vec3<f32>(0.20, 0.45, 0.95), vec3<f32>(0.15, 0.50, 0.50), s == MIRE);
    }
    if s == MELT {
        return vec3<f32>(1.0, 0.50, 0.10);
    }
    if s == SPAN || s == BUILT {
        return select(vec3<f32>(0.95, 0.85, 0.30), vec3<f32>(0.75, 0.60, 0.20), s == SPAN);
    }
    if s == OUTSIDE {
        return vec3<f32>(0.12);
    }
    if s >= EDGE {
        // The edge of a cliff, then ground by how wet it gets.
        return vec3<f32>(0.10, 0.85 - 0.15 * f32(s - EDGE), 0.25);
    }
    return vec3<f32>(0.50, 0.33, 0.22);
}

fn shadows_of_things(p: vec2<i32>) -> vec3<f32> {
    var c = vec3<f32>(0.0);
    let many = i32(l.sea.y) * 4;
    for (var i = 0; i < many; i++) {
        // The first is the sun's, if it throws any, and all others are lamps'.
        c = max(c, sixth(i) * min(in_mask(p, i) * 4.0, 1.0));
    }
    return c;
}

fn depth_color(d: Depth) -> vec3<f32> {
    if d.far < 6.0 && fract(d.far) < 0.12 {
        return vec3<f32>(0.85, 0.95, 1.0);
    }
    return mix(vec3<f32>(0.30, 0.85, 0.90), vec3<f32>(0.05, 0.05, 0.45), clamp(d.steps / 3.0, 0.0, 1.0));
}

fn image_color(p: vec2<i32>) -> vec3<f32> {
    let seen = image_in(p);
    if seen.up > 0.0 {
        return in_ramp(seen.step, seen.ramp);
    }
    if seen.foam > 0 {
        return vec3<f32>(0.5 * f32(seen.foam));
    }
    return vec3<f32>(0.05, 0.10, 0.35);
}

fn view_of(p: vec2<i32>, t: Told) -> vec3<f32> {
    let none = vec3<f32>(0.0);
    let which = i32(l.spell.y);
    // These are there also where nothing is.
    switch which {
        case 16: {
            if l.on.x == 0 {
                return none;
            }
            return heat(f32(textureLoad(heads, p / 32, 0).x & 255u) / 16.0);
        }
        case 17: {
            return min(t.haze, vec3<f32>(1.0));
        }
        case 24: {
            let land = i32(square(p).w);
            // Nothing at all is in it, or things alone.
            if land == 0 {
                return none;
            }
            return tiers(land - 8192);
        }
        default: {}
    }
    if t.kind == 0 {
        return none;
    }
    let a = textureLoad(paint, p, 0);
    let ramp = i32(a.x * 255.0 + 0.5) + i32(a.y * 255.0 + 0.5) * 256;
    let line = (t.kind & 64) == 0;
    let what = sort_of(t.kind);
    switch which {
        case 1: {
            if line {
                return textureLoad(palette, vec2<i32>(7, ramp), 0).xyz;
            }
            return in_ramp(a.z * 6.0, ramp);
        }
        case 2: {
            return select(vec3<f32>(a.z), vec3<f32>(0.8, 0.1, 0.1), line);
        }
        case 3: {
            return t.n * 0.5 + 0.5;
        }
        case 4: {
            return tiers(t.z);
        }
        case 6: {
            return sort_color(t.kind);
        }
        case 7: {
            return vec3<f32>(1.0, 0.85, 0.5) * min(far_behind(p, t.kind) / max(l.soil.w, 1.0), 1.0);
        }
        case 8: {
            return vec3<f32>(t.shine, t.polish, 0.0);
        }
        case 9: {
            return vec3<f32>(t.glow);
        }
        case 10: {
            return vec3<f32>(1.0 - t.dark);
        }
        case 11: {
            return shadows_of_things(p);
        }
        case 12: {
            return clamp(t.light, none, vec3<f32>(1.0));
        }
        case 13: {
            return select(vec3<f32>(1.0, 0.85, 0.2), vec3<f32>(0.2, 0.4, 1.0), t.moved < 0.0) * min(abs(t.moved) / 3.0, 1.0);
        }
        case 14: {
            return min(t.rim, vec3<f32>(1.0));
        }
        case 15: {
            return t.lamps;
        }
        case 18: {
            return vec3<f32>(t.free);
        }
        case 19: {
            if (is_water(what) || what == MELT) && t.shine + t.glow > 0.0 {
                return depth_color(t.sea);
            }
            return none;
        }
        case 20: {
            if is_water(what) {
                return image_color(p);
            }
            return none;
        }
        case 21: {
            return select(vec3<f32>(1.0), vec3<f32>(0.3, 0.8, 1.0), t.snow.ice) * clamp(t.snow.cover, 0.0, 1.0);
        }
        case 22: {
            if t.pool {
                return select(vec3<f32>(0.2, 0.4, 1.0), vec3<f32>(1.0), t.brim);
            }
            return vec3<f32>(0.0, t.damp, 0.0);
        }
        case 23: {
            return min(t.spell, vec3<f32>(1.0));
        }
        default: {
            // Nobody has drawn this one.
            return vec3<f32>(1.0, 0.0, 1.0);
        }
    }
}
