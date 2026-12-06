//! Behaviour of individual controls: what they draw around themselves, how many
//! tab stops they create, how arrows and clicks move the selection.
//!
//! Grouped by subject (one control family per file) so the test directory stays
//! navigable; the structural linter counts entries, and merging by meaning is
//! how it should be satisfied.

mod focus_ring;
mod segmented;
mod tabs;
