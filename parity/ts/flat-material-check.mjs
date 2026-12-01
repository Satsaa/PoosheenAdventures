// Exercise the shader and composer together. A sharp red/blue material pair makes every
// blended pixel measurable in each G-buffer channel. Run from the repository root.
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { resolve } from 'node:path';
import { LAUNCH, playwright } from './views.mjs';

const require = createRequire(resolve('demo/package.json'));
const { outputFiles } = await require('esbuild').build({
  stdin: {
    contents: `
    export {T} from './src/core/types';
    export {buildStatic} from './src/render/lit/compose';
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
    const { T, buildStatic, Sprite, packSheet, SPRITE_VS, SPRITE_FS } = window.fixture;
    const scale = 4,
      size = 16 * scale;
    const sprites = new Map();
    for (const [ground, upper] of [
      [T.SAND, false],
      [T.SWAMP, true],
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
            upper ? 1 : 0,
          );
          tile.top[(y * size + x) * 2 + 1] = 128;
        }
      sprites.set('g:' + ground, [tile]);
    }
    const sheet = packSheet(sprites, 256);
    const dim = { w: 2, h: 1, ground: [T.SAND, T.SWAMP], kind: 'overworld', deco: [0, 0], solid: [0, 0] };
    const layout = { W: 32, H: 16, top: 0, voidLiftPx: 0, liftPx: [0, 0] };
    const inst = buildStatic(dim, layout, sheet, 42).inst;
    function draw([vs, fs]) {
      const canvas = document.createElement('canvas');
      canvas.width = 2 * size;
      canvas.height = size;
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
      buffer(inst.f);
      for (let i = 1; i <= 4; i++) {
        gl.enableVertexAttribArray(i);
        gl.vertexAttribPointer(i, 4, gl.FLOAT, false, 64, (i - 1) * 16);
        gl.vertexAttribDivisor(i, 1);
      }
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, inst.n);
      return attachments.slice(0, 3).map((attachment) => {
        const row = new Uint8Array(canvas.width * 4);
        gl.readBuffer(attachment);
        gl.readPixels(0, size / 2, canvas.width, 1, gl.RGBA, gl.UNSIGNED_BYTE, row);
        if (gl.getError()) throw Error('G-buffer read failed');
        return row;
      });
    }
    const buffers = draw(rust),
      ts = draw([SPRITE_VS, SPRITE_FS]);
    if (buffers.some((row, j) => row.some((v, i) => v !== ts[j][i]))) throw Error('Shader outputs differ');
    const [a, n, e] = buffers;
    let feather = 0;
    for (let x = 0; x < 2 * size; x++) {
      const i = x * 4,
        alpha = a[i + 2] / 255;
      if (a[i] + a[i + 2] !== 255 || a[i + 3] !== 255) throw Error('Unexpected albedo');
      if ((x === 0 && alpha !== 0) || (x === 2 * size - 1 && alpha !== 1)) throw Error('Material interiors changed');
      if (alpha <= 0 || alpha >= 1) continue;
      feather++;
      const nx = n[i] / 127.5 - 1,
        ny = n[i + 1] / 127.5 - 1,
        nz = n[i + 2] / 127.5 - 1;
      if (Math.abs(Math.hypot(nx, ny, nz) - 1) > 0.012 || Math.abs(n[i + 3] - (40 + 20 * alpha)) > 1)
        throw Error('Incorrect blended normal or height');
      if (Math.abs(e[i] - 100 * alpha) > 1 || Math.abs(e[i + 1] - 160 * alpha) > 1 || Math.abs(e[i + 2] - 40 * alpha) > 1)
        throw Error('Incorrect blended emission');
      if (e[i + 3] !== Number(alpha >= 0.5)) throw Error('Interpolated material ID');
    }
    if (feather < 5 || feather > 16) throw Error('Expected a narrow continuous feather at 4x, got ' + feather + ' texels');
    return feather;
  }, rust);
  console.log(`Both terrain shaders produced the same G-buffer, including ${result} intermediate texels across the material boundary.`);
} finally {
  await browser.close();
}
