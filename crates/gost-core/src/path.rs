//! SVG-path subset and vector icon data.

use std::sync::OnceLock;

use crate::color::Color;
use crate::geometry::{Point, Size};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathCommand {
    MoveTo(Point),
    LineTo(Point),
    QuadTo(Point, Point),
    CubicTo(Point, Point, Point),
    Close,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PathData {
    pub commands: Vec<PathCommand>,
}

impl PathData {
    pub fn parse_svg(source: &str) -> Option<Self> {
        let mut parser = Parser::new(source);
        let mut commands = Vec::new();
        let mut cursor = Point::ZERO;
        let mut start = Point::ZERO;
        let mut last_control: Option<Point> = None;
        let mut last_command = '\0';
        let mut last_quad: Option<Point> = None;

        loop {
            parser.skip_separators();
            if parser.eof() {
                break;
            }
            let command = if parser.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
                parser.next()?
            } else {
                last_command
            };
            if command.is_ascii_alphabetic() {
                last_command = command;
            }
            let relative = command.is_ascii_lowercase();
            let upper = command.to_ascii_uppercase();
            let read_point = |parser: &mut Parser| -> Option<Point> {
                let x = parser.number()?;
                let y = parser.number()?;
                Some(Point::new(x, y))
            };
            match upper {
                'M' => {
                    let point = read_point(&mut parser)?;
                    cursor = if relative { cursor + point } else { point };
                    start = cursor;
                    commands.push(PathCommand::MoveTo(cursor));
                    last_control = None;
                    last_quad = None;
                    // Implicit lineto for subsequent pairs.
                    last_command = if relative { 'l' } else { 'L' };
                }
                'L' => {
                    let point = read_point(&mut parser)?;
                    cursor = if relative { cursor + point } else { point };
                    commands.push(PathCommand::LineTo(cursor));
                    last_control = None;
                    last_quad = None;
                }
                'H' => {
                    let x = parser.number()?;
                    let point = Point::new(if relative { cursor.x + x } else { x }, cursor.y);
                    cursor = point;
                    commands.push(PathCommand::LineTo(cursor));
                    last_control = None;
                    last_quad = None;
                }
                'V' => {
                    let y = parser.number()?;
                    let point = Point::new(cursor.x, if relative { cursor.y + y } else { y });
                    cursor = point;
                    commands.push(PathCommand::LineTo(cursor));
                    last_control = None;
                    last_quad = None;
                }
                'C' => {
                    let c1 = read_point(&mut parser)?;
                    let c2 = read_point(&mut parser)?;
                    let end = read_point(&mut parser)?;
                    let (c1, c2, end) = if relative {
                        (cursor + c1, cursor + c2, cursor + end)
                    } else {
                        (c1, c2, end)
                    };
                    commands.push(PathCommand::CubicTo(c1, c2, end));
                    cursor = end;
                    last_control = Some(c2);
                    last_quad = None;
                }
                'S' => {
                    let c2 = read_point(&mut parser)?;
                    let end = read_point(&mut parser)?;
                    let (c2, end) = if relative {
                        (cursor + c2, cursor + end)
                    } else {
                        (c2, end)
                    };
                    let c1 = last_control.map_or(cursor, |control| {
                        Point::new(2.0 * cursor.x - control.x, 2.0 * cursor.y - control.y)
                    });
                    commands.push(PathCommand::CubicTo(c1, c2, end));
                    cursor = end;
                    last_control = Some(c2);
                    last_quad = None;
                }
                'Q' => {
                    let control = read_point(&mut parser)?;
                    let end = read_point(&mut parser)?;
                    let (control, end) = if relative {
                        (cursor + control, cursor + end)
                    } else {
                        (control, end)
                    };
                    commands.push(PathCommand::QuadTo(control, end));
                    cursor = end;
                    last_control = None;
                    last_quad = Some(control);
                }
                'T' => {
                    let end = read_point(&mut parser)?;
                    let end = if relative { cursor + end } else { end };
                    let control = last_quad.map_or(cursor, |previous| {
                        Point::new(2.0 * cursor.x - previous.x, 2.0 * cursor.y - previous.y)
                    });
                    commands.push(PathCommand::QuadTo(control, end));
                    cursor = end;
                    last_control = None;
                    last_quad = Some(control);
                }
                'A' => {
                    let rx = parser.number()?;
                    let ry = parser.number()?;
                    let rotation = parser.number()?;
                    let large = parser.number()? != 0.0;
                    let sweep = parser.number()? != 0.0;
                    let end = read_point(&mut parser)?;
                    let end = if relative { cursor + end } else { end };
                    arc_to_cubics(rx, ry, rotation, large, sweep, cursor, end, &mut commands);
                    cursor = end;
                    last_control = None;
                    last_quad = None;
                }
                'Z' => {
                    commands.push(PathCommand::Close);
                    cursor = start;
                    last_control = None;
                    last_quad = None;
                }
                _ => return None,
            }
        }
        Some(Self { commands })
    }

    #[allow(clippy::vec_init_then_push)]
    pub fn from_rect(x: f32, y: f32, width: f32, height: f32, radius: f32) -> Self {
        let r = radius.min(width * 0.5).min(height * 0.5).max(0.0);
        if r <= 0.0 {
            return Self {
                commands: vec![
                    PathCommand::MoveTo(Point::new(x, y)),
                    PathCommand::LineTo(Point::new(x + width, y)),
                    PathCommand::LineTo(Point::new(x + width, y + height)),
                    PathCommand::LineTo(Point::new(x, y + height)),
                    PathCommand::Close,
                ],
            };
        }
        let k = 0.552_284_8 * r;
        let mut commands = Vec::new();
        commands.push(PathCommand::MoveTo(Point::new(x + r, y)));
        commands.push(PathCommand::LineTo(Point::new(x + width - r, y)));
        commands.push(PathCommand::CubicTo(
            Point::new(x + width - r + k, y),
            Point::new(x + width, y + r - k),
            Point::new(x + width, y + r),
        ));
        commands.push(PathCommand::LineTo(Point::new(x + width, y + height - r)));
        commands.push(PathCommand::CubicTo(
            Point::new(x + width, y + height - r + k),
            Point::new(x + width - r + k, y + height),
            Point::new(x + width - r, y + height),
        ));
        commands.push(PathCommand::LineTo(Point::new(x + r, y + height)));
        commands.push(PathCommand::CubicTo(
            Point::new(x + r - k, y + height),
            Point::new(x, y + height - r + k),
            Point::new(x, y + height - r),
        ));
        commands.push(PathCommand::LineTo(Point::new(x, y + r)));
        commands.push(PathCommand::CubicTo(
            Point::new(x, y + r - k),
            Point::new(x + r - k, y),
            Point::new(x + r, y),
        ));
        commands.push(PathCommand::Close);
        Self { commands }
    }

    pub fn from_circle(cx: f32, cy: f32, radius: f32) -> Self {
        let k = 0.552_284_8 * radius;
        Self {
            commands: vec![
                PathCommand::MoveTo(Point::new(cx + radius, cy)),
                PathCommand::CubicTo(
                    Point::new(cx + radius, cy + k),
                    Point::new(cx + k, cy + radius),
                    Point::new(cx, cy + radius),
                ),
                PathCommand::CubicTo(
                    Point::new(cx - k, cy + radius),
                    Point::new(cx - radius, cy + k),
                    Point::new(cx - radius, cy),
                ),
                PathCommand::CubicTo(
                    Point::new(cx - radius, cy - k),
                    Point::new(cx - k, cy - radius),
                    Point::new(cx, cy - radius),
                ),
                PathCommand::CubicTo(
                    Point::new(cx + k, cy - radius),
                    Point::new(cx + radius, cy - k),
                    Point::new(cx + radius, cy),
                ),
                PathCommand::Close,
            ],
        }
    }
}

pub enum ShapeSource {
    Path(&'static str),
    Rect {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        radius: f32,
    },
    Circle {
        center: Point,
        radius: f32,
    },
}

pub struct IconShapeDef {
    pub source: ShapeSource,
    pub fill: bool,
    pub stroke: Option<f32>,
}

pub struct IconDef {
    pub width: f32,
    pub height: f32,
    pub view_box: Size,
    pub shapes: &'static [IconShapeDef],
    pub cache: OnceLock<IconData>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct IconShape {
    pub path: PathData,
    pub fill: bool,
    pub stroke: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct IconData {
    pub view_box: Size,
    pub shapes: Vec<IconShape>,
}

impl IconDef {
    pub fn build(&self) -> IconData {
        if let Some(data) = self.cache.get() {
            return data.clone();
        }
        let shapes = self
            .shapes
            .iter()
            .map(|shape| {
                let path = match shape.source {
                    ShapeSource::Path(d) => PathData::parse_svg(d).unwrap_or_default(),
                    ShapeSource::Rect {
                        x,
                        y,
                        width,
                        height,
                        radius,
                    } => PathData::from_rect(x, y, width, height, radius),
                    ShapeSource::Circle { center, radius } => {
                        PathData::from_circle(center.x, center.y, radius)
                    }
                };
                IconShape {
                    path,
                    fill: shape.fill,
                    stroke: shape.stroke,
                }
            })
            .collect();
        let data = IconData {
            view_box: self.view_box,
            shapes,
        };
        let _ = self.cache.set(data.clone());
        data
    }

    pub fn size(&self) -> Size {
        Size::new(self.width, self.height)
    }

    pub fn color_icon(&self, _color: Color) -> IconData {
        self.build()
    }
}

struct Parser<'a> {
    source: &'a [u8],
    index: usize,
}

impl<'a> Parser<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source: source.as_bytes(),
            index: 0,
        }
    }

    fn eof(&self) -> bool {
        self.index >= self.source.len()
    }

    fn peek(&self) -> Option<char> {
        self.source.get(self.index).map(|byte| *byte as char)
    }

    fn next(&mut self) -> Option<char> {
        let value = self.peek()?;
        self.index += 1;
        Some(value)
    }

    fn skip_separators(&mut self) {
        while let Some(value) = self.peek() {
            if value.is_ascii_whitespace() || value == ',' {
                self.index += 1;
            } else {
                break;
            }
        }
    }

    fn number(&mut self) -> Option<f32> {
        self.skip_separators();
        let start = self.index;
        if matches!(self.peek(), Some('+') | Some('-')) {
            self.index += 1;
        }
        let mut has_digit = false;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.index += 1;
            has_digit = true;
        }
        if self.peek() == Some('.') {
            self.index += 1;
            while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                self.index += 1;
                has_digit = true;
            }
        }
        if has_digit && matches!(self.peek(), Some('e') | Some('E')) {
            self.index += 1;
            if matches!(self.peek(), Some('+') | Some('-')) {
                self.index += 1;
            }
            while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                self.index += 1;
            }
        }
        if !has_digit {
            return None;
        }
        std::str::from_utf8(&self.source[start..self.index])
            .ok()?
            .parse()
            .ok()
    }
}

#[allow(clippy::too_many_arguments)]
fn arc_to_cubics(
    rx: f32,
    ry: f32,
    rotation_degrees: f32,
    large: bool,
    sweep: bool,
    from: Point,
    to: Point,
    commands: &mut Vec<PathCommand>,
) {
    if from == to {
        return;
    }
    let mut rx = rx.abs();
    let mut ry = ry.abs();
    if rx == 0.0 || ry == 0.0 {
        commands.push(PathCommand::LineTo(to));
        return;
    }
    let phi = rotation_degrees.to_radians();
    let (sin_phi, cos_phi) = phi.sin_cos();
    let dx = (from.x - to.x) * 0.5;
    let dy = (from.y - to.y) * 0.5;
    let x1 = cos_phi * dx + sin_phi * dy;
    let y1 = -sin_phi * dx + cos_phi * dy;
    let lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if lambda > 1.0 {
        let scale = lambda.sqrt();
        rx *= scale;
        ry *= scale;
    }
    let sign = if large == sweep { -1.0 } else { 1.0 };
    let numerator = (rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1).max(0.0);
    let denominator = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let coef = sign * (numerator / denominator.max(f32::EPSILON)).sqrt();
    let cx1 = coef * (rx * y1 / ry);
    let cy1 = coef * -(ry * x1 / rx);
    let cx = cos_phi * cx1 - sin_phi * cy1 + (from.x + to.x) * 0.5;
    let cy = sin_phi * cx1 + cos_phi * cy1 + (from.y + to.y) * 0.5;
    let angle = |ux: f32, uy: f32, vx: f32, vy: f32| {
        let dot = ux * vx + uy * vy;
        let len = ((ux * ux + uy * uy) * (vx * vx + vy * vy)).sqrt();
        let mut angle = (dot / len).clamp(-1.0, 1.0).acos();
        if ux * vy - uy * vx < 0.0 {
            angle = -angle;
        }
        angle
    };
    let theta1 = angle(1.0, 0.0, (x1 - cx1) / rx, (y1 - cy1) / ry);
    let mut delta = angle(
        (x1 - cx1) / rx,
        (y1 - cy1) / ry,
        (-x1 - cx1) / rx,
        (-y1 - cy1) / ry,
    );
    if !sweep && delta > 0.0 {
        delta -= std::f32::consts::TAU;
    } else if sweep && delta < 0.0 {
        delta += std::f32::consts::TAU;
    }
    let segments = (delta.abs() / (std::f32::consts::FRAC_PI_2)).ceil() as usize;
    let delta = delta / segments.max(1) as f32;
    let mut current = from;
    for index in 0..segments.max(1) {
        let start = theta1 + delta * index as f32;
        let end = start + delta;
        let alpha = (4.0 / 3.0) * ((end - start) * 0.25).tan();
        let point = |angle: f32| {
            Point::new(
                cx + cos_phi * rx * angle.cos() - sin_phi * ry * angle.sin(),
                cy + sin_phi * rx * angle.cos() + cos_phi * ry * angle.sin(),
            )
        };
        let control1 = Point::new(
            current.x + alpha * (-cos_phi * rx * start.sin() - sin_phi * ry * start.cos()),
            current.y + alpha * (-sin_phi * rx * start.sin() + cos_phi * ry * start.cos()),
        );
        let next = point(end);
        let control2 = Point::new(
            next.x - alpha * (-cos_phi * rx * end.sin() - sin_phi * ry * end.cos()),
            next.y - alpha * (-sin_phi * rx * end.sin() + cos_phi * ry * end.cos()),
        );
        commands.push(PathCommand::CubicTo(control1, control2, next));
        current = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_relative_paths_and_arcs() {
        let path = PathData::parse_svg("M3 3h6v6H3z").expect("path");
        assert_eq!(path.commands.len(), 5);
        let arc = PathData::parse_svg("M2 8a6 6 0 0 1 12 0").expect("arc");
        assert!(
            arc.commands
                .iter()
                .any(|c| matches!(c, PathCommand::CubicTo(..)))
        );
    }

    #[test]
    fn builds_rect_and_circle() {
        assert!(
            !PathData::from_rect(0.0, 0.0, 10.0, 10.0, 2.0)
                .commands
                .is_empty()
        );
        assert!(!PathData::from_circle(5.0, 5.0, 4.0).commands.is_empty());
    }
}
