// UI gate: the Rust page (demo/dist/rust.html) must leave the same DOM, the same 2D canvas pixels and the
// same localStorage as the TS page (demo/dist/index.html) after every step of one scripted session.
//   node parity/ts/ui-check.mjs [tier=quick] [--case <prefix>] [--no-build] [--steps <regexp>] [--dump] [--shots]
// (--dump writes every step's HTML and storage to parity/out/ui/<seed>/, not only differing ones;
// --shots, the visual check, writes a screenshot of each page after every step to
// parity/out/visual/<seed>/<step>.{ts,rs}.png, a diff image <step>.diff.png and the share of pixels
// that differ)
// For each generator case of parity/cases/<tier>.json (its seed only: the session changes settings
// through the page), both pages are driven the same way, in a browser with a fake clock and a seeded
// Math.random (the Rust page's pcore::env reads those same functions):
//   load, generate (the case's seed), settings (+ graphics), scrub, layers, zoom-pan, pin, tab-<id>...
// After each step the frame clock runs a fixed number of frames, then the gate compares
//   document.body.outerHTML (the page's own script element replaced by a placeholder), the live
//   value / checked / open state of every form control and details element, the focused element,
//   the #map canvas' pixels, the WebGL canvas' pixels (read in the last frame drawn; the GL gate,
//   parity/run.mjs --only gl, is the one that explains a GL difference),
//   every localStorage entry.
// Prints `ok|FAIL ui.<step>` lines (stage ui.<step>), the first difference of each, and exits 1 on any.
import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { playwright } from './views.mjs';

const args = process.argv.slice(2);
const opt = (k, d) => (args.includes(k) ? args[args.indexOf(k) + 1] : d);
const tier = args.find((a, i) => !a.startsWith('--') && !['--case', '--steps'].includes(args[i - 1])) ?? 'quick';
const casePrefix = opt('--case', '');
const stepRe = new RegExp(opt('--steps', '.'));
const OUT = 'parity/out/ui';
const SHOTS = args.includes('--shots') ? 'parity/out/visual' : null;
mkdirSync(OUT, { recursive: true });

if (!args.includes('--no-build')) {
  const t0 = Date.now();
  execFileSync('node', ['build.mjs', '--rust'], { cwd: 'demo', stdio: 'inherit' });
  console.log(`build ${((Date.now() - t0) / 1000).toFixed(1)}s`);
}

/** seeded Math.random, and animation frames that only happen when owed (window.__clock.run(n)): each
 *  owed frame moves the clock 1/60 s and runs the callbacks queued before it. The page draws (and its
 *  particles draw random numbers) exactly n times per step, however fast the machine is. */
const init = () => {
  let s = 0x9e3779b9;
  Math.random = () => { s |= 0; s = (s + 0x6d2b79f5) | 0; let t = Math.imul(s ^ (s >>> 15), 1 | s); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
  let now = 1000, budget = 0, frames = 0, next = 1;
  let queue = new Map();
  const raf = window.requestAnimationFrame.bind(window);
  performance.now = () => now;
  Date.now = () => 1.7e12 + Math.floor(now);
  window.requestAnimationFrame = (cb) => { const id = next++; queue.set(id, cb); return id; };
  window.cancelAnimationFrame = (id) => { queue.delete(id); };
  // the Rust page generates in a worker: while it does, the page holds still (as the TS page does
  // during its synchronous generate) and so does this clock; a frame read owed meanwhile is taken
  // once the world is in (the TS page defines none of these hooks)
  const busy = () => !!window.poosheenRust?.busy?.();
  let owed = false;
  const capture = () => {
    const g = document.querySelector('canvas[aria-hidden="true"]');
    window.__gl = null;
    if (g && g.width && g.height) {
      const o = document.createElement('canvas');
      o.width = g.width; o.height = g.height;
      const x = o.getContext('2d');
      x.drawImage(g, 0, 0);
      window.__gl = x.getImageData(0, 0, o.width, o.height).data;
    }
  };
  window.__poosheenIdle = () => { if (owed) { owed = false; capture(); } };
  const tick = () => {
    if (budget > 0 && !busy()) {
      budget--;
      now += 1000 / 60;
      frames++;
      const q = queue;
      queue = new Map();
      for (const cb of q.values()) { try { cb(now); } catch (e) { setTimeout(() => { throw e; }); } }
      // the WebGL canvas is read in the frame that drew it (its buffer is not kept after compositing)
      if (budget === 0) {
        if (busy()) owed = true;
        else capture();
      }
    }
    raf(tick);
  };
  raf(tick);
  window.__clock = { run: (n) => { budget = n; }, idle: () => budget === 0 && !owed && !busy(), frames: () => frames };
};

const pageUrl = (f) => pathToFileURL(resolve('demo/dist', f)).href;

/** what one step leaves: DOM, canvas digest (and pixels on demand), storage */
async function snap(page) {
  await page.evaluate(() => window.__clock.run(20));
  await page.waitForFunction(() => window.__clock.idle(), null, { polling: 20, timeout: 120000 });
  return page.evaluate(async () => {
    const html = document.body.outerHTML.replace(/<script\b[^>]*>[\s\S]*?<\/script>/g, '<script>…</script>');
    const c = document.getElementById('map');
    const px = c.width && c.height ? c.getContext('2d').getImageData(0, 0, c.width, c.height).data : new Uint8ClampedArray();
    const d = new Uint8Array(await crypto.subtle.digest('SHA-256', px));
    // what outerHTML leaves out: the live state of form controls, and which element has the focus
    const form = JSON.stringify({ focus: document.activeElement?.id ?? '', controls: [...document.querySelectorAll('input, select, textarea, details')].map((e) => e.tagName === 'DETAILS' ? [e.id, e.open] : [e.id || e.name, e.value, e.checked ?? null]) });
    const store = {};
    for (let i = 0; i < localStorage.length; i++) { const k = localStorage.key(i); store[k] = localStorage.getItem(k); }
    const gd = window.__gl ? new Uint8Array(await crypto.subtle.digest('SHA-256', window.__gl)) : null;
    const glc = document.querySelector('canvas[aria-hidden="true"]');
    let lit = 0;
    if (window.__gl) for (let i = 3; i < window.__gl.length; i += 4) if (window.__gl[i]) lit++;
    const gl = gd ? `${glc.width}x${glc.height} ${lit} opaque ` + Array.from(gd, (b) => b.toString(16).padStart(2, '0')).join('') : 'none';
    return { html, form, gl, canvas: `${c.width}x${c.height} ` + Array.from(d, (b) => b.toString(16).padStart(2, '0')).join(''), store: JSON.stringify(store, Object.keys(store).sort()) };
  });
}
const pixels = (page) => page.evaluate(() => { const c = document.getElementById('map'); return Array.from(c.getContext('2d').getImageData(0, 0, c.width, c.height).data); });

/** the session: [name, action(page, shared)]; `shared` carries what the TS run found for the Rust run */
const steps = (seed) => [
  ['load', async () => {}],
  ['generate', async (p) => { await p.fill('#seed', seed); await p.click('#btnGenerate'); }],
  ['settings', async (p) => {
    await p.click('.pa-tab[id$="-t-settings"]');
    // a switch, and the last choice of the first segmented row
    await p.locator('[id$="-p-settings"] input.pa-switch').first().evaluate((e) => e.click());
    await p.locator('[id$="-p-settings"] .pa-seg').first().locator('input.pa-seg-in').last().evaluate((e) => e.click());
    await p.waitForTimeout(1500); // the regeneration is debounced on a real timer
    await p.click('.pa-tab[id$="-t-graphics"]');
    await p.locator('[id$="-p-graphics"] .pa-seg').first().locator('input.pa-seg-in').last().evaluate((e) => e.click());
    await p.locator('[id$="-p-graphics"] input.pa-switch').first().evaluate((e) => e.click());
  }],
  ['scrub', async (p) => {
    await p.$eval('#scrubs', (d) => { d.open = true; });
    await p.$eval('#sphere', (s) => { s.value = String(Math.floor(Number(s.max) / 2)); s.dispatchEvent(new Event('input', { bubbles: true })); });
    await p.$eval('#hours', (s) => { s.value = '19.25'; s.dispatchEvent(new Event('input', { bubbles: true })); });
  }],
  ['layers', async (p) => {
    const tabs = p.locator('#dimTabs button');
    if ((await tabs.count()) > 1) await tabs.nth(1).click();
    await p.click('#btnGhost');
    await p.click('#btnFog');
  }],
  ['zoom-pan', async (p) => {
    await p.click('#btnFog');
    const tabs = p.locator('#dimTabs button');
    await tabs.nth(0).click();
    const b = await p.locator('#map').boundingBox();
    await p.mouse.move(b.x + b.width / 2, b.y + b.height / 2);
    for (let i = 0; i < 4; i++) await p.mouse.wheel(0, -240);
    await p.mouse.down();
    await p.mouse.move(b.x + b.width / 2 + 60, b.y + b.height / 2 + 35, { steps: 6 });
    await p.mouse.up();
  }],
  ['pin', async (p, shared) => {
    await p.click('#btnFit');
    await snapClock(p);
    const b = await p.locator('#map').boundingBox();
    if (!shared.pin) {
      // the TS run looks for a pin: the first grid point where the canvas shows the pointer cursor
      outer: for (let y = 20; y < b.height; y += 14) for (let x = 20; x < b.width; x += 14) {
        await p.mouse.move(b.x + x, b.y + y);
        if ((await p.$eval('#map', (c) => c.style.cursor)) === 'pointer') { shared.pin = [x, y]; break outer; }
      }
      shared.pin ??= [b.width / 2, b.height / 2];
    }
    await p.mouse.move(b.x + shared.pin[0], b.y + shared.pin[1]);
    await p.mouse.click(b.x + shared.pin[0], b.y + shared.pin[1]);
  }],
  ['tabs', null],
];
async function snapClock(p) {
  await p.evaluate(() => window.__clock.run(10));
  await p.waitForFunction(() => window.__clock.idle(), null, { polling: 20, timeout: 120000 });
}

/** runs the session on one page; returns [[stage, snapshot, page-for-pixels]] */
async function session(browser, file, seed, shared, keep) {
  const ctx = await browser.newContext({ viewport: { width: 1100, height: 760 }, deviceScaleFactor: 1 });
  await ctx.addInitScript(init);
  // no web fonts: text is measured as the page loads, and whether Inter has arrived by then is a race
  await ctx.route(/fonts\.(googleapis|gstatic)\.com/, (r) => r.abort());
  const page = await ctx.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(String(e)));
  const t0 = Date.now();
  await page.goto(pageUrl(file));
  await page.waitForFunction(() => document.getElementById('status')?.textContent !== '…' && document.getElementById('scrubsNow')?.textContent, null, { polling: 20, timeout: 300000 });
  const out = [];
  const times = {};
  const shots = {};
  for (const [name, act] of steps(seed)) {
    if (act === null) {
      const ids = await page.$$eval('.pa-tab', (bs) => bs.map((b) => b.id.replace(/^.*-t-/, '')));
      for (const id of ids) {
        const st = `tab-${id}`;
        if (!stepRe.test(st)) continue;
        const t = Date.now();
        await page.click(`.pa-tab[id$="-t-${id}"]`);
        out.push([st, await snap(page)]);
        times[st] = Date.now() - t;
        if (SHOTS) shots[st] = await page.screenshot();
        if (keep(st)) out[out.length - 1].push(await pixels(page));
      }
      continue;
    }
    const t = Date.now();
    await act(page, shared);
    if (stepRe.test(name)) {
      out.push([name, await snap(page)]);
      if (SHOTS) shots[name] = await page.screenshot();
      if (keep(name)) out[out.length - 1].push(await pixels(page));
    }
    times[name] = Date.now() - t;
  }
  times.total = Date.now() - t0;
  await ctx.close();
  return { out, errors, times, shots };
}

/** writes both screenshots of each step and a diff image (differing pixels red, the rest the TS
 *  picture faded), and prints the share of pixels that differ and by how much */
async function compareShots(browser, seed, a, b) {
  const dir = `${SHOTS}/${seed}`;
  mkdirSync(dir, { recursive: true });
  const page = await browser.newPage();
  for (const step of Object.keys(a)) {
    writeFileSync(`${dir}/${step}.ts.png`, a[step]);
    if (!b[step]) { console.log(`  ${seed}: visual ${step}: no Rust screenshot`); continue; }
    writeFileSync(`${dir}/${step}.rs.png`, b[step]);
    const r = await page.evaluate(async ([x, y]) => {
      const load = async (b64) => { const i = new Image(); i.src = 'data:image/png;base64,' + b64; await i.decode(); return i; };
      const [ia, ib] = [await load(x), await load(y)];
      const w = Math.min(ia.width, ib.width), h = Math.min(ia.height, ib.height);
      const px = (img) => { const c = new OffscreenCanvas(w, h); const g = c.getContext('2d'); g.drawImage(img, 0, 0); return g.getImageData(0, 0, w, h); };
      const [da, db] = [px(ia), px(ib)];
      const out = new ImageData(w, h);
      let n = 0, big = 0, sum = 0;
      for (let i = 0; i < da.data.length; i += 4) {
        let d = 0;
        for (let k = 0; k < 3; k++) d = Math.max(d, Math.abs(da.data[i + k] - db.data[i + k]));
        if (d) { n++; sum += d; if (d > 32) big++; }
        const grey = (da.data[i] + da.data[i + 1] + da.data[i + 2]) / 3;
        out.data.set(d ? [255, 0, 0, 255] : [grey, grey, grey, 70], i);
      }
      const c = new OffscreenCanvas(w, h);
      c.getContext('2d').putImageData(out, 0, 0);
      const blob = await c.convertToBlob({ type: 'image/png' });
      const bytes = new Uint8Array(await blob.arrayBuffer());
      let s = '';
      for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
      return { n, big, mean: n ? sum / n : 0, total: w * h, size: ia.width === ib.width && ia.height === ib.height, png: btoa(s) };
    }, [a[step].toString('base64'), b[step].toString('base64')]);
    writeFileSync(`${dir}/${step}.diff.png`, Buffer.from(r.png, 'base64'));
    console.log(`  ${seed}: visual ${step.padEnd(14)} ${(100 * r.n / r.total).toFixed(2).padStart(6)}% of pixels differ (${(100 * r.big / r.total).toFixed(2)}% by more than 32 of 255; mean ${r.mean.toFixed(1)})${r.size ? '' : ' SIZE DIFFERS'}`);
  }
  await page.close();
}

const cases = JSON.parse(readFileSync(`parity/cases/${tier}.json`, 'utf8')).gen.filter((c) => c.id.startsWith(casePrefix));
// one session per distinct seed (the settings of a case are not the page's to set)
const seeds = [...new Set(cases.map((c) => c.seed))];
const pw = playwright();
const browser = await pw.chromium.launch();
const byStage = new Map();
let bad = 0;
for (const seed of seeds) {
  const shared = {};
  const ts = await session(browser, 'index.html', seed, shared, () => false);
  const firstDiff = new Set();
  const rs = await session(browser, 'rust.html', seed, shared, () => false);
  if (SHOTS) await compareShots(browser, seed, ts.shots, rs.shots);
  if (ts.errors.length) console.log(`  ${seed}: TS page errors: ${ts.errors.join(' | ')}`);
  if (rs.errors.length) console.log(`  ${seed}: Rust page errors: ${rs.errors.join(' | ')}`);
  console.log(`  ${seed}: ts ${JSON.stringify(ts.times)}\n  ${seed}: rs ${JSON.stringify(rs.times)}`);
  const rsBy = new Map(rs.out.map(([n, s]) => [n, s]));
  for (const [name, a] of ts.out) {
    const b = rsBy.get(name);
    const stage = `ui.${name}`;
    const s = byStage.get(stage) ?? { same: 0, diff: 0, first: null };
    byStage.set(stage, s);
    const what = !b ? ['missing'] : ['html', 'form', 'canvas', 'gl', 'store'].filter((k) => a[k] !== b[k]);
    if (args.includes("--dump") && b) { const dir = `${OUT}/${seed}`; mkdirSync(dir, { recursive: true }); for (const k of ["html", "form", "gl", "store"]) { writeFileSync(`${dir}/${name}.ts.${k}`, a[k]); writeFileSync(`${dir}/${name}.rs.${k}`, b[k]); } }
    if (!what.length) { s.same++; continue; }
    s.diff++;
    bad++;
    const dir = `${OUT}/${seed}`;
    mkdirSync(dir, { recursive: true });
    if (b) for (const k of ['html', 'form', 'store']) { writeFileSync(`${dir}/${name}.ts.${k}`, a[k]); writeFileSync(`${dir}/${name}.rs.${k}`, b[k]); }
    let detail = what.join('+');
    if (b && a.html !== b.html) {
      let i = 0;
      while (a.html[i] === b.html[i]) i++;
      detail += ` html@${i}: ts ${JSON.stringify(a.html.slice(Math.max(0, i - 60), i + 80))} / rs ${JSON.stringify(b.html.slice(Math.max(0, i - 60), i + 80))}`;
    }
    if (b && a.gl !== b.gl) detail += ` gl: ts ${a.gl.slice(0, 24)} rs ${b.gl.slice(0, 24)}`;
    if (b && a.canvas !== b.canvas) detail += ` canvas: ts ${a.canvas.slice(0, 24)} rs ${b.canvas.slice(0, 24)}`;
    if (b && a.form !== b.form) {
      let i = 0;
      while (a.form[i] === b.form[i]) i++;
      detail += ` form@${i}: ts ${JSON.stringify(a.form.slice(Math.max(0, i - 60), i + 80))} / rs ${JSON.stringify(b.form.slice(Math.max(0, i - 60), i + 80))}`;
    }
    if (b && a.store !== b.store) detail += ` store: ts ${a.store.slice(0, 200)} / rs ${b.store.slice(0, 200)}`;
    s.first ??= `${seed}: ${detail}`;
    firstDiff.add(name);
  }
  // the pixels of the first step whose canvas differs: how many, where
  const px = [...firstDiff].find((n) => ts.out.find((o) => o[0] === n)[1].canvas !== rsBy.get(n)?.canvas);
  if (px) {
    const keep = (n) => n === px;
    const a = (await session(browser, 'index.html', seed, shared, keep)).out.find((o) => o[0] === px)[2];
    const b = (await session(browser, 'rust.html', seed, shared, keep)).out.find((o) => o[0] === px)[2];
    if (a && b && a.length === b.length) {
      let n = 0, first = -1, maxd = 0;
      for (let i = 0; i < a.length; i += 4) {
        const d = Math.max(Math.abs(a[i] - b[i]), Math.abs(a[i + 1] - b[i + 1]), Math.abs(a[i + 2] - b[i + 2]), Math.abs(a[i + 3] - b[i + 3]));
        if (d) { n++; maxd = Math.max(maxd, d); if (first < 0) first = i / 4; }
      }
      console.log(`  ${seed}: ui.${px} canvas: ${n} pixels differ (max ${maxd}), first at pixel ${first}`);
    }
  }
}
await browser.close();
for (const [stage, s] of byStage) console.log(`${s.diff ? 'FAIL' : ' ok '} ${stage.padEnd(22)} same ${s.same}  diff ${s.diff}${s.first ? '  first: ' + s.first : ''}`);
process.exit(bad ? 1 : 0);
