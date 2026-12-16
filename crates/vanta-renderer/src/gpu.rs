//! wgpu backend: a shared quad pipeline used by the headless renderer and the
//! winit window path.
//!
//! The GPU path uploads one vertex buffer of textured quads. Solid rectangles
//! use a reserved 1x1 white atlas texel, text uses glyph cells rasterized from
//! the built-in bitmap font, and decoded images are packed into the same
//! atlas. Clipping is done per fragment against a device-pixel clip rectangle
//! (zero-area clip discards). Fragments blend with source-over alpha.
//!
//! When no adapter is available, headless initialization returns
//! [`GpuError::NoAdapter`]; callers must not treat that as a rendered frame.

use std::collections::HashMap;
use std::sync::Arc;

use vanta_font::FontFace;
use vanta_layout::Rect;
use vanta_style::Color;

use crate::display_list::{DisplayList, DrawCommand, ImageId};
use crate::font::{BuiltInFont, FontStore};
use crate::image::ImageStore;

const ATLAS_SIZE: u32 = 2048;

const SHADER: &str = r#"
struct Globals {
    screen: vec2<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var atlas_texture: texture_2d<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;

struct VertexInput {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) clip: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) clip: vec4<f32>,
};

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    let ndc_x = input.position.x / globals.screen.x * 2.0 - 1.0;
    let ndc_y = 1.0 - input.position.y / globals.screen.y * 2.0;
    output.position = vec4<f32>(ndc_x, ndc_y, 0.0, 1.0);
    output.uv = input.uv;
    output.color = input.color;
    output.clip = input.clip;
    return output;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    if (input.position.x < input.clip.x || input.position.y < input.clip.y ||
        input.position.x >= input.clip.z || input.position.y >= input.clip.w) {
        discard;
    }
    let texel = textureSample(atlas_texture, atlas_sampler, input.uv);
    let color = texel * input.color;
    if (color.a <= 0.0) {
        discard;
    }
    return color;
}
"#;

/// GPU initialization, rendering, or readback error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GpuError {
    /// No adapter supports the requested backends.
    NoAdapter,
    /// Adapter/device request failed.
    RequestDevice(String),
    /// Surface, pipeline, or configuration error.
    Device(String),
    /// Offscreen texture width or height is zero.
    InvalidSize,
    /// Readback buffer mapping failed.
    Readback(String),
    /// The surface returned an error status.
    Surface(String),
}

impl std::fmt::Display for GpuError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoAdapter => write!(f, "no suitable GPU adapter available"),
            Self::RequestDevice(message) => write!(f, "GPU device request failed: {message}"),
            Self::Device(message) => write!(f, "GPU device error: {message}"),
            Self::InvalidSize => write!(f, "offscreen render size is zero"),
            Self::Readback(message) => write!(f, "GPU readback failed: {message}"),
            Self::Surface(message) => write!(f, "GPU surface error: {message}"),
        }
    }
}

impl std::error::Error for GpuError {}

/// Pixels read back from a headless GPU render.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuReadback {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Tightly packed RGBA8 pixels, row-major.
    pub pixels: Vec<u8>,
}

impl GpuReadback {
    /// Returns one RGBA pixel.
    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let index = (y as usize * self.width as usize + x as usize) * 4;
        self.pixels
            .get(index..index + 4)
            .map(|slice| [slice[0], slice[1], slice[2], slice[3]])
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Vertex {
    position: [f32; 2],
    uv: [f32; 2],
    color: [f32; 4],
    clip: [f32; 4],
}

const fn vertex_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: 48,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &[
            wgpu::VertexAttribute {
                offset: 0,
                shader_location: 0,
                format: wgpu::VertexFormat::Float32x2,
            },
            wgpu::VertexAttribute {
                offset: 8,
                shader_location: 1,
                format: wgpu::VertexFormat::Float32x2,
            },
            wgpu::VertexAttribute {
                offset: 16,
                shader_location: 2,
                format: wgpu::VertexFormat::Float32x4,
            },
            wgpu::VertexAttribute {
                offset: 32,
                shader_location: 3,
                format: wgpu::VertexFormat::Float32x4,
            },
        ],
    }
}

/// Shared wgpu device, queue, and quad pipeline.
pub(crate) struct GpuContext {
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    screen_buffer: wgpu::Buffer,
    format: wgpu::TextureFormat,
}

impl GpuContext {
    pub(crate) fn from_device(
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
    ) -> Result<Self, GpuError> {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vanta-quad-shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vanta-bind-group-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vanta-pipeline-layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vanta-quad-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex_main"),
                buffers: &[Some(vertex_layout())],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                unclipped_depth: false,
                polygon_mode: wgpu::PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("vanta-atlas-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let screen_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vanta-screen-uniform"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Ok(Self {
            device,
            queue,
            pipeline,
            bind_group_layout,
            sampler,
            screen_buffer,
            format,
        })
    }

    pub(crate) fn format(&self) -> wgpu::TextureFormat {
        self.format
    }

    /// Encodes a full render pass of `list` into `encoder`, targeting `view`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        list: &DisplayList,
        images: &ImageStore,
        fonts: &FontStore,
        scale: f32,
        width: u32,
        height: u32,
    ) {
        let atlas = build_atlas(list, images, fonts, scale, &self.device, &self.queue);
        let vertices = build_vertices(list, images, fonts, &atlas, scale, width, height);
        let vertex_count = vertices.len() as u32;
        let vertex_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vanta-quads"),
            size: (vertices.len() * 48).max(4) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if !vertices.is_empty() {
            let vertex_bytes = vertices_as_bytes(&vertices);
            self.queue.write_buffer(&vertex_buffer, 0, &vertex_bytes);
        }
        let screen = [width as f32, height as f32, 0.0, 0.0];
        let screen_bytes = floats_as_bytes(&screen);
        self.queue
            .write_buffer(&self.screen_buffer, 0, &screen_bytes);
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vanta-bind-group"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.screen_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&atlas.view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        let background = color_linear(list.background);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("vanta-quad-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(background[0]),
                            g: f64::from(background[1]),
                            b: f64::from(background[2]),
                            a: f64::from(background[3]),
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if vertex_count > 0 {
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &bind_group, &[]);
                pass.set_vertex_buffer(0, vertex_buffer.slice(..));
                pass.draw(0..vertex_count, 0..1);
            }
        }
    }
}

/// Headless wgpu renderer that draws display lists to an offscreen texture.
pub struct GpuRenderer {
    context: GpuContext,
    width: u32,
    height: u32,
    color_texture: wgpu::Texture,
    color_view: wgpu::TextureView,
}

impl GpuRenderer {
    /// Creates a headless renderer of `width` x `height` device pixels.
    ///
    /// Returns [`GpuError::NoAdapter`] when no wgpu adapter is available.
    pub fn new_headless(width: u32, height: u32) -> Result<Self, GpuError> {
        if width == 0 || height == 0 {
            return Err(GpuError::InvalidSize);
        }
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: false,
            compatible_surface: None,
            apply_limit_buckets: false,
        }))
        .map_err(|_| GpuError::NoAdapter)?;
        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("vanta-headless-device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            trace: wgpu::Trace::Off,
            default_queue: wgpu::QueueDescriptor {
                label: Some("vanta-headless-queue"),
            },
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
        }))
        .map_err(|error| GpuError::RequestDevice(error.to_string()))?;
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let context = GpuContext::from_device(device, queue, format)?;
        let color_texture = context.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vanta-headless-target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: Some(wgpu::TextureViewDimension::D2),
        });
        let color_view = color_texture.create_view(&wgpu::TextureViewDescriptor::default());
        Ok(Self {
            context,
            width,
            height,
            color_texture,
            color_view,
        })
    }

    /// Render target width in pixels.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// Render target height in pixels.
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// Returns the target texture format used by this renderer.
    #[must_use]
    pub fn format(&self) -> wgpu::TextureFormat {
        self.context.format()
    }

    /// Renders a display list offscreen and reads the RGBA8 pixels back.
    ///
    /// `scale` maps CSS pixels from the display list to device pixels.
    pub fn render_to_texture(
        &self,
        list: &DisplayList,
        images: &ImageStore,
        scale: f32,
    ) -> Result<GpuReadback, GpuError> {
        let fonts = FontStore::default();
        self.render_to_texture_with_fonts(list, images, &fonts, scale)
    }

    /// Renders a display list offscreen with loaded/bundled fonts and reads
    /// the RGBA8 pixels back.
    ///
    /// `scale` maps CSS pixels from the display list to device pixels.
    pub fn render_to_texture_with_fonts(
        &self,
        list: &DisplayList,
        images: &ImageStore,
        fonts: &FontStore,
        scale: f32,
    ) -> Result<GpuReadback, GpuError> {
        if !scale.is_finite() || scale <= 0.0 {
            return Err(GpuError::Device("invalid scale".to_string()));
        }
        let mut encoder =
            self.context
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("vanta-headless-encoder"),
                });
        self.context.encode(
            &mut encoder,
            &self.color_view,
            list,
            images,
            fonts,
            scale,
            self.width,
            self.height,
        );
        let unpadded_bytes_per_row = self.width * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(align) * align;
        let buffer_size = u64::from(padded_bytes_per_row) * u64::from(self.height);
        let readback_buffer = self.context.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vanta-readback"),
            size: buffer_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.color_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback_buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
        self.context.queue.submit(Some(encoder.finish()));

        let slice = readback_buffer.slice(..);
        let (sender, receiver) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            // Send the mapping result to the waiting thread; a closed channel
            // means the caller disappeared after submission.
            let _ = sender.send(result);
        });
        self.context
            .device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|error| GpuError::Readback(format!("{error:?}")))?;
        receiver
            .recv()
            .map_err(|_| GpuError::Readback("mapping callback not invoked".to_string()))?
            .map_err(|error| GpuError::Readback(format!("{error:?}")))?;
        let mapped = slice
            .get_mapped_range()
            .map_err(|error| GpuError::Readback(format!("{error:?}")))?;
        let mut pixels = Vec::with_capacity((unpadded_bytes_per_row * self.height) as usize);
        for row in 0..self.height as usize {
            let start = row * padded_bytes_per_row as usize;
            let end = start + unpadded_bytes_per_row as usize;
            if let Some(row_bytes) = mapped.get(start..end) {
                pixels.extend_from_slice(row_bytes);
            }
        }
        drop(mapped);
        readback_buffer.unmap();
        Ok(GpuReadback {
            width: self.width,
            height: self.height,
            pixels,
        })
    }
}

fn floats_as_bytes(values: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(values.len() * 4);
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

fn vertices_as_bytes(vertices: &[Vertex]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(vertices.len() * 48);
    for vertex in vertices {
        bytes.extend_from_slice(&floats_as_bytes(&vertex.position));
        bytes.extend_from_slice(&floats_as_bytes(&vertex.uv));
        bytes.extend_from_slice(&floats_as_bytes(&vertex.color));
        bytes.extend_from_slice(&floats_as_bytes(&vertex.clip));
    }
    bytes
}

fn color_linear(color: Color) -> [f32; 4] {
    let alpha = if color.alpha.is_finite() {
        color.alpha.clamp(0.0, 1.0)
    } else {
        0.0
    };
    [
        f32::from(color.red) / 255.0,
        f32::from(color.green) / 255.0,
        f32::from(color.blue) / 255.0,
        alpha,
    ]
}

type RealGlyphKey = (usize, u16, u32);

#[derive(Clone, Copy)]
struct RealGlyph {
    uv: [f32; 4],
    width: u32,
    height: u32,
    left: i32,
    top: i32,
    advance: f32,
}

struct RealGlyphRequest {
    key: RealGlyphKey,
    face: Arc<FontFace>,
    size_px: f32,
}

struct Atlas {
    view: wgpu::TextureView,
    white_uv: [f32; 4],
    image_uvs: HashMap<ImageId, [f32; 4]>,
    glyph_uvs: HashMap<char, [f32; 4]>,
    real_glyphs: HashMap<RealGlyphKey, RealGlyph>,
}

fn build_atlas(
    list: &DisplayList,
    images: &ImageStore,
    fonts: &FontStore,
    scale: f32,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
) -> Atlas {
    // The atlas is rebuilt per frame from every glyph referenced by the
    // display list and every image in the store. This is simple and bounded
    // by ATLAS_SIZE; entries that do not fit are omitted, so the affected
    // glyph or image is not drawn with garbage coordinates.
    let mut bytes = vec![0u8; (ATLAS_SIZE * ATLAS_SIZE * 4) as usize];
    // Reserve texel (0,0) as opaque white for solid-color quads.
    bytes[0..4].copy_from_slice(&[255, 255, 255, 255]);
    let mut cursor_x = 1u32;
    let mut cursor_y = 0u32;
    let mut row_height = 1u32;

    // Inset UVs by half a texel so nearest sampling never picks a neighbor.
    let uv_for = |x: u32, y: u32, w: u32, h: u32| -> [f32; 4] {
        let size = ATLAS_SIZE as f32;
        [
            (x as f32 + 0.5) / size,
            (y as f32 + 0.5) / size,
            (x + w) as f32 - 0.5,
            (y + h) as f32 - 0.5,
        ]
    };
    let inset = |x: u32, y: u32, w: u32, h: u32| -> [f32; 4] {
        let raw = uv_for(x, y, w, h);
        let size = ATLAS_SIZE as f32;
        [raw[0] / size, raw[1] / size, raw[2] / size, raw[3] / size]
    };
    let white_uv = inset(0, 0, 1, 1);

    let mut glyph_uvs = HashMap::new();
    let mut chars: Vec<char> = Vec::new();
    let mut requests: Vec<RealGlyphRequest> = Vec::new();
    for command in &list.commands {
        if let DrawCommand::TextRun {
            text,
            font_size,
            font_family,
            font_weight,
            font_italic,
            ..
        } = command
        {
            if let Some(face) = fonts.select(font_family, *font_weight, *font_italic) {
                let face_key = Arc::as_ptr(&face) as usize;
                let size_px = (*font_size * scale).max(1.0);
                let size_key = (size_px * 100.0).round() as u32;
                for ch in text.chars() {
                    if let Some(glyph) = face.glyph_index(ch) {
                        let key = (face_key, glyph, size_key);
                        if !requests.iter().any(|request| request.key == key) {
                            requests.push(RealGlyphRequest {
                                key,
                                face: Arc::clone(&face),
                                size_px,
                            });
                        }
                    }
                }
            } else {
                for ch in text.chars() {
                    if ch != ' ' && BuiltInFont::glyph_rows(ch).is_some() && !chars.contains(&ch) {
                        chars.push(ch);
                    }
                }
            }
        }
    }
    chars.sort_unstable();
    for ch in chars {
        let Some(rows) = BuiltInFont::glyph_rows(ch) else {
            continue;
        };
        if cursor_x + 5 > ATLAS_SIZE {
            cursor_x = 0;
            cursor_y += row_height;
            row_height = 0;
        }
        if cursor_y + 7 > ATLAS_SIZE {
            break;
        }
        let (x, y) = (cursor_x, cursor_y);
        cursor_x += 5;
        row_height = row_height.max(7);
        // Glyph cells start transparent; only '#' cells are opaque white.
        for (row_index, row) in rows.iter().enumerate() {
            for (col_index, cell) in row.bytes().enumerate() {
                let index =
                    ((y as usize + row_index) * ATLAS_SIZE as usize + x as usize + col_index) * 4;
                if cell == b'#'
                    && let Some(pixel) = bytes.get_mut(index..index + 4)
                {
                    pixel.copy_from_slice(&[255, 255, 255, 255]);
                }
            }
        }
        glyph_uvs.insert(ch, inset(x, y, 5, 7));
    }

    let mut real_glyphs = HashMap::new();
    for request in requests {
        let Some(glyph) = request.face.rasterize_glyph(request.key.1, request.size_px) else {
            continue;
        };
        let width = glyph.width;
        let height = glyph.height;
        let uv = if width > 0 && height > 0 {
            if cursor_x + width > ATLAS_SIZE {
                cursor_x = 0;
                cursor_y += row_height.max(1);
                row_height = 0;
            }
            if cursor_y + height > ATLAS_SIZE {
                continue;
            }
            let (x, y) = (cursor_x, cursor_y);
            cursor_x += width;
            row_height = row_height.max(height);
            for row in 0..height {
                for col in 0..width {
                    let coverage = glyph
                        .coverage
                        .get((row * width + col) as usize)
                        .copied()
                        .unwrap_or(0);
                    if coverage == 0 {
                        continue;
                    }
                    let index = ((y as usize + row as usize) * ATLAS_SIZE as usize
                        + x as usize
                        + col as usize)
                        * 4;
                    if let Some(pixel) = bytes.get_mut(index..index + 4) {
                        pixel.copy_from_slice(&[255, 255, 255, coverage]);
                    }
                }
            }
            inset(x, y, width, height)
        } else {
            [0.0, 0.0, 0.0, 0.0]
        };
        real_glyphs.insert(
            request.key,
            RealGlyph {
                uv,
                width,
                height,
                left: glyph.left,
                top: glyph.top,
                advance: glyph.advance,
            },
        );
    }

    let mut image_uvs = HashMap::new();
    for id in 0..images.len() {
        let image_id = ImageId(id);
        let Some(image) = images.get(image_id) else {
            continue;
        };
        if image.width() > ATLAS_SIZE || image.height() > ATLAS_SIZE {
            continue;
        }
        if cursor_x + image.width() > ATLAS_SIZE {
            cursor_x = 0;
            cursor_y += row_height;
            row_height = 0;
        }
        if cursor_y + image.height() > ATLAS_SIZE {
            continue;
        }
        let (x, y) = (cursor_x, cursor_y);
        cursor_x += image.width();
        row_height = row_height.max(image.height());
        for iy in 0..image.height() {
            for ix in 0..image.width() {
                if let Some(pixel) = image.pixel(ix, iy) {
                    let index = ((y as usize + iy as usize) * ATLAS_SIZE as usize
                        + x as usize
                        + ix as usize)
                        * 4;
                    if let Some(dst) = bytes.get_mut(index..index + 4) {
                        dst.copy_from_slice(&pixel);
                    }
                }
            }
        }
        image_uvs.insert(image_id, inset(x, y, image.width(), image.height()));
    }

    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("vanta-atlas"),
        size: wgpu::Extent3d {
            width: ATLAS_SIZE,
            height: ATLAS_SIZE,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: Some(wgpu::TextureViewDimension::D2),
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(ATLAS_SIZE * 4),
            rows_per_image: Some(ATLAS_SIZE),
        },
        wgpu::Extent3d {
            width: ATLAS_SIZE,
            height: ATLAS_SIZE,
            depth_or_array_layers: 1,
        },
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    Atlas {
        view,
        white_uv,
        image_uvs,
        glyph_uvs,
        real_glyphs,
    }
}

fn build_vertices(
    list: &DisplayList,
    images: &ImageStore,
    fonts: &FontStore,
    atlas: &Atlas,
    scale: f32,
    width: u32,
    height: u32,
) -> Vec<Vertex> {
    let mut vertices = Vec::new();
    let viewport = [0.0f32, 0.0, width as f32, height as f32];
    let mut clip_stack: Vec<[f32; 4]> = Vec::new();
    for command in &list.commands {
        let clip = clip_stack.last().copied().unwrap_or(viewport);
        match command {
            DrawCommand::FillRect { rect, color } => {
                push_quad(
                    &mut vertices,
                    *rect,
                    atlas.white_uv,
                    color_linear(*color),
                    clip,
                    scale,
                );
            }
            DrawCommand::Border {
                rect,
                edges,
                colors,
            } => {
                push_border(
                    &mut vertices,
                    *rect,
                    *edges,
                    *colors,
                    clip,
                    scale,
                    atlas.white_uv,
                );
            }
            DrawCommand::TextRun {
                rect,
                baseline,
                text,
                font_size,
                color,
                font_family,
                font_weight,
                font_italic,
            } => {
                push_text(
                    &mut vertices,
                    *rect,
                    *baseline,
                    text,
                    *font_size,
                    *color,
                    font_family,
                    *font_weight,
                    *font_italic,
                    fonts,
                    clip,
                    scale,
                    atlas,
                );
            }
            DrawCommand::Gradient { rect, kind, stops } => {
                let color = crate::display_list::gradient_average_color(*kind, stops);
                push_quad(
                    &mut vertices,
                    *rect,
                    atlas.white_uv,
                    color_linear(color),
                    clip,
                    scale,
                );
            }
            DrawCommand::Image { rect, image } => match image.and_then(|id| {
                images
                    .get(id)
                    .map(|_| (id, atlas.image_uvs.get(&id).copied()))
            }) {
                Some((_, Some(uv))) => {
                    push_quad(&mut vertices, *rect, uv, [1.0, 1.0, 1.0, 1.0], clip, scale);
                }
                _ => push_placeholder(&mut vertices, *rect, clip, scale, atlas.white_uv),
            },
            DrawCommand::PushClip { rect } => {
                let clip_rect = to_device_clip(*rect, scale, width, height);
                clip_stack.push(intersect_clip(clip, clip_rect));
            }
            DrawCommand::PopClip => {
                clip_stack.pop();
            }
        }
    }
    vertices
}

fn to_device_clip(rect: Rect, scale: f32, width: u32, height: u32) -> [f32; 4] {
    let x0 = (rect.x * scale).clamp(0.0, width as f32);
    let y0 = (rect.y * scale).clamp(0.0, height as f32);
    let x1 = (rect.right() * scale).clamp(0.0, width as f32);
    let y1 = (rect.bottom() * scale).clamp(0.0, height as f32);
    [x0, y0, x1.max(x0), y1.max(y0)]
}

fn intersect_clip(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let x0 = a[0].max(b[0]);
    let y0 = a[1].max(b[1]);
    let x1 = a[2].min(b[2]);
    let y1 = a[3].min(b[3]);
    [x0, y0, x1.max(x0), y1.max(y0)]
}

fn push_quad(
    vertices: &mut Vec<Vertex>,
    rect: Rect,
    uv: [f32; 4],
    color: [f32; 4],
    clip: [f32; 4],
    scale: f32,
) {
    if !rect.x.is_finite()
        || !rect.y.is_finite()
        || !rect.width.is_finite()
        || !rect.height.is_finite()
        || rect.width <= 0.0
        || rect.height <= 0.0
    {
        return;
    }
    let x0 = rect.x * scale;
    let y0 = rect.y * scale;
    let x1 = rect.right() * scale;
    let y1 = rect.bottom() * scale;
    let corners = [
        ([x0, y0], [uv[0], uv[1]]),
        ([x1, y0], [uv[2], uv[1]]),
        ([x1, y1], [uv[2], uv[3]]),
        ([x1, y1], [uv[2], uv[3]]),
        ([x0, y1], [uv[0], uv[3]]),
        ([x0, y0], [uv[0], uv[1]]),
    ];
    for (position, tex_coord) in corners {
        vertices.push(Vertex {
            position,
            uv: tex_coord,
            color,
            clip,
        });
    }
}

fn push_border(
    vertices: &mut Vec<Vertex>,
    rect: Rect,
    edges: vanta_layout::Edges,
    colors: crate::display_list::BorderColors,
    clip: [f32; 4],
    scale: f32,
    white_uv: [f32; 4],
) {
    let top = edges.top.max(0.0).min(rect.height);
    let bottom = edges.bottom.max(0.0).min(rect.height);
    let left = edges.left.max(0.0).min(rect.width);
    let right = edges.right.max(0.0).min(rect.width);
    let strips = [
        (Rect::new(rect.x, rect.y, rect.width, top), colors.top),
        (
            Rect::new(rect.x, rect.bottom() - bottom, rect.width, bottom),
            colors.bottom,
        ),
        (
            Rect::new(
                rect.x,
                rect.y + top,
                left,
                (rect.height - top - bottom).max(0.0),
            ),
            colors.left,
        ),
        (
            Rect::new(
                rect.right() - right,
                rect.y + top,
                right,
                (rect.height - top - bottom).max(0.0),
            ),
            colors.right,
        ),
    ];
    for (strip, color) in strips {
        push_quad(vertices, strip, white_uv, color_linear(color), clip, scale);
    }
}

#[allow(clippy::too_many_arguments)]
fn push_text(
    vertices: &mut Vec<Vertex>,
    rect: Rect,
    baseline: f32,
    text: &str,
    font_size: f32,
    color: Color,
    font_family: &[vanta_style::FontFamily],
    font_weight: f32,
    font_italic: bool,
    fonts: &FontStore,
    clip: [f32; 4],
    scale: f32,
    atlas: &Atlas,
) {
    if !font_size.is_finite() || font_size <= 0.0 {
        return;
    }
    let rgba = color_linear(color);
    if let Some(face) = fonts.select(font_family, font_weight, font_italic) {
        let face_key = Arc::as_ptr(&face) as usize;
        let size_px = (font_size * scale).max(1.0);
        let size_key = (size_px * 100.0).round() as u32;
        let baseline_px = baseline * scale;
        let mut pen = f64::from(rect.x) * f64::from(scale);
        let mut previous: Option<u16> = None;
        for ch in text.chars() {
            if let Some(glyph) = face.glyph_index(ch) {
                if let Some(left) = previous {
                    pen += f64::from(face.kerning(left, glyph)) * f64::from(size_px);
                }
                if let Some(real) = atlas.real_glyphs.get(&(face_key, glyph, size_key)) {
                    if real.width > 0 && real.height > 0 {
                        let x0 = (pen + f64::from(real.left)) as f32;
                        let y0 = baseline_px - real.top as f32;
                        push_device_quad(
                            vertices,
                            x0,
                            y0,
                            x0 + real.width as f32,
                            y0 + real.height as f32,
                            real.uv,
                            rgba,
                            clip,
                        );
                    }
                    pen += f64::from(real.advance);
                } else {
                    let advance = face.advance_width(glyph).unwrap_or(0.5) * size_px;
                    pen += f64::from(advance);
                }
                previous = Some(glyph);
            } else {
                previous = None;
                pen += f64::from(BuiltInFont::char_advance(ch, font_size) * scale);
            }
        }
        return;
    }
    // Last-resort bitmap fallback when no face is available.
    let mut pen = rect.x;
    for ch in text.chars() {
        let advance = BuiltInFont::char_advance(ch, font_size);
        if let Some(uv) = atlas.glyph_uvs.get(&ch) {
            let glyph_h = (font_size * 0.75).max(1.0);
            let glyph_w = (advance * 0.85).max(1.0);
            let left = pen + (advance - glyph_w) / 2.0;
            let top = baseline - glyph_h;
            push_quad(
                vertices,
                Rect::new(left, top, glyph_w, glyph_h),
                *uv,
                rgba,
                clip,
                scale,
            );
        }
        pen += advance;
    }
}

#[allow(clippy::too_many_arguments)]
fn push_device_quad(
    vertices: &mut Vec<Vertex>,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    uv: [f32; 4],
    color: [f32; 4],
    clip: [f32; 4],
) {
    if !x0.is_finite()
        || !y0.is_finite()
        || !x1.is_finite()
        || !y1.is_finite()
        || x1 <= x0
        || y1 <= y0
    {
        return;
    }
    let corners = [
        ([x0, y0], [uv[0], uv[1]]),
        ([x1, y0], [uv[2], uv[1]]),
        ([x1, y1], [uv[2], uv[3]]),
        ([x1, y1], [uv[2], uv[3]]),
        ([x0, y1], [uv[0], uv[3]]),
        ([x0, y0], [uv[0], uv[1]]),
    ];
    for (position, tex_coord) in corners {
        vertices.push(Vertex {
            position,
            uv: tex_coord,
            color,
            clip,
        });
    }
}

fn push_placeholder(
    vertices: &mut Vec<Vertex>,
    rect: Rect,
    clip: [f32; 4],
    scale: f32,
    white_uv: [f32; 4],
) {
    push_quad(
        vertices,
        rect,
        white_uv,
        color_linear(Color::rgba(0xE6, 0xE6, 0xE6, 1.0)),
        clip,
        scale,
    );
    let border = Color::rgba(0x80, 0x80, 0x80, 1.0);
    let t = rect.width.min(rect.height).min(1.0);
    push_quad(
        vertices,
        Rect::new(rect.x, rect.y, rect.width, t),
        white_uv,
        color_linear(border),
        clip,
        scale,
    );
    push_quad(
        vertices,
        Rect::new(rect.x, rect.bottom() - t, rect.width, t),
        white_uv,
        color_linear(border),
        clip,
        scale,
    );
    push_quad(
        vertices,
        Rect::new(rect.x, rect.y, t, rect.height),
        white_uv,
        color_linear(border),
        clip,
        scale,
    );
    push_quad(
        vertices,
        Rect::new(rect.right() - t, rect.y, t, rect.height),
        white_uv,
        color_linear(border),
        clip,
        scale,
    );
}

/// Minimal executor for wgpu's async request methods on native targets.
pub(crate) fn block_on<F: std::future::Future>(future: F) -> F::Output {
    use std::task::{Context, Poll, Waker};
    let mut context = Context::from_waker(Waker::noop());
    let mut future = std::pin::pin!(future);
    loop {
        match future.as_mut().poll(&mut context) {
            Poll::Ready(value) => return value,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}
