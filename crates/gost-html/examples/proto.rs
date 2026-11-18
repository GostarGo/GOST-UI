use gost_core::{Size, Theme};
use gost_html::render_html_at;
use gost_runtime::UiRuntime;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let html_path = args
        .next()
        .ok_or("usage: proto <html> <css> <out> [width] [height]")?;
    let css_path = args.next().ok_or("missing css")?;
    let out = args.next().ok_or("missing output")?;
    let width: f32 = args
        .next()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1440.0);
    let height: f32 = args
        .next()
        .and_then(|value| value.parse().ok())
        .unwrap_or(900.0);
    let html = std::fs::read_to_string(html_path)?;
    let css = std::fs::read_to_string(css_path)?;
    let sheet = gost_css::parse_lenient(&css)?;
    let mut runtime = UiRuntime::new(Size::new(width, height), Theme::dark());
    runtime.set_view(render_html_at(&html, Some(&sheet), width))?;
    runtime.snapshot(&out)?;
    println!("proto render: {out}");
    Ok(())
}
