# Parity harness

`node parity/run.mjs [tier]` dumps the TS reference and the Rust engine over a tier of cases and
compares them stage by stage (see the header of `run.mjs` and `compare.mjs`).

Since the Rust engine uses the `libm` crate instead of V8's functions (graduation step 2,
`rust/PLAN.md` 8c), the Rust engine's output can differ from the TS's in the last bit of any
transcendental result. On the quick tier the generator still makes the TS's worlds (libm and V8 both
descend from fdlibm and agree on most inputs, and the generator mostly decides on integers), but
the lights, particles, atlas (sheet, sprites, chars, walls) and the page's graph coordinates differ,
so the CPU, page and GL gates report differences against the current TS. They still answer "did the
port match?" when run on the `parity-proven` commit (`20c7fad`).

## Determinism (`node parity/determinism.mjs [tier] [--scales 1,2] [--no-build]`)

The same seed and settings must give the same bytes on every platform, run after run, whatever the
thread count, natively and in wasm. The check generates every gen case of `parity/cases/<tier>.json`
(quick: 6 seeds on the default settings, 3 on the small ones, 3 on random settings) and bakes the
atlas at each scale of `--scales`, and hashes each world and atlas as the dump hashes a stage
(`rust/crates/determinism`). It runs that:
- natively (`cli hashes`, release): twice on all threads, then with `POOSHEEN_THREADS=1` and `=2`;
- in wasm: the `determinism` crate built for `wasm32-unknown-unknown` with the page's profile
  (`release-wasm`), through `wasm-bindgen --target nodejs`, in node;

and fails if any run gives a hash the first did not. The hashes of each run are written to
`parity/out/determinism/<tier>.<run>.txt`.

## Visual check (`node parity/run.mjs [tier] --only ui --shots`, or `node parity/ts/ui-check.mjs [tier] --shots`)

The page gate with `--shots` also takes a screenshot of the TS page and of the Rust page after each
step of its session (load, generate, settings, scrub, layers, zoom-pan, pin, each tab), for each
seed of the tier, into `parity/out/visual/<seed>/<step>.{ts,rs}.png`, with a diff image
(`<step>.diff.png`: differing pixels red, the rest the TS picture faded) and the share of pixels that
differ. For steps that change the picture on purpose, compared by eye; `--case <prefix>` and
`--steps <regexp>` narrow it. Page errors on either side are printed.

## GL gate (`node parity/run.mjs --only gl`, or `node parity/gl.mjs`)

The Rust renderer (`rust/crates/gl`) must make the same WebGL2 calls as the TS renderer
(`demo/src/render/lit/renderer.ts`), frame by frame, and leave the same pixels in the canvas.

1. **Capture** (`parity/ts/gl-capture.mjs`): bundles the TS page with `renderer.ts` instrumented
   (each call it makes into another module is wrapped in `__S.r(name, () => call)`, which records
   the result; nothing else changes), and shows every view of `parity/ts/views.mjs` (the
   render-check views and scenes) in headless Chromium on SwiftShader, with a fake clock and seeded
   `Math.random`. It runs once per configuration of `CONFIGS` in `gl.mjs`: `default` (the shipped
   graphics settings, every view), `alt` (particles, creature animation, 32 px sprites, flat
   shadows, all light shadows, ...: some views) and `noshadow` (shadows off, 64 px sprites, no
   dither: some views). Each writes `parity/out/gl/<config>/ts/`:
   - `inputs.jsonl`: every call the page makes on `LitRenderer` (`create`, `setResolution`,
     `setWorld`, `setMask`, `render`, ...) with its arguments, `performance.now()` during it, and
     the results of the calls the renderer made into other modules, in order. These are the golden
     inputs of the Rust renderer's `FrameSources`.
   - `calls.jsonl` + `calls/<sha>.txt`: the GL calls of each renderer call (`parity/ts/gl-rec.js`),
     and the hash of the canvas's pixels on the frame each view is checked on.
   - `big/<sha>.bin`: typed arrays over 1 MB (atlases, overviews).
2. **Replay**: `demo/dist/rust.html` (`node build.mjs --rust`) loads the Rust engine; the gate feeds it
   `inputs.jsonl` (`gl::replay::Replay` with `gl::golden::GoldenSources`), recording its GL calls
   with the same `gl-rec.js` into `parity/out/gl/<config>/rs/`.
   Each capture is replayed twice: **golden** (`GoldenSources`: the renderer alone, on the TS
   engine's answers) and **engine** (`gl::checked::CheckedSources`: the Rust engine answers, from
   the bake and render crates over the world the Rust generator makes from the capture's seed, or
   the capture's own world where it is another one (the hand-drawn scenes); every answer must be
   the TS's, and the world generated must be the TS's world). `--golden-only` / `--engine-only`.
3. **Compare**: renderer call by renderer call; the first difference is printed as
   `event <i> (<call>), call <k>: ts <gl call> / rs <gl call>` with the calls before it. A Rust
   renderer that asks its sources for something the TS did not (another path through the code) is
   reported as a replay error naming both calls.

GL calls are written as WebGL receives them: float arguments rounded to f32, integers truncated,
objects by kind and creation order (`T3`, `P1`, `L(P1,uK)`), typed arrays as `type:bytes:sha256`,
uniform arrays as their values. Setting the GL canvas's size is recorded too.

Options: `--config <name>`, `--views <regexp>` (only the views whose name matches), `--rs-only` (reuse the last capture),
`--no-build` (reuse `demo/dist/*.html`), `--max <n>` (differences to print).

### Golden inputs, for whoever implements `FrameSources`

`inputs.jsonl` lines: `{"k":"blob","sha","v"}` (a canonical value, `parity/ts/canon.ts`, stored
once), `{"k":"dim","key","v":{id,kind,w,h,ground}}` and `{"k":"meta","key","v":{ve,voidElev}}`
(dimensions and their render data, by object identity), and
`{"k":"ev","i","ev","now","a":<blob>,"src":<blob>,"gl","n","pixels"}`. The `src` blob is
`[[name, result], ...]`; the names are the `FrameSources` methods' TS calls (`bakeAtlas`, `layout`,
`buildOverview`, `staticLights`, `computeWater`, `moodFor`, `buildStatic`, `forProps`, `propLook`,
`objectKey`, `spriteWant`, `wallStyle`, `queryLights`, `charAtlas`, `charGet`, `spriteUploads`,
`atlasDirty`, `charDirty`, ...), and each result has the shape of the matching struct in
`rust/crates/gl/src/sources.rs`. A real implementation can be checked against them call by call.
