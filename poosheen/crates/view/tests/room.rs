//! What a view takes of a card's memory. Browsers do not take back what is dropped, so all of it is given back by hand, and
//! a view that is looked at for long must not take more and more. Alone in here, as what is counted is so for all at once.

use content::Content;
use pa_view::demo::Demo;
use pa_view::offscreen::Offscreen;
use pa_view::{Maker, Settings, Viewer, owned};
use std::sync::Arc;

#[test]
fn a_view_gives_back_what_it_needs_no_more() {
    let mut off = Offscreen::new().expect("something to draw with");
    // Too few for all there is to see, so that pictures have to go and be laid out anew.
    off.renderer.hold(2);
    let content = Arc::new(Content::embedded().expect("content"));
    let maker = Arc::new(Demo {
        content: content.clone(),
    });
    let mut v = Viewer::new(content, maker.clone(), Settings::default());
    v.patient = true;
    v.wanted();
    v.made(maker.make(1, &|_, _| true));
    let mut round = |v: &mut Viewer| {
        for (area, w, h) in [(0, 200, 120), (2, 120, 200), (0, 90, 90), (1, 200, 120)] {
            v.resize(w, h);
            v.go(area, None);
            let canvas = off.canvas(w, h);
            let view = canvas.create_view(&Default::default());
            v.draw(&mut off.renderer, &view, None).expect("a world");
        }
        owned::held()
    };
    let first = round(&mut v);
    for _ in 0..3 {
        let (held, most) = round(&mut v);
        assert!(
            held <= first.0 + 2 && most <= first.1 + 2,
            "{held} MB, {most} at most, after {first:?} in the first round"
        );
    }

    // With room to grow, changing the same settings used to fill the card with copies of the same view.
    off.renderer.hold(16);
    v.go(0, None);
    let canvas = off.canvas(200, 120);
    let view = canvas.create_view(&Default::default());
    let mut change = |text| {
        v.draw_by(|g| g.say(text)).expect("a setting");
        v.draw(&mut off.renderer, &view, None).expect("a world");
        let (pictures, pages) = off.renderer.fullness();
        assert!(pictures > 0);
        (pictures, pages.len(), owned::held().0)
    };
    let mut switches = || {
        [
            change("rig-rotation=15"),
            change("density=16"),
            change("rig-rotation=0"),
            change("density=32"),
        ]
    };
    // First grow the atlas to the largest view.
    switches();
    let first = switches();
    for _ in 0..2 {
        assert_eq!(switches(), first, "old pictures or chunks stayed behind");
    }
    drop((v, off));
    assert_eq!(owned::held().0, 0, "all goes with the view");
}
