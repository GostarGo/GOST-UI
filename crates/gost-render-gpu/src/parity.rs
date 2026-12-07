//! CPU/GPU parity corpus.
//!
//! ADR-013 deferred gradients, shadows and clipping on the GPU path. Reading
//! the code today all three are implemented — which is exactly the kind of
//! claim that must be *measured* rather than inherited from an ADR, because a
//! backend that renders "most things" differently is not a fallback, it is a
//! second product.
//!
//! One scene per feature of the scene language, so a failure names the
//! primitive that disagrees instead of naming "the app looks different". Each
//! case is rendered twice: by `CpuRenderer` and by `render_scene_headless`,
//! into the same size of RGBA buffer.
//!
//! Two measurements, deliberately different in character:
//!
//! 1. **interior disagreement** — pixels deep inside a shape in one buffer and
//!    deep outside it in the other. Antialiasing cannot explain this, so the
//!    budget is zero for every case except one whose *algorithm* differs by
//!    design (`shadow`: a box blur versus an analytic falloff ring).
//! 2. **edge statistics** — coverage and channel differences at boundaries,
//!    which antialiasing legitimately moves. Each case carries its own bound
//!    ([`Case::limits`]), derived from the measurement plus margin. A single
//!    global ceiling covering every divergence cannot catch anything, and that
//!    is the shape of a tolerance that exists to be passed.
//!
//! Twelve of the fourteen cases assert parity at the antialiasing floor. They
//! got there in three steps: the compositing space was unified (both backends
//! now blend in encoded sRGB, matching `Color`, `Color::lerp`, CSS and
//! tiny-skia), the shader's gradient stop map was corrected, and glyph origins
//! are now snapped to whole pixels on both paths — after which `text-latin`
//! measures zero difference on every pixel, not "close enough". Before those
//! steps six cases carried a divergence and the corpus could not tell a
//! regression from a known difference.

use gost_core::geometry::{Corners, Point, Rect, Size};
use gost_core::style::{TextStyle, Weight};
use gost_core::{
    Border, Color, Gradient, GradientStop, IconData, IconShape, Paint, PathData, Shadow,
};
use gost_render::{Primitive, Scene, build_scene};

/// Size every corpus scene renders at: 160x120 keeps the pixel loops cheap
/// while fitting a 3-stop gradient, a 12 px blur and 18 px text.
pub const SCENE_SIZE: Size = Size::new(160.0, 120.0);

/// One named scene of the corpus.
pub struct Case {
    pub name: &'static str,
    /// What the case proves, in one line — printed with any failure.
    pub what: &'static str,
    /// A documented divergence: what differs and why a budget is allowed at
    /// all. `None` means parity is asserted.
    pub known: Option<&'static str>,
    /// Interior pixels a documented divergence may explain. Zero unless the
    /// divergence is a different algorithm rather than a different result.
    pub interior_limit: usize,
    pub scene: Scene,
}

impl Case {
    /// Edge tolerances: coverage pixels and channel levels.
    ///
    /// Every number is the measurement on llvmpipe rounded up to roughly
    /// double, so a rasterizer revision fits but a regression does not.
    #[must_use]
    pub fn limits(&self) -> (usize, u8) {
        match self.name {
            // Measured pixel-identical. A shared antialiasing budget of 128 for
            // these would hide a regression of up to 128 px, so they get the
            // tightest gate the measurement allows.
            "text-latin" | "text-cyrillic" | "icon" => (16, 16),
            // Hand-placed edges: strokes with joins and mitres against an SDF
            // band subtraction.
            "stroke" => (816, 255),
            // Two different blur kernels; the only case that spends interior
            // budget.
            "shadow" => (2_600, 192),
            // Everything else asserts parity at the antialiasing floor.
            _ => (128, 128),
        }
    }
}

fn fill(rect: Rect, radius: Corners, paint: Paint) -> Primitive {
    Primitive::Fill {
        rect,
        radius,
        paint,
    }
}

fn solid(color: u32) -> Paint {
    Paint::Solid(Color::hex(color))
}

fn scene_of(primitives: Vec<Primitive>) -> Scene {
    let mut scene = Scene::default();
    for primitive in primitives {
        scene.push(primitive);
    }
    scene
}

/// Builds a scene through the REAL pipeline instead of hand-pushed primitives.
///
/// Gradient cases need it: gradient geometry is box-fractional
/// (`Paint::linear`), and fractions are resolved where the box is known —
/// inside `build_scene`. A hand-pushed primitive bypasses the resolution, so
/// its gradient would render flat, which proves nothing about either backend.
fn scene_from_element(root: gost_core::Element) -> Scene {
    let theme = gost_core::Theme::dark();
    let mut tree = gost_core::UiTree::from_element(root);
    let fonts = gost_text::FontRegistry::embedded();
    let mut engine = gost_core::LayoutEngine::default();
    engine
        .layout(&mut tree, SCENE_SIZE, &fonts)
        .expect("corpus scene layout");
    build_scene(&tree, &theme)
}

/// A box filling most of the scene, for the gradient cases.
fn gradient_box(paint: Paint) -> gost_core::Element {
    gost_core::Element::new("grad-box")
        .left(10.0)
        .top(10.0)
        .width(80.0)
        .height(50.0)
        .background(paint)
}

/// The corpus. Every case stands alone; the order is only for reading.
#[must_use]
pub fn corpus() -> Vec<Case> {
    let base = Rect::new(10.0, 10.0, 80.0, 50.0);
    vec![
        Case {
            name: "solid-fill",
            what: "a sharp-edged rectangle must land on exactly the same pixels",
            known: None,
            interior_limit: 0,
            scene: scene_of(vec![fill(base, Corners::ZERO, solid(0x7E24FD))]),
        },
        Case {
            name: "uniform-radius",
            what: "corner rounding must agree on all four corners",
            known: None,
            interior_limit: 0,
            scene: scene_of(vec![fill(base, Corners::all(12.0), solid(0x12B886))]),
        },
        Case {
            name: "asymmetric-radius",
            what: "per-corner radii: the case where a shader can silently use one corner",
            known: None,
            interior_limit: 0,
            scene: scene_of(vec![fill(
                base,
                Corners {
                    top_left: 20.0,
                    top_right: 4.0,
                    bottom_right: 14.0,
                    bottom_left: 0.0,
                },
                solid(0xF59F00),
            )]),
        },
        Case {
            name: "stroke",
            what: "border width and colour on a rounded box",
            known: Some(
                "shape of the border, not its colour: tiny-skia strokes a path with joins and \
                 mitres while the shader subtracts an inner SDF band, so edges land on different \
                 pixels (measured max channel 255 on a 2 px border). The compositing space is no \
                 longer part of this - it was unified and this case stayed red",
            ),
            interior_limit: 0,
            scene: scene_of(vec![Primitive::Stroke {
                rect: base,
                radius: Corners::all(10.0),
                border: Border::new(2.0, Color::hex(0xFF4D6D)),
                opacity: 1.0,
            }]),
        },
        Case {
            name: "linear-gradient",
            what: "three stops must interpolate along start->end, not jump",
            known: None,
            interior_limit: 0,
            scene: scene_from_element(gradient_box(Paint::Gradient(Gradient::Linear {
                start: Point::new(0.0, 0.0),
                end: Point::new(1.0, 0.0),
                stops: vec![
                    GradientStop::new(0.0, Color::hex(0x000000)),
                    GradientStop::new(0.5, Color::hex(0x808080)),
                    GradientStop::new(1.0, Color::hex(0xFFFFFF)),
                ],
            }))),
        },
        Case {
            name: "radial-gradient",
            what: "two-stop radial falloff: the case a 3-stop shader map gets wrong",
            known: None,
            interior_limit: 0,
            scene: scene_from_element(gradient_box(Paint::Gradient(Gradient::Radial {
                center: Point::new(0.5, 0.5),
                radius: 0.9,
                stops: vec![
                    GradientStop::new(0.0, Color::hex(0xFFFFFF)),
                    GradientStop::new(1.0, Color::hex(0x1D3557)),
                ],
            }))),
        },
        Case {
            name: "sweep-gradient",
            what: "angular interpolation is where a hand-written shader breaks first",
            known: None,
            interior_limit: 0,
            scene: scene_from_element(gradient_box(Paint::Gradient(Gradient::Sweep {
                center: Point::new(0.5, 0.5),
                start_angle: 0.0,
                end_angle: 360.0,
                stops: vec![
                    GradientStop::new(0.0, Color::hex(0xE63946)),
                    GradientStop::new(0.5, Color::hex(0x457B9D)),
                    GradientStop::new(1.0, Color::hex(0xE63946)),
                ],
            }))),
        },
        Case {
            name: "shadow",
            what: "blur/spread/offset - ADR-013 also deferred this",
            known: Some(
                "a different algorithm, not a different result: tiny-skia's three-pass box blur \
                 versus the shader's analytic falloff ring disagree about where a shadow stops \
                 existing. This is the only case that spends interior budget (996 of 1200 px on \
                 llvmpipe); making them match means writing one blur kernel twice",
            ),
            interior_limit: 1_200,
            scene: scene_of(vec![
                Primitive::Shadow {
                    rect: Rect::new(30.0, 30.0, 60.0, 40.0),
                    radius: Corners::all(8.0),
                    shadow: Shadow {
                        offset_x: 0.0,
                        offset_y: 6.0,
                        blur: 12.0,
                        spread: 2.0,
                        color: Color::rgba(0, 0, 0, 120),
                    },
                    opacity: 1.0,
                },
                fill(
                    Rect::new(40.0, 40.0, 60.0, 40.0),
                    Corners::all(8.0),
                    solid(0xFFFFFF),
                ),
            ]),
        },
        Case {
            name: "text-latin",
            what: "glyph placement must come from the same shaper on both paths",
            known: None,
            interior_limit: 0,
            scene: scene_of(vec![Primitive::Text {
                rect: Rect::new(8.0, 40.0, 144.0, 30.0),
                text: "Wave length 128".to_string(),
                style: TextStyle::new(18.0).weight(Weight::Semibold),
                color: Color::hex(0x101820),
                opacity: 1.0,
            }]),
        },
        Case {
            name: "text-cyrillic",
            what: "two-byte letters including a kerned pair",
            known: None,
            interior_limit: 0,
            scene: scene_of(vec![Primitive::Text {
                rect: Rect::new(8.0, 40.0, 148.0, 30.0),
                text: "Ежедневные 128 мс".to_string(),
                style: TextStyle::new(16.0),
                color: Color::hex(0x101820),
                opacity: 1.0,
            }]),
        },
        Case {
            name: "icon",
            what: "a vector path must rasterize to the same shape as the CPU path",
            known: None,
            interior_limit: 0,
            scene: scene_of(vec![Primitive::Icon {
                rect: Rect::new(60.0, 45.0, 32.0, 32.0),
                data: IconData {
                    view_box: Size::new(24.0, 24.0),
                    shapes: vec![IconShape {
                        path: PathData::from_rect(2.0, 2.0, 20.0, 20.0, 4.0),
                        fill: true,
                        stroke: None,
                    }],
                },
                color: Color::hex(0x2B8A3E),
                opacity: 1.0,
            }]),
        },
        Case {
            name: "clipped-overflow",
            what: "content leaving the clip must be cut identically on both sides",
            known: None,
            interior_limit: 0,
            scene: scene_of(vec![
                fill(
                    Rect::new(20.0, 20.0, 60.0, 60.0),
                    Corners::ZERO,
                    solid(0x000000),
                ),
                Primitive::PushClip {
                    rect: Rect::new(40.0, 10.0, 40.0, 40.0),
                    radius: Corners::ZERO,
                },
                fill(
                    Rect::new(10.0, 0.0, 120.0, 100.0),
                    Corners::ZERO,
                    solid(0xD81159),
                ),
                Primitive::PopClip,
                // Outside the clip again: must be drawn whole, proving the pop
                // popped on both renderers and did not leak the clip.
                fill(
                    Rect::new(110.0, 8.0, 30.0, 30.0),
                    Corners::ZERO,
                    solid(0x000000),
                ),
            ]),
        },
        Case {
            name: "translucent-overlap",
            what: "alpha compositing where two translucent fills meet",
            known: None,
            interior_limit: 0,
            scene: scene_of(vec![
                fill(
                    Rect::new(10.0, 10.0, 70.0, 70.0),
                    Corners::all(6.0),
                    solid(0x003049),
                ),
                fill(
                    Rect::new(40.0, 40.0, 70.0, 70.0),
                    Corners::all(6.0),
                    Paint::Solid(Color::rgba(255, 183, 3, 140)),
                ),
            ]),
        },
        Case {
            name: "stacking-order",
            what: "later primitives must win, on both paths",
            known: None,
            interior_limit: 0,
            scene: scene_of(vec![
                fill(
                    Rect::new(10.0, 10.0, 60.0, 60.0),
                    Corners::ZERO,
                    solid(0xE63946),
                ),
                fill(
                    Rect::new(30.0, 30.0, 60.0, 60.0),
                    Corners::ZERO,
                    solid(0x2A9D8F),
                ),
                fill(
                    Rect::new(50.0, 50.0, 40.0, 40.0),
                    Corners::ZERO,
                    solid(0xF1FAEE),
                ),
            ]),
        },
    ]
}

/// Difference statistics between two RGBA buffers of `size`.
#[derive(Clone, Copy, Debug)]
pub struct Diff {
    /// Pixels painted by one buffer and not the other.
    pub coverage_mismatch: usize,
    /// Pixels deep inside a shape in one buffer and deep outside it in the
    /// other: geometry and presence, not antialiasing.
    pub confident_mismatch: usize,
    /// Largest single-pixel channel difference.
    pub max_channel: u8,
    /// Mean per-pixel worst-channel difference.
    pub mean_channel: f64,
    /// Pixels whose worst channel difference exceeded 8.
    pub pixels_over_8: usize,
}

/// An alpha above this counts as "painted". 8 is below anything a human sees
/// and above the zero that both renderers agree on.
const PAINTED_ALPHA: u8 = 8;

#[must_use]
pub fn diff(cpu: &[u8], gpu: &[u8], size: Size) -> Diff {
    assert_eq!(cpu.len(), gpu.len(), "buffers must be the same size");
    let width = size.width.max(1.0) as usize;
    let height = size.height.max(1.0) as usize;
    assert_eq!(
        cpu.len(),
        width * height * 4,
        "buffers must match the size they were rendered at"
    );

    let painted = |buffer: &[u8], x: usize, y: usize| -> bool {
        buffer[(y * width + x) * 4 + 3] > PAINTED_ALPHA
    };
    // A pixel is deep inside (or deep outside) when the whole 5x5 block around
    // it agrees. The radius is not decoration: antialiasing ramps here are 1-2
    // px wide, so a 3x3 test still flags boundary pixels whose only
    // disagreement is ramp width.
    let deep = |buffer: &[u8], x: usize, y: usize, want: bool| -> bool {
        if x < 2 || y < 2 || x + 2 >= width || y + 2 >= height {
            return false;
        }
        (0..5).all(|dy| (0..5).all(|dx| painted(buffer, x + dx - 2, y + dy - 2) == want))
    };

    let mut coverage_mismatch = 0;
    let mut confident_mismatch = 0;
    let mut max_channel = 0u8;
    let mut sum = 0u64;
    let mut pixels_over_8 = 0;
    for y in 0..height {
        for x in 0..width {
            let index = (y * width + x) * 4;
            let a = &cpu[index..index + 4];
            let b = &gpu[index..index + 4];
            if (a[3] > PAINTED_ALPHA) != (b[3] > PAINTED_ALPHA) {
                coverage_mismatch += 1;
            }
            if (deep(cpu, x, y, true) && deep(gpu, x, y, false))
                || (deep(gpu, x, y, true) && deep(cpu, x, y, false))
            {
                confident_mismatch += 1;
            }
            let mut worst = 0u8;
            for channel in 0..4 {
                worst = worst.max(a[channel].abs_diff(b[channel]));
            }
            max_channel = max_channel.max(worst);
            if worst > 8 {
                pixels_over_8 += 1;
            }
            sum += u64::from(worst);
        }
    }
    Diff {
        coverage_mismatch,
        confident_mismatch,
        max_channel,
        mean_channel: sum as f64 / (cpu.len() / 4) as f64,
        pixels_over_8,
    }
}
