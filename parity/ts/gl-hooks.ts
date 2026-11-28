// Bundled into the capture page (parity/ts/gl-capture.mjs) beside an instrumented copy of the TS
// renderer: records every call the page makes on LitRenderer (one event each, with its GL calls as
// gl-rec.js writes them down), and every result the renderer takes from another module while it runs
// (`__S.r(name, thunk)`, patched into renderer.ts at each such call). Those results are the golden
// inputs the Rust renderer replays through its `FrameSources`.
import { canon } from './canon';

type Rec = { label: string; n: number; sha: string; text: string };
interface GlRec { begin(l: string): void; end(): Rec; pixels(gl: WebGL2RenderingContext): string; sha256(b: Uint8Array): string }
const glrec = () => (window as unknown as { __glrec: GlRec }).__glrec;

/** golden input lines (JSON text), drained by the harness */
const lines: string[] = [];
/** big typed arrays: sha -> base64, drained by the harness */
const bigs = new Map<string, string>();
const seenBig = new Set<string>();
const blobs = new Set<string>();

function b64(u8: Uint8Array): string {
  let s = '';
  for (let i = 0; i < u8.length; i += 0x8000) s += String.fromCharCode.apply(null, Array.from(u8.subarray(i, i + 0x8000)));
  return btoa(s);
}
(window as unknown as Record<string, unknown>).__b64 = b64;
const big = (sha: string, bytes: Uint8Array) => {
  if (seenBig.has(sha)) return;
  seenBig.add(sha);
  bigs.set(sha, b64(bytes));
};
const enc = (v: unknown) => canon(v, big);
/** a value stored once, referred to by its hash */
function blob(text: string): string {
  const sha = glrec().sha256(new TextEncoder().encode(text));
  if (!blobs.has(sha)) { blobs.add(sha); lines.push(`{"k":"blob","sha":"${sha}","v":${text}}`); }
  return sha;
}

// ---------------------------------------------------------------- object identity
const keys = new WeakMap<object, number>();
let nextKey = 0;
function dimKey(d: { id: string; kind: string; w: number; h: number; ground: Uint8Array }): number {
  let k = keys.get(d);
  if (k === undefined) {
    keys.set(d, (k = nextKey++));
    lines.push(`{"k":"dim","key":${k},"v":${enc({ id: d.id, kind: d.kind, w: d.w, h: d.h, ground: d.ground })}}`);
  }
  return k;
}
function metaKey(m: { ve: Float32Array; voidElev: number }): number {
  let k = keys.get(m);
  if (k === undefined) {
    keys.set(m, (k = nextKey++));
    lines.push(`{"k":"meta","key":${k},"v":${enc({ ve: m.ve, voidElev: m.voidElev })}}`);
  }
  return k;
}

// ---------------------------------------------------------------- source results
let src: string[] | null = null;
type Rect = { x: number; y: number; w: number; h: number };
const sub = (a: ArrayLike<number> & { buffer: ArrayBufferLike }, W: number, r: Rect, bpp: number) => {
  const out = new Uint8Array(r.w * r.h * bpp), all = new Uint8Array(a.buffer);
  for (let y = 0; y < r.h; y++) out.set(all.subarray(((r.y + y) * W + r.x) * bpp, ((r.y + y) * W + r.x + r.w) * bpp), y * r.w * bpp);
  return out;
};
const ids = new WeakMap<object, number>();
let nextId = 1;
const idOf = (o: object) => { let i = ids.get(o); if (i === undefined) ids.set(o, (i = nextId++)); return i; };
type Layers = { w: number; albedo: Uint8ClampedArray; normal: Uint8ClampedArray; emissive: Uint8ClampedArray; top: Uint8Array };

export const __S = {
  /** run a call into another module and record its result (as `encode` puts it) */
  r<T>(name: string, thunk: () => T, encode: (v: T) => unknown = (v) => v): T {
    const v = thunk();
    if (src) src.push(`[${JSON.stringify(name)},${enc(encode(v) ?? null)}]`);
    return v;
  },
  none: () => null,
  /** what the renderer reads of an overview */
  overview: (o: { opx: number; w: number; h: number; topT: number; alb: Uint8Array; nrm: Uint8Array | null; emi: Uint8Array | null; tid: Uint8Array | null }) =>
    ({ opx: o.opx, w: o.w, h: o.h, topT: o.topT, alb: o.alb, nrm: o.nrm, emi: o.emi, tid: o.tid }),
  inst: (b: { f: Float32Array; n: number }) => ({ n: b.n, f: b.f.slice(0, b.n * 16) }),
  atlas: (s: Layers & { h: number }) => ({ id: idOf(s), w: s.w, h: s.h, albedo: s.albedo, normal: s.normal, emissive: s.emissive, top: s.top }),
  charInfo: (c: { w: number; h: number }) => ({ id: idOf(c), w: c.w, h: c.h }),
  sheetInfo: (s: { w: number; h: number; scale: number }) => ({ id: idOf(s), w: s.w, h: s.h, scale: s.scale }),
  /** dirty rects, each with its texels in every layer (the golden source patches its copy with them) */
  dirty: (d: Rect[] | undefined, s: Layers) => (d ?? []).map((r) => ({
    x: r.x, y: r.y, w: r.w, h: r.h, alb: sub(s.albedo, s.w, r, 4), nrm: sub(s.normal, s.w, r, 4), emi: sub(s.emissive, s.w, r, 4), top: sub(s.top, s.w, r, 2),
  })),
  uploads: (up: { x: number; y: number; sprite: { w: number; h: number; alb: Uint8ClampedArray; nrm: Uint8ClampedArray; emi: Uint8ClampedArray; top: Uint8Array } }[]) =>
    up.map(({ x, y, sprite: s }) => ({ x, y, w: s.w, h: s.h, alb: s.alb, nrm: s.nrm, emi: s.emi, top: s.top })),
};
(window as unknown as Record<string, unknown>).__S = __S;

// ---------------------------------------------------------------- renderer API events
let depth = 0;
let evIndex = 0;
let pixelsNext = false;
type Frame = Record<string, unknown> & {
  dim: never; meta: never; ghost: { dim: never; meta: never } | null; objs: { o: unknown; done: boolean; attach: boolean; alpha: number }[];
  particles: { list: Record<string, unknown>[] } | null;
};
function frameArgs(f: Frame) {
  return {
    ...f,
    dim: dimKey(f.dim), meta: metaKey(f.meta),
    ghost: f.ghost ? { dim: dimKey(f.ghost.dim), meta: metaKey(f.ghost.meta) } : null,
    objs: f.objs.map(({ o, done, attach, alpha }) => ({ o, done, attach, alpha })),
    particles: f.particles ? { list: f.particles.list.map(({ k, x, y, life, max, size, col, ph }) => ({ k, x, y, life, max, size, col, ph })) } : null,
  };
}
const ARGS: Record<string, (a: unknown[]) => unknown> = {
  create: () => ({}),
  // (the world itself too: the Rust engine's sources need the dimensions the Rust generator does not make, the scenes)
  setWorld: (a) => ({ seed: a[1], world: a[0] }),
  setResolution: (a) => ({ px: a[0] }),
  resetTerrain: () => ({}),
  setMask: (a) => {
    const d = a[0] as { w: number; h: number }, fog = a[2] as (i: number) => boolean, fresh = a[3] as (i: number) => boolean;
    const n = d.w * d.h, F = new Uint8Array(n), R = new Uint8Array(n);
    for (let i = 0; i < n; i++) { F[i] = fog(i) ? 1 : 0; R[i] = fresh(i) ? 1 : 0; }
    return { dim: dimKey(a[0] as never), meta: metaKey(a[1] as never), fog: F, fresh: R };
  },
  render: (a) => ({ f: frameArgs(a[0] as Frame) }),
  destroy: () => ({}),
};

function event<T>(ev: string, args: unknown[], gl: () => WebGL2RenderingContext | null, run: () => T): T {
  if (depth) return run();
  const argText = blob(enc(ARGS[ev](args)));
  const now = performance.now();
  depth++;
  src = [];
  glrec().begin(ev);
  let r: T;
  try { r = run(); } finally {
    depth--;
  }
  const rec = glrec().end();
  const ctx = gl();
  const px = ev === 'render' && pixelsNext && ctx ? glrec().pixels(ctx) : null;
  if (px) pixelsNext = false;
  const s = blob(`[${src.join(',')}]`);
  src = null;
  lines.push(JSON.stringify({ k: 'ev', i: evIndex++, ev, now, a: argText, src: s, gl: rec.sha, n: rec.n, pixels: px }));
  calls.push({ i: evIndex - 1, label: ev, sha: rec.sha, n: rec.n, text: rec.text, pixels: px });
  return r;
}
const calls: { i: number; label: string; sha: string; n: number; text: string; pixels: string | null }[] = [];

export function wrapRenderer(C: { create: (c: HTMLCanvasElement) => unknown; prototype: Record<string, unknown> }) {
  const create = C.create;
  C.create = (canvas: HTMLCanvasElement) => {
    let r: { gl: WebGL2RenderingContext } | null = null;
    return event('create', [], () => r?.gl ?? null, () => (r = create.call(C, canvas) as never));
  };
  for (const m of ['setWorld', 'setResolution', 'resetTerrain', 'setMask', 'render', 'destroy']) {
    const f = C.prototype[m] as (...a: unknown[]) => unknown;
    C.prototype[m] = function (this: { gl: WebGL2RenderingContext }, ...a: unknown[]) {
      return event(m, a, () => this.gl, () => f.apply(this, a));
    };
  }
}

(window as unknown as Record<string, unknown>).__glcap = {
  /** hash the pixels of the next rendered frame */
  pixelsNext: () => { pixelsNext = true; },
  drain: () => { const b = [...bigs.entries()]; bigs.clear(); return { lines: lines.splice(0), bigs: b, calls: calls.splice(0) }; },
};
