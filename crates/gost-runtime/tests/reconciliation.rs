//! A1 acceptance: what state survives a rebuild.
//!
//! Counters say "we did less work"; these say "and nothing the user cares
//! about was lost while doing it".
//!
//! Focusable targets here are `Button`s: `ListRow` is clickable today but is
//! never marked focusable, so Tab cannot reach it — that defect is recorded
//! separately at the bottom of this file as an A4 task.

use gost_core::{Element, NodeId, Size, Theme};
use gost_runtime::UiRuntime;
use gost_widgets::{Button, Column, List, ListRow, Text, Widget};

fn viewport() -> Size {
    Size::new(393.0, 852.0)
}

#[derive(Clone, Copy)]
struct Item {
    id: u64,
    title: &'static str,
}

const ITEMS: &[Item] = &[
    Item {
        id: 1,
        title: "Первая",
    },
    Item {
        id: 2,
        title: "Вторая",
    },
    Item {
        id: 3,
        title: "Третья",
    },
];

/// A keyed list of focusable buttons — the shape a master/detail screen has.
fn screen(order: &[usize]) -> Element {
    let theme = Theme::dark();
    let rows: Vec<Item> = order.iter().map(|&index| ITEMS[index]).collect();
    Column::new()
        .gap(8.0)
        .padding(12.0)
        .child(Text::new("Группы").size(20.0))
        .child(List::rows(
            &rows,
            |item| item.id,
            |item| Button::ghost(item.title),
        ))
        .build(&theme)
}

fn runtime_with(order: &[usize]) -> UiRuntime {
    let mut runtime = UiRuntime::new(viewport(), Theme::dark());
    runtime.prepare(screen(order)).expect("prepare");
    runtime
}

fn button_ids(runtime: &UiRuntime) -> Vec<(u64, NodeId)> {
    runtime
        .tree()
        .iter()
        .filter(|node| node.tag == "button")
        .map(|node| (node.key.unwrap_or(u64::MAX), node.id))
        .collect()
}

#[test]
fn keyed_rows_keep_their_node_ids_when_reordered() {
    let mut runtime = runtime_with(&[0, 1, 2]);
    let before = button_ids(&runtime);
    assert_eq!(before.len(), 3, "three keyed buttons expected");
    assert!(
        before.iter().all(|(key, _)| *key != u64::MAX),
        "List::rows must attach keys, otherwise this test compares two empty lists"
    );

    runtime.prepare(screen(&[2, 0, 1])).expect("reorder");
    let after = button_ids(&runtime);

    for (key, id) in &before {
        assert!(
            after.contains(&(*key, *id)),
            "key {key} lost its NodeId after reordering: {before:?} -> {after:?}"
        );
    }
    assert_eq!(runtime.stats().built_nodes, 0, "reorder builds nothing");
    assert_eq!(runtime.stats().dropped_nodes, 0);
}

#[test]
fn focus_stays_on_the_same_row_across_a_reorder() {
    let mut runtime = runtime_with(&[0, 1, 2]);
    let target = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "button" && node.key == Some(2))
        .expect("button with key 2")
        .id
        .0;
    assert!(runtime.focus_node(target), "the button must be focusable");
    let focused = runtime.focused().expect("focus set");

    runtime.prepare(screen(&[2, 0, 1])).expect("reorder");
    assert_eq!(
        runtime.focused(),
        Some(focused),
        "focus must follow the data, not the position"
    );
}

#[test]
fn losing_the_focused_node_drops_focus_instead_of_flinging_it_elsewhere() {
    let theme = Theme::dark();
    let with_button = Column::new()
        .gap(8.0)
        .child(Text::new("Экран").size(20.0))
        .child(Button::primary("Ок"))
        .build(&theme);

    let mut runtime = UiRuntime::new(viewport(), theme.clone());
    runtime.prepare(with_button).expect("prepare");
    let button = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "button")
        .expect("button")
        .id
        .0;
    assert!(runtime.focus_node(button));

    let without_button = Column::new()
        .gap(8.0)
        .child(Text::new("Экран").size(20.0))
        .build(&theme);
    runtime.prepare(without_button).expect("second prepare");
    assert_eq!(
        runtime.focused(),
        None,
        "focus went to an unrelated node after its owner was removed"
    );
}

#[test]
fn scroll_offset_survives_a_rebuild() {
    let mut runtime = runtime_with(&[0, 1, 2]);
    let list = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "list")
        .expect("list")
        .id;
    assert!(runtime.set_scroll(list, 0.0, 140.0));

    runtime
        .prepare(screen(&[0, 1, 2]))
        .expect("identical rebuild");
    assert_eq!(
        runtime.scroll(list),
        Some((0.0, 140.0)),
        "rebuilding the same screen must not reset where the user was"
    );
}

#[test]
fn scroll_state_is_not_inherited_by_a_recycled_slot() {
    // The arena reuses freed slots; state keyed only by index would let a new
    // node start scrolled to a stranger's position. Shows up only after enough
    // filtering, so it is pinned here.
    let mut runtime = runtime_with(&[0, 1, 2]);
    let list = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "list")
        .expect("list")
        .id;
    runtime.set_scroll(list, 0.0, 999.0);

    let theme = Theme::dark();
    let empty = Column::new()
        .gap(8.0)
        .child(Text::new("Пусто").size(20.0))
        .build(&theme);
    runtime.prepare(empty).expect("empty screen");

    // The old `list` slot is either dead (state must report nothing) or reused
    // by a different node (state must be fresh). Inheriting 999.0 is neither.
    match runtime.scroll(list) {
        None => {}
        Some(scroll) => assert_ne!(scroll, (0.0, 999.0), "stale scroll leaked"),
    }
}

#[test]
fn adding_a_row_builds_exactly_one_node() {
    let mut runtime = runtime_with(&[0, 1]);
    runtime.prepare(screen(&[0, 1, 2])).expect("append");
    let stats = runtime.stats();
    assert_eq!(stats.built_nodes, 1, "one row was added");
    assert_eq!(stats.dropped_nodes, 0);
}

#[test]
fn removing_a_row_drops_only_that_row() {
    let mut runtime = runtime_with(&[0, 1, 2]);
    runtime.prepare(screen(&[0, 2])).expect("remove middle");
    assert_eq!(runtime.stats().built_nodes, 0);
    let rows = runtime
        .tree()
        .iter()
        .filter(|node| node.tag == "button")
        .count();
    assert_eq!(rows, 2, "the removed row must be gone");
}

#[test]
fn a_keystroke_in_a_form_reuses_the_whole_tree() {
    // The scenario from docs/bench/locality-baseline.json, as a test.
    let field = |keystrokes: usize| {
        let theme = Theme::dark();
        Column::new()
            .gap(8.0)
            .padding(16.0)
            .child(Text::new("Профиль").size(24.0))
            .child(
                gost_widgets::TextField::new("email")
                    .value(format!("user{keystrokes:03}@example.com")),
            )
            .child(List::rows(
                ITEMS,
                |item| item.id,
                |item| ListRow::new(item.title),
            ))
            .build(&theme)
    };
    let mut runtime = UiRuntime::new(viewport(), Theme::dark());
    runtime.prepare(field(1)).expect("first");
    runtime.paint_cpu().expect("paint");
    runtime.prepare(field(2)).expect("second");
    runtime.paint_cpu().expect("paint");

    let stats = runtime.stats();
    assert_eq!(
        stats.built_nodes, 0,
        "typing must not allocate nodes, got {stats}"
    );
    assert_eq!(stats.dropped_nodes, 0, "typing must not drop nodes");
    assert!(
        stats.layout_nodes_changed <= 8,
        "only the field's own geometry should move, got {stats}"
    );
}

/// The rule, now enforced: anything a pointer user can activate, a keyboard
/// user can reach. Before A4 clickable rows were skipped entirely by Tab —
/// invisible to every counter, obvious to anyone without a mouse.
#[test]
fn rows_are_reachable_by_keyboard() {
    let theme = Theme::dark();
    // The claim is about *clickable* rows: a display row must stay out of the
    // tab order (asserted separately below), so the fixture activates them.
    let screen_with_rows = List::rows(
        ITEMS,
        |item| item.id,
        |item| ListRow::new(item.title).on_click(|| {}),
    )
    .build(&theme);
    let mut runtime = UiRuntime::new(viewport(), theme);
    runtime.prepare(screen_with_rows).expect("prepare");
    let focusable_rows = runtime
        .tree()
        .iter()
        .filter(|node| node.tag == "list-row")
        .filter(|node| node.focusable)
        .count();
    assert_eq!(
        focusable_rows, 3,
        "every clickable row must take keyboard focus"
    );
}

/// Every clickable widget must be in the tab order, and disabled ones must
/// not be. Asserted per widget type so a future widget that forgets
/// `focusable` fails with its own name, not as a count mismatch.
#[test]
fn all_clickable_widgets_are_focusable() {
    let theme = Theme::dark();
    let screen = Column::new()
        .gap(6.0)
        .child(Button::primary("кнопка"))
        .child(gost_widgets::IconButton::new("+"))
        .child(ListRow::new("строка").on_click(|| {}))
        .child(gost_widgets::Toggle::new("флаг").on_change(|_| {}))
        .child(gost_widgets::Checkbox::new("галка").on_change(|_| {}))
        .child(gost_widgets::Radio::new("выбор").on_select(|| {}))
        .child(
            gost_widgets::Segmented::new()
                .option("list", "Список")
                .option("grid", "Сетка")
                .value("list")
                .on_change(|_| {}),
        )
        .build(&theme);

    let mut runtime = UiRuntime::new(viewport(), theme);
    runtime.prepare(screen).expect("prepare");
    runtime.paint_cpu().expect("paint");

    let focusable: Vec<&str> = runtime
        .tree()
        .iter()
        .filter(|node| node.focusable)
        .map(|node| node.tag)
        .collect();
    // Named by the element that OWNS the handler, which is where the stop
    // must live: Toggle puts its click target on the inner `toggle`, so the
    // wrapper row is deliberately not a stop (an earlier draft of this list
    // expected "toggle-row" and would have accepted two stops per control).
    for expected in [
        "button",
        "icon-button",
        "list-row",
        "toggle",
        "checkbox-row",
        "radio-row",
        "segmented",
    ] {
        assert!(
            focusable.contains(&expected),
            "{expected} is clickable but not focusable; tab order: {focusable:?}"
        );
    }
    assert_eq!(
        focusable.len(),
        7,
        "seven controls must mean seven stops, not {focusable:?}"
    );
}

/// A display-only row must stay out of the tab order: making everything
/// focusable is as hostile to keyboard users as making nothing focusable.
#[test]
fn plain_rows_are_not_in_the_tab_order() {
    let theme = Theme::dark();
    let screen = Column::new()
        .gap(6.0)
        .child(ListRow::new("просто строка"))
        .child(ListRow::new("кликабельная").on_click(|| {}))
        .build(&theme);
    let mut runtime = UiRuntime::new(viewport(), theme);
    runtime.prepare(screen).expect("prepare");
    runtime.paint_cpu().expect("paint");
    let rows: Vec<bool> = runtime
        .tree()
        .iter()
        .filter(|node| node.tag == "list-row")
        .map(|node| node.focusable)
        .collect();
    assert_eq!(
        rows.iter().filter(|focusable| **focusable).count(),
        1,
        "exactly the clickable row should be tabbable, got {rows:?}"
    );
}

/// Tab traversal must visit the newly focusable widgets in tree order and
/// wrap, which is the property a keyboard user actually depends on.
#[test]
fn tab_order_walks_the_newly_focusable_widgets() {
    let theme = Theme::dark();
    let screen = Column::new()
        .gap(6.0)
        .child(Button::primary("первая"))
        .child(ListRow::new("вторая").on_click(|| {}))
        .child(gost_widgets::Toggle::new("третья").on_change(|_| {}))
        .build(&theme);
    let mut runtime = UiRuntime::new(viewport(), theme);
    runtime.prepare(screen).expect("prepare");
    runtime.paint_cpu().expect("paint");

    let mut visited = Vec::new();
    for _ in 0..4 {
        assert!(runtime.focus_next(true), "tab must always move focus");
        let tag = runtime
            .tree()
            .get(runtime.focused().expect("focused"))
            .expect("node")
            .tag;
        visited.push(tag.to_string());
    }
    assert_eq!(
        visited,
        vec!["button", "list-row", "toggle", "button"],
        "tab order must be tree order with exactly one stop per control, \
         wrapping back to the first"
    );
}

/// A disabled control must not be reachable. This is the property the old
/// implicit `on_click => focusable` rule could never express: the flag was set
/// by the handler and nothing cleared it when the widget was disabled, so a
/// greyed-out switch stayed in the tab order and swallowed Enter presses.
#[test]
fn disabled_controls_are_not_reachable() {
    let theme = Theme::dark();
    let screen = Column::new()
        .gap(6.0)
        .child(Button::primary("живая"))
        .child(
            gost_widgets::Toggle::new("выключенный")
                .disabled(true)
                .on_change(|_| {}),
        )
        .child(
            gost_widgets::Checkbox::new("тоже выключен")
                .disabled(true)
                .on_change(|_| {}),
        )
        .build(&theme);

    let mut runtime = UiRuntime::new(viewport(), theme);
    runtime.prepare(screen).expect("prepare");
    runtime.paint_cpu().expect("paint");

    let focusable: Vec<&str> = runtime
        .tree()
        .iter()
        .filter(|node| node.focusable)
        .map(|node| node.tag)
        .collect();
    assert_eq!(
        focusable,
        vec!["button"],
        "only the enabled control may be tabbable"
    );

    // Tab must land on the live button and stay there, never on the disabled
    // pair, however many presses the user makes.
    for _ in 0..4 {
        assert!(runtime.focus_next(true));
        let tag = runtime
            .tree()
            .get(runtime.focused().expect("focused"))
            .expect("node")
            .tag;
        assert_eq!(tag, "button", "a disabled control took focus");
    }
}

/// Exactly one tab stop per control: the wrapper row and the inner switch must
/// not both be reachable, which is what the first cut of A4 produced.
#[test]
fn each_control_contributes_exactly_one_tab_stop() {
    let theme = Theme::dark();
    let screen = Column::new()
        .gap(6.0)
        .child(gost_widgets::Toggle::new("флаг").on_change(|_| {}))
        .child(gost_widgets::Checkbox::new("галка").on_change(|_| {}))
        .build(&theme);
    let mut runtime = UiRuntime::new(viewport(), theme);
    runtime.prepare(screen).expect("prepare");
    runtime.paint_cpu().expect("paint");

    let stops = runtime.tree().iter().filter(|node| node.focusable).count();
    assert_eq!(
        stops,
        2,
        "two controls must mean two tab stops, got {stops}: {:?}",
        runtime
            .tree()
            .iter()
            .filter(|node| node.focusable)
            .map(|node| node.tag)
            .collect::<Vec<_>>()
    );
}
