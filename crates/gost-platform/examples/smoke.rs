//! Windowed CI smoke: proves a real window opens, presents frames, takes input
//! and shuts down cleanly on this platform/display server.
//!
//! Headless render correctness is covered by the CPU/GPU unit tests; this
//! example covers what only exists once a surface is attached: winit backend
//! selection, window creation, DPI scale, softbuffer/wgpu present, pointer
//! routing, redraw churn and clean exit.
//!
//! Environment:
//! - `GOST_SMOKE_FRAMES`          frames to present before exiting (default 4);
//! - `GOST_SMOKE_TIMEOUT`         max frames before giving up (default 600);
//! - `GOST_SMOKE_GPU=1`           require the GPU presenter; CPU fallback fails;
//! - `GOST_SMOKE_CLICK=1`         require one real pointer click (X11 + xdotool);
//! - `GOST_SMOKE_EXPECT_BACKEND`  substring the winit backend must match.
//!
//! CI runs it through scripts/ci/smoke.sh. Expected backend names include
//! `wayland`, `x11`, `win32`, `appkit`, `uikit`, `android`.
//! ```text
//! cargo run --release -p gost-platform --features gpu,gles,accessibility --example smoke
//! ```

use std::cell::RefCell;
use std::env;
use std::rc::Rc;
use std::time::Duration;

use gost_core::{Element, Key, Size, Theme};
use gost_platform::{BackendInfo, PlatformApp};
use gost_widgets::{Button, Column, Text, Widget};

fn flag(name: &str) -> bool {
    env::var(name).as_deref() == Ok("1")
}

fn number(name: &str, default: usize) -> usize {
    env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

#[derive(Default)]
struct Status {
    frames: usize,
    /// Set once a frame reported the CPU-fallback path.
    cpu_fallback: bool,
    /// False when the CPU presenter is drawing: then "CPU frame" is the normal
    /// path, not a fallback, and the CPU_ONLY probe has nothing to prove.
    gpu_presenter: bool,
    /// Wall-clock seconds since the loop started. `GOST_SMOKE_TIMEOUT` is a
    /// duration, so it must be compared against a duration — comparing it
    /// against a frame count made the click requirement degrade into "run a
    /// few more frames".
    elapsed: f32,
    clicks: usize,
    error: Option<String>,
    done: bool,
}

#[derive(Clone)]
struct Config {
    frames_target: usize,
    timeout: usize,
    require_gpu: bool,
    require_click: bool,
    /// Puts an unregistered image on screen, forcing the CPU-frame path on a
    /// GPU presenter. This is how the blit gets real coverage: only a real
    /// window has a surface to blit into.
    force_cpu_frame: bool,
    expect_window_backend: Option<String>,
}

impl Config {
    fn from_env() -> Self {
        Self {
            frames_target: number("GOST_SMOKE_FRAMES", 4),
            timeout: number("GOST_SMOKE_TIMEOUT", 600),
            require_gpu: flag("GOST_SMOKE_GPU"),
            require_click: flag("GOST_SMOKE_CLICK"),
            force_cpu_frame: flag("GOST_SMOKE_CPU_ONLY"),
            expect_window_backend: env::var("GOST_SMOKE_EXPECT_BACKEND")
                .ok()
                .filter(|value| !value.is_empty()),
        }
    }
}

struct Smoke {
    status: Rc<RefCell<Status>>,
    config: Config,
}

impl PlatformApp for Smoke {
    fn theme(&self) -> Theme {
        Theme::dark()
    }

    fn view(&self, theme: &Theme, size: Size) -> Element {
        let Status { frames, clicks, .. } = &*self.status.borrow();
        let counter = Rc::clone(&self.status);
        let body = Column::new()
            .gap(12.0)
            .padding(24.0)
            .child(Text::new(format!("smoke frames={frames} clicks={clicks}")).size(18.0))
            .child(Button::primary("Click me").on_click(move || {
                counter.borrow_mut().clicks += 1;
            }));
        let body = if self.config.force_cpu_frame {
            body.child(
                Element::new("cpu-only-probe")
                    .size(48.0, 48.0)
                    // A handle nobody registered: `Scene::cpu_only` must force
                    // the CPU raster and the GPU blits it.
                    .image(
                        gost_core::image::ImageHandle(0xDEAD),
                        gost_core::image::ObjectFit::Fill,
                    ),
            )
        } else {
            body
        };
        let root = Element::new("smoke-root")
            .width(size.width)
            .height(size.height)
            .child(body.build(theme));
        if self.config.require_click {
            // Click anywhere in the window: the CI helper knows the window
            // geometry, not our layout metrics.
            let counter = Rc::clone(&self.status);
            root.on_click(move || {
                counter.borrow_mut().clicks += 1;
            })
        } else {
            root
        }
    }

    fn on_ready(&mut self, backend: &BackendInfo) {
        println!(
            "smoke: presenter={:?} wgpu={:?} adapter={:?} window={} format={:?}",
            backend.presenter,
            backend.backend,
            backend.adapter,
            backend.window_backend,
            backend.surface_format
        );
        let mut status = self.status.borrow_mut();
        status.gpu_presenter = backend.is_gpu();
        if self.config.require_gpu && !backend.is_gpu() {
            status.error =
                Some("GOST_SMOKE_GPU=1 but the window fell back to the CPU presenter".into());
        }
        if let Some(expected) = &self.config.expect_window_backend
            && !backend
                .window_backend
                .to_ascii_lowercase()
                .contains(&expected.to_ascii_lowercase())
        {
            status.error = Some(format!(
                "expected winit backend containing {expected:?}, got {:?}",
                backend.window_backend
            ));
        }
    }

    fn wants_animation(&self) -> bool {
        let status = self.status.borrow();
        !status.done && status.error.is_none()
    }

    fn on_animation_tick(&mut self, elapsed: Duration) -> bool {
        let mut status = self.status.borrow_mut();
        if status.error.is_some() {
            status.done = true;
            return false;
        }
        status.frames += 1;
        // The runtime records the decision; the smoke reads it back so a
        // "CPU path" claim is measured, not assumed.

        status.elapsed += elapsed.as_secs_f32();
        let finished = match (self.config.require_click, status.clicks) {
            // A required click never arrives: fail instead of hanging.
            //
            // Compared against the frame budget, not the wall-clock timeout:
            // `status.frames` is a frame COUNT, so `frames >= timeout` was
            // reached within seconds and the requirement degraded into
            // "run a bit longer". Measured: `GOST_SMOKE_CLICK=1` with no
            // click at all printed `smoke: ok`.
            (true, 0) => status.elapsed >= self.config.timeout as f32,
            _ => status.frames >= self.config.frames_target,
        };
        status.done = finished;
        // Redraw while running so the label changes each frame; that keeps the
        // damage-region path busy instead of only exercising clears.
        !finished
    }

    fn should_exit(&self) -> bool {
        let status = self.status.borrow();
        status.done || status.error.is_some()
    }

    fn on_frame_stats(&mut self, stats: &gost_core::FrameStats) {
        if stats.cpu_fallback_frame {
            self.status.borrow_mut().cpu_fallback = true;
        }
    }

    fn on_key(&mut self, key: Key) -> bool {
        if key == Key::Escape {
            self.status.borrow_mut().done = true;
            return true;
        }
        false
    }
}

fn report(
    error: Option<String>,
    require_click: bool,
    clicks: usize,
    require_cpu_frame: bool,
    cpu_fallback: bool,
    gpu_presenter: bool,
) -> ! {
    if let Some(error) = error {
        eprintln!("smoke: FAILED: {error}");
        std::process::exit(1);
    }
    // A required click that never arrived is a failure, not a quiet success:
    // the whole point of `GOST_SMOKE_CLICK=1` is to prove the X11 helper's
    // click reached the runtime, and "it did not" must be red.
    if require_click && clicks == 0 {
        eprintln!("smoke: FAILED: no click reached the runtime");
        std::process::exit(1);
    }
    if require_cpu_frame && !cpu_fallback && gpu_presenter {
        eprintln!(
            "smoke: FAILED: GOST_SMOKE_CPU_ONLY was set but the frame did not \
             take the CPU path - the probe image was registered after all, or \
             the predicate stopped firing"
        );
        std::process::exit(1);
    }
    println!("smoke: ok");
    std::process::exit(0);
}

fn main() {
    let config = Config::from_env();
    #[cfg(not(feature = "gpu"))]
    if config.require_gpu {
        eprintln!("smoke: FAILED: GOST_SMOKE_GPU=1 but gost-platform was built without `gpu`");
        std::process::exit(1);
    }
    let app = Smoke {
        status: Rc::new(RefCell::new(Status::default())),
        config: config.clone(),
    };
    let status = Rc::clone(&app.status);
    let result = {
        #[cfg(feature = "gpu")]
        {
            if config.require_gpu {
                gost_platform::run_gpu(app)
            } else {
                gost_platform::run(app)
            }
        }
        #[cfg(not(feature = "gpu"))]
        {
            gost_platform::run(app)
        }
    };
    let error = match result {
        Ok(()) => status.borrow().error.clone(),
        Err(error) => Some(format!("window loop failed: {error}")),
    };
    let clicks = status.borrow().clicks;
    let fitted = status.borrow();
    report(
        error,
        config.require_click,
        clicks,
        config.force_cpu_frame,
        fitted.cpu_fallback,
        fitted.gpu_presenter,
    );
}
