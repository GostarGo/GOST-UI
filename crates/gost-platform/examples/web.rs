//! Minimal WebAssembly launch: renders the smoke view into a winit/softbuffer
//! canvas on `wasm32-unknown-unknown` using the CPU presenter (ADR-006: web is
//! CPU Canvas 2D first; WebGPU/WebGL come after the native GPU path settles).
//!
//! Build and serve (from the repository root, with wasm-bindgen-cli 0.2.130):
//!
//! ```text
//! RUSTUP_TOOLCHAIN=1.100-x86_64-unknown-linux-gnu \
//! cargo build -p gost-platform --features web --target wasm32-unknown-unknown \
//!   --example web
//! wasm-bindgen --target web --out-dir web \
//!   target/wasm32-unknown-unknown/release/examples/web.wasm
//! python3 -m http.server 8080   # then open http://localhost:8080
//! ```
//!
//! The winit web backend appends its canvas to the document body; softbuffer
//! draws the CPU-rendered scene into it. The view is the same smoke UI as the
//! native example, minus the CI-only environment knobs.
//!
//! On non-wasm targets this example compiles to a no-op main so workspace
//! `--all-targets` gates stay green without the `web` feature.

#[cfg(target_arch = "wasm32")]
mod web {
    use std::rc::Rc;

    use gost_core::{Element, Key, Size, Theme};
    use gost_platform::{BackendInfo, PlatformApp};
    use gost_widgets::{Button, Column, Text, Widget};
    use wasm_bindgen::prelude::*;

    struct WebApp {
        clicks: Rc<std::cell::Cell<u32>>,
        frames: Rc<std::cell::Cell<u32>>,
    }

    impl Default for WebApp {
        fn default() -> Self {
            Self {
                clicks: Rc::new(std::cell::Cell::new(0)),
                frames: Rc::new(std::cell::Cell::new(0)),
            }
        }
    }

    impl PlatformApp for WebApp {
        fn theme(&self) -> Theme {
            Theme::dark()
        }

        fn view(&self, theme: &Theme, size: Size) -> Element {
            let clicks = Rc::clone(&self.clicks);
            let frames = self.frames.get();
            let body = Column::new()
                .gap(12.0)
                .padding(24.0)
                .child(Text::new(format!("gost-ui on wasm frames={frames}")).size(18.0))
                .child(
                    Button::primary(format!("Clicked {} times", self.clicks.get())).on_click(
                        move || {
                            clicks.set(clicks.get() + 1);
                        },
                    ),
                );
            Element::new("web-root")
                .width(size.width)
                .height(size.height)
                .child(body.build(theme))
        }

        fn on_ready(&mut self, backend: &BackendInfo) {
            web_sys::console::log_1(
                &format!(
                    "[gost] on_ready presenter={:?} backend={:?} window={}",
                    backend.presenter, backend.backend, backend.window_backend
                )
                .into(),
            );
        }

        fn wants_animation(&self) -> bool {
            true
        }

        fn on_animation_tick(&mut self, _elapsed: std::time::Duration) -> bool {
            self.frames.set(self.frames.get() + 1);
            true
        }

        fn on_key(&mut self, key: Key) -> bool {
            key == Key::Escape
        }
    }

    #[wasm_bindgen(start)]
    pub fn start() {
        if let Err(error) = gost_platform::run(WebApp::default()) {
            web_sys::console::error_1(&format!("[gost] run failed: {error:?}").into());
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
// A cdylib has no native entry point, so rustc flags this no-op `main` as
// dead; it exists only so `--all-targets` gates build the example everywhere.
#[allow(dead_code)]
fn main() {}
