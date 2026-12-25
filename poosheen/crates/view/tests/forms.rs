//! Whatever has a model can be seen as a body, from any side and at any moment.

use content::Content;
use pa_view::Worlds;
use pa_view::book::{Book, Turned};
use pa_view::form::Easel;
use pa_view::offscreen::Offscreen;
use serde_json::Value;
use std::sync::Arc;

const SIZE: (u32, u32) = (160, 160);

/// Pixels that differ between two pictures.
fn apart(a: &[u8], b: &[u8]) -> usize {
    let pairs = a.chunks(4).zip(b.chunks(4));
    pairs.filter(|(a, b)| a != b).count()
}

#[test]
fn a_body_is_seen_moves_and_can_be_turned() {
    let card = Offscreen::new().expect("something to draw with");
    let (device, queue) = (
        card.renderer.device().clone(),
        card.renderer.queue().clone(),
    );
    let mut easel = Easel::new(device, queue, wgpu::TextureFormat::Rgba8Unorm);
    let mut book = Book::new(Content::embedded_files(), &|c| Arc::new(Worlds::new(c)))
        .unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let canvas = card.canvas(SIZE.0, SIZE.1);
    let to = canvas.create_view(&Default::default());
    let ids: Vec<String> = book.ids().map(str::to_owned).collect();
    let models = ids.iter().filter(|i| i.starts_with("models/"));
    let (mut seen, mut moving) = (0, 0);
    // Some of them: each is drawn four times, in software if need be.
    for id in models.step_by(29) {
        let Some(told) = book.show(id, 0, "", 4) else {
            continue;
        };
        let told: Value = serde_json::from_str(&told).expect("JSON");
        assert_eq!(told["solid"], true, "{id} has a model");
        let mut at = |seconds, turn, down| {
            let how = Turned {
                seconds,
                turn,
                down,
                near: 1.0,
            };
            assert!(book.solid(&mut easel, &to, SIZE, &how).is_some(), "{id}");
            card.read(&canvas).expect("a picture")
        };
        let still = at(0.0, 20.0, None);
        let empty = still[..4].repeat((SIZE.0 * SIZE.1) as usize);
        assert!(apart(&still, &empty) > 150, "{id} is not to be seen");
        // From a side and from above, or what is round looks the same.
        assert!(
            apart(&still, &at(0.0, 110.0, Some(70.0))) > 50,
            "{id} was not turned"
        );
        moving += usize::from(apart(&still, &at(0.37, 20.0, None)) > 5);
        seen += 1;
    }
    assert!(
        seen > 5 && moving > 0,
        "{seen} seen, {moving} of them moving"
    );
}

#[test]
fn ground_is_no_body() {
    let mut book = Book::new(Content::embedded_files(), &|c| Arc::new(Worlds::new(c)))
        .unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let ids: Vec<String> = book.ids().map(str::to_owned).collect();
    let id = ids
        .iter()
        .find(|i| i.starts_with("materials/"))
        .expect("some ground");
    let told: Value =
        serde_json::from_str(&book.show(id, 0, "", 4).expect("a picture")).expect("JSON");
    assert_eq!(told["solid"], false);
}
