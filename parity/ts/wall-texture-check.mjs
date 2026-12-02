// Run from the repository root: node parity/ts/wall-texture-check.mjs [--png /tmp/walls.png]
// Draw the native composer's instances and actual atlas with the shipped WebGL terrain program.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join, resolve } from 'node:path';
import { createRequire } from 'node:module';
import { LAUNCH, playwright } from './views.mjs';

const selectedScene = process.argv.includes('--scene') ? process.argv[process.argv.indexOf('--scene') + 1] : null;
const png = process.argv.includes('--png') ? process.argv[process.argv.indexOf('--png') + 1] : null;
const scale = process.argv.includes('--scale') ? Number(process.argv[process.argv.indexOf('--scale')+1]) : 2;
assert([1,2,4].includes(scale), '--scale must be 1, 2 or 4');
const dir = mkdtempSync(join(tmpdir(), 'poosheen-wall-textures-'));
let browser;
try {
  execFileSync(
    'cargo',
    ['run', '--quiet', '--release', '--manifest-path', 'rust/Cargo.toml', '-p', 'render', '--example', 'wall_texture_fixture', '--', dir, String(scale)],
    { stdio: 'inherit' },
  );
  const require = createRequire(resolve('demo/package.json'));
  const { outputFiles } = await require('esbuild').build({
    stdin: {
      contents:
        `export * from './src/render/lit/gl';
         export { wallTile } from './src/render/bake/wallTiles';
         export { cliffContact } from './src/render/bake/ground';
         export { GROUND_IDS, tile } from './src/content';
         export { KIND, patternsFor } from './src/core/shape';
         export { InstBuf } from './src/render/lit/compose';
         export { WallContacts } from './src/render/lit/wallContacts';
         export { drawWallTiles } from './src/render/lit/wallTiles';
         export { SPRITE_VS, SPRITE_FS, LIGHT_FS, CASTBLIT_FS, FULL_VS } from './src/render/lit/shaders';`,
      resolveDir: resolve('demo'),
    },
    globalName: 'gpu',
    bundle: true,
    write: false,
  });
  const shaders = ['SPRITE_VS', 'SPRITE_FS', 'FULL_VS', 'CASTBLIT_FS', 'LIGHT_FS'].map((name) =>
    readFileSync(`rust/crates/gl/shaders/${name}.glsl`, 'utf8'),
  );
  browser = await playwright().chromium.launch(LAUNCH);
  const page = await browser.newPage({ viewport: { width: 1560, height: 900 }, deviceScaleFactor: 1 });
  await page.route('http://fixture.test/**', (route) => {
    const name = basename(new URL(route.request().url()).pathname);
    if (!name) return route.fulfill({ contentType: 'text/html', body: '<!doctype html><meta charset="utf-8"><main></main>' });
    return route.fulfill({ body: readFileSync(join(dir, name)) });
  });
  await page.goto('http://fixture.test/');
  await page.addScriptTag({ content: outputFiles[0].text });
  await page.addStyleTag({
    content: `
    *{box-sizing:border-box}body{margin:0;background:#171c20;color:#e8e7dd;font:16px sans-serif}
    main{display:inline-flex;gap:22px;padding:22px}figure{margin:0}figcaption{font-weight:600;margin:0 0 10px}
    canvas{display:block;image-rendering:pixelated}section{margin-top:20px}table{width:100%;border-spacing:0 6px}th,td{font-size:13px;font-weight:400;text-align:left;color:#c9d2ce}td canvas{width:48px;height:auto}
  `,
  });
  const summary = await page.evaluate(async ({ shaders, selectedScene }) => {
    const { program, texture, framebuffer } = window.gpu;
    const meta = await (await fetch('manifest.json')).json();
    const load = async (name) => new Uint8Array(await (await fetch(name)).arrayBuffer());
    const names = ['albedo', 'normal', 'emissive', 'top'];
    const atlas = await Promise.all(names.map(load));
    const colors = [
      [255, 0, 0],
      [0, 255, 0],
      [0, 0, 255],
      [255, 0, 255],
    ];
    const families = ['straight', 'diagonal', 'inside', 'outside', 'stairs'];
    const tagged = atlas[0].slice(),
      noContacts = atlas[0].slice();
    const wallFrames = meta.frames.filter((f) => f.key.startsWith('wall:'));
    if (!wallFrames.length) throw Error('Terrain atlas has no wall material frames');
    const materialFrames = wallFrames.filter(f => [meta.stone, meta.brick, meta.ice, meta.sand, meta.stairs].includes(f.key));
    for (const f of [...materialFrames, ...meta.frames.filter(f => f.key.startsWith('cliff-contact:'))]) {
      const id = Number(f.key.split(':')[1]);
      const baked = f.key.startsWith('wall:') ? gpu.wallTile(id, f.variant, meta.scale) : gpu.cliffContact(id, meta.scale);
      for (const [layer, src] of [baked.alb, baked.nrm, baked.emi, baked.top].entries()) {
        const channels = layer === 3 ? 2 : 4;
        for (let y = 0; y < f.h; y++)
          for (let x = 0; x < f.w * channels; x++) {
            const index = ((f.y + y) * meta.w + f.x) * channels + x;
            if (src[y * baked.w * channels + x] !== atlas[layer][index])
              throw Error(`Rust and TS wall bakes differ for ${f.key} variant ${f.variant}, layer ${layer}, texel ${Math.floor(x/channels)},${y}`);
          }
      }
    }
    for (const f of meta.frames) {
      for (let y = 0; y < f.h; y++)
        for (let x = 0; x < f.w; x++) {
          const i = ((f.y + y) * meta.w + f.x + x) * 4;
          if (f.key.startsWith('wall:')) tagged.set(f.key === meta.stairs ? [255, 255, 0] : colors[f.variant >= 24 ? 2 + f.variant % 2 : f.variant >= 12 ? 1 : (f.variant % 6) % 4], i);
          else noContacts[i + 3] = 0;
        }
    }

    // Compose the demo triangles independently with the fixture's terrain and atlas.
    const wallAtlas = gpu.GROUND_IDS.reduce((all, g) => {
      const key = 'wall:' + (gpu.tile(g).faceGround ?? g);
      all[g] = wallFrames.filter(f => f.key === key).map(f => ({
        ...f, w: f.w / meta.scale, h: f.h / meta.scale, s: meta.scale,
      }));
      return all;
    }, []);
    async function checkComposition(s, native) {
      const [ground, fits, lift] = await Promise.all(['ground', 'fits', 'lift'].map(ext => load(s.id + '.' + ext)));
      const field = {
        w: s.w, h: s.h, lift: i => lift[4*i], kind: i => lift[4*i+1],
        pat: gpu.patternsFor(s.id === 'dungeon' ? 'interior' : 'overworld'),
      };
      const demo = new gpu.InstBuf(), contacts = new gpu.WallContacts(s.w, s.h);
      for (let y = 0; y < s.h; y++) for (let x = 0; x < s.w; x++) {
        const i = y*s.w+x;
        if (!(field.kind(i) & gpu.KIND.SLOPED)) continue;
        gpu.drawWallTiles(demo, wallAtlas, ground, field, x, y, s.top + 16*y,
          [fits[2*i]/255, fits[2*i+1]/255], contacts);
      }
      let j = 0;
      for (let i = 0; i < native.length; i += 16) {
        if (native[i+11] < 16777216 || native[i+11] >= 16908288) continue;
        for (let k = 0; k < 16; k++) if (native[i+k] !== demo.f[j+k])
          throw Error(`${s.id} wall triangle ${j/16} at ${native[i]/16},${(native[i+1]-s.top)/16}: field ${k} differs (${native[i+k]} vs ${demo.f[j+k]})`);
        j += 16;
      }
      if (j !== 16*demo.n) throw Error(`${s.id} composed ${j/16} native wall triangles and ${demo.n} demo triangles`);
    }

    async function scene(s) {
      const px = 16 * meta.scale,
        w = s.w * px,
        h = s.h * px;
      const gl = document.createElement('canvas').getContext('webgl2');
      if (!gl) throw Error('WebGL2 required');
      const native = program(gl, shaders[0], shaders[1], 'native wall terrain');
      const demo = program(gl, gpu.SPRITE_VS, gpu.SPRITE_FS, 'demo wall terrain');
      gl.viewport(0, 0, w, h);
      const targets = Array.from({ length: 4 }, () => texture(gl, w, h));
      gl.bindFramebuffer(gl.FRAMEBUFFER, framebuffer(gl, targets));
      const data = atlas;
      const texNames = ['uA', 'uN', 'uE', 'uHB'];
      const textures = data.map((bytes, i) => {
        gl.activeTexture(gl.TEXTURE0 + i);
        const rg = i === 3;
        const t = texture(gl, meta.w, meta.h, {
          internal: rg ? gl.RG8 : gl.RGBA8,
          format: rg ? gl.RG : gl.RGBA,
          data: bytes.length ? bytes : null,
        });

        return t;
      });
      const activate = (p) => {
        gl.useProgram(p.p);
        texNames.forEach((name, i) => gl.uniform1i(p.u[name], i));
        gl.uniform2f(p.u.uTarget, w, h);
        gl.uniform2f(p.u.uOff, 0, -s.top * meta.scale);
        gl.uniform1f(p.u.uK, meta.scale);
        gl.uniform1f(p.u.uS, meta.scale);
        gl.uniform1f(p.u.uBlock, 1);
        gl.uniform1f(p.u.uFade, 1);
      };
      activate(native);
      const inst = new Float32Array((await load(s.id + '.instances')).buffer);
      await checkComposition(s, inst);
      const bind = (arr) => {
        gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
        gl.bufferData(gl.ARRAY_BUFFER, arr, gl.STATIC_DRAW);
      };
      bind(new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]));
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
      bind(inst);
      for (let k = 0; k < 4; k++) {
        gl.enableVertexAttribArray(k + 1);
        gl.vertexAttribPointer(k + 1, 4, gl.FLOAT, false, 64, k * 16);
        gl.vertexAttribDivisor(k + 1, 1);
      }
      const draw = (pixels) => {
        gl.activeTexture(gl.TEXTURE0);
        gl.bindTexture(gl.TEXTURE_2D, textures[0]);
        gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, meta.w, meta.h, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
        gl.clear(gl.COLOR_BUFFER_BIT);
        gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, inst.length / 16);
        const out = new Uint8Array(w * h * 4);
        gl.readBuffer(gl.COLOR_ATTACHMENT0);
        gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, out);
        if (gl.getError() !== gl.NO_ERROR) throw Error('Failed to draw wall texture fixture');
        return out;
      };
      const actual = draw(atlas[0]);
      const readTarget = (index) => {
        const bytes = new Uint8Array(w * h * 4);
        gl.readBuffer(gl.COLOR_ATTACHMENT0 + index);
        gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, bytes);
        return bytes;
      };
      const normals = readTarget(1),
        ids = readTarget(3);
      activate(demo);
      const demoPixels = draw(atlas[0]);
      for (let i = 0; i < w * h; i++) {
        if (ids[i * 4 + 2] & 128 && [0, 1, 2, 3].some((k) => demoPixels[4 * i + k] !== actual[4 * i + k]))
          throw Error(`${s.id}: demo and native wall shaders differ at texel ${i % w},${Math.floor(i / w)}`);
      }
      activate(native);
      const reference = await load(s.id + '.reference');
      const angles = new Set();
      for (let i = 0; i < w * h; i++) {
        const dir = reference[3 * i];
        if (!dir || ids[4 * i + 2] & 64) continue;
        angles.add(dir);
        if (!(ids[4 * i + 2] & 128) || Math.abs(normals[4 * i + 3] - reference[3 * i + 1]) > 2)
          throw Error(
            `${s.id} surface or face ID differs from the terrain model at texel ${i % w},${Math.floor(i / w)} dir=${dir} height=${normals[4 * i + 3]} expected=${reference[3 * i + 1]}`,
          );
        const code = ids[4 * i + 3];
        if ((code >> 5) + 1 === dir && Math.abs((code & 31) - reference[3 * i + 2]) > 1)
          throw Error(`${s.id} slope angle differs from its geometry at texel ${i % w},${Math.floor(i / w)} dir=${dir}`);
      }
      if (s.id === 'cliffs' && angles.size !== 8) throw Error('Fixture missed a compass direction');
      const probe = draw(tagged),
        plain = draw(noContacts);
      const family = (x, y) => {
        const i = (y * w + x) * 4;
        if (actual[i] === probe[i] && actual[i + 1] === probe[i + 1] && actual[i + 2] === probe[i + 2]) return -1;
        const [r, g, b] = probe.subarray(i, i + 3);
        if (r > 60 && g > 60 && b < 30) return 4;
        if (r > 60 && b > 60 && g < 30) return 3;
        if (b > 60 && r < 30 && g < 30) return 2;
        if (g > 60 && r < 30 && b < 30) return 1;
        if (r > 60 && b < 30 && g < 30) return 0;
        return -1;
      };
      const counts = [0, 0, 0, 0, 0];
      let contacts = 0;
      for (let y = 0; y < h; y++)
        for (let x = 0; x < w; x++) {
          const f = family(x, y);
          if (f >= 0) counts[f]++;
          const i = 4 * (y * w + x);
          if (plain[i] !== actual[i] || plain[i + 1] !== actual[i + 1] || plain[i + 2] !== actual[i + 2]) {
            contacts++;
            if (f >= 0) throw Error('Changing wall art overwrote a ground contact');
          }
        }
      if (s.id === 'mixed') {
        // The isolated southeast snow cut is surrounded by stone on its crest. Inspect
        // the base atlas frame before relief blending: its diagonal and both wings
        // must all select the same snow tile, including the pieces on adjacent cells.
        const snowJoin = wallFrames.find(f => f.key === meta.ice && f.variant === 23);
        const snowPlanes = new Set();
        for (let i=0; i<inst.length; i+=16) {
          if (inst[i] < 36*16 || inst[i+11] < 16777216 || ((inst[i+11]-16777216) >> 15) !== 3) continue;
          const dir = (Math.abs(inst[i+15]) >> 16) & 15;
          if (inst[i+4] % 8192 !== snowJoin.x || inst[i+5] % 8192 !== snowJoin.y)
            throw Error(`Snow cut selected a different material on direction ${dir} at ${inst[i]/16},${(inst[i+1]-s.top)/16}`);
          snowPlanes.add(dir);
        }
        if ([1,4,6].some(dir => !snowPlanes.has(dir))) throw Error('Snow cut missed its diagonal or a straight wing');
        // Tag the two materials and change only their relief. Every changed material pixel
        // must still belong to the same face and retain the same height and visibility owner.
        const reliefRange={};
        const marked = atlas[0].slice(), highIce = atlas[3].slice(), highRock = atlas[3].slice();
        for (const f of wallFrames.filter(f => f.key===meta.ice || f.key===meta.stone)) {
          const ice = f.key === meta.ice;
          let minimum=255,maximum=0;
          for (let y=0;y<f.h;y++) for (let x=0;x<f.w;x++) {
            const j=(f.y+y)*meta.w+f.x+x;
            marked.set(ice ? [0,240,240] : [230,0,0],4*j);
            minimum=Math.min(minimum,atlas[3][2*j+1]); maximum=Math.max(maximum,atlas[3][2*j+1]);
            highIce[2*j+1]=ice ? 255 : 0;
            highRock[2*j+1]=ice ? 0 : 255;
          }
          if (maximum-minimum<8) throw Error(`Missing baked blend relief in ${f.key} variant ${f.variant}`);
          if (f.variant===4) reliefRange[ice ? 'ice' : 'rock']=[minimum,maximum];
        }
        const renderHeight = (relief) => {
          gl.activeTexture(gl.TEXTURE3);
          gl.bindTexture(gl.TEXTURE_2D,textures[3]);
          gl.texSubImage2D(gl.TEXTURE_2D,0,0,0,meta.w,meta.h,gl.RG,gl.UNSIGNED_BYTE,relief);
          return draw(marked);
        };
        const textured=draw(marked), ice=renderHeight(highIce), rock=renderHeight(highRock);
        const rockIds=readTarget(3), rockNormals=readTarget(1);
        // The two-storey cut's crest ends at x=42. Its middle stamp has its own atlas
        // boundary at x=42.5. Relief must act at the crest and leave the atlas seam invisible.
        const stampEdge={southStone:0,southSnow:0,eastStone:0,eastSnow:0,straight:0,wing:0,eastCap:0,diagonal:0};
        const cutBoundaryColumns = new Set(), cutBoundaryRows = new Set();
        for(let y=0;y<h;y++) for(let x=41*px;x<45*px;x++) {
          const i=4*(y*w+x), wx=(x+0.5)/px, wy=(y+0.5)/px;
          if (!(ids[i+2]&128)) continue;
          const dir=1+(ids[i+3]>>5);
          if (dir===1 && wy>11.05 && wy<12.95 && Math.abs(wx-42)<0.26 && textured[i]!==textured[i-4])
            cutBoundaryColumns.add(x);
          if (dir===1 && wy>12.05 && wy<12.75) {
            if (Math.abs(wx-42)<0.24 && ice[i]!==rock[i])
              stampEdge[wx<42?'southStone':'southSnow']++;
            if (Math.abs(wx-42.5)<0.13) {
              if (textured[i]!==0 || ice[i]!==0 || rock[i]!==0)
                throw Error(`Snow cut changes material at its internal atlas seam at ${wx},${wy}`);
              stampEdge[wx<42.5?'straight':'wing']++;
            }
          }
          if (dir===4 && wx>43.6 && wx<44.4 && Math.abs(wy-9)<0.24) {
            if (ice[i]!==rock[i]) stampEdge[wy<9?'eastStone':'eastSnow']++;
            if (textured[i]!==textured[i-4*w]) cutBoundaryRows.add(y);
          }
          // The lower east cap meets a perpendicular square-corner triangle. That
          // triangle lies on the same straight physical plane all the way to its toe.
          if (dir===4 && wx>44.35 && wx<44.95 && wy>9.3 && wy<11.7) {
            if (textured[i]!==0 || ice[i]!==0 || rock[i]!==0)
              throw Error(`The lower east cap changes material inside its own crest at ${wx},${wy}`);
            if (wx>44.55 && wy<10.95 && family(x,y)!==0)
              throw Error(`The east plane selected a corner beyond its lower join tile at ${wx},${wy}`);
            stampEdge.eastCap++;
          }
          if (dir!==6) continue;
          // Along this southeast strip, toe (44+t,14-t) displaces (-z,-2z).
          const z=(58-wx-wy)/3, t=wx-44+z;
          if (z<0.6 || z>1.4 || t<0.02 || t>0.98) continue;
          if (textured[i]!==0 || ice[i]!==0 || rock[i]!==0)
            throw Error(`Straight relief leaked into the snow diagonal at ${wx},${wy}`);
          stampEdge.diagonal++;
        }
        if (Object.values(stampEdge).some(n=>n<3*meta.scale) || cutBoundaryColumns.size<2 || cutBoundaryRows.size<2)
          throw Error('Missing relief at the cut crest or its straight join '+JSON.stringify({...stampEdge,bakedColumns:cutBoundaryColumns.size,bakedRows:cutBoundaryRows.size}));
        stampEdge.bakedColumns=cutBoundaryColumns.size;
        stampEdge.bakedRows=cutBoundaryRows.size;
        const regions = { southUpper: 0, southLower: 0, diagonal: 0, corner: 0 };
        let bakedIce=0, bakedRock=0, reliefSteps=0;
        const edges=new Set();
        for(let y=0;y<h;y++) for(let x=0;x<w;x++) {
          const i=4*(y*w+x);
          if (!(ids[i+2]&128)) continue;
          if (ids.slice(i,i+4).some((c,k)=>c!==rockIds[i+k]) || normals[i+3]!==rockNormals[i+3])
            throw Error('A material join changed the wall geometry or visibility owner');
          if (ice[i]===rock[i]) continue;
          if (ice[i]!==0 || rock[i]!==230) throw Error('Higher baked relief should win the join');
          const dir=1+(ids[i+3]>>5);
          if (dir===1 && x<18*px) regions[y<13*px ? 'southUpper' : 'southLower']++;
          if (x>=22*px && [2,3].includes(family(x,y))) regions.corner++;
          if (dir>=5) regions.diagonal++;
          if (textured[i]===0) bakedIce++;
          else if (textured[i]===230) bakedRock++;
          if (dir===1 && x>8.6*px && x<9.4*px && y>=12*px && y<14*px) {
            if (textured[i]!==textured[i-4]) { edges.add(x); reliefSteps++; }
          }
        }
        const center=(x,y)=>textured[4*(Math.floor(y*px)*w+Math.floor(x*px))];
        for (const y of [12.1,12.95,13.05,13.9]) {
          if (center(8.5,y)!==230 || center(9.5,y)!==0)
            throw Error('One 1×2 south-facing panel changed material halfway up its wall');
        }
        if (Object.values(regions).some(n=>n<12) || !bakedIce || !bakedRock || reliefSteps<8 || edges.size<3)
          throw Error('Missing relief-driven wall joins '+JSON.stringify({regions,bakedIce,bakedRock,reliefSteps,steps:edges.size}));
        const full = document.createElement('canvas');
        full.width=w; full.height=h;
        full.getContext('2d').putImageData(new ImageData(new Uint8ClampedArray(actual.buffer),w,h),0,0);
        const preview=document.querySelector('figure:last-child') ?? document.querySelector('main');
        const detail=document.createElement('section');
        const title=document.createElement('figcaption');
        title.textContent='Ice and rock on straight and angled walls';
        detail.append(title);
        // Pixel zoom of the actual rendered atlas, including both halves of the south wall.
        const panel=document.createElement('canvas');
        panel.width=10*px; panel.height=5*px;
        const ctx=panel.getContext('2d');
        ctx.drawImage(full,7*px,12*px,5*px,2*px,0,0,5*px,2*px);
        ctx.drawImage(full,2.25*px,8.5*px,5*px,3*px,0,2*px,5*px,3*px);
        ctx.drawImage(full,40.5*px,9.1*px,5*px,5*px,5*px,0,5*px,5*px);
        panel.style.width=(panel.width*2)+'px';
        detail.append(panel); preview.append(detail);
        gl.getExtension('WEBGL_lose_context')?.loseContext();
        return {id:s.id,counts,contacts,reliefRange,materialJoinPixels:regions,bakedEdgePositions:edges.size,stampEdge};
      }
      if (s.id === 'cliffs') {
        // Follow each edge through several tiles. The lip is displaced by the actual width
        // of the face; the long south-facing slope has a different displacement in Y.
        for (const [cx,cy,sx,sy] of [[22.5,4.5,-1,-1],[33.5,4.5,1,-1],[33.5,14.5,1,1],[22.5,14.5,-1,1]]) {
          for (let k=-14; k<=14; k++) {
            const t=k/8, tx=cx+t, ty=cy-t*sx*sy;
            const change=(x,y) => {
              const i=4*(Math.floor(y*px)*w+Math.floor(x*px));
              if (ids[i+2]&128) throw Error(`Expected ground beside cut at ${x},${y}`);
              for (let c=0;c<3;c++) if (actual[i+c]!==demoPixels[i+c]) throw Error('Diagonal contact shader parity');
              return actual[i]-plain[i];
            };
            const rimX=tx-sx, rimY=ty-sy*(sy>0 ? 2 : 1);
            if (change(tx+sx*0.02,ty+sy*0.02)>=0 || change(rimX-sx*0.02,rimY-sy*0.02)>=0)
              throw Error(`Missing diagonal foot or lip along (${tx},${ty}), direction ${sx},${sy}: ${change(tx+sx*0.02,ty+sy*0.02)},${change(rimX-sx*0.02,rimY-sy*0.02)}`);
            if (change(tx+sx*0.24,ty+sy*0.24)!==0 || change(rimX-sx*0.24,rimY-sy*0.24)!==0)
              throw Error('Contact continued beyond its baked strip');
          }
        }
      }
      const sample = (x, y) => family(Math.floor(x * px), Math.floor(y * px));
      const expectFamily = (x, y, expected) => {
        const seen = sample(x, y);
        if (seen !== expected)
          throw Error(`${s.id} (${x},${y}): expected ${families[expected] ?? 'ground'}, saw ${families[seen] ?? 'ground'}`);
      };
      const facing = (x, y, want) => {
        const i = Math.floor(y * px) * w + Math.floor(x * px);
        const dir = 1 + (ids[4 * i + 3] >> 5);
        if (!(ids[4 * i + 2] & 128) || dir !== want) throw Error(`${s.id} (${x},${y}): expected wall facing ${want}, saw ${dir}`);
      };
      let diagonalSamples;
      if (['cliffs', 'stacked', 'sandstone'].includes(s.id)) {
        // Encode the atlas address and frame into RGB, leaving the actual terrain mesh,
        // sprite shader, clip tests and depth untouched. A native map-space tile advances
        // by one authored texel for each screen texel even on an angled face.
        const key = s.id === 'sandstone' ? meta.sand : meta.stone;
        const frames = wallFrames.filter(f => f.key === key);
        // A cap can share an atlas origin with the top half of its stacked frame.
        const panelId = variant => variant < 12 ? variant % 6 : variant - ((variant - 12) & 2);
        const marked = atlas[0].slice();
        for (const f of frames) {
          for (let y = 0; y < f.h; y++) for (let x = 0; x < f.w; x++) {
            const i = 4 * ((f.y + y) * meta.w + f.x + x);
            marked.set([x, y & 255, 64 + 2 * panelId(f.variant) + (y >>> 8)], i);
          }
        }
        const probe = draw(marked);
        const selected = (i) => (probe[i+2] - 64) >> 1;
        const sourceY = (i) => probe[i+1] + ((probe[i+2] - 64) & 1) * 256;
        const tags = [0,0,0,0], pages = [0,0];
        let exactSteps = 0;
        for (const {x: tx, y: ty, sx, sy, ends, levels} of s.cuts) {
          const south = sy > 0, depth = south ? 2 : 1, joined = levels > 1;
          const variant = ends ? 12 + (ends-1)*4 + Number(south) + 2*Number(joined) : (south ? 5 : 1) + 6*Number(joined);
          const id = panelId(variant);
          const f = frames.find(candidate => candidate.variant === variant);
          const panelH = px * (1 + depth);
          if (!f || f.w !== 2*px || f.h !== panelH*(joined ? 2 : 1)) {
            throw Error(`${s.id}: missing map-space diagonal frame ${variant} for ${ends} endpoints`);
          }
          const dir = south ? (sx > 0 ? 6 : 7) : (sx > 0 ? 5 : 8);
          const left = Math.max(0, (tx - (sx > 0 ? levels : 0)) * px);
          const right = Math.min(w, (tx + 1 + (sx < 0 ? levels : 0)) * px);
          const top = Math.max(0, (ty - (sy > 0 ? levels * depth : 0)) * px);
          const bottom = Math.min(h, (ty + 1 + (sy < 0 ? levels * depth : 0)) * px);
          let sampled = 0;
          for (let y = top + 1; y < bottom - 1; y += meta.scale) for (let x = left + 1; x < right - 1; x += meta.scale) {
            const wx = (x + .5)/px, wy = (y + .5)/px;
            const height = (sx*(tx+.5-wx) + sy*(ty+.5-wy))/(1+depth);
            const t = sx > 0 ? wx + height - tx : 1 - (wx - height - tx);
            // Points well inside this cut's diagonal face; skip page boundaries where
            // the next pixel legitimately switches from the cap to a body tile.
            if (t <= .12 || t >= .88 || height <= .08 || height >= levels - .08) continue;
            const progress = levels - height;
            if (Math.abs(progress - Math.round(progress-.5) - .5) < .07) continue;
            const i = 4*(y*w+x);
            if (reference[3*(y*w+x)] !== dir) continue;
            const body = joined && progress > .5 && progress < levels - .5;
            if (selected(i) !== id || Number(sourceY(i) >= panelH) !== Number(body)) {
              throw Error(`${s.id} cut (${tx},${ty}) ends=${ends} expected frame ${variant} ${body ? 'body' : 'cap'} at ${x},${y}, saw ${selected(i)} row ${sourceY(i)}`);
            }
            const pageProgress = progress - (body ? .5 : 0);
            const down = pageProgress - Math.floor(pageProgress);
            const expectedX = Math.floor(px*(t + down));
            const expectedY = Math.floor(px*(1 - t + depth*down)) + (body ? panelH : 0);
            if (Math.abs(probe[i] - expectedX) > 1 || Math.abs(sourceY(i) - expectedY) > 1)
              throw Error(`${s.id} cut (${tx},${ty}) at ${x},${y} samples ${probe[i]},${sourceY(i)}; expected projected tile texel ${expectedX},${expectedY}`);
            const texel = 4 * ((f.y + sourceY(i))*meta.w + f.x + probe[i]);
            if ([0,1,2].some(k => actual[i+k] !== atlas[0][texel+k])) throw Error('Wall pixels differ from the selected atlas tile');
            for (const [j, dx, dy] of [[i+4, sx, 0], [i+4*w, 0, sy]]) {
              if (selected(j) !== id || (sourceY(i) >= panelH) !== (sourceY(j) >= panelH)) continue;
              if (probe[j] - probe[i] !== dx || sourceY(j) - sourceY(i) !== dy) {
                throw Error(`${s.id} cut (${tx},${ty}) at ${x},${y}: projected texel stride ${probe[j]-probe[i]},${sourceY(j)-sourceY(i)}; expected ${dx},${dy}`);
              }
              exactSteps++;
            }
            sampled++; tags[ends]++; pages[Number(body)]++;
          }
          if (sampled < 12) throw Error(`${s.id}: no interior samples for cut ${tx},${ty}, ends=${ends}`);
        }
        if (!tags[0] || !tags[1] || !tags[2] || (s.id === 'sandstone' && !tags[3]) || (s.id !== 'cliffs' && !pages[1]) || !exactSteps)
          throw Error('Missing diagonal coverage: '+JSON.stringify({tags,pages,exactSteps}));
        diagonalSamples = { through:tags[0], left:tags[1], right:tags[2], both:tags[3], cap:pages[0], body:pages[1], exactSteps };
        if (s.id === 'sandstone') {
          // A joiner owns part of the adjoining cardinal plane as well as part of the
          // diagonal. Both sides of an isolated one-tile cut must use the same end tile.
          const wings = { left: 0, right: 0, bothHorizontal: 0, bothVertical: 0 };
          const seams = { straight: [], through: [] };
          const cardinalTexels = new Uint32Array(4);
          const wallDir = i => ids[i+2] & 128 ? 1 + (ids[i+3] >> 5) : 0;
          const contrast = (a,b) => Math.max(...[0,1,2].map(k => Math.abs(actual[a+k] - actual[b+k])));
          for (let y=2; y<h-2; y++) for (let x=2; x<w-2; x++) {
            const i = 4*(y*w+x), id = selected(i), dir = wallDir(i);
            if (!dir || id < 12 || id > 21) continue;
            const ends = 1 + ((id - 12) >> 2);
            if (ends & 1 && (dir === 1 || dir === 2)) wings[ends === 3 ? 'bothHorizontal' : 'left']++;
            if (ends & 2 && (dir === 3 || dir === 4)) wings[ends === 3 ? 'bothVertical' : 'right']++;
            // The southeast corner has an east-facing toe at x=27 and a south-facing
            // toe at y=21. On their cardinal wings every rendered pixel must continue
            // those straight tiles at the same phase, including the half-level body.
            if (x > 18*px && y > 12*px && ((dir === 1 && y >= 17*px) || (dir === 4 && x >= 25*px))) {
              const horizontal = dir === 1;
              const frame = frames.find(candidate => candidate.variant === (horizontal ? 10 : 6));
              const depth = horizontal ? y - 17*px : x - 25*px;
              const rows = horizontal ? 2*px : px;
              const body = depth >= rows/2 && depth < 1.5*rows;
              const u = horizontal ? x%px : px - 1 - y%px;
              const v = (depth - (body ? rows/2 : 0))%rows + (body ? rows : 0);
              const texel = 4*((frame.y+v)*meta.w + frame.x+u);
              if ([0,1,2].some(k => actual[i+k] !== atlas[0][texel+k]))
                throw Error(`Sandstone cardinal wing ${x},${y} breaks straight frame ${frame.variant} at ${u},${v}`);
              cardinalTexels[2*Number(horizontal) + Number(body)]++;
            }
            for (const step of [4, -4, 4*w, -4*w]) {
              const j = i + step, other = selected(j);
              if (other !== 0 && other !== 4 && other !== 1 && other !== 5) continue;
              if ([i-step, j, j+step].some(k => wallDir(k) !== dir) || selected(i-step) !== id || selected(j+step) !== other) continue;
              // Compare the cross-edge gradient with the actual detail one texel to either
              // side. This preserves grooves crossing a seam but catches a sustained jump.
              const spike = Math.max(0, contrast(i,j) - Math.max(contrast(i-step,i), contrast(j,j+step)));
              seams[other === 0 || other === 4 ? 'straight' : 'through'].push(spike);
            }
          }
          if (cardinalTexels.some(n => n < 8)) throw Error('Missing a sandstone cardinal cap or body');
          if (Object.values(wings).some(n => n < 8)) throw Error('Join tile missed a cardinal wing: '+JSON.stringify(wings));
          const edgeContrast = {};
          for (const [join, spikes] of Object.entries(seams)) {
            if (spikes.length < 20) throw Error('No matching-plane '+join+' seams in the sandstone fixture');
            spikes.sort((a,b) => a-b);
            const excess = spikes[Math.floor(spikes.length*.9)];
            if (excess > 30) throw Error(`Sandstone ${join} seam adds ${excess} albedo levels above neighboring detail`);
            edgeContrast[join] = {pairs: spikes.length, excess};
          }
          diagonalSamples.wings = wings;
          diagonalSamples.edgeContrast = edgeContrast;
          diagonalSamples.cardinalTexels = Array.from(cardinalTexels);
        }
      }
      if (s.id === 'cliffs') {
        // A two-row face has 32 design texels per level. Sample a complete column of
        // a single drop and a double drop, including the 1×2 connector in the latter.
        for (const [tileX, tileY, levels] of [[27,15,1],[4,12,2]]) {
          const frame = wallFrames.find(f => f.key===meta.stone && f.variant===(levels===1 ? 4 : 10));
          if (!frame || frame.w !== px || frame.h !== px*2*(levels===1 ? 1 : 2)) throw Error('Wrong native south frame dimensions');
          const unique = atlas[0].slice();
          for (let sy=0; sy<frame.h; sy++) for (let sx=0; sx<frame.w; sx++) {
            unique.set([sx,sy,253],4*((frame.y+sy)*meta.w+frame.x+sx));
          }
          const uv = draw(unique);
          for (let row=0; row<32*levels; row++) {
            const screenY = tileY*px + row*meta.scale + Math.floor(meta.scale/2);
            const sx=Math.floor(px*0.55), at=4*(screenY*w+tileX*px+sx);
            const progress=(screenY-tileY*px+0.5)/(px*2);
            const body=levels>1 && progress>=0.5 && progress<levels-0.5;
            const y = (progress - (body ? 0.5 : 0)) * px*2;
            const sy = Math.floor(y) % (2*px) + (body ? 2*px : 0);
            if (uv[at]!==sx || Math.abs(uv[at+1]-sy)>1 || uv[at+2]!==253) throw Error(
              'South face repeated or stretched source row at '+tileX+','+screenY+': '+uv.slice(at,at+3)+' expected '+[sx,sy]);
          }
        }
        if (counts[4] !== 4 * px * px) throw Error('Stair material extended beyond its four-tile flight: '+counts[4]);
        // Four broad sides away from corners. The central line along the south-facing cliff spans four tiles.
        for (const [x, y] of [
          [6.5, 2.5],
          [2.5, 8],
          [15.5, 4.5],
          [4.5, 12.5],
          [4.5, 13.5],
          [4.5, 14.5],
          [4.5, 15.5],
        ])
          expectFamily(x, y, 0);
        for (const [x, y] of [
          [22.75, 4.75],
          [33.25, 4.75],
          [33.25, 14.25],
          [22.75, 14.25],
        ])
          expectFamily(x, y, 1);
        for (const [x, y, dir] of [
          [6.5, 2.5, 2],
          [2.5, 8, 3],
          [15.5, 4.5, 4],
          [4.5, 14.5, 1],
          [22.75, 4.75, 8],
          [33.25, 4.75, 5],
          [33.25, 14.25, 6],
          [22.75, 14.25, 7],
        ])
          facing(x, y, dir);
        expectFamily(9.5, 8.5, 2);
        for (const [x, y] of [
          [2.5, 2.5],
          [15.5, 2.5],
          [9.5, 15.5],
          [2.5, 15.5],
        ])
          expectFamily(x, y, 3);
        for (const y of [12.5, 13.5, 14.5, 15.5]) expectFamily(6.5, y, 4);
        for (const [x, y] of [
          [5, 16.5],
          [4.5, 11.5],
          [1.5, 8],
          [7.5, 1.5],
        ])
          expectFamily(x, y, -1);
      } else if (s.id === 'dungeon') {
        expectFamily(6.5, 8.5, 4);
        expectFamily(4.5, 8.5, 0);
        expectFamily(4.5, 7.5, -1);
        expectFamily(4.5, 9.5, -1);
      }
      let lit;
      if (s.id === 'cliffs' || s.id === 'dungeon') {
        // Light the south-facing dungeon wall and a NW diagonal independently from each side.
        const dungeon = s.id === 'dungeon';
        const sampleAt = dungeon ? [4.5, 8.5] : [22.75, 4.75];
        const lights = dungeon
          ? [
              [4.5, 9.5, 0.65],
              [4.5, 8.5, 0.65],
            ]
          : [
              [22, 4, 0.25],
              [23, 5, 0.25],
            ];
        const plateauY = dungeon ? 7.5 : 11.5,
          wallY = dungeon ? 8.5 : 14.5;
        activate(native);
        draw(atlas[0]);
        const casterR = 4,
          cw = s.w * casterR,
          ch = s.h * casterR,
          depth = 2;
        const lift = texture(gl, s.w, s.h, { data: await load(s.id + '.lift') });
        const zero = texture(gl, s.w, s.h);
        const caster = texture(gl, cw, ch),
          castFbo = framebuffer(gl, [caster]);
        const shaded = texture(gl, w, h),
          lightFbo = framebuffer(gl, [shaded]);
        function sample(x, y) {
          const pixel = new Uint8Array(4);
          gl.readPixels(x, y, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, pixel);
          return pixel;
        }
        const cases = [
          [shaders[2], shaders[3], shaders[4]],
          [gpu.FULL_VS, gpu.CASTBLIT_FS, gpu.LIGHT_FS],
        ];
        const readings = [];
        for (const [vs, cast, light] of cases) {
          const bind = (p, name, i, tex) => {
            gl.activeTexture(gl.TEXTURE0 + i);
            gl.bindTexture(gl.TEXTURE_2D, tex);
            gl.uniform1i(p.u[name], i);
          };
          const cp = program(gl, vs, cast, 'wall caster test');
          gl.useProgram(cp.p);
          gl.bindFramebuffer(gl.FRAMEBUFFER, castFbo);
          gl.viewport(0, 0, cw, ch);
          bind(cp, 'uA', 0, targets[0]);
          bind(cp, 'uN', 1, targets[1]);
          bind(cp, 'uT', 2, targets[3]);
          bind(cp, 'uLift', 3, lift);
          gl.uniform1f(cp.u.uK, casterR / px);
          gl.uniform2f(cp.u.uTex, w, h);
          gl.uniform1f(cp.u.uCastR, casterR);
          gl.uniform1f(cp.u.uDepth, depth);
          gl.drawArrays(gl.TRIANGLES, 0, 3);
          const height = sample(4.5 * casterR, wallY * casterR),
            top = sample(4.5 * casterR, plateauY * casterR);
          if (!height[1] || height[3] || Math.abs(height[1] - top[1]) > 1)
            throw Error(`The wall caster must match its plateau (±1 texture relief byte), wall=${height}, plateau=${top}`);
          const lp = program(gl, vs, light, 'wall point light test');
          gl.useProgram(lp.p);
          gl.bindFramebuffer(gl.FRAMEBUFFER, lightFbo);
          gl.viewport(0, 0, w, h);
          for (const [i, name] of ['gA', 'gN', 'gE', 'gT'].entries()) bind(lp, name, i, targets[i]);
          bind(lp, 'uMask', 4, zero);
          bind(lp, 'uCast', 6, caster);
          bind(lp, 'uLift', 11, lift);
          gl.uniform2f(lp.u.uIS, w, h);
          gl.uniform1f(lp.u.uK, meta.scale);
          gl.uniform1f(lp.u.uCastR, casterR);
          gl.uniform2f(lp.u.uCastSize, cw, ch);
          gl.uniform1f(lp.u.uHdr, 1);
          gl.uniform1f(lp.u.uDepth, depth);
          gl.uniform1i(lp.u.uNL, 1);
          gl.uniform1i(lp.u.uLSN, 1);
          gl.uniform1f(lp.u.uPointK, 1);
          gl.uniform1f(lp.u.uCastOn, 1);
          gl.uniform1f(lp.u.uLSK, 1);
          gl.uniform1f(lp.u.uTerrainSh, 1);
          gl.uniform1f(lp.u.uTexS, meta.scale);
          gl.uniform4fv(lp.u.uLC, new Float32Array([1, 1, 1, 0]));
          const red = [];
          for (const [lx, ly, lz] of lights) {
            gl.uniform4fv(lp.u.uLP, new Float32Array([lx, ly, lz, 4]));
            gl.drawArrays(gl.TRIANGLES, 0, 3);
            red.push(sample(Math.floor(sampleAt[0] * px), Math.floor(sampleAt[1] * px))[0]);
          }
          if (gl.getError() !== gl.NO_ERROR || red[0] < red[1] + 16)
            throw Error(`${s.id} wall should receive its front light and reject its back light: ${red}`);
          readings.push(red.join(','));
        }
        if (readings[0] !== readings[1]) throw Error('Rust and TS wall lighting disagree: ' + readings);
        lit = readings[0];
      }
      const figure = document.createElement('figure'),
        title = document.createElement('figcaption');
      title.textContent = { sandstone: 'Sandstone shelf', cliffs: 'Outdoor cliffs and stairs', stacked: 'Three-level rock face', dungeon: 'Dungeon walls and stairs' }[s.id];
      const canvas = document.createElement('canvas');
      canvas.width = w;
      canvas.height = h;
      canvas.getContext('2d').putImageData(new ImageData(new Uint8ClampedArray(actual.buffer), w, h), 0, 0);
      figure.append(title, canvas);
      document.querySelector('main').append(figure);
      gl.getExtension('WEBGL_lose_context')?.loseContext();
      return { id: s.id, counts, contacts, ...(diagonalSamples ? {diagonalSamples} : {}), ...(lit ? { frontAndBackRed: lit } : {}) };
    }
    const result = [];
    for (const s of meta.scenes.filter(s => !selectedScene || s.id === selectedScene)) result.push(await scene(s));
    if (!result.length) throw Error('Unknown fixture ' + selectedScene);
    if (selectedScene) return result;
    // The exported swatches use the exact same texels sampled by the rendered slopes.
    const preview = document.querySelector('figure:last-child'),
      legend = document.createElement('section');
    const heading = document.createElement('figcaption');
    heading.textContent = 'Wall atlas';
    legend.append(heading);
    preview.append(legend);
    const table = document.createElement('table');
    const tr = document.createElement('tr');
    table.append(tr);
    tr.append(document.createElement('td'));
    for (const shape of [...families.slice(0, 4), "south 1×2", "tall diagonal", "horizontal join", "vertical join", "both joins"]) {
      const col = document.createElement('th');
      col.textContent = shape;
      tr.append(col);
    }
    for (const [key, label] of [
      [meta.sand, 'Sandstone'],
      [meta.stone, 'Rock'],
      [meta.brick, 'Brick'],
      [meta.stairs, 'Stairs'],
    ]) {
      const row = document.createElement('tr');
      table.append(row);
      const labelCell = document.createElement('td');
      labelCell.textContent = label;
      row.append(labelCell);
      for (const f of wallFrames.filter((f) => f.key === key && (f.variant < 6 || [13,17,21].includes(f.variant)))) {
        const cell = document.createElement('td'),
          c = document.createElement('canvas');
        c.width = f.w;
        c.height = f.h;
        const pixels = new Uint8ClampedArray(f.w * f.h * 4);
        for (let y = 0; y < f.h; y++)
          pixels.set(atlas[0].subarray(4 * ((f.y + y) * meta.w + f.x), 4 * ((f.y + y) * meta.w + f.x + f.w)), 4 * y * f.w);
        c.getContext('2d').putImageData(new ImageData(pixels, f.w, f.h), 0, 0);
        cell.append(c);
        row.append(cell);
      }
    }
    legend.append(table);
    return result;
  }, { shaders, selectedScene });
  for (const s of summary) {
    assert(s.contacts > 0, 'No wall-foot contacts were drawn in ' + s.id);
    console.dir(s, { depth: null });
  }
  const cliffs = summary.find(s => s.id === 'cliffs');
  if (cliffs) for (const n of cliffs.counts) assert(n > 0, 'Missing wall family in the cliff scene');
  if (png) await page.locator('main').screenshot({ path: resolve(png) });
} finally {
  await browser?.close();
  rmSync(dir, { recursive: true, force: true });
}
