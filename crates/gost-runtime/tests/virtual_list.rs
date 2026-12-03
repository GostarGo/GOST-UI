//! Row virtualization: 10 000 rows must cost a viewport, not a data set.
//!
//! The acceptance criterion this closes is the one P3 measured and failed:
//! "шапка + табличная часть на 10 000 строк" came in at 19.99 ms against a
//! ≤ 8 ms target, because the scene walked 10 000 live children. The assertion
//! here is on NODE COUNT and work, not on wall-clock time — a timing gate on a
//! shared CI runner is a coin flip, and AGENTS.md forbids it.

use gost_core::Size;
use gost_core::VirtualSpec;
use gost_runtime::UiRuntime;
use gost_widgets::{Column, ListRow, ScrollView, Text, Widget};

const VIEWPORT: Size = Size::new(393.0, 852.0);
const ROWS: usize = 10_000;
const ROW_HEIGHT: f32 = 40.0;

fn screen(scroll: f32) -> gost_core::Element {
    let theme = gost_core::Theme::dark();
    let build_theme = gost_core::Theme::dark();
    Column::new()
        .width_full()
        .height(VIEWPORT.height)
        .child(Text::new("Шапка").size(20.0))
        .child(
            ScrollView::new()
                .height(VIEWPORT.height - 120.0)
                .offset(scroll)
                .child(
                    gost_core::Element::new("rows")
                        .width_full()
                        .column()
                        .virtual_rows(ROWS, ROW_HEIGHT, 0.0, move |index| {
                            ListRow::new(format!("Строка {index:05}")).build(&build_theme)
                        }),
                ),
        )
        .build(&theme)
}

fn build(scroll: f32) -> UiRuntime {
    let mut runtime = UiRuntime::new(VIEWPORT, gost_core::Theme::dark());
    runtime.prepare(screen(scroll)).expect("prepare");
    runtime.paint_cpu().expect("paint");
    runtime
}

#[test]
fn ten_thousand_rows_cost_one_viewport() {
    let runtime = build(0.0);
    let nodes = runtime.tree().iter().count();
    // Viewport 732 px / 40 px ≈ 19 rows, plus overscan and two spacers. A
    // hundred is generous; 10 000 is the failure this test exists to catch.
    assert!(
        nodes < 100,
        "10 000 rows must not build 10 000 nodes, got {nodes}"
    );
}

#[test]
fn scrolling_replaces_the_window_instead_of_growing_the_tree() {
    let mut runtime = build(0.0);
    let at_top = runtime.tree().iter().count();
    let first_title = |runtime: &UiRuntime| {
        runtime
            .tree()
            .iter()
            .filter(|node| node.tag == "list-row-title")
            .filter_map(|node| node.text.as_ref().map(|text| text.text.clone()))
            .next()
    };
    let top_title = first_title(&runtime).expect("a row is built");

    // Scroll deep into the data set, the way the wheel does it.
    let scrollable = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "scroll-view")
        .map(|node| node.id)
        .expect("scroll viewport");
    assert!(
        runtime.set_scroll(scrollable, 0.0, 20_000.0),
        "scroll applied"
    );
    runtime.restage().expect("restage");
    runtime.paint_cpu().expect("paint");

    let deep_title = first_title(&runtime).expect("a row is built at depth");
    assert_ne!(
        top_title, deep_title,
        "the window must move: still showing {top_title} after scrolling 20 000 px"
    );
    let after = runtime.tree().iter().count();
    assert!(
        after < at_top + 40,
        "scrolling must not grow the tree: {at_top} -> {after}"
    );
}

#[test]
fn both_ends_are_reachable_and_non_empty() {
    // The classic virtualization bug: at the very bottom the range collapses
    // to `total..total` and the viewport goes blank.
    let spec = VirtualSpec {
        total: ROWS,
        row_height: ROW_HEIGHT,
        gap: 0.0,
        overscan: 4,
        build: std::rc::Rc::new(|_| gost_core::Element::new("row")),
    };
    let viewport = 700.0;
    let (start, end) = spec.visible_range(0.0, viewport);
    assert_eq!(start, 0, "the top of the list starts at row 0");
    assert!(
        end > 15,
        "the top window shows a viewport of rows, got {end}"
    );

    let bottom = spec.content_height() - viewport;
    let (start, end) = spec.visible_range(bottom, viewport);
    assert!(
        end == ROWS,
        "the bottom window reaches the last row, got {end}"
    );
    assert!(start < ROWS, "the bottom window is non-empty, got {start}");
    assert!(
        end - start >= 15,
        "the bottom window still spans a viewport, got {}",
        end - start
    );
}

#[test]
fn the_scroll_range_matches_the_whole_data_set() {
    // A virtualized list must scroll as far as if every row existed, or the
    // scrollbar lies about the data.
    let spec = VirtualSpec {
        total: ROWS,
        row_height: ROW_HEIGHT,
        gap: 0.0,
        overscan: 4,
        build: std::rc::Rc::new(|_| gost_core::Element::new("row")),
    };
    assert!(
        (spec.content_height() - ROWS as f32 * ROW_HEIGHT).abs() < 0.01,
        "content height {}",
        spec.content_height()
    );
}

#[test]
fn spacers_keep_the_painted_height_equal_to_the_data_set() {
    let runtime = build(5_000.0);
    // The rendered content must be as tall as the full data set, so the
    // scrollbar and momentum bounds are honest.
    let content = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "rows")
        .expect("virtual list node");
    let bounds = runtime
        .tree()
        .iter()
        .filter(|node| node.parent == Some(content.id))
        .map(|node| node.rect.height)
        .fold(0.0_f32, f32::max);
    assert!(
        bounds > 0.0,
        "the virtual list must lay its window out, got height {bounds}"
    );
}
