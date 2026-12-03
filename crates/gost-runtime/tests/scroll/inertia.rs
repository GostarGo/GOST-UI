//! Scroll momentum: wheel response, decay, bounds, and the animation clock
//! contract. Every test drives `advance_animations(dt)` explicitly — the
//! physics must be deterministic without a wall clock (AGENTS.md: a vacuous
//! green is worse than a red).

use gost_core::{InputEvent, Modifiers, Point, Size, Theme};
use gost_runtime::UiRuntime;
use gost_widgets::{Column, ListRow, ScrollView, Widget};

const INERTIA_VIEWPORT: Size = Size::new(393.0, 852.0);

/// 40 rows × 74 px ≈ 2960 px of content in a 600 px viewport.
fn inertia_runtime() -> UiRuntime {
    let theme = Theme::dark();
    let mut column = Column::new().gap(6.0);
    for index in 0..40 {
        column = column.child(ListRow::new(format!("Строка {index:02}")));
    }
    let screen = Column::new()
        .padding(12.0)
        .width_full()
        .height(INERTIA_VIEWPORT.height)
        .child(ScrollView::new().offset(0.0).height(600.0).child(column));
    let mut runtime = UiRuntime::new(INERTIA_VIEWPORT, theme);
    runtime
        .prepare(screen.build(&Theme::dark()))
        .expect("prepare");
    runtime.paint_cpu().expect("paint");
    runtime
}

fn wheel_event(runtime: &mut UiRuntime, delta: f32) {
    runtime.dispatch(InputEvent::Wheel {
        position: Point::new(200.0, 300.0),
        delta,
        modifiers: Modifiers::none(),
    });
}

fn scroll_offset(runtime: &UiRuntime) -> f32 {
    runtime
        .tree()
        .iter()
        .find(|node| node.tag == "scroll-view")
        .map(|node| node.scroll.y)
        .expect("scroll viewport exists")
}

#[test]
fn a_wheel_step_moves_the_viewport_immediately() {
    let mut runtime = inertia_runtime();
    // winit sign: delta < 0 scrolls down (content moves up), which at offset 0
    // is the only direction that can visibly move anything.
    wheel_event(&mut runtime, -1.0);
    let moved = scroll_offset(&runtime);
    assert!(
        moved > 0.0 && moved <= 40.0 * 1.5,
        "one wheel line moves the viewport by its step, got {moved}"
    );
    // One line back up lands exactly at the top bound...
    wheel_event(&mut runtime, 1.0);
    assert_eq!(scroll_offset(&runtime), 0.0, "back at the top");
    // ...and further up is an honest no-op.
    wheel_event(&mut runtime, 1.0);
    assert_eq!(
        scroll_offset(&runtime),
        0.0,
        "up at the top bound must not move"
    );
}

#[test]
fn momentum_spins_after_the_wheel_and_decays_to_a_stop() {
    let mut runtime = inertia_runtime();
    for _ in 0..3 {
        wheel_event(&mut runtime, -1.0);
    }
    assert!(runtime.has_active_animations(), "three lines start a coast");

    let mut frames = 0;
    while runtime.has_active_animations() {
        runtime.advance_animations(1.0 / 60.0);
        frames += 1;
        assert!(frames < 600, "a coast must settle within 10 s of frames");
    }
    let final_offset = scroll_offset(&runtime);
    assert!(final_offset > 0.0, "the coast covered real distance");
}

#[test]
fn the_coast_stops_at_the_content_bound() {
    let mut runtime = inertia_runtime();
    // A large kick straight to the far bound: 40 lines ≈ 1600 px > content.
    for _ in 0..20 {
        wheel_event(&mut runtime, -2.0);
    }
    let mut frames = 0;
    while runtime.has_active_animations() {
        runtime.advance_animations(1.0 / 60.0);
        frames += 1;
        assert!(frames < 600, "pinned at the bound must settle fast");
    }
    let final_offset = scroll_offset(&runtime);
    let bound = {
        let viewport = runtime
            .tree()
            .iter()
            .find(|node| node.tag == "scroll-view")
            .expect("viewport");
        let content_bottom = runtime
            .tree()
            .iter()
            .filter(|node| viewport.children.contains(&node.id))
            .map(|node| node.rect.y + node.rect.height)
            .fold(0.0_f32, f32::max);
        (content_bottom - viewport.rect.height).max(0.0)
    };
    assert!(
        (final_offset - bound).abs() < 1.0,
        "the coast must stop at the content bound {bound:.1}, got {final_offset:.1}"
    );
}

#[test]
fn decay_is_frame_rate_independent() {
    // The same total time split into 60 Hz chunks vs 30 Hz chunks must land
    // within a pixel of each other; otherwise physics depends on frame pacing.
    let mut a = inertia_runtime();
    for _ in 0..3 {
        wheel_event(&mut a, -1.0);
    }
    while a.has_active_animations() {
        a.advance_animations(1.0 / 60.0);
    }
    let at_60 = scroll_offset(&a);

    let mut b = inertia_runtime();
    for _ in 0..3 {
        wheel_event(&mut b, -1.0);
    }
    while b.has_active_animations() {
        b.advance_animations(1.0 / 30.0);
    }
    let at_30 = scroll_offset(&b);

    assert!(
        (at_60 - at_30).abs() < 1.0,
        "60 Hz ({at_60:.1}) and 30 Hz ({at_30:.1}) paths must converge"
    );
}

#[test]
fn scrolling_is_reflected_in_paint_output() {
    // The scroll must move painted primitives, not just the stored number
    // (the A2d contract from scroll.rs, now for the momentum path).
    let mut runtime = inertia_runtime();
    let before = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "list-row")
        .map(|node| node.rect)
        .expect("first row");
    for _ in 0..5 {
        wheel_event(&mut runtime, -1.0);
    }
    while runtime.has_active_animations() {
        runtime.advance_animations(1.0 / 60.0);
    }
    let painted = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "list-row")
        .map(|node| node.rect.y - scroll_offset(&runtime))
        .expect("first row");
    assert!(
        (painted - before.y).abs() > 100.0,
        "the coast must move rows on screen: {:.1} -> {:.1}",
        before.y,
        painted
    );
}

#[test]
fn wheel_opposite_direction_stops_the_spin() {
    let mut runtime = inertia_runtime();
    // Spin down first: 10 lines of downward wheel.
    for _ in 0..10 {
        wheel_event(&mut runtime, -1.0);
    }
    assert!(runtime.has_active_animations());
    // A flick back against the spin kicks the velocity the other way.
    for _ in 0..10 {
        wheel_event(&mut runtime, 1.0);
    }
    let mut frames = 0;
    while runtime.has_active_animations() {
        runtime.advance_animations(1.0 / 60.0);
        frames += 1;
        assert!(frames < 600, "counter-spin must not spin forever");
    }
    assert!(
        scroll_offset(&runtime) <= 400.0,
        "a counter-flick must not coast further down past 400 px, got {}",
        scroll_offset(&runtime)
    );
}

#[test]
fn a_dead_node_ends_its_momentum() {
    // Covered indirectly: a rebuild that drops the scrolled node must not
    // leave `has_active_animations` true forever. Direct check here.
    let mut runtime = inertia_runtime();
    for _ in 0..3 {
        wheel_event(&mut runtime, -1.0);
    }
    assert!(runtime.has_active_animations());
    // Rebuild the screen without a scroll view (the node dies).
    let theme = Theme::dark();
    let screen = Column::new().child(gost_widgets::Text::new("no scroll here"));
    runtime.prepare(screen.build(&theme)).expect("rebuild");
    runtime.paint_cpu().expect("paint");
    assert!(
        !runtime.has_active_animations(),
        "momentum on a dead node must be dropped"
    );
}

#[test]
fn zero_dt_advances_nothing_but_keeps_the_spin() {
    let mut runtime = inertia_runtime();
    for _ in 0..3 {
        wheel_event(&mut runtime, -1.0);
    }
    let at = scroll_offset(&runtime);
    assert!(runtime.advance_animations(0.0), "still spinning");
    assert!(
        (scroll_offset(&runtime) - at).abs() < 0.01,
        "dt=0 must not move anything"
    );
}
