// Parity stages for demo/src/render/bake beyond the atlas (`sheet`, dump.ts) (the Rust side is
// rust/crates/bake/src/parity.rs and rust/crates/cli/src/bake_stages.rs, which must build the same
// inputs the same way):
//  bake.sprites  per sprite scale, case sprites/<scale>/<key>: every standing-sprite key the sprite sheet
//                can bake, in the order of its makers, each asked for (`want`) and baked to completion on
//                its own (`bakeStep` until done): its frames and the sprites baked (with where they went);
//                case sprites/<scale>: the sheet after all of them (frames, cursor, queue, full)
//  bake.chars    per scale, case chars/<scale>: a fresh CharAtlas, every creature kind requested in order
//                and baked in one step; the atlas layers, dirty rects, version, and every kind x clip x dir
//  bake.walls    procedural wall tiles per material used by a kept dimension
import { PROP_IDS, prop } from '../../demo/src/content';
import { DECO_VARIANTS, WALL_KINDS, decoModel, objectModels } from '../../demo/src/render/bake/models';
import { SPRITE_SCALES, bakeStep, spriteSheet } from '../../demo/src/render/bake/index';
import { CharAtlas } from '../../demo/src/render/bake/charAtlas';
import { CREATURES, DIRS } from '../../demo/src/render/bake/creatures';

/** the keys of the sprite sheet's makers, in their order (index.ts `makers()`, which is not exported) */
function spriteKeys(): string[] {
  const keys: string[] = [];
  const add = (k: string) => { if (!keys.includes(k)) keys.push(k); };
  for (const [ds, n] of Object.entries(DECO_VARIANTS)) {
    const d = Number(ds);
    for (let v = 0; v < n; v++) if (decoModel(d, v)) add('d:' + d);
  }
  for (const d of PROP_IDS) if (prop(d)!.snow) add('d:' + d + ':snow');
  for (const d of PROP_IDS) if (prop(d)!.glow) add('d:' + d + ':glow');
  for (const o of objectModels()) if (!/^(torch|rail:)/.test(o.key)) add(o.key);
  for (const wall of WALL_KINDS) for (let floors = 1; floors <= 2; floors++) for (let mask = 0; mask < 16; mask++) add(`hp:${wall}:${floors}:${mask}`);
  return keys;
}

export function spritesDump(prefix: string, emit: (caseId: string, value: unknown) => void): void {
  for (const scale of SPRITE_SCALES) {
    const c = `sprites/${scale}`;
    if (!c.startsWith(prefix) && !prefix.startsWith(c + '/')) continue;
    const sh = spriteSheet(scale * 16, 1e9);
    const keys = spriteKeys();
    for (const key of keys) {
      if (!sh.has(key)) throw new Error(`spriteKeys: ${key} is not a key of the sprite sheet`);
      sh.want(key);
      while (bakeStep(Infinity));
      const uploads = sh.uploads.splice(0).map((u) => ({ x: u.x, y: u.y, sprite: u.sprite }));
      if (`${c}/${key}`.startsWith(prefix)) emit(`${c}/${key}`, { frames: sh.frames.get(key) ?? null, uploads });
    }
    if (c.startsWith(prefix)) emit(c, { w: sh.w, h: sh.h, scale: sh.scale, keys, frames: sh.frames, cursor: sh.cursor, queue: sh.queue, full: sh.full });
  }
}

export function charsDump(scale: number): unknown {
  const ca = new CharAtlas(scale);
  for (const k of CREATURES) ca.request(k);
  while (ca.step(Infinity));
  const clips: unknown[] = [];
  for (const k of CREATURES) for (const clip of ['idle', 'walk'] as const) for (const dir of DIRS) clips.push([ca.key(k, clip, dir), ca.get(k, clip, dir)]);
  return { w: ca.w, h: ca.h, version: ca.version, pending: ca.pending(), dirty: ca.dirty, clips, albedo: ca.albedo, normal: ca.normal, emissive: ca.emissive, top: ca.top };
}

// Per kept dimension and atlas scale, sample each exposed drop in the shared tile height map
// and every wall frame. Pixels are sampled at the centers of the
// design pixels, in row order, as albedo RGBA, normal RGBA and emissive/material RGBA.
import { T, type World } from '../../demo/src/core/types';
import { tile } from '../../demo/src/content';
import { bakeAtlas, type AssetSheet } from '../../demo/src/render/bake/index';
import type { Frame } from '../../demo/src/render/bake/sheet';
import { WALL_FRAME_COUNT } from '../../demo/src/render/bake/wallTiles';

export const WALL_SCALES = [1, 2];

function wallFrame(sheet: AssetSheet, frame: Frame) {
  const pixels = new Uint8Array(frame.w * frame.h * 12);
  for (let y = 0; y < frame.h; y++) for (let x = 0; x < frame.w; x++) {
    const sx = frame.x + Math.floor((x + 0.5) * frame.s);
    const sy = frame.y + Math.floor((y + 0.5) * frame.s);
    const source = (sy * sheet.w + sx) * 4, dest = (y * frame.w + x) * 12;
    pixels.set(sheet.albedo.subarray(source, source + 4), dest);
    pixels.set(sheet.normal.subarray(source, source + 4), dest + 4);
    pixels.set(sheet.emissive.subarray(source, source + 4), dest + 8);
  }
  return { frame, pixels };
}

export function wallsDump(world: World, scale: number, emit: (dimId: string, value: unknown) => void): void {
  const sheet = bakeAtlas(scale);
  for (const dim of world.dims) {
    const used = new Set<number>(), got: number[][] = [];
    for (let i = 0; i < dim.ground.length; i++) {
      const g = dim.ground[i];
      if (g === T.VOID) continue;
      const x = i % dim.w, y = Math.floor(i / dim.w);
      const lower = (j: number) => dim.elev[j] < dim.elev[i];
      if (!(x > 0 && lower(i-1) || x+1 < dim.w && lower(i+1) ||
            y > 0 && lower(i-dim.w) || y+1 < dim.h && lower(i+dim.w))) continue;
      const material = tile(g).faceGround ?? g;
      got.push([i, material]);
      used.add(material);
    }
    const materials = [...used].sort((a, b) => a - b).map(material => {
      const frames = sheet.frames.get('wall:' + material);
      if (frames?.length !== WALL_FRAME_COUNT) throw new Error(`wall:${material} must supply ${WALL_FRAME_COUNT} wall frames`);
      return [material, frames.map(f => wallFrame(sheet, f))];
    });
    emit(dim.id, { got, materials });
  }
}
