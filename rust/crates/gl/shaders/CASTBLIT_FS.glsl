#version 300 es
precision highp float;
precision highp int;

uniform sampler2D uA, uN, uT, uLift;
uniform vec2 uOff;
uniform float uK;
uniform vec2 uTex;
uniform vec2 uCastO;    // world tile of caster texel (0, 0)
uniform float uCastR;   // caster texels per tile
uniform float uDepth;
out vec4 o;
void main() {
  vec2 uv = (gl_FragCoord.xy - uOff) / uK / uTex;
  if (uv.x < 0.0 || uv.y < 0.0 || uv.x >= 1.0 || uv.y >= 1.0) discard;
  if (texture(uA, uv).a < 0.5) discard;
  float h = texture(uN, uv).a * 255.0 / 40.0 - 1.0;
  ivec3 tb = ivec3(texture(uT, uv).rgb * 255.0 + 0.5);
  if ((tb.z & 64) != 0) discard;   // a torch on a wall is not ground: it would shadow the wall around it
  ivec2 t = ivec2(floor(uCastO + gl_FragCoord.xy / uCastR));
  ivec2 sz = textureSize(uLift, 0);
  float L = t.x >= 0 && t.y >= 0 && t.x < sz.x && t.y < sz.y ? texelFetch(uLift, t, 0).r * 255.0 / 16.0 : h;
  // only the level is scaled, not the texture's own small bumps (those would shadow their neighbours);
  // a pixel below its tile's level (the low half of a tile cut at 45 degrees, a bank) is scaled as low as it is
  float g = (tb.z & 128) != 0 ? L * uDepth : h + (uDepth - 1.0) * min(L, h);
  // A, for point lights: the same, but a wall face as its slope (a torch hangs on a face, below the
  // top of its wall, and lights the face itself)
  float gl = h + (uDepth - 1.0) * min(L, h);
  o = vec4(0.0, clamp(max(g, 0.0) * 20.0 / 255.0, 0.0, 1.0), 0.0, clamp(max(gl, 0.0) * 20.0 / 255.0, 0.0, 1.0));
}