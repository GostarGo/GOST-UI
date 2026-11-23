//! The invariant the damage fast path rests on: a partial frame must end up
//! pixel-identical to a full repaint of the same state.
//!
//! `Scene::damage_from_changed` skips comparing nodes that are not in the
//! candidate set. When that skip is wrong the result is not a slow frame but
//! a *missing* one — ghost pixels, exactly the defect class A2a found by
//! pixel comparison and which no counter reports. So every source of
//! candidates gets its own case here, and each compares against a reference
//! runtime that repaints everything from scratch.
//!
//! Tolerance is two levels, the same as `scroll.rs`: antialiasing decisions
//! legitimately differ by one level between a full redraw and a region
//! redraw; three or more means content is missing.

use gost_core::{InputEvent, Key, Modifiers, PointerButton, PointerInfo, Rect, Size, Theme};
use gost_runtime::{State, UiRuntime};
use gost_widgets::{Button, Column, ListRow, ScrollView, Text, TextField, Widget};

const VIEWPORT: Size = Size::new(393.0, 852.0);

fn max_delta(a: &[u8], b: &[u8]) -> usize {
    a.chunks(4)
        .zip(b.chunks(4))
        .map(|(x, y)| {
            x.iter()
                .zip(y)
                .map(|(p, q)| p.abs_diff(*q) as usize)
                .max()
                .unwrap_or(0)
        })
        .max()
        .unwrap_or(0)
}

/// Builds the same screen twice: the subject takes the incremental path, the
/// reference is told to repaint everything.
#[must_use]
fn pair(build: impl Fn() -> gost_core::Element) -> (UiRuntime, UiRuntime) {
    let mut subject = UiRuntime::new(VIEWPORT, Theme::dark());
    subject.prepare(build()).expect("subject base");
    subject.paint_cpu().expect("subject base paint");
    let mut reference = UiRuntime::new(VIEWPORT, Theme::dark());
    reference.prepare(build()).expect("reference base");
    reference.paint_cpu().expect("reference base paint");
    (subject, reference)
}

/// The invariant, with a diagnostic that earns its keep: when pixels differ,
/// the message says which tree nodes disagree, so a fast-path bug and a
/// fixture bug cannot be confused with each other.
fn compare(
    name: &str,
    subject: &mut UiRuntime,
    reference: &mut UiRuntime,
) -> gost_core::FrameStats {
    let stats = subject.stats();
    let got = subject.rgba().to_vec();
    reference.repaint().expect("reference full repaint");
    let expected = reference.rgba().to_vec();
    let delta = max_delta(&expected, &got);
    if delta > 2 {
        let mut lines = Vec::new();
        for side in ["subject", "reference"] {
            let runtime = if side == "subject" {
                &*subject
            } else {
                &*reference
            };
            for node in runtime.tree().iter().filter(|node| node.text.is_some()) {
                let text = node.text.as_ref().unwrap().text.clone();
                lines.push(format!(
                    "  {side:>9} {:<14} {text:<22} {:.0},{:.0} {:.0}x{:.0}",
                    node.tag, node.rect.x, node.rect.y, node.rect.width, node.rect.height
                ));
            }
        }
        panic!(
            "{name}: partial frame differs from a full repaint by {delta} levels; \
             the damage fast path left pixels behind ({stats})\n{}",
            lines.join("\n")
        );
    }
    stats
}

fn pointer_down_at(position: gost_core::Point) -> InputEvent {
    InputEvent::PointerDown(PointerInfo {
        position,
        local: gost_core::Point::ZERO,
        rect: Rect::ZERO,
        button: PointerButton::Primary,
        modifiers: Modifiers::none(),
    })
}

fn pointer_up_at(position: gost_core::Point) -> InputEvent {
    InputEvent::PointerUp(PointerInfo {
        position,
        local: gost_core::Point::ZERO,
        rect: Rect::ZERO,
        button: PointerButton::Primary,
        modifiers: Modifiers::none(),
    })
}

fn rows_screen(count: usize) -> Column {
    let mut list = Column::new().gap(6.0).padding(12.0);
    for index in 0..count {
        list = list.child(ListRow::new(format!("Строка {index:03}")).meta(format!("{index}")));
    }
    list
}

#[test]
fn typing_matches_a_full_repaint() {
    let screen = || {
        let theme = Theme::dark();
        Column::new()
            .gap(8.0)
            .padding(16.0)
            .child(TextField::new("почта").value("a@b".to_string()))
            .child(rows_screen(40))
            .build(&theme)
    };
    let (mut subject, mut reference) = pair(screen);

    let field = subject
        .tree()
        .iter()
        .find(|node| node.tag == "text-field")
        .expect("field")
        .id;
    assert!(subject.focus_node(field.0));
    let ref_field = reference
        .tree()
        .iter()
        .find(|node| node.tag == "text-field")
        .expect("field")
        .id;
    reference.focus_node(ref_field.0);

    for _ in 0..12 {
        subject.dispatch(InputEvent::TextInput { text: "x".into() });
        subject.restage().expect("restage");
        subject.paint_cpu().expect("paint");
    }
    reference.dispatch(InputEvent::TextInput {
        text: "xxxxxxxxxxxx".into(),
    });
    reference.restage().expect("reference restage");

    let stats = compare("typing", &mut subject, &mut reference);
    assert!(
        !stats.full_damage,
        "typing must damage locally, not the whole surface: {stats}"
    );
    assert_eq!(stats.built_nodes, 0, "typing described nodes: {stats}");
}

#[test]
fn caret_motion_matches_a_full_repaint() {
    let screen = || {
        let theme = Theme::dark();
        Column::new()
            .gap(8.0)
            .padding(16.0)
            .child(TextField::new("поле").value("алфавит аббревиатура".to_string()))
            .child(rows_screen(30))
            .build(&theme)
    };
    let (mut subject, mut reference) = pair(screen);
    for runtime in [&mut subject, &mut reference] {
        let field = runtime
            .tree()
            .iter()
            .find(|node| node.tag == "text-field")
            .expect("field")
            .id;
        runtime.focus_node(field.0);
    }

    for _ in 0..8 {
        subject.dispatch(InputEvent::KeyDown {
            key: Key::ArrowLeft,
            modifiers: Modifiers::none(),
        });
        subject.restage().expect("restage");
        subject.paint_cpu().expect("paint");
        reference.dispatch(InputEvent::KeyDown {
            key: Key::ArrowLeft,
            modifiers: Modifiers::none(),
        });
    }

    let stats = compare("caret motion", &mut subject, &mut reference);
    assert!(!stats.full_damage, "caret motion damaged all: {stats}");
    assert_eq!(
        stats.layout_nodes_written, 0,
        "a caret move must not run the layout pass: {stats}"
    );
}

#[test]
fn focus_change_matches_a_full_repaint() {
    // The focus ring is a primitive the runtime adds, so it is not in any
    // node's description: it can only be damaged if focus changes are part of
    // the candidate set. This is the case that rule exists for.
    let screen = || {
        let theme = Theme::dark();
        Column::new()
            .gap(8.0)
            .padding(16.0)
            .child(Button::primary("первая"))
            .child(ListRow::new("посередине").on_click(|| {}))
            .child(Button::ghost("третья"))
            .build(&theme)
    };
    let (mut subject, mut reference) = pair(screen);

    for press in 0..4 {
        for runtime in [&mut subject, &mut reference] {
            assert!(runtime.focus_next(true));
        }
        subject.restage().expect("restage");
        subject.paint_cpu().expect("paint");
        assert!(press < 4);
    }
    compare("focus change", &mut subject, &mut reference);
}

#[test]
fn hover_change_matches_a_full_repaint() {
    let screen = || {
        let theme = Theme::dark();
        Column::new()
            .gap(8.0)
            .padding(16.0)
            .child(ListRow::new("верхняя").on_click(|| {}))
            .child(ListRow::new("нижняя").on_click(|| {}))
            .build(&theme)
    };
    let (mut subject, mut reference) = pair(screen);

    let rows: Vec<(gost_core::NodeId, gost_core::Rect)> = subject
        .tree()
        .iter()
        .filter(|node| node.tag == "list-row")
        .map(|node| {
            let rect = subject.painted_rect(node.id).expect("rect");
            (node.id, rect)
        })
        .collect();
    assert_eq!(rows.len(), 2, "fixture must produce two rows");

    for (index, (_, rect)) in rows.iter().enumerate() {
        let point = rect.center();
        for runtime in [&mut subject, &mut reference] {
            runtime.dispatch(InputEvent::PointerMove {
                position: point,
                modifiers: Modifiers::none(),
            });
        }
        subject.restage().expect("restage");
        subject.paint_cpu().expect("paint");
        let stats = subject.stats();
        if index == 1 {
            assert!(
                !stats.full_damage,
                "hovering the second row damaged everything: {stats}"
            );
        }
    }
    compare("hover change", &mut subject, &mut reference);
}

#[test]
fn press_release_matches_a_full_repaint() {
    let screen = || {
        let theme = Theme::dark();
        Column::new()
            .gap(8.0)
            .padding(16.0)
            .child(Button::primary("нажми"))
            .child(rows_screen(20))
            .build(&theme)
    };
    let (mut subject, mut reference) = pair(screen);
    let button = subject
        .tree()
        .iter()
        .find(|node| node.tag == "button")
        .expect("button")
        .id;
    let rect = subject.painted_rect(button).expect("rect");

    for runtime in [&mut subject, &mut reference] {
        runtime.dispatch(pointer_down_at(rect.center()));
        runtime.restage().expect("restage");
    }
    subject.paint_cpu().expect("paint");
    compare("press", &mut subject, &mut reference);

    for runtime in [&mut subject, &mut reference] {
        runtime.dispatch(pointer_up_at(rect.center()));
        runtime.restage().expect("restage");
    }
    subject.paint_cpu().expect("paint");
    compare("release", &mut subject, &mut reference);
}

#[test]
fn region_update_matches_a_full_repaint() {
    let counter = State::new(0usize);
    let screen = |counter: &State<usize>| {
        let theme = Theme::dark();
        // Two names: `region` borrows the state to read its id while the
        // closure has to own one.
        let probe = counter.clone();
        let mut column = Column::new().gap(8.0).padding(16.0).child({
            counter.region(move || {
                let theme = Theme::dark();
                Column::new()
                    .gap(8.0)
                    .child(Text::new(format!("счётчик {}", probe.get())).size(20.0))
                    .child(TextField::new("почта").value(format!("user{}@ex.com", probe.get())))
                    .build(&theme)
            })
        });
        for index in 0..30 {
            column = column.child(ListRow::new(format!("Строка {index:03}")));
        }
        column.build(&theme)
    };

    let mut subject = UiRuntime::new(VIEWPORT, Theme::dark());
    subject.prepare(screen(&counter)).expect("subject base");
    subject.paint_cpu().expect("base paint");
    let mut reference = UiRuntime::new(VIEWPORT, Theme::dark());
    reference.prepare(screen(&counter)).expect("reference base");
    reference.paint_cpu().expect("base paint");

    for step in 1..=6 {
        counter.set(step);
        subject.apply_regions();
        subject.restage().expect("restage");
        subject.paint_cpu().expect("paint");
    }
    // The reference re-describes the same final state.
    counter.set(6);
    reference
        .prepare(screen(&counter))
        .expect("reference describe");
    compare("region update", &mut subject, &mut reference);
}

#[test]
fn scrolling_still_matches_a_full_repaint() {
    // Covered in detail by `scroll.rs`; asserted here too because the scroll
    // path is the one case the candidate set cannot express and must fall back
    // to the full diff.
    let screen = |offset: f32| {
        let theme = Theme::dark();
        let _ = ();
        // `width_full` matters: without it the auto-sized column collapses the
        // scroll view to width 0, its clip becomes empty, and the frame stops
        // being a scroll test at all. This exact trap is documented in
        // ADR-019 for a zero-height viewport.
        Column::new()
            .width_full()
            .height(VIEWPORT.height)
            .padding(16.0)
            .child(
                ScrollView::new()
                    .offset(offset)
                    .height(VIEWPORT.height - 80.0)
                    .child(rows_screen(24)),
            )
            .build(&theme)
    };
    let mut subject = UiRuntime::new(VIEWPORT, Theme::dark());
    subject.prepare(screen(0.0)).expect("base");
    subject.paint_cpu().expect("base paint");
    let mut reference = UiRuntime::new(VIEWPORT, Theme::dark());
    reference.prepare(screen(200.0)).expect("reference base");

    subject.prepare(screen(200.0)).expect("scrolled");
    subject.paint_cpu().expect("partial paint");
    let stats = subject.stats();
    let got = subject.rgba().to_vec();
    reference.repaint().expect("full repaint");
    let delta = max_delta(reference.rgba(), &got);
    assert!(delta <= 2, "scroll frame differs by {delta}: {stats}");
    assert!(
        !stats.full_damage,
        "a scroll must damage the viewport, not the whole surface: {stats}"
    );
}

#[test]
fn disabled_toggle_matches_a_full_repaint() {
    let screen = |disabled: bool| {
        let theme = Theme::dark();
        Column::new()
            .gap(8.0)
            .padding(16.0)
            .child(Button::primary("кнопка").disabled(disabled))
            .child(
                TextField::new("поле")
                    .value("abc".to_string())
                    .disabled(disabled),
            )
            .child(rows_screen(15))
            .build(&theme)
    };
    let (mut subject, mut reference) = pair(|| screen(false));
    subject.prepare(screen(true)).expect("disable");
    subject.paint_cpu().expect("paint");
    reference.prepare(screen(true)).expect("reference disable");
    compare("disabled toggle", &mut subject, &mut reference);
}
