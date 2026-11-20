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

/// The primitives one node contributed to the display list.
///
/// A node can appear more than once (its own primitives, then a decoration the
/// runtime adds for the same node), so these are keyed by id, not indexed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeRange {
    pub id: gost_core::NodeId,
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub primitives: Vec<Primitive>,
    /// Which slice of `primitives` each node owns. This is what lets damage be
    /// compared per node instead of positionally: a display list that grows or
    /// shrinks (a row gaining a shadow) no longer has to repaint everything.
    pub node_ranges: Vec<NodeRange>,
}

impl Primitive {
    /// Bounding box for damage tracking. `None` means the primitive can
    /// affect arbitrary pixels (clip stack changes), so it must never be
    /// skipped by culling and must never narrow a damage rectangle.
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
        self.node_ranges.clear();
    }

    pub fn push(&mut self, primitive: Primitive) {
        self.primitives.push(primitive);
    }

    /// Appends a primitive and records it as belonging to `id`. Used by the
    /// runtime for decorations it adds on behalf of a node (the focus ring),
    /// so those pixels are tracked by the same damage mechanism as the rest.
    pub fn push_for_node(&mut self, primitive: Primitive, id: gost_core::NodeId) {
        let start = self.primitives.len();
        self.primitives.push(primitive);
        self.node_ranges.push(NodeRange {
            id,
            start,
            end: self.primitives.len(),
        });
    }

    /// Conservative damage rectangle between two scenes.
    ///
    /// Comparison is keyed by node, not by position in the primitive list: an
    /// update that only adds a shadow to one row used to change the list
    /// length and therefore repaint the entire window. Now a node's slice is
    /// diffed against its own previous slice, nodes that appeared or
    /// disappeared contribute their bounds, and untouched nodes contribute
    /// nothing regardless of how the list around them shifted.
    ///
    /// A primitive without bounds (clip push/pop) still widens the result to
    /// `Full`, because the clip stack changes pixels far from the node.
    pub fn damage_from(&self, previous: &Scene) -> Damage {
        if self.node_ranges.is_empty() || previous.node_ranges.is_empty() {
            return self.damage_from_positional(previous);
        }

        // Group each node's slices per side, then compare the node's own
        // content by identity rather than by index. Indices shift whenever an
        // earlier node grows or shrinks, which is precisely what used to force
        // a full repaint.
        let current = group_by_node(&self.node_ranges);
        let old = group_by_node(&previous.node_ranges);

        let mut damage: Option<Rect> = None;
        let mut changed = false;
        let contribute = |rect: Rect, damage: &mut Option<Rect>| {
            *damage = Some(match *damage {
                Some(existing) => existing.union(rect),
                None => rect,
            });
        };

        for (id, ranges) in &current {
            let primitives_changed = match old.get(id) {
                None => true,
                Some(previous_ranges) => {
                    let now: Vec<&Primitive> = ranges
                        .iter()
                        .flat_map(|range| &self.primitives[range.clone()])
                        .collect();
                    let before: Vec<&Primitive> = previous_ranges
                        .iter()
                        .flat_map(|range| &previous.primitives[range.clone()])
                        .collect();
                    now != before
                }
            };
            if !primitives_changed {
                continue;
            }
            changed = true;
            for range in ranges {
                for primitive in &self.primitives[range.clone()] {
                    let Some(bounds) = primitive.bounds() else {
                        return Damage::Full;
                    };
                    contribute(bounds, &mut damage);
                }
            }
            if let Some(previous_ranges) = old.get(id) {
                for range in previous_ranges {
                    for primitive in &previous.primitives[range.clone()] {
                        let Some(bounds) = primitive.bounds() else {
                            return Damage::Full;
                        };
                        contribute(bounds, &mut damage);
                    }
                }
            }
        }

        // Nodes that existed before and are gone now: their old pixels must be
        // erased, so their old bounds are part of the damage.
        for (id, ranges) in &old {
            if current.contains_key(id) {
                continue;
            }
            changed = true;
            for range in ranges {
                for primitive in &previous.primitives[range.clone()] {
                    let Some(bounds) = primitive.bounds() else {
                        return Damage::Full;
                    };
                    contribute(bounds, &mut damage);
                }
            }
        }

        if !changed {
            return Damage::None;
        }
        match damage {
            Some(rect) => Damage::Rect(rect),
            // Nothing contributed area: either both scenes are empty or only
            // zero-sized primitives changed. A clear of the whole surface is
            // cheaper to reason about than a zero-area rect.
            None => Damage::Full,
        }
    }

    /// The old positional comparison, kept for scenes built by hand without
    /// node ranges (tests and the snapshot helpers).
    fn damage_from_positional(&self, previous: &Scene) -> Damage {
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
        // Ranges survive scaling: the indices are unchanged, only coordinates.
        Self {
            primitives,
            node_ranges: self.node_ranges.clone(),
        }
    }
}

/// Groups a scene's ranges by node id, preserving order.
fn group_by_node(
    ranges: &[NodeRange],
) -> std::collections::BTreeMap<gost_core::NodeId, Vec<std::ops::Range<usize>>> {
    let mut map: std::collections::BTreeMap<gost_core::NodeId, Vec<std::ops::Range<usize>>> =
        std::collections::BTreeMap::new();
    for range in ranges {
        map.entry(range.id)
            .or_default()
            .push(range.start..range.end);
    }
    map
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
    // Everything pushed from here until the recursion into children belongs to
    // this node; that boundary is what makes damage comparable per node.
    let own_start = scene.primitives.len();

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

    // Close the node's own range before descending: children own their
    // slices, and an empty range still has to be recorded so a node that
    // painted something last frame and nothing now is detected as changed.
    scene.node_ranges.push(NodeRange {
        id,
        start: own_start,
        end: scene.primitives.len(),
    });

    for &child in &node.children {
        walk(tree, child, theme, scene, opacity);
    }

    if node.style.clip {
        // Attributed to this node: a clip is its own contribution, and a
        // change here must damage the region its children paint into.
        let start = scene.primitives.len();
        scene.push(Primitive::PopClip);
        scene.node_ranges.push(NodeRange {
            id,
            start,
            end: scene.primitives.len(),
        });
    }
}
