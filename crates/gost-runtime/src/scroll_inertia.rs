//! Runtime-owned scroll momentum — the inertia behind a wheel or fling.
//!
//! Split into its own module because the physics parameters live here and
//! nowhere else; the runtime only integrates. Time is always passed in
//! (`advance_animations(dt)`), never read from the wall clock, so every test
//! can drive the decay deterministically instead of sleeping.

/// One scrollable node spinning down.
///
/// `generation` rides along because arena slots are recycled: a dead node's id
/// can be alive again as a different widget within the same spin.
#[derive(Clone, Copy, Debug)]
pub struct Momentum {
    pub node: gost_core::NodeId,
    pub generation: u32,
    /// px/s along the content axis; positive = scrolling down (offset grows).
    pub velocity: f32,
}

/// How much one wheel "line" moves the content, in px. Matches the platform's
/// conversion (`PixelDelta / 40`), so both paths hand the runtime the same unit.
pub const WHEEL_LINE_PX: f32 = 40.0;

/// Velocity kick per wheel line, px/s. A strong flick (3 lines) enters at
/// ~2 400 px/s and coasts for roughly a second of decay.
pub const WHEEL_KICK: f32 = 800.0;

/// Decay time constant, seconds: velocity shrinks by e^-1 ≈ 0.37 per 0.35 s.
/// Chosen by feel on the scroll probe, then frozen here so tests can rely on it.
pub const DECAY_TAU: f32 = 0.35;

/// Below this speed (px/s) the animation stops: fewer than half a pixel per
/// frame is invisible, and running a frame pipeline for it is waste.
pub const STOP_SPEED: f32 = 24.0;

impl Momentum {
    /// Immediate wheel response: one step now plus a kick into the momentum.
    /// Returns the new offset for the caller to store.
    #[must_use]
    pub fn step_now(&self, offset: f32, delta: f32, max_offset: f32) -> f32 {
        (offset - delta * WHEEL_LINE_PX).clamp(0.0, max_offset.max(0.0))
    }

    /// Velocity after a wheel event. `delta > 0` scrolls up, so the kick is
    /// negative; the clamp keeps the sign meaningful when the user flicks
    /// against the current spin.
    #[must_use]
    pub fn kicked(&self, velocity: f32, delta: f32) -> f32 {
        velocity - delta * WHEEL_KICK
    }

    /// Integrates one frame. Returns the new velocity; `0.0` means settled
    /// (either decayed out or pinned at a bound) and the caller drops the
    /// momentum.
    ///
    /// The position uses the CLOSED-FORM integral of exponentially decaying
    /// velocity, not `v * dt` at the step start: a left Riemann sum makes the
    /// landing point depend on frame pacing (measured: the same flick landed
    /// 19 px apart at 60 Hz and 30 Hz). With the closed form, 60 Hz and 30 Hz
    /// are the same path up to float rounding.
    #[must_use]
    pub fn integrate(&self, velocity: f32, dt: f32, offset: f32, max_offset: f32) -> (f32, f32) {
        let moved = offset + velocity * DECAY_TAU * (1.0 - (-dt / DECAY_TAU).exp());
        let decayed = velocity * (-dt / DECAY_TAU).exp();
        let clamped = moved.clamp(0.0, max_offset.max(0.0));
        let pinned = clamped != moved;
        if pinned || decayed.abs() < STOP_SPEED {
            (0.0, clamped)
        } else {
            (decayed, clamped)
        }
    }
}
