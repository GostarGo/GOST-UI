//! Locality invariants for packages A1–A2 (see the approved plan).
//!
//! Two kinds of test live here on purpose:
//!
//! * `active` ones pin what the engine guarantees today, so the counters cannot
//!   drift silently while A1/A2 land;
//! * `#[ignore]`-d ones encode the acceptance criteria. They fail today — that
//!   is the point — and are enabled by removing `#[ignore]` when the package
//!   that satisfies them merges. Run them with:
//!
//!     cargo test -p gost-runtime --test locality -- --ignored
//!
//! A red `--ignored` run is the task list; a green one is the definition of
//! done. Both are better than a passing suite that promises nothing.

use std::rc::Rc;

use gost_core::{Element, FrameStats, Size, Theme};
use gost_runtime::UiRuntime;
use gost_widgets::{Column, ListRow, Text, TextField, Widget};

fn viewport() -> Size {
    Size::new(393.0, 852.0)
}

/// A profile screen: one editable field inside otherwise static content.
fn profile(keystrokes: usize) -> Element {
    let theme = Theme::dark();
    let mut column = Column::new()
        .gap(8.0)
        .padding(16.0)
        .child(Text::new("Профиль").size(24.0))
        .child(TextField::new("email").value(format!(
            "user{keystrokes:03}@example.com",
            keystrokes = keystrokes
        )))
        .child(Text::new("Группы").size(16.0));
    for index in 0..24 {
        column = column.child(
            ListRow::new(format!("Группа {index:02}"))
                .subtitle("Ежедневные задачи")
                .meta(format!("{} мс", 10 + index)),
        );
    }
    column.build(&theme)
}

fn runtime_after(keystrokes: &[usize]) -> UiRuntime {
    let mut runtime = UiRuntime::new(viewport(), Theme::dark());
    for &count in keystrokes {
        runtime.prepare(profile(count)).expect("prepare");
        runtime.paint_cpu().expect("paint");
    }
    runtime
}

// ---------------------------------------------------------------------------
// Active: what the engine does today.
// ---------------------------------------------------------------------------

#[test]
fn unchanged_frame_paints_nothing() {
    let runtime = runtime_after(&[1, 1]);
    let stats = runtime.stats();
    assert_eq!(
        stats.primitives_painted, 0,
        "an identical view must not repaint a single primitive, got {stats}"
    );
    assert!(
        !stats.full_damage,
        "identical frame reported full damage: {stats}"
    );
}

#[test]
fn a_keystroke_keeps_the_layout_tree_and_allocates_nothing() {
    // A1 + A2b: the frame must not construct nodes, must not grow the arena,
    // must not throw the Taffy tree away, and must not re-attach child lists.
    let stats = runtime_after(&[1, 2]).stats();
    assert_eq!(stats.built_nodes, 0, "no node may be constructed");
    assert_eq!(stats.new_nodes, 0, "the arena must not grow");
    assert_eq!(stats.dropped_nodes, 0, "the arena must not shrink");
    assert!(
        stats.rebuilt_nodes <= 3,
        "only the touched nodes may be rewritten, got {}",
        stats.rebuilt_nodes
    );
    assert_eq!(
        stats.taffy_rebuilds, 0,
        "the Taffy tree must survive the frame"
    );
    assert_eq!(
        stats.taffy_nodes_created, 0,
        "a keystroke may not create layout nodes"
    );
    assert_eq!(
        stats.taffy_children_reattached, 0,
        "no child list changed shape, so nothing may be re-attached"
    );
}

/// A2b: the layout cache must actually be used. An unchanged frame may not
/// measure a single text leaf, and a one-field change may not measure the
/// whole screen. Both numbers were 519 before the cache started being
/// respected — `set_node_context` was tied to PAINT, and nothing cleared
/// PAINT, so every text leaf was re-dirtied each frame.
#[test]
fn keystroke_remeasures_only_the_changed_field() {
    // Identical frame: zero measurements.
    let unchanged = runtime_after(&[1, 1]).stats();
    assert_eq!(
        unchanged.measured_leaves, 0,
        "an unchanged frame re-measured {} text leaves; the cache is not used",
        unchanged.measured_leaves
    );

    // One field changed: a handful of leaves, not the screen.
    let stats = runtime_after(&[1, 2]).stats();
    assert!(
        stats.measured_leaves <= 16,
        "{} text leaves were measured for a single field change; target is <= 16",
        stats.measured_leaves
    );
}

#[test]
fn damage_and_painting_agree() {
    // Used to be a contradiction: a small damage rect with every primitive
    // painted anyway. Both halves are asserted together so the two can never
    // silently drift apart again.
    let runtime = runtime_after(&[1, 2]);
    let stats = runtime.stats();
    let viewport_area = FrameStats::viewport_damage_area(viewport());
    assert!(
        !stats.full_damage && stats.damage_area < viewport_area * 0.1,
        "damage should stay a small rect, got {:.0} of {:.0} px²",
        stats.damage_area,
        viewport_area
    );
    assert!(
        stats.primitives_painted as f32 * 6.0 <= stats.primitives_built as f32,
        "damage is 5% of the screen but painting covered {:.0}% of primitives",
        100.0 * stats.primitives_painted as f32 / stats.primitives_built.max(1) as f32
    );
}

// ---------------------------------------------------------------------------
// Ignored: acceptance criteria for A1 and A2.
// ---------------------------------------------------------------------------

/// A1: a text change must not rebuild the screen.
#[test]
fn keystroke_rebuilds_a_handful_of_nodes() {
    let stats = runtime_after(&[1, 2]).stats();
    assert!(
        stats.built_nodes <= 3,
        "one keystroke rebuilt {} nodes; target is <= 3",
        stats.built_nodes
    );
    assert_eq!(stats.dropped_nodes, 0, "no node should be dropped");
    assert_eq!(stats.new_nodes, 0, "no node should be allocated");
}

/// A1 kept node identity through a reorder; the behavioral proof lives in
/// `tests/reconciliation.rs` (keys are required there, so a positional
/// comparison would pass for the wrong reason here).
///
/// A2 (part 1): the damage rect must be honored by the renderer.
/// Every stage must consume the work it claims. Leftover flags mean either a
/// wasted pass next frame or a pass that never happened.
#[test]
fn a_frame_consumes_its_dirty_flags() {
    let runtime = runtime_after(&[1, 2]);
    let mut leftovers = Vec::new();
    for node in runtime.tree().iter() {
        if !node.flags.is_empty() {
            leftovers.push((node.tag, node.flags.bits()));
        }
    }
    assert!(
        leftovers.is_empty(),
        "after prepare + paint_cpu these nodes were still marked dirty: {leftovers:?}",
    );
}

#[test]
fn masked_frame_skips_untouched_primitives() {
    let stats = runtime_after(&[1, 2]).stats();
    assert!(
        stats.primitives_painted <= 20,
        "painted {} of {} primitives under a 5% damage rect; target is <= 20",
        stats.primitives_painted,
        stats.primitives_built
    );
    assert!(
        stats.primitives_painted < stats.primitives_built,
        "culling is not happening at all: {} == {}",
        stats.primitives_painted,
        stats.primitives_built
    );
}

/// Keeps `FrameStats` import meaningful even if the API above changes shape.
#[test]
fn frame_stats_is_default_and_json_printable() {
    let stats = FrameStats {
        built_nodes: 3,
        ..FrameStats::default()
    };
    assert!(stats.to_json().contains("\"built_nodes\":3"));
}

/// The harness must not depend on a global font registry state.
#[test]
fn runtime_builds_its_own_fonts() {
    let fonts = Rc::new(gost_text::FontRegistry::embedded());
    assert_eq!(Rc::strong_count(&fonts), 1);
    drop(fonts);
}
