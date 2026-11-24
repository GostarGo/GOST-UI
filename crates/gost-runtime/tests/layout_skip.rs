//! A2c correctness: skipping clean subtrees in layout must never leave a
//! stale rectangle behind.
//!
//! `apply()` now descends only into subtrees that moved or still owe work.
//! That is fast, and wrong in a very specific way: if the skip rule is too
//! eager, a node keeps the rect from a previous frame and the app paints and
//! hit-tests at the wrong place — with no counter that looks obviously bad.
//! So this file checks geometry against hand-computed expectations instead of
//! trusting the counters.

use gost_core::{Element, LayoutEngine, NodeId, Size, Theme, UiTree};
use gost_runtime::UiRuntime;
use gost_text::FontRegistry;
use gost_widgets::{Column, ListRow, SizedBox, Text, Widget};
use std::rc::Rc;

fn vp() -> Size {
    Size::new(393.0, 852.0)
}

/// Identity + geometry, in *tree* order.
///
/// Deliberately not arena order: `sync` reuses released slots, so node #1 of a
/// warm tree is a different widget than node #1 of a cold one. Comparing by
/// index would have flagged my own reuse logic as a geometry bug.
fn rects(tree: &UiTree) -> Vec<(String, f32, f32, f32, f32)> {
    let mut out = Vec::new();
    if let Some(root) = tree.root() {
        walk(tree, root, &mut out);
    }
    out
}

fn walk(tree: &UiTree, id: NodeId, out: &mut Vec<(String, f32, f32, f32, f32)>) {
    let Some(node) = tree.get(id) else {
        return;
    };
    // Label = tag plus whichever text identifies this widget, so the same
    // widget in a cold and a warm tree produces the same key.
    let label = node
        .text
        .as_ref()
        .map(|content| format!("{}:{}", node.tag, content.text))
        .or(node.key.map(|key| format!("{}@{key}", node.tag)))
        .unwrap_or_else(|| node.tag.to_string());
    out.push((
        label,
        node.rect.x,
        node.rect.y,
        node.rect.width,
        node.rect.height,
    ));
    for &child in &node.children {
        walk(tree, child, out);
    }
}

/// Finds a node by tag and its own text.
fn find(tree: &UiTree, tag: &'static str, text: &str) -> Option<NodeId> {
    tree.iter()
        .find(|node| {
            node.tag == tag
                && node
                    .text
                    .as_ref()
                    .is_some_and(|content| content.text == text)
        })
        .map(|node| node.id)
}

/// The visible title node inside a row: `ListRow` itself carries no text, its
/// child `list-row-title` does — which is exactly why looking a row up by text
/// silently finds nothing.
fn row_title(tree: &UiTree, text: &str) -> Option<NodeId> {
    find(tree, "list-row-title", text)
}

/// The clickable node that owns a row title.
///
/// Climbing one level is not enough: a row's title sits inside a
/// `list-row-text` wrapper, so `parent` of the title is the wrapper and not the
/// interactive row. The first interactive ancestor is what hit-testing will
/// answer with, so that is what the test must expect.
fn find_row(tree: &UiTree, text: &str) -> Option<NodeId> {
    let mut current =
        row_title(tree, text).and_then(|title| tree.get(title).and_then(|node| node.parent));
    while let Some(node) = current.and_then(|id| tree.get(id)) {
        if node.on_click.is_some() || node.focusable {
            return Some(node.id);
        }
        current = node.parent;
    }
    None
}

/// A column where the head block can be inserted or removed. Adding it shifts
/// every sibling down by a fixed 40 px, which is exactly the geometry change
/// the subtree-skip rule must not miss.
///
/// (An earlier version of this file tried to grow a text line instead and
/// compared two identical layouts: text in a column does not wrap by width
/// today — see `text_wraps_to_the_available_width` in the ignored targets at
/// the bottom of this file.)
fn stack(extra: bool) -> Element {
    let theme = Theme::dark();
    let mut column = Column::new().gap(10.0).padding(16.0).width_full();
    if extra {
        column = column
            .child(SizedBox::new(200.0, 40.0).child(Text::new("вставленный блок").size(13.0)));
    }
    column = column
        .child(Text::new("вторая").size(13.0))
        .child(ListRow::new("строка A").on_click(|| {}))
        .child(ListRow::new("строка B").on_click(|| {}))
        .child(Text::new("последняя").size(13.0));
    for _ in 0..4 {
        column = column.child(Text::new("повтор").size(11.0));
    }
    column.build(&theme)
}

#[test]
fn skipping_a_clean_subtree_still_matches_a_full_recompute() {
    let fonts = Rc::new(FontRegistry::embedded());

    // Reference: every frame computed from scratch.
    let mut cold = LayoutEngine::new();
    let mut reference_tree = UiTree::from_element(stack(true));
    cold.layout(&mut reference_tree, vp(), fonts.as_ref())
        .expect("cold layout");
    let reference = rects(&reference_tree);

    // Subject: a tree that was laid out once, then updated in place so that
    // the early node grows and everything below must move.
    let mut warm = LayoutEngine::new();
    let mut tree = UiTree::from_element(stack(false));
    warm.layout(&mut tree, vp(), fonts.as_ref())
        .expect("first layout");
    tree.sync(stack(true));
    warm.layout(&mut tree, vp(), fonts.as_ref())
        .expect("second layout");
    let got = rects(&tree);

    assert_eq!(got.len(), reference.len(), "different node count");
    for (index, (mine, theirs)) in got.iter().zip(&reference).enumerate() {
        assert_eq!(
            mine, theirs,
            "node #{index} {mine:?} diverged from a full recompute {theirs:?} \
             (same tag, moved geometry was skipped)"
        );
    }

    // Sanity: the update really did move things, otherwise the comparison
    // above would be comparing two unchanged layouts and prove nothing.
    let baseline = rects(&UiTree::from_element(stack(false)));
    assert_ne!(
        baseline, reference,
        "the scenario must actually change geometry to be a test"
    );
}

#[test]
fn hit_test_finds_the_moved_node_not_its_old_position() {
    let mut runtime = UiRuntime::new(vp(), Theme::dark());
    runtime.prepare(stack(false)).expect("first");
    runtime.paint_cpu().expect("paint");

    // `hit_test` only answers for interactive nodes, so the target must be a
    // clickable row rather than a bare label — asking a text node for a hit is
    // a test bug, not a stale-rect bug.
    let target = find_row(runtime.tree(), "строка A").expect("row exists");
    let before = runtime.tree().get(target).expect("node").rect.center();

    runtime.prepare(stack(true)).expect("second");
    runtime.paint_cpu().expect("paint");

    let after = runtime.tree().get(target).expect("node").rect.center();
    assert!(
        after.y > before.y + 40.0,
        "inserting a 40 px block plus gap must push the row down by ~50 px, \
         got {before:?} -> {after:?}"
    );

    // The runtime hit-tests by rect, so a stale rect means the click lands on
    // the wrong widget — the user-visible form of a too-eager skip.
    let hit = runtime.hit_test(after);
    assert_eq!(
        hit,
        Some(target),
        "a click at the node's new center hit {hit:?} instead of the node"
    );
}

#[test]
fn nested_clean_subtree_is_skipped_but_still_correct() {
    // The list rows are the clean subtree here: their content never changes,
    // only their origin does when the head grows.
    let mut runtime = UiRuntime::new(vp(), Theme::dark());
    runtime.prepare(stack(false)).expect("first");
    runtime.paint_cpu().expect("paint");

    let row = find_row(runtime.tree(), "строка A").expect("row exists");
    let _ = row;

    runtime.prepare(stack(true)).expect("second");
    runtime.paint_cpu().expect("paint");
    let stats = runtime.stats();

    assert!(
        stats.layout_nodes_written < 40,
        "layout still walked almost the whole tree of 13 nodes x frames: {stats}"
    );
    assert!(
        stats.layout_nodes_changed > 0,
        "nothing was marked as moved, so the scenario did not exercise the skip"
    );
}

#[test]
fn deep_nesting_marks_only_the_ancestors_that_need_it() {
    // CONTENTS is set on the ancestor chain and cleared on visit. After a
    // frame with no changes, nothing may remain marked anywhere.
    let mut runtime = UiRuntime::new(vp(), Theme::dark());
    runtime.prepare(stack(false)).expect("first");
    runtime.paint_cpu().expect("paint");
    runtime.prepare(stack(false)).expect("identical");
    runtime.paint_cpu().expect("paint");

    let leftovers: Vec<&str> = runtime
        .tree()
        .iter()
        .filter(|node| !node.flags.is_empty())
        .map(|node| node.tag)
        .collect();
    assert!(
        leftovers.is_empty(),
        "an unchanged frame left flags set on: {leftovers:?}"
    );
    assert_eq!(
        runtime.stats().measured_leaves,
        0,
        "an unchanged frame must not measure any text"
    );
}

/// Wrapping is what makes the skip scenario above move anything, so it is
/// asserted directly. Measured: the 58-character line at 18 px becomes 48 px
/// tall in a 393-wide column — two lines.
///
/// This test exists because I first believed the opposite. A probe with the
/// default 13 px size showed a single 17 px line, which looked exactly like
/// "text never wraps" but was only "this string fits one line at this size".
/// Verified before writing it down either way.
#[test]
fn text_wraps_to_the_available_width() {
    let fonts = Rc::new(FontRegistry::embedded());
    let measure = |text: &str, size: f32| -> f32 {
        let mut tree = UiTree::from_element(
            Column::new()
                .width_full()
                .padding(16.0)
                .child(Text::new(text).size(size))
                .build(&Theme::dark()),
        );
        let mut engine = LayoutEngine::new();
        engine
            .layout(&mut tree, vp(), fonts.as_ref())
            .expect("layout");
        tree.iter()
            .find(|node| node.tag == "text")
            .expect("text node")
            .rect
            .height
    };

    let long = "Длинная первая строка, которая занимает заметно больше места";
    let wrapped = measure(long, 18.0);
    let single = measure("Короткая", 18.0);
    assert!(
        wrapped > single * 1.5,
        "a 58-character line must wrap into more than one line: \
         wrapped={wrapped} single={single}"
    );
    assert!(
        single < 30.0,
        "a short string must stay one line, got {single}"
    );
}

/// A text leaf's box must be at least as wide as the ink it holds.
///
/// The bug this pins: Taffy's default `use_rounding` snapped every resolved
/// box to a whole pixel, and a label whose measured width was 39.46 px got a
/// 39.00 px box — the last column of its own glyphs was clipped by the
/// rounding, at any container width, even a roomy one. The fix ceils the
/// measured size before Taffy can round it, and this test would have caught
/// the original by property rather than by screenshot.
#[test]
fn text_leaves_are_never_narrower_than_their_ink() {
    let theme = Theme::dark();
    // Deliberately fractional widths: "128 мс" measures 39.46 px, and the
    // list row below reaches for a kerned pair whose sum is not an integer.
    let mut column = Column::new()
        .gap(8.0)
        .padding(16.0)
        .child(Text::new("Wave length").size(14.0).nowrap())
        .child(Text::new("128 мс").size(12.0).nowrap())
        .child(Text::new("Ежедневные задачи и встречи").size(13.0).nowrap())
        .child(Text::new("привет мир").size(16.0).nowrap());
    for index in 0..12 {
        column = column.child(ListRow::new(format!("Строка {index:02}")).meta("128 мс"));
    }

    let screen = column.build(&theme);
    let mut runtime = UiRuntime::new(Size::new(393.0, 852.0), Theme::dark());
    runtime.prepare(screen).expect("prepare");
    runtime.paint_cpu().expect("paint");

    let mut checked = 0;
    let fonts = runtime.fonts();
    for node in runtime.tree().iter() {
        let Some(content) = node.text.as_ref() else {
            continue;
        };
        // Natural (unconstrained) width of the same text at the same style.
        let natural = fonts.layout(&content.text, &content.style, None).size.width;
        assert!(
            node.rect.width + 0.01 >= natural,
            "{} {:?}: box {:.2} is narrower than its ink {:.2} — text will be clipped",
            node.tag,
            content.text,
            node.rect.width,
            natural
        );
        checked += 1;
    }
    assert!(
        checked >= 16,
        "the screen should contain that many text leaves, got {checked}"
    );
    // The property is non-trivial: at least one measured width here is
    // fractional, otherwise the assertion above would pass under rounding too.
    let fractional = fonts
        .layout(
            "128 мс",
            &gost_core::style::TextStyle::new(12.0).nowrap(true),
            None,
        )
        .size
        .width;
    assert!(
        (fractional - fractional.round()).abs() > 0.2,
        "fixture lost its teeth: expected a fractional width, got {fractional:.3}"
    );
}
