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
   [ADDING.md](ADDING.md) says for each kind how to add one, and how to see it.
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
7. **What has a reason moves.** Plants sway, cloth and what hangs swings, water flows, flames flicker, machines
   turn, magic breathes, what lives never stands quite still. Pots, crates, rocks, furniture, signs and fences
   stand still: their models simply have no idle, and are one drawing.
8. **No faking.** Verify by what the output is, in tests over many seeds *and* by looking at pictures.
   A passing test of a wrong idea is worth nothing. If something is not good enough, say so.
9. **Same seed, same world**, on every machine and any number of threads: `Rng::fork/at/nth`, `libm`
   for sines and roots, no hash-map order.
10. **Fast.** 60 frames a second on an integrated GPU at 1080p, with much to spare. Large worlds
    generate in seconds, off the main thread. Nothing is baked or drawn that is not needed, and nothing twice:
    worlds and pictures are kept on the disk under the fingerprint of the program and its content. A picture is
    made from its `Recipe` alone, by any worker, nearest to the view first. What a picture comes to depend on
    beside code and content goes into its recipe, or a stale one is shown.

Code: idiomatic Rust 2024, small modules by responsibility, clippy clean, comments that say why. Tests
check rules and invariants, never frozen output.

## Parts

| Crate | Does | Must not know |
|---|---|---|
| `core` | Geometry, randomness, the map format | anything else |
| `content` | Reads and checks the data files | how they are used |
| `store` | Keeps what took long to make on the disk, by name, in packs | what it keeps |
| `art` | Models to pixels: color, normal, height, shine, for each frame and view | maps |
| `tiles` | Ground, walls, water, voids, bridges to pieces that join without seams | generation |
| `view` | Draws a world: light, shadows, time of day, camera, windows, browser, pictures without a screen | how worlds are made |
| `graph` | Rewriting grammar, what-is-reachable solver, moves, puzzles | tiles' looks |
| `land` | Climate, height, walls, water, rivers, regions | objects |
| `town` | Settlements, streets, houses and who lives there, roads between places | quests, drawing |
| `inside` | Caves, dungeons, temples, houses | the surface |
| `life` | Builds creatures, from critters to bosses, with their clips | maps |
| `tale` | Days, events, people and quests of a finished world | how the world was made |
| `world` | Puts it together: settlements, crossings, creatures, and what `town` and `tale` give | drawing |

`core::Area` is what generators write and everything else reads. `content::Model` is what hand-made files, the
creature builder and the item crafts make.

## Pixels

`art::Texel` is the one pixel format. A pixel names a ramp and a tone on it, not a color. The renderer adds light,
steps along the ramp in bands, then tints by the light's color. `height` lets it place shadows and sort. `Bitmap`s
are packed into atlases by the renderer.

## Look

Baked pixel art from solid models, in the direction of Dead Cells with the readability of Four Swords:
strong silhouettes, few and saturated colors per ramp, deep purple shadows, bright edges. Lines are
earned by what is there (outline, overlap, seam, fold) and stay unbroken; small faces stay readable at
16 px. Light is live: each pixel has a normal, height and shine; light is banded, never a smooth
gradient. Point lights and cast shadows can each be switched off.

A line says that something can be met, used or picked up. What is merely part of the ground (litter, stones one walks over,
tracks, runes, drifts) has none around it, only those within: `Thing::is_ground` tells from what a thing is, and
`ground: Some(true)` or `Some(false)` in its file overrules that. Prints, cracks and runes have a `pressed` skin: they are
made as if they lay on the ground and baked as the hollow they would leave. What is flat on the ground has no shadow.
No model brings a patch of ground of its own.

Shadows of things and creatures come from their models and not from their pictures: each drawing carries the simple
shapes it was baked from (`art::Part`), and the card lays the shadow of each shape in the light of the sun, the moon or
a lamp onto the pixels of the world (`view/src/throw.rs`, `mask.wgsl`). So they stand at the foot, move with the drawing
that shows, fall over whatever is there, and a new model needs nothing for it. Each is laid with its soft edge, reckoned
from how closely the ray to the light passes the shape and how far off that is, so nothing has to blur it afterwards.
What land and houses throw is found by looking along the picture (`blocked` in `land.wgsl`) and has no shape to reckon
with, so that alone is blurred (`fallen_shade` in `light.wgsl`), and for lamps in rows of directions (`shade.rs`).
What was laid is kept from one picture to the next, and only squares in which something changed are laid again (`held.rs`).
On a device held in one hand lamps throw the shadows of still things only (`lamp-shadows` on `still`): as in the first
drawing of each thing, in layers of their own, so that nothing is laid again but where somebody walks through one.

The light is drawn in three steps: `soft.wgsl` finds the shade of the sun for each pixel, `sorts.wgsl` sorts pixels by what
is there, and `light.wgsl` runs as several programs, each with only what its pixels need: lamps, liquids, spells or snow.
Sorting is by what truly shows on a pixel, not by the weather or by how far a lamp reaches: ground between two patches of
snow is plain ground, and so is what gets less of a lamp than its first step of light.

What costs time can be turned down: `view/src/settings.rs` has one entry for each graphics setting, and the page, the
window, `view --set` and `view bench --each` are made from that list.
"Measure" in the page's graphics tab, or T in the window, tries them in the open view and writes down what each costs
on that device (`view/src/gauge.rs`).
What the choices of a setting mean is in `view/src/knobs.rs`: one entry for each number or choice behind a look, with its
name, a hint, its range, the setting it belongs to and its value at each of that setting's choices. So "low" or "hard"
are only names for sets of values, and "custom" is a set of one's own; the shaders know nothing but the values. To add
a knob, add an entry and use it: `l.k.fine_width` in `light.wgsl` and what goes with it, `s.k.` in `bloom.wgsl` and
`show.wgsl`, `knobs[Knob::FineWidth]` in Rust. The struct of the shaders, the page's sliders, the window's panel, what is
remembered, `view --set fine-width=8`, `view knobs`, export and import follow by themselves, and tests see to it that
somebody uses it and that it changes a picture. Its first values should leave all present levels as they are, to the
pixel. `view/src/export.rs` writes and reads settings as text, a category (graphics, world, view) at a time;
`--settings FILE` takes such a text, for a window as for `shot` and `bench`.
To check places by eye there are `--set grid=on` (tile sides) and `--set outlines=on` (`tiles/src/outline.rs`: yellow is
the top of a wall, blue its foot, pink where it turns, green what a house covers), taken from what draws the walls.
`--set debug=normals` and the like show one thing the picture is made of in its place, with what its colors mean:
heights, light alone, the mask of shadows, the atlas and more. To add one, append an entry to `VIEWS` in
`view/src/views.rs`, and a `case` with its number to `views.wgsl` (what the light has at hand: put it in `Told` if it is
not there yet) or to `look.wgsl` (textures that the light cannot see). Their programs are only made when asked for.

No two trees are twins. A model file with `kinds: 8` is a family of eight: every measure in it may be a formula
(`"tall * roll(0.4, 1, 2)"`), `dials` are measures spread evenly over the family, `lets` are names for formulas,
`times` and `when` repeat or leave out bones, parts and marks, `flip` mirrors. `roll(a, b, k)` is chance per
member and per repeat, `lot(j, k)` chance shared by the member. A thing picks its member by its seed. Keep to
what changes the outline: count, height, lean, what is broken off. `local` skins take the `dyes` of the biome.
`cargo run -p pa_art --example art-sheet -- out --family --only pine,rock` shows whole families.

Ice, crystal and split stone are made of `Crystal`, a prism with flat faces, a point and hard bright edges; one more
kind of crystal is one small model file. What tells them apart is habit, not color: sides, where it is widest (`at`),
how unlike its faces are (`uneven`), what is broken off (`cut`), and how large and small ones lean from a common foot.

The world is half dark and a little twisted: eerie, melancholic, beautiful, never gory. Poosheens, their
people and their homes are the exception: round, warm and lit. Everything else has a dark or crooked note,
and dark creatures carry one glowing color. So:

- The land recedes. It lies in cool dusk (`deep` in a mood), and slowly moving patches of sun, or lamps,
  bring it out. Even noon is half dark; night is blue, caves darker, a blood moon red with cold shadows. No
  night and no weather is so dark that shapes are lost (`mood::readable`).
- A mood (`content/moods`) is a whole kind of weather or night in one file: its light by the hour, `shade` (the
  color of shadows), `kindles` (what shines, shines more), `veils` (bands of light over the land), `flashes`
  (lightning) and the particles it `brings`. A particle can light its surroundings, leave `trails`, throw up
  others where it `lands`, and be seen as a thing it `carries`.
- Whatever stands on it is modelled harder and has a thin line of light on the edge away from the sun:
  cyan, on metal gold.
- What shines by itself spills over into the air (bloom), and the air is full of small things. Both are
  made of the world's own pixels.
- Ground, plants and stone are muted; saturated color belongs to creatures, lamps and Poosheens.
- What the hero has to fear carries the word `foe`, and is built, clad and moved by it: dark hides, and one
  skin that shines, `glare`. `bane` is what has gone wrong with it (chains, blades, too many arms), and
  `regalia`, only on great ones, is what they have taken. Features that are cute are `never: ["foe"]`.

The camera looks from the south, high up: a tile of ground is square, a tile of height is a tile up the
screen. A cliff is two tiles deep toward the viewer and one elsewhere on the surface.
One that looks straight north is drawn at three quarters of its tile on the land (`tiles::north`), about as thick as those
that slant beside it, which stay as they are: its top stays where the map has it, its foot comes nearer, and the lower
ground goes on over the rest, with its edge, its falls and its stairs. Where several stand on one another each moves by
what those above it have lost. The map, and where one walks, know nothing of it. Rooms keep walls of a whole tile.

Rock is one mass, whatever pieces and tiers it is made of: its stones lie in space, a tier up is a tile south, and only
where a stack begins and ends is there a foot and a lip. The sun leaves rock by degrees (`blocked` in `land.wgsl`): how far
it is behind an edge counts, not only whether, and least where the rock hardly looks toward it. All else throws and takes
crisp shadows.

Water shows what stands at it and over it, not what the picture happens to hold (`view::mirror`). Each thing, wall,
house and bridge there is laid into the water once more, as far below it as it is above. What reaches far back from its
foot, and every bridge, is baked a second time as the water sees it, from below (`Baker::mirrored`), and so are cliffs
that run aslant and every house (`Plan::mirrored`, of wall pieces baked from below); what is strewn about is turned over
one by one. All else is its own picture upside down. No pixel is ever moved by its own height, for that shears. Which
of them it is follows from the picture's own heights, and `underside` in a model says otherwise. Foam lies where those
heights cross the water. Only sway, waves and rings of rain are left to `water.wgsl`.

A liquid is `Flat`, and all there is to see on it (strokes of light, patches, boulders, leaves, bubbles) is strewn piece by
piece by the place in the world, so none of it comes back after a few tiles. What floats gathers along banks, in corners and
about what stands there. Drifts of mud (`murk`) are in the depth (`view::shore`), not in the picture.

No dry ground repeats either (`grounds_never_repeat` looks at each). Cracks and ripples are strewn in it like that. For the
rest, slabs and stones and patches, the map throws a die at each corner of its tiles (`tiles::paint::Dice`): what lies
nearest to a corner is chosen by it, so tiles agree at their sides, and there are few enough of them to bake.

The map is drawn from the area's data in a light of its own (mood `map`): roads, rivers and coasts are never
lost between two pixels, woods and peaks are small signs. Towns are named first, then countries in large
letters, then what is near.

### Snow

- How deep it is follows from the weather of the hours before, asked for a time and never stepped to. A biome's `snow`
  says how much always lies there (`lies`) and how many hours a cover `keeps`; a mood `whitens`.
- Where it lies is worked out on the map (`view/snow.rs`): more in the lee, less under crowns, none by fires. A
  material's `snow` says how well it stays on it, a model's the same (creatures shake most of it off).
- `snow.wgsl` lays it down pixel by pixel, always from the pixel of the world, so it never crawls. It is not used as
  long as there is no snow.

## Items

An item without a model gets some while content is read (`content::craft`), named `~<item>-00` and so on:

- Its words are those of its name, tags and abilities, and what `traits` make of them: "ember" is fire, "worn" is old.
  They choose all the rest. The last word of the name counts first for what it is: a cherry pie is a pie.
- A `craft` says how such a thing is built and how it lies, `pieces` go in its sockets (blade, guard, pommel, stopper),
  `stuffs` cover it (a metal, a wood, a glass). All that is `metal` on one item is the same metal.
- `fine` and `age`, 0 to 1, are dials of every item: trim, shine, rust. The looks of one item are dealt, so they differ.
- So `(name: "Rusty dagger", item: ())` is enough. `item: (make: (...))` says more: words, craft, stuffs, pieces, looks.

What matters to the story keeps a model drawn by hand. Items as wares lie still; light catches on them now and then. A
thing that `shows` items (shop stand, rack, table) has bones they lie on. See all with
`cargo run -p pa_art --example item-sheet`, or some with `--only weapon`.

Nothing worth taking lies on bare ground. A thing that `holds` items has them in it (chest, pot, urn, sack) or, `shown`,
on it (pedestal, offering stone, stump). Its file says which tags and what `worth` it is for, `at` which places it is
likely and where alone it is found (`only`), what is `usual` in one that merely stands about, and whether it `locks`.
Whoever puts an item into the world asks `Content::holder`, so a new holder or item is one file. Great items get stands in
the middle of a place. A holder's model may have a bone `inside`, where the first of its items peeps out, and a state `set`
for how it is opened. Items on a stand, and those that came out of something, float by whole pixels: `view/scene/held.rs`.

### Weapons and magic

Nothing swings or shoots yet. What a weapon does, how far, how fast, how hard and at what cost is all on its `Item`, so
that play only has to read it. A file says little of it: an [`arms`](content/arms) entry is a sort of weapon, found by
the item's name as crafts are, and fills in what the file leaves open. `traits` add what their element does.

- A weapon: `things/rusty-dagger.ron` with `(name: "Rusty dagger", tags: ["weapon"], item: ())`. The tag puts it on racks
  and stands. `uses: Breaks(30)` makes it break.
- A wand: `(name: "Ice wand", tags: ["treasure"], item: ())`. Wands, rods and staffs cost magic, one each time unless
  `uses: Magic(3)` says more, and ice cools.
- An arrow: `(name: "Ice arrows", tags: ["treasure"], item: (uses: Magic(1)))`. It works `with` any bow. Plain ones are
  `Refills`; a bow `Spends` them. For a new element a piece for the slot `arrowhead` makes its look.
- A new sort: `arms/whip.ron` with the words that name one and its numbers. A new element: `does` in its trait.
- `refills` on any thing gives magic back: shrines, glow bells, star lilies, a jar.

`grants` and `does` are not the same. What an item `grants` is learned for good: plans count on it, gates ask for it. So
it may not break or be used up, and may cost no more magic than comes back by itself (`WELLS_UP`); content that says
otherwise does not load. What it only `does` works on foes, plants, lamps and parts of puzzles, but opens no gate: else
a knife that breaks could let somebody in where they cannot get out. Play has one thing to see to: a part of a puzzle
heeds it only from who has what the puzzle was made for. What goes `with` something, as arrows do, teaches nothing.
What `grants` carries no tag by which things are sold or given away.

## Terrain

- Order: rough height, then climate laid over that land, then relief, water and rivers, then regions and
  their parts, then everything on top. No step reads a later one.
- Height is in whole tiers. A wall lies between toe (lower ground ends) and crest (upper ground begins),
  belongs to neither and is not walkable. South, SE and SW walls are 2 tiles deep per tier, others 1.
  Edges turn at most 45° at a tile corner. Neighbouring walls join along a mitre from toe corner to
  crest corner, on tile sides or diagonals. A wall never just stops, except at the map's edge. Tiers
  nest; walls of two tiers may touch (double, triple cliffs) but never overlap. A summit or basin has at least
  one whole flat tile. Doors and stairs sit *on* wall tiles. Grass and a tundra wall can share a tile.
- Indoors (`Built` and `Cave`) walls are one tile deep per tier whichever way they face. In `Built` areas
  square corners are allowed and usual. All else is as on the land: a wall runs on until it closes, and a wall
  of one tier never goes on as one of the next. What rises or sinks within a room has a flat tile all around it.
- **Natural cliffs are bodies in space**, seen by the game's camera pixel by pixel, never drawn for a direction. A
  material's `wall` says by its `form` what they have grown from: `Slabs`, `Boulders`, `Columns`, `Beds` (soil, clay, mud,
  sand, sandstone, with stones and roots in them), or else broken stones. A biome's `cliff` names that material: earth
  where it is soft and green, rock in mountains and on coasts, bedded sandstone in deserts. They lie where the map says and
  come back only after more tiles than a view shows (`ROCK_PERIOD`).
- The ground's edge over a cliff is a body too, its `brow`: cushions that roll over and hang down, turf with its earth and
  roots under it, snow and sand in lumps, hard ground in plates.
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

- **What a cave is like** is told by files. Its theme (`themes`) or place (`places`) names the light (`moods`: a mood
  `over: Within`, which lays only what it says over that of all caves, and `brings` its own particles), other ground
  that lies about (`patches`), things for every room (`puts`), and how wide and winding it is (`hollow`, which a room
  may overrule). A theme that glows lights its cave through what grows there, not through lamps.
- **How hard a place is shows, as a likelihood.** Each file in `tiers` is a point on the way from easy to hard: `at` some
  share of what one must have found before one gets there at all. Its name is a word like any other, and `themes` and
  `moods` have factors for it in `at`, coats, hides and plans in `suits`. Between two points the odds of one pass into those
  of the other. So early places are mostly grey and brown, then green, then graves and webs, then fire, and late ones mostly
  black, but each may be otherwise: no factor is 0. The looks of a place, each sort of its enemies and each of its lords
  are drawn by themselves. Outdoors the country gives the look, and only its enemies lean.
- **What gathered there** is a file in `clusters`: things in a group, thickest in the middle, maybe on ground or in
  a pool of their own (`bed`), by a wall (`Edge`) or in the clear (`Open`). `only` and `at` say to which themes,
  rooms and countries it belongs, `littered` of place and room how much of it there is. The ways between the doors stay
  free, and nothing is put down or dug that would cut off any floor.
- Entrances face south, one tile, and only where the wall is straight for more than the entrance. A
  hole in the ground is one-way, or has a pedestal with a beam of light that lifts you back; never stairs.
- Dungeons are reached after a hurdle and lead somewhere or hold something. They may have several
  entrances and join places. Rooms sit close together, chambers share one base height. Dark rooms
  cluster, and only their inside is dark. Room names are not shown.
- **The room of a lord is made for its fight.** Who rules a room is known before the place is laid out
  (`inside::lord`), and `arena` of its showdown is what the room becomes: size, round or not, water, an edge to fall
  over, pillars, what it `holds` (any tag of a thing, a mechanism or a ground). It stands a third of the way in, clear
  of the walls and with room above for its height; the reward lies beside it. Under it lies its sign: a thing with
  `emblem`, which says by the words of creatures whom it suits. What it left behind is a cluster with `traces` for
  such words in place of `only`. Attacks have words too (`smashing`, `hurling`, `freezing`): a phase of a showdown
  names attacks by them or one by one, and traces follow, so that the floor of whoever smashes is smashed. A lord's
  room has at least four such groups of its own, before anything of the place. Great lamps (tag `great-lamp`) stand at
  its sides and lamps hang on the wall behind it, and its own light comes from the middle of its body: a lord is seen
  by its shape even in a `dark` arena.
- Lamps hang beside doors first (tag `wall-lamp`, with a look `aside` for the other walls), stand around what matters
  next, and then where it is darkest. Between them it stays dark. `lives` says where a sort of lamp belongs.
  A theme with `darkest` promises more: lamps are set until no tile is farther from one. A wall that was built names the
  doorway that goes with it (`doorway` of its `dress`).
- Between two rooms lie three tiles wherever they are, in homes too: a face, one tile of the wall's top, and a face. A way
  through is a pair of doors, one *on* each face, looking into its room, of the same sort, shut and opened as one. The wall
  runs on under them and the top is whole: the way goes under it, as in a tunnel. Whoever takes it is out of sight there
  (`view/scene/doors.rs`), and light comes through an open door, never over the top. Only hollows of a cave that nothing
  bars may go over into each other as open ground, with walls along both sides.
- **What bars a way stands in its door**, on the door's own tile, at both ends, outside as well as below; never on the tile
  before it. Any thing that `bars` (a gate, something solid that opens, a bolt) does. One way has one such thing.
- **Doors of houses end at about 80% of their wall** (`content::ways::REACH`), elsewhere they may reach up to the rim. So in a house wall is seen between them and the rim. No model
  needs to know: whatever is a way or stands in one is built anew in the measures of its wall before it is drawn
  (`Model::set_in`), and laid down where the wall looks elsewhere than south.
- **Homes have walls that somebody built.** What is `built`, laid or boarded has courses, plaster and joinery (`dress`
  in a material: foot board, beam, posts, panels, a painted row); all else is grown rock, in crags. Where such a wall runs
  aslant its courses follow its foot and meet those of the walls beside it, laid of stones baked for that side
  (`tiles/bake/course.rs`). Only caves, hermitages and dens live between rocks.
- Towns grow from streets and lots, not from templates: rectangles, L and symmetric plans, diagonals now and
  then, own materials and habits per town, tendencies shared by region. Not limited by cliffs.
- Beyond the edge of a room or island, walls continue down into the dark; floating ground shows its
  underside to the south only. The walkable tile is never cut into.
- A place that holds an ability asks for it: rules tagged `teaches` add a door for it where the plan came out without
  one. Rules tagged `branches` add something beside the way where rooms follow each other in a row (`Row`).
- Progress comes from one start. Planning goes both ways: from what is reachable forward, from what is
  wanted back. Every hurdle is solvable with what can be had before it.

## Magic

- A magic is one file in `magics/`: a color that shines, one for its stones and one for its leaves, how it writes
  (`script`), what shows in the ground (`veil`), its hours (`wakes`) and its share of the `moon`, and where it settles.
- What it *brings* comes from the patterns in `wrought/`: `wrought/things/~-menhir.ron` is made out once per magic when the
  content is read. `~` is the magic's file name, `$word` something it says of itself, or else `wrought/words.ron` for all.
  So a new magic has its stones, trees, places, tower, halls, creatures, particles and storm at once, and a new
  pattern comes in every magic. A word nobody asks for, or one that is missing, is an error with file and line.
- A country has one magic at most and carries its word, `<file name>-land`; places of magic stand only there. Each has a
  reason: something to find, someone to beat, a way it bars or a line that leads to it.
- Magic comes from a source and fades outward: a thing's `aura` says of which magic and how far. Everything reads that
  one field: what grows (`near: Magic`), who has changed (`of` in a variant), and the light in the ground.
- Lines (`line` in a scene) run from one place to the next of its kind, or else to the nearest road.
- Signs are drawn from the `script` and cut into the stones (`runes` in a model). They are marks like all others.
- Its strength goes with the hour and the moon, for lamps, ground and particles (`of` in a particle) alike.
  A mood may stir it (`stirs`): in its storm a magic is stronger than it ever is by itself.

## Time, events, people and quests

`tale` is told last, from [`Facts`]: regions, places with their sorts, ways and what bars them, what lies where,
free tiles. `real::facts` reads them out of a finished world; `sketch::world` makes some up for tests.

- **Time** is hours since the first midnight. Moon 8 days (full on the fifth), week 7, season 14, year 56. Everything is
  answered for a given time, never stepped to: `Tale::now`, `whereabouts`, `shop`, `open`, `shown`, `moods`. What
  the player has done is a small `Story` handed in with the question.
- **Events** are drawn per day, for the world or each region or place on its own. Those that others bring about
  are drawn after those others. Of two that shun each other the lower rank gives way. The blood moon is a file like
  the rest. While a quest waits for an event, the event is likelier there, so no promise takes a season to keep.
- **No event blocks the main way.** Before anything is told, the solver chooses which ways may shut, which
  wares may be missing and which passing ways may open, so that with *all* of it at once and for good, everything
  is still reached and nobody gets stuck. Events touch nothing else, so no combination of them needs checking.
  A real world brings its own proof (`Facts::proven`: who can be on which ground with which abilities). There a way
  may shut only if everybody who could take it can go round, and one may open only if it leads back as well.
- **A flood** (`Rises`) takes only ground that parts nothing: `wet` leaves out whatever would cut one tile from another,
  and keeps away from doors, gates, bridges and houses. A test floods all of it at once and proves the world again.
- **People** live in families that share a name and a sort, in homes with a bed each. A trade needs a place to
  do it at. Each has a tile to themselves wherever they are; that is given out once, for the whole day. Whoever
  goes somewhere else walks there. Events and quests move people about, but never two to one tile.
- **Pets** have a tile by the owner's bed and may have one near each of the owner's usual stops. A companion
  leaves a pace behind and uses the same paths as people. With no outing it stays at home. `World.notes`
  keeps the owner, name, animal and stops together. Their tiles are reserved before wildlife and floods.
- **Quests** are shapes bound to this world: the first that is found is who asks. `Get` steps grow through `means`,
  so one errand can become a chain of trades. Each is walked through hour by hour, with people where they are by
  then and events when they come; what cannot be walked is not offered. Rewards go by the way walked and
  the danger met. Nothing is held by two quests.
- **Nothing is told twice.** A world has each shape of quest once at most, and no words come up twice in its quests; more
  of either comes from more files. Lines are dealt out like cards (`voices`): one person of the world tells each, and
  news of events one person of each town. `plain` lines hold only information, and anybody may say them.
- **The stage** is how all this is seen. `pact::stage::Stage` answers for a time what mood lies where, which people and
  creatures stand or walk where, what lies about, what the water covers, and when an event comes. `view` knows only
  that; `Maker::stage` hands it over. `tale::Play` tells the tale again from `World.notes`, as facts are gone by then.
- **What people do** is a clip named by a turn of their round (`acts`). Things have `posts`: tiles where one sits, sells
  or looks over what is for sale. What any thing has a post for is done only there. Two who stand face to face talk.
- **Lamps follow the hour and the people.** `Act::homes` tells how much of each house is awake; a window lights
  up when enough of it is, once it is dark enough for that house (`frame::dusk`), and its light on the ground and the
  chimney's smoke with it. A light that says `dusk` keeps to the same rule; under a roof all of them burn. How dark it is
  follows the day and storms, never how bright a mood makes the lamps.
- **Night has somebody up.** A shell says how much of it is lit whoever sleeps there (`night`), other houses may leave a
  small light on, and some people go to bed late. A light that somebody has to keep (`keeps` of a post, as the seller at
  a stall) is out while nobody is there, and a town finds about as many people for such a round as it has posts.
- **People have a doorstep.** `Door` in a round is the tile outside beside the door of their work or home: there they
  sweep, open up, and look on when there is no room for them elsewhere. What can be sat on says so (`posts`), in the
  street and in houses alike.
- **What people say** is true. Lines are filled from the facts at the time they are said; a forecast is of an event
  the calendar really holds, a hurdle one that is really there. Without a true filling, a line is not said.

### What one file can say

| In `content/` | It is | It says |
|---|---|---|
| `sites` | a sort of place or way | tags, the country it suits, words by which it is `seen` on a real map, riddles |
| `events` | something that goes on for a while | where, `when`, `chance` a day, hour and length, `signs` before it, a mood, `changes`, what is said; `follows`, `calls`, `never_with`, `rank` |
| `trades` | what somebody does all day | clothes, place of work, round by the hour, wares, wishes, lines |
| `figures` | somebody in particular | looks, where they live, how many there are, round, lines |
| `names` | what people are called | given and family names, by breed |
| `lines` | things to say | who says them, what must be found for them (`find`), `when`, and `plain` words for those without the joke |
| `quests` | a shape of quest | what must be `find`-able, what is asked, steps, one or more ends with thanks, pay, what they leave behind |
| `means` | a way to come by a thing | what it gives, and the steps to it |
| `rewards` | a reward | how much effort it is fair for, who gives it, coins, sorts of things |

An event `changes`: creatures about, who appears, what shows, what hangs at doors, where folk go, shops, ways that open and ways that shut, water that rises.
A quest `find`s a Person, Place, Thing, Event, Foe, Way or Hurdle, each by tags and by how it stands to one found before
(kin of, near, under this event). A step is Talk, Take, Give, Go, Beat, Lead, Pay, Buy, Mend or Get, if need be during an
event, between hours, or within so many hours of the last. Texts name what was found: `{who}`, `{a thing}`,
`{place.way}`, and bend with it: `{who.they} know{who.s}`, `{event} come{event.s}` (an event of more than one is `many`).

To add one, write the file and run `./check.py content tale`. Unknown names, tags and fields, things given before
they were had, and events that bring themselves about are reported with file and line. A new shape or event needs no
Rust. Look at it with `cargo run -p pa_tale --example tales -- SEED 5 quests` (0 instead of 5 for a real world, `sorts` for what there is of everything).

## Wild creatures

`tale::wild` says where every animal and foe is at any moment and what it does, from the clock alone. `Stage::roam` is
asked for those near the view, by a `Clock`: the hour, which may be held, and seconds, which always go on. Nature goes by
the seconds and sleeps by the hour.

- **Ground of its own.** Those of a kind that live together are a pack. Tiles go to the pack that gets there first, as far
  as its way of life ranges (`range` in `ways`), over ground of one kind and level where nothing stands and nobody else
  has business. So packs are never in each other's way, nor in walls, water, doors or streets. Those who hunt and those they
  hunt are told together and share their ground.
- **Turns.** The time of a pack is cut into turns of 8 to 23 seconds. In each it takes up one habit, drawn by the number of
  the turn. Where everybody stands when it ends follows from that habit alone, and the next begins there. So nothing before
  has to be worked out, nobody jumps, and the same moment always looks the same.
- **Words of creatures are checked.** What a `fit` asks for has to be said by some biome, ground, place, theme, magic or
  part of a creature, and the `foes` of a theme or an idea have to be asked for by some `fit`. Else the content does not
  load: `content/src/answers.rs`.
- **A habit** is a file in `habits`: who has it (`fit`, by the words of the species, its temper, how it gets about), at what
  `hours`, how `many` it takes, where everybody `ends`, and `beats`: what the first, the second, the prey and all others do
  at the same time. `Go`, `Do` a clip, `Strike` (one of its attacks, whatever it has), `Takes` a blow as it lands.
  What is short is drawn out and what is long hurried until it fills the turn.
- **Great ones** go through their phases, each in its form, with the attacks of that phase. Habits `between` phases show how
  one breaks and how it begins again.
- **Any clip will do.** A new act in `acts` with a new name in `clips` can be named by a habit at once. An `Actor` and a
  `Pose` name clips as models do, with a form after an `@`: `walk@phase-2`, `idle@shot-1`. See any of them with
  `view shot --clip windup,attack,recover`, and moments of a scene with `--seconds 3,5,7`.
- **Detail comes with size.** Minibosses and bosses are gone over once more, on every plan: their large shapes lie in
  `zones` by the roles of their bones (trunk, head, arm, shell, what is worn), each zone has layers, and each layer
  takes one of the `details` by the words of the creature: fur in locks, scutes, ribs, a belt, a pauldron. A new one is
  a single file: `on` which zones and in which `layer`, its `fit`, how many (`rows`, `times`) and where (`round` in
  degrees, `up` from -1 to 1), and a `sketch` of one piece with `y` out of the surface and `z` up along it. Give sizes
  in `px`, pixels of the finished picture, or in `hx`, `hy`, `hz`, the half sizes of what it is on; the skin `it` is
  that of the surface. Pieces find the surface and move with it; those that would hide eyes, glow or a weak spot are
  left out, and those that lie where one comes out in a later phase are gone from then on. A new plan gets all of it
  for its usual roles, and what no zone knows goes to the zone with `rest`. The layers in `lesser` also go on the
  smaller lumps of a bone. No great one may have a large smooth patch (a test measures it). Try with `CONTENT=content
  bestiary bosses <folder>`, which needs no build for a changed file; `bare` rings the smoothest places there are, and
  `blows` shows the attacks. `asked --with attacks/smash,coats/wyrm-star` shows these on whoever can have them.
- **A kind of dragon is a coat with a word**, such as `frost-wyrm`. Its horns, back, tail end, breath, one attack of its
  own (`wyrm-art`) and what lies about in its lair are entries that fit only that word.
  Where each is at home is only odds: any kind may turn up anywhere now and then, and no kind belongs to a difficulty.
- **Foes keep out of towns.** `world::living::peaceful` is a town that is no ruin and what lies around it. Only events bring
  foes there. Guests of events live like all others, on what ground is left.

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

## Worlds

`world::make(seed, settings, content, neighbours, progress)` gives a `Made`: the `World`, the plan, the proof and the
facts. In order: land, sky, zones (whole ground of one level) and the gaps between them, the plan, secrets, towns,
scenes and growth, places below, the proof, creatures, tales. `view::Worlds` is the `Maker` that shows them.

- **How a world is to be** is said by dials, one file each in `dials`: its choices in words, the `usual` one, and which `Knob`s
  they turn how far. `world::Settings` holds the numbers. A new dial for a knob there is needs no Rust: page, `--dial towns=many`
  and tests take it from the file; a new knob is one line in `Knob`, `Settings::turn` and `tests/shared/knobs.rs`, which
  measures what it does. The usual choice never changes a world. A `Recipe`, `7 towns=many`, is all it takes to make
  one again. `cargo run --release -p pa_world --example dials` tells what each choice does and whether worlds stay whole.
- **The plan** opens zones stage by stage. Each stage begins with something found and ends with a place that holds the
  next. What everybody at a place has for sure, `Plan::peers`, decides where a new way does no harm: a shortcut, a
  street or an open neck only joins ground one already gets about on with that. `prove` then walks the finished map
  and knows nothing of the plan: what it finds wrong is in `Made::proof.troubles`, and tests want that empty. `stuck`
  looks for steps after which somebody with little is lost. `Made::unplanned` names ground the finished map opens to
  somebody with less than the plan thought.
- **The end** lies behind whatever the last find opens. Which place it is, its `found` with the role `end` decides; the
  whole sky weighs no more than one country. `cargo run -p pa_world --example ends -- from=1 to=96` counts them.
- **A way across** is a file in `crossings`: what it is `over` (`Wall`, `Water`, `Void`, `Neck`, `Apart`, `Sky`), where
  it likes to be (`at`, `only`, `weight`) and what it is made of (`lay`: `Span`, `Bar`, `Bank`, `Fill`, `Ends`, `Through`).
  What it asks of a player is read from the gates of the things in it.
- **What an ability is for** is told by the things whose `gate` asks for it. One such thing that is solid and stands on
  one tile bars doors inside, lies in puzzles and shuts secrets; named in a crossing's `Bar` or `Ends` it does so
  outside too. An ability no thing asks for is never found as a key. The plan prefers finds that opened little so far,
  and a boat is only found where a dock fits on both sides of its water.
  `cargo run --release -p pa_world --example keys -- from=1 to=24` counts how often each is found and asked for.
  One tagged `low` is taken by high water, and often gets a second one along the same bank.
- **A way in** is a file in `fronts`, for the places its `of` names: in a wall, a house, a hole, or the body of a thing
  (a hollow oak, a skull). Its `at` also knows the role of the place (`first`, `key`, `end`, `way`, `secret`, `reward`),
  so that great places get great fronts, its `court` names scenes laid out before it, and `over` a thing for the wall
  above the door. Roads end at the gate of that. What sort of place it is shows from afar: each has a mouth of its own,
  and `flanks`, `flanked` so many on each side, for what lies along the wall. A gate that would look odd at a door says
  `doors: false`; another with the same `needs` stands there instead.
- **The sky** is a group of small islands, each of one biome tagged `aloft`. Land never draws these: their weight is 0.
  What `lives` at `"sky"` is found there only.
- **What grows** has a `habitat`: warmth, wetness and tags of the ground. It thins out over a while beyond these, and
  biomes mix near their borders.
- **Nothing stands alone or in line.** `strays` is how far a thing may stand from the middle of its tile: half a tile for
  what one walks through, a third for what is in the way. Of a few such places it takes the one farthest from its
  neighbours (`spread`). A growth's `stands` have loose rims, and `gaps` in them. A thing's `company` is what grows or lies
  around it, its `litter` the ground it strews about itself: needles under a pine.
- **Grounds pass into each other.** A material `passes` into those with some tag: no line is drawn between them, each
  reaches into the other, and scraps and tufts of both lie farther out (`tiles::scraps`). `bares` is other ground that shows
  in its midst, `treads` what it becomes where ways lead through the wild. A line is left only where something is laid.
- **A country is known at a glance** by its first `ground`, the `tint` of its light, what is in its `air`, the tree on its
  skyline and its `dyes`, which give plants and stones its colors: one rock is red in the badlands and snowed on in the
  mountains. No two share a first ground, a tint or an air. `view places` lists a spot in each.
- **Heights nothing came of** go back into the ground around them (`flatten`).
- **The first view** is chosen last: `World::sight` is a tile and a size in tiles that shows well on a small screen, and
  the hero stands at `World::start`.
- **A place** is a file in `places`; its `found` says as what (`first`, `key`, `end`, `secret`, `reward`, `home`) and in
  which country the plan may choose it.
- **Lamps stand along the main streets** (`Avenue`), side by side in turn, at the corners of squares and by doors. All of
  these are files in `dressings`.
- **Nothing stands before a window or a door, or half under a roof.** `Content::bounds` tells for each tile about a building
  how high something may rise there, `Content::rise` how high a thing does; towns and what grows both ask them. What is too
  high stands farther out or at the corner of the house. A dressing's `alike` is how many of one thing may be close together.
- **Boats** lie at docks with water all around them, one for every `room` tiles of it, and a dock is only built on water
  that has room for one. A use keeps `bank` tiles off any water. What was sown on a plot with a `ground` stands in line, and
  the plot's border is whole but for the gate its path leads to.
- **Town walls** are one line around a town, open at gates and posterns. `town::rise` gives the whole ring one profile: at
  both ends of every tile a height of the ground and one of the walk on top, which never rises by more than a third of a
  tile over a tile of wall, whichever way that runs. Crown, battlements, steps, shadows and the floors of towers all come
  from it. As the picture shows a tier higher a tile further up, a wall along a row goes on in the next row where it leads
  up a cliff (`Stand::jog`); one along a column goes straight over. Ground higher than all about for less than `walls.rise`
  tiles takes the walk only half way up. Towers stand on level ground with their front in line with the wall. In water a
  wall has arches with bars, but each stretch over `walls.water.free` tiles is half as likely with every `half` more; if
  it is not built the wall ends at the shore with a tower. `Building::stands` holds all this for each tile, and
  `core_::join` which sides go on into the next piece. Gates keep their ground cells empty. Their `Stand::gate`
  tells the picture how wide to make the opening even across pieces. Street gates have paired doors, posterns
  have a plain surround, and `walls.breach` is the chance per ring of one ragged opening on clear, level ground.
  The side view cuts away paving between the ribs of the arch to show the street underneath.
- **What sets a town apart** is a file in `characters`: gardeners, lamplighters, a crooked place. It adds ways to build,
  plots, squares, uses and dressings of its own (`dress`) to the kind of settlement it is drawn for, and its tags become
  words of the town, which dressings, `households` and `themes` can ask for.
- **A way to build** is a file in `shells`. Roofs have a line (`lines`: `Straight`, `Broken`, `Hat`, `Round`), may
  `sag`, have `dormers` and `patches`; walls have `climbers`. Walls are built of solid stones, boards, beams, windows
  and doors (`tiles::shell::joinery`), each baked for the side it is on: nothing flat is ever pulled aslant. On slanting
  walls windows have square heads, as a circle seen aslant is a leaning egg. What lies on a roof is the `cover` of its
  material: tiles, shakes, bundles. Each piece and each cap is a solid model that the baker of `art` draws for the slope
  it lies on (`tiles/shell/piece.rs`), laid one by one at whole pixels, so all are alike and clean (`cover.rs`). All
  pieces of a roof have one true size and its courses are counted once, so each side has as many whichever way it looks;
  at the back, where pieces have no room, each course is a fine line. A shell with `plans` of its own gets those
  footprints whatever it is for.
- **Who lives in a home** is a file in `households`: what they have, by what a room serves, and how much of it lies about
  (`mess`). It is drawn by the use of the house, its town and the country.
- **A set piece** is a file in `setpieces`: a drawing of things that belong together, for rooms that serve certain words. It is
  put down whole, where it shuts nobody's way, or not at all, and not twice in a place if there is another. A room has at
  most one, or one more for every so many tiles if its file says so (`pieces`): then its middle is used too. `under` draws
  what lies flat beneath, a rug. A household's `tags` are what its own set pieces ask for (`only: ["brewing"]`).
- **A scene** is a file in `scenes`: how `often` and where, a key of letters, and drawings in those letters, by hand (`lay`,
  `lays`) or `grown`: steps such as `Patch`, `Ring`, `Rows`, `Strew`, `Trail` that draw another one each time. A letter may
  mean something else by country (`By`) or by how far gone the place is (`Worn`, with `decay`). A world has few of each:
  every further one is only `again` times as likely, and no `keepsakes` come up twice. Those worth the way without a
  prize say so (`story`): a chest at the end of everything makes everything the same.
- **What is written** on stones is a file in `inscriptions`. It is found like lines are (`find`), so what it says of people
  and ways is true, and no two stones of a world say the same.
- **What places are called** is a file in `wordbooks`: `forms` by sort of place, with `words` to go into them, for whatever
  country, magic, sort of place or character of a town its `of` names. All that hold are mixed. `content::Namer` gives
  no name twice in a world and none that says a thing twice ("Tidal Tide temple"). A scene brings forms of its own (`names`).
- **What blocks a river** is a file in `blockages`: `of`, a thing for every tile from bank to bank, however `wide` the river
  is there, facing down it; what was caught `above`, and what is on the `banks`. One can always walk round it, and it is
  never at a bridge or on the water between two docks.
- **What grows** by itself is a file in `growths`: things it names (`of`), and `kin`, tags of which it takes one species each.
- **Plants and rocks are grown from plans**, as creatures are. A file in `natures` is one plan, and there is one only where
  the build differs: a crowned tree, tiers, a palm, a tuft, a boulder, layers. It gives `many` plain species, each a thing
  and a model like those with files of their own, made when the files are read.
  - Species differ by `dials` (measures, spread evenly over all of them) and `choices` (lists of which each has one: words
    for `$word` in `called`, `thing` and `model`). Their number in a formula is that of the dial.
  - Single plants of a species differ as every family of models does: `kinds`, `dials`, `lets`, `roll` and `lot` in the
    model. The first may be young and the last dead.
  - What many plans can be is a file in `guises`, written once: a **shape** turns dials that go from 0 to 1 in every plan
    that has them (`bend`, `lean`, `droop`, `split`, `bare`, `great`); a **state** changes what the plan is made of (`wear`:
    burnt, withered, snowed on, a sprout); an **addition** puts a `piece` in one of the plan's `places` (a door, a face,
    ore, a fossil). Every plan it fits gets one species more, and some of those have a shape as well. So a new plan with
    the dials and places others have is at once also burnt, bent and lived in.
  - The places there are: `front` and `foot` of a trunk or stone, `bough`, `heart` of a flower. A piece measures by `r`,
    half the width of its place, and is made of its own skins or of `main`, the first of what it is put on.
  - `apart: true` keeps the species of a guise for growths that ask for one of its own tags, with `among` for a tag they
    must have besides: burnt ones, but only trees. Others turn up wherever their plan does.
  - A model asked for by name can be one of a plan: `(grown: "tree", number: 7, dials: [("droop", 0.9)], ...)` in `models`.
  - A country has one species for each tag a growth asks for, the same all over it (`Growth::sorts`). The next country and
    the next world have another. So a new plan with a tag that is asked for turns up at once, and a new tag needs one line
    in a growth.
  - `stands: Wall` climbs or hangs at the foot of a wall that looks south, `stands: Liquid` grows in water near its bank.

`cargo run -p pa_world --example tell -- seeds=1,2 w=300 h=220 facts=1 ways=1 look=0,60,70,20` tells what a world is
like, and `!` lines what is wrong with it.
