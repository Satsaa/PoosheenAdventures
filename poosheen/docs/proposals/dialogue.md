# Dialogue for the people of a generated world

**Start with one question the player can ask back.** After a person asks for help, let the player ask about the oddest detail in the request. Let them come back with a better question after they have seen something. A player should be able to follow a whole errand by listening, remember who helped, and hear what happened afterwards.

This is a design proposal for the view-only epoch. The examples below are proposed writing or illustrative bindings, with existing dialogue identified where used. No gameplay, new world generation or save system is assumed.

## A conversation worth trying first

Use the existing *The other side of the hill* (`content/quests/other-side.ron`). It has one visit, a morning window and two ways to answer the same person. It needs no inventory, combat or shop. Call the bound hill “Long Brow” for this example.

| Moment | What the player sees |
|---|---|
| Meet the Toud | “I've been keeping an eye on this side of Long Brow. Who's minding the other one?” |
| **Why don't you go?** | “I tried. Got halfway up and looked back. Nobody here.” |
| **I'll have a look.** | “Go in the morning. I'd like to know who's there before lunch.” A single entry appears in the journal. **Maybe later** would leave the offer available. |
| Ask again before going | “How's the other side?” **Which hill?** and **When should I look?** give separate answers. The opening speech stays in the history. |
| Arrive at noon | “The light's gone flat. I'll try again in the morning.” The journal can show **05:00 to before 11:00**. No quest advance. |
| Look in the morning | The existing observation of another toad appears as narration. This is the first time we learn who is there. |
| Return | “Well? Is anybody on duty?” **Tell the truth**, **Describe a sea full of ships**, or **I'm still thinking**. The first two use the existing ending choices and their own Talk response. |
| Return another day, after choosing ships | “If the ships come this way, wake me up. Gently. I should like to look as if I was expecting them.” |

The ships are the player's story. They must never turn up in geography hints as a fact. The final callback is for the asker alone. The existing truthful ending has its own town gossip, which should still be overheard from a bystander.

**Minimal writing cost.** Keep the current `asks`, observed scene, choices, responses and thanks. The sample short opening shows a possible edit. Add just an optional question and answer, an active reminder and a personal callback to one ending. Give each a purpose such as a joke, a doubt or an admission. Keep precise directions in reusable factual replies. For most people one memorable line and one useful answer suffice.

## What already works

The inspected worktree has 38 quest files, nine ways of obtaining things in `content/means`, and 33 ambient line files. The missing connection is between what the player asks, the live step and what the person says in return.

- `crates/tale/src/say.rs` returns ranked `Said` values with claims and optional quest IDs. It deals out news, local rumours, personal lines and practical talk. `Play::person` in `play.rs` takes just two texts. Preserve that cheap inspector preview. Offer targeted questions through a separate query so a useful answer never depends on winning an ambient draw.
- `quests.rs` already expands `Get` recursively, chooses step dialogue and stores the right frame for every deed. `crates/tale/examples/tales.rs` already prints choices, step lines and thanks. These can become turns. `threads.rs` gives the graph inspector every ending, home locations and morning notes. Using that list for a journal would disclose surprises and send players to empty houses.
- `Story` remembers `since`, `settled` and `awaited`. `Tale::accept` adds event waits. An accepted quest without an event can leave this structure unchanged. `Tale::says` currently reoffers an unsettled quest. Use an explicit active record and distinguish offers from gossip before rendering. `Tale::settle` already records the outcome, closes waits and applies the ending's tags.

## How a turn works

Show the speaker's name, calling and a short line in the existing person card. Page long authored speeches at sentence breaks. No automatic advance. Below it give ordinary spoken replies, an optional **Ask about…** and a persistent way to leave. Show actual item names and coin amounts on exchanges. Keep the action that spends something separate from reading the next line. Tap, keyboard and controller should follow the same focus order, with Back closing the current question safely.

Choose the opening in this order. A relevant hand-in or pending reply comes first, then an active conversation, a new offer, local news and personal chatter. If several errands need this person, let the player select by title. A person with no quest can tell you about work, kin, a known place, or a rumour. Use the existing `voices` assignments. A rumour can name somebody to visit without starting their errand. Keep directions available to the player through the journal even if nobody nearby knows them.

Use specific questions. For *Red petals*, the parent might be asked **Has the child said anything?** “Yesterday I thought I heard my name. It was me saying it, to see if I still sounded like myself.” After the healer's existing explanation, offer **Have you ever picked one?** “No. You'll be the first person who can tell me if the picture's right.” This sets up the healer's existing surprise when given the flower. Neither question advances a deed. Each answer belongs to its speaker and phase.

For a literal visiting guest, use the same person query if they have a person identity. The current `notes::guests` also includes temporary event creatures. Give a speaking visitor an opt-in authored event greeting bound to that occurrence and place. Ordinary spawned animals need no conversation. An ephemeral speaker should never be the sole source of a necessary hint.

## Help that gets more specific only on request

Let players select **Where?**, **When?** or **What's in the way?** for the current subject, including a barrier they encountered outside a quest. Within that question, **A little more** deepens the answer. Reopening or waiting does nothing. **Show me** is an explicit final reveal. Recall the last level per subject and question, allow review, and recompute the answer if the world changed.

| Depth | Example answer, conditional on the facts below |
|---|---|
| A local clue | “Long Brow? Look past the river. You'll see the hill before you see a way up.” Use this only with sight and river evidence. Otherwise use a known regional name or site riddle. |
| A usable lead | “The hill lies east of town. Start at the north bridge.” The objective bearing and first travel direction can differ. |
| Specific help | “The low bridge is flooded. Take the north bridge instead.” Offer to mark **the near end of the open bridge**, with no line through unexplored country. |
| If the player lacks an ability | “That ringed stone moves if you pull it from a distance.” On request, “A hook will do it.” Then name a reachable source only if one is proven. The hook grants Grapple and the stone requires it in the current thing files. |

Each example depends on the generated terrain. Use a short factual fallback if a line's conditions fail. A different NPC can supply flavour without disclosing the next depth. A shopkeeper can speak about goods, a relative about a routine and a local about crossings. Keep outside knowledge in the journal as an observation. A distant stranger should not know precisely where the missing child is.

### How to choose a trustworthy answer

1. **Identify the current target.** Resolve the active expanded deed, including its own `q.frames[d.frame]`. For Talk, Give, Buy and Pay consult `whereabouts` using the current story. Prefer the next stable, awake meeting place when someone is walking. Use a doorstep or place name for directions into another area. Take and Beat have reserved spots. Go and Lead have places. Mend has a way. A reserved spot alone cannot certify that an object is visible there.
2. **Check the moment.** Use `calendar::between` for hours including midnight, and `calendar.next` at the deed's place with the same story. Intersect event, hours and availability. For *Letters by pond*, forecast the glimmer at the pond. The viewer's general event search may jump to another region. Suppress unverified dates, including the text formatter's “one day” fallback. Give useful advice even when no date is known. “Watch for the water lighting up from underneath.”
3. **Choose the right kind of direction.** `bind.rs` currently calculates bearings from a place and often uses the giver's home. Anchor spoken directions to the speaker's actual place or explicitly name the reference town. Store a named origin in journal directions. In one town, use the building or trade instead of “right here”. An interior's local tile coordinates cannot be subtracted from surface coordinates.
4. **For route hints, separate candidates from proof.** In `Facts.ways`, follow `ends` forward, backwards only if permitted by `drop`, test `Tale::open` at this time and evaluate `bar` against abilities actually held. Preserve All and Any. A deed's `needs` is any one. Prefer an open detour to sending somebody for equipment. Suppress unnamed, secret and unverified crossings in speech. A way with no endpoint cannot anchor a pin. Rank candidates deterministically by usability, known landmarks, travel cost and stable ID.
5. **Verify before giving a route or source.** Tale grounds are coarse. A bush can divide one, and `Way.from/to` can be nearby names. `Facts::apart` is straight-line distance. The generation walk assumes eventual access and uses a sample schedule. None proves the player can get there now. In a later traversal slice, ask the world for a directed path witness from the actual standing patch with current abilities, gates, events and available items. Reuse the finished-map proof in `crates/world/src/prove.rs` and graph solver, carrying patch and crossing identities across the boundary. The original solver start and automatic collection need adapting for a current-position query. For an equipment hint, verify that the source is accessible without the missing tool, still present, grants it, and enables useful progress. Check return or onward access across one-way drops. If any link is missing, give a bearing, opening hours or a fact about the observed obstacle. Withhold turn-by-turn claims.
6. **Keep evidence.** Preserve `Claim::Toward`, `Lies`, `Comes`, `Kin` and `Barred`. Add claims for a person's presence and a verified crossing with origin, time and state revision. Check every dynamic answer against the same snapshot. A journal quotation records who said it and when. A fresh request recalculates live advice.

## Small implementation boundary

- Extend the existing quest or step content with optional question pairs (speaker binding, question, answer), a reminder and an ending callback. Phase follows the containing record. Resolve bindings and validate `Text` with the existing loader. Keep authored lines in RON. Use a separate deterministic random fork for variants so adding banter cannot move a person or reroll a quest.
- In `tale`, project a pure `conversation(person, time, progress, topic)` into a speaker, line, evidence and labelled reply IDs. Give replies semantic actions such as Ask, Accept, Perform, Choose, MoreHelp and Leave. A separate transition validates an action against the snapshot, returning a new state and a response. Give the view an opaque reply ID and typed display data through `pact::stage`. The UI never infers an action from words or a row number.
- Beside `Story`, keep a sparse map keyed by quest ID with acceptance time, common or ending step index, chosen ending if any, and previous completion time. Keep heard replies, revealed subjects, hint depths and pending thanks separately. Scope IDs to the generated world and content fingerprint. Keep inventory and movement in their owning systems. Resolve quest-level text in frame zero and deed-level text in the expanded frame. A missing `d.says` is valid. Show the observed result or next task instead of inventing a quotation.
- Reading is pure. Accept exactly once. After a successful action, display the deed response from the speaker who performed it, or as scene narration. Show only the current `note`, with any relative direction anchored correctly. At the end of common deeds show eligible authored choices, including when the common list is empty. A sole end can proceed directly. Choosing a branch with deeds starts them. Settle once after they finish. Record the reward once and queue the end speech for `Ending.thanks` if that person is elsewhere. Do not silently add an unproven return trip. Let `later` feed existing gossip.
- For future play, revalidate actor, time, position, item, cost and step before any commitment. Apply exchange, progress and reward atomically. Reject repeated or stale inputs without charge. Refresh story-dependent schedule and event caches when state changes.

## Cases that change the design

| Situation | Expected behaviour |
|---|---|
| A clue or location is found early | Remember the observation. Credit a past action only when the exact target and conditions were witnessed and the deed permits it. Visiting the hill at noon never counts. A future confession cannot be heard early. |
| The player already owns a requested item | Allow a matching ordinary item if the author permits substitution. Preserve specific letters, crafted exchanges and story encounters. Never consume an item merely by opening dialogue. |
| A character is asleep or held elsewhere | Suppress ordinary conversation. In *Red petals*, administering the cure at the sleeping child's bed must remain possible. Show the child's response after delivery. In `king-of-the-cave.ron`, use the held location once revealed. |
| The event ends after acceptance | In *What the Quiet One lost*, the moon gates the offer and one specific hand-in. Searching for the ring and talking to the heir can continue. Retain the active subject. |
| A deadline passes | In *While it is hot*, warn before collecting the soup. Start the 2½ hours on collection. Propose a fresh serving from the cook after expiry, replacing the cold one without another reward. |
| A choice looks identical mechanically | In *One ham fewer* two answers are both Talk to the keeper. Identify them by ending ID, keep the 40-coin option distinct, and preserve the thief as the speaker of thanks on the cover story. |

## First deliverable and acceptance checks

Build a **read-only conversation preview** from the existing person card. Start with *The other side of the hill* when it binds naturally, plus a non-quest neighbour. Use the existing tale example for a transcript. Let the reviewer select a simulated time and observation in isolated preview state. Label these controls as simulation. Do not change the world clock, `Play.story`, cached notes or map. Ship questions, decline and return, morning advice, both endings, and one later callback. Keep route pins out until the traversal query can substantiate them.

Review both conversations at narrow and wide sizes, including a long generated name. Verify the journal never reveals the second toad before the observation. Check 04:59, 05:00, 10:59 and 11:00, a repeat click, leaving during a choice, and reopening after settlement. Then exercise *Red petals* for sleep and scoped forecasts, a nested trade for frame selection, and a closing bridge with a one-way alternative for route validation. Extend the existing claim checks in `crates/tale/tests/rules.rs` over real and sketch worlds. Compare world output with and without preview interaction. A reviewer should be able to explain whom they helped, where they went, why they went then, and what changed, without opening the all-knowing quest graph.
