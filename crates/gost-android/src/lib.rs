//! Android entry point for GOST UI.
//!
//! `GameActivity` loads a native library and calls `ANativeActivity_onCreate`,
//! which `android-activity` turns into a call to `android_main`. This crate
//! exists only to be that call: it is a `cdylib`, so a build produces a
//! `.so` a Gradle project can package.
//!
//! Why a separate crate instead of a feature on an existing one: a `cdylib`
//! cannot be any crate that also wants to be an `rlib` for other users, and
//! the release job needs ONE artifact target to name. The empty Android
//! archives shipped in alpha.13 exist precisely because nobody named one.

// `deny`, not `forbid`, and only because of one FFI symbol: edition 2024
// requires `#[unsafe(no_mangle)]` on the entry point android-activity resolves
// by name, and `forbid` cannot be lifted for a single item. The allow below is
// scoped to that item; nothing else in this crate may use `unsafe`.
#![deny(unsafe_code)]

#[cfg(target_os = "android")]
mod android {
    use gost_core::{Element, Size, Theme};
    use gost_platform::PlatformApp;
    use gost_widgets::{Button, Column, Text, Widget};

    /// A minimal launch surface: enough to prove the pipeline end to end on a
    /// device (window, presenter, first frames, input). Apps replace this by
    /// depending on `gost-platform` directly.
    #[derive(Default)]
    struct Demo {
        clicks: u32,
    }

    impl PlatformApp for Demo {
        fn theme(&self) -> Theme {
            Theme::dark()
        }

        fn view(&self, theme: &Theme, size: Size) -> Element {
            let body = Column::new()
                .gap(12.0)
                .padding(24.0)
                .child(Text::new(format!("GOST UI on Android · taps {}", self.clicks)).size(18.0))
                .child(Button::primary("Tap me"));
            Element::new("android-root")
                .width(size.width)
                .height(size.height)
                .child(body.build(theme))
        }

        fn on_key(&mut self, key: gost_core::Key) -> bool {
            key == gost_core::Key::Escape
        }
    }

    #[allow(unsafe_code)]
    #[unsafe(no_mangle)]
    fn android_main(app: winit::platform::android::activity::AndroidApp) {
        if let Err(error) = gost_platform::run_android(Demo::default(), app) {
            eprintln!("gost-android: {error}");
        }
    }
}

// A cdylib still needs a lib target for `cargo check` on the host, where none
// of the above compiles: an empty library is the honest stub, not a fake path.
#[cfg(not(target_os = "android"))]
#[doc(hidden)]
pub fn host_stub() {}
