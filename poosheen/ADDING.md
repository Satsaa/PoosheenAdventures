# Adding something

One new thing is one new file in `content/`, named with small letters and `-` or `_`. No Rust, no list to put it in.
What an entry is called elsewhere is its file name; what it is *like* are its `tags`, and most things find each other by
those. The quickest way is to copy the nearest entry of the same folder. Every field is explained where it is declared,
in `crates/content/src`.

## See whether it works

`view` is the program: `cargo run --release -p pa_view --`. Build it once. With `CONTENT=content` before it, it reads
the folder as it is now, so a changed file needs no build.

    CONTENT=content view check                         what is wrong, and what nothing would ever show
    CONTENT=content view places --seed 1 --tag stove   where there are some
    CONTENT=content view shot --seed 1 --at X,Y --zoom 2 out.png

An error names the file and line, the field, what is allowed and the nearest name. `./check.py content` runs the tests
of the content, `./check.py` all that a change touches.

## Something that stands about

A prop, plant, piece of furniture, lamp or bridge. `like` is all it takes to be found: wherever a stove may stand, this
may too, 0.3 times as often. A new look is a second file, in `models`.

```ron
// things/tea-stove.ron
(
    name: "Tea stove",
    about: "It whistles when it wants company.",
    tags: ["furniture"],
    models: [("stove", 1)],
    solid: true,
    like: [("stove", 0.3)],
)
```

A bridge is a thing that has a `span` and is like another bridge. How it is built is an entry of `spans`.

```ron
// things/birch-bridge.ron
(name: "Birch bridge", about: "Squeaks politely.", tags: ["bridge"], stands: Across, span: "log_bridge", like: [("log-bridge", 0.5)])
```

Whole families of plants and stones, each with another look, are one file in `natures`; a new way for all plants to grow
is one in `guises`.

For [large trees](content/natures/tree.ron), let each member draw its own branching and density.
A guise can favour more leaders with `split`. Keep the direction of each spray local to its bough
so a turn at the trunk moves the leaves and fruit with it. To compare the bare and leafy forms, run

    CONTENT=content cargo run -p pa_art --example art-sheet -- /tmp/trees --only tag:old-growth,tag:cathedral-tree --family --day

Branches, stems and blades are never straight. Draw them as a `Limb` or two and give the model `gnarl: 0.08`: limbs that go
on from one another become one smooth line, bent and thickened otherwise in every member. For an arch that is meant, draw a
`Bough(to: (0.5, 0, 0.4), bow: (0, 0, 0.2), from_r: 0.06, to_r: 0.015)`, whose middle is `bow` off the straight way.

## An item or weapon

Its picture is made from its name and tags: `Pear pie` is a pie with pears in it. Tags say who has it: `ware` is sold,
`treasure` lies in chests, `food`, `raw`, `curio`, `hot-meal` and others are asked for by trades and quests.

```ron
// things/walnut-bread.ron
(name: "Walnut bread", about: "Fights back a little.", tags: ["food", "ware"], item: ())
```

A weapon has the tag `weapon`, and a word in its name that an entry of `arms` knows. A word of `traits` in the name,
such as `frost`, does the rest. A new sort of weapon is a file in `arms`.

```ron
// things/frost-sickle.ron
(name: "Frost sickle", about: "For winter wheat.", tags: ["weapon", "treasure"], item: ())
```

See all in one picture: `cargo run --release -p pa_art --example item-sheet -- out --only sickle`.

## A skill

The skill, and an item that teaches it. The worlds see to it that the item is found before it is needed. What answers to
the skill, such as a gate `on: [Can("juggle")]`, is a thing with a `mechanism`.

```ron
// abilities/juggle.ron
(name: "Juggle", about: "Keep three things in the air.")
```

```ron
// things/juggling-balls.ron
(name: "Juggling balls", about: "There were four.", tags: ["treasure"], models: [("pot", 1)], item: (grants: ["juggle"]))
```

A magic is one file in `magics`: its colors, script, sounds and words. Shrines, spells and lands follow from it.

## A building

`like` puts it into every settlement that has the other. To have it in one sort only, name it in the `has` of that entry
of `settlements` instead. `built` is a tag of `shells`, `yard` names `plots`.

```ron
// uses/kite-shop.ron
(name: "Kite shop", tags: ["trade"], built: "shop", wide: (5, 6), deep: (4, 5), front: [("barrel", 0.4)], work: [("carver", 1, 1)], open: true, like: [("bakery", 0.5)])
```

## Somebody, or some beast

A person's day is a file in `trades`, somebody in particular one in `figures`. Creatures are drawn from parts that fit
each other, so a new one is a new part: `features` (horns, ears, fins), `coats`, `hides`, `habits`, `attacks`, `ways`, or
a whole body in `plans`. `fit` says whom it suits. `words` of an attack say what it does (`smashing`, `hurling`): the
phases of `showdowns` ask for it by them, and `clusters` with `traces` for them put what it leaves into the arena.

To let a household keep an animal, include `("pet", 1)` in its plan's `fit.suits`. Raise the weight for a more
common pet. It grows as a critter with the words of the family's region. Names come from `wordbooks/pets.ron`.

```ron
// habits/listen.ron
(
    about: "Was that a twig?",
    fit: (weight: 1),
    beats: [(all: Go(part: 0.4)), (all: Do(clips: ["alert"], lasts: (1, 3))), (all: Go())],
)
```

    CONTENT=content cargo run --release -p pa_life --example bestiary -- regions out
    cargo run -p pa_tale --example tales -- 5 people

## Rooms, puzzles, scenes

| Folder | It is | Asked for by |
|---|---|---|
| `rooms` | a room of a cave, dungeon or house | what it `serves`, in the themes of `only` |
| `setpieces` | things that belong together in a room | the same |
| `rules`, `twists` | a step in the plan of a dungeon, and what makes a puzzle odd | the pattern they `find` |
| `crossings` | how one gets over something | what it is `over` |
| `scenes`, `clusters`, `growths` | what lies together or grows outdoors | the tags of the country in `only`, `at` |
| `themes`, `places` | the look of an inside, and a sort of inside | tags, and odds by how hard it is |
| `tiers` | a point on the way from easy to hard, `at` which the odds others give for it hold | `at` of `themes` and `moods`, `suits` of coats |

```ron
// setpieces/tea-for-one.ron
(
    name: "Tea for one",
    about: "The other chair is for the coat.",
    serves: ["living"],
    only: ["home"],
    weight: 0.5,
    lay: ["ctc"],
    key: {
        'c': Things([("chair", 1)]),
        't': Things([("table", 1)]),
    },
)
```

## Weather, light and events

Something that goes on for a while is one file in `events`. Its `mood` is the light and names what flies about, so new
weather is up to three: `events`, `moods`, `particles`. See it with `view shot --event NAME`, or a mood alone with `--mood`.

```ron
// events/soft-evening.ron
(
    name: "Soft evening",
    called: "the soft evening",
    about: "Too warm to go in.",
    tags: ["weather"],
    at: Regions((never: ["cold"])),
    chance: 0.1,
    starts: (17, 19),
    lasts: (2, 4),
    mood: ("heat", 0.3),
    says: ["Five more minutes. I said that an hour ago."],
)
```

A particle comes with a `mood`, a biome (`air`), or a clip of a model that has its mark.

## A country

One file in `biomes`. A test wants each to be known at a glance: its own ground, tint and first `air`, and at least five
sorts of growth. Growth comes by itself where `only` of a `growths` entry fits its tags. New ground is an entry of
`materials`, with the colors of a `ramps`. What was let into laid slabs (rivets, frames, runes) is a layer `Inlay` of the same
size as the slabs, and `glow` lets a layer shine.

## Words

`quests`, `lines`, `names`, `means`, `rewards` and what else people say: see "What one file can say" in
[DESIGN.md](DESIGN.md). The encyclopedia writes its pages from the entries by itself.

### Questions and objectives

Put `questions` on a quest for the offer, or on a step for the time it is open. At the offer, `who` is the
giver. On a step it can be any person found in that file. In [Red petals](content/quests/red-petals.ron) the
healer answers the following question while the player is looking for the flower, after explaining the cure.

```ron
questions: [(
    who: "healer", question: "Have you ever picked one?",
    answer: "No. You'll be the first person who can tell me if the picture's right.",
)],
```

The giver can have a `reminder` on a step and a `decision` on the quest before the choice of endings. Each end
can have a private `callback` for whoever gave thanks. Keep town gossip in `later`. For a trade, put the words
on the actual step in `means`, where `it`, `who` and that file's own names are available. See
[swapped](content/means/swapped.ron). A `Get` just expands to those steps.

Give each step a short `objective` and use `log` for details. Both are optional. A `Go` or `Beat` can set
`count` above one. The `optional` list holds independent `Go` or `Talk` steps that can be done in any order
until the main step is finished. They may have hours or an event, but no deadline, required ability, questions,
reminder or further steps. See [Three cheers](content/quests/three-cheers.ron).

Use `target: Enemy` on a `Beat` if any foe of the same breed will do. Use `target: Site("camp-site")` on a
`Go` if any place with that tag will do. Find a matching place as the example for the walk in both cases.
For a particular person, foe or place, leave out `target`.

The step's `handholding` ranges from `0` for no assistance through `1` for notes, `2` for places (the default)
and `3` for precise help. Use `None` to keep a destination hidden even with full help. Keep the answer out of
the title and objective too. See [the riddle](content/means/lent-for-an-answer.ron).


The journal hint level changes notes and destination buttons. It leaves speech and reply choices alone.
A destination button moves the camera to the person, site or hunting ground without advancing a quest.
Use template slots for names, objects and clues that should stand out in conversation and the journal.
For a family member found with `kin` relative to `me`, `{other.relation}` gives the speaker's term for them.
See [a household conversation](content/lines/kin-sweetheart.ron).

### Local customs and stories

A biome can give nearby settlements tags through `neighbours`. Towns within 32 tiles
of the [vampire marches](content/biomes/vampiric.ron) pick up `near-marches`.
Use these tags to weight plots, crops and furnishings independently. For example,
[garlic](content/things/garlic.ron) competes for rows in existing gardens, and
[braids](content/setpieces/garlic-braid.ron) compete for space inside homes.
A trade can use a [site](content/sites/garlic-bed.ron) identified by the crops actually planted.

A [conversation](content/lines/local-marches-dusk.ron) with `local` checks the speaker’s
home region and town customs. The usual speaker and hour conditions still apply.
Use `local: (likes: [("jungle", 32)])` on a quest’s `Person` to favour a local giver.
Put the required terrain on the destination, as in [The smallest post office](content/quests/ant-post.ron).

### Inventory and discoveries

A thing with `item` gets a collection entry and uses its encyclopedia model in both inventory layouts.
The journal can show a requested item before the player owns it. Completing a `Take` or `Buy` adds it to
the bag. A `Give` removes the quest copy and adds any item received in exchange. A reward enters the bag
on settlement. Giving something away or retrying a timed delivery keeps its collection entry unlocked.
Resetting the simulation starts a new bag and collection. The starter supplies live in
[dialogue/inventory.rs](crates/tale/src/dialogue/inventory.rs).
