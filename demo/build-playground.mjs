// Bundle the JS playground as a single file that also works offline on a phone.
import { build } from 'esbuild';
import { fileURLToPath } from 'node:url';
import { readFile, mkdir, writeFile } from 'node:fs/promises';
const dir=new URL('./src/terrain-playground/',import.meta.url);
const {outputFiles}=await build({entryPoints:[fileURLToPath(new URL('playground.js',dir))],bundle:true,format:'iife',write:false});
const html=await readFile(new URL('index.html',dir),'utf8');
const script=outputFiles[0].text.replace(/<\/script/gi,'<\\/script');
const dist=new URL('dist/',import.meta.url);
await mkdir(dist,{recursive:true});
await writeFile(new URL('terrain-playground.html',dist),html.replace('<script type="module" src="./playground.js"></script>',()=>'<script>'+script+'</script>'));
