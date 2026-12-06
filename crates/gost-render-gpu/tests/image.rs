//! Image rendering: object-fit maths, and CPU/GPU pixel agreement.
//!
//! The parity corpus (`tests/parity.rs`) owns the general CPU/GPU contract;
//! this file covers the part that needs registered pixels. Both backends get
//! the same `ImageData`, the same scene and the same size, and the assertion
//! is on pixels — not on "something was drawn".

#![allow(clippy::cast_possible_truncation)]

use std::collections::HashSet;

use gost_core::Size;
use gost_core::geometry::Rect;
use gost_core::image::{ImageHandle, ObjectFit};
use gost_render::{ImageData, Primitive, Renderer, Scene, destination_rect, source_rect};
use gost_render_cpu::CpuRenderer;
use gost_render_gpu::parity::SCENE_SIZE;
use gost_render_gpu::{GpuContext, render_scene_headless_with};
use gost_text::FontRegistry;

const HANDLE: ImageHandle = ImageHandle(1);

/// A 4×2 image: left half red, right half blue. A wrong crop moves the
/// colour boundary instead of hiding behind one flat colour.
fn four_by_two() -> ImageData {
    let mut rgba = Vec::with_capacity(4 * 2 * 4);
    for _y in 0..2u32 {
        for x in 0..4u32 {
            let (r, g, b) = if x < 2 { (255, 0, 0) } else { (0, 0, 255) };
            rgba.extend_from_slice(&[r, g, b, 255]);
        }
    }
    ImageData {
        width: 4,
        height: 2,
        rgba,
    }
}

fn scene(fit: ObjectFit, dest: Rect) -> Scene {
    let mut scene = Scene::default();
    scene.push(Primitive::Image {
        rect: dest,
        handle: HANDLE,
        fit,
        opacity: 1.0,
    });
    scene
}

fn gpu_context() -> Option<GpuContext> {
    GpuContext::headless().ok()
}

fn render_cpu(scene: &Scene, size: Size) -> Vec<u8> {
    let fonts = std::rc::Rc::new(FontRegistry::embedded());
    let mut renderer = CpuRenderer::new(
        size.width.max(1.0) as u32,
        size.height.max(1.0) as u32,
        fonts,
    );
    renderer.register_image(HANDLE, four_by_two());
    renderer.begin(size);
    for primitive in &scene.primitives {
        renderer.draw(primitive);
    }
    renderer.end();
    renderer.pixmap().data().to_vec()
}

#[test]
fn source_rect_crops_the_longer_axis_for_cover() {
    // A 4×2 image into a square box: cover keeps the full height and crops
    // the width to `height * dest_ratio = 2`, centred.
    let (x, y, w, h) = source_rect((4, 2), Rect::new(0.0, 0.0, 100.0, 100.0), ObjectFit::Cover);
    assert_eq!((w, h), (2.0, 2.0), "cover keeps a square crop");
    assert_eq!((x, y), (1.0, 0.0), "the crop is centred horizontally");
}

#[test]
fn destination_rect_letterboxes_contain() {
    // A 1:2 source into a square box: contain fits the height and centres the
    // narrow result horizontally.
    let dest = destination_rect(
        (4, 8),
        Rect::new(0.0, 0.0, 100.0, 100.0),
        ObjectFit::Contain,
    );
    assert!((dest.width - 50.0).abs() < 0.01, "width {}", dest.width);
    assert!((dest.height - 100.0).abs() < 0.01);
    assert!(
        (dest.x - 25.0).abs() < 0.01,
        "centred, not left-aligned: x {}",
        dest.x
    );
}

#[test]
fn fill_ignores_the_aspect_ratio() {
    let dest = destination_rect((4, 2), Rect::new(0.0, 0.0, 100.0, 100.0), ObjectFit::Fill);
    assert_eq!((dest.width, dest.height), (100.0, 100.0));
    let (x, y, w, h) = source_rect((4, 2), dest, ObjectFit::Fill);
    assert_eq!((x, y, w, h), (0.0, 0.0, 4.0, 2.0), "fill shows everything");
}

/// The harness guard: if the image drew nothing, "CPU agrees with GPU" would
/// pass for the wrong reason.
#[test]
fn the_image_actually_lands_on_pixels() {
    let scene = scene(ObjectFit::Fill, Rect::new(10.0, 10.0, 60.0, 30.0));
    let cpu = render_cpu(&scene, SCENE_SIZE);
    let painted = cpu.as_chunks::<4>().0.iter().filter(|px| px[3] > 0).count();
    assert!(
        painted > 100,
        "the harness must paint pixels, got {painted}"
    );
    let colors: HashSet<[u8; 3]> = cpu
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[3] > 0)
        .map(|px| [px[0], px[1], px[2]])
        .collect();
    assert!(
        colors.len() >= 2,
        "both halves of the source must be visible, saw {colors:?}"
    );
}

#[test]
fn a_missing_registration_draws_nothing_instead_of_panicking() {
    let scene = scene(ObjectFit::Fill, Rect::new(10.0, 10.0, 60.0, 30.0));
    let fonts = std::rc::Rc::new(FontRegistry::embedded());
    let mut renderer = CpuRenderer::new(SCENE_SIZE.width as u32, SCENE_SIZE.height as u32, fonts);
    // No `register_image`: the primitive must be skipped.
    renderer.begin(SCENE_SIZE);
    for primitive in &scene.primitives {
        renderer.draw(primitive);
    }
    renderer.end();
    let painted = renderer
        .pixmap()
        .data()
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[3] > 0)
        .count();
    assert_eq!(painted, 0, "an unregistered handle paints nothing");
}

/// Same scene, same size, same pixels — the parity contract that matters.
fn assert_cpu_gpu_agree(fit: ObjectFit, dest: Rect) {
    let Some(context) = gpu_context() else {
        return;
    };
    let scene = scene(fit, dest);
    let cpu = render_cpu(&scene, SCENE_SIZE);

    let fonts = FontRegistry::embedded();
    let gpu = render_scene_headless_with(
        &context,
        &scene,
        SCENE_SIZE,
        &fonts,
        &[(HANDLE, four_by_two())],
    )
    .expect("gpu render");

    let stats = gost_render_gpu::parity::diff(&cpu, &gpu, SCENE_SIZE);
    assert_eq!(
        stats.confident_mismatch, 0,
        "{fit:?} at {dest:?}: {} interior pixels disagree between CPU and GPU \
         (max channel {})",
        stats.confident_mismatch, stats.max_channel
    );
}

#[test]
fn cover_agrees_between_backends() {
    assert_cpu_gpu_agree(ObjectFit::Cover, Rect::new(20.0, 20.0, 60.0, 60.0));
}

#[test]
fn contain_agrees_between_backends() {
    assert_cpu_gpu_agree(ObjectFit::Contain, Rect::new(20.0, 20.0, 60.0, 60.0));
}

#[test]
fn fill_agrees_between_backends() {
    assert_cpu_gpu_agree(ObjectFit::Fill, Rect::new(0.0, 0.0, 80.0, 40.0));
}

#[test]
fn headless_without_pixels_refuses_instead_of_drawing_nothing() {
    // Found by rendering the whole gallery through the GPU and looking at it:
    // the scene's image was simply absent, and `render_scene_headless` had
    // reported success. A backend that silently drops what it cannot draw is
    // the failure mode `Scene::cpu_only` exists to make impossible.
    let Some(context) = gpu_context() else {
        return;
    };
    let scene = scene(ObjectFit::Fill, Rect::new(10.0, 10.0, 60.0, 30.0));
    let fonts = FontRegistry::embedded();
    let result = gost_render_gpu::render_scene_headless(&context, &scene, SCENE_SIZE, &fonts);
    let error = result.expect_err("a scene with unresolvable pixels must not render");
    let message = format!("{error}");
    assert!(
        message.contains("render_scene_headless_with"),
        "the error must name the call that supplies pixels, got {message:?}"
    );
}
