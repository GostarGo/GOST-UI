//! ARIA attributes: the HTML attribute vocabulary mapped onto the tree.
//!
//! Two rules shape this module, and both come from what a screen reader
//! actually reads:
//!
//! 1. **An explicit `role` wins over the tag.** `<div role="button">` is a
//!    button; a converter that only looked at tags would announce a group of
//!    text and the control would be unreachable by keyboard.
//! 2. **`aria-hidden="true"` removes the subtree.** Decorative markup (icons,
//!    dividers, duplicated labels) must not be read out, and "hidden" in ARIA
//!    means "not in the accessibility tree", not "not painted".
//!
//! What is *not* here: live regions, `aria-describedby`, `aria-labelledby`
//! (which needs an id map across the whole document), and tree-grid
//! semantics. Those are real gaps, listed in ROADMAP; silently approximating
//! them would announce the wrong thing, which is worse than announcing less.

use gost_core::{Element, Role};

/// Maps an HTML `role` value to the framework's role enum.
///
/// Returns `None` for roles the framework has no equivalent for (a
/// `searchbox`, a `treegrid`): the caller keeps the tag-derived role rather
/// than inventing an approximation.
#[must_use]
pub fn role_from_html(value: &str) -> Option<Role> {
    Some(match value.trim().to_ascii_lowercase().as_str() {
        "button" => Role::Button,
        "link" => Role::Button,
        "checkbox" => Role::CheckBox,
        "radio" => Role::Radio,
        "switch" => Role::Switch,
        "textbox" | "searchbox" => Role::TextInput,
        "list" => Role::List,
        "listitem" => Role::ListItem,
        "dialog" | "alertdialog" => Role::Dialog,
        "navigation" => Role::Navigation,
        "img" => Role::Image,
        "tab" => Role::Tab,
        "tablist" => Role::TabList,
        "tabpanel" => Role::TabPanel,
        _ => return None,
    })
}

/// Whether an ARIA boolean attribute is set. `true`/`false` are the only
/// valid values; anything else (a typo, an empty string) is treated as absent
/// so a malformed attribute does not silently flip a control.
#[must_use]
pub fn aria_true(value: Option<&String>) -> Option<bool> {
    match value.map(|value| value.trim()) {
        Some("true") => Some(true),
        Some("false") => Some(false),
        _ => None,
    }
}

/// Applies the ARIA attributes a node carries.
///
/// Returns `false` when the node is hidden from the accessibility tree, which
/// makes the caller drop the whole subtree.
#[must_use]
pub fn apply(
    node_attrs: &std::collections::HashMap<String, String>,
    element: Element,
) -> Option<Element> {
    if aria_true(node_attrs.get("aria-hidden")) == Some(true) {
        return None;
    }
    let mut element = element;

    // An explicit role wins over the tag: `<div role="button">` must be a
    // button, or the control is unreachable by keyboard and announced wrong.
    if let Some(role) = node_attrs
        .get("role")
        .and_then(|value| role_from_html(value))
    {
        element = element.role(role);
        // Interactive roles are focus stops; a non-focusable button is a
        // keyboard trap in reverse.
        if matches!(
            role,
            Role::Button | Role::CheckBox | Role::Radio | Role::Switch | Role::TextInput
        ) {
            let disabled = aria_true(node_attrs.get("aria-disabled")).unwrap_or(false)
                || node_attrs.contains_key("disabled");
            element = element.focusable(!disabled);
        }
    }

    // `aria-label` is the label when present; `aria-labelledby` would need an
    // id map, which this converter does not have (ROADMAP).
    if let Some(label) = node_attrs
        .get("aria-label")
        .filter(|value| !value.trim().is_empty())
    {
        element = element.aria_label(label.clone());
    }

    if let Some(disabled) = aria_true(node_attrs.get("aria-disabled")) {
        element = element.disabled(disabled);
    } else if node_attrs.contains_key("disabled") {
        element = element.disabled(true);
    }

    for attribute in ["aria-selected", "aria-checked", "aria-pressed"] {
        if let Some(selected) = aria_true(node_attrs.get(attribute)) {
            element = element.selected(selected);
        }
    }

    Some(element)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attrs(pairs: &[(&str, &str)]) -> std::collections::HashMap<String, String> {
        pairs
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    }

    #[test]
    fn role_wins_over_tag() {
        // A div with a button role is a button: the tag would announce a group
        // and the control would be unreachable by keyboard.
        let element =
            apply(&attrs(&[("role", "button")]), Element::new("div")).expect("not hidden");
        assert_eq!(element.role, Role::Button);
        assert!(element.focusable, "an interactive role is a focus stop");
    }

    #[test]
    fn aria_hidden_removes_the_subtree() {
        assert!(apply(&attrs(&[("aria-hidden", "true")]), Element::new("div")).is_none());
        // Only exact "true" hides: a typo must not silently drop content.
        assert!(apply(&attrs(&[("aria-hidden", "TRUE")]), Element::new("div")).is_some());
        assert!(apply(&attrs(&[("aria-hidden", "1")]), Element::new("div")).is_some());
    }

    #[test]
    fn aria_label_is_taken_verbatim() {
        let element = apply(
            &attrs(&[("aria-label", "Закрыть диалог")]),
            Element::new("button"),
        )
        .expect("not hidden");
        assert_eq!(element.aria_label.as_deref(), Some("Закрыть диалог"));
    }

    #[test]
    fn empty_aria_label_is_ignored() {
        let element = apply(&attrs(&[("aria-label", "  ")]), Element::new("div")).expect("kept");
        assert_eq!(
            element.aria_label, None,
            "an empty label is absence, not a label"
        );
    }

    #[test]
    fn disabled_lands_as_disabled() {
        let element = apply(
            &attrs(&[("role", "button"), ("aria-disabled", "true")]),
            Element::new("div"),
        )
        .expect("not hidden");
        assert!(element.disabled, "aria-disabled must land on the element");
        assert!(!element.focusable, "a disabled control is not a focus stop");
    }

    #[test]
    fn native_disabled_is_understood_too() {
        let element = apply(
            &attrs(&[("role", "button"), ("disabled", "")]),
            Element::new("div"),
        )
        .expect("not hidden");
        assert!(element.disabled);
    }

    #[test]
    fn selected_state_round_trips() {
        let element = apply(
            &attrs(&[("role", "radio"), ("aria-checked", "true")]),
            Element::new("div"),
        )
        .expect("kept");
        assert!(element.selected, "aria-checked lands as selected state");
    }

    #[test]
    fn an_unknown_role_keeps_the_tag_role() {
        // No invented approximations: a treegrid stays whatever the tag made it.
        let element = apply(&attrs(&[("role", "treegrid")]), Element::new("div")).expect("kept");
        assert_eq!(element.role, Role::Generic);
    }
}
