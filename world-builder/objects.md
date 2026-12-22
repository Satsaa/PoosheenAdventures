# World objects

Open [World Builder](world-builder.html), choose **Objects**, and press **Build** after changing the settings. Pinch or scroll to zoom in the preview. Drag to pan. With the map focused, press **0** to fit the entire map. Tap the map to open it full screen, where the layer buttons and legend remain visible. Tap a site to identify a crossing, entrance, district or building.

## Exploring settlements

[Open an example world](world-builder.html?seed=10&scale=2&regionSize=2&cities=2&villages=1.5&layer=objects) or [compare four generated settlements](settlement-styles.png). In **Objects**, pick a settlement from the list to center it. Inspect a building to see its use, condition and floor count.

In **Settings → Settlements**, **Settlement size** controls how much space a proposal seeks. **Building density** affects how much street frontage is developed. Neither requires a particular number of buildings.

**Abandoned settlements** starts at 7%. Busy ports and junctions are less likely to be deserted. **Vacant buildings** starts at 5% in occupied towns. Nearby empty buildings make another vacancy in the same district more likely. An abandoned town has weathered paving and vacant buildings throughout. Both settings accept 0% and 100%. Changes take effect on **Build**.

For [this terrace example](terraces.png), use seed 10, scale 2, Region size 2×, Cities 2× and Villages 1.5× with the other settings at their defaults. Pinemere extends across a wall with stairs. Nearby Foxbarrow uses a cliff opening.

## How placement works

The generator fits the terrain, regions, localities and water before sampling object proposals. **Region grammar** optionally uses shared borders to form natural territories. Cities, villages, landmarks and crossings always use graph rules. World object sliders multiply the opportunity rate at suitable sites. A value of zero disables a category. Rejected proposals do not create a quota to fill elsewhere. Every footprint uses the native tile grid at all scales. The site checks sample all four triangles of a tile.

### Graph planning for cities

1. The settlement pass samples sites according to the Cities setting. It tests connected building land, slope, biome and waterfront access. A proposal reserves no land.
2. The city grammar computes walking areas and samples crossing options using the current bridge, stair, opening and dock settings. Different crossings to the same neighbor compete for a single route. A gateway favors a link with no alternate route, a junction favors distinct branches at a chokepoint, and a port requires a viable dock. A local city has no required crossings. Potential hubs get first choice of space. The grammar fits each site before weighing bridges at the next one.
3. For each accepted plan the generator connects the market to the required landings before splitting districts or filling lots. It reserves the streets, crossing footprints and approaches together. A plan that cannot fit can still produce a local city. Only a successful route rewrite can install an opening, stairway, bridge or dock.
4. When a building would close the way around a bank or cliff, the planner tries dropping its rear wing, then skips the building if the passage is still blocked.
5. Settlement growth can claim a second block through stairs or an opening. A new block needs a connected street at both landings. The rule prefers to reuse a suitable existing crossing.
6. Districts can take in narrow strips of dry ground between the city and a wall or water. Shortening the boundary favors these additions. Wider stretches of open land are more likely to stay with their original region.
   The city edge pass fits the yards on each tier separately.

The crossing sliders influence city layouts. Setting all four to zero leaves only local cities. Villages can use the same wall expansion rules within their natural region. The later crossing grammar can still install independent routes where they fit. See [graph grammar](graph-grammar.md) for rule execution and replay.

Cities start with adjoining rectangles and independently angled corners. Districts split along streets, keeping the market square together and each district connected. A city has its own region with district subregions. The natural biome remains available beneath it.

### Local style

The region's terrain preferences and the Hilliness setting influence the regional tendency to expand across walls. Each settlement samples its own willingness to climb and connect, usually close to that regional tendency. Inspect the `terrace-growth` step for those values. A willing settlement still needs enough space on both sides and an intact wall bay.

The `character` step generates the settlement’s materials and street preferences. Climate influences roof pitch, masonry and wall color. Local density affects spacing and the odds of building upward. Shore access and the settlement’s role influence quays and diagonal streets. Settlements in the same region share tendencies. Individual trades and buildings can depart from the local style.

[Settlement names](towns.json) contains building and district labels. Each town generates its own lot dimension preferences for each use. The fitter takes available space along the road into account. A building may keep its full rectangle, have bays cut out of any edge, or take an adjoining wing. Each cut can repeat across one or both axes. The generator rejects disconnected rooms and diagonal corner pinches. It then fits roof sections to the occupied tiles. Diagonal streets use the same triangle masks as the rest of the map.

Each building records its occupied `footprint` as `[x, y, mask]` entries. The mask uses one bit per triangle in north, east, south, west order. The lot bounds describe available space. Use the footprint for the actual walls. The lot’s `anchor` orients the footprint. After paving, the `entrances` step checks the south side of every full building tile. A door needs a clear landing directly to the south on a street or one step from it. Buildings without a suitable bay have no `door`, `front`, interior or travel connection.

Temples use stacked south-facing walls or freestanding halls with optional wings, towers and sanctums. Cave and dungeon mouths fit straight south-facing rock. Dungeons can also use an open shaft with a dry rim on level ground. The progression graph records any prerequisite for a shared passage. Each records an interior seed and a surface landing.

Bridges reserve equal-height landings across water, rivers or ravines. Straight and diagonal spans compete for sites. Diagonal decks use one lane of squares joined by paired half tiles, with a half tile on each dry landing. Docks can face any of eight directions and can have branches. Short spans and long walking detours improve the odds. A bridge can also shorten a long walk within one area. Nearby bridges reduce the odds, especially when they serve the same two banks. Multiple approaches to a shared hub compete with a lighter penalty. Stairs connect north or south faces. South-facing openings usually span two tiles and take their colors from the upper and lower landings. Docks grow out from shore and reserve a berth. Lake docks are rare even at street ends. Crossings expose local ports. The progression grammar selects a start and can require a visit to another branch before travel through a passage. Remote ground can remain disconnected.

## Interiors

Choose the arch icon to see the surface entrances. Pick a map in the list or tap an accessible building or entrance in the fullscreen **Final** or **Interiors** view. Use a numbered exit on the map in fullscreen or its matching toolbar button in either view. The surface view centers on the destination. Use the same pinch, scroll and drag controls indoors.

[Interior examples](interiors.png) use seed 46, scale 2 and cave scale 8×. In Dungeon 1 a one-way surface drop leads to a light pedestal that returns to House 2. The surface route back to the original area remains open.

Cave mouths and ground holes each occupy one tile. South-facing rock supports a wall entrance. A ground hole has a clear rim. A light pedestal returns to its own shaft, including one inside a house. An arrival-only drop has no exit button. Stairs inside houses connect storeys.

The **Dungeons** slider scales regional demand for all dungeon entrances. Ordinary houses with south doors can offer a shaft. Outdoor shafts, rare openings in rock and house shafts compete in the same selection. Cave and temple locations have independent draws. The **Interiors** step builds only the destinations selected by the [progression grammar](graph-grammar.md#exploration-and-dungeon-purposes).

The room grammar expands into unoccupied positions, sometimes joins an adjacent branch, and becomes more likely to stop as it grows. The wall pass traces the union of rooms and corridors. Cave turns use diagonal cuts and share a centerline with one tile of wall on each side. Each house floor follows its building footprint. Repeated decisions to add a floor become less likely as the building rises. There is no fixed floor limit. Matching stairs use the same coordinates on adjacent floors. Interiors contain architecture and connections only.

Caves can contain raised shelves and depressions with stairs. Larger shelves can have multiple tiers. The relief leaves floor space around the perimeter and at least one tier of rock below surface level zero. **World objects → Cave scale** sets the overworld distance of one cave tile. With 8× selected, a step east projects eight tiles east of the entrance. The inspector displays projected coordinates and the underground tier. This projection can extend beyond the surface map.

The builder returns an `interiors` array. Each map has `walls`, `rooms`, `edges` and `exits`. In `interiors.js`, `terrain(m)` returns walkable triangle masks and floor levels, `floor(m)` returns masks alone and `worldAt(m,x,y)` projects a cave coordinate. An exit has interior coordinates `x,y`, the exterior `door` and `front`, and the owning object and optional building index. A `target` identifies another interior, including another floor of the same building. Use `Interiors.departure(exit)` to check whether the exit can be used and where to interact. It returns the exit itself or `undefined` for an arrival without a return. A usable exit with no target leads outdoors.

## Data and checks

In Node, load the generator from this directory.

```js
const WorldObjects = require('./objects.js');
const build = WorldObjects.createBuilder();
const {map, objects} = build(2, 320, 240, {cities: 1});
const sites = WorldObjects.index(map, objects);
const cell = sites.survey(199.5, 113.5);
console.log(sites.regions[cell.region], sites.subs[cell.sub]);
```

The atlas retains its original terrain and biome ownership in `map.survey`. The object index resolves settlement ownership and adds the occupied surface, building index or crossing information to each sample. A bridge deck and the terrain under it remain separate. A city stores its role and required routes. Each route records a path from the market to a landing, the port index on the crossing and the crossing object ID. The crossing points back through `requiredBy`. The builder also exposes the start, progression requirements and actual routes. See [the travel graph](connectivity.md#using-the-graph-in-code).

Run `node --test *.test.js` for the placement and geography checks. Rebuild the standalone HTML with `python3 build.py`.

## Larger buildings

Before ordinary frontage is filled, castles, palaces and abbeys compete for intact lots with south-facing street access. Their relative demand, affinity for wards and relief, division weights and tower preferences are in [towns.json](towns.json). An estate must pass the same walk-around check as every other parcel. Repeated divisions produce connected wings. Their joins guide interior walls on each floor while leaving room for doors and stairs. Each estate inherits local materials and can fall into disuse.

## Water dungeons

A dungeon's exploration purpose is independent of flooding. Submerged mouths compete for one water tile immediately north of a dry approach. Other entrances can lead to flooded chambers when the surrounding area includes water. A shared destination has one environment across all entrances. Disabling Water dungeons or disabling its only equipment provider removes the submerged opportunities and leaves dry dungeon generation available. The [equipment rules](items.md#temperature-and-diving) describe entry and air supply.
