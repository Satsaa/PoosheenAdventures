// Builds sprite instance lists: the static terrain of a dimension (composed once into a per-dimension
// G-buffer) and the dynamic objects (drawn each frame on top). Same painter order and elevation rules
// as the flat renderer: row by row north -> south, tile tops shifted up by their lift, cliff faces
// below where the south neighbour is lower, tall props overlapping the row above.
import { drawWallTiles } from './wallTiles';
import { hasCliffStrata } from '../bake/wallTiles';
import { WallContacts } from './wallContacts';
import type { Field } from '../../core/shape';
import { T, type Dimension, type MapObject } from '../../core/types';
import type { AssetSheet, Frame } from '../bake/sheet';
import { TILE_PX } from '../bake/sheet';
import { pal } from '../palette';
import { hash2 } from '../util';
import { KIND, isWallG, surfacePx, tileFits, tileKinds, wallPatterns, type WallPatterns } from '../terrain';
import { FlatField, groundPhase, materialMask } from './flatMaterial';
import { GROUND_IDS, isBuilding, prop, tile } from '../../content';

/** SLOPED: the top of a tile whose sides slope; the shader keeps only what is really at the top */
export const FLAG = { BEV_N: 2, BEV_W: 4, BEV_E: 8, SLOPED: 16, TINTALL: 32 } as const;
/** autotile flags (see SPRITE_FS): outer corner cuts, inner corners, contact skirting */
export const AUTO = {
  CUT_NW: 16384, CUT_NE: 32768, IN_NW: 65536, IN_NE: 131072,
  SK_N: 262144, SK_E: 524288, SK_W: 1048576, SK_NW: 2097152, SK_NE: 4194304,
  /** ground top: tint.xy and tint.zw locate its foot and upper-lip overlays */
  BASE: 8388608,
  /** a baked wall face: light and shadow treat it as the upright side of the ground it falls from */
  WALLFACE: 16777216,
  /** something hung on the terrain (a torch): drawn with it, but not ground, so it casts no shadow as ground */
  FIXTURE: 33554432,
} as const;
export const FLOATS = 16;
const P = TILE_PX;

export class InstBuf {
  f = new Float32Array(FLOATS * 1024);
  n = 0;
  push(dx: number, dy: number, w: number, h: number, sx: number, sy: number, mx: number, my: number,
    z: number, tx: number, ty: number, flags: number, r = 1, g = 1, b = 1, e = 1) {
    if ((this.n + 1) * FLOATS > this.f.length) {
      const nf = new Float32Array(this.f.length * 2);
      nf.set(this.f);
      this.f = nf;
    }
    const o = this.n++ * FLOATS, f = this.f;
    f[o] = dx; f[o + 1] = dy; f[o + 2] = w; f[o + 3] = h;
    f[o + 4] = sx; f[o + 5] = sy; f[o + 6] = mx; f[o + 7] = my;
    f[o + 8] = z; f[o + 9] = tx; f[o + 10] = ty; f[o + 11] = flags;
    f[o + 12] = r; f[o + 13] = g; f[o + 14] = b; f[o + 15] = e;
  }
  append(records: Float32Array) {
    const start = this.n * FLOATS, end = start + records.length;
    if (end > this.f.length) {
      const storage = new Float32Array(Math.max(this.f.length*2,end));
      storage.set(this.f);
      this.f = storage;
    }
    this.f.set(records,start);
    this.n = end / FLOATS;
  }
  sprite(fr: Frame, tileX: number, tileY: number, x: number, y: number, liftPx: number, top: number, flags = 0, tint: readonly number[] = [1, 1, 1], e = 1, dyExtra = 0) {
    this.push(x * P - fr.ox, top + y * P - liftPx - fr.oy + dyExtra, fr.w, fr.h, fr.x, fr.y, -1, -1, liftPx / P, tileX, tileY, flags, tint[0], tint[1], tint[2], e);
  }
}

export interface Layout {
  /** G-buffer size in px */
  W: number;
  H: number;
  /** px above row 0 */
  top: number;
  /** per-tile lift in px (rounded elev * 6.4) */
  liftPx: Int16Array;
  voidLiftPx: number;
  maxLiftPx: number;
  /** what each tile is for the height model (KIND.*), set by the renderer */
  kind?: Uint8Array;
  walls?: WallPatterns;
  /** per tile, how much its faces are scaled sideways and up-down so a top is always left (2 bytes) */
  fits?: Uint8Array;
  /** lift in px of whatever stands in the middle of each tile (lower than liftPx on a slope) */
  standPx?: Int16Array;
}

/** Lift of the ground under a prop, object or creature standing on tile i. */
export const standOf = (lay: Layout, i: number): number => (lay.standPx ? lay.standPx[i] : lay.liftPx[i]) ?? 0;
/** (the map is a flat grid: that height is for light and shadow, nothing is drawn higher up the screen for it) */

/** Fill in the per-tile kinds and standing heights once the layout and wall patterns are known. */
export function shapeLayout(dim: Dimension, lay: Layout, kind: Uint8Array, walls: WallPatterns): void {
  lay.kind = kind;
  lay.walls = walls;
  const fits = (lay.fits = tileFits(dim, lay.liftPx, kind, walls));
  const n = dim.w * dim.h;
  const stand = new Int16Array(n);
  for (let i = 0; i < n; i++) stand[i] = kind[i] & KIND.SLOPED ? Math.round(surfacePx(dim, lay.liftPx, kind, fits, walls, i % dim.w, (i / dim.w) | 0, 8, 8)) : lay.liftPx[i];
  lay.standPx = stand;
}

export { liftOf } from '../../core/shape';
import { liftOf } from '../../core/shape';

export function layout(dim: Dimension, ve: Float32Array, voidElev: number): Layout {
  const n = dim.w * dim.h;
  const liftPx = new Int16Array(n);
  let maxL = 0;
  for (let i = 0; i < n; i++) {
    liftPx[i] = dim.ground[i] === T.VOID ? liftOf(voidElev) : liftOf(ve[i]);
    if (dim.ground[i] !== T.VOID && liftPx[i] > maxL) maxL = liftPx[i];
  }
  const voidLiftPx = liftOf(voidElev);
  const top = maxL + 36;
  const lay: Layout = { W: dim.w * P, H: top + dim.h * P + (maxL - voidLiftPx) + 8, top, liftPx, voidLiftPx, maxLiftPx: maxL };
  shapeLayout(dim, lay, tileKinds(dim, liftPx), wallPatterns(dim));
  return lay;
}

export function variant(x: number, y: number, salt: number, n: number) {
  return Math.min(n - 1, Math.floor(hash2(x, y, salt) * n));
}

export interface StaticOut {
  inst: InstBuf;
  /** world positions (tiles; z = height) of wall torches and lit house windows */
  torches: [number, number, number][];
  windows: [number, number, number][];
}

export interface TileRect { x0: number; y0: number; x1: number; y1: number }

/** Sprite instances for the tiles in `rect` (inclusive-exclusive), in global painter order. */
export function buildStatic(dim: Dimension, lay: Layout, sheet: AssetSheet, seed: number, rect?: TileRect, out?: InstBuf): StaticOut {
  const { w, h, ground, deco } = dim;
  const rx0 = Math.max(0, rect?.x0 ?? 0), ry0 = Math.max(0, rect?.y0 ?? 0);
  const rx1 = Math.min(w, rect?.x1 ?? w), ry1 = Math.min(h, rect?.y1 ?? h);
  const { liftPx, top, voidLiftPx } = lay;
  const inst = out ?? new InstBuf();
  inst.n = 0;
  const torches: [number, number, number][] = [];
  const windows: [number, number, number][] = [];
  const fr = sheet.frames;
  const gAt = (x: number, y: number) => (x < 0 || y < 0 || x >= w || y >= h ? T.VOID : ground[y * w + x]);
  const lAt = (x: number, y: number) => (x < 0 || y < 0 || x >= w || y >= h ? voidLiftPx : liftPx[y * w + x]);
  const dAt = (x: number, y: number) => (x < 0 || y < 0 || x >= w || y >= h ? 0 : deco[y * w + x]);
  const under = dim.kind === 'underworld' || dim.kind === 'interior';
  const get = (k: string) => fr.get(k);
  /** the ground whose face texture a wall under ground g shows: earth under anything that grows or is trodden */
  const faceGround = (g: number): number => tile(g).faceGround ?? g;
  const wallAtlas: Frame[][] = [];
  for (const id of GROUND_IDS) wallAtlas[id] = get('wall:' + faceGround(id)) ?? [];
  const flat = new FlatField(rx0, ry0, rx1, ry1, gAt, lAt);
  // corner textures in the sheet win; a sheet without them falls back to shader-drawn rims
  const art = fr.has('wm:round:0');
  const wallField: Field | undefined = lay.kind && lay.walls ? {w,h,lift: i=>liftPx[i],kind:i=>lay.kind![i],pat:lay.walls} : undefined;
  const contactFrame = (key: string) => art ? get(key)?.[0] : undefined;
  const contacts = new WallContacts(w,h,contactFrame('wb:1'),contactFrame('wc:1'),contactFrame('cliff-contact:1'));
  const faces = new InstBuf(), ranges = new Map<number,[number,number]>();
  // An edge just outside a chunk can paint its first row of flat ground.
  if (wallField) for (let y=Math.max(0,ry0-1); y<Math.min(h,ry1+1); y++) {
    for (let x=Math.max(0,rx0-1); x<Math.min(w,rx1+1); x++) {
      const i = y*w+x;
      if (!(lay.kind![i] & KIND.SLOPED)) continue;
      const frames = get('wall:'+faceGround(ground[i]));
      if (!frames || frames.length<4) continue;
      const start = faces.n, fit: [number,number] = lay.fits ? [lay.fits[2*i]/255,lay.fits[2*i+1]/255] : [1,1];
      drawWallTiles(faces,wallAtlas,ground,wallField,x,y,top+y*P,fit,contacts);
      ranges.set(i,[start,faces.n]);
    }
  }
  for (let y = ry0; y < ry1; y++) {
    for (let x = rx0; x < rx1; x++) {
      const i = y * w + x;
      const g = ground[i];
      if (g === T.VOID) continue;
      const L = liftPx[i];
      // (a flat grid: every tile is drawn in its own place, whatever its height)
      const px = x * P, py = top + y * P;
      const base = flat.base(x,y), gl = get('g:' + (g === T.FLOATSTONE ? T.CHASM : base));
      if (!gl) continue;
      const p = pal(g);
      const wallFrames = wallField && (lay.kind![i] & KIND.SLOPED) ? get('wall:'+faceGround(g)) : undefined;
      const sloped = !!wallFrames && wallFrames.length>=4;
      let flags=0;
      // (the void beside a map is not lower ground: no rim, no corner cut and no wall foot toward it)
      const lv = (xx: number, yy: number) => (gAt(xx, yy) === T.VOID ? L : lAt(xx, yy));
      const lN = lv(x, y - 1), lW = lv(x - 1, y), lE = lv(x + 1, y), lNW = lv(x - 1, y - 1), lNE = lv(x + 1, y - 1);
      if (!p.liquid && !sloped) {
        // raised edges: rims, outer corner cuts and inner corners from the 8-neighbourhood
        if (lN < L) flags |= FLAG.BEV_N;
        if (lW < L) flags |= FLAG.BEV_W;
        if (lE < L) flags |= FLAG.BEV_E;
        if (lN < L && lW < L && lNW < L) flags |= AUTO.CUT_NW;
        if (lN < L && lE < L && lNE < L) flags |= AUTO.CUT_NE;
        if (lN >= L && lW >= L && lNW < L) flags |= AUTO.IN_NW;
        if (lN >= L && lE >= L && lNE < L) flags |= AUTO.IN_NE;
        // contact skirting at the foot of higher ground (south faces of the row above, sides, corners)
        if (lN > L) flags |= AUTO.SK_N;
        if (lW > L) flags |= AUTO.SK_W;
        if (lE > L) flags |= AUTO.SK_E;
        if (lN <= L && lW <= L && lNW > L) flags |= AUTO.SK_NW;
        if (lN <= L && lE <= L && lNE > L) flags |= AUTO.SK_NE;
      }
      const f0 = gl[groundPhase(x,y,seed,gl.length)];
      // corner textures from the sheet (fallback: shader rims from the flags above)
      const lS = lv(x, y + 1), lSW = lv(x - 1, y + 1), lSE = lv(x + 1, y + 1);
      let topMaskF: Frame | null = null;
      let clip = 0;
      const rims: Frame[] = [];
      if (art && !p.liquid && !sloped) {
        const cut = (lN < L && lW < L && lNW < L ? 1 : 0) | (lN < L && lE < L && lNE < L ? 2 : 0) |
          (lS < L && lE < L && lSE < L ? 4 : 0) | (lS < L && lW < L && lSW < L ? 8 : 0);
        topMaskF = cut ? get(`wm:${tile(g).shape}:${cut}`)?.[0] ?? null : null;
        if (topMaskF) clip = cut | ((tile(g).shape === 'chamfer' ? 1 : tile(g).shape === 'rock' ? 2 : 0) << 4);
        const r = (k: string) => { const f = get(`w:${g}:${k}`)?.[0]; if (f) rims.push(f); };
        for (let c = 0; c < 4; c++) if (cut & (1 << c)) r('oc' + c);
        if (lN >= L && lW >= L && lNW < L) r('ic0');
        if (lN >= L && lE >= L && lNE < L) r('ic1');
        if (lS >= L && lE >= L && lSE < L) r('ic2');
        if (lS >= L && lW >= L && lSW < L) r('ic3');
        flags &= ~(FLAG.BEV_N | FLAG.BEV_W | FLAG.BEV_E | AUTO.CUT_NW | AUTO.CUT_NE | AUTO.IN_NW | AUTO.IN_NE | AUTO.SK_N | AUTO.SK_E | AUTO.SK_W | AUTO.SK_NW | AUTO.SK_NE);
      }
      let foot = 0, cliffFoot = 0, cap = 0;
      if (art && standOf(lay, i) === L) {
        for (const [direction, [dx,dy]] of [[0,-1],[1,0],[0,1],[-1,0]].entries()) {
          const nx = x + dx, ny = y + dy, j = ny * w + nx;
          if (gAt(nx,ny) === T.VOID) continue;
          const neighbor = standOf(lay,j);
          if (neighbor === L) continue;
          if (lay.kind && lay.fits && lay.walls && (contacts.diagonal.has(i) || contacts.diagonal.has(j))) {
            // Centre heights can straddle a diagonal although the shared cardinal edge is flat.
            const h = surfacePx(dim,liftPx,lay.kind,lay.fits,lay.walls,nx,ny,8-dx*7.875,8-dy*7.875);
            if (neighbor > L ? h <= L+1e-6 : h >= L-1e-6) continue;
          }
          if (neighbor > L) {
            foot |= 1 << direction;
            if (hasCliffStrata(gAt(nx, ny))) cliffFoot |= 1 << direction;
          }
          if (neighbor < L && !p.liquid) cap |= 1 << direction;
        }
      }
      const contact = (bits: number, cliff: boolean, fallback: string) =>
        (cliff ? get('cliff-contact:' + bits)?.[0] : undefined) ?? get(fallback + bits)?.[0];
      const bf = (foot || cap) ? contact(foot, cliffFoot === foot, 'wb:') : undefined;
      const cf = (foot || cap) ? contact(cap, hasCliffStrata(g), 'wc:') : undefined;
      const bevel = flags & (FLAG.BEV_N | FLAG.BEV_W | FLAG.BEV_E | AUTO.IN_NW | AUTO.IN_NE);
      inst.push(px, py, P, P, f0.x, f0.y, topMaskF?.x ?? -1, topMaskF?.y ?? (bevel ? tile(g).cornerR : 0),
        L/P, x, y, flags | (bf && cf ? AUTO.BASE : 0), bf?.x ?? 1, bf?.y ?? 1, cf?.x ?? 1, cf?.y ?? 1);
      contacts.ground(inst,x,y,L);
      for (const layer of flat.layers(x,y,base,(nx,ny) => gAt(nx,ny) !== T.VOID && lAt(nx,ny) === L)) {
        const frames = get('g:' + layer.ground);
        if (!frames) continue;
        const f = frames[groundPhase(x,y,seed,frames.length)], [mx,my] = materialMask(layer);
        for (const [under,wedges] of flat.substrates(x,y)) {
          if (my < 0 && tile(under).is !== 'floor') continue;
          const ul = get('g:' + under);
          if (!ul) continue;
          const u = ul[groundPhase(x,y,seed,ul.length)], liquid = tile(under).molten ? 2 : tile(under).liquid ? 1 : 0;
          const mask = mx - ((clip << 14) | (wedges << 20));
          inst.push(px,py,P,P,f.x,f.y,mask,my,L/P,x,y,flags | (bf && cf ? AUTO.BASE : 0),
            (bf?.x ?? 1)*1024+(u.x & 1023), (bf?.y ?? 1)*32+((u.x >> 10) | (liquid << 3)),
            (cf?.x ?? 1)*1024+(u.y & 1023), (cf?.y ?? 1)*8+(u.y >> 10));
          contacts.ground(inst,x,y,L);
        }
      }
      for (const rf of rims) inst.push(px, py, P, P, rf.x, rf.y, topMaskF ? topMaskF.x : -1, topMaskF ? topMaskF.y : 0, L / P, x, y, 0);
      if (g === T.FLOATSTONE) {
        let mask = 0;
        for (const [dir,[dx,dy]] of [[0,-1],[1,0],[0,1],[-1,0]].entries()) {
          const neighbor = tile(gAt(x+dx,y+dy));
          if ((neighbor.is === 'floor' || neighbor.wall) && lAt(x+dx,y+dy) === L) mask |= 1 << dir;
        }
        const topMask = get('floating-top')?.[mask], tops = get('g:'+g);
        if (topMask && tops?.length) {
          const f = tops[groundPhase(x,y,seed,tops.length)];
          inst.push(px,py,P,P,f.x,f.y,topMask.x,topMask.y,L/P,x,y,0,1,1,1,1);
        }
        const frame = get('floating-rock')?.[mask];
        if (frame) inst.push(px, py, P, P, frame.x, frame.y, -1, 0, L/P, x, y, 0);
      }
      // foam where a waterfall lands (the water tile north of this one is higher)
      if (tile(g).fallFoam && gAt(x, y - 1) === g && lAt(x, y - 1) > L) {
        const fm = get('fm:0');
        if (fm) {
          const mv = fm[variant(x, y, seed + 21, fm.length)];
          inst.push(px, py, P, P, mv.x, mv.y, -1, -1, L / P, x, y, FLAG.TINTALL, 1, 1, 1, 1);
        }
      }
      if (sloped && wallFrames && wallField) {
        if (lay.kind![i] & KIND.CUT) {
          // a tile cut at 45 degrees: the cut half is the lower ground beside it (land or water). It is
          // drawn as that neighbour's ground and counts as that neighbour's tile (its fog, its water).
          for (let c = 0; c < 4; c++) {
            const sx = c < 2 ? 1 : -1, sy = c === 1 || c === 2 ? 1 : -1;
            const la = lAt(x + sx, y), lb = lAt(x, y + sy), ga = gAt(x + sx, y), gb = gAt(x, y + sy);
            if (ga === T.VOID || gb === T.VOID || la >= L || lb >= L) continue;
            const [nx, ny, lg, ll] = la >= lb ? [x + sx, y, ga, la] : [x, y + sy, gb, lb];
            const lfs = get('g:' + lg), mk = get('dg:' + c);
            if (lfs && mk) { const f = lfs[groundPhase(x,y,seed,lfs.length)]; inst.push(px, py, P, P, f.x, f.y, mk[0].x, mk[0].y, ll / P, nx, ny, 0); contacts.ground(inst,x,y,ll); }
          }
        }
        const range = ranges.get(i);
        if (range) inst.append(faces.f.subarray(range[0]*FLOATS,range[1]*FLOATS));
      }
      // (no upright faces below a tile: in a flat grid a wall is the tiles it stands on)
    }
    // props of this row
    for (let x = rx0; x < rx1; x++) {
      const i = y * w + x;
      const d = deco[i];
      if (ground[i] === T.VOID) continue;
      const L = liftPx[i];
      // standing props are per-frame sprite instances (props.ts); only flat decals stay in the chunk
      if (d && prop(d)?.decal) {
        const dl = get('d:' + d);
        if (dl) inst.sprite(dl[variant(x, y, seed + d * 7, dl.length)], x, y, x, y, 0, top);
      }
      // bridge rails on plank tiles spanning water
      if (tile(ground[i]).bridge && dim.kind !== 'interior') {
        const wet = (xx: number, yy: number) => { const gg = gAt(xx, yy); return !!tile(gg).water || gg === T.VOID; };
        const ns = wet(x - 1, y) && wet(x + 1, y), ew = wet(x, y - 1) && wet(x, y + 1);
        const rl = ns || ew ? get(ns ? 'rail:ns' : 'rail:ew') : null;
        if (rl) inst.sprite(rl[0], x, y, x, y, 0, top);
      }
      // wall torches on south-facing interior walls
      if (torchAt(dim, x, y)) {
        const tl = get('torch');
        const LS = liftPx[i + w];
        if (tl) {
          const f = tl[0];
          inst.push(x * P - f.ox, top + y * P - f.oy, f.w, f.h, f.x, f.y, -1, -1, LS / P, x, y, AUTO.FIXTURE);
          torches.push([x + 0.5, y + 1.05, LS / P + 0.6]);
        }
      }
    }
  }
  return { inst, torches, windows };
}

/**
 * Does a torch hang on wall tile (x, y)? Indoors, on every fifth or so wall that faces south onto
 * open floor: not where something stands right in front of it (a pillar, a statue), which would hide
 * the torch and stand in its light.
 */
export function torchAt(dim: Dimension, x: number, y: number): boolean {
  const { w, h, ground } = dim, i = y * w + x;
  return dim.kind === 'interior' && isWallG(ground[i]) && y + 1 < h && !isWallG(ground[i + w]) && ground[i + w] !== T.VOID
    && !dim.solid[i + w] && (x * 7 + y * 3) % 5 === 0;
}

/** Wall torches and lit house windows of a whole dimension (world tiles), without building sprites. */
export function staticFeatures(dim: Dimension, lay: Layout): { torches: [number, number, number][]; windows: [number, number, number][] } {
  const { w, h, ground, deco } = dim;
  const torches: [number, number, number][] = [];
  const windows: [number, number, number][] = [];
  for (let y = 0; y < h; y++)
    for (let x = 0; x < w; x++) {
      const i = y * w + x;
      if (ground[i] === T.VOID) continue;
      if (isBuilding(deco[i])) {
        if (y + 1 < h && isBuilding(deco[i + w])) continue;
        if (x % 2 === 0) windows.push([x + 0.5, y + 1.1, lay.liftPx[i] / P + 0.4]);
      } else if (torchAt(dim, x, y)) {
        torches.push([x + 0.5, y + 1.05, lay.liftPx[i + w] / P + 0.6]);
      }
    }
  return { torches, windows };
}

// ---------------------------------------------------------------- objects

export function objectKey(o: MapObject, done: boolean, sheet: AssetSheet, dim?: Dimension): string | null {
  const side = o.dir === 'e' || o.dir === 'w';
  let k: string | null = null;
  switch (o.kind) {
    case 'chest': k = 'o:chest'; break;
    case 'npc': k = 'o:npc'; break;
    case 'boss': k = 'o:boss'; break;
    case 'start': k = 'o:start'; break;
    case 'ledge': k = 'o:ledge:' + (o.dir || 's'); break;
    case 'source': {
      const s = `${o.style || ''} ${o.icon || ''} ${o.label || ''} ${o.sourceId || ''}`.toLowerCase();
      k = /pot|jar|urn|vase/.test(s) ? 'o:src:pot' : /grass|bush|tuft/.test(s) ? 'o:src:grass' : 'o:src:flower';
      break;
    }
    case 'stairs':
    case 'entrance': {
      const st = o.kind === 'stairs' && !(o.style || '').startsWith('stairs') ? 'stairs-down' : o.style || 'house';
      k = 'o:ent:' + st;
      if (st === 'dock') k += ':' + (o.dir || 's');
      if (!sheet.frames.has(k)) k = 'o:ent:house';
      break;
    }
    case 'gate': {
      const g = o.gate || 'open';
      if (g === 'open') {
        // open archway: lintel, with jambs where the wall continues beside it
        if (!dim) return null;
        const wall = (x: number, y: number) => x >= 0 && y >= 0 && x < dim.w && y < dim.h && isWallG(dim.ground[y * dim.w + x]);
        const a = side ? wall(o.x, o.y - 1) : wall(o.x - 1, o.y), b = side ? wall(o.x, o.y + 1) : wall(o.x + 1, o.y);
        k = 'o:arch:' + ((a ? 1 : 0) | (b ? 2 : 0));
        if (side && sheet.frames.has(k + ':side')) k += ':side';
        return sheet.frames.has(k) ? k : null;
      }
      if ((g as string) === 'waterfall') k = 'o:wf:' + (o.dir || 's') + (o.style === 'ladder' ? ':ladder' : '');
      else if (g === 'ledge') k = 'o:ledge:' + (o.dir || 's');
      else if (g === 'guard') k = 'o:guard';
      else if (g === 'stairs') k = 'o:ent:stairs-down';
      else k = 'o:gate:' + g;
      break;
    }
  }
  if (!k) return null;
  if (done && sheet.frames.has(k + ':done')) k += ':done';
  if (side && sheet.frames.has(k + ':side')) k += ':side';
  return sheet.frames.has(k) ? k : null;
}

/** Entrance styles drawn into the wall behind them (house front / cliff face). */
export function wallStyle(o: MapObject, key: string): boolean {
  if (key.endsWith(':side') || key.startsWith('o:arch:')) return false;
  if (o.kind === 'gate') return o.gate === 'cracked';
  return key.startsWith('o:ent:') && !/stairs|beanstalk|exit|launch-flower/.test(key);
}
