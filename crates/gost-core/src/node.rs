//! Retained node tree built from a declarative [`Element`] tree.

use std::fmt::Write as _;

use crate::element::{
    ClickAtHandler, ClickHandler, Element, HoverHandler, InputHandler, KeyDownHandler,
    PointerDownHandler, PointerMoveHandler, PointerUpHandler, Role, TextContent, WheelHandler,
};
use std::rc::Rc;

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
    /// The node's child *list* changed shape (insert/remove/reorder), so the
    /// layout engine must re-attach children instead of re-solving styles.
    /// Tracked apart from LAYOUT because re-attaching is a different, and far
    /// more expensive, operation than a style update.
    pub const TOPOLOGY: Self = Self(1 << 4);
    /// Some node in this subtree still owes work.
    ///
    /// Set on the ancestors of every dirty node so the layout pass can skip a
    /// clean subtree from the top instead of walking into it to discover, one
    /// node at a time, that nothing there changed.
    pub const CONTENTS: Self = Self(1 << 5);

    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }

    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Whether any of `other`'s bits are set.
    #[must_use]
    pub const fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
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
    /// Bumped whenever this arena slot is handed to a different node. Stale
    /// ids (focus, side-table entries) are detected by comparing it.
    pub generation: u32,
    /// False once the node was released by `sync`; the slot may be reused.
    pub alive: bool,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub tag: &'static str,
    pub key: Option<u64>,
    pub style: Style,
    pub text: Option<TextContent>,
    pub icon: Option<IconData>,
    /// Registered image for this node; `None` paints nothing.
    pub image: Option<(crate::image::ImageHandle, crate::image::ObjectFit)>,
    pub aria_label: Option<String>,
    pub rect: Rect,
    /// Paint-time offset for this node's descendants; see `Element::scroll`.
    pub scroll: Point,
    /// Runtime-owned scroll position. When set, the description's scroll value
    /// is ignored for this node: the wheel/fling moved the content, and the
    /// user's scroll position must survive app rebuilds of the same widget.
    /// Cleared when the slot is recycled for a different node.
    pub scroll_override: Option<f32>,
    /// If set, this node's subtree is re-described when the state changes.
    pub region: Option<crate::element::RegionBinding>,
    /// Seed value for an editable field; see `Element::input_seed`.
    pub input_seed: Option<String>,
    /// True on the root of a keyboard scope (modal dialog).
    pub focus_scope: bool,
    pub on_click: Option<ClickHandler>,
    pub on_click_at: Option<ClickAtHandler>,
    pub on_pointer_move: Option<PointerMoveHandler>,
    pub on_input: Option<InputHandler>,
    /// Routed handlers; see `Element`'s fields of the same name.
    pub on_pointer_down: Option<PointerDownHandler>,
    pub on_pointer_up: Option<PointerUpHandler>,
    pub on_pointer_enter: Option<HoverHandler>,
    pub on_pointer_leave: Option<HoverHandler>,
    pub on_key_down: Option<KeyDownHandler>,
    pub on_wheel: Option<WheelHandler>,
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

/// Pointer equality for a boxed handler.
///
/// `Rc<dyn Fn …>` cannot be compared structurally, and cloning the old value
/// to "diff" it would cost more than the sync it measures. Identity is enough
/// here: the only question is whether the description handed us a different
/// closure object than the node already holds.
fn handlers_eq<T: ?Sized>(current: &Option<Rc<T>>, next: &Option<Rc<T>>) -> bool {
    match (current, next) {
        (None, None) => true,
        (Some(a), Some(b)) => Rc::ptr_eq(a, b),
        _ => false,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SyncReport {
    /// Nodes whose paint-time scroll offset changed. Tracked apart from
    /// `updated` because a scroll step changes no node's own content yet
    /// changes every visible primitive below it, so damage must be recomputed
    /// in full. The runtime learned this the hard way:
    /// `scroll_frame_equals_full_repaint_pixel_for_pixel` failed against a
    /// fast path that only knew about `set_scroll`.
    pub scrolled: usize,
    /// Existing nodes whose fields were written in place.
    pub updated: usize,
    /// Nodes constructed from a new `Element`.
    pub built: usize,
    /// Nodes released because nothing in the new tree matched them.
    pub dropped: usize,
    /// Reused nodes whose position among their siblings changed.
    pub moved: usize,
    /// Nodes that got a *different* closure object this frame.
    ///
    /// Tracked separately because every widget `build()` allocates fresh
    /// handlers: counting them as updates would make `updated` measure
    /// allocation noise rather than real work, and the locality gate would
    /// pass or fail for the wrong reason.
    pub handlers_replaced: usize,
}

#[derive(Clone, Debug, Default)]
pub struct UiTree {
    nodes: Vec<UiNode>,
    /// Released arena slots, reused by `build` so a churning list does not
    /// grow the arena forever.
    free: Vec<usize>,
    root: Option<NodeId>,
}

impl UiTree {
    /// Builds a tree from scratch. Snapshot and headless callers use this;
    /// the live frame path is [`UiTree::sync`].
    pub fn from_element(root: Element) -> Self {
        let mut tree = Self::default();
        let mut report = SyncReport::default();
        let id = tree.build(root, None, &mut report);
        let _ = report;
        tree.root = Some(id);
        tree
    }

    /// Reconciles the retained tree with a new `Element` description, keeping
    /// the `NodeId` of everything that survived.
    ///
    /// Matching rules, in order:
    /// 1. different `tag` or different explicit key on the same slot: the old
    ///    subtree is dropped and a new one built — a tag change *is* an
    ///    identity change, which is why `Text` -> `RichText` in place loses
    ///    focus and scroll;
    /// 2. explicit keys match across positions, so reordering keeps state;
    /// 3. unkeyed children match positionally among the remaining unkeyed
    ///    siblings.
    pub fn sync(&mut self, element: Element) -> SyncReport {
        let mut report = SyncReport::default();
        let reusable = match self.root {
            Some(root) => self
                .get(root)
                .is_some_and(|node| node.tag == element.tag && node.key == element.key),
            None => false,
        };
        if reusable {
            // unwrap: `reusable` only when root is Some and alive.
            let root = self.root.expect("root present");
            self.update(root, element, &mut report);
        } else {
            if let Some(root) = self.root.take() {
                self.free_subtree(root, &mut report);
            }
            let id = self.build(element, None, &mut report);
            self.root = Some(id);
        }
        report
    }

    /// Takes an arena slot, preferring a released one so long-lived apps with
    /// list churn keep a bounded tree.
    fn alloc(&mut self) -> NodeId {
        if let Some(index) = self.free.pop() {
            self.nodes[index].generation += 1;
            return NodeId(index);
        }
        NodeId(self.nodes.len())
    }

    fn build(
        &mut self,
        element: Element,
        parent: Option<NodeId>,
        report: &mut SyncReport,
    ) -> NodeId {
        let id = self.alloc();
        report.built += 1;
        let Element {
            tag,
            classes: _,
            key,
            style,
            text,
            icon,
            aria_label,
            image,
            scroll,
            children,
            on_click,
            on_click_at,
            on_pointer_move,
            on_input,
            on_pointer_down,
            on_pointer_up,
            on_pointer_enter,
            on_pointer_leave,
            on_key_down,
            on_wheel,
            focusable,
            disabled,
            selected,
            role,
            region,
            input_seed,
            focus_scope,
        } = element;

        if id.0 == self.nodes.len() {
            self.nodes.push(UiNode {
                id,
                generation: 0,
                alive: true,
                parent,
                children: Vec::new(),
                tag,
                key,
                style,
                text,
                icon,
                aria_label,
                image,
                rect: Rect::ZERO,
                scroll,
                scroll_override: None,
                on_click,
                on_click_at,
                on_pointer_move,
                on_input,
                on_pointer_down,
                on_pointer_up,
                on_pointer_enter,
                on_pointer_leave,
                on_key_down,
                on_wheel,
                focusable,
                disabled,
                selected,
                role,
                region,
                input_seed,
                focus_scope,
                flags: NodeFlags::LAYOUT | NodeFlags::PAINT,
            });
        } else {
            let slot = &mut self.nodes[id.0];
            *slot = UiNode {
                id,
                generation: slot.generation,
                alive: true,
                parent,
                children: Vec::new(),
                tag,
                key,
                style,
                text,
                icon,
                aria_label,
                image,
                rect: Rect::ZERO,
                scroll,
                scroll_override: None,
                on_click,
                on_click_at,
                on_pointer_move,
                on_input,
                on_pointer_down,
                on_pointer_up,
                on_pointer_enter,
                on_pointer_leave,
                on_key_down,
                on_wheel,
                focusable,
                disabled,
                selected,
                role,
                region,
                input_seed,
                focus_scope,
                flags: NodeFlags::LAYOUT | NodeFlags::PAINT,
            };
        }

        let child_ids: Vec<NodeId> = children
            .into_iter()
            .map(|child| self.build(child, Some(id), report))
            .collect();
        self.nodes[id.0].children = child_ids;
        self.mark_ancestors(id, NodeFlags::CONTENTS);
        id
    }

    /// Marks every ancestor of `id` as containing pending work. Idempotent and
    /// cheap: it stops walking as soon as it meets a node already marked, which
    /// is the common case when several children of one parent changed.
    fn mark_ancestors(&mut self, id: NodeId, flags: NodeFlags) {
        let mut current = self.get(id).and_then(|node| node.parent);
        while let Some(parent) = current {
            let node = &mut self.nodes[parent.0];
            if node.flags.contains(flags) {
                return;
            }
            node.flags.insert(flags);
            current = node.parent;
        }
    }

    /// Reconciles one existing node's subtree against a new description.
    ///
    /// Used by the runtime to re-run a single state region without touching
    /// the rest of the tree. When the description changed kind (its root tag
    /// differs from the node's), the node keeps its identity and only its
    /// children are reconciled: dropping and re-inserting the node itself
    /// would throw away focus and scroll for a change the parent never asked
    /// for.
    pub fn sync_node(&mut self, id: NodeId, element: Element) -> SyncReport {
        let mut report = SyncReport::default();
        if !self.is_alive(id) {
            report.built += 1;
            return report;
        }
        if self.nodes[id.0].tag == element.tag {
            self.update(id, element, &mut report);
        } else {
            // Same slot, different kind: the contents below change, the slot
            // and its own style do not.
            self.sync_children(id, element.children, &mut report);
        }
        report
    }

    /// Writes a matched node's fields and reconciles its children.
    fn update(&mut self, id: NodeId, element: Element, report: &mut SyncReport) {
        let Element {
            tag: _,
            classes: _,
            key,
            style,
            text,
            icon,
            aria_label,
            image,
            scroll,
            children,
            on_click,
            on_click_at,
            on_pointer_move,
            on_input,
            on_pointer_down,
            on_pointer_up,
            on_pointer_enter,
            on_pointer_leave,
            on_key_down,
            on_wheel,
            focusable,
            disabled,
            selected,
            role,
            region,
            input_seed,
            focus_scope,
        } = element;

        // Every rebuild allocates fresh closures, so handler identity is
        // compared by pointer and tracked separately: swapping in an equal
        // handler must not look like a content change to the counters, or
        // `rebuilt_nodes` measures allocation noise instead of real work.
        let handlers_same = handlers_eq(&self.nodes[id.0].on_click, &on_click)
            && handlers_eq(&self.nodes[id.0].on_click_at, &on_click_at)
            && handlers_eq(&self.nodes[id.0].on_pointer_move, &on_pointer_move)
            && handlers_eq(&self.nodes[id.0].on_input, &on_input)
            && handlers_eq(&self.nodes[id.0].on_pointer_down, &on_pointer_down)
            && handlers_eq(&self.nodes[id.0].on_pointer_up, &on_pointer_up)
            && handlers_eq(&self.nodes[id.0].on_pointer_enter, &on_pointer_enter)
            && handlers_eq(&self.nodes[id.0].on_pointer_leave, &on_pointer_leave)
            && handlers_eq(&self.nodes[id.0].on_key_down, &on_key_down)
            && handlers_eq(&self.nodes[id.0].on_wheel, &on_wheel);
        if !handlers_same {
            report.handlers_replaced += 1;
        }

        let node = &mut self.nodes[id.0];
        let style_changed = node.style != style;
        let text_changed = node.text != text;
        // Compared before `visual_changed`: a scroll step repaints and moves
        // hit-testing, but it is not a layout input (see `Element::scroll`).
        let scroll_changed = node.scroll != scroll;
        // Region identity is the state, not the closure: `view()` allocates a
        // fresh `Rc<dyn Fn>` every frame, so comparing closure pointers would
        // mark every region node dirty each frame and undo the whole point of
        // A2b. Same state => adopt the newer closure silently; a state that
        // appeared or disappeared is a structural change worth flagging.
        let region_changed = match (&node.region, &region) {
            (Some(current), Some(next)) => current.probe.id() != next.probe.id(),
            (None, None) => false,
            _ => true,
        };
        let visual_changed = style_changed
            || text_changed
            || scroll_changed
            || region_changed
            || node.icon != icon
            || node.aria_label != aria_label
            || node.disabled != disabled
            || node.selected != selected
            || node.role != role
            || node.focusable != focusable;
        if style_changed || text_changed {
            node.flags.insert(NodeFlags::LAYOUT);
        }
        // Visual fields are compared cheaply and any difference marks the node
        // for a scene rewrite limited to its own primitive range.
        if visual_changed {
            node.flags.insert(NodeFlags::PAINT);
        }
        if style_changed || text_changed || visual_changed || region_changed {
            report.updated += 1;
        }
        if node.key != key {
            node.key = key;
        }
        if style_changed {
            node.style = style;
        }
        if text_changed {
            node.text = text;
        }
        if node.icon != icon {
            node.icon = icon;
        }
        if node.image != image {
            node.image = image;
        }
        if scroll_changed {
            // A runtime-owned override (the user's wheel/fling position) beats
            // the description: rebuilding the same widget must not jump the
            // content back to the offset the code compiled in. Cleared
            // explicitly by the runtime when the node dies.
            node.scroll = match node.scroll_override {
                Some(y) => Point::new(node.scroll.x, y),
                None => scroll,
            };
            report.scrolled += 1;
        }
        if region_changed {
            node.flags.insert(NodeFlags::BUILD);
        }
        node.region = region;
        node.input_seed = input_seed;
        node.focus_scope = focus_scope;
        if node.aria_label != aria_label {
            node.aria_label = aria_label;
        }
        if !handlers_same {
            node.on_click = on_click;
            node.on_click_at = on_click_at;
            node.on_pointer_move = on_pointer_move;
            node.on_input = on_input;
            node.on_pointer_down = on_pointer_down;
            node.on_pointer_up = on_pointer_up;
            node.on_pointer_enter = on_pointer_enter;
            node.on_pointer_leave = on_pointer_leave;
            node.on_key_down = on_key_down;
            node.on_wheel = on_wheel;
        }
        node.focusable = focusable;
        node.disabled = disabled;
        node.selected = selected;
        node.role = role;

        // Marking happens once the borrow of `node` is over: the layout pass
        // cannot tell from a single node whether its subtree is clean, so the
        // ancestor chain has to carry that fact for the walk to skip anything.
        if style_changed || text_changed || visual_changed {
            self.mark_ancestors(id, NodeFlags::CONTENTS);
        }

        self.sync_children(id, children, report);
    }

    /// Matches the child list by key, then positionally for unkeyed siblings.
    fn sync_children(&mut self, parent: NodeId, children: Vec<Element>, report: &mut SyncReport) {
        let old = self.nodes[parent.0].children.clone();

        let mut by_key: std::collections::HashMap<u64, NodeId> = std::collections::HashMap::new();
        let mut unkeyed: Vec<NodeId> = Vec::new();
        for &child in &old {
            match self.nodes[child.0].key {
                Some(key) => {
                    by_key.insert(key, child);
                }
                None => unkeyed.push(child),
            }
        }

        let mut next: Vec<NodeId> = Vec::with_capacity(children.len());
        for element in children {
            // Only an explicit key may match across positions; otherwise the
            // first still-compatible unkeyed sibling is reused.
            let candidate = match element.key {
                Some(key) => by_key.remove(&key),
                None => unkeyed
                    .iter()
                    .position(|candidate| self.nodes[candidate.0].tag == element.tag)
                    .map(|index| unkeyed.remove(index)),
            };

            match candidate {
                Some(found) if self.nodes[found.0].tag == element.tag => {
                    self.update(found, element, report);
                    next.push(found);
                }
                // Same key but a different widget: identity claims a match,
                // the tag says otherwise. Drop and rebuild — losing state here
                // is the documented consequence of reusing a key.
                Some(found) => {
                    self.free_subtree(found, report);
                    next.push(self.build(element, Some(parent), report));
                }
                None => next.push(self.build(element, Some(parent), report)),
            }
        }

        // `moved` counts slots whose occupant differs from last frame.
        report.moved += next
            .iter()
            .zip(old.iter())
            .filter(|(current, previous)| current != previous)
            .count();

        // Unmatched leftovers release their whole subtrees.
        for child in by_key.values().chain(unkeyed.iter()) {
            self.free_subtree(*child, report);
        }

        if next != old {
            self.nodes[parent.0].flags.insert(NodeFlags::TOPOLOGY);
            self.mark_ancestors(parent, NodeFlags::CONTENTS);
        }
        self.nodes[parent.0].children = next;
    }

    /// Releases a node and its descendants for slot reuse.
    fn free_subtree(&mut self, id: NodeId, report: &mut SyncReport) {
        let children = self.nodes[id.0].children.clone();
        for child in children {
            self.free_subtree(child, report);
        }
        if self.nodes[id.0].alive {
            let node = &mut self.nodes[id.0];
            node.alive = false;
            node.children.clear();
            node.parent = None;
            // A released slot must hold on to nothing. Without this the dead
            // slot keeps closures, text and the state region alive until the
            // arena happens to reuse it: navigating away from a screen used to
            // keep that screen's `State` reachable from the arena, which is a
            // leak you only see in a long session.
            node.key = None;
            node.style = Style::default();
            node.text = None;
            node.icon = None;
            node.aria_label = None;
            node.region = None;
            node.on_click = None;
            node.on_click_at = None;
            node.on_pointer_move = None;
            node.on_input = None;
            node.on_pointer_down = None;
            node.on_pointer_up = None;
            node.on_pointer_enter = None;
            node.on_pointer_leave = None;
            node.on_key_down = None;
            node.on_wheel = None;
            node.rect = Rect::ZERO;
            node.flags = NodeFlags::NONE;
            self.free.push(id.0);
            report.dropped += 1;
        }
    }

    pub fn root(&self) -> Option<NodeId> {
        self.root
    }

    /// Slots in the arena, including released ones. Layout sizes its side
    /// vectors from this.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Nodes that are part of the live tree.
    #[must_use]
    pub fn live_len(&self) -> usize {
        self.nodes.iter().filter(|node| node.alive).count()
    }

    pub fn is_empty(&self) -> bool {
        self.root.is_none()
    }

    #[must_use]
    pub fn is_alive(&self, id: NodeId) -> bool {
        self.nodes.get(id.0).is_some_and(|node| node.alive)
    }

    /// Current generation of a slot; 0 when the id is unknown.
    #[must_use]
    pub fn generation(&self, id: NodeId) -> u32 {
        self.nodes
            .get(id.0)
            .map(|node| node.generation)
            .unwrap_or(0)
    }

    pub fn get(&self, id: NodeId) -> Option<&UiNode> {
        self.nodes.get(id.0).filter(|node| node.alive)
    }

    pub fn get_mut(&mut self, id: NodeId) -> Option<&mut UiNode> {
        self.nodes.get_mut(id.0).filter(|node| node.alive)
    }

    /// Live nodes, in arena order.
    pub fn iter(&self) -> impl Iterator<Item = &UiNode> {
        self.nodes.iter().filter(|node| node.alive)
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut UiNode> {
        self.nodes.iter_mut().filter(|node| node.alive)
    }

    /// Where a node is actually painted: its layout rect minus the scroll of
    /// every ancestor.
    ///
    /// This is the single place that translates layout space into painted
    /// space. hit-testing, accessibility bounds and the scene pass must all
    /// agree on it — ADR-019 is precisely about not letting them drift, since
    /// the visible symptom would be "shows one row, clicks another".
    #[must_use]
    pub fn painted_rect(&self, id: NodeId) -> Option<Rect> {
        let mut rect = self.get(id)?.rect;
        let mut current = self.get(id)?.parent;
        while let Some(node) = current.and_then(|parent| self.get(parent)) {
            rect.x -= node.scroll.x;
            rect.y -= node.scroll.y;
            current = node.parent;
        }
        Some(rect)
    }

    /// Finds the top-most interactive node at a *painted* point.
    ///
    /// Comparison happens in painted space throughout: the query point is
    /// never translated into layout coordinates, because a scroll container's
    /// own clip belongs to the painted space while its children additionally
    /// shift by the container's own scroll. Mixing the two frames is the bug
    /// this comment exists to prevent.
    #[must_use]
    pub fn hit_test(&self, point: Point) -> Option<NodeId> {
        let root = self.root?;
        let root_rect = self.painted_rect(root)?;
        self.hit_test_inner(root, point, root_rect, Point::ZERO)
    }

    /// Runtime write of one node's paint-time scroll, taking ownership of it.
    /// Returns whether the offset actually changed. Also updates `node.scroll`
    /// directly, so the next painted frame moves without waiting for a sync.
    pub fn set_scroll_override(&mut self, id: NodeId, x: f32, y: f32) -> bool {
        let Some(node) = self.nodes.get_mut(id.0) else {
            return false;
        };
        if !node.alive {
            return false;
        }
        let changed = node.scroll.y != y || node.scroll.x != x;
        node.scroll = Point::new(x, y);
        node.scroll_override = Some(y);
        changed
    }

    /// Whether any live node still needs geometry.
    ///
    /// A scan over flags is cheap (microseconds for tens of thousands of
    /// nodes); what it saves is a Taffy solve, which is not. Without this the
    /// framework re-laid-out the whole screen for a caret blink: measured at
    /// 2 000 rows, a paint-only frame cost 7.3 ms and rewrote 2 003 rects,
    /// because marking an ancestor `CONTENTS` gives the walk no way to tell
    /// which child subtree actually changed.
    #[must_use]
    pub fn has_layout_work(&self) -> bool {
        let wanted = NodeFlags::LAYOUT | NodeFlags::TOPOLOGY | NodeFlags::BUILD;
        self.nodes
            .iter()
            .filter(|node| node.alive)
            .any(|node| node.flags.intersects(wanted))
    }

    /// The ancestor chain under a painted point, root first.
    ///
    /// Routing needs the whole chain: bubbling, capture and "did this frame
    /// change what is hovered" are all statements about ancestors, not just
    /// about the leaf. A single `hit_test` result cannot express them, which
    /// is why the old click path could only ever be "the leaf owns it".
    #[must_use]
    pub fn hit_chain(&self, point: Point) -> Vec<NodeId> {
        let mut chain = Vec::new();
        let Some(root) = self.root else {
            return chain;
        };
        let root_rect = self.painted_rect(root).unwrap_or(Rect::new(
            0.0,
            0.0,
            self.nodes[root.0].rect.width,
            0.0,
        ));
        self.hit_chain_inner(root, point, root_rect, Point::ZERO, &mut chain);
        chain
    }

    fn hit_chain_inner(
        &self,
        id: NodeId,
        point: Point,
        clip: Rect,
        ancestor_scroll: Point,
        chain: &mut Vec<NodeId>,
    ) {
        let Some(node) = self.get(id) else {
            return;
        };
        let painted = Rect::new(
            node.rect.x - ancestor_scroll.x,
            node.rect.y - ancestor_scroll.y,
            node.rect.width,
            node.rect.height,
        );
        if !clip.contains(point) || !painted.contains(point) {
            // The point misses this subtree entirely; it cannot be on the
            // chain of anything inside it.
            return;
        }
        chain.push(id);
        let below = Point::new(
            ancestor_scroll.x + node.scroll.x,
            ancestor_scroll.y + node.scroll.y,
        );
        let child_clip = if node.style.clip {
            clip.intersect(painted)
        } else {
            clip
        };
        // Reverse order: the last painted child wins, matching `hit_test`.
        for &child in node.children.iter().rev() {
            let before = chain.len();
            self.hit_chain_inner(child, point, child_clip, below, chain);
            if chain.len() > before {
                // A deeper node claimed the point; the walk continues so the
                // chain stays root-first, and siblings that missed stay out.
                break;
            }
        }
    }

    fn hit_test_inner(
        &self,
        id: NodeId,
        point: Point,
        clip: Rect,
        ancestor_scroll: Point,
    ) -> Option<NodeId> {
        let node = self.get(id)?;
        let painted = Rect::new(
            node.rect.x - ancestor_scroll.x,
            node.rect.y - ancestor_scroll.y,
            node.rect.width,
            node.rect.height,
        );
        if !clip.contains(point) || !painted.contains(point) {
            return None;
        }
        // This node's scroll applies to its descendants, not to its own frame.
        let below = Point::new(
            ancestor_scroll.x + node.scroll.x,
            ancestor_scroll.y + node.scroll.y,
        );
        for &child in node.children.iter().rev() {
            let child_clip = if node.style.clip {
                clip.intersect(painted)
            } else {
                clip
            };
            if let Some(hit) = self.hit_test_inner(child, point, child_clip, below) {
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
        for (index, node) in self.iter().enumerate() {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn leaf(tag: &'static str, text: &str) -> Element {
        Element::new(tag).label(text)
    }

    fn keyed(tag: &'static str, text: &str, key: u64) -> Element {
        Element::new(tag).label(text).key(key)
    }

    fn tree(elements: Vec<Element>) -> UiTree {
        UiTree::from_element(Element::new("root").children(elements))
    }

    #[test]
    fn from_element_builds_every_node_once() {
        let tree = tree(vec![leaf("a", "1"), leaf("b", "2")]);
        assert_eq!(tree.live_len(), 3);
        assert_eq!(tree.len(), 3, "no slots are free yet");
    }

    #[test]
    fn sync_reuses_nodes_and_allocates_nothing() {
        let mut tree = tree(vec![leaf("a", "1"), leaf("b", "2")]);
        let before: Vec<NodeId> = tree.iter().map(|node| node.id).collect();
        let report =
            tree.sync(Element::new("root").children(vec![leaf("a", "updated"), leaf("b", "2")]));
        assert_eq!(report.built, 0, "nothing new was described");
        assert_eq!(report.dropped, 0);
        // Only the node whose text differs counts as written. Counting every
        // visited node as updated would let the locality gate pass while the
        // engine still touched the whole tree.
        assert_eq!(report.updated, 1, "only the changed node is rewritten");
        let after: Vec<NodeId> = tree.iter().map(|node| node.id).collect();
        assert_eq!(before, after, "ids must survive an in-place update");
        assert_eq!(
            tree.get(after[1]).unwrap().text.as_ref().unwrap().text,
            "updated"
        );
    }

    #[test]
    fn identical_sync_reports_no_work() {
        struct NoText;
        impl crate::text::TextMeasurer for NoText {
            fn measure(
                &self,
                _text: &str,
                _style: &crate::style::TextStyle,
                _max_width: Option<f32>,
            ) -> crate::text::MeasuredText {
                crate::text::MeasuredText::default()
            }
        }

        let mut tree = tree(vec![leaf("a", "1"), leaf("b", "2")]);
        let mut engine = crate::layout::LayoutEngine::new();
        engine
            .layout(&mut tree, crate::geometry::Size::new(100.0, 100.0), &NoText)
            .expect("first layout");

        let report = tree.sync(Element::new("root").children(vec![leaf("a", "1"), leaf("b", "2")]));
        assert_eq!(
            report,
            SyncReport::default(),
            "re-syncing the same description must not report any work"
        );
        engine
            .layout(&mut tree, crate::geometry::Size::new(100.0, 100.0), &NoText)
            .expect("second layout");
        // LAYOUT is cleared by the layout pass, not by `sync`, so this asserts
        // the pair together: an unchanged sync must not re-dirty anything.
        for node in tree.iter() {
            assert!(
                !node.flags.contains(NodeFlags::LAYOUT),
                "an unchanged sync re-dirtied {:?} for layout",
                node.tag
            );
        }
    }

    #[test]
    fn unkeyed_children_match_by_position() {
        let mut tree = tree(vec![leaf("row", "a"), leaf("row", "b")]);
        tree.sync(Element::new("root").children(vec![leaf("row", "b"), leaf("row", "a")]));
        let texts: Vec<String> = tree
            .iter()
            .filter(|node| node.tag == "row")
            .map(|node| node.text.as_ref().unwrap().text.clone())
            .collect();
        // Positional matching means swapping data keeps the node and swaps its
        // content — the documented cost of not providing keys.
        assert_eq!(texts, vec!["b".to_owned(), "a".to_owned()]);
    }

    #[test]
    fn keyed_children_follow_the_data_when_reordered() {
        let mut tree = tree(vec![
            keyed("row", "first", 1),
            keyed("row", "second", 2),
            keyed("row", "third", 3),
        ]);
        let ids: Vec<(u64, NodeId)> = tree
            .iter()
            .filter(|node| node.tag == "row")
            .map(|node| (node.key.unwrap(), node.id))
            .collect();
        let report = tree.sync(Element::new("root").children(vec![
            keyed("row", "third", 3),
            keyed("row", "first", 1),
            keyed("row", "second", 2),
        ]));
        assert_eq!(report.built, 0, "keys must find the existing nodes");
        assert_eq!(report.dropped, 0);
        assert_eq!(report.moved, 3, "all three slots changed occupant");
        let after: Vec<(u64, NodeId)> = tree
            .iter()
            .filter(|node| node.tag == "row")
            .map(|node| (node.key.unwrap(), node.id))
            .collect();
        for (key, id) in &ids {
            assert!(
                after.contains(&(*key, *id)),
                "key {key} lost its NodeId after a reorder"
            );
        }
        let order: Vec<u64> = tree
            .get(tree.root().unwrap())
            .unwrap()
            .children
            .iter()
            .map(|id| tree.get(*id).unwrap().key.unwrap())
            .collect();
        assert_eq!(order, vec![3, 1, 2], "visual order must follow the data");
    }

    #[test]
    fn inserting_a_keyed_row_builds_exactly_one_node() {
        let mut tree = tree(vec![keyed("row", "a", 1), keyed("row", "b", 2)]);
        let report = tree.sync(Element::new("root").children(vec![
            keyed("row", "a", 1),
            keyed("row", "new", 9),
            keyed("row", "b", 2),
        ]));
        assert_eq!(report.built, 1);
        assert_eq!(report.dropped, 0);
    }

    #[test]
    fn removing_a_keyed_row_drops_its_whole_subtree() {
        let inner = Element::new("row").key(7u64).child(leaf("text", "x"));
        let mut tree =
            UiTree::from_element(Element::new("root").child(inner).child(leaf("keep", "k")));
        let before = tree.live_len();
        let report = tree.sync(Element::new("root").child(leaf("keep", "k")));
        assert_eq!(report.dropped, 2, "row plus its child");
        assert_eq!(tree.live_len(), before - 2);
    }

    #[test]
    fn tag_change_is_an_identity_change() {
        let mut tree = tree(vec![leaf("text", "hello")]);
        let report = tree.sync(Element::new("root").child(Element::new("richtext").label("hello")));
        assert_eq!(report.built, 1, "a different tag must not be reused");
        assert_eq!(report.dropped, 1);
    }

    #[test]
    fn root_tag_change_replaces_the_tree() {
        let mut tree = UiTree::from_element(Element::new("page").child(leaf("a", "1")));
        let report = tree.sync(Element::new("sheet").child(leaf("a", "1")));
        assert_eq!(report.dropped, 2, "old root and child");
        assert_eq!(report.built, 2);
        assert_eq!(tree.live_len(), 2);
    }

    #[test]
    fn released_slots_are_recycled_not_appended() {
        let mut tree = tree(vec![
            keyed("row", "1", 1),
            keyed("row", "2", 2),
            keyed("row", "3", 3),
        ]);
        // Builds happen before the leftovers are freed, so the arena ceiling is
        // live + the largest simultaneous mismatch, not live itself. What must
        // hold is that it converges: 50 rounds of churn may not keep growing it.
        let mut sizes = Vec::new();
        for round in 0..50u64 {
            tree.sync(Element::new("root").children(vec![
                keyed("row", "x", 100 + round),
                keyed("row", "y", 200 + round),
            ]));
            tree.sync(Element::new("root").children(vec![
                keyed("row", "x", 300 + round),
                keyed("row", "y", 400 + round),
                keyed("row", "z", 500 + round),
            ]));
            sizes.push(tree.len());
        }
        assert_eq!(
            &sizes[4],
            sizes.last().unwrap(),
            "arena still grows after churn: {:?}",
            &sizes[4..]
        );
        assert_eq!(tree.live_len(), 4, "root plus three rows");
    }

    #[test]
    fn reused_slot_gets_a_new_generation() {
        let mut tree = tree(vec![keyed("row", "a", 1)]);
        let id = tree.get(tree.root().unwrap()).unwrap().children[0];
        let first = tree.generation(id);
        // First sync frees the slot; the next one hands it to a different row.
        tree.sync(Element::new("root").children(vec![keyed("row", "gone", 2)]));
        tree.sync(Element::new("root").children(vec![keyed("row", "back", 3)]));
        assert!(tree.is_alive(id), "the freed slot should have been reused");
        assert_eq!(
            tree.get(id).unwrap().key,
            Some(3),
            "the reused slot now holds a different row"
        );
        assert_ne!(
            first,
            tree.generation(id),
            "a recycled slot must be distinguishable from the node it used to hold"
        );
    }

    #[test]
    fn dead_nodes_leave_the_iterator_and_lookups() {
        let mut tree = tree(vec![keyed("row", "a", 1), leaf("keep", "k")]);
        let doomed = tree.get(tree.root().unwrap()).unwrap().children[0];
        tree.sync(Element::new("root").child(leaf("keep", "k")));
        assert!(!tree.is_alive(doomed));
        assert!(tree.get(doomed).is_none());
        assert!(!tree.iter().any(|node| node.id == doomed));
        assert!(!tree.layout_json().contains("\"row\""));
    }

    #[test]
    fn sync_marks_only_changed_nodes() {
        let mut tree = tree(vec![leaf("a", "1"), leaf("b", "2")]);
        for node in tree.iter_mut() {
            node.flags = NodeFlags::NONE;
        }
        tree.sync(Element::new("root").children(vec![leaf("a", "changed"), leaf("b", "2")]));
        let flagged: Vec<&str> = tree
            .iter()
            .filter(|node| node.flags.contains(NodeFlags::LAYOUT))
            .map(|node| node.tag)
            .collect();
        assert_eq!(
            flagged,
            vec!["a"],
            "an untouched node must not ask for a layout pass"
        );
    }
}
