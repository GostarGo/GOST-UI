//! Identity primitives shared by the description and retained-tree layers.
//!
//! [`WidgetKey`] lives here rather than in `node` or `element` because both
//! layers need it: `Element::key` stores one, `UiNode` matches by one. Keeping
//! it in `node` made the description layer reach into the retained-tree module,
//! a cycle the structural linter flags (and rightly so — the description should
//! not know how nodes are stored). See AGENTS.md "Structural hygiene".

/// Stable identity for a node across frames.
///
/// Explicit keys are the only way to survive reordering: unkeyed siblings match
/// positionally, so moving row 3 to position 1 moves its scroll and focus with
/// it. That is a documented limitation, not a bug to discover in production.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WidgetKey(pub u64);

impl From<u64> for WidgetKey {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<usize> for WidgetKey {
    fn from(value: usize) -> Self {
        Self(value as u64)
    }
}
