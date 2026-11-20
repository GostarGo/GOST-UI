//! Retained node tree built from a declarative [`Element`] tree.

use std::fmt::Write as _;

use crate::element::{
    ClickAtHandler, ClickHandler, Element, InputHandler, PointerMoveHandler, Role, TextContent,
};
use crate::geometry::{Point, Rect};
use crate::path::IconData;
use crate::style::Style;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub usize);

/// What must be redone for this node on the next frame.
///
/// Kept as explicit bits rather than a blanket "dirty" flag because the whole
/// point of the split is that a text change must not imply a layout pass, and
/// a scroll must not imply either of them beyond paint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NodeFlags(u8);

impl NodeFlags {
    pub const NONE: Self = Self(0);
    /// The node's `Element` subtree must be re-run (state region changed).
    pub const BUILD: Self = Self(1 << 0);
    /// The node's style or measured content changed: layout must revisit it.
    pub const LAYOUT: Self = Self(1 << 1);
    /// The node's visual fields changed: only the scene range needs a rewrite.
    pub const PAINT: Self = Self(1 << 2);
    /// The semantics snapshot changed (role/label/state), used by A11y bridges.
    pub const A11Y: Self = Self(1 << 3);

    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }

    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }

    pub fn remove(&mut self, other: Self) {
        self.0 &= !other.0;
    }

    pub fn set(&mut self, other: Self, on: bool) {
        if on {
            self.insert(other);
        } else {
            self.remove(other);
        }
    }
}

impl std::ops::BitOr for NodeFlags {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

#[derive(Clone)]
pub struct UiNode {
    pub id: NodeId,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub tag: &'static str,
    pub key: Option<u64>,
    pub style: Style,
    pub text: Option<TextContent>,
    pub icon: Option<IconData>,
    pub aria_label: Option<String>,
    pub rect: Rect,
    pub on_click: Option<ClickHandler>,
    pub on_click_at: Option<ClickAtHandler>,
    pub on_pointer_move: Option<PointerMoveHandler>,
    pub on_input: Option<InputHandler>,
    pub focusable: bool,
    pub disabled: bool,
    pub selected: bool,
    pub role: Role,
    /// Set while the node still needs work this frame; cleared stage by stage.
    pub flags: NodeFlags,
}

impl std::fmt::Debug for UiNode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UiNode")
            .field("id", &self.id)
            .field("tag", &self.tag)
            .field("rect", &self.rect)
            .field("text", &self.text.as_ref().map(|t| &t.text))
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug, Default)]
pub struct UiTree {
    nodes: Vec<UiNode>,
    root: Option<NodeId>,
}

impl UiTree {
    pub fn from_element(root: Element) -> Self {
        let mut tree = Self {
            nodes: Vec::new(),
            root: None,
        };
        let id = tree.push(root, None);
        tree.root = Some(id);
        tree
    }

    fn push(&mut self, element: Element, parent: Option<NodeId>) -> NodeId {
        let id = NodeId(self.nodes.len());
        let Element {
            tag,
            classes: _,
            key,
            style,
            text,
            icon,
            aria_label,
            children,
            on_click,
            on_click_at,
            on_pointer_move,
            on_input,
            focusable,
            disabled,
            selected,
            role,
        } = element;

        self.nodes.push(UiNode {
            id,
            parent,
            children: Vec::new(),
            tag,
            key,
            style,
            text,
            icon,
            aria_label,
            rect: Rect::ZERO,
            on_click,
            on_click_at,
            on_pointer_move,
            on_input,
            focusable,
            disabled,
            selected,
            role,
            // Every freshly built node has no layout and no scene range yet.
            flags: NodeFlags::LAYOUT | NodeFlags::PAINT,
        });

        let child_ids: Vec<NodeId> = children
            .into_iter()
            .map(|child| self.push(child, Some(id)))
            .collect();
        self.nodes[id.0].children = child_ids;
        id
    }

    pub fn root(&self) -> Option<NodeId> {
        self.root
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn get(&self, id: NodeId) -> Option<&UiNode> {
        self.nodes.get(id.0)
    }

    pub fn get_mut(&mut self, id: NodeId) -> Option<&mut UiNode> {
        self.nodes.get_mut(id.0)
    }

    pub fn iter(&self) -> impl Iterator<Item = &UiNode> {
        self.nodes.iter()
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut UiNode> {
        self.nodes.iter_mut()
    }

    /// Finds the top-most interactive node at `point`.
    pub fn hit_test(&self, point: Point) -> Option<NodeId> {
        let root = self.root?;
        let root_rect = Rect::new(
            0.0,
            0.0,
            self.nodes[root.0].rect.width,
            self.nodes[root.0].rect.height,
        );
        self.hit_test_inner(root, point, root_rect)
    }

    fn hit_test_inner(&self, id: NodeId, point: Point, clip: Rect) -> Option<NodeId> {
        let node = self.nodes.get(id.0)?;
        if !clip.contains(point) || !node.rect.contains(point) {
            return None;
        }
        for &child in node.children.iter().rev() {
            let child_clip = if node.style.clip {
                clip.intersect(node.rect)
            } else {
                clip
            };
            if let Some(hit) = self.hit_test_inner(child, point, child_clip) {
                return Some(hit);
            }
        }
        if node.on_click.is_some()
            || node.on_click_at.is_some()
            || node.on_pointer_move.is_some()
            || node.on_input.is_some()
            || node.focusable
        {
            Some(id)
        } else {
            None
        }
    }

    /// Stable, human-readable layout dump used by snapshot tests and agents.
    pub fn layout_json(&self) -> String {
        let mut out = String::from("{\"nodes\":[");
        for (index, node) in self.nodes.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            let _ = write!(
                out,
                "{{\"id\":{},\"tag\":\"{}\",\"x\":{:.2},\"y\":{:.2},\"w\":{:.2},\"h\":{:.2}}}",
                node.id.0, node.tag, node.rect.x, node.rect.y, node.rect.width, node.rect.height
            );
        }
        out.push_str("]}");
        out
    }
}
