//! Renders the light-theme showcase to a PNG.
//!
//!     cargo run -p gost-runtime --example gallery_light -- target/light.png

use std::error::Error;

use gost_core::{Size, Theme};
use gost_runtime::UiRuntime;

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/gallery_light.png".to_owned());
    let theme = Theme::light();
    let mut runtime = UiRuntime::new(
        Size::new(gost_widgets::demo::WIDTH, gost_widgets::demo::LIGHT_HEIGHT),
        theme.clone(),
    );
    runtime.prepare(gost_widgets::demo::showcase_light(&theme))?;
    runtime.paint_cpu()?;
    runtime.snapshot(&path)?;
    println!("gallery_light: {path}");
    Ok(())
}
