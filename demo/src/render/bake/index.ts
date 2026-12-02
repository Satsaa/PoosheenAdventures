// Builds the default AssetSheet by software-rendering every model once.
//
// ASSET KEYS (each maps to 1..n variants; a drop-in sheet must provide the same keys):
//   g:<T>          ground top, 16 variants indexed by shared corner colours, pivot (0,0)                       e.g. g:1 = grass
//   wall:<T>       straight faces, square corners and 45° faces with zero, one or two straight ends
//   fm:<dir>       shore foam mask (albedo = foam colour)
//   Raised edges (corner textures; the composer picks them from the 8 neighbours):
//   wm:<shape>:<bits>  top silhouette mask, shape round|chamfer|rock, bits 1 NW 2 NE 4 SE 8 SW = corner cut away
//   w:<T>:e<0-3>       rim along a straight exposed edge N E S W of a raised top of ground T
//   w:<T>:oc<0-3>      outer-corner rim following the cut corner (0 NW 1 NE 2 SE 3 SW)
//   w:<T>:ic<0-3>      inner-corner rim (the edge turning a concave corner)
//   cliff-contact:<bits>  geological cliff shade on the adjacent flat tile.
//   wb:<bits>, wc:<bits>  alpha masks on flat ground for the wall foot and upper lip.
//   The four bits are N=1, E=2, S=4 and W=8. Zero is transparent.
//   A sheet without wm: keys falls back to shader-drawn rims.
//   The 45° tiles include the adjoining straight faces in their footprints. Tall and stacked cuts have their own frames.
//   d:<D>          deco prop, pivot = tile NW ground corner             d:2:snow, d:8:glow variants
//   hp:<wall>:<floors>:<mask>  modular building piece (wall plaster|stone, floors 1|2, mask = N1 E2 S4 W8 neighbours in the footprint)
//   characters (enemies, NPCs, player) live in a second, progressively baked sheet: see charAtlas.ts
//   o:<...>        objects: o:chest, o:chest:done, o:gate:<kind>[:done], o:ent:<style>, o:npc,
//                  o:guard, o:start, o:boss, o:src:<pot|grass|flower>, o:ledge:<n|e|s|w>
//   torch          wall torch for interiors
import { WALL_PACKED_VARIANTS, wallFrames, wallTile } from './wallTiles';
import { floatingRock } from './floatingRock';
import { GROUND_IDS, PROP_IDS, prop, tile } from '../../content';
import { EDGE_GROUNDS, GROUND_VARIANTS, cliffContact, wallOverlay, edgeMask, groundTile, rimPiece, topMask, type Shape } from './ground';
import { DECO_VARIANTS, WALL_KINDS, decoModel, housePiece, objectModels } from './models';
import { renderModel } from './sdf';
import { type AssetSheet, type Frame, Sprite, packSheet } from './sheet';


export { type AssetSheet, type Frame, MAT, TILE_PX, ELEV_PX, HEIGHT_OFF, HEIGHT_SCALE } from './sheet';
export { CRYSTAL_LIGHT } from './models';

/** model sprites that are composed into the terrain chunks, at the terrain's resolution */
const STATIC_KEYS = /^(torch|rail:)/;
/** flat decals (content/props.ts): baked at the terrain's resolution */
const DECAL_KEYS = new Set(PROP_IDS.filter((d) => prop(d)!.decal).map((d) => 'd:' + d));
const cachedAt = new Map<number, AssetSheet>();
export let lastBakeMs = 0;
/** total time spent baking sprites on demand */
export let deferredBakeMs = 0;

/**
 * The terrain's own sheet: ground tiles, faces, masks, rims, flat decals, and the few model
 * sprites the terrain composes in (torches, bridge rails). Baked once, at the tile grid's
 * resolution. It also holds every prop once at that resolution: the far-zoom overview takes
 * its colours from there.
 */
export function bakeAtlas(scale = 1): AssetSheet {
  const had = cachedAt.get(scale);
  if (had) return had;
  const t0 = performance.now();
  const sprites = new Map<string, Sprite[]>();
  const put = (k: string, s: Sprite) => {
    let l = sprites.get(k);
    if (!l) sprites.set(k, (l = []));
    l.push(s);
  };
  for (const g of GROUND_IDS) {
    for (let v = 0; v < GROUND_VARIANTS; v++) put('g:' + g, groundTile(g, v, scale));
    if (tile(g).faceGround === undefined)
      for (const variant of WALL_PACKED_VARIANTS) put('wall:' + g, wallTile(g, variant, scale));
  }
  // Waterfalls still use foam sprites. Same-level outlines derive from the connected material field.
  for (let dir = 0; dir < 4; dir++) for (let v = 0; v < 3; v++) put('fm:' + dir, edgeMask(dir, v, true, scale));
  // dg:<corner>  the half of a tile toward a corner (0 NE, 1 SE, 2 SW, 3 NW): where ground of one
  //              kind ends in a 45 degree line against another kind on the same level
  for (let c = 0; c < 4; c++) {
    const N = 16 * scale, m = new Sprite(N, N, 0, 0);
    m.scale = scale;
    const cx = c < 2 ? N : 0, cy = c === 1 || c === 2 ? N : 0;
    // soft like the other blend masks (alpha = weight, 0.5 on the diagonal): a hard cut takes the
    // diagonal itself, a height blend lets the two grounds' relief move it
    for (let y = 0; y < N; y++) for (let x = 0; x < N; x++) {
      const sd = (Math.abs(x + 0.5 - cx) + Math.abs(y + 0.5 - cy) - N) / scale / Math.SQRT2;
      const wgt = Math.max(0, Math.min(1, 0.5 - sd / 7));
      if (wgt <= 0) continue;
      m.set(x, y, [255, 255, 255], 0, 0, 1, 0, null, 0);
      m.alb[(y * N + x) * 4 + 3] = Math.max(1, Math.round(wgt * 255));
    }
    put('dg:' + c, m);
  }
  for (const shape of ['round', 'chamfer', 'rock'] as Shape[]) for (let bits = 0; bits < 16; bits++) put(`wm:${shape}:${bits}`, topMask(shape, bits, scale));
  for (const g of EDGE_GROUNDS) {
    for (let i = 0; i < 4; i++) { put(`w:${g}:e${i}`, rimPiece(g, 'e', i, scale)); put(`w:${g}:oc${i}`, rimPiece(g, 'oc', i, scale)); put(`w:${g}:ic${i}`, rimPiece(g, 'ic', i, scale)); }
  }
  for (let bits = 0; bits < 16; bits++) {
    put('floating-rock', floatingRock(bits, scale, false));
    put('floating-top', floatingRock(bits, scale, true));
    put('cliff-contact:' + bits, cliffContact(bits, scale));
    put('wb:' + bits, wallOverlay(bits, false, scale));
    put('wc:' + bits, wallOverlay(bits, true, scale));
  }
  // flat decals and the terrain's own model pieces are drawn into it, so they share its resolution;
  // the standing props are only here for their colours
  for (const [key, list] of propMakers()) list.forEach((make) => put(key, make(DECAL_KEYS.has(key) ? scale : 1)));
  for (const o of objectModels()) if (STATIC_KEYS.test(o.key)) put(o.key, renderModel(o.model, o.key.length, scale));
  // 1 px checkerboard test sprite (d:255): verifies that every source pixel is drawn the same size
  const chk = new Sprite(16, 16, 0, 0);
  for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++) chk.set(x, y, (x + y) & 1 ? [250, 250, 250] : [10, 10, 10], 0, 0, 1, 0, null, 0);
  put('d:255', chk);
  const sheet = packSheet(sprites, Math.min(8192, 1024 * scale));
  for (const g of GROUND_IDS) {
    if (tile(g).faceGround === undefined) sheet.frames.set('wall:' + g, wallFrames(sheet.frames.get('wall:' + g)!));
  }
  for (const g of GROUND_IDS) {
    const material = tile(g).faceGround;
    if (material !== undefined) sheet.frames.set('wall:' + g, sheet.frames.get('wall:' + material)!);
  }
  cachedAt.set(scale, sheet);
  lastBakeMs = performance.now() - t0;
  return sheet;
}

// ---------------------------------------------------------------- standing sprites, on demand
// Trees, props, objects and buildings live in a sheet of their own, at whatever resolution is
// asked for, and each is baked the first time something on screen needs it. Nothing is baked
// that is not used, so the resolution can be as high as the models are worth.

type Maker = (scale: number) => Sprite;
let makersCache: Map<string, Maker[]> | null = null;
function propMakers(): Map<string, Maker[]> {
  const m = new Map<string, Maker[]>();
  const add = (k: string, f: Maker) => { const l = m.get(k); if (l) l.push(f); else m.set(k, [f]); };
  for (const [ds, n] of Object.entries(DECO_VARIANTS)) {
    const d = Number(ds);
    for (let v = 0; v < n; v++) { const model = decoModel(d, v); if (model) add('d:' + d, (sc) => renderModel(model, v + d * 7, sc)); }
  }
  // the extra looks: snowy (on snowy ground) and glowing (underground)
  for (const d of PROP_IDS) {
    const sn = prop(d)!.snow;
    if (sn) for (let v = 0; v < sn.n; v++) add('d:' + d + ':snow', (sc) => renderModel(decoModel(d, v, { snow: true })!, v + sn.salt, sc));
  }
  for (const d of PROP_IDS) {
    const gl = prop(d)!.glow;
    if (gl) for (let v = 0; v < gl.n; v++) add('d:' + d + ':glow', (sc) => renderModel(decoModel(d, v, { glow: true })!, v + gl.salt, sc));
  }
  return m;
}
function makers(): Map<string, Maker[]> {
  if (makersCache) return makersCache;
  const m = propMakers();
  for (const o of objectModels()) if (!STATIC_KEYS.test(o.key)) m.set(o.key, [(sc) => renderModel(o.model, o.key.length, sc)]);
  for (const wall of WALL_KINDS) for (let floors = 1; floors <= 2; floors++) for (let mask = 0; mask < 16; mask++)
    m.set(`hp:${wall}:${floors}:${mask}`, [(sc) => renderModel(housePiece(mask, floors, wall), mask + floors * 16, sc)]);
  return (makersCache = m);
}

/** Bake scales on offer: texels per px of the tile grid (1 = 16 texels per tile, 8 = 128). */
export const SPRITE_SCALES = [1, 2, 4, 8];
export interface SpriteUpload { x: number; y: number; sprite: Sprite }
export interface SpriteSheet {
  w: number;
  h: number;
  /** texels per px every sprite in this sheet is baked at */
  scale: number;
  /** frames of the sprites baked so far (a key appears once all its variants are in) */
  frames: Map<string, Frame[]>;
  /** what `frames` will hold once asked for */
  has: (key: string) => boolean;
  /** the frames of a sprite if it is baked; otherwise it is queued and null comes back */
  want: (key: string) => Frame[] | null;
  /** sprites baked since the last look, to be uploaded */
  uploads: SpriteUpload[];
  cursor: { x: number; y: number; rowH: number };
  queue: string[];
  full: boolean;
}

let sprites: SpriteSheet | null = null;
/** The sheet of standing sprites at `pxPerTile` (rounded up to a scale on offer), made anew when that changes. */
export function spriteSheet(pxPerTile: number, maxTex: number): SpriteSheet {
  const scale = SPRITE_SCALES.find((v) => v * 16 >= pxPerTile) ?? SPRITE_SCALES[SPRITE_SCALES.length - 1];
  if (sprites && sprites.scale === scale) return sprites;
  // room for a world's worth of sprites at this scale, within what the GPU takes
  const side = Math.min(maxTex, scale <= 1 ? 2048 : scale <= 2 ? 4096 : 8192);
  const all = makers();
  const sh: SpriteSheet = {
    w: side, h: side, scale, frames: new Map(), uploads: [], cursor: { x: 0, y: 0, rowH: 0 }, queue: [], full: false,
    has: (key) => all.has(key),
    want: (key) => {
      const got = sh.frames.get(key);
      if (got) return got;
      if (all.has(key) && !sh.queue.includes(key)) sh.queue.push(key);
      return null;
    },
  };
  return (sprites = sh);
}

/** Bake queued sprites for up to `budgetMs` (always at least one); true while work remains. */
export function bakeStep(budgetMs: number): boolean {
  const sh = sprites;
  if (!sh || !sh.queue.length || sh.full) return false;
  const t0 = performance.now();
  do {
    const key = sh.queue.shift()!;
    const list: Frame[] = [];
    for (const make of makers().get(key)!) {
      const s = make(sh.scale), c = sh.cursor;
      if (c.x + s.w + 1 > sh.w) { c.x = 0; c.y += c.rowH + 1; c.rowH = 0; }
      if (c.y + s.h > sh.h) { sh.full = true; console.warn('sprite sheet full at', sh.scale * 16, 'px per tile'); break; }
      list.push({ x: c.x, y: c.y, w: s.w / s.scale, h: s.h / s.scale, ox: s.ox / s.scale, oy: s.oy / s.scale, ty: s.ty / s.scale, s: s.scale });
      sh.uploads.push({ x: c.x, y: c.y, sprite: s });
      c.x += s.w + 1;
      c.rowH = Math.max(c.rowH, s.h);
    }
    if (!sh.full) sh.frames.set(key, list);
  } while (sh.queue.length && !sh.full && performance.now() - t0 < budgetMs);
  deferredBakeMs += performance.now() - t0;
  return sh.queue.length > 0;
}
export const bakePending = () => sprites?.queue.length ?? 0;

/** Replace the procedural sheet (e.g. with real pre-rendered sprites). Call before the first render. */
export function setAssetSheet(sheet: AssetSheet) {
  cachedAt.set(1, sheet);
}
