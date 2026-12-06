//! Core retained tree, typed style and Taffy layout for GOST UI 2.0.

#![forbid(unsafe_code)]

pub mod color;
pub mod element;
pub mod event;
pub mod geometry;
pub mod image;
pub mod key;
pub mod layout;
pub mod node;
pub mod paint;
pub mod path;
pub mod stats;
pub mod style;
pub mod text;
pub mod theme;

pub use color::Color;
pub use element::{Element, RegionBinding, Role, StateProbe, TextContent, VirtualSpec};
pub use event::{EventFlow, InputEvent, Key, Modifiers, PointerButton, PointerInfo, UiEvent};
pub use geometry::{
    Corners, Dimension, EdgeInsets, EdgeInsetsAuto, LengthPercentage, LengthPercentageAuto, Point,
    Rect, Size,
};
pub use key::WidgetKey;
pub use layout::{LayoutCounts, LayoutEngine, LayoutError};
pub use node::{NodeFlags, NodeId, SyncReport, UiNode, UiTree};
pub use paint::{Border, Gradient, GradientStop, Paint, PaintTransform, Shadow};
pub use path::{IconData, IconDef, IconShape, IconShapeDef, PathCommand, PathData, ShapeSource};
pub use stats::FrameStats;
pub use style::{
    Align, Display, FlexDirection, Justify, Position, Style, TextAlign, TextStyle, Weight,
};
pub use text::{MeasuredText, TextMeasurer};
pub use theme::{ColorToken, Colors, Radii, Spacing, Theme, Typography};
