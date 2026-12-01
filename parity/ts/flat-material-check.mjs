// Rasterize composer packets using both production shaders. A red/blue pair with
// adjustable relative height exposes the selected surface in every G-buffer channel.
import { readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { resolve } from 'node:path';
import { LAUNCH, playwright } from './views.mjs';

const require = createRequire(resolve('demo/package.json'));
const { outputFiles } = await require('esbuild').build({
  stdin: {
    contents: `
    export {T} from './src/core/types';
    export {buildStatic} from './src/render/lit/compose';
    export {groundTile} from './src/render/bake/ground';
    export {Sprite, packSheet} from './src/render/bake/sheet';
    export {SPRITE_VS, SPRITE_FS} from './src/render/lit/shaders';
  `,
    resolveDir: resolve('demo'),
  },
  bundle: true,
  globalName: 'fixture',
  write: false,
});
const rust = ['VS', 'FS'].map((kind) => readFileSync(`rust/crates/gl/shaders/SPRITE_${kind}.glsl`, 'utf8'));
const browser = await playwright().chromium.launch(LAUNCH);
try {
  const page = await browser.newPage();
  await page.addScriptTag({ content: outputFiles[0].text });
  const result = await page.evaluate((rust) => {
    const { T, buildStatic, Sprite, packSheet, groundTile, SPRITE_VS, SPRITE_FS } = window.fixture;
    const scale = 3,
      size = 16 * scale;
    function testSheet(relief) {
      const sprites = new Map();
      for (const [ground, upper] of [
        [T.SAND, false],
        [T.SWAMP, true],
        [T.GRASS, false],
        [T.PATH, true],
        [T.PLANK, false],
        [T.DEEP, false],
      ]) {
        const tile = new Sprite(size, size, 0, 0);
        tile.scale = scale;
        for (let y = 0; y < size; y++)
          for (let x = 0; x < size; x++) {
            tile.set(
              x,
              y,
              upper ? [0, 0, 255] : [255, 0, 0],
              upper ? 0.6 : -0.6,
              0,
              0.8,
              upper ? 0.5 : 0,
              upper ? [100, 160, 40] : null,
              ground === T.DEEP ? 9 : upper ? 1 : 0,
            );
            tile.top[(y * size + x) * 2 + 1] = relief(upper, x, y);
          }
        sprites.set('g:' + ground, [tile]);
      }
      return packSheet(sprites, 256);
    }
    function draw([vs, fs], ground, w, h, sheet, chunked = false) {
      const dim = { w, h, ground, kind: 'overworld', deco: new Uint8Array(w * h), solid: new Uint8Array(w * h) };
      const layout = { W: w * 16, H: h * 16, top: 0, voidLiftPx: 0, liftPx: new Float32Array(w * h) };
      const rects = chunked ? [0, 6, 12, w].slice(0, -1).map((x0, i) => ({ x0, x1: [6, 12, w][i], y0: 0, y1: h })) : [undefined];
      const packets = rects.map((rect) => buildStatic(dim, layout, sheet, 42, rect).inst);
      const canvas = document.createElement('canvas');
      canvas.width = w * size;
      canvas.height = h * size;
      const gl = canvas.getContext('webgl2');
      const program = gl.createProgram();
      for (const [type, src] of [
        [gl.VERTEX_SHADER, vs],
        [gl.FRAGMENT_SHADER, fs],
      ]) {
        const shader = gl.createShader(type);
        gl.shaderSource(shader, src);
        gl.compileShader(shader);
        if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(shader));
        gl.attachShader(program, shader);
      }
      gl.linkProgram(program);
      if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw Error(gl.getProgramInfoLog(program));
      gl.useProgram(program);
      const loc = (name) => gl.getUniformLocation(program, name);
      gl.uniform2f(loc('uTarget'), canvas.width, canvas.height);
      for (const [name, val] of [
        ['uS', scale],
        ['uK', scale],
        ['uBlock', 1],
        ['uFade', 1],
      ])
        gl.uniform1f(loc(name), val);
      const framebuffer = gl.createFramebuffer();
      gl.bindFramebuffer(gl.FRAMEBUFFER, framebuffer);
      const attachments = [];
      for (let i = 0; i < 4; i++) {
        gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
        gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA8, canvas.width, canvas.height);
        const point = gl.COLOR_ATTACHMENT0 + i;
        gl.framebufferTexture2D(gl.FRAMEBUFFER, point, gl.TEXTURE_2D, gl.getParameter(gl.TEXTURE_BINDING_2D), 0);
        attachments.push(point);
      }
      gl.drawBuffers(attachments);
      for (const [i, [name, data, format, internal]] of [
        ['uA', sheet.albedo, gl.RGBA, gl.RGBA8],
        ['uN', sheet.normal, gl.RGBA, gl.RGBA8],
        ['uE', sheet.emissive, gl.RGBA, gl.RGBA8],
        ['uHB', sheet.top, gl.RG, gl.RG8],
      ].entries()) {
        gl.activeTexture(gl.TEXTURE0 + i);
        gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
        gl.texImage2D(gl.TEXTURE_2D, 0, internal, sheet.w, sheet.h, 0, format, gl.UNSIGNED_BYTE, data);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
        gl.uniform1i(loc(name), i);
      }
      function buffer(data) {
        gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
        gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
      }
      buffer(new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]));
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
      for (const inst of packets) {
        buffer(inst.f);
        for (let i = 1; i <= 4; i++) {
          gl.enableVertexAttribArray(i);
          gl.vertexAttribPointer(i, 4, gl.FLOAT, false, 64, (i - 1) * 16);
          gl.vertexAttribDivisor(i, 1);
        }
        gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, inst.n);
      }
      const result = attachments.slice(0, 3).map((attachment) => {
        const pixels = new Uint8Array(canvas.width * canvas.height * 4);
        gl.readBuffer(attachment);
        gl.readPixels(0, 0, canvas.width, canvas.height, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
        if (gl.getError()) throw Error('G-buffer read failed');
        return pixels;
      });
      gl.getExtension('WEBGL_lose_context').loseContext();
      return result;
    }
    const shaders = [SPRITE_VS, SPRITE_FS];
    function equal(a, b, label) {
      for (let j = 0; j < a.length; j++) if (a[j].some((v, i) => v !== b[j][i])) throw Error(label + ' differs in G-buffer ' + j);
    }
    const balanced = testSheet(() => 128);
    const coast = [T.SAND, T.SWAMP];
    const edge = (sheet, program) => draw(program, coast, 2, 1, sheet);
    const neutral = edge(balanced, rust);
    equal(neutral, edge(balanced, shaders), 'TS vs Rust shoreline');
    const material = (buf, x, y, w) => buf[0][(y * w + x) * 4 + 2] === 255;
    function edges(buf) {
      const [a, n, e] = buf,
        values = [];
      for (let y = 0; y < size; y++) {
        let edge = 2 * size;
        for (let x = 0; x < 2 * size; x++) {
          const i = 4 * (y * 2 * size + x),
            upper = material(buf, x, y, 2 * size);
          if (upper) edge = Math.min(edge, x);
          if (
            a[i] !== (upper ? 0 : 255) ||
            a[i + 2] !== (upper ? 255 : 0) ||
            a[i + 3] !== 255 ||
            n[i] !== (upper ? 204 : 51) ||
            n[i + 3] !== (upper ? 60 : 40) ||
            e[i] !== (upper ? 100 : 0) ||
            e[i + 1] !== (upper ? 160 : 0) ||
            e[i + 2] !== (upper ? 40 : 0) ||
            e[i + 3] !== Number(upper)
          )
            throw Error('Material, normal, height or emission was blended at ' + x + ',' + y);
        }
        values.push(edge);
      }
      return values;
    }
    const baseline = edges(neutral);
    const stripe = (y) => Math.floor(y / 8) % 2 === 0;
    for (const raiseUpper of [false, true]) {
      const atlas = testSheet((upper, x, y) => (upper === raiseUpper && stripe(y) ? 250 : 128));
      const changed = edges(edge(atlas, rust));
      if (changed.some((x, y) => (stripe(y) ? (raiseUpper ? baseline[y] - x : x - baseline[y]) < 2 : x !== baseline[y])))
        throw Error('The competing ' + (raiseUpper ? 'incoming' : 'underlying') + ' relief did not select its raised texels');
    }
    if (Math.max(...baseline) - Math.min(...baseline) < 3) throw Error('Missing world-aligned relief at material boundary');

    // A real optical sea material, land and foam remain distinguishable on every orientation.
    for (let facing = 0; facing < 4; facing++) {
      const n = 3;
      const coords = (x, y) => [x, y, n - 1 - x, n - 1 - y][facing];
      const grid = Array.from({ length: n * n }, (_, i) => (coords(i % n, Math.floor(i / n)) >= 1 ? T.SWAMP : T.DEEP));
      const shore = draw(rust, grid, n, n, balanced);
      const foam = [...shore[2]].filter((v, i) => i % 4 === 3 && v === 8).length;
      if (foam < size || foam > n * size * 7) throw Error('Missing or oversized foam line facing ' + facing);
      for (let y = 0; y < n * size; y++)
        for (let x = 0; x < n * size; x++) {
          const i = (y * n * size + x) * 4,
            m = shore[2][i + 3],
            a = shore[0].subarray(i, i + 3);
          if (
            m === 8
              ? a[0] !== 178 || a[1] !== 198 || a[2] !== 208
              : m === 9
                ? a[0] !== 255 || a[2] !== 0
                : m !== 1 || a[0] !== 0 || a[2] !== 255
          )
            throw Error('Coast albedo and optical material disagree facing ' + facing);
          const dist = [x, y, n * size - 1 - x, n * size - 1 - y][facing] - size;
          if ((dist > 0 && m !== 1) || (dist < -6 * scale && m !== 9))
            throw Error('Reversed or displaced shoreline facing ' + facing);
        }
    }

    const w = 20,
      h = 18,
      route = new Array(w * h).fill(T.GRASS);
    const set = (x, y) => (route[y * w + x] = T.PATH);
    for (let x = 2; x <= 15; x++) set(x, 2);
    for (let y = 5; y <= 15; y++) set(2, y);
    for (let k = 0; k <= 6; k++) {
      set(5 + k, 5 + k);
      if (k < 6) set(6 + k, 5 + k);
    }
    for (let k = 0; k <= 5; k++) set(11 + k, 11 - k);
    for (let x = 11; x <= 17; x++) set(x, 11);
    for (let y = 11; y <= 16; y++) set(11, y);
    for (let y = 13; y <= 16; y++) for (let x = 15; x <= 18; x++) set(x, y);
    route[2 * w + 16] = T.PLANK;
    const road = draw(rust, route, w, h, balanced);
    equal(road, draw(shaders, route, w, h, balanced), 'TS vs Rust paths');
    equal(road, draw(rust, route, w, h, balanced, true), 'Independent terrain chunks');
    const on = (x, y) => material(road, Math.floor(x * scale), Math.floor(y * scale), w * size);
    function thickness(cx, cy, dx, dy) {
      let count = 0;
      for (let t = -11; t <= 11; t += 0.125) if (on(cx + t * dx, cy + t * dy)) count++;
      return count / 8;
    }
    const avg = (fn) => Array.from({ length: 40 }, (_, i) => fn(i / 10)).reduce((a, b) => a + b) / 40;
    const q = Math.SQRT1_2;
    const widths = [
      avg((t) => thickness((4 + t) * 16, 2.5 * 16, 0, 1)),
      avg((t) => thickness(2.5 * 16, (7 + t) * 16, 1, 0)),
      avg((t) => thickness((6.25 + t) * 16, (5.75 + t) * 16, -q, q)),
      avg((t) => thickness((12.9 + 0.6 * t) * 16, (10.1 - 0.6 * t) * 16, q, q)),
    ];
    if (widths.some((v) => Math.abs(v - widths[0]) > 1.5 || v < 11 || v > 15.5)) throw Error('Path widths differ: ' + widths);
    const segments = [
      [5.5, 5.5, 6.0, 5.5],
      [6.0, 5.5, 11.5, 11.0],
      [11.5, 11.0, 11.5, 11.5],
      [11.5, 11.5, 16.5, 6.5],
      [11.5, 11.5, 17.5, 11.5],
      [11.5, 11.5, 11.5, 16.5],
    ];
    for (const [x0, y0, x1, y1] of segments)
      for (let t = 0; t <= 256; t++)
        if (!on(16 * (x0 + ((x1 - x0) * t) / 256), 16 * (y0 + ((y1 - y0) * t) / 256)))
          throw Error('Broken path or junction ' + [x0, y0, x1, y1, t]);
    for (let x = 15.5 * 16; x < 18.5 * 16; x++)
      for (let y = 13.5 * 16; y < 16.5 * 16; y++) if (!on(x, y)) throw Error('Hole inside a paved square');
    if (!on(16 * 16 - 0.1, 2.5 * 16)) throw Error('Path stops short of its bridge');
    for (let x = 16 * 16; x < 17 * 16; x++)
      for (let y = 2 * 16; y < 3 * 16; y++) if (on(x, y)) throw Error('Path spills onto rigid planks');

    // The preview uses the same composer and native terrain shader with real atlas channels.
    const real = new Map();
    const natural = [T.WATER, T.DEEP, T.SAND, T.SNOW, T.GRASS, T.SWAMP];
    for (const g of [...natural, T.STONE, T.PATH, T.PLANK])
      real.set(
        'g:' + g,
        Array.from({ length: 16 }, (_, i) => groundTile(g, i, scale)),
      );
    const realSheet = packSheet(real, 1024);
    // Inspect the actual composed pixels over broad homogeneous fields. Comparing at both
    // displacements detects a repeating atlas, even when the seed shifts its starting tile.
    const side = 20;
    for (const g of natural) {
      const field = draw(rust, new Uint8Array(side * side).fill(g), side, side, realSheet)[0];
      const sameTile = (x, y, dx, dy) => {
        for (let py = 0; py < size; py += scale) for (let px = 0; px < size; px += scale) {
          const i = ((y * size + py) * side * size + x * size + px) * 4;
          const j = i + (dy * side * size + dx) * size * 4;
          if (field[i] !== field[j] || field[i + 1] !== field[j + 1] || field[i + 2] !== field[j + 2]) return false;
        }
        return true;
      };
      for (const [dx, dy] of [[4, 0], [0, 4], [9, 0], [0, 9]]) {
        let changed = 0, pairs = 0;
        for (let y = 1; y < side - 1 - dy; y++) for (let x = 1; x < side - 1 - dx; x++) {
          pairs++;
          if (!sameTile(x, y, dx, dy)) changed++;
        }
        if (changed < pairs * 0.8) throw Error(`Repeating flat ground ${g} at offset ${dx},${dy}: ${changed}/${pairs} changed`);
      }
    }
    const scenery = route.slice();
    for (let y = 0; y < h; y++)
      for (let x = 0; x < w; x++) {
        const coastLine = Math.max(0, 7 - Math.abs(x - 10)) + 12;
        if (y >= coastLine) scenery[y * w + x] = T.WATER;
        else if (y >= coastLine - 2) scenery[y * w + x] = x <= 6 || x >= 13 ? T.STONE : T.SAND;
      }
    const pixels = draw(rust, scenery, w, h, realSheet);
    const canvas = document.createElement('canvas');
    canvas.width = w * size;
    canvas.height = h * size;
    const cx = canvas.getContext('2d'),
      img = cx.createImageData(canvas.width, canvas.height);
    img.data.set(pixels[0]);
    cx.putImageData(img, 0, 0);
    return { widths, png: canvas.toDataURL('image/png').split(',')[1] };
  }, rust);
  if (process.argv.includes('--png'))
    writeFileSync(process.argv[process.argv.indexOf('--png') + 1], Buffer.from(result.png, 'base64'));
  console.log(
    'Both terrain shaders select full albedo, normal, height, emission and material from competing relief maps. Measured route widths (H, V, stepped diagonal, corner diagonal): ' +
      result.widths.map((v) => v.toFixed(2)).join(', ') +
      '.',
  );
} finally {
  await browser.close();
}
