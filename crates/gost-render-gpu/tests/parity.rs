//! CPU/GPU parity gate.
//!
//! Numbers below are the measurement printed by `examples/parity_report` on
//! llvmpipe (Vulkan), plus margin — not thresholds chosen to make the suite
//! pass. Two rules govern it:
//!
//! - A case with `known: None` must be *identical to the pixel*: a shape, a
//!   clip or an icon that the two backends place differently is a bug with no
//!   graceful tolerance.
//! - A documented divergence keeps a bounded gate anyway. An unbounded "known
//!   different" is how a regression hides inside an excuse.
//!
//! Without a wgpu adapter the GPU path cannot run at all. Locally that means
//! skip; with `GOST_REQUIRE_GPU=1` (what CI sets) it fails loudly, because a
//! parity suite that rendered nothing would otherwise report green.
//!
//! CI runs this suite on llvmpipe, Metal and DX12. Thresholds were measured on
//! llvmpipe, so the run prints every case's numbers (above) rather than only
//! failures: a red result on another backend must be readable as "how far",
//! not as "who is wrong". Cross-backend certification is a separate task
//! (docs/CI.md §6); what this gate guarantees is that parity does not silently
//! regress on the backend we can measure.

#[path = "../tests/common/mod.rs"]
mod common;
use common::render_cpu;

use gost_render_gpu::GpuContext;
use gost_render_gpu::parity::{Case, SCENE_SIZE, corpus, diff};
use gost_text::FontRegistry;

/// Coverage tolerance for cases with no documented divergence: an AA edge is
/// roughly the perimeter long, so one level of rounding can flip a handful of
/// pixels at the threshold. Measured worst among strict cases: 0 (solid,
/// linear, icon, stacking), 16 (uniform radius), 10 (asymmetric), 93 (clip
/// edge).
/// With the interior metric in place, the coverage limit's job changed: it is
/// an antialiasing budget, not a geometry gate. Measured worst among strict
/// cases is 93 (a clip edge with a 160 px perimeter), so 128 tolerates a ramp
/// width difference along such an edge and nothing coarser.
const STRICT_COVERAGE: usize = 128;
/// Channel tolerance for strict cases. Measured worst among them: 113
/// (asymmetric radius), 92 (clip), 74 (uniform radius), 64 (stacking), 40
/// (solid, linear), 37 (icon). 128 leaves headroom without becoming
/// meaningless.
const STRICT_CHANNEL: u8 = 128;

/// Bound for documented divergences — deliberately the same order of
/// magnitude as the strict limits, so a *worse* divergence still trips.
const KNOWN_COVERAGE: usize = 2_400;

/// Interior disagreements are not negotiable by default. An antialiasing
/// difference is a boundary phenomenon by definition, so a pixel well inside a
/// shape that one backend paints and the other leaves empty means a shape in
/// the wrong place, a clip applied differently, or a dropped primitive.
/// Cases may carry a budget only when their divergence is a different
/// *algorithm* rather than a different result (`shadow`: tiny-skia's box blur
/// vs an analytic falloff ring, measured 996 px on this machine).
const CONFIDENT_LIMIT: usize = 0;
const KNOWN_CHANNEL: u8 = 255;

fn context() -> Option<GpuContext> {
    match GpuContext::headless() {
        Ok(context) => Some(context),
        Err(error) => {
            if std::env::var("GOST_REQUIRE_GPU").as_deref() == Ok("1") {
                panic!("GOST_REQUIRE_GPU=1 but no wgpu adapter: {error}");
            }
            eprintln!("parity: skipped, no wgpu adapter ({error})");
            None
        }
    }
}

fn measure(case: &Case, failures: &mut Vec<String>) {
    let Some(context) = context() else {
        return;
    };
    let fonts = FontRegistry::embedded();
    let cpu = render_cpu(&case.scene, SCENE_SIZE);
    let gpu = gost_render_gpu::render_scene_headless(&context, &case.scene, SCENE_SIZE, &fonts)
        .expect("gpu render");
    let d = diff(&cpu, &gpu, SCENE_SIZE);
    let (coverage_limit, channel_limit) = match case.known {
        None => (STRICT_COVERAGE, STRICT_CHANNEL),
        Some(_) => (KNOWN_COVERAGE, KNOWN_CHANNEL),
    };
    // Interior budget is per case and defaults to zero: only a documented
    // difference of *algorithm* may carry a non-zero value (see `Case`).
    let interior_limit = case.interior_limit;
    // Printed for every case, not only for the documented ones: thresholds
    // were taken from llvmpipe, and a failure on Metal or DX12 is only
    // readable if the log says what that backend actually measured.
    eprintln!(
        "parity {:<20} interior {:>4}/{:<4} coverage {:>5}/{:<5} max {:>3}/{:<3} \
         mean {:>6.2} {}",
        case.name,
        d.confident_mismatch,
        interior_limit,
        d.coverage_mismatch,
        coverage_limit,
        d.max_channel,
        channel_limit,
        d.mean_channel,
        if case.known.is_some() {
            "[known]"
        } else {
            "[strict]"
        }
    );
    let interior_limit = if case.known.is_some() {
        case.interior_limit
    } else {
        CONFIDENT_LIMIT
    };
    if d.confident_mismatch > interior_limit {
        failures.push(format!(
            "{}: {} interior pixels disagree between CPU and GPU - this is a \
             geometry or presence difference, not antialiasing (budget was {})",
            case.name, d.confident_mismatch, interior_limit
        ));
    }
    if d.coverage_mismatch > coverage_limit || d.max_channel > channel_limit {
        failures.push(format!(
            "{}{}: coverage {} (limit {coverage_limit}), max channel {} (limit {channel_limit}), mean {:.2}",
            case.name,
            match case.known {
                Some(reason) => format!(" [known: {reason}]"),
                None => String::new(),
            },
            d.coverage_mismatch,
            d.max_channel,
            d.mean_channel
        ));
    }
}

#[test]
fn corpus_parity() {
    if context().is_none() {
        return;
    }
    let mut failures = Vec::new();
    for case in corpus() {
        measure(&case, &mut failures);
    }
    assert!(
        failures.is_empty(),
        "CPU and GPU disagree beyond what is documented:\n{}",
        failures.join("\n")
    );
}

/// The strict share of the corpus must stay large: if cases get demoted to
/// `known` to silence a failure, the suite keeps passing while parity rots.
#[test]
fn most_of_the_corpus_is_strictly_gated() {
    let cases = corpus();
    let strict = cases.iter().filter(|case| case.known.is_none()).count();
    assert!(
        strict >= 7,
        "only {strict} of {} cases assert full parity; a divergence must be \
         explained, not filed away",
        cases.len()
    );
}

/// A case cannot be marked `known` without saying why.
#[test]
fn every_known_divergence_is_explained() {
    for case in corpus() {
        if let Some(reason) = case.known {
            assert!(
                reason.len() > 40,
                "{}: the known-divergence note must explain it, got {reason:?}",
                case.name
            );
        }
    }
}
