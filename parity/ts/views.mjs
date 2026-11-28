// The fixed views the renderer is checked on (shared by render-check.mjs and gl-capture.mjs): a
// deterministic page (fake clock, seeded Math.random, no particles, no creature animation), the
// views where every ground and prop can be seen, and the hand-drawn scenes.
import { createRequire } from 'node:module';
import { execSync } from 'node:child_process';
import { resolve } from 'node:path';

const require = createRequire(import.meta.url);
export function playwright() {
  try { return require('playwright'); } catch { return require(resolve(execSync('npm root -g').toString().trim(), 'playwright')); }
}

export const LAUNCH = { args: ['--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader'] };
export const CONTEXT = { viewport: { width: 1100, height: 760 }, deviceScaleFactor: 1, reducedMotion: 'reduce' };

/** init script: seeded Math.random and a clock that only moves when told to (window.__clock) */
export const deterministic = () => {
  // seeded Math.random (mulberry32)
  let s = 0x9e3779b9;
  Math.random = () => { s |= 0; s = (s + 0x6d2b79f5) | 0; let t = Math.imul(s ^ (s >>> 15), 1 | s); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
  // a clock that only moves when told to: a fixed step per displayed frame, for a given number of
  // frames. Every callback of one frame sees the same time, however many there are (the page's own
  // loop, and anything else that asks for a frame), so the time a picture is taken at never depends
  // on how fast the machine is.
  let now = 1000, budget = 0, frames = 0, lastTs = -1;
  const raf = window.requestAnimationFrame.bind(window);
  performance.now = () => now;
  Date.now = () => 1.7e12 + Math.floor(now);
  window.requestAnimationFrame = (cb) => raf((ts) => {
    if (ts !== lastTs) { lastTs = ts; if (budget > 0) { now += 1000 / 60; budget--; } frames++; }
    cb(now);
  });
  window.__clock = { run: (n) => { budget = n; }, idle: () => budget === 0, frames: () => frames };
  try { localStorage.setItem('poosheen-worldgen-graphics', JSON.stringify({ particles: 0, animation: false })); } catch { /* */ }
};

/** the views: where every ground and every prop can be seen, plus the places the request names */
export const planViews = (page) => page.evaluate(() => {
  const w = window.poosheen.world();
  const T = { VOID: 0, WATER: 6, DEEP: 7, WALL: 9, CAVEWALL: 11, PLANK: 15 };
  const views = [];
  const v = (name, dim, x, y, s, h = 10) => views.push({ name, dim, x, y, s, h });
  const byKind = (k) => w.dims.filter((d) => d.kind === k);
  for (const d of w.dims.filter((d) => d.kind !== 'interior')) {
    v(`${d.kind}-far`, d.id, d.w / 2, d.h / 2, 3);
    v(`${d.kind}-mid`, d.id, d.w / 2, d.h / 2, 12);
    const st = d.objects.find((o) => o.kind === 'start') ?? d.objects[0];
    if (st) { v(`${d.kind}-obj`, d.id, st.x, st.y, 40); v(`${d.kind}-obj-night`, d.id, st.x, st.y, 24, 22); }
  }
  // grounds and props: the first tile of each, in the dims' order
  const seenG = new Set(), seenD = new Set();
  for (const d of w.dims)
    for (let i = 0; i < d.w * d.h; i++) {
      const g = d.ground[i], p = d.deco[i], x = i % d.w, y = (i / d.w) | 0;
      if (!seenG.has(g) && g !== T.VOID) { seenG.add(g); v(`ground-${g}`, d.id, x, y, 40); }
      if (p && !seenD.has(p)) { seenD.add(p); v(`prop-${p}`, d.id, x, y, 48); }
    }
  // shores, cliffs, falls: a water tile beside land; a tile with a step of 2+ levels below it
  const ow = byKind('overworld')[0];
  if (ow) {
    let shore = -1, cliff = -1, fall = -1;
    for (let i = ow.w; i < ow.w * (ow.h - 1); i++) {
      const g = ow.ground[i];
      if (shore < 0 && g === T.WATER && ow.ground[i - 1] !== T.WATER && ow.ground[i - 1] !== T.DEEP && ow.ground[i - 1] !== T.VOID) shore = i;
      if (cliff < 0 && g !== T.VOID && ow.ground[i + ow.w] !== T.VOID && ow.elev[i] - ow.elev[i + ow.w] >= 2) cliff = i;
      if (fall < 0 && g === T.WATER && ow.ground[i - ow.w] === T.WATER && ow.elev[i - ow.w] > ow.elev[i]) fall = i;
    }
    for (const [n, i] of [['shore', shore], ['cliff', cliff], ['fall', fall]]) if (i >= 0) { v(n, ow.id, i % ow.w, (i / ow.w) | 0, 36); v(n + '-dusk', ow.id, i % ow.w, (i / ow.w) | 0, 20, 18.5); }
    const bridge = Array.from(ow.ground).findIndex((g, i) => g === T.PLANK && (ow.ground[i - 1] === T.WATER || ow.ground[i + ow.w] === T.WATER));
    if (bridge >= 0) v('bridge', ow.id, bridge % ow.w, (bridge / ow.w) | 0, 40);
  }
  // interiors: the first with a wall torch, a cave, and one of each kind of entrance style
  const styleOf = (d) => { for (const e of w.dims) for (const o of e.objects) if (o.to?.dim === d.id && o.kind === 'entrance' && o.style && o.style !== 'exit') return o.style; return ''; };
  const torch = (d) => {
    for (let y = 0; y + 1 < d.h; y++) for (let x = 0; x < d.w; x++) {
      const i = y * d.w + x, g = d.ground[i], b = d.ground[i + d.w];
      if ((g === T.WALL || g === T.CAVEWALL) && b !== T.WALL && b !== T.CAVEWALL && b !== T.VOID && !d.solid[i + d.w] && (x * 7 + y * 3) % 5 === 0) return [x, y];
    }
    return null;
  };
  const styles = new Set();
  for (const d of byKind('interior')) {
    const st = styleOf(d);
    if (styles.has(st)) continue;
    styles.add(st);
    const t = torch(d);
    v(`interior-${st}`, d.id, d.w / 2, d.h / 2, 0);
    if (t) { v(`interior-${st}-torch`, d.id, t[0], t[1], 40); v(`interior-${st}-torch-night`, d.id, t[0], t[1], 28, 23); }
  }
  return views;
});

/** frame(n): run n frames of the clock; settle(): until every chunk the view needs is composed */
export function driver(page) {
  const frame = async (n) => {
    await page.evaluate((k) => window.__clock.run(k), n);
    await page.waitForFunction(() => window.__clock.idle(), null, { polling: 50, timeout: 600000 });
  };
  const settle = async () => {
    // compose every chunk the view needs, with the clock stopped
    for (let k = 0; k < 400; k++) {
      const f0 = await page.evaluate(() => window.__clock.frames());
      await page.waitForFunction((f) => window.__clock.frames() >= f + 3, f0, { polling: 50, timeout: 600000 });
      const pend = await page.evaluate(() => window.poosheen.litStats.pendingChunks);
      if (!pend) return;
    }
  };
  return { frame, settle };
}

// hand-drawn scenes: every edge case of the terrain the scene language has
export const SCENES = [
  ['scene-over', 'overworld', [
    '~~~~~~~~~~~~~~~~~~~~~~~~',
    '~~,,,,,,,,,,,,,,,,,,,,~~',
    '~,,.....hhhhhh.....,,,~~',
    '~,,....hhHHHHhh..t..,,~~',
    '~,,....hHHkkHHh.....,~~~',
    '~,,..t.hHHKKHHh..rr.,~~~',
    '~,,....hhhhhhhh..rr..,~~',
    '~,,.......pp.....rr..,~~',
    '~~,,..rrrrpprrrrrrr..,~~',
    '~~~,,,....pp...t...,,~~~',
    '~~~~~,,,,PPPP,,,,,,~~~~~',
    '~~~~~~~~~~~~~~~~~~~~~~~~',
  ]],
  ['scene-in', 'interior', [
    'WWWWWWWWWWWWWWWWWW',
    'WffffffffWffffffffW',
    'WffiffffffffffiffW',
    'WfffffWWWWffffffffW',
    'WffffffWffffpppfffW',
    'WWWWfffWffffpppfffW',
    'WffffffffffffffffiW',
    'WWWWWWWWWWWWWWWWWWW',
  ]],
];

/** Show every view and scene in turn; `shot(name)` is called once each is in place. */
export async function runViews(page, plan, shot, only = null) {
  const { frame } = driver(page);
  for (const vw of plan) {
    if (only && !only.test(vw.name)) continue;
    await page.evaluate(({ dim, x, y, s, h }) => { window.poosheen.focus(dim, Math.floor(x), Math.floor(y), s || undefined); window.poosheen.time(h); }, vw);
    await frame(45);
    await shot(vw.name);
  }
  for (const [name, kind, rows] of SCENES) {
    for (const settleIt of [false, true]) {
      const n = `${name}${settleIt ? '-settled' : ''}`;
      if (only && !only.test(n)) continue;
      await page.evaluate(({ rows, kind, settleIt }) => window.poosheen.scene(rows, { kind, settle: settleIt }), { rows, kind, settleIt });
      await page.evaluate(() => window.poosheen.time(10));
      await frame(45);
      await shot(n);
    }
  }
}
