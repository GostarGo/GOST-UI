//! Is the residual CPU/GPU difference a compositing-space difference?
//!
//! Half-alpha over opaque white is the discriminating measurement, and it
//! answers unambiguously:
//!
//! - gamma-space compositing works on the encoded bytes: `255 * (1 - a)` ≈ 127;
//! - linear-light compositing converts first: white is 1.0 linear, black is 0,
//!   the result 0.5 linear re-encodes to ≈ 187.
//!
//! Measured on this machine: CPU gives 127, GPU gives 187. That single fact
//! explains most of what still differs in the parity corpus — translucent
//! fills, antialiased glyph edges, shadow falloff — and it says the CPU path
//! is the wrong one: compositing encoded bytes is what puts dark halos around
//! light text and makes 50% translucency not mean 50%.
//!
//! ```text
//! cargo run --release -p gost-render-gpu --example gamma_probe
//! ```
use gost_core::geometry::{Corners, Rect, Size};
use gost_core::{Color, Paint};
use gost_render::{Primitive, Scene};
use gost_render_gpu::GpuContext;

#[path = "../tests/common/mod.rs"]
mod common;
use common::render_cpu;

fn probe(context: &GpuContext, label: &str, src: Color) {
    let size = Size::new(8.0, 8.0);
    let mut scene = Scene::default();
    scene.push(Primitive::Fill {
        rect: Rect::new(0.0, 0.0, 8.0, 8.0),
        radius: Corners::ZERO,
        paint: Paint::Solid(Color::hex(0xFFFFFF)),
    });
    scene.push(Primitive::Fill {
        rect: Rect::new(1.0, 1.0, 6.0, 6.0),
        radius: Corners::ZERO,
        paint: Paint::Solid(src),
    });
    let cpu = render_cpu(&scene, size);
    let fonts = gost_text::FontRegistry::embedded();
    let gpu =
        gost_render_gpu::render_scene_headless(context, &scene, size, &fonts).expect("gpu render");
    let index = (4 * 8 + 4) * 4;
    let rgb = |buf: &[u8]| [buf[index], buf[index + 1], buf[index + 2]];
    println!(
        "{label:<16} src={:?} cpu={:?} gpu={:?} delta={}",
        [src.r, src.g, src.b, src.a],
        rgb(&cpu),
        rgb(&gpu),
        i16::from(rgb(&cpu)[0]) - i16::from(rgb(&gpu)[0]),
    );
}

fn main() {
    let context = GpuContext::headless().expect("no wgpu adapter");
    println!("adapter: {}", context.adapter_name);
    for (label, color) in [
        ("black @50%", Color::rgba(0, 0, 0, 128)),
        ("mid grey @50%", Color::rgba(128, 128, 128, 128)),
        ("white @50%", Color::rgba(255, 255, 255, 128)),
        ("grey @20%", Color::rgba(128, 128, 128, 51)),
    ] {
        probe(&context, label, color);
    }
}
