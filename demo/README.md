# Playable world generator

The default build embeds the Rust engine in a standalone HTML game. The overworld starts with elevation and drainage. Regions, gates and entrances are then placed on that terrain. The progression solver checks the finished world.

## Run it

```sh
cd demo
npm install
npm run build        # builds the Rust/Wasm game into dist/index.html
npm test             # generator across hundreds of seeds, in Node
npm run check        # type-check
```

The release build needs the wasm32-unknown-unknown Rust target and the wasm-bindgen CLI version from rust/Cargo.lock. Open `dist/index.html` directly in a browser. Use `node build.mjs --typescript` to build the older TypeScript prototype in `dist/typescript.html`.

## Terrain playground

Run `node build-playground.mjs` from this directory and open `dist/terrain-playground.html` offline. **Generated** opens a seeded 176 × 132 height map. In **Terrain options**, **Cliff runs** controls the short spurs and recesses on long walls. **Terrace layout** selects local ledges or broad flanks. **Small landforms** selects cliff clusters or scattered features. Clusters can enclose a 6–9 tile chamber with a 2–3 tile entrance. **Feature scale** controls the density of local relief. Select **Generate** to apply the settings. The URL records the seed and options, including the original settings for older links.

The playground opens on seed `1pk9tes` with varied relief (1), six elevation levels, northward rise 2.4, shelf weight 2, zero ridges, ridge width 15%, contour variation 0.1 and small feature weight 2. Fractional weights work between the former presets. The three layout choices default to spurs and recesses, local terraces and cliff clusters.

Open **Water and regions** to adjust river density, ocean extent, the target number of land regions, beach weight (2) and marsh weight (0.5). The watershed reads the finished terrain. Oceans spread through low flats connected to the map edge, and springs follow level or descending ground to an ocean, pond or river hole. Tributaries can merge and widen their shared channel. Ponds fill the connected floor of an enclosed basin up to its cliff toes. On a drop, the wetted lip feeds parallel downhill lanes across the rock to the receiving water. Land regions begin as connected floors at the same elevation. Large floors split preferentially at narrow passages, and a shelf and its landings stay together. Cliff faces tend to join the floor above. Broad coastal strips can form their own regions. Neighboring pieces then merge toward the selected count using shared boundary length, elevation and saltwater proximity. The biome weights apply after that partition.

In **Regions**, tap a tile for its biome and region name. In **Rivers**, tap water to trace the current. With flippers, rocks stop the ride and dangerous rapids return it to the tile you entered. **Heights** and **Shelves** show the underlying geometry for the same seed.

Open **Terrace wrap** for a 24 × 20 example. In the **Shelves** view, teal follows a level walking route and gold marks the centers of its two 5 × 5 landings. The checker requires at least five shelf tiles between the approaches. For local terraces, closing the passage must disconnect the landings or make the walk at least three times as long and at least eight steps longer. Broad flanks retain the earlier 50% detour threshold. A **Shelf weight** of zero still permits naturally occurring ledges. Each generated map passes the same wall checker as the reference maps before it is displayed. The isolated rise and winding cliff trace the references on tile corners. Two-depth mountain adds four level-two peaks touching the edges of a level-one mountain. Every grid cell draws a single reusable square texture. Tap a tile for its texture ID, coordinates and wall facings. **Save tile PNG** exports that exact texture at the selected bake resolution. Use **Wall blend** to switch between the bottom contact, top contact, both (default), or the original hard edges. The **This tile** control overrides the map setting for the selected square. Each contact is a tile-sized overlay baked from the material on the adjoining floor. Scroll or pinch to zoom, drag to pan, and use **Grid** to override the automatic grid. **Heights** distinguishes the walkable surfaces above and below each face. Run `node --test src/terrain-playground/*.test.js` to check the reference dimensions and joins.

Run `node --test src/terrain-playground/wall-rules.test.js` to validate the final tile placements in all three playground maps. The checker compares height profiles across tile edges and internal diagonals and inspects the four tiles around each corner. A wall can run straight or turn 45° at a join. Opposing slopes need flat ground between them. An enclosed summit or basin floor must contain at least one full flat tile. Failures identify the rule and tile coordinates. A wall may continue beyond the map boundary.

## Terrain atlas

With the Rust target `wasm32-unknown-unknown` installed, run `node build-terrain.mjs` from this directory and open `dist/terrain.html`. The atlas uses the playable world’s default tile dimensions, coastline selection and region count. Enter the same seed in both to inspect the same terrain. The left pane shows the bed, including the seabed. The right pane colors land regions with their game biome colors and shows oceans, lakes and rivers. Use the Land color control to compare the biome footprints with elevation. Beach frequency and Marsh frequency range from Off to 4×. The defaults are 2× and 0.5× respectively. Set both to 1× to use the original balance. Reassigning regions keeps the same terrain in memory. The playable Rust game exposes the same frequency controls in World settings.

## What is where

| Path | Role |
| --- | --- |
| `src/core/types.ts` | The whole data contract. Plain data, written to port 1:1 to Rust structs and enums. |
| `src/core/req.ts` | Requirement expressions: `has`, `use` (spend a renewable), `all`, `any`. |
| `src/core/solver.ts` | Sphere search. Renewable consumables, worst-case small keys. |
| `src/core/content.ts` | The premade set: items, the gate each one opens, biomes. |
| `src/core/settings.ts` | Generation and item settings, described by metadata so a UI or config file can be generated from them. |
| `src/gen/plan.ts` | Level 0. Fixes the tool order and what each world must contain. |
| `src/gen/lockgraph.ts` | The generic forward lock-and-key builder, used for regions and for dungeon rooms. |
| `src/gen/regions.ts` | World → regions → places. Same routine for overworld, underworld, sky. |
| `src/gen/dungeon.ts` | Place → rooms, with small keys and a boss key. |
| `src/gen/npcs.ts` | NPCs as monotone stage machines; quests. |
| `src/gen/logic.ts` | Orchestrates the above, then adds loops, ledges and extra stairs. |
| `src/gen/stack*.ts`, `interiorTiles.ts`, `tiles.ts` | Tile realisation, and the proof that tiles match the graph. |
| `src/gen/validate.ts` | Lints: solvable, complete, no soft-lock, refills, keys, NPCs, briefs. |
| `src/render/` | Canvas map view (zoom, height layers, particles). Demo only. |
| `src/ui/` | Side panels. Demo only. |

`core/` and `gen/` have no DOM dependency; they are the part that becomes the Rust crate.

## The rules that keep worlds valid

1. **Requirements live on edges and checks**, never on nodes.
2. **Constraints flow down.** A node receives the items guaranteed on entry and an ordered
   list of payloads it must contain. Child seeds derive from the parent seed plus the child id.
3. **Forward construction.** A node is attached with a lock made only from items already
   owned, so the tree is solvable before any solver runs.
4. **Loops are proposals.** Shortcuts, one-way ledges and extra stairs are added after the
   tree and kept only if the lints still pass.
5. **Consumables are renewable or unusable.** Ammo is never counted. Each ammo gate gets a
   free refill on its near side; shops need rupees, which have a free source at the start.
6. **Small keys are worst-case.** A locked door opens in logic only when the player holds
   enough keys for every locked door currently in front of them.
7. **NPCs only move forward**, driven by what the player owns, and never to an unreachable zone.
8. **Tiles are verified.** Walkable tiles are flood-filled into zones; every gate must
   separate exactly the two zones of its edge. A map that disagrees is discarded and the
   next attempt runs from a derived seed, so results stay deterministic per seed.

## Rivers

- A river is a path on the lattice of screen corners, traced downhill before the lock graph
  exists. A course that would cut off a bank too small to use is rejected (a bank needs a
  screen more than the river is wide, and one more again: walls and their room come out of it).
- On a region border it replaces the rim. Through a region it splits that region into two
  banks, which the lock-graph builder then treats as ordinary neighbouring regions joined by a
  bridge (any gate can stand on a bridge).
- River water (`T.WATER`) is swimmable with the Swim Gear; rough water (`T.DEEP`, lake and
  sea rims) never is.
- River logic is read off the painted map: each stretch is a zone, a bank level with the
  water is a two-way shore edge needing the Swim Gear, and a drop in level is a one-way
  waterfall. These are extra edges, so they cannot break a solvable world; one-way edges are
  re-checked and get a ladder or vine (two-way) if they could trap the player.
- Caves can have an underground river across the room, with the treasure on the far bank.

## Sea, islands and outcrops

- Every seed has a `landlocked` value; each side of the map is sea with probability
  `1 - landlocked`. On a sea side the map grows by `oceanSize` screens of open water beyond the
  land's rectangle, so the ocean is a place of its own and not a border a few tiles wide.
- What is not land is a filler region: ocean toward sea sides, mountain range, thicket or wastes
  toward sides where the world goes on.
- Islands are regions. `carveIslands` cuts them out of open sea (water on all eight sides) after
  the mainland is partitioned, and `buildLockGraph` attaches them through "sea candidates":
  pairs of regions on the same sea, usable only once the Boat is owned. That makes the Boat a
  progression item. Without a Boat in the world, a ferryman works every island pier instead.
- A sea crossing is two graph edges, pier to sea to pier, so both piers are required features:
  if the tile pass cannot build one, the attempt fails and the next derived seed is tried.
  Other docks are still optional extras, built where they fit.
- A world that starts on an island (stairs down, beanstalk up) may run on under or over the sea.
- Outcrops are grown tile by tile in the tile pass, so no two have the same outline: reefs of
  rock, sandbars, and cays that may hold a chest or pots. Ground to stand on only appears on a
  sea somebody can sail. `outcrops` is a count per 50 screens of water.

## Floors, tunnels, cave heights and water

- A dungeon may have several floors (`dungeonFloors`). Every floor is its own interior
  dimension on the same room grid, so a staircase joins the room directly above to the room
  directly below at the same tile. Stairs are edges of the same lock graph as doors: rooms on
  all floors are its nodes, vertical neighbours are extra candidates. The page shows a tab per
  floor while you are inside.
- A tunnel is a cave with two mouths (`tunnels`): an edge between two regions is realised as
  mouth, chambers, mouth, with the gate on a passage inside. The graph does not change shape;
  the edge just has more tiles. A cave mouth that finds no open ground opens in the region's
  own rim instead.
- Cave heights (`caveHeights`): underworld regions lie on different levels, so the existing
  stairs, ledges and waterfalls appear underground; tunnels climb from one mouth's height to
  the other's; cave and dungeon rooms may have a raised ledge with stairs.
- Launch flowers grow on small suspended rocks and on shelves along cavern walls. The dark
  chasm is dry, impassable terrain. An island's exposed edge shows a hanging rock face.
  In the viewer, choose a flower and burrow to launch up to four tiles. To grapple, select
  nearby walkable ground, choose **Aim Hookshot from here**, then select a highlighted flower
  within five tiles. The player is pulled into the flower and can launch from there.
  Walls and gates block both moves. World generation checks that one-way landings have an
  onward route even when the Hookshot is unavailable.
- Cave water: rivers run through the underworld (`caveRivers`) under the rules of rivers above
  ground, caves have pools, and a swim gate inside a tunnel is a flooded passage.
- Lava (`lava`): pools are grown tile by tile in underworld caves, mostly magma ones. A pool has
  no holes and keeps a full ring of open floor, so it can be walked round and never cuts a
  cave in two. An underworld river that rises in a magma cave runs molten (no swimming), and
  places entered from a magma cave have lava in their pools and pits.
- Free refills are judged per building: a dungeon's entrance hall covers all of its floors.

## Castle and town

- Both are chosen after the region graph is built and before anything is placed, so they are
  ordinary regions with a different look. The castle is the region that holds the Sealed
  Sanctum when that is above ground (the sanctum is then its keep), else the deepest region;
  the town is a roomy region near the start.
- The castle is `blocky`: the border warp is switched off for it, so its outline follows the
  screen grid. Its rim is a stone wall two tiles thick and two levels high, with a tower on
  every outward corner. A river along its border is a moat.
- The town places houses on lots: a lattice of door tiles around the square, nearest first, so
  houses stand in rows and every door is on a street. A few houses can be entered.

## Walls seen from every side

The map uses a flat tile grid. Raised rock slopes toward its lower neighbour. A wall face
occupies part of the rock's footprint. The generator, tile checker and renderer share the
surface geometry in `core/shape.ts` and the Rust shape crate. Lower land and lower water both
expose a wall face.

- Pattern 1, rooms (interiors and the underworld): runs chosen so all four faces are about
  equally wide on screen.
- Pattern 2, outdoors (overworld, sky, castle walls): the face that looks south is tall, the
  other three are narrow.
- Pattern 3, lip: the south face as in the dimension's own pattern, the others a thin bevel.
  Steps down to water use it; `Dimension.lip` lets a tile ask for it.

Two guarantees keep a tile from losing its top however faces crowd it. They are part of the
shape model, so they cannot change which tiles can be walked on, the zones or the logic graph:

- Ground that can be walked on is level. Its sides are upright; no face ever runs across it.
  (A bank, a bridge, a pier and a path stay full tiles.)
- Faces are fitted to the room they have. Where raised ground ends in a face on both sides (a
  lone hill, a ridge, a thin wall), the two runs shrink together until `MIN_TOP` px of top is
  left. If that still leaves no top anywhere (a ridge that runs diagonally), the tile shrinks
  its own faces until it has one; at zero it is a plain block, so this always ends. The fit is
  worked out once per tile on the CPU and handed to the shader in the lift texture.

The renderer writes each textured face's height and normal to the G-buffer for lighting.
The wall settings control how far each face projects into its map tile.

Dungeon rooms share the same grid spacing. A chamber that needs an extra level for its ledge
has a lower floor and stairs at entrances from higher ground. Two adjacent sunken rooms
share a level passage. Storey stairs still line up on the same tile across floors.

### Wall textures

The terrain worker bakes the material geometry, albedo, normal, relief, emission and contact
masks at the selected **Texture resolution** (16, 32, 64 or 128 texels per tile). World position
selects among compatible ground variants. The same geometry and seed survive resolution changes.

- Straight, diagonal, inside-corner and outside-corner frames follow the actual cliff geometry.
  A two-row south face has a 1×2 frame, including a full-height diagonal at its ends. At 64 texels
  per tile, the face has 64×128 texels per level. Multi-level faces use a connecting middle section
  between a single crest and foot. Wall materials come from the crest of each panel, and the relief
  of adjoining materials breaks up the boundary between them.
- Wall-foot and lip overlays each have sixteen connection masks. North, east, south and west
  contribute 1, 2, 4 and 8. At a 45° cut, both contacts run along the face geometry.
- Floating rocks use their four neighbours to shape the exposed ledge. The top uses the world’s
  connected slab material. The underside is baked from the ledge contour and its tapered lower
  cross-section, with per-texel height and normals above the chasm.

- **A wall cut at 45 degrees.** The corner tile of raised ground is cut: its outer half is the
  lower ground beside it (land or water), and the wall runs along the diagonal, as deep as the
  walls it joins. The tiles the diagonal wall crosses are closed ground, so the edge of the top
  above it is diagonal too; where a walkable tile is in the way and cannot be closed, the corner
  is left square.
- **Flat material transitions.** Water, sand, marsh and other natural grounds choose among sixteen texture variants
  using the world seed and the four vertices of each tile. Adjacent tiles share the two colours
  along their common edge, keeping material detail and surface normals continuous. Cardinal and diagonal neighbours determine the overlay's
  shape. The two materials' height maps select exposed texels along the boundary, so rock
  breaks up a shoreline and gravel extends unevenly into grass. Paths keep their width through
  45° turns. Deck planks retain straight edges and a consistent grain direction.

`poosheen.scene(rows, { settle })` in the browser console replaces the overworld with a hand-drawn
test map (one character per tile; the legend is in `src/main.ts`), which is how wall shapes are
checked on screen.

### The wall table (how walls are sized, and how to add a kind)

`WALL_STYLES` in `src/core/shape.ts` has one row per kind of wall. Each row says how many
tiles each face reaches into the raised ground, and whether outward corners are cut at 45
degrees:

| kind | north | south | sides | corners |
| --- | --- | --- | --- | --- |
| `outdoor` (cliffs, hills) | 1 | 2 | 1 | cut |
| `rampart` (a castle's walls and towers) | 1 | 2 | 1 | square |
| `cave` (caves, the underworld) | 1 | 1 | 1 | cut |
| `built` (dungeons, houses) | 1 | 1 | 1 | cut along diagonal runs in the floor plan |

Everything else follows from the row, nothing is written twice:

- the renderer clips the baked face to the triangles that occupy that depth;
- the generator's tidy-up (`src/gen/settle.ts`) closes the ground behind a face to that depth,
  so a face is never cut short by walkable ground;
- a raised place is never smaller than its walls plus one tile of top: 3 by 4 tiles outdoors,
  3 by 3 in rooms. Something one tile short grows by a tile where that changes nothing about
  where one can walk; anything smaller comes down to the ground beside it and stays closed;
- outward corners of `cut` kinds are cut, so a raised place ends up eight-sided;
- the tile checker reports every one of these that does not hold.

Two rules keep walls from colliding, both checked where heights are chosen rather than patched
afterwards:

- at any point where screens meet there are at most two heights. Where three regions of
  different heights meet, their walls collide and no shape of the ground is clean, so the
  highest of the three comes down to the next height below it (`logic.ts`);
- a corner is only cut where the ground behind it, measured along the diagonal, has room for
  its own diagonal face, the face at the far side and a tile of top between. Otherwise it stays
  square rather than leave a patch of top smaller than a tile (`settle.ts`).

To add a kind of wall: add a row, and name it in `wallStyle()` (which ground on which kind of
map follows it). One limit: the depths are per kind of map, because the drawing reads them
once per map; corners can differ from ground to ground.

Water and lava lie exactly on the level of the land beside them: the sea on the level of the
lowest shore, a river or a pool on the level of its lower bank. There is no bank and no step.
Higher ground that reaches water ends in a wall like any other. A river is one level from bank
to bank: it steps only along its flow, where it falls over its whole width, and it never
stands above other water beside it unless it flows into it. (`test-render` counts steps that
run along a river; there are none.)

## The tile table

`core/tileset.ts` is the one place that says what every ground, prop and object is: where it
belongs (overworld, underworld, sky, interior), which wall patterns it has when it is raised,
and what it needs around it (level ground, a clear view of the wall face behind it, footing).
"Level" is not a rule of thumb about neighbours: it asks `core/shape.ts` whether the surface
under the thing's footprint is at the top of its tile, which is exactly what gets drawn.

- `checkTiles` walks every tile of every map and reports each unmet need, wording the report
  from the table: "Pine needs level ground: it stands on the face of a height step". A new tile
  or a new need is checked without writing a new warning. It also checks the rules that hold
  for all tiles: a raised tile has its map's wall pattern and reaches its height somewhere, and
  a height step between two walkable tiles has stairs.
- The result is the "tile table" line in the Checks tab. It is a warning, not a failure: the
  world is still valid and is not generated again.
- `gen/settle.ts` is the generator's tidy-up. It asks the same questions and applies the fix
  the table names: the prop goes, or becomes the low one the table gives (a tree at the foot of
  a cliff becomes a rock). Placement of chests, creatures and the like asks the table too
  (`canHold`).
- `test-tiles.ts` plants one violation of each kind and expects it to be named, expects
  generated worlds to raise none, and runs sketched shapes (a lone hill, ridges in every
  direction, a peak, thin and thick walls, a causeway, a bank) through the model to confirm
  each keeps a top and its walkable ground level.

## Settings

`generateWorld(seed, settings?)` takes a partial `GenSettings`; anything missing falls back to
the defaults and everything is clamped into range. The same seed with the same settings
always gives the same world.

- **Generation settings** cover world size and region count, the stacked layers, dungeon
  count and size, lock density, loops and ledges, which quests and NPCs exist, and prices.
- **Item settings** switch each tool on or off, say roughly when it appears (start, early,
  any, late) and whether it is loose or a dungeon treasure, and set carry capacities.

Settings that cannot work are not silently fixed. A shop price above any wallet, for
example, shows up as a failed "everything is obtainable" check. `npm test` includes a fuzz
run of random settings across seeds.

## Known simplifications

- A region is one walkable zone (plus gated alcoves). Regions do not have internal puzzles yet.
- The one-way soft-lock check is conservative: it assumes the minimum inventory a player
  must hold at the top of a drop.
- Rooms are single screens; there is no room-internal puzzle generation.
- Tile art is procedural placeholder drawing, not the pre-rendered 3D look planned for Bevy.

## Fast loop for the Rust engine

    node build.mjs --rust --dev   # dist/rust-dev.html: no LTO, no wasm-opt (~3 s after an edit; release takes ~80 s)
    node serve.mjs                # http://localhost:8080/demo/dist/rust-dev.html

The dev page reads every `rust/crates/gl/shaders/*.glsl` from disk when it loads, so a shader edit
needs only a page reload, with no build. Run the full release build and the gates once, at the end.
