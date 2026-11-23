//! Machine-readable frame-cost baseline for docs/PERFORMANCE.md §3.
//!
//! Prints per-stage timings so a regression can be attributed to a stage
//! instead of "the frame got slower", and so the runtime work has numbers to
//! argue with before anything is rewritten.
//!
//! ```text
//! cargo run --release -p gost-runtime --example perf
//! cargo run --release -p gost-runtime --example perf -- --json
//! cargo run --release -p gost-runtime --example perf -- --scene grid --reps 3
//! ```
//!
//! Stages are exactly what the runtime does per frame: `build` (Element ->
//! retained tree), `layout` (Taffy), `scene` (display list), `paint_cpu`
//! (tiny-skia full frame), `full_repaint_ms` (a forced Damage::Full) and
//! `paint_masked_ms` (a real localized update painted through the runtime,
//! culling included).
//!
//! There is no GPU column on purpose: a surface needs a window and an adapter,
//! which belong to the smoke layer, not to a headless baseline.

use std::hint::black_box;
use std::process;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gost_core::{Element, FrameStats, LayoutEngine, Size, Theme};
use gost_render::{Renderer, build_scene};
use gost_render_cpu::CpuRenderer;
use gost_runtime::{State, UiRuntime};
use gost_text::FontRegistry;
use gost_widgets::{Button, Column, ListRow, Row, ScrollView, Text, TextField, Widget};

type SceneBuilder = fn(&Theme, usize) -> Element;

struct Scene {
    name: &'static str,
    viewport: Size,
    nodes: usize,
    reps: usize,
    build: SceneBuilder,
}

const SCENES: &[Scene] = &[
    Scene {
        name: "hello",
        viewport: Size::new(480.0, 720.0),
        nodes: 10,
        reps: 200,
        build: hello,
    },
    Scene {
        name: "demo",
        viewport: Size::new(393.0, 852.0),
        nodes: 200,
        reps: 60,
        build: demo,
    },
    Scene {
        name: "anim",
        viewport: Size::new(393.0, 852.0),
        nodes: 180,
        reps: 60,
        build: anim,
    },
    Scene {
        // No row virtualization yet (docs/ROADMAP.md P3), so this measures the
        // price of that gap: 10 000 rows are 10 000 real nodes.
        name: "grid",
        viewport: Size::new(1280.0, 900.0),
        nodes: 10_003,
        reps: 5,
        build: grid,
    },
];

fn hello(theme: &Theme, revision: usize) -> Element {
    // revision 1 changes one glyph, so the `masked` column for this scene
    // measures an actual localized repaint instead of a no-op that paints
    // nothing and looks infinitely fast.
    let mark = if revision != 0 { "!" } else { "" };
    Column::new()
        .gap(12.0)
        .padding(16.0)
        .child(Text::new(format!("GOST UI{mark}")).size(26.0))
        .child(Text::new("Карточка с кнопкой").size(13.0))
        .child(Button::primary("Ок"))
        .build(theme)
}

fn demo(theme: &Theme, revision: usize) -> Element {
    let mut column = Column::new()
        .gap(8.0)
        .padding(16.0)
        .child(Text::new("Группы").size(26.0))
        .child(Row::new().between().child(Text::new("3 группы")).grow(1.0));
    for index in 0..24 {
        // revision 1 touches one row only: that is the update being measured.
        let mark = if revision != 0 && index == 0 { "*" } else { "" };
        column = column.child(
            ListRow::new(format!("Группа {index:02}{mark}"))
                .subtitle("Ежедневные задачи")
                .meta(format!("{} мс", 10 + index)),
        );
    }
    column.build(theme)
}

/// 60 rows of text + button: what a hover/animation frame carries.
fn anim(theme: &Theme, revision: usize) -> Element {
    let mut column = Column::new().gap(4.0).padding(12.0);
    for index in 0..60 {
        let mark = if revision != 0 && index == 0 { "*" } else { "" };
        column = column.child(
            Row::new()
                .gap(6.0)
                .child(Text::new(format!("ячейка {index:02}{mark}")).size(12.0))
                .child(Button::ghost(format!("{index}"))),
        );
    }
    column.build(theme)
}

fn grid(theme: &Theme, revision: usize) -> Element {
    let mut column = Column::new().gap(2.0).padding(8.0);
    for index in 0..10_000 {
        let mark = if revision != 0 && index == 0 { "*" } else { "" };
        column = column.child(Text::new(format!("строка {index:05}{mark} — значение")).size(12.0));
    }
    ScrollView::new().grow(1.0).child(column).build(theme)
}

/// The claim ADR-019 made and could not prove at the time: the remaining
/// cost of a scroll frame is the app re-describing the whole screen, not the
/// scrolling. Two variants of the same screen, same number of updates.
///
/// `described` — the app rebuilds `view()` every frame (the pre-State path).
/// `state_driven` — only the region is re-described (A3).
fn state_vs_describe(
    rows: usize,
) -> (
    Vec<f64>,
    Vec<f64>,
    gost_core::FrameStats,
    gost_core::FrameStats,
) {
    let counter = State::new(0usize);
    let theme = Theme::dark();

    // Same tree in both cases; only the update mechanism differs.
    let mut described = UiRuntime::new(Size::new(393.0, 852.0), theme.clone());
    described.prepare(typed_with_rows(0, rows)).expect("base");
    described.paint_cpu().expect("base paint");
    let mut d_times = Vec::with_capacity(30);
    for step in 1..=30 {
        let started = Instant::now();
        described
            .prepare(typed_with_rows(step, rows))
            .expect("describe frame");
        let _ = described.paint_cpu();
        d_times.push(ms(started.elapsed()));
    }
    let d_stats = described.stats();

    let mut driven = UiRuntime::new(Size::new(393.0, 852.0), theme);
    driven.prepare(region_screen(&counter, rows)).expect("base");
    driven.paint_cpu().expect("base paint");
    let mut s_times = Vec::with_capacity(30);
    let mut apply_times = Vec::with_capacity(30);
    let mut restage_times = Vec::with_capacity(30);
    let mut paint_times = Vec::with_capacity(30);
    for step in 1..=30 {
        let started = Instant::now();
        counter.set(step);
        let apply_started = Instant::now();
        driven.apply_regions();
        apply_times.push(ms(apply_started.elapsed()));
        let restage_started = Instant::now();
        driven.restage().expect("restage");
        restage_times.push(ms(restage_started.elapsed()));
        let paint_started = Instant::now();
        let _ = driven.paint_cpu();
        paint_times.push(ms(paint_started.elapsed()));
        s_times.push(ms(started.elapsed()));
    }
    println!(
        "  driven split: apply={:.2} restage={:.2} paint={:.2} (ms, median)",
        percentile(&apply_times, 0.5),
        percentile(&restage_times, 0.5),
        percentile(&paint_times, 0.5)
    );
    let s_stats = driven.stats();
    (d_times, s_times, d_stats, s_stats)
}

fn typed_with_rows(count: usize, rows: usize) -> Element {
    let theme = Theme::dark();
    let mut column = Column::new()
        .gap(8.0)
        .padding(16.0)
        .child(Text::new("Профиль").size(24.0))
        .child(TextField::new("email").value(format!("user{count:03}@example.com")));
    for index in 0..rows {
        column = column.child(
            ListRow::new(format!("Группа {index:04}"))
                .subtitle("Ежедневные задачи")
                .meta(format!("{} мс", 10 + index % 90)),
        );
    }
    column.build(&theme)
}

fn region_screen(counter: &State<usize>, rows: usize) -> Element {
    let theme = Theme::dark();
    let mut column = Column::new().gap(8.0).padding(16.0).child({
        // Two names on purpose: `region` borrows the state to read its id,
        // while the closure must own one. Reusing the name moves out of a
        // live borrow.
        let probe = counter.clone();
        counter.region(move || {
            let theme = Theme::dark();
            Column::new()
                .gap(8.0)
                .child(Text::new("Профиль").size(24.0))
                .child(TextField::new("email").value(format!("user{:03}@example.com", probe.get())))
                .build(&theme)
        })
    });
    for index in 0..rows {
        column = column.child(
            ListRow::new(format!("Группа {index:04}"))
                .subtitle("Ежедневные задачи")
                .meta(format!("{} мс", 10 + index % 90)),
        );
    }
    column.build(&theme)
}

/// What routing costs per event. The claim to check is not "fast" but
/// "proportional to what changed": a pointer jittering inside one row must
/// damage nothing and stay cheap, while crossing rows must pay for exactly the
/// nodes whose hover flipped.
fn input_routing(rows: usize) {
    use gost_core::{InputEvent, Modifiers, PointerButton, PointerInfo};
    let theme = Theme::dark();
    let mut runtime = UiRuntime::new(Size::new(393.0, 852.0), theme.clone());
    runtime.prepare(typed_with_rows(0, rows)).expect("prepare");
    runtime.paint_cpu().expect("paint");

    // Row height comes from the tree itself, so the probe follows the real
    // layout instead of assuming 40 px.
    let row_rect = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "list-row")
        .map(|node| node.rect)
        .expect("a row exists");
    let inside_row_1 = gost_core::Point::new(row_rect.x + 10.0, row_rect.y + row_rect.height * 0.5);
    let inside_row_9 = gost_core::Point::new(row_rect.x + 10.0, row_rect.y + row_rect.height * 8.5);

    // The first move genuinely enters hover, so it must schedule a frame;
    // asserting otherwise was my error, caught by a probe run rather than by
    // loosening the rule. What must hold is that *repeats* cost nothing.
    assert!(
        runtime.dispatch(InputEvent::PointerMove {
            position: inside_row_1,
            modifiers: Modifiers::none(),
        }),
        "entering a hover must schedule a frame"
    );
    let mut stay = Vec::with_capacity(200);
    for _ in 0..200 {
        let started = Instant::now();
        let needs = runtime.dispatch(InputEvent::PointerMove {
            position: inside_row_1,
            modifiers: Modifiers::none(),
        });
        stay.push(ms(started.elapsed()));
        assert!(!needs, "hovering the same node must not schedule a frame");
    }
    let stats_after_stay = runtime.stats();

    let mut crossing = Vec::with_capacity(200);
    for step in 0..200 {
        let point = if step % 2 == 0 {
            inside_row_1
        } else {
            inside_row_9
        };
        let started = Instant::now();
        runtime.dispatch(InputEvent::PointerMove {
            position: point,
            modifiers: Modifiers::none(),
        });
        crossing.push(ms(started.elapsed()));
    }
    let mut down = Vec::with_capacity(50);
    for _ in 0..50 {
        let started = Instant::now();
        runtime.dispatch(InputEvent::PointerDown(PointerInfo {
            position: inside_row_1,
            local: gost_core::Point::ZERO,
            rect: row_rect,
            button: PointerButton::Primary,
            modifiers: Modifiers::none(),
        }));
        down.push(ms(started.elapsed()));
    }
    println!("rows={rows} routing (median of 200/200/50):");
    println!(
        "  move inside one row : {:.3} ms   frame scheduled: no",
        percentile(&stay, 0.5)
    );
    println!(
        "  move crossing rows  : {:.3} ms   damage after stays: {:?}, painted {}",
        percentile(&crossing, 0.5),
        stats_after_stay.damage_area,
        stats_after_stay.primitives_painted
    );
    println!("  press               : {:.3} ms", percentile(&down, 0.5));

    // Attribution matters more than the number: is the cost *routing* or the
    // hit walk that predates it? Same walk, one call per event, no handlers,
    // no hover diff — if this matches, the cost is the tree shape, not A4.
    let plain_started = Instant::now();
    for _ in 0..200 {
        std::hint::black_box(runtime.hit_test(inside_row_1));
    }
    println!(
        "  (baseline hit_test alone : {:.3} ms)",
        ms(plain_started.elapsed()) / 200.0
    );
}

/// Keystroke cost with A4 slice 3: an edit must touch the field's own nodes,
/// not the screen. Compared against a full re-describe of the same change so
/// the difference is visible as a number, not as a claim.
fn typing_cost(rows: usize) {
    use gost_core::InputEvent;
    use gost_runtime::UiRuntime;
    let theme = Theme::dark();
    let screen = |value: &str, rows: usize, theme: &Theme| {
        let mut column = Column::new()
            .gap(8.0)
            .padding(16.0)
            .child(Text::new("Профиль").size(24.0))
            .child(TextField::new("email").value(value.to_string()));
        for index in 0..rows {
            column = column.child(
                ListRow::new(format!("Группа {index:04}"))
                    .subtitle("Ежедневные задачи")
                    .meta(format!("{} мс", 10 + index % 90)),
            );
        }
        column.build(theme)
    };

    let mut runtime = UiRuntime::new(Size::new(393.0, 852.0), theme.clone());
    runtime
        .prepare(screen("a@b", rows, &theme))
        .expect("prepare");
    runtime.paint_cpu().expect("paint");
    let field = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "text-field")
        .expect("field")
        .id;
    runtime.focus_node(field.0);

    let mut times = Vec::with_capacity(40);
    for _ in 0..40 {
        let started = Instant::now();
        runtime.dispatch(InputEvent::TextInput {
            text: "x".to_string(),
        });
        runtime.restage().expect("restage");
        let _ = runtime.paint_cpu();
        times.push(ms(started.elapsed()));
    }
    let stats = runtime.stats();

    // The same edit expressed the old way: the app changes its data and
    // re-describes everything.
    let second_theme = theme.clone();
    let mut described = UiRuntime::new(Size::new(393.0, 852.0), second_theme.clone());
    described
        .prepare(screen("a@b", rows, &second_theme))
        .expect("prepare");
    described.paint_cpu().expect("paint");
    let mut d_times = Vec::with_capacity(40);
    for step in 0..40 {
        let value = format!("a@b{}x", "x".repeat(step as usize % 4));
        let started = Instant::now();
        described
            .prepare(screen(&value, rows, &second_theme))
            .expect("describe");
        let _ = described.paint_cpu();
        d_times.push(ms(started.elapsed()));
    }
    let d_stats = described.stats();

    println!("rows={rows} editing one character:");
    println!(
        "  runtime editing     : {:>6.2} ms  built={} written={} changed={} measured={} painted={}",
        percentile(&times, 0.5),
        stats.built_nodes,
        stats.layout_nodes_written,
        stats.layout_nodes_changed,
        stats.measured_leaves,
        stats.primitives_painted
    );
    // Attribution: a caret move edits nothing about the text, so the only
    // difference from typing is whether the container's width changes. If the
    // cost falls to near zero here, the linear part above is Taffy re-solving
    // the row container, not the framework re-describing it.
    use gost_core::{Key, Modifiers as Mods};
    let mut caret_times = Vec::with_capacity(40);
    for _ in 0..40 {
        let started = Instant::now();
        runtime.dispatch(InputEvent::KeyDown {
            key: Key::ArrowLeft,
            modifiers: Mods::none(),
        });
        runtime.restage().expect("restage");
        let _ = runtime.paint_cpu();
        caret_times.push(ms(started.elapsed()));
    }
    let caret_stats = runtime.stats();

    println!(
        "  app re-describes    : {:>6.2} ms  built={} written={} measured={} painted={}",
        percentile(&d_times, 0.5),
        d_stats.built_nodes,
        d_stats.layout_nodes_written,
        d_stats.measured_leaves,
        d_stats.primitives_painted
    );
    println!(
        "  caret move only     : {:>6.2} ms  written={} measured={} painted={} \
         scene_built={}",
        percentile(&caret_times, 0.5),
        caret_stats.layout_nodes_written,
        caret_stats.measured_leaves,
        caret_stats.primitives_painted,
        caret_stats.primitives_built
    );
    // Isolating the last linear stage: rebuild the scene and diff damage by
    // hand, with no layout, no tree walk and no painting, to see whether the
    // frame cost above is the display list rather than something subtler.
    let scene_started = Instant::now();
    for _ in 0..20 {
        runtime.rebuild_scene_for_probe();
    }
    println!(
        "  scene rebuild alone : {:.2} ms per pass",
        ms(scene_started.elapsed()) / 20.0
    );

    // Two candidate stages left: damage (keyed diff over 8k primitives) and
    // painting (which allocates a full-screen mask per partial frame). Measured
    // apart, because "paint is slow" hides which of the two.
    let damage_started = Instant::now();
    for _ in 0..20 {
        std::hint::black_box(runtime.damage_for_probe());
    }
    println!(
        "  damage diff (full)  : {:.2} ms per pass  <- what the fast path avoids",
        ms(damage_started.elapsed()) / 20.0
    );
    let paint_started = Instant::now();
    for _ in 0..20 {
        let _ = runtime.paint_cpu();
    }
    println!(
        "  paint_cpu alone     : {:.2} ms per pass (full damage after the loop above)",
        ms(paint_started.elapsed()) / 20.0
    );
}

#[derive(Default)]
struct Sample {
    build: Vec<f64>,
    layout: Vec<f64>,
    scene: Vec<f64>,
    paint: Vec<f64>,
}

fn ms(elapsed: Duration) -> f64 {
    elapsed.as_secs_f64() * 1000.0
}

fn percentile(values: &[f64], p: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let index = (((sorted.len() - 1) as f64) * p).round() as usize;
    sorted[index]
}

/// `VmRSS` from /proc; 0 where the file does not exist (Windows, macOS).
fn rss_kb() -> u64 {
    let Ok(status) = std::fs::read_to_string("/proc/self/status") else {
        return 0;
    };
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))
        .and_then(|rest| rest.trim().trim_end_matches(" kB").trim().parse().ok())
        .unwrap_or(0)
}

fn run(scene: &Scene, fonts: &Rc<FontRegistry>, theme: &Theme) -> Sample {
    let mut sample = Sample::default();
    let mut renderer = CpuRenderer::new(
        scene.viewport.width as u32,
        scene.viewport.height as u32,
        Rc::clone(fonts),
    );
    let mut engine = LayoutEngine::new();

    for _ in 0..scene.reps {
        let element = (scene.build)(theme, 0);

        let started = Instant::now();
        let mut tree = gost_core::UiTree::from_element(element);
        sample.build.push(ms(started.elapsed()));

        let started = Instant::now();
        if let Err(error) = engine.layout(&mut tree, scene.viewport, fonts.as_ref()) {
            eprintln!("layout: {error}");
            process::exit(1);
        }
        sample.layout.push(ms(started.elapsed()));

        let started = Instant::now();
        let current = build_scene(&tree, theme);
        sample.scene.push(ms(started.elapsed()));

        let started = Instant::now();
        renderer.begin(scene.viewport);
        for primitive in &current.primitives {
            renderer.draw(black_box(primitive));
        }
        renderer.end();
        sample.paint.push(ms(started.elapsed()));
    }
    sample
}

/// A profile screen with one editable field — the shape a real form has.
/// The keystroke changes exactly one `TextField` value; everything around it
/// is unchanged content, so the honest cost of the update is a handful of
/// nodes, not the whole screen.
fn typed(count: usize) -> Element {
    let theme = Theme::dark();
    let mut column = Column::new()
        .gap(8.0)
        .padding(16.0)
        .child(Text::new("Профиль").size(24.0))
        .child(
            TextField::new("email")
                .value(format!("user{name:03}@example.com", name = count % 1000)),
        )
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

/// Locality scenario: how much work one keystroke costs.
///
/// Today one character in one field rebuilds the entire tree, relayouts it and
/// repaints every primitive; A1/A2 must drive these numbers to a handful of
/// nodes. Printed as JSON so `scripts/ci/locality-check.sh` can gate growth.
fn locality(reps: usize) -> FrameStats {
    let mut runtime = UiRuntime::new(Size::new(393.0, 852.0), Theme::dark());
    runtime.prepare(typed(0)).expect("first frame");
    runtime.paint_cpu().expect("first paint");
    let mut last = FrameStats::default();
    for index in 1..=reps {
        if let Err(error) = runtime.prepare(typed(index)) {
            eprintln!("locality prepare: {error}");
            process::exit(1);
        }
        let _ = runtime.paint_cpu();
        last = runtime.stats();
    }
    last
}

/// One localized update, measured through the runtime so the numbers include
/// the decisions the runtime actually makes.
///
/// Returns (full repaint ms, masked repaint ms, primitives painted in the
/// masked frame). The masked column must go through `UiRuntime`: calling the
/// renderer by hand would report work the framework no longer does, which is
/// exactly how the old column lied about 31.8 ms.
fn localized_paint(scene: &Scene, theme: &Theme) -> (f64, f64, usize) {
    let mut runtime = UiRuntime::new(scene.viewport, theme.clone());
    runtime
        .prepare((scene.build)(theme, 0))
        .expect("base frame");
    runtime.paint_cpu().expect("base paint");

    // Full repaint: repaint() forces Damage::Full.
    let started = Instant::now();
    runtime.repaint().expect("full repaint");
    let full = ms(started.elapsed());

    // Localized: exactly one leaf differs; only the paint stage is timed.
    runtime
        .prepare((scene.build)(theme, 1))
        .expect("variant frame");
    let started = Instant::now();
    runtime.paint_cpu().expect("partial paint");
    let stats = runtime.stats();
    (full, ms(started.elapsed()), stats.primitives_painted)
}

/// End-to-end frame the way the platform loop performs it. The runtime owns
/// its FontRegistry, which is also why this number exceeds the sum of the
/// stages: `UiRuntime::new` loads the five embedded Inter faces per instance.
fn full_frame(scene: &Scene, theme: &Theme) -> f64 {
    let mut runtime = UiRuntime::new(scene.viewport, theme.clone());
    let mut timings = Vec::with_capacity(scene.reps);
    for _ in 0..scene.reps {
        let started = Instant::now();
        if runtime.prepare((scene.build)(theme, 0)).is_err() {
            eprintln!("prepare failed for {}", scene.name);
            process::exit(1);
        }
        let _ = runtime.paint_cpu();
        timings.push(ms(started.elapsed()));
    }
    percentile(&timings, 0.5)
}

struct Report {
    name: &'static str,
    nodes: usize,
    reps: usize,
    build: f64,
    build_p95: f64,
    layout: f64,
    scene: f64,
    paint: f64,
    paint_p95: f64,
    full_repaint_ms: f64,
    masked_paint_ms: f64,
    masked_primitives: usize,
    frame: f64,
    primitives: usize,
    rss_kb: u64,
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let mut json = false;
    let mut locality_mode = false;
    let mut only: Option<String> = None;
    let mut reps_override: Option<usize> = None;
    let mut compare_rows: Option<usize> = None;
    let mut typing_rows: Option<usize> = None;
    let mut index = 0;
    while index < argv.len() {
        match argv[index].as_str() {
            "--json" => json = true,
            "--assert-locality" => locality_mode = true,
            "--input-routing" => {
                index += 1;
            }
            "--typing" => {
                typing_rows = Some(
                    argv.get(index + 1)
                        .and_then(|value| value.parse().ok())
                        .unwrap_or(2000),
                );
                index += 1;
            }
            "--state-compare" => {
                compare_rows = Some(
                    argv.get(index + 1)
                        .and_then(|value| value.parse().ok())
                        .unwrap_or(2000),
                );
                index += 1;
            }
            "--scene" => {
                only = argv.get(index + 1).cloned();
                index += 1;
            }
            "--reps" => {
                reps_override = argv.get(index + 1).and_then(|value| value.parse().ok());
                index += 1;
            }
            other => {
                eprintln!("unknown argument: {other}");
                process::exit(2);
            }
        }
        index += 1;
    }

    if let Some(flag) = argv.iter().position(|value| value == "--input-routing") {
        let rows = argv
            .get(flag + 1)
            .and_then(|value| value.parse().ok())
            .unwrap_or(2000);
        input_routing(rows);
        return;
    }

    if let Some(rows) = typing_rows {
        typing_cost(rows);
        return;
    }

    if let Some(rows) = compare_rows {
        let (described, driven, describe_stats, state_stats) = state_vs_describe(rows);
        println!("rows={rows}");
        let line = |label: &str, ms_value: f64, stats: &gost_core::FrameStats| {
            println!(
                "  {label:<28} {:>6.2} ms  built={:<4} written={:<5} changed={:<5} \
                 measured={:<4} painted={}/{}",
                ms_value,
                stats.built_nodes,
                stats.layout_nodes_written,
                stats.layout_nodes_changed,
                stats.measured_leaves,
                stats.primitives_painted,
                stats.primitives_built
            );
        };
        line(
            "app re-describes the screen",
            percentile(&described, 0.5),
            &describe_stats,
        );
        line(
            "State-driven region",
            percentile(&driven, 0.5),
            &state_stats,
        );

        // The one cost no counter covers: `paint_cpu` keeps the previous
        // display list for the next damage comparison by cloning it. On a
        // large scene that allocation dwarfs the work it is meant to save.
        let mut runtime = UiRuntime::new(Size::new(393.0, 852.0), Theme::dark());
        runtime.prepare(typed_with_rows(0, rows)).expect("scene");
        runtime.paint_cpu().expect("paint");
        let scene = runtime.scene().clone();
        let started = Instant::now();
        for _ in 0..20 {
            std::hint::black_box(scene.clone());
        }
        println!(
            "  Scene::clone() ({} primitives): {:.2} ms per copy",
            scene.primitives.len(),
            ms(started.elapsed()) / 20.0
        );
        return;
    }

    if locality_mode {
        let reps = reps_override.unwrap_or(20);
        let stats = locality(reps);
        if json {
            print!("{{\"keystroke_reps\":{reps},\"per_frame\":");
            println!("{}", stats.to_json());
            println!("}}");
        } else {
            println!("one keystroke, averaged over {reps} frames:");
            print!("{stats}");
        }
        return;
    }

    let fonts = Rc::new(FontRegistry::embedded());
    let theme = Theme::dark();
    let mut reports: Vec<Report> = Vec::new();

    for template in SCENES {
        if let Some(wanted) = &only
            && wanted != template.name
        {
            continue;
        }
        let reps = reps_override.unwrap_or(template.reps);
        let scene = Scene {
            reps,
            viewport: template.viewport,
            name: template.name,
            nodes: template.nodes,
            build: template.build,
        };
        let sample = run(&scene, &fonts, &theme);
        let localized = localized_paint(&scene, &theme);
        let primitives = build_scene(
            &gost_core::UiTree::from_element((scene.build)(&theme, 0)),
            &theme,
        )
        .primitives
        .len();
        reports.push(Report {
            name: scene.name,
            nodes: scene.nodes,
            reps,
            build: percentile(&sample.build, 0.5),
            build_p95: percentile(&sample.build, 0.95),
            layout: percentile(&sample.layout, 0.5),
            scene: percentile(&sample.scene, 0.5),
            paint: percentile(&sample.paint, 0.5),
            paint_p95: percentile(&sample.paint, 0.95),
            full_repaint_ms: localized.0,
            masked_paint_ms: localized.1,
            masked_primitives: localized.2,
            frame: full_frame(&scene, &theme),
            primitives,
            rss_kb: rss_kb(),
        });
    }

    if json {
        print!("{{\"scenes\":[");
        for (index, report) in reports.iter().enumerate() {
            if index > 0 {
                print!(",");
            }
            print!(
                "{{\"name\":\"{}\",\"nodes\":{},\"primitives\":{},\"reps\":{},\"build_ms\":{:.3},\"build_p95_ms\":{:.3},\"layout_ms\":{:.3},\"scene_ms\":{:.3},\"paint_cpu_ms\":{:.3},\"paint_cpu_p95_ms\":{:.3},\"full_repaint_ms\":{:.3},\"paint_masked_ms\":{:.3},\"masked_primitives\":{},\"culled_primitives\":{},\"frame_ms\":{:.3},\"rss_kb\":{}}}",
                report.name,
                report.nodes,
                report.primitives,
                report.reps,
                report.build,
                report.build_p95,
                report.layout,
                report.scene,
                report.paint,
                report.paint_p95,
                report.full_repaint_ms,
                report.masked_paint_ms,
                report.masked_primitives,
                report.primitives.saturating_sub(report.masked_primitives),
                report.frame,
                report.rss_kb
            );
        }
        println!("]}}");
        return;
    }

    println!(
        "{:<6} {:>7} {:>6} {:>8} {:>8} {:>8} {:>8} {:>9} {:>9} {:>6} {:>8}",
        "scene",
        "nodes",
        "prims",
        "build",
        "bld95",
        "layout",
        "scene",
        "full",
        "masked",
        "culled",
        "frame"
    );
    for report in &reports {
        println!(
            "{:<6} {:>7} {:>6} {:>8.3} {:>8.3} {:>8.3} {:>8.3} {:>9.3} {:>9.3} {:>6} {:>8.3}",
            report.name,
            report.nodes,
            report.primitives,
            report.build,
            report.build_p95,
            report.layout,
            report.scene,
            report.full_repaint_ms,
            report.masked_paint_ms,
            report.primitives.saturating_sub(report.masked_primitives),
            report.frame,
        );
    }
    let rss = reports.last().map(|report| report.rss_kb).unwrap_or(0);
    println!(
        "\nмс, медиана (bld95 — p95).\n\
         full   = принудительный полный repaint (UiRuntime::repaint, Damage::Full);\n\
         masked = реальный локализованный update: изменён один лист, damage посчитан,\n\
                  засечен только paint_cpu — то есть вместе с отбраковкой по bounds;\n\
         culled = сколько примитивов не попали в redraw;\n\
         frame  = prepare + paint_cpu целиком;\n\
         RSS: {}.",
        if rss == 0 {
            "недоступен на этой ОС".to_owned()
        } else {
            format!("{rss} kB")
        }
    );
}
