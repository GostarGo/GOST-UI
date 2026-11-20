//! Renderer-independent display list.

#![forbid(unsafe_code)]

use gost_core::Color;
use gost_core::geometry::{Corners, Rect, Size};
use gost_core::node::UiTree;
use gost_core::paint::{Border, Paint, Shadow};
use gost_core::path::IconData;
use gost_core::style::TextStyle;
use gost_core::theme::Theme;

#[derive(Clone, Debug, PartialEq)]
pub enum Primitive {
    Shadow {
        rect: Rect,
        radius: Corners,
        shadow: Shadow,
        opacity: f32,
    },
    Fill {
        rect: Rect,
        radius: Corners,
        paint: Paint,
    },
    Stroke {
        rect: Rect,
        radius: Corners,
        border: Border,
        opacity: f32,
    },
    Text {
        rect: Rect,
        text: String,
        style: TextStyle,
        color: Color,
        opacity: f32,
    },
    Icon {
        rect: Rect,
        data: IconData,
        color: Color,
        opacity: f32,
    },
    PushClip {
        rect: Rect,
        radius: Corners,
    },
    PopClip,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub primitives: Vec<Primitive>,
}

impl Primitive {
    /// Bounding box for damage tracking. `None` means the primitive can
    /// affect arbitrary pixels (clip stack changes).
    /// Bounding box for damage tracking. `None` means the primitive can
    /// affect arbitrary pixels (clip stack changes), so it must never be
    /// skipped by culling.
    #[must_use]
    pub fn bounds(&self) -> Option<Rect> {
        let expand = |rect: Rect, amount: f32| {
            Rect::new(
                rect.x - amount,
                rect.y - amount,
                rect.width + amount * 2.0,
                rect.height + amount * 2.0,
            )
        };
        match self {
            Primitive::Shadow {
                rect,
                shadow,
                opacity,
                ..
            } => {
                if *opacity <= 0.0 || shadow.color.a == 0 {
                    Some(*rect)
                } else {
                    let amount = shadow.blur
                        + shadow.spread
                        + shadow.offset_x.abs().max(shadow.offset_y.abs());
                    Some(expand(*rect, amount))
                }
            }
            Primitive::Fill { rect, .. } => Some(*rect),
            Primitive::Stroke { rect, border, .. } => Some(expand(*rect, border.width * 0.5)),
            Primitive::Text { rect, .. } => Some(*rect),
            Primitive::Icon { rect, .. } => Some(*rect),
            Primitive::PushClip { .. } | Primitive::PopClip => None,
        }
    }
}

impl Scene {
    pub fn clear(&mut self) {
        self.primitives.clear();
    }

    pub fn push(&mut self, primitive: Primitive) {
        self.primitives.push(primitive);
    }

    /// Conservative damage rectangle between two scenes.
    pub fn damage_from(&self, previous: &Scene) -> Damage {
        if self.primitives.len() != previous.primitives.len() {
            return Damage::Full;
        }
        let mut damage: Option<Rect> = None;
        for (current, old) in self.primitives.iter().zip(&previous.primitives) {
            if current == old {
                continue;
            }
            let (Some(a), Some(b)) = (current.bounds(), old.bounds()) else {
                return Damage::Full;
            };
            let union = a.union(b);
            damage = Some(match damage {
                Some(rect) => rect.union(union),
                None => union,
            });
        }
        match damage {
            Some(rect) => Damage::Rect(rect),
            None => Damage::None,
        }
    }

    /// Returns a copy scaled into physical pixels. Used by HiDPI presenters.
    pub fn scaled(&self, scale: f32) -> Self {
        if (scale - 1.0).abs() < f32::EPSILON {
            return self.clone();
        }
        let rect = |r: Rect| Rect::new(r.x * scale, r.y * scale, r.width * scale, r.height * scale);
        let radius = |r: Corners| Corners {
            top_left: r.top_left * scale,
            top_right: r.top_right * scale,
            bottom_right: r.bottom_right * scale,
            bottom_left: r.bottom_left * scale,
        };
        let paint = |p: &Paint| -> Paint {
            match p {
                Paint::Solid(color) => Paint::Solid(*color),
                Paint::Gradient(gradient) => Paint::Gradient(match gradient {
                    gost_core::paint::Gradient::Linear { start, end, stops } => {
                        gost_core::paint::Gradient::Linear {
                            start: gost_core::Point::new(start.x * scale, start.y * scale),
                            end: gost_core::Point::new(end.x * scale, end.y * scale),
                            stops: stops.clone(),
                        }
                    }
                    gost_core::paint::Gradient::Radial {
                        center,
                        radius,
                        stops,
                    } => gost_core::paint::Gradient::Radial {
                        center: gost_core::Point::new(center.x * scale, center.y * scale),
                        radius: radius * scale,
                        stops: stops.clone(),
                    },
                    gost_core::paint::Gradient::Sweep {
                        center,
                        start_angle,
                        end_angle,
                        stops,
                    } => gost_core::paint::Gradient::Sweep {
                        center: gost_core::Point::new(center.x * scale, center.y * scale),
                        start_angle: *start_angle,
                        end_angle: *end_angle,
                        stops: stops.clone(),
                    },
                }),
            }
        };
        let text_style = |style: &TextStyle| -> TextStyle {
            let mut style = style.clone();
            style.size *= scale;
            if let Some(line_height) = style.line_height {
                style.line_height = Some(line_height * scale);
            }
            style.letter_spacing *= scale;
            style
        };
        let primitives = self
            .primitives
            .iter()
            .map(|primitive| match primitive {
                Primitive::Shadow {
                    rect: r,
                    radius: rad,
                    shadow,
                    opacity,
                } => Primitive::Shadow {
                    rect: rect(*r),
                    radius: radius(*rad),
                    shadow: Shadow {
                        offset_x: shadow.offset_x * scale,
                        offset_y: shadow.offset_y * scale,
                        blur: shadow.blur * scale,
                        spread: shadow.spread * scale,
                        color: shadow.color,
                    },
                    opacity: *opacity,
                },
                Primitive::Fill {
                    rect: r,
                    radius: rad,
                    paint: p,
                } => Primitive::Fill {
                    rect: rect(*r),
                    radius: radius(*rad),
                    paint: paint(p),
                },
                Primitive::Stroke {
                    rect: r,
                    radius: rad,
                    border,
                    opacity,
                } => Primitive::Stroke {
                    rect: rect(*r),
                    radius: radius(*rad),
                    border: Border {
                        width: border.width * scale,
                        ..*border
                    },
                    opacity: *opacity,
                },
                Primitive::Icon {
                    rect: r,
                    data,
                    color,
                    opacity,
                } => Primitive::Icon {
                    rect: rect(*r),
                    data: data.clone(),
                    color: *color,
                    opacity: *opacity,
                },
                Primitive::Text {
                    rect: r,
                    text,
                    style,
                    color,
                    opacity,
                } => Primitive::Text {
                    rect: rect(*r),
                    text: text.clone(),
                    style: text_style(style),
                    color: *color,
                    opacity: *opacity,
                },
                Primitive::PushClip {
                    rect: r,
                    radius: rad,
                } => Primitive::PushClip {
                    rect: rect(*r),
                    radius: radius(*rad),
                },
                Primitive::PopClip => Primitive::PopClip,
            })
            .collect();
        Self { primitives }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Damage {
    None,
    Full,
    Rect(Rect),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DamageRect(pub Rect);

impl DamageRect {
    pub fn union(self, other: Self) -> Self {
        Self(self.0.union(other.0))
    }
}

pub trait Renderer {
    fn begin(&mut self, size: Size);
    fn draw(&mut self, primitive: &Primitive);
    fn end(&mut self);
}

/// Converts a laid-out tree into a flat display list.
pub fn build_scene(tree: &UiTree, theme: &Theme) -> Scene {
    let mut scene = Scene::default();
    if let Some(root) = tree.root() {
        walk(tree, root, theme, &mut scene, 1.0);
    }
    scene
}

fn walk(
    tree: &UiTree,
    id: gost_core::NodeId,
    theme: &Theme,
    scene: &mut Scene,
    parent_opacity: f32,
) {
    let Some(node) = tree.get(id) else {
        return;
    };
    if node.style.display == gost_core::Display::None {
        return;
    }
    let opacity = (parent_opacity * node.style.opacity).clamp(0.0, 1.0);

    for shadow in &node.style.shadows {
        scene.push(Primitive::Shadow {
            rect: node.rect,
            radius: node.style.radius,
            shadow: *shadow,
            opacity,
        });
    }

    if let Some(background) = &node.style.background {
        scene.push(Primitive::Fill {
            rect: node.rect,
            radius: node.style.radius,
            paint: background.with_alpha(opacity),
        });
    }

    if let Some(border) = node.style.border {
        scene.push(Primitive::Stroke {
            rect: node.rect,
            radius: node.style.radius,
            border,
            opacity,
        });
    }

    if node.style.clip {
        scene.push(Primitive::PushClip {
            rect: node.rect,
            radius: node.style.radius,
        });
    }

    if let Some(icon) = &node.icon {
        let color = node.style.color.unwrap_or(theme.colors.text);
        scene.push(Primitive::Icon {
            rect: node.rect,
            data: icon.clone(),
            color,
            opacity,
        });
    }

    if let Some(text) = &node.text {
        let color = text
            .style
            .color
            .or(node.style.color)
            .unwrap_or(theme.colors.text);
        let text_rect = node.rect.inset(node.style.padding);
        scene.push(Primitive::Text {
            rect: text_rect,
            text: text.text.clone(),
            style: text.style.clone(),
            color,
            opacity,
        });
    }

    for &child in &node.children {
        walk(tree, child, theme, scene, opacity);
    }

    if node.style.clip {
        scene.push(Primitive::PopClip);
    }
}
