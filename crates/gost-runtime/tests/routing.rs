//! A4 slice 2: event routing — bubbling, cancellation, capture, hover.
//!
//! Each test pins one rule that the previous design could not express:
//! "the leaf owns everything" (no bubbling), a platform-side global `pressed`
//! flag (drag dies outside the widget), and hover reported only while a button
//! was held down. The assertions are about *which handler ran and in what
//! order*, never about how long an event took — order is deterministic,
//! timing on shared runners is not.

use std::cell::RefCell;
use std::rc::Rc;

use gost_core::{
    Element, EventFlow, InputEvent, Key, Modifiers, PointerButton, PointerInfo, Rect, Size, Theme,
};
use gost_runtime::UiRuntime;
use gost_widgets::{Button, Column, Text, Widget};

const VIEWPORT: Size = Size::new(393.0, 852.0);

fn info_at(x: f32, y: f32) -> InputEvent {
    InputEvent::PointerDown(PointerInfo {
        position: gost_core::Point::new(x, y),
        local: gost_core::Point::ZERO,
        rect: Rect::ZERO,
        button: PointerButton::Primary,
        modifiers: Modifiers::none(),
    })
}

fn up_at(x: f32, y: f32) -> InputEvent {
    InputEvent::PointerUp(PointerInfo {
        position: gost_core::Point::new(x, y),
        local: gast(x, y),
        rect: Rect::ZERO,
        button: PointerButton::Primary,
        modifiers: Modifiers::none(),
    })
}

fn gast(x: f32, y: f32) -> gost_core::Point {
    gost_core::Point::new(x, y)
}

/// A container with a clickable child, both recording what they saw.
fn nested_screen(log: Rc<RefCell<Vec<&'static str>>>) -> Element {
    let theme = Theme::dark();
    let container_log = Rc::clone(&log);
    let container_up_log = Rc::clone(&log);
    let container_key_log = Rc::clone(&log);
    let leaf_down_log = Rc::clone(&log);
    let leaf_up_log = Rc::clone(&log);
    let leaf_click_log = Rc::clone(&log);

    Column::new()
        .gap(0.0)
        .padding(0.0)
        .child(
            Element::new("container")
                .width(200.0)
                .height(200.0)
                .on_pointer_down(move |_| {
                    container_log.borrow_mut().push("container-down");
                    EventFlow::Continue
                })
                .on_pointer_up(move |_| {
                    container_up_log.borrow_mut().push("container-up");
                    EventFlow::Continue
                })
                .on_key_down(move |_, _| {
                    container_key_log.borrow_mut().push("container-key");
                    EventFlow::Continue
                })
                .child(
                    Element::new("leaf")
                        .width(100.0)
                        .height(100.0)
                        .on_pointer_down(move |_| {
                            leaf_down_log.borrow_mut().push("leaf-down");
                            EventFlow::Continue
                        })
                        .on_pointer_up(move |_| {
                            leaf_up_log.borrow_mut().push("leaf-up");
                            EventFlow::Stop
                        })
                        .on_click(move || {
                            leaf_click_log.borrow_mut().push("leaf-click");
                        })
                        .focusable(true),
                ),
        )
        .build(&theme)
}

#[test]
fn events_bubble_from_leaf_to_ancestors() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut runtime = UiRuntime::new(VIEWPORT, Theme::dark());
    runtime
        .prepare(nested_screen(Rc::clone(&log)))
        .expect("prepare");
    runtime.paint_cpu().expect("paint");

    // The leaf occupies (0,0)-(100,100) inside the 200x200 container.
    runtime.dispatch(info_at(40.0, 40.0));
    assert_eq!(
        *log.borrow(),
        vec!["leaf-down", "container-down"],
        "a press must reach the leaf first, then bubble to ancestors"
    );
}

#[test]
fn stop_ends_the_walk() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut runtime = UiRuntime::new(VIEWPORT, Theme::dark());
    runtime
        .prepare(nested_screen(Rc::clone(&log)))
        .expect("prepare");
    runtime.paint_cpu().expect("paint");

    // The leaf's up-handler returns Stop, so the container must not see it.
    runtime.dispatch(info_at(40.0, 40.0));
    log.borrow_mut().clear();
    runtime.dispatch(up_at(40.0, 40.0));
    // What Stop means: the ancestor never sees the release. The leaf's own
    // click still fires, because consuming propagation is not the same thing
    // as cancelling the activation of the widget that was pressed.
    let seen = log.borrow();
    assert!(
        !seen.contains(&"container-up"),
        "Stop must end the walk, yet the container still saw the release: {seen:?}"
    );
    assert!(
        seen.contains(&"leaf-up"),
        "the leaf owns the release: {seen:?}"
    );
    assert!(
        seen.contains(&"leaf-click"),
        "cancelling propagation must not cancel the pressed widget's own \
         activation: {seen:?}"
    );
}

#[test]
fn click_fires_on_release_not_on_press() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut runtime = UiRuntime::new(VIEWPORT, Theme::dark());
    runtime
        .prepare(nested_screen(Rc::clone(&log)))
        .expect("prepare");
    runtime.paint_cpu().expect("paint");

    runtime.dispatch(info_at(40.0, 40.0));
    assert!(
        !log.borrow().contains(&"leaf-click"),
        "a press alone must not fire a click — that is how drags become \
         accidental activations"
    );
    log.borrow_mut().clear();
    runtime.dispatch(up_at(40.0, 40.0));
    assert!(
        log.borrow().contains(&"leaf-click"),
        "release inside the pressed node must fire its click: {log:?}"
    );
}

#[test]
fn release_outside_the_pressed_node_does_not_click_it() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut runtime = UiRuntime::new(VIEWPORT, Theme::dark());
    runtime
        .prepare(nested_screen(Rc::clone(&log)))
        .expect("prepare");
    runtime.paint_cpu().expect("paint");

    runtime.dispatch(info_at(40.0, 40.0));
    log.borrow_mut().clear();
    // Released far away, on the container's empty corner.
    runtime.dispatch(up_at(180.0, 180.0));
    assert!(
        !log.borrow().contains(&"leaf-click"),
        "a press-and-release that ends off the widget must not activate it: {:?}",
        *log.borrow()
    );
}

#[test]
fn hover_marks_only_the_nodes_that_flipped() {
    let theme = Theme::dark();
    let screen = Column::new()
        .child(Button::primary("кнопка"))
        .child(Text::new("подпись").size(13.0))
        .build(&theme);
    let mut runtime = UiRuntime::new(VIEWPORT, theme);
    runtime.prepare(screen).expect("prepare");
    runtime.paint_cpu().expect("paint");

    let button = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "button")
        .expect("button")
        .id;

    let before = runtime.stats();
    let changed = runtime.dispatch(InputEvent::PointerMove {
        position: gost_core::Point::new(
            runtime.painted_rect(button).unwrap().center().x,
            runtime.painted_rect(button).unwrap().center().y,
        ),
        modifiers: Modifiers::none(),
    });
    assert!(changed, "moving onto a control must schedule a frame");
    assert!(
        runtime.node_state(button).is_some_and(|state| state.hover),
        "the hovered button must be recorded as hovered"
    );

    // Moving again inside the same node changes nothing: no frame, no damage.
    let again = runtime.dispatch(InputEvent::PointerMove {
        position: gost_core::Point::new(
            runtime.painted_rect(button).unwrap().center().x,
            runtime.painted_rect(button).unwrap().center().y,
        ),
        modifiers: Modifiers::none(),
    });
    assert!(
        !again,
        "a mouse move that flipped nothing must not cost a frame (before {before})"
    );
}

#[test]
fn keyboard_events_reach_the_focused_node_and_its_ancestors() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut runtime = UiRuntime::new(VIEWPORT, Theme::dark());
    runtime
        .prepare(nested_screen(Rc::clone(&log)))
        .expect("prepare");
    runtime.paint_cpu().expect("paint");

    let leaf = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "leaf")
        .expect("leaf focusable")
        .id
        .0;
    assert!(runtime.focus_node(leaf), "the leaf takes focus");

    let consumed = runtime.dispatch(InputEvent::KeyDown {
        key: Key::Tab,
        modifiers: Modifiers::none(),
    });
    assert!(
        !consumed,
        "nothing stopped this key, so it must not be reported as consumed"
    );
    assert_eq!(
        *log.borrow(),
        vec!["container-key"],
        "a key on the focused leaf must bubble to its ancestors"
    );
}

#[test]
fn disabled_nodes_are_skipped_by_routing() {
    let theme = Theme::dark();
    let log = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&log);
    let screen = Column::new()
        .child(
            Element::new("dead")
                .width(100.0)
                .height(100.0)
                .disabled(true)
                .on_pointer_down(move |_| {
                    sink.borrow_mut().push("dead-down");
                    EventFlow::Continue
                })
                .focusable(true),
        )
        .build(&theme);

    let mut runtime = UiRuntime::new(VIEWPORT, theme);
    runtime.prepare(screen).expect("prepare");
    runtime.paint_cpu().expect("paint");
    runtime.dispatch(info_at(20.0, 20.0));
    assert!(
        log.borrow().is_empty(),
        "a disabled control must not react: {:?}",
        *log.borrow()
    );
}

#[test]
fn capture_is_released_even_when_the_pointer_ends_elsewhere() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut runtime = UiRuntime::new(VIEWPORT, Theme::dark());
    runtime
        .prepare(nested_screen(Rc::clone(&log)))
        .expect("prepare");
    runtime.paint_cpu().expect("paint");

    runtime.dispatch(info_at(40.0, 40.0));
    log.borrow_mut().clear();
    // Release far away: with capture the pressed node still sees the up, and
    // capture must not survive the release.
    runtime.dispatch(up_at(300.0, 700.0));
    let after = runtime.dispatch(info_at(40.0, 40.0));
    assert!(after, "a second press must still route");
    log.borrow_mut().clear();
    runtime.dispatch(up_at(40.0, 40.0));
    assert!(
        log.borrow().contains(&"leaf-click"),
        "capture must not leak and break later clicks: {:?}",
        *log.borrow()
    );
}
