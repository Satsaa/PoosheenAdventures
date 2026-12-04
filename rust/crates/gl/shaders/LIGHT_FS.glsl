#version 300 es
precision highp float;
precision highp int;

uniform sampler2D gA, gN, gE, gT, uMask, uGhost;
uniform sampler2D uStacks;  // upper and lower adjoining storeys of each native sector
uniform bool uStackOn;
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
uniform float uShadowMode, uShadowStr, uShadowSoft, uTerrainSh, uContact, uAmbK, uSunK, uPointK;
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
// sunOcc for a point just in front of an upright face: the map texel by texel, as castBox reads the
// caster map (read smoothly, the face's own box would reach out over the point and shadow its face).
float sunOccBox(sampler2D m, vec3 P) {
  vec2 uv = (P.xy - uCastO) * uCastR;
  if (uv.x < 0.0 || uv.y < 0.0 || uv.x >= uCastSize.x || uv.y >= uCastSize.y) return 0.0;
  vec4 c = texelFetch(m, ivec2(uv), 0);
  float g = c.g * 255.0 / 20.0, top = c.r * 255.0 / 20.0, bot = (1.0 - c.b) * 255.0 / 20.0;
  return (g * uTerrainSh > P.z + 0.03 || (top > P.z + 0.03 && bot <= P.z + 0.03)) ? 1.0 : 0.0;
}
// the way a face looks out along the ground, by its code (1..8): the four sides, then the diagonals
vec2 faceOut(int fdir) {
  return fdir == 1 ? vec2(0.0, 1.0) : fdir == 2 ? vec2(0.0, -1.0) : fdir == 3 ? vec2(-1.0, 0.0) : fdir == 4 ? vec2(1.0, 0.0)
       : fdir == 5 ? vec2(1.0, -1.0) : fdir == 6 ? vec2(1.0, 1.0) : fdir == 7 ? vec2(-1.0, 1.0) : vec2(-1.0, -1.0);
}
float hash(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }

// Interpolate directions at tile centres. Keeping their magnitude lets a current die
// out naturally at a still pool or at an eddy where opposing directions meet.
vec2 flowVector(int code) {
  if (code == 1) return vec2(0,-1);
  if (code == 2) return vec2(1,0);
  if (code == 3) return vec2(0,1);
  if (code == 4) return vec2(-1,0);
  const float d = 0.70710678;
  if (code == 5) return vec2(d,-d);
  if (code == 6) return vec2(d,d);
  if (code == 7) return vec2(-d,d);
  return code == 8 ? vec2(-d,-d) : vec2(0);
}
vec2 flowSample(ivec2 cell) {
  ivec2 hi = textureSize(uMask, 0) - 1;
  vec4 mask = texelFetch(uMask, clamp(cell, ivec2(0), hi), 0);
  if ((int(mask.a * 255.0 + 0.5) & 15) != 3) return vec2(0);
  return flowVector(int(mask.b * 255.0 + 0.5) & 15);
}
// How dark a tile of an unlit chamber's floor is (mask R 16..128 as 0..1); -1 off such a floor.
float darkOf(ivec2 cell) {
  ivec2 hi = textureSize(uMask, 0) - 1;
  float r = texelFetch(uMask, clamp(cell, ivec2(0), hi), 0).r * 255.0;
  return (r > 8.0 && r < 160.0) ? clamp((r - 16.0) / 112.0, 0.0, 1.0) : -1.0;
}
// The dark at the point q of the floor of tile `own`, blended across the floor in world space (a
// neighbouring tile that is not dark floor, a wall or another chamber, counts as this one), so
// the light falling in at a doorway fades along the floor without tile edges, and stops at walls.
float darkAt(ivec2 own, vec2 q) {
  float self = darkOf(own);
  if (self < 0.0) return 0.0;
  ivec2 cell = ivec2(floor(q - 0.5));
  vec2 f = smoothstep(vec2(0), vec2(1), fract(q - 0.5));
  vec4 k = vec4(darkOf(cell), darkOf(cell + ivec2(1, 0)), darkOf(cell + ivec2(0, 1)), darkOf(cell + ivec2(1, 1)));
  k = mix(k, vec4(self), step(k, vec4(-0.5)));
  return mix(mix(k.x, k.y, f.x), mix(k.z, k.w, f.x), f.y);
}
vec2 waterVelocity(vec2 q) {
  ivec2 cell = ivec2(floor(q - 0.5));
  vec2 f = smoothstep(vec2(0), vec2(1), fract(q - 0.5));
  return mix(mix(flowSample(cell), flowSample(cell+ivec2(1,0)), f.x),
             mix(flowSample(cell+ivec2(0,1)), flowSample(cell+ivec2(1,1)), f.x), f.y);
}
// Short quadratic strokes, tapered at both ends. The anchors live in world
// coordinates so a line may cross a tile (or a chunk) without starting over.
float surfaceStrokes(vec2 q, vec2 dir, float strength, float t, bool rapids) {
  vec2 p = q * (rapids ? 1.25 : 0.95), cell = floor(p);
  vec2 normal = vec2(-dir.y,dir.x);
  float mark = 0.0;
  for (int j=0; j<2; ++j) for (int i=0; i<2; ++i) {
    vec2 id = cell + vec2(i,j);
    float seed = hash(id+3.1), bend = hash(id+11.7)-0.5;
    if (seed < 0.38) continue;
    vec2 delta = p-id-vec2(seed-0.5,bend)*0.43;
    float phase = fract(seed*31.7+t*(0.25+strength*0.35));
    float along = dot(delta,dir) - (phase-0.5)*0.44;
    float len = (0.19+0.22*seed) * (0.8+0.2*strength);
    float a = along/len;
    float across = dot(delta,normal) - (1.0-a*a)*bend*0.13;
    float width = (0.022+0.025*seed) * max(0.0,1.0-a*a);
    float fade = smoothstep(0.0,0.2,phase)*(1.0-smoothstep(0.75,1.0,phase));
    if (abs(a)<1.0 && abs(across)<width) mark = max(mark, fade * (a>0.3 ? 1.0 : 0.7));
  }
  return floor(mark*3.0+0.5)/3.0;
}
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
// Water type controls current and traversal. The distance from land controls its optics,
// continuously across the map grid, river mouths and the edge of the playable map.
float shoreDepthAt(ivec2 cell) {
  return float(int(texelFetch(uMask, cell, 0).a * 255.0 + 0.5) >> 4);
}
float shoreDepth(vec2 w) {
  ivec2 hi = textureSize(uMask, 0) - 1;
  vec2 centres = clamp(w - 0.5, vec2(0), vec2(hi));
  ivec2 c = ivec2(floor(centres)), d = min(c + 1, hi);
  vec2 f = fract(centres);
  float near = mix(mix(shoreDepthAt(c), shoreDepthAt(ivec2(d.x,c.y)), f.x),
                   mix(shoreDepthAt(ivec2(c.x,d.y)), shoreDepthAt(d), f.x), f.y);
  return near + length(w - 0.5 - centres);
}
vec3 waterSurface(vec2 w, float t, out vec3 n, out float glint) {
  vec2 q = floor(w * 16.0 * uTexS) / (16.0 * uTexS);
  float sw = swell(q,t), band = floor(sw * 1.4 + 0.5) / 1.4;
  float far = smoothstep(2.0, 8.0, shoreDepth(w));
  vec3 base = vec3(0.07,0.2,0.38) * (1.0 + band * 0.1) * mix(1.0,0.8,far);
  n = normalize(vec3(-swellGrad(q,t) * 0.18 * (1.0 - far * 0.5), 1.0));
  float detail = smoothstep(0.35,0.9,uK);
  glint = step(0.78*uGlintP.z, sw) * step(1.0 - 0.015*uGlintP.x, hash(floor(w*uGlintP.y))) * detail;
  float foam = foamStreak(w,t) * uFoamK * detail * (1.0 - far * 0.6);
  return mix(base,vec3(0.62,0.7,0.75),foam);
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
// #include BEYOND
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
void main() {
  ivec2 fc = ivec2(gl_FragCoord.xy);
  vec4 A = texelFetch(gA, fc, 0);
  vec2 dp = (gl_FragCoord.xy - uOff) / uK;
  vec2 sp = uK > uTexS ? (floor(dp * uTexS) + 0.5) / uTexS : dp;
  // Past the edge of a room's mass, a pixel of the mass folded back into the map that is on screen
  // is lit as that pixel is, so the continuation meets the wall with its own texture and brightness
  // and only fades further out.
  float massK = 1.0;
  if (A.a < 0.5 && uBeyond == 3.0) {
    vec2 src;
    float d;
    if (massSource(sp, src, d)) {
      vec2 sfc = src * uK + uOff;
      if (sfc.x >= 0.0 && sfc.y >= 0.0 && sfc.x < uIS.x && sfc.y < uIS.y && texelFetch(gA, ivec2(sfc), 0).a >= 0.5) {
        fc = ivec2(sfc);
        A = texelFetch(gA, fc, 0);
        sp = src;
        massK = massFade(d);
      }
    }
  }
  float X = sp.x / 16.0, Ys = (sp.y - uTop) / 16.0;
  if (A.a < 0.5) {
    vec3 bg = mix(uBg0, uBg1, gl_FragCoord.y / uIS.y);
    if (uBeyond == 2.0) bg = skyBelow(bg, dp);
    if (uBeyond == 1.0) {
      // open sea continuing past the map edge: the same model as the deep-water tiles, no seam
      float tt = uTime * uMotion * uWaterK;
      vec2 wq = vec2(sp.x, sp.y - uTop) / 16.0;
      vec3 sn;
      // distance to land continues the in-map value across the boundary, so there is no seam
      ivec2 msz = textureSize(uMask, 0);
      vec2 cl = clamp(floor(wq), vec2(0.0), vec2(msz) - 1.0);
      vec4 em = texelFetch(uMask, ivec2(cl), 0);
      float outD = length(wq - cl - 0.5);
      if ((int(em.a * 255.0 + 0.5) & 15) != 0) {
        // Continue water wherever a wet reach meets the visible boundary.
        float glint;
        vec3 sa = waterSurface(wq,tt,sn,glint);
        float nlk = max(dot(sn, uKeyDir), 0.0);
        bg = sa * (mix(uAmbBot, uAmbTop, sn.z * 0.5 + 0.5) * uAmbK + uKeyCol * uSunK * toon(nlk));
        float lowK = 1.0 - smoothstep(0.25, 0.75, uKeyDir.z);
        bg += uKeyCol * glint * uGlintK * (0.12 + 0.3 * lowK * uGlintP.w);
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
      if (em.r > 0.75) {   // (fogged; less marks a dark chamber's floor)
        float l = dot(bg, vec3(0.3, 0.59, 0.11));
        bg = mix(bg * (1.0 - uFogDark), vec3(l) * uFogTint * (1.0 - uFogDark) * 1.6, uFogDesat);
      }
    }
    if (uRock > 0.0) {
      float n = hash(floor(dp / 5.0)) * 0.45 + hash(floor(dp / 23.0)) * 0.55;
      bg *= 0.55 + n * 0.9;
    }
    if (uBeyond == 3.0) bg = massBeyond(bg, sp);
    // (the storey below shows through where nothing is drawn, but not through open sky, where the
    // cloud banks far below are what lies under it and run on past the map's edge as it does not)
    if (uGhost0.x > 0.0 && uBeyond != 2.0) {
      vec2 guv = vec2(dp.x, dp.y - uTop + uGhost0.y) * uGhost0.z / uGhostSize;
      if (guv.x > 0.0 && guv.y > 0.0 && guv.x < 1.0 && guv.y < 1.0) {
        vec4 g = textureLod(uGhost, guv, uGhost0.w) * 0.5 + textureLod(uGhost, guv, uGhost0.w + 1.0) * 0.5;
        float gl2 = dot(g.rgb, vec3(0.3, 0.59, 0.11));
        // feathered toward the storey's own edge over several tiles, round at the corners, so its
        // rectangle never shows
        vec2 ge = min(guv, 1.0 - guv) * uGhostSize / (uGhost0.z * 16.0);
        float feather = 1.0 - smoothstep(0.0, 10.0, length(max(vec2(10.0) - ge, 0.0)));
        bg = mix(bg, mix(vec3(gl2), g.rgb, 0.5) * uGhostTint, clamp(g.a * 1.2, 0.0, 1.0) * 0.4 * feather);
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
  bool cliff = (tb.z & 192) == 192;   // a face of the baked terrain (ART_FS): both bits
  tb.z &= 63;   // (the two high bits mark wall faces and fixtures, for the caster map)
  ivec2 tile = ivec2(tb.x + (tb.z & 15) * 256, tb.y + (tb.z >> 4) * 256);
  vec4 M = texelFetch(uMask, tile, 0);
  // R: 1 = fogged (unreachable); 16..128 of 255 = the floor of a chamber whose light is not owned
  // (see darkAt)
  float fog = step(0.75, M.r), fresh = M.g;
  if (face) mat = matRaw & 15;   // (a wall face keeps how far it is from its foot in the bits above)
  // The map is a flat grid: a pixel of ground is where it is drawn. What stands on the ground is
  // drawn higher up the screen by its height above that ground (hp); h is its height in the world.
  float hp = face ? 0.0 : Tt.a * 255.0 / 40.0;
  vec3 P = vec3(X, Ys + hp, h);
  float dark = face ? 0.0 : darkAt(tile, P.xy);
  float t = uTime * uMotion * uWaterK;
  int curtainDir = mat == 7 ? int(E.g * 255.0 + 0.5) : 0;
  bool curtain = curtainDir >= 1 && curtainDir <= 4;
  vec3 emi = (cliff || curtain) ? vec3(0.0) : E.rgb * 1.8;
  int flowC = int(M.b * 255.0 + 0.5), wk = int(M.a * 255.0 + 0.5) & 15;
  // CTM overlays can cross the logical shore. Open sea and still marsh pools retain
  // their optical material even when the map cell underneath is land or flowing water.
  if (mat == 9) { mat = 1; if (wk != 2) flowC = 16; wk = 2; }
  if (mat == 13) { mat = 1; wk = 3; }
  if (mat == 10) { mat = 1; wk = 0; flowC = 0; }
  bool rapid = mat == 11, impact = mat == 12;
  if (rapid) wk = 3;
  if (rapid || impact) mat = 1;
  float waterGlint = 0.0;
  float waterRelief = dot(A.rgb - uSeaAvg,vec3(0.299,0.587,0.114));
  if (mat == 1 || mat == 7) {
    vec3 surfaceNormal;
    vec3 surface = waterSurface(P.xy,t,surfaceNormal,waterGlint);
    // Native water bakes shore, stone and foam detail around one common albedo.
    // Generic sheet water gets its small-scale detail from the same world-space surface.
    float relief = (curtain || (matRaw & 15) >= 9) ? waterRelief : 0.0;
    A.rgb = surface + relief * vec3(0.62,0.76,0.84);
    if (mat == 1) N = surfaceNormal;
  }
  if (mat == 1) {
    vec2 q = floor(P.xy * 16.0 * uTexS) / (16.0 * uTexS);
    float zf = smoothstep(0.35, 0.9, uK);
    if (zf > 0.0) {
      float motion = floor(t * 8.0) / 8.0;
      if (wk == 3) {
        vec2 velocity = waterVelocity(q);
        float speed = length(velocity);
        if (speed > 0.04) {
          float stroke = surfaceStrokes(q, velocity / speed, speed, motion, rapid);
          float gain = (rapid ? 0.26 : 0.15) * smoothstep(0.04, 0.85, speed);
          A.rgb = mix(A.rgb, vec3(0.63,0.82,0.86), stroke * gain * zf * uFoamK);
        }
      }
      if (impact) {
        // The receiving edge has a foamy core which fades into the actual water surface.
        float churn = sin(q.x * 7.3 + q.y * 5.1 - motion * 2.5)
                    + 0.65 * sin(q.y * 12.7 - q.x * 3.2 + motion * 1.8);
        float edge = smoothstep(0.005,0.10,waterRelief);
        A.rgb = mix(A.rgb, vec3(0.82,0.92,0.92), edge * (0.14+0.18*smoothstep(-0.2,0.8,churn))*zf*uFoamK);
      }
    }
  } else if (mat == 7) {
    vec2 q = floor(P.xy*16.0*uTexS)/(16.0*uTexS);
    vec2 dir = flowVector(flowC >= 16 && wk != 2 ? flowC >> 4 : flowC);
    if (dot(dir,dir) < 0.5) dir = vec2(0,1);
    float along = dot(q,dir), across = dot(q,vec2(-dir.y,dir.x)), motion = floor(t * 8.0) / 8.0;
    // Ribbons share a world-space axis across all lanes and storeys. Slow lateral
    // undulation keeps each strand continuous, while highlights travel down its length.
    float strand = across * 2.5 + 0.16 * sin(across * 5.1) + 0.11 * sin(along * 2.1 + across * 3.2 - motion * 0.8);
    float lane = floor(strand), id = hash(vec2(lane,3.8));
    float phase = fract(along * (0.34 + 0.17 * id) - motion * (0.56 + 0.18 * id) + id * 7.0);
    float ribbon = abs(fract(strand) - 0.48);
    float detail = smoothstep(0.35,0.9,uK);
    float body = 1.0 - smoothstep(0.16,0.28,ribbon);
    float highlight = step(ribbon,0.07 + 0.055 * id) * smoothstep(0.48,0.80,phase) * (1.0 - smoothstep(0.89,1.0,phase));
    // Narrow descending strands catch the light; water between them keeps the common blue.
    A.rgb = mix(A.rgb, vec3(0.50,0.76,0.83), (0.075 * body + 0.26 * highlight) * detail * uFoamK);
    if (!cliff) N = normalize(vec3(0.0, 0.7, 0.7));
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
  float wallHeight = 0.5;
  bool upright = false;   // W is on a face that stands upright (the sun's shadows fall on it there)
  if (curtain) {
    vec2 s = flowVector(curtainDir);
    vec2 pixel = vec2(X, Ys);
    float distance = floor(E.b * 255.0 + 0.5) - dot(s, pixel - vec2(tile));
    W = vec3(pixel + s * distance, (E.r * 255.0 / 40.0 - 1.0) * uDepth);
    Ng = vec3(s, 0.0);
    Np = Ng;
    N = Ng;
    upright = true;
  } else if (cliff) {
    // A cliff face of the baked terrain. It is drawn as a ramp, toe to crest, over the ground behind
    // its toe, and is upright on its toe line as a built wall's face is on its foot: the pixel is on
    // the face straight out from where it is drawn, at its own height. The toe line passes through
    // corners of the tile grid, and the g-buffer has how far up the run the pixel is to half a unit,
    // which puts it on that line exactly. (A baked face has no relief of its own: its normal is up.)
    vec2 s = faceOut((fcode >> 5) + 1);
    vec2 S0 = vec2(X, Ys);
    float foot = floor(dot(s, S0) + float((matRaw >> 4) & 15) * 0.5 + 0.5);
    W = vec3(S0 + s * (foot - dot(s, S0)) / dot(s, s), h * uDepth);
    if (uStackOn) {
      vec2 uvStack = fract(S0);
      int sector = uvStack.x >= uvStack.y ? (uvStack.x + uvStack.y >= 1.0 ? 1 : 0) : (uvStack.x + uvStack.y >= 1.0 ? 2 : 3);
      int stack = int(texelFetch(uStacks, tile, 0)[sector] * 255.0 + 0.5);
      float below = float(stack & 15), above = float(stack >> 4);
      float depth = max(1.0, floor(E.g * 255.0 + 0.5));
      W.xy += s * (below * depth / dot(s, s));
      float crest = liftAt(tile, textureSize(uLift, 0)) * 255.0 / 16.0 - float(fcode & 31) / 16.0;
      wallHeight = clamp((below + 1.0 + (h - crest) / 0.4) / (1.0 + below + above), 0.0, 1.0);
    }
    Ng = vec3(normalize(s), 0.0);
    W.xy += vec2(-s.y, s.x) * ((floor(E.r * 255.0 + 0.5) - 128.0) / 48.0);
    Np = normalize(vec3(N.xy, 0.0));   // continuous across a straight-to-diagonal mitre
    upright = true;
  } else if (face && (fcode & 31) != 0) {
    upright = true;
    // A wall face is upright, along the foot of the raised ground (a tile edge, or a tile diagonal for
    // a corner cut at 45 degrees), and looks out along the ground (s). It is drawn as a ramp inside
    // the raised tile, rising back from its foot: the pixel is on the face straight back from where
    // it is drawn, at its own height. (The g-buffer has its distance from the foot to half a tile;
    // the foot is a line of whole tiles, which puts the pixel on it exactly.)
    int fdir = (fcode >> 5) + 1;
    float lean = float((fcode & 31) - 1) / 30.0 * 1.5707963;
    vec2 s = faceOut(fdir);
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
  float nl = dot((cliff || curtain) ? Np : N, uKeyDir);
  if (mat == 5 || mat == 3) nl = (nl + 0.4) / 1.4;
  float sh = 1.0;
  if (uShadowMode > 0.5 && uSun.z > 0.02) {
    float gS = 16.0 * uTexS;
    // the height of this pixel in the shadow maps' terms: the ground there as the caster map has it
    // (its level scaled by the layer's depth), and what stands on the ground at its own height above it
    float zs = castAt(P.xy).x + hp;
    vec3 Pg = vec3((floor(P.x * gS) + 0.5) / gS, (floor(P.y * gS) + 0.5) / gS, zs + 0.02);
    float occ0;
    if (upright) {
      // An upright face (a built wall's, a cliff's) receives the sun's shadows where it stands, not
      // where it is drawn: at the point of its foot straight below the pixel, at the pixel's own
      // height, a caster texel out from the face (so off the box the face is a side of). The map says
      // how high the shadow reaches over each point of the ground, so a shadow climbs a face as far as
      // its caster is tall, and a low caster shades only the foot. A face turned from the sun is in
      // the shadow of the ground it holds up, whatever the sun's height.
      vec2 outwards = cliff ? Np.xy : Ng.xy;
      vec2 so = outwards / max(abs(outwards.x), abs(outwards.y));
      vec3 Pf = vec3(W.xy + so / uCastR, W.z + 0.02);
      if (dot(outwards, uSun.xy) <= 0.0 && uTerrainSh > 0.5) occ0 = 1.0;
      else {
        occ0 = sunOccBox(uSh0, Pf);
        if (uShadowSoft > 0.0) occ0 = (occ0 * 2.0 + sunOccBox(uSh1, Pf) + sunOccBox(uSh2, Pf)) * 0.25;
      }
    } else {
      occ0 = sunOcc(uSh0, Pg);
      // soft edges: the sun a little to either side
      if (uShadowSoft > 0.0) occ0 = (occ0 * 2.0 + sunOcc(uSh1, Pg) + sunOcc(uSh2, Pg)) * 0.25;
    }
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
  vec3 amb = mix(uAmbBot, uAmbTop, (cliff || curtain) ? 0.85 : N.z * 0.5 + 0.5) * ao * uAmbK;
  // dynamic objects (chests, doors, NPCs, gates) get a lift + rim so they stay easy to spot
  float isObj = !face && matRaw >= 128 ? 1.0 : 0.0;   // (a wall face keeps its distance from its foot in the high bits)
  amb += vec3(0.3, 0.28, 0.34) * isObj;
  float direct = toon(max(nl, 0.0)) * sh;
  if (cliff || curtain) {
    // The stone bands already describe the rock. Diffuse sky and ground bounce
    // keep them visible in daylight, even on a face turned away from the sun.
    float fill = curtain ? 0.78 : mix(0.41, 0.52, wallHeight);
    direct = fill + (1.0 - fill) * max(nl, 0.0) * sh;
  }
  vec3 key = uKeyCol * uSunK * direct;
  vec3 V = vec3(0.0, 0.7071, 0.7071);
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
  vec3 W0 = W + vec3((cliff ? Np.xy : Ng.xy) / uCastR, 0.03);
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
    pl += uLC[i].rgb * uPointK * smoothstep(0.0, 0.9, nd * att * 1.6) * pul * (1.0 - lo);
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
    float l = dot(A.rgb * (0.55 + 0.45 * max(N.z, 0.0)) + ((cliff || curtain) ? vec3(0.0) : E.rgb * 0.25), vec3(0.3, 0.59, 0.11));
    vec3 grey = vec3(l) * uFogTint * (1.0 - uFogDark) * 1.6;
    c = mix(c * (1.0 - uFogDark), grey, uFogDesat);
  }
  c += fresh * uFresh * (A.rgb * vec3(1.3, 0.8, 0.35) + vec3(0.35, 0.17, 0.04));
  c *= 1.0 - dark;
  o = vec4(c * massK * uHdr, 1.0);
}