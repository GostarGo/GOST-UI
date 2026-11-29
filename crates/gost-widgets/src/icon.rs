//! icon widgets: split from lib.rs by cohesion (see lib.rs).

#![forbid(unsafe_code)]

use gost_core::{Color, Element, Theme};

use crate::Widget;

pub struct Icon {
    kind: crate::icons::IconKind,
    width: f32,
    height: f32,
    color: Option<Color>,
}

impl Icon {
    pub fn new(kind: crate::icons::IconKind) -> Self {
        let def = crate::icons::def(kind);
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
            .icon(crate::icons::data(self.kind).clone())
    }
}
