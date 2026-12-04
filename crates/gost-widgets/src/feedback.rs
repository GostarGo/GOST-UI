//! feedback widgets: split from lib.rs by cohesion (see lib.rs).

#![forbid(unsafe_code)]

use gost_core::{Align, Border, ColorToken, Dimension, Element, TextStyle, Theme, Weight};

use crate::Widget;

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
                    .radius(theme.radii.full)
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
            .radius(theme.radii.full)
            .border(Border::new(2.0, theme.colors.accent.with_alpha(60)))
            .child(
                Element::new("spinner-arc")
                    .absolute()
                    .left(-2.0)
                    .top(-2.0)
                    .size(self.size, self.size)
                    .radius(theme.radii.full)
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
                        TextStyle::new(theme.typography.caption)
                            .weight(Weight::Bold)
                            .color(theme.color(self.tone)),
                    )
                    .label(self.text.clone())
                    .nowrap(),
            )
    }
}
