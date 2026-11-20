//! Сколько стоит один пиксель прокрутки сегодня.
//!
//! `ScrollView` реализован как `padding_top(-offset)` внутри clipped-вьюпорта,
//! то есть скролл меняет layout. Этот пример и решает, стоит ли переводить
//! скролл в paint-only транслейт (A2d) или цена меньше, чем кажется.

use gost_core::{Element, Size, Theme};
use gost_runtime::UiRuntime;
use gost_widgets::{Column, ListRow, ScrollView, Text, Widget};

fn screen(offset: f32, rows: usize) -> Element {
    let theme = Theme::dark();
    let mut column = Column::new().gap(6.0).padding(12.0);
    for index in 0..rows {
        column = column.child(
            ListRow::new(format!("Строка {index:04}"))
                .subtitle("подпись")
                .on_click(|| {}),
        );
    }
    Column::new()
        .gap(8.0)
        .padding(12.0)
        .width_full()
        .child(Text::new("Список").size(20.0))
        .child(ScrollView::new().offset(offset).grow(1.0).child(column))
        .build(&theme)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rows: usize = args.first().and_then(|v| v.parse().ok()).unwrap_or(2000);
    let mut runtime = UiRuntime::new(Size::new(393.0, 852.0), Theme::dark());
    runtime.prepare(screen(0.0, rows)).expect("base");
    runtime.paint_cpu().expect("paint");

    let mut samples = Vec::new();
    for step in 1..=30 {
        let started = std::time::Instant::now();
        runtime
            .prepare(screen(step as f32 * 8.0, rows))
            .expect("scroll frame");
        let _ = runtime.paint_cpu();
        samples.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let stats = runtime.stats();
    println!(
        "rows={rows}  scroll frame median={:.2} ms  p95={:.2} ms",
        samples[samples.len() / 2],
        samples[(samples.len() as f64 * 0.95) as usize]
    );
    println!("{stats}");
}
