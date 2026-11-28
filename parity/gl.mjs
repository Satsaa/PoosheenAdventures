// GL gate: the Rust renderer must make the same WebGL2 calls as the TS renderer, frame by frame, and
// leave the same pixels in the canvas, on every view of parity/ts/views.mjs.
//   node parity/gl.mjs [--views <regexp over view names>] [--config <name>] [--rs-only] [--no-build] [--max <n>]
//                      [--golden-only | --engine-only]
// Each capture is replayed twice: on the capture's answers (golden: the renderer alone), and on the
// Rust engine's (engine: the bake and render crates, over the world the Rust generator makes from the
// capture's seed, or the capture's world where it is another, the scenes), each answer checked
// against the capture's (gl::checked).
// For each configuration of CONFIGS (the shipped graphics settings over every view; other settings,
// particles and animation over some), in parity/out/gl/<config>/:
// 1. parity/ts/gl-capture.mjs renders the views with the TS page, recording each renderer call's
//    inputs (ts/inputs.jsonl) and GL calls (ts/calls.jsonl, ts/calls/<sha>.txt).
//    --rs-only reuses the last capture.
// 2. demo/dist/rust.html (node build.mjs --rust; --no-build reuses it) replays the inputs on the Rust
//    renderer in the same browser setup, recording its GL calls the same way (rs/).
// 3. The two are compared call by call; the first difference is printed as
//    `event <i> (<renderer call>), call <k>: ts <call> / rs <call>`, with the calls before it.
// Exit 0 when every event's calls and every checked frame's pixels are identical.
import { execFileSync } from 'node:child_process';
import { createReadStream, existsSync, readFileSync } from 'node:fs';
import { createInterface } from 'node:readline';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { LAUNCH, CONTEXT, playwright } from './ts/views.mjs';
import { sink } from './ts/gl-capture.mjs';

const args = process.argv.slice(2);
const opt = (k, d) => (args.includes(k) ? args[args.indexOf(k) + 1] : d);
const maxDiff = Number(opt('--max', 5));
/** name, graphics settings over views.mjs's (particles 0, no animation), views (regexp), page motion */
const CONFIGS = [
  { name: 'default', gfx: null, views: null, motion: false },
  {
    name: 'alt',
    gfx: { particles: 1, animation: true, spriteResolution: 32, shadows: 'flat', lightShadows: 'all', toneMap: 'reinhard', pixelSnap: 'none', bloom: 1.4, mipmaps: false },
    views: '^(overworld|underworld|sky)-obj$|^interior-(dungeon|shop)-torch$|^scene-over$|^shore$', motion: true,
  },
  { name: 'noshadow', gfx: { shadows: 'off', terrainShadows: false, spriteResolution: 64, dither: false, lightShadows: 'off' }, views: '^overworld-mid$|^interior-(cave|house)-torch$|^scene-in$', motion: false },
];

if (!args.includes('--no-build') || !existsSync('demo/dist/index.html')) execFileSync('node', ['build.mjs'], { cwd: 'demo', stdio: 'inherit' });
if (!args.includes('--no-build') || !existsSync('demo/dist/rust.html')) execFileSync('node', ['build.mjs', '--rust'], { cwd: 'demo', stdio: 'inherit' });

let allOk = true;
for (const cfg of CONFIGS) {
  if (opt('--config', cfg.name) !== cfg.name) continue;
  const views = opt('--views', cfg.views);
  console.log(`== ${cfg.name}${views ? ` (views ${views})` : ''}`);
  if (!args.includes('--rs-only')) {
    const pass = ['--out', `parity/out/gl/${cfg.name}/ts`, ...(views ? ['--views', views] : []), ...(cfg.gfx ? ['--gfx', JSON.stringify(cfg.gfx)] : []), ...(cfg.motion ? ['--motion'] : [])];
    execFileSync('node', ['parity/ts/gl-capture.mjs', ...pass], { stdio: 'inherit' });
  }
  for (const engine of [false, true]) {
    if (args.includes(engine ? '--golden-only' : '--engine-only')) continue;
    console.log(`-- ${engine ? 'engine' : 'golden'}`);
    allOk = (await replay(`parity/out/gl/${cfg.name}/ts`, `parity/out/gl/${cfg.name}/rs${engine ? '-engine' : ''}`, engine)) && allOk;
  }
}
console.log(allOk ? 'gl: identical' : 'gl: FAIL');
process.exit(allOk ? 0 : 1);

async function replay(TS, RS, engine) {
  const tsCalls = readFileSync(`${TS}/calls.jsonl`, 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l));
  const expect = new Map(tsCalls.map((c) => [c.i, c]));

  const pw = playwright();
  const browser = await pw.chromium.launch(LAUNCH);
  const ctx = await browser.newContext(CONTEXT);
  await ctx.route('**/*', (r) => (r.request().url().startsWith('file:') ? r.continue() : r.abort()));
  // the capture's big typed arrays, fetched by the page before the lines that need them
  await ctx.route('http://gl-bins.invalid/*', (r) => r.fulfill({
    body: readFileSync(`${TS}/big/${r.request().url().split('/').pop()}.bin`), headers: { 'Access-Control-Allow-Origin': '*', 'Content-Type': 'application/octet-stream' },
  }));
  await ctx.addInitScript({ path: resolve('parity/ts/gl-rec.js') });
  const page = await ctx.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(String(e)));
  page.on('console', (m) => { if (m.text().startsWith('panic')) console.error(m.text()); if ((m.type() === 'error' || m.type() === 'warning') && !/GL Driver Message|Failed to load resource/.test(m.text())) errors.push(`console.${m.type()}: ${m.text()}`); });
  await page.goto(pathToFileURL(resolve('demo/dist/rust.html')).href + '?glreplay');
  await page.waitForFunction(() => !!window.poosheenRust, null, { polling: 50 });
  await page.evaluate((engine) => {
    const bins = new Map();
    const get = (sha) => bins.get(sha);
    const rp = engine ? window.poosheenRust.GlReplay.checked(get, engine, undefined) : new window.poosheenRust.GlReplay(get);
    window.__counts = () => Array.from(rp.counts());
    window.__fetchBins = async (shas) => {
      for (const sha of shas) bins.set(sha, new Uint8Array(await (await fetch(`http://gl-bins.invalid/${sha}`)).arrayBuffer()));
    };
    window.__feed = (lines, want) => {
      const out = [];
      for (const text of lines) {
        if (!text.startsWith('{"k":"ev"')) { rp.line(text); continue; }
        const h = JSON.parse(text);
        window.__glrec.begin(h.ev);
        let err = null;
        try { rp.line(text); } catch (e) { err = String(e); }
        const rec = window.__glrec.end();
        const px = h.pixels ? window.__glrec.pixels(rp.gl()) : null;
        out.push({ i: h.i, label: h.ev, sha: rec.sha, n: rec.n, text: rec.sha === want[h.i] ? '' : rec.text, pixels: px, err });
      }
      window.__glrec.drain();
      return out;
    };
  }, engine ? opt('--seed', 'render-check') : null);

  const out = sink(RS);
  const sent = new Set();
  let batch = [], bins = [], size = 0, events = 0, bad = 0, badPx = 0, failed = 0;
  const report = [];
  const firstDiff = (a, b) => {
    const x = a.split('\n'), y = b.split('\n');
    let k = 0;
    while (k < x.length && k < y.length && x[k] === y[k]) k++;
    return { k, ts: x[k] ?? '(end)', rs: y[k] ?? '(end)', before: x.slice(Math.max(0, k - 3), k) };
  };
  const flush = async () => {
    if (!batch.length) return;
    const want = {};
    for (const l of batch) { const m = /^\{"k":"ev","i":(\d+)/.exec(l); if (m) want[m[1]] = expect.get(Number(m[1]))?.sha; }
    if (bins.length) await page.evaluate((b) => window.__fetchBins(b), bins);
    const res = await page.evaluate(([l, w]) => window.__feed(l, w), [batch, want]);
    batch = []; bins = []; size = 0;
    out.calls(res.map((r) => ({ ...r, text: r.text || '(same as ts)' })));
    for (const r of res) {
      events++;
      const t = expect.get(r.i);
      if (r.err) { failed++; if (report.length < maxDiff) report.push(`event ${r.i} (${r.label}): replay error: ${r.err}`); }
      if (!t || t.sha !== r.sha) {
        bad++;
        if (report.length < maxDiff) {
          const d = firstDiff(t ? readFileSync(`${TS}/calls/${t.sha}.txt`, 'utf8') : '', r.text);
          report.push(`event ${r.i} (${r.label}), call ${d.k} of ${t?.n} / ${r.n}:\n    ts ${d.ts}\n    rs ${d.rs}${d.before.length ? '\n    after ' + d.before.join('\n          ') : ''}`);
        }
      }
      if ((t?.pixels ?? null) !== (r.pixels ?? null)) {
        badPx++;
        if (report.length < maxDiff) report.push(`event ${r.i} (${r.label}): pixels ts ${t?.pixels} rs ${r.pixels}`);
      }
    }
    process.stdout.write(`\r${events} events replayed, ${bad} differ`);
  };

  const rl = createInterface({ input: createReadStream(`${TS}/inputs.jsonl`), crlfDelay: Infinity });
  for await (const line of rl) {
    for (const m of line.matchAll(/"sha256":"([0-9a-f]{64})"/g)) {
      if (sent.has(m[1])) continue;
      sent.add(m[1]);
      bins.push(m[1]);
    }
    batch.push(line);
    size += line.length;
    if (size > 32e6 || batch.length >= 400) await flush();
    if (report.length >= maxDiff) break;
  }
  await flush();
  const counts = await page.evaluate(() => window.__counts()).catch(() => []);
  await browser.close();
  if (counts.length) console.log(`\nengine: ${counts[0]} answers checked against the capture, ${counts[1]} from the capture alone (dimensions the Rust world lacks)`);
  const shots = tsCalls.filter((c) => c.pixels).length;
  console.log(`\n${events} of ${tsCalls.length} renderer calls replayed: ${bad} with other GL calls, ${failed} with replay errors; ${shots - badPx} of ${shots} checked frames pixel-identical`);
  if (report.length) console.log('first differences:\n  ' + report.join('\n  '));
  if (errors.length) console.log('page errors:\n  ' + errors.slice(0, 10).join('\n  '));
  return !bad && !badPx && !failed && events === tsCalls.length && !errors.length;
}
