//! Typed widget style. There is deliberately no CSS string parsing in GOST UI.

use crate::color::Color;
use crate::geometry::{Corners, Dimension, EdgeInsets, EdgeInsetsAuto};
use crate::paint::{Border, Paint, Shadow};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Display {
    #[default]
    Flex,
    Grid,
    None,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlexDirection {
    #[default]
    Row,
    Column,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
    #[default]
    Stretch,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Justify {
    #[default]
    Start,
    Center,
    End,
    Between,
    Around,
    Evenly,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Position {
    #[default]
    Relative,
    Absolute,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Weight {
    Regular,
    #[default]
    Medium,
    Semibold,
    Bold,
    Extrabold,
}

impl Weight {
    pub const fn number(self) -> u16 {
        match self {
            Self::Regular => 400,
            Self::Medium => 500,
            Self::Semibold => 600,
            Self::Bold => 700,
            Self::Extrabold => 800,
        }
    }

    pub const fn from_number(value: u16) -> Self {
        match value {
            0..=449 => Self::Regular,
            450..=549 => Self::Medium,
            550..=649 => Self::Semibold,
            650..=749 => Self::Bold,
            _ => Self::Extrabold,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextStyle {
    pub size: f32,
    pub weight: Weight,
    /// `None` means "use the theme foreground".
    pub color: Option<Color>,
    pub line_height: Option<f32>,
    pub letter_spacing: f32,
    pub align: TextAlign,
    pub max_lines: Option<usize>,
    pub ellipsis: bool,
    pub nowrap: bool,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            size: 13.0,
            weight: Weight::Medium,
            color: None,
            line_height: None,
            letter_spacing: 0.0,
            align: TextAlign::Left,
            max_lines: None,
            ellipsis: false,
            nowrap: false,
        }
    }
}

impl TextStyle {
    /// Scales the metrics with a paint-time transform. The size must scale, or
    /// scaled text is drawn at the old size inside a bigger box.
    #[must_use]
    pub fn scaled(mut self, factor: f32) -> Self {
        self.size *= factor;
        self.line_height = self.line_height.map(|height| height * factor);
        self.letter_spacing *= factor;
        self
    }

    pub fn new(size: f32) -> Self {
        Self {
            size,
            ..Self::default()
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

    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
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

    pub fn align(mut self, align: TextAlign) -> Self {
        self.align = align;
        self
    }

    pub fn max_lines(mut self, lines: usize) -> Self {
        self.max_lines = Some(lines);
        self
    }

    pub fn ellipsis(mut self, ellipsis: bool) -> Self {
        self.ellipsis = ellipsis;
        self
    }

    pub fn nowrap(mut self, nowrap: bool) -> Self {
        self.nowrap = nowrap;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GridTrack {
    Fr(f32),
    Px(f32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub display: Display,
    pub direction: FlexDirection,
    pub align_items: Align,
    pub justify_content: Justify,
    pub gap: f32,
    pub grid_columns: Vec<GridTrack>,
    pub padding: EdgeInsets,
    pub margin: EdgeInsets,
    pub margin_left_auto: bool,
    pub margin_right_auto: bool,
    pub margin_top_auto: bool,
    pub margin_bottom_auto: bool,
    pub width: Dimension,
    pub height: Dimension,
    pub min_width: Dimension,
    pub min_height: Dimension,
    pub max_width: Dimension,
    pub max_height: Dimension,
    pub flex_grow: f32,
    pub flex_shrink: f32,
    pub flex_basis: Dimension,
    pub aspect_ratio: Option<f32>,
    pub wrap: bool,
    pub position: Position,
    pub inset: EdgeInsetsAuto,
    pub background: Option<Paint>,
    pub color: Option<Color>,
    pub radius: Corners,
    pub border: Option<Border>,
    pub shadows: Vec<Shadow>,
    pub opacity: f32,
    pub clip: bool,
    pub font: TextStyle,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            display: Display::Flex,
            direction: FlexDirection::Row,
            align_items: Align::Stretch,
            justify_content: Justify::Start,
            gap: 0.0,
            grid_columns: Vec::new(),
            padding: EdgeInsets::ZERO,
            margin: EdgeInsets::ZERO,
            margin_left_auto: false,
            margin_right_auto: false,
            margin_top_auto: false,
            margin_bottom_auto: false,
            width: Dimension::Auto,
            height: Dimension::Auto,
            min_width: Dimension::Auto,
            min_height: Dimension::Auto,
            max_width: Dimension::Auto,
            max_height: Dimension::Auto,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            flex_basis: Dimension::Auto,
            aspect_ratio: None,
            wrap: false,
            position: Position::Relative,
            inset: EdgeInsetsAuto::ZERO,
            background: None,
            color: None,
            radius: Corners::ZERO,
            border: None,
            shadows: Vec::new(),
            opacity: 1.0,
            clip: false,
            font: TextStyle::default(),
        }
    }
}

impl Style {
    pub fn row() -> Self {
        Self {
            direction: FlexDirection::Row,
            ..Self::default()
        }
    }

    pub fn column() -> Self {
        Self {
            direction: FlexDirection::Column,
            ..Self::default()
        }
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

    pub fn padding_top(mut self, top: f32) -> Self {
        self.padding.top = top;
        self
    }

    pub fn padding_bottom(mut self, bottom: f32) -> Self {
        self.padding.bottom = bottom;
        self
    }

    pub fn padding_left(mut self, left: f32) -> Self {
        self.padding.left = left;
        self
    }

    pub fn padding_right(mut self, right: f32) -> Self {
        self.padding.right = right;
        self
    }

    pub fn margin(mut self, margin: impl Into<EdgeInsets>) -> Self {
        self.margin = margin.into();
        self
    }

    pub fn width(mut self, width: impl Into<Dimension>) -> Self {
        self.width = width.into();
        self
    }

    pub fn width_full(self) -> Self {
        self.width(Dimension::Percent(100.0))
    }

    pub fn height(mut self, height: impl Into<Dimension>) -> Self {
        self.height = height.into();
        self
    }

    pub fn size(mut self, width: impl Into<Dimension>, height: impl Into<Dimension>) -> Self {
        self.width = width.into();
        self.height = height.into();
        self
    }

    pub fn grow(mut self, grow: f32) -> Self {
        self.flex_grow = grow;
        self
    }

    pub fn min_width(mut self, width: impl Into<Dimension>) -> Self {
        self.min_width = width.into();
        self
    }

    pub fn min_height(mut self, height: impl Into<Dimension>) -> Self {
        self.min_height = height.into();
        self
    }

    pub fn max_width(mut self, width: impl Into<Dimension>) -> Self {
        self.max_width = width.into();
        self
    }

    pub fn max_height(mut self, height: impl Into<Dimension>) -> Self {
        self.max_height = height.into();
        self
    }

    pub fn align(mut self, align: Align) -> Self {
        self.align_items = align;
        self
    }

    pub fn justify(mut self, justify: Justify) -> Self {
        self.justify_content = justify;
        self
    }

    pub fn wrap(mut self) -> Self {
        self.wrap = true;
        self
    }

    pub fn position(mut self, position: Position) -> Self {
        self.position = position;
        self
    }

    pub fn absolute(mut self) -> Self {
        self.position = Position::Absolute;
        self
    }

    pub fn inset(mut self, inset: impl Into<EdgeInsetsAuto>) -> Self {
        self.inset = inset.into();
        self
    }

    pub fn background(mut self, paint: impl Into<Paint>) -> Self {
        self.background = Some(paint.into());
        self
    }

    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    pub fn radius(mut self, radius: impl Into<Corners>) -> Self {
        self.radius = radius.into();
        self
    }

    /// Flex base size. `Dimension::Length(0.0)` is the CSS `flex: <grow> 1 0`
    /// form: children then share the free space by `grow` alone, independent
    /// of their text.
    pub fn flex_basis(mut self, basis: impl Into<Dimension>) -> Self {
        self.flex_basis = basis.into();
        self
    }

    pub fn border(mut self, border: Border) -> Self {
        self.border = Some(border);
        self
    }

    pub fn shadow(mut self, shadow: Shadow) -> Self {
        self.shadows.push(shadow);
        self
    }

    pub fn shadows(mut self, shadows: impl IntoIterator<Item = Shadow>) -> Self {
        self.shadows.extend(shadows);
        self
    }

    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity.clamp(0.0, 1.0);
        self
    }

    pub fn clip(mut self, clip: bool) -> Self {
        self.clip = clip;
        self
    }

    pub fn font(mut self, font: TextStyle) -> Self {
        self.font = font;
        self
    }

    pub fn display(mut self, display: Display) -> Self {
        self.display = display;
        self
    }
}

impl From<Color> for Paint {
    fn from(color: Color) -> Self {
        Self::Solid(color)
    }
}
