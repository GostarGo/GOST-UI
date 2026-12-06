//! Renders the catalog showcase to a PNG.
//!
//!     cargo run -p gost-runtime --example gallery -- target/gallery.png
//!
//! The screen itself lives in `gost_widgets::demo` — the catalog owns its own
//! showcase, and `gost-render-gpu`'s parity example renders the same one
//! through the GPU (that comparison belongs with the GPU backend, not here).

use std::error::Error;

use gost_core::{Size, Theme};
use gost_runtime::UiRuntime;

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/gallery.png".to_owned());
    let theme = Theme::dark();
    let mut runtime = UiRuntime::new(
        Size::new(gost_widgets::demo::WIDTH, gost_widgets::demo::DARK_HEIGHT),
        theme.clone(),
    );
    runtime.prepare(gost_widgets::demo::showcase(&theme))?;
    runtime.paint_cpu()?;
    runtime.snapshot(&path)?;
    println!("gallery: {path}");
    Ok(())
}
