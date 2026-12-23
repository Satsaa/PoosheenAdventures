//! Pictures without a screen.

use crate::render::{Renderer, features, limits};
use std::path::Path;

pub struct Offscreen {
    pub renderer: Renderer,
    pub adapter: wgpu::AdapterInfo,
}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

impl Offscreen {
    /// On any card there is, or none: drawing in software will do.
    ///
    /// # Errors
    /// When there is not even that.
    pub fn new() -> Result<Self, String> {
        pollster::block_on(async {
            // WGPU_BACKEND=gl draws as a browser without WebGPU does.
            let instance = wgpu::Instance::new(
                wgpu::InstanceDescriptor::new_without_display_handle_from_env(),
            );
            let ask = |fallback| wgpu::RequestAdapterOptions {
                force_fallback_adapter: fallback,
                ..Default::default()
            };
            let adapter = match instance.request_adapter(&ask(false)).await {
                Ok(a) => a,
                Err(_) => instance
                    .request_adapter(&ask(true))
                    .await
                    .map_err(|e| format!("nothing to draw with: {e}"))?,
            };
            let (device, queue) = adapter
                .request_device(&wgpu::DeviceDescriptor {
                    required_features: features(&adapter),
                    required_limits: limits(&adapter),
                    ..Default::default()
                })
                .await
                .map_err(|e| e.to_string())?;
            let mut renderer = Renderer::new(device, queue, FORMAT);
            renderer.patience = None;
            Ok(Self {
                renderer,
                adapter: adapter.get_info(),
            })
        })
    }

    pub fn canvas(&self, w: u32, h: u32) -> wgpu::Texture {
        self.renderer
            .device()
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("canvas"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
    }

    /// Reads a canvas back as RGBA, row by row.
    ///
    /// # Errors
    /// When the card is lost.
    pub fn read(&self, canvas: &wgpu::Texture) -> Result<Vec<u8>, String> {
        let (w, h) = (canvas.width(), canvas.height());
        let row = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let device = self.renderer.device();
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("read"),
            size: u64::from(row * h),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            canvas.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            canvas.size(),
        );
        self.renderer.queue().submit([encoder.finish()]);
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| e.to_string())?;
        let data = slice.get_mapped_range().map_err(|e| e.to_string())?;
        Ok(data
            .chunks(row as usize)
            .flat_map(|r| &r[..(w * 4) as usize])
            .copied()
            .collect())
    }
}

/// Writes RGBA to a PNG file.
///
/// # Errors
/// When the file cannot be written.
pub fn save(path: &Path, w: u32, h: u32, rgba: &[u8]) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut png = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.write_header()
        .and_then(|mut w| w.write_image_data(rgba))
        .map_err(|e| e.to_string())
}
