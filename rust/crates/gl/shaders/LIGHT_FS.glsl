#version 300 es
precision highp float;
precision highp int;

uniform sampler2D gA, gN, gE, gT, uMask, uGhost;
uniform vec2 uOff;
uniform float uK;
uniform float uTop;
uniform vec2 uIS;
uniform vec3 uKeyDir, uKeyCol, uAmbTop, uAmbBot, uBg0, uBg1, uFogTint, uGhostTint;
uniform vec4 uLP[32];
uniform vec4 uLC[32];
uniform int uNL;
uniform float uTime, uFresh, uMotion, uHdr, uRock, uShadowLen;
uniform sampler2D uCast;
uniform sampler2D uSh0, uSh1, uSh2;   // sun shadow maps: the sun, and a little to either side of it (soft edges)
uniform vec2 uCastO;      // caster map origin (world tiles)
uniform float uCastR;     // caster px per tile
uniform vec2 uCastSize;
uniform vec3 uSeaAvg;     // average colour of the deep-water tile texture
uniform vec3 uSun;        // direction toward the sun (x east, y south, z up), normalized
uniform float uDepth;      // the layer's depth: how many tiles of height a tile of ground lift counts as, for sun shadows
uniform float uShadowMode, uShadowStr, uShadowSoft, uTerrainSh, uContact, uAmbK, uSunK, uPointK, uSea;
uniform float uFogDark, uFogDesat, uWaterK, uFoamK, uGlintK, uGlintPL;
uniform float uTexS;   // texels per px of the tile grid (texture resolution / 16): lighting, shadows and water keep to that grid
uniform vec4 uGlintP; // water speculars: density, cells per tile, crest focus, low-sun boost
uniform sampler2D uOvA;
uniform float uOvP, uOvTop;
uniform vec2 uOvSize;
uniform int uLSN;          // how many of the first (strongest) lights cast shadows
uniform float uCastOn;     // 1: the caster map was drawn this frame
uniform float uLSK, uLSSoft;
uniform vec4 uGhost0;   // on, ghost top (dim px), ghost overview px per dim px
uniform vec2 uGhostSize;
uniform sampler2D uLift;   // per tile: R its ground's lift (px / 255), G its kind
out vec4 o;
// the lift texture by tile: R the ground's lift (px / 255), G its kind (the shape's KIND bits)
float liftAt(ivec2 t, ivec2 sz) { return texelFetch(uLift, clamp(t, ivec2(0), sz - 1), 0).r; }
int kindAt(ivec2 t, ivec2 sz) { return int(texelFetch(uLift, clamp(t, ivec2(0), sz - 1), 0).g * 255.0 + 0.5); }
bool cutAt(ivec2 t, ivec2 sz) { return (kindAt(t, sz) & 32) != 0; }
bool voidAt(ivec2 t, ivec2 sz) { return t.x < 0 || t.y < 0 || t.x >= sz.x || t.y >= sz.y || (kindAt(t, sz) & 3) == 1; }
float dh(vec4 n) { return n.a * 255.0 / 40.0 - 1.0; }
// what is over world point q: (terrain height, top of what stands there, its underside), in tiles
vec3 castAt(vec2 q) {
  vec2 uv = (q - uCastO) * uCastR;
  if (uv.x < 0.0 || uv.y < 0.0 || uv.x >= uCastSize.x || uv.y >= uCastSize.y) return vec3(-9.0, -9.0, 9.0);
  vec4 c = texelFetch(uCast, ivec2(uv), 0);
  // the ground's height is read smoothly between the map's texels: read texel by texel, a ray that
  // skims a slope is over it on one texel and under it on the next, and the shadow comes out hatched
  float g = texture(uCast, uv / vec2(textureSize(uCast, 0))).g;
  return vec3(g, c.r, 1.0 - c.b) * 255.0 / 20.0;
}
// The caster map at world point q as it is, texel by texel: the terrain's boxes with their sides on
// the texels' edges (a tile's edge is one), for rays that run along a wall face close in front of it.
vec3 castBox(vec2 q) {
  vec2 uv = (q - uCastO) * uCastR;
  if (uv.x < 0.0 || uv.y < 0.0 || uv.x >= uCastSize.x || uv.y >= uCastSize.y) return vec3(-9.0, -9.0, 9.0);
  vec4 c = texelFetch(uCast, ivec2(uv), 0);
  return vec3(c.g, c.r, 1.0 - c.b) * 255.0 / 20.0;
}
// Is P in the sun's shadow? m is a shadow map for one sun direction (SUNSHADOW_FS): for every point of
// the caster map, the highest ground and the span of what stands there as seen along the ray toward
// the sun, each lowered by how far the ray has climbed when it gets there.
float sunOcc(sampler2D m, vec3 P) {
  vec2 uv = (P.xy - uCastO) * uCastR;
  if (uv.x < 0.0 || uv.y < 0.0 || uv.x >= uCastSize.x || uv.y >= uCastSize.y) return 0.0;
  vec4 c = texelFetch(m, ivec2(uv), 0);
  // the ground read smoothly between texels, as castAt does
  float g = texture(m, uv / vec2(textureSize(m, 0))).g * 255.0 / 20.0;
  float top = c.r * 255.0 / 20.0, bot = (1.0 - c.b) * 255.0 / 20.0;
  return (g * uTerrainSh > P.z + 0.03 || (top > P.z + 0.03 && bot <= P.z + 0.03)) ? 1.0 : 0.0;
}
float hash(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
// ---- water: broad slow swells (world space, a few tiles long), rare drifting foam streaks
float swell(vec2 w, float t) {
  return sin(w.x * 0.55 + w.y * 0.32 - t * 0.45) * 0.6 + sin(w.x * 0.21 - w.y * 0.62 + t * 0.31) * 0.4;
}
vec2 swellGrad(vec2 w, float t) {
  return vec2(cos(w.x * 0.55 + w.y * 0.32 - t * 0.45) * 0.33 + cos(w.x * 0.21 - w.y * 0.62 + t * 0.31) * 0.084,
              cos(w.x * 0.55 + w.y * 0.32 - t * 0.45) * 0.19 - cos(w.x * 0.21 - w.y * 0.62 + t * 0.31) * 0.25);
}
// a few short 1 px foam streaks per screen that drift and fade in and out (never a per-pixel hash)
float foamStreak(vec2 w, float t) {
  vec2 cs = vec2(3.0, 1.5);
  vec2 g = (w + vec2(t * 0.12, 0.0)) / cs;
  vec2 id = floor(g), f = fract(g);
  float h = hash(id);
  if (h > 0.3) return 0.0;
  float life = sin(t * 0.45 + h * 40.0);
  if (life < 0.35) return 0.0;
  float y0 = 0.25 + hash(id + 3.1) * 0.5, x0 = 0.1 + hash(id + 7.7) * 0.4, len = 0.18 + hash(id + 1.3) * 0.25;
  float row = abs(floor(f.y * cs.y * 16.0) - floor(y0 * cs.y * 16.0));
  return step(row, 0.5) * step(x0, f.x) * step(f.x, x0 + len) * (life - 0.35) / 0.65;
}
// ---- rivers and still water: drawn here, in the world's own terms, so the pattern runs on from
// tile to tile and turns with the water (the baked tiles hold only the water's colour).
// The way the water of tile tl runs (xy; none for still water) and whether it is water at all (z).
vec3 flowOf(ivec2 tl) {
  ivec2 sz = textureSize(uMask, 0);
  if (tl.x < 0 || tl.y < 0 || tl.x >= sz.x || tl.y >= sz.y) return vec3(0.0);
  vec4 m = texelFetch(uMask, tl, 0);
  int c = int(m.b * 255.0 + 0.5);
  if (int(m.a * 255.0 + 0.5) == 0) return vec3(0.0);
  if (c < 1 || c > 8) return vec3(0.0, 0.0, 1.0);
  // (render's water.rs: 1 n, 2 e, 3 s, 4 w, 5 ne, 6 se, 7 sw, 8 nw)
  vec2 f = c == 1 ? vec2(0.0, -1.0) : c == 2 ? vec2(1.0, 0.0) : c == 3 ? vec2(0.0, 1.0) : c == 4 ? vec2(-1.0, 0.0)
         : c == 5 ? vec2(1.0, -1.0) : c == 6 ? vec2(1.0, 1.0) : c == 7 ? vec2(-1.0, 1.0) : vec2(-1.0, -1.0);
  return vec3(normalize(f), 1.0);
}
// The current at world point w: the tiles' own, blended between the four tile centres around w
// (the water ones), so it turns through a bend and slows into a pond instead of switching at a
// tile's edge.
vec2 flowAt(vec2 w) {
  vec2 g = w - 0.5, f = fract(g);
  ivec2 b = ivec2(floor(g));
  vec3 a = flowOf(b) * (1.0 - f.x) * (1.0 - f.y) + flowOf(b + ivec2(1, 0)) * f.x * (1.0 - f.y)
         + flowOf(b + ivec2(0, 1)) * (1.0 - f.x) * f.y + flowOf(b + ivec2(1, 1)) * f.x * f.y;
  return a.z > 0.001 ? a.xy / a.z : vec2(0.0);
}
// Streaks of a current running along x, at p (texels of the 16 px tile grid): each a texel thick
// and 4 to 10 px long, its downstream end (toward +x when way > 0) the brightest, so the way the
// water runs reads from a still frame. 0 none, 0.5 a streak, 1 its head.
float streaks(vec2 p, float way, float seed) {
  float row = floor(p.y * uTexS);
  float x = p.x + hash(vec2(row, seed)) * 97.0;
  float id = floor(x / 14.0), fx = floor((x - id * 14.0) * uTexS) / uTexS;
  if (hash(vec2(id, row + seed * 13.0)) > 0.17 / uTexS) return 0.0;
  float len = 4.0 + floor(hash(vec2(id + 5.0, row + seed)) * 7.0);
  float k = fx - floor(hash(vec2(id, row + 9.0 + seed)) * (14.0 - len));
  if (k < 0.0 || k >= len) return 0.0;
  return (way > 0.0 ? k >= len - 1.0 : k < 1.0) ? 1.0 : 0.5;
}
// The current's streaks at world point w, carried by flow f: sets along x, along y and along the
// two diagonals (a stair of texels), each as strong as the water runs its way, so the streaks turn
// with the water in steps of half a right angle.
float current(vec2 w, vec2 f, float seed) {
  float m = length(f);
  if (m < 0.01) return 0.0;
  vec2 d = f / m;
  vec2 p = (floor(w * 16.0 * uTexS) + 0.5) / uTexS;   // texel centres, in px of the tile grid
  const float C = 0.70711;
  vec4 k = clamp((vec4(abs(d.x), abs(d.y), abs(d.x + d.y) * C, abs(d.x - d.y) * C) - C) / (1.0 - C), 0.0, 1.0);
  float e = 0.5 / uTexS;
  return min(m, 1.0) * (k.x * streaks(p, d.x, seed) + k.y * streaks(p.yx, d.y, seed + 31.0)
    + k.z * streaks(vec2(p.x, p.y - p.x + e), d.x, seed + 57.0) + k.w * streaks(vec2(p.x, p.y + p.x + e), d.x, seed + 83.0));
}
// Still water at world point w: a few short level ripples that come and go, each lit above and
// shaded below. -0.5 .. 1
float ripples(vec2 w, float t) {
  vec2 p = w * 16.0;
  float row = floor(p.y / 3.0);
  float x = p.x + hash(vec2(row, 4.0)) * 53.0;
  float id = floor(x / 9.0), fx = floor(x - id * 9.0);
  float h = hash(vec2(id, row));
  if (h > 0.2 || sin(t * 0.5 + h * 60.0) < -0.2) return 0.0;
  float len = 3.0 + floor(hash(vec2(id, row + 3.0)) * 3.0);
  float k = fx - floor(hash(vec2(id + 2.0, row)) * (9.0 - len));
  if (k < 0.0 || k >= len) return 0.0;
  float y = floor(p.y) - row * 3.0;
  return y == 1.0 ? 1.0 : (y == 2.0 && k >= 1.0 && k < len - 1.0) ? -0.5 : 0.0;
}
// deep-sea albedo and normal at world point w (shared by sea tiles and the sea past the map edge)
vec3 seaAlbedo(vec2 w, float dist, float t, out vec3 n) {
  vec2 q = floor(w * 16.0 * uTexS) / (16.0 * uTexS);   // stay on the pixel grid
  float sw = swell(q, t);
  float band = floor(sw * 1.4 + 0.5) / 1.4;
  float far = smoothstep(2.0, 8.0, dist);
  vec3 base = vec3(0.07, 0.2, 0.38) * (1.0 + band * 0.1) * mix(1.0, 0.8, far);
  vec2 gr = swellGrad(q, t) * 0.18 * (1.0 - far * 0.5);
  n = normalize(vec3(-gr, 1.0));
  return base;
}

// Is the segment from world point P to point light Lp blocked? Both are in the world's own terms
// (tiles; z: height, the ground's level scaled by the layer's depth), the terms of the caster map:
// the terrain as solid boxes, a raised tile standing to its top over its whole footprint (its wall
// faces are the boxes' sides), and the span of every standing thing's column, read texel by texel
// (castBox): read smoothly between texels, a box would reach half a texel out over the ground in front
// of it and swallow a torch that hangs a few hundredths of a tile off its wall. P is off the surface
// by a caster texel along its normal, so it is outside the box it lies on even where the box's side
// is a diagonal (a corner cut at 45 degrees runs through texels as a staircase).
float lightOcc(vec3 P, vec3 Lp) {
  vec2 dxy = Lp.xy - P.xy;
  float len = length(dxy);
  // Step a fixed distance in the world from the lit point: every 0.1 tile, so a one-tile wall or a
  // pillar never falls between two samples, and the samples move smoothly with the point. (A fixed
  // number of steps per ray moved every sample at once wherever the count changed, and the edge of
  // a pillar's shadow came out in steps.)
  // A light carried by something standing (the boss, a wisp, a lit chest) is that thing's own glow:
  // it sits in or against that thing's column in the caster map, and the thing does not shadow its
  // own light. The map does not say what drew a texel, so the carrier is the run of standing columns
  // the light is in or against (within a sample of it), walking out along the ray from the light
  // until the ray leaves it; only that run is left out of the caster term.
  float own = 0.0;
  for (int k = 0; k <= 30; k++) {
    float s = float(k) * 0.1;
    if (s >= len) break;
    vec3 c = castBox(Lp.xy - dxy * (s / len));
    if (c.y <= c.z) {
      if (own > 0.0 || k >= 2) break;
      continue;
    }
    own = s + 0.1;
  }
  float occ = 0.0;
  for (int k = 1; k <= 96; k++) {
    float t = float(k) * 0.1;
    if (t >= len) break;
    float u = t / len;
    vec3 c = castBox(P.xy + dxy * u);
    float zr = mix(P.z, Lp.z, u);
    // the ray is blocked by ground above it, or by something standing there whose volume it passes through
    occ = max(occ, max(smoothstep(0.02, 0.05 + uLSSoft * 0.35, c.x * uTerrainSh - zr), smoothstep(0.02, 0.05 + uLSSoft * 0.35, c.y - zr) * step(c.z, zr + 0.03) * step(own, len - t)));
    if (occ >= 0.999) break;
  }
  return occ;
}
float toon(float x) { return smoothstep(0.02, 0.07, x) * 0.36 + smoothstep(0.28, 0.34, x) * 0.34 + smoothstep(0.6, 0.66, x) * 0.30; }
// Point lights: the same bands near the light, but the first one fades in over the whole outer part of
// the light's reach instead of switching on at once. (With the sun's curve, a torch half a tile
// above the floor ended in a hard line three tiles out, stepped along the floor's blocks.)
// How strong a point light is at distance `dist` (tiles) for one whose light reaches `reach`: the light
// of a small source falls off with the square of the distance, faded out to nothing at its reach
// (by (1 - t^4)^2, t = dist / reach, which leaves the near part as it is). A light's data give its
// colour and its reach, not its strength: it is as strong as makes it give half way out what the
// falloff these lights were made for, (1 - t)^2, gives there, so a light ends where it always did,
// the same for every light. Nearer than the size of a source (a flame, a wisp, a crystal: about a
// quarter of a tile across) the distance is that size, as light from inside its source.
const float SRC = 0.125;
const float HALF = 0.0711111;   // (1 - 1/2)^2 * (1/2)^2 / (1 - (1/2)^4)^2
float pointFalloff(float dist, float reach) {
  float t = max(dist, SRC) / reach, t2 = t * t;
  float win = 1.0 - t2 * t2;
  return win * win * HALF / t2;
}
float toonPoint(float x) { return smoothstep(0.0, 0.07, x) * 0.36 + smoothstep(0.28, 0.34, x) * 0.34 + smoothstep(0.6, 0.66, x) * 0.30; }
void main() {
  ivec2 fc = ivec2(gl_FragCoord.xy);
  vec4 A = texelFetch(gA, fc, 0);
  vec2 dp = (gl_FragCoord.xy - uOff) / uK;
  vec2 sp = uK > uTexS ? (floor(dp * uTexS) + 0.5) / uTexS : dp;
  float X = sp.x / 16.0, Ys = (sp.y - uTop) / 16.0;
  if (A.a < 0.5) {
    vec3 bg = mix(uBg0, uBg1, gl_FragCoord.y / uIS.y);
    if (uSea > 0.0) {
      // open sea continuing past the map edge: the same model as the deep-water tiles, no seam
      float tt = uTime * uMotion * uWaterK;
      vec2 wq = vec2(sp.x, sp.y - uTop) / 16.0;
      vec3 sn;
      // distance to land continues the in-map value across the boundary, so there is no seam
      ivec2 msz = textureSize(uMask, 0);
      vec2 cl = clamp(floor(wq), vec2(0.0), vec2(msz) - 1.0);
      vec4 em = texelFetch(uMask, ivec2(cl), 0);
      int ec = int(em.b * 255.0 + 0.5);
      float edist = (int(em.a * 255.0 + 0.5) == 2 && ec >= 16) ? float(ec - 16) : 15.0;
      float outD = length(wq - cl - 0.5);
      if (int(em.a * 255.0 + 0.5) == 2) {
        // beyond a sea edge: open sea
        vec3 sa = seaAlbedo(wq, edist + outD, tt, sn);
        float fo = foamStreak(wq, tt) * uFoamK * 0.4 * smoothstep(0.35, 0.9, uK);
        sa = mix(sa, vec3(0.62, 0.7, 0.75), fo);
        float nlk = max(dot(sn, uKeyDir), 0.0);
        bg = sa * (mix(uAmbBot, uAmbTop, sn.z * 0.5 + 0.5) * uAmbK + uKeyCol * uSunK * toon(nlk));
      } else {
        // beyond a land edge (mountain range, thicket, wastes): continue the edge's terrain as chunky
        // pixel noise in its own colours, dimmed with distance
        vec2 ouv = (vec2(cl.x + 0.5, cl.y + 0.5 + uOvTop) * uOvP) / uOvSize;
        vec3 ec0 = textureLod(uOvA, ouv, 3.0).rgb;   // blurred edge colour: no stripes from single edge pixels
        vec2 g2 = floor(wq * 4.0);
        float nb = hash(floor(wq * 0.7)) * 0.5 + hash(floor(wq * 1.6)) * 0.3 + hash(g2) * 0.2;
        vec3 la = ec0 * (0.7 + nb * 0.55);
        float lift = step(0.62, hash(floor(wq * 1.6) + 7.0));
        vec3 ln = normalize(vec3(hash(g2 + 1.0) - 0.5, hash(g2 + 2.0) - 0.5 - lift * 0.4, 1.0));
        float dim2 = mix(1.0, 0.45, 1.0 - exp(-outD / 14.0));
        bg = la * dim2 * (mix(uAmbBot, uAmbTop, ln.z * 0.5 + 0.5) * uAmbK + uKeyCol * uSunK * toon(max(dot(ln, uKeyDir), 0.0)));
      }
      if (em.r > 0.5) {
        float l = dot(bg, vec3(0.3, 0.59, 0.11));
        bg = mix(bg * (1.0 - uFogDark), vec3(l) * uFogTint * (1.0 - uFogDark) * 1.6, uFogDesat);
      }
    }
    if (uRock > 0.0) {
      float n = hash(floor(dp / 5.0)) * 0.45 + hash(floor(dp / 23.0)) * 0.55;
      bg *= 0.55 + n * 0.9;
    }
    if (uGhost0.x > 0.0) {
      vec2 guv = vec2(dp.x, dp.y - uTop + uGhost0.y) * uGhost0.z / uGhostSize;
      if (guv.x > 0.0 && guv.y > 0.0 && guv.x < 1.0 && guv.y < 1.0) {
        vec4 g = textureLod(uGhost, guv, uGhost0.w) * 0.5 + textureLod(uGhost, guv, uGhost0.w + 1.0) * 0.5;
        float gl2 = dot(g.rgb, vec3(0.3, 0.59, 0.11));
        bg = mix(bg, mix(vec3(gl2), g.rgb, 0.5) * uGhostTint, clamp(g.a * 1.2, 0.0, 1.0) * 0.4);
      }
    }
    o = vec4(bg * uHdr, 1.0);
    return;
  }
  vec4 Nn = texelFetch(gN, fc, 0);
  vec3 N = normalize(Nn.rgb * 2.0 - 1.0);
  float h = dh(Nn);
  vec4 E = texelFetch(gE, fc, 0);
  int matRaw = int(E.a * 255.0 + 0.5);
  int mat = matRaw >= 128 ? matRaw - 128 : matRaw;
  vec4 Tt = texelFetch(gT, fc, 0);
  ivec3 tb = ivec3(Tt.rgb * 255.0 + 0.5);
  bool face = (tb.z & 128) != 0;
  tb.z &= 63;   // (the two high bits mark wall faces and fixtures, for the caster map)
  ivec2 tile = ivec2(tb.x + (tb.z & 15) * 256, tb.y + (tb.z >> 4) * 256);
  vec4 M = texelFetch(uMask, tile, 0);
  float fog = M.r, fresh = M.g;
  if (face) mat = matRaw & 15;   // (a wall face keeps how far it is from its foot in the bits above)
  // The map is a flat grid: a pixel of ground is where it is drawn. What stands on the ground is
  // drawn higher up the screen by its height above that ground (hp); h is its height in the world.
  float hp = face ? 0.0 : Tt.a * 255.0 / 40.0;
  vec3 P = vec3(X, Ys + hp, h);
  float t = uTime * uMotion * uWaterK;
  vec3 emi = E.rgb * 1.8;
  int flowC = int(M.b * 255.0 + 0.5), wk = int(M.a * 255.0 + 0.5);
  // CTM overlays can cross the logical shore. Open sea and still marsh pools retain
  // their optical material even when the map cell underneath is land or flowing water.
  if (mat == 9) { mat = 1; wk = 2; }
  bool mat10 = mat == 10;
  if (mat10) { mat = 1; wk = 0; }
  float waterGlint = 0.0;
  if (mat == 1) {
    vec2 q = floor(P.xy * 16.0 * uTexS) / (16.0 * uTexS);
    float zf = smoothstep(0.35, 0.9, uK);   // fine detail fades out when zoomed out (no moire)
    if (wk == 2) {
      // deep sea: dark readable blue, broad slow swells, rare foam streaks; darker far from land
      float dist = flowC >= 16 ? float(flowC - 16) : 0.0;
      vec3 sn;
      // the tile's own texture carries the detail; the swell model sets tone and shading, the same
      // as for the open sea past the map's edge (whose flat colour is this texture's average)
      A.rgb = A.rgb / max(uSeaAvg, vec3(0.004)) * seaAlbedo(P.xy, dist, t, sn);
      N = sn;
      float fo = foamStreak(P.xy, t) * uFoamK * zf * (1.0 - smoothstep(2.0, 10.0, dist) * 0.6);
      A.rgb = mix(A.rgb, vec3(0.62, 0.7, 0.75), fo);
      waterGlint = step(0.78 * uGlintP.z, swell(q, t)) * step(1.0 - 0.015 * uGlintP.x, hash(floor(P.xy * uGlintP.y))) * zf;
    } else {
      // swimmable water: lighter, clearer and calmer
      float sw = swell(q * 1.3, t * 0.7);
      A.rgb *= 1.0 + floor(sw * 1.2 + 0.5) / 1.2 * 0.05;
      N = normalize(vec3(-swellGrad(q * 1.3, t * 0.7) * 0.06, 1.0));
      // The current: streaks carried downstream, in two sets half a turn apart, each fading in
      // where it starts and out before it is set back, so nothing jumps and nothing is sheared
      // where the water turns. Time runs in steps, as drawn frames. Standing water has ripples.
      // (A still pool drawn over a tile of running water stays still.)
      vec2 F = (mat10 && flowC > 0 && flowC < 16) ? vec2(0.0) : flowAt(P.xy);
      float run = min(length(F), 1.0);
      float ts = floor(t * 8.0) / 8.0;
      float p0 = fract(ts * 0.22), p1 = fract(ts * 0.22 + 0.5);
      float mark = mix(current(q - F * p0 * 3.0, F, 1.0), current(q - F * p1 * 3.0 + 3.7, F, 2.0), abs(1.0 - 2.0 * p0)) * uFoamK;
      mark = floor(mark * 4.0 + 0.5) / 4.0 * zf;
      A.rgb = mix(A.rgb, vec3(0.82, 0.93, 0.97), 0.42 * mark);
      A.rgb *= 1.0 + 0.07 * ripples(q, ts) * (1.0 - run) * zf;
      waterGlint = step(0.85 * uGlintP.z, sw) * step(1.0 - 0.008 * uGlintP.x, hash(floor(P.xy * uGlintP.y))) * zf;
    }
    if (uRock > 0.0) {
      // underground water: a soft, banded caustic glow
      float c = floor((0.5 + 0.5 * sin(q.x * 1.7 + t * 0.6) * sin(q.y * 1.4 - t * 0.7)) * 3.0) / 3.0;
      emi += vec3(0.03, 0.1, 0.14) * (0.6 + c);
    }
  } else if (mat == 7) {
    // falling water: bright streaks scrolling down the face, per texel column
    float col = floor(P.x * 16.0 * uTexS);
    float r = hash(vec2(col, 3.0));
    float v = fract(floor(P.y * 16.0 * uTexS) / (16.0 * uTexS) * 0.8 - t * (0.9 + r * 0.6) + r * 7.0);
    emi += (vec3(0.22, 0.3, 0.34) * smoothstep(0.6, 0.95, v) * step(0.55, r) * (uMotion > 0.0 ? 1.0 : 0.4) + vec3(0.04, 0.08, 0.12)) * smoothstep(0.35, 0.9, uK);
    N = normalize(vec3(0.0, 0.7, 0.7));
  } else if (mat == 8) {
    // surf: a thin foam line hugging the coast, breathing in and out (kept below the bloom threshold)
    A.rgb *= 0.78 + 0.2 * sin(t * 1.3 + floor(P.x * 4.0) * 0.9 + floor(P.y * 4.0) * 0.7);
  } else if (mat == 2) {
    vec2 q = floor(P.xy * 8.0) / 8.0;
    emi *= 0.75 + 0.35 * sin(t * 1.8 + q.x * 2.1 + q.y * 1.7) + 0.15 * sin(t * 3.7 + q.y * 5.0);
  } else if (mat == 3) {
    N = normalize(N + vec3(sin(P.y * 2.0 + t * 0.4), 0.0, 0.0) * 0.1);
  }
  // ---- The pixel as a point of the world, for point lights: where it is (W), the way its surface
  // faces (Ng), and that with the texture's relief on it (Np). Heights are the world's: the ground's
  // level scaled by the layer's depth (as the caster map and the lights have them), and what stands
  // on the ground by its own height above it.
  vec3 W, Ng, Np;
  int fcode = int(Tt.a * 255.0 + 0.5);
  if (face && (fcode & 31) != 0) {
    // A wall face is upright, along the foot of the raised ground (a tile edge, or a tile diagonal for
    // a corner cut at 45 degrees), and looks out along the ground (s). It is drawn as a ramp inside
    // the raised tile, rising back from its foot: the pixel is on the face straight back from where
    // it is drawn, at its own height. (The g-buffer has its distance from the foot to half a tile;
    // the foot is a line of whole tiles, which puts the pixel on it exactly.)
    int fdir = (fcode >> 5) + 1;
    float lean = float((fcode & 31) - 1) / 30.0 * 1.5707963;
    vec2 s = fdir == 1 ? vec2(0.0, 1.0) : fdir == 2 ? vec2(0.0, -1.0) : fdir == 3 ? vec2(-1.0, 0.0) : fdir == 4 ? vec2(1.0, 0.0)
           : fdir == 5 ? vec2(1.0, -1.0) : fdir == 6 ? vec2(1.0, 1.0) : fdir == 7 ? vec2(-1.0, 1.0) : vec2(-1.0, -1.0);
    vec2 nH = normalize(s);
    vec2 S0 = vec2(X, Ys);
    float foot = floor(dot(s, S0) + length(s) * float((matRaw >> 4) & 15) * 0.5 + 0.5);
    W = vec3(S0 + s * (foot - dot(s, S0)) / dot(s, s), h * uDepth);
    // The face stands only along the part of that line where the raised ground does end there: a
    // straight face where the tile behind the line is raised to the face's top and the tile in front is
    // lower; a cut where the tile behind is cut at 45 degrees on that side (its two tiles beside that
    // corner lower). The drawing carries a face a little past its ends (an inner corner's square shows
    // two faces meeting on a diagonal; a cut's ramp runs on into the tile beside it): there the pixel is
    // the face at its nearest end. The line is cut into whole tiles' sides or diagonals, between points
    // of the tile grid; this looks at the five pieces of it nearest the pixel.
    {
      ivec2 lsz = textureSize(uLift, 0);
      float Lself = liftAt(ivec2(floor(S0)), lsz);
      vec2 tg = vec2(-s.y, s.x);
      float u = dot(tg, W.xy) / dot(tg, tg);
      // (where along the line the grid's points are: a point of the grid on it, as u)
      float u0 = fdir <= 4 ? 0.0 : dot(tg, vec2(0.0, foot * s.y)) / 2.0;
      float base = u0 + floor(u - u0);
      float best = 0.0, bestD = 9.0;
      for (int m = -2; m <= 2; m++) {
        float c = base + float(m) + 0.5;   // the middle of a piece, m pieces over
        vec2 C = W.xy + tg * (c - u);
        bool stands;
        if (fdir <= 4) {
          stands = liftAt(ivec2(floor(C - s * 0.5)), lsz) >= Lself && liftAt(ivec2(floor(C + s * 0.5)), lsz) < Lself;
        } else {
          ivec2 q = ivec2(floor(C - s * 0.25)), sd = ivec2(s);
          float Lq = liftAt(q, lsz);
          float La = liftAt(q + ivec2(sd.x, 0), lsz), Lb = liftAt(q + ivec2(0, sd.y), lsz);
          stands = cutAt(q, lsz) && Lq >= Lself && max(La, Lb) < Lself && !voidAt(q + ivec2(sd.x, 0), lsz) && !voidAt(q + ivec2(0, sd.y), lsz);
        }
        float e = clamp(u, c - 0.5, c + 0.5) - u;   // how far along the line that piece's nearest point is
        if (stands && abs(e) < bestD) { bestD = abs(e); best = e; }
      }
      if (bestD < 9.0) W.xy += tg * best;
    }
    Ng = vec3(nH, 0.0);
    // the relief: the g-buffer's normal is the ramp's, leaning back by `lean`, with the texture's
    // relief added; the same relief on the upright face
    vec3 Gl = vec3(nH * sin(lean), cos(lean));
    Np = normalize(Ng + N / max(dot(N, Gl), 0.5) - Gl);
  } else {
    vec2 q = vec2(X, Ys + hp);
    ivec2 lsz = textureSize(uLift, 0);
    float Lt = texelFetch(uLift, clamp(ivec2(floor(q)), ivec2(0), lsz - 1), 0).r * 255.0 / 16.0;
    // (only the ground's level is scaled, not the relief of its texture, as in the caster map)
    float zb = h - hp;
    W = vec3(q, zb + (uDepth - 1.0) * min(Lt, zb) + hp);
    Ng = N;
    Np = N;
  }
  // key light with height-field shadow march toward the light
  float nl = dot(N, uKeyDir);
  if (mat == 5 || mat == 3) nl = (nl + 0.4) / 1.4;
  float sh = 1.0;
  if (uShadowMode > 0.5 && uSun.z > 0.02) {
    float gS = 16.0 * uTexS;
    // the height of this pixel in the shadow maps' terms: the ground there as the caster map has it
    // (its level scaled by the layer's depth; a wall face as high as the top it falls from), and
    // what stands on the ground at its own height above it
    float zs = castAt(P.xy).x + hp;
    vec3 Pg = vec3((floor(P.x * gS) + 0.5) / gS, (floor(P.y * gS) + 0.5) / gS, zs + 0.02);
    float occ0 = sunOcc(uSh0, Pg);
    // soft edges: the sun a little to either side
    if (uShadowSoft > 0.0) occ0 = (occ0 * 2.0 + sunOcc(uSh1, Pg) + sunOcc(uSh2, Pg)) * 0.25;
    sh = 1.0 - occ0 * uShadowStr;
  }
  // contact occlusion from nearby higher pixels
  float occ = 0.0;
  float r1 = 5.0 * uK;
  occ += clamp(dh(texelFetch(gN, clamp(fc + ivec2(-int(r1), 0), ivec2(0), ivec2(uIS) - 1), 0)) - h, 0.0, 0.6);
  occ += clamp(dh(texelFetch(gN, clamp(fc + ivec2(int(r1), 0), ivec2(0), ivec2(uIS) - 1), 0)) - h, 0.0, 0.6);
  occ += clamp(dh(texelFetch(gN, clamp(fc + ivec2(0, -int(r1)), ivec2(0), ivec2(uIS) - 1), 0)) - h, 0.0, 0.6);
  occ += clamp(dh(texelFetch(gN, clamp(fc + ivec2(0, -int(r1 * 2.0)), ivec2(0), ivec2(uIS) - 1), 0)) - h, 0.0, 0.6);
  if (N.z < 0.5) occ *= 0.25; // walls facing the camera: only contact shadow from what is in front
  float ao = 1.0 - min(occ * 0.55, 0.6) * uContact / 0.6;
  vec3 amb = mix(uAmbBot, uAmbTop, N.z * 0.5 + 0.5) * ao * uAmbK;
  // dynamic objects (chests, doors, NPCs, gates) get a lift + rim so they stay easy to spot
  float isObj = !face && matRaw >= 128 ? 1.0 : 0.0;   // (a wall face keeps its distance from its foot in the high bits)
  amb += vec3(0.3, 0.28, 0.34) * isObj;
  vec3 key = uKeyCol * uSunK * toon(max(nl, 0.0)) * sh;
  vec3 V = vec3(0.0, 0.7071, 0.7071);
  // (falling water is not: its face has one normal, and a light beside it shone back as one hard blob)
  bool shiny = mat == 1 || mat == 4;
  vec3 spec = vec3(0.0);
  if (mat == 1) {
    // sparse glints on swell crests, mostly when the sun or moon is low
    float lowK = 1.0 - smoothstep(0.25, 0.75, uKeyDir.z);
    spec += uKeyCol * waterGlint * sh * uGlintK * (0.12 + 0.3 * lowK * uGlintP.w);
  } else if (shiny) {
    vec3 hv = normalize(uKeyDir + V);
    spec += uKeyCol * step(0.965, dot(N, hv)) * sh * 0.6;
  }
  vec3 pl = vec3(0.0);
  // where shadow rays start: a caster texel off the surface along its normal (see lightOcc)
  vec3 W0 = W + vec3(Ng.xy / uCastR, 0.03);
  for (int i = 0; i < 32; i++) {
    if (i >= uNL) break;
    vec4 L = uLP[i];   // (in the world's terms, as W)
    vec3 d = L.xyz - W;
    float dist = length(d);
    if (dist >= L.w) continue;
    float att = pointFalloff(dist, L.w);
    vec3 l = d / max(dist, 1e-3);
    float nd = dot(Np, l);
    if (mat == 5 || mat == 3) nd = (nd + 0.4) / 1.4;
    if (nd <= 0.0) continue;
    float lo = (i < uLSN && uCastOn > 0.5) ? lightOcc(W0, L.xyz) * uLSK : 0.0;
    float pul = uLC[i].w > 0.0 ? 0.72 + 0.28 * sin(uTime * uMotion * uLC[i].w + L.x * 3.1 + L.y) : 1.0;
    pl += uLC[i].rgb * uPointK * toonPoint(nd * att * 1.6) * pul * (1.0 - lo);
    if (shiny && mat != 1) {
      vec3 hv = normalize(l + V);
      spec += uLC[i].rgb * step(0.93, dot(Np, hv)) * att * 0.8 * pul * (1.0 - lo);
    }
    if (mat == 1) spec += uLC[i].rgb * waterGlint * att * 0.6 * pul * uGlintPL * (1.0 - lo);
  }
  if (fog > 0.5) { pl *= 0.25; spec *= 0.2; emi *= 0.35; }
  vec3 c = A.rgb * (amb + key + pl) + spec + emi;
  c += isObj * vec3(1.0, 0.85, 0.6) * pow(1.0 - clamp(dot(N, V), 0.0, 1.0), 3.0) * 0.35;
  if (fog > 0.5) {
    // unreachable: read the map from a flat, desaturated, cool version (independent of the mood's darkness)
    float l = dot(A.rgb * (0.55 + 0.45 * max(N.z, 0.0)) + E.rgb * 0.25, vec3(0.3, 0.59, 0.11));
    vec3 grey = vec3(l) * uFogTint * (1.0 - uFogDark) * 1.6;
    c = mix(c * (1.0 - uFogDark), grey, uFogDesat);
  }
  c += fresh * uFresh * (A.rgb * vec3(1.3, 0.8, 0.35) + vec3(0.35, 0.17, 0.04));
  o = vec4(c * uHdr, 1.0);
}