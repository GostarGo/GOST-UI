//! Typed widget kit. Widgets resolve theme tokens at build time.

#![forbid(unsafe_code)]

pub mod icons;

use std::rc::Rc;

type ClickHandler = Rc<dyn Fn()>;
type TextChangeHandler = Rc<dyn Fn(&str)>;
type BoolChangeHandler = Rc<dyn Fn(bool)>;
type FloatChangeHandler = Rc<dyn Fn(f32)>;

use gost_core::{
    Align, Border, Color, ColorToken, Corners, Dimension, EdgeInsets, Element, Justify, Paint,
    Role, Shadow, Style, TextAlign, TextStyle, Theme, Weight,
};

/// Makes an interactive element reachable by keyboard.
///
/// Kept in one place on purpose: `focusable` used to be set only on `Button`
/// and `TextField`, so Tab skipped every toggle, checkbox, radio and list row
/// that a mouse user could click — an accessibility gap that no counter
/// reports and only a keyboard user notices.
fn interactive(element: Element, role: Role, disabled: bool) -> Element {
    element.role(role).focusable(!disabled)
}

pub trait Widget {
    fn build(&self, theme: &Theme) -> Element;
}

impl Widget for Element {
    fn build(&self, _theme: &Theme) -> Element {
        self.clone()
    }
}

impl<T: Widget + ?Sized> Widget for Box<T> {
    fn build(&self, theme: &Theme) -> Element {
        (**self).build(theme)
    }
}

#[derive(Default)]
pub struct Column {
    gap: f32,
    padding: EdgeInsets,
    align: Option<Align>,
    justify: Option<Justify>,
    width: Option<Dimension>,
    height: Option<Dimension>,
    background: Option<ColorToken>,
    radius: Option<Corners>,
    grow: f32,
    children: Vec<Box<dyn Widget>>,
}

impl Column {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    pub fn padding(mut self, padding: impl Into<EdgeInsets>) -> Self {
        self.padding = padding.into();
        self
    }

    pub fn padding_xy(mut self, x: f32, y: f32) -> Self {
        self.padding = EdgeInsets::xy(x, y);
        self
    }

    pub fn align(mut self, align: Align) -> Self {
        self.align = Some(align);
        self
    }

    pub fn justify(mut self, justify: Justify) -> Self {
        self.justify = Some(justify);
        self
    }

    pub fn width(mut self, width: impl Into<Dimension>) -> Self {
        self.width = Some(width.into());
        self
    }

    pub fn width_full(mut self) -> Self {
        self.width = Some(Dimension::Percent(100.0));
        self
    }

    pub fn height(mut self, height: impl Into<Dimension>) -> Self {
        self.height = Some(height.into());
        self
    }

    pub fn background(mut self, token: ColorToken) -> Self {
        self.background = Some(token);
        self
    }

    pub fn radius(mut self, radius: impl Into<Corners>) -> Self {
        self.radius = Some(radius.into());
        self
    }

    pub fn grow(mut self, grow: f32) -> Self {
        self.grow = grow;
        self
    }

    pub fn child(mut self, child: impl Widget + 'static) -> Self {
        self.children.push(Box::new(child));
        self
    }
}

impl Widget for Column {
    fn build(&self, theme: &Theme) -> Element {
        let mut style = Style::column()
            .gap(self.gap)
            .padding(self.padding)
            .grow(self.grow);
        if let Some(align) = self.align {
            style = style.align(align);
        }
        if let Some(justify) = self.justify {
            style = style.justify(justify);
        }
        if let Some(width) = self.width {
            style = style.width(width);
        }
        if let Some(height) = self.height {
            style = style.height(height);
        }
        if let Some(token) = self.background {
            style = style.background(theme.color(token));
        }
        if let Some(radius) = self.radius {
            style = style.radius(radius);
        }
        let mut element = Element::new("column").style(style);
        for child in &self.children {
            element = element.child(child.build(theme));
        }
        element
    }
}

#[derive(Default)]
pub struct Row {
    gap: f32,
    padding: EdgeInsets,
    align: Option<Align>,
    justify: Option<Justify>,
    width: Option<Dimension>,
    height: Option<Dimension>,
    grow: f32,
    children: Vec<Box<dyn Widget>>,
}

impl Row {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    pub fn padding(mut self, padding: impl Into<EdgeInsets>) -> Self {
        self.padding = padding.into();
        self
    }

    pub fn align(mut self, align: Align) -> Self {
        self.align = Some(align);
        self
    }

    pub fn between(mut self) -> Self {
        self.justify = Some(Justify::Between);
        self
    }

    pub fn width(mut self, width: impl Into<Dimension>) -> Self {
        self.width = Some(width.into());
        self
    }

    pub fn width_full(mut self) -> Self {
        self.width = Some(Dimension::Percent(100.0));
        self
    }

    pub fn height(mut self, height: impl Into<Dimension>) -> Self {
        self.height = Some(height.into());
        self
    }

    pub fn grow(mut self, grow: f32) -> Self {
        self.grow = grow;
        self
    }

    pub fn child(mut self, child: impl Widget + 'static) -> Self {
        self.children.push(Box::new(child));
        self
    }
}

impl Widget for Row {
    fn build(&self, theme: &Theme) -> Element {
        let mut style = Style::row()
            .gap(self.gap)
            .padding(self.padding)
            .grow(self.grow);
        if let Some(align) = self.align {
            style = style.align(align);
        }
        if let Some(justify) = self.justify {
            style = style.justify(justify);
        }
        if let Some(width) = self.width {
            style = style.width(width);
        }
        if let Some(height) = self.height {
            style = style.height(height);
        }
        let mut element = Element::new("row").style(style);
        for child in &self.children {
            element = element.child(child.build(theme));
        }
        element
    }
}

pub struct Stack {
    children: Vec<Box<dyn Widget>>,
}

impl Stack {
    pub fn new() -> Self {
        Self {
            children: Vec::new(),
        }
    }

    pub fn child(mut self, child: impl Widget + 'static) -> Self {
        self.children.push(Box::new(child));
        self
    }
}

impl Default for Stack {
    fn default() -> Self {
        Self::new()
    }
}

impl Widget for Stack {
    fn build(&self, theme: &Theme) -> Element {
        let mut element = Element::new("stack").style(Style::row().width_full());
        for child in &self.children {
            element = element.child(child.build(theme));
        }
        element
    }
}

pub struct Spacer {
    size: f32,
}

impl Spacer {
    pub fn new() -> Self {
        Self { size: 0.0 }
    }

    pub fn size(size: f32) -> Self {
        Self { size }
    }
}

impl Default for Spacer {
    fn default() -> Self {
        Self::new()
    }
}

impl Widget for Spacer {
    fn build(&self, _theme: &Theme) -> Element {
        if self.size > 0.0 {
            Element::new("spacer").width(self.size).height(self.size)
        } else {
            Element::new("spacer").grow(1.0)
        }
    }
}

pub struct SizedBox {
    width: Option<Dimension>,
    height: Option<Dimension>,
    child: Option<Box<dyn Widget>>,
}

impl SizedBox {
    pub fn new(width: f32, height: f32) -> Self {
        Self {
            width: Some(Dimension::Px(width)),
            height: Some(Dimension::Px(height)),
            child: None,
        }
    }

    pub fn width(mut self, width: impl Into<Dimension>) -> Self {
        self.width = Some(width.into());
        self
    }

    pub fn height(mut self, height: impl Into<Dimension>) -> Self {
        self.height = Some(height.into());
        self
    }

    pub fn child(mut self, child: impl Widget + 'static) -> Self {
        self.child = Some(Box::new(child));
        self
    }
}

impl Widget for SizedBox {
    fn build(&self, theme: &Theme) -> Element {
        let mut element = Element::new("box");
        if let Some(width) = self.width {
            element = element.width(width);
        }
        if let Some(height) = self.height {
            element = element.height(height);
        }
        if let Some(child) = &self.child {
            element = element.child(child.build(theme));
        }
        element
    }
}

pub struct Text {
    text: String,
    size: f32,
    weight: Weight,
    color: Option<ColorToken>,
    explicit_color: Option<Color>,
    align: TextAlign,
    line_height: Option<f32>,
    letter_spacing: f32,
    max_lines: Option<usize>,
    ellipsis: bool,
    nowrap: bool,
}

impl Text {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            size: 13.0,
            weight: Weight::Medium,
            color: None,
            explicit_color: None,
            align: TextAlign::Left,
            line_height: None,
            letter_spacing: 0.0,
            max_lines: None,
            ellipsis: false,
            nowrap: false,
        }
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    pub fn weight(mut self, weight: Weight) -> Self {
        self.weight = weight;
        self
    }

    pub fn color(mut self, token: ColorToken) -> Self {
        self.color = Some(token);
        self
    }

    pub fn explicit_color(mut self, color: Color) -> Self {
        self.explicit_color = Some(color);
        self
    }

    pub fn align(mut self, align: TextAlign) -> Self {
        self.align = align;
        self
    }

    pub fn line_height(mut self, line_height: f32) -> Self {
        self.line_height = Some(line_height);
        self
    }

    pub fn letter_spacing(mut self, spacing: f32) -> Self {
        self.letter_spacing = spacing;
        self
    }

    pub fn max_lines(mut self, lines: usize) -> Self {
        self.max_lines = Some(lines);
        self
    }

    pub fn ellipsis(mut self) -> Self {
        self.ellipsis = true;
        self
    }

    pub fn nowrap(mut self) -> Self {
        self.nowrap = true;
        self
    }
}

impl Widget for Text {
    fn build(&self, theme: &Theme) -> Element {
        let mut style = TextStyle::new(self.size)
            .weight(self.weight)
            .align(self.align)
            .letter_spacing(self.letter_spacing)
            .ellipsis(self.ellipsis)
            .nowrap(self.nowrap);
        if let Some(line_height) = self.line_height {
            style = style.line_height(line_height);
        }
        if let Some(max_lines) = self.max_lines {
            style = style.max_lines(max_lines);
        }
        let color = self
            .explicit_color
            .or_else(|| self.color.map(|token| theme.color(token)))
            .unwrap_or(theme.colors.text);
        style = style.color(color);
        Element::new("text").font(style).label(self.text.clone())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonVariant {
    #[default]
    Secondary,
    Primary,
    Ghost,
    Danger,
}

pub struct Button {
    label: String,
    variant: ButtonVariant,
    height: f32,
    radius: f32,
    on_click: Option<ClickHandler>,
    disabled: bool,
}

impl Button {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            variant: ButtonVariant::Secondary,
            height: 38.0,
            radius: 12.0,
            on_click: None,
            disabled: false,
        }
    }

    pub fn primary(label: impl Into<String>) -> Self {
        Self {
            variant: ButtonVariant::Primary,
            ..Self::new(label)
        }
    }

    pub fn ghost(label: impl Into<String>) -> Self {
        Self {
            variant: ButtonVariant::Ghost,
            ..Self::new(label)
        }
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_click(mut self, handler: impl Fn() + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl Widget for Button {
    fn build(&self, theme: &Theme) -> Element {
        let (background, foreground) = match self.variant {
            ButtonVariant::Primary => (theme.colors.accent, theme.colors.bg),
            ButtonVariant::Secondary => (theme.colors.inset, theme.colors.accent),
            ButtonVariant::Ghost => (Color::TRANSPARENT, theme.colors.accent),
            ButtonVariant::Danger => (theme.colors.danger, Color::WHITE),
        };
        let text = TextStyle::new(13.0)
            .weight(Weight::Semibold)
            .color(foreground);
        let mut element = Element::new("button")
            .style(
                Style::row()
                    .height(self.height)
                    .padding_xy(15.0, 0.0)
                    .align(Align::Center)
                    .justify(Justify::Center)
                    .gap(8.0)
                    .background(background)
                    .radius(self.radius),
            )
            .font(text)
            .label(self.label.clone())
            .role(Role::Button)
            .focusable(!self.disabled)
            .disabled(self.disabled);
        if !self.disabled
            && let Some(handler) = &self.on_click
        {
            let handler = handler.clone();
            element = element.on_click(move || handler());
        }
        element
    }
}

pub struct Card {
    padding: EdgeInsets,
    radius: f32,
    background: Option<ColorToken>,
    children: Vec<Box<dyn Widget>>,
}

impl Card {
    pub fn new() -> Self {
        Self {
            padding: EdgeInsets::all(16.0),
            radius: 22.0,
            background: Some(ColorToken::Widget),
            children: Vec::new(),
        }
    }

    pub fn padding(mut self, padding: impl Into<EdgeInsets>) -> Self {
        self.padding = padding.into();
        self
    }

    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    pub fn background(mut self, token: ColorToken) -> Self {
        self.background = Some(token);
        self
    }

    pub fn child(mut self, child: impl Widget + 'static) -> Self {
        self.children.push(Box::new(child));
        self
    }
}

impl Default for Card {
    fn default() -> Self {
        Self::new()
    }
}

impl Widget for Card {
    fn build(&self, theme: &Theme) -> Element {
        let shadow = if theme.is_dark {
            Shadow::new(4.0, 4.0, 12.0, Color::rgba(0, 0, 0, 90))
        } else {
            Shadow::new(4.0, 4.0, 12.0, Color::rgba(23, 36, 59, 40))
        };
        let mut style = Style::column()
            .padding(self.padding)
            .radius(self.radius)
            .shadow(shadow);
        if let Some(token) = self.background {
            style = style.background(theme.color(token));
        }
        let mut element = Element::new("card").style(style);
        for child in &self.children {
            element = element.child(child.build(theme));
        }
        element
    }
}

pub fn horizontal_rule(theme: &Theme, opacity: f32) -> Element {
    Element::new("divider")
        .width_full()
        .height(1.0)
        .background(theme.colors.hairline.with_alpha_f32(opacity))
}

pub fn bordered_surface(theme: &Theme, radius: f32) -> Style {
    Style::row()
        .background(theme.colors.inset)
        .radius(radius)
        .border(Border::new(1.0, theme.colors.hairline))
}

pub fn icon_background(theme: &Theme, size: f32, radius: f32) -> Style {
    Style::row()
        .size(size, size)
        .align(Align::Center)
        .justify(Justify::Center)
        .background(theme.colors.icon_bg)
        .radius(radius)
}

pub fn gradient_paint(theme: &Theme, width: f32, height: f32) -> Paint {
    theme.accent_gradient(width, height)
}

// ---------------------------------------------------------------------------
// Form controls
// ---------------------------------------------------------------------------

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

pub struct ListRow {
    title: String,
    subtitle: Option<String>,
    meta: Option<String>,
    selected: bool,
    leading: Option<Box<dyn Widget>>,
    trailing: Option<Box<dyn Widget>>,
    on_click: Option<ClickHandler>,
}

impl ListRow {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            subtitle: None,
            meta: None,
            selected: false,
            leading: None,
            trailing: None,
            on_click: None,
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn meta(mut self, meta: impl Into<String>) -> Self {
        self.meta = Some(meta.into());
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn leading(mut self, widget: impl Widget + 'static) -> Self {
        self.leading = Some(Box::new(widget));
        self
    }

    pub fn trailing(mut self, widget: impl Widget + 'static) -> Self {
        self.trailing = Some(Box::new(widget));
        self
    }

    pub fn on_click(mut self, handler: impl Fn() + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl Widget for ListRow {
    fn build(&self, theme: &Theme) -> Element {
        let mut row = Element::new("list-row")
            .width_full()
            .row()
            .align(Align::Center)
            .gap(13.0)
            .height(64.0)
            .padding_xy(9.0, 9.0)
            .background(theme.colors.inset)
            .radius(18.0);
        if self.selected {
            row = row
                .border(Border::new(1.0, theme.colors.accent.with_alpha(80)))
                .shadow(Shadow::new(
                    0.0,
                    0.0,
                    24.0,
                    theme.colors.accent.with_alpha(45),
                ));
        }
        if let Some(leading) = &self.leading {
            row = row.child(leading.build(theme));
        }
        let mut text = Element::new("list-row-text")
            .column()
            .grow(1.0)
            .min_width(0.0)
            .gap(2.0)
            .child(
                Element::new("list-row-title")
                    .font(
                        TextStyle::new(14.5)
                            .weight(Weight::Bold)
                            .color(theme.colors.text),
                    )
                    .label(self.title.clone())
                    .nowrap(),
            );
        if let Some(subtitle) = &self.subtitle {
            text = text.child(
                Element::new("list-row-subtitle")
                    .font(
                        TextStyle::new(11.5)
                            .weight(Weight::Medium)
                            .color(theme.colors.dim),
                    )
                    .label(subtitle.clone())
                    .nowrap(),
            );
        }
        row = row.child(text);
        if let Some(meta) = &self.meta {
            row = row.child(
                Element::new("list-row-meta")
                    .font(
                        TextStyle::new(12.0)
                            .weight(Weight::Semibold)
                            .color(theme.colors.dim),
                    )
                    .label(meta.clone())
                    .nowrap(),
            );
        }
        if let Some(trailing) = &self.trailing {
            row = row.child(trailing.build(theme));
        }
        let clickable = self.on_click.is_some();
        if let Some(handler) = &self.on_click {
            let handler = Rc::clone(handler);
            row = row.on_click(move || handler());
        }
        // A row that can be clicked must be reachable without a mouse; a plain
        // display row stays out of the tab order rather than being noise.
        let mut row = row.role(Role::ListItem);
        if clickable {
            row = row.focusable(true);
        }
        row
    }
}

pub struct AppBar {
    title: String,
    subtitle: Option<String>,
    status: Option<(String, ColorToken)>,
    leading: Option<Box<dyn Widget>>,
    actions: Vec<Box<dyn Widget>>,
}

impl AppBar {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            subtitle: None,
            status: None,
            leading: None,
            actions: Vec::new(),
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn status(mut self, text: impl Into<String>, token: ColorToken) -> Self {
        self.status = Some((text.into(), token));
        self
    }

    pub fn leading(mut self, widget: impl Widget + 'static) -> Self {
        self.leading = Some(Box::new(widget));
        self
    }

    pub fn action(mut self, widget: impl Widget + 'static) -> Self {
        self.actions.push(Box::new(widget));
        self
    }
}

impl Widget for AppBar {
    fn build(&self, theme: &Theme) -> Element {
        let mut head = Element::new("app-bar-head")
            .width_full()
            .row()
            .align(Align::Center)
            .justify(Justify::Between)
            .gap(12.0);
        let mut left = Element::new("app-bar-left")
            .row()
            .align(Align::Center)
            .gap(10.0)
            .grow(1.0)
            .min_width(0.0);
        if let Some(leading) = &self.leading {
            left = left.child(leading.build(theme));
        }
        left = left.child(
            Element::new("app-bar-title")
                .font(
                    TextStyle::new(20.0)
                        .weight(Weight::Bold)
                        .color(theme.colors.text),
                )
                .label(self.title.clone())
                .nowrap(),
        );
        head = head.child(left);
        if let Some((status, token)) = &self.status {
            head = head.child(
                Element::new("app-bar-status")
                    .row()
                    .align(Align::Center)
                    .height(26.0)
                    .padding_xy(12.0, 0.0)
                    .background(theme.colors.inset)
                    .radius(13.0)
                    .child(
                        Element::new("app-bar-status-text")
                            .font(
                                TextStyle::new(10.0)
                                    .weight(Weight::Bold)
                                    .color(theme.color(*token)),
                            )
                            .label(status.clone())
                            .nowrap(),
                    ),
            );
        }
        for action in &self.actions {
            head = head.child(action.build(theme));
        }
        let mut bar = Element::new("app-bar")
            .width_full()
            .column()
            .gap(4.0)
            .child(head);
        if let Some(subtitle) = &self.subtitle {
            bar = bar.child(
                Element::new("app-bar-subtitle")
                    .font(
                        TextStyle::new(12.0)
                            .weight(Weight::Medium)
                            .color(theme.colors.dim),
                    )
                    .label(subtitle.clone()),
            );
        }
        bar
    }
}

pub struct Toast {
    text: String,
    tone: ColorToken,
}

impl Toast {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            tone: ColorToken::Accent,
        }
    }

    pub fn tone(mut self, tone: ColorToken) -> Self {
        self.tone = tone;
        self
    }
}

impl Widget for Toast {
    fn build(&self, theme: &Theme) -> Element {
        Element::new("toast")
            .row()
            .align(Align::Center)
            .gap(10.0)
            .padding_xy(14.0, 10.0)
            .background(theme.colors.inset)
            .radius(14.0)
            .border(Border::new(1.0, theme.color(self.tone).with_alpha(90)))
            .child(
                Element::new("toast-dot")
                    .size(8.0, 8.0)
                    .radius(999.0)
                    .background(theme.color(self.tone)),
            )
            .child(
                Element::new("toast-text")
                    .font(
                        TextStyle::new(12.5)
                            .weight(Weight::Medium)
                            .color(theme.colors.text),
                    )
                    .label(self.text.clone())
                    .nowrap(),
            )
    }
}

pub struct ProgressBar {
    value: f32,
    height: f32,
}

impl ProgressBar {
    pub fn new(value: f32) -> Self {
        Self {
            value: value.clamp(0.0, 1.0),
            height: 6.0,
        }
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }
}

impl Widget for ProgressBar {
    fn build(&self, theme: &Theme) -> Element {
        Element::new("progress")
            .width_full()
            .height(self.height)
            .radius(self.height * 0.5)
            .background(theme.colors.stroke)
            .child(
                Element::new("progress-fill")
                    .width(Dimension::Percent(self.value * 100.0))
                    .height(self.height)
                    .radius(self.height * 0.5)
                    .background(theme.colors.accent),
            )
    }
}

pub struct Spinner {
    size: f32,
}

impl Spinner {
    pub fn new(size: f32) -> Self {
        Self { size }
    }
}

impl Widget for Spinner {
    fn build(&self, theme: &Theme) -> Element {
        Element::new("spinner")
            .size(self.size, self.size)
            .radius(999.0)
            .border(Border::new(2.0, theme.colors.accent.with_alpha(60)))
            .child(
                Element::new("spinner-arc")
                    .absolute()
                    .left(-2.0)
                    .top(-2.0)
                    .size(self.size, self.size)
                    .radius(999.0)
                    .border(Border::new(2.0, theme.colors.accent)),
            )
    }
}

pub struct Badge {
    text: String,
    tone: ColorToken,
}

impl Badge {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            tone: ColorToken::Accent,
        }
    }

    pub fn tone(mut self, tone: ColorToken) -> Self {
        self.tone = tone;
        self
    }
}

impl Widget for Badge {
    fn build(&self, theme: &Theme) -> Element {
        Element::new("badge")
            .row()
            .align(Align::Center)
            .height(22.0)
            .padding_xy(9.0, 0.0)
            .radius(11.0)
            .background(theme.color(self.tone).with_alpha(24))
            .child(
                Element::new("badge-text")
                    .font(
                        TextStyle::new(10.0)
                            .weight(Weight::Bold)
                            .color(theme.color(self.tone)),
                    )
                    .label(self.text.clone())
                    .nowrap(),
            )
    }
}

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

pub struct SectionLabel {
    text: String,
}

impl SectionLabel {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into() }
    }
}

impl Widget for SectionLabel {
    fn build(&self, theme: &Theme) -> Element {
        Element::new("section-label")
            .width_full()
            .padding_left(4.0)
            .font(
                TextStyle::new(10.0)
                    .weight(Weight::Bold)
                    .letter_spacing(1.6)
                    .color(theme.colors.dim),
            )
            .label(self.text.clone())
    }
}

pub struct ScrollView {
    offset: f32,
    gap: f32,
    padding: EdgeInsets,
    grow: f32,
    height: Option<Dimension>,
    child: Option<Box<dyn Widget>>,
}

impl ScrollView {
    pub fn new() -> Self {
        Self {
            offset: 0.0,
            gap: 0.0,
            padding: EdgeInsets::ZERO,
            grow: 0.0,
            height: None,
            child: None,
        }
    }

    pub fn offset(mut self, offset: f32) -> Self {
        self.offset = offset.max(0.0);
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    pub fn padding(mut self, padding: impl Into<EdgeInsets>) -> Self {
        self.padding = padding.into();
        self
    }

    pub fn grow(mut self, grow: f32) -> Self {
        self.grow = grow;
        self
    }

    pub fn height(mut self, height: impl Into<Dimension>) -> Self {
        self.height = Some(height.into());
        self
    }

    pub fn child(mut self, child: impl Widget + 'static) -> Self {
        self.child = Some(Box::new(child));
        self
    }
}

impl Default for ScrollView {
    fn default() -> Self {
        Self::new()
    }
}

impl Widget for ScrollView {
    fn build(&self, theme: &Theme) -> Element {
        let mut viewport = Element::new("scroll-view")
            .width_full()
            .clip()
            .grow(self.grow);
        if let Some(height) = self.height {
            viewport = viewport.height(height);
        }
        // Scroll is a paint-time offset on the viewport, not a negative `top`
        // on the content. The old form made scrolling a layout input, so one
        // wheel step rewrote every row's rect (ADR-019 measures 16.25 ms per
        // scroll frame for 2 000 rows because of it).
        viewport = viewport.scroll(0.0, self.offset);
        if let Some(child) = &self.child {
            let mut content = Element::new("scroll-content")
                .absolute()
                .left(0.0)
                .right(0.0)
                .top(0.0)
                .column()
                .gap(self.gap)
                .padding(self.padding);
            content = content.child(child.build(theme));
            viewport = viewport.child(content);
        }
        viewport
    }
}

// ---------------------------------------------------------------------------
// Layout/composite catalog: Grid, List, BottomNav, Dialog.
// ---------------------------------------------------------------------------

pub struct Grid {
    columns: usize,
    gap: f32,
    row_gap: f32,
    padding: EdgeInsets,
    children: Vec<Box<dyn Widget>>,
}

impl Grid {
    pub fn new(columns: usize) -> Self {
        Self {
            columns: columns.max(1),
            gap: 8.0,
            row_gap: 8.0,
            padding: EdgeInsets::ZERO,
            children: Vec::new(),
        }
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self.row_gap = gap;
        self
    }

    pub fn row_gap(mut self, gap: f32) -> Self {
        self.row_gap = gap;
        self
    }

    pub fn padding(mut self, padding: impl Into<EdgeInsets>) -> Self {
        self.padding = padding.into();
        self
    }

    pub fn child(mut self, child: impl Widget + 'static) -> Self {
        self.children.push(Box::new(child));
        self
    }
}

impl Widget for Grid {
    fn build(&self, theme: &Theme) -> Element {
        let mut grid = Element::new("grid")
            .width_full()
            .column()
            .gap(self.row_gap)
            .padding(self.padding);
        for chunk in self.children.chunks(self.columns) {
            let mut row = Element::new("grid-row")
                .width_full()
                .row()
                .gap(self.gap)
                .align(Align::Stretch);
            for child in chunk {
                row = row.child(
                    Element::new("grid-cell")
                        .grow(1.0)
                        .min_width(0.0)
                        .child(child.build(theme)),
                );
            }
            for _ in chunk.len()..self.columns {
                row = row.child(Element::new("grid-cell").grow(1.0));
            }
            grid = grid.child(row);
        }
        grid
    }
}

pub struct List {
    gap: f32,
    children: Vec<ListItem>,
}

struct ListItem {
    key: Option<u64>,
    widget: Box<dyn Widget>,
}

impl List {
    pub fn new() -> Self {
        Self {
            gap: 7.0,
            children: Vec::new(),
        }
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    /// An unkeyed row: identity falls back to position, so reordering the
    /// data moves the row's state with it. Prefer [`List::rows`] for anything
    /// that can be sorted, filtered or paged.
    pub fn child(mut self, child: impl Widget + 'static) -> Self {
        self.children.push(ListItem {
            key: None,
            widget: Box::new(child),
        });
        self
    }

    /// One row per item, each carrying a stable key.
    ///
    /// The key is what lets `UiTree::sync` keep the node — and with it focus,
    /// scroll and later the caret — when rows move around.
    pub fn rows<T, K, W>(data: &[T], key: impl Fn(&T) -> K, row: impl Fn(&T) -> W) -> Self
    where
        K: Into<gost_core::WidgetKey>,
        W: Widget + 'static,
    {
        let mut list = Self::new();
        for item in data {
            list = list.keyed(key(item).into().0, row(item));
        }
        list
    }

    fn keyed(mut self, key: u64, widget: impl Widget + 'static) -> Self {
        self.children.push(ListItem {
            key: Some(key),
            widget: Box::new(widget),
        });
        self
    }
}

impl Default for List {
    fn default() -> Self {
        Self::new()
    }
}

impl Widget for List {
    fn build(&self, theme: &Theme) -> Element {
        let mut list = Element::new("list").width_full().column().gap(self.gap);
        for item in &self.children {
            let element = item.widget.build(theme);
            list = list.child(match item.key {
                Some(key) => element.key(key),
                None => element,
            });
        }
        list
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NavKind {
    #[default]
    Ios,
    Android,
}

pub struct NavItem {
    label: String,
    icon: Element,
}

impl NavItem {
    pub fn new(label: impl Into<String>, icon: Element) -> Self {
        Self {
            label: label.into(),
            icon,
        }
    }
}

pub struct BottomNav {
    items: Vec<NavItem>,
    active: usize,
    kind: NavKind,
    on_select: Option<Rc<dyn Fn(usize)>>,
}

impl BottomNav {
    pub fn new(items: Vec<NavItem>) -> Self {
        Self {
            items,
            active: 0,
            kind: NavKind::Ios,
            on_select: None,
        }
    }

    pub fn active(mut self, index: usize) -> Self {
        self.active = index;
        self
    }

    pub fn kind(mut self, kind: NavKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn on_select(mut self, handler: impl Fn(usize) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl Widget for BottomNav {
    fn build(&self, theme: &Theme) -> Element {
        let android = self.kind == NavKind::Android;
        let mut nav = Element::new(if android { "android-nav" } else { "nav" })
            .width_full()
            .height(if android { 92.0 } else { 96.0 })
            .background(theme.colors.widget)
            .radius(Corners {
                top_left: 24.0,
                top_right: 24.0,
                bottom_right: 0.0,
                bottom_left: 0.0,
            })
            .row()
            .align(Align::Start)
            .justify(Justify::Around)
            .padding_top(8.0);
        for (index, item) in self.items.iter().enumerate() {
            let active = index == self.active;
            let color = if active {
                theme.colors.accent
            } else {
                theme.colors.dim
            };
            let mut icon_wrap = if android {
                let mut pill = Element::new("android-nav-pill")
                    .size(58.0, 30.0)
                    .radius(15.0)
                    .align(Align::Center)
                    .justify(Justify::Center)
                    .child(item.icon.clone());
                if active {
                    pill = pill.background(theme.colors.accent.with_alpha(28));
                }
                pill
            } else {
                item.icon.clone()
            };
            let mut item_el = Element::new("nav-item")
                .grow(1.0)
                .column()
                .align(Align::Center)
                .gap(3.0)
                .padding_top(if android { 2.0 } else { 6.0 })
                .padding_bottom(2.0)
                .child(std::mem::replace(
                    &mut icon_wrap,
                    Element::new("nav-icon-placeholder"),
                ))
                .child(
                    Element::new("nav-label")
                        .font(TextStyle::new(10.0).weight(Weight::Semibold).color(color))
                        .label(item.label.clone())
                        .nowrap(),
                );
            if let Some(handler) = &self.on_select {
                let handler = Rc::clone(handler);
                item_el = item_el.on_click(move || handler(index));
            }
            nav = nav.child(item_el);
        }
        nav
    }
}

pub struct Dialog {
    title: String,
    subtitle: Option<String>,
    width: f32,
    children: Vec<Box<dyn Widget>>,
    actions: Vec<Box<dyn Widget>>,
}

impl Dialog {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            subtitle: None,
            width: 355.0,
            children: Vec::new(),
            actions: Vec::new(),
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn child(mut self, child: impl Widget + 'static) -> Self {
        self.children.push(Box::new(child));
        self
    }

    pub fn action(mut self, action: impl Widget + 'static) -> Self {
        self.actions.push(Box::new(action));
        self
    }
}

impl Widget for Dialog {
    fn build(&self, theme: &Theme) -> Element {
        let mut dialog = Element::new("dialog")
            // Two things a modal must say about itself: what it is (role, for
            // assistive technology) and that it owns the keyboard (scope).
            // Without the scope Tab walks straight out into the screen behind,
            // which is a picture of a modal rather than a modal.
            .role(Role::Dialog)
            .focus_scope(true)
            .width(self.width)
            .column()
            .gap(0.0)
            .padding(22.0)
            .background(theme.colors.bg)
            .radius(24.0)
            .shadow(Shadow::new(0.0, 30.0, 80.0, Color::rgba(0, 0, 0, 128)))
            .child(
                Element::new("dialog-title")
                    .font(
                        TextStyle::new(17.0)
                            .weight(Weight::Bold)
                            .color(theme.colors.text),
                    )
                    .label(self.title.clone())
                    .nowrap(),
            );
        if let Some(subtitle) = &self.subtitle {
            dialog = dialog.child(
                Element::new("dialog-sub")
                    .padding_top(6.0)
                    .padding_bottom(18.0)
                    .font(
                        TextStyle::new(12.5)
                            .weight(Weight::Medium)
                            .color(theme.colors.dim),
                    )
                    .label(subtitle.clone()),
            );
        }
        for child in &self.children {
            dialog = dialog.child(child.build(theme));
        }
        if !self.actions.is_empty() {
            let mut actions = Element::new("dialog-actions")
                .width_full()
                .row()
                .gap(8.0)
                .padding_top(18.0);
            for action in &self.actions {
                actions = actions.child(action.build(theme));
            }
            dialog = dialog.child(actions);
        }
        dialog
    }
}

pub use icons::IconKind;

pub struct Icon {
    kind: icons::IconKind,
    width: f32,
    height: f32,
    color: Option<Color>,
}

impl Icon {
    pub fn new(kind: icons::IconKind) -> Self {
        let def = icons::def(kind);
        Self {
            kind,
            width: def.width,
            height: def.height,
            color: None,
        }
    }

    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.width = width;
        self.height = height;
        self
    }

    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }
}

impl Widget for Icon {
    fn build(&self, theme: &Theme) -> Element {
        Element::new("icon")
            .size(self.width, self.height)
            .min_width(self.width)
            .min_height(self.height)
            .color(self.color.unwrap_or(theme.colors.accent))
            .icon(icons::data(self.kind).clone())
    }
}
