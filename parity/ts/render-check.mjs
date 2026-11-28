// Pixel check of the renderer for refactors of the TS reference (phase 0.5): renders a fixed set of views
// of demo/dist/index.html in headless Chromium (SwiftShader) with a fake clock, seeded Math.random, no
// particles and no creature animation, and hashes each screenshot.
//   node parity/ts/render-check.mjs save     (keep the hashes as the baseline)
//   node parity/ts/render-check.mjs check    (render again and compare with the baseline)
//   add --png <dir> to also write the screenshots
// Build the page first: cd demo && node build.mjs
import { createHash } from 'node:crypto';
import { createRequire } from 'node:module';
import { execSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const require = createRequire(import.meta.url);
let pw;
try { pw = require('playwright'); } catch { pw = require(resolve(execSync('npm root -g').toString().trim(), 'playwright')); }

const args = process.argv.slice(2);
const cmd = args[0] ?? 'check';
const pngDir = args.includes('--png') ? args[args.indexOf('--png') + 1] : null;
const SEED = args.includes('--seed') ? args[args.indexOf('--seed') + 1] : 'render-check';
const page_ = resolve('demo/dist/index.html');
if (!existsSync(page_)) { console.error('no demo/dist/index.html: cd demo && node build.mjs'); process.exit(2); }
const base = `parity/out/render-${SEED}.json`;
mkdirSync('parity/out', { recursive: true });
if (pngDir) mkdirSync(pngDir, { recursive: true });

const browser = await pw.chromium.launch({ args: ['--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader'] });
const ctx = await browser.newContext({ viewport: { width: 1100, height: 760 }, deviceScaleFactor: 1, reducedMotion: 'reduce' });
await ctx.route('**/*', (r) => (r.request().url().startsWith('file:') ? r.continue() : r.abort()));
await ctx.addInitScript(() => {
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
});
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
await page.goto(pathToFileURL(page_).href + '#' + SEED);
await page.waitForFunction(() => !!window.poosheen && !!window.poosheen.world(), null, { polling: 50 });

/** the views: where every ground and every prop can be seen, plus the places the request names */
const plan = await page.evaluate(() => {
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
console.log(`${plan.length} views`);

const frame = async (n) => {
  await page.evaluate((k) => window.__clock.run(k), n);
  await page.waitForFunction(() => window.__clock.idle(), null, { polling: 50 });
};
const settle = async () => {
  // compose every chunk the view needs, with the clock stopped
  for (let k = 0; k < 400; k++) {
    const f0 = await page.evaluate(() => window.__clock.frames());
    await page.waitForFunction((f) => window.__clock.frames() >= f + 3, f0, { polling: 50 });
    const pend = await page.evaluate(() => window.poosheen.litStats.pendingChunks);
    if (!pend) return;
  }
};
const stage = page.locator('section.stage');
const out = {};
const shot = async (name) => {
  await settle();
  const f0 = await page.evaluate(() => window.__clock.frames());
  await page.waitForFunction((f) => window.__clock.frames() >= f + 4, f0, { polling: 50 });
  const png = await stage.screenshot();
  out[name] = createHash('sha256').update(png).digest('hex');
  if (pngDir) writeFileSync(`${pngDir}/${name}.png`, png);
};
for (const vw of plan) {
  await page.evaluate(({ dim, x, y, s, h }) => { window.poosheen.focus(dim, Math.floor(x), Math.floor(y), s || undefined); window.poosheen.time(h); }, vw);
  await frame(45);
  await shot(vw.name);
}
// hand-drawn scenes: every edge case of the terrain the scene language has
const SCENES = [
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
for (const [name, kind, rows] of SCENES) {
  for (const settleIt of [false, true]) {
    await page.evaluate(({ rows, kind, settleIt }) => window.poosheen.scene(rows, { kind, settle: settleIt }), { rows, kind, settleIt });
    await page.evaluate(() => window.poosheen.time(10));
    await frame(45);
    await shot(`${name}${settleIt ? '-settled' : ''}`);
  }
}
await browser.close();
if (errors.length) console.log('page errors:\n  ' + errors.join('\n  '));
if (cmd === 'save') { writeFileSync(base, JSON.stringify(out, null, 1)); console.log(`saved ${Object.keys(out).length} view hashes: ${base}`); process.exit(errors.length ? 1 : 0); }
if (!existsSync(base)) { console.error('no baseline: run save first'); process.exit(2); }
const was = JSON.parse(readFileSync(base, 'utf8'));
let diff = 0;
for (const k of new Set([...Object.keys(was), ...Object.keys(out)])) if (was[k] !== out[k]) { diff++; console.log(`DIFF ${k}${k in out ? '' : ' (missing)'}${k in was ? '' : ' (new)'}`); }
console.log(diff ? `${diff} of ${Object.keys(was).length} views differ` : `pixel-identical to the baseline (${Object.keys(out).length} views)`);
process.exit(diff || errors.length ? 1 : 0);
