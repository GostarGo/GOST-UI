//! Renders the catalog showcase through BOTH backends, side by side.
//!
//!     cargo run -p gost-render-gpu --example gallery_parity -- target/gallery
//!
//! Writes `<prefix>-cpu.png` and `<prefix>-gpu.png`. The parity corpus compares
//! numbers; this is what lets a human (or an agent that can see images) check
//! that the whole screen agrees — and it found a defect the corpus could not:
//! the GPU path silently dropped every image, because a headless render with no
//! registered pixels reported success while drawing the scene without them.
//!
//! The comparison lives here, not in `gost-runtime`: the crate that owns the
//! GPU backend is the one that has both backends available.

use std::error::Error;

use gost_core::{Size, Theme};
use gost_render_cpu::{CpuRenderer, write_png_rgba};
use gost_render_gpu::GpuContext;
use gost_runtime::UiRuntime;

fn main() -> Result<(), Box<dyn Error>> {
    let prefix = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/gallery".to_owned());
    let theme = Theme::dark();
    let size = Size::new(gost_widgets::demo::WIDTH, gost_widgets::demo::DARK_HEIGHT);

    let mut runtime = UiRuntime::new(size, theme.clone());
    runtime.prepare(gost_widgets::demo::showcase(&theme))?;
    runtime.paint_cpu()?;
    let cpu_path = format!("{prefix}-cpu.png");
    runtime.snapshot(&cpu_path)?;
    println!("parity: {cpu_path}");

    let Some(context) = GpuContext::headless().ok() else {
        println!("parity: no GPU adapter, CPU only");
        return Ok(());
    };

    // The screen, laid out by the runtime, drawn by the GPU. `with_frame` is
    // exactly for this: the frame is lent for one call.
    let images: Vec<_> = runtime
        .registered_images()
        .into_iter()
        .filter_map(|handle| runtime.image(handle).map(|data| (handle, data.clone())))
        .collect();
    let pixels = runtime.with_frame(|scene, fonts| {
        gost_render_gpu::render_scene_headless_with(&context, scene, size, fonts, &images)
    })?;
    let gpu_path = format!("{prefix}-gpu.png");
    write_png_rgba(&gpu_path, size.width as u32, size.height as u32, &pixels)?;
    println!("parity: {gpu_path}");

    // A one-line summary, so a person comparing two PNGs also gets a number.
    let cpu = runtime.rgba();
    let differing = cpu
        .as_chunks::<4>()
        .0
        .iter()
        .zip(pixels.as_chunks::<4>().0.iter())
        .filter(|(a, b)| a != b)
        .count();
    let total = size.width as usize * size.height as usize;
    println!(
        "parity: {differing} of {total} pixels differ ({:.2}%)",
        differing as f64 / total as f64 * 100.0
    );
    let _ = CpuRenderer::new;
    Ok(())
}
