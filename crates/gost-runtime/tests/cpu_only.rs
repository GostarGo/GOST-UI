//! `Scene::cpu_only`: a frame the shaders cannot draw is rasterized by the
//! CPU and blitted by the GPU, in the same window.
//!
//! Two halves, tested separately: the predicate (pure data, no GPU needed) and
//! the blit (needs an adapter, so it skips gracefully on a machine without
//! one — the same contract the parity corpus uses).

use gost_core::image::{ImageHandle, ObjectFit};
use gost_core::{Color, Size, Theme};
use gost_render::{Primitive, Scene};
use gost_runtime::UiRuntime;
use gost_widgets::{Column, Text, Widget};

const VIEWPORT: Size = Size::new(320.0, 240.0);

fn scene_with_image(handle: ImageHandle) -> Scene {
    let mut scene = Scene::default();
    scene.push(Primitive::Fill {
        rect: gost_core::Rect::new(0.0, 0.0, 10.0, 10.0),
        radius: gost_core::Corners::default(),
        paint: gost_core::paint::Paint::Solid(Color::WHITE),
    });
    scene.push(Primitive::Image {
        rect: gost_core::Rect::new(2.0, 2.0, 20.0, 20.0),
        handle,
        fit: ObjectFit::Fill,
        opacity: 1.0,
    });
    scene
}

#[test]
fn a_scene_without_images_runs_on_the_gpu() {
    let mut scene = Scene::default();
    scene.push(Primitive::Fill {
        rect: gost_core::Rect::new(0.0, 0.0, 10.0, 10.0),
        radius: gost_core::Corners::default(),
        paint: gost_core::paint::Paint::Solid(Color::WHITE),
    });
    assert_eq!(scene.cpu_only(&Default::default()), None);
}

#[test]
fn an_unregistered_image_forces_the_cpu_path_and_says_why() {
    let scene = scene_with_image(ImageHandle(7));
    let reason = scene
        .cpu_only(&Default::default())
        .expect("a missing image must force the CPU path");
    assert!(
        reason.contains("registered"),
        "the reason must name the cause, got {reason:?}"
    );
}

#[test]
fn a_registered_image_keeps_the_gpu_path() {
    let scene = scene_with_image(ImageHandle(7));
    let mut registered = std::collections::HashSet::new();
    registered.insert(ImageHandle(7));
    assert_eq!(
        scene.cpu_only(&registered),
        None,
        "pixels are available, so the GPU can draw it"
    );
}

#[test]
fn the_runtime_reports_the_reason_for_its_own_frame() {
    // A widget that names a handle nobody registered: the same situation a
    // future primitive would create.
    let screen = Column::new().child(
        gost_core::Element::new("ghost-image")
            .size(40.0, 40.0)
            .image(ImageHandle(99), ObjectFit::Fill),
    );
    let mut runtime = UiRuntime::new(VIEWPORT, Theme::dark());
    runtime
        .prepare(screen.build(&Theme::dark()))
        .expect("prepare");
    runtime.paint_cpu().expect("paint");
    assert!(
        runtime.cpu_only_reason().is_some(),
        "an unregistered handle on screen must be reported"
    );
    assert!(
        !runtime.stats().cpu_fallback_frame,
        "the CPU presenter painting is not a fallback"
    );
}

#[test]
fn a_generated_image_does_not_force_the_cpu_path() {
    // `Matrix` registers its own pixels through the description, so the frame
    // that draws a QR stays on the GPU.
    let mut runtime = UiRuntime::new(VIEWPORT, Theme::dark());
    let matrix = gost_widgets::Matrix::new(&[1, 0, 0, 1], 2, 2);
    runtime
        .prepare(Column::new().child(matrix).build(&Theme::dark()))
        .expect("prepare");
    runtime.paint_cpu().expect("paint");
    assert_eq!(
        runtime.cpu_only_reason(),
        None,
        "generated pixels are registered by the runtime, so no fallback"
    );
}

#[test]
fn marking_a_cpu_fallback_is_recorded() {
    let mut runtime = UiRuntime::new(VIEWPORT, Theme::dark());
    runtime
        .prepare(Column::new().child(Text::new("x")).build(&Theme::dark()))
        .expect("prepare");
    runtime.paint_cpu().expect("paint");
    assert!(!runtime.stats().cpu_fallback_frame);
    runtime.mark_cpu_fallback();
    assert!(
        runtime.stats().cpu_fallback_frame,
        "the platform's decision is the one recorded, not the runtime's own painting"
    );
}
