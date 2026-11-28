// Pixel check of the renderer for refactors of the TS reference (phase 0.5): renders a fixed set of views
// of demo/dist/index.html in headless Chromium (SwiftShader) with a fake clock, seeded Math.random, no
// particles and no creature animation, and hashes each screenshot. The views are in views.mjs.
//   node parity/ts/render-check.mjs save     (keep the hashes as the baseline)
//   node parity/ts/render-check.mjs check    (render again and compare with the baseline)
//   add --png <dir> to also write the screenshots
// Build the page first: cd demo && node build.mjs
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { CONTEXT, LAUNCH, deterministic, driver, planViews, playwright, runViews } from './views.mjs';

const pw = playwright();
const args = process.argv.slice(2);
const cmd = args[0] ?? 'check';
const pngDir = args.includes('--png') ? args[args.indexOf('--png') + 1] : null;
const SEED = args.includes('--seed') ? args[args.indexOf('--seed') + 1] : 'render-check';
const page_ = resolve('demo/dist/index.html');
if (!existsSync(page_)) { console.error('no demo/dist/index.html: cd demo && node build.mjs'); process.exit(2); }
const base = `parity/out/render-${SEED}.json`;
mkdirSync('parity/out', { recursive: true });
if (pngDir) mkdirSync(pngDir, { recursive: true });

const browser = await pw.chromium.launch(LAUNCH);
const ctx = await browser.newContext(CONTEXT);
await ctx.route('**/*', (r) => (r.request().url().startsWith('file:') ? r.continue() : r.abort()));
await ctx.addInitScript(deterministic);
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
await page.goto(pathToFileURL(page_).href + '#' + SEED);
await page.waitForFunction(() => !!window.poosheen && !!window.poosheen.world(), null, { polling: 50 });

const plan = await planViews(page);
console.log(`${plan.length} views`);
const { settle } = driver(page);
const stage = page.locator('section.stage');
const out = {};
await runViews(page, plan, async (name) => {
  await settle();
  const f0 = await page.evaluate(() => window.__clock.frames());
  await page.waitForFunction((f) => window.__clock.frames() >= f + 4, f0, { polling: 50 });
  const png = await stage.screenshot();
  out[name] = createHash('sha256').update(png).digest('hex');
  if (pngDir) writeFileSync(`${pngDir}/${name}.png`, png);
});
await browser.close();
if (errors.length) console.log('page errors:\n  ' + errors.join('\n  '));
if (cmd === 'save') { writeFileSync(base, JSON.stringify(out, null, 1)); console.log(`saved ${Object.keys(out).length} view hashes: ${base}`); process.exit(errors.length ? 1 : 0); }
if (!existsSync(base)) { console.error('no baseline: run save first'); process.exit(2); }
const was = JSON.parse(readFileSync(base, 'utf8'));
let diff = 0;
for (const k of new Set([...Object.keys(was), ...Object.keys(out)])) if (was[k] !== out[k]) { diff++; console.log(`DIFF ${k}${k in out ? '' : ' (missing)'}${k in was ? '' : ' (new)'}`); }
console.log(diff ? `${diff} of ${Object.keys(was).length} views differ` : `pixel-identical to the baseline (${Object.keys(out).length} views)`);
process.exit(diff || errors.length ? 1 : 0);
