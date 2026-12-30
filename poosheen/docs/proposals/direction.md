# Poosheen and the missing supper bell

**Give Poosheen a destination and show the first problem on the way there.** Let players wander as far as they like and still know what to do when they come back. Food can stay funny and useful. Somebody who heals after every hit should be able to finish the same adventure as somebody who never gets hit.

This is a proposal for the Rust world. Its current design covers generation and viewing. The story, controls, healing values and timings below are ideas to playtest.

## What the first ten minutes could feel like

The feast is ready. Everyone is sitting in front of an empty bowl. A little note pinned to the bell rope reads *“Borrowed for supper. Forgot where supper was.”* A trail of crumbs leads toward a bridge covered in thorns.

| Moment | What the player sees and does |
|---|---|
| First screen | The empty rope, the road and the first clue share a view. A cook calls out, “That’s our supper bell I can hear across the river. We’ve been eating breakfast for three days.” The long goal is **Bring home the supper bell**. |
| At the bridge | A cart of dishes stands off the road. A note on the cart reads *“Took the saber to clear the cave. Could somebody come and clear the cave?”* Underneath is a sketch of the cave mouth. **Find a blade in the cave.** A matching mark points down the correct path at the fork. |
| Inside the cave | A short encounter gives the player a reason to try food. A side passage shows a heart piece through a gap. The main passage leads to the thorn saber. Cutting a matching bramble opens a short way out where the player can see the bridge again. |
| Back at the bridge | **Cut the thorns at the bridge.** The player clears the crossing. On the far bank somebody is unpacking the dishes. They heard the bell from the next landmark. The first job is visibly done, with no trip back to the cook. |
| Later | The next leg might be following ringing echoes through ruins or opening a windblown mountain pass. At the generated final place, recover the bell and ring it. Offer an immediate ride home for the feast. Show the people helped along the way at the table, including an extra chair if Baddie learned to cook. |

Keep **one current instruction** beneath the long goal. Crossing the bridge early advances it. Finding the saber first skips the search. If the player wanders off, reopening the journal gives the last known landmark and the next useful turn. A side quest never replaces the instruction automatically. Give detours a visible promise such as a heart piece, a shortcut or a stranger with a good story. A player who misses every detour still gets a complete ending.

## How to get that from a generated world

The bridge and cave are an illustrative pairing. The generator already has most of the structure for other pairings.

1. **Find the destination.** In `crates/world/src/plan.rs`, `Plan::grow` opens territory in stages and `hide` assigns first, key and end roles. Bind the bell to the actual end delve. Give this story object its own identity so an ordinary brass bell bought in town cannot finish the game.
2. **Work back to the next useful action.** For the finished map, select a route that reaches the destination with permanent finds. Match an obstacle on it to a reachable source of the missing ability. Check the approach, pickup and onward trip against the finished geometry and current inventory. Prefer a short loop with the obstacle visible before the tool. A door can stand on old ground and still be the next obstacle. A single item can grant several abilities. Neither zone order nor counting entries in `Plan::keys` gives a reliable checklist.
3. **Show it in the opening view.** `crates/world/src/start.rs` already scores a 12 × 14 view for roads, buildings and landmarks. Give a clear view of the first useful route extra weight. If the obstacle is far away, show the first turn or the entrance leading to the find. Use a fixed sign or the note when no cook is available. If there is no intervening lock, point straight at the destination. Never regenerate the map to force a bridge.
4. **Keep the clue true.** Carry the selected place, find and crossing references into tale data. `crates/tale/src/facts.rs` already records places, ways, gifts and proof summaries. `content/lines/hurdle-way.ron` shows how people describe a crossing. Bind the clue to the selected route. Check the next walkable turn, since a compass bearing can point through a wall. Reconsider the route after a shortcut, pickup or closure. Keep secrets, purchases, random raids and time windows optional. The existing `content/quests/baddies-heart.ron` gives a lovely optional feast guest if its cooking ending occurs.

## Keep the belly, lose the errands

**Eating affects how Poosheen looks. Learning a trick affects where Poosheen can go.** A novice gets a visual record of a wild fight. They still have the same walking speed, dodge, hitbox, jump distance and door clearance.

- Pick up food to carry it. Press heal to eat. Try one heart per portion, two portions in reserve, and a visible round belly after the second portion in one encounter. Let it settle after the next encounter or at rest. Keep healing available while round. A limited supply already gives the player a reason to dodge. No hunger clock, forced dieting or penalty for missing a dodge.
- Use existing foods such as cheese, soup and cherry pie. Give edible items explicit healing data. Protect anything promised for a quest from quick heal. The existing small and fat forms in `content/models/poosheen.ron` give artists a starting point.
- Make the crumb biscuit and feast cake teach **Squeeze** and **Brace** permanently upon discovery. At a mouse hole, even a round Poosheen can tuck in and pop out the other side, then spring back to their previous shape. At a wind grille, dig in and lean into the gust. No inventory trip or second serving. An ordinary big lunch never bypasses a locked grille.
- For a room where weight matters, show the selected stance at the feet and give Brace a clear planted pose that looks different from a full belly. Allow deliberate, free changes among learned stances and plain. Healing never changes the plate underfoot. This follows `Item::grants` in `crates/content/src/defs.rs` and the puzzle machine’s `Become` actions in `crates/graph/src/puzzle/machine.rs`. The current cake and biscuit also say `Refills`. Spending a food portion must never spend the learned trick.

## First playable slice

Start with the blocked bridge, a short cave, the saber, a food detour and the first changed scene across the river. Stop at the next clue. For the current viewing phase, first inspect the opening, fork and return views together with the proposed instruction for each. Then make that short loop playable before expanding the story. Use a second example with a wind grille to test Brace on an empty stomach.

Check the finished route with no food, repeated healing, the tool found early and a skipped detour. Save and reload on the far side of a size obstacle with an empty bag. Verify both onward travel and a safe exit. Recheck the existing world proof and stuck-state checks alongside these play cases.

The main playtest question is simple. Pause at the first fork, after the pickup and after a detour. **Where are you going, and what will change when you get there?** If the player can answer and immediately pick a path, the world is giving them direction.
