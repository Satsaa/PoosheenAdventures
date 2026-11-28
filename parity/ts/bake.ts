// Parity stages for demo/src/render/bake beyond the atlas (`sheet`, dump.ts) (the Rust side is
// rust/crates/bake/src/parity.rs and rust/crates/cli/src/bake_stages.rs, which must build the same
// inputs the same way):
//  bake.sprites  per sprite scale, case sprites/<scale>/<key>: every standing-sprite key the sprite sheet
//                can bake, in the order of its makers, each asked for (`want`) and baked to completion on
//                its own (`bakeStep` until done): its frames and the sprites baked (with where they went);
//                case sprites/<scale>: the sheet after all of them (frames, cursor, queue, full)
//  bake.chars    per scale, case chars/<scale>: a fresh CharAtlas, every creature kind requested in order
//                and baked in one step; the atlas layers, dirty rects, version, and every kind x clip x dir
//  bake.walls    per kept world and dimension (walls.ts here)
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

// ---------------------------------------------------------------- bake.walls
// Per kept world, dimension and WALL_SCALES scale, case <gen case>/<dim id>/s<scale>: the wall pieces
// baked the way lit/compose.ts buildStatic does it (wallSprite for every sloped tile, in row order, with
// the face texture of the ground's face ground, variant 0) on a fresh copy of bakeAtlas(scale); the
// layout it works from (lit/compose.ts layout over render/terrain.ts computeVe, default wall shape),
// what each call gave (tile index, frame | 'none' | null), the wallStats it added and the sheet after.
import { T, type World } from '../../demo/src/core/types';
import { tile } from '../../demo/src/content';
import { bakeAtlas, type AssetSheet } from '../../demo/src/render/bake/index';
import { NO_FACE, wallSprite, wallStats } from '../../demo/src/render/bake/walls';
import { computeVe } from '../../demo/src/render/terrain';
import { layout } from '../../demo/src/render/lit/compose';
import { KIND } from '../../demo/src/core/shape';

export const WALL_SCALES = [1, 2];

function freshSheet(b: AssetSheet): AssetSheet {
  return {
    ...b, albedo: b.albedo.slice(), normal: b.normal.slice(), emissive: b.emissive.slice(), top: b.top.slice(),
    frames: new Map([...b.frames].map(([k, l]) => [k, [...l]])), anims: new Map(), cursor: { ...b.cursor! }, spareStart: { ...b.spareStart! }, dirty: [], version: 0,
  };
}

export function wallsDump(world: World, scale: number, emit: (dimId: string, value: unknown) => void): void {
  const base = bakeAtlas(scale);
  for (const dim of world.dims) {
    const sheet = freshSheet(base);
    const { ve, voidElev } = computeVe(dim);
    const lay = layout(dim, ve, voidElev);
    const before = { ...wallStats };
    const got: unknown[] = [];
    const fr = sheet.frames;
    for (let y = 0; y < dim.h; y++) for (let x = 0; x < dim.w; x++) {
      const i = y * dim.w + x, g = dim.ground[i];
      if (g === T.VOID || !fr.get('g:' + g)) continue;
      if (!((lay.kind![i] & KIND.SLOPED) !== 0 && !!fr.get('f:' + g))) continue;
      const fg = tile(g).faceGround ?? g, fl = fr.get('f:' + fg) ?? fr.get('f:' + g)!;
      const r = wallSprite(sheet, dim, { liftPx: lay.liftPx, kind: lay.kind!, fits: lay.fits!, walls: lay.walls! }, x, y, fl[0], fg + ':' + 0);
      got.push([i, r === NO_FACE ? 'none' : r]);
    }
    emit(dim.id, { layout: { liftPx: lay.liftPx, kind: lay.kind, fits: lay.fits, walls: lay.walls }, got, wallStats: { baked: wallStats.baked - before.baked, full: wallStats.full - before.full }, sheet });
  }
}
