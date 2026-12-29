//! What a picture is made of, shown as it is: the layers the renderer keeps and what the light works out from them, for
//! whoever looks for a fault. One at a time takes the place of the picture. Each is an entry in the list below, from
//! which come its choice in the settings and the words that stand on the screen meanwhile, and a case with its number,
//! which counts from 1: in views.wgsl if it is there while the light is made, in look.wgsl if only later. The atlas has
//! neither, but is a sight of its own: see sheets.rs.

use crate::settings::{Choice, to};

/// Where the values of a view come from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    /// The light has them at hand (views.wgsl).
    Light,
    /// They lie in a texture that the light cannot see, or is not done by then (look.wgsl).
    After,
    /// Nothing of the picture, but the pages of the atlas, at a scale of their own (sheets.wgsl).
    Sheets,
}

#[derive(PartialEq, Eq, Debug)]
pub struct View {
    /// What it goes by in the settings.
    pub id: &'static str,
    pub name: &'static str,
    /// What is seen and what the colors mean.
    pub says: &'static str,
    pub stage: Stage,
}

const fn lit(id: &'static str, name: &'static str, says: &'static str) -> View {
    View {
        id,
        name,
        says,
        stage: Stage::Light,
    }
}

const fn after(id: &'static str, name: &'static str, says: &'static str) -> View {
    View {
        stage: Stage::After,
        ..lit(id, name, says)
    }
}

/// All of them. The place in the list is the number of the case, so a new one goes to the end.
pub const VIEWS: &[View] = &[
    lit(
        "color",
        "Plain color",
        "What each pixel is painted with before any light falls on it, lines in their ink.",
    ),
    lit(
        "tone",
        "Tone",
        "The step each pixel has in its own row of seven colors, from black for the darkest to white for the lightest, and lines are red.",
    ),
    lit(
        "normals",
        "Normals",
        "The way each surface looks as the light meets it: more red is east, more green is toward the viewer, more blue is up, so level ground is pale blue.",
    ),
    lit(
        "height",
        "Height",
        "How high each pixel is: every tile of height has the next of six colors, and is brighter toward its top.",
    ),
    after(
        "depth",
        "Depth",
        "What decides who stands in front: the nearer to the viewer the brighter, beginning again at black with every tile.",
    ),
    lit(
        "surface",
        "Surface",
        "What each pixel counts as: gray rock, blue water, teal bog, orange molten rock, green outdoor ground from cliff edges to what gets wet, brown other ground, yellow buildings and bridges, violet things, pink creatures.",
    ),
    lit(
        "thickness",
        "Thickness",
        "How far things and bridges go on behind what is seen of them: black has no end, white is a tile or more.",
    ),
    lit(
        "shine",
        "Shine",
        "How each pixel mirrors light: red is how strongly, green is how finely polished, yellow is both, black is dull.",
    ),
    lit(
        "glow",
        "Glow",
        "How much each pixel shines by itself, from black for not at all to white.",
    ),
    lit(
        "sun-shadow",
        "Shadow of sun or moon",
        "How much the shadows of land and things leave of the sun or the moon: white is all of it, black is none.",
    ),
    lit(
        "shadow-mask",
        "Shadow mask",
        "The shadows of things as their shapes lay them down: red is that of the sun or moon, and each other color that of a lamp.",
    ),
    lit(
        "light",
        "Light alone",
        "All light that falls on each pixel with its color and its shadows, without the color of what it falls on.",
    ),
    lit(
        "light-steps",
        "Steps of light",
        "How far light moves each pixel along its row of colors: blue is darker, black is not at all, yellow is lighter.",
    ),
    lit(
        "lamplight",
        "Lamplight",
        "The light of all lamps together, in its color and in the steps it is drawn with.",
    ),
    lit(
        "lamp-count",
        "Lamps to a square",
        "How many lamps are asked for each square of 32 pixels: black is none, then blue, green and yellow up to red for 16 or more.",
    ),
    lit(
        "haze",
        "Haze",
        "What the air around lamps adds to the picture, in its color.",
    ),
    lit(
        "rooms",
        "Light of rooms",
        "How much of the light of the whole place reaches each spot: white is all of it, black is a room that only lamps can light.",
    ),
    lit(
        "water-depth",
        "Water depth",
        "How deep water, bog and molten rock are: pale is shallow, dark blue is deep, and each white line is one more tile from land.",
    ),
    lit(
        "mirror",
        "Mirror in water",
        "What is laid into the water before any light: things and land upside down, blue where only the sky is seen, gray and white where something stands in it.",
    ),
    lit(
        "snow",
        "Snow cover",
        "How much more snow lies than it takes to cover the spot: black is bare, white is deep, blue is ice.",
    ),
    lit(
        "puddles",
        "Puddles",
        "Where rain stays: blue is a puddle, white its brim, and green the damp ground around it.",
    ),
    lit(
        "magic",
        "Magic",
        "How much magic lies on the ground, in the color of its kind, and black for none.",
    ),
    lit(
        "squares",
        "Tops of squares",
        "The highest pixel of the land in each square of 8, colored as in the view of height, by which rays of shadow skip what is lower.",
    ),
    after(
        "spill",
        "What spills over",
        "The light that flames, lamps, glints and sparks give to the glow in the air, before it is spread.",
    ),
    after(
        "bloom",
        "Glow in the air",
        "The same light once it is spread, in its own picture of a quarter of the size, or black if that setting is off.",
    ),
    View {
        stage: Stage::Sheets,
        ..lit(
            "atlas",
            "Pictures on the card",
            "The pages that hold every picture drawn so far, to be moved and enlarged by themselves, with dark squares where nothing is.",
        )
    },
];

/// The choices of the setting: none of them, then each.
pub const CHOICES: [Choice; VIEWS.len() + 1] = {
    let mut out = [to("off", 0.0); VIEWS.len() + 1];
    let mut i = 0;
    while i < VIEWS.len() {
        out[i + 1] = to(VIEWS[i].id, (i + 1) as f32);
        i += 1;
    }
    out
};

/// The view of a number, if there is one.
pub fn view(number: usize) -> Option<&'static View> {
    VIEWS.get(number.checked_sub(1)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Graphics, PRESETS, What};

    #[test]
    fn each_has_words_and_a_case() {
        let (light, after) = (include_str!("views.wgsl"), include_str!("look.wgsl"));
        for (i, v) in VIEWS.iter().enumerate() {
            let others = &VIEWS[..i];
            assert!(others.iter().all(|o| o.id != v.id && o.name != v.name));
            assert!(others.iter().all(|o| o.says != v.says), "{}", v.id);
            assert!(!v.name.is_empty() && v.says.len() > 20, "{}", v.id);
            // One sentence.
            assert_eq!(v.says.find('.'), Some(v.says.len() - 1), "{}", v.id);
            let case = format!("case {}: ", i + 1);
            let has = [light, after].map(|s| s.matches(&case).count());
            let should = match v.stage {
                Stage::Light => [1, 0],
                Stage::After => [0, 1],
                Stage::Sheets => [0, 0],
            };
            assert_eq!(has, should, "{} is number {}", v.id, i + 1);
        }
        let beyond = format!("case {}: ", VIEWS.len() + 1);
        assert!(!light.contains(&beyond) && !after.contains(&beyond));
    }

    #[test]
    fn a_setting_chooses_them_and_no_preset_does() {
        for (i, v) in VIEWS.iter().enumerate() {
            let mut g = Graphics::default();
            assert_eq!((g.view(), g.switches().view), (None, 0));
            g.say(&format!("debug={}", v.id)).expect("a view");
            assert_eq!((g.view(), g.switches().view), (Some(v), i + 1));
            for (preset, _) in PRESETS {
                g.choose(preset).expect("a preset");
                assert_eq!(g.view(), Some(v), "{preset} is no view");
                let mut plain = Graphics::default();
                plain.choose(preset).expect("a preset");
                assert_eq!(plain.view(), None, "{preset} brings a view");
            }
            g.set(What::Debug, 0);
            assert_eq!(g, {
                let mut plain = Graphics::default();
                plain
                    .choose(PRESETS[PRESETS.len() - 1].0)
                    .expect("a preset");
                plain
            });
        }
    }
}
