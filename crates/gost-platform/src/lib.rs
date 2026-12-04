//! Native winit backend with CPU (softbuffer) and optional GPU (wgpu) presenters.

#![forbid(unsafe_code)]

use std::num::NonZeroU32;
use std::sync::{Arc, Mutex};
use std::time::Duration;
// `web-time` re-exports `std::time` on native targets and maps `Instant` to
// `performance.now()` on wasm. winit's `ControlFlow::WaitUntil` is driven by
// this clock, and the event loop has no `std::time::Instant` on the web.
use web_time::Instant;

#[cfg(feature = "accessibility")]
use accesskit::{
    Action, ActionHandler, ActionRequest, ActivationHandler as A11yActivation,
    DeactivationHandler as A11yDeactivation, Node, NodeId as A11yNodeId, Role as A11yRole, TreeId,
    TreeInfo, TreeUpdate,
};
#[cfg(feature = "accessibility")]
use accesskit_winit::Adapter as A11yAdapter;
use gost_core::{
    Element, InputEvent, Key, Modifiers, PointerButton, PointerInfo, Rect, Size, Theme,
};
use gost_runtime::UiRuntime;
use softbuffer::{Context, Surface};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};
#[cfg(all(target_os = "android", feature = "game-activity"))]
use winit::platform::android::ActiveEventLoopExtAndroid;
#[cfg(target_os = "android")]
use winit::platform::android::EventLoopBuilderExtAndroid;
#[cfg(target_os = "android")]
use winit::platform::android::activity::AndroidApp;
#[cfg(target_family = "wasm")]
use winit::platform::web::WindowAttributesExtWebSys;
use winit::window::{Window, WindowId};

#[cfg(feature = "gpu")]
use gost_render_gpu::GpuSurface;

/// Which presenter actually owns the window after backend selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresenterKind {
    Cpu,
    Gpu,
}

/// Reported to the app once the window exists. CI smoke tests assert on this to
/// tell "GPU was requested" apart from "GPU is actually drawing the window".
#[derive(Clone, Debug)]
pub struct BackendInfo {
    pub presenter: PresenterKind,
    /// wgpu backend name (`metal`, `vulkan`, `dx12`, `gles`) when on GPU.
    pub backend: Option<String>,
    pub adapter: Option<String>,
    /// Swapchain format actually configured, when on GPU.
    ///
    /// Reported because the shader emits *encoded* sRGB and therefore needs a
    /// non-sRGB target: an sRGB swapchain would decode on read and blend in
    /// linear light, quietly undoing ADR-028. Some compositors offer only
    /// sRGB formats, so the fallback exists and has to be visible rather than
    /// assumed.
    pub surface_format: Option<String>,
    /// Windowing backend winit actually opened (`wayland`, `x11/xcb`, ...).
    pub window_backend: String,
}

impl BackendInfo {
    pub fn is_gpu(&self) -> bool {
        self.presenter == PresenterKind::Gpu
    }

    fn cpu(window_backend: impl Into<String>) -> Self {
        Self {
            presenter: PresenterKind::Cpu,
            backend: None,
            adapter: None,
            surface_format: None,
            window_backend: window_backend.into(),
        }
    }
}

/// Which windowing backend owns this window, as reported by raw-window-handle.
/// CI asserts on it so the "Wayland" job cannot silently turn into an X11 job:
/// winit picks Wayland first whenever both sockets exist.
fn window_backend(window: &Window) -> String {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = window.window_handle() else {
        return "unavailable".to_owned();
    };
    match handle.as_raw() {
        RawWindowHandle::Xcb(_) => "x11/xcb",
        RawWindowHandle::Xlib(_) => "x11/xlib",
        RawWindowHandle::Wayland(_) => "wayland",
        RawWindowHandle::Win32(_) => "windows/win32",
        RawWindowHandle::AppKit(_) => "macos/appkit",
        RawWindowHandle::UiKit(_) => "ios/uikit",
        RawWindowHandle::AndroidNdk(_) => "android",
        _ => "other",
    }
    .to_owned()
}

/// Spawns the portal dialog on a worker thread and parks the result in
/// `slot`. Returns immediately — the event loop is never blocked.
#[cfg(feature = "file-dialog")]
fn spawn_file_dialog(slot: Arc<Mutex<Option<Option<std::path::PathBuf>>>>, filter: Vec<String>) {
    std::thread::spawn(move || {
        let mut dialog = rfd::FileDialog::new();
        let refs: Vec<&str> = filter.iter().map(String::as_str).collect();
        if !refs.is_empty() {
            dialog = dialog.add_filter("Supported", &refs);
        }
        let picked = dialog.pick_file();
        if let Ok(mut guard) = slot.lock() {
            *guard = Some(picked);
        }
    });
}

/// Default window geometry. Phone-sized on mobile (the framework's reference
/// device for density and safe areas), desktop-sized elsewhere. Named because
/// the same three numbers appeared in four places — the constructor, the
/// Android path and the window attributes — and a change to one silently
/// disagreed with the others.
const PHONE_SIZE: (f32, f32) = (393.0, 852.0);
// Only the desktop branch picks this, so it must carry the same `cfg` as its
// use: an unconditional constant is dead code on Android, and `-D warnings`
// makes dead code fatal there. Caught by the Android job, not by a local build.
#[cfg(not(target_os = "android"))]
const DESKTOP_SIZE: (f32, f32) = (1280.0, 900.0);
const MIN_SIZE: (f32, f32) = (393.0, 600.0);

pub trait PlatformApp {
    fn theme(&self) -> Theme;
    fn view(&self, theme: &Theme, size: Size) -> Element;

    /// Called once after the window exists and the presenter was chosen.
    fn on_ready(&mut self, _backend: &BackendInfo) {}

    /// Return `true` to close the window cleanly (CI smoke runs use this).
    fn should_exit(&self) -> bool {
        false
    }

    fn on_key(&mut self, _key: Key) -> bool {
        false
    }

    fn on_text(&mut self, _text: &str) -> bool {
        false
    }

    /// Whether a text field wants the soft keyboard.
    fn wants_ime(&self) -> bool {
        false
    }

    fn on_scroll(&mut self, _delta: f32) -> bool {
        false
    }

    /// Opens a native "open file" dialog WITHOUT blocking the UI thread.
    ///
    /// Returns immediately: the dialog runs on its own thread (the desktop
    /// portal is an async protocol; rfd wraps it in a blocking call, so it
    /// must not run on the event loop). When the user picks a file the result
    /// is delivered to [`PlatformApp::on_file_picked`] on the UI thread via the
    /// runtime's wake-up queue, exactly like a `State` write from a background
    /// task, so the next frame reflects it without polling.
    ///
    /// A cancelled dialog reports `None`: "the user changed their mind" is a
    /// result, not an error, and the app must be able to react to it.
    ///
    /// Only available with the `file-dialog` feature; without it this is a
    /// no-op that logs why, so a caller never has to `cfg` around it.
    fn open_file(&mut self, _filter: &[&str]) {
        #[cfg(not(feature = "file-dialog"))]
        eprintln!("open_file: built without the `file-dialog` feature; nothing opened");
    }

    /// Polled by the event loop once per frame: return the filter list when
    /// the app wants a dialog opened. The trait method cannot reach the
    /// handler's result slot by itself, so the request travels back through
    /// this hook instead of a global. The result arrives in
    /// [`PlatformApp::on_file_picked`].
    fn take_file_request(&mut self) -> Option<Vec<String>> {
        None
    }

    /// Frame counters after every painted frame.
    ///
    /// The app gets them instead of reaching into the runtime: a status bar
    /// wants "which backend, how many frames fell back, how much was
    /// repainted", and none of that is the framework's business to display.
    fn on_frame_stats(&mut self, _stats: &gost_core::FrameStats) {}

    /// The result of [`PlatformApp::open_file`], on the UI thread.
    ///
    /// `None` means the dialog was cancelled. Called at most once per
    /// `open_file` call.
    fn on_file_picked(&mut self, _path: Option<std::path::PathBuf>) {}

    /// Logical safe-area insets (top, right, bottom, left).
    fn set_safe_insets(&mut self, _top: f32, _right: f32, _bottom: f32, _left: f32) {}

    /// Whether the window is visible/focused enough to animate.
    fn set_visible(&mut self, _visible: bool) {}

    fn tick(&mut self, _elapsed: Duration) -> bool {
        false
    }

    fn wants_animation(&self) -> bool {
        false
    }

    fn on_animation_tick(&mut self, _elapsed: Duration) -> bool {
        false
    }

    fn animation_interval(&self) -> Duration {
        Duration::from_millis(16)
    }
}

/// winit reports modifier state as its own struct; this maps it once, at the
/// edge, so no widget ever has to know which windowing library delivered it.
fn from_winit_modifiers(state: ModifiersState) -> Modifiers {
    Modifiers {
        shift: state.shift_key(),
        ctrl: state.control_key(),
        alt: state.alt_key(),
        meta: state.super_key(),
    }
}

pub fn run<A: PlatformApp>(app: A) -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(target_os = "android")]
    {
        let _ = app;
        return Err("use run_android on Android".into());
    }
    #[cfg(not(target_os = "android"))]
    run_impl(app, false)
}

#[cfg(feature = "gpu")]
pub fn run_gpu<A: PlatformApp>(app: A) -> Result<(), Box<dyn std::error::Error>> {
    run_impl(app, true)
}

fn run_impl<A: PlatformApp>(app: A, prefer_gpu: bool) -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut handler = Handler::new(app, prefer_gpu);
    event_loop.run_app(&mut handler)?;
    Ok(())
}

#[cfg(target_os = "android")]
pub fn run_android<A: PlatformApp>(
    app: A,
    android_app: AndroidApp,
) -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoop::builder().with_android_app(android_app).build()?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut handler = Handler::new(app, true);
    event_loop.run_app(&mut handler)?;
    Ok(())
}

impl Presenter {
    /// The backend the window is really being drawn with. CI asserts on this so
    /// a silent GPU->CPU fallback can never look like a passing GPU run.
    fn backend_info(&self, window: &Window) -> BackendInfo {
        let window_backend = window_backend(window);
        match self {
            Presenter::Cpu(_) => BackendInfo::cpu(window_backend),
            #[cfg(feature = "gpu")]
            Presenter::Gpu(presenter) => presenter.backend_info(window_backend),
        }
    }
}

enum Presenter {
    Cpu(CpuPresenter),
    #[cfg(feature = "gpu")]
    Gpu(Box<GpuPresenter>),
}

struct CpuPresenter {
    context: Context<Arc<Window>>,
    surface: Surface<Arc<Window>, Arc<Window>>,
}

impl CpuPresenter {
    fn new(window: Arc<Window>) -> Result<Self, Box<dyn std::error::Error>> {
        let context = Context::new(Arc::clone(&window))?;
        let surface = Surface::new(&context, window)?;
        Ok(Self { context, surface })
    }

    fn present(&mut self, rgba: &[u8], size: Size) {
        let width = size.width.max(1.0) as u32;
        let height = size.height.max(1.0) as u32;
        let Some(width) = NonZeroU32::new(width) else {
            return;
        };
        let Some(height) = NonZeroU32::new(height) else {
            return;
        };
        if let Err(error) = self.surface.resize(width, height) {
            eprintln!("surface resize: {error}");
            return;
        }
        let mut buffer = match self.surface.buffer_mut() {
            Ok(buffer) => buffer,
            Err(error) => {
                eprintln!("surface buffer: {error}");
                return;
            }
        };
        let (pixels, _) = rgba.as_chunks::<4>();
        for (pixel, source) in buffer.iter_mut().zip(pixels) {
            *pixel =
                (u32::from(source[0]) << 16) | (u32::from(source[1]) << 8) | u32::from(source[2]);
        }
        if let Err(error) = buffer.present() {
            eprintln!("present: {error}");
        }
        let _ = &self.context;
    }
}

#[cfg(feature = "gpu")]
struct GpuPresenter {
    surface: GpuSurface,
}

#[cfg(feature = "gpu")]
impl GpuPresenter {
    fn new(window: Arc<Window>, size: Size) -> Result<Self, Box<dyn std::error::Error>> {
        let surface = GpuSurface::new(window, size)?;
        Ok(Self { surface })
    }

    fn backend_info(&self, window_backend: String) -> BackendInfo {
        BackendInfo {
            presenter: PresenterKind::Gpu,
            backend: Some(self.surface.backend_name()),
            adapter: Some(self.surface.adapter_name().to_owned()),
            surface_format: Some(format!("{:?}", self.surface.surface_format())),
            window_backend,
        }
    }

    fn present(&mut self, runtime: &mut UiRuntime, logical: Size, target: Size) {
        self.surface.resize(target);
        let scale = if logical.width > 0.0 {
            target.width / logical.width
        } else {
            1.0
        };
        // A frame the shaders cannot draw is rasterized by the CPU and blitted
        // by the GPU, in the same window. Switching presenters instead would
        // tear down the surface, which the user sees as a flicker.
        if let Some(reason) = runtime.cpu_only_reason() {
            eprintln!("gpu present: CPU frame ({reason})");
            runtime.mark_cpu_fallback();
            // The buffer's own size, not the window's: the CPU frame renders at
            // viewport * scale and the blit stretches it to the surface.
            let painted = runtime.painted_size();
            if let Err(error) = self.surface.present_rgba(runtime.rgba(), painted) {
                eprintln!("gpu present (cpu frame): {error}");
            }
            return;
        }
        let scene = runtime.scene().scaled(scale);
        if let Err(error) = self.surface.render(&scene, runtime.fonts(), target) {
            eprintln!("gpu present: {error}");
        }
    }
}

#[cfg(feature = "accessibility")]
struct A11yActivationImpl(std::sync::Arc<std::sync::Mutex<Option<TreeUpdate>>>);

#[cfg(feature = "accessibility")]
impl A11yActivation for A11yActivationImpl {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        self.0.lock().ok().and_then(|update| update.clone())
    }
}

#[cfg(feature = "accessibility")]
struct A11yDeactivationImpl;

#[cfg(feature = "accessibility")]
impl A11yDeactivation for A11yDeactivationImpl {
    fn deactivate_accessibility(&mut self) {}
}

#[cfg(feature = "accessibility")]
struct A11yActionSink(std::sync::Arc<std::sync::Mutex<Vec<ActionRequest>>>);

#[cfg(feature = "accessibility")]
impl ActionHandler for A11yActionSink {
    fn do_action(&mut self, request: ActionRequest) {
        if let Ok(mut actions) = self.0.lock() {
            actions.push(request);
        }
    }
}

struct Handler<A: PlatformApp> {
    app: A,
    runtime: UiRuntime,
    window: Option<Arc<Window>>,
    presenter: Option<Presenter>,
    backend: Option<BackendInfo>,
    prefer_gpu: bool,
    cursor: (f32, f32),
    /// Keyboard modifiers as last reported by the windowing system. winit
    /// delivers them as a separate event, so they have to live on the handler
    /// — without them Ctrl+A and "a" are indistinguishable to a widget.
    modifiers: Modifiers,
    next_tick: Instant,
    /// Result of a file dialog, written by the dialog thread and read on the
    /// UI thread. A slot rather than a channel: the dialog produces exactly
    /// one value, and a channel that can never be full is a mutex with extra
    /// steps.
    pending_file: Arc<Mutex<Option<Option<std::path::PathBuf>>>>,
    /// A dialog is open. The event loop waits on `ControlFlow::WaitUntil`, and
    /// a result written by another thread does NOT wake it — without this flag
    /// the picked file could sit in the slot until the user moved the mouse.
    dialog_open: bool,
    last_tick: Instant,
    next_frame: Instant,
    last_frame: Instant,
    /// Frame clock for runtime-owned scroll momentum; separate from
    /// `last_frame`, which the app's animation callbacks own.
    last_anim_tick: Instant,
    #[cfg(feature = "accessibility")]
    accessibility: Option<A11yAdapter>,
    #[cfg(feature = "accessibility")]
    a11y_actions: std::sync::Arc<std::sync::Mutex<Vec<ActionRequest>>>,
    #[cfg(feature = "accessibility")]
    a11y_initial: std::sync::Arc<std::sync::Mutex<Option<TreeUpdate>>>,
    #[cfg(all(target_os = "android", feature = "game-activity"))]
    ime_allowed: bool,
    #[cfg(all(target_os = "android", feature = "game-activity"))]
    ime_text: String,
}

#[cfg(feature = "accessibility")]
fn build_accesskit_update(runtime: &UiRuntime) -> TreeUpdate {
    let nodes = runtime.accessibility_nodes();
    let root_id = A11yNodeId(u64::MAX);
    let viewport = runtime.viewport();
    let scale = runtime.scale();
    let mut root = Node::new(A11yRole::Window);
    root.set_bounds(accesskit::Rect {
        x0: 0.0,
        y0: 0.0,
        x1: f64::from(viewport.width * scale),
        y1: f64::from(viewport.height * scale),
    });
    let ids: Vec<A11yNodeId> = nodes
        .iter()
        .map(|node| A11yNodeId(node.id as u64))
        .collect();
    root.set_children(ids);
    let mut update_nodes = vec![(root_id, root)];
    let mut focus = root_id;
    for node in nodes {
        let id = A11yNodeId(node.id as u64);
        let role = match node.role {
            gost_core::Role::Button => A11yRole::Button,
            gost_core::Role::Text => A11yRole::Label,
            gost_core::Role::TextInput => A11yRole::TextInput,
            gost_core::Role::List => A11yRole::List,
            gost_core::Role::ListItem => A11yRole::ListItem,
            gost_core::Role::Radio => A11yRole::RadioButton,
            gost_core::Role::CheckBox => A11yRole::CheckBox,
            gost_core::Role::Switch => A11yRole::Switch,
            gost_core::Role::Dialog => A11yRole::Dialog,
            gost_core::Role::Navigation => A11yRole::Navigation,
            gost_core::Role::Image => A11yRole::Image,
            gost_core::Role::Tab => A11yRole::Tab,
            gost_core::Role::TabList => A11yRole::TabList,
            gost_core::Role::TabPanel => A11yRole::TabPanel,
            gost_core::Role::Generic => A11yRole::GenericContainer,
        };
        let mut accessible = Node::new(role);
        if !node.label.is_empty() {
            accessible.set_label(node.label.clone());
            if matches!(
                node.role,
                gost_core::Role::Text | gost_core::Role::TextInput
            ) {
                accessible.set_value(node.label.clone());
            }
        }
        accessible.set_bounds(accesskit::Rect {
            x0: f64::from(node.rect.x * scale),
            y0: f64::from(node.rect.y * scale),
            x1: f64::from((node.rect.x + node.rect.width) * scale),
            y1: f64::from((node.rect.y + node.rect.height) * scale),
        });
        if node.clickable {
            accessible.add_action(Action::Click);
        }
        if node.focusable {
            accessible.add_action(Action::Focus);
        }
        if node.focused {
            focus = id;
        }
        update_nodes.push((id, accessible));
    }
    TreeUpdate {
        nodes: update_nodes,
        tree: Some(TreeInfo::new(root_id)),
        tree_id: TreeId::ROOT,
        focus,
    }
}

impl<A: PlatformApp> Handler<A> {
    fn new(app: A, prefer_gpu: bool) -> Self {
        let theme = app.theme();
        let runtime = UiRuntime::new(Size::new(PHONE_SIZE.0, PHONE_SIZE.1), theme);
        Self {
            app,
            runtime,
            window: None,
            presenter: None,
            backend: None,
            prefer_gpu,
            cursor: (0.0, 0.0),
            modifiers: Modifiers::none(),
            next_tick: Instant::now() + Duration::from_secs(1),
            pending_file: Arc::new(Mutex::new(None)),
            dialog_open: false,
            last_tick: Instant::now(),
            next_frame: Instant::now() + Duration::from_millis(16),
            last_frame: Instant::now(),
            last_anim_tick: Instant::now(),
            #[cfg(feature = "accessibility")]
            accessibility: None,
            #[cfg(feature = "accessibility")]
            a11y_actions: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
            #[cfg(feature = "accessibility")]
            a11y_initial: std::sync::Arc::new(std::sync::Mutex::new(None)),
            #[cfg(all(target_os = "android", feature = "game-activity"))]
            ime_allowed: false,
            #[cfg(all(target_os = "android", feature = "game-activity"))]
            ime_text: String::new(),
        }
    }

    #[cfg(feature = "accessibility")]
    fn drain_accessibility_actions(&mut self) {
        let actions = self
            .a11y_actions
            .lock()
            .map(|mut actions| std::mem::take(&mut *actions))
            .unwrap_or_default();
        for request in actions {
            let id = request.target_node.0 as usize;
            match request.action {
                Action::Click => {
                    let _ = self.runtime.activate_node(id);
                }
                Action::Focus => {
                    let _ = self.runtime.focus_node(id);
                }
                _ => {}
            }
        }
    }

    #[cfg(feature = "accessibility")]
    fn update_accessibility(&mut self) {
        let update = build_accesskit_update(&self.runtime);
        if let Ok(mut initial) = self.a11y_initial.lock() {
            *initial = Some(update.clone());
        }
        if let Some(adapter) = self.accessibility.as_mut() {
            adapter.update_if_active(|| update);
        }
    }

    #[cfg(not(target_os = "android"))]
    fn create_presenter(window: Arc<Window>, _prefer_gpu: bool) -> Presenter {
        #[cfg(feature = "gpu")]
        if _prefer_gpu {
            let size = Size::new(PHONE_SIZE.0, PHONE_SIZE.1);
            match GpuPresenter::new(Arc::clone(&window), size) {
                Ok(presenter) => return Presenter::Gpu(Box::new(presenter)),
                Err(error) => eprintln!("gpu unavailable, falling back to CPU: {error}"),
            }
        }
        match CpuPresenter::new(window) {
            Ok(presenter) => Presenter::Cpu(presenter),
            Err(error) => {
                eprintln!("cpu presenter: {error}");
                std::process::exit(1);
            }
        }
    }

    #[cfg(target_os = "android")]
    fn create_presenter(window: Arc<Window>, _prefer_gpu: bool) -> Presenter {
        #[cfg(feature = "gpu")]
        {
            let size = window.inner_size();
            let size = Size::new(size.width.max(1) as f32, size.height.max(1) as f32);
            match GpuPresenter::new(Arc::clone(&window), size) {
                Ok(presenter) => return Presenter::Gpu(Box::new(presenter)),
                Err(error) => eprintln!("android gpu unavailable, falling back to CPU: {error}"),
            }
        }
        match CpuPresenter::new(window) {
            Ok(presenter) => Presenter::Cpu(presenter),
            Err(error) => {
                eprintln!("android cpu presenter: {error}");
                std::process::exit(1);
            }
        }
    }

    #[cfg(all(target_os = "android", feature = "game-activity"))]
    fn poll_ime(&mut self, app: &AndroidApp) {
        if !self.app.wants_ime() {
            return;
        }
        let text = app.text_input_state().text;
        if text == self.ime_text {
            return;
        }
        let old = std::mem::take(&mut self.ime_text);
        let mut changed = false;
        if let Some(added) = text.strip_prefix(&old)
            && !added.is_empty()
        {
            changed = self.app.on_text(added);
        } else if let Some(removed) = old.strip_prefix(&text) {
            for _ in removed.chars() {
                changed |= self.app.on_key(Key::Backspace);
            }
        } else {
            for _ in old.chars() {
                changed |= self.app.on_key(Key::Backspace);
            }
            if !text.is_empty() {
                changed |= self.app.on_text(&text);
            }
        }
        self.ime_text = text;
        if changed {
            self.update();
        }
    }

    #[cfg(all(target_os = "android", feature = "game-activity"))]
    fn sync_ime(&mut self) {
        // The tree decides by default: focus lands on an editable field, the
        // OS input method must follow. An app-level `wants_ime` stays as an
        // override for the non-standard case (a custom key pad), because the
        // alternative is every app re-implementing focus tracking to get an
        // on-screen keyboard at all - and forgetting it is invisible until
        // somebody tries to type on a phone.
        let wants = self.runtime.focus_is_editable() || self.app.wants_ime();
        if wants == self.ime_allowed {
            return;
        }
        self.ime_allowed = wants;
        if let Some(window) = self.window.as_ref() {
            window.set_ime_allowed(wants);
        }
    }

    fn logical_point(&self) -> gost_core::Point {
        #[cfg(not(target_os = "android"))]
        {
            gost_core::Point::new(self.cursor.0, self.cursor.1)
        }
        #[cfg(target_os = "android")]
        {
            let Some(window) = self.window.as_ref() else {
                return gost_core::Point::new(self.cursor.0, self.cursor.1);
            };
            let size = window.inner_size();
            let scale = window.scale_factor();
            let logical = size.to_logical::<f32>(scale);
            gost_core::Point::new(
                self.cursor.0 * logical.width / size.width.max(1) as f32,
                self.cursor.1 * logical.height / size.height.max(1) as f32,
            )
        }
    }

    /// Full frame: ask the app to re-describe the screen, sync it, present.
    ///
    /// The compatibility path: apps that keep their own data and rebuild
    /// `view()` on every event land here, exactly as before `State`.
    fn render(&mut self) {
        #[cfg(all(target_os = "android", feature = "game-activity"))]
        self.sync_ime();
        #[cfg(feature = "accessibility")]
        self.drain_accessibility_actions();
        let Some((logical, target)) = self.begin_frame() else {
            return;
        };
        let theme = self.app.theme();
        let element = self.app.view(&theme, logical);
        // `prepare` already lays the tree out and rebuilds the scene, so the
        // paint step below must not restage the same work twice.
        if let Err(error) = self.runtime.prepare(element) {
            eprintln!("view: {error}");
            return;
        }
        self.paint(target);
    }

    /// Region-driven frame: re-describe only the subtrees whose `State`
    /// changed, relayout once and present.
    ///
    /// Falls back to a full `render()` when the app declared no regions,
    /// which is what keeps every existing caller working untouched — adopting
    /// `State` is incremental, not a rewrite.
    fn update(&mut self) {
        #[cfg(all(target_os = "android", feature = "game-activity"))]
        self.sync_ime();
        #[cfg(feature = "accessibility")]
        self.drain_accessibility_actions();
        if self.runtime.apply_regions() == 0 {
            // No region claimed this change: the app owns its data, so ask it
            // for a fresh description. Calling `update()` here would recurse.
            self.render();
            return;
        }
        let Some((_, target)) = self.begin_frame() else {
            return;
        };
        if let Err(error) = self.runtime.restage() {
            eprintln!("restage: {error}");
            return;
        }
        self.paint(target);
    }

    /// Window/DPI/theme plumbing shared by both kinds of frame.
    ///
    /// Extracted because the two paths must agree on scale, viewport and safe
    /// insets: a region frame that computed them differently would present at
    /// a size other than the one that was laid out.
    fn begin_frame(&mut self) -> Option<(Size, Size)> {
        let window = self.window.as_ref()?;
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            return None;
        }
        let target = Size::new(size.width as f32, size.height as f32);
        #[cfg(target_os = "android")]
        let logical = {
            let scale = self
                .window
                .as_ref()
                .map(|window| window.scale_factor())
                .unwrap_or(1.0);
            let logical = size.to_logical::<f32>(scale);
            Size::new(logical.width.max(240.0), logical.height.max(480.0))
        };
        #[cfg(not(target_os = "android"))]
        let logical = {
            let scale = self
                .window
                .as_ref()
                .map(|window| window.scale_factor() as f32)
                .unwrap_or(1.0);
            Size::new(target.width / scale, target.height / scale)
        };
        let scale = self
            .window
            .as_ref()
            .map(|window| window.scale_factor() as f32)
            .unwrap_or(1.0);

        #[cfg(target_os = "android")]
        {
            use winit::platform::android::WindowExtAndroid;
            let rect = window.content_rect();
            let physical_height = target.height;
            // content_rect can include app/cutout reserved area; the system
            // status bar on Android is 24-36 dp, and phone-shell adds 14 dp.
            let top = if rect.top > 0 {
                (rect.top as f32 / scale).clamp(24.0, 36.0)
            } else {
                24.0
            };
            let bottom = if rect.bottom > 0 {
                ((physical_height - rect.bottom as f32) / scale).max(0.0)
            } else {
                0.0
            };
            let left = (rect.left as f32 / scale).max(0.0);
            let right = ((target.width - rect.right as f32) / scale).max(0.0);
            self.app.set_safe_insets(top.max(0.0), right, bottom, left);
        }

        self.runtime.begin_frame(scale, logical, self.app.theme());
        Some((logical, target))
    }

    /// Hands the current scene to the presenter.
    ///
    /// Never relayouts: staging belongs to the caller. That is what keeps
    /// `prepare` and `restage` from running the same layout pass twice in one
    /// frame — the duplication that made scroll frames cost a full relayout
    /// before A2d.
    fn paint(&mut self, target: Size) {
        let Some(presenter) = self.presenter.as_mut() else {
            return;
        };
        match presenter {
            Presenter::Cpu(cpu) => {
                if let Err(error) = self.runtime.paint_cpu() {
                    eprintln!("cpu paint: {error}");
                    return;
                }
                cpu.present(self.runtime.rgba(), target);
            }
            // Only the GPU presenter needs the logical size, so the scale
            // lookup lives in this arm. It used to sit above the `match`,
            // which left an unused variable in a CPU-only build — invisible
            // under `clippy --all-features`, fatal under the CI step that
            // compiles doc tests with `-D warnings` and default features.
            #[cfg(feature = "gpu")]
            Presenter::Gpu(gpu) => {
                let scale = self
                    .window
                    .as_ref()
                    .map(|window| window.scale_factor() as f32)
                    .unwrap_or(1.0);
                let logical = Size::new(target.width / scale, target.height / scale);
                gpu.present(&mut self.runtime, logical, target);
            }
        }
        #[cfg(feature = "accessibility")]
        self.update_accessibility();
        let stats = self.runtime.stats();
        self.app.on_frame_stats(&stats);
    }
}

impl<A: PlatformApp> ApplicationHandler for Handler<A> {
    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
        // Android destroys the native window/surface when the activity is paused.
        // Drop the presenter before the window so wgpu never touches a dead surface.
        #[cfg(target_os = "android")]
        {
            self.presenter = None;
            self.window = None;
            self.runtime.release_capture();
        }
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        #[cfg(target_os = "android")]
        {
            // A new Activity/surface may have been created while we were paused.
            self.presenter = None;
            self.window = None;
            #[cfg(feature = "accessibility")]
            {
                self.accessibility = None;
            }
        }
        if self.window.is_some() {
            return;
        }
        #[cfg(target_os = "android")]
        let (initial_width, initial_height, resizable) = (PHONE_SIZE.0, PHONE_SIZE.1, false);
        #[cfg(not(target_os = "android"))]
        let (initial_width, initial_height, resizable) = (DESKTOP_SIZE.0, DESKTOP_SIZE.1, true);
        let attributes = Window::default_attributes()
            .with_title("GOST UI")
            .with_inner_size(LogicalSize::new(initial_width, initial_height))
            .with_min_inner_size(LogicalSize::new(MIN_SIZE.0, MIN_SIZE.1))
            .with_resizable(resizable)
            .with_transparent(false);
        // Created hidden, shown below once the presenter and the AccessKit
        // adapter exist. `accesskit_winit` refuses to attach to a window that
        // is already visible ("must be created before the window is shown"),
        // and winit's default is a *visible* window: on Wayland the adapter
        // happened to win the race, on Windows and macOS the smoke job
        // panicked at startup. Android keeps the platform default because its
        // window lifecycle belongs to the activity.
        // On wasm, winit keeps the canvas off-page by default
        // (`append: false`). The web launch opts in, otherwise the app runs
        // and never becomes visible in the DOM.
        #[cfg(target_family = "wasm")]
        let attributes = attributes.with_append(true);
        #[cfg(not(target_os = "android"))]
        let attributes = attributes.with_visible(false);
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                eprintln!("window: {error}");
                event_loop.exit();
                return;
            }
        };
        #[cfg(all(
            feature = "accessibility",
            any(not(target_os = "android"), feature = "game-activity")
        ))]
        {
            let actions = std::sync::Arc::clone(&self.a11y_actions);
            self.accessibility = Some(A11yAdapter::with_direct_handlers(
                event_loop,
                &window,
                A11yActivationImpl(std::sync::Arc::clone(&self.a11y_initial)),
                A11yActionSink(actions),
                A11yDeactivationImpl,
            ));
        }
        window.set_visible(true);
        #[cfg(not(target_os = "android"))]
        window.set_ime_allowed(true);
        let presenter = Handler::<A>::create_presenter(Arc::clone(&window), self.prefer_gpu);
        let backend = presenter.backend_info(&window);
        self.backend = Some(backend.clone());
        self.presenter = Some(presenter);
        self.window = Some(window);
        self.next_tick = Instant::now() + Duration::from_secs(1);
        self.last_tick = Instant::now();
        // First frame is always a full render: no region exists yet, and an
        // `update()` here would just fall through to `render()` while looking
        // like something cleverer was happening.
        self.render();
        self.app.on_ready(&backend);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        #[cfg(feature = "accessibility")]
        if let (Some(adapter), Some(window)) = (self.accessibility.as_mut(), self.window.as_ref()) {
            adapter.process_event(window, &event);
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Destroyed => {
                self.presenter = None;
                self.window = None;
                #[cfg(feature = "accessibility")]
                {
                    self.accessibility = None;
                }
                // Android destroys the surface on pause; a pointer that was
                // held when we suspended must not still own capture when the
                // activity resumes with a fresh tree.
                self.runtime.release_capture();
            }
            WindowEvent::Occluded(true) | WindowEvent::Focused(false) => {
                self.app.set_visible(false);
            }
            WindowEvent::Occluded(false) | WindowEvent::Focused(true) => {
                self.app.set_visible(true);
                self.render();
            }
            WindowEvent::RedrawRequested => self.render(),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => self.render(),
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x as f32, position.y as f32);
                // Moves go to the router unconditionally. The old code only
                // forwarded moves while a button was held, so hover — and
                // every tooltip, pressed style and cursor change that depends
                // on it — could not exist. `dispatch` answers false when the
                // hover set did not change, so this costs nothing on still
                // cursors.
                if self.runtime.dispatch(InputEvent::PointerMove {
                    position: self.logical_point(),
                    modifiers: self.modifiers,
                }) {
                    self.update();
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                // winit wraps the state: `Modifiers::state()` is the actual
                // bitfield, and the wrapper exists so future event kinds can
                // carry more than the raw mask.
                self.modifiers = from_winit_modifiers(modifiers.state());
            }
            WindowEvent::Touch(touch) => {
                self.cursor = (touch.location.x as f32, touch.location.y as f32);
                let point = self.logical_point();
                let info = PointerInfo {
                    position: point,
                    local: gost_core::Point::ZERO,
                    rect: Rect::ZERO,
                    button: PointerButton::Primary,
                    modifiers: self.modifiers,
                };
                if touch.phase == TouchPhase::Cancelled {
                    // A cancelled touch drops capture without activating
                    // anything: delivering it as a release inside the pressed
                    // node would turn a system gesture into a phantom tap.
                    self.runtime.release_capture();
                    self.update();
                } else {
                    let event = match touch.phase {
                        TouchPhase::Started => InputEvent::PointerDown(info),
                        TouchPhase::Moved => InputEvent::PointerMove {
                            position: point,
                            modifiers: self.modifiers,
                        },
                        TouchPhase::Ended => InputEvent::PointerUp(info),
                        TouchPhase::Cancelled => unreachable!("handled above"),
                    };
                    if self.runtime.dispatch(event) {
                        self.update();
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let delta = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(position) => position.y as f32 / 40.0,
                };
                // The tree gets the wheel first: a ScrollView that consumes it
                // must not also make the app scroll. The app hook stays as the
                // fallback for screens that predate per-node wheel handlers.
                let consumed = self.runtime.dispatch(InputEvent::Wheel {
                    position: self.logical_point(),
                    delta,
                    modifiers: self.modifiers,
                });
                if !consumed && self.app.on_scroll(delta) {
                    self.update();
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let point = self.logical_point();
                let info = PointerInfo {
                    position: point,
                    local: gost_core::Point::ZERO,
                    rect: Rect::ZERO,
                    button: match button {
                        MouseButton::Left => PointerButton::Primary,
                        MouseButton::Right => PointerButton::Secondary,
                        MouseButton::Middle => PointerButton::Middle,
                        _ => PointerButton::Primary,
                    },
                    modifiers: self.modifiers,
                };
                // Press and release both go through the router, which owns
                // press/capture state per node. The handler used to keep one
                // global `pressed` bool, which could not tell a slider drag
                // from a hover and lost any gesture that left the widget.
                let event = match state {
                    ElementState::Pressed => InputEvent::PointerDown(info),
                    ElementState::Released => InputEvent::PointerUp(info),
                };
                if self.runtime.dispatch(event) {
                    self.update();
                }
            }
            WindowEvent::Ime(Ime::Preedit(text, _cursor)) => {
                // Composition text goes to the runtime, which paints it at
                // the caret without committing it. Ignoring this event is how
                // CJK and accented input become invisible mid-edit: the user
                // sees nothing until they press space, and half-typed
                // composition cannot be cancelled because it was never shown.
                if self.runtime.set_preedit(&text) {
                    self.update();
                }
            }
            WindowEvent::Ime(Ime::Commit(text)) => {
                // Committed IME text belongs to the focused field, not only to
                // the app: until now `on_input` was registered by TextField and
                // never called by anything.
                if self.runtime.dispatch(InputEvent::TextInput {
                    text: text.to_string(),
                }) || self.app.on_text(&text)
                {
                    self.update();
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let key = match event.physical_key {
                    PhysicalKey::Code(KeyCode::Escape) => Some(Key::Escape),
                    PhysicalKey::Code(KeyCode::Tab) => Some(Key::Tab),
                    PhysicalKey::Code(KeyCode::Enter) => Some(Key::Enter),
                    PhysicalKey::Code(KeyCode::Backspace) => Some(Key::Backspace),
                    PhysicalKey::Code(KeyCode::Delete) => Some(Key::Delete),
                    PhysicalKey::Code(KeyCode::ArrowUp) => Some(Key::ArrowUp),
                    PhysicalKey::Code(KeyCode::ArrowDown) => Some(Key::ArrowDown),
                    PhysicalKey::Code(KeyCode::ArrowLeft) => Some(Key::ArrowLeft),
                    PhysicalKey::Code(KeyCode::ArrowRight) => Some(Key::ArrowRight),
                    PhysicalKey::Code(KeyCode::Home) => Some(Key::Home),
                    PhysicalKey::Code(KeyCode::End) => Some(Key::End),
                    _ => None,
                };
                // Every branch below answers one question: did anything in
                // the app or the tree change? If yes, present a new frame.
                // Written as one `let handled = ...` per case rather than a
                // ladder of `if x { update() } else if y { update() }`, which
                // clippy rightly reads as two copies of the same block.
                let handled = if let Some(key) = key {
                    // Order: the focused widget and its ancestors first (a
                    // combobox owns ArrowDown), then the app hook, then the
                    // default focus behaviour. Reversing this is how Tab stops
                    // working inside a dialog that merely listens for keys.
                    self.runtime.dispatch(InputEvent::KeyDown {
                        key,
                        modifiers: self.modifiers,
                    }) || self.app.on_key(key)
                        || match (key, self.modifiers.shift) {
                            (Key::Tab, false) => self.runtime.focus_next(true),
                            (Key::Tab, true) => self.runtime.focus_next(false),
                            (Key::Enter, _) => self.runtime.activate_focus(),
                            _ => false,
                        }
                } else if let Some(text) = event.text.as_ref()
                    && !text.is_empty()
                {
                    // Composed characters: the focused field first, the app
                    // as fallback. The dispatch half is what makes TextField
                    // receive anything at all.
                    self.runtime.dispatch(InputEvent::TextInput {
                        text: text.to_string(),
                    }) || self.app.on_text(text)
                } else {
                    false
                };
                if handled {
                    self.update();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        #[cfg(all(target_os = "android", feature = "game-activity"))]
        self.poll_ime(event_loop.android_app());
        if self.app.should_exit() {
            event_loop.exit();
            return;
        }
        // A file dialog finished on its own thread: hand the result to the app
        // on the UI thread and repaint, so the app does not have to poll.
        if let Some(filters) = self.app.take_file_request() {
            self.dialog_open = true;
            #[cfg(feature = "file-dialog")]
            spawn_file_dialog(Arc::clone(&self.pending_file), filters);
            #[cfg(not(feature = "file-dialog"))]
            {
                let _ = filters;
                eprintln!("open_file: built without the `file-dialog` feature");
            }
        }
        let picked = self
            .pending_file
            .lock()
            .ok()
            .and_then(|mut slot| slot.take());
        if let Some(path) = picked {
            self.dialog_open = false;
            self.app.on_file_picked(path);
            self.render();
        }
        if self.app.should_exit() {
            event_loop.exit();
            return;
        }
        // A state written by a timer or a background completion has to reach
        // the screen even when the app implements none of the animation
        // callbacks; this is what makes `State` work without polling.
        if self.runtime.has_pending_regions() {
            self.update();
        }
        let now = Instant::now();
        let mut deadline = self.next_tick;
        // Runtime-owned animations (scroll momentum) drive frames themselves:
        // they need a tick at ~60 Hz while spinning, then stop asking. The
        // elapsed time comes from the frame clock, so decay stays tied to real
        // time even if a frame was late.
        if self.runtime.has_active_animations() {
            // Dedicated clock: `last_frame` belongs to the app's animation
            // contract below, and stealing it desynced that elapsed time.
            let elapsed = now
                .saturating_duration_since(self.last_anim_tick)
                .as_secs_f32();
            self.last_anim_tick = now;
            if self.runtime.advance_animations(elapsed) {
                self.update();
            }
            deadline = deadline.min(now + std::time::Duration::from_millis(16));
        }
        if self.app.wants_animation() {
            if now >= self.next_frame {
                let elapsed = now.saturating_duration_since(self.last_frame);
                self.last_frame = now;
                self.next_frame = now + self.app.animation_interval();
                if self.app.on_animation_tick(elapsed) {
                    self.update();
                }
            }
            if self.app.wants_animation() {
                deadline = deadline.min(self.next_frame);
            }
        }
        if now >= self.next_tick {
            let elapsed = now.saturating_duration_since(self.last_tick);
            self.last_tick = now;
            self.next_tick = now + Duration::from_secs(1);
            if self.app.tick(elapsed) {
                self.update();
            }
            deadline = deadline.min(self.next_tick);
        }
        if self.dialog_open {
            deadline = deadline.min(now + std::time::Duration::from_millis(33));
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(deadline));
    }
}

#[cfg(all(test, not(target_os = "android"), feature = "accessibility"))]
mod accesskit_tests {
    use super::*;
    use gost_core::Element;

    #[test]
    fn accesskit_tree_contains_focusable_button() {
        let mut runtime = UiRuntime::new(Size::new(200.0, 100.0), Theme::dark());
        let view = Element::new("root").width(200.0).height(100.0).child(
            Element::new("button")
                .width(80.0)
                .height(30.0)
                .label("Open")
                .focusable(true)
                .role(gost_core::Role::Button),
        );
        runtime.set_view(view).unwrap();
        runtime.focus_next(true);
        let update = build_accesskit_update(&runtime);
        assert_eq!(update.nodes.len(), 2);
        assert_ne!(update.focus, A11yNodeId(u64::MAX));
    }
}
