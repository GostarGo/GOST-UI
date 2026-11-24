//! Taffy-backed flex/grid layout for the retained tree.

use taffy::prelude::{
    AlignItems, AvailableSpace, FlexDirection as TaffyDirection, FlexWrap, JustifyContent,
    Position as TaffyPosition, Size as TaffySize, Style as TaffyStyle,
};
use taffy::style::{
    GridTemplateComponent, LengthPercentage as TaffyLengthPercentage,
    LengthPercentageAuto as TaffyLengthPercentageAuto,
};
use taffy::style_helpers::fr;
use taffy::{TaffyTree, compute_leaf_layout};

use crate::geometry::{
    Dimension, EdgeInsets, EdgeInsetsAuto, LengthPercentageAuto as OwnLpa, Point, Rect, Size,
};
use crate::node::{NodeFlags, NodeId, UiTree};
use crate::style::{Align, Display, FlexDirection, GridTrack, Justify, Position, Style, TextStyle};
use crate::text::{MeasuredText, TextMeasurer};

#[derive(Clone, Debug, PartialEq)]
pub struct TextContext {
    pub text: String,
    pub style: TextStyle,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LayoutError(pub String);

impl std::fmt::Display for LayoutError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for LayoutError {}

/// How much work the last layout pass actually did.
///
/// `taffy_rebuilds` is the honest counter for the current design: the engine
/// still throws its `TaffyTree` away on every call, so a change to one leaf
/// costs the whole tree. Package A2 must make that 0 for local updates.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LayoutCounts {
    /// 1 when the Taffy tree was thrown away and rebuilt from scratch.
    /// Stays 0 while the engine reuses nodes (the normal frame).
    pub taffy_rebuilds: usize,
    /// Taffy nodes created this frame: should track genuinely new UI nodes.
    pub taffy_nodes_created: usize,
    /// Child lists re-attached because their shape changed.
    pub taffy_children_reattached: usize,
    pub measured_leaves: usize,
    pub nodes_written: usize,
    pub nodes_changed: usize,
}

pub struct LayoutEngine {
    taffy: TaffyTree<TextContext>,
    map: Vec<Option<taffy::NodeId>>,
    /// The arena generation each mapped slot was created for. A different
    /// generation means the slot was recycled for another node, so its taffy
    /// node must be dropped and rebuilt rather than restyled.
    generations: Vec<u32>,
    counts: LayoutCounts,
}

impl LayoutEngine {
    pub fn new() -> Self {
        Self {
            taffy: TaffyTree::new(),
            map: Vec::new(),
            generations: Vec::new(),
            counts: LayoutCounts::default(),
        }
    }

    /// Counters of the most recent [`Self::layout`] call.
    #[must_use]
    pub fn counts(&self) -> LayoutCounts {
        self.counts
    }

    pub fn layout(
        &mut self,
        tree: &mut UiTree,
        viewport: Size,
        measurer: &dyn TextMeasurer,
    ) -> Result<(), LayoutError> {
        let root = tree
            .root()
            .ok_or_else(|| LayoutError("empty tree".into()))?;
        self.counts = LayoutCounts::default();
        self.map.resize(tree.len(), None);
        self.generations.resize(tree.len(), u32::MAX);
        self.drop_stale_slots(tree);

        let taffy_root = self.reconcile(tree, root)?;
        let available = TaffySize {
            width: AvailableSpace::Definite(viewport.width),
            height: AvailableSpace::Definite(viewport.height),
        };

        let mut measured_leaves = 0usize;
        self.taffy
            .compute_layout_with_measure(taffy_root, available, |inputs, _id, context, style| {
                match context {
                    Some(context) => {
                        measured_leaves += 1;
                        let max_width = if context.style.nowrap {
                            // A leaf that cannot wrap must report its
                            // real content width. Handing it the
                            // available space made the measure answer
                            // "whatever fits", which silently clipped the
                            // last glyph of a label by a sub-pixel amount
                            // and let it happen even with flex_shrink = 0
                            // (the measure, not flex, did the clamping).
                            // CSS has the same rule: `white-space: nowrap`
                            // overflows instead of lying about its width.
                            None
                        } else {
                            inputs
                                .known_dimensions
                                .width
                                .or(match inputs.available_space.width {
                                    AvailableSpace::Definite(width) => Some(width),
                                    _ => None,
                                })
                        };
                        let measured: MeasuredText =
                            measurer.measure(&context.text, &context.style, max_width);
                        // Ceil, not round: Taffy's default `use_rounding`
                        // snaps every box to whole pixels, and a fractional
                        // 39.46 px label snapped to 39.00 clipped the last
                        // column of its own ink. Rounding *down* an ink box is
                        // never acceptable; rounding up costs at most one
                        // pixel and keeps the whole glyph visible. The width
                        // must be ceiled before Taffy sees it, because the
                        // rounding happens later and we cannot undo it here.
                        compute_leaf_layout(
                            inputs,
                            style,
                            |_, _| 0.0,
                            |known, _| TaffySize {
                                width: known.width.unwrap_or(measured.size.width.ceil()),
                                height: known.height.unwrap_or(measured.size.height.ceil()),
                            },
                        )
                    }
                    None => compute_leaf_layout(inputs, style, |_, _| 0.0, |_, _| TaffySize::ZERO),
                }
            })
            .map_err(|error| LayoutError(error.to_string()))?;
        self.counts.measured_leaves = measured_leaves;

        self.apply(tree, root, taffy_root, Point::ZERO)?;
        Ok(())
    }

    /// Drops taffy nodes whose arena slot died or was recycled.
    ///
    /// Without this the taffy slab grows forever: the live walk can no longer
    /// reach those nodes, so nothing else would release them.
    fn drop_stale_slots(&mut self, tree: &UiTree) {
        for index in 0..self.map.len() {
            if self.map[index].is_none() {
                continue;
            }
            let id = NodeId(index);
            let same_incarnation = tree
                .get(id)
                .is_some_and(|node| node.generation == self.generations[index]);
            if same_incarnation {
                continue;
            }
            // Descendants of a live-but-recycled slot are visited through their
            // own map entries, so release them first and keep the slab tight.
            let children = tree
                .get(id)
                .map(|node| node.children.clone())
                .unwrap_or_default();
            for child in children {
                self.discard_subtree(tree, child);
            }
            self.discard(id);
        }
    }

    fn discard_subtree(&mut self, tree: &UiTree, id: NodeId) {
        if let Some(node) = tree.get(id) {
            let children = node.children.clone();
            for child in children {
                self.discard_subtree(tree, child);
            }
        }
        self.discard(id);
    }

    /// Removes one slot's taffy node and forgets the mapping.
    fn discard(&mut self, id: NodeId) {
        if let Some(taffy_id) = self.map.get(id.0).copied().flatten() {
            let _ = self.taffy.remove(taffy_id);
        }
        if let Some(slot) = self.map.get_mut(id.0) {
            *slot = None;
        }
        if let Some(slot) = self.generations.get_mut(id.0) {
            *slot = u32::MAX;
        }
    }

    /// Creates missing taffy nodes, refreshes styles/contexts and re-attaches
    /// child lists that changed shape, leaving everything else to Taffy's own
    /// layout cache.
    fn reconcile(&mut self, tree: &mut UiTree, id: NodeId) -> Result<taffy::NodeId, LayoutError> {
        let node = tree
            .get(id)
            .ok_or_else(|| LayoutError(format!("missing node {}", id.0)))?;
        let is_text = node.text.is_some();
        let style = to_taffy_style(&node.style);
        let flags = node.flags;
        let children = node.children.clone();

        // Children first: a brand-new parent must be created with its list in
        // place, because Taffy has no "empty node that later gets children".
        let mut child_ids = Vec::with_capacity(children.len());
        for child in &children {
            child_ids.push(self.reconcile(tree, *child)?);
        }

        let taffy_id = match self.map[id.0] {
            Some(taffy_id) => {
                if flags.contains(NodeFlags::LAYOUT) {
                    self.taffy
                        .set_style(taffy_id, style)
                        .map_err(|error| LayoutError(error.to_string()))?;
                    // The measure context is refreshed only with LAYOUT, never
                    // with PAINT. `set_node_context` marks the node dirty, so
                    // tying it to PAINT dirtied every text leaf on every frame
                    // — paint is cleared by the scene pass, which runs later.
                    if let Some(text) = is_text
                        .then(|| tree.get(id).and_then(|node| node.text.clone()))
                        .flatten()
                    {
                        self.taffy
                            .set_node_context(
                                taffy_id,
                                Some(TextContext {
                                    text: text.text,
                                    style: text.style,
                                }),
                            )
                            .map_err(|error| LayoutError(error.to_string()))?;
                    }
                }
                if flags.contains(NodeFlags::TOPOLOGY) {
                    let current = self
                        .taffy
                        .children(taffy_id)
                        .map_err(|error| LayoutError(error.to_string()))?;
                    if current != child_ids {
                        self.taffy
                            .set_children(taffy_id, &child_ids)
                            .map_err(|error| LayoutError(error.to_string()))?;
                        self.counts.taffy_children_reattached += 1;
                    }
                    if let Some(node) = tree.get_mut(id) {
                        node.flags.remove(NodeFlags::TOPOLOGY);
                    }
                }
                taffy_id
            }
            None => {
                let created = if let Some(text) = is_text
                    .then(|| tree.get(id).and_then(|node| node.text.clone()))
                    .flatten()
                {
                    self.taffy
                        .new_leaf_with_context(
                            style,
                            TextContext {
                                text: text.text,
                                style: text.style,
                            },
                        )
                        .map_err(|error| LayoutError(error.to_string()))?
                } else if child_ids.is_empty() {
                    self.taffy
                        .new_leaf(style)
                        .map_err(|error| LayoutError(error.to_string()))?
                } else {
                    self.taffy
                        .new_with_children(style, &child_ids)
                        .map_err(|error| LayoutError(error.to_string()))?
                };
                self.map[id.0] = Some(created);
                self.generations[id.0] = tree
                    .get(id)
                    .ok_or_else(|| LayoutError(format!("missing node {}", id.0)))?
                    .generation;
                self.counts.taffy_nodes_created += 1;
                created
            }
        };
        Ok(taffy_id)
    }

    fn apply(
        &mut self,
        tree: &mut UiTree,
        id: NodeId,
        taffy_id: taffy::NodeId,
        origin: Point,
    ) -> Result<(), LayoutError> {
        let layout = *self
            .taffy
            .layout(taffy_id)
            .map_err(|error| LayoutError(error.to_string()))?;
        let rect = Rect::new(
            origin.x + layout.location.x,
            origin.y + layout.location.y,
            layout.size.width,
            layout.size.height,
        );
        let (children, descend) = {
            let node = tree
                .get_mut(id)
                .ok_or_else(|| LayoutError(format!("missing node {}", id.0)))?;
            self.counts.nodes_written += 1;
            let moved = node.rect != rect;
            if moved {
                self.counts.nodes_changed += 1;
                // A node that moved must be repainted, and marking it here is
                // how the runtime's damage fast path learns about it without a
                // second list to keep in sync: `apply` already visits exactly
                // the nodes whose rect differs, and PAINT is read after layout
                // and before the scene pass clears it. "Four nodes moved out of
                // 8000" must not degrade into "recompare all 8000".
                node.rect = rect;
                node.flags.insert(NodeFlags::PAINT);
            }
            // Cleared here instead of in a second pass over the whole tree:
            // the observer must not add an O(n) traversal of its own.
            node.flags.remove(NodeFlags::LAYOUT);
            let had_work = node
                .flags
                .intersects(NodeFlags::TOPOLOGY | NodeFlags::CONTENTS);
            node.flags.remove(NodeFlags::CONTENTS);
            // Descend only when this node's own rect moved (so every child's
            // origin changed with it) or when the subtree still owes work.
            // Skipping a clean subtree is the whole point of CONTENTS: without
            // it, `apply` costs a walk over every node on every frame.
            (node.children.clone(), moved || had_work)
        };
        if descend {
            for child in children {
                if let Some(child_taffy) = self.map[child.0] {
                    self.apply(tree, child, child_taffy, Point::new(rect.x, rect.y))?;
                }
            }
        }
        Ok(())
    }
}

impl Default for LayoutEngine {
    fn default() -> Self {
        Self::new()
    }
}

fn to_taffy_style(style: &crate::style::Style) -> TaffyStyle {
    TaffyStyle {
        display: match style.display {
            Display::Flex => taffy::style::Display::Flex,
            Display::Grid => taffy::style::Display::Grid,
            Display::None => taffy::style::Display::None,
        },
        flex_direction: match style.direction {
            FlexDirection::Row => TaffyDirection::Row,
            FlexDirection::Column => TaffyDirection::Column,
        },
        align_items: match style.align_items {
            Align::Start => AlignItems::FLEX_START,
            Align::Center => AlignItems::CENTER,
            Align::End => AlignItems::FLEX_END,
            Align::Stretch => AlignItems::STRETCH,
        },
        justify_content: match style.justify_content {
            Justify::Start => JustifyContent::FLEX_START,
            Justify::Center => JustifyContent::CENTER,
            Justify::End => JustifyContent::FLEX_END,
            Justify::Between => JustifyContent::SPACE_BETWEEN,
            Justify::Around => JustifyContent::SPACE_AROUND,
            Justify::Evenly => JustifyContent::SPACE_EVENLY,
        },
        grid_template_columns: style
            .grid_columns
            .iter()
            .map(|track| {
                GridTemplateComponent::Single(match track {
                    GridTrack::Fr(value) => fr(*value),
                    GridTrack::Px(value) => taffy::style_helpers::length(*value),
                })
            })
            .collect(),
        gap: TaffySize {
            width: length(style.gap),
            height: length(style.gap),
        },
        padding: rect(style.padding),
        margin: margin(style),
        size: TaffySize {
            width: dimension(style.width),
            height: dimension(style.height),
        },
        min_size: TaffySize {
            width: min_dimension(style.min_width),
            height: min_dimension(style.min_height),
        },
        max_size: TaffySize {
            width: min_dimension(style.max_width),
            height: min_dimension(style.max_height),
        },
        flex_grow: style.flex_grow,
        flex_shrink: style.flex_shrink,
        flex_basis: dimension(style.flex_basis),
        aspect_ratio: style.aspect_ratio,
        flex_wrap: if style.wrap {
            FlexWrap::Wrap
        } else {
            FlexWrap::NoWrap
        },
        position: match style.position {
            Position::Relative => TaffyPosition::Relative,
            Position::Absolute => TaffyPosition::Absolute,
        },
        inset: inset(style.inset),
        ..TaffyStyle::default()
    }
}

fn length(value: f32) -> TaffyLengthPercentage {
    TaffyLengthPercentage::length(value)
}

fn dimension(value: Dimension) -> taffy::style::Dimension {
    match value {
        Dimension::Auto => taffy::style::Dimension::auto(),
        Dimension::Px(px) => taffy::style::Dimension::length(px),
        Dimension::Percent(percent) => taffy::style::Dimension::percent(percent / 100.0),
    }
}

fn min_dimension(value: Dimension) -> TaffyLengthPercentageAuto {
    match value {
        Dimension::Auto => TaffyLengthPercentageAuto::auto(),
        Dimension::Px(px) => TaffyLengthPercentageAuto::length(px),
        Dimension::Percent(percent) => TaffyLengthPercentageAuto::percent(percent / 100.0),
    }
}

fn rect(insets: EdgeInsets) -> taffy::geometry::Rect<TaffyLengthPercentage> {
    taffy::geometry::Rect {
        left: length(insets.left),
        right: length(insets.right),
        top: length(insets.top),
        bottom: length(insets.bottom),
    }
}

fn margin(style: &Style) -> taffy::geometry::Rect<TaffyLengthPercentageAuto> {
    let auto = |value: bool, px: f32| {
        if value {
            TaffyLengthPercentageAuto::auto()
        } else {
            TaffyLengthPercentageAuto::length(px)
        }
    };
    taffy::geometry::Rect {
        left: auto(style.margin_left_auto, style.margin.left),
        right: auto(style.margin_right_auto, style.margin.right),
        top: auto(style.margin_top_auto, style.margin.top),
        bottom: auto(style.margin_bottom_auto, style.margin.bottom),
    }
}

fn inset(insets: EdgeInsetsAuto) -> taffy::geometry::Rect<TaffyLengthPercentageAuto> {
    taffy::geometry::Rect {
        left: lpa(insets.left),
        right: lpa(insets.right),
        top: lpa(insets.top),
        bottom: lpa(insets.bottom),
    }
}

fn lpa(value: OwnLpa) -> TaffyLengthPercentageAuto {
    match value {
        OwnLpa::Auto => TaffyLengthPercentageAuto::auto(),
        OwnLpa::Px(px) => TaffyLengthPercentageAuto::length(px),
        OwnLpa::Percent(percent) => TaffyLengthPercentageAuto::percent(percent / 100.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::element::Element;
    use crate::style::Style;

    struct NoText;

    impl TextMeasurer for NoText {
        fn measure(
            &self,
            _text: &str,
            _style: &TextStyle,
            _max_width: Option<f32>,
        ) -> MeasuredText {
            MeasuredText::default()
        }
    }

    #[test]
    fn row_gap_is_applied() {
        let mut root = Element::new("root").style(Style::row().size(100.0, 100.0).gap(10.0));
        root = root
            .child(Element::new("a").size(20.0, 10.0))
            .child(Element::new("b").size(20.0, 10.0));
        let mut tree = UiTree::from_element(root);
        let mut engine = LayoutEngine::new();
        engine
            .layout(&mut tree, Size::new(100.0, 100.0), &NoText)
            .expect("layout");

        let root = tree.get(NodeId(0)).unwrap();
        assert_eq!(root.rect.width, 100.0);
        let a = tree.get(NodeId(1)).unwrap();
        let b = tree.get(NodeId(2)).unwrap();
        assert_eq!(a.rect.x, 0.0);
        assert_eq!(b.rect.x, 30.0);
        assert_eq!(a.rect.width, 20.0);
    }

    #[test]
    fn padding_offsets_children() {
        let root = Element::new("root").style(Style::column().size(100.0, 100.0).padding(10.0));
        let root = root.child(Element::new("a").size(20.0, 20.0));
        let mut tree = UiTree::from_element(root);
        let mut engine = LayoutEngine::new();
        engine
            .layout(&mut tree, Size::new(100.0, 100.0), &NoText)
            .expect("layout");

        let a = tree.get(NodeId(1)).unwrap();
        assert_eq!(a.rect.x, 10.0);
        assert_eq!(a.rect.y, 10.0);
    }
}

#[cfg(test)]
mod abs_tests {
    use super::*;
    use crate::element::Element;
    use crate::style::Style;

    struct NoText;
    impl TextMeasurer for NoText {
        fn measure(
            &self,
            _text: &str,
            _style: &TextStyle,
            _max_width: Option<f32>,
        ) -> MeasuredText {
            MeasuredText::default()
        }
    }

    #[test]
    fn absolute_bottom_is_resolved() {
        let root = Element::new("root").style(Style::column().size(393.0, 852.0));
        let root = root.child(
            Element::new("nav")
                .absolute()
                .left(0.0)
                .right(0.0)
                .bottom(0.0)
                .width(393.0)
                .height(96.0),
        );
        let mut tree = UiTree::from_element(root);
        let mut engine = LayoutEngine::new();
        engine
            .layout(&mut tree, Size::new(393.0, 852.0), &NoText)
            .unwrap();
        let nav = tree.get(NodeId(1)).unwrap();
        println!("nav rect: {:?}", nav.rect);
        assert_eq!(nav.rect.y, 756.0);
    }
}
