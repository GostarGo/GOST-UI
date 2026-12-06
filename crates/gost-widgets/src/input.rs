//! input widgets: split from lib.rs by cohesion (see lib.rs).

#![forbid(unsafe_code)]

use std::rc::Rc;

use gost_core::event::{EventFlow, Key};

use gost_core::{
    Align, Border, Color, Dimension, EdgeInsets, Element, Justify, Role, Shadow, TextStyle, Theme,
    Weight,
};

use crate::BoolChangeHandler;
use crate::ClickHandler;
use crate::FloatChangeHandler;
use crate::TextChangeHandler;
use crate::icon::Icon;
use crate::icons::IconKind;
use crate::{Widget, interactive};

/// Checks a field's current value; `Some(message)` marks it invalid.
pub type Validator = Box<dyn Fn(&str) -> Option<String>>;

pub struct TextField {
    value: String,
    placeholder: String,
    focused: bool,
    disabled: bool,
    password: bool,
    height: f32,
    on_change: Option<TextChangeHandler>,
    /// Explicit error text. Wins over `validator`: a message the caller
    /// decided on (a server rejection) is more specific than a local rule.
    error: Option<String>,
    /// Runs at build time against the current value. Declarative on purpose:
    /// validation needs no state plumbing, so an error is reproducible from
    /// the value alone — which is also what makes it testable.
    validator: Option<Validator>,
}

impl TextField {
    pub fn new(placeholder: impl Into<String>) -> Self {
        Self {
            value: String::new(),
            placeholder: placeholder.into(),
            focused: false,
            disabled: false,
            password: false,
            height: 46.0,
            on_change: None,
            error: None,
            validator: None,
        }
    }

    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = value.into();
        self
    }

    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    /// A disabled field must not be reachable: `interactive` is what makes
    /// that true for the rest of the widget set, and here it is the same rule.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn password(mut self, password: bool) -> Self {
        self.password = password;
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    /// Shows an error under the field: red border and the message below.
    ///
    /// Beats [`TextField::validate`] when both are set, because a rejection
    /// that came from a server ("this login is taken") is more specific than
    /// any local rule.
    #[must_use]
    pub fn error(mut self, message: impl Into<String>) -> Self {
        self.error = Some(message.into());
        self
    }

    /// Validates the current value when the field is built.
    ///
    /// Returning `Some(message)` marks the field invalid. Because the check
    /// runs against the value alone, the same input always produces the same
    /// picture — no hidden state decides whether the user sees an error.
    #[must_use]
    pub fn validate(mut self, validator: impl Fn(&str) -> Option<String> + 'static) -> Self {
        self.validator = Some(Box::new(validator));
        self
    }

    pub fn on_change(mut self, handler: impl Fn(&str) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl Widget for TextField {
    fn build(&self, theme: &Theme) -> Element {
        let empty = self.value.is_empty();
        let shown = if self.password {
            "•".repeat(self.value.chars().count().max(8))
        } else if empty {
            self.placeholder.clone()
        } else {
            self.value.clone()
        };
        let color = if empty && !self.password {
            theme.colors.dim
        } else {
            theme.colors.text
        };
        // Explicit message first, then the rule. Both are pure functions of the
        // value and the description, so the same input draws the same picture.
        let error = self
            .error
            .clone()
            .or_else(|| self.validator.as_ref().and_then(|check| check(&self.value)));
        let mut field = Element::new("text-field")
            .width_full()
            .row()
            .align(Align::Center)
            .height(self.height)
            .padding_xy(14.0, 0.0)
            .background(theme.colors.inset)
            .radius(13.0)
            .role(Role::TextInput)
            .focusable(!self.disabled)
            .disabled(self.disabled)
            // The seed is what lets the runtime tell "the app set the value"
            // from "the user typed into it"; without it every re-describe
            // would reset the caret the user parked mid-text.
            .text_input(self.value.clone())
            .child(
                Element::new("text-field-value")
                    .font(TextStyle::new(14.0).weight(Weight::Medium).color(color))
                    .label(shown)
                    .nowrap(),
            );
        if error.is_some() {
            // Invalid beats focused: the red border is the whole point of
            // showing an error while the user is still in the field.
            field = field.border(Border::new(1.0, theme.colors.danger));
        } else if self.focused {
            field = field.border(Border::new(1.0, theme.colors.accent.with_alpha(130)));
        }
        if let Some(handler) = &self.on_change {
            let handler = Rc::clone(handler);
            field = field.on_input(move |text| handler(text));
        }
        let field = if self.disabled {
            // Same visual contract as the rest of the widget set: a disabled
            // control is dimmed, not merely unclickable.
            field.opacity(0.45)
        } else {
            field
        };
        let Some(message) = error else {
            return field;
        };
        // The message sits under the field so it is read after it in tree
        // order. A real `aria-describedby` link would be better and is not
        // possible yet: the model has no relation field, and inventing one
        // here would put a claim in the widget that the bridge cannot honour.
        Element::new("text-field-stack")
            .width_full()
            .column()
            .gap(theme.spacing.xs)
            .child(field)
            .child(
                Element::new("text-field-error")
                    .padding_left(4.0)
                    .font(
                        TextStyle::new(12.0)
                            .weight(Weight::Medium)
                            .color(theme.colors.danger),
                    )
                    .label(message)
                    .nowrap(),
            )
    }
}

pub struct Toggle {
    label: String,
    checked: bool,
    progress: Option<f32>,
    disabled: bool,
    on_change: Option<BoolChangeHandler>,
}

impl Toggle {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            checked: false,
            progress: None,
            disabled: false,
            on_change: None,
        }
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn progress(mut self, progress: f32) -> Self {
        self.progress = Some(progress.clamp(0.0, 1.0));
        self
    }

    pub fn on_change(mut self, handler: impl Fn(bool) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl Widget for Toggle {
    fn build(&self, theme: &Theme) -> Element {
        let progress = self
            .progress
            .unwrap_or(if self.checked { 1.0 } else { 0.0 });
        let track = theme.colors.stroke.lerp(theme.colors.accent, progress);
        let knob_left = 3.0 + 18.0 * progress;
        let mut switch = Element::new("toggle")
            .width(44.0)
            .height(26.0)
            .radius(13.0)
            .background(track)
            .child(
                Element::new("toggle-knob")
                    .absolute()
                    .left(knob_left)
                    .top(3.0)
                    .size(20.0, 20.0)
                    .radius(theme.radii.full)
                    .background(Color::WHITE),
            );
        if let Some(handler) = &self.on_change {
            let handler = Rc::clone(handler);
            let next = !self.checked;
            switch = switch.on_click(move || handler(next));
        }
        // One tab stop, on the element that owns the handler. Marking the row
        // instead would give the control two stops and leave a disabled
        // switch reachable.
        switch = interactive(switch, Role::Switch, self.disabled);

        let mut row = Element::new("toggle-row")
            .width_full()
            .row()
            .align(Align::Center)
            .justify(Justify::Between)
            .gap(theme.spacing.lg)
            .height(48.0)
            .child(
                Element::new("toggle-label")
                    .grow(1.0)
                    .min_width(0.0)
                    .font(
                        TextStyle::new(14.0)
                            .weight(Weight::Semibold)
                            .color(theme.colors.text),
                    )
                    .label(self.label.clone()),
            )
            .child(switch);
        if self.disabled {
            row = row.opacity(0.45);
        }
        row
    }
}

pub struct Checkbox {
    label: String,
    checked: bool,
    disabled: bool,
    on_change: Option<BoolChangeHandler>,
}

impl Checkbox {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            checked: false,
            disabled: false,
            on_change: None,
        }
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    /// A disabled control must not be reachable: `interactive` needs the flag
    /// rather than a hardcoded `false`, which is how it ended up lying.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_change(mut self, handler: impl Fn(bool) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl Widget for Checkbox {
    fn build(&self, theme: &Theme) -> Element {
        let mut box_el = Element::new("checkbox-box")
            .size(22.0, 22.0)
            .radius(6.0)
            .border(Border::new(
                1.5,
                if self.checked {
                    theme.colors.accent
                } else {
                    theme.colors.stroke
                },
            ))
            .align(Align::Center)
            .justify(Justify::Center);
        if self.checked {
            box_el = box_el.background(theme.colors.accent).child(
                Icon::new(IconKind::Check)
                    .size(10.0, 8.0)
                    .color(Color::WHITE)
                    .build(theme),
            );
        }
        let next = !self.checked;
        let mut row = Element::new("checkbox-row")
            .width_full()
            .row()
            .align(Align::Center)
            .gap(10.0)
            .height(40.0)
            .child(box_el)
            .child(
                Element::new("checkbox-label")
                    .grow(1.0)
                    .min_width(0.0)
                    .font(
                        TextStyle::new(13.5)
                            .weight(Weight::Medium)
                            .color(theme.colors.text),
                    )
                    .label(self.label.clone()),
            );
        if let Some(handler) = &self.on_change {
            let handler = Rc::clone(handler);
            row = row.on_click(move || handler(next));
        }
        interactive(row, Role::CheckBox, self.disabled)
    }
}

pub struct Radio {
    label: String,
    selected: bool,
    disabled: bool,
    on_select: Option<ClickHandler>,
}

impl Radio {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            selected: false,
            disabled: false,
            on_select: None,
        }
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_select(mut self, handler: impl Fn() + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl Widget for Radio {
    fn build(&self, theme: &Theme) -> Element {
        let mut dot = Element::new("radio-circle")
            .size(22.0, 22.0)
            .radius(theme.radii.full)
            .border(Border::new(1.5, theme.colors.stroke));
        if self.selected {
            dot = dot
                .background(theme.colors.accent)
                .align(Align::Center)
                .justify(Justify::Center)
                // A radio shows a DOT, not a check. The check mark made the
                // control indistinguishable from `Checkbox` — the one thing
                // the two shapes exist to tell apart (single choice vs
                // multiple). Found by looking at a rendered screenshot, which
                // no pixel counter in this repo would have flagged.
                .child(
                    Element::new("radio-dot")
                        .size(8.0, 8.0)
                        .radius(theme.radii.full)
                        .background(Color::WHITE),
                );
        }
        let mut row = Element::new("radio-row")
            .width_full()
            .row()
            .align(Align::Center)
            .gap(10.0)
            .height(40.0)
            .child(dot)
            .child(
                Element::new("radio-label")
                    .grow(1.0)
                    .min_width(0.0)
                    .font(
                        TextStyle::new(13.5)
                            .weight(Weight::Medium)
                            .color(theme.colors.text),
                    )
                    .label(self.label.clone()),
            );
        if let Some(handler) = &self.on_select {
            let handler = Rc::clone(handler);
            row = row.on_click(move || handler());
        }
        interactive(row, Role::Radio, self.disabled)
    }
}

/// A horizontal group of mutually exclusive options: one value out of N,
/// every option the same width, the selection moved by tap or by arrow keys.
///
/// Keyboard follows the one-tab-stop rule (ADR-021): the whole control is a
/// single stop, ArrowLeft/ArrowRight move the selection inside it and fire
/// `on_change` per move. The segments are `Role::Radio` in the accessibility
/// tree because the semantics are exactly "one of many"; whether a screen
/// reader announces the selected state is still an open gap (ROADMAP P4).
#[derive(Clone, Default)]
pub struct Segmented {
    options: Vec<(String, String)>,
    value: String,
    disabled: bool,
    on_change: Option<TextChangeHandler>,
}

impl Segmented {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds one option. `id` is what `on_change` reports; it must be unique —
    /// duplicated ids collapse into one segment, last label wins.
    #[must_use]
    pub fn option(mut self, id: impl Into<String>, label: impl Into<String>) -> Self {
        self.options.push((id.into(), label.into()));
        self
    }

    /// The currently selected option id. A value that matches no option means
    /// "nothing selected"; the first ArrowRight selects the first option.
    #[must_use]
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = value.into();
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    #[must_use]
    pub fn on_change(mut self, handler: impl Fn(&str) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }

    fn index_of(&self, id: &str) -> Option<usize> {
        self.options
            .iter()
            .position(|(candidate, _)| candidate == id)
    }

    fn select(&self, index: usize) -> Option<String> {
        self.options.get(index).map(|(id, _)| id.clone())
    }
}

impl Widget for Segmented {
    fn build(&self, theme: &Theme) -> Element {
        let mut container = Element::new("segmented")
            .width_full()
            .row()
            .height(36.0)
            .padding(EdgeInsets::all(3.0))
            .gap(2.0)
            // Radii come from the theme, not from numbers chosen here: a skin
            // that softens or squares its corners must reach this control too.
            // The inner segment is the outer radius minus the 3 px padding,
            // which is what keeps the two arcs concentric instead of visibly
            // mismatched at the corners.
            .radius(theme.radii.sm)
            .background(theme.colors.inset)
            .on_key_down({
                let this = self.clone();
                move |key, _modifiers| {
                    if this.options.is_empty() || this.disabled {
                        return EventFlow::Continue;
                    }
                    let current = this.index_of(&this.value);
                    let next = match (key, current) {
                        (Key::ArrowRight, Some(i)) => Some((i + 1) % this.options.len()),
                        (Key::ArrowRight, None) => Some(0),
                        (Key::ArrowLeft, Some(i)) => {
                            Some((i + this.options.len() - 1) % this.options.len())
                        }
                        (Key::ArrowLeft, None) => Some(this.options.len() - 1),
                        _ => None,
                    };
                    match next.and_then(|i| this.select(i)) {
                        Some(id) if id != this.value => {
                            if let Some(handler) = &this.on_change {
                                handler(&id);
                            }
                            EventFlow::Stop
                        }
                        _ => EventFlow::Continue,
                    }
                }
            });
        let disabled = self.disabled;
        for (id, label) in &self.options {
            // ids are unique (documented on `option`), so comparing the id is
            // the same as comparing indices — and reads better
            let is_selected = self.value == *id;
            let mut segment = Element::new("segmented-option")
                .grow(1.0)
                .min_width(0.0)
                .height(30.0)
                .radius((theme.radii.sm - 3.0).max(0.0))
                .role(Role::Radio)
                .align(Align::Center)
                .justify(Justify::Center)
                .label(label.clone())
                .font(
                    TextStyle::new(theme.typography.body)
                        .weight(Weight::Medium)
                        .color(if is_selected {
                            Color::WHITE
                        } else {
                            theme.colors.text
                        }),
                );
            if is_selected {
                segment = segment.background(theme.colors.accent);
            }
            if let Some(handler) = &self.on_change {
                let handler = Rc::clone(handler);
                let id = id.clone();
                segment = segment.on_click(move || {
                    // `disabled` is captured by value: the closure must not
                    // borrow `self`, which build() does not own.
                    if !disabled {
                        handler(&id);
                    }
                });
            }
            container = container.child(segment);
        }
        interactive(container, Role::Generic, self.disabled)
    }
}

pub struct Slider {
    value: f32,
    min: f32,
    max: f32,
    on_change: Option<FloatChangeHandler>,
}

impl Slider {
    pub fn new() -> Self {
        Self {
            value: 0.0,
            min: 0.0,
            max: 100.0,
            on_change: None,
        }
    }

    pub fn range(mut self, min: f32, max: f32) -> Self {
        self.min = min;
        self.max = max;
        self
    }

    pub fn value(mut self, value: f32) -> Self {
        self.value = value;
        self
    }

    pub fn on_change(mut self, handler: impl Fn(f32) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl Default for Slider {
    fn default() -> Self {
        Self::new()
    }
}

impl Widget for Slider {
    fn build(&self, theme: &Theme) -> Element {
        let ratio = if self.max > self.min {
            ((self.value - self.min) / (self.max - self.min)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let track = Element::new("slider-track")
            .width_full()
            .height(4.0)
            .radius(2.0)
            .background(theme.colors.stroke)
            .child(
                Element::new("slider-fill")
                    .width(Dimension::Percent(ratio * 100.0))
                    .height(4.0)
                    .radius(2.0)
                    .background(theme.colors.accent),
            )
            .child(
                Element::new("slider-knob")
                    .absolute()
                    .left_pct((ratio * 100.0).min(97.0))
                    .top(-6.0)
                    .size(16.0, 16.0)
                    .radius(theme.radii.full)
                    .background(theme.colors.accent)
                    .shadow(Shadow::new(
                        0.0,
                        0.0,
                        10.0,
                        theme.colors.accent.with_alpha(70),
                    )),
            );
        let mut slider = Element::new("slider")
            .width_full()
            .height(24.0)
            .align(Align::Center)
            .child(track);
        if let Some(handler) = &self.on_change {
            let handler = Rc::clone(handler);
            let handler_move = Rc::clone(&handler);
            let min = self.min;
            let max = self.max;
            slider = slider
                .on_click_at(move |local, rect| {
                    let ratio = if rect.width > 0.0 {
                        (local.x / rect.width).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    handler(min + ratio * (max - min));
                })
                .on_pointer_move(move |local, rect| {
                    let ratio = if rect.width > 0.0 {
                        (local.x / rect.width).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    handler_move(min + ratio * (max - min));
                });
        }
        slider
    }
}

// ---------------------------------------------------------------------------
// Composite widgets
// ---------------------------------------------------------------------------

pub struct IconButton {
    glyph: String,
    icon: Option<IconKind>,
    size: f32,
    on_click: Option<ClickHandler>,
}

impl IconButton {
    pub fn new(glyph: impl Into<String>) -> Self {
        Self {
            glyph: glyph.into(),
            icon: None,
            size: 38.0,
            on_click: None,
        }
    }

    pub fn from_icon(icon: IconKind) -> Self {
        Self {
            glyph: String::new(),
            icon: Some(icon),
            size: 38.0,
            on_click: None,
        }
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    pub fn on_click(mut self, handler: impl Fn() + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl Widget for IconButton {
    fn build(&self, theme: &Theme) -> Element {
        let mut button = Element::new("icon-button")
            .size(self.size, self.size)
            .radius(self.size * 0.32)
            .background(theme.colors.inset)
            .align(Align::Center)
            .justify(Justify::Center)
            .role(Role::Button);
        button = if let Some(kind) = self.icon {
            button.child(Icon::new(kind).color(theme.colors.accent).build(theme))
        } else {
            button.child(
                Element::new("icon-button-glyph")
                    .font(TextStyle::new(self.size * 0.42).color(theme.colors.accent))
                    .label(self.glyph.clone()),
            )
        };
        if let Some(handler) = &self.on_click {
            let handler = Rc::clone(handler);
            button = button.on_click(move || handler());
        }
        interactive(button, Role::Button, false)
    }
}
