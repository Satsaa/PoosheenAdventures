#version 300 es
precision highp float;
precision highp int;

// Baked terrain tiles (render/terrain_art.rs): each tile of the map is exactly its own unit square,
// drawn into a chunk's G-buffer below everything composed over it. The art is opaque and already
// shows the landform (faces included). Its info texture says what each texel is (pterrain
// art::info): its height, so a cliff face drawn across a tile rises from its toe to its crest texel
// by texel as drawn (the sun, contact shadows and point lights then follow the drawn landform, not a
// whole tile at one height), and whether it is water, and which.
uniform sampler2D uArt, uArtInfo;
uniform float uLiftPx;   // px of lift a storey (shape's LIFT_PX)
in vec2 vLocal;          // px within the tile, 0..16
flat in vec4 vSrc;       // atlas texel origin of the tile's recipe, texels per side of a recipe, its top storey
flat in vec4 vInst;      // the tile's lift (tiles), tile x, tile y
flat in vec4 vTint;      // material id of its land
layout(location=0) out vec4 oA;
layout(location=1) out vec4 oN;
layout(location=2) out vec4 oE;
layout(location=3) out vec4 oT;
void main() {
  int size = int(vSrc.z + 0.5);
  ivec2 p = clamp(ivec2(floor(vLocal / 16.0 * float(size))), ivec2(0), ivec2(size - 1));
  ivec2 at = ivec2(vSrc.xy + 0.5) + p;
  oA = vec4(texelFetch(uArt, at, 0).rgb, 1.0);
  ivec2 info = ivec2(texelFetch(uArtInfo, at, 0).rg * 255.0 + 0.5);
  int cls = info.y >> 5;
  // A storey's lift in whole px, as the map's tiles have it (shape's lift_of), so ground drawn here
  // at a storey is exactly as high as a tile of that storey beside it (a step of a fraction of a px
  // between them would cast a line of shadow); a face between storeys runs between their lifts.
  // The tile's own lift stands for its top storey.
  float s0 = float(info.x);
  float lo = floor(s0 * uLiftPx + 0.5), hi = floor((s0 + 1.0) * uLiftPx + 0.5);
  float lift = vInst.x * 16.0 - floor(vSrc.w * uLiftPx + 0.5) + mix(lo, hi, float(info.y & 31) / 32.0);
  oN = vec4(0.5, 0.5, 1.0, clamp((lift / 16.0 + 1.0) * 40.0 / 255.0, 0.0, 1.0));
  // still water calm (10), a river (1, its tile's flow), falls (7), the sea (9); land its ground's
  float mat = cls == 1 ? 10.0 : cls == 2 ? 1.0 : cls == 3 ? 7.0 : cls == 4 ? 9.0 :
              cls == 5 ? 11.0 : cls == 6 ? 12.0 : vTint.x;
  oE = vec4(0.0, 0.0, 0.0, mat / 255.0);
  int tx = int(vInst.y + 0.5), ty = int(vInst.z + 0.5);
  oT = vec4(float(tx & 255), float(ty & 255), float((tx >> 8) + (ty >> 8) * 16), 0.0) / 255.0;
}
