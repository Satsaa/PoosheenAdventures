# Porting rules

The Rust engine must produce **exactly** what the TS in `demo/src` produces: same bytes, same floats
(bit for bit), same GL calls, same pixels, same DOM. The parity harness (`parity/`) checks it. These
rules are how you get there; read `PLAN.md` for the why.

## Structure

- One Rust module per TS module, same name in snake_case (`stackFeatures.ts` -> `stack_features.rs`),
  in the crate the plan assigns. Same functions, same names in snake_case, same order in the file.
- Port **line by line**: same statements, same order of operations, same loop order and bounds, same
  early exits. Carry the comments over (they explain the rules, not the language).
- Things in the world (tiles, props, items, biomes, creatures, entrances) are **data in `content`**.
  Code asks the registry (`tile(g).liquid`); it never matches on an id outside `content`.
- No new abstractions in a port. If you need a shared helper, it goes in a shared crate (`jsnum`,
  `pcore`, `content`) and you say so in your report. No duplicated logic: if two places share a rule,
  one function holds it.
- Clippy clean (`cargo clippy --all-targets -- -D warnings`). Split files that pass ~600 lines by
  responsibility.

## Numbers (`jsnum`)

- A TS `number` is `f64`. Integer-valued numbers used as indices are converted where they are used
  (`as usize` only after the value is known integral and in range, exactly as JS would index).
- Typed arrays keep their element type: `Uint8Array` -> `u8` written with `jsnum::to_u8`,
  `Uint8ClampedArray` -> `to_u8_clamped`, `Int8Array` -> `to_i8`, `Int16Array` -> `to_i16`,
  `Int32Array` -> `to_i32`, `Uint32Array` -> `to_u32`, `Float32Array` -> `jsnum::fround`. Never `as`.
- **Every `Math.*` goes through `jsnum::math`** (`sin`, `cos`, `exp`, `log`, `pow`, `atan2`, `hypot`,
  `log2`, `sqrt`, `round`, `floor`, `ceil`, `sign`, `min`, `max`, `abs`, `trunc`), never `f64::sin` &
  co. (std goes to the platform's libm, which differs between platforms in the last bit). The
  transcendental ones are the `libm` crate's, the same bits natively and in wasm; they are no longer
  V8's, so they do not match the TS. `Math.min/max` with NaN and `-0`, and `Math.round` (half up),
  follow JS; use the `jsnum` ones.
- `x | 0` -> `to_i32(x)`, `x >>> 0` -> `to_u32(x)`, `Math.imul` -> `imul`, `<<`/`>>`/`>>>` on
  numbers -> the `jsnum` shift helpers (they coerce first).
- `%` on numbers -> `jsnum::rem` (same as Rust `%` on f64, kept explicit).
- Never reorder or fuse float arithmetic: `a + b + c` is `(a + b) + c`; no `mul_add`; no algebraic
  "simplification"; constants written as in TS (`1 / 3`, not `0.333...`).
- Number to string (`${x}`, `String(x)`, `+ ''`): `jsnum::to_js_string`. Keys built from numbers
  (`'g:' + g`, `` `wl:${...}` ``) must use it.
- `Math.random`, `Date.now`, `performance.now`: never called directly. Take them from the injected
  `pcore::env` (parity runs seed it).

## Collections

- `Map`/`Set` -> `jsnum::JsMap`/`JsSet` (insertion order; deleting then re-adding moves to the end).
  A plain `HashMap` only where the TS never iterates it, and say so in a comment.
- `Object.keys/entries` over a record: check the key order JS uses (integer-like keys first,
  ascending, then insertion order) and reproduce it.
- `arr.sort(cmp)`: stable `sort_by` with the same comparator. A bare `.sort()` on numbers sorts them
  as strings: `jsnum::sort_default`. If a comparator can return NaN or is inconsistent, stop and report.
- Arrays that TS grows with `push` are `Vec`; holes and `undefined` are `Option`.

## Testing

- Your stages are green when `node parity/run.mjs --stage <name>` reports zero differences over the
  full matrix. Feed your stage the TS-made input of the stage before (`--golden-in`) so you never wait
  on another port.
- Report the first divergence you can't explain instead of papering over it. Never special-case a
  seed, a value or a tolerance to get green.
- Bugs found in the TS are reported, not fixed in one engine only.

## Fixed after parity

Bugs and oddities the port found in the TS, fixed in the Rust engine once it was proven identical
(tag `parity-proven`). Each changes the output on purpose; the TS keeps the old behaviour.

- **Tunnel rooms were not graph zones** (gen, `add_loops`). A shortcut tunnel dug under a border
  makes new zones (`{id}.r{k}`), but the graph's zone list had been copied before, so the solver,
  the lints and the page's map never saw them, and their edges led outside the graph. The tunnel's
  zones are now added to the list as it is dug. Test: `gen/tests/fixed_after_parity.rs`
  `tunnel_rooms_are_graph_zones`.
- **Holes in `dim.regions`** (gen, `placeFeatures`). A region with no free walkable tile for its
  anchor was reported as a problem and then skipped, leaving a hole in the map's region list
  (`undefined`, dumped as `null`) for every reader of `dim.regions[dim.region[i]]` to trip on. It
  is now still listed, at its tile nearest its middle (the problem is still reported, and no zone
  is anchored there). The placeholder entries and the dump's `null` patching are gone, and
  `set_region` refuses to make a hole. Tests: `gen/tests/fixed_after_parity.rs`
  `every_region_is_listed`, `set_region_lists_regions_in_order`.
- **`verify` threw on an entrance whose edge was dropped** (gen, `realiseTiles`). Optional ways the
  map has no room for are taken out of the logic (`dropEdge`); an entrance object still naming such
  an edge made `verify` read `.a` of `undefined` and the whole generation throw. It is now a
  problem of the attempt like any other mismatch between map and logic (another attempt follows
  when one can). Test: `gen` `tiles::tests::entrance_on_a_dropped_edge_is_a_problem`.
- **A corner fill taken back kept the wall's lip** (gen, `fill_corners`). A floor tile in a cave
  corner is raised to wall, then put back when the result is not a clean corner; the put-back
  restored ground, level, solidity and zone, but not the lip `raise` had copied from the wall, so a
  floor tile could keep a wall's lip. Everything `raise` changes is now saved and restored. The
  TS's separate `jambLate` was the same rule as `jamb`; the port already shares one. Test:
  `gen` `settle_shape::tests::undone_fill_restores_the_lip`.
- **The unused `tower` array** (gen, `initStack`) was never ported; only a note about it was left,
  now removed.
- **Static sprite keys matched by prefix** (bake, `STATIC_KEYS`). `/^(torch|rail:)/` took any
  model whose key starts with "torch" as the wall torch, composed into the terrain. Only "torch"
  itself is now. No model is named like that today, so nothing drawn changes. Test: `bake`
  `index::tests::static_keys_are_the_torch_and_the_rails`.
- **The character atlas dropped frames silently** (bake, `charAtlas`). Past slot 384 `bakeOne`
  returned without baking, and the clip stayed unready for good. Slots are never given back, so
  the atlas must hold every frame of every kind; it does (372 at the most frames a clip can have),
  and `CharAtlas::new` now checks that it does, and a full atlas is an error, not a silent skip.
  Tests: `bake` `char_atlas::tests::every_kind_fits_at_any_frame_rate`, `every_kind_bakes_whole`.
- **Wall pieces found blank stayed blank for good** (bake, `walls.ts` `blank`). The set of piece keys
  found to have no face texel was never cleared: not for a new world (it only grew), and not when
  the resolution changed, though a key does not name the scale and a piece blank when sampled
  coarsely can have face texels at a finer scale (it would then never be drawn). The pieces baked
  ahead on other threads had the same problem, and could be taken at the wrong scale. Both are
  now the current scale's, and forgotten with the sheet's wall pieces when a new world is shown.
  Test: `bake` `walls::tests::blank_pieces_belong_to_their_scale_and_world`.
- **Dead branches in the ground recipes** (bake, `groundTile`). Magma added `(n1 > 0.6 ? 0 : 0)`, and
  the shading pass skipped texels whose step was exactly -1 as "whitecap already written", left
  from a whitecap pass that no longer exists: such a texel would have stayed transparent. Both are
  gone. Test: `bake` `ground::tests::ground_tiles_are_opaque`.
- **Baked outlines by an `< 0.5` rule** (bake, `renderModel` `outline`). Models carried an outline
  strength, but only one below 0.5 was baked in (darkening the edge), so of all the strengths set
  only the dock's 0.45 ever did anything: the dock's edge was darkened for good, on top of the rim
  the renderer draws from the Outline settings, and the other strengths were dead. Outlines are now
  only the renderer's (every model marks its rim), and the strengths are gone. Test: `bake`
  `fixtures::tests::the_dock_is_not_baked_darker_at_its_edge`.
- **`6.283` and `6.28` for a full turn** (page `mapView.ts`, `particles.ts`, `creatures.ts`). The
  motes around a seal or a portal were spawned at `random() * 6.283`, the map's creatures got their
  phase from the same constant, particles theirs from `6.28`, and the wisp's tail swung through
  `sin(walk * 6.28)`, which does not come back to its start when the walk cycle does. All are a
  full turn (`TAU`) now. Not tested: the difference is a sliver of the circle, under a texel.
- **A restored GL context kept dead textures** (gl, `init` on `webglcontextrestored`). `init` asked
  for `useResolution(16)`, which does nothing when the bake scale is already 1: the terrain atlas,
  character atlas and sprite sheet textures stayed those of the lost context (nothing drawn). At
  any other scale it fell back to 16 px a tile, and the sprite sheet, kept by its id, stayed dead
  too. `init` now makes every texture and render target again, at the scale in use, dropping the
  old handles rather than deleting them (they are not the new context's). The page also polls the
  renderer each frame while the context is lost: before, it only asked `lost()` and drew nothing,
  so the context's return was never seen and the map said WebGL2 was missing. Checked in the browser by losing
  and restoring the context (`WEBGL_lose_context`); there is no GL in the unit tests.
- **A badly encoded address stopped the page** (page, `main.ts`). `decodeURIComponent` on a hash
  like `#%E0%A4%A` throws, and nothing after it ran: no world was ever made. Such a hash now counts
  as no hash, and the page starts from the seed box. Checked in the browser with that hash (the
  page is wasm only; no unit test reaches `location`).
- **`BANK_RISE = 0`** (shape, `veAt`). Land was to stand a little above liquid of its own level, but
  the rise was set to 0, so the term added nothing to every tile's height. The constant and the
  term are gone; heights are unchanged (the parity `shape-global` dump no longer lists it).
- **Dead code in the overview and the renderer's compose** (render `buildOverview`, gl
  `composeChunk`, `prepareDim`, `frame`). The overview worked out the lift and bottom row of a
  cliff face for a branch switched off with `if (false && ...)`, and so took the void's lift only
  for that; the renderer read the clock for timings it no longer keeps, and kept a character atlas
  version nobody read. All gone (`build_overview` no longer takes `void_lift`). Nothing drawn
  changes.
- **The crystal biome's overview colour** (render `atlasColors.emit`). On the overview a crystal
  glowed in a colour picked from its position (`(x * 7 + y * 13) % 2`), while the crystal drawn
  there and its light take the colour of the sprite variant the world's seed picks; about half the
  crystals showed the other colour when the map was zoomed out. The overview now picks the same
  variant (`atlasColors` takes the seed). Test: `render/tests/fixed_after_parity.rs`
  `crystals_glow_on_the_overview_as_they_light`.
- **Ids matched outside `content`** (render `objectLights`, `objectKey`, `wallStyle`). The wisp's
  glow was a light for `enemy === 'wisp'` in the renderer; entrance sprites were picked by
  `style.startsWith('stairs')` and `=== 'dock'`, and drawn into the wall unless their key
  contained "stairs", "beanstalk" or "exit" (any style named with one of those words would have
  been taken in). The light is now the enemy kind's registry data (`EnemyKind.light`, looked up
  with `enemy_kind`), whether an entrance stands free is its style's (`EntranceDef.free`), and the
  styles are the `PlaceStyle` enum. What is drawn and lit does not change (the parity content dump
  now lists the two new fields). Tests: `render/tests/fixed_after_parity.rs`
  `enemies_carry_their_kinds_light`, `entrances_stand_in_walls_by_their_style`.
