#version 300 es
precision highp float;
precision highp int;

// Baked terrain tiles (render/terrain_art.rs): each tile of the map is exactly its own unit square,
// drawn into a chunk's G-buffer below everything composed over it. The art is opaque and already
// shows the landform (faces included), so this writes flat ground at the tile's height.
uniform sampler2D uArt;
in vec2 vLocal;          // px within the tile, 0..16
flat in vec4 vSrc;       // atlas texel origin of the tile's recipe, texels per side of a recipe
flat in vec4 vInst;      // height (tiles), tile x, tile y
flat in vec4 vTint;      // material id
layout(location=0) out vec4 oA;
layout(location=1) out vec4 oN;
layout(location=2) out vec4 oE;
layout(location=3) out vec4 oT;
void main() {
  int size = int(vSrc.z + 0.5);
  ivec2 p = clamp(ivec2(floor(vLocal / 16.0 * float(size))), ivec2(0), ivec2(size - 1));
  oA = vec4(texelFetch(uArt, ivec2(vSrc.xy + 0.5) + p, 0).rgb, 1.0);
  oN = vec4(0.5, 0.5, 1.0, clamp((vInst.x + 1.0) * 40.0 / 255.0, 0.0, 1.0));
  oE = vec4(0.0, 0.0, 0.0, vTint.x / 255.0);
  int tx = int(vInst.y + 0.5), ty = int(vInst.z + 0.5);
  oT = vec4(float(tx & 255), float(ty & 255), float((tx >> 8) + (ty >> 8) * 16), 0.0) / 255.0;
}
