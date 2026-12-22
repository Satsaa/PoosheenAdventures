# Poosheen: design

A generated top-down adventure world in the spirit of the hand-made 2D Zelda games. This folder is new
from the ground up. The older folders of the repository are history: no code, art or data comes from
them. What was *learned* from them is written here, so there is no need to open them, except where a
section names one as the reference for a rule.

First epoch: the world can be generated and **looked at**, alive and animated. Nobody plays it yet, but
everything needed to play it must be in it and proven.

## Rules

1. **Content is data.** A thing, move, puzzle part, material, biome, creature plan or event is one file
   in `content/`. If a file cannot say something, extend what files can say; never special-case one
   entry. No code outside tests mentions an entry by name. When you are about to write
   `if name == "..."`, the format is missing something.
2. **Likelihoods, not counts.** Settings are densities and tendencies. Twice the tiles gives twice the
   things on average (`Rng::poisson`). No "number of regions", no quotas, no hard limits. A weight says
   how likely, and exceptions happen. But likely does not mean stupid: a choice looks at its
   surroundings and at the graph before it is drawn.
3. **No retries.** A step makes something valid by construction, or picks among valid options. It never
   throws the world away and draws again. When nothing fits, leaving it out is a valid option.
   Repairing locally is fine.
4. **Nothing without a reason.** A dead end, empty cave, lone chest in a rock or bridge one would walk
   past is a defect. Every place exists for a route, a reward, a shortcut, a secret or a story, and says which.
   Secrets never hold anything needed.
5. **One pixel size.** Everything is drawn at the world's density (`px` per tile: 16 or 32, 32 by
   default) into one image, which is then enlarged by a whole number. No sprite, light, shadow, particle
   or outline has any other pixel size. Nothing is scaled, rotated or smoothed after baking.
6. **No curves on the map.** Tiles are squares cut by diagonals ([`Tri`]). Rivers, coasts, walls, borders,
   roads: along tile sides or tile diagonals. Widths are whole tiles.
7. **Everything moves.** Every model has an idle that visibly changes pixels. Trees sway, water flows,
   chests glint, torches flicker.
8. **No faking.** Verify by what the output is, in tests over many seeds *and* by looking at pictures.
   A passing test of a wrong idea is worth nothing. If something is not good enough, say so.
9. **Same seed, same world**, on every machine and any number of threads: `Rng::fork/at/nth`, `libm`
   for sines and roots, no hash-map order.
10. **Fast.** 60 frames a second on an integrated GPU at 1080p, with much to spare. Large worlds
    generate in seconds, off the main thread. Nothing is baked or drawn that is not needed.

Code: idiomatic Rust 2024, small modules by responsibility, clippy clean, comments that say why. Tests
check rules and invariants, never frozen output.

## Parts

| Crate | Does | Must not know |
|---|---|---|
| `core` | Geometry, randomness, the map format | anything else |
| `content` | Reads and checks the data files | how they are used |
| `art` | Models to pixels: color, normal, height, shine, for each frame and view | maps |
| `tiles` | Ground, walls, water, voids, bridges to pieces that join without seams | generation |
| `view` | Draws a world: light, shadows, time of day, camera, windows, browser, pictures without a screen | how worlds are made |
| `graph` | Rewriting grammar, what-is-reachable solver, moves, puzzles | tiles' looks |
| `land` | Climate, height, walls, water, rivers, regions | objects |
| `town` | Settlements, streets, houses and who lives there, roads between places | quests, drawing |
| `inside` | Caves, dungeons, temples, houses | the surface |
| `life` | Builds creatures, from critters to bosses, with their clips | maps |
| `world` | Puts it together: settlements, crossings, people, quests, events | drawing |

`core::Area` is what generators write and everything else reads. `content::Model` is what both hand-made files
and the creature builder make.

## Pixels

`art::Texel` is the one pixel format. A pixel names a ramp and a tone on it, not a color. The renderer adds light,
steps along the ramp in bands, then tints by the light's color. `height` lets it place shadows and sort. `Bitmap`s
are packed into atlases by the renderer.

## Look

Baked pixel art from solid models, in the direction of Dead Cells with the readability of Four Swords:
strong silhouettes, few and saturated colors per ramp, deep purple shadows, bright edges. Lines are
earned by what is there (outline, overlap, seam, fold) and stay unbroken; small faces stay readable at
16 px. Light is live: each pixel has a normal, height and shine; light is banded, never a smooth
gradient. Point lights and cast shadows can each be switched off. Daylight is bright. Night is blue and
lamp-lit. Caves are dark. A blood moon is red.

The camera looks from the south, high up: a tile of ground is square, a tile of height is a tile up the
screen. A cliff is two tiles deep toward the viewer and one elsewhere on the surface.

## Terrain

- Order: rough height, then climate laid over that land, then relief, water and rivers, then regions and
  their parts, then everything on top. No step reads a later one.
- Height is in whole tiers. A wall lies between toe (lower ground ends) and crest (upper ground begins),
  belongs to neither and is not walkable. South, SE and SW walls are 2 tiles deep per tier, others 1.
  Edges turn at most 45° at a tile corner. Neighbouring walls join along a mitre from toe corner to
  crest corner, on tile sides or diagonals. A wall never just stops, except at the map's edge. Tiers
  nest; walls of two tiers may touch (double, triple cliffs) but never overlap. A summit or basin has at least
  one whole flat tile. Doors and stairs sit *on* wall tiles. Grass and a tundra wall can share a tile.
- `Built` areas: walls one deep whichever way they face, square corners allowed and usual. `Cave` areas:
  walls two deep all around, turning walls join from the middle.
- Rivers are directed lines, from springs or lakes, level or downhill only, joining and sometimes
  forking, to a lake or the sea. Width is whole tiles and grows with the square root of the water
  carried. They keep their width through a fall. A fall starts at the upper ground's tiles, has one
  direction, and is as wide as the river. No detached pieces, no saw teeth, no needless corners.
- The land is fitted into the map (coast never cut by the frame, about 5% margin) without becoming a
  box. Bigger worlds are more varied, not rounder.
- Regions prefer to follow walls, banks and other natural lines, but may cross them. No enclaves, no
  slivers. Neighbours of the same biome are one region with several parts. Part names are unique within a region.
  North tends colder, near water damper; likelihoods all.
- Water depth follows from the shores: steep land, quick depth.
- Region shapes the land strongly: mountains are mountainous.

## Places

- Entrances face south, one tile, and only where the wall is straight for more than the entrance. A
  hole in the ground is one-way, or has a pedestal with a beam of light that lifts you back; never stairs.
- Dungeons are reached after a hurdle and lead somewhere or hold something. They may have several
  entrances and join places. Rooms sit close together, chambers share one base height. Dark rooms
  cluster, and only their inside is dark. Room names are not shown.
- Towns grow from streets and lots, not from templates: rectangles, L and symmetric plans, diagonals now and
  then, own materials and habits per town, tendencies shared by region. Not limited by cliffs.
- Beyond the edge of a room or island, walls continue down into the dark; floating ground shows its
  underside to the south only. The walkable tile is never cut into.
- Progress comes from one start. Planning goes both ways: from what is reachable forward, from what is
  wanted back. Every hurdle is solvable with what can be had before it.

## Ideas for content

The owner's list of thoughts (GitHub issues). Ideas, not orders:
- **Poosheen**, the hero: a round gray upright tabby with a mint scarf and a brass brooch. Soft, physical body
  whose face is placed on top and stays within the outline. Wears equipment. Becomes *small* (fits
  through holes), *plain* or *fat* (presses heavy buttons, endures cold) by food. Can dig. Can float, but not in
  rocky or rushing water.
- **Baddie**: a big, fat, massive poosheen who eats all the food. **Pinjata Poosheen**: drops coins and even
  items; a rare one shimmers in moving rainbow colors.
- **Toud**: a toad with wise words, lying on its back like a distinguished gent. **Bober**: a beaver who says Polish
  expletives. **Tutel**: a turtle. **Monke**. **Knoblin**.
- Travel between shallow glimmering ponds. Shops. Bombs. Hidden passages with collectibles, hearts, side quest
  things. Layers: caves below, floors above, sky. A rare beachy region.
- **Tile puzzle**: tiled ground that grumbles under weight, with one safe path. Pots and other liftables test
  it; a small Poosheen does not set it off.
- Flowers that launch you a fixed distance in any direction over chasms, one tier up at half range; turbo ones
  twice as far and two tiers. A hook that pulls in straight lines.
- Day and night. Random events, the blood moon among them, bringing side quests.
- Heat and cold that need clothing, water dungeons with air pockets, castles, abandoned towns, docks and voyages.
