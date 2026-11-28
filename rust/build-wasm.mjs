// Builds the Rust engine for the page: the `web` crate for wasm32 (profile release-wasm), its JS
// bindings (wasm-bindgen --target web), optimised with wasm-opt when there is one, and writes
//   rust/target/wasm-pkg/rust-page.js   one module script: the bindings and a loader that
//                                       instantiates the embedded wasm (base64, no fetch), sets
//                                       window.poosheenRust = { ...exports }, dispatches 'poosheen-rust',
//                                       then calls the exported `start()` if there is one (not on
//                                       `?glreplay`: the GL gate drives the page itself)
//   node rust/build-wasm.mjs [--no-opt]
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

run('cargo', ['build', '-q', '-p', 'web', '--target', 'wasm32-unknown-unknown', '--profile', 'release-wasm']);
const raw = join(root, 'target/wasm32-unknown-unknown/release-wasm/web.wasm');
mkdirSync(out, { recursive: true });
run('wasm-bindgen', ['--target', 'web', '--no-typescript', '--out-dir', out, '--out-name', 'web', raw]);
let wasm = join(out, 'web_bg.wasm');
const sizes = [`rust ${kB(raw)}`, `bindgen ${kB(wasm)}`];

const optBin = [process.env.WASM_OPT, 'wasm-opt', join(root, '.tools/node_modules/.bin/wasm-opt')].find((b) => {
  if (!b) return false;
  try { execFileSync(b, ['--version'], { stdio: 'ignore' }); return true; } catch { return false; }
});
if (!process.argv.includes('--no-opt') && optBin) {
  const opt = join(out, 'web_opt.wasm');
  run(optBin, ['-Oz', '--enable-bulk-memory', '--enable-nontrapping-float-to-int', '--enable-sign-ext', '--enable-mutable-globals', wasm, '-o', opt]);
  wasm = opt;
  sizes.push(`wasm-opt ${kB(wasm)}`);
} else sizes.push(optBin ? 'wasm-opt skipped' : 'no wasm-opt found: not optimised');

const glue = readFileSync(join(out, 'web.js'), 'utf8');
// every class and function the crate exports (wasm-bindgen's own helpers are not exported this way)
const names = [...glue.matchAll(/^export (?:class|function) (\w+)/gm)].map((m) => m[1]).filter((n) => n !== 'initSync');
const b64 = readFileSync(wasm).toString('base64');
const page = `${glue}
// ---- loader: the wasm is embedded (base64)
{
  const s = atob(${JSON.stringify(b64)});
  const bytes = new Uint8Array(s.length);
  for (let i = 0; i < s.length; i++) bytes[i] = s.charCodeAt(i);
  await __wbg_init({ module_or_path: bytes });
  window.poosheenRust = { ${names.join(', ')} };
  window.dispatchEvent(new Event('poosheen-rust'));
  ${names.includes('start') ? "if (!new URLSearchParams(location.search).has('glreplay')) start();" : ''}
}
`;
writeFileSync(join(out, 'rust-page.js'), page);
console.log(`wasm: ${sizes.join(', ')}; page script ${kB(join(out, 'rust-page.js'))}`);
