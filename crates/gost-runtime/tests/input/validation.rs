//! Field validation: an invalid field must say so, visibly and in the tree.
//!
//! The check is declarative — a validator is a function of the value alone — so
//! these tests can assert on the drawn result instead of driving keystrokes and
//! hoping the state machine cooperates.

use gost_core::{Size, Theme};
use gost_runtime::UiRuntime;
use gost_widgets::{Column, TextField, Widget};

const VIEWPORT: Size = Size::new(393.0, 500.0);

fn runtime(field: TextField) -> UiRuntime {
    let theme = Theme::dark();
    let screen = Column::new()
        .width_full()
        .padding(12.0)
        .child(field.build(&theme))
        .build(&theme);
    let mut runtime = UiRuntime::new(VIEWPORT, theme);
    runtime.prepare(screen).expect("prepare");
    runtime.paint_cpu().expect("paint");
    runtime
}

fn error_text(runtime: &UiRuntime) -> Option<String> {
    runtime
        .tree()
        .iter()
        .find(|node| node.tag == "text-field-error")
        .and_then(|node| node.text.as_ref())
        .map(|text| text.text.clone())
}

/// The border colour the scene actually drew for the field, which is what a
/// user sees — not the flag we set.
fn field_border(runtime: &UiRuntime) -> Option<gost_core::Color> {
    runtime
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            gost_render::Primitive::Stroke { rect, border, .. }
                if (rect.height - 46.0).abs() < 1.0 =>
            {
                Some(border.color)
            }
            _ => None,
        })
}

#[test]
fn a_failing_validator_shows_its_message_and_red_border() {
    let runtime = runtime(
        TextField::new("Телефон")
            .value("не телефон")
            .validate(|value| {
                value
                    .chars()
                    .all(|c| c.is_ascii_digit())
                    .then_some(())
                    .map_or_else(|| Some("Только цифры".to_owned()), |()| None)
            }),
    );
    assert_eq!(
        error_text(&runtime).as_deref(),
        Some("Только цифры"),
        "the message must be in the tree, not just in the widget's state"
    );
    let border = field_border(&runtime).expect("the field drew a border");
    let danger = Theme::dark().colors.danger;
    assert_eq!(
        border, danger,
        "an invalid field must be bordered in the danger colour"
    );
}

#[test]
fn a_passing_validator_leaves_no_error_behind() {
    let runtime = runtime(TextField::new("Телефон").value("12345").validate(|value| {
        value
            .chars()
            .all(|c| c.is_ascii_digit())
            .then_some(())
            .map_or_else(|| Some("Только цифры".to_owned()), |()| None)
    }));
    assert_eq!(error_text(&runtime), None, "a valid field must not nag");
}

#[test]
fn an_explicit_error_beats_the_local_rule() {
    // "This login is taken" is more specific than "letters only", so the
    // server's answer must win even if the value would pass the local rule.
    let runtime = runtime(
        TextField::new("Логин")
            .value("valid")
            .validate(|_| Some("Только буквы".to_owned()))
            .error("Такой логин занят"),
    );
    assert_eq!(
        error_text(&runtime).as_deref(),
        Some("Такой логин занят"),
        "an explicit message must replace the validator's"
    );
}

#[test]
fn an_error_is_visible_even_while_focused() {
    // The failure this guards: showing the accent focus ring instead of the red
    // border while the user is still typing, so the error looks like a normal
    // focused field.
    let runtime = runtime(
        TextField::new("Имя")
            .value("")
            .focused(true)
            .validate(|value| value.is_empty().then(|| "Обязательное поле".to_owned())),
    );
    let border = field_border(&runtime).expect("the field drew a border");
    assert_eq!(
        border,
        Theme::dark().colors.danger,
        "invalid must beat focused, or the error is invisible while typing"
    );
}
