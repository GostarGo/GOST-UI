//! Runtime-added decorations: focus ring shape and z-order.
//!
//! Both of these were hardcoded in the runtime and neither was covered by a
//! test, which is exactly why they survived: a ring with a fixed 7 px radius
//! looks plausible on a rounded button, and appending it to the END of the
//! display list only shows up when something overlaps.

use gost_core::{Corners, Size, Theme};
use gost_render::{Primitive, Scene};
use gost_runtime::UiRuntime;
use gost_widgets::{Column, Widget};

const VIEWPORT: Size = Size::new(393.0, 852.0);

fn build(screen: gost_widgets::Column) -> UiRuntime {
    let theme = Theme::dark();
    let mut runtime = UiRuntime::new(VIEWPORT, theme);
    runtime
        .prepare(screen.build(&Theme::dark()))
        .expect("prepare");
    runtime.paint_cpu().expect("paint");
    runtime
}

/// Finds the runtime's focus-ring stroke: the only stroke the catalog itself
/// does not draw in these fixtures.
fn ring(scene: &Scene) -> Option<(Corners, gost_core::Rect)> {
    scene.primitives.iter().find_map(|primitive| {
        if let Primitive::Stroke {
            rect,
            radius,
            border,
            ..
        } = primitive
            && border.width == 2.0
        {
            return Some((*radius, *rect));
        }
        None
    })
}

#[test]
fn the_focus_ring_follows_the_node_radius() {
    // A square node must get a square ring. The old code hardcoded 7.0 on all
    // four corners regardless of what it surrounded.
    let mut runtime =
        build(Column::new().child(gost_widgets::Button::primary("кнопка").radius(0.0)));
    let button = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "button")
        .expect("button")
        .id;
    assert!(runtime.focus_node(button.0));
    runtime.restage().expect("restage");
    runtime.paint_cpu().expect("paint");

    let (radius, _) = ring(runtime.scene()).expect("focus ring is painted");
    assert_eq!(
        radius.top_left, 3.0,
        "a square node's ring is the ring offset, not a baked 7 px"
    );
}

#[test]
fn a_pill_shaped_node_gets_a_pill_ring() {
    let mut runtime =
        build(Column::new().child(gost_widgets::Button::primary("пилюля").radius(24.0)));
    let button = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "button")
        .expect("button")
        .id;
    assert!(runtime.focus_node(button.0));
    runtime.restage().expect("restage");
    runtime.paint_cpu().expect("paint");

    let (radius, _) = ring(runtime.scene()).expect("focus ring is painted");
    assert_eq!(
        radius.top_left, 27.0,
        "the ring grows with the node's radius so the arcs stay concentric"
    );
}

#[test]
fn the_ring_paints_inside_its_node_slice_not_on_top_of_everything() {
    // Two nodes: the focused one is FIRST in the tree. The ring belongs to the
    // first node, so every primitive of the later sibling must paint above it.
    // Appending to the end of the display list put the ring above the sibling
    // - a decoration of one node drawing over another.
    let mut runtime = build(
        Column::new()
            .child(gost_widgets::Button::primary("первый"))
            .child(gost_widgets::Text::new("второй узел")),
    );
    let button = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "button")
        .expect("button")
        .id;
    assert!(runtime.focus_node(button.0));
    runtime.restage().expect("restage");
    runtime.paint_cpu().expect("paint");

    let scene = runtime.scene();
    let ring_index = scene
        .primitives
        .iter()
        .position(|primitive| {
            matches!(primitive, Primitive::Stroke { border, .. } if border.width == 2.0)
        })
        .expect("focus ring is painted");
    let button_range = scene
        .node_ranges
        .iter()
        .find(|range| range.id == button)
        .expect("the button has a range");
    assert!(
        ring_index >= button_range.start && ring_index < button_range.end,
        "the ring belongs to the button's slice [{}, {}), got {ring_index}",
        button_range.start,
        button_range.end
    );
    // The next slice in the list is the later sibling: the ring must not
    // appear after it.
    if let Some(next) = scene
        .node_ranges
        .iter()
        .find(|range| range.start >= button_range.end)
    {
        assert!(
            ring_index < next.start,
            "the ring must paint before the later sibling (ring {ring_index}, sibling starts {})",
            next.start
        );
    }
}

#[test]
fn inserting_a_decoration_keeps_ranges_consistent() {
    // Every primitive must belong to exactly one range: insertion shifts
    // indices, and a stale one would mis-attribute damage (a scrolling list
    // would repaint the wrong rows).
    let mut runtime = build(
        Column::new()
            .child(gost_widgets::Button::primary("кнопка"))
            .child(gost_widgets::Text::new("текст")),
    );
    let button = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "button")
        .expect("button")
        .id;
    assert!(runtime.focus_node(button.0));
    runtime.restage().expect("restage");
    runtime.paint_cpu().expect("paint");

    let scene = runtime.scene();
    for range in &scene.node_ranges {
        assert!(
            range.start <= range.end && range.end <= scene.primitives.len(),
            "range {:?} is out of bounds for {} primitives",
            (range.start, range.end),
            scene.primitives.len()
        );
    }
}
