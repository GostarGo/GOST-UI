//! Object-fit maths shared by both backends.
//!
//! One implementation of "which part of the image lands where" is the reason
//! the CPU/GPU parity corpus can assert on images at all: if the two backends
//! each computed their own crop rectangle, a bug there would read as an
//! "AA difference" forever.

use gost_core::geometry::Rect;

use crate::ObjectFit;

/// Which source rectangle an object-fit mode shows, in pixels.
///
/// `Cover` crops the longer axis, `Contain` shrinks to fit (the caller
/// letterboxes the slack with the destination rect), `Fill` shows everything.
#[must_use]
pub fn source_rect(image: (u32, u32), dest: Rect, fit: ObjectFit) -> (f32, f32, f32, f32) {
    let (iw, ih) = (image.0 as f32, image.1 as f32);
    if iw <= 0.0 || ih <= 0.0 || dest.width <= 0.0 || dest.height <= 0.0 {
        return (0.0, 0.0, 0.0, 0.0);
    }
    match fit {
        ObjectFit::Fill => (0.0, 0.0, iw, ih),
        ObjectFit::Contain => (0.0, 0.0, iw, ih),
        ObjectFit::Cover => {
            let dest_ratio = dest.width / dest.height;
            let image_ratio = iw / ih;
            if image_ratio > dest_ratio {
                // Image is wider: crop left and right.
                let keep = ih * dest_ratio;
                let left = (iw - keep) * 0.5;
                (left, 0.0, keep, ih)
            } else {
                // Image is taller: crop top and bottom.
                let keep = iw / dest_ratio;
                let top = (ih - keep) * 0.5;
                (0.0, top, iw, keep)
            }
        }
    }
}

/// Where the source lands inside the destination, in painted pixels.
///
/// `Contain` produces a smaller rect centred in `dest`; `Cover` and `Fill`
/// fill `dest` exactly.
#[must_use]
pub fn destination_rect(image: (u32, u32), dest: Rect, fit: ObjectFit) -> Rect {
    let (iw, ih) = (image.0 as f32, image.1 as f32);
    if iw <= 0.0 || ih <= 0.0 || dest.width <= 0.0 || dest.height <= 0.0 {
        return Rect::ZERO;
    }
    match fit {
        ObjectFit::Cover | ObjectFit::Fill => dest,
        ObjectFit::Contain => {
            let scale = (dest.width / iw).min(dest.height / ih);
            let (w, h) = (iw * scale, ih * scale);
            Rect::new(
                dest.x + (dest.width - w) * 0.5,
                dest.y + (dest.height - h) * 0.5,
                w,
                h,
            )
        }
    }
}
