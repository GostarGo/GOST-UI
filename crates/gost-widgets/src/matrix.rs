//! Dense bitmap matrices: QR codes, barcodes, heat maps, LED-style indicators.
//!
//! The problem this solves is measured, not imagined: the Kover app drew a QR
//! code as 441 absolutely positioned elements, i.e. 441 layout nodes and 441
//! primitives per frame for one square block of pixels. A matrix is one image,
//! so it should cost one primitive.
//!
//! The widget builds an RGBA bitmap at this module's resolution and asks the
//! runtime to register it under a handle derived from the matrix content —
//! identical matrices share one handle, so a rebuild of an unchanged QR costs
//! nothing and registers nothing.

use std::hash::{Hash, Hasher};

use gost_core::image::{ImageData, ImageHandle, ObjectFit};
use gost_core::{Align, Color, Element, Justify, Role, Size, Theme};

use crate::Widget;

/// A dense grid of modules rendered as one image.
///
/// `matrix` is row-major, `cols * rows` entries; `1` (or any non-zero) paints
/// `dark`, `0` paints `light`.
#[derive(Clone, Debug, PartialEq)]
pub struct Matrix {
    matrix: Vec<u8>,
    cols: usize,
    rows: usize,
    /// Module pixels per cell. 1 is the sharp minimum at 1:1; higher values
    /// keep the matrix crisp when scaled up on a HiDPI surface.
    scale: usize,
    dark: Color,
    light: Option<Color>,
    /// Quiet zone around the modules, in module units. QR needs 4; other uses
    /// may want 0.
    quiet: usize,
    size: Option<f32>,
}

impl Matrix {
    /// Builds from a row-major matrix. Panics if `matrix.len()` is not
    /// `cols * rows` — a mismatched matrix is a caller bug, and a silently
    /// crop-or-pad would print a wrong QR code.
    #[must_use]
    pub fn new(matrix: &[u8], cols: usize, rows: usize) -> Self {
        assert_eq!(
            matrix.len(),
            cols * rows,
            "matrix length {} does not match {cols}x{rows}",
            matrix.len()
        );
        Self {
            matrix: matrix.to_vec(),
            cols,
            rows,
            scale: 1,
            dark: Color::BLACK,
            light: None,
            quiet: 0,
            size: None,
        }
    }

    /// A square QR-style matrix built from one bit per module.
    ///
    /// `bits` is row-major, most significant bit first, `size * size` bits.
    #[must_use]
    pub fn from_bits(bits: &[u8], size: usize) -> Self {
        assert_eq!(
            bits.len(),
            size,
            "expected {size} bytes of bits for {size} modules"
        );
        let mut matrix = Vec::with_capacity(size * size);
        for byte in bits {
            for bit in 0..8 {
                matrix.push((byte >> (7 - bit)) & 1);
            }
        }
        matrix.truncate(size * size);
        Self::new(&matrix, size, size)
    }

    /// Pixels per module; defaults to 1.
    #[must_use]
    pub fn scale(mut self, scale: usize) -> Self {
        self.scale = scale.max(1);
        self
    }

    #[must_use]
    pub fn dark(mut self, color: Color) -> Self {
        self.dark = color;
        self
    }

    /// Background colour; `None` leaves the background transparent so the
    /// surrounding surface shows through.
    #[must_use]
    pub fn light(mut self, color: Color) -> Self {
        self.light = Some(color);
        self
    }

    /// Quiet zone in modules (QR requires 4).
    #[must_use]
    pub fn quiet(mut self, modules: usize) -> Self {
        self.quiet = modules;
        self
    }

    /// Side length in logical pixels (square); by default it grows to
    /// `(cols + 2*quiet) * scale`.
    #[must_use]
    pub fn size(mut self, side: f32) -> Self {
        self.size = Some(side);
        self
    }

    /// Pixel dimensions of the bitmap this matrix rasterizes to.
    #[must_use]
    pub fn pixel_size(&self) -> (u32, u32) {
        let pad = self.quiet * 2;
        let width = (self.cols + pad) * self.scale;
        let height = (self.rows + pad) * self.scale;
        (width.max(1) as u32, height.max(1) as u32)
    }

    /// RGBA pixels, row-major. Sharp by construction: every module is a solid
    /// block of `scale x scale` pixels, and the surfaces on both backends
    /// sample with nearest filtering, so a 1:1 draw is exact.
    #[must_use]
    pub fn rasterize(&self) -> ImageData {
        let (width, height) = self.pixel_size();
        let pad = self.quiet as u32;
        let scale = self.scale as u32;
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                let in_pad = x < pad * scale
                    || y < pad * scale
                    || x >= width - pad * scale
                    || y >= height - pad * scale;
                let cell = if in_pad {
                    0
                } else {
                    let cx = ((x - pad * scale) / scale) as usize;
                    let cy = ((y - pad * scale) / scale) as usize;
                    self.matrix[cy * self.cols + cx]
                };
                let color = if cell != 0 {
                    self.dark
                } else {
                    self.light.unwrap_or(Color::TRANSPARENT)
                };
                rgba.extend_from_slice(&[color.r, color.g, color.b, color.a]);
            }
        }
        ImageData {
            width,
            height,
            rgba,
        }
    }

    /// Handle derived from the matrix CONTENT, so an unchanged matrix maps to
    /// the same handle across frames and a changed one to a new handle. The
    /// runtime's image cache then does the right thing without the app
    /// tracking handles by hand.
    #[must_use]
    pub fn handle(&self) -> ImageHandle {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.cols.hash(&mut hasher);
        self.rows.hash(&mut hasher);
        self.scale.hash(&mut hasher);
        self.quiet.hash(&mut hasher);
        self.matrix.hash(&mut hasher);
        // Colours: the matrix identity must include them, or a theme change
        // would silently reuse the old pixels.
        for color in [self.dark, self.light.unwrap_or(Color::TRANSPARENT)] {
            color.r.hash(&mut hasher);
            color.g.hash(&mut hasher);
            color.b.hash(&mut hasher);
            color.a.hash(&mut hasher);
        }
        ImageHandle(hasher.finish() as u32)
    }
}

impl Widget for Matrix {
    fn build(&self, _theme: &Theme) -> Element {
        let (width, height) = self.pixel_size();
        let side = self.size.unwrap_or(width as f32);
        let ratio = height as f32 / width as f32;
        // One element, one primitive: the whole point of the widget.
        Element::new("matrix")
            .width(side)
            .height(side * ratio)
            .generated_image(self.handle(), ObjectFit::Fill, self.rasterize())
            .role(Role::Image)
            .align(Align::Center)
            .justify(Justify::Center)
    }
}

/// Convenience for a QR-shaped square matrix with the standard quiet zone.
#[must_use]
pub fn qr(matrix: &[u8], size: usize) -> Matrix {
    Matrix::new(matrix, size, size).quiet(4)
}

impl Default for Matrix {
    fn default() -> Self {
        Self::new(&[], 0, 0)
    }
}

impl Matrix {
    /// The logical size the element will take, for layout assertions.
    #[must_use]
    pub fn layout_size(&self) -> Size {
        let (width, height) = self.pixel_size();
        let side = self.size.unwrap_or(width as f32);
        Size::new(side, side * height as f32 / width as f32)
    }
}
