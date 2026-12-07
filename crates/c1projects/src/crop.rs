//! A photo's crop in a frame of a layout: how much it is zoomed and which point of it sits
//! at the frame's centre.
//!
//! Kept as zoom and centre rather than as a part of the photo, so it stays right when the
//! frame is moved, resized or the book's format changes: zoom 1 covers the frame whatever
//! its shape, and [`Crop::clamped`] keeps the frame covered (or, zoomed out below 1, the
//! photo centred in it). [`Crop::visible`] gives the part of the photo shown as a
//! [`c1model::Crop`], which `c1image::crop` cuts out as it is.
//!
//! The window computes the same in TypeScript (`app/src/lib/bookCrop.ts`): both are held
//! to the vectors in `crop_vectors.json`, made from the prototype's own formulas.

use serde::{Deserialize, Serialize};

/// The furthest a photo can be zoomed into a frame.
pub const MAX_ZOOM: f64 = 4.0;

/// A photo's crop in a frame. `zoom` 1 covers the frame (the photo's shorter side, as the
/// frame sees it, fills it); below 1 down to [`fit_zoom`], the whole photo shows with paper
/// beside it. `cx`, `cy`: the point of the photo at the frame's centre, 0..1 across and
/// down.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Crop {
    pub zoom: f64,
    pub cx: f64,
    pub cy: f64,
}

impl Default for Crop {
    fn default() -> Self {
        Self { zoom: 1.0, cx: 0.5, cy: 0.5 }
    }
}

/// Where the photo sits in its frame, in fractions of the frame: its size and its top left
/// corner (negative where it runs past the frame).
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Placement {
    pub w: f64,
    pub h: f64,
    pub left: f64,
    pub top: f64,
}

/// The zoom at which the whole photo just fits in a frame of `frame` aspect (width /
/// height); `aspect` is the photo's.
pub fn fit_zoom(aspect: f64, frame: f64) -> f64 {
    (aspect / frame).min(frame / aspect)
}

/// The photo's size, as fractions of the frame, at zoom 1: the side that fits fills it.
fn cover(aspect: f64, frame: f64) -> (f64, f64) {
    if aspect > frame { (aspect / frame, 1.0) } else { (1.0, frame / aspect) }
}

impl Crop {
    /// The crop centred on `subject` (where the photo's subject is, 0..1; its middle when
    /// none is known), covering the frame: what a frame shows until the user crops.
    pub fn centred(subject: Option<[f32; 2]>) -> Self {
        let [cx, cy] = subject.map_or([0.5, 0.5], |[x, y]| [f64::from(x), f64::from(y)]);
        Self { zoom: 1.0, cx, cy }
    }

    /// Whether every part is a finite number in a range a crop can have. A crop that is not
    /// is refused rather than kept.
    pub fn is_valid(&self) -> bool {
        self.zoom.is_finite()
            && self.zoom > 0.0
            && self.zoom <= MAX_ZOOM
            && (0.0..=1.0).contains(&self.cx)
            && (0.0..=1.0).contains(&self.cy)
    }

    /// The crop as a frame shows it: zoomed between [`fit_zoom`] and [`MAX_ZOOM`], and
    /// moved so the photo covers the frame along each side it is longer than the frame
    /// (centred along a side it is shorter). `aspect`: the photo's width / height;
    /// `frame`: the frame's.
    pub fn clamped(&self, aspect: f64, frame: f64) -> Self {
        let zoom = self.zoom.min(MAX_ZOOM).max(fit_zoom(aspect, frame));
        let (w, h) = cover(aspect, frame);
        let (w, h) = (w * zoom, h * zoom);
        let along = |c: f64, size: f64| if size <= 1.0 { 0.5 } else { c.min(1.0 - 0.5 / size).max(0.5 / size) };
        Self { zoom, cx: along(self.cx, w), cy: along(self.cy, h) }
    }

    /// Where the photo sits in the frame with this crop, taken as it is (clamp it first).
    pub fn placement(&self, aspect: f64, frame: f64) -> Placement {
        let (w, h) = cover(aspect, frame);
        let (w, h) = (w * self.zoom, h * self.zoom);
        Placement { w, h, left: 0.5 - self.cx * w, top: 0.5 - self.cy * h }
    }

    /// The part of the photo the frame shows (clamp the crop first), as the photo's model
    /// names a crop: its centre's offset from the photo's centre and its size.
    pub fn visible(&self, aspect: f64, frame: f64) -> c1model::Crop {
        let p = self.placement(aspect, frame);
        c1model::Crop {
            dx: (self.cx - 0.5) as f32,
            dy: (self.cy - 0.5) as f32,
            width: (1.0 / p.w).min(1.0) as f32,
            height: (1.0 / p.h).min(1.0) as f32,
        }
    }

    /// The print resolution, pixels per inch, of a photo `px` pixels wide in a frame
    /// `frame_mm` millimetres wide: what the zoom costs.
    pub fn ppi(&self, aspect: f64, frame: f64, px: f64, frame_mm: f64) -> f64 {
        px / (self.placement(aspect, frame).w * frame_mm / 25.4)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct Vectors {
        vectors: Vec<Vector>,
    }

    #[derive(Deserialize)]
    struct Vector {
        aspect: f64,
        frame: [f64; 2],
        crop: Crop,
        px: f64,
        clamped: Crop,
        placement: P,
        visible: V,
        ppi: f64,
        fit: f64,
    }

    #[derive(Deserialize)]
    struct P {
        w: f64,
        h: f64,
        left: f64,
        top: f64,
    }

    #[derive(Deserialize)]
    struct V {
        dx: f64,
        dy: f64,
        width: f64,
        height: f64,
    }

    fn close(a: f64, b: f64, what: &str, n: usize) {
        assert!((a - b).abs() <= 1e-9 * b.abs().max(1.0), "vector {n}: {what} {a} != {b}");
    }

    #[test]
    fn rust_gives_what_the_shared_vectors_say() {
        let vectors: Vectors = serde_json::from_str(include_str!("../crop_vectors.json")).unwrap();
        assert!(vectors.vectors.len() >= 40);
        for (n, v) in vectors.vectors.iter().enumerate() {
            let frame = v.frame[0] / v.frame[1];
            close(fit_zoom(v.aspect, frame), v.fit, "fit", n);
            let c = v.crop.clamped(v.aspect, frame);
            close(c.zoom, v.clamped.zoom, "zoom", n);
            close(c.cx, v.clamped.cx, "cx", n);
            close(c.cy, v.clamped.cy, "cy", n);
            let p = c.placement(v.aspect, frame);
            close(p.w, v.placement.w, "w", n);
            close(p.h, v.placement.h, "h", n);
            close(p.left, v.placement.left, "left", n);
            close(p.top, v.placement.top, "top", n);
            let seen = c.visible(v.aspect, frame);
            // The model's crop is in f32.
            let near = |a: f32, b: f64, what: &str| assert!((f64::from(a) - b).abs() < 1e-6, "vector {n}: {what}");
            near(seen.dx, v.visible.dx, "dx");
            near(seen.dy, v.visible.dy, "dy");
            near(seen.width, v.visible.width, "width");
            near(seen.height, v.visible.height, "height");
            close(c.ppi(v.aspect, frame, v.px, v.frame[0]), v.ppi, "ppi", n);
            assert!(c.is_valid(), "vector {n}: a clamped crop is one a frame can keep");
        }
    }

    #[test]
    fn a_crop_starts_on_the_subject_and_covers_the_frame() {
        let c = Crop::centred(Some([0.8, 0.3])).clamped(1.5, 0.8);
        assert_eq!(c.zoom, 1.0);
        let p = c.placement(1.5, 0.8);
        assert!(p.left <= 0.0 && p.left + p.w >= 1.0 && p.top <= 0.0 && p.top + p.h >= 1.0, "{p:?}");
        assert_eq!(Crop::centred(None), Crop::default());
        assert!(!Crop { zoom: f64::NAN, ..Crop::default() }.is_valid());
        assert!(!Crop { cx: 1.5, ..Crop::default() }.is_valid());
    }
}
