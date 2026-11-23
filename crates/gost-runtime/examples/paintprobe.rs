//! Isolates the cost of painting a *partial* frame from a full one, at the
//! same content size.
//!
//! Exists because a claim in ADR-019/PERFORMANCE attributed a flat ~2.1 ms to
//! the damage-mask allocation. It cannot be that: zeroing a 393×852 mask is
//! ~0.04 ms. Measured here: a partial frame costs 0.22 ms and a full repaint
//! 3.45 ms, so the flat cost belonged to the damage diff, which is now a
//! separate stage and limited to candidates (ADR-025). Retracted in
//! `docs/DECISIONS.md`.
//!
//! ```text
//! cargo run --release -p gost-runtime --features gpu --example paintprobe
//! ```
use std::hint::black_box;
use std::time::Instant;

use gost_core::{Element, Size, Theme};
use gost_runtime::UiRuntime;
use gost_widgets::{Column, ListRow, Widget};

fn rows(count: usize, mark: usize, label: &str) -> Element {
    let theme = Theme::dark();
    let mut list = Column::new().gap(6.0).padding(12.0);
    for index in 0..count {
        let row = if index == mark {
            ListRow::new(format!("Строка {index:04} · {label}"))
        } else {
            ListRow::new(format!("Строка {index:04}"))
        };
        list = list.child(row);
    }
    list.build(&theme)
}

fn main() {
    let count = 2000;
    let mut runtime = UiRuntime::new(Size::new(393.0, 852.0), Theme::dark());
    runtime.prepare(rows(count, 0, "a")).expect("base");
    runtime.paint_cpu().expect("base paint");

    // A partial frame: one label changes, damage is a small rect.
    let mut partial = Vec::with_capacity(30);
    for step in 0..30 {
        runtime
            .prepare(rows(count, 1, if step % 2 == 0 { "a" } else { "b" }))
            .expect("prepare");
        let started = Instant::now();
        runtime.paint_cpu().expect("partial paint");
        partial.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    let stats = runtime.stats();

    // The same renderer, same content, forced full damage.
    runtime.repaint().expect("repaint");
    let mut full = Vec::with_capacity(10);
    for _ in 0..10 {
        let started = Instant::now();
        runtime.paint_cpu().expect("full paint");
        full.push(started.elapsed().as_secs_f64() * 1000.0);
    }

    let median = |values: &[f64]| {
        let mut sorted = values.to_vec();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        sorted[sorted.len() / 2]
    };
    println!(
        "rows={count}: partial paint {:.3} ms (damage {:.0} px², painted {}), full paint {:.3} ms",
        median(&partial),
        stats.damage_area,
        stats.primitives_painted,
        median(&full)
    );
    black_box(());
}
