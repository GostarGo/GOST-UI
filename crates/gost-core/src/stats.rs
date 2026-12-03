//! Per-frame work counters.
//!
//! These exist so "the update got localized" is a measurement instead of an
//! impression. Timing alone cannot prove locality: a hosted runner is noisy,
//! while a count of rebuilt nodes, re-measured leaves and painted primitives is
//! deterministic and reviewable in a PR diff.
//!
//! The baseline in `docs/bench/locality-baseline.json` records what the current
//! full-rebuild engine costs; packages A1–A2 are expected to *lower* those
//! numbers, and the CI gate fails if they grow.

use std::fmt;

/// Counters for one frame: build -> layout -> scene -> paint.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameStats {
    /// Nodes constructed from a new `Element` this frame. After A1 this is the
    /// headline number: it must approach "only the genuinely new nodes".
    pub built_nodes: usize,
    /// Nodes whose fields actually differed and were rewritten. A keystroke
    /// should touch a handful, never the whole screen — this is the counter
    /// that separates "sync visited" from "content changed".
    pub rebuilt_nodes: usize,
    /// Nodes handed a different closure object this frame.
    ///
    /// Always high and always harmless-looking: every widget `build()`
    /// allocates fresh handlers, so this tracks allocation churn, not visible
    /// work. It is reported so nobody mistakes it for `rebuilt_nodes` or
    /// quietly folds one into the other.
    pub handlers_replaced: usize,
    /// Nodes added to the arena this frame.
    pub new_nodes: usize,
    /// Nodes released from the arena this frame.
    pub dropped_nodes: usize,
    /// Whether the Taffy tree was thrown away and rebuilt from scratch.
    /// Must be 0 for an ordinary frame; 1 means every cached layout was lost.
    pub taffy_rebuilds: usize,
    /// Taffy nodes created this frame. Should track new UI nodes only.
    pub taffy_nodes_created: usize,
    /// Parent nodes whose child list had to be re-attached.
    pub taffy_children_reattached: usize,
    /// Text leaves the measure callback ran for.
    pub measured_leaves: usize,
    /// Nodes whose rect was written by the layout pass.
    pub layout_nodes_written: usize,
    /// Of those, nodes whose rect actually changed.
    pub layout_nodes_changed: usize,
    /// Primitives emitted into the scene.
    pub primitives_built: usize,
    /// Primitives actually handed to the renderer (A2: must drop to the
    /// primitives overlapping the damage rect).
    pub primitives_painted: usize,
    /// True when this frame was rasterized by the CPU and only blitted by the
    /// GPU. A counter, not an estimate: "the GPU fell back" without a number
    /// is exactly the kind of claim that hides a permanent regression.
    pub cpu_fallback_frame: bool,
    /// True when the frame repainted the whole surface.
    pub full_damage: bool,
    /// Damage area in logical px², or the whole viewport when `full_damage`.
    pub damage_area: f32,
}

impl FrameStats {
    pub fn viewport_damage_area(viewport: crate::geometry::Size) -> f32 {
        viewport.width.max(0.0) * viewport.height.max(0.0)
    }

    pub fn to_json(&self) -> String {
        format!(
            "{{\"built_nodes\":{},\"rebuilt_nodes\":{},\"handlers_replaced\":{},\"new_nodes\":{},\"dropped_nodes\":{},\
             \"taffy_rebuilds\":{},\"taffy_nodes_created\":{},\"taffy_children_reattached\":{},\"measured_leaves\":{},\"layout_nodes_written\":{},\
             \"layout_nodes_changed\":{},\"primitives_built\":{},\"primitives_painted\":{},\
             \"full_damage\":{},\"damage_area\":{:.1}}}",
            self.built_nodes,
            self.rebuilt_nodes,
            self.handlers_replaced,
            self.new_nodes,
            self.dropped_nodes,
            self.taffy_rebuilds,
            self.taffy_nodes_created,
            self.taffy_children_reattached,
            self.measured_leaves,
            self.layout_nodes_written,
            self.layout_nodes_changed,
            self.primitives_built,
            self.primitives_painted,
            self.full_damage,
            self.damage_area
        )
    }
}

impl fmt::Display for FrameStats {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "  built_nodes          {}", self.built_nodes)?;
        writeln!(
            f,
            "  rebuilt_nodes        {} (fields that actually differed)",
            self.rebuilt_nodes
        )?;
        writeln!(
            f,
            "  handlers_replaced    {} (closure churn, not visible work)",
            self.handlers_replaced
        )?;
        writeln!(f, "  new_nodes            {}", self.new_nodes)?;
        writeln!(f, "  dropped_nodes        {}", self.dropped_nodes)?;
        writeln!(
            f,
            "  taffy_rebuilds       {} (1 means the layout was thrown away)",
            self.taffy_rebuilds
        )?;
        writeln!(f, "  taffy_nodes_created  {}", self.taffy_nodes_created)?;
        writeln!(
            f,
            "  taffy_children_reattached {}",
            self.taffy_children_reattached
        )?;
        writeln!(f, "  measured_leaves        {}", self.measured_leaves)?;
        writeln!(f, "  layout_nodes_written {}", self.layout_nodes_written)?;
        writeln!(f, "  layout_nodes_changed {}", self.layout_nodes_changed)?;
        writeln!(f, "  primitives_built     {}", self.primitives_built)?;
        writeln!(f, "  primitives_painted   {}", self.primitives_painted)?;
        writeln!(
            f,
            "  damage               {} ({:.0} px²)",
            if self.full_damage { "FULL" } else { "rect" },
            self.damage_area
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_all_zero() {
        let stats = FrameStats::default();
        assert_eq!(stats.built_nodes, 0);
        assert!(!stats.full_damage);
        assert_eq!(stats.damage_area, 0.0);
    }

    #[test]
    fn json_covers_every_counter() {
        let stats = FrameStats {
            built_nodes: 7,
            primitives_painted: 3,
            full_damage: true,
            damage_area: 12.5,
            ..FrameStats::default()
        };
        let json = stats.to_json();
        for key in [
            "\"built_nodes\":7",
            "\"primitives_painted\":3",
            "\"full_damage\":true",
            "\"damage_area\":12.5",
        ] {
            assert!(json.contains(key), "missing {key} in {json}");
        }
    }
}
