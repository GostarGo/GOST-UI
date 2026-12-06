//! `Element::scale`: a paint-time uniform scale with the same three-consumer
//! contract as `translate` (ADR-031).
//!
//! The failure modes these tests pin, in order of how easily they ship: the
//! box scales but the text does not (small glyphs in a big frame); hit-testing
//! stays in layout space (the app shows one thing and answers at another); the
//! accessibility rects stay behind (a screen reader points at the wrong box);
//! a scale inside a scale or a translate inside a scale composes wrongly. Each
//! has been shown to fail by mutating the code (see the module history in
//! ADR-031 for the method).

use gost_core::{Element, Size, Theme};
use gost_runtime::UiRuntime;
use gost_widgets::{Button, Column, Widget};

const VIEWPORT: Size = Size::new(393.0, 852.0);

/// One panel at a known layout position, scaled by `factor`.
fn panel(factor: f32) -> UiRuntime {
    let theme = Theme::dark();
    let screen = Column::new()
        .width_full()
        .height(VIEWPORT.height)
        .padding(0.0)
        .child(
            Element::new("panel")
                .left(100.0)
                .top(100.0)
                .width(200.0)
                .height(50.0)
                .absolute()
                .scale(factor)
                .on_click(|| {})
                .child(Button::primary("Нажми").build(&theme)),
        )
        .build(&theme);
    let mut runtime = UiRuntime::new(VIEWPORT, theme);
    runtime.prepare(screen).expect("prepare");
    runtime.paint_cpu().expect("paint");
    runtime
}

fn panel_id(runtime: &UiRuntime) -> gost_core::NodeId {
    runtime
        .tree()
        .iter()
        .find(|node| node.tag == "panel")
        .map(|node| node.id)
        .expect("panel node")
}

#[test]
fn the_box_doubles_in_size_and_keeps_its_corner() {
    let runtime = panel(2.0);
    let painted = runtime
        .tree()
        .painted_rect(panel_id(&runtime))
        .expect("painted");
    // Scale is about the node's own top-left corner: the corner stays, the
    // size multiplies. Anchoring anywhere else is a valid choice but a
    // different one, and everything downstream (hit boxes, a11y) follows this
    // one.
    assert_eq!(painted.x, 100.0, "the corner stays at its layout position");
    assert_eq!(painted.y, 100.0);
    assert_eq!(painted.width, 400.0, "2x scale doubles the width");
    assert_eq!(painted.height, 100.0, "2x scale doubles the height");
}

#[test]
fn a_shrunken_box_shrinks_in_painted_space() {
    let runtime = panel(0.5);
    let painted = runtime
        .tree()
        .painted_rect(panel_id(&runtime))
        .expect("painted");
    assert_eq!(painted.width, 100.0);
    assert_eq!(painted.height, 25.0);
}

#[test]
fn a_click_lands_on_the_scaled_box_not_the_layout_box() {
    // At 2x, the panel covers x 100..500, y 100..200. The layout box covered
    // only x 100..300, y 100..150. A click at (350, 150) is inside the PAINTED
    // box and outside the layout one: if hit-testing ignored the scale, the
    // app would draw a big button that ignores clicks on its right half.
    let runtime = panel(2.0);
    let hit = runtime.hit_test(gost_core::Point::new(350.0, 150.0));
    assert!(
        hit.is_some(),
        "a click inside the scaled box must land: the drawn button must answer"
    );

    // And at 0.5x the box covers only x 100..200, y 100..125. A click at
    // (150, 140) is inside the LAYOUT box and outside the painted one: it must
    // not hit, or the app would answer clicks in empty space.
    let shrunk = panel(0.5);
    let miss = shrunk.hit_test(gost_core::Point::new(150.0, 140.0));
    assert!(
        miss.is_none(),
        "a click outside the scaled box must miss: nothing is drawn there"
    );
}

#[test]
fn the_accessibility_rect_is_the_painted_one() {
    // A bare container is rightly absent from the accessibility tree, so this
    // checks the BUTTON inside the scaled panel: whatever its layout box is,
    // the screen reader must be pointed at the painted one.
    let runtime = panel(2.0);
    let button = runtime
        .tree()
        .iter()
        .find(|node| node.role == gost_core::Role::Button)
        .map(|node| node.id)
        .expect("button");
    let painted = runtime.tree().painted_rect(button).expect("painted");
    let a11y = runtime
        .accessibility_nodes()
        .into_iter()
        .find(|node| node.id == button.0)
        .expect("the button is reported to assistive technology");
    assert_eq!(
        a11y.rect, painted,
        "the reported rect must be the painted one, not the layout box"
    );
    // The button hugs its content, so the scaled size is asserted against its
    // own layout box, not the panel's: painted must be exactly 2x in both
    // axes.
    let layout = runtime.tree().get(button).expect("node").rect;
    assert!(
        (painted.width - 2.0 * layout.width).abs() < 0.5,
        "painted width must be 2x layout: {painted:?} vs {layout:?}"
    );
    assert!(
        (painted.height - 2.0 * layout.height).abs() < 0.5,
        "painted height must be 2x layout: {painted:?} vs {layout:?}"
    );
}

#[test]
fn the_scene_draws_scaled_text() {
    // The box is easy; the TEXT is where half-right transforms ship. The glyph
    // size must scale with the box, or a 2x panel renders 14 px text inside a
    // 400 px frame.
    let theme = Theme::dark();
    let screen = Element::new("panel")
        .left(10.0)
        .top(10.0)
        .width(200.0)
        .height(50.0)
        .absolute()
        .scale(2.0)
        .child(
            Element::new("label")
                .font(gost_core::TextStyle::new(14.0))
                .label("Масштаб"),
        );
    let mut runtime = UiRuntime::new(VIEWPORT, theme);
    runtime.prepare(screen).expect("prepare");
    runtime.paint_cpu().expect("paint");
    let style = runtime
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            gost_render::Primitive::Text { style, .. } => Some(style.size),
            _ => None,
        })
        .expect("the label is drawn");
    assert_eq!(
        style, 28.0,
        "the glyph size must scale with the box it sits in"
    );
}

#[test]
fn a_translate_inside_a_scale_is_itself_scaled() {
    // Transforms do not commute, and this is the case that proves the
    // composition: a child translated by 5 layout px inside a 2x container
    // moves 10 painted px. Accumulating translations in painted space instead
    // would move it 5 — half the distance, wrong on every scaled screen.
    let theme = Theme::dark();
    let build = |translate: f32| {
        let screen = Column::new()
            .width_full()
            .height(VIEWPORT.height)
            .child(
                Element::new("outer")
                    .left(0.0)
                    .top(0.0)
                    .width(200.0)
                    .height(200.0)
                    .absolute()
                    .scale(2.0)
                    .child(
                        Element::new("inner")
                            .left(10.0)
                            .top(10.0)
                            .width(40.0)
                            .height(20.0)
                            .absolute()
                            .translate(translate, 0.0),
                    ),
            )
            .build(&theme);
        let mut runtime = UiRuntime::new(VIEWPORT, theme.clone());
        runtime.prepare(screen).expect("prepare");
        runtime.paint_cpu().expect("paint");
        runtime
            .tree()
            .iter()
            .find(|node| node.tag == "inner")
            .map(|node| runtime.tree().painted_rect(node.id).expect("painted").x)
            .expect("inner node")
    };
    let at_zero = build(0.0);
    let at_five = build(5.0);
    assert!(
        (at_five - at_zero - 10.0).abs() < 0.5,
        "a 5 px translate inside a 2x scale must move 10 painted px, got \
         {at_zero} -> {at_five}"
    );
}

#[test]
fn a_non_positive_factor_is_ignored_not_mirrored() {
    // Zero would make the hit-test divide by nothing at all; negative would
    // mirror the subtree, which is a different feature. Both are refused at
    // the setter, and the box is drawn unscaled.
    for factor in [0.0, -1.0] {
        let runtime = panel(factor);
        let painted = runtime
            .tree()
            .painted_rect(panel_id(&runtime))
            .unwrap_or_else(|| panic!("factor {factor} must still paint"));
        assert_eq!(
            (painted.width, painted.height),
            (200.0, 50.0),
            "factor {factor} must be treated as 1.0"
        );
    }
}

#[test]
fn scrolling_inside_a_scaled_container_moves_a_scaled_distance() {
    // The scroll is in layout units; the painted distance it produces must go
    // through the same transform. Otherwise a scaled list scrolls at the wrong
    // speed — half or double the finger's movement. The row is built at ONE
    // layout position and the container's scroll does the moving, exactly like
    // a real list.
    let theme = Theme::dark();
    let build = |scroll: f32| {
        let screen = Column::new()
            .width_full()
            .height(VIEWPORT.height)
            .child(
                Element::new("scaled-scroll")
                    .left(0.0)
                    .top(0.0)
                    .width(200.0)
                    .height(200.0)
                    .absolute()
                    .clip()
                    .scale(2.0)
                    .scroll(0.0, scroll)
                    .child(
                        Element::new("row")
                            .left(0.0)
                            .top(20.0)
                            .width(100.0)
                            .height(20.0)
                            .absolute(),
                    ),
            )
            .build(&theme);
        let mut runtime = UiRuntime::new(VIEWPORT, theme.clone());
        runtime.prepare(screen).expect("prepare");
        runtime.paint_cpu().expect("paint");
        runtime
            .tree()
            .iter()
            .find(|node| node.tag == "row")
            .map(|node| runtime.tree().painted_rect(node.id).expect("painted").y)
            .expect("row")
    };
    let at_zero = build(0.0);
    let at_fifty = build(50.0);
    assert!(
        (at_zero - at_fifty - 100.0).abs() < 0.5,
        "a 50 px scroll inside a 2x container must move the content 100 \
         painted px, got {at_zero} -> {at_fifty}"
    );
}
