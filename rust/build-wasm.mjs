// Builds the Rust engine for the page: the `web` crate for wasm32 (profile release-wasm), its JS
// bindings (wasm-bindgen --target web), optimised with wasm-opt when there is one, and writes
//   rust/target/wasm-pkg/rust-page.js   one module script: the bindings and a loader that
//                                       instantiates the embedded wasm (base64, no fetch), sets
//                                       window.poosheenRust = { ...exports }, dispatches 'poosheen-rust',
//                                       then calls the exported `start()` if there is one (not on
//                                       `?glreplay`: the GL gate drives the page itself)
// The loader also makes globalThis.__poosheenPool: up to min(4, cores - 1) workers, started lazily
// from a Blob URL of the same bindings (as a classic script) and the module compiled once, so the
// page stays one file. Worker 0 generates worlds (`worker_generate`), the others bake ahead
// (`worker_bake`) and prepare terrain chunks (`worker_chunk`); results come back as canon::bin bytes. Without Worker or Blob URLs, or after a
// worker dies, the pool is gone (logged once) and everything runs on the page, with the same output.
//   node rust/build-wasm.mjs [--no-opt] [--fast]
// --fast: profile dev-wasm (no LTO, incremental) and no wasm-opt, for the dev page.
// Needs: rustup target wasm32-unknown-unknown; wasm-bindgen-cli of the same version as the crate
// (cargo install wasm-bindgen-cli --version <it>). wasm-opt: on PATH, or binaryen from npm in
// rust/.tools (npm install --no-save --prefix rust/.tools binaryen@132.0.0); without one the wasm
// is used as wasm-bindgen leaves it.
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, writeFileSync, statSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = dirname(fileURLToPath(import.meta.url));
const out = join(root, 'target/wasm-pkg');
const run = (cmd, args, opts = {}) => execFileSync(cmd, args, { stdio: 'inherit', cwd: root, ...opts });
const kB = (f) => `${(statSync(f).size / 1024).toFixed(0)} kB`;

const fast = process.argv.includes('--fast');
const profile = fast ? 'dev-wasm' : 'release-wasm';
run('cargo', ['build', '-q', '-p', 'web', '--target', 'wasm32-unknown-unknown', '--profile', profile]);
const raw = join(root, `target/wasm32-unknown-unknown/${profile}/web.wasm`);
mkdirSync(out, { recursive: true });
const localBindgen = join(root, '.tools/wasm-bindgen');
run(existsSync(localBindgen) ? localBindgen : 'wasm-bindgen', ['--target', 'web', '--no-typescript', '--out-dir', out, '--out-name', 'web', raw]);
let wasm = join(out, 'web_bg.wasm');
const sizes = [`rust ${kB(raw)}`, `bindgen ${kB(wasm)}`];

const optBin = [process.env.WASM_OPT, 'wasm-opt', join(root, '.tools/node_modules/.bin/wasm-opt')].find((b) => {
  if (!b) return false;
  try { execFileSync(b, ['--version'], { stdio: 'ignore' }); return true; } catch { return false; }
});
if (!fast && !process.argv.includes('--no-opt') && optBin) {
  const opt = join(out, 'web_opt.wasm');
  run(optBin, ['-Oz', '--enable-bulk-memory', '--enable-nontrapping-float-to-int', '--enable-sign-ext', '--enable-mutable-globals', wasm, '-o', opt]);
  wasm = opt;
  sizes.push(`wasm-opt ${kB(wasm)}`);
} else sizes.push(optBin ? 'wasm-opt skipped' : 'no wasm-opt found: not optimised');

const glue = readFileSync(join(out, 'web.js'), 'utf8');
// every class and function the crate exports (wasm-bindgen's own helpers are not exported this way)
const names = [...glue.matchAll(/^export (?:class|function) (\w+)/gm)].map((m) => m[1]).filter((n) => n !== 'initSync');
const b64 = readFileSync(wasm).toString('base64');
// The same bindings as a classic worker script (no `export`, no import.meta): a worker gets the
// compiled module from the page and runs the crate's `worker_*` exports on request.
const workerFns = names.filter((n) => n.startsWith('worker_'));
const workerSrc = `${glue.replace(/^export (?=(?:async )?function |class )/gm, '').replace(/^export \{[^}]*\};?$/gm, '').replace(/import\.meta\.url/g, 'self.location.href')}
const fns = { ${workerFns.join(', ')} };
let ready = null;
self.onmessage = async (e) => {
  const d = e.data;
  if (d.module) {
    ready = __wbg_init({ module_or_path: d.module });
    return;
  }
  try {
    await ready;
  } catch (err) {
    self.postMessage({ id: d.id, fail: 'init: ' + err });
    return;
  }
  let out;
  try {
    out = fns[d.fn](...d.args);
  } catch (err) {
    // an Err of the call (a string) is its answer; anything else (a trap) leaves this worker unusable
    if (typeof err === 'string') self.postMessage({ id: d.id, err });
    else self.postMessage({ id: d.id, fail: String(err) });
    return;
  }
  self.postMessage({ id: d.id, ok: out }, [out.buffer]);
};
`;
const page = `${glue}
// ---- loader: the wasm is embedded (base64)
{
  const s = atob(${JSON.stringify(b64)});
  const bytes = new Uint8Array(s.length);
  for (let i = 0; i < s.length; i++) bytes[i] = s.charCodeAt(i);
  const module = await WebAssembly.compile(bytes);
  await __wbg_init({ module_or_path: module });
  // Workers running the same module (built from a Blob URL: no extra file, no fetch). The page uses
  // them through globalThis.__poosheenPool and does the work itself where there are none.
  globalThis.__poosheenPool = null;
  let said = false;
  const noWorkers = (why) => {
    globalThis.__poosheenPool = null;
    if (!said) console.info('poosheen: no workers (' + why + '); everything runs on the page');
    said = true;
  };
  try {
    if (typeof Worker !== 'function' || typeof Blob !== 'function' || typeof URL.createObjectURL !== 'function') throw new Error('Worker or Blob URLs unavailable');
    const url = URL.createObjectURL(new Blob([${JSON.stringify(workerSrc)}], { type: 'text/javascript' }));
    const max = Math.max(1, Math.min(4, (navigator.hardwareConcurrency || 2) - 1));
    const workers = [];
    const pending = new Map();
    let next = 1, dead = false;
    const die = (why) => {
      if (dead) return;
      dead = true;
      for (const w of workers) w.terminate();
      for (const p of pending.values()) p.reject(new Error(why));
      pending.clear();
      noWorkers(why);
    };
    const spawn = () => {
      const w = new Worker(url, { name: 'poosheen-' + workers.length });
      w.onmessage = (e) => {
        const d = e.data, p = pending.get(d.id);
        if (!p) return;
        pending.delete(d.id);
        if (d.fail !== undefined) { p.reject(new Error(d.fail)); die(d.fail); }
        else p.resolve(d.ok !== undefined ? d.ok : String(d.err));
      };
      w.onerror = (e) => { e.preventDefault?.(); die('worker error' + (e.message ? ': ' + e.message : '')); };
      w.onmessageerror = () => die('message error');
      w.postMessage({ module });
      workers.push(w);
      return w;
    };
    spawn();
    // call(i, fn, args): worker i (made on first use, i < size) runs fn(...args); resolves with its
    // bytes, or with the error text the call returned; rejects when the workers are gone
    const call = (i, fn, args) => new Promise((resolve, reject) => {
      if (dead) return reject(new Error('no workers'));
      while (workers.length <= i) spawn();
      const id = next++;
      pending.set(id, { resolve, reject });
      // The chunk's scene snapshot is owned by this request and can move to the worker.
      workers[i].postMessage({ id, fn, args }, fn === 'worker_chunk' ? [args[0].buffer] : []);
    });
    globalThis.__poosheenPool = { size: max, call, generate: (seed, settings) => call(0, 'worker_generate', [seed, settings]) };
  } catch (e) {
    noWorkers(e && e.message ? e.message : String(e));
  }
  window.poosheenRust = { ${names.join(', ')} };
  window.dispatchEvent(new Event('poosheen-rust'));
  ${names.includes('start') ? "if (!new URLSearchParams(location.search).has('glreplay')) start();" : ''}
}
`;
writeFileSync(join(out, 'rust-page.js'), page);
console.log(`wasm: ${sizes.join(', ')}; page script ${kB(join(out, 'rust-page.js'))}`);
