//! Fills, borders and shadows.

use crate::color::Color;
use crate::geometry::{Point, Rect};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GradientStop {
    pub offset: f32,
    pub color: Color,
}

impl GradientStop {
    pub const fn new(offset: f32, color: Color) -> Self {
        Self { offset, color }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Gradient {
    Linear {
        start: Point,
        end: Point,
        stops: Vec<GradientStop>,
    },
    Radial {
        center: Point,
        radius: f32,
        stops: Vec<GradientStop>,
    },
    Sweep {
        center: Point,
        start_angle: f32,
        end_angle: f32,
        stops: Vec<GradientStop>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    Solid(Color),
    Gradient(Gradient),
}

impl Paint {
    pub fn solid(color: Color) -> Self {
        Self::Solid(color)
    }

    pub fn linear(start: Point, end: Point, stops: Vec<GradientStop>) -> Self {
        Self::Gradient(Gradient::Linear { start, end, stops })
    }

    pub fn radial(center: Point, radius: f32, stops: Vec<GradientStop>) -> Self {
        Self::Gradient(Gradient::Radial {
            center,
            radius,
            stops,
        })
    }

    pub fn sweep(
        center: Point,
        start_angle: f32,
        end_angle: f32,
        stops: Vec<GradientStop>,
    ) -> Self {
        Self::Gradient(Gradient::Sweep {
            center,
            start_angle,
            end_angle,
            stops,
        })
    }

    pub fn with_alpha(&self, alpha: f32) -> Self {
        let apply = |c: Color| c.with_alpha_f32(f32::from(c.a) / 255.0 * alpha);
        match self {
            Self::Solid(color) => Self::Solid(apply(*color)),
            Self::Gradient(Gradient::Linear { start, end, stops }) => {
                Self::Gradient(Gradient::Linear {
                    start: *start,
                    end: *end,
                    stops: stops
                        .iter()
                        .map(|s| GradientStop::new(s.offset, apply(s.color)))
                        .collect(),
                })
            }
            Self::Gradient(Gradient::Radial {
                center,
                radius,
                stops,
            }) => Self::Gradient(Gradient::Radial {
                center: *center,
                radius: *radius,
                stops: stops
                    .iter()
                    .map(|s| GradientStop::new(s.offset, apply(s.color)))
                    .collect(),
            }),
            Self::Gradient(Gradient::Sweep {
                center,
                start_angle,
                end_angle,
                stops,
            }) => Self::Gradient(Gradient::Sweep {
                center: *center,
                start_angle: *start_angle,
                end_angle: *end_angle,
                stops: stops
                    .iter()
                    .map(|s| GradientStop::new(s.offset, apply(s.color)))
                    .collect(),
            }),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Border {
    pub width: f32,
    pub color: Color,
}

impl Border {
    pub const fn new(width: f32, color: Color) -> Self {
        Self { width, color }
    }

    /// Scales the width with a paint-time transform; the colour is unaffected.
    #[must_use]
    pub fn scaled(self, factor: f32) -> Self {
        Self::new(self.width * factor, self.color)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub offset_x: f32,
    pub offset_y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Color,
}

impl Shadow {
    /// Scales the geometry with a paint-time transform. A shadow that does not
    /// scale turns into a hard edge at 2x and a smear at 0.5x.
    #[must_use]
    pub fn scaled(self, factor: f32) -> Self {
        Self {
            offset_x: self.offset_x * factor,
            offset_y: self.offset_y * factor,
            blur: self.blur * factor,
            spread: self.spread * factor,
            color: self.color,
        }
    }

    pub const fn new(offset_x: f32, offset_y: f32, blur: f32, color: Color) -> Self {
        Self {
            offset_x,
            offset_y,
            blur,
            spread: 0.0,
            color,
        }
    }

    pub const fn with_spread(mut self, spread: f32) -> Self {
        self.spread = spread;
        self
    }
}

// --- paint-time transform: the layout -> painted map shared by the scene,
// hit-testing and the accessibility rects (ADR-031). Lives beside the paint
// types because it produces exactly those types at painted sizes. ---

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaintTransform {
    /// Uniform scale. Always positive: a zero factor would make hit-testing
    /// divide by zero, and a negative one mirrors (a different feature).
    pub factor: f32,
    /// Translation in painted space.
    pub offset: Point,
}

impl Default for PaintTransform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl PaintTransform {
    pub const IDENTITY: Self = Self {
        factor: 1.0,
        offset: Point::ZERO,
    };

    /// Applies the transform to a rectangle, scaling its size with its position.
    #[must_use]
    pub fn apply(self, rect: Rect) -> Rect {
        Rect::new(
            self.factor * rect.x + self.offset.x,
            self.factor * rect.y + self.offset.y,
            self.factor * rect.width,
            self.factor * rect.height,
        )
    }

    /// Applies the transform to a point.
    #[must_use]
    pub fn apply_point(self, point: Point) -> Point {
        Point::new(
            self.factor * point.x + self.offset.x,
            self.factor * point.y + self.offset.y,
        )
    }

    /// Applies the transform to a length (a radius, a border width, a blur).
    #[must_use]
    pub fn length(self, value: f32) -> f32 {
        self.factor * value
    }

    /// The transform for a node's own box and its subtree, given its layout
    /// rect and its own `translate`/`scale`.
    ///
    /// Two rules, both checked by tests that failed before they were right:
    ///
    /// * the **translate applies in layout space** — a 5 px translate inside a
    ///   2x container moves 10 painted px, exactly like the node's layout
    ///   position does. Adding it in painted space instead would make a
    ///   sliding panel move at half speed on a scaled screen;
    /// * the **scale is about the node's translated top-left corner** — the
    ///   corner does not move when the factor changes, so "grow from where you
    ///   are" means what it says. That is the `(1 - scale) * factor * corner`
    ///   term.
    #[must_use]
    pub fn node(self, rect: Rect, translate: Point, scale: f32) -> Self {
        let scale = if scale > 0.0 { scale } else { 1.0 };
        Self {
            factor: self.factor * scale,
            offset: Point::new(
                self.offset.x + self.factor * translate.x + (1.0 - scale) * self.factor * rect.x,
                self.offset.y + self.factor * translate.y + (1.0 - scale) * self.factor * rect.y,
            ),
        }
    }

    /// The transform children see: their layout rects are shifted by the
    /// parent's scroll *before* the parent's transform applies, so scrolling
    /// inside a scaled container moves a scaled distance.
    #[must_use]
    pub fn scrolled(self, scroll: Point) -> Self {
        Self {
            factor: self.factor,
            offset: Point::new(
                self.offset.x - self.factor * scroll.x,
                self.offset.y - self.factor * scroll.y,
            ),
        }
    }
}
