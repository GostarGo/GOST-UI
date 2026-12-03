//! Runtime-owned scroll momentum — the inertia behind a wheel or fling.
//!
//! Split into its own module because the physics parameters live here and
//! nowhere else; the runtime only integrates. Time is always passed in
//! (`advance_animations(dt)`), never read from the wall clock, so every test
//! can drive the decay deterministically instead of sleeping.

/// One scrollable node spinning down.
///
/// `generation` rides along because arena slots are recycled: a dead node's id
/// can be alive again as a different widget within the same spin.
#[derive(Clone, Copy, Debug)]
pub struct Momentum {
    pub node: gost_core::NodeId,
    pub generation: u32,
    /// px/s along the content axis; positive = scrolling down (offset grows).
    pub velocity: f32,
}

/// How much one wheel "line" moves the content, in px. Matches the platform's
/// conversion (`PixelDelta / 40`), so both paths hand the runtime the same unit.
pub const WHEEL_LINE_PX: f32 = 40.0;

/// Velocity kick per wheel line, px/s. A strong flick (3 lines) enters at
/// ~2 400 px/s and coasts for roughly a second of decay.
pub const WHEEL_KICK: f32 = 800.0;

/// Decay time constant, seconds: velocity shrinks by e^-1 ≈ 0.37 per 0.35 s.
/// Chosen by feel on the scroll probe, then frozen here so tests can rely on it.
pub const DECAY_TAU: f32 = 0.35;

/// Below this speed (px/s) the animation stops: fewer than half a pixel per
/// frame is invisible, and running a frame pipeline for it is waste.
pub const STOP_SPEED: f32 = 24.0;

impl Momentum {
    /// Immediate wheel response: one step now plus a kick into the momentum.
    /// Returns the new offset for the caller to store.
    #[must_use]
    pub fn step_now(&self, offset: f32, delta: f32, max_offset: f32) -> f32 {
        (offset - delta * WHEEL_LINE_PX).clamp(0.0, max_offset.max(0.0))
    }

    /// Velocity after a wheel event. `delta > 0` scrolls up, so the kick is
    /// negative; the clamp keeps the sign meaningful when the user flicks
    /// against the current spin.
    #[must_use]
    pub fn kicked(&self, velocity: f32, delta: f32) -> f32 {
        velocity - delta * WHEEL_KICK
    }

    /// Integrates one frame. Returns the new velocity; `0.0` means settled
    /// (either decayed out or pinned at a bound) and the caller drops the
    /// momentum.
    ///
    /// The position uses the CLOSED-FORM integral of exponentially decaying
    /// velocity, not `v * dt` at the step start: a left Riemann sum makes the
    /// landing point depend on frame pacing (measured: the same flick landed
    /// 19 px apart at 60 Hz and 30 Hz). With the closed form, 60 Hz and 30 Hz
    /// are the same path up to float rounding.
    #[must_use]
    pub fn integrate(&self, velocity: f32, dt: f32, offset: f32, max_offset: f32) -> (f32, f32) {
        let moved = offset + velocity * DECAY_TAU * (1.0 - (-dt / DECAY_TAU).exp());
        let decayed = velocity * (-dt / DECAY_TAU).exp();
        let clamped = moved.clamp(0.0, max_offset.max(0.0));
        let pinned = clamped != moved;
        if pinned || decayed.abs() < STOP_SPEED {
            (0.0, clamped)
        } else {
            (decayed, clamped)
        }
    }
}

// ---------------------------------------------------------------------
// The runtime's scroll API. It lives beside the physics it drives: the
// momentum struct alone was never the whole story, and splitting the two by
// file made every reader jump between them.
// ---------------------------------------------------------------------

use crate::UiRuntime;
use gost_core::NodeId;

impl UiRuntime {
    /// Default wheel behaviour: scrolls the nearest clipped ancestor of the
    /// hit chain and starts its momentum. Returns true when something moved.
    ///
    /// Bounds come from the laid-out tree, not from the widget: the scroll
    /// range of a clip node is `content_bottom - viewport_height`, recomputed
    /// per event, so a tree that shrank mid-spin stops at the new bound.
    pub(crate) fn wheel_scroll_default(&mut self, chain: &[NodeId], delta: f32) -> bool {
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
        self.refresh_virtual(viewport);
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
    pub(crate) fn scroll_max_offset(&self, viewport: NodeId) -> Option<f32> {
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
        if self.set_scroll(momentum.node, 0.0, moved) {
            self.refresh_virtual(momentum.node);
        }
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
}

impl UiRuntime {
    /// Moves the visible window of a virtualized node after its scroll changed.
    ///
    /// The description is not consulted: the spec lives on the node, which is
    /// the whole reason virtualization is inside the tree (ADR-030). Costs a
    /// few row builds, not a `view()` call.
    pub(crate) fn refresh_virtual(&mut self, id: gost_core::NodeId) {
        if self.tree.resync_virtual(id) {
            // The children were replaced, so the subtree needs layout and a
            // repaint; damage then narrows to what actually moved.
            self.damage_full = true;
            self.mark_paint(id);
        }
    }

    /// Refreshes every virtualized node under `id`, including `id` itself.
    ///
    /// The scroll is applied on the viewport, but the virtual list is a
    /// descendant of it: refreshing only the scrolled node moved the pixels and
    /// left the row window where it was.
    pub(crate) fn refresh_virtual_descendant(&mut self, id: gost_core::NodeId) {
        let mut targets = vec![id];
        let mut queue = vec![id];
        while let Some(current) = queue.pop() {
            let Some(node) = self.tree.get(current) else {
                continue;
            };
            for &child in &node.children {
                targets.push(child);
                queue.push(child);
            }
        }
        for target in targets {
            if self
                .tree
                .get(target)
                .is_some_and(|node| node.virtual_spec.is_some())
            {
                self.refresh_virtual(target);
            }
        }
    }
}
