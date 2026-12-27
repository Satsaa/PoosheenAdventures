//! A model by itself on the card: turned, near or far, lit, at any moment. The world has nothing to do with it; the book
//! shows with it what a thing looks like when it is not drawn in pixels.

use crate::owned;
use crate::render::shader;
use art::form::{Corner, Form, Place};
use bytemuck::{Pod, Zeroable};
use content::Content;

/// Something small in the air, in the model's own tiles.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Speck {
    pub at: [f32; 3],
    /// Half its width and its height.
    pub half: [f32; 2],
    /// Its shape, and which of its kind it is.
    pub sort: [f32; 2],
    pub color: [f32; 4],
    /// 0 covers what is behind, 1 adds to it.
    pub glow: f32,
}

impl Speck {
    pub const DISC: f32 = 0.0;
    pub const LIGHT: f32 = 1.0;
    pub const PUFF: f32 = 2.0;
    pub const BEAM: f32 = 3.0;
    pub const STREAK: f32 = 4.0;
}

/// Where one looks from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye {
    /// Degrees it is turned, and degrees one looks down on it.
    pub turn: f32,
    pub down: f32,
    /// How many times nearer than to see all of it.
    pub near: f32,
}

/// What one frame needs besides the form itself.
pub struct Sight<'a> {
    pub eye: Eye,
    /// The box around all it does.
    pub room: ([f32; 3], [f32; 3]),
    /// How far along the clip is, and how long one has been looking.
    pub along: f32,
    pub seconds: f64,
    /// Where a lamp is, how far it reaches, its color.
    pub lamp: Option<([f32; 3], f32, [f32; 3])>,
    pub air: &'a [Speck],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct View {
    seen: [[f32; 4]; 4],
    eye: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    toward: [f32; 4],
    lamp: [f32; 4],
    shine: [f32; 4],
    foot: [f32; 4],
}

const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth24Plus;
/// Looks at each pixel, for smooth edges. Every card has as many.
const LOOKS: u32 = 4;
/// Behind it all: as the page has it around the picture.
const BEHIND: wgpu::Color = wgpu::Color {
    r: 0x1a as f64 / 255.0,
    g: 0x16 as f64 / 255.0,
    b: 0x2b as f64 / 255.0,
    a: 1.0,
};
/// Of half the picture's height, at a distance of 1.
const WIDE: f32 = 0.27;

/// What draws forms.
pub struct Easel {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    format: wgpu::TextureFormat,
    layout: wgpu::BindGroupLayout,
    smooth: wgpu::Sampler,
    solid: wgpu::RenderPipeline,
    /// Only how far away it is.
    hides: wgpu::RenderPipeline,
    sheer: wgpu::RenderPipeline,
    shadow: wgpu::RenderPipeline,
    air: wgpu::RenderPipeline,
    /// Of the size of the last picture.
    canvas: Option<((u32, u32), [Drawn; 2])>,
}

/// What is drawn on, which the view of it needs.
type Drawn = (wgpu::TextureView, owned::Texture);

/// A form as the card has it.
pub struct Body {
    corners: owned::Buffer,
    places: owned::Buffer,
    order: owned::Buffer,
    /// Of them, and those before what lets light through.
    many: u32,
    sheer: u32,
    bones: owned::Texture,
    worn: owned::Texture,
    grain: owned::Texture,
    /// Only its view is asked, and that needs it.
    _skins: owned::Texture,
    view: owned::Buffer,
    group: wgpu::BindGroup,
    air: Option<owned::Buffer>,
}

fn texture(
    device: &wgpu::Device,
    label: &str,
    (width, height): (u32, u32),
    format: wgpu::TextureFormat,
) -> owned::Texture {
    let made = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    made.into()
}

/// Writes some rows of a texture, the first of them given.
fn write(queue: &wgpu::Queue, to: &wgpu::Texture, first: u32, bytes: &[u8]) {
    let row = to.width() * to.format().block_copy_size(None).unwrap_or(4);
    let rows = bytes.len() as u32 / row;
    if rows == 0 {
        return;
    }
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: to,
            mip_level: 0,
            origin: wgpu::Origin3d {
                x: 0,
                y: first,
                z: 0,
            },
            aspect: wgpu::TextureAspect::All,
        },
        bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(row),
            rows_per_image: None,
        },
        wgpu::Extent3d {
            width: to.width(),
            height: rows,
            depth_or_array_layers: 1,
        },
    );
}

impl Easel {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("form"),
            source: wgpu::ShaderSource::Wgsl(shader("form.wgsl", include_str!("form.wgsl"))),
        });
        let read = |binding, sample_type, visibility| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Texture {
                sample_type,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let both = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let paint = wgpu::ShaderStages::FRAGMENT;
        let plain = wgpu::TextureSampleType::Float { filterable: false };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("form"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: both,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                read(1, plain, both),
                read(2, plain, paint),
                read(3, wgpu::TextureSampleType::Uint, paint),
                read(
                    4,
                    wgpu::TextureSampleType::Float { filterable: true },
                    paint,
                ),
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: paint,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let whole = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("form"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let corner = [
            Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Corner>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Snorm8x4],
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Place>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![2 => Uint16x2, 3 => Uint32],
            }),
        ];
        let speck = [Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Speck>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![
                0 => Float32x3, 1 => Float32x2, 2 => Float32x2, 3 => Float32x4, 4 => Float32
            ],
        })];
        let make = |name: &str,
                    (vertex, fragment): (&str, &str),
                    buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
                    writes: Option<wgpu::BlendState>,
                    deep: bool| {
            let blends = writes.is_some() || !deep;
            let one = buffers.len() == 2;
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(name),
                layout: Some(&whole),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(vertex),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState {
                    topology: if one {
                        wgpu::PrimitiveTopology::TriangleList
                    } else {
                        wgpu::PrimitiveTopology::TriangleStrip
                    },
                    // East, south and up make a mirrored space.
                    front_face: wgpu::FrontFace::Cw,
                    cull_mode: one.then_some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(deep),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: LOOKS,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: writes,
                        write_mask: if blends {
                            wgpu::ColorWrites::ALL
                        } else {
                            wgpu::ColorWrites::empty()
                        },
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let over = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        Self {
            solid: make(
                "solid",
                ("body", "skin"),
                &corner,
                Some(wgpu::BlendState::REPLACE),
                true,
            ),
            hides: make("hides", ("body", "skin"), &corner, None, true),
            sheer: make("sheer", ("body", "skin"), &corner, over, false),
            shadow: make("shadow", ("ground", "shade"), &[], over, false),
            air: make("air", ("fly", "air"), &speck, over, false),
            smooth: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("form"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            layout,
            canvas: None,
            device,
            queue,
            format,
        }
    }

    pub fn body(&self, form: &Form, content: &Content) -> Body {
        use wgpu::BufferUsages as Use;
        let (device, queue) = (&self.device, &self.queue);
        let buffer = |label: &str, bytes: &[u8], usage: Use| {
            let b = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: (bytes.len() as u64).max(16),
                usage: usage | Use::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&b, 0, bytes);
            owned::Buffer::from(b)
        };
        let patches = form.corners.len() as u32 / 4;
        let order: Vec<u32> = (0..patches)
            .flat_map(|q| [0, 1, 2, 0, 2, 3].map(|i| q * 4 + i))
            .collect();
        let skins = skins(form, content);
        let table = texture(
            device,
            "skins",
            (ROW as u32, (skins.len() / ROW) as u32),
            wgpu::TextureFormat::Rgba32Float,
        );
        write(queue, &table, 0, bytemuck::cast_slice(&skins));
        let bones = texture(
            device,
            "bones",
            (7, form.bones.len() as u32),
            wgpu::TextureFormat::Rgba32Float,
        );
        let size = (form.sheet.w, form.sheet.h);
        let worn = texture(device, "worn", size, wgpu::TextureFormat::R8Uint);
        write(queue, &worn, 0, &form.sheet.skin);
        let grain = texture(device, "grain", size, wgpu::TextureFormat::Rgba8Unorm);
        write(queue, &grain, 0, bytemuck::cast_slice(&form.sheet.grain));
        let view = buffer("view", bytemuck::bytes_of(&View::zeroed()), Use::UNIFORM);
        let shown = |t: &owned::Texture| t.create_view(&Default::default());
        let [b, s, w, g] = [&bones, &table, &worn, &grain].map(shown);
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("form"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: view.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&b),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&s),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&w),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&g),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::Sampler(&self.smooth),
                },
            ],
        });
        Body {
            corners: buffer("corners", bytemuck::cast_slice(&form.corners), Use::VERTEX),
            places: buffer("places", bytemuck::cast_slice(&form.places), Use::VERTEX),
            order: buffer("order", bytemuck::cast_slice(&order), Use::INDEX),
            many: patches * 6,
            sheer: form.sheer as u32 / 4 * 6,
            bones,
            worn,
            grain,
            _skins: table,
            view,
            group,
            air: None,
        }
    }

    /// Draws a form in the pose it has.
    pub fn draw(
        &mut self,
        body: &mut Body,
        form: &Form,
        sight: &Sight<'_>,
        to: &wgpu::TextureView,
        (w, h): (u32, u32),
    ) {
        let (device, queue) = (&self.device, &self.queue);
        write(queue, &body.bones, 0, bytemuck::cast_slice(&form.bones));
        if !form.loose.is_empty() {
            let from = (form.loose.start * size_of::<Corner>()) as u64;
            let moved = &form.corners[form.loose.clone()];
            queue.write_buffer(&body.corners, from, bytemuck::cast_slice(moved));
        }
        for r in &form.fresh {
            let part = (r.start * form.sheet.w) as usize..(r.end * form.sheet.w) as usize;
            write(queue, &body.worn, r.start, &form.sheet.skin[part.clone()]);
            let grain = bytemuck::cast_slice(&form.sheet.grain[part]);
            write(queue, &body.grain, r.start, grain);
        }
        let view = seen(form, sight, w as f32 / h as f32);
        queue.write_buffer(&body.view, 0, bytemuck::bytes_of(&view));
        let air: &[u8] = bytemuck::cast_slice(sight.air);
        if !air.is_empty() {
            if body
                .air
                .as_ref()
                .is_none_or(|b| b.size() < air.len() as u64)
            {
                let air = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("air"),
                    size: (air.len() as u64 * 2).max(4096),
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                body.air = Some(air.into());
            }
            if let Some(b) = &body.air {
                queue.write_buffer(b, 0, air);
            }
        }
        if self.canvas.as_ref().is_none_or(|c| c.0 != (w, h)) {
            let make = |format| {
                let t = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("form canvas"),
                    size: wgpu::Extent3d {
                        width: w,
                        height: h,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: LOOKS,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                });
                (t.create_view(&Default::default()), t.into())
            };
            self.canvas = Some(((w, h), [make(self.format), make(DEPTH)]));
        }
        let Some((_, [(color, _), (depth, _)])) = &self.canvas else {
            return;
        };
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("form"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color,
                    depth_slice: None,
                    resolve_target: Some(to),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(BEHIND),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &body.group, &[]);
            pass.set_vertex_buffer(0, body.corners.slice(..));
            pass.set_vertex_buffer(1, body.places.slice(..));
            pass.set_index_buffer(body.order.slice(..), wgpu::IndexFormat::Uint32);
            if body.sheer > 0 {
                pass.set_pipeline(&self.solid);
                pass.draw_indexed(0..body.sheer, 0, 0..1);
            }
            if view.foot[2] > 0.0 {
                pass.set_pipeline(&self.shadow);
                pass.draw(0..4, 0..1);
            }
            if body.many > body.sheer {
                // Of what lets light through only the nearest skin is seen, or its own far side would shine through it.
                for p in [&self.hides, &self.sheer] {
                    pass.set_pipeline(p);
                    pass.draw_indexed(body.sheer..body.many, 0, 0..1);
                }
            }
            if let Some(b) = body.air.as_ref().filter(|_| !sight.air.is_empty()) {
                pass.set_pipeline(&self.air);
                pass.set_vertex_buffer(0, b.slice(..));
                pass.draw(0..4, 0..sight.air.len() as u32);
            }
        }
        queue.submit([encoder.finish()]);
    }
}

/// Numbers to a skin: its ramp with the ink, what it is like, what flows over it.
const ROW: usize = 10;

fn skins(form: &Form, content: &Content) -> Vec<[f32; 4]> {
    let palette = art::Palette::new(&content.ramps);
    let ramp = |r: content::Ref<content::Ramp>, out: &mut Vec<[f32; 4]>| {
        let row = palette.rows[usize::from(r.index)];
        out.extend(row.map(|c| c.map(|v| f32::from(v) / 255.0)));
    };
    let all = &form.model().skins;
    let (mut out, mut below) = (Vec::new(), Vec::new());
    for s in all {
        ramp(s.ramp, &mut out);
        out.push([s.shine, s.polish, s.glow, s.sheer]);
        out.push(s.flow.as_ref().map_or([0.0; 4], |f| {
            let first = all.len() + below.len() / ROW;
            for r in &f.ramps {
                ramp(*r, &mut below);
                below.extend([[0.0; 4]; ROW - 8]);
            }
            let n = f.ramps.len() as f32;
            [first as f32, n, 1.0 / f.band, n * f32::from(f.turns)]
        }));
    }
    out.extend(below);
    out
}

/// The camera around it.
fn seen(form: &Form, sight: &Sight<'_>, across: f32) -> View {
    let (lo, hi) = sight.room;
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let (st, ct) = sight.eye.turn.to_radians().sin_cos();
    let (sd, cd) = sight.eye.down.to_radians().sin_cos();
    let toward = [st * cd, ct * cd, sd];
    let right = [ct, -st, 0.0];
    let up = [-st * sd, -ct * sd, cd];
    let half: [f32; 3] = std::array::from_fn(|i| (hi[i] - lo[i]) * 0.5);
    let middle: [f32; 3] = std::array::from_fn(|i| (hi[i] + lo[i]) * 0.5);
    // Its place on the picture stays when it is turned, so it needs room for its widest side.
    let r = half[0].hypot(half[1]);
    let high = half[2] * cd.abs() + r * sd.abs();
    let deep = half[2] * sd.abs() + r * cd.abs();
    let far = (high / WIDE).max(r / (WIDE * across)) * 1.08 / sight.eye.near.max(0.05);
    let far = far + deep * 0.8;
    let eye: [f32; 3] = std::array::from_fn(|i| middle[i] + toward[i] * far);
    let all = half[2].hypot(r) * 1.5 + form.extent;
    let (near, back) = ((far - all).max(far * 0.03), far + all);
    let k = back / (back - near);
    // Right, up and away from the viewer, then the picture.
    let rows = [
        (right, 1.0 / (WIDE * across)),
        (up, 1.0 / WIDE),
        (toward.map(|v| -v), 1.0),
    ];
    let own = rows.map(|(v, by)| [v[0] * by, v[1] * by, v[2] * by, -dot(v, eye) * by]);
    let z: [f32; 4] = std::array::from_fn(|i| own[2][i] * k - if i == 3 { near * k } else { 0.0 });
    let m = [own[0], own[1], z, own[2]];
    let with = |v: [f32; 3], w: f32| [v[0], v[1], v[2], w];
    // What hangs or flies high has nothing under it to throw a shadow on.
    let stands = lo[2] > -0.2 * form.extent && lo[2] < 0.6 * form.extent && sight.eye.down > 0.0;
    let foot = if stands {
        [
            middle[0],
            middle[1],
            half[0] * 1.25 + 0.04,
            half[1] * 1.25 + 0.04,
        ]
    } else {
        [0.0; 4]
    };
    let (lamp, shine) = sight
        .lamp
        .map_or(([0.0; 4], [0.0; 4]), |(at, reach, color)| {
            (with(at, reach), with(color, 0.0))
        });
    View {
        seen: std::array::from_fn(|c| std::array::from_fn(|r| m[r][c])),
        eye: with(eye, form.above.unwrap_or(-1e9)),
        right: with(right, sight.along),
        // Not so many seconds that the card loses count.
        up: with(up, (sight.seconds % 1000.0) as f32),
        toward: with(toward, 0.0),
        lamp,
        shine,
        foot,
    }
}
