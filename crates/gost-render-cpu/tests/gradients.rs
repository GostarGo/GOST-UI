//! Gradient coordinate resolution: fractions of the box meet pixels exactly
//! once, in `build_scene`.
//!
//! The defect this pins: a CSS `linear-gradient(180deg, red, blue)` used to
//! paint its LAST stop across the whole box, because the bridge emits a 0..1
//! ramp and nobody resolved it against the box — a 0..1 ramp spans one pixel,
//! and the pad spread holds the last stop everywhere else. Both backends then
//! agreed on the wrong picture, which is why the parity corpus never saw it.
//! A parity gate compares two backends; only a test with an expectation can
//! catch a scene built wrong.

use gost_core::geometry::{Point, Size};
use gost_core::layout::LayoutEngine;
use gost_core::{Color, Element, Gradient, GradientStop, Paint, Theme, UiTree};
use gost_render::build_scene;
use gost_render::{Renderer as _, Scene};
use gost_render_cpu::CpuRenderer;
use gost_text::FontRegistry;

const SIZE: Size = Size::new(160.0, 120.0);

fn rendered(paint: Paint) -> Vec<u8> {
    let theme = Theme::dark();
    let screen = Element::new("box")
        .left(20.0)
        .top(20.0)
        .width(60.0)
        .height(60.0)
        .background(paint);
    let mut tree = UiTree::from_element(screen);
    let fonts = FontRegistry::embedded();
    LayoutEngine::default()
        .layout(&mut tree, SIZE, &fonts)
        .expect("layout");
    let scene: Scene = build_scene(&tree, &theme);
    let fonts = std::rc::Rc::new(FontRegistry::embedded());
    let mut renderer = CpuRenderer::new(SIZE.width as u32, SIZE.height as u32, fonts);
    renderer.begin(SIZE);
    for primitive in &scene.primitives {
        renderer.draw(primitive);
    }
    renderer.end();
    renderer.pixels().to_vec()
}

fn sample(buffer: &[u8], x: usize, y: usize) -> [u8; 4] {
    let index = (y * SIZE.width as usize + x) * 4;
    buffer[index..index + 4].try_into().expect("pixel")
}

fn vertical_ramp() -> Paint {
    Paint::Gradient(Gradient::Linear {
        start: Point::new(0.0, 0.0),
        end: Point::new(0.0, 1.0),
        stops: vec![
            GradientStop::new(0.0, Color::hex(0xFF0000)),
            GradientStop::new(1.0, Color::hex(0x0000FF)),
        ],
    })
}

#[test]
fn a_css_gradient_ramps_across_the_box_instead_of_collapsing() {
    let rendered = rendered(vertical_ramp());
    let top = sample(&rendered, 50, 22);
    let bottom = sample(&rendered, 50, 78);
    // Near the first stop, then near the last: the ramp spans the BOX, not one
    // pixel. Sampling 2 px inside the edges keeps the antialiased boundary
    // rows out of the assertion.
    assert!(
        top[0] > 180 && top[2] < 90,
        "the box top must be near the FIRST stop (red), got {top:?}"
    );
    assert!(
        bottom[2] > 180 && bottom[0] < 90,
        "the box bottom must be near the LAST stop (blue), got {bottom:?}"
    );
}

#[test]
fn a_horizontal_ramp_runs_left_to_right() {
    let rendered = rendered(Paint::Gradient(Gradient::Linear {
        start: Point::new(0.0, 0.0),
        end: Point::new(1.0, 0.0),
        stops: vec![
            GradientStop::new(0.0, Color::hex(0xFF0000)),
            GradientStop::new(1.0, Color::hex(0x0000FF)),
        ],
    }));
    let left = sample(&rendered, 22, 50);
    let right = sample(&rendered, 78, 50);
    assert!(
        left[0] > 180 && right[2] > 180,
        "left edge red, right edge blue: left {left:?} right {right:?}"
    );
}

#[test]
fn the_ramp_follows_a_translated_box() {
    // The gradient is resolved against the LAYOUT box and moved by the same
    // transform. If the resolution ignored the transform, a translated box
    // would paint its ramp at the layout position — outside itself.
    let theme = Theme::dark();
    // Vertical translation on purpose: the ramp is vertical, so a horizontal
    // shift cannot expose a gradient that stayed behind (its values do not
    // depend on x). A mutation that dropped the transform passed the first
    // version of this test for exactly that reason.
    let screen = Element::new("box")
        .left(20.0)
        .top(20.0)
        .width(60.0)
        .height(60.0)
        .translate(0.0, 30.0)
        .background(vertical_ramp());
    let mut tree = UiTree::from_element(screen);
    let fonts = FontRegistry::embedded();
    LayoutEngine::default()
        .layout(&mut tree, SIZE, &fonts)
        .expect("layout");
    let scene: Scene = build_scene(&tree, &theme);
    let fonts = std::rc::Rc::new(FontRegistry::embedded());
    let mut renderer = CpuRenderer::new(SIZE.width as u32, SIZE.height as u32, fonts);
    renderer.begin(SIZE);
    for primitive in &scene.primitives {
        renderer.draw(primitive);
    }
    renderer.end();
    let rendered = renderer.pixels();

    // The box now occupies y 50..110 (x unchanged). Its top must be red AT
    // THE PAINTED position — that is the assertion a gradient left behind
    // fails — and a point inside the LAYOUT box but above the painted one
    // must be background.
    let at_box_top = sample(rendered, 50, 52);
    let above_painted = sample(rendered, 50, 35);
    assert!(
        at_box_top[0] > 180,
        "the ramp must start where the box was translated to, got {at_box_top:?}"
    );
    assert_eq!(
        above_painted[3], 0,
        "the layout position must not be painted by the translated box"
    );
}

#[test]
fn a_scaled_box_scales_its_gradient() {
    // At 2x about the corner (20,20), the box covers 20..140 in both axes —
    // the corner stays, the size doubles. The ramp must span THAT box:
    // fractions of a box scale with the box.
    let theme = Theme::dark();
    let screen = Element::new("box")
        .left(20.0)
        .top(20.0)
        .width(60.0)
        .height(60.0)
        .scale(2.0)
        .background(vertical_ramp());
    let mut tree = UiTree::from_element(screen);
    let fonts = FontRegistry::embedded();
    LayoutEngine::default()
        .layout(&mut tree, Size::new(300.0, 300.0), &fonts)
        .expect("layout");
    let scene: Scene = build_scene(&tree, &theme);
    let big = Size::new(300.0, 300.0);
    let fonts = std::rc::Rc::new(FontRegistry::embedded());
    let mut renderer = CpuRenderer::new(300, 300, fonts);
    renderer.begin(big);
    for primitive in &scene.primitives {
        renderer.draw(primitive);
    }
    renderer.end();
    let rendered = renderer.pixels();
    let index = |x: usize, y: usize| (y * 300 + x) * 4;
    let top: [u8; 4] = rendered[index(80, 22)..index(80, 22) + 4]
        .try_into()
        .expect("pixel");
    let bottom: [u8; 4] = rendered[index(80, 138)..index(80, 138) + 4]
        .try_into()
        .expect("pixel");
    assert!(
        top[0] > 180 && top[2] < 90,
        "the SCALED box's top must be near the first stop, got {top:?}"
    );
    assert!(
        bottom[2] > 180 && bottom[0] < 90,
        "the SCALED box's bottom must be near the last stop, got {bottom:?}"
    );
}
