// ---- what shows where nothing is drawn (the map's background), by `content::map_edge` of the kind
// of map (uBeyond): 1 the surroundings (the sea and land past an outdoor map's edge, in main), 2 open
// sky, 3 the mass at the map's edge continuing past it into the dark. (Spliced into LIGHT_FS.)
uniform float uBeyond;

const float BAYER4[16] = float[16](0., 8., 2., 10., 12., 4., 14., 6., 3., 11., 1., 9., 15., 7., 13., 5.);
float bayer(vec2 p) { ivec2 q = ivec2(mod(floor(p), 4.0)); return (BAYER4[q.y * 4 + q.x] + 0.5) / 16.0; }

// smooth value noise
float vnoise(vec2 p) {
  vec2 i = floor(p), f = fract(p);
  vec2 u = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x), u.y);
}

// the light on flat ground facing up: ambient and the key
vec3 flatLight() { return mix(uAmbBot, uAmbTop, 1.0) * uAmbK + uKeyCol * uSunK * toon(max(uKeyDir.z, 0.0)); }

// How much cloud a bank far below has at q (layer px): over BANK is cloud.
const float BANK = 0.66;
float bank(vec2 q) { return vnoise(q / 92.0) * 0.62 + vnoise(q / 31.0) * 0.38; }

// Open sky: the sky's gradient lit as the air is, and banks of cloud drifting far below at two
// depths that move slower than the ground, in ground px. Each is drawn as flat tones with a lit top
// and a dusky underside, and the farther the bank the more of the sky's blue haze lies over it, so
// they read as far below the cloud land rather than as more of it.
vec3 skyBelow(vec3 bg, vec2 dp) {
  vec3 air = flatLight();
  vec3 sky = bg * (0.45 + 1.1 * air);
  for (int layer = 0; layer < 2; layer++) {
    float depth = layer == 0 ? 0.32 : 0.55;            // how fast it moves with the ground
    float haze = layer == 0 ? 0.74 : 0.58;             // how much sky lies over it
    vec2 q = floor(dp * depth) + vec2(uTime * uMotion * (layer == 0 ? 1.5 : 3.0), float(layer) * 517.0);
    float c = bank(q);
    if (c <= BANK) continue;
    float tone = c > BANK + 0.06 ? 0.92 : 0.8;
    if (bank(q - vec2(0.0, 3.0)) <= BANK) tone = 1.05;        // lit top
    else if (bank(q + vec2(0.0, 4.0)) <= BANK) tone = 0.62;   // underside
    vec3 col = vec3(0.78, 0.84, 0.96) * tone * (0.35 + 0.85 * air);
    sky = mix(sky, mix(col, sky, haze), 0.75);
  }
  return sky;
}

// Where the mass at the map's edge, continued past it, comes from: the ground of the tiles along the
// edge folded outward a tile at a time (so it runs on as it was). Gives the point folded back into
// the map (ground px) and how far out sp is (tiles), or false where nothing is drawn there: inside
// the map, past six tiles, or dithered away (from one tile out, so the first tile out is all mass).
bool massSource(vec2 sp, out vec2 src, out float d) {
  vec2 msz = vec2(textureSize(uMask, 0));
  vec2 wq = vec2(sp.x, sp.y - uTop) / 16.0;
  vec2 c = clamp(wq, vec2(0.0), msz);
  vec2 off = wq - c;
  d = length(off);
  if (d <= 0.0 || d >= 6.0 || bayer(sp) < smoothstep(1.0, 6.0, d)) return false;
  vec2 t = mod(abs(off), 2.0);
  vec2 back = clamp(c - sign(off) * mix(t, 2.0 - t, step(1.0, t)), vec2(0.002), msz - 0.002);
  src = vec2(back.x * 16.0, back.y * 16.0 + uTop);
  return true;
}
// How much of its own light the folded mass keeps d tiles out: all of it over the first tile, so it
// meets the edge with the wall's own texture and brightness, then less and less.
float massFade(float d) { return 1.0 - 0.55 * smoothstep(1.0, 6.0, d); }

// The folded mass where the point it folds back to is not on screen: read from the overview and
// lit as flat ground (on screen, the light pass lights the point itself, see main).
vec3 massBeyond(vec3 bg, vec2 sp) {
  vec2 msz = vec2(textureSize(uMask, 0));
  vec2 wq = vec2(sp.x, sp.y - uTop) / 16.0;
  vec2 c = clamp(wq, vec2(0.0), msz);
  vec2 off = wq - c;
  float d = length(off);
  if (d <= 0.0 || d >= 6.0) return bg;
  if (bayer(sp) < smoothstep(1.0, 6.0, d)) return bg;
  // fold: a point d tiles past an edge reads the point d tiles back in, mirrored every tile
  vec2 t = mod(abs(off), 2.0);
  vec2 back = mix(t, 2.0 - t, step(1.0, t));
  vec2 src = c - sign(off) * back;
  src = clamp(src, vec2(0.002), msz - 0.002);
  vec2 sdp = vec2(src.x * 16.0, src.y * 16.0 + uTop);
  vec2 fc = sdp * uK + uOff;
  vec3 alb;
  if (fc.x >= 0.0 && fc.y >= 0.0 && fc.x < uIS.x && fc.y < uIS.y && texelFetch(gA, ivec2(fc), 0).a >= 0.5) {
    alb = texelFetch(gA, ivec2(fc), 0).rgb;
  } else {
    alb = textureLod(uOvA, (vec2(src.x, src.y + uOvTop) * uOvP) / uOvSize, 0.0).rgb;
  }
  return alb * massFade(d) * max(flatLight(), vec3(0.32));
}
