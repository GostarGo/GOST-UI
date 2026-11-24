//! Minimal reproduction of "a text leaf's box was narrower than its own ink".
//!
//! Kept because the first diagnosis of this defect was wrong. Three flex
//! modes over two labels in a fixed row show that `flex_shrink` does not
//! matter, and the `solo` cases show the box does not depend on the available
//! space either — 39.46 px of ink gets 39.00 px of box in a 200, 40 and 30 px
//! row alike. What actually did it was Taffy's default `use_rounding`, which
//! snapped fractional resolved sizes down. See ADR-027 ("Поправка к этому
//! ADR") for the retraction and the fix (measure returns `ceil`).
//!
//! ```text
//! cargo run --release -p gost-runtime --example squeeze --all-features
//! ```
use gost_core::{Element, Size, Theme};
use gost_runtime::UiRuntime;

fn row(mode: &str, title_shrink: f32, meta_shrink: f32) {
    let theme = Theme::dark();
    let mut title = Element::new("title")
        .label("Ежедневные задачи и встречи")
        .font(gost_core::style::TextStyle::new(13.0))
        .nowrap()
        .grow(1.0)
        .min_width(0.0);
    title.style.flex_shrink = title_shrink;

    let mut meta = Element::new("meta")
        .label("128 мс")
        .font(gost_core::style::TextStyle::new(12.0))
        .nowrap();
    meta.style.flex_shrink = meta_shrink;

    let screen = Element::new("row")
        .row()
        .width(200.0)
        .height(40.0)
        .gap(8.0)
        .child(title)
        .child(meta);

    let mut runtime = UiRuntime::new(Size::new(393.0, 852.0), theme);
    runtime.prepare(screen).expect("prepare");
    runtime.paint_cpu().expect("paint");
    let fonts = runtime.fonts();
    let mut out = Vec::new();
    for node in runtime.tree().iter() {
        if node.tag == "title" || node.tag == "meta" {
            let content = node.text.as_ref().expect("text");
            let natural = fonts.layout(&content.text, &content.style, None).size.width;
            out.push(format!(
                "{:<5} nowrap={} box={:>7.2} natural={:>7.2} shrink={:.0} {}",
                node.tag,
                content.style.nowrap,
                node.rect.width,
                natural,
                node.style.flex_shrink,
                if node.rect.width + 0.5 < natural {
                    "SQUEEZED"
                } else {
                    "ok"
                }
            ));
        }
    }
    println!("mode={mode}\n  {}", out.join("\n  "));
}

fn solo(mode: &str, row_width: f32) {
    let theme = Theme::dark();
    let meta = Element::new("meta")
        .label("128 мс")
        .font(gost_core::style::TextStyle::new(12.0))
        .nowrap();
    let screen = Element::new("row")
        .row()
        .width(row_width)
        .height(40.0)
        .child(meta);
    let mut runtime = UiRuntime::new(Size::new(393.0, 852.0), theme);
    runtime.prepare(screen).expect("prepare");
    runtime.paint_cpu().expect("paint");
    let node = runtime
        .tree()
        .iter()
        .find(|n| n.tag == "meta")
        .expect("meta");
    let content = node.text.as_ref().expect("text");
    let natural = runtime
        .fonts()
        .layout(&content.text, &content.style, None)
        .size
        .width;
    println!(
        "{mode}: row_width={row_width:.1} box={:>7.2} natural={:>7.2}",
        node.rect.width, natural
    );
}

fn main() {
    solo("alone, roomy row", 200.0);
    solo("alone, row 40 wide", 40.0);
    solo("alone, row 30 wide", 30.0);
    row("both shrink 1", 1.0, 1.0);
    row("both shrink 0", 0.0, 0.0);
}
