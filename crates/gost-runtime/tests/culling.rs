//! Culling must change how much work a frame does, never what it looks like.
//!
//! Two different localized updates are compared against a forced full repaint,
//! byte for byte. The distinction between them is the whole point of measuring:
//!
//! * a **paint-only** change (`selected` on one row: border and shadow appear,
//!   geometry does not move) — here damage is small and culling removes real
//!   work;
//! * a **geometry-changing** change (one glyph in the headline makes it wider,
//!   every following sibling moves) — here the damage legitimately covers most
//!   of the screen, and culling buys nothing.
//!
//! Reporting only the first case would make culling look better than it is.

use gost_core::{Element, Shadow, Size, Style, Theme};
use gost_runtime::UiRuntime;
use gost_widgets::{Button, Column, ListRow, Row, Text, TextField, Widget};

const WIDTH: usize = 393;

fn viewport() -> Size {
    Size::new(WIDTH as f32, 852.0)
}

/// One screen, two independent knobs: `headline` controls text width (so
/// changing it reflows everything below), `highlight` only toggles a row's
/// border and shadow (so changing it moves nothing).
///
/// The screen is loaded with the primitives whose bounds are easiest to get
/// wrong: blurred shadows, strokes wider than the rect, clipped multi-line
/// text. `Card` has no shadow prop yet, so the shadowed box is built from
/// `Style` directly.
fn screen(headline: &str, highlight: bool) -> Element {
    let theme = Theme::dark();
    let content = Column::new().child(Text::new(headline).size(24.0));
    let shadowed = Element::new("card")
        .style(
            Style::column()
                .padding(16.0)
                .radius(18.0)
                .background(theme.colors.widget)
                .shadow(Shadow::new(0.0, 8.0, 28.0, theme.colors.accent)),
        )
        .child(content.build(&theme));
    Column::new()
        .gap(10.0)
        .padding(16.0)
        .child(shadowed)
        .child(
            Row::new()
                .gap(8.0)
                .child(Button::primary("Сохранить").on_click(|| {})),
        )
        .child(TextField::new("email").value("user@example.com"))
        .child(
            ListRow::new("Основная")
                .subtitle("Ежедневные задачи")
                .selected(highlight),
        )
        .child(ListRow::new("Архив").subtitle("Прошлое"))
        .child(ListRow::new("Черновики").subtitle("Не дописано"))
        .build(&theme)
}

fn pixels(runtime: &UiRuntime) -> Vec<u8> {
    runtime.rgba().to_vec()
}

/// Full repaint of `variant` after showing `base`, then the localized path.
fn pair(base: Element, variant: Element) -> (Vec<u8>, Vec<u8>, gost_core::FrameStats) {
    let mut reference = UiRuntime::new(viewport(), Theme::dark());
    reference.prepare(base.clone()).expect("base");
    reference.paint_cpu().expect("base paint");
    reference.prepare(variant.clone()).expect("variant");
    reference.repaint().expect("full repaint");

    let mut subject = UiRuntime::new(viewport(), Theme::dark());
    subject.prepare(base).expect("base");
    subject.paint_cpu().expect("base paint");
    subject.prepare(variant).expect("variant");
    subject.paint_cpu().expect("partial paint");

    (pixels(&reference), pixels(&subject), subject.stats())
}

/// How two frames differ, summarized. Never dump raw pixels into an assert
/// message: this buffer alone is 1.3 MB of noise that hides the answer.
fn diff_summary(expected: &[u8], got: &[u8]) -> String {
    let mut differing = 0usize;
    let mut worst = 0u32;
    let mut sample = Vec::new();
    for (index, (a, b)) in expected.chunks(4).zip(got.chunks(4)).enumerate() {
        if a != b {
            differing += 1;
            let delta = a
                .iter()
                .zip(b)
                .map(|(x, y)| x.abs_diff(*y) as u32)
                .max()
                .unwrap_or(0);
            worst = worst.max(delta);
            if sample.len() < 6 {
                sample.push((index % WIDTH, index / WIDTH, a, b));
            }
        }
    }
    let xs: Vec<usize> = (0..expected.len() / 4)
        .filter(|i| expected[i * 4..i * 4 + 4] != got[i * 4..i * 4 + 4])
        .map(|i| i % WIDTH)
        .collect();
    let ys: Vec<usize> = (0..expected.len() / 4)
        .filter(|i| expected[i * 4..i * 4 + 4] != got[i * 4..i * 4 + 4])
        .map(|i| i / WIDTH)
        .collect();
    let mut out = format!(
        "{differing} differing pixels, max channel delta {worst}, bbox x {}..{} y {}..{}",
        xs.first().copied().unwrap_or(0),
        xs.last().copied().unwrap_or(0),
        ys.first().copied().unwrap_or(0),
        ys.last().copied().unwrap_or(0)
    );
    for (x, y, a, b) in sample {
        out.push_str(&format!("\n    ({x},{y}) expected {a:?} got {b:?}"));
    }
    out
}

/// A2c: selecting a row adds a shadow and a border, so the display list grows
/// by two primitives. With keyed per-node damage that is a small rectangle;
/// the old positional comparison turned *any* length change into `Damage::Full`.
#[test]
fn state_change_that_adds_primitives_stays_local() {
    let (expected, got, stats) = pair(screen("Заголовок", false), screen("Заголовок", true));
    let viewport_area = WIDTH * 852;
    assert!(
        !stats.full_damage,
        "damage went full because two primitives were added: {stats}"
    );
    assert!(
        stats.damage_area < viewport_area as f32 * 0.25,
        "damage covered {:.0}% of the screen for one row: {stats}",
        100.0 * stats.damage_area / viewport_area as f32
    );
    assert!(
        stats.primitives_painted < stats.primitives_built,
        "culling is useless while damage is full: painted {} of {}",
        stats.primitives_painted,
        stats.primitives_built
    );
    // Masked repaints differ from a full one by ±1 level on antialiased edges
    // where the hard mask boundary cuts through a soft primitive (ADR-014).
    // Anything above 2 would mean real artifacts, not edge quantization.
    let delta = max_channel_delta(&expected, &got);
    assert!(
        delta <= 2,
        "a shape-changing update left artifacts beyond the AA tolerance \
         (max channel delta {delta}):\n{}",
        diff_summary(&expected, &got)
    );
}

/// A2c also covers removal: pixels the removed primitive used to cover must be
/// erased, which only works if its *previous* bounds are part of the damage.
#[test]
fn removing_a_decoration_erases_its_pixels() {
    let (expected, got, stats) = pair(screen("Заголовок", true), screen("Заголовок", false));
    assert!(
        !stats.full_damage,
        "removing a shadow must also be local: {stats}"
    );
    assert!(
        expected == got,
        "a removed decoration left ghosts behind:\n{}",
        diff_summary(&expected, &got)
    );
}

#[test]
fn same_shape_update_culls_and_matches_full_repaint() {
    // Only text differs, one glyph swapped for another of equal width, so the
    // scene keeps 18 primitives and the damage stays a small rect.
    let (expected, got, stats) = pair(screen("Заголовоk", false), screen("Заголовок", false));
    assert!(
        !stats.full_damage && stats.primitives_built > 10,
        "this pair must produce a small, non-trivial scene: {stats}"
    );
    assert!(
        !stats.full_damage,
        "a same-shape text swap must not fall back to full damage: {stats}"
    );
    assert!(
        stats.primitives_painted < stats.primitives_built,
        "culling skipped nothing although damage was small: {stats}"
    );
    assert!(
        expected == got,
        "a culled same-shape frame differs from a full repaint:\n{}",
        diff_summary(&expected, &got)
    );
}

/// The honest counterpart case: when the update reflows the column, almost
/// everything intersects the damage. Correctness is what is asserted here;
/// how much got culled is reported, because demanding a specific number would
/// freeze today's behavior rather than the invariant.
/// Largest per-channel difference between two frames.
fn max_channel_delta(expected: &[u8], got: &[u8]) -> usize {
    expected
        .chunks(4)
        .zip(got.chunks(4))
        .map(|(a, b)| {
            a.iter()
                .zip(b)
                .map(|(x, y)| x.abs_diff(*y) as usize)
                .max()
                .unwrap_or(0)
        })
        .max()
        .unwrap_or(0)
}

#[test]
fn reflowing_update_stays_within_aa_tolerance() {
    // The headline grows by one glyph, so everything below moves and damage
    // covers most of the column. A masked repaint keeps antialiased edges
    // within ±1 level of a full one (hard mask edge vs soft primitive edge);
    // ADR-014 accepted a delta of 2 for exactly that reason, so anything above
    // 2 is a real artifact and at most 2 is the documented cost of partial
    // redraw. Written down here rather than left as tribal knowledge.
    let (expected, got, stats) = pair(screen("Заголовок", false), screen("Заголовок!", false));
    let delta = max_channel_delta(&expected, &got);
    assert!(
        delta <= 2,
        "reflowing update diverged beyond the AA tolerance: max channel delta \
         {delta}, stats: {stats}\n{}",
        diff_summary(&expected, &got)
    );
    assert!(
        stats.primitives_painted <= stats.primitives_built,
        "painted more primitives than the scene has: {stats}"
    );
}

#[test]
fn repeated_localized_updates_do_not_accumulate_artifacts() {
    // Damage is computed against the previous scene; if a frame ever forgot to
    // restore the mask, errors would drift across frames instead of being
    // visible in one.
    let mut drifting = UiRuntime::new(viewport(), Theme::dark());
    drifting.prepare(screen("Заголовок", false)).expect("base");
    drifting.paint_cpu().expect("paint");
    for index in 0..8 {
        drifting
            .prepare(screen("Заголовок", index % 2 == 0))
            .expect("update");
        drifting.paint_cpu().expect("paint");
    }
    let after_updates = pixels(&drifting);

    // The loop's last frame is index 7, so `7 % 2 == 0` is false, and the
    // reference has to be that same state. Comparing against the highlighted
    // variant instead reports the selected row's own shadow as a 3440-pixel
    // "regression" — which is precisely what this test did before this line.
    let last_highlight = 7 % 2 == 0;
    let mut clean = UiRuntime::new(viewport(), Theme::dark());
    clean
        .prepare(screen("Заголовок", last_highlight))
        .expect("single");
    clean.paint_cpu().expect("paint");
    clean.repaint().expect("full");
    assert!(
        after_updates == pixels(&clean),
        "drift across localized frames:\n{}",
        diff_summary(&pixels(&clean), &after_updates)
    );
}
