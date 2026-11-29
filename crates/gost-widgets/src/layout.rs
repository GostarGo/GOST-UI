//! layout widgets: split from lib.rs by cohesion (see lib.rs).

#![forbid(unsafe_code)]

use gost_core::{
    Align, ColorToken, Corners, Dimension, EdgeInsets, Element, Justify, Style, Theme,
};

use crate::Widget;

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
