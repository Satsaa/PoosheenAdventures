# Item progression

Select the key icon to open the [item map](items.png). **All discoveries** shows the start, numbered pickups and square obstacle markers. Select a round to see the ground reachable with everything collected in earlier rounds. Discoveries in the same round can be collected in any order. The last view shows access with all tools.

In fullscreen, inspect a tool to see which other tools and how many locations rely on it. Markers sharing a tile list their contents together. Choose Enter to inspect a floor. Selecting an action marker shows the flight or grapple paths. Select Surface to return to the map. This is a planning view. The interior picker allows inspection independently of the simulated inventory.

## Editing the rules

[items.json](items.json) supplies the browser and Node builds. Run `python3 build.py` from this directory after editing the catalog. For an individual build, pass a replacement object as `sizes.itemCatalog`.

- Each item has a name, reusable ability strings in `grants`, and optional color, relative weight and placement weights by location kind in `homes`.
- `sites` supplies shared placement weights. Supported locations include surface, house, cave, temple and dungeon. Each walkable sector on each floor has a separate node.
- Each interaction matches all fields in `match`. Each field accepts a list of alternatives. Surface routes expose kind, form, length and width. Interior entrances expose kind, form and dungeon role where applicable. Corridor, door and stair links expose their own sites.
- `needs` lists alternate solutions. For example, `[["cut","lift"],["burn","lift"]]` requires lifting plus either cutting or burning. An item can supply several abilities. An alternative without an enabled provider is excluded.
- `itemDensity` weights obstacles against free passage. `itemComplexity` biases combinations and placement in recently opened locations. `items-<id>` and `interactions-<id>` multiply individual weights. At zero that option is disabled. Browser sliders follow the catalog automatically.

## Generation and replay

1. **Routes** reconstructs actual walking areas, portals and floor connections. It samples full ground tiles and excludes reserved approaches, entrances, stair footprints and the player start.
2. **Returns** reserves an equipment-free path back from each one-way drop. If only a conditional path exists, the shortcut becomes available once the other end has been reached independently.
3. **Interactions** weighs obstacles on actual routes. Each entrance can have its own obstacle. Visit prerequisites on a shared dungeon apply to all its entrances. Parallel surface crossings retain distinct identities.
4. **Discoveries** chooses an ability provider and a reachable pickup location together. If no provider fits, one proposed obstacle is released and the search resumes.
5. **Prune** removes rewards that do not change access. **Shortcuts** can keep optional equipment if it enables a useful alternative. **Verify** solves the result from an empty inventory, checking that every pickup, route and originally reachable location can still be reached. A second solve without each reward measures its effect.

The builder returns `itemPlan` with the traversal graph, gates, pickups and discovery waves. `ItemRoutes.solve(graph, gates, pickups)` replays acquisition. Permanent capabilities and prior visits only accumulate. The [Rust inventory solver](../rust/crates/builder/src/inventory.rs) runs in the browser through WebAssembly. A JavaScript implementation provides the same result when WebAssembly is unavailable.

## Spatial rules

[actions.json](actions.json) defines anchors and actions separately. Pass a replacement through `sizes.actionCatalog`. Anchors have tags, environmental preferences, spacing and relative weights. For example, the launch flower carries both `launcher` and `grapple` tags. The ordinary and turbo weights are `anchors-flower` and `anchors-turbo`.

A flower launches from its centre at any bearing. The standard flower travels exactly five tiles on level ground and 2.5 tiles to climb one level. A turbo flower travels ten tiles or climbs up to two levels over five tiles. The inspector shows the legal arcs in cyan and gold. Select a flower and move the pointer or tap to try a bearing. A red ray indicates a blocked launch.

`WorldActions.fire(input, actionId, [x, y], radians)` returns the fractional impact and the traversed tiles. The ring is divided at grid corners and endpoint tile changes, with a consistent tie break at exact boundaries. Every bearing inside an interval shares a trace. The solver tests every interval and keeps a witness per directed component pair. The inspector receives the full legal arcs, including moves inside one walking area. All landings must be dry full squares. An anchor is rejected if its landings bypass protected hurdles or strand the player. Disc and ray rules remain available to other modules.

## Temperature and diving

The Items pass uses the mean climate temperature of each region. If a parent has no requirement, each of its subregions may qualify independently. The `exposure` entries in [items.json](items.json) define the extreme, temperature band, region and subregion weights, required ability and display colour. The starting tile remains safe. Inspect the tinted land in Items to see the scope and required equipment.

A physical walking area can include a dangerous strip. The solver splits it into connected pieces, tracks the original IDs in `graph.exposure.parent` and evaluates both sides of crossings, flower landings and indoor portals. If a mandatory return would otherwise force a new requirement mid-route, the conflicting climate proposal is withdrawn for that entire scope.

Flooded dungeons take their ability and oxygen capacity from `diving`. Every entrance needs the mask. Movement costs one unit per native floor step, and an air pocket refills the supply to capacity. The generator fits pockets independently inside each sector with doors closed, verifies connector costs and simulates a swim from each entry with doors open. Select an air pocket in Interiors to see how far one breath lasts.

## Stateful actions

A module can declare `state.bounds` and `state.initial` for local integer resources and switches. Actions can require exact values with `when`, spend resources with `costs` and apply ordered `move`, `toggle`, `add` and `set` effects. A positive `localWeight` allows an anchor to appear before a matching target has been fitted.

`WorldActions.solveLocal` explores locations together with their state values. It reports unsafe states and fails explicitly if the search budget is exhausted. The builder checks combinations of ability clauses per connected encounter. A sequence contributes a reusable travel edge only if it can arrive with local state reset and every reachable state can return safely. Its `sequence` records the actions. A one-use resource with no refill cannot establish permanent access. See [the executable examples](actions.test.js) for a switch, a limited charge and a repeatable crossing.
