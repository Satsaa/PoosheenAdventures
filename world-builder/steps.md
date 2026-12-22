# World generation steps

The builder runs a dependency graph of synchronous steps. The active tab selects the requested output. **Build** applies the settings and runs only the steps needed to produce that output. Selecting another tab reuses completed results from the same world. Pending changes to settings take effect the next time you press **Build**.

Each pass can run nested operations, repeat attempts and skip work. The trace records the resulting tree in execution order. Graph grammar rewrites inside a pass still make their own weighted choices.

## Detailed view

Use the branching icon at the right of the second toolbar row to switch between the map and its dependency graph. Arrows run from an input to its consumer. Dashed nodes represent skipped passes. The rounded Final node combines existing previews. Changing layers updates the graph to include only the selected output and its prerequisites.

Select a node to see every operation inside that pass, including repeated grammar attempts. Search by operation, full path, rule, status or rejection reason. Select an entry for its path, indicators and replay duration. The arrow keys, Home and End navigate the results. On a narrow display, use the back arrow to return to the graph. The expand icon opens the graph in fullscreen.

The graph uses the settings from the last build. `build.subgraph(viewId)` returns the scheduled nodes and their inputs. `build.subgraph(viewId, stepId)` also replays the chosen pass from its input checkpoints and returns its nested events. Durations measure that replay. Only the selected branch is traced, and the viewer draws the visible rows as you scroll.

## Follow a build

Run this from Node in the `world-builder` directory. The bundled page also defines `WorldObjects`.

```js
const WorldObjects = require('./objects.js')
const build = WorldObjects.createBuilder({
  onStep(event) {
    console.log(event.id, event.status, event.indicators)
  }
})
const {map, objects} = build(2, 320, 240)
const graph = build.connectivity()
```

The optional callback runs when a step finishes, so children finish before their parents. Sort on `order` for start order. A live build reports cache hits and only the work it actually performed. Normal builds collect no trace. The page still defers connectivity until requested.

## Preview a step

The viewer gets its tabs from the program definitions before generation begins. The same program runs in the worker, the browser fallback, the Node builder and replay.

- **Terrain** opens the relief preview. Its three controls follow the actual terrain group in generation order.
  - **Rough terrain** shows the fitted height field and coastline before climate or regional planning.
  - **Climate** requests that rough land and generates air masses. The air masses favour the fitted land, with diagonal coastal cells contributing half their area. Warmth depends on latitude, the share of land to the north, and a seeded random variation. Offshore zones appear muted so you can see which land they overlap.
  - **Relief** reuses the fitted land and climate. It builds terraces, walls, rivers and local climate. Region influence can require a draft territory plan. Local terrain overrides can require a provisional partition. These are private inputs. Neither publishes final territory ownership.
- **Regions** groups two checkpoints.
  - **Region boundaries** produces natural ownership triangles and biome records.
  - **Subregions** partitions those territories into named localities.
- **Water depth** applies the final shore profiles to sea and lake beds. Earlier views show water coverage without depth contours.
- **Objects** assembles the survey and places settlements, crossings and landmarks. Settlement ownership is first available here. Within a layout, `character` generates `materials` and `street-preferences`. The `streets` pass grows the network before lots are filled. After `architecture` and `frontages`, the `entrances` grammar fits south-facing doors. The `condition` pass assigns abandonment to settled sites and their buildings.
  - `gameplay-intent` groups physically related walking areas before settlement placement. Local traits influence settlement, cave, temple, dungeon, crossing, ascent, detour and equipment odds.
  - `landmarks` fits cave and temple sites and surveys possible dungeon entrances.
  - `progression` surveys potential crossings, selects a start, expands exploration routes and weighs dungeon purposes. Inspect a `candidate` for its route and its `opportunity` child for the competing weights.
    - `inner-areas` evaluates branches within each gameplay region. It selects destinations using connected floor space, summit access, junctions and local sites.
    - `exploration/demand` propagates destination demand back toward reachable ground. Inspect a connection for its competing sites and the area it serves.
    - `fit-routes` tests the whole set of landing footprints before building. A `revise` event identifies the later destination and the earlier choice it invalidated. An infeasible set triggers another search.
    - `exploration/voyages` checks water paths between pairs of berths. A successful voyage can trigger inland connections on the far shore.
  - `crossings` evaluates remaining spans against the reserved entrances, underground routes and protected hurdles.
  - `realization` places dungeon entrances and records the branches needed to reach each connected area.
  - `review-layout` can request a new fit when a layout blocks a candidate route to a requested destination. A rejected refit leaves the first layout in place. Inspect `sameStart`, `recovered`, `lostLandings` and `walkableGain` to see why.
- **Interiors** assigns destinations and expands buildings into floor maps. Each interior fits walls and landings. Caves then generate relief. For a dungeon, inspect `landings` to see arrivals and `shaft-returns` to see the selected return routes and their directions. The final validation recomputes walking areas, checks the realized branch endpoints and tests directed returns. Changing Cave scale reuses the surface and reruns Interiors.
- **[Items](items.md)** evaluates access on built routes, places equipment and verifies reachability from the start. The key icon opens the discovery rounds. Changing surface interaction weights or their available providers can invalidate Objects and its dependents. Anchor-only changes reuse Interiors.
- [**Gameplay regions**](gameplay.png) reconciles the initial preferences with reachable areas, discovery rounds, crossings, interior routes and usable movement abilities. Select a region to compare its preferences with the realized connections. [Inner areas](inner-areas.png) shows how the built routes divide each reachable region. Colors represent discovery rounds. Tap a number to see what the area contains and how to enter it.
- **Connectivity** analyzes the finished map, objects and shared dungeon routes. Its different views reuse one result.
- **Final** combines the completed terrain, biome colors, water depth and objects without boundary lines, labels or graph overlays. It includes pickup and obstacle markers from Items and leaves Connectivity deferred. The globe opens this view. It is the default when no view preference is saved.

Changing the seed, dimensions, islandiness or straightness rebuilds the land and climate. Hilliness, regional influence, rivers and settlement settings leave the starting climate intact. The final local temperature still depends on elevation and moisture.

Use `build.to` to apply settings and request an output, then `build.resume` to request another. The result lists executed passes in `ran`. Each batch of preview updates includes fresh data and declarations of invalidated views. Apply the whole batch to one store per builder. Use replay for an independent historical copy.

```js
const store = require('./steps.js').previews()
const world = require('./objects.js').createBuilder()
console.table(world.views)
const start = world.to('regions', 2, 320, 240)
console.log(start.ran)
store.apply(start.previews)
console.log(store.read('regions').regions.length)
const later = world.resume('connectivity')
console.log(later.ran)
store.apply(later.previews)
console.log(store.read('connectivity').graph.areas.length)
```

## Declare a pass

`Steps.program` orders passes by their dependencies. Each definition declares the inputs its `run` function receives in `inputs`. A `key(config)` supplies direct settings for the cache. Changes propagate to dependent passes. A disabled optional branch ignores changes to its own inputs while it stays disabled.

A `preview` makes a step available to the viewer. The default preview contains the result plus the preview fields of direct public inputs. Set `project` to select transferable fields from the result. Set `preview.inputs` to select which public inputs the renderer inherits. These must already be public ancestors in the generation graph. The program rejects missing inputs, references to future or unrelated steps, cycles and duplicate preview fields.

Use a slash-separated `group` path to nest execution scopes. For example, `atlas/terrain/climate` runs after `atlas/terrain/base`. A preview can set `parent` to appear in the controls under another preview. This changes navigation only. A `composite` definition lists existing preview inputs for a renderer and has no `run` operation. It requests those inputs through the same scheduler and owns no additional generation checkpoint.

This extra view reads the terrain checkpoint without requesting regions or settlement placement.

```js
const analysisSteps = WorldObjects.analyses()
analysisSteps.push({
  id: 'plain-relief', deferred: true, needs: ['terrain'],
  preview: {title: 'Plain relief', renderer: 'terrain'},
  run({inputs}) { return {riverCount: inputs.terrain.shapes.rivers.sources.length} }
})
const extended = WorldObjects.createBuilder({analysisSteps})
extended.to('plain-relief', 2, 320, 240)
```

Pass `{request: 'plain-relief'}` to `extended.capture` after building to include this analysis. A renderer with a new visual treatment can be registered in `geography.js`. Reusing an existing renderer needs no changes to the toolbar, worker or cache.

## Inspect one result

```js
const capture = build.capture({connectivity: true})
const choice = capture.events.find(e => e.key === 'choose-role')
if (choice) {
  const {step, outputs, marks} = capture.replay(choice.id)
  console.table(outputs.rules)
  console.log(step.indicators, marks)
}
```

A capture makes an isolated run for the last requested output or the specified request. This includes prerequisites omitted by an incremental build. It retains lightweight events and world dimensions. It can temporarily require space for another world.

- Each event has an `id`, local `key`, `parent`, start `order`, inclusive elapsed `ms`, `status`, scalar `indicators` and an optional `reason`. Siblings with the same key get suffixes such as `#2`. Follow the IDs in that capture. Different seeds can take different branches.
- Replay reuses available inputs of the containing pass and runs it up to the selected operation. For example, replaying a region rule can reuse terrain, and replaying object placement can reuse the finished atlas. Applying new settings invalidates earlier captures.
- Replay stops at the selected step and returns a detached copy of its declared outputs and spatial marks. A survey array uses `ceil(width / pitch)` columns. Native tile indices use `width` columns. Positions and ports are in world tiles.
- The API covers atlas generation, regional rules, object placement, settlement layouts and connectivity. See [graph grammar](graph-grammar.md) for rule decisions and graph snapshots. PNG painting and viewer actions are outside this pipeline.

## Add a nested placement step

```js
const placements = WorldObjects.stages()
placements.push({
  id: 'check-ports',
  run({objects, steps}) {
    for (const object of objects) {
      if (!object.ports) continue
      steps.run('site', () => {
        steps.indicator('type', object.kind)
        steps.output('ports', object.ports)
        if (steps.selected) {
          for (const [x, y] of object.ports) steps.mark('port', {x, y})
        }
      })
    }
  }
})
const custom = WorldObjects.createBuilder({placements})
```

Keep IDs free of `/` and `#`. Steps can use `when` and `reason` on a sequence entry, or call `steps.reject(reason)` inside an attempted operation. A rejection records the decision. The operation must return or handle its own fallback.

Use `steps.value(key, work)` for a named step returning a cloneable output. Use `steps.snapshot(key, read)` for an expensive view computed only on selection. Keep the generation deterministic and treat restored inputs as read-only. Recording or selecting a step must never consume random draws or change placement.
