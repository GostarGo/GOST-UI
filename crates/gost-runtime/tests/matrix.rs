//! Matrix and QR codes as ONE primitive.
//!
//! The measured problem: the Kover app drew a QR code as 441 absolutely
//! positioned elements — 441 layout nodes and 441 primitives per frame for a
//! square block of pixels. These tests pin both halves of the fix: the pixels
//! are correct, and the tree behind them is one node instead of hundreds.

use gost_core::{Color, Size, Theme};
use gost_runtime::UiRuntime;
use gost_widgets::{Matrix, Widget, qr};

const VIEWPORT: Size = Size::new(393.0, 852.0);

/// A small checkerboard: every module known, so an off-by-one in the raster
/// shows up as a wrong pixel rather than as "something rendered".
fn checker() -> Matrix {
    let size = 8usize;
    let mut matrix = Vec::with_capacity(size * size);
    for y in 0..size {
        for x in 0..size {
            matrix.push(u8::from((x + y) % 2 == 0));
        }
    }
    Matrix::new(&matrix, size, size)
}

fn runtime(widget: Matrix) -> UiRuntime {
    let mut runtime = UiRuntime::new(VIEWPORT, Theme::dark());
    runtime
        .prepare(widget.build(&Theme::dark()))
        .expect("prepare");
    runtime.paint_cpu().expect("paint");
    runtime
}

#[test]
fn a_matrix_is_one_node_not_hundreds() {
    // The whole point: 64 modules, one element.
    let runtime = runtime(checker());
    let nodes = runtime.tree().iter().count();
    assert_eq!(nodes, 1, "a 8x8 matrix must be one node, got {nodes}");
}

#[test]
fn a_qr_sized_matrix_is_still_one_node_and_two_primitives() {
    // 21 modules is a version-1 QR: 441 cells. The old shape was 441 nodes.
    // 21x21 = 441 modules, the real size of a version-1 QR code.
    let modules: Vec<u8> = (0..21 * 21).map(|i| u8::from(i % 3 == 0)).collect();
    let runtime = runtime(qr(&modules, 21));
    let nodes = runtime.tree().iter().count();
    assert_eq!(nodes, 1, "441 cells must build one node, got {nodes}");
    let (image_primitives, other) = runtime.scene().primitives.iter().fold(
        (0, 0),
        |(image, other), primitive| match primitive {
            gost_render::Primitive::Image { .. } => (image + 1, other),
            // A focus ring is a Fill; nothing else should appear.
            _ => (image, other + 1),
        },
    );
    assert_eq!(image_primitives, 1, "exactly one image primitive");
    assert!(other <= 1, "no per-cell primitives, got {other} extra");
}

#[test]
fn rasterized_modules_use_the_requested_colours() {
    let image = checker()
        .scale(3)
        .dark(Color::BLACK)
        .light(Color::WHITE)
        .rasterize();
    assert_eq!((image.width, image.height), (24, 24), "8 modules x 3 px");
    // Module (0,0) is dark, (1,0) is light.
    let pixel = |x: u32, y: u32| {
        let index = ((y * image.width + x) * 4) as usize;
        [
            image.rgba[index],
            image.rgba[index + 1],
            image.rgba[index + 2],
            image.rgba[index + 3],
        ]
    };
    assert_eq!(pixel(0, 0), [0, 0, 0, 255], "module 0 is dark");
    assert_eq!(pixel(3, 0), [255, 255, 255, 255], "module 1 is light");
    assert_eq!(pixel(6, 0), [0, 0, 0, 255], "module 2 is dark again");
    assert_eq!(
        pixel(2, 0),
        [0, 0, 0, 255],
        "a module spans 3 px, so px 2 is still module 0"
    );
}

#[test]
fn the_quiet_zone_is_light_and_the_requested_width() {
    let matrix = Matrix::new(&[1, 1, 1, 1], 2, 2).quiet(4);
    let image = matrix.rasterize();
    assert_eq!(
        (image.width, image.height),
        ((2 + 8), (2 + 8)),
        "2 modules + 2*4 quiet"
    );
    let corner = &image.rgba[0..4];
    assert_eq!(
        corner[3], 0,
        "the quiet zone is transparent when no light colour is set"
    );
}

#[test]
fn identical_matrices_share_one_handle() {
    // Handle identity is content-based, so a rebuild of an unchanged QR does
    // not create a second image in the runtime.
    let a = checker();
    let b = checker();
    assert_eq!(a.handle(), b.handle(), "same content, same handle");

    let mut different = checker();
    different = different.dark(Color::rgb(255, 0, 0));
    assert_ne!(
        a.handle(),
        different.handle(),
        "a colour change must produce a new image"
    );
}

#[test]
fn the_pixels_reach_the_painted_frame() {
    // End to end: the widget generates its own bitmap, the runtime registers
    // it, and the painted RGBA shows dark modules. Without auto-registration
    // this frame would be empty — which is exactly what a vacuous green would
    // have looked like.
    let widget = checker()
        .scale(4)
        .dark(Color::BLACK)
        .light(Color::WHITE)
        .size(64.0);
    let runtime = runtime(widget);
    let painted_dark = runtime
        .rgba()
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] == 0 && px[1] == 0 && px[2] == 0 && px[3] == 255)
        .count();
    assert!(
        painted_dark > 200,
        "the matrix must paint dark modules, got {painted_dark} dark pixels"
    );
}
