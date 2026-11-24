//! Shared test/example scaffolding for the parity corpus.
//!
//! One definition on purpose. `render_cpu` cannot live in the library because
//! `gost-render-cpu` is a dev-dependency, and it is needed by both
//! `tests/parity.rs` and the examples — so it lives here and every consumer
//! pulls it in with `#[path]`. Duplicating it three times is how two backends
//! end up measured with different code.

use gost_core::Size;
use gost_render::{Renderer, Scene};
use gost_render_cpu::CpuRenderer;
use gost_text::FontRegistry;

#[must_use]
pub fn render_cpu(scene: &Scene, size: Size) -> Vec<u8> {
    let fonts = std::rc::Rc::new(FontRegistry::embedded());
    let mut renderer = CpuRenderer::new(
        size.width.max(1.0) as u32,
        size.height.max(1.0) as u32,
        fonts,
    );
    renderer.begin(size);
    for primitive in &scene.primitives {
        renderer.draw(primitive);
    }
    renderer.end();
    renderer.pixmap().data().to_vec()
}
