//! Behaviour tests for the `Tabs` container: a strip of headers plus the pane
//! of the active tab, ONE tab stop (ADR-021), arrows move the active header,
//! clicks select directly, and only the mounted pane can be clicked.

use std::cell::RefCell;
use std::rc::Rc;

use gost_core::{InputEvent, Key, Modifiers, Point, PointerButton, PointerInfo, Rect, Size, Theme};
use gost_runtime::UiRuntime;
use gost_widgets::{ListRow, Tabs, Widget};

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

/// Builds the three-tab screen for the current active id. `on_change` writes
/// the id back into `active` and logs it — exactly what an app's state write
/// does, which is why every rebuild after a move sees the new selection.
fn screen(active: Rc<RefCell<String>>, log: Rc<RefCell<Vec<String>>>) -> gost_widgets::Column {
    let pane_log_about = Rc::clone(&log);
    let pane_log_license = Rc::clone(&log);
    let pane_log_authors = Rc::clone(&log);
    let change_log = Rc::clone(&log);
    let change_active = Rc::clone(&active);
    let tabs = Tabs::new()
        .tab(
            "about",
            "О программе",
            ListRow::new("Текст о программе").on_click(move || {
                pane_log_about
                    .borrow_mut()
                    .push("pane-about-click".to_owned());
            }),
        )
        .tab(
            "license",
            "Лицензия",
            ListRow::new("Текст лицензии").on_click(move || {
                pane_log_license
                    .borrow_mut()
                    .push("pane-license-click".to_owned());
            }),
        )
        .tab(
            "authors",
            "Авторы",
            ListRow::new("Текст авторов").on_click(move || {
                pane_log_authors
                    .borrow_mut()
                    .push("pane-authors-click".to_owned());
            }),
        )
        .active(active.borrow().clone())
        .on_change(move |id| {
            // The app's state write: selection change = new active id.
            *change_active.borrow_mut() = id.to_owned();
            change_log.borrow_mut().push(id.to_owned());
        });
    gost_widgets::Column::new().child(tabs)
}

/// Builds and paints with the given active id; returns the runtime and the
/// text mounted in the pane (used to assert which pane is live).
fn build_with(
    active: Rc<RefCell<String>>,
    log: Rc<RefCell<Vec<String>>>,
) -> (UiRuntime, Option<String>) {
    let theme = Theme::dark();
    let screen = screen(Rc::clone(&active), log);
    let mut runtime = UiRuntime::new(VIEWPORT, theme);
    runtime
        .prepare(screen.build(&Theme::dark()))
        .expect("prepare");
    runtime.paint_cpu().expect("paint");
    let pane = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "list-row-title")
        .and_then(|node| node.text.as_ref().map(|t| t.text.clone()));
    (runtime, pane)
}

fn focus_strip(runtime: &mut UiRuntime) {
    let stop = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "tabs-strip")
        .expect("strip owns the single tab stop")
        .id;
    assert!(runtime.focus_node(stop.0), "the strip takes focus");
}

#[test]
fn the_active_pane_is_mounted_and_others_are_not() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let (_, pane) = build_with(Rc::new(RefCell::new("license".to_owned())), log);
    assert_eq!(
        pane.as_deref(),
        Some("Текст лицензии"),
        "the pane belongs to the active id"
    );
}

#[test]
fn clicking_a_header_selects_it_and_the_pane_follows_on_rebuild() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let active = Rc::new(RefCell::new("about".to_owned()));
    let (mut runtime, _) = build_with(Rc::clone(&active), Rc::clone(&log));

    let header = runtime
        .tree()
        .iter()
        .find(|node| {
            // The header is a column holding a label and the indicator, so the
            // text lives on the `tabs-label` child, not on the header.
            node.tag == "tabs-label" && node.text.as_ref().is_some_and(|t| t.text == "Авторы")
        })
        .map(|node| node.rect)
        .expect("authors header");
    runtime.dispatch(press_at(header.center().x, header.center().y));
    runtime.dispatch(release_at(header.center().x, header.center().y));
    assert_eq!(*log.borrow(), vec!["authors".to_owned()]);
    assert_eq!(active.borrow().as_str(), "authors", "state write happened");

    // The app rebuilds with the new active id; the pane follows.
    let (_, pane) = build_with(Rc::clone(&active), Rc::clone(&log));
    assert_eq!(pane.as_deref(), Some("Текст авторов"));
}

#[test]
fn arrows_move_the_active_header_within_one_stop() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let active = Rc::new(RefCell::new("about".to_owned()));
    let (mut runtime, _) = build_with(Rc::clone(&active), Rc::clone(&log));
    focus_strip(&mut runtime);

    runtime.dispatch(key(Key::ArrowRight));
    assert_eq!(
        active.borrow().as_str(),
        "license",
        "about -> license, and the pane follows on rebuild"
    );
    let (_, pane) = build_with(Rc::clone(&active), Rc::clone(&log));
    assert_eq!(pane.as_deref(), Some("Текст лицензии"));

    let (rebuilt, _) = build_with(Rc::clone(&active), Rc::clone(&log));
    runtime = rebuilt;
    focus_strip(&mut runtime);
    runtime.dispatch(key(Key::ArrowLeft));
    assert_eq!(active.borrow().as_str(), "about", "license -> about");
}

#[test]
fn pane_clicks_reach_only_the_mounted_pane() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let (mut runtime, _) = build_with(Rc::new(RefCell::new("about".to_owned())), Rc::clone(&log));

    let pane_rect = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "list-row")
        .map(|node| node.rect)
        .expect("mounted pane row");
    runtime.dispatch(press_at(pane_rect.center().x, pane_rect.center().y));
    runtime.dispatch(release_at(pane_rect.center().x, pane_rect.center().y));
    assert_eq!(
        *log.borrow(),
        vec!["pane-about-click".to_owned()],
        "only the mounted pane's own handler fired"
    );
}
