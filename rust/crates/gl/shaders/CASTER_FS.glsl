#version 300 es
precision highp float;
precision highp int;

uniform sampler2D uTop, uA;
uniform float uDepth;   // how many tiles of height a tile of ground lift counts as, for light (the layer's depth)
uniform float uS;   // texels per px of the sprites in this draw
in vec2 vLocal;
flat in vec4 vSrc;
flat in vec4 vInst;
flat in vec4 vTint;
flat in vec2 vSize;
out vec4 o;
void main() {
  int flags = int(vInst.w + 0.5);
  bool flip = (flags & 128) != 0;
  ivec2 tSize = ivec2(vSize * uS + 0.5);
  ivec2 lp = clamp(ivec2(floor(vLocal * uS)), ivec2(0), tSize - 1);
  int lx = flip ? tSize.x - 1 - lp.x : lp.x;
  float hh, hb = 0.0;
  if ((flags & 256) != 0) {
    // flat card: the silhouette column above this base pixel, as a vertical card
    int oy = int(vSrc.z * uS + 0.5);
    int r = 0;
    for (; r < 1280; r++) { if (r >= oy || texelFetch(uA, ivec2(vSrc.xy) + ivec2(lx, r), 0).a > 0.5) break; }
    if (r >= oy) discard;
    hh = float(oy - r) / (16.0 * uS);
  } else {
    vec2 tb = texelFetch(uTop, ivec2(vSrc.xy) + ivec2(lx, lp.y), 0).rg * 255.0;
    if (tb.r < 0.5) discard;
    hh = (tb.r - 1.0) / 40.0;
    hb = tb.g / 40.0;
  }
  // R: the highest point of what stands here; B: one minus its lowest point (the blend keeps the
  // maximum of each, so where several things overlap the volume runs from the lowest to the highest)
  // (the ground it stands on is scaled by the layer's depth, as the ground in the map is; its own height is not)
  float g0 = vInst.x * uDepth;
  o = vec4(clamp((g0 + hh) * 20.0 / 255.0, 0.0, 1.0), 0.0, 1.0 - clamp((g0 + hb) * 20.0 / 255.0, 0.0, 1.0), 0.0);
}