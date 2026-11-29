//! Does any label on a realistic screen fail to fit its box?
//!
//! This probe exists because correcting the text metrics (ADR-027) removed a
//! fake 21% of slack every label appeared to have. It now reports a genuine
//! defect: `list-row-meta` wants 39.8 px and, in rows whose title is longer,
//! is given 39.0 — even though `nowrap()` sets `flex_shrink = 0`. Taffy
//! clamps the leaf to the leftover space, so the tail of a non-wrapping
//! label gets clipped.
//!
//! The defect is *pre-existing* and was hidden, not introduced: with the old
//! metric the natural width computed as 32.9 px, so the same clamp looked
//! harmless. Known open item; the fix is a layout rule (a non-wrapping leaf
//! must reserve its content width, or the row must drop the tail explicitly),
//! not a re-baselining of the metrics back to wrong numbers.
//!
//! ```text
//! cargo run --release -p gost-runtime --example overflowprobe -- --all-features
//! ```
use gost_core::{Element, Size, Theme};
use gost_runtime::UiRuntime;
use gost_widgets::{Column, ListRow, Text, TextField, Widget};

fn screen(rows: usize) -> Element {
    let theme = Theme::dark();
    let mut list = Column::new().gap(8.0).padding(16.0);
    list = list.child(Text::new("Профиль пользователя").size(24.0));
    list = list.child(TextField::new("email").value("ivan.petrov@example.com".to_string()));
    for index in 0..rows {
        list = list.child(
            ListRow::new(format!("Очень длинная строка списка {index:03}"))
                .subtitle("Ежедневные задачи и встречи")
                .meta("128 мс"),
        );
    }
    list.build(&theme)
}

fn main() {
    let mut runtime = UiRuntime::new(Size::new(393.0, 852.0), Theme::dark());
    runtime.prepare(screen(24)).expect("prepare");
    runtime.paint_cpu().expect("paint");
    let fonts_owner = gost_text::FontRegistry::embedded();
    let fonts = &fonts_owner;
    let mut over = 0;
    for node in runtime.inspect() {
        let Some(content) = node.text.as_ref() else {
            continue;
        };
        let style = content.style.clone();
        let layout = fonts.layout(&content.text, &style, Some(node.rect.width));
        let lines = layout.lines.len();
        let expected = if style.nowrap { 1 } else { usize::MAX };
        let widest = layout
            .lines
            .iter()
            .map(|line| line.width)
            .fold(0.0f32, f32::max);
        if node.tag == "list-row-meta" {
            println!(
                "  probe {:<16} shrink={} grow={} width={:?} min={:?} box_w={:.1} natural={:.1} lines={lines}",
                node.tag,
                node.style.flex_shrink,
                node.style.flex_grow,
                node.style.width,
                node.style.min_width,
                node.rect.width,
                widest
            );
        }
        if lines > expected || widest > node.rect.width + 0.5 {
            over += 1;
            println!(
                "  OVERFLOW {tag:<18} w={width:>6.1} lines={lines} expected<={expected} \
                 widest={widest:.1} text={text:?}",
                tag = node.tag,
                width = node.rect.width,
                text = content.text
            );
        }
    }
    println!("nodes that do not fit their box: {over}");
}
