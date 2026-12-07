//! Renderer-independent display list.

#![forbid(unsafe_code)]

use gost_core::Color;
pub use gost_core::image::{ImageData, ImageHandle, ObjectFit};

pub mod image_fit;
use gost_core::geometry::{Corners, Rect, Size};
use gost_core::node::UiTree;
use gost_core::paint::{Border, Paint, Shadow};
use gost_core::path::IconData;
use gost_core::style::TextStyle;
use gost_core::theme::Theme;
pub use image_fit::{destination_rect, source_rect};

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
    /// A registered image drawn into `rect` under `fit`.
    Image {
        rect: Rect,
        handle: ImageHandle,
        fit: ObjectFit,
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
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NodeRange {
    pub id: gost_core::NodeId,
    pub start: usize,
    pub end: usize,
    /// Viewport this slice was painted inside, in painted coordinates. Damage
    /// is intersected with it, which is what keeps a scroll step from
    /// damaging the whole (much larger) content area.
    pub clip: Option<gost_core::Rect>,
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
            Primitive::Image { rect, .. } => Some(*rect),
            Primitive::PushClip { .. } | Primitive::PopClip => None,
        }
    }
}

impl Scene {
    /// Why this frame must bypass the GPU backend, or `None` when the GPU can
    /// draw every primitive in it.
    ///
    /// The reason is a string, not a bool, because "fell back to CPU" without
    /// a cause is the kind of message that teaches nobody anything. Two cases
    /// exist today and both are silent wrong pixels if ignored:
    ///
    /// * an `Image` whose handle has no registered pixels — the GPU paints
    ///   nothing, the CPU paints nothing either, but the *difference* is that
    ///   a scene with a missing image is a mistake worth counting;
    /// * a primitive a future backend feature adds and today's shaders do not
    ///   implement (kept generic so the predicate does not rot).
    ///
    /// `registered` is the set of handles the caller can supply; passing it in
    /// keeps the scene a plain value with no global state.
    #[must_use]
    pub fn cpu_only(
        &self,
        registered: &std::collections::HashSet<ImageHandle>,
    ) -> Option<&'static str> {
        for primitive in &self.primitives {
            if let Primitive::Image { handle, .. } = primitive
                && !registered.contains(handle)
            {
                return Some("image handle has no registered pixels");
            }
        }
        None
    }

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
        // Insert INSIDE the node's own slice, not at the end of the list.
        //
        // The old form appended, which put a focus ring above every later
        // sibling, above overlapping content and above dialogs: a decoration
        // of one node must paint in that node's z-position. Insertion inside
        // the slice keeps the display list ordered by tree position, which is
        // what the painter relies on.
        //
        // `clip: None` on purpose: the runtime adds this after the tree walk
        // and cannot recover which viewport the node was painted in, so damage
        // is conservative in the safe direction (too much repaint, never a
        // stale pixel).
        let at = self
            .node_ranges
            .iter()
            .rposition(|range| range.id == id)
            .map(|index| self.node_ranges[index].end)
            .unwrap_or(self.primitives.len());
        self.primitives.insert(at, primitive);
        // Every slice that started at or after the insertion point shifts by
        // one: the ranges are the only record of which primitives belong to
        // which node, so a stale index here would mis-attribute damage.
        for range in &mut self.node_ranges {
            if range.start >= at {
                range.start += 1;
            }
            if range.end >= at {
                range.end += 1;
            }
        }
        if self.node_ranges.iter().any(|range| range.id == id) {
            // The shift above already extended this node's slice: its `end`
            // was exactly `at`, so `end >= at` moved it past the decoration.
            // Adding another +1 here double-counted and pushed the range one
            // primitive past its own slice (caught by the out-of-bounds panic
            // in the focus-ring tests).
        } else {
            // A node that painted nothing (a focusable empty box) has no range
            // to extend; give it one so damage can still attribute the ring.
            self.node_ranges.push(NodeRange {
                id,
                start: at,
                end: at + 1,
                clip: None,
            });
        }
    }

    /// Appends a primitive attributed to `id` with an explicit clip region.
    ///
    /// `push_for_node` cannot recover a viewport (it runs after the walk), so
    /// it records `clip: None` and damages conservatively. Clip operations do
    /// know their region, and getting it right is what lets a scrolling
    /// container damage its viewport instead of the whole surface.
    fn push_clipped(
        &mut self,
        primitive: Primitive,
        id: gost_core::NodeId,
        clip: Option<gost_core::Rect>,
    ) {
        let start = self.primitives.len();
        self.primitives.push(primitive);
        self.node_ranges.push(NodeRange {
            id,
            start,
            end: self.primitives.len(),
            clip,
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
    /// Damage limited to a caller-supplied candidate set.
    ///
    /// Returns `None` whenever it cannot vouch for the fast path, and the
    /// caller must then run the full `damage_from`. That shape is deliberate:
    /// the danger here is not a slow frame but a *missing* one — the exact
    /// defect class A2a found by pixel comparison (ghost pixels where an
    /// unchanged-looking node had in fact moved).
    ///
    /// Trust conditions, all cheap:
    /// - both scenes must carry keyed ranges (positional scenes are rare and
    ///   stay on the full path);
    /// - the range lists must pair up: same count, same owning node in the
    ///   same order. Any structural change disqualifies the fast path;
    /// - a pair whose slice lengths differ is treated as changed regardless
    ///   of the candidate set, because content that grew or shrank cannot be
    ///   skipped.
    ///
    /// What the *caller* must guarantee, and cannot be checked here: every
    /// node whose primitives could differ this frame is in `candidates`.
    /// Painting, geometry, clip, scroll, focus-ring and caret changes all
    /// count. `UiRuntime` maintains that set; `gost-runtime/tests/culling.rs`
    /// and `scroll.rs` are the safety net.
    pub fn damage_from_changed(
        &self,
        previous: &Scene,
        candidates: &std::collections::HashSet<gost_core::NodeId>,
    ) -> Option<Damage> {
        if self.node_ranges.is_empty() || previous.node_ranges.is_empty() {
            return None;
        }
        if self.node_ranges.len() != previous.node_ranges.len() {
            return None;
        }

        let mut damage: Option<Rect> = None;
        let mut any_changed = false;

        for (now, before) in self.node_ranges.iter().zip(previous.node_ranges.iter()) {
            if now.id != before.id || now.clip != before.clip {
                // Ownership or clipping moved: the pairing argument no longer
                // holds, so nothing above this line can be trusted either.
                return None;
            }
            let lengths_differ = (now.end - now.start) != (before.end - before.start);
            let is_candidate = candidates.contains(&now.id) || lengths_differ;
            if !is_candidate {
                continue;
            }

            let current_slice = &self.primitives[now.start..now.end];
            let previous_slice = &previous.primitives[before.start..before.end];
            if current_slice == previous_slice {
                continue;
            }
            any_changed = true;
            if Self::contribute_range(current_slice, now.clip, &mut damage).is_none() {
                return Some(Damage::Full);
            }
            if Self::contribute_range(previous_slice, before.clip, &mut damage).is_none() {
                return Some(Damage::Full);
            }
        }

        if !any_changed {
            return Some(Damage::None);
        }
        Some(match damage {
            Some(rect) => Damage::Rect(rect),
            None => Damage::None,
        })
    }

    /// Unions the clipped bounds of a slice into `damage`.
    ///
    /// Returns `None` when a primitive carries no measurable bounds (a clip
    /// op), which the callers must read as "widen to full" rather than "no
    /// area". Shared by the full and the selective path so the two cannot
    /// drift apart in the one place where drift means ghost pixels.
    fn contribute_range(
        primitives: &[Primitive],
        clip: Option<gost_core::Rect>,
        damage: &mut Option<Rect>,
    ) -> Option<()> {
        for (index, primitive) in primitives.iter().enumerate() {
            // Clip operations first, and by variant. They draw no pixels and
            // deliberately report no bounds - that is also what stops the
            // culling in `draw_scene` from dropping them and breaking the clip
            // stack, so `bounds()` must stay `None` and the rule cannot be
            // written as "no bounds means widen the damage".
            //
            // That rule used to exist, and it made every scrolling ScrollView
            // damage the whole surface.
            match primitive {
                Primitive::PushClip { rect, .. } => {
                    let region = match clip {
                        Some(viewport) => {
                            let inside = rect.intersect(viewport);
                            if inside.width <= 0.0 || inside.height <= 0.0 {
                                continue;
                            }
                            inside
                        }
                        None => *rect,
                    };
                    *damage = Some(match *damage {
                        Some(existing) => existing.union(region),
                        None => region,
                    });
                    continue;
                }
                Primitive::PopClip => {
                    // The region it releases was named by the matching
                    // `PushClip`. If no push exists in this range and the
                    // range carries no clip, the release belongs to an
                    // enclosing stack we cannot account for here: keep the
                    // conservative answer for that case only.
                    if clip.is_none()
                        && !primitives[..index]
                            .iter()
                            .any(|earlier| matches!(earlier, Primitive::PushClip { .. }))
                    {
                        return None;
                    }
                    continue;
                }
                _ => {}
            }

            // `None` here means the primitive is scrolled entirely out of its
            // viewport: measurable area, but not this frame's.
            if let Some(bounds) = clip_damage(primitive, clip) {
                *damage = Some(match *damage {
                    Some(existing) => existing.union(bounds),
                    None => bounds,
                });
            }
        }
        Some(())
    }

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

        for (id, ranges) in &current {
            let primitives_changed = match old.get(id) {
                None => true,
                Some(previous_ranges) => {
                    let now: Vec<&Primitive> = ranges
                        .iter()
                        .flat_map(|range| &self.primitives[range.start..range.end])
                        .collect();
                    let before: Vec<&Primitive> = previous_ranges
                        .iter()
                        .flat_map(|range| &previous.primitives[range.start..range.end])
                        .collect();
                    now != before
                }
            };
            if !primitives_changed {
                continue;
            }
            changed = true;
            for range in ranges {
                if Self::contribute_range(
                    &self.primitives[range.start..range.end],
                    range.clip,
                    &mut damage,
                )
                .is_none()
                {
                    return Damage::Full;
                }
            }
            if let Some(previous_ranges) = old.get(id) {
                for range in previous_ranges {
                    if Self::contribute_range(
                        &previous.primitives[range.start..range.end],
                        range.clip,
                        &mut damage,
                    )
                    .is_none()
                    {
                        return Damage::Full;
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
                if Self::contribute_range(
                    &previous.primitives[range.start..range.end],
                    range.clip,
                    &mut damage,
                )
                .is_none()
                {
                    return Damage::Full;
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
                Primitive::Image {
                    rect: r,
                    handle,
                    fit,
                    opacity,
                } => Primitive::Image {
                    rect: rect(*r),
                    handle: *handle,
                    fit: *fit,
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
        // Indices are unchanged by scaling, but the clip rectangles are not:
        // they are painted-area coordinates and must go through the same
        // factor as the primitives. Carrying them over unscaled would make
        // damage on HiDPI too small by the scale factor — the classic lost
        // units bug that ADR-019 called out.
        let node_ranges = self
            .node_ranges
            .iter()
            .map(|range| NodeRange {
                id: range.id,
                start: range.start,
                end: range.end,
                clip: range.clip.map(|clip| {
                    gost_core::Rect::new(
                        clip.x * scale,
                        clip.y * scale,
                        clip.width * scale,
                        clip.height * scale,
                    )
                }),
            })
            .collect();
        Self {
            primitives,
            node_ranges,
        }
    }
}

/// The region a primitive can affect inside `clip`, or `None` when the
/// primitive is a clip operation whose reach is not bounded by its own rect.
fn clip_damage(primitive: &Primitive, clip: Option<gost_core::Rect>) -> Option<gost_core::Rect> {
    let bounds = primitive.bounds()?;
    match clip {
        Some(viewport) => {
            let inside = bounds.intersect(viewport);
            // A scrolled-away row intersects the viewport in nothing, but
            // `intersect` still returns its far-away coordinates with zero
            // area. Feeding those to `Rect::union` inflates the damage to the
            // whole content box — which is exactly how a 48 Mpx² "local"
            // damage happened after the clip plumbing was already correct.
            if inside.width <= 0.0 || inside.height <= 0.0 {
                None
            } else {
                Some(inside)
            }
        }
        None => Some(bounds),
    }
}

/// Groups a scene's ranges by node id, keeping the clip each slice was
/// painted under.
fn group_by_node(
    ranges: &[NodeRange],
) -> std::collections::BTreeMap<gost_core::NodeId, Vec<NodeRange>> {
    let mut map: std::collections::BTreeMap<gost_core::NodeId, Vec<NodeRange>> =
        std::collections::BTreeMap::new();
    for range in ranges {
        map.entry(range.id).or_default().push(*range);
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

    /// Supplies pixels for a handle the scene references. Called before
    /// `draw` for every handle the backend has not seen: storage belongs to
    /// the caller, so a scene stays cheap to clone. A backend that cannot
    /// draw images ignores it and paints nothing — which is what a CPU
    /// fallback wants.
    fn register_image(&mut self, _handle: ImageHandle, _data: ImageData) {}
}

/// Converts a laid-out tree into a flat display list.
pub fn build_scene(tree: &UiTree, theme: &Theme) -> Scene {
    let mut scene = Scene::default();
    if let Some(root) = tree.root() {
        walk(
            tree,
            root,
            theme,
            &mut scene,
            1.0,
            gost_core::PaintTransform::IDENTITY,
            None,
        );
    }
    scene
}

fn walk(
    tree: &UiTree,
    id: gost_core::NodeId,
    theme: &Theme,
    scene: &mut Scene,
    parent_opacity: f32,
    transform: gost_core::PaintTransform,
    clip: Option<gost_core::Rect>,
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
    // One transform for everything this node draws: `gost_core::PaintTransform`
    // is the same type hit-testing and the accessibility rects use, so "what is
    // drawn" and "what is clicked" cannot drift apart — the drift ADR-019/031
    // exist to prevent.
    let own = transform.node(node.rect, node.translate, node.scale);
    let rect = own.apply(node.rect);
    // Radii, borders and shadows are lengths: a scaled box with unscaled
    // corners is the most visible way to get a transform half right. Each type
    // scales itself (`scaled`), the transform only supplies the factor.
    let radius = node.style.radius.scaled(own.factor);
    let border = node.style.border.map(|border| border.scaled(own.factor));

    for shadow in &node.style.shadows {
        scene.push(Primitive::Shadow {
            rect,
            radius,
            shadow: shadow.scaled(own.factor),
            opacity,
        });
    }

    if let Some(background) = &node.style.background {
        // Fractions meet pixels here, and only here: the gradient geometry is
        // box-fractional (see `Paint::linear`), resolved against the LAYOUT box
        // and moved by the same transform as the box itself. The CSS bridge
        // emits (0..1); resolving nowhere used to paint the last stop across
        // the whole box, because a 0..1 ramp spans one pixel.
        scene.push(Primitive::Fill {
            rect,
            radius,
            paint: background
                .clone()
                .resolved(node.rect, own)
                .with_alpha(opacity),
        });
    }

    if let Some(border) = border {
        scene.push(Primitive::Stroke {
            rect,
            radius,
            border,
            opacity,
        });
    }

    // The region a clip confines, expressed in the coordinate space damage is
    // computed in: this node's own rect, cut down by the viewport it is
    // painted inside. Both halves of the pair must use it, and both must be
    // attributed to this node: previously the push was appended outside any
    // node range while the pop was attributed, which made the pairing check
    // below fail and turned every scroll into a full-surface damage.
    let clip_region = match clip {
        Some(viewport) => {
            let inside = viewport.intersect(rect);
            if inside.width > 0.0 && inside.height > 0.0 {
                Some(inside)
            } else {
                Some(rect)
            }
        }
        None => Some(rect),
    };

    if node.style.clip {
        scene.push_clipped(Primitive::PushClip { rect, radius }, node.id, clip_region);
    }

    if let Some(icon) = &node.icon {
        let color = node.style.color.unwrap_or(theme.colors.text);
        scene.push(Primitive::Icon {
            rect,
            data: icon.clone(),
            color,
            opacity,
        });
    }

    if let Some((handle, fit)) = node.image {
        scene.push(Primitive::Image {
            rect,
            handle,
            fit,
            opacity,
        });
    }

    if let Some(text) = &node.text {
        let color = text
            .style
            .color
            .or(node.style.color)
            .unwrap_or(theme.colors.text);
        // The inset happens in LAYOUT units and the transform scales the
        // result, so the padding scales with the box; the glyph size scales
        // with it, which is what makes a scaled subtree read as scaled text
        // rather than small text in a big frame.
        let text_rect = own.apply(node.rect.inset(node.style.padding));
        scene.push(Primitive::Text {
            rect: text_rect,
            text: text.text.clone(),
            style: text.style.clone().scaled(own.factor),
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
        clip,
    });

    // Children see the parent's transform with the parent's scroll folded in:
    // scrolling inside a scaled container moves a scaled distance.
    let child_transform = own.scrolled(node.scroll);
    let child_clip = if node.style.clip {
        Some(match clip {
            Some(existing) => existing.intersect(rect),
            None => rect,
        })
    } else {
        clip
    };
    for &child in &node.children {
        walk(
            tree,
            child,
            theme,
            scene,
            opacity,
            child_transform,
            child_clip,
        );
    }

    if node.style.clip {
        scene.push_clipped(Primitive::PopClip, node.id, clip_region);
    }
}
