// TS side of the GL gate: renders the views of views.mjs with the TS renderer, writing down
//  - every call the page makes on LitRenderer, with its arguments, and every result the renderer took
//    from another module while it ran (the golden inputs of the Rust renderer's FrameSources), and
//  - the WebGL2 call stream of each of those calls (gl-rec.js), and the canvas's pixels after the
//    frame each view is checked on.
//   node parity/ts/gl-capture.mjs [--views <regexp over view names>] [--seed <seed>] [--out <dir>]
//                                 [--gfx <json: graphics settings over views.mjs's>] [--motion]
// Writes <dir> (parity/out/gl/default/ts): inputs.jsonl, big/<sha>.bin, calls.jsonl, calls/<sha>.txt.
// --motion: the page does not ask for reduced motion (particles are drawn).
//
// The page is demo/src/main.ts bundled as build.mjs bundles it, with renderer.ts instrumented: each
// call it makes into another module is wrapped in `__S.r(name, () => call)` (the patches below), which
// returns what the call returns and records it. Nothing else changes.
import { build } from '../../demo/node_modules/esbuild/lib/main.js';
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync, appendFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { CONTEXT, LAUNCH, deterministic, driver, planViews, playwright, runViews } from './views.mjs';

const args = process.argv.slice(2);
const opt = (k, d) => (args.includes(k) ? args[args.indexOf(k) + 1] : d);
const only = opt('--views', null);
const SEED = opt('--seed', 'render-check');
const OUT = opt('--out', 'parity/out/gl/default/ts');
const GFX = opt('--gfx', null);

/** [what renderer.ts says, what the capture build says instead] */
const PATCHES = [
  ['resetWallSprites(this.sheet);', `__S.r('resetWallSprites', () => resetWallSprites(this.sheet), __S.none);`],
  ['const lay = layout(dim, meta.ve, meta.voidElev);', `const lay = __S.r('layout', () => layout(dim, meta.ve, meta.voidElev));`],
  ['const opx = overviewPx(dim.w, Math.ceil(lay.H / TILE_PX), this.maxTex);', `const opx = __S.r('overviewPx', () => overviewPx(dim.w, Math.ceil(lay.H / TILE_PX), this.maxTex));`],
  ['const ov = buildOverview(', `const ov = __S.r('buildOverview', () => buildOverview(`],
  ['walls: lay.walls! });', 'walls: lay.walls! }), __S.overview);'],
  ['const feats = staticFeatures(dim, lay);\n    const lights = staticLights(dim, lay, feats, this.sheet, this.seed);',
    `const lights = __S.r('staticLights', () => staticLights(dim, lay, staticFeatures(dim, lay), this.sheet, this.seed));`],
  ['const wi = computeWater(dim, meta.ve);', `const wi = __S.r('computeWater', () => computeWater(dim, meta.ve));`],
  ['props: buildPropGrid(dim),', `props: __S.r('buildPropGrid', () => buildPropGrid(dim), __S.none),`],
  ['lights: new LightGrid(lights),', `lights: __S.r('lightGrid', () => new LightGrid(lights), __S.none),`],
  ['mood: moodFor(this.world, dim),', `mood: __S.r('moodFor', () => moodFor(this.world, dim)),`],
  ['buildStatic(d.dim, lay, this.sheet, this.seed, rect, this.chunkInst);', `__S.r('buildStatic', () => buildStatic(d.dim, lay, this.sheet, this.seed, rect, this.chunkInst), () => __S.inst(this.chunkInst));`],
  ['      forProps(d.props, f.dim, px0, py0, px1, py1, (i) => {',
    `      __S.r('forProps', () => { const l: number[] = []; forProps(d.props, f.dim, px0, py0, px1, py1, (i) => l.push(i)); return l; });\n      forProps(d.props, f.dim, px0, py0, px1, py1, (i) => {`],
  ['const look = propLook(f.dim, d.props, i, sprView, this.seed);', `const look = __S.r('propLook', () => propLook(f.dim, d.props, i, sprView, this.seed));`],
  ['const key = objectKey(o, done, sprView, f.dim);', `const key = __S.r('objectKey', () => objectKey(o, done, sprView, f.dim));`],
  ['const frm = spr.want(key)?.[0];', `const frm = __S.r('spriteWant', () => spr.want(key)?.[0]);`],
  ['const dy = attach && wallStyle(o, key) ? -13 : 0;', `const dy = attach && __S.r('wallStyle', () => wallStyle(o, key)) ? -13 : 0;`],
  ['const ca = charAtlas(this.texS, G.animationFps);', `const ca = __S.r('charAtlas', () => charAtlas(this.texS, G.animationFps), __S.charInfo);`],
  [`const cf = ca.get(a.kind, a.clip, dir) || ca.get(a.kind, 'idle', dir) || ca.get(a.kind, 'idle', 's');`,
    `const cf = __S.r('charGet', () => ca.get(a.kind, a.clip, dir)) || __S.r('charGet', () => ca.get(a.kind, 'idle', dir)) || __S.r('charGet', () => ca.get(a.kind, 'idle', 's'));`],
  ['if (!cf) { ca.request(a.kind); continue; }', `if (!cf) { __S.r('charRequest', () => ca.request(a.kind), __S.none); continue; }`],
  ['d.lights.query(wx0, wy0, wx1, wy1, consider);',
    `__S.r('queryLights', () => { const l: Light[] = []; d.lights.query(wx0, wy0, wx1, wy1, (x) => l.push(x)); return l; });\n      d.lights.query(wx0, wy0, wx1, wy1, consider);`],
  ['const s = (this.sheet = bakeAtlas(S));', `const s = (this.sheet = __S.r('bakeAtlas', () => bakeAtlas(S), __S.atlas));`],
  ['if (s.dirty) s.dirty.length = 0;', `__S.r('atlasDirty', () => s.dirty, (d) => __S.dirty(d, s));\n    if (s.dirty) s.dirty.length = 0;`],
  ['const ca = charAtlas(S);', `const ca = __S.r('charAtlas', () => charAtlas(S), __S.charInfo);`],
  ['ca.markAll();', `__S.r('charMarkAll', () => ca.markAll(), __S.none);`],
  ['const sh = spriteSheet(pxPerTile, this.maxTex);', `const sh = __S.r('spriteSheet', () => spriteSheet(pxPerTile, this.maxTex), __S.sheetInfo);`],
  ['for (const key of sh.frames.keys()) sh.queue.push(key);\n    sh.frames.clear();\n    sh.cursor = { x: 0, y: 0, rowH: 0 };\n    sh.full = false;',
    `__S.r('spriteSheetReset', () => {\n    for (const key of sh.frames.keys()) sh.queue.push(key);\n    sh.frames.clear();\n    sh.cursor = { x: 0, y: 0, rowH: 0 };\n    sh.full = false;\n    }, __S.none);`],
  [`for (const f of s.frames.get('g:' + T.DEEP) ?? [])`, `for (const f of __S.r('atlasFrames', () => s.frames.get('g:' + T.DEEP)) ?? [])`],
  ['bakeStep(5);', `__S.r('bakeStep', () => bakeStep(5), __S.none);`],
  ['const up = this.spr.uploads;', `const up = __S.r('spriteUploads', () => this.spr.uploads, __S.uploads);`],
  ['const sh = this.sheet;\n    if (!sh.dirty || !sh.dirty.length) return;', `const sh = this.sheet;\n    __S.r('atlasDirty', () => sh.dirty, (d) => __S.dirty(d, sh));\n    if (!sh.dirty || !sh.dirty.length) return;`],
  ['const ca = charAtlas(this.texS);', `const ca = __S.r('charAtlas', () => charAtlas(this.texS), __S.charInfo);`],
  ['ca.step(6);\n    if (!ca.dirty.length) return;', `__S.r('charStep', () => ca.step(6), __S.none);\n    __S.r('charDirty', () => ca.dirty, (d) => __S.dirty(d, ca));\n    if (!ca.dirty.length) return;`],
];

const hooks = resolve('parity/ts/gl-hooks.ts');
const instrument = {
  name: 'gl-capture',
  setup(b) {
    b.onLoad({ filter: /render[\\/]lit[\\/]renderer\.ts$/ }, (a) => {
      let src = readFileSync(a.path, 'utf8');
      for (const [from, to] of PATCHES) {
        const n = src.split(from).length - 1;
        if (n !== 1) throw new Error(`gl-capture: renderer.ts has ${n} of ${JSON.stringify(from)}`);
        src = src.replace(from, () => to);
      }
      src += `\nimport { __S, wrapRenderer } from ${JSON.stringify(hooks)};\nwrapRenderer(LitRenderer as never);\n`;
      return { contents: src, loader: 'ts' };
    });
    // canon.ts hashes big arrays with node:crypto; in the page, gl-rec.js's sha-256 does it
    b.onResolve({ filter: /^node:crypto$/ }, () => ({ path: 'crypto', namespace: 'gl-capture' }));
    b.onLoad({ filter: /.*/, namespace: 'gl-capture' }, () => ({
      contents: `export const createHash = () => { let d; return { update(b) { d = b; return this; }, digest() { return window.__glrec.sha256(d); } }; };`, loader: 'js',
    }));
  },
};

async function buildPage() {
  const js = await build({ entryPoints: ['demo/src/main.ts'], bundle: true, format: 'iife', target: 'es2020', write: false, logLevel: 'warning', plugins: [instrument],
    // canon.ts writes base64 with Buffer: in the page, gl-hooks.ts's b64 does it
    banner: { js: 'var Buffer = { from: (b, o, l) => ({ toString: () => window.__b64(new Uint8Array(b, o, l)) }) };' } });
  const script = js.outputFiles[0].text.replace(/<\/script/gi, '<\\/script');
  const css = ['demo/src/shell.css', 'demo/src/ui/panels.css'].filter(existsSync).map((f) => readFileSync(f, 'utf8')).join('\n');
  const body = readFileSync('demo/src/page.html', 'utf8');
  const html = `<!doctype html>\n<html lang="en">\n<head>\n<meta charset="utf-8">\n<style>html,body{margin:0}\n${css}</style>\n</head>\n<body>\n${body}<script>\n${script}\n</script>\n</body>\n</html>\n`;
  mkdirSync('parity/out/gl', { recursive: true });
  writeFileSync('parity/out/gl/capture.html', html);
  return resolve('parity/out/gl/capture.html');
}

/** Writes what a page's recorder hands over: golden inputs (TS only) and call streams. */
export function sink(dir) {
  rmSync(dir, { recursive: true, force: true });
  for (const d of ['big', 'calls']) mkdirSync(`${dir}/${d}`, { recursive: true });
  writeFileSync(`${dir}/calls.jsonl`, '');
  const seen = new Set();
  return {
    lines(ls) { if (ls.length) appendFileSync(`${dir}/inputs.jsonl`, ls.join('\n') + '\n'); },
    bigs(bs) { for (const [sha, b64] of bs) writeFileSync(`${dir}/big/${sha}.bin`, Buffer.from(b64, 'base64')); },
    calls(cs) {
      for (const c of cs) {
        if (!seen.has(c.sha)) { seen.add(c.sha); writeFileSync(`${dir}/calls/${c.sha}.txt`, c.text); }
        appendFileSync(`${dir}/calls.jsonl`, JSON.stringify({ i: c.i, label: c.label, sha: c.sha, n: c.n, pixels: c.pixels ?? null }) + '\n');
      }
    },
  };
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const html = await buildPage();
  const pw = playwright();
  const browser = await pw.chromium.launch(LAUNCH);
  const ctx = await browser.newContext({ ...CONTEXT, ...(args.includes('--motion') ? { reducedMotion: 'no-preference' } : {}) });
  await ctx.route('**/*', (r) => (r.request().url().startsWith('file:') ? r.continue() : r.abort()));
  await ctx.addInitScript(deterministic);
  if (GFX) await ctx.addInitScript((g) => { try { localStorage.setItem('poosheen-worldgen-graphics', g); } catch { /* */ } }, GFX);
  await ctx.addInitScript({ path: resolve('parity/ts/gl-rec.js') });
  const page = await ctx.newPage();
  const errors = [];
  page.on('pageerror', (e) => { errors.push(String(e)); if (errors.length === 1) console.error('page error:', e); });
  page.on('console', (m) => { if ((m.type() === 'error' || m.type() === 'warning') && !/GL Driver Message|Failed to load resource/.test(m.text())) errors.push(`console.${m.type()}: ${m.text()}`); });
  const out = sink(OUT);
  const drain = async () => {
    const d = await page.evaluate(() => window.__glcap.drain());
    out.lines(d.lines); out.bigs(d.bigs); out.calls(d.calls);
    return d.calls.length;
  };
  await page.goto(pathToFileURL(html).href + '#' + SEED);
  await page.waitForFunction(() => !!window.poosheen && !!window.poosheen.world(), null, { polling: 50 });
  const plan = await planViews(page);
  const { settle } = driver(page);
  let events = await drain(), shots = 0;
  const views = [];
  await runViews(page, plan, async (name) => {
    await settle();
    await page.evaluate(() => window.__glcap.pixelsNext());
    const f0 = await page.evaluate(() => window.__clock.frames());
    await page.waitForFunction((f) => window.__clock.frames() >= f + 4, f0, { polling: 50, timeout: 600000 });
    events += await drain();
    views.push(name);
    shots++;
    process.stdout.write(`\r${shots} views, ${events} events`);
  }, only ? new RegExp(only) : null);
  events += await drain();
  const stray = await page.evaluate(() => window.__glrec.stray());
  await browser.close();
  writeFileSync(`${OUT}/views.json`, JSON.stringify(views));
  console.log(`\ncaptured ${shots} views, ${events} renderer calls -> ${OUT}`);
  if (stray.length) errors.push(`${stray.length} GL calls outside a renderer call: ${stray.slice(0, 3).join('; ')}`);
  if (errors.length) { console.log('page errors:\n  ' + errors.join('\n  ')); process.exit(1); }
}
