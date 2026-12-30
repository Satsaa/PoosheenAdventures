//! The book as a page's script has it, in a worker or, without one, beside the picture.

use crate::canvas::Contexts;
use crate::wire;
use content::Content;
use pa_view::book::{Book as Inner, Image, Turned};
use pa_view::form::Easel;
use pa_view::watch::{Watch, tried};
use pa_view::{Worlds, features, limits};
use std::sync::Arc;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct Book {
    inner: Inner,
}

/// Width, height and how many drawings are still to come, four bytes each, then the pixels.
pub fn bytes(i: &Image) -> Vec<u8> {
    let mut out = Vec::with_capacity(i.rgba.len() + 12);
    for n in [i.w, i.h, i.waiting] {
        out.extend((n as u32).to_le_bytes());
    }
    out.extend(&i.rgba);
    out
}

#[wasm_bindgen]
impl Book {
    /// # Errors
    /// When the content is broken.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Result<Self, JsError> {
        console_error_panic_hook::set_once();
        Inner::new(Content::embedded_files(), &|c| Arc::new(Worlds::new(c)))
            .map(|inner| Self { inner })
            .map_err(|p| JsError::new(&p.join("\n")))
    }

    /// The worker and the page keep separate copies of the viewer's graphics settings.
    pub fn animation(&mut self, settings: &str) -> Result<bool, JsError> {
        let graphics = serde_json::from_str(settings).map_err(|e| JsError::new(&e.to_string()))?;
        Ok(self.inner.animation(&graphics))
    }

    /// Opens it for a world, as `page::world` gives it.
    pub fn open(&mut self, world: &[u8]) -> bool {
        let found = wire::read(world);
        let any = found.is_some();
        self.inner.open(found.unwrap_or_default());
        any
    }

    pub fn index(&mut self, step: usize) -> Option<String> {
        self.inner.index(step)
    }

    pub fn entry(&mut self, id: &str, time: f64) -> Option<String> {
        self.inner.entry(id, time)
    }

    pub fn show(&mut self, id: &str, variant: usize, clip: &str, view: usize) -> Option<String> {
        self.inner.show(id, variant, clip, view)
    }

    pub fn frame(&mut self, seconds: f64, patience: f64) -> Option<Vec<u8>> {
        self.inner.frame(seconds, patience).as_ref().map(bytes)
    }

    pub fn thumb(&mut self, id: &str) -> Option<Vec<u8>> {
        self.inner.thumb(id).as_ref().map(bytes)
    }

    pub fn place(&mut self, area: u32, x: i32, y: i32) -> Option<Vec<u8>> {
        self.inner.place(area, x, y).as_ref().map(bytes)
    }

    /// Draws what is on the stage as a body, in all pixels of a screen of this size. `down` is no number for a look at it
    /// that suits it. Answers how many degrees one looks down on it.
    #[allow(clippy::too_many_arguments)]
    pub fn solid(
        &mut self,
        screen: &mut Screen,
        seconds: f64,
        turn: f32,
        down: f32,
        near: f32,
        w: u32,
        h: u32,
    ) -> Option<f32> {
        let how = Turned {
            seconds,
            turn,
            down: Some(down).filter(|d| d.is_finite()),
            near,
        };
        screen.show(w, h, |easel, to, size| {
            self.inner.solid(easel, to, size, &how)
        })
    }
}

/// A canvas that is drawn on by the graphics card. It is made when somebody first wants to see a body, and has nothing
/// to do with the world's.
#[wasm_bindgen]
pub struct Screen {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    easel: Easel,
    most: u32,
    name: String,
    watch: Watch,
    contexts: Contexts,
    /// The card is lost, or refuses to draw. There is no other for the same canvas.
    gone: bool,
}

#[wasm_bindgen]
impl Screen {
    /// # Errors
    /// When there is no card that can draw to it.
    pub async fn on(canvas: web_sys::OffscreenCanvas) -> Result<Self, JsError> {
        let text = |e: &dyn std::fmt::Display| JsError::new(&e.to_string());
        let size = (canvas.width().max(1), canvas.height().max(1));
        let contexts = Contexts::of(&canvas);
        let instance = wgpu::util::new_instance_with_webgpu_detection(
            wgpu::InstanceDescriptor::new_without_display_handle(),
        )
        .await;
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::OffscreenCanvas(canvas))
            .map_err(|e| text(&e))?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .map_err(|e| text(&e))?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                required_features: features(&adapter) - wgpu::Features::TIMESTAMP_QUERY,
                required_limits: limits(&adapter),
                ..Default::default()
            })
            .await
            .map_err(|e| text(&e))?;
        let watch = Watch::over(&device);
        let mut config = surface
            .get_default_config(&adapter, size.0, size.1)
            .ok_or_else(|| JsError::new("this card cannot draw here"))?;
        let formats = surface.get_capabilities(&adapter).formats;
        if let Some(f) = formats.iter().find(|f| **f == f.remove_srgb_suffix()) {
            config.format = *f;
        }
        surface.configure(&device, &config);
        let info = adapter.get_info();
        let format = config.format;
        let easel = tried(&device, || Easel::new(device.clone(), queue, format))
            .await
            .map_err(|e| text(&e))?;
        Ok(Self {
            most: device.limits().max_texture_dimension_2d,
            easel,
            name: format!("{} ({:?})", info.name, info.backend),
            surface,
            config,
            watch,
            contexts,
            gone: false,
        })
    }

    pub fn name(&self) -> String {
        self.name.clone()
    }
}

impl Screen {
    fn show<T>(
        &mut self,
        w: u32,
        h: u32,
        draw: impl FnOnce(&mut Easel, &wgpu::TextureView, (u32, u32)) -> Option<T>,
    ) -> Option<T> {
        use wgpu::CurrentSurfaceTexture as Got;
        let said = self.watch.take();
        self.gone |= said.lost.is_some() || said.wrong.is_some() || self.contexts.now() != Some(0);
        if self.gone {
            return None;
        }
        let size = (w.clamp(1, self.most), h.clamp(1, self.most));
        if (self.config.width, self.config.height) != size {
            (self.config.width, self.config.height) = size;
            self.surface.configure(&self.easel.device, &self.config);
        }
        let (Got::Success(to) | Got::Suboptimal(to)) = self.surface.get_current_texture() else {
            self.surface.configure(&self.easel.device, &self.config);
            return None;
        };
        let out = draw(
            &mut self.easel,
            &to.texture.create_view(&Default::default()),
            size,
        );
        self.easel.queue.present(to);
        out
    }
}
