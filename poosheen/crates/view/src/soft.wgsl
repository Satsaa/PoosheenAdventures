// Before the light: how much of the sun is kept from each pixel by what throws shadows, and how much of the sky by
// what stands close to it. Both ask many pixels around, so they are reckoned in a program of their own, which is small:
// cards run it for many more pixels at once than they do the light. Goes with light.wgsl, whose names it uses and which
// decides what becomes of it; here only what cannot count is left out.

@fragment
fn fs_soft(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(floor(pos.xy));
    let near = nearby(p);
    let falls = l.on.y != 0 && l.sun.w > 0.02 && (near.z & SUN_ANY) != 0u;
    // Around what is looked at only what shines counts, not how it looks itself.
    let seen = VIEWS || (all(p >= l.eye.xy) && all(p < l.eye.xy + l.eye.zw));
    if !falls && (near.w == 0u || !seen) {
        return vec4<f32>(0.0);
    }
    let k = kind(p);
    let what = sort_of(k);
    if k == 0 || (what == OUTSIDE && l.hue.w <= 0.0) {
        return vec4<f32>(0.0);
    }
    let thing = (k & 32) != 0;
    let rock = what >= 1 && what <= 8;
    let z = height(p);
    let b = textureLoad(normals, p, 0);
    let leans = normalize(b.xyz * 255.0 - 128.0);
    // Snow and puddles lie otherwise than what is under them.
    let bare = l.hue.w <= 0.0 || (l.soil.x <= 0.0 && l.soil.y <= 0.0);
    var out = vec2<f32>(0.0);
    // What looks away from the sun has no light to lose. Rock may look a little further round, see `round_corner`.
    let counts = seen || !bare || (thing && b.w > 0.65) || textureLoad(rest, p, 0).w > 0.0;
    if falls && counts && (dot(leans, l.toward.xyz) > select(0.0, 0.05, rock) || (!bare && !rock)) {
        let land = fallen_shade(p, z, thing, rock || (what == EDGE && leans.z < 0.9), near);
        var things = 0.0;
        if (near.z & SUN_THINGS) != 0u {
            things = thrown_shade(p, z, thing, 0, near);
        }
        out.x = in_steps(p, max(land, things));
    }
    let lowest = near.w == 0u || f32(i32(near.y) - 8192 - z) <= 3.0 * l.soil.w / 32.0;
    if seen && !lowest && !thing && !rock && what != MELT && l.k.fine_contact > 0.0 && (!bare || leans.z > 0.9) {
        out.y = contact(p, z, near.w);
    }
    return vec4<f32>(out, 0.0, 1.0);
}
