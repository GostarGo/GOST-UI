//! Font shaping: turning characters into positioned glyphs.
//!
//! Before this module the text layer treated a glyph as a character: one
//! `char` in, one advance out, atlas keyed by character. That model cannot
//! express the things this package exists to fix — a ligature is one glyph
//! for several characters, a combining mark is a zero-advance glyph attached
//! to the previous cluster, and RTL text is not even in logical order — so it
//! also silently capped what the caret could mean (see `docs/RENDERING.md`).
//!
//! Units: `rustybuzz` reports advances in **font units** (`units_per_em`,
//! measured 2048 for Inter). Setting `pixels_per_em` on the face was verified
//! not to change the reported numbers, so conversion stays in our hands and
//! matches what `ab_glyph` already produces for plain advances. The parity
//! test in `tests/shaping.rs` pins that: a Latin string shaped must measure
//! what the old per-character path measured, or every existing layout
//! screenshot changes width under the cover of "we added shaping".

use rustybuzz::Face as ShapedFace;

use gost_core::style::{TextStyle, Weight};

use crate::FontRegistry;

/// One positioned glyph.
///
/// `cluster` is a **byte offset** into the string that produced the run — the
/// unit `rustybuzz` uses and the unit that survives reordering. Public text
/// positions (caret, selection) stay char indices at the runtime layer; the
/// conversion happens there and is documented in `gost_runtime::input`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapedGlyph {
    /// Which registered font drew this glyph (fallback, index into faces).
    pub face: usize,
    /// Glyph id inside that face. `0` means the face has no glyph for it.
    pub id: u16,
    /// Byte offset of the cluster this glyph belongs to.
    pub cluster: u32,
    /// Horizontal advance in design units, before scaling to `size`.
    pub advance: i32,
    /// Pen offset from the cluster origin, design units.
    pub x_offset: i32,
    /// Vertical offset for marks and above/below substitutions.
    pub y_offset: i32,
    /// Design units per em of the face that produced it.
    pub units_per_em: u16,
}

impl ShapedGlyph {
    #[must_use]
    pub fn scaled_advance(&self, size: f32) -> f32 {
        self.advance as f32 * size / self.units_per_em as f32
    }

    #[must_use]
    pub fn scaled_x_offset(&self, size: f32) -> f32 {
        self.x_offset as f32 * size / self.units_per_em as f32
    }

    #[must_use]
    pub fn scaled_y_offset(&self, size: f32) -> f32 {
        self.y_offset as f32 * size / self.units_per_em as f32
    }
}

/// Shaper state for one registered face.
///
/// `rustybuzz::Face` parses GSUB/GPOS table indices on construction, so it is
/// not free; it is built once per face per registry and reused. The borrow
/// ties to the `&'static` font bytes the registry embeds, which is what makes
/// caching it possible without an unsafe self-referential struct.
pub struct Shaper {
    face: ShapedFace<'static>,
    bytes: &'static [u8],
    units_per_em: u16,
}

impl Shaper {
    fn new(bytes: &'static [u8]) -> Option<Self> {
        let parsed = ttf_parser::Face::parse(bytes, 0).ok()?;
        let units_per_em = parsed.units_per_em();
        let face = ShapedFace::from_slice(bytes, 0)?;
        Some(Self {
            face,
            bytes,
            units_per_em,
        })
    }

    #[must_use]
    pub fn units_per_em(&self) -> u16 {
        self.units_per_em
    }

    /// Whether this face has a glyph for `ch` at all.
    #[must_use]
    pub fn covers(&self, ch: char) -> bool {
        ttf_parser::Face::parse(self.bytes, 0)
            .map(|face| face.glyph_index(ch).is_some())
            .unwrap_or(false)
    }

    /// The font bytes this shaper was built from, for callers that need to
    /// rasterize the same face through `ab_glyph`.
    #[must_use]
    pub fn bytes(&self) -> &'static [u8] {
        self.bytes
    }

    /// Shapes one run. `face_index` is reported back on every glyph so the
    /// renderer knows which registered font to rasterize from.
    pub fn shape(&self, text: &str, face_index: usize) -> Vec<ShapedGlyph> {
        let units_per_em = self.units_per_em();
        let mut buffer = rustybuzz::UnicodeBuffer::new();
        buffer.push_str(text);
        // Script, language and direction come from the text itself. An app
        // that knows better can override them through `shape_with`, which is
        // what a bidi pass will use once RTL runs are implemented (ADR-026).
        buffer.guess_segment_properties();
        self.shape_into(text, face_index, units_per_em, buffer)
    }

    /// Shapes with features and an explicit direction, for callers that have
    /// already resolved them (bidi runs, OpenType feature toggles).
    pub fn shape_with(
        &self,
        text: &str,
        face_index: usize,
        direction: rustybuzz::Direction,
        features: &[rustybuzz::Feature],
    ) -> Vec<ShapedGlyph> {
        let units_per_em = self.units_per_em();
        let mut buffer = rustybuzz::UnicodeBuffer::new();
        buffer.push_str(text);
        buffer.set_direction(direction);
        buffer.guess_segment_properties();
        // `guess_segment_properties` will not overwrite an explicitly set
        // direction, which is exactly the precedence a bidi run needs.
        let _ = direction;
        self.shape_with_features(text, face_index, units_per_em, buffer, features)
    }

    fn shape_into(
        &self,
        text: &str,
        face_index: usize,
        units_per_em: u16,
        buffer: rustybuzz::UnicodeBuffer,
    ) -> Vec<ShapedGlyph> {
        self.shape_with_features(text, face_index, units_per_em, buffer, &[])
    }

    fn shape_with_features(
        &self,
        _text: &str,
        face_index: usize,
        units_per_em: u16,
        buffer: rustybuzz::UnicodeBuffer,
        features: &[rustybuzz::Feature],
    ) -> Vec<ShapedGlyph> {
        let output = rustybuzz::shape(&self.face, features, buffer);
        output
            .glyph_infos()
            .iter()
            .zip(output.glyph_positions())
            .map(|(info, position)| ShapedGlyph {
                face: face_index,
                id: info.glyph_id as u16,
                cluster: info.cluster,
                advance: position.x_advance,
                x_offset: position.x_offset,
                y_offset: position.y_offset,
                units_per_em,
            })
            .collect()
    }
}

/// The shapers belonging to a registry, built lazily and cached.
pub struct Shapers {
    inner: Vec<Option<Shaper>>,
}

impl Shapers {
    /// Builds one shaper per registered face, in registry order. Faces whose
    /// bytes cannot be parsed are skipped here but stay available to
    /// `ab_glyph`, which uses a different parser: a broken GSUB table must not
    /// remove a font that still rasterizes.
    #[must_use]
    pub fn new(registry: &FontRegistry) -> Self {
        Self {
            inner: registry.font_bytes().into_iter().map(Shaper::new).collect(),
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.inner.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    /// The shaper for one registered face, if it parsed.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&Shaper> {
        self.inner.get(index).and_then(|slot| slot.as_ref())
    }

    /// Shapes `text`, falling back to another registered face for the
    /// clusters the preferred face has no glyph for.
    ///
    /// The unit of work is the *cluster range*, not the glyph: a cluster is
    /// what a substitution consumes, so cutting between two glyphs of one
    /// cluster would tear a ligature or detach a combining mark.
    ///
    /// Known limit, stated rather than hidden: each contiguous fallback group
    /// is reshaped on its own, so kerning across the boundary between the
    /// primary script and the fallback one is lost. Real toolkits do the same
    /// (runs are shaped per font), and it is invisible for text that stays in
    /// one script.
    pub fn shape_fallback(&self, text: &str, style: &TextStyle) -> Vec<ShapedGlyph> {
        let preferred = face_for_weight(style.weight);
        let Some(primary) = self.get(preferred) else {
            // A registry whose primary face cannot be parsed is a build
            // error, not a runtime condition; say so instead of drawing
            // nothing.
            return Vec::new();
        };
        let mut glyphs = primary.shape(text, preferred);
        if glyphs.iter().all(|glyph| glyph.id != 0) {
            return glyphs;
        }
        // `.notdef` is glyph id 0 in every TrueType/CFF font, so this test is
        // font-independent.
        let boundaries = cluster_boundaries(text);
        let mut groups: Vec<(usize, usize)> = Vec::new();
        for offset in cluster_starts_of_missing(text, &glyphs) {
            let start = boundary_before(&boundaries, offset);
            let end = boundary_after(&boundaries, offset, text.len());
            match groups.last_mut() {
                Some((_, previous_end)) if *previous_end == start => *previous_end = end,
                _ => groups.push((start, end)),
            }
        }
        for (start, end) in groups {
            let Some(replacement) = self.shape_with_fallbacks(&text[start..end], preferred, start)
            else {
                // No other face covers it either: keep the primary face's
                // `.notdef`, which draws a box. Silence would be worse.
                continue;
            };
            let from = glyphs
                .iter()
                .position(|glyph| glyph.cluster as usize >= start)
                .unwrap_or(glyphs.len());
            let to = glyphs
                .iter()
                .position(|glyph| glyph.cluster as usize >= end)
                .unwrap_or(glyphs.len());
            glyphs.splice(from..to, replacement);
        }
        glyphs
    }

    /// First face other than `preferred` that draws `text` without any
    /// `.notdef`. `base` shifts reported clusters so callers keep using
    /// offsets into the original string.
    fn shape_with_fallbacks(
        &self,
        text: &str,
        preferred: usize,
        base: usize,
    ) -> Option<Vec<ShapedGlyph>> {
        for candidate in 0..self.inner.len() {
            if candidate == preferred {
                continue;
            }
            let Some(shaper) = self.get(candidate) else {
                continue;
            };
            let mut glyphs = shaper.shape(text, candidate);
            if glyphs.is_empty() {
                continue;
            }
            if glyphs.iter().all(|glyph| glyph.id != 0) {
                for glyph in &mut glyphs {
                    glyph.cluster += base as u32;
                }
                return Some(glyphs);
            }
        }
        None
    }
}

/// Which registered face a weight wants. `gost_core` weights are 400..=800
/// and the registry stores them in that order.
#[must_use]
pub fn face_for_weight(weight: Weight) -> usize {
    usize::from(weight.number().clamp(400, 800).saturating_sub(400) / 100)
}

/// Byte offsets of the clusters whose glyph is `.notdef` (id 0).
fn cluster_starts_of_missing(text: &str, glyphs: &[ShapedGlyph]) -> Vec<usize> {
    let mut seen: Vec<usize> = Vec::new();
    for glyph in glyphs.iter().filter(|glyph| glyph.id == 0) {
        let offset = glyph.cluster as usize;
        // rustybuzz can report one cluster twice when a run is reordered;
        // duplicates would produce overlapping fallback groups.
        if !seen.contains(&offset) && offset <= text.len() {
            seen.push(offset);
        }
    }
    seen
}

/// Byte offsets at which a cluster begins. Today that is one character:
/// grapheme clustering is the same work that moves the caret onto clusters
/// (docs/RENDERING.md §10), and until then this function must not pretend.
fn cluster_boundaries(text: &str) -> Vec<usize> {
    let mut out: Vec<usize> = text.char_indices().map(|(offset, _)| offset).collect();
    if out.is_empty() {
        out.push(0);
    }
    out
}

fn boundary_before(boundaries: &[usize], offset: usize) -> usize {
    boundaries
        .iter()
        .rposition(|boundary| *boundary <= offset)
        .map_or(0, |index| boundaries[index])
}

fn boundary_after(boundaries: &[usize], offset: usize, end_of_text: usize) -> usize {
    boundaries
        .iter()
        .find(|boundary| **boundary > offset)
        .copied()
        .unwrap_or(end_of_text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weight_maps_to_registered_face() {
        // The registry stores Inter 400..800 in that order; an out-of-range
        // weight must clamp rather than index past the array.
        assert_eq!(face_for_weight(Weight::Regular), 0);
        assert_eq!(face_for_weight(Weight::Medium), 1);
        assert_eq!(face_for_weight(Weight::Semibold), 2);
        assert_eq!(face_for_weight(Weight::Bold), 3);
        assert_eq!(face_for_weight(Weight::Extrabold), 4);
    }

    #[test]
    fn cluster_boundaries_are_utf8_offsets() {
        let text = "абв";
        assert_eq!(cluster_boundaries(text), vec![0, 2, 4]);
        assert_eq!(boundary_before(&cluster_boundaries(text), 4), 4);
        assert_eq!(boundary_after(&cluster_boundaries(text), 2, text.len()), 4);
        assert_eq!(boundary_after(&cluster_boundaries(text), 4, text.len()), 6);
    }

    #[test]
    fn missing_clusters_are_deduplicated() {
        let text = "a\u{0301}";
        let glyphs = vec![
            ShapedGlyph {
                face: 0,
                id: 0,
                cluster: 0,
                advance: 0,
                x_offset: 0,
                y_offset: 0,
                units_per_em: 1000,
            },
            ShapedGlyph {
                face: 0,
                id: 0,
                cluster: 0,
                advance: 0,
                x_offset: 0,
                y_offset: 0,
                units_per_em: 1000,
            },
        ];
        assert_eq!(cluster_starts_of_missing(text, &glyphs), vec![0]);
    }

    #[test]
    fn scaled_units_match_the_font_size() {
        // upm 2048 with advance 1024 is exactly half the em: at 14 px that is
        // 7 px. If the unit conversion ever drifts, this is where it shows.
        let glyph = ShapedGlyph {
            face: 0,
            id: 5,
            cluster: 0,
            advance: 1024,
            x_offset: 0,
            y_offset: 0,
            units_per_em: 2048,
        };
        assert_eq!(glyph.scaled_advance(14.0), 7.0);
    }
}
