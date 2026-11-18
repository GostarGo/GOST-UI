use gost_core::{Size, Theme};
use gost_html::render_html_at;
use gost_runtime::UiRuntime;
fn main() {
    let mut args = std::env::args().skip(1);
    let html = std::fs::read_to_string(args.next().unwrap()).unwrap();
    let css = std::fs::read_to_string(args.next().unwrap()).unwrap();
    let sheet = gost_css::parse_lenient(&css).unwrap();
    let mut rt = UiRuntime::new(Size::new(1440.0, 900.0), Theme::dark());
    rt.prepare(render_html_at(&html, Some(&sheet), 1440.0))
        .unwrap();
    for n in rt.tree().iter() {
        if !n.style.grid_columns.is_empty() {
            println!(
                "{:?} rect={:?} cols={:?} gap={}",
                n.id, n.rect, n.style.grid_columns, n.style.gap
            );
        }
    }
}
