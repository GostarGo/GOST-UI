use gost_core::{Color, Corners, Size};
use gost_render::{Primitive, Renderer};
use gost_render_cpu::CpuRenderer;
use gost_text::FontRegistry;
use std::rc::Rc;
fn main() {
    let mut r = CpuRenderer::new(100, 100, Rc::new(FontRegistry::embedded()));
    r.begin(Size::new(100.0, 100.0));
    r.draw(&Primitive::Fill {
        rect: gost_core::Rect::new(10.0, 10.0, 80.0, 80.0),
        radius: Corners::all(999.0),
        paint: gost_core::paint::Paint::Solid(Color::hex(0x7E24FD)),
    });
    r.end();
    r.save_png("/tmp/round.png").unwrap();
}
