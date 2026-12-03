#version 300 es
precision highp float;
precision highp int;

uniform sampler2D uA, uN, uT, uLift;
uniform sampler2D uStacks;  // upper and lower adjoining storeys of each native sector
uniform bool uStackOn;
uniform vec2 uSunXY;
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
  ivec4 tb = ivec4(texture(uT, uv) * 255.0 + 0.5);
  bool cliff = (tb.z & 192) == 192;   // a face of the baked terrain (ART_FS)
  if (!cliff && (tb.z & 64) != 0) discard;   // a torch on a wall is not ground: it would shadow the wall around it
  ivec2 t = ivec2(floor(uCastO + gl_FragCoord.xy / uCastR));
  ivec2 sz = textureSize(uLift, 0);
  float L = t.x >= 0 && t.y >= 0 && t.x < sz.x && t.y < sz.y ? texelFetch(uLift, t, 0).r * 255.0 / 16.0 : h;
  // only the level is scaled, not the texture's own small bumps (those would shadow their neighbours);
  // a pixel below its tile's level (the low half of a tile cut at 45 degrees, a bank) is scaled as low
  // as it is. A wall face is drawn inside its raised tile, but the wall stands upright at the tile's
  // edge: the ground there is the top's, and the terrain is solid boxes, for the sun and point lights.
  // A baked cliff face is drawn as a ramp over the ground it stands in front of, but it is upright
  // too, on its toe: the ground under the drawing is solid up to the face's crest, which is that many
  // px below its tile's lift (a tile can hold the faces of more than one storey).
  float g = cliff ? (L - float(tb.w & 31) / 16.0) * uDepth : (tb.z & 128) != 0 ? L * uDepth : h + (uDepth - 1.0) * min(L, h);
  float sunHeight = g;
  if (cliff && uStackOn) {
    vec2 uvStack = fract(uCastO + gl_FragCoord.xy / uCastR);
    int sector = uvStack.x >= uvStack.y ? (uvStack.x + uvStack.y >= 1.0 ? 1 : 0) : (uvStack.x + uvStack.y >= 1.0 ? 2 : 3);
    int stack = int(texelFetch(uStacks, t, 0)[sector] * 255.0 + 0.5);
    // Successive touching faces are the drawing of one upright cliff. Carry its
    // full crest out to the bottom toe; a walkable shelf ends the column.
    g += float(stack >> 4) * 0.4 * uDepth;

    // A cliff band occupies map cells to show its vertical face. At a junction its
    // drawn toe can step sideways even though the upper crest continues straight.
    // Only the silhouette facing away from the sun can cast from that extended toe.
    const vec2 outward[8] = vec2[8](vec2(0,1), vec2(0,-1), vec2(-1,0), vec2(1,0),
                                     vec2(1,-1), vec2(1,1), vec2(-1,1), vec2(-1,-1));
    float incidence = dot(normalize(outward[tb.w >> 5]), uSunXY / max(length(uSunXY), 0.001));
    sunHeight = mix(g, h * uDepth, smoothstep(-0.08, 0.08, incidence));
  }
  o = clamp(vec4(0.0, g, 0.0, sunHeight) * (20.0 / 255.0), 0.0, 1.0);
}