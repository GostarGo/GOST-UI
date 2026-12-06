//! wgpu 30 GPU backend. Headless first; surface integration follows.

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

use gost_core::geometry::Rect;
use gost_core::path::{IconData, PathCommand};
use gost_core::{Color, Size};
pub mod parity;
pub mod surface;

use gost_render::{ImageData, ImageHandle, destination_rect, source_rect};

pub use surface::GpuSurface;

use wgpu::util::DeviceExt;
use wgpu::{
    BufferDescriptor, BufferUsages, Color as WgpuColor, CommandEncoderDescriptor, DeviceDescriptor,
    ExperimentalFeatures, Extent3d, Features, Instance, InstanceDescriptor, Limits, LoadOp,
    MemoryHints, Operations, PollType, PowerPreference, RenderPassColorAttachment,
    RenderPassDescriptor, RequestAdapterOptions, StoreOp, TexelCopyBufferInfo,
    TexelCopyBufferLayout, TexelCopyTextureInfo, TextureDescriptor, TextureDimension,
    TextureFormat, TextureUsages, Trace,
};

#[derive(Debug)]
pub enum GpuError {
    Init(String),
    Copy(String),
    Io(String),
    Png(String),
}

impl std::fmt::Display for GpuError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Init(error) => write!(f, "gpu init: {error}"),
            Self::Copy(error) => write!(f, "gpu copy: {error}"),
            Self::Io(error) => write!(f, "io: {error}"),
            Self::Png(error) => write!(f, "png: {error}"),
        }
    }
}

impl std::error::Error for GpuError {}

pub struct GpuContext {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub adapter_name: String,
    pub backend: wgpu::Backend,
}

impl GpuContext {
    pub fn headless() -> Result<Self, GpuError> {
        let instance = Instance::new(InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions {
            power_preference: PowerPreference::LowPower,
            force_fallback_adapter: false,
            compatible_surface: None,
            apply_limit_buckets: false,
        }))
        .map_err(|error| GpuError::Init(error.to_string()))?;
        let info = adapter.get_info();
        let (device, queue) = pollster::block_on(adapter.request_device(&DeviceDescriptor {
            label: Some("gost-render-gpu"),
            required_features: Features::empty(),
            required_limits: Limits::default(),
            experimental_features: ExperimentalFeatures::disabled(),
            memory_hints: MemoryHints::default(),
            trace: Trace::Off,
        }))
        .map_err(|error| GpuError::Init(error.to_string()))?;
        Ok(Self {
            device,
            queue,
            adapter_name: info.name,
            backend: info.backend,
        })
    }
}

/// Renders a solid clear to a texture and reads it back (headless smoke test).
pub fn clear_to_rgba(context: &GpuContext, size: Size, color: Color) -> Result<Vec<u8>, GpuError> {
    let width = size.width.max(1.0) as u32;
    let height = size.height.max(1.0) as u32;
    let texture = context.device.create_texture(&TextureDescriptor {
        label: Some("gost-gpu-target"),
        size: Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba8Unorm,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let mut encoder = context
        .device
        .create_command_encoder(&CommandEncoderDescriptor {
            label: Some("clear"),
        });
    {
        let _pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("gost-gpu-clear"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(WgpuColor {
                        r: f64::from(color.r) / 255.0,
                        g: f64::from(color.g) / 255.0,
                        b: f64::from(color.b) / 255.0,
                        a: f64::from(color.a) / 255.0,
                    }),
                    store: StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
    }
    context.queue.submit(Some(encoder.finish()));

    let unpadded_bytes_per_row = width * 4;
    let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(256) * 256;
    let buffer = context.device.create_buffer(&BufferDescriptor {
        label: Some("gost-gpu-readback"),
        size: u64::from(padded_bytes_per_row) * u64::from(height),
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = context
        .device
        .create_command_encoder(&CommandEncoderDescriptor {
            label: Some("readback"),
        });
    encoder.copy_texture_to_buffer(
        TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        TexelCopyBufferInfo {
            buffer: &buffer,
            layout: TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_bytes_per_row),
                rows_per_image: Some(height),
            },
        },
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    context.queue.submit(Some(encoder.finish()));
    let slice = buffer.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    context
        .device
        .poll(PollType::wait_indefinitely())
        .map_err(|error| GpuError::Copy(error.to_string()))?;
    let data = slice
        .get_mapped_range()
        .map_err(|error| GpuError::Copy(error.to_string()))?;
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for row in 0..height {
        let start = (row * padded_bytes_per_row) as usize;
        pixels.extend_from_slice(&data[start..start + unpadded_bytes_per_row as usize]);
    }
    drop(data);
    buffer.unmap();
    Ok(pixels)
}

pub fn save_rgba(
    path: impl AsRef<Path>,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<(), GpuError> {
    let file = std::fs::File::create(path).map_err(|error| GpuError::Io(error.to_string()))?;
    let mut encoder = png::Encoder::new(file, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder
        .write_header()
        .map_err(|error| GpuError::Png(error.to_string()))?;
    writer
        .write_image_data(rgba)
        .map_err(|error| GpuError::Png(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Headless context for tests.
    ///
    /// Locally a missing adapter only skips. With `GOST_REQUIRE_GPU=1` (what CI
    /// sets) a missing adapter fails the run, so a GPU job can never report a
    /// green suite while having rendered nothing.
    fn test_context() -> Option<GpuContext> {
        match GpuContext::headless() {
            Ok(context) => Some(context),
            Err(error) => {
                if std::env::var("GOST_REQUIRE_GPU").as_deref() == Ok("1") {
                    panic!("GOST_REQUIRE_GPU=1 but no wgpu adapter: {error}");
                }
                eprintln!("skip: no wgpu adapter ({error})");
                None
            }
        }
    }

    #[test]
    fn renders_rect_and_text() {
        use gost_core::geometry::Rect;
        use gost_core::paint::Paint;
        use gost_core::style::{TextStyle, Weight};
        use gost_render::{Primitive, Scene};

        let Some(context) = test_context() else {
            return;
        };
        let mut scene = Scene::default();
        scene.push(Primitive::Fill {
            rect: Rect::new(10.0, 10.0, 120.0, 60.0),
            radius: gost_core::Corners::all(12.0),
            paint: Paint::Solid(Color::hex(0x7E24FD)),
        });
        scene.push(Primitive::Text {
            rect: Rect::new(20.0, 24.0, 100.0, 30.0),
            text: "Demo".to_string(),
            style: TextStyle::new(18.0).weight(Weight::Bold),
            color: Color::WHITE,
            opacity: 1.0,
        });
        let fonts = FontRegistry::embedded();
        let pixels = render_scene_headless(&context, &scene, Size::new(160.0, 90.0), &fonts)
            .expect("render");
        assert_eq!(pixels.len(), 160 * 90 * 4);
        let (pixels, _) = pixels.as_chunks::<4>();
        let colored = pixels.iter().filter(|pixel| pixel[3] > 0).count();
        assert!(colored > 100, "expected rendered pixels, got {colored}");
    }

    /// Guards against "the GPU drew something, just not the scene": fills must
    /// land where the scene says and must not bleed outside their rect.
    #[test]
    fn rendered_pixels_match_scene_geometry() {
        use gost_core::geometry::Rect;
        use gost_core::paint::Paint;
        use gost_render::{Primitive, Scene};

        let Some(context) = test_context() else {
            return;
        };
        let size = Size::new(64.0, 64.0);
        let mut scene = Scene::default();
        scene.push(Primitive::Fill {
            rect: Rect::new(8.0, 8.0, 32.0, 32.0),
            radius: gost_core::Corners::ZERO,
            paint: Paint::Solid(Color::hex(0x00FF00)),
        });
        let fonts = FontRegistry::embedded();
        let pixels = render_scene_headless(&context, &scene, size, &fonts).expect("render");
        let (pixels, _) = pixels.as_chunks::<4>();
        let at = |x: usize, y: usize| pixels[y * 64 + x];
        // Pure channel endpoints (0x00/0xFF) are fixed points of the sRGB
        // transfer, so this stays valid whatever gamma path the shader takes.
        let inside = at(24, 24);
        assert!(
            inside[1] > 240 && inside[0] < 8 && inside[2] < 8 && inside[3] > 240,
            "inside the fill must be opaque green, got {inside:?}"
        );
        for (label, pixel) in [("above", at(2, 2)), ("right", at(50, 50))] {
            assert!(
                pixel[3] < 8,
                "the {label} pixel must stay cleared/transparent, got {pixel:?}"
            );
        }
    }

    /// The WGSL instance and the Rust struct are two descriptions of one
    /// memory layout, and nothing in the compiler connects them: a field added
    /// on one side only makes the shader read garbage, silently, on GPUs that
    /// happen to have room. This test is the connection.
    #[test]
    fn rect_instance_layout_matches_shader() {
        assert_eq!(
            std::mem::size_of::<RectInstance>(),
            160,
            "the rect shader reads offsets 0..160; if this changes, the              VertexAttribute offsets and the WGSL struct must change with it"
        );
        assert_eq!(std::mem::offset_of!(RectInstance, rect), 0);
        assert_eq!(std::mem::offset_of!(RectInstance, fill), 16);
        assert_eq!(std::mem::offset_of!(RectInstance, fill2), 32);
        assert_eq!(std::mem::offset_of!(RectInstance, fill3), 48);
        assert_eq!(std::mem::offset_of!(RectInstance, gradient), 64);
        assert_eq!(std::mem::offset_of!(RectInstance, border), 80);
        assert_eq!(std::mem::offset_of!(RectInstance, clip_rect), 96);
        assert_eq!(std::mem::offset_of!(RectInstance, radii), 112);
        assert_eq!(std::mem::offset_of!(RectInstance, border_width), 128);
        assert_eq!(std::mem::offset_of!(RectInstance, clip_radius), 132);
        assert_eq!(std::mem::offset_of!(RectInstance, gradient2), 144);
    }

    #[test]
    fn headless_clear_works() {
        let Some(context) = test_context() else {
            return;
        };
        eprintln!("adapter: {} ({:?})", context.adapter_name, context.backend);
        let pixels =
            clear_to_rgba(&context, Size::new(16.0, 16.0), Color::hex(0x112233)).expect("clear");
        assert_eq!(pixels.len(), 16 * 16 * 4);
        assert!(pixels[0] > 0);
    }
}

// ---------------------------------------------------------------------------
// Scene renderer: SDF rounded rects + glyph atlas.
// ---------------------------------------------------------------------------

use bytemuck::{Pod, Zeroable};
use gost_core::paint::Paint;
use gost_render::{Primitive, Scene};
use gost_text::FontRegistry;

const ATLAS_SIZE: u32 = 1024;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    screen: [f32; 2],
    _pad: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct RectInstance {
    rect: [f32; 4],
    fill: [f32; 4],
    fill2: [f32; 4],
    fill3: [f32; 4],
    gradient: [f32; 4],
    border: [f32; 4],
    clip_rect: [f32; 4],
    /// (top_left, top_right, bottom_right, bottom_left). A single scalar used
    /// to be passed — the maximum of the four — which silently rounded every
    /// other corner to it; the parity corpus caught that as 172 wrong pixels
    /// and a 255-level difference on one case.
    radii: [f32; 4],
    border_width: f32,
    clip_radius: f32,
    /// Explicit padding, not a compiler courtesy: a Rust `[f32; 4]` has an
    /// alignment of 4 while a WGSL `vec4` requires 16, so without these two
    /// floats `gradient2` lands at 140 and the shader reads past the instance
    /// row. `rect_instance_layout_matches_shader` is what keeps the two
    /// descriptions honest about it.
    _pad: [f32; 2],
    /// Extra gradient parameters that do not fit in `gradient`: linear start
    /// point (xy) and sweep angles (xy), in the rect's local space.
    gradient2: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ImageInstance {
    rect: [f32; 4],
    uv: [f32; 4],
    opacity: f32,
    clip_rect: [f32; 4],
    clip_radius: f32,
    _pad: [f32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct TextInstance {
    rect: [f32; 4],
    uv: [f32; 4],
    color: [f32; 4],
    clip_rect: [f32; 4],
    clip_radius: f32,
    _pad: [f32; 3],
}

fn rasterize_icon(data: &IconData, width: u32, height: u32) -> Option<Vec<u8>> {
    let mut pixmap = tiny_skia::Pixmap::new(width, height)?;
    let sx = width as f32 / data.view_box.width.max(1.0);
    let sy = height as f32 / data.view_box.height.max(1.0);
    let paint = tiny_skia::Paint {
        shader: tiny_skia::Shader::SolidColor(tiny_skia::Color::WHITE),
        anti_alias: true,
        ..tiny_skia::Paint::default()
    };
    for shape in &data.shapes {
        let mut builder = tiny_skia::PathBuilder::new();
        for command in &shape.path.commands {
            match *command {
                PathCommand::MoveTo(point) => {
                    builder.move_to(point.x * sx, point.y * sy);
                }
                PathCommand::LineTo(point) => {
                    builder.line_to(point.x * sx, point.y * sy);
                }
                PathCommand::QuadTo(control, point) => {
                    builder.quad_to(control.x * sx, control.y * sy, point.x * sx, point.y * sy);
                }
                PathCommand::CubicTo(c1, c2, point) => {
                    builder.cubic_to(
                        c1.x * sx,
                        c1.y * sy,
                        c2.x * sx,
                        c2.y * sy,
                        point.x * sx,
                        point.y * sy,
                    );
                }
                PathCommand::Close => builder.close(),
            }
        }
        let Some(path) = builder.finish() else {
            continue;
        };
        if shape.fill {
            pixmap.fill_path(
                &path,
                &paint,
                tiny_skia::FillRule::Winding,
                tiny_skia::Transform::identity(),
                None,
            );
        }
        if let Some(stroke_width) = shape.stroke {
            let stroke = tiny_skia::Stroke {
                width: (stroke_width * (sx + sy) * 0.5).max(0.5),
                line_cap: tiny_skia::LineCap::Round,
                line_join: tiny_skia::LineJoin::Round,
                ..tiny_skia::Stroke::default()
            };
            pixmap.stroke_path(
                &path,
                &paint,
                &stroke,
                tiny_skia::Transform::identity(),
                None,
            );
        }
    }
    let (pixels, _) = pixmap.data().as_chunks::<4>();
    Some(pixels.iter().map(|pixel| pixel[3]).collect())
}

fn icon_hash(data: &IconData) -> u64 {
    let mut hasher = DefaultHasher::new();
    data.view_box.width.to_bits().hash(&mut hasher);
    data.view_box.height.to_bits().hash(&mut hasher);
    for shape in &data.shapes {
        shape.fill.hash(&mut hasher);
        shape.stroke.map(f32::to_bits).hash(&mut hasher);
        for command in &shape.path.commands {
            match command {
                PathCommand::MoveTo(point) | PathCommand::LineTo(point) => {
                    0u8.hash(&mut hasher);
                    point.x.to_bits().hash(&mut hasher);
                    point.y.to_bits().hash(&mut hasher);
                }
                PathCommand::QuadTo(control, point) => {
                    1u8.hash(&mut hasher);
                    control.x.to_bits().hash(&mut hasher);
                    control.y.to_bits().hash(&mut hasher);
                    point.x.to_bits().hash(&mut hasher);
                    point.y.to_bits().hash(&mut hasher);
                }
                PathCommand::CubicTo(a, b, point) => {
                    2u8.hash(&mut hasher);
                    a.x.to_bits().hash(&mut hasher);
                    a.y.to_bits().hash(&mut hasher);
                    b.x.to_bits().hash(&mut hasher);
                    b.y.to_bits().hash(&mut hasher);
                    point.x.to_bits().hash(&mut hasher);
                    point.y.to_bits().hash(&mut hasher);
                }
                PathCommand::Close => 3u8.hash(&mut hasher),
            }
        }
    }
    hasher.finish()
}

fn pack_mask(
    atlas: &mut [u8],
    alpha: &[u8],
    width: u32,
    height: u32,
    cursor: &mut (u32, u32, u32),
) -> Option<[f32; 4]> {
    if width + 2 > ATLAS_SIZE || height + 2 > ATLAS_SIZE {
        return None;
    }
    if cursor.0 + width + 1 > ATLAS_SIZE {
        cursor.0 = 1;
        cursor.1 += cursor.2 + 1;
        cursor.2 = 0;
    }
    if cursor.1 + height + 1 > ATLAS_SIZE {
        return None;
    }
    for row in 0..height {
        let source = (row * width) as usize;
        let target = ((cursor.1 + row) * ATLAS_SIZE + cursor.0) as usize;
        atlas[target..target + width as usize]
            .copy_from_slice(&alpha[source..source + width as usize]);
    }
    let uv = [
        cursor.0 as f32 / ATLAS_SIZE as f32,
        cursor.1 as f32 / ATLAS_SIZE as f32,
        (cursor.0 + width) as f32 / ATLAS_SIZE as f32,
        (cursor.1 + height) as f32 / ATLAS_SIZE as f32,
    ];
    cursor.0 += width + 1;
    cursor.2 = cursor.2.max(height);
    Some(uv)
}

/// Separate from the glyph atlas on purpose: glyph masks are single-channel,
/// images are RGBA, and one texture for both would either waste 4x the atlas
/// on text or force a channel swizzle in the hot shader.
const IMAGE_ATLAS_SIZE: u32 = 512;

const IMAGE_SHADER: &str = r##"
struct Globals { screen: vec2<f32>, _pad: vec2<f32> };
@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(0) var atlas: texture_2d<f32>;
@group(1) @binding(1) var samp: sampler;

struct Instance {
  @location(0) rect: vec4<f32>,
  @location(1) uv: vec4<f32>,
  @location(2) opacity: f32,
  @location(3) clip_rect: vec4<f32>,
  @location(4) clip_radius: f32,
};
struct Out {
  @builtin(position) pos: vec4<f32>,
  @location(0) uv: vec2<f32>,
  @location(1) opacity: f32,
  @location(2) clip_rect: vec4<f32>,
  @location(3) clip_radius: f32,
  @location(4) world: vec2<f32>,
};

fn clip_mask(p: vec2<f32>, rect: vec4<f32>, radius: f32) -> f32 {
  if rect.z <= 0.0 || rect.w <= 0.0 { return 0.0; }
  let half = rect.zw * 0.5;
  let center = rect.xy + half;
  let r = min(radius, min(half.x, half.y));
  let q = abs(p - center) - (half - vec2<f32>(r));
  let d = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
  return 1.0 - smoothstep(-1.0, 1.0, d);
}

@vertex
fn vs(@builtin(vertex_index) vi: u32, inst: Instance) -> Out {
  var corners = array<vec2<f32>, 6>(
    vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(0.0, 1.0),
    vec2(0.0, 1.0), vec2(1.0, 0.0), vec2(1.0, 1.0)
  );
  let c = corners[vi];
  let p = inst.rect.xy + c * inst.rect.zw;
  var out: Out;
  out.pos = vec4(p.x / globals.screen.x * 2.0 - 1.0, 1.0 - p.y / globals.screen.y * 2.0, 0.0, 1.0);
  out.uv = mix(inst.uv.xy, inst.uv.zw, c);
  out.opacity = inst.opacity;
  out.clip_rect = inst.clip_rect;
  out.clip_radius = inst.clip_radius;
  out.world = p;
  return out;
}

@fragment
fn fs(in: Out) -> @location(0) vec4<f32> {
  let clip_a = clip_mask(in.world, in.clip_rect, in.clip_radius);
  if clip_a <= 0.001 { return vec4<f32>(0.0); }
  let texel = textureSample(atlas, samp, in.uv);
  let a = texel.a * in.opacity * clip_a;
  if a <= 0.001 { return vec4<f32>(0.0); }
  return vec4<f32>(texel.rgb, a);
}
"##;

const RECT_SHADER: &str = r#"
struct Globals { screen: vec2<f32>, _pad: vec2<f32> };
@group(0) @binding(0) var<uniform> globals: Globals;

struct Instance {
  @location(0) rect: vec4<f32>,
  @location(1) fill: vec4<f32>,
  @location(2) border: vec4<f32>,
  @location(3) radii: vec4<f32>,
  @location(4) border_width: f32,
  @location(5) fill2: vec4<f32>,
  @location(6) gradient: vec4<f32>,
  @location(7) fill3: vec4<f32>,
  @location(8) clip_rect: vec4<f32>,
  @location(9) clip_radius: f32,
  @location(11) gradient2: vec4<f32>,
};
struct Out {
  @builtin(position) pos: vec4<f32>,
  @location(0) local: vec2<f32>,
  @location(1) size: vec2<f32>,
  @location(2) fill: vec4<f32>,
  @location(3) border: vec4<f32>,
  @location(4) radii: vec4<f32>,
  @location(5) border_width: f32,
  @location(6) fill2: vec4<f32>,
  @location(7) gradient: vec4<f32>,
  @location(8) fill3: vec4<f32>,
  @location(9) clip_rect: vec4<f32>,
  @location(10) clip_radius: f32,
  @location(11) world: vec2<f32>,
  @location(12) gradient2: vec4<f32>,
};

fn clip_mask(p: vec2<f32>, rect: vec4<f32>, radius: f32) -> f32 {
  if rect.z <= 0.0 || rect.w <= 0.0 { return 0.0; }
  let half = rect.zw * 0.5;
  let center = rect.xy + half;
  let r = min(radius, min(half.x, half.y));
  let q = abs(p - center) - (half - vec2<f32>(r));
  let d = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
  return 1.0 - smoothstep(-1.0, 1.0, d);
}

@vertex
fn vs(@builtin(vertex_index) vi: u32, inst: Instance) -> Out {
  var corners = array<vec2<f32>, 6>(
    vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(0.0, 1.0),
    vec2(0.0, 1.0), vec2(1.0, 0.0), vec2(1.0, 1.0)
  );
  let c = corners[vi];
  let p = inst.rect.xy + c * inst.rect.zw;
  var out: Out;
  out.pos = vec4(p.x / globals.screen.x * 2.0 - 1.0, 1.0 - p.y / globals.screen.y * 2.0, 0.0, 1.0);
  out.local = c * inst.rect.zw;
  out.size = inst.rect.zw;
  out.fill = inst.fill;
  out.border = inst.border;
  out.radii = inst.radii;
  out.border_width = inst.border_width;
  out.fill2 = inst.fill2;
  out.gradient = inst.gradient;
  out.fill3 = inst.fill3;
  out.clip_rect = inst.clip_rect;
  out.clip_radius = inst.clip_radius;
  out.world = p;
  out.gradient2 = inst.gradient2;
  return out;
}

@fragment
fn fs(in: Out) -> @location(0) vec4<f32> {
  let clip_a = clip_mask(in.world, in.clip_rect, in.clip_radius);
  if clip_a <= 0.001 { return vec4<f32>(0.0); }
  let half = in.size * 0.5;
  // Per-corner radius. The SDF is exact inside each quadrant; at the
  // mid-lines between quadrants with very different radii the distance can
  // step, which is the price of doing this in one tap and is why the corpus
  // keeps an asymmetric-radius case.
  let right = in.local.x > half.x;
  let bottom = in.local.y > half.y;
  var r = select(in.radii.x, in.radii.y, right);
  r = select(r, in.radii.z, right && bottom);
  r = select(r, in.radii.w, bottom && !right);
  r = min(r, min(half.x, half.y));
  let p = abs(in.local - half) - (half - vec2<f32>(r));
  let d = length(max(p, vec2<f32>(0.0))) + min(max(p.x, p.y), 0.0) - r;
  let outer = 1.0 - smoothstep(-1.0, 1.0, d);
  // The stroke is centred on the shape's edge, like the CPU path's
  // `stroke_path` (tiny-skia strokes are centred by definition). The band
  // used to lie entirely inside, which moved every border by half its width
  // and showed up as 656 mismatched pixels in the parity corpus.
  let hw = in.border_width * 0.5;
  let inner = 1.0 - smoothstep(-1.0, 1.0, d + hw);
  let band = 1.0 - smoothstep(-1.0, 1.0, d - hw);
  let border_a = clamp(band - inner, 0.0, 1.0) * in.border.a;
  // Gradient parameterisation in the rect's LOCAL pixel space, which is the
  // space the CPU path uses (tiny-skia gets `transform = translate(rect.xy)`
  // and the points as given). Three separate defects lived here: linear was
  // a fixed 45-degree ramp regardless of start/end, radial was normalised by
  // the rect size (wrong for non-square rects), and sweep was not implemented
  // at all - `paint_stops` sent kind 0, so a sweep rendered as a flat fill of
  // its last stop.
  var t = 0.0;
  if in.gradient.x > 0.5 && in.gradient.x < 1.5 {
    let dir = in.gradient.yz;
    let len = max(in.gradient.w, 0.001);
    t = clamp(dot(in.local - in.gradient2.xy, normalize(dir)) / len, 0.0, 1.0);
  } else if in.gradient.x > 1.5 && in.gradient.x < 2.5 {
    t = clamp(distance(in.local, in.gradient.yz) / max(in.gradient.w, 0.001), 0.0, 1.0);
  } else if in.gradient.x > 2.5 {
    // `from` is a reserved word in WGSL, which the shader compiler discovers
    // at runtime, not at build time.
    let angle_start = in.gradient2.x;
    let angle_end = in.gradient2.y;
    let angle = atan2(in.local.y - in.gradient.y, in.local.x - in.gradient.z) * 57.29578;
    let span = angle_end - angle_start;
    var relative = angle - angle_start;
    if (span > 0.0) {
      while (relative < 0.0) { relative = relative + 360.0; }
      t = clamp(relative / max(span, 0.001), 0.0, 1.0);
    } else {
      while (relative > 0.0) { relative = relative - 360.0; }
      t = clamp(relative / min(span, -0.001), 0.0, 1.0);
    }
  }
  let fill = select(mix(in.fill, in.fill2, t * 2.0), mix(in.fill2, in.fill3, (t - 0.5) * 2.0), t >= 0.5);
  let fill_a = inner * fill.a;
  let out_a = (fill_a + border_a * (1.0 - fill_a)) * clip_a;
  if out_a <= 0.001 { return vec4<f32>(0.0); }
  let rgb = (fill.rgb * fill_a + in.border.rgb * border_a * (1.0 - fill_a)) / max(fill_a + border_a * (1.0 - fill_a), 0.001);
  return vec4<f32>(rgb, out_a);
}
"#;

const TEXT_SHADER: &str = r#"
struct Globals { screen: vec2<f32>, _pad: vec2<f32> };
@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(0) var atlas: texture_2d<f32>;
@group(1) @binding(1) var samp: sampler;

struct Instance {
  @location(0) rect: vec4<f32>,
  @location(1) uv: vec4<f32>,
  @location(2) color: vec4<f32>,
  @location(3) clip_rect: vec4<f32>,
  @location(4) clip_radius: f32,
};
struct Out {
  @builtin(position) pos: vec4<f32>,
  @location(0) uv: vec2<f32>,
  @location(1) color: vec4<f32>,
  @location(2) clip_rect: vec4<f32>,
  @location(3) clip_radius: f32,
  @location(4) world: vec2<f32>,
};

fn clip_mask(p: vec2<f32>, rect: vec4<f32>, radius: f32) -> f32 {
  if rect.z <= 0.0 || rect.w <= 0.0 { return 0.0; }
  let half = rect.zw * 0.5;
  let center = rect.xy + half;
  let r = min(radius, min(half.x, half.y));
  let q = abs(p - center) - (half - vec2<f32>(r));
  let d = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
  return 1.0 - smoothstep(-1.0, 1.0, d);
}

@vertex
fn vs(@builtin(vertex_index) vi: u32, inst: Instance) -> Out {
  var corners = array<vec2<f32>, 6>(
    vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(0.0, 1.0),
    vec2(0.0, 1.0), vec2(1.0, 0.0), vec2(1.0, 1.0)
  );
  let c = corners[vi];
  let p = inst.rect.xy + c * inst.rect.zw;
  var out: Out;
  out.pos = vec4(p.x / globals.screen.x * 2.0 - 1.0, 1.0 - p.y / globals.screen.y * 2.0, 0.0, 1.0);
  out.uv = mix(inst.uv.xy, inst.uv.zw, c);
  out.color = inst.color;
  out.clip_rect = inst.clip_rect;
  out.clip_radius = inst.clip_radius;
  out.world = p;
  return out;
}

@fragment
fn fs(in: Out) -> @location(0) vec4<f32> {
  let clip_a = clip_mask(in.world, in.clip_rect, in.clip_radius);
  if clip_a <= 0.001 { return vec4<f32>(0.0); }
  let a = textureSample(atlas, samp, in.uv).r;
  return vec4<f32>(in.color.rgb, in.color.a * a * clip_a);
}
"#;

pub struct GpuRenderer {
    rect_pipeline: wgpu::RenderPipeline,
    text_pipeline: wgpu::RenderPipeline,
    globals: wgpu::Buffer,
    globals_bind: wgpu::BindGroup,
    atlas_texture: wgpu::Texture,
    atlas_bind: wgpu::BindGroup,
    atlas_data: Vec<u8>,
    atlas_cache: HashMap<AtlasKey, AtlasEntry>,
    atlas_cursor: (u32, u32, u32),
    atlas_dirty: bool,
    atlas_full: bool,
    image_pipeline: wgpu::RenderPipeline,
    image_texture: wgpu::Texture,
    image_bind: wgpu::BindGroup,
    image_data: Vec<u8>,
    /// Registered images: handle -> normalized UV of its atlas slot.
    image_cache: HashMap<ImageHandle, [f32; 4]>,
    /// Decoded pixels, kept until the handle is re-registered.
    images_data: HashMap<ImageHandle, ImageData>,
    image_cursor: (u32, u32, u32),
    image_dirty: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum AtlasKey {
    /// (glyph id, face, size bits). The face index replaced the character:
    /// a ligature is one glyph for several characters, so keying the atlas by
    /// `char` could not represent it, and the weight is now implied by the
    /// face rather than carried separately.
    Glyph(u16, u16, u32),
    Icon(u64, u32, u32),
}

#[derive(Clone, Copy, Debug)]
struct AtlasEntry {
    uv: [f32; 4],
    width: u32,
    height: u32,
    left: i32,
    top: i32,
}

#[derive(Clone, Copy)]
struct ClipState {
    rect: Rect,
    radius: f32,
}

fn clip_values(clips: &[ClipState]) -> ([f32; 4], f32) {
    let state = clips.last().copied().unwrap_or(ClipState {
        rect: Rect::new(0.0, 0.0, 100_000.0, 100_000.0),
        radius: 0.0,
    });
    (
        [
            state.rect.x,
            state.rect.y,
            state.rect.width,
            state.rect.height,
        ],
        state.radius,
    )
}

impl GpuRenderer {
    pub fn new(context: &GpuContext, format: TextureFormat) -> Self {
        let device = &context.device;
        let globals = device.create_buffer(&BufferDescriptor {
            label: Some("globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals-layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let globals_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals-bind"),
            layout: &globals_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            }],
        });

        let atlas_texture = device.create_texture(&TextureDescriptor {
            label: Some("glyph-atlas"),
            size: Extent3d {
                width: ATLAS_SIZE,
                height: ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::R8Unorm,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let atlas_view = atlas_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("glyph-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let atlas_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("atlas-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let atlas_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("atlas-bind"),
            layout: &atlas_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });

        let rect_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("rect-shader"),
            source: wgpu::ShaderSource::Wgsl(RECT_SHADER.into()),
        });
        let text_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("text-shader"),
            source: wgpu::ShaderSource::Wgsl(TEXT_SHADER.into()),
        });

        let rect_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rect-pipeline-layout"),
            bind_group_layouts: &[Some(&globals_layout)],
            immediate_size: 0,
        });
        let text_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("text-pipeline-layout"),
            bind_group_layouts: &[Some(&globals_layout), Some(&atlas_layout)],
            immediate_size: 0,
        });
        // Images share the text layout: same globals uniform, same sampler
        // and atlas bind shape, different texture contents and shader.
        let image_layout = text_layout.clone();

        let rect_buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<RectInstance>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &[
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 0,
                    shader_location: 0,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 16,
                    shader_location: 1,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 32,
                    shader_location: 5,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 48,
                    shader_location: 7,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 64,
                    shader_location: 6,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 80,
                    shader_location: 2,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 96,
                    shader_location: 8,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 112,
                    shader_location: 3,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32,
                    offset: 128,
                    shader_location: 4,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32,
                    offset: 132,
                    shader_location: 9,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 144,
                    shader_location: 11,
                },
            ],
        })];
        let text_buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<TextInstance>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &[
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 0,
                    shader_location: 0,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 16,
                    shader_location: 1,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 32,
                    shader_location: 2,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 48,
                    shader_location: 3,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32,
                    offset: 64,
                    shader_location: 4,
                },
            ],
        })];

        let rect_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("rect-pipeline"),
            layout: Some(&rect_layout),
            vertex: wgpu::VertexState {
                module: &rect_module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &rect_buffers,
            },
            fragment: Some(wgpu::FragmentState {
                module: &rect_module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let text_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("text-pipeline"),
            layout: Some(&text_layout),
            vertex: wgpu::VertexState {
                module: &text_module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &text_buffers,
            },
            fragment: Some(wgpu::FragmentState {
                module: &text_module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let image_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("image-atlas"),
            size: wgpu::Extent3d {
                width: IMAGE_ATLAS_SIZE,
                height: IMAGE_ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let image_view = image_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let image_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("image-bind"),
            layout: &atlas_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&image_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let image_buffers = [wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<ImageInstance>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![
                0 => Float32x4,
                1 => Float32x4,
                2 => Float32,
                3 => Float32x4,
                4 => Float32
            ],
        }];
        let image_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("image-shader"),
            source: wgpu::ShaderSource::Wgsl(IMAGE_SHADER.into()),
        });
        let image_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("image-pipeline"),
            layout: Some(&image_layout),
            vertex: wgpu::VertexState {
                module: &image_module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(image_buffers[0].clone())],
            },
            fragment: Some(wgpu::FragmentState {
                module: &image_module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        Self {
            rect_pipeline,
            text_pipeline,
            globals,
            globals_bind,
            atlas_texture,
            atlas_bind,
            atlas_data: vec![0; (ATLAS_SIZE * ATLAS_SIZE) as usize],
            atlas_cache: HashMap::new(),
            atlas_cursor: (1, 1, 0),
            atlas_dirty: true,
            atlas_full: false,
            image_pipeline,
            image_texture,
            image_bind,
            image_data: vec![0; (IMAGE_ATLAS_SIZE * IMAGE_ATLAS_SIZE * 4) as usize],
            image_cache: HashMap::new(),
            images_data: HashMap::new(),
            image_cursor: (0, 0, 0),
            image_dirty: true,
        }
    }

    /// UV slot for a registered image, packing its RGBA into the image atlas
    /// on first use. `None` when the caller never registered the handle or the
    /// atlas is full: the primitive then paints nothing, which a parity case
    /// would report as pixels, not as silence.
    fn image_uv(&mut self, handle: ImageHandle) -> Option<[f32; 4]> {
        if let Some(uv) = self.image_cache.get(&handle) {
            return Some(*uv);
        }
        let data = self.images_data.get(&handle)?.clone();
        let (w, h) = (data.width.max(1), data.height.max(1));
        if self.image_cursor.0 + w > IMAGE_ATLAS_SIZE {
            self.image_cursor.0 = 0;
            self.image_cursor.1 += self.image_cursor.2 + 1;
            self.image_cursor.2 = 0;
        }
        if self.image_cursor.1 + h > IMAGE_ATLAS_SIZE || w > IMAGE_ATLAS_SIZE {
            return None;
        }
        for row in 0..h {
            let src = (row * w * 4) as usize;
            let dst = (((self.image_cursor.1 + row) * IMAGE_ATLAS_SIZE + self.image_cursor.0) * 4)
                as usize;
            let len = (w * 4) as usize;
            self.image_data[dst..dst + len].copy_from_slice(&data.rgba[src..src + len]);
        }
        let uv = [
            self.image_cursor.0 as f32 / IMAGE_ATLAS_SIZE as f32,
            self.image_cursor.1 as f32 / IMAGE_ATLAS_SIZE as f32,
            (self.image_cursor.0 + w) as f32 / IMAGE_ATLAS_SIZE as f32,
            (self.image_cursor.1 + h) as f32 / IMAGE_ATLAS_SIZE as f32,
        ];
        self.image_cursor.0 += w;
        self.image_cursor.2 = self.image_cursor.2.max(h);
        self.image_cache.insert(handle, uv);
        self.image_dirty = true;
        Some(uv)
    }

    fn reset_atlas(&mut self) {
        self.atlas_data.fill(0);
        self.atlas_cache.clear();
        self.atlas_cursor = (1, 1, 0);
        self.atlas_dirty = true;
        self.atlas_full = false;
    }

    fn cached_mask(&self, key: AtlasKey) -> Option<AtlasEntry> {
        self.atlas_cache.get(&key).copied()
    }

    fn allocate_mask(
        &mut self,
        key: AtlasKey,
        alpha: &[u8],
        width: u32,
        height: u32,
        left: i32,
        top: i32,
    ) -> Option<AtlasEntry> {
        if self.atlas_full {
            return None;
        }
        let Some(uv) = pack_mask(
            &mut self.atlas_data,
            alpha,
            width,
            height,
            &mut self.atlas_cursor,
        ) else {
            self.atlas_full = true;
            return None;
        };
        let entry = AtlasEntry {
            uv,
            width,
            height,
            left,
            top,
        };
        self.atlas_cache.insert(key, entry);
        self.atlas_dirty = true;
        Some(entry)
    }

    pub fn render(
        &mut self,
        context: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: Size,
        scene: &Scene,
        fonts: &FontRegistry,
    ) {
        let mut rects: Vec<RectInstance> = Vec::new();
        let mut texts: Vec<TextInstance> = Vec::new();
        let mut images: Vec<ImageInstance> = Vec::new();
        let mut clips: Vec<ClipState> = Vec::new();
        if self.atlas_full {
            self.reset_atlas();
        }

        for primitive in &scene.primitives {
            match primitive {
                Primitive::Fill {
                    rect,
                    radius,
                    paint,
                } => {
                    let (fill, fill2, fill3, gradient, gradient2) = paint_stops(paint);
                    let (clip_rect, clip_radius) = clip_values(&clips);
                    rects.push(RectInstance {
                        rect: [rect.x, rect.y, rect.width, rect.height],
                        fill: to_shader(fill),
                        fill2: to_shader(fill2),
                        fill3: to_shader(fill3),
                        gradient,
                        border: [0.0; 4],
                        clip_rect,
                        radii: corner_radii(radius),
                        border_width: 0.0,
                        clip_radius,
                        _pad: [0.0; 2],
                        gradient2,
                    });
                }
                Primitive::Stroke {
                    rect,
                    radius,
                    border,
                    opacity,
                } => {
                    let (clip_rect, clip_radius) = clip_values(&clips);
                    rects.push(RectInstance {
                        rect: [rect.x, rect.y, rect.width, rect.height],
                        fill: [0.0; 4],
                        fill2: [0.0; 4],
                        fill3: [0.0; 4],
                        gradient: [0.0; 4],
                        border: to_shader(
                            border
                                .color
                                .with_alpha_f32(f32::from(border.color.a) / 255.0 * opacity),
                        ),
                        clip_rect,
                        radii: corner_radii(radius),
                        border_width: border.width,
                        clip_radius,
                        _pad: [0.0; 2],
                        gradient2: [0.0; 4],
                    });
                }
                Primitive::Icon {
                    rect,
                    data,
                    color,
                    opacity,
                } => {
                    let width = rect.width.ceil().max(1.0) as u32;
                    let height = rect.height.ceil().max(1.0) as u32;
                    let key = AtlasKey::Icon(icon_hash(data), width, height);
                    let entry = self.cached_mask(key).or_else(|| {
                        rasterize_icon(data, width, height)
                            .and_then(|alpha| self.allocate_mask(key, &alpha, width, height, 0, 0))
                    });
                    if let Some(entry) = entry {
                        let mut color = *color;
                        color.a = (f32::from(color.a) * opacity).round() as u8;
                        let (clip_rect, clip_radius) = clip_values(&clips);
                        texts.push(TextInstance {
                            rect: [rect.x, rect.y, rect.width, rect.height],
                            uv: entry.uv,
                            color: to_shader(color),
                            clip_rect,
                            clip_radius,
                            _pad: [0.0; 3],
                        });
                    }
                }
                Primitive::Text {
                    rect,
                    text,
                    style,
                    color,
                    opacity,
                } => {
                    let layout = fonts.layout(text, style, Some(rect.width));
                    let align = match style.align {
                        gost_core::TextAlign::Left => 0.0,
                        gost_core::TextAlign::Center => {
                            (rect.width - layout.size.width).max(0.0) * 0.5
                        }
                        gost_core::TextAlign::Right => (rect.width - layout.size.width).max(0.0),
                    };
                    let y_offset = ((rect.height - layout.size.height) * 0.5).max(0.0);
                    for line in &layout.lines {
                        for glyph in &line.glyphs {
                            let key =
                                AtlasKey::Glyph(glyph.id, glyph.face as u16, style.size.to_bits());
                            let entry = self.cached_mask(key).or_else(|| {
                                let raster = fonts.rasterize_glyph(glyph.face, glyph.id, style);
                                if raster.width == 0 || raster.height == 0 {
                                    return None;
                                }
                                self.allocate_mask(
                                    key,
                                    &raster.bitmap,
                                    raster.width as u32,
                                    raster.height as u32,
                                    raster.left,
                                    raster.top,
                                )
                            });
                            let Some(entry) = entry else {
                                continue;
                            };
                            // Snap the glyph origin to whole pixels, as the
                            // CPU path does (`x.round()` before blending). Two
                            // reasons, and the second is the parity one:
                            // crisp text is the conventional result of
                            // rasterizing a hinted mask, and a fractional
                            // origin makes the atlas sample land between
                            // texels, so the same glyph came out blurrier
                            // here than there. `text-latin` measured 161
                            // levels of difference on stems from this alone.
                            let gx = (rect.x + align + glyph.x + entry.left as f32).round();
                            let gy = (rect.y + y_offset + line.baseline + entry.top as f32).round();
                            let (clip_rect, clip_radius) = clip_values(&clips);
                            texts.push(TextInstance {
                                rect: [gx, gy, entry.width as f32, entry.height as f32],
                                uv: entry.uv,
                                color: to_shader(
                                    color.with_alpha_f32(f32::from(color.a) / 255.0 * opacity),
                                ),
                                clip_rect,
                                clip_radius,
                                _pad: [0.0; 3],
                            });
                        }
                    }
                }
                Primitive::Shadow {
                    rect,
                    radius,
                    shadow,
                    opacity,
                } => {
                    let base_alpha = f32::from(shadow.color.a) / 255.0 * opacity;
                    if base_alpha > 0.0 {
                        let (clip_rect, clip_radius) = clip_values(&clips);
                        let base_radius = radius
                            .top_left
                            .max(radius.top_right)
                            .max(radius.bottom_left)
                            .max(radius.bottom_right);
                        for layer in 0..6 {
                            let t = (layer as f32 + 1.0) / 6.0;
                            let grow = shadow.spread + shadow.blur * t;
                            let alpha = (base_alpha * (0.10 + 0.08 * (1.0 - t))).clamp(0.0, 1.0);
                            let color = shadow.color.with_alpha_f32(alpha);
                            rects.push(RectInstance {
                                rect: [
                                    rect.x + shadow.offset_x - grow,
                                    rect.y + shadow.offset_y - grow,
                                    rect.width + grow * 2.0,
                                    rect.height + grow * 2.0,
                                ],
                                fill: to_shader(color),
                                fill2: to_shader(color),
                                fill3: to_shader(color),
                                gradient: [0.0; 4],
                                border: [0.0; 4],
                                clip_rect,
                                // A shadow's own radius, all four corners:
                                // the blur ring is built from a single value
                                // upstream, so there is nothing per-corner to
                                // preserve here.
                                radii: [base_radius + grow; 4],
                                border_width: 0.0,
                                clip_radius,
                                _pad: [0.0; 2],
                                gradient2: [0.0; 4],
                            });
                        }
                    }
                }
                Primitive::Image {
                    rect,
                    handle,
                    fit,
                    opacity,
                } => {
                    if *opacity > 0.0 {
                        // Object-fit maths comes from `gost_render::image_fit`,
                        // shared with the CPU backend: a crop bug owned by one
                        // backend would otherwise read as a permanent "AA
                        // difference" between them.
                        let image_size = self
                            .images_data
                            .get(handle)
                            .map(|data| (data.width, data.height));
                        if let (Some(size), Some(slot)) = (image_size, self.image_uv(*handle)) {
                            let dest = destination_rect(size, *rect, *fit);
                            if dest.width > 0.0 && dest.height > 0.0 {
                                let (sx, sy, sw, sh) = source_rect(size, *rect, *fit);
                                // Crop is a sub-rect of the packed slot, in
                                // normalized atlas space.
                                let u = |x: f32| slot[0] + x / size.0 as f32 * (slot[2] - slot[0]);
                                let v = |y: f32| slot[1] + y / size.1 as f32 * (slot[3] - slot[1]);
                                let uv = [u(sx), v(sy), u(sx + sw), v(sy + sh)];
                                let (clip_rect, clip_radius) = clip_values(&clips);
                                images.push(ImageInstance {
                                    rect: [dest.x, dest.y, dest.width, dest.height],
                                    uv,
                                    opacity: *opacity,
                                    clip_rect,
                                    clip_radius,
                                    _pad: [0.0; 3],
                                });
                            }
                        }
                    }
                }
                Primitive::PushClip { rect, radius } => {
                    let mut rect = *rect;
                    let mut clip_radius = radius
                        .top_left
                        .max(radius.top_right)
                        .max(radius.bottom_left)
                        .max(radius.bottom_right);
                    if let Some(previous) = clips.last() {
                        rect = rect.intersect(previous.rect);
                        clip_radius = clip_radius.min(previous.radius);
                    }
                    clips.push(ClipState {
                        rect,
                        radius: clip_radius,
                    });
                }
                Primitive::PopClip => {
                    clips.pop();
                }
            }
        }

        if self.atlas_dirty {
            context.queue.write_texture(
                TexelCopyTextureInfo {
                    texture: &self.atlas_texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &self.atlas_data,
                TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(ATLAS_SIZE),
                    rows_per_image: Some(ATLAS_SIZE),
                },
                Extent3d {
                    width: ATLAS_SIZE,
                    height: ATLAS_SIZE,
                    depth_or_array_layers: 1,
                },
            );
            self.atlas_dirty = false;
        }
        if self.image_dirty {
            context.queue.write_texture(
                TexelCopyTextureInfo {
                    texture: &self.image_texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &self.image_data,
                TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(IMAGE_ATLAS_SIZE * 4),
                    rows_per_image: Some(IMAGE_ATLAS_SIZE),
                },
                Extent3d {
                    width: IMAGE_ATLAS_SIZE,
                    height: IMAGE_ATLAS_SIZE,
                    depth_or_array_layers: 1,
                },
            );
            self.image_dirty = false;
        }
        let globals = Globals {
            screen: [size.width.max(1.0), size.height.max(1.0)],
            _pad: [0.0; 2],
        };
        context
            .queue
            .write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));

        let rect_buffer = (!rects.is_empty()).then(|| {
            context
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("rect-instances"),
                    contents: bytemuck::cast_slice(&rects),
                    usage: BufferUsages::VERTEX,
                })
        });
        let text_buffer = (!texts.is_empty()).then(|| {
            context
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("text-instances"),
                    contents: bytemuck::cast_slice(&texts),
                    usage: BufferUsages::VERTEX,
                })
        });

        let image_buffer = (!images.is_empty()).then(|| {
            context
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("image-instances"),
                    contents: bytemuck::cast_slice(&images),
                    usage: BufferUsages::VERTEX,
                })
        });

        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("gost-gpu-frame"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(WgpuColor::TRANSPARENT),
                    store: StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        if let Some(buffer) = &rect_buffer {
            pass.set_pipeline(&self.rect_pipeline);
            pass.set_bind_group(0, &self.globals_bind, &[]);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..6, 0..rects.len() as u32);
        }
        if let Some(buffer) = &image_buffer {
            pass.set_pipeline(&self.image_pipeline);
            pass.set_bind_group(0, &self.globals_bind, &[]);
            pass.set_bind_group(1, &self.image_bind, &[]);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..6, 0..images.len() as u32);
        }
        if let Some(buffer) = &text_buffer {
            pass.set_pipeline(&self.text_pipeline);
            pass.set_bind_group(0, &self.globals_bind, &[]);
            pass.set_bind_group(1, &self.atlas_bind, &[]);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..6, 0..texts.len() as u32);
        }
    }
}

/// Render a scene into an RGBA8 texture and read it back.
pub fn render_scene_headless(
    context: &GpuContext,
    scene: &Scene,
    size: Size,
    fonts: &FontRegistry,
) -> Result<Vec<u8>, GpuError> {
    // A scene that references pixels this call cannot supply used to render
    // with the images missing — a silent wrong picture. The whole point of
    // `Scene::cpu_only` is that "we cannot draw this" is a reportable state,
    // not an empty rectangle.
    if let Some(reason) = scene.cpu_only(&std::collections::HashSet::new()) {
        return Err(GpuError::Init(format!(
            "scene needs pixels this call does not have ({reason}); \
             use render_scene_headless_with"
        )));
    }
    render_scene_headless_with(context, scene, size, fonts, &[])
}

/// Headless render with image pixels attached.
///
/// The runtime hands every referenced handle to the backend before drawing
/// (`UiRuntime::provide_images`); a headless caller does the same here. Kept
/// as a separate entry point so the existing corpus call sites stay readable
/// and image-less scenes pay nothing.
pub fn render_scene_headless_with(
    context: &GpuContext,
    scene: &Scene,
    size: Size,
    fonts: &FontRegistry,
    images: &[(ImageHandle, ImageData)],
) -> Result<Vec<u8>, GpuError> {
    let width = size.width.max(1.0) as u32;
    let height = size.height.max(1.0) as u32;
    // Non-sRGB on purpose: the shader now emits encoded values, and blending
    // must happen on them. An sRGB target would decode on read, blend in
    // linear space and encode on write, which is exactly the divergence this
    // change removes (see `to_shader`).
    let format = TextureFormat::Rgba8Unorm;
    let texture = context.device.create_texture(&TextureDescriptor {
        label: Some("gost-gpu-scene"),
        size: Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let mut renderer = GpuRenderer::new(context, format);
    // Pixels before the pass: the draw loop looks handles up in this cache.
    // A headless caller passes them explicitly, exactly like the runtime's
    // `provide_images` does for a windowed frame.
    for (handle, data) in images {
        gost_render::Renderer::register_image(&mut renderer, *handle, data.clone());
    }
    let mut encoder = context
        .device
        .create_command_encoder(&CommandEncoderDescriptor {
            label: Some("scene"),
        });
    renderer.render(context, &mut encoder, &view, size, scene, fonts);
    context.queue.submit(Some(encoder.finish()));
    read_texture_rgba(context, &texture, width, height)
}

fn read_texture_rgba(
    context: &GpuContext,
    texture: &wgpu::Texture,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, GpuError> {
    let unpadded_bytes_per_row = width * 4;
    let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(256) * 256;
    let buffer = context.device.create_buffer(&BufferDescriptor {
        label: Some("gost-gpu-readback"),
        size: u64::from(padded_bytes_per_row) * u64::from(height),
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = context
        .device
        .create_command_encoder(&CommandEncoderDescriptor {
            label: Some("readback"),
        });
    encoder.copy_texture_to_buffer(
        TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        TexelCopyBufferInfo {
            buffer: &buffer,
            layout: TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_bytes_per_row),
                rows_per_image: Some(height),
            },
        },
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    context.queue.submit(Some(encoder.finish()));
    let slice = buffer.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    context
        .device
        .poll(PollType::wait_indefinitely())
        .map_err(|error| GpuError::Copy(error.to_string()))?;
    let data = slice
        .get_mapped_range()
        .map_err(|error| GpuError::Copy(error.to_string()))?;
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for row in 0..height {
        let start = (row * padded_bytes_per_row) as usize;
        pixels.extend_from_slice(&data[start..start + unpadded_bytes_per_row as usize]);
    }
    drop(data);
    buffer.unmap();
    Ok(pixels)
}

fn mix_color(a: Color, b: Color, t: f32) -> Color {
    let mix = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color::rgba(mix(a.r, b.r), mix(a.g, b.g), mix(a.b, b.b), mix(a.a, b.a))
}

/// Corner radii in the order the shader reads them.
fn corner_radii(radius: &gost_core::geometry::Corners) -> [f32; 4] {
    [
        radius.top_left,
        radius.top_right,
        radius.bottom_right,
        radius.bottom_left,
    ]
}

/// The three stops the shader understands, derived from however many the
/// caller supplied.
///
/// The shader evaluates a piecewise-linear ramp through `fill` at t=0,
/// `fill2` at t=0.5 and `fill3` at t=1 - it cannot do more without a storage
/// buffer per instance. So the middle stop has to be manufactured, and the
/// manufacturing was previously `stops[len / 2]`, which for a **two-stop**
/// gradient returns the *last* colour: the shader then reached the final
/// colour at t=0.5 and painted the outer half flat. Two-stop gradients are the
/// common case, which is why `radial-gradient` measured worse after the
/// compositing fix instead of better (mean 12.64 against a CPU path that ramps
/// the whole way).
fn three_stops(stops: &[gost_core::GradientStop]) -> (Color, Color, Color) {
    let first = stops
        .first()
        .map(|stop| stop.color)
        .unwrap_or(Color::TRANSPARENT);
    let last = stops.last().map(|stop| stop.color).unwrap_or(first);
    if stops.len() >= 3 {
        (first, stops[stops.len() / 2].color, last)
    } else {
        // Two stops (or one): the mid-ramp colour keeps the map linear.
        (first, mix_color(first, last, 0.5), last)
    }
}

fn paint_stops(paint: &Paint) -> (Color, Color, Color, [f32; 4], [f32; 4]) {
    match paint {
        Paint::Solid(color) => (*color, *color, *color, [0.0; 4], [0.0; 4]),
        Paint::Gradient(gost_core::paint::Gradient::Linear { start, end, stops }) => {
            let (first, middle, last) = three_stops(stops);
            let direction = [end.x - start.x, end.y - start.y];
            let length = (direction[0] * direction[0] + direction[1] * direction[1]).sqrt();
            (
                first,
                middle,
                last,
                [1.0, direction[0], direction[1], length],
                [start.x, start.y, 0.0, 0.0],
            )
        }
        Paint::Gradient(gost_core::paint::Gradient::Radial {
            center,
            radius,
            stops,
        }) => {
            let (first, middle, last) = three_stops(stops);
            (
                first,
                middle,
                last,
                [2.0, center.x, center.y, *radius],
                [0.0; 4],
            )
        }
        Paint::Gradient(gost_core::paint::Gradient::Sweep {
            center,
            start_angle,
            end_angle,
            stops,
        }) => {
            let (first, middle, last) = three_stops(stops);
            // Kind 3 now, instead of the previous [0.0; 4] which the shader
            // read as "solid": a sweep gradient used to paint its last stop
            // flat across the whole shape.
            (
                first,
                middle,
                last,
                [3.0, center.x, center.y, 0.0],
                [*start_angle, *end_angle, 0.0, 0.0],
            )
        }
    }
}

/// Encoded sRGB values, exactly as the `Color` type stores them.
///
/// This used to be `to_linear`: decode to linear light, let the sRGB render
/// target encode on write, which made the hardware blend in linear space. That
/// is physically correct and product-wrong here, because everything else in
/// this project works in encoded sRGB: `Color` is raw sRGB bytes,
/// `Color::lerp` documents itself as "linear interpolation in sRGB space", CSS
/// gradient and alpha semantics are encoded-space, and the CPU path composites
/// through tiny-skia on encoded bytes. Two backends disagreeing about the
/// space is the whole reason eleven corpus cases carried a divergence.
///
/// Renamed rather than deleted on purpose: the old name stated a conversion
/// that no longer happens, and a future reader deserves to see that the
/// decision flipped (ADR-028, "поправка").
fn to_shader(color: Color) -> [f32; 4] {
    color.to_f32()
}

impl gost_render::Renderer for GpuRenderer {
    fn begin(&mut self, _size: Size) {
        // The GPU renderer is driven through `render`, which owns the encoder
        // and the target; `begin`/`draw`/`end` exist for the shared trait and
        // are a no-op here by design, not by omission.
    }

    fn draw(&mut self, _primitive: &Primitive) {}

    fn end(&mut self) {}

    fn register_image(&mut self, handle: ImageHandle, data: ImageData) {
        self.images_data.insert(handle, data);
        self.image_cache.remove(&handle);
    }
}
