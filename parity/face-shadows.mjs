// The sun's shadows on upright faces, through the renderer's own shaders (no page, no wasm build):
//   node parity/face-shadows.mjs [shader dir]      (default rust/crates/gl/shaders)
// Requires Playwright/Chromium as for parity/gl.mjs.
//
// A small scene is drawn into a G-buffer: a plateau one storey up (rows 0..3 of a 16 x 12 map), its
// south face in row 4, low ground south of it. The west half is baked terrain, drawn by ART_FS from
// tile instances that carry their faces as render::art_faces::face_code packs them (the word used
// here is pinned by that module's tests); the east half is a built wall's face, written as SPRITE_FS's
// faceGeo writes one. Then the renderer's passes run as passes.rs runs them: CASTBLIT_FS (the caster
// map), a few posts standing in front of the face (columns of the caster map, as CASTER_FS leaves
// them), SUNSHADOW_FS (the sun's shadow map, by doubling) and LIGHT_FS. The lit pixels are read back.
//
// What is checked, on both kinds of face:
// - a post lower than the face shades only the foot of the face, a taller one all of it, and the
//   shadow reaches as high as the post is tall less the sun's climb over the gap
// - with the sun to one side, the shadow on the face is an upright band: beside the post, at the
//   same place whatever the height (a face lit where it is drawn has it slanting away with height)
// - a face turned from the sun is dark at any sun height, with the shadow of its ground at its foot
// - the baked face and the built face agree on where the shadow ends
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {LAUNCH, playwright} from './ts/views.mjs';

const dir = process.argv[2] ?? new URL('../rust/crates/gl/shaders', import.meta.url).pathname;
const names = ['FULL_VS', 'QUAD_VS', 'SPRITE_VS', 'ART_FS', 'CASTBLIT_FS', 'SUNSHADOW_FS', 'LIGHT_FS'];
const shaders = Object.fromEntries(names.map(n => [n, readFileSync(`${dir}/${n}.glsl`, 'utf8')]));

// render::art_faces::face_code of a one-storey face that looks south with one tile of run, in a tile
// whose north edge is its crest (pinned in art_faces' tests: `the_word_of_the_lighting_check`)
const SOUTH_FACE = 161;

const browser = await playwright().chromium.launch(LAUNCH);
let result;
try {
  const page = await browser.newPage();
  const errors = [];
  page.on('pageerror', e => errors.push(e.message));
  result = await page.evaluate(run, {shaders, SOUTH_FACE});
  assert.deepEqual(errors, []);
} finally {
  await browser.close();
}

function run({shaders, SOUTH_FACE}) {
  const W = 16, H = 12, PX = 16, GW = W * PX, GH = H * PX, DEPTH = 4, CU = 20, LIFT = 6, R = 16;
  const gl = document.createElement('canvas').getContext('webgl2', {antialias: false});
  const compile = (type, src, name) => {
    const s = gl.createShader(type);
    gl.shaderSource(s, src);
    gl.compileShader(s);
    if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(name + ': ' + gl.getShaderInfoLog(s));
    return s;
  };
  const program = (vs, fs) => {
    const p = gl.createProgram();
    gl.attachShader(p, compile(gl.VERTEX_SHADER, shaders[vs], vs));
    gl.attachShader(p, compile(gl.FRAGMENT_SHADER, shaders[fs], fs));
    gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(fs + ': ' + gl.getProgramInfoLog(p));
    const u = name => gl.getUniformLocation(p, name);
    return {p, u};
  };
  const texture = (w, h, data, filter = gl.NEAREST, format = gl.RGBA, internal = gl.RGBA8) => {
    const t = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, t);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    gl.texImage2D(gl.TEXTURE_2D, 0, internal, w, h, 0, format, gl.UNSIGNED_BYTE, data ?? null);
    for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, filter], [gl.TEXTURE_MAG_FILTER, filter], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, v);
    return t;
  };
  const framebuffer = (...tex) => {
    const f = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, f);
    tex.forEach((t, i) => gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0 + i, gl.TEXTURE_2D, t, 0));
    gl.drawBuffers(tex.map((_, i) => gl.COLOR_ATTACHMENT0 + i));
    if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE) throw new Error('framebuffer');
    return f;
  };
  const bind = (unit, t) => { gl.activeTexture(gl.TEXTURE0 + unit); gl.bindTexture(gl.TEXTURE_2D, t); };
  const empty = gl.createVertexArray();

  // ---- the map: lift (px) of each tile, and nothing in its mask
  const lift = new Uint8Array(W * H * 4);
  for (let y = 0; y <= 4; y++) for (let x = 0; x < W; x++) lift[(y * W + x) * 4] = LIFT;
  // A second native plateau, one tile of low ground in front of the receiver. Its shadow
  // reaches half a tile up the opposite cliff when the sun is 45 degrees above the horizon.
  lift[(6 * W) * 4] = LIFT;
  const liftTex = texture(W, H, lift), maskTex = texture(W, H, new Uint8Array(W * H * 4));

  // ---- the G-buffer (albedo, normal + height, emission + material, tile + face)
  const g = [0, 1, 2, 3].map(() => texture(GW, GH));
  const gFbo = framebuffer(...g);
  gl.viewport(0, 0, GW, GH);
  gl.clearColor(0, 0, 0, 0);
  gl.clear(gl.COLOR_BUFFER_BIT);

  function drawArt(inst, artTex, infoTex) {
    const p = program('SPRITE_VS', 'ART_FS');
    gl.useProgram(p.p);
    const vao = gl.createVertexArray();
    gl.bindVertexArray(vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(inst), gl.STATIC_DRAW);
    for (let i = 0; i < 4; i++) {
      gl.enableVertexAttribArray(1 + i);
      gl.vertexAttribPointer(1 + i, 4, gl.FLOAT, false, 64, i * 16);
      gl.vertexAttribDivisor(1 + i, 1);
    }
    bind(0, artTex);
    bind(1, infoTex);
    gl.uniform1i(p.u('uArt'), 0);
    gl.uniform1i(p.u('uArtInfo'), 1);
    gl.uniform1f(p.u('uLiftPx'), 6.4);
    gl.uniform2f(p.u('uOff'), 0, 0);
    gl.uniform1f(p.u('uK'), 1);
    gl.uniform2f(p.u('uTarget'), GW, GH);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, inst.length / 16);
    gl.bindVertexArray(null);
  }
  // west half: baked terrain through ART_FS. Three recipes in a row of the atlas: the plateau
  // (storey 1), the face (storey 0 at its toe, the south edge, to storey 1 at its crest), the ground.
  {
    const art = new Uint8Array(3 * PX * PX * 4).fill(128), info = new Uint8Array(3 * PX * PX * 2);
    for (let y = 0; y < PX; y++) for (let x = 0; x < 3 * PX; x++) {
      const steps = x < PX ? 32 : x < 2 * PX ? Math.round((1 - (y + 0.5) / PX) * 32) : 0;   // pterrain::art::info
      info.set([steps >> 5, steps & 31], (y * 3 * PX + x) * 2);
    }
    const artTex = texture(3 * PX, PX, art), infoTex = texture(3 * PX, PX, info, gl.NEAREST, gl.RG, gl.RG8);
    const inst = [];
    for (let y = 0; y < H; y++) for (let x = 0; x < W / 2; x++) {
      const [slot, top, l, f] = (y < 4 || (x === 0 && y === 6)) ? [0, 1, LIFT, 0] : y === 4 ? [1, 1, LIFT, SOUTH_FACE] : [2, 0, 0, 0];
      inst.push(x * PX, y * PX, PX, PX, slot * PX, 0, PX, top, l / PX, x, y, f, 0, f, f, f);
    }
    drawArt(inst, artTex, infoTex);
  }
  // what ART_FS wrote for the face, for the report: the tile + face target at three heights
  const artFace = new Uint8Array(4 * 3);
  gl.readBuffer(gl.COLOR_ATTACHMENT3);
  [1, 8, 14].forEach((row, i) => gl.readPixels(40, 4 * PX + row, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, artFace, i * 4));
  const artMat = new Uint8Array(4);
  gl.readBuffer(gl.COLOR_ATTACHMENT2);
  gl.readPixels(40, 4 * PX + 1, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, artMat);
  gl.readBuffer(gl.COLOR_ATTACHMENT0);

  // east half: composed terrain, the raised tiles of rows 0..4 with a built wall's face drawn inside
  // row 4, rising back from its foot on the tile's south edge over RUN px (SPRITE_FS, faceGeo)
  const RUN = 6;
  {
    const w = GW / 2, buf = [0, 1, 2, 3].map(() => new Uint8Array(w * GH * 4));
    for (let py = 0; py < GH; py++) for (let x = 0; x < w; x++) {
      const px = w + x, tx = px >> 4, ty = py >> 4, i = (py * w + x) * 4;
      const out = 5 * PX - (py + 0.5);   // px from the foot
      const face = ty === 4 && out <= RUN;
      const h = ty > 4 ? 0 : face ? (out / RUN) * LIFT / PX : LIFT / PX;
      buf[0].set([128, 128, 128, 255], i);
      buf[1].set(face ? [128, 218, 218] : [128, 128, 255], i);   // a face's normal leans back by 45 degrees
      buf[1][i + 3] = Math.round((h + 1) * 40);
      buf[2][i + 3] = face ? Math.min(15, Math.floor(out / PX * 2 + 0.5)) * 16 : 0;
      buf[3].set([tx, ty, face ? 128 : 0, face ? 0 * 32 + 16 : 0], i);
    }
    buf.forEach((b, k) => { gl.bindTexture(gl.TEXTURE_2D, g[k]); gl.texSubImage2D(gl.TEXTURE_2D, 0, w, 0, w, GH, gl.RGBA, gl.UNSIGNED_BYTE, b); });
  }

  // ---- the caster map: the ground from the G-buffer, then the posts (top in R, 1 - underside in B)
  const cast = texture(GW, GH, null, gl.LINEAR), castFbo = framebuffer(cast);
  const sh = [0, 1].map(() => texture(GW, GH, null, gl.LINEAR)), shFbo = sh.map(t => framebuffer(t));
  const pBlit = program('QUAD_VS', 'CASTBLIT_FS'), pSun = program('FULL_VS', 'SUNSHADOW_FS'), pLight = program('FULL_VS', 'LIGHT_FS');
  const lit = texture(GW, GH), litFbo = framebuffer(lit);
  function casters(posts, stacks, sun) {
    gl.bindFramebuffer(gl.FRAMEBUFFER, castFbo);
    gl.viewport(0, 0, GW, GH);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.useProgram(pBlit.p);
    [g[0], g[1], g[3], liftTex].forEach((t, i) => bind(i, t));
    ['uA', 'uN', 'uT', 'uLift'].forEach((n, i) => gl.uniform1i(pBlit.u(n), i));
    bind(4, stacks ?? maskTex);
    gl.uniform1i(pBlit.u('uStacks'), 4);
    gl.uniform2f(pBlit.u('uSunXY'), sun[0], sun[1]);
    gl.uniform1i(pBlit.u('uStackOn'), stacks ? 1 : 0);
    gl.uniform2f(pBlit.u('uCastO'), 0, 0);
    gl.uniform1f(pBlit.u('uCastR'), R);
    gl.uniform1f(pBlit.u('uDepth'), DEPTH);
    gl.uniform1f(pBlit.u('uK'), 1);
    gl.uniform2f(pBlit.u('uTex'), GW, GH);
    gl.uniform2f(pBlit.u('uTarget'), GW, GH);
    gl.uniform2f(pBlit.u('uOff'), 0, 0);
    gl.bindVertexArray(empty);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    gl.enable(gl.SCISSOR_TEST);
    gl.colorMask(true, false, true, false);
    for (const [x, y, height] of posts) {   // a quarter of a tile square, standing on the low ground
      gl.scissor(Math.round((x - 0.125) * R), Math.round((y - 0.125) * R), R / 4, R / 4);
      gl.clearColor(height * CU / 255, 0, 1, 0);
      gl.clear(gl.COLOR_BUFFER_BIT);
    }
    gl.colorMask(true, true, true, true);
    gl.disable(gl.SCISSOR_TEST);
  }
  // the sun's shadow map (passes.rs, sun_shadows); returns the texture it ends in
  function sunShadows(sun) {
    const lxy = Math.hypot(sun[0], sun[1]), tanE = sun[2] / lxy, dx = sun[0] / lxy, dy = sun[1] / lxy;
    const maxT = Math.min(7 / Math.max(tanE, 0.05), 9);
    const offs = [1 / R];
    let reach = 1 / R;
    while (reach * 2 <= maxT) { offs.push(reach); reach *= 2; }
    if (maxT - reach > 1e-4) offs.push(maxT - reach);
    gl.useProgram(pSun.p);
    gl.uniform1i(pSun.u('uSrc'), 0);
    gl.uniform2f(pSun.u('uSize'), GW, GH);
    gl.bindVertexArray(empty);
    let dst = offs.length % 2 === 1 ? 0 : 1, src = cast;
    offs.forEach((o, j) => {
      gl.bindFramebuffer(gl.FRAMEBUFFER, shFbo[dst]);
      bind(0, src);
      gl.uniform1i(pSun.u('uFirst'), j === 0 ? 1 : 0);
      gl.uniform2f(pSun.u('uStep'), dx * o * R, dy * o * R);
      gl.uniform1f(pSun.u('uDrop'), o * tanE * CU / 255);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      src = sh[dst];
      dst = 1 - dst;
    });
    return src;
  }
  // light the G-buffer; returns the brightness (0..255) of the pixel at a world point (tiles)
  function light(sun, posts, wispShadow, stacks) {
    casters(posts, stacks, sun);
    const map = sunShadows(sun);
    gl.bindFramebuffer(gl.FRAMEBUFFER, litFbo);
    gl.useProgram(pLight.p);
    const u = pLight.u;
    [...g, maskTex].forEach((t, i) => bind(i, t));
    ['gA', 'gN', 'gE', 'gT', 'uMask'].forEach((n, i) => gl.uniform1i(u(n), i));
    bind(6, cast);
    [map, map, map].forEach((t, i) => bind(7 + i, t));
    bind(11, liftTex);
    gl.uniform1i(u('uCast'), 6);
    ['uSh0', 'uSh1', 'uSh2'].forEach((n, i) => gl.uniform1i(u(n), 7 + i));
    gl.uniform1i(u('uLift'), 11);
    bind(12, stacks ?? maskTex);
    gl.uniform1i(u('uStacks'), 12);
    gl.uniform1i(u('uStackOn'), stacks ? 1 : 0);
    gl.uniform2f(u('uOff'), 0, 0);
    gl.uniform1f(u('uK'), 1);
    gl.uniform1f(u('uTexS'), 1);
    gl.uniform1f(u('uTop'), 0);
    gl.uniform2f(u('uIS'), GW, GH);
    gl.uniform3fv(u('uKeyDir'), sun);
    gl.uniform3fv(u('uSun'), sun);
    gl.uniform3f(u('uKeyCol'), 1, 1, 1);
    gl.uniform3f(u('uAmbTop'), 0.2, 0.2, 0.2);
    gl.uniform3f(u('uAmbBot'), 0.2, 0.2, 0.2);
    for (const n of ['uAmbK', 'uSunK', 'uHdr', 'uShadowMode', 'uShadowStr', 'uTerrainSh', 'uCastOn']) gl.uniform1f(u(n), 1);
    gl.uniform1f(u('uDepth'), DEPTH);
    gl.uniform2f(u('uCastO'), 0, 0);
    gl.uniform1f(u('uCastR'), R);
    gl.uniform2f(u('uCastSize'), GW, GH);
    if (wispShadow !== undefined) {
      gl.uniform1f(u('uSunK'), 0);
      gl.uniform1i(u('uNL'), 1);
      gl.uniform1i(u('uLSN'), 1);
      gl.uniform1f(u('uLSK'), wispShadow);
      gl.uniform1f(u('uPointK'), 1);
      gl.uniform4f(u('uLP[0]'), 5.4, 6.1, 0.65, 5);
      gl.uniform4f(u('uLC[0]'), 1, 1, 1, 0);
    }
    gl.bindVertexArray(empty);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    const px = new Uint8Array(GW * GH * 4);
    gl.readPixels(0, 0, GW, GH, gl.RGBA, gl.UNSIGNED_BYTE, px);
    return (x, y) => px[(Math.floor(y * PX) * GW + Math.floor(x * PX)) * 4 + 1];
  }

  // Where a point of a face at height z (tiles, of FACE in all) is drawn: the baked face fills its
  // tile, toe on y = 5 to crest on y = 4; the built one rises RUN px back from its foot on y = 5.
  const FACE = LIFT / PX * DEPTH;
  const drawn = [z => 5 - z / FACE, z => 5 - (z / FACE) * RUN / PX];
  // the brightness up a face at x, by height: one sample per row of its drawing
  const column = (at, kind, x) => {
    const rows = kind === 0 ? PX : RUN, out = [];
    for (let r = 0; r < rows; r++) {
      const z = (r + 0.5) / rows * FACE;
      out.push([z, at(x, drawn[kind](z))]);
    }
    return out;
  };
  const norm = v => { const l = Math.hypot(...v); return v.map(c => c / l); };
  const report = {artFace: [...artFace], artMat: artMat[3], face: FACE, kinds: []};
  // posts half a tile south of the foot: a low one (0.8 tile) and a tall one (3 tiles), on each half
  const LOW = 0.8, TALL = 3;
  const posts = [[2.5, 5.5, LOW], [5.5, 5.5, TALL], [10.5, 5.5, LOW], [13.5, 5.5, TALL]];
  const south = light(norm([0, 1, 1]), posts);           // the sun due south, 45 degrees up
  const side = light(norm([1, 1, Math.SQRT2]), posts);    // south-east, 45 degrees up
  // An isolated standing caster on level ground gives the direction reference
  // used by the pond junction check. Morning light comes from the northeast.
  const morning = light(norm([1, -1, 1]), [[12.5, 8.5, TALL]]);
  report.postShadow = {southwest: morning(12.125, 8.875), northeast: morning(12.875, 8.125)};
  const north = light(norm([0, -1, 2]), []);             // behind the face, 63 degrees up
  for (const kind of [0, 1]) {
    const x0 = kind * 8;
    report.kinds.push({
      open: column(south, kind, x0 + 4.1),
      low: column(south, kind, x0 + 2.5),
      tall: column(south, kind, x0 + 5.5),
      // the ground between the post and the foot, and open ground
      gap: south(x0 + 2.5, 5.2), ground: south(x0 + 4.1, 9),
      // sun to the side: across the face at a low and a high point, from west of the tall post to it
      sideLow: [-1.1, -0.44, 0, 0.5].map(d => side(x0 + 5.5 + d, drawn[kind](0.2))),
      sideHigh: [-1.1, -0.44, 0, 0.5].map(d => side(x0 + 5.5 + d, drawn[kind](FACE - 0.2))),
      // sun behind: the face, the plateau, the ground at the foot and past the shadow
      away: column(north, kind, x0 + 4.1), top: north(x0 + 4.1, 2), foot: north(x0 + 4.1, 5.2), past: north(x0 + 4.1, 6.5),
    });
  }
  report.plateau = column(south, 0, 0.5);
  report.besidePlateau = column(south, 0, 1.5);
  // The northwest shoulder of the Wisp basin in 1pk9tes: scene tiles (28,73)
  // through (29,74), moved to (4,3) and lowered three storeys to fit the lab.
  // art_faces::wisp_basin_concave_northwest_toe_ends_at_the_south_wall pins
  // these very instance words against the playable world.
  const elbow = [
    [288,72,[0,1179894,131318,0]], [585,2340,[98513,209,786641,884945]],
    [1755,1170,[1048790,1179862,131286,214]], [585,2340,[98481,177,786609,884913]]
  ];
  gl.bindFramebuffer(gl.FRAMEBUFFER, gFbo);
  gl.clearColor(0,0,0,0);
  gl.clear(gl.COLOR_BUFFER_BIT);
  const info = new Uint8Array(4*PX*PX*2);
  const instances = [];
  lift.fill(0);
  elbow.forEach(([min,max,words], i) => {
    const x = 4+(i&1), y = 3+(i>>1);
    lift[(y*W+x)*4] = LIFT;
    instances.push(x*PX,y*PX,PX,PX,i*PX,0,PX,1+max*256,LIFT/PX,x,y,words[0],min*16,...words.slice(1));
    for (let py=0;py<PX;py++) for (let px=0;px<PX;px++) {
      const u=(px+0.5)/PX, v=(py+0.5)/PX;
      const up = i%2===0 ? 3-(i>>1)-u-v : 2-(i>>1)-v;
      const h = Math.round(Math.min(1,up/2)*32);
      info.set([h>>5,h&31], (py*4*PX+i*PX+px)*2);
    }
  });
  const a = texture(4*PX,PX,new Uint8Array(4*PX*PX*4).fill(128));
  const b = texture(4*PX,PX,info,gl.NEAREST,gl.RG,gl.RG8);
  bind(0,liftTex);
  gl.texSubImage2D(gl.TEXTURE_2D,0,0,0,W,H,gl.RGBA,gl.UNSIGNED_BYTE,lift);
  drawArt(instances,a,b);
  const exposed = light(norm([0,1,1]),[],0), shadowed = light(norm([0,1,1]),[],1);
  let worst = 0, litPixels = 0;
  for (let py=1;py<PX-1;py++) for (let px=1;px<PX-1;px++) {
    if (px+py < PX) continue;  // the lower-right triangle is the illuminated cliff
    const x=4+(px+0.5)/PX, y=3+(py+0.5)/PX;
    worst = Math.max(worst, exposed(x,y)-shadowed(x,y));
    if (exposed(x,y)>55) litPixels++;
  }
  report.elbow = {worst, litPixels};
  // Cover the same elbow with a two-row waterfall. Its left half crosses the
  // diagonal shelf and its right half the straight cliff. Lighting at a sheet
  // texel must match across both rock layouts, while the rock still casts.
  for (let i=1;i<info.length;i+=2) info[i] |= 3 << 5;
  const fallsInfo = texture(4*PX,PX,info,gl.NEAREST,gl.RG,gl.RG8);
  const wrapped = [...instances];
  for (let i=0;i<4;i++) {
    const j = i*16, row = i>>1;
    wrapped[j+9] += (8*(2-row)+3)*4096;   // due south, one landing at y=5
    wrapped[j+10] += (32-16*row)*4096;
    wrapped[j+12] += (16-16*row)*65536;
  }
  const fallsLight = (inst) => {
    gl.bindFramebuffer(gl.FRAMEBUFFER,gFbo);
    drawArt(inst,a,fallsInfo);
    return light(norm([-1,1,1]),[]);
  };
  gl.useProgram(pLight.p);
  gl.uniform1i(pLight.u('uNL'),0);
  const sheet = fallsLight(wrapped);
  const overShelf = [...wrapped];
  for (let i=0;i<4;i++) for (const word of [11,13,14,15]) overShelf[i*16+word] = 0;
  const shelf = fallsLight(overShelf);
  let split = 0;
  for (let py=2;py<PX-2;py++) for (let px=2;px<PX-2;px++) {
    const x=4+(px+0.5)/PX, y=3+(py+0.5)/PX;
    split = Math.max(split,Math.abs(sheet(x,y)-shelf(x,y)));
  }
  report.curtain = split;

  // Two south-facing rock cliffs end on the same row of level ground, one
  // storey on the left and three contiguous storeys on the right. Generate
  // a separate tile per row, as the real baker does for two-tile south faces.
  // Read the shadow beyond the common toe, excluding the drawn rock itself.
  const toe = 7;
  const atlasWidth = H * 2 * PX;
  const stackInfo = new Uint8Array(atlasWidth * PX * 2);
  const stackWords = new Uint8Array(W * H * 4);
  const stackInstances = [];
  lift.fill(0);
  for (let half = 0; half < 2; half++) {
    const total = half === 0 ? 1 : 3;
    const crest = toe - 2 * total;
    for (let y = 0; y < H; y++) {
      const wall = y >= crest && y < toe;
      const level = y < crest ? total : Math.max(0, Math.ceil((toe - y) / 2));
      const offset = (toe - y) % 2 === 0 ? 2 : 1;
      const face = wall ? 1 | (1 << 4) | ((offset + 4) << 5) : 0;
      const l = Math.round(level * 6.4);
      const slot = y + H * half;
      for (let py = 0; py < PX; py++) {
        const height = wall ? level - 1 + (offset - (py + 0.5) / PX) / 2 : level;
        const steps = Math.round(height * 32);
        for (let px = 0; px < PX; px++) {
          stackInfo.set([steps >> 5, steps & 31], 2 * (py * atlasWidth + slot * PX + px));
        }
      }
      for (let x = half * W / 2; x < (half + 1) * W / 2; x++) {
        const i = 4 * (y * W + x);
        lift[i] = l;
        if (wall) stackWords.fill(((total - level) << 4) | (level - 1), i, i + 4);
        stackInstances.push(x*PX, y*PX, PX, PX, slot*PX, 0, PX, level, l/PX, x, y, face, 0, face, face, face);
      }
    }
  }
  bind(0, liftTex);
  gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, W, H, gl.RGBA, gl.UNSIGNED_BYTE, lift);
  const stacks = texture(W, H, stackWords);
  const rock = texture(atlasWidth, PX, new Uint8Array(atlasWidth * PX * 4).fill(128));
  const heights = texture(atlasWidth, PX, stackInfo, gl.NEAREST, gl.RG, gl.RG8);
  gl.bindFramebuffer(gl.FRAMEBUFFER, gFbo);
  drawArt(stackInstances, rock, heights);
  const afternoon = norm([-0.63, -0.49, 0.61]);  // the screenshot's sun, 15:34
  const scene = light(afternoon, [], undefined, stacks);
  function measure(x, levels) {
    const groundLight = scene(x, H - 0.5);
    const groundShadow = scene(x, toe + 0.5 / PX);
    const threshold = (groundLight + groundShadow) / 2;
    let length = 0;
    while (toe + (length + 0.5) / PX < H && scene(x, toe + (length + 0.5) / PX) < threshold) length++;
    const face = [];
    for (let i = 0; i < 2 * levels * PX; i++) face.push(scene(x, toe - (i + 0.5) / PX));
    return {length: length / PX, groundLight, groundShadow, toe: face[0], crest: face.at(-1), face};
  }
  report.stacks = [measure(4.5, 1), measure(14.5, 3)];
  // Walk east through a two-storey opening. The adjoining storeys share
  // a tangent at x=6; each outer end meets a flat landing. Encode the
  // centreline height and endpoint flags as opening::height and encode_grade do.
  const path = [], gradeInfo = new Uint8Array(4 * PX * PX * 2);
  const westFace = 3 | (4 << 5);  // slope rises to the east
  for (let slot = 0; slot < 4; slot++) {
    const ramp = slot === 1 || slot === 2;
    const top = Math.min(slot, 2);
    const joinedBottom = slot === 2 ? 1 : 0, joinedTop = slot === 1 ? 1 : 0;
    for (let px = 0; px < PX; px++) {
      const t = (px + 0.5) / PX;
      const grade = t + (joinedBottom - 1) * t * (1-t)**2 + (1 - joinedTop) * t*t * (1-t);
      const q = Math.round(32 * (ramp ? top - 1 + grade : top));
      for (let py = 0; py < PX; py++) gradeInfo.set([
        (q >> 5) | (joinedBottom << 4) | (joinedTop << 5),
        (q & 31) | (ramp ? 7 << 5 : 0),
      ], 2 * (py * 4 * PX + slot * PX + px));
    }
  }
  for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
    const slot = Math.min(3, Math.max(0, x - 4)), top = Math.min(slot, 2);
    const l = Math.round(top * 6.4), face = slot === 1 || slot === 2 ? westFace : 0;
    lift[4 * (y*W+x)] = l;
    path.push(x*PX, y*PX, PX, PX, slot*PX, 0, PX, top, l/PX, x, y, face, 0, face, face, face);
  }
  bind(0, liftTex);
  gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, W, H, gl.RGBA, gl.UNSIGNED_BYTE, lift);
  gl.bindFramebuffer(gl.FRAMEBUFFER, gFbo);
  const gradeTex = texture(4*PX, PX, gradeInfo, gl.NEAREST, gl.RG, gl.RG8);
  drawArt(path, a, gradeTex);  // neutral 128-grey art
  const materials = new Uint8Array((2 * PX + 2) * 4);
  gl.readBuffer(gl.COLOR_ATTACHMENT2);
  gl.readPixels(5 * PX - 1, 6 * PX, 2 * PX + 2, 1, gl.RGBA, gl.UNSIGNED_BYTE, materials);
  gl.readBuffer(gl.COLOR_ATTACHMENT0);
  // From the downhill side, the gradient crosses the 0.60–0.66 toon band.
  // Leave ground shadowing enabled, with no external casters.
  const along = light(norm([-1, 0, 0.54]), []);
  const samples = Array.from({length: 2 * PX + 2}, (_, i) => along(5 + (i - 0.5) / PX, 6.5));
  report.opening = {samples, materials: [...materials].filter((_, i) => i % 4 === 3)};
  return report;
}

// ---- what the picture must show
const DARK = 45, ROCK_SHADE = 96, LIT = 100;   // ambient alone is 26, ambient and sun 153
const show = col => col.map(([z, v]) => `${z.toFixed(2)}:${v}`).join(' ');
// ART_FS: both face bits, the way out (south: 0) and no drop of the crest; how far up the run in halves
assert.deepEqual(result.artFace.filter((_, i) => i % 4 >= 2), [192, 0, 192, 0, 192, 0], 'ART_FS marks the baked face');
assert.equal(result.artMat >> 4, 2, 'a texel at the crest of a one tile run is two halves up it');
assert.ok(result.postShadow.southwest < DARK && result.postShadow.northeast > LIT, 'a standing caster casts southwest in morning light');
assert.ok(result.plateau.some(([z, v]) => z < 0.25 && v < ROCK_SHADE), 'the second plateau casts onto the opposite cliff foot');
assert.ok(result.plateau.filter(([z]) => z > 0.8).every(([, v]) => v > LIT), 'the cliff crest rises above the plateau shadow');
assert.ok(result.besidePlateau.every(([, v]) => v > LIT), 'the neighbouring section of cliff stays in sunlight');
const tops = [];
['baked cliff', 'built wall'].forEach((name, k) => {
  const r = result.kinds[k];
  const faceShade = k === 0 ? ROCK_SHADE : DARK;
  console.log(`${name}\n  open  ${show(r.open)}\n  low   ${show(r.low)}\n  tall  ${show(r.tall)}\n  away  ${show(r.away)}`);
  console.log(`  side  low ${r.sideLow} high ${r.sideHigh}; gap ${r.gap} ground ${r.ground}; behind: top ${r.top} foot ${r.foot} past ${r.past}`);
  assert.ok(r.ground > LIT && r.open.every(([, v]) => v > LIT), `${name}: an open face toward the sun is lit all the way up`);
  assert.ok(r.gap < DARK, `${name}: the post's shadow crosses the ground to the foot`);
  // a low post: only the foot. The sun climbs 1 a tile; the face is 0.31 from the post (a caster texel off its foot)
  const expected = 0.8 - 0.3125;
  for (const [z, v] of r.low) {
    if (z < expected - 0.2) assert.ok(v < faceShade, `${name}: low post, shaded at ${z.toFixed(2)} (${v})`);
    if (z > expected + 0.2) assert.ok(v > LIT, `${name}: low post, lit at ${z.toFixed(2)} (${v})`);
  }
  assert.ok(r.low.some(([, v]) => v < faceShade) && r.low.some(([, v]) => v > LIT), `${name}: the low post shades part of the face`);
  tops.push(Math.max(...r.low.filter(([, v]) => v < faceShade).map(([z]) => z)));
  assert.ok(r.tall.every(([, v]) => v < faceShade), `${name}: the tall post shades the face to its crest`);
  // the sun to the side: an upright band 0.44 west of the post, low and high alike
  for (const [where, s] of [['low', r.sideLow], ['high', r.sideHigh]]) {
    assert.ok(s[1] < faceShade, `${name}: side sun, the band ${where} on the face (${s})`);
    assert.ok(s[0] > LIT && s[2] > LIT && s[3] > LIT, `${name}: side sun, lit beside the band ${where} on the face (${s})`);
  }
  // turned from the sun
  assert.ok(r.away.every(([, v]) => v < faceShade), `${name}: a face turned from the sun is in shadow`);
  assert.ok(r.top > LIT && r.past > LIT && r.foot < DARK, `${name}: its ground is lit, and shades the ground at its foot`);
});
assert.ok(Math.abs(tops[0] - tops[1]) <= 0.2, `the baked and the built face agree where the low post's shadow ends (${tops})`);
assert.ok(result.elbow.litPixels > 60 && result.elbow.worst <= 3, `the exposed Wisp cliff stays lit through its concave join with point shadows on: ${JSON.stringify(result.elbow)}`);
assert.ok(result.curtain <= 3, `a continuous water sheet receives uniform light across a cliff-to-shelf join: ${result.curtain}`);

const [single, triple] = result.stacks;
console.log('south shadow at 15:34', result.stacks.map(({face, ...metrics}) => metrics));
for (const [i, section] of result.stacks.entries()) {
  const count = 2 * i + 1;
  const expected = Math.round(count * 6.4) / 16 * 4 * 0.49 / 0.61;
  assert.ok(section.groundShadow < DARK && section.groundLight > LIT, 'the measurement crosses from shaded floor to lit floor');
  assert.ok(Math.abs(section.length - expected) < 0.35, `${count}-storey clearance: measured ${section.length}, expected ${expected}`);
  const min = Math.min(...section.face), max = Math.max(...section.face);
  assert.ok(min >= 0.45 * section.groundLight && max < 0.85 * section.groundLight,
    `backlit rock retains daylight texture contrast: ${min}..${max}, lit ground ${section.groundLight}`);
  assert.ok(section.crest > section.toe + 8, 'sky fill grows continuously from toe to crest');
  assert.ok(section.face.every((v, j, a) => j === 0 || v >= a[j-1] - 2), 'sky fill does not restart at a tile or storey boundary');
}
assert.ok(triple.length >= 2 * single.length, 'three touching storeys cast at least twice as far as one');
const {samples, materials} = result.opening;
assert.deepEqual(materials, [0, ...Array(32).fill(15), 0], 'only the opening grade receives the ramp material');
const jump = Math.max(...samples.slice(1).map((v, i) => Math.abs(v - samples[i])));
const join = (samples.length - 2) / 2;
assert.ok(samples[0] === samples.at(-1), 'the two open landings have equal light');
assert.ok(samples[join] - samples[0] >= 12 && samples[join + 1] - samples[0] >= 12,
  'the shared edge carries the continuous slope between storeys');
assert.ok(jump <= 7 && Math.abs(samples[join] - samples[join+1]) <= 4,
  `the illuminated ramp changes gradually through the landings and shared storey (max ${jump}): ${samples}`);
console.log('opening lighting', {landings: samples[0], shared: samples.slice(join, join+2), maxStep: jump});
console.log('face shadows ok', result.elbow, {curtain:result.curtain});
