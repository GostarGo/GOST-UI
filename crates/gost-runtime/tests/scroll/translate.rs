//! `Element::translate`: shifting a node at paint time must move the picture,
//! the clicks and the accessibility rects together.
//!
//! This is the same three-consumer contract ADR-019 established for scroll: a
//! transform that moves only some of them produces a screen that "shows one
//! thing and hits another", and no counter notices. Each consumer is checked
//! against the others, not against a number chosen in advance.

use gost_core::{
    Element, InputEvent, Modifiers, Point, PointerButton, PointerInfo, Rect, Size, Theme,
};
use gost_runtime::UiRuntime;
use gost_widgets::{Column, ListRow, Widget};

const VIEWPORT: Size = Size::new(393.0, 852.0);

fn screen(offset: f32) -> Element {
    let theme = Theme::dark();
    Column::new()
        .width_full()
        .height(VIEWPORT.height)
        .padding(12.0)
        .child(
            // `translate` is an `Element` API: every widget builds to an
            // element, so a container that needs it uses one directly.
            Element::new("sliding-panel")
                .width_full()
                .column()
                .translate(0.0, offset)
                .child(ListRow::new("Строка A").on_click(|| {}).build(&theme))
                .child(ListRow::new("Строка B").on_click(|| {}).build(&theme)),
        )
        .build(&theme)
}

fn runtime(offset: f32) -> UiRuntime {
    let mut runtime = UiRuntime::new(VIEWPORT, Theme::dark());
    runtime.prepare(screen(offset)).expect("prepare");
    runtime.paint_cpu().expect("paint");
    runtime
}

fn row(runtime: &UiRuntime, title: &str) -> gost_core::NodeId {
    runtime
        .tree()
        .iter()
        .find(|node| {
            node.tag == "list-row-title" && node.text.as_ref().is_some_and(|t| t.text == title)
        })
        .map(|node| node.id)
        .expect("row title")
}

fn click(runtime: &mut UiRuntime, at: Point) -> bool {
    let info = PointerInfo {
        position: at,
        local: Point::ZERO,
        rect: Rect::ZERO,
        button: PointerButton::Primary,
        modifiers: Modifiers::none(),
    };
    runtime.dispatch(InputEvent::PointerDown(info));
    runtime.dispatch(InputEvent::PointerUp(info))
}

#[test]
fn translating_moves_the_painted_rect_by_exactly_the_amount() {
    let base = runtime(0.0);
    let moved = runtime(60.0);
    let id = row(&base, "Строка A");
    let before = base.tree().painted_rect(id).expect("painted");
    let after = moved.tree().painted_rect(id).expect("painted");
    assert!(
        (after.y - before.y - 60.0).abs() < 0.5,
        "a 60 px translation must move the row by 60 px, got {} -> {}",
        before.y,
        after.y
    );
    assert!(
        (after.x - before.x).abs() < 0.01,
        "a vertical translation must not move anything horizontally"
    );
}

#[test]
fn the_translated_node_itself_moves_too() {
    // The row above is a DESCENDANT of the translated panel, so its shift
    // comes from the ancestor accumulation. This checks the other branch: a
    // node carrying the translation on itself. A mutation that drops the
    // own-field term passed the descendant test alone — this is why both
    // exist.
    let base = runtime(0.0);
    let moved = runtime(60.0);
    let panel = |runtime: &UiRuntime| {
        runtime
            .tree()
            .iter()
            .find(|node| node.tag == "sliding-panel")
            .map(|node| node.id)
            .expect("panel")
    };
    let before = base.tree().painted_rect(panel(&base)).expect("painted");
    let after = moved.tree().painted_rect(panel(&moved)).expect("painted");
    assert!(
        (after.y - before.y - 60.0).abs() < 0.5,
        "the node that carries the translation must move by it: {} -> {}",
        before.y,
        after.y
    );
}

#[test]
fn a_translated_row_is_clicked_where_it_is_drawn() {
    // The painted rect and the hit point must agree exactly: this is the
    // failure mode where a widget is drawn at one place and answers at
    // another.
    let runtime = runtime(60.0);
    let id = row(&runtime, "Строка A");
    let painted = runtime.tree().painted_rect(id).expect("painted");
    let hit = runtime
        .hit_test(painted.center())
        .expect("the painted centre is hittable");
    let hit_painted = runtime.tree().painted_rect(hit).expect("painted hit");
    assert!(
        hit_painted.contains(painted.center()),
        "the node found at the painted centre must cover it: {hit_painted:?} vs {:?}",
        painted.center()
    );

    // And the old layout position must no longer answer: the row really moved.
    let layout = runtime.tree().get(id).expect("node").rect;
    if (layout.y - painted.y).abs() > 20.0 {
        let stale = runtime.hit_test(Point::new(layout.center().x, layout.center().y));
        assert_ne!(
            stale,
            Some(id),
            "the layout position must not still hit the translated row"
        );
    }
}

#[test]
fn the_accessibility_rect_follows_the_translation() {
    let base = runtime(0.0);
    let moved = runtime(60.0);
    let id = row(&base, "Строка A");
    let before = base
        .accessibility_nodes()
        .into_iter()
        .find(|node| node.id == id.0)
        .expect("a11y node");
    let after = moved
        .accessibility_nodes()
        .into_iter()
        .find(|node| node.id == id.0)
        .expect("a11y node");
    assert!(
        (after.rect.y - before.rect.y - 60.0).abs() < 0.5,
        "a screen reader must be pointed at the painted position: {} -> {}",
        before.rect.y,
        after.rect.y
    );
}

#[test]
fn a_translated_click_reaches_the_row() {
    // The click actually fires. Without this the test above could pass on a
    // tree where hit-testing agrees with painting but nothing is delivered.
    let mut runtime = runtime(60.0);
    let id = row(&runtime, "Строка A");
    let painted = runtime.tree().painted_rect(id).expect("painted");
    assert!(
        click(&mut runtime, painted.center()),
        "a click at the painted position must reach the row"
    );
}

#[test]
fn the_scene_itself_is_drawn_at_the_translated_position() {
    // The third consumer: what actually reaches the renderer. A transform that
    // moves hit-testing and accessibility but not the primitives would pass
    // every check above and still paint the panel in the old place.
    let base = runtime(0.0);
    let moved = runtime(60.0);
    let text_y = |runtime: &UiRuntime, needle: &str| -> f32 {
        runtime
            .scene()
            .primitives
            .iter()
            .find_map(|primitive| match primitive {
                gost_render::Primitive::Text { text, rect, .. } if text.contains(needle) => {
                    Some(rect.y)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("no primitive for {needle:?}"))
    };
    let before = text_y(&base, "Строка A");
    let after = text_y(&moved, "Строка A");
    assert!(
        (after - before - 60.0).abs() < 0.5,
        "the drawn text must move with the node: {before} -> {after}"
    );
}
