//! input widgets: split from lib.rs by cohesion (see lib.rs).

#![forbid(unsafe_code)]

use std::rc::Rc;

use gost_core::{
    Align, Border, Color, Dimension, Element, Justify, Role, Shadow, TextStyle, Theme, Weight,
};

use crate::BoolChangeHandler;
use crate::ClickHandler;
use crate::FloatChangeHandler;
use crate::TextChangeHandler;
use crate::icon::Icon;
use crate::icons::IconKind;
use crate::{Widget, interactive};

pub struct TextField {
    value: String,
    placeholder: String,
    focused: bool,
    disabled: bool,
    password: bool,
    height: f32,
    on_change: Option<TextChangeHandler>,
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
        if self.focused {
            field = field.border(Border::new(1.0, theme.colors.accent.with_alpha(130)));
        }
        if let Some(handler) = &self.on_change {
            let handler = Rc::clone(handler);
            field = field.on_input(move |text| handler(text));
        }
        if self.disabled {
            // Same visual contract as the rest of the widget set: a disabled
            // control is dimmed, not merely unclickable.
            field.opacity(0.45)
        } else {
            field
        }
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
                    .radius(999.0)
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
            .gap(16.0)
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
            .radius(999.0)
            .border(Border::new(1.5, theme.colors.stroke));
        if self.selected {
            dot = dot
                .background(theme.colors.accent)
                .align(Align::Center)
                .justify(Justify::Center)
                .child(
                    Icon::new(IconKind::Check)
                        .size(10.0, 8.0)
                        .color(Color::WHITE)
                        .build(theme),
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
                    .radius(999.0)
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
