//! Build → layout → scene → paint pipeline shared by native, web and snapshots.
//!
//! State-driven updates live in [`state`]: a changed value re-runs only the
//! region that declared it.

#![forbid(unsafe_code)]

pub mod state;

use std::path::Path;
use std::rc::Rc;

use gost_core::geometry::{Point, Size};
use gost_core::node::UiTree;
use gost_core::{Element, EventFlow, InputEvent, LayoutEngine, NodeId, Theme};
use gost_render::{Damage, Renderer, Scene, build_scene};
use gost_render_cpu::{CpuRenderer, RenderError};
use gost_text::FontRegistry;
pub use state::State;

#[derive(Debug)]
pub enum RuntimeError {
    Layout(gost_core::LayoutError),
    Render(RenderError),
}

impl std::fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Layout(error) => write!(f, "layout: {error}"),
            Self::Render(error) => write!(f, "render: {error}"),
        }
    }
}

impl std::error::Error for RuntimeError {}

impl From<gost_core::LayoutError> for RuntimeError {
    fn from(error: gost_core::LayoutError) -> Self {
        Self::Layout(error)
    }
}

impl From<RenderError> for RuntimeError {
    fn from(error: RenderError) -> Self {
        Self::Render(error)
    }
}

/// Per-node interaction state that must survive a rebuild.
///
/// It lives beside the tree, not inside `UiNode`, because the fields that
/// change on hover or scroll must not dirty the fields the scene builder reads
/// every frame, and because a rebuilt node legitimately keeps its identity
/// while the description of *what it is* changes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NodeState {
    /// Arena generation this snapshot belongs to.
    pub generation: u32,
    pub scroll_x: f32,
    pub scroll_y: f32,
    pub hover: bool,
    pub pressed: bool,
    /// True while this node owns the pointer between down and up (A4).
    pub capture: bool,
}

impl NodeState {
    #[must_use]
    pub fn scroll(&self) -> (f32, f32) {
        (self.scroll_x, self.scroll_y)
    }
}

pub struct UiRuntime {
    fonts: Rc<FontRegistry>,
    theme: Theme,
    tree: UiTree,
    layout: LayoutEngine,
    renderer: CpuRenderer,
    viewport: Size,
    scale: f32,
    scene: Scene,
    previous_scene: Option<Scene>,
    pending_damage: Damage,
    focus: Option<gost_core::NodeId>,
    /// Generation of the focused slot; a recycled slot is not the same node.
    focus_generation: u32,
    /// Hit chain currently under the pointer, in painted order.
    hovered: Vec<NodeId>,
    /// Node that received the current press.
    pressed: Option<NodeId>,
    /// Node that owns the pointer between press and release.
    captured: Option<NodeId>,
    states: Vec<NodeState>,
    /// Nodes that describe themselves from a state region, by state id.
    /// Rebuilt during `prepare`; a state change re-runs only these.
    regions: std::collections::HashMap<u64, Vec<NodeId>>,
    /// Weak probes so a dropped `State` does not keep regions alive.
    probes: std::collections::HashMap<u64, std::rc::Rc<dyn gost_core::StateProbe>>,
    stats: gost_core::FrameStats,
}

impl UiRuntime {
    pub fn new(viewport: Size, theme: Theme) -> Self {
        let fonts = Rc::new(FontRegistry::embedded());
        let renderer = CpuRenderer::new(
            viewport.width.max(1.0) as u32,
            viewport.height.max(1.0) as u32,
            Rc::clone(&fonts),
        );
        Self {
            fonts,
            theme,
            tree: UiTree::default(),
            layout: LayoutEngine::new(),
            renderer,
            viewport,
            scale: 1.0,
            scene: Scene::default(),
            previous_scene: None,
            pending_damage: Damage::Full,
            focus: None,
            focus_generation: 0,
            hovered: Vec::new(),
            pressed: None,
            captured: None,
            states: Vec::new(),
            regions: std::collections::HashMap::new(),
            probes: std::collections::HashMap::new(),
            stats: gost_core::FrameStats::default(),
        }
    }

    /// How much work the last frame actually did. See `gost_core::FrameStats`.
    #[must_use]
    pub fn stats(&self) -> gost_core::FrameStats {
        self.stats
    }

    /// Interaction state of a live node, or `None` for a stale/unknown id.
    #[must_use]
    pub fn node_state(&self, id: NodeId) -> Option<NodeState> {
        let generation = self.tree.generation(id);
        if !self.tree.is_alive(id) {
            return None;
        }
        self.states
            .get(id.0)
            .filter(|state| state.generation == generation)
            .copied()
    }

    /// Scroll offset kept for a node across rebuilds.
    #[must_use]
    pub fn scroll(&self, id: NodeId) -> Option<(f32, f32)> {
        self.node_state(id).map(|state| state.scroll())
    }

    /// Stores a scroll offset; returns false for a stale or unknown node.
    pub fn set_scroll(&mut self, id: NodeId, x: f32, y: f32) -> bool {
        if !self.tree.is_alive(id) {
            return false;
        }
        let state = self.touch_state(id);
        state.scroll_x = x;
        state.scroll_y = y;
        true
    }

    /// Returns the state slot for a live node, resetting it when the slot has
    /// been recycled for a different node.
    fn touch_state(&mut self, id: NodeId) -> &mut NodeState {
        let generation = self.tree.generation(id);
        if self.states.len() <= id.0 {
            self.states
                .resize(self.states.len().max(id.0 + 1), NodeState::default());
        }
        let state = &mut self.states[id.0];
        if state.generation != generation {
            *state = NodeState {
                generation,
                ..NodeState::default()
            };
        }
        state
    }

    pub fn viewport(&self) -> Size {
        self.viewport
    }

    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    pub fn tree(&self) -> &UiTree {
        &self.tree
    }

    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
    }

    pub fn set_viewport(&mut self, viewport: Size) {
        self.viewport = viewport;
    }

    pub fn set_scale(&mut self, scale: f32) {
        self.scale = scale.max(0.1);
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Syncs tree/layout/scene without painting. Used by GPU presenters.
    pub fn prepare(&mut self, element: Element) -> Result<(), RuntimeError> {
        self.stats = gost_core::FrameStats::default();
        let arena_before = self.tree.len();
        // Ancestors of the focused node, captured before the sync: after it,
        // a dropped node no longer knows who its parent was, and falling back
        // up the tree is the only non-arbitrary place to put the focus.
        let focus_chain: Vec<NodeId> = match self.focus {
            Some(id) => {
                let mut chain = Vec::new();
                let mut current = Some(id);
                while let Some(node) = current.and_then(|node_id| self.tree.get(node_id)) {
                    chain.push(node.id);
                    current = node.parent;
                }
                chain
            }
            None => Vec::new(),
        };
        let focus_generation = self.focus_generation;
        let report = self.tree.sync(element);
        // Only a genuinely new subtree has to be laid out from scratch; A2
        // narrows the layout pass itself to the flagged nodes.
        self.stats.built_nodes = report.built;
        self.stats.rebuilt_nodes = report.updated;
        self.stats.handlers_replaced = report.handlers_replaced;
        self.stats.new_nodes = self.tree.len().saturating_sub(arena_before);
        self.stats.dropped_nodes = report.dropped;
        if self.focus.is_some() {
            // Keep focus when the same arena slot still holds the same widget.
            let still_valid = self.focus.is_some_and(|id| {
                self.tree.generation(id) == focus_generation
                    && self
                        .tree
                        .get(id)
                        .is_some_and(|node| node.focusable && !node.disabled)
            });
            if !still_valid {
                // Otherwise walk the captured ancestors inward-out and hand
                // focus to the nearest one that survived; if none did, focus
                // is simply lost rather than flung at an unrelated node.
                let restored = focus_chain.iter().copied().find(|id| {
                    self.tree
                        .get(*id)
                        .is_some_and(|node| node.focusable && !node.disabled)
                });
                self.focus = restored;
                self.focus_generation = restored.map_or(0, |id| self.tree.generation(id));
            }
        }
        self.collect_regions();
        self.restage_inner()
    }

    /// Re-runs layout, the scene pass and damage for a tree that changed
    /// without a new description — the path a state region takes.
    ///
    /// Split out of `prepare` because before this existed every state update
    /// had to re-describe the whole screen, and a scroll frame cost
    /// `describe + sync + scene` over all nodes (ADR-019 measures 9.6 ms of
    /// that at 2 000 rows).
    pub fn restage(&mut self) -> Result<(), RuntimeError> {
        self.restage_inner()
    }

    fn restage_inner(&mut self) -> Result<(), RuntimeError> {
        let previous = self.previous_scene.take();
        self.layout
            .layout(&mut self.tree, self.viewport, self.fonts.as_ref())
            .map_err(RuntimeError::Layout)?;
        let counts = self.layout.counts();
        self.stats.taffy_rebuilds = counts.taffy_rebuilds;
        self.stats.taffy_nodes_created = counts.taffy_nodes_created;
        self.stats.taffy_children_reattached = counts.taffy_children_reattached;
        self.stats.measured_leaves = counts.measured_leaves;
        self.stats.layout_nodes_written = counts.nodes_written;
        self.stats.layout_nodes_changed = counts.nodes_changed;
        self.rebuild_scene();
        self.pending_damage = previous
            .map(|previous| self.scene.damage_from(&previous))
            .unwrap_or(Damage::Full);
        self.stats.full_damage = self.pending_damage == Damage::Full;
        self.stats.damage_area = match self.pending_damage {
            Damage::Full => gost_core::FrameStats::viewport_damage_area(self.viewport),
            Damage::Rect(rect) => rect.width.max(0.0) * rect.height.max(0.0),
            Damage::None => 0.0,
        };
        Ok(())
    }

    /// Rebuilds the region index from the live tree.
    ///
    /// Cheap (one pass over nodes that exist anyway) and deliberately not
    /// incremental: an index that drifts from the tree is worse than a walk,
    /// and `prepare` already traverses the tree to clear flags.
    fn collect_regions(&mut self) {
        self.regions.clear();
        self.probes.clear();
        for node in self.tree.iter() {
            if let Some(binding) = &node.region {
                let id = binding.probe.id();
                self.regions.entry(id).or_default().push(node.id);
                self.probes
                    .entry(id)
                    .or_insert_with(|| Rc::clone(&binding.probe));
            }
        }
    }

    /// Re-describes every region whose state changed since the last frame.
    ///
    /// Returns how many regions were re-run. The point of the whole mechanism
    /// is that this costs one subtree instead of a screen: assert it with
    /// `FrameStats::built_nodes`, do not trust it by reading the code.
    pub fn apply_regions(&mut self) -> usize {
        let arena_before = self.tree.len();
        let mut changed: Vec<u64> = Vec::new();
        for (id, probe) in &self.probes {
            if probe.take_changed() {
                changed.push(*id);
            }
        }
        if changed.is_empty() {
            return 0;
        }

        // A region frame is a frame: its counters must describe *this* frame,
        // not the describe-frame that happened to precede it. Without this
        // reset the locality gate reads the previous frame's numbers and can
        // stay green while region updates get worse.
        self.stats = gost_core::FrameStats::default();

        let mut applied = 0usize;
        let mut report = gost_core::SyncReport::default();
        for id in changed {
            let Some(nodes) = self.regions.get(&id).cloned() else {
                continue;
            };
            let Some(probe) = self.probes.get(&id).cloned() else {
                continue;
            };
            probe.set_applying(true);
            for node_id in nodes {
                // Take the closure out of the borrow of the tree before
                // calling it: `sync_node` needs `&mut self.tree`.
                let Some(build) = self
                    .tree
                    .get(node_id)
                    .and_then(|node| node.region.as_ref())
                    .map(|binding| Rc::clone(&binding.build))
                else {
                    continue;
                };
                let element = (build)();
                let node_report = self.tree.sync_node(node_id, element);
                report.updated += node_report.updated;
                report.built += node_report.built;
                report.dropped += node_report.dropped;
                report.moved += node_report.moved;
                report.handlers_replaced += node_report.handlers_replaced;
                applied += 1;
            }
            probe.set_applying(false);
        }
        let arena_after = self.tree.len();
        self.stats.built_nodes = report.built;
        self.stats.rebuilt_nodes = report.updated;
        self.stats.dropped_nodes = report.dropped;
        self.stats.handlers_replaced = report.handlers_replaced;
        self.stats.new_nodes = arena_after.saturating_sub(arena_before);
        if applied > 0 && std::env::var("GOST_DIAG").as_deref() == Ok("1") {
            eprintln!(
                "gost: re-ran {applied} state region(s): {} built, {} updated",
                report.built, report.updated
            );
        }
        applied
    }

    /// Whether any state has an update waiting (non-consuming).
    #[must_use]
    pub fn has_pending_regions(&self) -> bool {
        self.probes.values().any(|probe| probe.is_changed())
    }

    /// Rebuilds the display list and consumes `NodeFlags::PAINT`.
    ///
    /// The flag is cleared here and nowhere else, because this is the pass
    /// that repaints: leaving it set keeps text leaves dirty for layout (that
    /// was a real bug — `set_node_context` keyed off `PAINT` re-measured all
    /// 519 leaves every frame), and clearing it elsewhere would claim work
    /// that has not happened. It is a method, not inline code, because both
    /// `prepare` and `repaint` build the scene: an earlier edit that replaced
    /// one of those two blocks silently dropped the flag clearing, and the
    /// duplication is what made that possible.
    fn rebuild_scene(&mut self) {
        self.scene = build_scene(&self.tree, &self.theme);
        // The focus ring is a decoration the runtime adds on a node's behalf,
        // so it is attributed to that node: keyed damage tracking can then
        // explain those pixels instead of seeing an anonymous tail primitive.
        if let Some(id) = self.focus
            && let Some(rect) = self
                .tree
                .get(id)
                .filter(|node| node.focusable && !node.disabled)
                .map(|node| node.rect)
        {
            let ring = gost_core::Rect::new(
                rect.x - 3.0,
                rect.y - 3.0,
                rect.width + 6.0,
                rect.height + 6.0,
            );
            self.scene.push_for_node(
                gost_render::Primitive::Stroke {
                    rect: ring,
                    radius: gost_core::Corners {
                        top_left: 7.0,
                        top_right: 7.0,
                        bottom_right: 7.0,
                        bottom_left: 7.0,
                    },
                    border: gost_core::paint::Border::new(2.0, self.theme.colors.accent),
                    opacity: 1.0,
                },
                id,
            );
        }
        for node in self.tree.iter_mut() {
            node.flags.remove(gost_core::NodeFlags::PAINT);
        }
        self.stats.primitives_built = self.scene.primitives.len();
    }

    /// Paints the current scene with the CPU renderer.
    pub fn paint_cpu(&mut self) -> Result<(), RuntimeError> {
        let damage = self.pending_damage;
        if damage == Damage::None {
            // Nothing was handed to the renderer, and the stats must say so:
            // leaving the previous frame's count here made an unchanged frame
            // look like it repainted the whole scene.
            self.stats.primitives_painted = 0;
            self.previous_scene = Some(self.scene.clone());
            return Ok(());
        }
        let physical = Size::new(
            self.viewport.width * self.scale,
            self.viewport.height * self.scale,
        );
        let scaled_scene = if (self.scale - 1.0).abs() >= f32::EPSILON {
            Some(self.scene.scaled(self.scale))
        } else {
            None
        };
        let scene = scaled_scene.as_ref().unwrap_or(&self.scene);
        // Antialiased edges and shadow falloff live just outside the reported
        // damage rect, so the mask gets a margin. Culling must use the same
        // expanded region or the frame loses a seam that the mask kept.
        const MARGIN: f32 = 8.0;
        let clip_rect = match damage {
            Damage::Rect(rect) => gost_core::Rect::new(
                (rect.x - MARGIN) * self.scale,
                (rect.y - MARGIN) * self.scale,
                (rect.width + MARGIN * 2.0) * self.scale,
                (rect.height + MARGIN * 2.0) * self.scale,
            ),
            _ => gost_core::Rect::new(0.0, 0.0, physical.width, physical.height),
        };
        let large_target = physical.width * physical.height > 800_000.0;
        let damage_is_most_of_screen = match damage {
            Damage::Rect(rect) => {
                (rect.width + MARGIN * 2.0) * (rect.height + MARGIN * 2.0)
                    > physical.width * physical.height * 0.5
            }
            Damage::Full => true,
            Damage::None => false,
        };

        // A mask the size of the window costs more than it saves, so big
        // targets get a plain clear-and-repaint — but primitives outside the
        // damage are still skipped, which is the part that actually removes
        // work rather than hiding it.
        if damage_is_most_of_screen && large_target {
            self.renderer.begin(physical);
            let painted = draw_scene(&mut self.renderer, scene, None);
            self.renderer.end();
            self.stats.primitives_painted = painted;
            self.previous_scene = Some(self.scene.clone());
            return Ok(());
        }

        let cull = match damage {
            Damage::Rect(_) => Some(clip_rect),
            Damage::Full | Damage::None => None,
        };
        if cull.is_some() {
            self.renderer.begin_damage(physical, clip_rect);
        } else {
            self.renderer.begin(physical);
        }
        let painted = draw_scene(&mut self.renderer, scene, cull);
        self.renderer.end();
        self.stats.primitives_painted = painted;
        self.previous_scene = Some(self.scene.clone());
        Ok(())
    }

    /// Rebuilds the retained tree, lays it out and repaints on the CPU.
    pub fn set_view(&mut self, element: Element) -> Result<(), RuntimeError> {
        self.prepare(element)?;
        self.paint_cpu()
    }

    pub fn fonts(&self) -> &FontRegistry {
        self.fonts.as_ref()
    }

    /// Rebuilds the scene and repaints after a theme change without touching state.
    pub fn repaint(&mut self) -> Result<(), RuntimeError> {
        self.rebuild_scene();
        self.previous_scene = None;
        self.pending_damage = Damage::Full;
        // A theme swap rebuilds the display list and forces a full repaint, but
        // it does not touch the tree or layout, so those counters stay as they
        // were: that distinction is the point of measuring them separately.
        self.stats.full_damage = true;
        self.stats.damage_area = gost_core::FrameStats::viewport_damage_area(self.viewport);
        self.paint_cpu()
    }

    pub fn snapshot(&self, path: impl AsRef<Path>) -> Result<(), RuntimeError> {
        self.renderer.save_png(path).map_err(Into::into)
    }

    /// Semantic nodes for an OS accessibility bridge.
    pub fn accessibility_nodes(&self) -> Vec<AccessibilityNode> {
        let focus = self.focus;
        self.tree
            .iter()
            .filter(|node| {
                node.role != gost_core::Role::Generic || node.text.is_some() || node.focusable
            })
            .map(|node| AccessibilityNode {
                id: node.id.0,
                role: node.role,
                label: node
                    .aria_label
                    .clone()
                    .or_else(|| node.text.as_ref().map(|text| text.text.clone()))
                    .unwrap_or_default(),
                // Painted, not layout: a screen reader is pointed at pixels,
                // so reporting an unscrolled rect would make Orca/VoiceOver
                // announce and activate the wrong row (ADR-019).
                rect: self.tree.painted_rect(node.id).unwrap_or(node.rect),
                focusable: node.focusable,
                focused: focus == Some(node.id),
                disabled: node.disabled,
                selected: node.selected,
                clickable: node.on_click.is_some() || node.on_click_at.is_some(),
            })
            .collect()
    }

    /// Semantic tree for a future AccessKit/AT-SPI bridge.
    pub fn accessibility_json(&self) -> String {
        let mut out = String::from("{\"nodes\":[");
        for (index, node) in self.accessibility_nodes().iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push_str(&format!(
                "{{\"id\":{},\"role\":\"{}\",\"label\":\"{}\",\"x\":{:.1},\"y\":{:.1},\"w\":{:.1},\"h\":{:.1},\"focusable\":{},\"focused\":{},\"disabled\":{},\"selected\":{}}}",
                node.id,
                format!("{:?}", node.role).to_lowercase(),
                json_escape(&node.label),
                node.rect.x,
                node.rect.y,
                node.rect.width,
                node.rect.height,
                node.focusable,
                node.focused,
                node.disabled,
                node.selected
            ));
        }
        out.push_str("]}");
        out
    }

    /// Focuses a semantic node by its stable runtime id.
    pub fn focus_node(&mut self, id: usize) -> bool {
        let node_id = NodeId(id);
        if self
            .tree
            .get(node_id)
            .is_some_and(|node| node.focusable && !node.disabled)
        {
            self.focus = Some(node_id);
            self.focus_generation = self.tree.generation(node_id);
            true
        } else {
            false
        }
    }

    /// Activates the click handler of a semantic node.
    pub fn activate_node(&mut self, id: usize) -> bool {
        let Some(node) = self.tree.get(NodeId(id)) else {
            return false;
        };
        if node.disabled {
            return false;
        }
        if let Some(handler) = &node.on_click_at {
            handler(
                gost_core::Point::new(
                    node.rect.x + node.rect.width * 0.5,
                    node.rect.y + node.rect.height * 0.5,
                ),
                node.rect,
            );
            true
        } else if let Some(handler) = &node.on_click {
            handler();
            true
        } else {
            false
        }
    }

    pub fn layout_json(&self) -> String {
        self.tree.layout_json()
    }

    /// Routes one input event along the tree and reports whether the caller
    /// must present a new frame.
    ///
    /// The rules are in this order, and each exists because the naive version
    /// of this function was the bug being fixed:
    ///
    /// 1. *Capture.* While a node holds the pointer, pointer events go to it
    ///    and its ancestors only. Without this a slider loses its drag the
    ///    moment the cursor leaves the track — previously papered over by a
    ///    single global `pressed` flag in the platform layer.
    /// 2. *Bubbling.* Pointer events travel from the hit leaf up through its
    ///    ancestors; a handler returning `EventFlow::Stop` ends the walk, so a
    ///    tap fires the levels that chose to react and no further.
    /// 3. *Hover.* enter/leave are the difference between the previous and the
    ///    current hit chain, so a node is only repainted when its hover state
    ///    actually flipped.
    /// 4. *Keyboard* travels the focused node's ancestors: a dialog that
    ///    cannot see Escape is not a dialog.
    pub fn dispatch(&mut self, event: InputEvent) -> bool {
        match event {
            InputEvent::PointerMove {
                position,
                modifiers,
            } => {
                let chain = self.tree.hit_chain(position);
                let info = self.pointer_info(
                    &chain,
                    position,
                    gost_core::PointerButton::Primary,
                    modifiers,
                );
                // `on_pointer_move` is a legacy handler and returns nothing:
                // its presence is the signal that something reacted. Routed
                // handlers take over from there and can stop the walk.
                let mut handled = false;
                for id in chain.iter().rev() {
                    let legacy = self
                        .tree
                        .get(*id)
                        .filter(|node| !node.disabled)
                        .and_then(|node| node.on_pointer_move.clone());
                    if let Some(handler) = legacy {
                        handler(info.local, info.rect);
                        handled = true;
                        break;
                    }
                }
                // No routed bubble for moves: `on_pointer_move` already
                // reaches the deepest node under the cursor, and letting the
                // same move also bubble to ancestors would deliver each drag
                // twice to any container that tracks the pointer.
                let _ = info;
                // Hover is applied after the handlers ran, so a widget that
                // consumed the move still saw the chain it was written for.
                // A mouse move only costs a frame when hover actually flipped.
                let hover_changed = self.set_hover(chain);
                handled || hover_changed
            }
            InputEvent::PointerDown(raw) => {
                let chain = self.tree.hit_chain(raw.position);
                let info = self.pointer_info(&chain, raw.position, raw.button, raw.modifiers);
                let Some(target) = chain.last().copied() else {
                    // Nothing was hit: hover still has to be cleared, or the
                    // widget left behind keeps painting itself hot.
                    let hover_changed = self.set_hover(chain);
                    return hover_changed;
                };
                if let Some(previous) = self.pressed {
                    self.set_state_flag(previous, |state| state.pressed = false);
                }
                self.pressed = Some(target);
                self.captured = Some(target);
                self.set_state_flag(target, |state| {
                    state.pressed = true;
                    state.capture = true;
                });
                // The hit chain *is* the ancestor chain of its leaf, so
                // rebuilding it from `parent` links would be a second walk for
                // nothing. `ancestry` stays for keyboard routing, where focus
                // gives us the node but not the chain.
                let handled = self.bubble(chain, info, |node, info| {
                    node.on_pointer_down
                        .as_ref()
                        .map(|handler| handler(*info))
                        .unwrap_or(EventFlow::Continue)
                });
                // Press always changes appearance (the pressed state was just
                // written), and the walk result has no consumer here: `Stop`
                // ends propagation, it does not cancel the press.
                let _ = handled;
                true
            }
            InputEvent::PointerUp(info) => {
                let chain = match self.captured {
                    Some(id) if self.tree.is_alive(id) => self.ancestry(id),
                    _ => self.tree.hit_chain(info.position),
                };
                let info = self.pointer_info(&chain, info.position, info.button, info.modifiers);
                let pressed = self.pressed;
                if let Some(previous) = pressed {
                    self.set_state_flag(previous, |state| state.pressed = false);
                }
                self.pressed = None;
                self.captured = None;
                // The walk result is deliberately dropped: `Stop` here ends
                // propagation to ancestors, it does not cancel the release.
                // Wiring a return value nobody consumes would tempt a future
                // reader to "fix" it by suppressing the click below.
                self.bubble(chain, info, |node, info| {
                    node.on_pointer_up
                        .as_ref()
                        .map(|handler| handler(*info))
                        .unwrap_or(EventFlow::Continue)
                });
                // `Stop` ends the walk *upward*; it does not cancel the
                // activation. A widget that handles its own release would
                // otherwise silently lose its click, which is how "adopt the
                // new handler" turns into "the button stopped working".
                // The click belongs to the node that was pressed, and fires
                // only when the release landed inside it — a press that
                // finishes elsewhere is a cancelled gesture, not an
                // activation.
                // A release outside the pressed node is a cancelled gesture:
                // the activation belongs to the widget the pointer is still on.
                let _clicked = pressed.is_some_and(|pressed| {
                    self.painted_rect(pressed)
                        .is_some_and(|rect| rect.contains(info.position))
                        && self.fire_click_on(pressed, info.position)
                });
                // A release always needs a frame: the pressed visual state was
                // cleared above, whether or not the click actually fired.
                true
            }
            InputEvent::Wheel {
                position,
                delta,
                modifiers,
            } => {
                let chain = self.tree.hit_chain(position);
                let info = self.pointer_info(
                    &chain,
                    position,
                    gost_core::PointerButton::Primary,
                    modifiers,
                );
                let flow = self.bubble(chain, info, |node, info| {
                    node.on_wheel
                        .as_ref()
                        .map(|handler| handler(delta, info.modifiers))
                        .unwrap_or(EventFlow::Continue)
                });
                flow.is_stop()
            }
            InputEvent::KeyDown { key, modifiers } => {
                let Some(focused) = self.focus else {
                    return false;
                };
                let chain = self.ancestry(focused);
                let info = self.pointer_info(
                    &chain,
                    Point::ZERO,
                    gost_core::PointerButton::Primary,
                    modifiers,
                );
                let flow = self.bubble(chain, info, |node, info| {
                    node.on_key_down
                        .as_ref()
                        .map(|handler| handler(key, info.modifiers))
                        .unwrap_or(EventFlow::Continue)
                });
                flow.is_stop()
            }
            InputEvent::TextInput { text } => {
                let Some(focused) = self.focus else {
                    return false;
                };
                let chain = self.ancestry(focused);
                let mut consumed = false;
                for id in chain.iter().rev() {
                    let handler = self.tree.get(*id).and_then(|node| node.on_input.clone());
                    let Some(handler) = handler else { continue };
                    handler(&text);
                    consumed = true;
                    break;
                }
                consumed
            }
        }
    }

    /// Paint-space info for a pointer position, resolved against whatever node
    /// would handle it. Handlers need coordinates relative to themselves, and
    /// computing that here keeps every widget from repeating the subtraction.
    fn pointer_info(
        &self,
        chain: &[NodeId],
        position: Point,
        button: gost_core::PointerButton,
        modifiers: gost_core::Modifiers,
    ) -> gost_core::PointerInfo {
        // The caller already walked the tree to find the chain; taking it as
        // an argument rather than re-running `hit_chain` here halves the cost
        // of every pointer event (measured: two walks made routing 1.8x the
        // pre-existing hit-test cost at 20 000 rows).
        let target = chain.last().copied();
        let rect = target.and_then(|id| self.painted_rect(id));
        let local = match rect {
            Some(rect) => Point::new(position.x - rect.x, position.y - rect.y),
            None => position,
        };
        gost_core::PointerInfo {
            position,
            local,
            rect: rect.unwrap_or(gost_core::Rect::ZERO),
            button,
            modifiers,
        }
    }

    /// Walks a chain leaf-first, calling `handler` until something stops it.
    ///
    /// Handlers are cloned out of the node before being called: the tree is
    /// borrowed while reading, and a handler is free to mutate app state, so
    /// the two must not overlap. One refcount per visited node per event is
    /// the honest price of that safety.
    fn bubble<F>(
        &mut self,
        chain: Vec<NodeId>,
        info: gost_core::PointerInfo,
        mut handler: F,
    ) -> EventFlow
    where
        F: FnMut(&gost_core::UiNode, &gost_core::PointerInfo) -> EventFlow,
    {
        for id in chain.iter().rev() {
            let flow = match self.tree.get(*id) {
                Some(node) => {
                    if node.disabled {
                        continue;
                    }
                    handler(node, &info)
                }
                None => EventFlow::Continue,
            };
            if flow.is_stop() {
                return EventFlow::Stop;
            }
        }
        EventFlow::Continue
    }

    /// Ancestors of a node, root first — the chain bubbling walks in reverse.
    fn ancestry(&self, id: NodeId) -> Vec<NodeId> {
        let mut chain = Vec::new();
        let mut current = Some(id);
        while let Some(node) = current.and_then(|id| self.tree.get(id)) {
            chain.push(node.id);
            current = node.parent;
        }
        chain.reverse();
        chain
    }

    /// Applies hover to a new chain: only nodes whose state flipped are
    /// marked, which is what keeps a mouse move from damaging the screen.
    /// Returns whether any node's hover state flipped: that is the only
    /// reason a mouse move should cost a frame at all.
    fn set_hover(&mut self, chain: Vec<NodeId>) -> bool {
        let previous = std::mem::replace(&mut self.hovered, chain.clone());
        if previous == chain {
            return false;
        }
        for id in &previous {
            if !chain.contains(id) && self.tree.is_alive(*id) {
                let handler = self
                    .tree
                    .get(*id)
                    .and_then(|node| node.on_pointer_leave.clone());
                self.set_state_flag(*id, |state| state.hover = false);
                if let Some(handler) = handler {
                    handler();
                }
            }
        }
        for id in &chain {
            if !previous.contains(id) && self.tree.is_alive(*id) {
                let handler = self
                    .tree
                    .get(*id)
                    .and_then(|node| node.on_pointer_enter.clone());
                self.set_state_flag(*id, |state| state.hover = true);
                if let Some(handler) = handler {
                    handler();
                }
            }
        }
        true
    }

    /// Drops press/capture state without activating anything.
    ///
    /// Used when a gesture is cancelled (touch cancelled, window suspended):
    /// the pressed node must stop drawing its pressed state, and a release
    /// delivered later — possibly over a different widget — must not be able
    /// to complete a click that the user already abandoned.
    pub fn release_capture(&mut self) {
        if let Some(previous) = self.pressed {
            self.set_state_flag(previous, |state| state.pressed = false);
        }
        if let Some(captured) = self.captured {
            self.set_state_flag(captured, |state| state.capture = false);
        }
        self.pressed = None;
        self.captured = None;
    }

    /// The rect a node is painted at, or `None` for a stale id.
    ///
    /// Public because callers that draw their own overlays — and the future
    /// inspector — must ask the same question the router asks, rather than
    /// re-deriving the scroll math and drifting from it.
    #[must_use]
    pub fn painted_rect(&self, id: NodeId) -> Option<gost_core::Rect> {
        self.tree.painted_rect(id)
    }

    /// Marks a node as needing a repaint and tells its ancestors that their
    /// subtree holds pending work, so neither the layout walk nor the region
    /// walk can skip past it.
    fn mark_paint(&mut self, id: NodeId) {
        if let Some(node) = self.tree.get_mut(id) {
            node.flags.insert(gost_core::NodeFlags::PAINT);
        }
        let mut current = self.tree.get(id).and_then(|node| node.parent);
        while let Some(parent) = current {
            let Some(node) = self.tree.get_mut(parent) else {
                break;
            };
            if node.flags.contains(gost_core::NodeFlags::CONTENTS) {
                break;
            }
            node.flags.insert(gost_core::NodeFlags::CONTENTS);
            current = node.parent;
        }
    }

    fn set_state_flag(&mut self, id: NodeId, write: impl FnOnce(&mut NodeState)) {
        if !self.tree.is_alive(id) {
            return;
        }
        let state = self.touch_state(id);
        write(state);
        self.mark_paint(id);
    }

    /// Fires the legacy click handler of a specific node.
    ///
    /// Anchored on the node that owns the press rather than on whatever
    /// `hit_test` prefers at the release point: those two disagree exactly when
    /// the pointer moved during the gesture, and the widget that was pressed
    /// is the one the user meant.
    fn fire_click_on(&self, id: NodeId, position: Point) -> bool {
        let Some(node) = self.tree.get(id) else {
            return false;
        };
        if node.disabled {
            return false;
        }
        if let Some(handler) = &node.on_click_at {
            let rect = self.painted_rect(id).unwrap_or(node.rect);
            handler(Point::new(position.x - rect.x, position.y - rect.y), rect);
            return true;
        }
        if let Some(handler) = &node.on_click {
            handler();
            return true;
        }
        false
    }

    pub fn hit_test(&self, point: Point) -> Option<gost_core::NodeId> {
        self.tree.hit_test(point)
    }

    /// Invokes the click handler of the top-most node at `point`.
    /// Returns `true` when the view should be rebuilt by the caller.
    pub fn click(&self, point: Point) -> bool {
        let Some(id) = self.tree.hit_test(point) else {
            return false;
        };
        let Some(node) = self.tree.get(id) else {
            return false;
        };
        if node.disabled {
            return false;
        }
        if let Some(handler) = &node.on_click_at {
            handler(
                Point::new(point.x - node.rect.x, point.y - node.rect.y),
                node.rect,
            );
            true
        } else if let Some(handler) = &node.on_click {
            handler();
            true
        } else {
            false
        }
    }

    pub fn pointer_move(&self, point: Point) -> bool {
        let Some(id) = self.tree.hit_test(point) else {
            return false;
        };
        let Some(node) = self.tree.get(id) else {
            return false;
        };
        if node.disabled {
            return false;
        }
        if let Some(handler) = &node.on_pointer_move {
            handler(
                Point::new(point.x - node.rect.x, point.y - node.rect.y),
                node.rect,
            );
            true
        } else {
            false
        }
    }

    /// Moves keyboard focus to the next focusable node. Returns true when it changed.
    pub fn focus_next(&mut self, forward: bool) -> bool {
        let ids: Vec<NodeId> = self
            .tree
            .iter()
            .filter(|node| node.focusable && !node.disabled)
            .map(|node| node.id)
            .collect();
        if ids.is_empty() {
            return false;
        }
        let index = self
            .focus
            .and_then(|id| ids.iter().position(|candidate| *candidate == id))
            .map(|index| {
                if forward {
                    (index + 1) % ids.len()
                } else {
                    (index + ids.len() - 1) % ids.len()
                }
            })
            .unwrap_or(0);
        self.focus = Some(ids[index]);
        self.focus_generation = self.tree.generation(ids[index]);
        true
    }

    /// Activates the focused node's click handler.
    pub fn activate_focus(&self) -> bool {
        let Some(node) = self.focus.and_then(|id| self.tree.get(id)) else {
            return false;
        };
        if node.disabled {
            return false;
        }
        if let Some(handler) = &node.on_click_at {
            handler(
                gost_core::Point::new(
                    node.rect.x + node.rect.width * 0.5,
                    node.rect.y + node.rect.height * 0.5,
                ),
                node.rect,
            );
            true
        } else if let Some(handler) = &node.on_click {
            handler();
            true
        } else {
            false
        }
    }

    /// The focused node, if any. `None` right after a frame that invalidated
    /// the focus, so callers can tell "nothing focused" from "not laid out".
    #[must_use]
    pub fn focused(&self) -> Option<NodeId> {
        self.focus
    }

    /// Where the focus ring must be drawn — in painted space, so a focused
    /// row inside a scrolled container keeps its ring on screen.
    pub fn focus_rect(&self) -> Option<gost_core::Rect> {
        let id = self.focus?;
        let valid = self
            .tree
            .get(id)
            .is_some_and(|node| node.focusable && !node.disabled);
        valid.then(|| self.tree.painted_rect(id)).flatten()
    }

    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    /// Straight RGBA pixels of the last painted frame.
    pub fn rgba(&self) -> &[u8] {
        self.renderer.pixmap().data()
    }
}

/// Draws the scene, optionally skipping primitives that cannot touch `clip`.
/// Returns how many were actually handed to the renderer.
///
/// A primitive without bounds (a clip push/pop) is never skipped: it paints no
/// pixels itself, and dropping it would corrupt the clip stack for everything
/// that follows.
fn draw_scene(renderer: &mut CpuRenderer, scene: &Scene, clip: Option<gost_core::Rect>) -> usize {
    let mut painted = 0usize;
    for primitive in &scene.primitives {
        if let Some(rect) = clip
            && let Some(bounds) = primitive.bounds()
            && !bounds.intersects(rect)
        {
            continue;
        }
        renderer.draw(primitive);
        painted += 1;
    }
    painted
}

#[derive(Clone, Debug)]
pub struct AccessibilityNode {
    pub id: usize,
    pub role: gost_core::Role,
    pub label: String,
    pub rect: gost_core::Rect,
    pub focusable: bool,
    pub focused: bool,
    pub disabled: bool,
    pub selected: bool,
    pub clickable: bool,
}

fn json_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if ch.is_control() => out.push(' '),
            ch => out.push(ch),
        }
    }
    out
}
