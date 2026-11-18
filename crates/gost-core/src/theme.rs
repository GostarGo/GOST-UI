//! Design tokens. Widgets never store raw hex values; they resolve tokens here.

use crate::color::Color;
use crate::geometry::Point;
use crate::paint::{GradientStop, Paint};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorToken {
    Bg,
    Widget,
    Inset,
    Stroke,
    Text,
    Dim,
    Accent,
    Success,
    SuccessValue,
    Danger,
    IconBg,
    Hairline,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Colors {
    pub bg: Color,
    pub widget: Color,
    pub inset: Color,
    pub stroke: Color,
    pub text: Color,
    pub dim: Color,
    pub accent: Color,
    pub green: Color,
    pub green_val: Color,
    pub danger: Color,
    pub icon_bg: Color,
    pub hairline: Color,
    pub gradient_start: Color,
    pub gradient_end: Color,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spacing {
    pub xs: f32,
    pub sm: f32,
    pub md: f32,
    pub lg: f32,
    pub xl: f32,
    pub xxl: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Radii {
    pub sm: f32,
    pub md: f32,
    pub lg: f32,
    pub xl: f32,
    pub phone: f32,
    pub full: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Typography {
    pub caption: f32,
    pub body: f32,
    pub body_lg: f32,
    pub title: f32,
    pub headline: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub colors: Colors,
    pub spacing: Spacing,
    pub radii: Radii,
    pub typography: Typography,
    pub is_dark: bool,
}

impl Default for Theme {
    fn default() -> Self {
        Self::dark()
    }
}

impl Theme {
    pub fn dark() -> Self {
        Self {
            colors: Colors {
                bg: Color::hex(0x252330),
                widget: Color::hex(0x454254),
                inset: Color::hex(0x3B3A4A),
                stroke: Color::hex(0x575669),
                text: Color::hex(0xF5F9F8),
                dim: Color::hex(0xC3C0CE),
                accent: Color::hex(0xC5A1FF),
                green: Color::hex(0x27C840),
                green_val: Color::hex(0x12866D),
                danger: Color::hex(0xFF625A),
                icon_bg: Color::hex(0x575669),
                hairline: Color::rgba(255, 255, 255, 15),
                gradient_start: Color::hex(0x12866D),
                gradient_end: Color::hex(0x7E24FD),
            },
            spacing: Spacing {
                xs: 4.0,
                sm: 8.0,
                md: 12.0,
                lg: 16.0,
                xl: 24.0,
                xxl: 32.0,
            },
            radii: Radii {
                sm: 8.0,
                md: 12.0,
                lg: 18.0,
                xl: 24.0,
                phone: 40.0,
                full: 999.0,
            },
            typography: Typography {
                caption: 10.0,
                body: 13.0,
                body_lg: 15.0,
                title: 20.0,
                headline: 26.0,
            },
            is_dark: true,
        }
    }

    pub fn light() -> Self {
        Self {
            colors: Colors {
                bg: Color::hex(0xEDECEA),
                widget: Color::hex(0xE6E3DD),
                inset: Color::hex(0xDCDCDA),
                stroke: Color::hex(0xB9B6C1),
                text: Color::hex(0x17243B),
                dim: Color::hex(0x536174),
                accent: Color::hex(0x7E24FD),
                green: Color::hex(0x12866D),
                green_val: Color::hex(0x12866D),
                danger: Color::hex(0xFF625A),
                icon_bg: Color::hex(0xDBD9D4),
                hairline: Color::rgba(23, 36, 59, 20),
                gradient_start: Color::hex(0x12866D),
                gradient_end: Color::hex(0x7E24FD),
            },
            ..Self::dark()
        }
        .with_is_dark(false)
    }

    fn with_is_dark(mut self, is_dark: bool) -> Self {
        self.is_dark = is_dark;
        self
    }

    pub fn mix(from: &Self, to: &Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let c = |a: Color, b: Color| a.lerp(b, t);
        Self {
            colors: Colors {
                bg: c(from.colors.bg, to.colors.bg),
                widget: c(from.colors.widget, to.colors.widget),
                inset: c(from.colors.inset, to.colors.inset),
                stroke: c(from.colors.stroke, to.colors.stroke),
                text: c(from.colors.text, to.colors.text),
                dim: c(from.colors.dim, to.colors.dim),
                accent: c(from.colors.accent, to.colors.accent),
                green: c(from.colors.green, to.colors.green),
                green_val: c(from.colors.green_val, to.colors.green_val),
                danger: c(from.colors.danger, to.colors.danger),
                icon_bg: c(from.colors.icon_bg, to.colors.icon_bg),
                hairline: c(from.colors.hairline, to.colors.hairline),
                gradient_start: c(from.colors.gradient_start, to.colors.gradient_start),
                gradient_end: c(from.colors.gradient_end, to.colors.gradient_end),
            },
            spacing: from.spacing,
            radii: from.radii,
            typography: from.typography,
            is_dark: if t < 0.5 { from.is_dark } else { to.is_dark },
        }
    }

    pub fn color(&self, token: ColorToken) -> Color {
        match token {
            ColorToken::Bg => self.colors.bg,
            ColorToken::Widget => self.colors.widget,
            ColorToken::Inset => self.colors.inset,
            ColorToken::Stroke => self.colors.stroke,
            ColorToken::Text => self.colors.text,
            ColorToken::Dim => self.colors.dim,
            ColorToken::Accent => self.colors.accent,
            ColorToken::Success => self.colors.green,
            ColorToken::SuccessValue => self.colors.green_val,
            ColorToken::Danger => self.colors.danger,
            ColorToken::IconBg => self.colors.icon_bg,
            ColorToken::Hairline => self.colors.hairline,
        }
    }

    /// Accent gradient used by the power button and the app mark.
    pub fn logo_gradient(&self, width: f32, height: f32) -> Paint {
        Paint::linear(
            Point::new(width * 0.2236, height * 0.1812),
            Point::new(width * 0.7888, height * 0.8209),
            vec![
                GradientStop::new(0.0, Color::hex(0x7E24FD)),
                GradientStop::new(0.518, Color::hex(0x428FB0)),
                GradientStop::new(1.0, Color::hex(0x12866D)),
            ],
        )
    }

    pub fn accent_gradient(&self, width: f32, height: f32) -> Paint {
        Paint::linear(
            Point::new(0.0, 0.0),
            Point::new(width, height),
            vec![
                GradientStop::new(0.0, self.colors.gradient_start),
                GradientStop::new(1.0, self.colors.gradient_end),
            ],
        )
    }
}
