//! Silhouette size transitions, ported from the legacy `.notch` CSS
//! (design.md 3.4): width/height `0.62s cubic-bezier(.2,1.65,.3,1)` — a
//! spring with a slight overshoot — while radius and ears follow the legacy
//! `--spring` (= `--ease-out`) at `0.48s cubic-bezier(.22,1,.36,1)`.

use std::time::Instant;

use crate::geometry::NotchSize;

/// Width/height spring duration (legacy `--resize-spring`).
pub const SHAPE_MS: u64 = 620;
/// Radius/ear duration (legacy `--spring`).
pub const FORM_MS: u64 = 480;

/// Sample a CSS `cubic-bezier(x1, y1, x2, y2)` curve at `t` (0..=1).
/// Y control points may leave 0..=1; that is what makes the spring overshoot.
pub fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    // Newton–Raphson inverts x(u) = t; x stays monotonic for x1, x2 in 0..=1.
    let mut u = t;
    for _ in 0..8 {
        let x = basis(u, x1, x2) - t;
        let slope = basis_slope(u, x1, x2);
        if x.abs() < 1e-5 || slope.abs() < 1e-6 {
            break;
        }
        u = (u - x / slope).clamp(0.0, 1.0);
    }
    basis(u, y1, y2)
}

fn basis(u: f32, c1: f32, c2: f32) -> f32 {
    let v = 1.0 - u;
    3.0 * v * v * u * c1 + 3.0 * v * u * u * c2 + u * u * u
}

fn basis_slope(u: f32, c1: f32, c2: f32) -> f32 {
    let v = 1.0 - u;
    3.0 * v * v * c1 + 6.0 * v * u * (c2 - c1) + 3.0 * u * u * (1.0 - c2)
}

/// One running transition between two silhouette sizes.
#[derive(Clone, Copy)]
pub struct SizeTween {
    from: NotchSize,
    to: NotchSize,
    start: Instant,
}

impl SizeTween {
    pub fn new(from: NotchSize, to: NotchSize, start: Instant) -> Self {
        Self { from, to, start }
    }

    /// The size the transition settles on.
    pub fn target(self) -> NotchSize {
        self.to
    }

    /// Size at `now`, or `None` once both curves have settled on `to`.
    pub fn size_at(self, now: Instant) -> Option<NotchSize> {
        let ms = now.saturating_duration_since(self.start).as_millis() as u64;
        if ms >= SHAPE_MS {
            return None;
        }
        let shape = cubic_bezier(0.2, 1.65, 0.3, 1.0, ms as f32 / SHAPE_MS as f32);
        let form = cubic_bezier(0.22, 1.0, 0.36, 1.0, ms as f32 / FORM_MS as f32);
        Some(NotchSize::new(
            lerp(self.from.body_w, self.to.body_w, shape),
            lerp(self.from.height, self.to.height, shape),
            lerp(self.from.radius, self.to.radius, form),
            lerp(self.from.ear, self.to.ear, form),
        ))
    }
}

fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::geometry::{IDLE, PANEL};

    #[test]
    fn bezier_ends_are_exact() {
        for (x1, y1, x2, y2) in [(0.2, 1.65, 0.3, 1.0), (0.22, 1.0, 0.36, 1.0)] {
            assert!(cubic_bezier(x1, y1, x2, y2, 0.0).abs() < 1e-4);
            assert!((cubic_bezier(x1, y1, x2, y2, 1.0) - 1.0).abs() < 1e-4);
        }
    }

    #[test]
    fn resize_spring_overshoots_then_settles() {
        // The legacy spring briefly passes its target before returning.
        let peak = (0..=100)
            .map(|i| cubic_bezier(0.2, 1.65, 0.3, 1.0, i as f32 / 100.0))
            .fold(0.0f32, f32::max);
        assert!(peak > 1.05, "peak {peak} should overshoot");
        assert!(peak < 1.4, "peak {peak} should stay gentle");
    }

    #[test]
    fn tween_runs_then_reports_done() {
        let start = Instant::now();
        let tween = SizeTween::new(IDLE, PANEL, start);
        let mid = tween.size_at(start + Duration::from_millis(SHAPE_MS / 2));
        let mid = mid.expect("mid-flight size");
        assert!(mid.body_w > IDLE.body_w && mid.body_w < PANEL.body_w * 1.2);
        assert!(tween
            .size_at(start + Duration::from_millis(SHAPE_MS))
            .is_none());
        assert_eq!(tween.target().height, PANEL.height);
    }
}
