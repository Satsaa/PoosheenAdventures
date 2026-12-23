// Belongs to light.wgsl, which it is read together with: what the sky does to the land beside the light of the hour.

// Bands of light over the land, seen where they fall: how much of it a spot of the ground gets, and in which color. They wind from
// west to east, each with a sharp edge to the south and fading to the north, and fine rays stand in them.
fn veil(ground: vec2<f32>, off: f32) -> vec4<f32> {
    let t = l.air.w;
    let tiles = ground / l.soil.w;
    let q = vec2<f32>(tiles.x, tiles.y + t * l.veil.z) / l.veil.y;
    // Great folds, and small ones that run along them.
    let folds = (billow(vec2<f32>(q.x * 0.55 + t * 0.021, q.y * 0.30 + 3.0)) - 0.5) * 2.3
        + (billow(vec2<f32>(q.x * 1.9 - t * 0.06, q.y * 0.5 + 17.0)) - 0.5) * 0.55;
    let way = q.y + folds;
    let band = floor(way);
    // 0 at the sharp edge, 1 where the next one begins.
    let up = 1.0 - (way - band);
    // Rays a few pixels wide that flare up and die down by themselves.
    let ray = billow(vec2<f32>(tiles.x * 2.6 + folds * 3.0, band * 7.0 + t * 0.55))
        * 0.6 + billow(vec2<f32>(tiles.x * 0.8, band * 13.0 - t * 0.35)) * 0.4;
    // And each band is brighter here and gone there.
    let there = smoothstep(0.26, 0.62, billow(vec2<f32>(q.x * 0.7 - t * 0.045, band * 5.0 + t * 0.03)));
    let edge = smoothstep(0.0, 0.05, up);
    let much = edge * pow(1.0 - up, 1.5) * (0.35 + 1.1 * ray) * there;
    // In steps like all light, but finer ones, as it is so soft.
    let steps = 7.0;
    let light = max(floor(much * steps + 0.5 + off * 0.8), 0.0) / steps;
    let high = clamp(up * 2.4 + (ray - 0.5) * 0.5, 0.0, 2.0);
    let color = mix(
        mix(l.veil_colors[0].xyz, l.veil_colors[1].xyz, clamp(high, 0.0, 1.0)),
        l.veil_colors[2].xyz,
        clamp(high - 1.0, 0.0, 1.0),
    );
    return vec4<f32>(color, light * l.veil.x);
}
