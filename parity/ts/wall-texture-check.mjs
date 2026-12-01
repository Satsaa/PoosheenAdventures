// Run from the repository root: node parity/ts/wall-texture-check.mjs [--png /tmp/walls.png]
// Draw the native composer's instances and actual atlas with the shipped WebGL terrain program.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join, resolve } from 'node:path';
import { createRequire } from 'node:module';
import { LAUNCH, playwright } from './views.mjs';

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
        "export * from './src/render/lit/gl'; export { wallTile } from './src/render/bake/wallTiles'; export { SPRITE_VS, SPRITE_FS, LIGHT_FS, CASTBLIT_FS, FULL_VS } from './src/render/lit/shaders';",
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
  const summary = await page.evaluate(async (shaders) => {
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
    for (const f of wallFrames.filter((f) => [meta.stone, meta.brick, meta.ice].includes(f.key))) {
      const baked = gpu.wallTile(Number(f.key.split(':')[1]), f.variant, meta.scale);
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
          if (f.key.startsWith('wall:')) tagged.set(f.key === meta.stairs ? [255, 255, 0] : colors[(f.variant % 6) % 4], i);
          else noContacts[i + 3] = 0;
        }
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
        const preview=document.querySelector('figure:last-child'), detail=document.createElement('section');
        const title=document.createElement('figcaption');
        title.textContent='Ice and rock on straight and angled walls';
        detail.append(title);
        // Pixel zoom of the actual rendered atlas, including both halves of the south wall.
        const panel=document.createElement('canvas');
        panel.width=5*px; panel.height=5*px;
        const ctx=panel.getContext('2d');
        ctx.drawImage(full,7*px,12*px,5*px,2*px,0,0,5*px,2*px);
        ctx.drawImage(full,2.25*px,8.5*px,5*px,3*px,0,2*px,5*px,3*px);
        panel.style.width=(panel.width*2)+'px';
        detail.append(panel); preview.append(detail);
        gl.getExtension('WEBGL_lose_context')?.loseContext();
        return {id:s.id,counts,contacts,reliefRange,materialJoinPixels:regions,bakedEdgePositions:edges.size};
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
            if (change(tx+sx*0.02,ty+sy*0.02)>=0 || change(rimX-sx*0.02,rimY-sy*0.02)<=0)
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
      if (s.id === 'cliffs' || s.id === 'stacked') {
        // Decode the sampled source texel independently of the triangle UVs. The four
        // strips cross cut boundaries and the terrain cells behind them, from toe to crest.
        const levels = s.id === 'stacked' ? 3 : 1, joined = levels > 1;
        const diagonals = wallFrames.filter((f) => f.key === meta.stone && [1, 5].includes(f.variant - (joined ? 6 : 0)));
        const coordinates = atlas[0].slice();
        for (const frame of diagonals)
          for (let v = 0; v < frame.h; v++)
            for (let u = 0; u < frame.w; u++)
              coordinates.set([u, v, 250], 4 * ((frame.y + v) * meta.w + frame.x + u));
        const addressed = draw(coordinates);
        for (const [basisX, basisY, east, south, dir] of [
          [33, 4, 1, -1, 5],
          [33, 14, 1, 1, 6],
          [22, 14, -1, 1, 7],
          [22, 4, -1, -1, 8],
        ]) {
          const tx = basisX - (joined ? (east > 0 ? 9 : 17) : 0);
          const ty = basisY + (joined && south > 0 ? 8 : 0);
          const covered = new Set(), segments = new Set(), subtexelDetail = [0, 0];
          const runY = south > 0 ? 2 : 1, width = 16 * meta.scale, rows = width * runY;
          const frame = diagonals.find((f) => f.h === rows * (joined ? 2 : 1));
          if (!frame) throw Error(`Missing 16×${rows} diagonal art`);
          for (let y = Math.max(0, (ty - 9) * px); y < Math.min(h, (ty + 9) * px); y++)
            for (let x = Math.max(0, (tx - 6) * px); x < Math.min(w, (tx + 6) * px); x++) {
              const wx = (x + 0.5) / px, wy = (y + 0.5) / px;
              const fraction = (east * (tx + 0.5 - wx) + south * (ty + 0.5 - wy)) / (levels * (1 + runY));
              if (fraction <= 0.012 || fraction >= 0.988) continue;
              const footX = wx + east * levels * fraction - tx;
              const along = south > 0 ? footX : 1 - footX;
              if (along < -1.5 || along >= 2.5) continue;
              const i = 4 * (y * w + x);
              if (addressed[i + 2] !== 250 || 1 + (ids[i + 3] >> 5) !== dir)
                throw Error(`Break in diagonal ${dir} at ${wx},${wy}: sample ${addressed.slice(i,i+3)}, facing ${1+(ids[i+3]>>5)}`);
              const progress = levels * (1 - fraction);
              const body = joined && progress >= 0.5 && progress < levels - 0.5;
              const z = rows * (progress - (body ? 0.5 : 0)), row = Math.floor(z) % rows;
              const u = width * (along - 0.5) + (row + 1) / 2;
              // Sub-texel rounding of packed triangle vertices can choose either neighbor.
              if (Math.abs(z - Math.round(z)) < 0.012 * levels || Math.abs(u - Math.round(u)) < 0.02) continue;
              const sx = Math.floor(u) & (width - 1), sy = ((row - sx) & (rows - 1)) + (body ? rows : 0);
              const texel = 4 * ((frame.y + sy) * meta.w + frame.x + sx);
              if (addressed[i] !== sx || addressed[i + 1] !== sy || [0, 1, 2].some((k) => actual[i + k] !== atlas[0][texel + k]))
                throw Error(`Diagonal ${dir} at ${wx},${wy} should show baked texel ${sx},${sy}, saw ${addressed.slice(i, i + 3)}`);
              if (meta.scale > 1) {
                const cx = sx - sx % meta.scale + Math.floor(meta.scale / 2);
                const cy = sy - sy % meta.scale + Math.floor(meta.scale / 2);
                const center = 4 * ((frame.y + cy) * meta.w + frame.x + cx);
                if ([0, 1, 2].some((k) => actual[i + k] !== atlas[0][center + k]))
                  subtexelDetail[Number(body)]++;
              }
              covered.add(sy * width + sx);
              segments.add(Math.floor(along));
            }
          if (meta.scale > 1 && (subtexelDetail[0] < 100 || (joined && subtexelDetail[1] < 100)))
            throw Error(`Diagonal ${dir} lost its baked subtexel detail: ${subtexelDetail}`);
          if (covered.size < rows * width * (joined ? 2 : 1) * 0.33 || segments.size !== 5) throw Error(`Incomplete diagonal ${dir}: ${covered.size} texels, ${segments.size} segments`);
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
      if (s.id !== 'stacked') {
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
      title.textContent = { cliffs: 'Outdoor cliffs and stairs', stacked: 'Three-level rock face', dungeon: 'Dungeon walls and stairs' }[s.id];
      const canvas = document.createElement('canvas');
      canvas.width = w;
      canvas.height = h;
      canvas.getContext('2d').putImageData(new ImageData(new Uint8ClampedArray(actual.buffer), w, h), 0, 0);
      figure.append(title, canvas);
      document.querySelector('main').append(figure);
      gl.getExtension('WEBGL_lose_context')?.loseContext();
      return { id: s.id, counts, contacts, ...(lit ? { frontAndBackRed: lit } : {}) };
    }
    const result = [];
    for (const s of meta.scenes) result.push(await scene(s));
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
    for (const shape of [...families.slice(0, 4), "south 1×2", "diagonal 1×2"]) {
      const col = document.createElement('th');
      col.textContent = shape;
      tr.append(col);
    }
    for (const [key, label] of [
      [meta.stone, 'Rock'],
      [meta.brick, 'Brick'],
      [meta.stairs, 'Stairs'],
    ]) {
      const row = document.createElement('tr');
      table.append(row);
      const labelCell = document.createElement('td');
      labelCell.textContent = label;
      row.append(labelCell);
      for (const f of wallFrames.filter((f) => f.key === key && f.variant < 6)) {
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
  }, shaders);
  for (const s of summary) {
    assert(s.contacts > 0, 'No wall-foot contacts were drawn in ' + s.id);
    console.log(s);
  }
  for (const n of summary[0].counts) assert(n > 0, 'Missing wall family in the cliff scene');
  if (png) await page.locator('main').screenshot({ path: resolve(png) });
} finally {
  await browser?.close();
  rmSync(dir, { recursive: true, force: true });
}
