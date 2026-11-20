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
//! (tiny-skia full frame) and `paint_masked` (the same scene through a small
//! damage mask — the cost hover/focus frames pay today).
//!
//! There is no GPU column on purpose: a surface needs a window and an adapter,
//! which belong to the smoke layer, not to a headless baseline.

use std::hint::black_box;
use std::process;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gost_core::{Element, FrameStats, LayoutEngine, Rect, Size, Theme};
use gost_render::{Renderer, build_scene};
use gost_render_cpu::CpuRenderer;
use gost_runtime::UiRuntime;
use gost_text::FontRegistry;
use gost_widgets::{Button, Column, ListRow, Row, ScrollView, Text, TextField, Widget};

type SceneBuilder = fn(&Theme) -> Element;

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

fn hello(theme: &Theme) -> Element {
    Column::new()
        .gap(12.0)
        .padding(16.0)
        .child(Text::new("GOST UI").size(26.0))
        .child(Text::new("Карточка с кнопкой").size(13.0))
        .child(Button::primary("Ок"))
        .build(theme)
}

fn demo(theme: &Theme) -> Element {
    let mut column = Column::new()
        .gap(8.0)
        .padding(16.0)
        .child(Text::new("Группы").size(26.0))
        .child(Row::new().between().child(Text::new("3 группы")).grow(1.0));
    for index in 0..24 {
        column = column.child(
            ListRow::new(format!("Группа {index:02}"))
                .subtitle("Ежедневные задачи")
                .meta(format!("{} мс", 10 + index)),
        );
    }
    column.build(theme)
}

/// 60 rows of text + button: what a hover/animation frame carries.
fn anim(theme: &Theme) -> Element {
    let mut column = Column::new().gap(4.0).padding(12.0);
    for index in 0..60 {
        column = column.child(
            Row::new()
                .gap(6.0)
                .child(Text::new(format!("ячейка {index:02}")).size(12.0))
                .child(Button::ghost(format!("{index}"))),
        );
    }
    column.build(theme)
}

fn grid(theme: &Theme) -> Element {
    let mut column = Column::new().gap(2.0).padding(8.0);
    for index in 0..10_000 {
        column = column.child(Text::new(format!("строка {index:05} — значение")).size(12.0));
    }
    ScrollView::new().grow(1.0).child(column).build(theme)
}

#[derive(Default)]
struct Sample {
    build: Vec<f64>,
    layout: Vec<f64>,
    scene: Vec<f64>,
    paint: Vec<f64>,
    masked: Vec<f64>,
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

/// A 320x64 band near the top: the region a focus/hover frame damages.
const DAMAGE_RECT: Rect = Rect {
    x: 16.0,
    y: 16.0,
    width: 320.0,
    height: 64.0,
};

fn run(scene: &Scene, fonts: &Rc<FontRegistry>, theme: &Theme) -> Sample {
    let mut sample = Sample::default();
    let mut renderer = CpuRenderer::new(
        scene.viewport.width as u32,
        scene.viewport.height as u32,
        Rc::clone(fonts),
    );
    let mut engine = LayoutEngine::new();

    for _ in 0..scene.reps {
        let element = (scene.build)(theme);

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

        let started = Instant::now();
        renderer.begin_damage(scene.viewport, DAMAGE_RECT);
        for primitive in &current.primitives {
            renderer.draw(primitive);
        }
        renderer.end();
        sample.masked.push(ms(started.elapsed()));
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

/// End-to-end frame the way the platform loop performs it. The runtime owns
/// its FontRegistry, which is also why this number exceeds the sum of the
/// stages: `UiRuntime::new` loads the five embedded Inter faces per instance.
fn full_frame(scene: &Scene, theme: &Theme) -> f64 {
    let mut runtime = UiRuntime::new(scene.viewport, theme.clone());
    let mut timings = Vec::with_capacity(scene.reps);
    for _ in 0..scene.reps {
        let started = Instant::now();
        if runtime.prepare((scene.build)(theme)).is_err() {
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
    masked: f64,
    frame: f64,
    primitives: usize,
    rss_kb: u64,
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut json = false;
    let mut locality_mode = false;
    let mut only: Option<String> = None;
    let mut reps_override: Option<usize> = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--json" => json = true,
            "--assert-locality" => locality_mode = true,
            "--scene" => only = args.next(),
            "--reps" => reps_override = args.next().and_then(|value| value.parse().ok()),
            other => {
                eprintln!("unknown argument: {other}");
                process::exit(2);
            }
        }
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
        let primitives = build_scene(
            &gost_core::UiTree::from_element((scene.build)(&theme)),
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
            masked: percentile(&sample.masked, 0.5),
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
                "{{\"name\":\"{}\",\"nodes\":{},\"primitives\":{},\"reps\":{},\"build_ms\":{:.3},\"build_p95_ms\":{:.3},\"layout_ms\":{:.3},\"scene_ms\":{:.3},\"paint_cpu_ms\":{:.3},\"paint_cpu_p95_ms\":{:.3},\"paint_masked_ms\":{:.3},\"frame_ms\":{:.3},\"rss_kb\":{}}}",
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
                report.masked,
                report.frame,
                report.rss_kb
            );
        }
        println!("]}}");
        return;
    }

    println!(
        "{:<6} {:>7} {:>6} {:>8} {:>8} {:>8} {:>8} {:>8} {:>8} {:>8}",
        "scene", "nodes", "prims", "build", "bld95", "layout", "scene", "paint", "mask", "frame"
    );
    for report in &reports {
        println!(
            "{:<6} {:>7} {:>6} {:>8.3} {:>8.3} {:>8.3} {:>8.3} {:>8.3} {:>8.3} {:>8.3}",
            report.name,
            report.nodes,
            report.primitives,
            report.build,
            report.build_p95,
            report.layout,
            report.scene,
            report.paint,
            report.masked,
            report.frame,
        );
    }
    let rss = reports.last().map(|report| report.rss_kb).unwrap_or(0);
    println!(
        "\nмс, медиана (bld95/paint95 — p95); frame = prepare + paint_cpu целиком; \
         mask = repaint сцены под маской {}x{}; RSS {} kB.",
        DAMAGE_RECT.width as u32,
        DAMAGE_RECT.height as u32,
        if rss == 0 {
            "недоступен на этой ОС".to_owned()
        } else {
            format!("{rss}")
        }
    );
}
