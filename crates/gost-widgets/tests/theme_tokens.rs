//! The widget catalog must speak the theme's language.
//!
//! Measured before this gate: `theme.spacing` and `theme.typography` were used
//! **zero** times in the whole catalog, and `theme.radii` twice. Every gap,
//! font size and corner was a literal, so a skin could change colours and
//! nothing else — radii and type were frozen into the widgets.
//!
//! Two assertions, deliberately different:
//!
//! 1. **A value that has a token must use it.** Writing `.radius(8.0)` when
//!    `theme.radii.sm` is 8.0 is the regression this catches.
//! 2. **The token usage must not drop below today's count.** The first rule
//!    alone would pass forever if someone replaced every token with a *new*
//!    literal that the scale does not contain — which is exactly how the
//!    catalog got into this state.
//!
//! Values with **no** token are left alone on purpose and are not flagged:
//! snapping them to the current scale would silently restyle every control.
//! That is a design decision (see ROADMAP), not a mechanical edit.

use std::fs;
use std::path::Path;

/// Values that exist in the theme's scales, mapped to the token that owns them.
const TOKENED_TYPE: &[&str] = &["10.0", "13.0", "15.0", "20.0", "26.0"];
const TOKENED_RADIUS: &[&str] = &["8.0", "12.0", "18.0", "24.0", "999.0"];
const TOKENED_SPACE: &[&str] = &["4.0", "8.0", "12.0", "16.0", "24.0", "32.0"];

/// Counts literals of a given shape that match a token value.
fn hardcoded(source: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (pattern, values, label) in [
        ("TextStyle::new(", TOKENED_TYPE, "type size"),
        (".radius(", TOKENED_RADIUS, "radius"),
        (".gap(", TOKENED_SPACE, "gap"),
    ] {
        for value in values {
            let literal = format!("{pattern}{value})");
            if source.contains(&literal) {
                found.push(format!("{label} {value}: {literal}"));
            }
        }
    }
    found
}

fn catalog_sources() -> Vec<(String, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut out = Vec::new();
    for entry in fs::read_dir(&dir).expect("catalog sources") {
        let path = entry.expect("dir entry").path();
        if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            out.push((name, fs::read_to_string(&path).expect("read source")));
        }
    }
    assert!(
        !out.is_empty(),
        "no sources found: the gate would be vacuous"
    );
    out
}

#[test]
fn no_widget_hardcodes_a_value_the_theme_owns() {
    let mut offenders = Vec::new();
    for (name, source) in catalog_sources() {
        for hit in hardcoded(&source) {
            offenders.push(format!("{name}: {hit}"));
        }
    }
    assert!(
        offenders.is_empty(),
        "these values have theme tokens; use them instead of literals:\n{}",
        offenders.join("\n")
    );
}

#[test]
fn the_detector_actually_detects() {
    // Non-vacuity, checked rather than assumed: the detector must flag a
    // literal that the rules forbid. A gate that cannot fail is the thing
    // this whole file exists to prevent.
    let synthetic = "let a = TextStyle::new(13.0); let b = x.radius(8.0); let c = y.gap(16.0);";
    let hits = hardcoded(synthetic);
    assert_eq!(
        hits.len(),
        3,
        "the detector missed a known violation, it would pass anything: {hits:?}"
    );
    // And a value with no token stays untouched.
    assert!(
        hardcoded("let a = TextStyle::new(13.5);").is_empty(),
        "13.5 has no token, so it must not be flagged"
    );
}

#[test]
fn the_catalog_keeps_using_the_tokens() {
    // Floors, not exact numbers: adding a widget may raise them, removing the
    // token usage is what this catches.
    let sources = catalog_sources();
    let total = |needle: &str| -> usize {
        sources
            .iter()
            .map(|(_, text)| text.matches(needle).count())
            .sum()
    };
    let spacing = total("theme.spacing.");
    let typography = total("theme.typography.");
    let radii = total("theme.radii.");
    assert!(
        spacing >= 5,
        "spacing tokens dropped to {spacing}: the catalog went back to literals"
    );
    assert!(
        typography >= 8,
        "typography tokens dropped to {typography}: the catalog went back to literals"
    );
    assert!(
        radii >= 10,
        "radius tokens dropped to {radii}: the catalog went back to literals"
    );
}
