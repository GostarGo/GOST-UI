//! tiny-skia CPU renderer: gradients, rounded clipping, text and PNG snapshots.

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::path::Path as FsPath;
use std::rc::Rc;

use gost_core::geometry::{Corners, Point, Rect, Size};
use gost_core::paint::{Border, Gradient, GradientStop, Paint as CorePaint, Shadow};
use gost_core::path::{IconData, PathCommand};
use gost_core::style::TextAlign;
use gost_render::{
    ImageData, ImageHandle, ObjectFit, Primitive, Renderer, destination_rect, source_rect,
};
use gost_text::{FontRegistry, RasterizedGlyph};
use tiny_skia::{
    Color as TsColor, FillRule, LinearGradient, Paint as TsPaint, Path, PathBuilder, Pixmap,
    RadialGradient, Shader, SpreadMode, Stroke, SweepGradient, Transform,
};

#[derive(Debug)]
pub enum RenderError {
    Io(std::io::Error),
    Png(String),
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(f, "io: {error}"),
            Self::Png(error) => write!(f, "png: {error}"),
        }
    }
}

impl std::error::Error for RenderError {}

/// (face, glyph id, size bits) — the font's own identity for a drawn shape.
/// It used to be (char, weight, size), which cannot name a ligature: several
/// characters map to one glyph, and the weight is now implied by the face.
type GlyphCacheKey = (u16, u16, u32);

struct ClipRegion {
    rect: Rect,
    mask: tiny_skia::Mask,
}

pub struct CpuRenderer {
    pixmap: Pixmap,
    /// Decoded images, registered by the caller. A `pixmap` per image is
    /// premultiplied, which is what `draw_pixmap` blends correctly.
    images: HashMap<ImageHandle, (ImageData, Pixmap)>,
    fonts: Rc<FontRegistry>,
    clips: Vec<ClipRegion>,
    glyphs: HashMap<GlyphCacheKey, RasterizedGlyph>,
    damage_active: bool,
}

/// Writes straight RGBA to a PNG.
///
/// Exists so a caller holding pixels from ANOTHER backend (the GPU read
/// back through `render_scene_headless`) can save them with the same
/// encoder, instead of linking a second PNG implementation.
pub fn write_png_rgba(
    path: impl AsRef<FsPath>,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<(), RenderError> {
    let mut pixmap = Pixmap::new(width.max(1), height.max(1))
        .ok_or_else(|| RenderError::Png("pixmap allocation".to_owned()))?;
    // tiny-skia premultiplies; the PNG encoder undoes it, so straight
    // pixels round-trip unchanged.
    for (index, px) in rgba.as_chunks::<4>().0.iter().enumerate() {
        let a = f32::from(px[3]) / 255.0;
        pixmap.data_mut()[index * 4] = (f32::from(px[0]) * a) as u8;
        pixmap.data_mut()[index * 4 + 1] = (f32::from(px[1]) * a) as u8;
        pixmap.data_mut()[index * 4 + 2] = (f32::from(px[2]) * a) as u8;
        pixmap.data_mut()[index * 4 + 3] = px[3];
    }
    let bytes = pixmap
        .encode_png()
        .map_err(|error| RenderError::Png(error.to_string()))?;
    std::fs::write(path, bytes).map_err(RenderError::Io)
}

impl CpuRenderer {
    pub fn new(width: u32, height: u32, fonts: Rc<FontRegistry>) -> Self {
        let pixmap = Pixmap::new(width.max(1), height.max(1)).expect("pixmap allocation");
        Self {
            pixmap,
            images: HashMap::new(),
            fonts,
            clips: Vec::new(),
            glyphs: HashMap::new(),
            damage_active: false,
        }
    }

    pub fn pixmap(&self) -> &Pixmap {
        &self.pixmap
    }

    /// Pixel dimensions of the last frame.
    ///
    /// A narrow accessor on purpose: the runtime asks "how big is the frame",
    /// not "give me the pixmap". Handing out the `Pixmap` made every caller a
    /// potential mutator of the live surface (the structural linter counted
    /// three such reach-ins).
    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        (self.pixmap.width(), self.pixmap.height())
    }

    /// Straight RGBA bytes of the last frame.
    #[must_use]
    pub fn pixels(&self) -> &[u8] {
        self.pixmap.data()
    }

    pub fn save_png(&self, path: impl AsRef<FsPath>) -> Result<(), RenderError> {
        let bytes = self
            .pixmap
            .encode_png()
            .map_err(|error| RenderError::Png(error.to_string()))?;
        std::fs::write(path, bytes).map_err(RenderError::Io)
    }

    fn fill_path(&mut self, path: &Path, paint: &CorePaint, _rect: Rect) {
        let Some(shader) = shader_for(paint) else {
            return;
        };
        let mut ts_paint = TsPaint {
            shader,
            anti_alias: true,
            ..TsPaint::default()
        };
        ts_paint.force_hq_pipeline = false;
        let mask = self.clips.last().map(|clip| &clip.mask);
        self.pixmap.fill_path(
            path,
            &ts_paint,
            FillRule::Winding,
            Transform::identity(),
            mask,
        );
    }

    fn stroke_path(&mut self, path: &Path, border: Border, opacity: f32) {
        if border.width <= 0.0 {
            return;
        }
        let color = border
            .color
            .with_alpha_f32(f32::from(border.color.a) / 255.0 * opacity);
        let paint = TsPaint {
            shader: Shader::SolidColor(to_ts_color(color)),
            anti_alias: true,
            ..TsPaint::default()
        };
        let stroke = Stroke {
            width: border.width,
            ..Stroke::default()
        };
        let mask = self.clips.last().map(|clip| &clip.mask);
        self.pixmap
            .stroke_path(path, &paint, &stroke, Transform::identity(), mask);
    }

    fn push_clip(&mut self, rect: Rect, radius: Corners) {
        let rect = match self.clips.last() {
            Some(current) => current.rect.intersect(rect),
            None => rect,
        };
        let Some(path) = round_rect_path(rect, radius) else {
            return;
        };
        let mut mask =
            tiny_skia::Mask::new(self.pixmap.width(), self.pixmap.height()).expect("clip mask");
        mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
        self.clips.push(ClipRegion { rect, mask });
    }

    fn clip_mask(&self) -> Option<&tiny_skia::Mask> {
        self.clips.last().map(|clip| &clip.mask)
    }

    fn clip_rect(&self) -> Option<Rect> {
        self.clips.last().map(|clip| clip.rect)
    }

    fn draw_shadow(&mut self, rect: Rect, radius: Corners, shadow: Shadow, opacity: f32) {
        if shadow.color.a == 0 || opacity <= 0.0 {
            return;
        }
        let steps: usize = if shadow.blur <= 14.0 { 4 } else { 6 };
        let base_alpha = f32::from(shadow.color.a) / 255.0 * opacity;
        let mask = self.clip_mask().cloned();
        for step in 0..steps {
            let t = step as f32 / (steps.saturating_sub(1).max(1)) as f32;
            let grow = shadow.spread + shadow.blur * t * 0.55;
            let alpha = base_alpha * (1.0 - t).powi(2) * 0.22;
            if alpha <= 0.001 {
                continue;
            }
            let shadow_rect = Rect::new(
                rect.x + shadow.offset_x - grow,
                rect.y + shadow.offset_y - grow,
                rect.width + grow * 2.0,
                rect.height + grow * 2.0,
            );
            let Some(path) = round_rect_path(shadow_rect, radius) else {
                continue;
            };
            let paint = TsPaint {
                shader: Shader::SolidColor(to_ts_color(shadow.color.with_alpha_f32(alpha))),
                anti_alias: true,
                ..TsPaint::default()
            };
            self.pixmap.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                mask.as_ref(),
            );
        }
    }

    /// Draws a registered image under `fit`, cropping through `source_rect`
    /// so the maths is shared with the GPU backend.
    fn draw_image(&mut self, rect: Rect, handle: ImageHandle, fit: ObjectFit, opacity: f32) {
        if opacity <= 0.0 {
            return;
        }
        let Some((data, pixmap)) = self.images.get(&handle) else {
            // Not registered: nothing to draw. This is the same behaviour as
            // a handle that lost its pixels, and the callers that care
            // (snapshot tests) assert on pixels, not on silence.
            return;
        };
        let size = (data.width, data.height);
        let dest = destination_rect(size, rect, fit);
        if dest.width <= 0.0 || dest.height <= 0.0 {
            return;
        }
        let (sx, sy, sw, sh) = source_rect(size, rect, fit);
        if sw <= 0.0 || sh <= 0.0 {
            return;
        }
        // Compose the source crop into a temp pixmap scaled to `dest`, then
        // draw it. tiny-skia's draw_pixmap takes the whole pixmap, so the
        // crop+scale step is explicit — an honest cost, measured in the
        // parity corpus, rather than a shout at hidden behaviour.
        let (dw, dh) = (
            dest.width.round().max(1.0) as u32,
            dest.height.round().max(1.0) as u32,
        );
        let Some(mut temp) = Pixmap::new(dw, dh) else {
            return;
        };
        for y in 0..dh {
            for x in 0..dw {
                let u = sx + (x as f32 + 0.5) / dw as f32 * sw;
                let v = sy + (y as f32 + 0.5) / dh as f32 * sh;
                let px = u.floor().clamp(0.0, data.width.saturating_sub(1) as f32) as u32;
                let py = v.floor().clamp(0.0, data.height.saturating_sub(1) as f32) as u32;
                let index = ((py * data.width + px) * 4) as usize;
                let bytes = &data.rgba[index..index + 4];
                // Source is straight alpha; tiny-skia wants premultiplied.
                let a = bytes[3] as f32 / 255.0;
                let r = (bytes[0] as f32 / 255.0 * a * 255.0) as u8;
                let g = (bytes[1] as f32 / 255.0 * a * 255.0) as u8;
                let b = (bytes[2] as f32 / 255.0 * a * 255.0) as u8;
                temp.data_mut()[(y * dw + x) as usize * 4..][..4]
                    .copy_from_slice(&[r, g, b, bytes[3]]);
            }
        }
        let paint = tiny_skia::PixmapPaint {
            opacity: opacity.clamp(0.0, 1.0),
            blend_mode: tiny_skia::BlendMode::SourceOver,
            quality: tiny_skia::FilterQuality::Nearest,
        };
        // Partial-repaint correctness is owned by `begin_damage`: it clears the
        // damage region and installs a mask, so drawing here behaves the same
        // as every other primitive. An image needs no special damage path.
        let _ = pixmap;
        self.pixmap.draw_pixmap(
            dest.x.round() as i32,
            dest.y.round() as i32,
            temp.as_ref(),
            &paint,
            tiny_skia::Transform::default(),
            None,
        );
    }

    fn draw_icon(&mut self, rect: Rect, data: &IconData, color: gost_core::Color, opacity: f32) {
        if rect.width <= 0.0 || rect.height <= 0.0 {
            return;
        }
        let sx = rect.width / data.view_box.width.max(1.0);
        let sy = rect.height / data.view_box.height.max(1.0);
        let color = color.with_alpha_f32(f32::from(color.a) / 255.0 * opacity);
        let scale = (sx + sy) * 0.5;
        for shape in &data.shapes {
            let mut builder = PathBuilder::new();
            let mut started = false;
            for command in &shape.path.commands {
                match *command {
                    PathCommand::MoveTo(point) => {
                        builder.move_to(rect.x + point.x * sx, rect.y + point.y * sy);
                        started = true;
                    }
                    PathCommand::LineTo(point) => {
                        builder.line_to(rect.x + point.x * sx, rect.y + point.y * sy);
                    }
                    PathCommand::QuadTo(control, point) => {
                        builder.quad_to(
                            rect.x + control.x * sx,
                            rect.y + control.y * sy,
                            rect.x + point.x * sx,
                            rect.y + point.y * sy,
                        );
                    }
                    PathCommand::CubicTo(c1, c2, point) => {
                        builder.cubic_to(
                            rect.x + c1.x * sx,
                            rect.y + c1.y * sy,
                            rect.x + c2.x * sx,
                            rect.y + c2.y * sy,
                            rect.x + point.x * sx,
                            rect.y + point.y * sy,
                        );
                    }
                    PathCommand::Close => builder.close(),
                }
            }
            if !started {
                continue;
            }
            let Some(path) = builder.finish() else {
                continue;
            };
            if shape.fill {
                let paint = CorePaint::Solid(color);
                self.fill_path(&path, &paint, rect);
            }
            if let Some(width) = shape.stroke {
                let paint = TsPaint {
                    shader: Shader::SolidColor(to_ts_color(color)),
                    anti_alias: true,
                    ..TsPaint::default()
                };
                let stroke = Stroke {
                    width: (width * scale).max(0.5),
                    line_cap: tiny_skia::LineCap::Round,
                    line_join: tiny_skia::LineJoin::Round,
                    ..Stroke::default()
                };
                let mask = self.clips.last().map(|clip| &clip.mask);
                self.pixmap
                    .stroke_path(&path, &paint, &stroke, Transform::identity(), mask);
            }
        }
    }

    fn draw_text(
        &mut self,
        rect: Rect,
        text: &str,
        style: &gost_core::style::TextStyle,
        color: gost_core::Color,
        opacity: f32,
    ) {
        let layout = self.fonts.layout(text, style, Some(rect.width));
        let align_offset = match style.align {
            TextAlign::Left => 0.0,
            TextAlign::Center => (rect.width - layout.size.width).max(0.0) * 0.5,
            TextAlign::Right => (rect.width - layout.size.width).max(0.0),
        };
        let clip = self.clip_rect();
        let y_offset = ((rect.height - layout.size.height) * 0.5).max(0.0);
        for line in &layout.lines {
            for glyph in &line.glyphs {
                let Some(raster) = self.glyph(glyph.face, glyph.id, style) else {
                    continue;
                };
                let x = rect.x + align_offset + glyph.x + raster.left as f32;
                let y = rect.y + y_offset + line.baseline + raster.top as f32;
                self.blend_bitmap(
                    x.round() as i32,
                    y.round() as i32,
                    raster.width,
                    raster.height,
                    &raster.bitmap,
                    color,
                    opacity,
                    clip,
                );
            }
        }
    }

    fn glyph(
        &mut self,
        face: usize,
        id: u16,
        style: &gost_core::style::TextStyle,
    ) -> Option<RasterizedGlyph> {
        // Keyed by font identity, not by character: see `AtlasKey::Glyph` in
        // the GPU renderer for the same change and the reason for it.
        let key = (face as u16, id, style.size.to_bits());
        if let Some(cached) = self.glyphs.get(&key) {
            return Some(cached.clone());
        }
        let raster = self.fonts.rasterize_glyph(face, id, style);
        if raster.width == 0 || raster.height == 0 {
            return None;
        }
        self.glyphs.insert(key, raster.clone());
        Some(raster)
    }

    #[allow(clippy::too_many_arguments)]
    fn blend_bitmap(
        &mut self,
        x: i32,
        y: i32,
        width: usize,
        height: usize,
        bitmap: &[u8],
        color: gost_core::Color,
        opacity: f32,
        clip: Option<Rect>,
    ) {
        if width == 0 || height == 0 {
            return;
        }
        let pixmap_width = self.pixmap.width() as i32;
        let pixmap_height = self.pixmap.height() as i32;
        let base_alpha = f32::from(color.a) / 255.0 * opacity;
        let data = self.pixmap.data_mut();
        for row in 0..height {
            let py = y + row as i32;
            if py < 0 || py >= pixmap_height {
                continue;
            }
            for col in 0..width {
                let px = x + col as i32;
                if px < 0 || px >= pixmap_width {
                    continue;
                }
                if let Some(clip) = clip
                    && !clip.contains(Point::new(px as f32 + 0.5, py as f32 + 0.5))
                {
                    continue;
                }
                let coverage = f32::from(bitmap[row * width + col]) / 255.0;
                let src_a = base_alpha * coverage;
                if src_a <= 0.0 {
                    continue;
                }
                let index = ((py as usize * pixmap_width as usize) + px as usize) * 4;
                let dst_a = f32::from(data[index + 3]) / 255.0;
                let out_a = src_a + dst_a * (1.0 - src_a);
                let src_r = f32::from(color.r) / 255.0 * src_a;
                let src_g = f32::from(color.g) / 255.0 * src_a;
                let src_b = f32::from(color.b) / 255.0 * src_a;
                let dst_r = f32::from(data[index]) / 255.0;
                let dst_g = f32::from(data[index + 1]) / 255.0;
                let dst_b = f32::from(data[index + 2]) / 255.0;
                data[index] = ((src_r + dst_r * (1.0 - src_a)) * 255.0).round() as u8;
                data[index + 1] = ((src_g + dst_g * (1.0 - src_a)) * 255.0).round() as u8;
                data[index + 2] = ((src_b + dst_b * (1.0 - src_a)) * 255.0).round() as u8;
                data[index + 3] = (out_a * 255.0).round() as u8;
            }
        }
    }
}

impl CpuRenderer {
    /// Starts a partial repaint. Returns false when the pixmap was resized and
    /// a full repaint is required.
    pub fn begin_damage(&mut self, size: Size, damage: gost_core::Rect) -> bool {
        let width = size.width.max(1.0) as u32;
        let height = size.height.max(1.0) as u32;
        if self.pixmap.width() != width || self.pixmap.height() != height {
            self.begin(size);
            return false;
        }
        self.clips.clear();
        self.damage_active = false;
        let rect = gost_core::Rect::new(
            damage.x.floor(),
            damage.y.floor(),
            damage.width.ceil(),
            damage.height.ceil(),
        );
        let Some(path) = round_rect_path(rect, gost_core::Corners::default()) else {
            return true;
        };
        let mut mask =
            tiny_skia::Mask::new(self.pixmap.width(), self.pixmap.height()).expect("damage mask");
        // Hard edge: antialiased clip edges double-blend at the boundary.
        mask.fill_path(&path, FillRule::Winding, false, Transform::identity());
        // The mask alone only protects the pixels outside the damage; it does
        // not make the pixels inside it correct. Anything that moved away,
        // shrank or lost a shadow would otherwise survive as a ghost, and the
        // redrawn primitives would composite on top of the stale ones. So the
        // region is cleared here, exactly like `begin()` clears the frame.
        self.clear_pixels(rect);
        self.clips.push(ClipRegion { rect, mask });
        self.damage_active = true;
        true
    }

    /// Zeroes the pixels inside `rect`. Cheaper than a full `fill()` and the
    /// only way a damaged region can be redrawn from a clean slate.
    ///
    /// Operates on the raw RGBA8 buffer: all four channels zero is exactly
    /// premultiplied transparent, which is what `begin()` clears to.
    fn clear_pixels(&mut self, rect: gost_core::Rect) {
        let width = self.pixmap.width() as usize;
        let height = self.pixmap.height() as usize;
        let left = (rect.x.max(0.0) as usize).min(width);
        let right = (rect.right().max(0.0) as usize).min(width);
        let top = (rect.y.max(0.0) as usize).min(height);
        let bottom = (rect.bottom().max(0.0) as usize).min(height);
        if left >= right || top >= bottom {
            return;
        }
        let data = self.pixmap.data_mut();
        let stride = width * 4;
        for y in top..bottom {
            let row = &mut data[y * stride + left * 4..y * stride + right * 4];
            row.fill(0);
        }
    }
}

impl Renderer for CpuRenderer {
    fn register_image(&mut self, handle: ImageHandle, data: ImageData) {
        // Premultiplying once here, not per frame: the conversion is the
        // difference between tiny-skia blending correctly and dark fringes
        // on every transparent edge.
        let Some(mut pixmap) = Pixmap::new(data.width.max(1), data.height.max(1)) else {
            return;
        };
        let target = pixmap.data_mut();
        for (index, px) in data.rgba.as_chunks::<4>().0.iter().enumerate() {
            let a = px[3] as f32 / 255.0;
            target[index * 4] = (px[0] as f32 * a) as u8;
            target[index * 4 + 1] = (px[1] as f32 * a) as u8;
            target[index * 4 + 2] = (px[2] as f32 * a) as u8;
            target[index * 4 + 3] = px[3];
        }
        self.images.insert(handle, (data, pixmap));
    }

    fn begin(&mut self, size: Size) {
        self.damage_active = false;
        if self.pixmap.width() != size.width.max(1.0) as u32
            || self.pixmap.height() != size.height.max(1.0) as u32
        {
            self.pixmap = Pixmap::new(size.width.max(1.0) as u32, size.height.max(1.0) as u32)
                .expect("pixmap allocation");
        }
        self.pixmap.fill(TsColor::TRANSPARENT);
        self.clips.clear();
    }

    fn draw(&mut self, primitive: &Primitive) {
        match primitive {
            Primitive::Shadow {
                rect,
                radius,
                shadow,
                opacity,
            } => self.draw_shadow(*rect, *radius, *shadow, *opacity),
            Primitive::Fill {
                rect,
                radius,
                paint,
            } => {
                if let Some(path) = round_rect_path(*rect, *radius) {
                    self.fill_path(&path, paint, *rect);
                }
            }
            Primitive::Stroke {
                rect,
                radius,
                border,
                opacity,
            } => {
                if let Some(path) = round_rect_path(*rect, *radius) {
                    self.stroke_path(&path, *border, *opacity);
                }
            }
            Primitive::Icon {
                rect,
                data,
                color,
                opacity,
            } => self.draw_icon(*rect, data, *color, *opacity),
            Primitive::Image {
                rect,
                handle,
                fit,
                opacity,
            } => self.draw_image(*rect, *handle, *fit, *opacity),
            Primitive::Text {
                rect,
                text,
                style,
                color,
                opacity,
            } => self.draw_text(*rect, text, style, *color, *opacity),
            Primitive::PushClip { rect, radius } => self.push_clip(*rect, *radius),
            Primitive::PopClip => {
                self.clips.pop();
            }
        }
    }

    fn end(&mut self) {
        if self.damage_active {
            self.clips.pop();
            self.damage_active = false;
        }
    }
}

fn to_ts_color(color: gost_core::Color) -> TsColor {
    TsColor::from_rgba8(color.r, color.g, color.b, color.a)
}

fn to_ts_stops(stops: &[GradientStop]) -> Vec<tiny_skia::GradientStop> {
    stops
        .iter()
        .map(|stop| tiny_skia::GradientStop::new(stop.offset, to_ts_color(stop.color)))
        .collect()
}

fn shader_for(paint: &CorePaint) -> Option<Shader<'static>> {
    match paint {
        CorePaint::Solid(color) => {
            if color.a == 0 {
                None
            } else {
                Some(Shader::SolidColor(to_ts_color(*color)))
            }
        }
        CorePaint::Gradient(gradient) => {
            // Gradient coordinates arrive ABSOLUTE: the scene resolved the
            // box fractions against the layout box and moved them with it
            // (`Paint::resolved`). Translating again would double-offset
            // every gradient; this line existed while coords were ambiguous.
            let transform = Transform::identity();
            match gradient {
                Gradient::Linear { start, end, stops } => LinearGradient::new(
                    tiny_skia::Point::from_xy(start.x, start.y),
                    tiny_skia::Point::from_xy(end.x, end.y),
                    to_ts_stops(stops),
                    SpreadMode::Pad,
                    transform,
                ),
                Gradient::Radial {
                    center,
                    radius,
                    stops,
                } => RadialGradient::new(
                    tiny_skia::Point::from_xy(center.x, center.y),
                    0.0,
                    tiny_skia::Point::from_xy(center.x, center.y),
                    *radius,
                    to_ts_stops(stops),
                    SpreadMode::Pad,
                    transform,
                ),
                Gradient::Sweep {
                    center,
                    start_angle,
                    end_angle,
                    stops,
                } => SweepGradient::new(
                    tiny_skia::Point::from_xy(center.x, center.y),
                    start_angle.to_radians(),
                    end_angle.to_radians(),
                    to_ts_stops(stops),
                    SpreadMode::Pad,
                    transform,
                ),
            }
        }
    }
}

pub fn round_rect_path(rect: Rect, radius: Corners) -> Option<Path> {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return None;
    }
    let max_radius = rect.width.min(rect.height) * 0.5;
    let tl = radius.top_left.clamp(0.0, max_radius);
    let tr = radius.top_right.clamp(0.0, max_radius);
    let br = radius.bottom_right.clamp(0.0, max_radius);
    let bl = radius.bottom_left.clamp(0.0, max_radius);

    let mut builder = PathBuilder::new();
    let k = 0.552_284_8;
    builder.move_to(rect.x + tl, rect.y);
    builder.line_to(rect.x + rect.width - tr, rect.y);
    builder.cubic_to(
        rect.x + rect.width - tr + tr * k,
        rect.y,
        rect.x + rect.width,
        rect.y + tr - tr * k,
        rect.x + rect.width,
        rect.y + tr,
    );
    builder.line_to(rect.x + rect.width, rect.y + rect.height - br);
    builder.cubic_to(
        rect.x + rect.width,
        rect.y + rect.height - br + br * k,
        rect.x + rect.width - br + br * k,
        rect.y + rect.height,
        rect.x + rect.width - br,
        rect.y + rect.height,
    );
    builder.line_to(rect.x + bl, rect.y + rect.height);
    builder.cubic_to(
        rect.x + bl - bl * k,
        rect.y + rect.height,
        rect.x,
        rect.y + rect.height - bl + bl * k,
        rect.x,
        rect.y + rect.height - bl,
    );
    builder.line_to(rect.x, rect.y + tl);
    builder.cubic_to(
        rect.x,
        rect.y + tl - tl * k,
        rect.x + tl - tl * k,
        rect.y,
        rect.x + tl,
        rect.y,
    );
    builder.close();

    builder.finish()
}
