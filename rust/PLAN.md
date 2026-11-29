# Poosheen Worldgen in Rust: plan

A second implementation of the demo in Rust, built to WebAssembly, living beside the TypeScript one
(`demo/` stays as it is and stays the reference). "Matches exactly" means: for the same seed, settings
and inputs, every world byte, every baked texel, every GPU instance and draw call, every rendered pixel
and every piece of UI is identical. Not "close": identical, checked by machine on every change.

## 1. What is being ported

| Area | TS lines | Notes |
|---|---|---|
| `core/` (rng, types, settings, shape, solver, req, content, tileset, view) | ~2,000 | everything else depends on it |
| `gen/` (blueprint, plan, lockgraph, logic, regions, npcs, dungeon, spatial, stackBase, stackFeatures, settle, tiles, interiorTiles, validate) | ~4,600 | deterministic from the seed string |
| `render/bake/` (sdf, models, creatures, ground, sheet, walls, charAtlas) | ~2,300 | CPU rasterising into byte arrays |
| `render/lit/` (compose, lights, renderer, gl, shaders) | ~3,200 | ~900 of it GLSL, reused as is |
| `render/` (mapView, overview, terrain, water, props, objects, particles, palette, graphics, fixture) | ~2,400 | camera, input, 2D overlay, per-frame CPU work |
| `ui/` + `main.ts` + `page.html` + CSS | ~3,000 | DOM panels, settings, playthrough |
| tests (`test-*.ts`) | ~700 | ported as parity and invariant tests |

About 18k lines of TS, so expect 20–25k lines of Rust.

## 2. Architecture

```
rust/
  Cargo.toml                workspace
  crates/
    jsnum/                  JS number semantics (see section 5): the foundation every port uses
    core/                   = demo/src/core
    gen/                    = demo/src/gen
    bake/                   = demo/src/render/bake
    render/                 = compose, lights, overview, terrain, water, props, objects, particles, palette, graphics
    gl/                     = renderer.ts + gl.ts over WebGL2 (web-sys), same GLSL
    content/                every tile, prop, item, biome, creature and entrance as data (section 3)
    web/                    = mapView, ui/*, main (wasm-bindgen + web-sys), the page's entry point
    cli/                    native binary: generate / bake / dump for parity and batch testing
  parity/                   harness (section 6)
```

- **No JS UI.** The whole page is Rust: the panels, settings, playthrough, map view and input are
  ported to `web-sys`, building the same DOM (same elements, classes and text) with the same CSS. The
  only JavaScript left is the few lines that load the wasm.
- **One page, two engines.** `node build.mjs --rust` embeds the wasm in the same single-file page, with
  an `Engine: TS | Rust` toggle. Same HTML, same CSS, same shader source. The artifact can show both.
- **Shaders shared by construction.** The GLSL leaves `shaders.ts` for `shaders/*.glsl` files that the
  TS build imports as strings and Rust `include_str!`s. One source, so it can't drift.
- **Every stage boundary is serialisable** (blueprint, plan, stacks after each pass, world, atlas,
  chunk instances, frame inputs). That is what lets agents work in parallel and test in isolation.

## 3. Keeping the surface tidy

Today a thing in the world is spread across the code. A ground such as swamp is handled in 8 files
(palette, ground baking, particles, compose, water, the generator, the tile table, the test fixture),
planks in 11, a prop such as the pillar in 7. Adding a tile means finding every `switch` that should
know about it. Items are the exception: they are data in `core/content.ts`, which is why they are easy
to add. A line-by-line port would copy the spread, so the port does not start from today's layout.

**Phase 0.5: consolidate first, in TS, under the harness.** Before any module is ported, the TS is
refactored so that each kind of thing is defined in one place, as data:

| Registry | One entry holds |
|---|---|
| `tiles` | id, name, palette and overview colours, blend priority, liquid / walkable / wall, how it bakes (a recipe and its parameters), the face texture under it, corner shape, rim pieces, particles, water behaviour, wall style per map kind |
| `props` | id, model, solid or decal, shadow volume, lights it carries, where the generator may put it |
| `items` | already data in `content.ts`: kept, with their model and icon added |
| `biomes` | ground, rim, scenery and densities, ponds, music of the place (today's `STYLES`) |
| `creatures`, `entrances`, `gates` | model, animation, behaviour flags, which layers they appear on |

The rest of the code asks the registry (`tile(g).liquid`, `tile(g).bake`) instead of
`switch (g) { case T.SAND: ... }`. The refactor is checked by the parity harness itself: the TS before
and after must dump identically on the whole matrix, so it changes structure and nothing else. The
port then copies the tidy structure.

**In Rust**, the registries are the `content` crate: typed structs, so a new tile that leaves out a
field does not compile, and a test runs every entry through baking, compose, overview and the
generator's rules. Adding a tile is one entry (plus a bake recipe if it needs a new look), adding an
item is one entry and its model, adding a prop the same.

**Rules that keep it that way** (checked in CI, not by good intentions):
- Outside `content`, no code matches on a tile, prop or item id (a check fails the build if it finds one).
- No duplicated logic: shared rules live in one function (as `torchAt` does now); a copy-paste
  detector runs over both codebases.
- Clippy at `-D warnings`; files over ~600 lines are split by responsibility, as in the TS.
- New abstractions go in shared crates and are mine to approve; an agent's branch adds ports, not
  frameworks. I review every branch against this list before merging.

## 4. Porting rules (every agent follows these, in `rust/PORTING.md`)

1. **Port line by line, not by idea.** Same functions, same order of operations, same loop order,
   same early exits. Names in snake_case, otherwise the same. Comments carried over.
2. **`number` is `f64`** unless the TS stores it in a typed array; then it is that type, written
   through the `jsnum` conversions (`to_u8`, `to_u8_clamped`, `to_i16`, `fround`, ...).
3. **Never reorder float arithmetic.** `a + b + c` stays `(a + b) + c`; no `mul_add`, no "simplify".
   No `-ffast-math` equivalents; `#![deny(clippy::suboptimal_flops)]` stays off.
4. **All JS built-ins go through `jsnum`**: `Math.*`, `%`, `|0`, `>>>`, `Math.imul`, `Math.round`,
   number to string, `parseInt`/`parseFloat`, sorting, `Map`/`Set` iteration.
5. **No improvements inside the parity boundary** (see section 8). Bugs found are reported, then fixed
   in both versions in the same commit, never in one.
6. Each module is done when its parity stage is green on the full seed matrix, not when it compiles.

## 5. `jsnum`: JavaScript number semantics in Rust

The parts of JS that Rust does differently, and how each is matched.

| JS | Pitfall | Rust |
|---|---|---|
| `Math.sin/cos/exp/log/pow/atan2/log2/...` | V8 uses its own fdlibm port (`ieee754.cc`); Rust's std calls the platform libm, which can differ in the last bit | ported V8's `ieee754.cc` exactly until parity was proven; since graduation step 2 (8c), the `libm` crate |
| `Math.hypot` | V8 has its own scaled algorithm (49 call sites!) | ported V8's `MathHypot` until graduation step 2; now `libm::hypot` |
| `Math.round` | rounds half up (`-2.5 → -2`); Rust rounds half away from zero | `js_round` |
| `x \| 0`, `>>> 0`, `Math.imul`, `<<` | ToInt32/ToUint32 wrap modulo 2^32, NaN/Inf → 0 | `to_i32`, `to_u32`, `imul` |
| `%` | float remainder, sign of the dividend | Rust `%` on f64 matches; checked anyway |
| `Uint8ClampedArray[i] = v` | clamps, rounds half to even | `to_u8_clamped` |
| `Uint8Array`/`Int16Array` | wrap modulo, truncate toward zero | `to_u8`, `to_i16`, ... |
| `Float32Array` | rounds to f32 on store | `fround` |
| `` `${x}` `` / `String(x)` | shortest round-trip, JS exponent rules (`1e+21`, `-0` → `"0"`) | `js_to_string` (keys like `wl:...` are built this way) |
| `arr.sort(cmp)` | stable TimSort; a bare `.sort()` sorts numbers as strings | audit all 34 sorts; stable `sort_by`, string order where JS uses it |
| `Map`/`Set` | insertion order; delete then set moves to the end | `JsMap`/`JsSet` (insertion order, delete-aware) |
| Object key order | integer-like keys come first, ascending | audited case by case |
| `charCodeAt` | UTF-16 code units | `hash_str` over UTF-16 |
| `Math.random`, `Date.now`, `performance.now` | not deterministic | injected source; parity runs seed it (section 6) |

**Verified before anything else is ported:** a differential fuzz runs millions of inputs (edge cases,
random bit patterns, the ranges the code actually uses) through Node and through `jsnum`, and compares
bit patterns. It stays in the test suite.

## 6. Parity harness

The harness is what makes "exactly" checkable, and what lets agents work independently.

**TS side (`parity/dump.mjs`):** bundles the existing TS (unchanged except an optional
`trace(stage, data)` hook that does nothing unless enabled) and writes canonical dumps:

| Stage | Dumped |
|---|---|
| `jsnum` | fuzz vectors |
| `rng` | streams for seeds/child seeds |
| `blueprint`, `plan`, `logic` | canonical JSON of each stage's output |
| `stack.*` | each layer's tile arrays after init, carve, settle, features, rivers, verify |
| `world` | the final `World` (JSON + typed arrays) |
| `bake.<res>` | atlas layers (albedo, normal, emissive, top) and frame tables, at 16/32/64/128 |
| `walls.<seed>` | wall sprites baked for a world, in bake order |
| `compose` | chunk instance buffers (f32 bits) for sampled chunks |
| `overview`, `lights`, `water`, `props` | their outputs |
| `frame` | the GL call stream for scripted views (calls, arguments, buffer and texture data hashed) |
| `pixels` | `readPixels` of the canvas, under SwiftShader (deterministic) |
| `dom` | serialised DOM after scripted UI interactions |
| `rngTrace` (optional) | count of RNG draws per stage, to pinpoint the first divergence |

**Rust side:** the `cli` crate (native, fast) writes the same dumps for every CPU stage; the wasm
build is driven by the same Playwright scripts for `frame`, `pixels` and `dom`.

**Comparer (`parity/compare`):** reports the first difference per stage, with its path (e.g.
`world.dims[3].elev[1234]: 2 vs 3`, or `frame 1, call 87 drawArraysInstanced: count 412 vs 410`).

**Golden in, golden out.** Each stage can be fed the *TS-produced* input of the previous stage. An agent
porting `settle` tests it on TS-made stacks without waiting for anyone else, and the first divergence
is always in the stage that caused it.

**Seed matrix:** the same presets the TS tests use (default, 300 seeds; scale presets; settings sweep;
`scene()` fixtures for walls, cliffs, torches, pillars), plus every resolution for the bake. Particles
and anything that uses `Math.random` run with an injected, seeded source in both engines.

**Gate:** `node parity/run.mjs` runs everything; it must report zero differences before a merge.

## 7. Subagent coordination

**Phase 0: foundation (me, serially).** Everything parallel work depends on.
- Workspace, crate skeletons, `PORTING.md`, the build that embeds wasm in the page with the engine toggle.
- `jsnum`, with the V8 math ports and the differential fuzz green.
- `core` types and `rng` (every crate needs them), and the canonical (de)serialisers for every stage.
- The parity harness: TS trace hooks, dumper, comparer, seed matrix, `run.mjs`.
- GLSL moved to shared `.glsl` files (TS output checked unchanged).

**Phase 0.5: consolidation (me, or one agent, serially).** The TS registries of section 3, gated by
TS-before = TS-after on the whole matrix. Only then do the ports start, from the consolidated TS.

**Phase 1: parallel ports.** Each agent works in its own git worktree on its own branch, owns its
crates, and is done when its stages are green on the full matrix. Inputs come from golden dumps, so
nobody waits on anybody.

| Agent | Ports | Parity stages | Golden inputs |
|---|---|---|---|
| A `core` | settings, req, content, tileset, solver, view, shape | `core.*` (solver results, shape fields, settings normalisation) | none |
| B `gen-logic` | blueprint, plan, lockgraph, logic, regions, npcs, dungeon, validate | `blueprint`, `plan`, `logic` | settings |
| C `gen-tiles` | spatial, stackBase, stackFeatures, settle, tiles, interiorTiles | every `stack.*` pass, `world` | the `logic` dump |
| D `bake` | sdf, models, creatures, ground, sheet, walls, charAtlas | `bake.*`, `walls.*` | `world` (for walls) |
| — `content` | built in phase 0.5 from the TS registries, owned by me | every registry entry through every stage | none |
| E `render-cpu` | compose, lights, overview, terrain, water, props, objects, particles, palette, graphics | `compose`, `overview`, `lights`, ... | `world`, `bake` |
| F `gl` | renderer, gl (WebGL2 via web-sys) | `frame`, `pixels` | frame inputs dumped from TS |
| G `web-ui` | mapView, ui/*, main, page shell (no JS UI) | `dom`, interaction `frame` streams | everything above, via the real crates once merged |

Agent G starts once A–E have merged, since it needs the real crates. The others run at once. That is
seven agents, under the default limit of ten.

**My role while they run:** merge green branches into `rust/` on the session branch, keep `jsnum` and
the harness authoritative (an agent that needs a new JS behaviour asks; I add it to `jsnum` and the
fuzz), resolve shared-type changes, and re-run the full gate after each merge.

**Agent brief (every agent gets):** the module list, the parity stages it must turn green, the commands
to run them, `PORTING.md`, and "report the first divergence you can't explain rather than paper over it".

**Phase 2: integration.** End-to-end with no golden inputs: seed string → Rust world → Rust bake →
Rust frame, against TS, over the full matrix, plus scripted UI sessions (generate, change settings,
scrub the playthrough, switch layers, zoom, pan).

**Phase 3: improvements** (section 8), each behind the parity gate.

**Phase 4: graduation** (section 8b): tag `parity-proven`, then drop the JS emulation.

## 8. Improvements

Inside the parity boundary nothing changes. Outside it:

1. **Generation off the main thread.** The Rust generator runs in a Web Worker, so pressing Generate
   never freezes the page. The output is the same bytes.
2. **Parallel baking.** Sprites are independent, so baking runs across workers (native: threads) and
   is packed in the same order. Same atlas, faster start-up and resolution changes.
3. **A native CLI** (`cargo run -p cli -- gen --seeds 1..300`) runs the 300-seed test suites in
   seconds instead of minutes, which also makes the parity matrix cheap.
4. **Shared shaders** (above) and **typed stage boundaries**, which make future changes safer in both engines.
5. **Bugs found by the port** are fixed in both, with a test, and the reason is recorded.

## 8b. Phase 4: graduation (after parity is proven)

Parity is how the port proves it has no logic bugs, not a goal in itself. Once the whole matrix is
green, that commit is tagged `parity-proven`. The harness keeps working against the tag, so any later
question of "did the port ever match?" has an answer. Then the JS emulation is removed, step by step:

| JS emulation | Becomes |
|---|---|
| `jsnum::math` (V8's own sin, pow, hypot...) | the `libm` crate: pure Rust, the same result on every platform and in wasm (Rust's std math calls the platform's libm, so a seed could give a different world on another machine) |
| `f64` everywhere, `to_i32`/`imul`/`>>> 0` | real integer types (`u32` with wrapping arithmetic for the RNG and hashes, `usize` indices, `u8` tiles) |
| `JsMap`/`JsSet`, `Record` | `Vec`, `IndexMap`, `BTreeMap` or a struct, whichever fits; insertion order kept only where it means something |
| keys built from strings (`'wl:' + ...`, `'g:' + g`) | typed keys (enums and structs); no number formatting in hot paths |
| line-by-line structure | idiomatic Rust: iterators, `enum`s instead of string unions, modules shaped by the code, not by the TS files |

Each step changes the output, so from here on it is checked by what the output must *be*, not by what
the TS made:
- **Invariants:** every TS test suite (`test-*`: 300+ seeds, lints, solvability, tiles, rivers,
  dungeons, scale, settings sweep) ported to `cargo test` on the CLI, plus the world validator.
- **Self-parity** for refactors that should not change the output: Rust before = Rust after,
  as `parity/baseline.mjs` does for the TS.
- **Determinism:** the same seed gives the same bytes natively and in wasm, every run.
- **Visual checks:** a screenshot suite compared by eye (or perceptually) for steps that change
  the picture on purpose.

After graduation the TS is frozen as the historical reference, or retired.

### 8c. How graduation runs

Parity was proven on commit `20c7fad` (tagged `parity-proven` locally; the harness can check out that
commit to answer "did the port ever match?"):
- CPU gate: all 700 cases of the full tier, 274998 stage results, 0 different, 0 missing.
- Page gate: all 100 std cases x 15 steps, 0 different.
- GL gate: every view and graphics configuration, every renderer call and checked frame identical.

The steps run in this order, because the first ones keep the output and can still lean on the TS gate:

1. **Idiomatic Rust, same output.** Integer types, ordered maps instead of `JsMap`, typed keys, enums
   instead of string unions, iterators. Checked by the TS parity gate (quick + std CPU, quick page,
   quick GL) staying at 0 differences. Order: the foundation (`pcore`, `content`, `canon`) first, then
   `gen`, `shape` + `bake`, and `render` + `gl` + `web` in parallel, each in its own worktree.
2. **`libm` for `jsnum::math`.** Done. The first step that changes the output: `jsnum::math`'s
   transcendental functions and `hypot` are the `libm` crate's on every target (the fdlibm ports and
   the wasm build's calls into the browser's `Math` are gone); `round`, `min`/`max` and `pow`'s NaN
   cases keep their JS semantics. Checked by the ported test suites (`cargo test`, `cli test all`),
   `node parity/determinism.mjs` (native = native again = every thread count = wasm, on the quick
   tier's worlds and the atlas) and the page gate's screenshots (`--only ui --shots`). The CPU, page
   and GL gates now differ from the TS by design; they keep working on the `parity-proven` commit.
   Against the TS on the quick tier, every gen stage and world is still the same; the lights,
   particles and atlas stages differ, and the page's pixels do not change (the screenshot
   differences there were before the change too). Generation time is unchanged natively and in the
   page.
3. **The bugs the port found**, fixed in Rust (and the TS, while it is kept), each with a test.
4. `jsnum` is deleted once nothing uses it.

## 9. Risks

| Risk | Mitigation |
|---|---|
| V8 math differs from any Rust libm | port V8's own code; the fuzz proves it before any other port starts |
| Sort comparators that aren't consistent (NaN, ties) behave differently | audit all 34; port V8's TimSort if any depends on it |
| Hidden JS coercions (`undefined` in arithmetic, `NaN` keys) | `rngTrace` and stage dumps find them; fixed with a test in `jsnum` |
| GPU differences between machines | parity runs on SwiftShader, which is deterministic; real GPUs are only checked by eye |
| The TS keeps changing during the port | the harness pins a TS commit; changes after it land in both, one commit each |
| wasm size in a single-file page | release build with `opt-level = "z"`, wasm-opt; expected well under the 16 MB limit |

## 10. Done means

- `node parity/run.mjs` reports zero differences on the whole matrix, CPU stages and GPU frames alike.
- The page runs on either engine, with the same look and behaviour, and the toggle shows it.
- The TS test suites (`test-*`) pass against the Rust engine, through the CLI.
