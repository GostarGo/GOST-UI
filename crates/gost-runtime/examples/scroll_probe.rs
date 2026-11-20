//! Сколько стоит одно событие прокрутки.
//!
//! `ScrollView` прокручивает содержимое paint-транслейтом (ADR-019), поэтому
//! список здесь намеренно с явной высотой вьюпорта: в колонке с авторазмером
//! `grow()` даёт нулевую высоту, clip становится пустым, и весь механизм
//! damage вырождается — проверять на такой сцене нечего.

use gost_core::{Element, Size, Theme};
use gost_runtime::UiRuntime;
use gost_widgets::{Column, ListRow, ScrollView, Text, Widget};

const VIEWPORT: Size = Size::new(393.0, 852.0);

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
        .height(VIEWPORT.height)
        .child(Text::new("Список").size(20.0))
        .child(
            ScrollView::new()
                .offset(offset)
                .height(VIEWPORT.height - 120.0)
                .child(column),
        )
        .build(&theme)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rows: usize = args
        .first()
        .and_then(|value| value.parse().ok())
        .unwrap_or(2000);
    let mut runtime = UiRuntime::new(VIEWPORT, Theme::dark());
    runtime.prepare(screen(0.0, rows)).expect("base");
    runtime.paint_cpu().expect("paint");

    let mut samples = Vec::new();
    let mut describe = Vec::new();
    let mut prepare = Vec::new();
    let mut paint = Vec::new();
    for step in 1..=30 {
        // Where the 11 ms actually goes: describing the screen again, syncing
        // it, or painting it. Attributing the remainder is the point of this
        // example; without it "still slow" is a shrug.
        let started = std::time::Instant::now();
        let element = screen(step as f32 * 8.0, rows);
        describe.push(started.elapsed().as_secs_f64() * 1000.0);

        let started = std::time::Instant::now();
        runtime.prepare(element).expect("scroll frame");
        prepare.push(started.elapsed().as_secs_f64() * 1000.0);

        let started = std::time::Instant::now();
        let _ = runtime.paint_cpu();
        paint.push(started.elapsed().as_secs_f64() * 1000.0);

        samples.push(describe[step - 1] + prepare[step - 1] + paint[step - 1]);
    }
    let median = |values: &[f64]| {
        let mut sorted = values.to_vec();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        sorted[sorted.len() / 2]
    };
    println!(
        "split: describe={:.2} ms  prepare={:.2} ms  paint={:.2} ms",
        median(&describe),
        median(&prepare),
        median(&paint)
    );
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let stats = runtime.stats();
    println!(
        "rows={rows}  scroll frame median={:.2} ms  p95={:.2} ms",
        samples[samples.len() / 2],
        samples[((samples.len() as f64) * 0.95) as usize]
    );
    print!("{stats}");
}
