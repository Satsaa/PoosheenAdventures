// Before the light: how much of the sun is kept from each pixel by what throws shadows, and how much of the sky by
// what stands close to it. Both ask many pixels around, so each is reckoned in a program of its own, which is small:
// cards run it for many more pixels at once than they do the light. Goes with light.wgsl, whose names it uses and which
// decides what becomes of it; here only what cannot count is left out.

// Around what is looked at only what shines counts, not how it looks itself.
fn is_seen(p: vec2<i32>) -> bool {
    return VIEWS || (all(p >= l.eye.xy) && all(p < l.eye.xy + l.eye.zw));
}

// Snow and puddles lie otherwise than what is under them.
fn is_bare() -> bool {
    return l.hue.w <= 0.0 || (l.soil.x <= 0.0 && l.soil.y <= 0.0);
}

// Goes to red.
@fragment
fn fs_sun(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(floor(pos.xy));
    let near = nearby(p);
    if l.on.y == 0 || l.sun.w <= 0.02 || (near.z & SUN_ANY) == 0u {
        return vec4<f32>(0.0);
    }
    let k = kind(p);
    let what = sort_of(k);
    if k == 0 || (what == OUTSIDE && l.hue.w <= 0.0) {
        return vec4<f32>(0.0);
    }
    let thing = (k & 32) != 0;
    let rock = what >= 1 && what <= 8;
    let bare = is_bare();
    let b = textureLoad(normals, p, 0);
    let leans = normalize(b.xyz * 255.0 - 128.0);
    // What looks away from the sun has no light to lose. Rock may look a little further round, see `round_corner`.
    let counts = is_seen(p) || !bare || (thing && b.w > 0.65) || textureLoad(rest, p, 0).w > 0.0;
    if !counts || (dot(leans, l.toward.xyz) <= select(0.0, 0.05, rock) && (bare || rock)) {
        return vec4<f32>(0.0);
    }
    let z = height(p);
    var much = 0.0;
    if (near.z & SUN_THINGS) != 0u {
        much = thrown_shade(p, z, thing, 0, near);
    }
    // Under a whole shadow of a thing that of land adds nothing.
    if much < 1.0 {
        much = max(much, fallen_shade(p, z, thing, rock || (what == EDGE && leans.z < 0.9), near));
    }
    return vec4<f32>(in_steps(p, much), 0.0, 0.0, 1.0);
}

// Goes to green.
@fragment
fn fs_sky(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(floor(pos.xy));
    let near = nearby(p);
    if near.w == 0u || l.k.fine_contact <= 0.0 || !is_seen(p) {
        return vec4<f32>(0.0);
    }
    let k = kind(p);
    let what = sort_of(k);
    let rock = what >= 1 && what <= 8;
    let z = height(p);
    let lowest = f32(i32(near.y) - 8192 - z) <= 3.0 * l.soil.w / 32.0;
    if k == 0 || (k & 32) != 0 || rock || what == MELT || (what == OUTSIDE && l.hue.w <= 0.0) || lowest {
        return vec4<f32>(0.0);
    }
    if is_bare() && normalize(textureLoad(normals, p, 0).xyz * 255.0 - 128.0).z <= 0.9 {
        return vec4<f32>(0.0);
    }
    return vec4<f32>(0.0, contact(p, z, near.w), 0.0, 1.0);
}
