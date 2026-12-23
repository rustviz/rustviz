//! The arrows' geometric invariants, in one place for the renderer and
//! the corpus checker (D59, lanerev §3.1). The arrow search
//! (`timeline_panel::untangle`) accepts a drawing only by its
//! `ArrowCost`, whose first term is what `findings` reports; the checker
//! (`rustviz-lib/tests/common/geometry.rs`, which includes this file with
//! `#[path]`) reports the same `findings` as its `arrows-overlap`,
//! `heads-or-logos-overlap`, `arrow-along-leg`, `shaft-through-mark`,
//! `arrow-near-dot`, `arrows-end-to-end`, `arrow-in-gutter` and (for
//! logos) `marks-on-one-spot` violations. So no accepted step of the
//! search can add a violation the checker would report, and the two
//! can't drift apart.
//!
//! Plain `std`: the checker builds it outside the plugin. A column is
//! whatever the caller identifies it by (`C`): the renderer's column
//! hash, the checker's `data-rv-var`.

/// A point, and a straight piece of a stroke.
pub type Pt = (f64, f64);
pub type Piece = (Pt, Pt);


pub fn dist(a: Pt, b: Pt) -> f64 {
    (b.0 - a.0).hypot(b.1 - a.1)
}

/// How far `c` is from the segment p–q.
pub fn off_piece(c: Pt, (p, q): Piece) -> f64 {
    let l = dist(p, q);
    let t = if l < 1e-9 { 0.0 } else { (((c.0 - p.0) * (q.0 - p.0) + (c.1 - p.1) * (q.1 - p.1)) / (l * l)).clamp(0.0, 1.0) };
    dist(c, (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t))
}

/// An arc in an arrow's shaft (a hop over a dot): its chord in drawing
/// order, its centre, the point halfway along it, its tangents (unit, in
/// drawing order) at either end, and, for an arc that isn't one of the
/// renderer's level half-circles, straight pieces close enough to it.
#[derive(Clone, Debug)]
pub struct Arc {
    pub center: Pt,
    /// A level half-circle bulging up (smaller y).
    pub up: bool,
}

impl Arc {
    /// A level half-circle of radius `r` over `center`, drawn left to
    /// right when `right`.
    pub fn half_circle(center: Pt, up: bool, right: bool) -> Self {
        let (x, y) = center;
        Arc { center, up,
        }
    }

}

