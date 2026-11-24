//! Prints the measured CPU/GPU difference for every corpus case.
//!
//! Run before touching any tolerance in `tests/parity.rs`: the gates there
//! are derived from these numbers, and the numbers depend on the machine's
//! GPU (here: llvmpipe over Vulkan), so the honest use of this report is to
//! see how far apart two real backends are, not to certify a threshold.
#[path = "../tests/common/mod.rs"]
mod common;
use common::render_cpu;

use gost_render_gpu::parity::{SCENE_SIZE, corpus, diff};
use gost_render_gpu::{GpuContext, render_scene_headless};
use gost_text::FontRegistry;

fn main() {
    let context = match GpuContext::headless() {
        Ok(context) => context,
        Err(error) => {
            eprintln!("no wgpu adapter: {error}");
            std::process::exit(2);
        }
    };
    let fonts = FontRegistry::embedded();
    println!("adapter: {}", context.adapter_name);
    println!("case                  coverage  max8+  mean   max");
    let mut worst_coverage = 0;
    let mut worst_max = 0u8;
    for case in corpus() {
        let cpu = render_cpu(&case.scene, SCENE_SIZE);
        let gpu =
            render_scene_headless(&context, &case.scene, SCENE_SIZE, &fonts).expect("gpu render");
        let d = diff(&cpu, &gpu, SCENE_SIZE);
        println!(
            "{:<20} {:>7}  {:>5}  {:>5.2}  {:>4}",
            case.name, d.coverage_mismatch, d.pixels_over_8, d.mean_channel, d.max_channel
        );
        worst_coverage = worst_coverage.max(d.coverage_mismatch);
        worst_max = worst_max.max(d.max_channel);
    }
    println!("worst coverage mismatch: {worst_coverage} px; worst channel: {worst_max}");
}
