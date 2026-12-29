//! What a file of the content says, in plain words. It goes by the fields alone: those that are listed here get a
//! better word than their own name, and any other shows under the name it has.

use super::Value;
use crate::about::capital;
use content::pages::{Node, Points};

/// How the value of a field is told.
#[derive(Clone, Copy)]
enum How {
    Plain,
    /// Of no use to a reader, or told elsewhere on the page.
    Hidden,
    /// So many of these.
    Unit(&'static str),
    /// Quarters of a heart.
    Hearts,
    /// 0 to 1, in words from none to all.
    Scale([&'static str; 4]),
    /// A chance of 0 to 1.
    Percent,
    /// Hours of the day.
    Clock,
    /// Only those of a list that count for more than this.
    Above(f32),
    /// Each word of it, however many and however deep.
    Every,
    /// Fields that lean to one side or the other of a middle: the field, less and more.
    Leans(f32, &'static [(&'static str, &'static str, &'static str)]),
}

const LITTLE: [&str; 4] = ["none", "a little", "some", "much"];

/// By the names of the field and those it lies in, the most exact first.
const FIELDS: &[(&str, &str, How)] = &[
    (
        "habitat.warm",
        "Warmth",
        How::Scale(["cold", "cool", "mild", "hot"]),
    ),
    (
        "habitat.wet",
        "Wetness",
        How::Scale(["dry", "rather dry", "damp", "wet"]),
    ),
    ("uses.bank", "Keeps from water", How::Unit("tiles")),
    ("uses.like", "Built where there is", How::Plain),
    (
        "dressings.alike",
        "Alike close together, at most",
        How::Plain,
    ),
    ("dressings.room", "Water for each", How::Unit("tiles")),
    ("habitat.on", "Grows on", How::Plain),
    ("habitat.never", "Never on", How::Plain),
    ("fits.at", "Stays", How::Percent),
    (
        "fits.apart",
        "From one to the next, at least",
        How::Unit("tiles"),
    ),
    ("fits.instead", "Elsewhere", How::Plain),
    ("light.color", "Light", How::Plain),
    ("light.reach", "Light reaches", How::Unit("tiles")),
    ("light.height", "", How::Hidden),
    ("light.power", "", How::Hidden),
    ("light.flicker", "", How::Hidden),
    ("light.dusk", "", How::Hidden),
    ("light.ends", "", How::Hidden),
    ("posts", "", How::Hidden),
    ("turns", "", How::Hidden),
    ("backed", "", How::Hidden),
    ("gathers", "", How::Hidden),
    ("dress", "", How::Hidden),
    // What it does and costs is told by the page: see `of_item`.
    ("item.grants", "", How::Hidden),
    ("item.does", "", How::Hidden),
    ("item.uses", "", How::Hidden),
    ("item.with", "", How::Hidden),
    ("item.reach", "", How::Hidden),
    ("item.speed", "", How::Hidden),
    ("item.strength", "", How::Hidden),
    ("item.worn", "Worn on", How::Plain),
    ("things.refills", "Gives back magic", How::Plain),
    ("things.like", "Stands where there is", How::Plain),
    ("arms.of", "Called", How::Plain),
    ("arms.reach", "Reach", How::Unit("tiles")),
    ("arms.speed", "Speed", How::Unit("a second")),
    ("arms.strength", "Strength", How::Hearts),
    ("arms.does", "Does", How::Plain),
    ("arms.uses", "Costs", How::Plain),
    ("arms.with", "Works with", How::Plain),
    ("traits.does", "Weapons with it", How::Plain),
    ("item.worth", "Worth", How::Plain),
    ("holds.takes", "Best for", How::Plain),
    ("holds.worth", "For what is", How::Plain),
    ("holds.shown", "Shows it to all", How::Plain),
    ("holds.locks", "Can be locked", How::Plain),
    ("holds.top", "", How::Hidden),
    ("holds.at", "Mostly found", How::Plain),
    ("holds.only", "Only found", How::Plain),
    ("holds.weight", "", How::Hidden),
    ("usual.any", "Often holds", How::Plain),
    ("usual.chance", "Not empty", How::Percent),
    ("usual.many", "", How::Hidden),
    ("gate.needs", "Needs", How::Plain),
    ("gate.stays", "Stays open", How::Plain),
    ("mechanism.on", "Set by", How::Plain),
    ("mechanism.does", "Does", How::Plain),
    ("mechanism.holds", "Then", How::Plain),
    ("mechanism.ordered", "In the right order", How::Plain),
    ("mechanism.likely", "", How::Hidden),
    ("actor.hours", "About by", How::Plain),
    ("actor.role", "", How::Hidden),
    ("ground.layers", "Ground", How::Plain),
    ("wall.layers", "Cliffs", How::Plain),
    ("liquid.speed", "Flows", How::Unit("tiles a second")),
    ("liquid.swimmable", "One can swim", How::Plain),
    ("liquid.darkens", "", How::Hidden),
    ("liquid.murk", "", How::Hidden),
    ("liquid.scum", "", How::Hidden),
    (
        "likes",
        "Likes it",
        How::Leans(
            0.0,
            &[
                ("warm", "cold", "warm"),
                ("wet", "dry", "wet"),
                ("high", "low", "high up"),
                ("rough", "level", "rugged"),
                ("shore", "inland", "by the shore"),
            ],
        ),
    ),
    (
        "shapes",
        "The land",
        How::Leans(
            1.0,
            &[
                ("hilliness", "gentle", "hilly"),
                ("water", "few lakes", "many lakes"),
                ("rivers", "few rivers", "many rivers"),
                ("depth", "shallow water", "deep water"),
                ("size", "small", "wide"),
                ("winding", "straight rivers", "winding rivers"),
            ],
        ),
    ),
    ("biomes.tint", "", How::Hidden),
    ("biomes.air", "In the air", How::Plain),
    ("materials.passes", "Runs over into", How::Plain),
    ("materials.bares", "Worn down to", How::Plain),
    ("materials.treads", "Trodden to", How::Plain),
    ("things.litter", "Drops around it", How::Plain),
    ("things.strays", "", How::Hidden),
    ("things.lit", "", How::Hidden),
    ("things.flips", "", How::Hidden),
    ("growths.gaps", "", How::Hidden),
    ("growths.kin", "And one of its own of these", How::Plain),
    ("things.nature", "Grown from", How::Plain),
    ("things.guises", "Also", How::Plain),
    ("growths.among", "Of those only", How::Plain),
    ("guises.way", "", How::Hidden),
    ("guises.sort", "", How::Hidden),
    ("guises.never", "", How::Hidden),
    ("guises.apart", "", How::Hidden),
    ("guises.called", "", How::Hidden),
    ("guises.dials", "", How::Hidden),
    ("guises.choices", "", How::Hidden),
    ("guises.thing", "", How::Hidden),
    ("guises.place", "", How::Hidden),
    ("guises.piece", "", How::Hidden),
    ("guises.wear", "", How::Hidden),
    ("models.places", "", How::Hidden),
    ("models.pieces", "", How::Hidden),
    ("models.wear", "", How::Hidden),
    ("natures.sort", "", How::Hidden),
    ("natures.dials", "", How::Hidden),
    ("natures.choices", "", How::Hidden),
    ("natures.called", "", How::Hidden),
    ("natures.thing", "", How::Hidden),
    ("natures.model", "", How::Hidden),
    ("models.strain", "", How::Hidden),
    ("plans.nouns", "Called", How::Plain),
    ("plans.fit.only", "Only", How::Plain),
    ("plans.fit.suits", "Most at home with", How::Above(1.0)),
    ("plans.fit.never", "Never with", How::Plain),
    ("plans.words", "", How::Hidden),
    ("plans.ways", "Lives as", How::Plain),
    ("plans.gaits", "Gets about by", How::Plain),
    ("plans.size", "", How::Hidden),
    ("crafts.fit.only", "Makes", How::Plain),
    ("crafts.fit.never", "Never with", How::Plain),
    ("crafts.words", "", How::Hidden),
    ("crafts.size", "", How::Hidden),
    ("crafts.front", "", How::Hidden),
    ("crafts.lies", "", How::Hidden),
    ("crafts.hold", "", How::Hidden),
    ("crafts.glint", "", How::Hidden),
    // Whom something goes with.
    ("fit.only", "Only with", How::Plain),
    ("fit.suits", "Most at home with", How::Above(1.0)),
    ("fit.needs", "Needs", How::Plain),
    ("fit.never", "Never with", How::Plain),
    ("ways.words", "Makes for", How::Plain),
    ("coats.words", "Makes for", How::Plain),
    ("hides.words", "Makes for", How::Plain),
    ("attacks.words", "Known as", How::Plain),
    ("features.words", "Makes for", How::Plain),
    ("kits.words", "Makes for", How::Plain),
    ("variants.words", "Makes for", How::Plain),
    ("showdowns.words", "Makes for", How::Plain),
    ("gaits.words", "Makes for", How::Plain),
    ("traits.words", "Makes for", How::Plain),
    ("leans", "Stands out by", How::Above(0.6)),
    // How creatures live, move and strike.
    ("ways.temper", "Behavior", How::Plain),
    ("senses.sight", "Sees", How::Unit("tiles")),
    ("senses.angle", "Sees around it", How::Unit("degrees")),
    ("senses.hearing", "Hears", How::Unit("tiles")),
    ("weakness.about", "Weakness", How::Plain),
    ("weakness.during", "Open to it in", How::Plain),
    ("weakness.at", "Weak spot", How::Plain),
    ("weakness.to", "What helps", How::Plain),
    ("ways.attacks", "Strikes in", How::Unit("ways")),
    ("ways.group", "Together", How::Unit("at a time")),
    ("ways.range", "Keeps away", How::Unit("tiles")),
    ("ways.speed", "Speed", How::Unit("times the usual")),
    ("variants.speed", "Speed", How::Unit("times the usual")),
    ("variants.threat", "", How::Hidden),
    ("variants.skins", "", How::Hidden),
    ("coats.base", "", How::Hidden),
    ("hides.base", "", How::Hidden),
    ("hides.skins", "", How::Hidden),
    ("habits.beats", "", How::Hidden),
    ("habits.between", "", How::Hidden),
    ("habits.ends", "", How::Hidden),
    ("prey.only", "Goes after", How::Plain),
    ("prey.never", "Never after", How::Plain),
    ("acts.clips", "Seen in", How::Plain),
    ("acts.layer", "", How::Hidden),
    ("acts.once", "", How::Hidden),
    ("acts.sunk", "", How::Hidden),
    ("gaits.sunk", "", How::Hidden),
    ("attacks.with", "Strikes with", How::Plain),
    ("attacks.strikes", "Strikes by", How::Plain),
    ("features.slot", "Place on the body", How::Plain),
    ("features.breaks", "Can be broken off", How::Plain),
    ("details.on", "Grows on", How::Plain),
    ("details.layer", "", How::Hidden),
    ("details.rows", "", How::Hidden),
    ("details.times", "", How::Hidden),
    ("details.round", "", How::Hidden),
    ("details.up", "", How::Hidden),
    ("details.lets", "", How::Hidden),
    ("details.both", "", How::Hidden),
    ("details.hangs", "", How::Hidden),
    ("details.dials", "", How::Hidden),
    ("zones.roles", "Parts", How::Plain),
    ("zones.layers", "Room for", How::Plain),
    ("zones.least", "", How::Hidden),
    ("zones.along", "", How::Hidden),
    ("zones.form", "", How::Hidden),
    ("zones.worn", "", How::Hidden),
    ("zones.clear", "", How::Hidden),
    ("showdowns.titles", "Called", How::Every),
    ("showdowns.phases", "How it goes", How::Plain),
    ("showdowns.tall", "Height", How::Unit("tiles")),
    ("showdowns.arena", "", How::Hidden),
    ("breeds.ranks", "", How::Hidden),
    ("breeds.mixed", "", How::Hidden),
    ("breeds.kits", "", How::Hidden),
    // What items are made of.
    ("stuffs.plays", "Used for", How::Plain),
    ("pieces.slot", "Part of an item", How::Plain),
    ("skin.polish", "", How::Hidden),
    ("skin.grain", "", How::Hidden),
    ("skin.bare", "", How::Hidden),
    ("skin.sheds", "", How::Hidden),
    ("traits.of", "For what is", How::Plain),
    // Places and what is in them.
    ("rooms.serves", "Serves for", How::Plain),
    ("rooms.at", "Mostly in", How::Plain),
    ("rooms.only", "Only in", How::Plain),
    ("rooms.cells", "", How::Hidden),
    ("rooms.outlines", "", How::Hidden),
    ("rooms.symmetric", "", How::Hidden),
    ("rooms.guard", "", How::Hidden),
    ("rooms.tension", "", How::Hidden),
    ("rooms.lit", "", How::Hidden),
    ("rooms.foes", "", How::Hidden),
    ("rooms.puts", "", How::Hidden),
    ("rooms.lay", "", How::Hidden),
    ("rooms.littered", "", How::Hidden),
    ("rooms.dark", "", How::Hidden),
    ("rooms.hollow", "", How::Hidden),
    ("rooms.pieces", "", How::Hidden),
    ("rooms.accent", "", How::Hidden),
    ("setpieces.serves", "Stands in a room for", How::Plain),
    ("setpieces.at", "Mostly in", How::Plain),
    ("setpieces.only", "Only in", How::Plain),
    ("setpieces.lay", "", How::Hidden),
    ("setpieces.key", "", How::Hidden),
    ("setpieces.place", "", How::Hidden),
    ("clusters.at", "Mostly in", How::Plain),
    ("clusters.only", "Only in", How::Plain),
    ("clusters.by", "Stands by", How::Plain),
    ("clusters.things", "Things", How::Plain),
    ("bed.of", "On", How::Plain),
    ("bed.deep", "", How::Hidden),
    ("bed.wide", "", How::Hidden),
    ("clusters.once", "", How::Hidden),
    ("households.at", "Mostly at", How::Plain),
    ("households.mess", "", How::Hidden),
    ("households.rooms", "", How::Hidden),
    ("places.rules", "Laid out by", How::Plain),
    ("places.cells", "", How::Hidden),
    ("places.symmetric", "", How::Hidden),
    ("places.grows", "", How::Hidden),
    ("places.rest", "", How::Hidden),
    ("places.shortcuts", "", How::Hidden),
    ("places.littered", "", How::Hidden),
    ("places.hollow", "", How::Hidden),
    ("places.puts", "", How::Hidden),
    ("places.found", "", How::Hidden),
    ("themes.of", "For", How::Plain),
    ("themes.at", "Mostly in", How::Plain),
    ("themes.dim", "", How::Hidden),
    ("themes.darkest", "", How::Hidden),
    ("themes.chasms", "", How::Hidden),
    ("themes.hollow", "", How::Hidden),
    ("themes.puts", "", How::Hidden),
    ("themes.patches", "", How::Hidden),
    ("ideas.of", "For", How::Plain),
    ("ideas.why", "What for", How::Plain),
    ("ideas.steps", "", How::Hidden),
    ("ideas.beats", "", How::Hidden),
    ("ideas.grounds", "", How::Hidden),
    ("fronts.of", "For", How::Plain),
    ("fronts.at", "Mostly at", How::Plain),
    ("fronts.beside", "Beside it", How::Plain),
    ("fronts.court", "", How::Hidden),
    ("growths.of", "Of", How::Plain),
    ("growths.at", "Mostly in", How::Plain),
    ("growths.only", "Only in", How::Plain),
    ("growths.never", "Never in", How::Plain),
    ("growths.near", "Near", How::Plain),
    ("growths.thick", "", How::Hidden),
    ("growths.stands", "", How::Hidden),
    ("blockages.of", "Made of", How::Plain),
    ("blockages.above", "Caught above it", How::Plain),
    ("blockages.banks", "On its banks", How::Plain),
    ("blockages.at", "Mostly in", How::Plain),
    ("blockages.only", "Only in", How::Plain),
    ("blockages.never", "Never in", How::Plain),
    ("blockages.often", "", How::Hidden),
    ("blockages.wide", "From bank to bank", How::Unit("tiles")),
    ("dressings.things", "Things", How::Plain),
    ("dressings.at", "Stands", How::Plain),
    ("dressings.suits", "Found where it is", How::Above(0.5)),
    ("dressings.every", "", How::Hidden),
    ("dressings.else", "", How::Hidden),
    ("dressings.care", "", How::Hidden),
    ("dressings.group", "", How::Hidden),
    ("dressings.rich", "", How::Hidden),
    ("plots.rows", "In it", How::Plain),
    ("plots.border", "Around it", How::Plain),
    ("plots.ground", "Ground", How::Plain),
    ("plots.wide", "", How::Hidden),
    ("plots.deep", "", How::Hidden),
    ("roads.wide", "Width", How::Unit("tiles")),
    ("uses.plans", "Shape", How::Plain),
    ("uses.home", "Room for", How::Unit("people")),
    ("uses.work", "Works there", How::Plain),
    ("uses.front", "In front of it", How::Plain),
    ("uses.wide", "", How::Hidden),
    ("uses.deep", "", How::Hidden),
    ("settlements.streets.main", "Main street", How::Plain),
    ("settlements.streets.side", "Side streets", How::Plain),
    ("settlements.builds", "Houses", How::Plain),
    ("settlements.homes", "", How::Hidden),
    ("settlements.apart", "", How::Hidden),
    ("squares", "Square", How::Plain),
    ("characters.of", "In", How::Plain),
    ("characters.wealth", "", How::Hidden),
    ("characters.care", "", How::Hidden),
    ("deck.material", "Made of", How::Plain),
    ("deck.build", "", How::Hidden),
    ("deck.uneven", "", How::Hidden),
    ("deck.thick", "", How::Hidden),
    ("rails.build", "", How::Hidden),
    ("rails.height", "", How::Hidden),
    ("rails.thick", "", How::Hidden),
    ("support.every", "", How::Hidden),
    ("support.down", "", How::Hidden),
    ("spans.ends", "", How::Hidden),
    ("spans.bow", "", How::Hidden),
    ("spans.sag", "", How::Hidden),
    ("spans.rise", "", How::Hidden),
    ("spans.open", "", How::Hidden),
    ("crossings.over", "Over", How::Plain),
    ("crossings.lay", "Made of", How::Plain),
    ("moods.over", "Seen", How::Plain),
    ("moods.keys", "", How::Hidden),
    ("moods.shade", "", How::Hidden),
    ("moods.kindles", "", How::Hidden),
    ("moods.veils", "", How::Hidden),
    ("moods.flashes", "", How::Hidden),
    ("moods.at", "Mostly in", How::Above(1.0)),
    ("tiers.at", "Most of all so far along the way", How::Percent),
    ("tiers.light", "Of its light, left", How::Percent),
    ("signs.shape", "", How::Hidden),
    ("magics.at", "Mostly in", How::Above(1.0)),
    ("magics.hums", "One hears", How::Plain),
    ("magics.script", "", How::Hidden),
    ("magics.veil", "", How::Hidden),
    ("magics.wakes", "", How::Hidden),
    ("magics.often", "", How::Hidden),
    ("magics.words", "", How::Hidden),
    ("climb_range", "", How::Hidden),
    ("moves.reach", "Reaches", How::Plain),
    // People, and what happens to them.
    ("lives.any", "Lives in", How::Plain),
    ("lives.never", "Never lives in", How::Plain),
    ("figures.pronoun", "", How::Hidden),
    ("sites.seen", "Told by", How::Plain),
    ("inscriptions.on", "Written on", How::Plain),
    ("inscriptions.find", "", How::Hidden),
    ("events.signs", "Signs of it", How::Plain),
    ("events.changes", "What changes", How::Plain),
    ("events.mood", "Its light", How::Plain),
    ("events.called", "", How::Hidden),
    ("lines.who.any", "Said by", How::Plain),
    ("lines.who.all", "Said by", How::Plain),
    ("lines.who.never", "Never by", How::Plain),
    ("lines.when", "When", How::Plain),
    ("lines.plain", "", How::Hidden),
    ("lines.find", "", How::Hidden),
    ("names.breeds", "For", How::Plain),
    ("names.she", "For her", How::Every),
    ("names.he", "For him", How::Every),
    ("names.any", "For anybody", How::Every),
    ("names.family", "Family names from", How::Every),
    ("wordbooks.of", "For", How::Plain),
    ("wordbooks.words", "Words in it", How::Every),
    ("wordbooks.forms", "", How::Hidden),
    ("wordbooks.at", "", How::Hidden),
    ("quests.find", "", How::Hidden),
    ("quests.steps", "", How::Hidden),
    ("quests.ends", "", How::Hidden),
    ("means.gives.any", "Gives one of", How::Plain),
    ("means.find", "", How::Hidden),
    ("means.steps", "", How::Hidden),
    ("rewards.coins", "Coins", How::Plain),
    ("rewards.things.any", "One of", How::Plain),
    ("rewards.things.never", "Never", How::Plain),
    ("rewards.from.any", "From", How::Plain),
    ("rewards.from.never", "Never from", How::Plain),
    ("rewards.effort", "", How::Hidden),
    ("rewards.thing", "", How::Hidden),
    ("rules.find", "", How::Hidden),
    ("rules.then", "", How::Hidden),
    ("rules.minds", "", How::Hidden),
    ("twists.find", "", How::Hidden),
    ("dials.under", "Found under", How::Plain),
    ("dials.choices", "Choices", How::Every),
    ("dials.usual", "Usually", How::Plain),
    ("dials.turns", "", How::Hidden),
    ("dials.icon", "", How::Hidden),
    // How bits fly and blows land is seen better than read.
    ("particles.starts", "Begins", How::Unit("tiles up")),
    ("particles.spread", "Within", How::Unit("tiles")),
    ("particles.moves", "", How::Hidden),
    ("particles.varies", "", How::Hidden),
    ("particles.gathers", "", How::Hidden),
    ("particles.strays", "", How::Hidden),
    ("particles.turns", "", How::Hidden),
    ("particles.tones", "", How::Hidden),
    ("particles.brought", "", How::Hidden),
    // How a body is built and moves.
    ("sketch", "", How::Hidden),
    ("joined", "", How::Hidden),
    ("above", "", How::Hidden),
    ("plans.things", "", How::Hidden),
    ("adds", "", How::Hidden),
    ("tracks", "", How::Hidden),
    ("shot", "", How::Hidden),
    ("shut", "", How::Hidden),
    ("models.bones", "", How::Hidden),
    ("models.parts", "", How::Hidden),
    ("models.clips", "", How::Hidden),
    ("models.grip", "", How::Hidden),
    ("models.signs", "", How::Hidden),
    ("models.marks", "", How::Hidden),
    ("models.states", "", How::Hidden),
    ("models.front", "", How::Hidden),
    ("models.underside", "", How::Hidden),
    ("models.views", "", How::Hidden),
    ("acts.seconds", "", How::Hidden),
    ("acts.frames", "", How::Hidden),
    ("gaits.seconds", "", How::Hidden),
    ("gaits.frames", "", How::Hidden),
    ("gaits.pace", "", How::Hidden),
    ("gaits.stride", "", How::Hidden),
    ("gaits.stands", "", How::Hidden),
    ("gaits.lift", "", How::Hidden),
    ("settlements.streets.order", "", How::Hidden),
    ("settlements.streets.close", "", How::Hidden),
    ("attacks.frames", "", How::Hidden),
    ("attacks.seconds", "Takes", How::Unit("seconds")),
    ("attacks.hurts", "Hurts", How::Hearts),
    ("attacks.rests", "Then rests", How::Unit("seconds")),
    ("shells.plinth", "Foot of the walls", How::Plain),
    ("shells.sign", "", How::Hidden),
    ("frame.braces", "", How::Hidden),
    ("frame.ground_too", "", How::Hidden),
    ("frame.material", "Frame", How::Plain),
    ("roof.forms", "Roof shape", How::Plain),
    ("roof.materials", "Roof", How::Plain),
    ("roof.pitch", "", How::Hidden),
    ("roof.overhang", "", How::Hidden),
    ("windows.size", "", How::Hidden),
    ("windows.bars", "", How::Hidden),
    ("windows.share", "", How::Hidden),
    ("windows.leaf", "", How::Hidden),
    ("windows.head", "Windows", How::Plain),
    ("windows.lit", "", How::Hidden),
    ("windows.glass", "", How::Hidden),
    ("windows.shutters", "Shutters", How::Plain),
    ("windows.boxes", "Flower boxes", How::Plain),
    ("door.head", "Door", How::Plain),
    ("door.ramp", "", How::Hidden),
    ("door.knob", "", How::Hidden),
    ("scenes.lay", "", How::Hidden),
    ("scenes.lays", "", How::Hidden),
    ("scenes.grown", "", How::Hidden),
    ("scenes.again", "", How::Hidden),
    ("scenes.story", "", How::Hidden),
    ("scenes.decay", "", How::Hidden),
    ("scenes.keepsakes", "Found nowhere else", How::Plain),
    ("gate.doors", "", How::Hidden),
    ("fronts.flanked", "", How::Hidden),
    ("fronts.flanks", "Beside it", How::Plain),
    ("scenes.often", "", How::Hidden),
    ("scenes.key", "Made of", How::Plain),
    ("twists.then", "", How::Hidden),
    ("twists.level", "", How::Hidden),
    ("breeds.fit", "", How::Hidden),
    ("breeds.leans", "", How::Hidden),
    ("lives", "Lives in", How::Plain),
    ("drops", "Drops", How::Plain),
    ("solid", "In the way", How::Plain),
    ("low", "Knee-high", How::Plain),
    ("looks_out", "Looks outside", How::Plain),
    ("holds", "Holds something", How::Plain),
    ("span", "Built as", How::Plain),
    ("size", "Size", How::Plain),
    ("aim", "Reaches", How::Unit("tiles")),
    ("throws", "Throws", How::Unit("tiles")),
    ("body", "Weighs", How::Plain),
    ("moves", "Moves", How::Plain),
    ("ramp", "Colors", How::Plain),
    ("cliff", "Cliffs", How::Plain),
    ("bank", "Bank", How::Unit("tiles")),
    ("shine", "Shine", How::Scale(LITTLE)),
    ("glow", "Glow", How::Scale(LITTLE)),
    ("glows", "Glow", How::Scale(LITTLE)),
    ("puddles", "Puddles", How::Scale(LITTLE)),
    ("wets", "Wets the ground", How::Scale(LITTLE)),
    ("whitens", "Snow", How::Scale(LITTLE)),
    ("words", "Names begin with", How::Plain),
    ("life", "Lasts", How::Unit("seconds")),
    ("from", "Comes from", How::Plain),
    ("chance", "Chance a day", How::Percent),
    ("starts", "Begins", How::Clock),
    ("lasts", "Lasts", How::Unit("hours")),
    ("hours", "Hours", How::Clock),
    ("calls", "Brings about", How::Plain),
    ("brings", "Brings", How::Plain),
    ("storey", "Floors", How::Unit("tiles high")),
    ("places.up", "Goes up, not down", How::Percent),
    ("places.stairs", "Rooms on other floors", How::Percent),
    ("places.climbs", "Between floors", How::Plain),
    ("shells.climbs", "Between floors", How::Plain),
    ("rooms.climbs", "Reached by", How::Above(1.0)),
    ("wears", "Wears", How::Plain),
    ("sells", "Sells", How::Plain),
    ("wants", "Wants", How::Plain),
    ("works", "Works at", How::Plain),
    ("round", "The day", How::Plain),
    // Told by the page itself, or only of use to the program.
    ("name", "", How::Hidden),
    ("names", "", How::Hidden),
    ("about", "", How::Hidden),
    ("models", "", How::Hidden),
    ("weight", "", How::Hidden),
    ("covers", "", How::Hidden),
    ("ragged", "", How::Hidden),
    ("fades", "", How::Hidden),
    ("rank", "", How::Hidden),
    ("many", "", How::Hidden),
    ("alone", "", How::Hidden),
];

/// Better words for choices.
const CHOICES: &[(&str, &str)] = &[
    ("Some", ""),
    ("Can", ""),
    ("Spend", ""),
    ("All", ""),
    ("Any", "any of"),
    ("Refills", "used up, and found again and again"),
    ("Magic", "magic"),
    ("Breaks", "uses, then it breaks"),
    ("Spends", ""),
    ("Once", "used up for good"),
    ("Across", "across a gap"),
    ("Up", "up a wall"),
    ("Wall", "in a wall"),
    ("Liquid", "on water"),
    ("While", "falls back at once"),
    ("For", "falls back after seconds:"),
    ("Flips", "back and forth"),
    ("Stays", "stays so"),
    ("Weight", "weight"),
    ("Shot", "a hit from afar"),
    ("Lit", "a beam of light"),
    ("Cleared", "beating all foes"),
    ("Sky", "under the open sky"),
    ("Under", "below the ground"),
    ("Things", ""),
    ("Within", "in places of its own"),
    ("Event", "while something happens"),
    ("Mark", ""),
];

/// What an entry of a folder is and where it counts, for who meets one for the first time. A folder without a line
/// here is told by its files alone.
const MEANS: &[(&str, &str)] = &[
    (
        "ways",
        "A way of life is what a creature does with its days: how it behaves, what it notices, how it strikes and what helps against it. Every creature has one.",
    ),
    (
        "habits",
        "A habit is what a creature does while nobody bothers it. Those it suits take turns at it.",
    ),
    ("gaits", "How a body gets from one place to another."),
    (
        "acts",
        "Something a body does by itself, or as part of something else it does.",
    ),
    (
        "attacks",
        "A way to strike. A creature knows those that its body and its way of life allow.",
    ),
    (
        "features",
        "A part that a body may have or not. What suits a creature is chosen for its species, and all of them have it.",
    ),
    (
        "details",
        "Small things that cover a part of a large body, so that the great look finer than the small.",
    ),
    ("zones", "A part of a body that details can grow on."),
    ("coats", "The colors a creature can have."),
    ("hides", "What covers a creature: fur, scales, stone."),
    (
        "kits",
        "What somebody wears and carries, all of it together.",
    ),
    (
        "variants",
        "Something that can have happened to any creature it suits, and changes how it looks and fights.",
    ),
    (
        "showdowns",
        "How a fight with a boss goes, from its first blow to its last.",
    ),
    (
        "breeds",
        "Creatures of one kind, which look alike and differ as neighbors do.",
    ),
    (
        "arms",
        "A sort of weapon. Every weapon is of one, and has its reach and speed from it.",
    ),
    (
        "traits",
        "Something an item can be besides what it is. Its name and its looks tell of it.",
    ),
    ("stuffs", "What parts of items are made of."),
    (
        "pieces",
        "A part of an item. Items of one sort differ by their parts.",
    ),
    (
        "abilities",
        "Something one can do. Many ways are closed to who cannot.",
    ),
    ("moves", "How somebody gets about in one leap or step."),
    (
        "magics",
        "A magic of its own, with its own colors, signs and places.",
    ),
    (
        "signs",
        "A sign that stones, doors and switches bear. Those with the same one belong together.",
    ),
    ("ramps", "A color from its darkest shade to its lightest."),
    ("materials", "What the ground and walls are made of."),
    ("models", "The shape that something is drawn from."),
    ("particles", "What flies, falls or drifts through the air."),
    (
        "moods",
        "The light in a place or at an hour, and what it brings into the air.",
    ),
    (
        "biomes",
        "A sort of country, with its own ground, plants and creatures.",
    ),
    (
        "growths",
        "Plants and stones that grow together where the ground suits them.",
    ),
    (
        "scenes",
        "Something to come upon out in the country, set down as a whole.",
    ),
    ("crossings", "A way over a gap, a wall or water."),
    (
        "blockages",
        "What lies across a river from one bank to the other.",
    ),
    ("spans", "What bridges and stairs are built as."),
    (
        "settlements",
        "A sort of settlement: which houses, streets and squares it has.",
    ),
    (
        "characters",
        "What makes one village unlike the next. Some settlements have one.",
    ),
    (
        "shells",
        "How houses are built: walls, roof, windows and doors.",
    ),
    ("uses", "What a house is for."),
    (
        "plots",
        "A piece of land beside the houses that is used for something.",
    ),
    ("roads", "A sort of road or street."),
    (
        "dressings",
        "What people put along streets, squares and houses.",
    ),
    (
        "fronts",
        "How the way into a place below looks from outside.",
    ),
    (
        "places",
        "A sort of place to go into, and how it is laid out.",
    ),
    ("themes", "What a place below is built of and lit by."),
    (
        "tiers",
        "How hard places are, by how late one can get there. The harder, the darker, mostly: what they are built of, their light and who lives there lean that way, and any of them may be otherwise.",
    ),
    ("rooms", "A sort of room in places below and houses."),
    ("clusters", "Things that lie together in caves and rooms."),
    (
        "setpieces",
        "Things set up together, always in the same way, to tell of who was here.",
    ),
    (
        "households",
        "Who lives in a house, told by what lies about in it.",
    ),
    (
        "ideas",
        "What a place below is about, from its door to its end.",
    ),
    (
        "twists",
        "A sort of puzzle. No two rooms with it are the same.",
    ),
    (
        "trades",
        "What somebody does for a living, and how the day goes with it.",
    ),
    (
        "figures",
        "Somebody out of the ordinary. Few worlds have all of them.",
    ),
    (
        "sites",
        "A sort of place that people speak of, send others to and meet at.",
    ),
    ("inscriptions", "What can be read on stones and signs."),
    (
        "events",
        "Something that happens in the world now and then. It can be seen coming.",
    ),
    (
        "quests",
        "Something people ask for. Who asks and where it leads is another each time.",
    ),
    (
        "means",
        "A way to come by something that somebody else asks for. Quests are made longer by it.",
    ),
    (
        "rewards",
        "What people give for help. The more it was, the more they give.",
    ),
    (
        "lines",
        "What people say when they are spoken to and have nothing else on their mind.",
    ),
    (
        "names",
        "Where people have their names from, and those of their families.",
    ),
    (
        "wordbooks",
        "Words that places are named with. Every name on the map is put together from them.",
    ),
    (
        "rules",
        "One step in laying out a place below: it adds a detour, a lock, a secret. Places are made by many of them, one after the other.",
    ),
    (
        "dials",
        "Something one can choose before a world is made. The same choices and the same number always give the same world.",
    ),
];

/// What the entries of a folder are, or nothing if nobody has said.
pub fn means(folder: &str) -> &'static str {
    MEANS.iter().find(|m| m.0 == folder).map_or("", |m| m.1)
}

/// Names as files and programs write them, for people: `key-block`, `HeavyBody`.
pub fn plain(name: &str) -> String {
    let mut out = String::new();
    let mut before = ' ';
    for c in name.chars() {
        match c {
            '-' | '_' => out.push(' '),
            c if c.is_uppercase() && before.is_lowercase() => {
                out.push(' ');
                out.extend(c.to_lowercase());
            }
            c => out.push(c),
        }
        before = c;
    }
    out
}

/// What a look is called beside its number, if that tells more than the name of its entry does. Grown looks have only
/// a number.
pub fn look(name: &str, entry: &str) -> String {
    if name.starts_with('~') {
        return String::new();
    }
    let name = plain(name);
    let name = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ');
    let rest = match name.get(..entry.len()) {
        Some(same) if same.eq_ignore_ascii_case(entry) => &name[entry.len()..],
        _ => return capital(name),
    };
    if rest.is_empty() || rest.starts_with(' ') {
        capital(rest.trim_start())
    } else {
        capital(name)
    }
}

/// So many quarters of a heart, as people say it: `½ heart`, `1½ hearts`.
pub fn hearts(quarters: f32) -> String {
    let all = quarters.max(0.0).round() as u32;
    let part = ["", "¼", "½", "¾"][all as usize % 4];
    match (all / 4, part) {
        (0, "") => "nothing".to_owned(),
        (0, part) => format!("{part} heart"),
        (1, "") => "1 heart".to_owned(),
        (whole, part) => format!("{whole}{part} hearts"),
    }
}

fn number(v: f32) -> String {
    let v = (v * 100.0).round() / 100.0;
    format!("{v}")
}

/// Something somebody says rather than a word for something.
fn prose(s: &str) -> bool {
    s.contains(' ') && (s.ends_with(['.', '!', '?', '…', '\'', ')']) || s.len() > 40)
}

fn numeric(n: &Node) -> Option<f32> {
    match n {
        Node::Word(w) if !w.starts_with("0x") => w.replace('_', "").parse().ok(),
        _ => None,
    }
}

/// What the field of a file says, and what is said by people in it.
#[derive(Default)]
pub struct Told {
    pub rows: Vec<(String, Vec<Value>)>,
    pub says: Vec<String>,
}

/// Knows where words lead to: the entry of a name in a folder, and whether a word is a tag somebody carries.
pub trait Leads {
    fn entry(&self, folder: &str, name: &str) -> Option<(String, String)>;
    fn tag(&self, word: &str) -> bool;
}

/// Tells a file of a folder.
pub fn tell(node: &Node, folder: &str, leads: &dyn Leads) -> Told {
    let mut out = Told::default();
    rows(node, &mut vec![folder], leads, &mut out);
    out
}

fn known(path: &[&str]) -> Option<&'static (&'static str, &'static str, How)> {
    let full = path.join(".");
    FIELDS
        .iter()
        .find(|(f, ..)| full == *f || full.strip_suffix(f).is_some_and(|p| p.ends_with('.')))
}

/// What a field is called that has no better word: with the one it lies in, as "size" alone could be that of anything.
fn own_label(path: &[&str]) -> String {
    let inner = path.get(1..).unwrap_or_default();
    let last = &inner[inner.len().saturating_sub(2)..];
    let words: Vec<String> = last.iter().map(|w| plain(w).to_lowercase()).collect();
    capital(&words.join(" "))
}

fn rows<'a>(node: &'a Node, path: &mut Vec<&'a str>, leads: &dyn Leads, out: &mut Told) {
    let Node::Fields(fields) = node else { return };
    for (name, value) in fields {
        path.push(name);
        let (label, how) =
            known(path).map_or_else(|| (own_label(path), How::Plain), |k| (k.1.to_owned(), k.2));
        let inner = match value {
            Node::Named(some, n) if some == "Some" => n,
            n => n,
        };
        match (inner, how) {
            (_, How::Hidden) => {}
            (n, How::Every) => {
                let mut all = Vec::new();
                each(n, &mut all);
                add(out, label, all.into_iter().map(|w| vec![word(w)]).collect());
            }
            (Node::Fields(own), How::Leans(middle, sides)) => {
                let leans = sides.iter().filter_map(|(f, less, more)| {
                    let v = own.iter().find(|o| o.0 == *f).and_then(|o| numeric(&o.1))?;
                    let by = v - middle;
                    (by.abs() >= 0.15).then(|| vec![word(if by < 0.0 { less } else { more })])
                });
                add(out, label, leans.collect());
            }
            (Node::Fields(_), _) => rows(inner, path, leads, out),
            (Node::List(all), How::Above(least)) => {
                let much = |n: &Node| match n {
                    Node::Row(r) => r.last().and_then(numeric).is_none_or(|v| v > least),
                    _ => true,
                };
                let kept = all.iter().filter(|n| much(n)).cloned().collect();
                add(out, label, items(&Node::List(kept), leads));
            }
            (Node::List(all), _)
                if !all.is_empty() && all.iter().all(|n| n.text().is_some_and(prose)) =>
            {
                let said = all.iter().filter_map(Node::text);
                out.says
                    .extend(said.filter(|s| !s.contains('{')).map(str::to_owned));
            }
            (n, how) => add(out, label, value_of(n, how, leads)),
        }
        path.pop();
    }
}

/// All that is written in it, each once.
fn each<'a>(n: &'a Node, out: &mut Vec<&'a str>) {
    match n {
        Node::Text(t, _) if !out.contains(&&t[..]) => out.push(t),
        Node::List(all) | Node::Row(all) => all.iter().for_each(|n| each(n, out)),
        Node::Fields(all) => all.iter().for_each(|(_, n)| each(n, out)),
        Node::Pairs(all) => all.iter().for_each(|(_, n)| each(n, out)),
        Node::Named(_, n) => each(n, out),
        Node::Text(..) | Node::Word(_) => {}
    }
}

fn add(out: &mut Told, label: String, values: Vec<Value>) {
    if values.is_empty() {
        return;
    }
    match out.rows.iter_mut().find(|r| r.0 == label) {
        Some(row) => row.1.extend(values),
        None => out.rows.push((label, values)),
    }
}

fn word(s: &str) -> (String, String) {
    (s.to_owned(), String::new())
}

fn value_of(n: &Node, how: How, leads: &dyn Leads) -> Vec<Value> {
    let numbers: Option<Vec<f32>> = match n {
        Node::Row(all) => all.iter().map(numeric).collect(),
        n => numeric(n).map(|v| vec![v]),
    };
    let Some(numbers) = numbers.filter(|n| !n.is_empty()) else {
        return items(n, leads);
    };
    let join = |tell: &dyn Fn(f32) -> String| {
        let mut all: Vec<String> = numbers.iter().map(|v| tell(*v)).collect();
        all.dedup();
        all.join(if all.len() == 2 { " to " } else { ", " })
    };
    let text = match how {
        How::Unit(u) => format!("{} {u}", join(&number)),
        How::Hearts => join(&hearts),
        How::Percent => join(&|v| format!("{}%", number(v * 100.0))),
        How::Scale(words) => join(&|v| words[((v * 3.99) as usize).min(3)].to_owned()),
        How::Clock => join(&|v| {
            let minutes = (v.rem_euclid(24.0) * 60.0).round() as u32;
            format!("{:02}:{:02}", minutes / 60, minutes % 60)
        }),
        _ if numbers.len() == 2 && matches!(n, Node::Row(_)) => {
            format!("{} × {}", number(numbers[0]), number(numbers[1]))
        }
        _ => numbers
            .iter()
            .map(|v| number(*v))
            .collect::<Vec<_>>()
            .join(", "),
    };
    vec![vec![word(&text)]]
}

/// More than so many of what leads nowhere are only counted.
const MOST: usize = 14;

/// The values something is made of, each a few words that belong together.
fn items(n: &Node, leads: &dyn Leads) -> Vec<Value> {
    match n {
        Node::List(all) | Node::Row(all) => {
            let mut all: Vec<&Node> = all.iter().collect();
            // What stands beside a name is mostly how much of it there is.
            let share = |n: &Node| match n {
                Node::Row(r) => r.last().and_then(numeric),
                _ => None,
            };
            if all.iter().all(|n| share(n).is_some()) {
                all.sort_by(|a, b| share(b).unwrap_or(0.0).total_cmp(&share(a).unwrap_or(0.0)));
            }
            let mut out: Vec<Value> = Vec::new();
            for v in all.into_iter().filter_map(|n| one(n, leads)) {
                if !out.contains(&v) {
                    out.push(v);
                }
            }
            if out.len() > MOST && out.iter().all(|v| v.iter().all(|b| b.1.is_empty())) {
                return vec![vec![word(&out.len().to_string())]];
            }
            out
        }
        Node::Named(name, inner) if CHOICES.iter().any(|c| c.0 == name && c.1.is_empty()) => {
            match &**inner {
                Node::Fields(_) => one(inner, leads).into_iter().collect(),
                inner => items(inner, leads),
            }
        }
        n => one(n, leads).into_iter().collect(),
    }
}

fn choice(name: &str) -> String {
    let known = CHOICES.iter().find(|c| c.0 == name);
    known.map_or_else(|| plain(name).to_lowercase(), |c| c.1.to_owned())
}

/// The few words that stand for a value in a line of others.
fn one(n: &Node, leads: &dyn Leads) -> Option<Value> {
    match n {
        Node::Word(w) => {
            if let Some(hex) = w.strip_prefix("0x") {
                return Some(vec![(String::new(), format!("0x{hex:0>6}"))]);
            }
            Some(vec![match w.as_str() {
                "true" => word("yes"),
                "false" => word("no"),
                w if w.starts_with(|c: char| c.is_ascii_digit() || c == '-') => word(w),
                "None" => return None,
                w => word(&choice(w)),
            }])
        }
        Node::Text(t, points) => Some(vec![match points {
            Some(Points::At(folder)) => {
                let (id, name) = leads.entry(folder, t)?;
                (name, id)
            }
            Some(Points::Wants | Points::Carries) => (plain(t), format!("#{t}")),
            None if leads.tag(t) => (plain(t), format!("#{t}")),
            None if t.contains(' ') => word(t),
            None => word(&plain(t)),
        }]),
        Node::List(_) => {
            let all: Vec<_> = items(n, leads).into_iter().flatten().collect();
            (!all.is_empty()).then_some(all)
        }
        // The first of them says what it is, the rest how.
        Node::Row(all) if all.iter().any(|n| numeric(n).is_some()) => {
            let said = all.iter().filter(|n| numeric(n).is_none());
            said.into_iter().find_map(|n| one(n, leads))
        }
        Node::Row(all) => {
            let mut all: Value = all.iter().filter_map(|n| one(n, leads)).flatten().collect();
            all.truncate(4);
            (!all.is_empty()).then_some(all)
        }
        Node::Fields(all) => {
            const SAYS: [&str; 7] = ["name", "names", "what", "does", "event", "word", "seen"];
            let own = SAYS.iter().find_map(|s| n.field(s));
            own.into_iter()
                .chain(all.iter().map(|f| &f.1).filter(|n| numeric(n).is_none()))
                .find_map(|n| one(n, leads))
                .map(|mut v| {
                    v.truncate(3);
                    v
                })
        }
        Node::Pairs(all) => {
            let all: Vec<_> = all
                .iter()
                .filter_map(|(_, v)| one(v, leads))
                .flatten()
                .collect();
            (!all.is_empty()).then_some(all)
        }
        Node::Named(name, inner) => {
            let mut out = vec![word(&choice(name))];
            out.retain(|w| !w.0.is_empty());
            if let Some(n) = numeric(inner) {
                out.push(word(&number(n)));
            } else {
                out.extend(one(inner, leads).unwrap_or_default());
            }
            (!out.is_empty()).then_some(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Nowhere;
    impl Leads for Nowhere {
        fn entry(&self, folder: &str, name: &str) -> Option<(String, String)> {
            Some((format!("{folder}/{name}"), name.to_owned()))
        }
        fn tag(&self, word: &str) -> bool {
            word == "wet"
        }
    }

    fn told(text: &str) -> Told {
        tell(&Node::read(text, &[]).unwrap(), "things", &Nowhere)
    }

    fn row(t: &Told, label: &str) -> String {
        let row = t.rows.iter().find(|r| r.0 == label);
        let words = |v: &Value| v.iter().map(|b| b.0.clone()).collect::<Vec<_>>().join(" ");
        row.map_or_else(String::new, |r| {
            r.1.iter().map(words).collect::<Vec<_>>().join(", ")
        })
    }

    #[test]
    fn a_field_nobody_has_heard_of_shows_under_its_own_name() {
        let t = told("(name: \"X\", bounce_height: 2.5, moodSwings: [Some(\"wet\"), Often])");
        assert_eq!(row(&t, "Bounce height"), "2.5");
        assert_eq!(row(&t, "Mood swings"), "wet, often");
        assert_eq!(t.rows[1].1[0][0].1, "#wet");
    }

    #[test]
    fn a_book_of_names_tells_them_all() {
        let of = |text: &str| tell(&Node::read(text, &[]).unwrap(), "names", &Nowhere);
        let many: Vec<String> = (0..40).map(|i| format!("\"N{i}\"")).collect();
        let t = of(&format!("(she: [{}])", many.join(", ")));
        assert_eq!(t.rows[0].1.len(), 40);
        let t = of("(family: ([\"Moon\", \"Sun\"], [\"paw\", \"Sun\"]))");
        assert_eq!(row(&t, "Family names from"), "Moon, Sun, paw");
    }

    #[test]
    fn numbers_have_their_units() {
        let t = told(
            "(light: (color: 0xffc070, reach: 5), starts: (20, 20.5), habitat: (warm: (0, 1)), likes: (warm: 0.5, wet: -0.7))",
        );
        assert_eq!(row(&t, "Light reaches"), "5 tiles");
        assert_eq!(row(&t, "Begins"), "20:00 to 20:30");
        assert_eq!(row(&t, "Warmth"), "cold to hot");
        assert_eq!(row(&t, "Likes it"), "warm, dry");
        assert_eq!(t.rows[0].1[0][0].1, "0xffc070");
    }

    #[test]
    fn strength_is_told_in_hearts() {
        let told: Vec<String> = [0.0, 1.0, 2.0, 4.0, 6.0, 8.0, 11.0].map(hearts).into();
        let plain = "nothing, ¼ heart, ½ heart, 1 heart, 1½ hearts, 2 hearts, 2¾ hearts";
        assert_eq!(told.join(", "), plain);
    }

    #[test]
    fn looks_have_names_for_people_or_none() {
        assert_eq!(look("~ice arrows 00", "Ice arrows"), "");
        assert_eq!(look("bed-moss", "Bed"), "Moss");
        assert_eq!(look("bed", "Bed"), "");
        assert_eq!(look("bedroll-2", "Bed"), "Bedroll");
        assert_eq!(look("gaunt snow pine", "Snow pine"), "Gaunt snow pine");
        assert_eq!(look("in a row", "Fence"), "In a row");
    }

    #[test]
    fn what_people_say_is_kept_apart() {
        let t = told("(says: [\"Go home.\", \"Now, {who}!\"])");
        assert_eq!((t.says.len(), t.rows.len()), (1, 0));
    }
}
