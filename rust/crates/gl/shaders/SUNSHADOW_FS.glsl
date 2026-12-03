#version 300 es
precision highp float;
precision highp int;

uniform sampler2D uSrc;
uniform vec2 uStep;     // offset along the ray, in texels of the map
uniform float uDrop;    // how far the ray climbs over that offset (CU per tile / 255)
uniform int uFirst;     // 1: uSrc is the caster map itself (a texel does not shadow itself)
uniform vec2 uSize;     // the part of the map in use, in texels
out vec4 o;
void main() {
  vec2 q = gl_FragCoord.xy + uStep;
  vec4 s = vec4(0.0);
  if (q.x >= 0.0 && q.y >= 0.0 && q.x < uSize.x && q.y < uSize.y) {
    vec4 c = texelFetch(uSrc, ivec2(q), 0);
    // the ground read smoothly between texels: read texel by texel, a ray skimming a slope is over
    // it on one texel and under it on the next, and the shadow comes out hatched
    vec4 ground = texture(uSrc, q / vec2(textureSize(uSrc, 0)));
    float g = uFirst != 0 ? ground.a : ground.g;
    float top = c.r - uDrop;
    s = vec4(max(top, 0.0), max(g - uDrop, 0.0), top > 0.0 ? min(c.b + uDrop, 1.0) : 0.0, 0.0);
  }
  if (uFirst == 0) s = max(s, texelFetch(uSrc, ivec2(gl_FragCoord.xy), 0));
  o = s;
}