use gost_core::{Size, Theme};
use gost_html::render_html_at;
use gost_runtime::UiRuntime;

fn main() {
    let mut args = std::env::args().skip(1);
    let html = std::fs::read_to_string(args.next().expect("html")).unwrap();
    let css = std::fs::read_to_string(args.next().expect("css")).unwrap();
    let sheet = gost_css::parse_lenient(&css).unwrap();
    let mut runtime = UiRuntime::new(Size::new(1440.0, 900.0), Theme::dark());
    runtime
        .prepare(render_html_at(&html, Some(&sheet), 1440.0))
        .unwrap();
    for node in runtime.tree().iter() {
        if node.tag == "main" || node.tag == "aside" {
            println!(
                "{:?} tag={} rect={:?} style={:?}",
                node.id, node.tag, node.rect, node.style
            );
            if let Some(parent) = node.parent.and_then(|id| runtime.tree().get(id)) {
                println!(
                    "parent {:?} tag={} rect={:?} display={:?} dir={:?} grow={} basis={:?} width={:?}",
                    parent.id,
                    parent.tag,
                    parent.rect,
                    parent.style.display,
                    parent.style.direction,
                    parent.style.flex_grow,
                    parent.style.width,
                    parent.style.width
                );
            }
        }
    }
}
