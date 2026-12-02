// Build the standalone terrain stage with the same Rust used by native tests.
import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
const file = (path) => fileURLToPath(new URL(path, import.meta.url));
execFileSync('cargo', ['build', '--manifest-path', file('../rust/Cargo.toml'), '--release', '-p', 'gen',
  '--example', 'terrain_inspector', '--target', 'wasm32-unknown-unknown'], { stdio: 'inherit' });
const wasm = readFileSync(file('../rust/target/wasm32-unknown-unknown/release/examples/terrain_inspector.wasm'));
const template = readFileSync(file('src/terrain-inspector.html'), 'utf8');
mkdirSync(file('dist'), { recursive: true });
writeFileSync(file('dist/terrain.html'), template.replace('__WASM_BYTES__', wasm.toString('base64')));
