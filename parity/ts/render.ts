// Parity stages for the CPU side of demo/src/render (the Rust side is rust/crates/cli/src/render_stages.rs,
// which must build the same inputs the same way). Per gen case they run on the world (and per dimension
// of it); the sheet is the TS bake at scale 1 (the Rust side reads the kept one: golden in).
//  render.graphics  normalizeGraphics/gfx over the defaults and random raw objects; palette, pin colours,
//                   hash2/smoothstep/hexRgb/shade (one case, render/graphics)
//  render.lights    sunAt for hours 0..24 step 0.25 (case render/sun); per world: moodFor, staticLights,
//                   objectLights and LightGrid queries per dim
//  render.overview  atlas colours and buildOverview (lit, with the sloped sides) per dim
//  render.water     computeWater per dim
//  render.props     buildPropGrid, forProps over rects, propLook for every prop (main sheet and a synthetic frame set)
//  render.objects   pinColor/pinRank, objectKey (done or not, with and without the dim) and wallStyle per object
//  render.particles emit/update over two views per dim, Math.random a seeded Rng
//  render.terrain   computeVe/computeOwner/buildDimRender, the outline, wallPatterns (and setWallShape),
//                   tileKinds, tileFits, surfacePx samples per dim
//  render.compose   layout, staticFeatures, buildStatic over every chunk rect (and an odd one) on a fresh
//                   copy of the sheet, with the wall sprites it bakes (frames and texels)
import { Rng, childSeed, hashStr } from '../../demo/src/core/rng';
import type { Dimension, MapObject, World } from '../../demo/src/core/types';
import { GROUND_IDS } from '../../demo/src/content';
import { GRAPHICS_DEFS, defaultGraphics, gfx, normalizeGraphics } from '../../demo/src/render/graphics';
import { OBJ_COL, pal } from '../../demo/src/render/palette';
import { hash2, hexRgb, shade, smoothstep } from '../../demo/src/render/util';
import { npcColor, pinColor, pinRank } from '../../demo/src/render/objects';
import { buildOverview, overviewPx } from '../../demo/src/render/overview';
import { buildDimRender, buildOutline, computeOwner, computeVe, setWallShape, surfacePx, tileFits, tileKinds, wallPatterns, KIND } from '../../demo/src/render/terrain';
import { computeWater } from '../../demo/src/render/water';
import { buildPropGrid, forProps, propLook } from '../../demo/src/render/props';
import { Particles } from '../../demo/src/render/particles';
import { LightGrid, moodFor, objectLights, staticLights, sunAt } from '../../demo/src/render/lit/lights';
import { buildStatic, layout, objectKey, staticFeatures, wallStyle } from '../../demo/src/render/lit/compose';
import { LitRenderer } from '../../demo/src/render/lit/renderer';
import { bakeAtlas } from '../../demo/src/render/bake/index';
import type { AssetSheet, Frame } from '../../demo/src/render/bake/sheet';
import { TILE_PX } from '../../demo/src/render/bake/sheet';

type Emit = (stage: string, value: unknown) => void;

// ---------------------------------------------------------------- global cases

function rawGraphics(i: number): unknown {
  if (i === 0) return null;
  if (i === 1) return {};
  if (i === 2) return defaultGraphics();
  const r = new Rng(childSeed(778, 'graphics' + i));
  const o: Record<string, unknown> = {};
  for (const d of GRAPHICS_DEFS) {
    const min = d.min ?? 0, max = d.max ?? 1;
    switch (r.int(10)) {
      case 0: break;
      case 1: o[d.key] = min + r.next() * (max - min); break;
      case 2: o[d.key] = (r.next() - 0.5) * 4000; break;
      case 3: o[d.key] = r.chance(0.5); break;
      case 4: o[d.key] = 'x'; break;
      case 5: o[d.key] = null; break;
      case 6: o[d.key] = r.chance(0.5) ? NaN : -Infinity; break;
      case 7: o[d.key] = r.range(min - 5, max + 5); break;
      case 8: o[d.key] = min + r.int(Math.round((max - min) * 2) + 1) / 2; break;
      case 9: o[d.key] = d.options ? r.pick(d.options).value : r.pick(['filmic', 'off', '8', 'subtle']); break;
    }
  }
  return o;
}

export function graphicsDump(): unknown {
  const cases = [];
  for (let i = 0; i < 200; i++) {
    const input = rawGraphics(i);
    const out = normalizeGraphics(input as never);
    cases.push({ input, out, gfx: gfx(out) });
  }
  const r = new Rng(4343);
  const hashes: number[] = [];
  for (let i = 0; i < 2000; i++) hashes.push(hash2((r.next() - 0.5) * 2e5, Math.floor((r.next() - 0.5) * 1e4), i % 7 === 0 ? (r.next() - 0.5) * 1e12 : i));
  const steps: number[] = [];
  for (let i = 0; i < 200; i++) steps.push(smoothstep(-0.2, 0.7, (r.next() - 0.3) * 2), smoothstep(1, 1, r.next()));
  const hexes = ['#fff', '#000000', '#7fd1ff', 'c9a3ff', '#12', '#zzzzzz', '#abcdef12', '', '#1a2b3c', '##123456'];
  return {
    defaults: defaultGraphics(), cases, hashes, steps,
    pal: Array.from({ length: 24 }, (_, g) => { const p = pal(g); return [p.prio, !!p.liquid]; }),
    objCol: OBJ_COL,
    hex: hexes.map((h) => hexRgb(h)),
    shade: hexes.flatMap((h) => [shade(h, 0.65), shade(h, 0.2, 0.9), shade(h, -0.45), shade(h, -1, 0.0625), shade(h, 1.5, 0.12345)]),
  };
}

export function sunDump(): unknown {
  const out = [];
  for (let k = 0; k <= 96; k++) out.push(sunAt(k * 0.25));
  out.push(sunAt(-3.3), sunAt(31.7));
  return out;
}

// ---------------------------------------------------------------- kept inputs

/** A canonical dump (canon.ts) back to the value: typed arrays, maps and sets; big arrays from `bigDir`. */
export function decode(v: unknown, bigDir: string, read: (f: string) => Uint8Array): unknown {
  if (Array.isArray(v)) return v.map((x) => decode(x, bigDir, read));
  if (v === null || typeof v !== 'object') return v;
  const o = v as Record<string, unknown>;
  if ('$ta' in o) {
    const bytes = 'b64' in o ? new Uint8Array(Buffer.from(o.b64 as string, 'base64')) : read(`${bigDir}/${o.sha256}.bin`);
    const C = { u8: Uint8Array, u8c: Uint8ClampedArray, i8: Int8Array, u16: Uint16Array, i16: Int16Array, u32: Uint32Array, i32: Int32Array, f32: Float32Array, f64: Float64Array }[o.$ta as string]!;
    const buf = bytes.slice().buffer;
    return new C(buf, 0, o.n as number);
  }
  if ('$map' in o) return new Map((o.$map as [unknown, unknown][]).map(([k, x]) => [decode(k, bigDir, read), decode(x, bigDir, read)]));
  if ('$set' in o) return new Set((o.$set as unknown[]).map((x) => decode(x, bigDir, read)));
  return Object.fromEntries(Object.entries(o).map(([k, x]) => [k, decode(x, bigDir, read)]));
}

/** a copy of a sheet that wall sprites can be baked into without touching the original */
function cloneSheet(s: AssetSheet): AssetSheet {
  return {
    ...s, albedo: s.albedo.slice(), normal: s.normal.slice(), emissive: s.emissive.slice(), top: s.top.slice(),
    frames: new Map([...s.frames].map(([k, l]) => [k, l.map((f) => ({ ...f }))])), anims: new Map(s.anims),
    cursor: s.cursor && { ...s.cursor }, dirty: [], version: s.version, spareStart: s.spareStart && { ...s.spareStart },
  };
}

/** `(h * 31 + code unit) | 0` over a key */
function keyHash(k: string): number {
  let h = 0;
  for (let i = 0; i < k.length; i++) h = (h * 31 + k.charCodeAt(i)) | 0;
  return Math.abs(h);
}
/** a frame set made up from the keys (the same on both sides): what the logic picks, not what is baked */
function synthFrames(): AssetSheet {
  const list = (k: string): Frame[] => {
    const h = keyHash(k);
    return Array.from({ length: 1 + (h % 3) }, (_, j) => ({ x: (h % 1000) + j, y: j * 16, w: 16, h: 16 + (h % 5), ox: h % 7, oy: h % 11, s: 1, ty: h % 4 }));
  };
  return { frames: { get: (k: string) => (keyHash(k) % 5 ? list(k) : undefined), has: (k: string) => keyHash(k) % 5 !== 0 } } as unknown as AssetSheet;
}

// ---------------------------------------------------------------- per world

function terrainDim(world: World, dim: Dimension): unknown {
  const seed = hashStr(world.seed + ':' + dim.id);
  const ve = computeVe(dim);
  const dr = buildDimRender(dim, seed);
  const { dim: _d, ...meta } = dr;
  const lay = layout(dim, ve.ve, ve.voidElev);
  const kind = tileKinds(dim, lay.liftPx);
  const walls = wallPatterns(dim);
  const fits = tileFits(dim, lay.liftPx, kind, walls);
  const surf: number[] = [];
  const pts = [[8, 8], [0.5, 0.5], [15.5, 15.5], [2, 13], [13, 2], [8, 0.25], [8, 15.75]];
  for (let i = 0; i < dim.w * dim.h; i++) {
    if (!(kind[i] & KIND.SLOPED)) continue;
    const [px, py] = pts[i % pts.length];
    surf.push(i, surfacePx(dim, lay.liftPx, kind, fits, walls, i % dim.w, (i / dim.w) | 0, px, py));
  }
  const changed = [setWallShape({ room: 20, south: 24, north: 8, side: 12, lip: 2.5 }), setWallShape({ room: 20, south: 24, north: 8, side: 12, lip: 2.5 })];
  const other = wallPatterns(dim);
  changed.push(setWallShape({ room: 32, south: 32, north: 16, side: 16, lip: 1.5 }));
  const outline = recordOutline(dim);
  return { ve, owner: computeOwner(dim), meta, walls, other, changed, kind, fits, surf, outline };
}

/** buildOutline draws into a Path2D: record its moveTo/lineTo pairs */
function recordOutline(dim: Dimension): number[] {
  const segs: number[] = [];
  const g = globalThis as unknown as { Path2D: unknown };
  const had = g.Path2D;
  g.Path2D = class { moveTo(x: number, y: number) { segs.push(x, y); } lineTo(x: number, y: number) { segs.push(x, y); } };
  try { buildOutline(dim); } finally { g.Path2D = had; }
  return segs;
}

function overviewDim(dim: Dimension, sheet: AssetSheet): unknown {
  const ve = computeVe(dim);
  const lay = layout(dim, ve.ve, ve.voidElev);
  const n = dim.w * dim.h;
  const lift = new Float32Array(n);
  for (let i = 0; i < n; i++) lift[i] = lay.liftPx[i] / TILE_PX;
  const under = dim.kind === 'underworld' || dim.kind === 'interior';
  const opx = overviewPx(dim.w, Math.ceil(lay.H / TILE_PX), 4096);
  const col = (LitRenderer.prototype as unknown as { atlasColors: (u: boolean) => never }).atlasColors.call({ sheet }, under);
  const ov = buildOverview(dim, lift, lay.voidLiftPx / TILE_PX, lay.top / TILE_PX, (lay.H - lay.top) / TILE_PX - dim.h, opx, col, true,
    { liftPx: lay.liftPx, kind: lay.kind!, fits: lay.fits!, walls: lay.walls! });
  const { ms: _ms, ...rest } = ov;
  const c = col as unknown as { ground(g: number): unknown; face(g: number): unknown; deco(d: number, g: number): unknown };
  const pairs = new Set<number>();
  for (let i = 0; i < n; i++) if (dim.deco[i]) pairs.add(dim.deco[i] * 256 + dim.ground[i]);
  return {
    ov: rest, ground: GROUND_IDS.map((g) => c.ground(g)), face: GROUND_IDS.map((g) => c.face(g)),
    deco: [...pairs].map((k) => [k, c.deco(k >> 8, k & 255)]),
  };
}

function propsDim(world: World, dim: Dimension, sheet: AssetSheet): unknown {
  const seed = hashStr(world.seed);
  const g = buildPropGrid(dim);
  const synth = synthFrames();
  const looks: unknown[] = [];
  forProps(g, dim, 0, 0, dim.w - 1, dim.h - 1, (i) => looks.push(i, propLook(dim, g, i, sheet, seed), propLook(dim, g, i, synth, seed + 1)));
  const rects = [[-3, -3, 10, 7], [dim.w / 3, dim.h / 4, dim.w / 2 + 5.5, dim.h - 1], [40, 40, 39, 80]];
  const inRects = rects.map(([x0, y0, x1, y1]) => { const l: number[] = []; forProps(g, dim, x0, y0, x1, y1, (i) => l.push(i)); return l; });
  return { g, looks, inRects };
}

function objectsDim(dim: Dimension, sheet: AssetSheet): unknown {
  const synth = synthFrames();
  return dim.objects.map((o) => {
    const keys = [objectKey(o, false, sheet, dim), objectKey(o, true, sheet, dim), objectKey(o, false, synth, dim), objectKey(o, true, synth, dim), objectKey(o, true, synth)];
    return [pinColor(o), pinRank(o), npcColor(o), keys, keys.map((k) => (k ? wallStyle(o, k) : null))];
  });
}

function lightsDim(world: World, dim: Dimension, sheet: AssetSheet): unknown {
  const ve = computeVe(dim);
  const lay = layout(dim, ve.ve, ve.voidElev);
  const feats = staticFeatures(dim, lay);
  const lights = staticLights(dim, lay, feats, sheet, hashStr(world.seed));
  const objs = dim.objects.map((o: MapObject, k) => ({
    o, done: k % 3 === 1, z: lay.liftPx[o.y * dim.w + o.x] / TILE_PX,
    alpha: k % 4 === 2 ? 0.25 + (k % 7) / 10 : undefined, at: k % 5 === 3 ? { x: o.x + 0.3, y: o.y - 0.6 } : undefined,
  }));
  const grid = new LightGrid(lights);
  const queries = [[0, 0, dim.w, dim.h], [-20, -20, 5, 5], [dim.w / 2, dim.h / 3, dim.w / 2 + 12, dim.h / 3 + 9]].map(([x0, y0, x1, y1]) => {
    const ids: string[] = [];
    grid.query(x0, y0, x1, y1, (l) => ids.push(l.id!));
    return ids;
  });
  return { mood: moodFor(world, dim), moodAlone: moodFor(null, dim), feats, lights, obj: objectLights(objs), objNight: objectLights(objs, 0.7), queries };
}

function particlesDim(world: World, dim: Dimension): unknown {
  const dr = buildDimRender(dim, hashStr(world.seed + ':' + dim.id));
  const rng = new Rng(childSeed(hashStr(world.seed), 'particles:' + dim.id));
  const was = Math.random;
  Math.random = () => rng.next();
  const out: unknown[] = [];
  try {
    for (const [vx0, vy0, vx1, vy1, density] of [[0, 0, dim.w * 0.5, dim.h * 0.5, 1], [-5, -5, 20, 15, 1.6], [dim.w - 30, dim.h - 20, dim.w + 4, dim.h + 3, 0.5]]) {
      const p = new Particles();
      p.density = density;
      const counts: number[] = [];
      let t = 0;
      for (let step = 0; step < 90; step++) {
        const dt = step % 9 === 4 ? 0.1 : 1 / 30;
        p.emit(dr, vx0, vy0, vx1, vy1, dt);
        t += dt;
        p.update(dt, t);
        counts.push(p.list.length);
      }
      out.push(counts, p.list);
    }
  } finally {
    Math.random = was;
  }
  return out;
}

/** chunk rects of 48 tiles, then one that hangs over the map's corner */
function rectsOf(dim: Dimension): { x0: number; y0: number; x1: number; y1: number }[] {
  const out = [];
  for (let y = 0; y < dim.h; y += 48) for (let x = 0; x < dim.w; x += 48) out.push({ x0: x, y0: y, x1: x + 48, y1: y + 48 });
  out.push({ x0: -5, y0: -3, x1: 7, y1: 9 });
  return out;
}

function composeDim(world: World, dim: Dimension, base: AssetSheet): unknown {
  const ve = computeVe(dim);
  const lay = layout(dim, ve.ve, ve.voidElev);
  const sheet = cloneSheet(base);
  const seed = hashStr(world.seed);
  const chunks = rectsOf(dim).map((r) => {
    const s = buildStatic(dim, lay, sheet, seed, r);
    return { n: s.inst.n, f: s.inst.f.slice(0, s.inst.n * 16), torches: s.torches, windows: s.windows };
  });
  // the wall sprites baked into the sheet, and their texels
  const wl = [...sheet.frames].filter(([k]) => k.startsWith('wl:'));
  const texels = (layer: Uint8Array | Uint8ClampedArray, per: number) => {
    const parts: number[] = [];
    for (const [, l] of wl) for (const f of l) for (let y = 0; y < f.h * f.s; y++) for (let x = 0; x < f.w * f.s; x++)
      for (let c = 0; c < per; c++) parts.push(layer[((f.y + y) * sheet.w + f.x + x) * per + c]);
    return new Uint8Array(parts);
  };
  return {
    lay, feats: staticFeatures(dim, lay), chunks, wl: new Map(wl), cursor: sheet.cursor,
    alb: texels(sheet.albedo, 4), nrm: texels(sheet.normal, 4), emi: texels(sheet.emissive, 4), top: texels(sheet.top, 2),
  };
}

export function waterDim(dim: Dimension): unknown {
  return computeWater(dim, computeVe(dim).ve);
}

/** every render.* stage of one world, one dump per stage per dimension (`render.<stage>#<dim index>`) */
export function renderWorld(world: World, sheet: AssetSheet, emit: Emit): void {
  world.dims.forEach((dim, k) => {
    const s = (name: string, v: () => unknown) => emit(`render.${name}#${k}`, v());
    s('terrain', () => terrainDim(world, dim));
    s('water', () => waterDim(dim));
    s('overview', () => overviewDim(dim, sheet));
    s('props', () => propsDim(world, dim, sheet));
    s('objects', () => objectsDim(dim, sheet));
    s('lights', () => lightsDim(world, dim, sheet));
    s('particles', () => particlesDim(world, dim));
    s('compose', () => composeDim(world, dim, sheet));
  });
}

export const renderSheet = (): AssetSheet => bakeAtlas(1);
