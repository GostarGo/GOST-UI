//! Build → layout → scene → paint pipeline shared by native, web and snapshots.
//!
//! State-driven updates live in [`state`]: a changed value re-runs only the
//! region that declared it.

#![forbid(unsafe_code)]

pub mod accessibility;
pub mod input;

pub use accessibility::AccessibilityNode;
pub mod scroll_inertia;
pub mod state;

use scroll_inertia::Momentum;

use std::path::Path;
use std::rc::Rc;

use gost_core::geometry::{Point, Size};
use gost_core::node::UiTree;
use gost_core::{Element, EventFlow, InputEvent, LayoutEngine, NodeId, Theme};
use gost_render::{Damage, Renderer, Scene, build_scene};
use gost_render_cpu::{CpuRenderer, RenderError};
use gost_text::FontRegistry;
pub use input::{CaretMotion, InputState};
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
    /// Focus used when the current scene was built: a focus change adds or
    /// removes the focus-ring primitive, and both sides need repainting.
    scene_focus: Option<NodeId>,
    /// Set when something happened that the candidate set cannot express
    /// cheaply (a scroll step, moved geometry) and damage must be recomputed
    /// in full.
    damage_full: bool,
    /// Registered image pixels, owned by the runtime and handed to whichever
    /// backend draws a scene that references them.
    images: std::collections::HashMap<gost_core::image::ImageHandle, gost_render::ImageData>,
    /// Pointers to pixels the description generated, keyed by handle. Used to
    /// skip re-registering an unchanged matrix on every rebuild.
    generated_pixels: std::collections::HashMap<
        gost_core::image::ImageHandle,
        std::rc::Rc<gost_core::image::ImageData>,
    >,
    /// The scrollable node currently carrying momentum, its velocity and the
    /// pixel bounds it must stop at. One at a time, by design: two spinning
    /// scrollers under one pointer is not a state the input model has.
    momentum: Option<crate::scroll_inertia::Momentum>,
    /// Focused node to restore when the innermost modal scope goes away.
    scope_return: Vec<(NodeId, u32)>,
    /// Editing state per arena slot, tagged with the slot generation.
    ///
    /// Not part of `NodeState`, which is `Copy` and copied around the frame:
    /// a `String` in there would be an allocation per node per frame.
    inputs: Vec<Option<(u32, crate::input::InputState)>>,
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
            scene_focus: None,
            damage_full: false,
            momentum: None,
            images: std::collections::HashMap::new(),
            generated_pixels: std::collections::HashMap::new(),
            scope_return: Vec::new(),
            inputs: Vec::new(),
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
    /// Paint-time scroll for a node.
    ///
    /// A scroll step moves every visible primitive inside the subtree, so the
    /// candidate set would have to name all of them; the frame is flagged for
    /// a full damage recomputation instead, which costs one comparison pass
    /// and yields exactly the viewport-sized region (measured in A2d).
    pub fn set_scroll(&mut self, id: NodeId, x: f32, y: f32) -> bool {
        if !self.tree.is_alive(id) {
            return false;
        }
        // A runtime write takes ownership of the node's scroll: the override
        // survives rebuilds, so a wheel step while the app is mid-flight does
        // not get reverted by the next `view()` call.
        let override_changed = self.tree.set_scroll_override(id, x, y);
        let changed = {
            let state = self.touch_state(id);
            let was_different = state.scroll_x != x || state.scroll_y != y;
            state.scroll_x = x;
            state.scroll_y = y;
            was_different
        };
        if changed || override_changed {
            // See the doc above: a real scroll step invalidates the candidate
            // set for the whole subtree, so damage is recomputed in full.
            // An unchanged offset must NOT do that, or a screen that sets
            // scroll every frame would pay the full diff forever.
            self.damage_full = true;
            self.mark_paint(id);
        }
        changed || override_changed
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

    /// Read-only inspection of the laid-out tree.
    ///
    /// A narrow interface over [`UiTree`] for tooling and tests: walkers that
    /// only want to *look* at what was laid out (probes, snapshot diffs,
    /// a11y snapshots) use this and never touch the retained tree directly,
    /// which keeps the runtime's internals free to change.
    ///
    /// The raw [`UiTree`] accessor stays for the two callers that genuinely
    /// operate on the tree as a data structure (the platform layer draws from
    /// the scene, not the tree; the GPU presenter needs fonts).
    pub fn inspect(&self) -> impl Iterator<Item = &gost_core::UiNode> {
        self.tree.iter()
    }

    /// Natural (unconstrained) size of one text run in the current fonts.
    ///
    /// The shape of the `field-leak` finding: three probes wanted "what does
    /// this label measure" and took the whole font registry to get it. The
    /// question is about measurement, not about owning fonts, so the narrow
    /// interface answers the question instead of handing out the dependency.
    #[must_use]
    pub fn measure_text(&self, text: &str, style: &gost_core::style::TextStyle) -> gost_core::Size {
        self.fonts.layout(text, style, None).size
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
        // Momentum riding a node that the rebuild removed dies with it; a
        // recycled slot is a different widget, not a continuation.
        if self.momentum.as_ref().is_some_and(|m| {
            !self.tree.is_alive(m.node) || self.tree.generation(m.node) != m.generation
        }) {
            self.momentum = None;
        }
        if report.scrolled > 0 {
            // A description-driven scroll (`Element::scroll`, what `ScrollView`
            // emits) never goes through `set_scroll`, so without this signal
            // the fast damage path would skip the subtree whose primitives all
            // moved. Found by a pixel-parity test, not by reading the code.
            self.damage_full = true;
        }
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
        self.seed_inputs();
        self.manage_scopes();
        self.seed_inputs();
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
        // A restage describes nothing, and the stats must say so. Without this
        // the counters kept reporting the last full describe (found twice now:
        // once in `apply_regions`, once here) and a locality gate could stay
        // green while per-frame work grew.
        self.stats.built_nodes = 0;
        self.stats.rebuilt_nodes = 0;
        self.stats.handlers_replaced = 0;
        self.stats.new_nodes = 0;
        self.stats.dropped_nodes = 0;
        self.restage_inner()
    }

    fn restage_inner(&mut self) -> Result<(), RuntimeError> {
        let previous = self.previous_scene.take();
        let mut skipped = false;
        if self.tree.has_layout_work() {
            self.layout
                .layout(&mut self.tree, self.viewport, self.fonts.as_ref())
                .map_err(RuntimeError::Layout)?;
        } else {
            // Nothing geometrically pending: keep the rects from last time and
            // report zero, so a paint-only frame is visible as such in the
            // counters instead of hiding inside the previous frame's numbers.
            for node in self.tree.iter_mut() {
                node.flags.remove(gost_core::NodeFlags::CONTENTS);
            }
            // Reporting the engine's counters here would read the values of
            // the last pass that actually ran; a skipped pass must report an
            // empty one. (An earlier version zeroed these and then let the
            // shared block below overwrite the zeros with stale numbers,
            // which made a skipped layout look like a four-node one.)
            skipped = true;
        }
        let counts = if skipped {
            // A pass that did not run has no numbers to report. Reading the
            // engine anyway yields the previous layout's counters, and those
            // are the ones that make a skipped frame look expensive.
            gost_core::LayoutCounts::default()
        } else {
            self.layout.counts()
        };
        self.stats.taffy_rebuilds = counts.taffy_rebuilds;
        self.stats.taffy_nodes_created = counts.taffy_nodes_created;
        self.stats.taffy_children_reattached = counts.taffy_children_reattached;
        self.stats.measured_leaves = counts.measured_leaves;
        self.stats.layout_nodes_written = counts.nodes_written;
        self.stats.layout_nodes_changed = counts.nodes_changed;
        // Candidates must be read BEFORE the scene pass clears the flags it
        // is built from: after `rebuild_scene` every PAINT bit is gone and the
        // information would be lost.
        let mut candidates: std::collections::HashSet<NodeId> = self
            .tree
            .iter()
            .filter(|node| node.flags.contains(gost_core::NodeFlags::PAINT))
            .map(|node| node.id)
            .collect();
        if self.scene_focus != self.focus {
            for id in [self.scene_focus, self.focus].into_iter().flatten() {
                candidates.insert(id);
            }
        }
        // Moving geometry arrives in the candidate set by itself: the layout
        // pass marks PAINT on every node whose rect it rewrote, and that bit
        // is read here. What cannot be expressed that way is a paint-time
        // scroll, which moves descendants' *primitives* while leaving their
        // layout rects alone - hence the explicit `damage_full`.
        let geometry_moved = self.damage_full;
        self.damage_full = false;

        self.rebuild_scene();
        self.scene_focus = self.focus;
        self.pending_damage = match previous {
            None => Damage::Full,
            Some(previous) => {
                if geometry_moved {
                    self.scene.damage_from(&previous)
                } else {
                    self.scene
                        .damage_from_changed(&previous, &candidates)
                        .unwrap_or_else(|| self.scene.damage_from(&previous))
                }
            }
        };
        self.stats.full_damage = self.pending_damage == Damage::Full;
        self.stats.damage_area = match self.pending_damage {
            Damage::Full => gost_core::FrameStats::viewport_damage_area(self.viewport),
            Damage::Rect(rect) => rect.width.max(0.0) * rect.height.max(0.0),
            Damage::None => 0.0,
        };
        Ok(())
    }

    /// Applies one keyboard event to the focused field's editing state.
    ///
    /// Handled here rather than by each widget because the caret belongs to
    /// the runtime: a field that re-implemented arrows would disagree with
    /// the caret being painted, and half of them would forget Shift.
    /// Returns `true` when the event belongs to editing and must not bubble —
    /// Tab and Enter are deliberately excluded, they are focus/activation,
    /// not text.
    fn edit_with_key(&mut self, key: gost_core::Key, modifiers: gost_core::Modifiers) -> bool {
        use crate::input::CaretMotion;
        use gost_core::Key;
        let Some(focused) = self.focus else {
            return false;
        };
        if self.input_state(focused).is_none() {
            return false;
        }
        let motion = match (key, modifiers.ctrl || modifiers.meta) {
            (Key::ArrowLeft, false) => Some(CaretMotion::Left),
            (Key::ArrowRight, false) => Some(CaretMotion::Right),
            (Key::ArrowLeft, true) => Some(CaretMotion::WordLeft),
            (Key::ArrowRight, true) => Some(CaretMotion::WordRight),
            (Key::Home, false) => Some(CaretMotion::Home),
            (Key::End, false) => Some(CaretMotion::End),
            _ => None,
        };
        let changed = if let Some(motion) = motion {
            let Some(state) = self.input_state_mut(focused) else {
                return true;
            };
            state.move_caret(motion, modifiers.shift)
        } else {
            match key {
                Key::Backspace => self
                    .input_state_mut(focused)
                    .is_some_and(|state| state.delete_backwards()),
                Key::Delete => self
                    .input_state_mut(focused)
                    .is_some_and(|state| state.delete_forwards()),
                _ => return false,
            }
        };
        if changed {
            self.commit_input_text(focused);
            // A caret move repaints the field; without the mark the caret
            // would only move on the next unrelated repaint.
            self.mark_paint(focused);
        }
        true
    }

    /// Inserts committed text into the focused field.
    fn edit_with_text(&mut self, text: &str) -> bool {
        let Some(focused) = self.focus else {
            return false;
        };
        if self.input_state(focused).is_none() {
            return false;
        }
        let inserted = {
            let Some(state) = self.input_state_mut(focused) else {
                return true;
            };
            state.insert(text)
        };
        if inserted {
            self.commit_input_text(focused);
            self.mark_paint(focused);
        }
        true
    }

    /// Writes the live value back into the node the text is drawn from, and
    /// tells the app.
    ///
    /// The description still owns the *layout* of the field — a new value
    /// changes width, which is a LAYOUT input — so the text content is
    /// updated in place instead of waiting for the app to re-describe. That
    /// is what makes typing cost one node rather than one screen (A3).
    fn commit_input_text(&mut self, id: NodeId) {
        let Some(state) = self.input_state(id) else {
            return;
        };
        let displayed = state.displayed();
        let changed = self
            .tree
            .get(id)
            .and_then(|node| node.children.first())
            .and_then(|child| self.tree.get(*child))
            .and_then(|child| child.text.clone())
            .is_some_and(|content| content.text != displayed);
        if changed
            && let Some(child) = self
                .tree
                .get(id)
                .and_then(|node| node.children.first())
                .copied()
            && let Some(node) = self.tree.get_mut(child)
        {
            if let Some(content) = node.text.as_mut() {
                content.text = displayed.clone();
            }
            node.flags.insert(gost_core::NodeFlags::LAYOUT);
            node.flags.insert(gost_core::NodeFlags::PAINT);
        }
        // The app learns about the edit through the handler it registered;
        // `on_input` is the existing contract, so widgets and apps keep
        // working without a second callback type.
        let handler = self.tree.get(id).and_then(|node| node.on_input.clone());
        if let Some(handler) = handler {
            let text = self
                .input_state(id)
                .map(|state| state.text.clone())
                .unwrap_or_default();
            handler(&text);
        }
    }

    /// Composition text from an input method, painted but not yet committed.
    pub fn set_preedit(&mut self, text: &str) -> bool {
        let Some(focused) = self.focus else {
            return false;
        };
        if self.input_state(focused).is_none() {
            return false;
        }
        let changed = self
            .input_state_mut(focused)
            .is_some_and(|state| state.set_preedit(text));
        if changed {
            self.commit_input_text(focused);
            self.mark_paint(focused);
        }
        changed
    }

    /// Whether the focused widget is an editable field: the platform uses
    /// this to ask the OS for an input method, instead of trusting an app
    /// callback that has to remember to say so.
    #[must_use]
    pub fn focus_is_editable(&self) -> bool {
        self.focus.is_some_and(|id| self.input_state(id).is_some())
    }

    /// Adopts declared seeds into the live editing state.
    ///
    /// A seed that is unchanged since last time means "the app re-described
    /// the same value", which must NOT reset a caret the user parked in the
    /// middle of the text. A changed seed means the app set the value, and
    /// wins. Getting this backwards is the classic way a text field fights
    /// its user: every keystroke would snap the caret to the end.
    fn seed_inputs(&mut self) {
        let seeds: Vec<(NodeId, Option<String>)> = self
            .tree
            .iter()
            .filter(|node| node.input_seed.is_some())
            .map(|node| (node.id, node.input_seed.clone()))
            .collect();
        for (id, seed) in seeds {
            let Some(seed) = seed else { continue };
            let declared = self
                .input_state(id)
                .map(|state| state.declared.clone())
                .unwrap_or_default();
            let exists = self.input_state(id).is_some();
            if exists && declared == seed {
                continue;
            }
            if let Some(state) = self.input_state_mut(id) {
                state.set_declared(seed);
            }
        }
        // Fields that stopped being editable (or whose slot was recycled) drop
        // their state; otherwise a later widget landing on the same arena slot
        // would inherit someone else's half-typed text.
        let generations: Vec<(usize, u32)> = self
            .tree
            .iter()
            .map(|node| (node.id.0, self.tree.generation(node.id)))
            .collect();
        let mut alive: std::collections::HashMap<usize, u32> = std::collections::HashMap::new();
        for (index, generation) in generations {
            alive.insert(index, generation);
        }
        for index in 0..self.inputs.len() {
            let Some(Some((tagged, _))) = self.inputs.get(index) else {
                continue;
            };
            let still_editable = alive.get(&index) == Some(tagged)
                && self
                    .tree
                    .get(NodeId(index))
                    .is_some_and(|node| node.input_seed.is_some());
            if !still_editable {
                self.inputs[index] = None;
            }
        }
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
                let mut element = (build)();
                // The closure returns an ordinary element; the binding that
                // made this node a region belongs to the node, not to one
                // description. Without re-attaching it the first application
                // would clear `node.region` (sync writes the description's
                // fields, and the fresh element has none) and the region could
                // never fire a second time. Caught by a pixel-parity test:
                // the screen kept showing the value from step 1.
                element.region = self.tree.get(node_id).and_then(|node| node.region.clone());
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

    /// Recomputes damage against the previous scene, for measurement only.
    ///
    /// Takes the previous scene rather than cloning it: the frame path hands
    /// ownership over, and a clone here (0.34 ms measured) would have made
    /// the published cost of `damage_from` include work the real frame does
    /// not do.
    pub fn damage_for_probe(&mut self) -> gost_render::Damage {
        let previous = self.previous_scene.take().unwrap_or_default();
        let damage = self.scene.damage_from(&previous);
        self.previous_scene = Some(previous);
        damage
    }

    /// Exposes the scene pass for measurement (see `perf --typing`). Not part
    /// of the frame contract; a probe must not become an API by accident.
    pub fn rebuild_scene_for_probe(&mut self) {
        self.rebuild_scene();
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
                // Painted space, not `node.rect`: inside a scrolled container
                // the layout rect and what is drawn are different rectangles,
                // and A2d established that every position a user or an
                // assistive technology is given must be the painted one.
                .and_then(|node| self.tree.painted_rect(node.id))
        {
            let ring = gost_core::Rect::new(
                rect.x - 3.0,
                rect.y - 3.0,
                rect.width + 6.0,
                rect.height + 6.0,
            );
            // The ring follows the shape it surrounds. A fixed 7.0 was baked
            // in, so a square button got a rounded ring and a pill-shaped one
            // got a visibly wrong outline. Growing the radius by the ring's
            // own offset keeps the outer edge concentric with the node's
            // corner instead of pinching it.
            self.scene.push_for_node(
                gost_render::Primitive::Stroke {
                    rect: ring,
                    radius: {
                        // The node's OWN radius, always. A zero radius is a
                        // square node, not a missing value: treating it as
                        // "unset" made a square button grow a rounded ring,
                        // which the test caught before it shipped.
                        let source = self
                            .tree
                            .get(id)
                            .map(|node| node.style.radius)
                            .unwrap_or_default();
                        gost_core::Corners {
                            top_left: source.top_left + 3.0,
                            top_right: source.top_right + 3.0,
                            bottom_right: source.bottom_right + 3.0,
                            bottom_left: source.bottom_left + 3.0,
                        }
                    },
                    border: gost_core::paint::Border::new(2.0, self.theme.colors.accent),
                    opacity: 1.0,
                },
                id,
            );
        }
        // Caret. Drawn by the runtime because the runtime owns the caret: a
        // widget drawing its own would have to duplicate the editing state to
        // know where the cursor is. Everything is collected immutably first and
        // the primitive is pushed after, since `push_for_node` needs the tree
        // and the scene at the same time.
        let caret = self.focus.and_then(|id| {
            let state = self.input_state(id)?;
            let value_node = self
                .tree
                .get(id)
                .and_then(|node| node.children.first())
                .copied()
                .and_then(|child| self.tree.get(child))?;
            let style = value_node.text.as_ref()?.style.clone();
            let rect = self.tree.painted_rect(value_node.id)?;
            Some((id, state.displayed(), state.displayed_caret(), style, rect))
        });
        if let Some((focused, text, index, style, rect)) = caret {
            // The offset comes from the *shaped layout*, at the cluster that
            // starts at the caret's character. The previous version summed
            // per-character advances, which ignores kerning entirely: for
            // "Wave" the naive sum is ~1.4 px short by the third character,
            // so the caret visibly detached from the text it was inside.
            // Byte-vs-character conversion lives inside `glyph_offset_for_char`
            // and nowhere else, because that mix puts the caret mid-letter for
            // every two-byte script.
            let offset = self
                .fonts
                .glyph_offset_for_char(&text, &style, index, Some(rect.width))
                .map(|(_, x)| x)
                .unwrap_or(0.0);
            let height = rect.height.clamp(12.0, 24.0);
            let line = gost_core::Rect::new(
                rect.x + offset + 1.0,
                rect.y + (rect.height - height) * 0.5,
                2.0,
                height,
            );
            self.scene.push_for_node(
                gost_render::Primitive::Fill {
                    rect: line,
                    radius: gost_core::Corners::default(),
                    paint: gost_core::paint::Paint::Solid(self.theme.colors.text),
                },
                focused,
            );
        }

        for node in self.tree.iter_mut() {
            node.flags.remove(gost_core::NodeFlags::PAINT);
        }
        self.stats.primitives_built = self.scene.primitives.len();
    }

    /// Paints the current scene with the CPU renderer.
    pub fn paint_cpu(&mut self) -> Result<(), RuntimeError> {
        // Before the scene borrow: a widget-generated image (a QR matrix) has
        // to exist in `images` by the time the backends are handed pixels.
        self.collect_generated_images();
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
            Self::provide_images(&self.images, scene, &mut self.renderer);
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
        Self::provide_images(&self.images, scene, &mut self.renderer);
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

    /// Default wheel behaviour: scrolls the nearest clipped ancestor of the
    /// hit chain and starts its momentum. Returns true when something moved.
    ///
    /// Bounds come from the laid-out tree, not from the widget: the scroll
    /// range of a clip node is `content_bottom - viewport_height`, recomputed
    /// per event, so a tree that shrank mid-spin stops at the new bound.
    fn wheel_scroll_default(&mut self, chain: &[NodeId], delta: f32) -> bool {
        // Deepest clipped ancestor of the hit node (the hit node itself
        // included): clip marks a scroll viewport per ADR-019.
        let Some(viewport) = chain
            .iter()
            .rev()
            .copied()
            .find(|id| self.tree.get(*id).is_some_and(|node| node.style.clip))
        else {
            return false;
        };
        let Some(max_offset) = self.scroll_max_offset(viewport) else {
            return false;
        };
        if max_offset <= 0.0 {
            return false;
        }
        let current = self
            .tree
            .get(viewport)
            .map(|node| node.scroll.y)
            .unwrap_or(0.0);
        let helper = Momentum {
            node: viewport,
            generation: 0,
            velocity: 0.0,
        };
        let moved = helper.step_now(current, delta, max_offset);
        if !self.set_scroll(viewport, 0.0, moved) {
            return false;
        }
        // Immediate wheel response also carries momentum: a fast trackpad
        // emits many small deltas, and their kicks accumulate into a coast.
        let velocity = self
            .momentum
            .as_ref()
            .map_or(0.0, |m| if m.node == viewport { m.velocity } else { 0.0 });
        let kicked = Momentum::kicked(
            &Momentum {
                node: viewport,
                generation: 0,
                velocity: 0.0,
            },
            velocity,
            delta,
        );
        let generation = self.tree.generation(viewport);
        self.momentum = Some(Momentum {
            node: viewport,
            generation,
            velocity: kicked,
        });
        true
    }

    /// Content-driven scroll bound of a clipped node, or None when the node
    /// does not exist. The content bottom is the deepest laid-out child edge;
    /// children live in content space, so no scroll correction applies here.
    fn scroll_max_offset(&self, viewport: NodeId) -> Option<f32> {
        let node = self.tree.get(viewport)?;
        let content_bottom = node
            .children
            .iter()
            .filter_map(|&child| self.tree.get(child))
            .map(|child| child.rect.y + child.rect.height)
            .fold(0.0_f32, f32::max);
        Some((content_bottom - node.rect.height).max(0.0))
    }

    /// Advances every runtime-owned animation by `dt` seconds. Returns true
    /// when a frame is needed. `dt` is always caller-supplied: the physics
    /// must stay testable without a wall clock.
    pub fn advance_animations(&mut self, dt: f32) -> bool {
        if dt <= 0.0 {
            return self.momentum.is_some();
        }
        let Some(momentum) = self.momentum else {
            return false;
        };
        // A dead or recycled node ends its spin; nothing else does.
        if !self.tree.is_alive(momentum.node)
            || self.tree.generation(momentum.node) != momentum.generation
        {
            self.momentum = None;
            return false;
        }
        let max_offset = self.scroll_max_offset(momentum.node).unwrap_or(0.0);
        let offset = self
            .tree
            .get(momentum.node)
            .map(|node| node.scroll.y)
            .unwrap_or(0.0);
        let (velocity, moved) = momentum.integrate(momentum.velocity, dt, offset, max_offset);
        self.set_scroll(momentum.node, 0.0, moved);
        if velocity == 0.0 || moved >= max_offset || moved <= 0.0 {
            // Settled: decayed out, or pinned at either bound.
            let pinned = moved >= max_offset || moved <= 0.0;
            self.momentum = if pinned || velocity == 0.0 {
                None
            } else {
                Some(Momentum {
                    node: momentum.node,
                    generation: momentum.generation,
                    velocity,
                })
            };
        } else {
            self.momentum = Some(Momentum {
                node: momentum.node,
                generation: momentum.generation,
                velocity,
            });
        }
        true
    }

    /// Whether a runtime-owned animation (scroll momentum) is still running.
    /// The platform extends its wait deadline while this is true, so a fling
    /// keeps animating an otherwise idle screen.
    #[must_use]
    pub fn has_active_animations(&self) -> bool {
        match &self.momentum {
            Some(m) => self.tree.is_alive(m.node) && self.tree.generation(m.node) == m.generation,
            None => false,
        }
    }

    /// Registers (or replaces) the pixels for a handle.
    ///
    /// The runtime owns the data so a scene never carries buffers: widgets
    /// name a handle, and every backend is handed the bytes explicitly. A
    /// replaced handle invalidates backends on their next draw, which is why
    /// this is an explicit call and not a side effect of `prepare`.
    pub fn register_image(
        &mut self,
        handle: gost_core::image::ImageHandle,
        data: gost_render::ImageData,
    ) {
        self.images.insert(handle, data);
    }

    /// Pixels for a handle, if the app registered them.
    #[must_use]
    pub fn image(&self, handle: gost_core::image::ImageHandle) -> Option<&gost_render::ImageData> {
        self.images.get(&handle)
    }

    /// Registers pixels that the description generated itself
    /// (`Element::generated_image`: a QR matrix, a heat map). Collected before
    /// painting, so an app never tracks handles for images it did not load.
    ///
    /// Only new or changed pixels are touched: comparing by pointer first is
    /// enough because a rebuild passes a fresh `Rc` only when the widget
    /// re-rasterized.
    fn collect_generated_images(&mut self) {
        for id in self.tree.iter().map(|node| node.id).collect::<Vec<_>>() {
            let Some(node) = self.tree.get(id) else {
                continue;
            };
            let Some((handle, _)) = node.image else {
                continue;
            };
            let Some(pixels) = &node.image_pixels else {
                continue;
            };
            let known = self
                .generated_pixels
                .get(&handle)
                .is_some_and(|existing| std::rc::Rc::ptr_eq(existing, pixels));
            if !known {
                self.generated_pixels
                    .insert(handle, std::rc::Rc::clone(pixels));
                self.images.insert(handle, pixels.as_ref().clone());
            }
        }
    }

    /// Hands every handle the scene references to a backend. Called by the
    /// painting paths; separate so a test harness can use the same contract.
    fn provide_images(
        images: &std::collections::HashMap<gost_core::image::ImageHandle, gost_render::ImageData>,
        scene: &gost_render::Scene,
        renderer: &mut impl gost_render::Renderer,
    ) {
        let mut seen = std::collections::HashSet::new();
        for primitive in &scene.primitives {
            if let gost_render::Primitive::Image { handle, .. } = primitive {
                if !seen.insert(*handle) {
                    continue;
                }
                if let Some(data) = images.get(handle) {
                    renderer.register_image(*handle, data.clone());
                }
            }
        }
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
            out.push_str(&node.json());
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
                // The activation owner is the nearest node on the chain that
                // can be activated at all — a click handler or a focus stop —
                // which is exactly what `hit_test` returns. `chain.last()` is
                // the deepest *painted* node and can be a handler-less leaf:
                // tapping the label of a `ListRow` pressed the text child, and
                // the row's click was silently swallowed (found by the Tabs
                // pane test, not by reading this code).
                let Some(target) = self
                    .tree
                    .hit_test(raw.position)
                    .or_else(|| chain.last().copied())
                else {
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
                // Pressing a focusable node focuses it, walking down from the
                // exact target to the nearest focusable ancestor. A field that
                // can only be focused by Tab is not reachable by a mouse user,
                // and a field that steals focus from a non-focusable press is
                // worse: hence the walk stops at the first focusable node.
                if let Some(focus_target) = chain.iter().rev().copied().find(|id| {
                    self.tree
                        .get(*id)
                        .is_some_and(|node| node.focusable && !node.disabled)
                }) {
                    let changed = self.focus != Some(focus_target);
                    if changed {
                        self.focus = Some(focus_target);
                        self.focus_generation = self.tree.generation(focus_target);
                        self.mark_paint(focus_target);
                    }
                }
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
                let flow = self.bubble(chain.clone(), info, |node, info| {
                    node.on_wheel
                        .as_ref()
                        .map(|handler| handler(delta, info.modifiers))
                        .unwrap_or(EventFlow::Continue)
                });
                if flow.is_stop() {
                    return true;
                }
                // No handler claimed the wheel: the runtime scrolls the
                // nearest clipped ancestor itself. Before this existed, a
                // ScrollView only scrolled when the app rebuilt the screen
                // with a new offset — the widget was a viewer of a number
                // nothing ever changed.
                self.wheel_scroll_default(&chain, delta)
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
                // Editing keys are consumed by the field itself and never
                // bubble: an app-level ArrowLeft must not fight the caret,
                // and a field must not lose its Home to a scroll container.
                // Tab/Enter are excluded - they are focus and activation.
                if self.edit_with_key(key, modifiers) {
                    return true;
                }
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
                if self.edit_with_text(&text) {
                    return true;
                }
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

    /// Live editing state of a node, if it is an editable field whose slot is
    /// still the one this state belongs to.
    #[must_use]
    pub fn input_state(&self, id: NodeId) -> Option<&crate::input::InputState> {
        let generation = self.tree.generation(id);
        self.inputs
            .get(id.0)
            .and_then(|slot| slot.as_ref())
            .filter(|(tagged, _)| *tagged == generation)
            .map(|(_, state)| state)
    }

    /// Mutable editing state, creating it for the current generation.
    pub fn input_state_mut(&mut self, id: NodeId) -> Option<&mut crate::input::InputState> {
        if !self.tree.is_alive(id) {
            return None;
        }
        let generation = self.tree.generation(id);
        if self.inputs.len() <= id.0 {
            self.inputs.resize(self.inputs.len().max(id.0 + 1), None);
        }
        if self.inputs[id.0].as_ref().map(|(tagged, _)| *tagged) != Some(generation) {
            self.inputs[id.0] = None;
        }
        let slot = self.inputs[id.0]
            .get_or_insert_with(|| (generation, crate::input::InputState::new(String::new())));
        Some(&mut slot.1)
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

    /// Whether a node sits inside the currently active modal scope. Used by
    /// tests and by the a11y bridge to check that focus did not escape.
    #[must_use]
    pub fn is_inside_active_scope(&self, id: NodeId) -> bool {
        match self.active_scope() {
            Some(scope) => self.scope_root(id) == Some(scope),
            None => false,
        }
    }

    /// The innermost focus scope containing a node, if any.
    ///
    /// A modal dialog is a scope: keyboard focus must not walk out of it while
    /// it is open, and it must not be possible to Tab into the screen behind.
    fn scope_root(&self, id: NodeId) -> Option<(NodeId, u32)> {
        let mut current = self.tree.get(id).map(|node| node.id);
        // Walking up and returning on the first hit makes the innermost scope
        // win, which is what a dialog inside a dialog has to mean.
        while let Some(node_id) = current {
            let node = match self.tree.get(node_id) {
                Some(node) => node,
                None => break,
            };
            if node.focus_scope {
                return Some((node_id, self.tree.generation(node_id)));
            }
            current = node.parent;
        }
        None
    }

    /// The active scope: whichever modal subtree currently holds focus, or
    /// the outermost newly opened one when focus is elsewhere.
    fn active_scope(&self) -> Option<(NodeId, u32)> {
        if let Some(focused) = self.focus
            && let Some(scope) = self.scope_root(focused)
        {
            return Some(scope);
        }
        // A scope that just appeared and is not in the return stack is a modal
        // that was opened: focus has to move inside it, or a keyboard user is
        // left typing into the screen behind an unreachable dialog.
        let live: Vec<(NodeId, u32)> = self
            .tree
            .iter()
            .filter(|node| node.focus_scope)
            .map(|node| (node.id, self.tree.generation(node.id)))
            .collect();
        live.into_iter().find(|(id, generation)| {
            !self
                .scope_return
                .iter()
                .any(|(known, tagged)| known == id && tagged == generation)
        })
    }

    /// Applies modal focus rules after the tree changed: enter a scope that
    /// opened, restore the origin when it closes.
    fn manage_scopes(&mut self) {
        // Prune scopes that no longer exist; their saved focus only matters
        // while the scope is up, and a recycled slot must not resurrect it.
        self.scope_return.retain(|(id, generation)| {
            self.tree.is_alive(*id) && self.tree.generation(*id) == *generation
        });

        if let Some(scope) = self.active_scope() {
            let inside = self
                .focus
                .is_some_and(|focused| self.scope_root(focused) == Some(scope));
            if !inside {
                if let Some(focused) = self.focus {
                    let generation = self.tree.generation(focused);
                    if !self.scope_return.contains(&(focused, generation)) {
                        self.scope_return.push((focused, generation));
                    }
                }
                if let Some(first) = self.scope_candidates(scope).first().copied() {
                    self.focus = Some(first);
                    self.focus_generation = self.tree.generation(first);
                }
            }
            return;
        }

        // No scope left: hand focus back to the node that was focused before
        // the dialog opened, if that node is still alive. Silent loss of focus
        // on close is the behaviour that makes a keyboard user lose their place.
        while let Some((id, generation)) = self.scope_return.pop() {
            if self.tree.is_alive(id)
                && self.tree.generation(id) == generation
                && self
                    .tree
                    .get(id)
                    .is_some_and(|node| node.focusable && !node.disabled)
            {
                self.focus = Some(id);
                self.focus_generation = generation;
                return;
            }
        }
    }

    /// Focusable descendants of a scope, in tree order.
    ///
    /// Pre-order DFS *is* that order, so there is nothing to sort: a sort here
    /// would only be a way to get it wrong by reordering siblings.
    fn scope_candidates(&self, scope: (NodeId, u32)) -> Vec<NodeId> {
        let mut found = Vec::new();
        self.collect_scope_nodes(scope.0, &mut found);
        found
    }

    fn collect_scope_nodes(&self, id: NodeId, out: &mut Vec<NodeId>) {
        let Some(node) = self.tree.get(id) else {
            return;
        };
        if node.focusable && !node.disabled {
            out.push(id);
        }
        for &child in &node.children {
            self.collect_scope_nodes(child, out);
        }
    }

    /// Moves keyboard focus to the next focusable node. Returns true when it changed.
    pub fn focus_next(&mut self, forward: bool) -> bool {
        let ids: Vec<NodeId> = match self.active_scope() {
            // A modal scope restricts the candidate list: Tab wraps inside the
            // dialog instead of walking the screen behind it.
            Some(scope) => self.scope_candidates(scope),
            None => self
                .tree
                .iter()
                .filter(|node| node.focusable && !node.disabled)
                .map(|node| node.id)
                .collect(),
        };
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
