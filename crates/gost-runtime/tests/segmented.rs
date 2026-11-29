//! Behaviour tests for the `Segmented` control: one value out of N, one tab
//! stop (ADR-021), arrows move the selection and fire `on_change` per move.
//!
//! These are routing-level tests, not snapshot tests: the assertion is about
//! which handler fired and which node took focus, which is what a click/keys
//! contract means here.

use std::cell::RefCell;
use std::rc::Rc;

use gost_core::{InputEvent, Key, Modifiers, Point, PointerButton, PointerInfo, Rect, Size, Theme};
use gost_runtime::UiRuntime;
use gost_widgets::{Column, Segmented, Widget};

const VIEWPORT: Size = Size::new(393.0, 852.0);

fn press_at(x: f32, y: f32) -> InputEvent {
    InputEvent::PointerDown(PointerInfo {
        position: Point::new(x, y),
        local: Point::ZERO,
        rect: Rect::ZERO,
        button: PointerButton::Primary,
        modifiers: Modifiers::none(),
    })
}

fn release_at(x: f32, y: f32) -> InputEvent {
    InputEvent::PointerUp(PointerInfo {
        position: Point::new(x, y),
        local: Point::ZERO,
        rect: Rect::ZERO,
        button: PointerButton::Primary,
        modifiers: Modifiers::none(),
    })
}

fn key(key: Key) -> InputEvent {
    InputEvent::KeyDown {
        key,
        modifiers: Modifiers::none(),
    }
}

fn control() -> (UiRuntime, Rc<RefCell<Vec<String>>>) {
    let log = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&log);
    let theme = Theme::dark();
    let screen = Column::new().child(
        Segmented::new()
            .option("list", "Список")
            .option("grid", "Сетка")
            .option("map", "Карта")
            .value("list")
            .on_change(move |id| sink.borrow_mut().push(id.to_owned())),
    );
    let mut runtime = UiRuntime::new(VIEWPORT, theme);
    runtime
        .prepare(screen.build(&Theme::dark()))
        .expect("prepare");
    runtime.paint_cpu().expect("paint");
    (runtime, log)
}

#[test]
fn click_on_a_segment_fires_on_change_with_its_id() {
    let (mut runtime, log) = control();
    // Find the second segment's rect from the laid-out tree.
    let rect = runtime
        .tree()
        .iter()
        .find(|node| {
            node.tag == "segmented-option" && node.text.as_ref().is_some_and(|t| t.text == "Сетка")
        })
        .map(|node| node.rect)
        .expect("grid segment");
    runtime.dispatch(press_at(rect.center().x, rect.center().y));
    runtime.dispatch(release_at(rect.center().x, rect.center().y));
    assert_eq!(*log.borrow(), vec!["grid".to_owned()]);
}

#[test]
fn arrows_move_the_selection_within_one_stop() {
    // The widget is a view of app state: `value` comes from the caller, and a
    // real app rebuilds the screen after every `on_change`. This test does
    // exactly that, one rebuild per move - a static tree would honestly keep
    // reporting the same "next" forever, the same way Toggle reports
    // `!checked` from a stale value.
    let log = Rc::new(RefCell::new(Vec::new()));
    let value = Rc::new(RefCell::new("list".to_owned()));
    let mut runtime = build_with_value(Rc::clone(&value), Rc::clone(&log));

    // Focus lives in the app, not in the widget: after a rebuild the control
    // must be re-focused, exactly like a real shell would restore it.
    focus_segmented(&mut runtime);
    runtime.dispatch(key(Key::ArrowRight));
    assert_eq!(value.borrow().as_str(), "grid", "list -> grid");
    runtime = build_with_value(Rc::clone(&value), Rc::clone(&log));
    focus_segmented(&mut runtime);

    runtime.dispatch(key(Key::ArrowRight));
    assert_eq!(value.borrow().as_str(), "map", "grid -> map");
    runtime = build_with_value(Rc::clone(&value), Rc::clone(&log));
    focus_segmented(&mut runtime);

    runtime.dispatch(key(Key::ArrowRight));
    assert_eq!(
        value.borrow().as_str(),
        "list",
        "map -> wraps around to list"
    );
    runtime = build_with_value(Rc::clone(&value), Rc::clone(&log));
    focus_segmented(&mut runtime);

    runtime.dispatch(key(Key::ArrowLeft));
    assert_eq!(value.borrow().as_str(), "map", "left moves back one");
}

/// Rebuilds the screen with the value an app would pass after the last
/// `on_change`, then lays out and paints once - the per-frame half of the
/// contract.
/// Focus lives in the app, not the widget: a rebuilt screen restores it.
fn focus_segmented(runtime: &mut UiRuntime) {
    let stop = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "segmented")
        .expect("the control owns the single tab stop")
        .id;
    assert!(runtime.focus_node(stop.0), "the control takes focus");
}

fn build_with_value(value: Rc<RefCell<String>>, log: Rc<RefCell<Vec<String>>>) -> UiRuntime {
    let value_sink = Rc::clone(&value);
    let log_sink = Rc::clone(&log);
    let current = value.borrow().clone();
    let screen = Column::new().child(
        Segmented::new()
            .option("list", "Список")
            .option("grid", "Сетка")
            .option("map", "Карта")
            .value(current)
            .on_change(move |id| {
                // The handler is where the app writes state back; the test
                // mirrors that write so the next rebuild sees it.
                *value_sink.borrow_mut() = id.to_owned();
                log_sink.borrow_mut().push(id.to_owned());
            }),
    );
    let mut runtime = UiRuntime::new(VIEWPORT, Theme::dark());
    runtime
        .prepare(screen.build(&Theme::dark()))
        .expect("prepare");
    runtime.paint_cpu().expect("paint");
    runtime
}

#[test]
fn arrow_key_that_would_repeat_the_value_does_not_fire() {
    // value == last option: ArrowRight wraps to the same value only for one
    // option; with three options it always moves, so make a single-option
    // control where the wrap fires nothing.
    let log = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&log);
    let screen = Column::new().child(
        Segmented::new()
            .option("only", "Один")
            .value("only")
            .on_change(move |id| {
                sink.borrow_mut().push(id.to_owned());
            }),
    );
    let mut runtime = UiRuntime::new(VIEWPORT, Theme::dark());
    runtime
        .prepare(screen.build(&Theme::dark()))
        .expect("prepare");
    runtime.paint_cpu().expect("paint");
    let stop = runtime
        .tree()
        .iter()
        .find(|n| n.tag == "segmented")
        .expect("stop")
        .id;
    assert!(runtime.focus_node(stop.0));
    runtime.dispatch(key(Key::ArrowRight));
    assert!(log.borrow().is_empty(), "one option: the wrap is a no-op");
}

#[test]
fn value_outside_the_options_selects_from_the_edge() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&log);
    let screen = Column::new().child(
        Segmented::new()
            .option("a", "А")
            .option("b", "Б")
            .value("missing")
            .on_change(move |id| sink.borrow_mut().push(id.to_owned())),
    );
    let mut runtime = UiRuntime::new(VIEWPORT, Theme::dark());
    runtime
        .prepare(screen.build(&Theme::dark()))
        .expect("prepare");
    runtime.paint_cpu().expect("paint");
    let stop = runtime
        .tree()
        .iter()
        .find(|n| n.tag == "segmented")
        .expect("stop")
        .id;
    assert!(runtime.focus_node(stop.0));
    runtime.dispatch(key(Key::ArrowRight));
    assert_eq!(
        *log.borrow(),
        vec!["a".to_owned()],
        "no selection: right selects the first"
    );
    runtime.dispatch(key(Key::ArrowLeft));
    assert_eq!(
        *log.borrow().last().expect("second move"),
        "b".to_owned(),
        "no selection: left selects the last"
    );
}

#[test]
fn disabled_control_neither_clicks_nor_takes_focus() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&log);
    let screen = Column::new().child(
        Segmented::new()
            .option("a", "А")
            .option("b", "Б")
            .value("a")
            .disabled(true)
            .on_change(move |id| sink.borrow_mut().push(id.to_owned())),
    );
    let mut runtime = UiRuntime::new(VIEWPORT, Theme::dark());
    runtime
        .prepare(screen.build(&Theme::dark()))
        .expect("prepare");
    runtime.paint_cpu().expect("paint");

    let any_focusable = runtime.tree().iter().any(|node| node.focusable);
    assert!(!any_focusable, "disabled control must not be a tab stop");

    let rect = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "segmented-option")
        .map(|node| node.rect)
        .expect("segment");
    runtime.dispatch(press_at(rect.center().x, rect.center().y));
    runtime.dispatch(release_at(rect.center().x, rect.center().y));
    assert!(log.borrow().is_empty(), "disabled control must not fire");
}
