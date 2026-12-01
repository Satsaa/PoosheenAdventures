// Bundles the demo into a single self-contained page.
//   node build.mjs          -> dist/index.html (open in a browser) and dist/artifact.html (fragment)
//   node build.mjs --test   -> also runs the generator across many seeds in Node
//   node build.mjs --rust   -> also dist/rust.html: the Rust engine (wasm, embedded) in one page
//   node build.mjs --rust --dev -> dist/rust-dev.html instead: a fast build (no LTO, no wasm-opt) whose
//                              shaders are read from rust/crates/gl/shaders/*.glsl at every page load,
//                              so a shader edit needs only a reload. Serve it: node serve.mjs
import { build } from 'esbuild';
import { readFileSync, writeFileSync, mkdirSync, existsSync, statSync, readdirSync } from 'node:fs';
import { execFileSync } from 'node:child_process';

mkdirSync('dist', { recursive: true });

if (process.argv.includes('--test')) {
  // every kind of thing is defined once, in src/content/: no code matches on a ground or prop id
  execFileSync('node', ['check-content.mjs'], { stdio: 'inherit' });
  for (const t of ['test-logic', 'test-world', 'test-determinism', 'test-settings', 'test-scale', 'test-rivers', 'test-features', 'test-dungeon', 'test-tiles', 'test-render']) {
    await build({ entryPoints: [`src/${t}.ts`], loader: { '.bmp': 'binary' }, bundle: true, platform: 'node', outfile: `dist/${t}.cjs`, logLevel: 'warning' });
  }
  execFileSync('node', ['dist/test-logic.cjs', '300'], { stdio: 'inherit' });
  execFileSync('node', ['dist/test-world.cjs', '300'], { stdio: 'inherit' });
  execFileSync('node', ['dist/test-determinism.cjs'], { stdio: 'inherit' });
  execFileSync('node', ['dist/test-settings.cjs', '300'], { stdio: 'inherit' });
  execFileSync('node', ['dist/test-scale.cjs'], { stdio: 'inherit' });
  execFileSync('node', ['dist/test-rivers.cjs', '200'], { stdio: 'inherit' });
  execFileSync('node', ['dist/test-features.cjs', '100'], { stdio: 'inherit' });
  execFileSync('node', ['dist/test-dungeon.cjs', '200'], { stdio: 'inherit' });
  execFileSync('node', ['dist/test-tiles.cjs', '120'], { stdio: 'inherit' });
  execFileSync('node', ['dist/test-render.cjs', '30'], { stdio: 'inherit' });
}

const js = await build({
  entryPoints: ['src/main.ts'], loader: { '.bmp': 'binary' }, bundle: true, format: 'iife', minify: true, target: 'es2020', write: false, logLevel: 'warning',
});
const script = js.outputFiles[0].text.replace(/<\/script/gi, '<\\/script');
const css = ['src/shell.css', 'src/ui/panels.css'].filter(existsSync).map((f) => readFileSync(f, 'utf8')).join('\n');
const body = readFileSync('src/page.html', 'utf8');
const fonts = 'https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600&family=Space+Grotesk:wght@500;600;700&display=swap';

// the page fragment around a script element (the Rust page differs from the TS one in that element only)
const fragmentWith = (scriptEl) => `<title>Poosheen Worldgen</title>
<meta name="claude:viewport-fit-sides" content="cover">
<link rel="stylesheet" href="${fonts}">
<style>
${css}
</style>
${body}
${scriptEl}
`;
const pageOf = (frag) => `<!doctype html>\n<html lang="en">\n<head>\n<meta charset="utf-8">\n<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">\n<style>html,body{margin:0}</style>\n</head>\n<body>\n${frag}</body>\n</html>\n`;
const fragment = fragmentWith(`<script>\n${script}\n</script>`);
writeFileSync('dist/artifact.html', fragment);
writeFileSync('dist/index.html', pageOf(fragment));
console.log(`built dist/index.html (${(fragment.length / 1024).toFixed(0)} kB)`);

if (process.argv.includes('--rust')) {
  const dev = process.argv.includes('--dev');
  // the wasm and its loader, as one module script (see rust/build-wasm.mjs)
  execFileSync('node', ['../rust/build-wasm.mjs', ...(dev ? ['--fast'] : [])], { stdio: 'inherit' });
  const rust = readFileSync('../rust/target/wasm-pkg/rust-page.js', 'utf8').replace(/<\/script/gi, '<\\/script');
  // dev: before the engine starts, every shader is read from disk (served by serve.mjs from the repo
  // root) into globalThis.__poosheenShaders, which the gl crate prefers to its built-in copies
  const shaders = readdirSync('../rust/crates/gl/shaders').filter((f) => f.endsWith('.glsl')).map((f) => f.slice(0, -5));
  const prelude = `<script>
globalThis.__poosheenShaders = {};
for (const name of ${JSON.stringify(shaders)}) {
  const r = new XMLHttpRequest();
  r.open('GET', '/rust/crates/gl/shaders/' + name + '.glsl?' + Date.now(), false);
  r.send();
  if (r.status === 200) globalThis.__poosheenShaders[name] = r.responseText;
  else console.warn('shader ' + name + ': ' + r.status + ', using the built-in one');
}
</script>
`;
  const file = dev ? 'dist/rust-dev.html' : 'dist/rust.html';
  // the same page as the TS one (body, CSS, head); only the script element differs, and start() fills it
  writeFileSync(file, pageOf(fragmentWith(`${dev ? prelude : ''}<script type="module">\n${rust}</script>`)));
  console.log(`built ${file} (${(statSync(file).size / 1024).toFixed(0)} kB)${dev ? ': node serve.mjs, then open http://localhost:8080/demo/dist/rust-dev.html' : ''}`);
}
