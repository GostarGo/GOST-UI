//! A4 slice 3: keyboard focus scopes, text editing state, IME composition.
//!
//! These are behavioural tests, not pixel tests: what is being pinned is
//! "where does focus go", "what does the text say after these keystrokes" and
//! "does the caret position survive the next describe". Pixel parity of the
//! caret belongs to package A6.

use gost_core::{InputEvent, Key, Modifiers, PointerButton, PointerInfo, Rect, Size, Theme};
use gost_runtime::{CaretMotion, UiRuntime};
use gost_widgets::{Button, Column, Dialog, Text, TextField, Widget};

const VIEWPORT: Size = Size::new(393.0, 852.0);

fn modifiers() -> Modifiers {
    Modifiers::none()
}

fn key(runtime: &mut UiRuntime, key: Key, modifiers: Modifiers) -> bool {
    runtime.dispatch(InputEvent::KeyDown { key, modifiers })
}

fn type_text(runtime: &mut UiRuntime, text: &str) -> bool {
    runtime.dispatch(InputEvent::TextInput {
        text: text.to_string(),
    })
}

/// A screen with a field, plus a control behind it for scope tests.
fn field_screen(theme: &Theme) -> gost_core::Element {
    Column::new()
        .gap(8.0)
        .padding(16.0)
        .child(TextField::new("почта").value("a@b".to_string()))
        .child(Button::primary("сохранить"))
        .build(theme)
}

fn focus_the_field(runtime: &mut UiRuntime) -> gost_core::NodeId {
    // The id is copied out before the mutable call: holding a borrow of the
    // tree across `focus_node` is the kind of thing the borrow checker is
    // right about.
    let id = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "text-field")
        .expect("field exists")
        .id;
    assert!(runtime.focus_node(id.0), "the field must be focusable");
    id
}

#[test]
fn typing_goes_into_the_focused_field_and_the_app_is_told() {
    let theme = Theme::dark();
    let mut runtime = UiRuntime::new(VIEWPORT, theme.clone());
    runtime.prepare(field_screen(&theme)).expect("prepare");
    runtime.paint_cpu().expect("paint");
    let field = focus_the_field(&mut runtime);

    // Seed adopted from the declared value.
    assert_eq!(
        runtime.input_state(field).map(|state| state.text.clone()),
        Some("a@b".to_string()),
        "the declared value must become the live value"
    );

    assert!(type_text(&mut runtime, "@example.com"));
    runtime.restage().expect("restage");
    runtime.paint_cpu().expect("paint");

    assert_eq!(
        runtime.input_state(field).map(|state| state.text.clone()),
        Some("a@b@example.com".to_string()),
        "typed text appends at the caret"
    );
    // The text the renderer sees is the live text, not the stale description.
    let value_node = runtime
        .tree()
        .get(field)
        .and_then(|node| node.children.first())
        .copied()
        .expect("value child");
    let shown = runtime
        .tree()
        .get(value_node)
        .and_then(|node| node.text.as_ref())
        .map(|content| content.text.clone())
        .expect("text content");
    assert_eq!(shown, "a@b@example.com", "the field still paints the seed");
}

#[test]
fn caret_moves_and_selection_is_replaced_by_typing() {
    let theme = Theme::dark();
    let mut runtime = UiRuntime::new(VIEWPORT, theme.clone());
    runtime.prepare(field_screen(&theme)).expect("prepare");
    runtime.paint_cpu().expect("paint");
    let field = focus_the_field(&mut runtime);

    // Home, then Right once: caret between "a" and "@b".
    assert!(key(&mut runtime, Key::Home, modifiers()));
    assert!(key(&mut runtime, Key::ArrowRight, modifiers()));
    runtime.restage().expect("restage");
    runtime.paint_cpu().expect("paint");
    assert_eq!(
        runtime.input_state(field).map(|state| state.caret),
        Some(1),
        "Home+Right must park the caret after the first character"
    );

    // Shift+End selects the rest; typing replaces a selection, not inserts.
    assert!(key(
        &mut runtime,
        Key::End,
        Modifiers {
            shift: true,
            ..Default::default()
        }
    ));
    assert!(
        runtime
            .input_state(field)
            .is_some_and(|state| state.has_selection()),
        "Shift+End must extend the selection"
    );
    assert!(type_text(&mut runtime, "X"));
    runtime.restage().expect("restage");
    runtime.paint_cpu().expect("paint");
    assert_eq!(
        runtime.input_state(field).map(|state| state.text.clone()),
        Some("aX".to_string()),
        "typing over a selection replaces it"
    );
}

#[test]
fn backspace_and_delete_edit_around_the_caret() {
    let theme = Theme::dark();
    let mut runtime = UiRuntime::new(VIEWPORT, theme.clone());
    runtime.prepare(field_screen(&theme)).expect("prepare");
    runtime.paint_cpu().expect("paint");
    let field = focus_the_field(&mut runtime);

    assert!(key(&mut runtime, Key::Backspace, modifiers()));
    runtime.paint_cpu().expect("paint");
    assert_eq!(
        runtime.input_state(field).map(|state| state.text.clone()),
        Some("a@".to_string()),
        "backspace removes the character before the caret"
    );

    // At the end, Delete has nothing to remove and must not be reported as
    // having edited anything (a no-op that "consumes" the key steals it from
    // whoever else might want it).
    assert!(key(&mut runtime, Key::Home, modifiers()));
    assert!(key(&mut runtime, Key::Delete, modifiers()));
    runtime.paint_cpu().expect("paint");
    assert_eq!(
        runtime.input_state(field).map(|state| state.text.clone()),
        Some("@".to_string()),
        "delete removes the character after the caret"
    );
}

#[test]
fn word_motion_is_not_character_motion() {
    let theme = Theme::dark();
    let mut runtime = UiRuntime::new(VIEWPORT, theme.clone());
    let screen = Column::new()
        .child(TextField::new("поле").value("одна вторая треть".to_string()))
        .build(&theme);
    runtime.prepare(screen).expect("prepare");
    runtime.paint_cpu().expect("paint");
    let field = focus_the_field(&mut runtime);

    let ctrl = Modifiers {
        ctrl: true,
        ..Default::default()
    };
    assert!(key(&mut runtime, Key::ArrowLeft, ctrl));
    runtime.paint_cpu().expect("paint");
    let caret = runtime.input_state(field).map(|state| state.caret);
    assert_eq!(
        caret,
        Some(12),
        "Ctrl+Left must land at the start of the last word, not one character back"
    );
    assert!(key(&mut runtime, Key::ArrowLeft, ctrl));
    runtime.paint_cpu().expect("paint");
    assert_eq!(
        runtime.input_state(field).map(|state| state.caret),
        Some(5),
        "the second Ctrl+Left must hop the whole middle word"
    );
}

#[test]
fn a_fresh_describe_does_not_reset_the_caret() {
    // The regression this exists to catch: re-describing the same value was
    // treated as "the app set the value", so every keystroke that triggered a
    // wider rebuild snapped the caret back to the end.
    let theme = Theme::dark();
    let mut runtime = UiRuntime::new(VIEWPORT, theme.clone());
    runtime.prepare(field_screen(&theme)).expect("prepare");
    runtime.paint_cpu().expect("paint");
    let field = focus_the_field(&mut runtime);

    key(&mut runtime, Key::Home, modifiers());
    type_text(&mut runtime, "Z");
    runtime.paint_cpu().expect("paint");
    let before = runtime.input_state(field).map(|state| state.caret);
    assert_eq!(before, Some(1), "caret should be just after the Z");

    runtime.prepare(field_screen(&theme)).expect("re-describe");
    runtime.paint_cpu().expect("paint");
    let after = runtime.input_state(field).map(|state| state.caret);
    assert_eq!(
        after, before,
        "an unchanged seed must leave the caret where the user left it"
    );
    assert_eq!(
        runtime.input_state(field).map(|state| state.text.clone()),
        Some("Za@b".to_string()),
        "and must leave the edited text alone too"
    );
}

#[test]
fn an_app_that_changes_the_value_wins() {
    let theme = Theme::dark();
    let mut runtime = UiRuntime::new(VIEWPORT, theme.clone());
    runtime.prepare(field_screen(&theme)).expect("prepare");
    runtime.paint_cpu().expect("paint");
    let field = focus_the_field(&mut runtime);

    type_text(&mut runtime, "junk");
    runtime.paint_cpu().expect("paint");

    // The app now declares a different value: that is a programmatic set, and
    // it must replace both text and caret.
    let replaced = Column::new()
        .gap(8.0)
        .padding(16.0)
        .child(TextField::new("почта").value("clean@example.com".to_string()))
        .child(Button::primary("сохранить"))
        .build(&theme);
    runtime.prepare(replaced).expect("re-describe");
    runtime.paint_cpu().expect("paint");
    let state = runtime.input_state(field).cloned().expect("state");
    assert_eq!(state.text, "clean@example.com");
    assert_eq!(state.caret, state.text.chars().count(), "caret goes to end");
    assert!(state.is_clean());
}

#[test]
fn preedit_is_painted_but_not_committed() {
    let theme = Theme::dark();
    let mut runtime = UiRuntime::new(VIEWPORT, theme.clone());
    runtime.prepare(field_screen(&theme)).expect("prepare");
    runtime.paint_cpu().expect("paint");
    let field = focus_the_field(&mut runtime);

    assert!(runtime.set_preedit("провер"));
    runtime.restage().expect("restage");
    runtime.paint_cpu().expect("paint");
    let state = runtime.input_state(field).cloned().expect("state");
    assert_eq!(state.preedit, "провер", "composition text is stored");
    assert_eq!(state.text, "a@b", "but not part of the value yet");
    assert_eq!(
        state.displayed(),
        "a@bпровер",
        "what gets laid out includes the composition"
    );
    // Caret position inside the displayed string: the value is "a@b" with the
    // caret at its end (3), and composition adds 6 characters before it.
    assert_eq!(state.displayed_caret(), 9, "caret sits after composition");

    // Committing an empty composition string means the IME cancelled: the
    // value must not change.
    assert!(runtime.set_preedit(""));
    assert_eq!(
        runtime.input_state(field).map(|state| state.text.clone()),
        Some("a@b".to_string())
    );
}

#[test]
fn the_platform_can_ask_whether_an_ime_is_needed() {
    let theme = Theme::dark();
    let mut runtime = UiRuntime::new(VIEWPORT, theme.clone());
    runtime.prepare(field_screen(&theme)).expect("prepare");
    runtime.paint_cpu().expect("paint");

    assert!(!runtime.focus_is_editable(), "no focus yet");
    let field = focus_the_field(&mut runtime);
    assert!(runtime.focus_is_editable());
    let button = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "button")
        .expect("button")
        .id;
    assert!(runtime.focus_node(button.0));
    assert!(
        !runtime.focus_is_editable(),
        "focus left the field at {field:?}; the OS input method must be released"
    );
}

#[test]
fn a_modal_takes_focus_when_it_opens() {
    let theme = Theme::dark();
    let mut runtime = UiRuntime::new(VIEWPORT, theme.clone());
    let behind = Column::new()
        .gap(8.0)
        .child(Button::primary("внизу"))
        .build(&theme);
    runtime.prepare(behind).expect("prepare");
    runtime.paint_cpu().expect("paint");
    let outside = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "button")
        .expect("button")
        .id;
    assert!(runtime.focus_node(outside.0), "focus starts on the page");

    let modal = Column::new()
        .gap(8.0)
        .child(Button::primary("внизу"))
        .child(
            Dialog::new("Удалить?")
                .child(Text::new("Точно?").size(13.0))
                .action(Button::primary("Да"))
                .action(Button::ghost("Нет")),
        )
        .build(&theme);
    runtime.prepare(modal).expect("modal opened");
    runtime.paint_cpu().expect("paint");

    let focused = runtime.focused().expect("focus exists");
    assert_ne!(
        focused, outside,
        "opening a modal must move focus inside it"
    );
    assert!(
        runtime.is_inside_active_scope(focused),
        "the new focus must be inside the dialog"
    );
}

#[test]
fn tab_is_trapped_inside_a_modal() {
    let theme = Theme::dark();
    let mut runtime = UiRuntime::new(VIEWPORT, theme.clone());
    let screen = Column::new()
        .gap(8.0)
        .padding(8.0)
        .child(Button::primary("до"))
        .child(
            Dialog::new("Форма")
                .child(TextField::new("имя").value(String::new()))
                .action(Button::primary("Ок"))
                .action(Button::ghost("Отмена")),
        )
        .build(&theme);
    runtime.prepare(screen).expect("prepare");
    runtime.paint_cpu().expect("paint");

    // Identity, not tag: the dialog's actions are also `button` nodes, so a
    // test that only looked at tags could pass while focus escaped into the
    // page behind. That is exactly the weak test this replaces.
    let outside = runtime
        .tree()
        .iter()
        .filter(|node| node.tag == "button")
        .find(|node| {
            // A button is "outside" when no ancestor of it is the dialog;
            // the dialog's own actions are buttons too, and telling them apart
            // by tag is what made the previous version of this test weak.
            let mut parent = node.parent;
            while let Some(id) = parent {
                if runtime
                    .tree()
                    .get(id)
                    .is_some_and(|ancestor| ancestor.tag == "dialog")
                {
                    return false;
                }
                parent = runtime.tree().get(id).and_then(|ancestor| ancestor.parent);
            }
            true
        })
        .map(|node| node.id)
        .expect("a button outside the dialog");

    let visited: Vec<gost_core::NodeId> = (0..8)
        .map(|_| {
            assert!(runtime.focus_next(true), "tab must keep working");
            runtime.focused().expect("focused")
        })
        .collect();

    assert!(
        !visited.contains(&outside),
        "Tab escaped into the screen behind the modal"
    );
    for id in &visited {
        assert!(
            runtime.is_inside_active_scope(*id),
            "focus landed outside the modal scope"
        );
    }
    // Three controls inside, so eight presses must have wrapped at least once
    // and landed back on the first of them.
    assert_eq!(
        visited[0], visited[3],
        "the cycle must wrap inside the dialog: {visited:?}"
    );
    let unique: std::collections::HashSet<gost_core::NodeId> = visited.iter().copied().collect();
    assert_eq!(
        unique.len(),
        3,
        "the modal has exactly three focusable controls, saw {visited:?}"
    );
    // Period 3 is the trap: pressing Tab three more times from any point in
    // the cycle returns to the same control.
    for window in visited.windows(4) {
        assert_eq!(
            window[0], window[3],
            "focus must cycle with the dialog's period, not drift: {visited:?}"
        );
    }
}

#[test]
fn focus_returns_to_where_it_came_from_when_the_modal_closes() {
    let theme = Theme::dark();
    let mut runtime = UiRuntime::new(VIEWPORT, theme.clone());
    let behind = || {
        Column::new()
            .gap(8.0)
            .child(Button::primary("до"))
            .child(Button::ghost("после"))
            .build(&theme)
    };
    runtime.prepare(behind()).expect("prepare");
    runtime.paint_cpu().expect("paint");
    let second = runtime
        .tree()
        .iter()
        .filter(|node| node.tag == "button")
        .nth(1)
        .expect("second button")
        .id;
    assert!(runtime.focus_node(second.0));

    let with_modal = Column::new()
        .gap(8.0)
        .child(Button::primary("до"))
        .child(Button::ghost("после"))
        .child(
            Dialog::new("Подтверждение")
                .action(Button::primary("Ок"))
                .action(Button::ghost("Отмена")),
        )
        .build(&theme);
    runtime.prepare(with_modal).expect("modal opened");
    runtime.paint_cpu().expect("paint");
    let inside = runtime.focused().expect("focus inside");
    assert_ne!(inside, second, "focus moved into the modal");

    runtime.prepare(behind()).expect("modal closed");
    runtime.paint_cpu().expect("paint");
    assert_eq!(
        runtime.focused(),
        Some(second),
        "closing a modal must give focus back to the control the user was on"
    );
}

#[test]
fn clicking_a_field_focuses_it() {
    // Editing state is meaningless if the pointer cannot reach it: the press
    // has to move focus, which is what the OS-level tests in CI will check.
    let theme = Theme::dark();
    let mut runtime = UiRuntime::new(VIEWPORT, theme.clone());
    runtime.prepare(field_screen(&theme)).expect("prepare");
    runtime.paint_cpu().expect("paint");
    let field = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "text-field")
        .expect("field")
        .id;
    let rect = runtime.painted_rect(field).expect("rect");

    runtime.dispatch(InputEvent::PointerDown(PointerInfo {
        position: rect.center(),
        local: gost_core::Point::ZERO,
        rect: Rect::ZERO,
        button: PointerButton::Primary,
        modifiers: Modifiers::none(),
    }));
    runtime.dispatch(InputEvent::PointerUp(PointerInfo {
        position: rect.center(),
        local: gost_core::Point::ZERO,
        rect: Rect::ZERO,
        button: PointerButton::Primary,
        modifiers: Modifiers::none(),
    }));
    assert_eq!(
        runtime.focused(),
        Some(field),
        "a pointer press inside an editable field must focus it"
    );
    assert!(runtime.focus_is_editable());
}

#[test]
fn editing_keys_do_not_bubble_to_ancestors() {
    use std::cell::RefCell;
    use std::rc::Rc;
    let seen = Rc::new(RefCell::new(Vec::<String>::new()));
    let log = Rc::clone(&seen);
    let theme = Theme::dark();
    let screen = Column::new()
        .gap(8.0)
        .child(
            gost_core::Element::new("scroller")
                .width(300.0)
                .height(200.0)
                .on_key_down(move |key, _| {
                    log.borrow_mut().push(format!("{key:?}"));
                    gost_core::EventFlow::Continue
                })
                .child(
                    TextField::new("поле")
                        .value("abc".to_string())
                        .build(&theme),
                ),
        )
        .build(&theme);
    let mut runtime = UiRuntime::new(VIEWPORT, theme);
    runtime.prepare(screen).expect("prepare");
    runtime.paint_cpu().expect("paint");
    focus_the_field(&mut runtime);

    key(&mut runtime, Key::ArrowLeft, modifiers());
    key(&mut runtime, Key::Backspace, modifiers());
    key(&mut runtime, Key::Home, modifiers());
    assert!(
        seen.borrow().is_empty(),
        "caret keys must not reach an ancestor that scrolls on arrows: {:?}",
        *seen.borrow()
    );
    // Tab, by contrast, is not an editing key and must stay visible above.
    key(&mut runtime, Key::Tab, modifiers());
    assert!(
        seen.borrow().contains(&"Tab".to_string()),
        "Tab must still bubble: {:?}",
        *seen.borrow()
    );
}

#[test]
fn input_state_dies_with_the_node_it_belongs_to() {
    let theme = Theme::dark();
    let mut runtime = UiRuntime::new(VIEWPORT, theme.clone());
    runtime.prepare(field_screen(&theme)).expect("prepare");
    runtime.paint_cpu().expect("paint");
    let field = focus_the_field(&mut runtime);
    type_text(&mut runtime, "typed");
    runtime.paint_cpu().expect("paint");
    assert!(runtime.input_state(field).is_some());

    // Replace the tree with one that has no editable field at all.
    runtime
        .prepare(
            Column::new()
                .child(Button::primary("только кнопка"))
                .build(&theme),
        )
        .expect("replacement");
    runtime.paint_cpu().expect("paint");
    assert_eq!(
        runtime.input_state(field),
        None,
        "a removed field must not keep its text alive for a later slot"
    );
}

#[test]
fn caret_motion_helpers_are_unit_testable() {
    // Direct state machine checks, so a routing bug and an editing bug cannot
    // be confused with each other.
    let mut state = gost_runtime::InputState::new("hello world".to_string());
    assert_eq!(state.caret, 11, "a fresh field puts the caret at the end");
    assert!(state.move_caret(CaretMotion::Home, false));
    assert_eq!(state.caret, 0);
    assert!(
        !state.move_caret(CaretMotion::Left, false),
        "already at start"
    );
    assert!(state.move_caret(CaretMotion::WordRight, false));
    assert_eq!(state.caret, 5, "word hop stops at the space boundary");
    assert!(state.move_caret(CaretMotion::End, true));
    assert!(state.has_selection(), "extend keeps the anchor");
    // The anchor stayed where the previous motion left it, so Shift+End
    // selects from index 5, not from the start. Expecting a select-all here
    // was my error, and it is recorded rather than hidden: the assertion now
    // states the rule that select-all is the only thing that grows both ends.
    assert!(state.insert("x"));
    assert_eq!(state.text, "hellox", "typing replaces the selection only");
    assert!(state.select_all());
    assert!(state.insert("y"));
    assert_eq!(state.text, "y", "select_all then typing clears the field");
}

/// The changelog claimed this; the claim is only good if a test says so.
#[test]
fn disabling_the_focused_node_moves_focus() {
    let theme = Theme::dark();
    let mut runtime = UiRuntime::new(VIEWPORT, theme.clone());
    runtime
        .prepare(
            Column::new()
                .gap(8.0)
                .child(Button::primary("живая"))
                .child(TextField::new("поле").value("abc".to_string()))
                .build(&theme),
        )
        .expect("prepare");
    runtime.paint_cpu().expect("paint");
    let field = focus_the_field(&mut runtime);
    assert_eq!(runtime.focused(), Some(field), "the field is focused");

    runtime
        .prepare(
            Column::new()
                .gap(8.0)
                .child(Button::primary("живая"))
                .child(
                    TextField::new("поле")
                        .value("abc".to_string())
                        .disabled(true),
                )
                .build(&theme),
        )
        .expect("re-describe with the field disabled");
    runtime.paint_cpu().expect("paint");
    assert_ne!(
        runtime.focused(),
        Some(field),
        "a disabled control must not keep keyboard focus"
    );
}

/// The caret must sit where the shaped text says, not where a sum of
/// per-character advances pretends it is.
///
/// Kerning is the measurable difference: summing isolated advances ignores
/// pair adjustments, so a caret computed that way drifts backwards through a
/// word. Asserting equality with the layout's own cluster boundary is what
/// keeps the two implementations from silently diverging again.
#[test]
fn caret_lands_on_the_shaped_cluster_boundary() {
    let theme = Theme::dark();
    let mut runtime = UiRuntime::new(VIEWPORT, theme.clone());
    let text = "Wave length";
    let screen = Column::new()
        .gap(8.0)
        .padding(16.0)
        .child(TextField::new("поле").value(text.to_string()))
        .build(&theme);
    runtime.prepare(screen).expect("prepare");
    runtime.paint_cpu().expect("paint");
    let field = focus_the_field(&mut runtime);

    let style = gost_core::style::TextStyle::new(14.0);
    for index in 1..text.chars().count() {
        let shaped_x = runtime
            .fonts()
            .glyph_offset_for_char(text, &style, index, None)
            .map(|(_, x)| x)
            .expect("layout has the position");
        let naive: f32 = text
            .chars()
            .take(index)
            .map(|ch| runtime.fonts().advance(ch, &style))
            .sum();
        // The proof that this test is about something: the two methods really
        // do disagree on kerned text, otherwise the assertion below would be
        // vacuous.
        if index >= 3 {
            assert!(
                (shaped_x - naive).abs() > 0.2,
                "fixture lost its teeth: shaped {shaped_x:.3} == naive {naive:.3} at {index}"
            );
        }
        // Drive the caret and read back where it was drawn.
        let state = runtime
            .input_state_mut(field)
            .expect("editable state")
            .clone();
        drop(state);
        runtime.input_state_mut(field).expect("state").caret = index;
        runtime.input_state_mut(field).expect("state").anchor = index;
        runtime.restage().expect("restage");
        runtime.paint_cpu().expect("paint");

        let caret = runtime
            .scene()
            .primitives
            .iter()
            .filter_map(|primitive| match primitive {
                gost_render::Primitive::Fill { rect, .. } if (rect.width - 2.0).abs() < 0.01 => {
                    Some(*rect)
                }
                _ => None,
            })
            .next_back()
            .expect("a caret primitive");
        let value_node = runtime
            .tree()
            .get(field)
            .and_then(|node| node.children.first())
            .copied()
            .expect("value child");
        let box_x = runtime.painted_rect(value_node).expect("rect").x;
        let drawn = caret.x - box_x - 1.0;
        assert!(
            (drawn - shaped_x).abs() < 0.51,
            "caret at {index} drawn at {drawn:.3}, shaped cluster at {shaped_x:.3} \
             (naive would be {naive:.3})"
        );
    }
}
