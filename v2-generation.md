# v2 generation

A list of the problems v2 must solve and the answer to each. v1 is what we learn from: nothing is
copied from it. An answer is one of:

- **Decided**: agreed, and it holds until we change it here.
- **Proposed**: an idea on the table, not yet agreed.
- **Open**: no answer yet.

Rust comes after the system is proven to work on something small.

## Ground rules

Decided.

- Hardcoding is banned.
- Retries are banned.
- No big loops.
- Building goes through one proper system, never ad hoc code for one feature.
- The generator decides where things go. We author the vocabulary it works with, not placements.
- The system is extendable: a new feature is authored, it does not need generator code.
- The reference for what a sensible world looks like is the older top-down Zelda games, which are
  hand-crafted.

## Problems and answers

### 1. What is a world, such that its contents make sense?

In v1 a player met dead ends, empty grottos and chests dug into rock walls. Nothing in a world
existed for a reason.

**Open.** Proposed parts of an answer, taken from how the reference games are built:

- Terrain is the lock, not scenery: a cliff, river, boulder or thick wood stops the player until
  they have the ability that passes it. The world is regions joined by barriers.
- The player sees a lock before they have its key. A dead end is allowed when it is such a promise
  or holds a reward, never without a purpose.
- One idea per screen: a fight, a puzzle, a secret, a landmark or a passage. No screen is empty.
- Height is a few tiers with one-way drops, which make loops and shortcuts.
- A dungeon holds one new ability, teaches it, tests it, and then opens barriers outside.
- Each region has its own identity: its barriers, creatures and look.

### 2. What is the smallest set of primitives every feature is expressed in?

In v1 each feature was code that had to know about the other features, so a simple addition took
a day.

**Open.** Proposed vocabulary: region, barrier (with the ability that passes it, possibly
one-way), ability, screen role, reward. A chest, a cave or a waterfall is expressed in these and
has no code of its own.

### 3. Where does generation start?

**Decided (likely):** the base height map is generated first.

**Open:** how the progression relates to it. Proposed: the height map gives regions and natural
barriers, the barriers that exist become the locks, and the progression is derived by walking
outward from the start (place the next ability somewhere already reachable, then open what it
unlocks). This always succeeds, so it needs no retries. The cost is that the terrain decides how
many locks there are and where.

### 4. How is anything known to be correct?

In v1 correctness was found by looking at pictures, so every round showed new holes.

**Open.**

### 5. Sprite baking

Baking sprites is a good idea. The v1 implementation had holes in almost every round and no real
tests.

**Open.** Proposed: a tile's look depends only on its small neighbourhood, the set of possible
neighbourhoods is finite, and the build fails if any of them has no baked sprite.

### 6. How is the system proven before it grows?

In v1 the whole generator was built before the core idea was shown to work.

**Decided:** the idea is proven on something tiny first, and Rust comes after that.

**Open:** what the tiny thing is, and what counts as proof.
