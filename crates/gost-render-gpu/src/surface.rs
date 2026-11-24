//! wgpu surface presenter for winit/other window handles.

use std::sync::Arc;

use gost_core::Size;
use gost_render::Scene;
use gost_text::FontRegistry;
use wgpu::{
    CompositeAlphaMode, CurrentSurfaceTexture, DeviceDescriptor, ExperimentalFeatures, Features,
    Instance, InstanceDescriptor, Limits, MemoryHints, PowerPreference, PresentMode,
    RequestAdapterOptions, Surface, SurfaceColorSpace, SurfaceConfiguration, TextureFormat,
    TextureUsages, Trace,
};

use crate::{GpuContext, GpuError, GpuRenderer};

/// Chooses how the swapchain paces presentation.
///
/// Not an aesthetic choice about tearing: `Fifo` (and `AutoVsync`, which
/// resolves to it on many drivers) blocks inside `get_current_texture` until
/// the compositor schedules the next v-blank. Measured on this machine: with
/// `Mailbox` the windowed smoke presents four frames in 1.2 s; with `Fifo` it
/// never finishes even one, having used 0.26 s of CPU in a minute — the event
/// loop is parked in the driver, so *input stops too*. The trigger is not a
/// dead GPU but an unattended desktop: blanked/DPMS or fully occluded windows
/// simply stop scheduling frames, and an app that waits on them is
/// indistinguishable from one that crashed.
///
/// So the rule is: never pick a mode that can block when one that cannot is
/// available. `Mailbox` presents as soon as it can and drops excess frames —
/// for an on-demand UI that is strictly better than sleeping until v-blank.
/// `Immediate` is deliberately not chosen: it is unsupported on these caps and,
/// where it exists, it tears.
fn choose_present_mode(supported: &[PresentMode]) -> PresentMode {
    if supported.contains(&PresentMode::Mailbox) {
        PresentMode::Mailbox
    } else if supported.contains(&PresentMode::AutoVsync) {
        PresentMode::AutoVsync
    } else if supported.contains(&PresentMode::Fifo) {
        // The fallback that can block is still better than no presentation;
        // `desired_maximum_frame_latency` keeps the stall to a frame or two.
        PresentMode::Fifo
    } else {
        supported.first().copied().unwrap_or(PresentMode::AutoVsync)
    }
}

pub struct GpuSurface {
    _instance: Instance,
    surface: Surface<'static>,
    context: GpuContext,
    renderer: GpuRenderer,
    config: SurfaceConfiguration,
    size: Size,
}

impl GpuSurface {
    pub fn new<W>(window: Arc<W>, size: Size) -> Result<Self, GpuError>
    where
        W: wgpu::rwh::HasWindowHandle + wgpu::rwh::HasDisplayHandle + Send + Sync + 'static,
    {
        let instance = Instance::new(InstanceDescriptor::new_without_display_handle_from_env());
        let surface = instance
            .create_surface(window)
            .map_err(|error| GpuError::Init(error.to_string()))?;
        let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions {
            power_preference: PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: Some(&surface),
            apply_limit_buckets: false,
        }))
        .map_err(|error| GpuError::Init(error.to_string()))?;
        let info = adapter.get_info();
        let (device, queue) = pollster::block_on(adapter.request_device(&DeviceDescriptor {
            label: Some("gost-render-gpu"),
            required_features: Features::empty(),
            required_limits: Limits::default(),
            experimental_features: ExperimentalFeatures::disabled(),
            memory_hints: MemoryHints::default(),
            trace: Trace::Off,
        }))
        .map_err(|error| GpuError::Init(error.to_string()))?;
        let caps = surface.get_capabilities(&adapter);
        // Prefer a NON-sRGB format: the shader emits encoded sRGB, so the
        // stored bytes are already what a display wants, and blending happens
        // on them. An sRGB target would silently move blending into linear
        // space and put the window at odds with the CPU path (ADR-028).
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|format| !format.is_srgb())
            .or_else(|| {
                // Nothing to fall back to: this surface offers sRGB formats
                // only. The shader emits encoded values, so an sRGB target
                // will decode them, blend in linear light and encode again -
                // colours end up lighter than the CPU path renders. Say so
                // once rather than shipping a silent difference.
                if caps.formats.first().is_some_and(TextureFormat::is_srgb) {
                    eprintln!(
                        "gost-render-gpu: surface offers only sRGB formats ({:?}); \
                         blending will happen in linear light and will not match \
                         the CPU renderer (ADR-028)",
                        caps.formats.first()
                    );
                }
                caps.formats.first().copied()
            })
            .ok_or_else(|| GpuError::Init("surface has no formats".into()))?;
        let width = size.width.max(1.0) as u32;
        let height = size.height.max(1.0) as u32;
        let config = SurfaceConfiguration {
            usage: TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: SurfaceColorSpace::Auto,
            width,
            height,
            present_mode: choose_present_mode(&caps.present_modes),
            desired_maximum_frame_latency: 2,
            alpha_mode: caps
                .alpha_modes
                .first()
                .copied()
                .unwrap_or(CompositeAlphaMode::Auto),
            view_formats: vec![],
        };
        surface.configure(&device, &config);
        let context = GpuContext {
            device,
            queue,
            adapter_name: info.name,
            backend: info.backend,
        };
        let renderer = GpuRenderer::new(&context, format);
        Ok(Self {
            _instance: instance,
            surface,
            context,
            renderer,
            config,
            size,
        })
    }

    pub fn resize(&mut self, size: Size) {
        let width = size.width.max(1.0) as u32;
        let height = size.height.max(1.0) as u32;
        if self.config.width == width && self.config.height == height {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.context.device, &self.config);
        self.size = size;
    }

    pub fn render(
        &mut self,
        scene: &Scene,
        fonts: &FontRegistry,
        logical: Size,
    ) -> Result<(), GpuError> {
        let surface_texture = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(texture)
            | CurrentSurfaceTexture::Suboptimal(texture) => texture,
            CurrentSurfaceTexture::Outdated | CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.context.device, &self.config);
                return Ok(());
            }
            CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => return Ok(()),
            CurrentSurfaceTexture::Validation => {
                return Err(GpuError::Init("surface validation error".into()));
            }
        };
        let view = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder =
            self.context
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("gost-gpu-surface"),
                });
        self.renderer
            .render(&self.context, &mut encoder, &view, logical, scene, fonts);
        self.context.queue.submit(Some(encoder.finish()));
        self.context.queue.present(surface_texture);
        Ok(())
    }

    pub fn adapter_name(&self) -> &str {
        &self.context.adapter_name
    }

    /// Name of the active wgpu backend (lower-case, e.g. `vulkan`, `metal`).
    /// The format the swapchain was configured with.
    ///
    /// Exposed because the shader emits *encoded* sRGB and the blending
    /// therefore depends on the target being non-sRGB: an sRGB swapchain would
    /// decode on read and blend in linear light, silently undoing the decision
    /// in ADR-028. A capability list can offer only sRGB formats on some
    /// compositors, so the fallback path is real and has to be observable.
    #[must_use]
    pub fn surface_format(&self) -> wgpu::TextureFormat {
        self.config.format
    }

    pub fn backend_name(&self) -> String {
        format!("{:?}", self.context.backend).to_lowercase()
    }
}

#[cfg(test)]
mod present_mode_tests {
    use super::choose_present_mode;
    use wgpu::PresentMode;

    #[test]
    fn mailbox_is_preferred_even_when_fifo_is_offered_first() {
        // Order of the driver's list must not decide this: Fifo was first on
        // the adapter that motivated the rule.
        assert_eq!(
            choose_present_mode(&[PresentMode::Fifo, PresentMode::Mailbox]),
            PresentMode::Mailbox
        );
    }

    #[test]
    fn fifo_is_the_last_resort_not_a_default() {
        assert_eq!(
            choose_present_mode(&[PresentMode::Fifo, PresentMode::Immediate]),
            PresentMode::Fifo,
            "with no non-blocking option, still pick the pacing mode"
        );
        assert_eq!(
            choose_present_mode(&[PresentMode::Immediate]),
            PresentMode::Immediate
        );
    }

    #[test]
    fn empty_capability_list_does_not_panic() {
        // Degenerate caps happen on surfaces that are not yet usable.
        assert_eq!(choose_present_mode(&[]), PresentMode::AutoVsync);
    }
}
