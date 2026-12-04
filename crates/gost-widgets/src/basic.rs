//! basic widgets: split from lib.rs by cohesion (see lib.rs).

#![forbid(unsafe_code)]

use std::rc::Rc;

use gost_core::{
    Align, Color, ColorToken, EdgeInsets, Element, Justify, Role, Shadow, Style, TextAlign,
    TextStyle, Theme, Weight,
};

use crate::ClickHandler;
use crate::Widget;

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
        let text = TextStyle::new(theme.typography.body)
            .weight(Weight::Semibold)
            .color(foreground);
        let mut element = Element::new("button")
            .style(
                Style::row()
                    .height(self.height)
                    .padding_xy(15.0, 0.0)
                    .align(Align::Center)
                    .justify(Justify::Center)
                    .gap(theme.spacing.sm)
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

// ---------------------------------------------------------------------------
// Form controls
// ---------------------------------------------------------------------------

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
                TextStyle::new(theme.typography.caption)
                    .weight(Weight::Bold)
                    .letter_spacing(1.6)
                    .color(theme.colors.dim),
            )
            .label(self.text.clone())
    }
}
