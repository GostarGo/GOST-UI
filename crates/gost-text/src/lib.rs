//! Font loading, text wrapping and glyph rasterization.
//!
//! Uses `ab_glyph` (ttf-parser) rather than fontdue: five Inter weights cost
//! ~1.3 MB RSS instead of ~48 MB, which matters for the 25 MB CPU budget.

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::collections::HashMap;

use ab_glyph::{Font, FontArc, ScaleFont};
use gost_core::geometry::Size;
use gost_core::style::{TextStyle, Weight};
use gost_core::text::{MeasuredText, TextMeasurer};

pub mod shape;

pub use shape::{ShapedGlyph, Shaper, Shapers};

pub(crate) const INTER_BYTES: [&[u8]; 5] = [
    include_bytes!("../../../assets/fonts/Inter-400.ttf"),
    include_bytes!("../../../assets/fonts/Inter-500.ttf"),
    include_bytes!("../../../assets/fonts/Inter-600.ttf"),
    include_bytes!("../../../assets/fonts/Inter-700.ttf"),
    include_bytes!("../../../assets/fonts/Inter-800.ttf"),
];

const INTER_400: &[u8] = include_bytes!("../../../assets/fonts/Inter-400.ttf");
const INTER_500: &[u8] = include_bytes!("../../../assets/fonts/Inter-500.ttf");
const INTER_600: &[u8] = include_bytes!("../../../assets/fonts/Inter-600.ttf");
const INTER_700: &[u8] = include_bytes!("../../../assets/fonts/Inter-700.ttf");
const INTER_800: &[u8] = include_bytes!("../../../assets/fonts/Inter-800.ttf");

#[derive(Clone, Copy, Debug)]
pub struct Glyph {
    pub ch: char,
    pub x: f32,
    pub advance: f32,
}

#[derive(Clone, Debug, Default)]
pub struct TextLine {
    pub glyphs: Vec<Glyph>,
    pub width: f32,
    pub baseline: f32,
}

#[derive(Clone, Debug, Default)]
pub struct TextLayout {
    pub lines: Vec<TextLine>,
    pub size: Size,
    pub line_height: f32,
}

/// Rasterized glyph bitmap with its top-left offset relative to the pen/baseline.
#[derive(Clone, Debug, Default)]
pub struct RasterizedGlyph {
    pub width: usize,
    pub height: usize,
    pub left: i32,
    pub top: i32,
    pub bitmap: Vec<u8>,
}

pub struct FontRegistry {
    fonts: [FontArc; 5],
    /// Extra faces registered at runtime (script fallback). Bytes are
    /// `&'static` so the shaper can hold parsed table indices without a
    /// self-referential lifetime dance.
    extra: Vec<&'static [u8]>,
    shapers: std::cell::RefCell<Option<crate::shape::Shapers>>,
    layout_cache: RefCell<HashMap<LayoutKey, TextLayout>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct LayoutKey {
    text: String,
    size: u32,
    weight: u16,
    line_height: Option<u32>,
    letter_spacing: u32,
    max_lines: Option<usize>,
    ellipsis: bool,
    nowrap: bool,
    max_width: Option<u32>,
}

impl LayoutKey {
    fn new(text: &str, style: &TextStyle, max_width: Option<f32>) -> Self {
        Self {
            text: text.to_owned(),
            size: style.size.to_bits(),
            weight: style.weight.number(),
            line_height: style.line_height.map(f32::to_bits),
            letter_spacing: style.letter_spacing.to_bits(),
            max_lines: style.max_lines,
            ellipsis: style.ellipsis,
            nowrap: style.nowrap,
            max_width: max_width.map(f32::to_bits),
        }
    }
}

impl FontRegistry {
    pub fn embedded() -> Self {
        let load = |data: &'static [u8]| {
            FontArc::try_from_slice(data).expect("bundled Inter font must be valid")
        };
        Self {
            fonts: [
                load(INTER_400),
                load(INTER_500),
                load(INTER_600),
                load(INTER_700),
                load(INTER_800),
            ],
            layout_cache: RefCell::new(HashMap::new()),
            extra: Vec::new(),
            shapers: std::cell::RefCell::new(None),
        }
    }

    /// Every font byte slice this registry can shape, in face order: the five
    /// embedded Inter weights, then anything the app registered.
    #[must_use]
    pub fn font_bytes(&self) -> Vec<&'static [u8]> {
        let mut out = crate::INTER_BYTES.to_vec();
        out.extend(self.extra.iter().copied());
        out
    }

    /// Registers another font for script fallback.
    ///
    /// The bytes must live for the process because `rustybuzz` keeps parsed
    /// table indices borrowed from them; that also means an app cannot free a
    /// font it registered, which is the correct trade for `forbid(unsafe_code)`.
    pub fn register_font(&mut self, bytes: &'static [u8]) -> bool {
        if ttf_parser::Face::parse(bytes, 0).is_err() {
            return false;
        }
        self.extra.push(bytes);
        // Built lazily, so the cache must be dropped for the new face to be
        // seen at all.
        *self.shapers.borrow_mut() = None;
        true
    }

    /// Shapers for every registered face, built on first use and reused.
    /// Parsing GSUB/GPOS indices per call would dominate shaping time.
    pub fn shapers(&self) -> std::cell::Ref<'_, Shapers> {
        if self.shapers.borrow().is_none() {
            let built = Shapers::new(self);
            *self.shapers.borrow_mut() = Some(built);
        }
        std::cell::Ref::map(self.shapers.borrow(), |slot| {
            slot.as_ref().expect("shapers were just built")
        })
    }

    pub fn font(&self, weight: Weight) -> &FontArc {
        &self.fonts[weight as usize]
    }

    pub fn rasterize(&self, ch: char, style: &TextStyle) -> RasterizedGlyph {
        let font = self.font(style.weight);
        let glyph = font.glyph_id(ch).with_scale(style.size);
        let Some(outlined) = font.outline_glyph(glyph) else {
            return RasterizedGlyph::default();
        };
        let bounds = outlined.px_bounds();
        let width = bounds.width().ceil() as usize;
        let height = bounds.height().ceil() as usize;
        if width == 0 || height == 0 {
            return RasterizedGlyph::default();
        }
        let mut bitmap = vec![0u8; width * height];
        outlined.draw(|x, y, coverage| {
            let index = y as usize * width + x as usize;
            if let Some(pixel) = bitmap.get_mut(index) {
                *pixel = (coverage.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        });
        RasterizedGlyph {
            width,
            height,
            left: bounds.min.x.floor() as i32,
            top: bounds.min.y.floor() as i32,
            bitmap,
        }
    }

    pub fn advance(&self, ch: char, style: &TextStyle) -> f32 {
        let font = self.font(style.weight);
        let scaled = font.as_scaled(style.size);
        scaled.h_advance(font.glyph_id(ch)) + style.letter_spacing
    }

    fn space_advance(&self, style: &TextStyle) -> f32 {
        self.advance(' ', style)
    }

    fn ascent(&self, style: &TextStyle) -> f32 {
        self.font(style.weight).as_scaled(style.size).ascent()
    }

    /// Breaks text into lines and computes glyph advances.
    pub fn layout(&self, text: &str, style: &TextStyle, max_width: Option<f32>) -> TextLayout {
        let key = LayoutKey::new(text, style, max_width);
        if let Some(layout) = self.layout_cache.borrow().get(&key).cloned() {
            return layout;
        }
        let layout = self.layout_uncached(text, style, max_width);
        let mut cache = self.layout_cache.borrow_mut();
        if cache.len() >= 4096 {
            cache.clear();
        }
        cache.insert(key, layout.clone());
        layout
    }

    fn layout_uncached(&self, text: &str, style: &TextStyle, max_width: Option<f32>) -> TextLayout {
        let line_height = style
            .line_height
            .unwrap_or_else(|| (style.size * 1.32).max(style.size + 2.0));
        let ascent = self.ascent(style);
        let mut lines: Vec<Vec<Glyph>> = Vec::new();

        for paragraph in text.split('\n') {
            let mut paragraph_lines = self.wrap_paragraph(paragraph, style, max_width);
            if paragraph_lines.is_empty() {
                paragraph_lines.push(Vec::new());
            }
            lines.extend(paragraph_lines);
        }

        let max_lines = style.max_lines.unwrap_or(usize::MAX);
        let truncated = lines.len() > max_lines;
        if truncated {
            lines.truncate(max_lines.max(1));
            if style.ellipsis
                && let Some(last) = lines.last_mut()
            {
                let advance = self.advance('…', style);
                let last_glyph = last
                    .last()
                    .map(|glyph| glyph.x + glyph.advance)
                    .unwrap_or(0.0);
                last.push(Glyph {
                    ch: '…',
                    x: last_glyph,
                    advance,
                });
            }
        }

        let mut width: f32 = 0.0;
        let mut built: Vec<TextLine> = Vec::with_capacity(lines.len());
        for (index, mut glyphs) in lines.into_iter().enumerate() {
            let mut x = 0.0;
            for glyph in glyphs.iter_mut() {
                glyph.x = x;
                x += glyph.advance;
            }
            let line_width = x;
            width = width.max(line_width);
            glyphs.shrink_to_fit();
            built.push(TextLine {
                glyphs,
                width: line_width,
                baseline: index as f32 * line_height + ascent,
            });
        }

        TextLayout {
            size: Size::new(width, built.len() as f32 * line_height),
            lines: built,
            line_height,
        }
    }

    fn wrap_paragraph(
        &self,
        paragraph: &str,
        style: &TextStyle,
        max_width: Option<f32>,
    ) -> Vec<Vec<Glyph>> {
        let mut lines: Vec<Vec<Glyph>> = Vec::new();
        let mut current: Vec<Glyph> = Vec::new();
        let mut current_width = 0.0f32;
        let space = self.space_advance(style);
        let wrap = !style.nowrap && max_width.is_some();
        let limit = max_width.unwrap_or(f32::INFINITY);

        for word in paragraph.split_whitespace() {
            let mut word_width = 0.0f32;
            let mut glyphs: Vec<Glyph> = Vec::with_capacity(word.chars().count());
            for ch in word.chars() {
                let advance = self.advance(ch, style);
                glyphs.push(Glyph {
                    ch,
                    x: 0.0,
                    advance,
                });
                word_width += advance;
            }

            let gap = if current.is_empty() { 0.0 } else { space };
            if wrap && !current.is_empty() && current_width + gap + word_width > limit {
                lines.push(std::mem::take(&mut current));
                current_width = 0.0;
            }

            if !current.is_empty() {
                current.push(Glyph {
                    ch: ' ',
                    x: 0.0,
                    advance: space,
                });
                current_width += space;
            }
            current_width += word_width;
            current.extend(glyphs);
        }

        if !current.is_empty() || lines.is_empty() {
            lines.push(current);
        }
        lines
    }
}

impl TextMeasurer for FontRegistry {
    fn measure(&self, text: &str, style: &TextStyle, max_width: Option<f32>) -> MeasuredText {
        let layout = self.layout(text, style, max_width);
        MeasuredText {
            size: layout.size,
            lines: layout.lines.len(),
        }
    }
}
