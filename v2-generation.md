# v2 generation

## Rules

- Features, items, NPCs and the like are not iterations on code. They are something the framework
  supports. When some part of anything is not supported, we add the support, not the world feature.
- Absolutely no hardcoding, and no targeted code or fixes.

## Order of generation

- The first generation step makes the terrain features: ocean, shelves, regions, rivers and
  mountains. Routing a feature such as a shelf or a river from a to b is not possible once regions
  and objects are placed, and changing generated terrain while placing objects is near impossible.
- Left to later steps:
  - blockages
  - forests
  - river blockages
  - smaller edits such as carving
  - islands
  - and the like

## Terrain

Terrain comes in two kinds.

### Forced octagonal perspective terrain (overworld)

- Height is whole tiers on the tile grid.
- A level edge runs along tile edges or tile diagonals, so it faces one of 8 directions, and it
  turns at most 45° per tile. There are no 90° corners.
- A cliff is a wall strip between the crest (where the upper ground ends) and the toe (where the
  lower ground begins). Its tiles belong to neither level and are not walkable.
- The wall's depth shows the perspective: a south-facing wall is 2 tiles deep per tier, a wall
  facing any other way is 1 tile deep per tier. South-east and south-west walls are 2 deep like the
  south, north-east and north-west walls 1 deep like the north.
- Neighbouring walls join along a mitre from toe corner to crest corner, which lies on a tile edge
  or a tile diagonal.

### Simple octagonal terrain (houses, dungeons)

- Every wall or cliff is 1 tile deep, whichever way it faces.
- Edges run along tile edges or tile diagonals, as in the overworld, but turns of 90° are allowed
  too, and usually only those are used.
