//! A3 acceptance: a state change must cost one subtree, not one screen.
//!
//! The claim under test is specific and falsifiable: `apply_regions` re-runs
//! exactly the regions whose state changed, and everything else keeps its
//! identity, focus and scroll. If these numbers drift, `FrameStats` says so —
//! that is the whole reason the counters were built in A0.

use std::rc::Rc;

use gost_core::{Element, Size, Theme};
use gost_runtime::{State, UiRuntime};
use gost_widgets::{Button, Column, ListRow, Text, Widget};

fn viewport() -> Size {
    Size::new(393.0, 852.0)
}

fn plain_screen(rows: usize) -> Element {
    let theme = Theme::dark();
    let mut column = Column::new().gap(8.0).padding(16.0);
    for index in 0..rows {
        column = column.child(ListRow::new(format!("Строка {index:02}")));
    }
    column.build(&theme)
}

#[test]
fn a_state_change_re_describes_only_its_region() {
    let counter = State::new(0usize);
    let screen = |counter: &State<usize>, rows: usize| {
        let theme = Theme::dark();
        let mut column = Column::new().gap(8.0).padding(16.0).child(counter.region({
            let counter = counter.clone();
            move || {
                let theme = Theme::dark();
                Column::new()
                    .child(Text::new(format!("нажатий: {}", counter.get())))
                    .build(&theme)
            }
        }));
        for index in 0..rows {
            column = column.child(ListRow::new(format!("Строка {index:02}")));
        }
        column.build(&theme)
    };

    let mut runtime = UiRuntime::new(viewport(), Theme::dark());
    runtime.prepare(screen(&counter, 40)).expect("first frame");
    runtime.paint_cpu().expect("paint");

    counter.set(1);
    let applied = runtime.apply_regions();
    runtime.restage().expect("restage");
    runtime.paint_cpu().expect("paint");
    let stats = runtime.stats();

    assert_eq!(applied, 1, "exactly one region was declared");
    assert!(
        stats.built_nodes <= 3,
        "a region update must not rebuild the 40-row list, got {stats}"
    );
    assert!(
        stats.measured_leaves <= 8,
        "the whole screen was measured again: {stats}"
    );
    let text = runtime
        .tree()
        .iter()
        .find(|node| {
            node.text
                .as_ref()
                .is_some_and(|content| content.text.contains("нажатий"))
        })
        .expect("the region's label exists");
    assert!(
        text.text
            .as_ref()
            .is_some_and(|content| content.text == "нажатий: 1"),
        "the region re-ran but the value did not reach the tree: {:?}",
        text.text.as_ref().map(|content| content.text.clone())
    );
}

#[test]
fn one_state_drives_every_region_that_declared_it() {
    let shared = State::new(0i32);
    // Takes the state by value: `region` needs an owned clone inside its
    // closure, and borrowing here would fight the borrow checker for no reason.
    fn region_of(shared: State<i32>) -> Element {
        let probe = shared.clone();
        shared.region(move || {
            let theme = Theme::dark();
            Column::new()
                .child(Text::new(format!("{}", probe.get())))
                .build(&theme)
        })
    }
    let theme = Theme::dark();
    let screen = Column::new()
        .gap(6.0)
        .child(region_of(shared.clone()))
        .child(region_of(shared.clone()))
        .child(ListRow::new("независимая"))
        .build(&theme);

    let mut runtime = UiRuntime::new(viewport(), theme);
    runtime.prepare(screen).expect("first");
    runtime.paint_cpu().expect("paint");

    shared.set(7);
    assert_eq!(
        runtime.apply_regions(),
        2,
        "two regions declared this state"
    );
    runtime.restage().expect("restage");
    runtime.paint_cpu().expect("paint");
    let stats = runtime.stats();
    assert!(
        stats.built_nodes <= 5,
        "two tiny regions must not rebuild the row: {stats}"
    );
}

#[test]
fn an_unrelated_state_change_applies_nothing() {
    let first = State::new(0i32);
    let second = State::new("b".to_string());
    let theme = Theme::dark();
    let screen = Column::new()
        .gap(6.0)
        .child(first.region({
            let first = first.clone();
            move || {
                let theme = Theme::dark();
                Column::new()
                    .child(Text::new(format!("{}", first.get())))
                    .build(&theme)
            }
        }))
        .child(ListRow::new("строка"))
        .build(&theme);

    let mut runtime = UiRuntime::new(viewport(), theme);
    runtime.prepare(screen).expect("first");
    runtime.paint_cpu().expect("paint");

    second.set("c".to_string());
    assert_eq!(
        runtime.apply_regions(),
        0,
        "a state nobody subscribes to must not re-run anything"
    );
    assert!(!runtime.has_pending_regions());
}

#[test]
fn writing_an_equal_value_is_not_an_update() {
    let value = State::new(3i32);
    let theme = Theme::dark();
    let screen = Column::new()
        .child(value.region({
            let value = value.clone();
            move || {
                let theme = Theme::dark();
                Column::new()
                    .child(Text::new(format!("{}", value.get())))
                    .build(&theme)
            }
        }))
        .build(&theme);

    let mut runtime = UiRuntime::new(viewport(), theme);
    runtime.prepare(screen).expect("first");
    runtime.paint_cpu().expect("paint");

    assert!(!value.set(3), "an equal write must report no change");
    assert_eq!(runtime.apply_regions(), 0, "and must re-run nothing");

    assert!(value.set(4), "a real change reports true");
    assert_eq!(runtime.apply_regions(), 1);
}

#[test]
fn region_update_keeps_focus_and_node_identity() {
    let value = State::new(0i32);
    let theme = Theme::dark();
    let screen = Column::new()
        .gap(6.0)
        .child(value.region({
            let value = value.clone();
            move || {
                let theme = Theme::dark();
                Column::new()
                    .gap(4.0)
                    .child(Text::new(format!("счётчик {}", value.get())))
                    .child(Button::primary("Кнопка"))
                    .build(&theme)
            }
        }))
        .child(ListRow::new("под списком"))
        .build(&theme);

    let mut runtime = UiRuntime::new(viewport(), theme);
    runtime.prepare(screen).expect("first");
    runtime.paint_cpu().expect("paint");

    let button = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "button" && node.focusable)
        .expect("button inside the region")
        .id;
    assert!(runtime.focus_node(button.0), "the button takes focus");

    value.set(1);
    runtime.apply_regions();
    runtime.restage().expect("restage");
    runtime.paint_cpu().expect("paint");

    assert_eq!(
        runtime.focused(),
        Some(button),
        "re-running a region must not move focus to a different node"
    );
    let still_button = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "button")
        .expect("button still exists");
    assert_eq!(
        still_button.id, button,
        "and must keep the same NodeId, otherwise the focus above is a lie"
    );
}

#[test]
fn a_state_dropped_by_the_app_stops_driving_regions() {
    #[derive(Clone)]
    struct Held {
        sentinel: Rc<()>,
    }
    let sentinel = Rc::new(());
    let value = State::new(Held {
        sentinel: Rc::clone(&sentinel),
    });
    let theme = Theme::dark();
    let screen = Column::new()
        .child(value.region({
            let value = value.clone();
            move || {
                let theme = Theme::dark();
                value.with(|_| ()); // lifetime probe, not text
                Column::new().child(Text::new("регион")).build(&theme)
            }
        }))
        .build(&theme);

    let mut runtime = UiRuntime::new(viewport(), theme);
    runtime.prepare(screen).expect("first");
    runtime.paint_cpu().expect("paint");

    // Measured semantics: dropping the app's handle leaves two strong refs
    // behind (the probe stored on the node plus the capture inside the
    // closure). So the tree owns the data it renders — legitimate — while
    // "dropping a State frees it" is false as long as a region is live. An
    // earlier version of this test asserted the opposite and passed for the
    // wrong reason: apply_regions() == 0 was true only because nobody could
    // write the value any more, not because anything was released.
    // Read the count from inside the state, not only from the test's own Rc:
    // that is the position a running app is in, and it makes the probe field
    // genuinely load-bearing instead of decorated.
    let from_inside = value.with(|held| Rc::strong_count(&held.sentinel));
    let count = Rc::strong_count(&sentinel);
    assert_eq!(
        from_inside, count,
        "the state's own view of its payload must agree with the test's"
    );
    assert_eq!(
        count, 2,
        "expected node probe + closure capture, got {count}"
    );

    drop(value);
    assert_eq!(
        runtime.apply_regions(),
        0,
        "a detached handle must drive nothing"
    );
    assert!(!runtime.has_pending_regions());

    // The guarantee that does hold: when the region leaves the tree, its
    // state is released rather than kept by a stale registry.
    runtime.prepare(plain_screen(3)).expect("replacement");
    runtime.paint_cpu().expect("paint");
    assert_eq!(
        Rc::strong_count(&sentinel),
        1,
        "the replaced tree must let go of the state it used to render"
    );
}

#[test]
#[should_panic(expected = "written while its own region was re-described")]
fn writing_a_state_from_its_own_region_is_a_visible_error() {
    let value = State::new(0i32);
    let theme = Theme::dark();
    // A closure that mutates the very state driving it would recurse forever
    // without the guard. Silent stack overflow is not an acceptable failure.
    let screen = Column::new()
        .child(value.region({
            let value = value.clone();
            move || {
                let theme = Theme::dark();
                value.set(value.get() + 1);
                Column::new().child(Text::new("нет")).build(&theme)
            }
        }))
        .build(&theme);

    let mut runtime = UiRuntime::new(viewport(), theme);
    runtime.prepare(screen).expect("first");
    value.set(1);
    runtime.apply_regions();
}

#[test]
fn restage_is_cheap_when_nothing_changed() {
    let mut runtime = UiRuntime::new(viewport(), Theme::dark());
    runtime.prepare(plain_screen(60)).expect("first");
    runtime.paint_cpu().expect("paint");
    let before = runtime.stats();

    runtime.restage().expect("restage");
    runtime.paint_cpu().expect("paint");
    let after = runtime.stats();
    assert_eq!(
        after.measured_leaves, 0,
        "an unchanged tree was measured again: before={before} after={after}"
    );
    assert_eq!(after.primitives_painted, 0, "nothing to repaint");
}

/// A region must be able to fire more than once.
///
/// The first cut of `apply_regions` cleared the node's binding as a side
/// effect of syncing the closure's result: the closure returns an ordinary
/// element with no `region` field, and sync writes the description's fields
/// onto the node — so after one application the node stopped being a region
/// forever. Every test in this file applied its region exactly once, so all of
/// them stayed green while the mechanism was broken for everything after the
/// first change. The pixel-parity suite (`damage_parity.rs`) found it by
/// comparing a six-step region screen against a re-described reference.
#[test]
fn a_region_fires_on_every_change_not_only_the_first() {
    let value = State::new(0i32);
    let screen = |value: &State<i32>| {
        let probe = value.clone();
        let theme = Theme::dark();
        Column::new()
            .gap(6.0)
            .child(value.region(move || {
                let theme = Theme::dark();
                Column::new()
                    .child(Text::new(format!("шаг {}", probe.get())))
                    .build(&theme)
            }))
            .child(ListRow::new("под регионом"))
            .build(&theme)
    };

    let mut runtime = UiRuntime::new(viewport(), Theme::dark());
    runtime.prepare(screen(&value)).expect("first");
    runtime.paint_cpu().expect("paint");

    for step in 1..=5 {
        value.set(step);
        assert_eq!(
            runtime.apply_regions(),
            1,
            "region must still be registered at step {step}"
        );
        runtime.restage().expect("restage");
        runtime.paint_cpu().expect("paint");
        let shown = runtime
            .tree()
            .iter()
            .find(|node| {
                node.text
                    .as_ref()
                    .is_some_and(|content| content.text.starts_with("шаг"))
            })
            .expect("the region's label");
        assert_eq!(
            shown.text.as_ref().map(|content| content.text.clone()),
            Some(format!("шаг {step}")),
            "step {step} did not reach the tree"
        );
    }
}
