// Bundles the demo into a single self-contained page.
//   node build.mjs          -> dist/index.html (open in a browser) and dist/artifact.html (fragment)
//   node build.mjs --test   -> also runs the generator across many seeds in Node
//   node build.mjs --rust   -> also dist/rust.html: the Rust engine (wasm, embedded) in one page
import { build } from 'esbuild';
import { readFileSync, writeFileSync, mkdirSync, existsSync, statSync } from 'node:fs';
import { execFileSync } from 'node:child_process';

mkdirSync('dist', { recursive: true });

if (process.argv.includes('--test')) {
  // every kind of thing is defined once, in src/content/: no code matches on a ground or prop id
  execFileSync('node', ['check-content.mjs'], { stdio: 'inherit' });
  for (const t of ['test-logic', 'test-world', 'test-determinism', 'test-settings', 'test-scale', 'test-rivers', 'test-features', 'test-dungeon', 'test-tiles', 'test-render']) {
    await build({ entryPoints: [`src/${t}.ts`], bundle: true, platform: 'node', outfile: `dist/${t}.cjs`, logLevel: 'warning' });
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
  entryPoints: ['src/main.ts'], bundle: true, format: 'iife', minify: true, target: 'es2020', write: false, logLevel: 'warning',
});
const script = js.outputFiles[0].text.replace(/<\/script/gi, '<\\/script');
const css = ['src/shell.css', 'src/ui/panels.css'].filter(existsSync).map((f) => readFileSync(f, 'utf8')).join('\n');
const body = readFileSync('src/page.html', 'utf8');
const fonts = 'https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600&family=Space+Grotesk:wght@500;600;700&display=swap';

const fragment = `<title>Poosheen Worldgen</title>
<meta name="claude:viewport-fit-sides" content="cover">
<link rel="stylesheet" href="${fonts}">
<style>
${css}
</style>
${body}
<script>
${script}
</script>
`;
writeFileSync('dist/artifact.html', fragment);
writeFileSync(
  'dist/index.html',
  `<!doctype html>\n<html lang="en">\n<head>\n<meta charset="utf-8">\n<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">\n<style>html,body{margin:0}</style>\n</head>\n<body>\n${fragment}</body>\n</html>\n`,
);
console.log(`built dist/index.html (${(fragment.length / 1024).toFixed(0)} kB)`);

if (process.argv.includes('--rust')) {
  // the wasm and its loader, as one module script (see rust/build-wasm.mjs)
  execFileSync('node', ['../rust/build-wasm.mjs'], { stdio: 'inherit' });
  const rust = readFileSync('../rust/target/wasm-pkg/rust-page.js', 'utf8').replace(/<\/script/gi, '<\\/script');
  // the same shell as the TS page (body and CSS); the Rust engine's start() fills it
  writeFileSync(
    'dist/rust.html',
    `<!doctype html>\n<html lang="en">\n<head>\n<meta charset="utf-8">\n<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">\n<title>Poosheen Worldgen (Rust)</title>\n<link rel="stylesheet" href="${fonts}">\n<style>html,body{margin:0}\n${css}\n</style>\n</head>\n<body>\n${body}<script type="module">\n${rust}</script>\n</body>\n</html>\n`,
  );
  console.log(`built dist/rust.html (${(statSync('dist/rust.html').size / 1024).toFixed(0)} kB)`);
}
