//! Reproduction for the text-metric discrepancy recorded in ADR-026.
//!
//! Prints, for several font sizes, the advance our measurement layer reports
//! (`FontRegistry::advance`, which is `ab_glyph`) against the advance the
//! shaper reports (which equals `hmtx`, and equals what `fontTools` prints
//! for the same file). The ratio is a constant, so it is a scale/units
//! mismatch, not per-glyph hinting.
//!
//! ```text
//! cargo run --release -p gost-text --example scalecheck
//! ```
use gost_core::style::{TextStyle, Weight};
use gost_text::FontRegistry;

fn main() {
    let registry = FontRegistry::embedded();
    let shapers = registry.shapers();
    println!("size  ab_glyph  hmtx/shaped  ratio");
    let mut ratios = Vec::new();
    for size in [10.0f32, 12.0, 14.0, 16.94, 20.0] {
        let style = TextStyle::new(size).weight(Weight::Regular);
        for ch in ['T', 'm', 'и'] {
            let ab = registry.advance(ch, &style);
            let true_adv =
                shapers.get(0).unwrap().shape(&ch.to_string(), 0)[0].scaled_advance(size);
            let ratio = ab / true_adv;
            let flag = if (0.99..=1.01).contains(&ratio) {
                ""
            } else {
                "  <- mismatch"
            };
            println!("{size:>4}  {ch}  {ab:.3}  {true_adv:.3}  {ratio:.4}{flag}");
            ratios.push(ratio);
        }
    }
    let lo = ratios.iter().copied().fold(f32::MAX, f32::min);
    let hi = ratios.iter().copied().fold(f32::MIN, f32::max);
    let verdict = if hi - lo < 0.001 {
        "constant, so this is a units/scale mismatch"
    } else {
        "varies, so per-glyph effects are involved"
    };
    println!("ratio spread across sizes and glyphs: {lo:.5}..{hi:.5} — {verdict}");
}
