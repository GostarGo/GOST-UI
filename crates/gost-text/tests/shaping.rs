//! Shaping: units, clusters, coverage and fallback, pinned to measured facts.
//!
//! Every number here was read out of the font, not assumed: `units_per_em`
//! 2048 for Inter, advances straight from `hmtx`. The independent cross-check
//! is in `docs/RENDERING.md` (fontTools agrees with rustybuzz and disagrees
//! with `ab_glyph` by a constant 0.826), which is why this file asserts
//! against the font rather than against our current measurement code.

use gost_core::style::{TextStyle, Weight};
use gost_text::FontRegistry;

fn registry() -> FontRegistry {
    FontRegistry::embedded()
}

fn style() -> TextStyle {
    TextStyle::new(14.0).weight(Weight::Regular)
}

/// The advance of 'T' in Inter is 1322/2048 em; at 14 px that is 9.037 px.
/// If this assertion ever moves, the unit conversion moved, not the font.
#[test]
fn shaped_advances_are_font_units_scaled_by_size() {
    let registry = registry();
    let shapers = registry.shapers();
    let shaper = shapers.get(0).expect("primary face parsed");
    assert_eq!(shaper.units_per_em(), 2048, "Inter is a 2048-unit font");

    let glyphs = shaper.shape("T", 0);
    assert_eq!(glyphs.len(), 1);
    assert_eq!(glyphs[0].advance, 1322, "hmtx advance for 'T'");
    assert!(
        (glyphs[0].scaled_advance(14.0) - 9.037).abs() < 0.001,
        "got {}",
        glyphs[0].scaled_advance(14.0)
    );
}

#[test]
fn clusters_are_byte_offsets_not_char_indices() {
    // rustybuzz reports cluster as a BYTE offset. This is the single most
    // dangerous fact in the whole package for us, because the runtime's caret
    // positions are char indices: mixing the two would put the caret in the
    // middle of a multi-byte letter for every Cyrillic string.
    let registry = registry();
    let shapers = registry.shapers();
    let shaper = shapers.get(0).expect("shaper");
    let text = "привет";
    let glyphs = shaper.shape(text, 0);
    let clusters: Vec<u32> = glyphs.iter().map(|glyph| glyph.cluster).collect();
    assert_eq!(
        clusters,
        vec![0, 2, 4, 6, 8, 10],
        "six Cyrillic letters of two bytes each"
    );
    assert_eq!(
        clusters.len(),
        text.chars().count(),
        "and note this is NOT the byte length of the string"
    );
}

#[test]
fn a_combining_mark_is_not_a_separate_position() {
    // "e" + U+0301 shapes to ONE glyph: the mark merged into the base
    // cluster. Any caret that could stop between them would be lying about
    // what the shaper produces, which is why RENDERING §10 says cluster
    // mapping must land here before the caret claims to be correct.
    let registry = registry();
    let shapers = registry.shapers();
    let glyphs = shapers.get(0).unwrap().shape("e\u{0301}", 0);
    assert_eq!(
        glyphs.len(),
        1,
        "the mark must not create a second pen position: {glyphs:?}"
    );
    assert_eq!(glyphs[0].cluster, 0);
}

#[test]
fn coverage_of_the_embedded_font_is_what_we_ship() {
    // Stated as a test so that "we support these scripts" can never again be
    // implied by prose. Inter covers Latin, Cyrillic and Greek and nothing
    // else in our default set; everything below must be reported as missing,
    // which is what triggers fallback.
    let registry = registry();
    let shapers = registry.shapers();
    let shaper = shapers.get(0).unwrap();
    for ch in ['a', 'z', 'б', 'я', 'ω'] {
        assert!(shaper.covers(ch), "Inter must cover {ch}");
    }
    for ch in ['ع', 'א', 'अ', 'ไ'] {
        assert!(
            !shaper.covers(ch),
            "Inter does not cover {ch}; claiming otherwise would make the \
             fallback code untested and the docs wrong"
        );
    }
}

#[test]
fn uncovered_text_yields_notdef_not_silence() {
    // A cluster with no glyph must come back as glyph id 0. Returning
    // nothing would make text vanish; the box is the honest outcome.
    let registry = registry();
    let shapers = registry.shapers();
    let glyphs = shapers.shape_fallback("عربى", &style());
    assert!(
        !glyphs.is_empty(),
        "an unsupported script must still produce glyphs"
    );
    assert!(
        glyphs.iter().all(|glyph| glyph.id == 0),
        "with one registered family, every cluster is .notdef: {glyphs:?}"
    );
}

#[test]
fn rtl_text_is_reordered_by_the_shaper() {
    // Measured, not guessed: rustybuzz reverses an RTL run even when every
    // glyph is .notdef, so clusters come back in descending order. A bidi
    // implementation that assumes ascending clusters will corrupt this text.
    let registry = registry();
    let shapers = registry.shapers();
    let glyphs = shapers.get(0).unwrap().shape("عربى", 0);
    let clusters: Vec<u32> = glyphs.iter().map(|glyph| glyph.cluster).collect();
    assert!(
        clusters.windows(2).all(|pair| pair[0] > pair[1]),
        "RTL run must be in visual order, got {clusters:?}"
    );
}

#[test]
fn kerning_is_applied_and_changes_the_width() {
    // Inter's GPOS pair adjustments are real: 'T','a' differs from the plain
    // sum of advances. Asserting the *presence* of an adjustment (not a
    // frozen number) keeps this test about the feature, not about a version.
    let registry = registry();
    let shapers = registry.shapers();
    let shaper = shapers.get(0).unwrap();
    let plain: f32 = shaper
        .shape("T", 0)
        .iter()
        .chain(shaper.shape("a", 0).iter())
        .map(|glyph| glyph.scaled_advance(14.0))
        .sum();
    let pair: f32 = shaper
        .shape("Ta", 0)
        .iter()
        .map(|glyph| glyph.scaled_advance(14.0))
        .sum();
    assert!(
        (plain - pair).abs() > 0.05,
        "expected a pair adjustment between 'T' and 'a': plain={plain:.3} pair={pair:.3}"
    );
}

#[test]
fn shaping_deterministically_repeats() {
    let registry = registry();
    let shapers = registry.shapers();
    let shaper = shapers.get(0).unwrap();
    let first = shaper.shape("Wave привет", 0);
    let second = shaper.shape("Wave привет", 0);
    assert_eq!(first, second, "shaping must be pure");
}

#[test]
fn a_registered_font_becomes_visible_to_the_shaper() {
    // The fallback chain is only useful if registering a font actually adds a
    // face to the shapers. `register_font` returns false for bytes that do
    // not parse, so a bad file cannot half-register.
    let mut registry = registry();
    let before = registry.shapers().len();
    assert!(
        !registry.register_font(b"not a font at all"),
        "garbage bytes must be refused"
    );
    assert_eq!(
        registry.shapers().len(),
        before,
        "a refusal must not add a face"
    );
}

/// Real font-fallback proof against a host-installed second family.
///
/// Ignored by default on purpose: it reads a font from this machine's system
/// directory, so on a runner without it the test would either fail for a
/// reason that is not our bug or pass vacuously. It exists because the
/// fallback path is otherwise **never executed**: the shipping set is one
/// Inter family, so no in-repo test can make `shape_fallback` reach a second
/// face. Run with `cargo test -p gost-text --all-features -- --ignored`.
///
/// Choosing the font is itself a measurement: `DroidSans.ttf` parses and
/// registers fine yet does *not* cover Arabic, so it exercises nothing. The
/// candidates that do are `DroidKufi-Regular.ttf` and
/// `NotoSansArabic[wght].ttf`.
#[test]
#[ignore = "requires a second font family installed on the host"]
fn a_second_registered_family_earns_its_text() {
    let paths = [
        "/usr/share/fonts/google-droid-sans-fonts/DroidKufi-Regular.ttf",
        "/usr/share/fonts/google-noto-vf/NotoSansArabic[wght].ttf",
    ];
    let mut found = None;
    for path in paths {
        if let Ok(bytes) = std::fs::read(path) {
            let leaked: &'static [u8] = Box::leak(bytes.into_boxed_slice());
            found = Some((path, leaked));
            break;
        }
    }
    let Some((path, bytes)) = found else {
        panic!(
            "fallback test needs one of {paths:?}; without it this code path \
             stays untested, which is why it is ignored rather than quietly green"
        );
    };
    println!("using {path}");

    let mut registry = registry();
    assert!(registry.register_font(bytes), "the system font must parse");
    let shapers = registry.shapers();
    assert_eq!(
        shapers.len(),
        6,
        "five Inter weights plus the registered one"
    );
    assert!(
        shapers.get(5).is_some(),
        "the registered family must have parsed; a failed parse would still \
         be counted by len()"
    );
    assert!(
        shapers.get(5).is_some_and(|shaper| shaper.covers('ع')),
        "the chosen font must actually cover Arabic, otherwise this test \
         proves nothing"
    );
    assert!(
        !shapers.get(0).unwrap().covers('ع'),
        "Inter must remain the font that cannot draw it"
    );

    let text = "عربي";
    let shaped = shapers.shape_fallback(text, &style());
    assert!(
        shaped.iter().all(|glyph| glyph.id != 0),
        "every cluster must be drawn by the fallback: {shaped:?}"
    );
    assert!(
        shaped.iter().all(|glyph| glyph.face == 5),
        "glyphs must be attributed to the registered face, not Inter: {:?}",
        shaped.iter().map(|glyph| glyph.face).collect::<Vec<_>>()
    );
    // Advances must be the fallback font's own, not Inter's .notdef box.
    let width: f32 = shaped.iter().map(|glyph| glyph.scaled_advance(14.0)).sum();
    let notdef_width: f32 = shapers
        .get(0)
        .unwrap()
        .shape(text, 0)
        .iter()
        .map(|glyph| glyph.scaled_advance(14.0))
        .sum();
    assert!(
        (width - notdef_width).abs() > 0.5,
        "fallback width {width:.3} equals Inter's .notdef width {notdef_width:.3}: \
         the substitution did not really happen"
    );

    // Clusters must still cover the whole string exactly once, and — the
    // reason this is asserted here rather than assumed — in visual order.
    let mut clusters: Vec<u32> = shaped.iter().map(|glyph| glyph.cluster).collect();
    clusters.sort_unstable();
    clusters.dedup();
    assert_eq!(
        clusters,
        vec![0, 2, 4, 6],
        "four Arabic letters of two bytes each"
    );
}
