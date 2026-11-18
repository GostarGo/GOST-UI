use gost_core::Color;
use gost_core::geometry::{Corners, Rect, Size};
use gost_core::paint::Paint;
use gost_core::style::{TextStyle, Weight};
use gost_render::{Primitive, Scene};
use gost_render_gpu::{GpuContext, render_scene_headless, save_rgba};
use gost_text::FontRegistry;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let context = GpuContext::headless()?;
    println!("adapter: {} ({:?})", context.adapter_name, context.backend);
    let mut scene = Scene::default();
    scene.push(Primitive::Fill {
        rect: Rect::new(0.0, 0.0, 393.0, 852.0),
        radius: Corners::ZERO,
        paint: Paint::Solid(Color::hex(0x252330)),
    });
    scene.push(Primitive::Fill {
        rect: Rect::new(20.0, 14.0, 353.0, 282.0),
        radius: Corners::all(22.0),
        paint: Paint::Solid(Color::hex(0x454254)),
    });
    scene.push(Primitive::Fill {
        rect: Rect::new(158.0, 105.0, 77.0, 77.0),
        radius: Corners::all(999.0),
        paint: Paint::Solid(Color::hex(0x7E24FD)),
    });
    scene.push(Primitive::Text {
        rect: Rect::new(36.0, 26.0, 320.0, 20.0),
        text: "KOVER · GUARD TUNNEL".to_string(),
        style: TextStyle::new(10.0)
            .weight(Weight::Semibold)
            .letter_spacing(2.0),
        color: Color::hex(0xC5A1FF),
        opacity: 1.0,
    });
    scene.push(Primitive::Text {
        rect: Rect::new(100.0, 250.0, 200.0, 30.0),
        text: "GPU backend".to_string(),
        style: TextStyle::new(20.0).weight(Weight::Bold),
        color: Color::WHITE,
        opacity: 1.0,
    });
    let fonts = FontRegistry::embedded();
    let pixels = render_scene_headless(&context, &scene, Size::new(393.0, 852.0), &fonts)?;
    save_rgba("/tmp/gpu-scene.png", 393, 852, &pixels)?;
    println!("saved /tmp/gpu-scene.png");
    Ok(())
}
