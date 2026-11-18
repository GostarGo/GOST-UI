//! Fills, borders and shadows.

use crate::color::Color;
use crate::geometry::Point;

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
