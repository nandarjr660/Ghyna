//! Shared silhouette geometry for rendering, window region and hit-testing.
//!
//! Logical units are DIPs (1/96 inch). The silhouette is a top-attached pill
//! with a concave ear of size `ear` on each upper side, matching design.md 4.
//! Window width = body width + 2 * ear, height = window height.

#[derive(Clone, Copy, Debug)]
pub struct NotchSize {
    /// Body width between the two ears (not the whole window).
    pub body_w: f32,
    pub height: f32,
    pub radius: f32,
    pub ear: f32,
}

impl NotchSize {
    pub const fn new(body_w: f32, height: f32, radius: f32, ear: f32) -> Self {
        Self {
            body_w,
            height,
            radius,
            ear,
        }
    }

    pub fn outer_w(&self) -> f32 {
        self.body_w + 2.0 * self.ear
    }
}

/// Logical notch sizes ported from legacy `+page.svelte` SIZES.
pub const TUCKED: NotchSize = NotchSize::new(150.0, 6.0, 4.0, 4.0);
pub const REST: NotchSize = NotchSize::new(150.0, 30.0, 14.0, 10.0);
pub const ISLAND: NotchSize = NotchSize::new(200.0, 30.0, 14.0, 10.0);
pub const CHARGING: NotchSize = NotchSize::new(200.0, 30.0, 14.0, 10.0);
pub const PEEK: NotchSize = NotchSize::new(310.0, 60.0, 19.0, 13.0);
pub const SHOT: NotchSize = NotchSize::new(360.0, 96.0, 24.0, 16.0);
pub const NOTIFY: NotchSize = NotchSize::new(380.0, 72.0, 22.0, 14.0);
pub const CLOCK: NotchSize = NotchSize::new(400.0, 132.0, 30.0, 21.0);
pub const LYRICS: NotchSize = NotchSize::new(500.0, 140.0, 30.0, 21.0);

/// Transitional aliases used by the shell while pages are ported.
pub const IDLE: NotchSize = REST;
pub const PANEL: NotchSize = CLOCK;

fn push_arc(out: &mut Vec<(f32, f32)>, cx: f32, cy: f32, r: f32, a0: f32, a1: f32, steps: u32) {
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        let a = (a0 + (a1 - a0) * t).to_radians();
        out.push((cx + r * a.cos(), cy + r * a.sin()));
    }
}

/// Clockwise outline starting at the top-left corner of the overall window.
pub fn outline(s: &NotchSize) -> Vec<(f32, f32)> {
    let w = s.body_w;
    let h = s.height;
    let r = s.radius;
    let e = s.ear;
    let mut out = Vec::with_capacity(80);
    out.push((0.0, 0.0));

    // Left concave ear: top (0,0) -> body left at (e,e).
    if e > 0.0 {
        push_arc(&mut out, 0.0, e, e, -90.0, 0.0, 16);
    } else {
        out.push((0.0, 0.0));
    }

    // Left body edge down to the bottom-left corner.
    out.push((e, h - r));
    if r > 0.0 {
        push_arc(&mut out, e + r, h - r, r, 180.0, 90.0, 24);
    } else {
        out.push((e, h));
    }

    // Bottom edge to the bottom-right corner.
    out.push((e + w - r, h));
    if r > 0.0 {
        push_arc(&mut out, e + w - r, h - r, r, 90.0, 0.0, 24);
    } else {
        out.push((e + w, h));
    }

    // Right body edge up to the right ear.
    out.push((e + w, e));
    if e > 0.0 {
        push_arc(&mut out, e + w + e, e, e, 180.0, 270.0, 16);
    } else {
        out.push((e + w, 0.0));
    }

    out
}

pub fn contains(s: &NotchSize, x: f32, y: f32) -> bool {
    if x < 0.0 || x > s.outer_w() || y < 0.0 || y > s.height {
        return false;
    }
    let poly = outline(s);
    // Ray casting; points exactly on the boundary are treated as inside.
    let mut inside = false;
    let n = poly.len();
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        let crosses = (yi > y) != (yj > y);
        if crosses {
            let x_at = xi + (y - yi) * (xj - xi) / (yj - yi);
            if x < x_at {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

/// Physical-pixel polygon for CreatePolygonRgn. Coordinates are relative to
/// the window origin (top-left of the overall bounding box).
pub fn region_points(s: &NotchSize, scale: f32) -> Vec<(i32, i32)> {
    outline(s)
        .into_iter()
        .map(|(x, y)| ((x * scale).round() as i32, (y * scale).round() as i32))
        .collect()
}
