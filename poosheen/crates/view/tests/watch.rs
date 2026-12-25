//! What a card refuses is told, and what is as it should be is not.

use pa_view::offscreen::Offscreen;
use pa_view::watch::{Watch, tried};

fn shader(device: &wgpu::Device, source: &str) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("cloth"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    })
}

#[test]
fn a_refused_shader_is_told_and_not_fatal() {
    let off = Offscreen::new().expect("something to draw with");
    let device = off.renderer.device();
    let watch = Watch::over(device);

    let good = tried(device, || shader(device, "fn f() -> i32 { return 1; }"));
    assert!(pollster::block_on(good).is_ok());
    let bad = tried(device, || shader(device, "fn f() -> i32 { return no; }"));
    let why = pollster::block_on(bad).expect_err("it should be refused");
    // Which one it is. What is wrong with it is said by the browser itself.
    assert!(why.contains("cloth"), "{why}");
    assert!(watch.take().wrong.is_none(), "it was answered already");

    // Later on nobody waits for an answer, and it may happen with every picture.
    shader(device, "fn f() -> i32 { return no; }");
    shader(device, "fn f() -> i32 { return nor; }");
    assert!(watch.take().wrong.is_some());
    shader(device, "fn f() -> i32 { return no; }");
    assert!(watch.take().wrong.is_none());

    device.destroy();
    assert!(watch.take().lost.is_none(), "it was ended on purpose");
}
