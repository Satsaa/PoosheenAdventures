# Physical connectivity

Open [World Builder](world-builder.html) and select **Connectivity**. Tap the map to open it full screen with the legend below it. Tap a numbered area to inspect it. A tap pins the details until you tap again, move the map or switch views. Pinch or use the wheel to zoom.

## Reading the map

- [Areas](connectivity-areas.png) shows where a player could walk before any crossing is installed. Each number identifies a connected area. Small areas without space for a number are still selectable. Colors repeat. The summary gives the largest area's share of all walkable ground.
- [Connections](connectivity-connections.png) shows viable sites. White centers mark the ones selected in **Objects**. Faint spans lead back to the same walking area. Dashed purple lines link areas reached through a shared dungeon. Tap a crossing for its type, endpoints and dimensions. Several options can occupy the same space. They are alternatives and may conflict.
- [Topology](connectivity-topology.png) shows built routes. A pale link is a cut edge. Teal links have an alternative, which may be a second crossing of the same divide. Arrows mark one-way passages. Yellow ticks mark narrow passages within walkable ground.
- [Progression](progression.png) marks the player start with S. Numbered markers identify dungeons. Tap a marker for its purpose, route, prerequisites and entrance type. Tap a walking area for its minimum crossing count from the start after prerequisites are met. Orange areas unlock passages. Try [seed 8 at scale 2](world-builder.html?seed=8&scale=2&connectivity=Progression) for a conditional passage and a sea crossing. Gray areas are unreachable. The builder is an inspector, so its interior picker permits viewing every floor.

- [City routes](city-routes.png) shows the required paths from each market to its crossings. The colored square marks the market, the pale line follows a reserved street and the white square marks the far landing or dock head. Tap a city or its crossing for destinations.

The reference images predate the current placement rules. See [settlements across terraces](terraces.png) for an example of internal stairs and an opening.

## How to interpret an area

A **chokepoint** is an area whose removal splits its group. A **hub** has at least three distinct neighbors. A **loop** area lies on a cycle. A **dead end** has one reversible link and an **isolated** area has none. Areas can be hubs, chokepoints and members of loops at once. The map uses the first matching color in legend order. The inspector lists all roles. Group numbers identify connected components in the graph of reversible built links.

Each tile has four triangles facing north, east, south and west. Dry triangles on the same tier connect across shared edges. A path can continue along the dry halves of diagonal ledges and banks. Ground that touches only at a single point stays separate. Only the occupied triangles of a building block movement. Yards, setbacks and streets remain accessible. Streets on different tiers have separate walking areas. A stairway or opening joins them through an installed connection. Area sizes count each dry triangle as a quarter of a tile. A narrow passage is a shared tile edge whose removal cuts off at least four tiles on each side. This display threshold suppresses tiny tips. All walkable areas count regardless of size.

## Using the graph in code

```js
const WorldObjects = require('./objects.js');
const Connectivity = require('./connectivity.js');
const build = WorldObjects.createBuilder();
const {map, objects, interiors, potential, actual, progression} = build(24, 320, 240);
const graph = build.connectivity();
const areaAt = (x, y) => graph.areas[Connectivity.areaAt(graph, x, y) - 1];
const alternatives = graph.potential.sites.map(i => graph.options[i]);
const links = graph.links.map(link => graph.options[link.sites[0]]);
const distance = actual.depth[progression.start.area]; // 0
```

Use fractional tile coordinates to inspect a point on a diagonal tile. The four low bits of `graph.masks` mark the walkable triangles in clockwise order from north. `Connectivity.areaAt` returns the one-based area ID at that point or zero for blocked terrain.

The city grammar uses a preliminary graph of terrain and sampled crossings. After construction, the viewer computes the final graph on demand and resolves city destinations again because buildings can change walking areas. In `graph.cities`, each entry identifies its city object, role, walking area and required routes. A route refers to an actual installed option and its destination area. A dock ends at water, represented by zero. A bridge whose destination matches the home area is a shortcut. It adds no self-link to the area graph.

Changing a crossing slider affects placement after **Build**. The candidate search still examines every supported crossing axis using the existing terrain, frontage, clearance and landing rules. Each option represents a type and location with a feasible footprint. The search includes diagonal river, water and ravine bridges and all eight dock headings. A diagonal step counts as two shared sides when comparing walking detours. The search uses the smallest footprint for alternatives and retains actual dimensions for existing placements. It does not enumerate every width or dock layout.

An option has a one-based `from` area and a `to` area, with zero for water access. Its `object` index is present for selected surface placements. A dungeon passage has an `interior` index and an `end` position on the surface. For a passage marked `oneWay`, travel runs from `from` to `to` only. A drop admits a traveler in one direction. Another built route must lead back. Area neighbors record outbound travel. Cut and loop analysis uses reversible built links. Each built inter-area route has its own `link` index. A provisional site has a separate `potentialLink`. An area's `gates` array identifies individual entrances, including a building index for house shafts.

- A `dock` marks a shore access point. A `voyage` connects two distinct landings. Its dock objects retain the physical path and peer identity.
- `potential` records the sampled offers available to the planning grammar. The deferred `graph.potential` surveys the completed map for all supported alternatives.
- `actual.edges` records the realized routes. `oneWay` restricts the direction and `requires` identifies an area that must first be visited. `actual.visits` gives the reachable areas after satisfying prerequisites. `actual.depth` counts crossings along shortest routes, with −1 for unreachable areas.
- `progression.start` is the player spawn. `branches` records first access to each further area. Each dungeon records its intended role, ordered hurdles, required route IDs, gates and any prerequisite.

Run `node --test connectivity.test.js objects.test.js progression.test.js` to check the graph, site placement and footprint rules. Rebuild the standalone page with `python3 build.py`.
