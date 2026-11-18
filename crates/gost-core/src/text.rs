//! Text measurement contract used by layout and implemented by `gost-text`.

use crate::geometry::Size;
use crate::style::TextStyle;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MeasuredText {
    pub size: Size,
    pub lines: usize,
}

pub trait TextMeasurer {
    /// Measures a text block, wrapping at `max_width` when it is finite.
    fn measure(&self, text: &str, style: &TextStyle, max_width: Option<f32>) -> MeasuredText;
}
