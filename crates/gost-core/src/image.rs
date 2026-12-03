//! Image identity and fit modes: the description-layer half of images.
//!
//! The pixels themselves stay in `gost-render` (`ImageData`): a description
//! tree holds handles, not buffers, so cloning a `view()` result stays cheap
//! and a damaged row never re-uploads megabytes of RGBA.

/// Opaque image identity within one runtime.
///
/// Registration is explicit (`UiRuntime::register_image`), which keeps the
/// description declarative: a widget names a handle, the app owns the pixels,
/// and nothing in the tree decides when to decode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ImageHandle(pub u32);

/// How a registered image fills its box; matches CSS `object-fit` where the
/// two overlap.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ObjectFit {
    /// Scale to fill the box, cropping the overflow (the CSS default).
    #[default]
    Cover,
    /// Scale to fit inside the box, letterboxing the slack.
    Contain,
    /// Stretch to the box exactly, ignoring the aspect ratio.
    Fill,
}

/// Prepared image pixels plus their intrinsic size.
///
/// Lives in `gost-core`, not in the renderer: it is plain data, and putting it
/// here lets `gost-widgets` build matrices without depending on a backend.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageData {
    pub width: u32,
    pub height: u32,
    /// Row-major RGBA8, `width * height * 4` bytes.
    pub rgba: Vec<u8>,
}

impl ImageData {
    /// Bytes per row, for the wgpu upload in the GPU backend.
    #[must_use]
    pub fn row_stride(&self) -> u32 {
        self.width * 4
    }
}
