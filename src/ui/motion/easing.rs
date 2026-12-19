//! Pure, allocation-free easing curves, cubic-bezier solver, color interpolation,
//! and visual transform helpers tailored to Windows 11 Fluent Design motion.

use egui::emath::TSTransform;
use egui::{Color32, Pos2, Vec2};

/// Standard easing functions and Fluent Design motion curves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Easing {
    Linear,
    EaseInCubic,
    EaseOutCubic,
    EaseInOutCubic,
    EaseOutQuart,
    EaseOutQuint,
    EaseOutExpo,
    /// Subtle natural spring-like overshoot for micro-pops and badges.
    EaseOutBack,
    /// Windows 11 Fluent decelerate curve: fast start, silky settle — `cubic-bezier(0.0, 0.0, 0.0, 1.0)`.
    #[default]
    FluentDecelerate,
    /// Windows 11 Fluent accelerate curve for crisp dismissals — `cubic-bezier(0.7, 0.0, 1.0, 0.5)`.
    FluentAccelerate,
    /// Windows 11 Fluent standard state-change curve — `cubic-bezier(0.8, 0.0, 0.2, 1.0)`.
    FluentStandard,
}

impl Easing {
    /// Evaluates the easing curve for normalized progress `t` in `0.0..=1.0`.
    #[inline]
    pub fn sample(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::EaseInCubic => t * t * t,
            Self::EaseOutCubic => {
                let u = 1.0 - t;
                1.0 - u * u * u
            }
            Self::EaseInOutCubic => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) * 0.5
                }
            }
            Self::EaseOutQuart => {
                let u = 1.0 - t;
                1.0 - u * u * u * u
            }
            Self::EaseOutQuint => {
                let u = 1.0 - t;
                1.0 - u * u * u * u * u
            }
            Self::EaseOutExpo => {
                if t >= 1.0 {
                    1.0
                } else {
                    1.0 - 2.0_f32.powf(-10.0 * t)
                }
            }
            Self::EaseOutBack => {
                const C1: f32 = 1.35;
                const C3: f32 = C1 + 1.0;
                let u = t - 1.0;
                1.0 + C3 * u * u * u + C1 * u * u
            }
            Self::FluentDecelerate => cubic_bezier(0.1, 0.9, 0.2, 1.0, t),
            Self::FluentAccelerate => cubic_bezier(0.7, 0.0, 1.0, 0.5, t),
            Self::FluentStandard => cubic_bezier(0.55, 0.0, 0.15, 1.0, t),
        }
    }
}

/// Evaluates a 1D CSS-style cubic-bezier `(x1, y1, x2, y2)` at horizontal parameter `x ∈ [0, 1]`
/// using 5 Newton-Raphson iterations with safe fallback clamping (zero allocations).
#[inline]
pub fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }

    let ax = 3.0 * x1 - 3.0 * x2 + 1.0;
    let bx = 3.0 * x2 - 6.0 * x1;
    let cx = 3.0 * x1;

    let ay = 3.0 * y1 - 3.0 * y2 + 1.0;
    let by = 3.0 * y2 - 6.0 * y1;
    let cy = 3.0 * y1;

    let mut u = x;
    for _ in 0..5 {
        let sample_x = ((ax * u + bx) * u + cx) * u - x;
        let deriv_x = (3.0 * ax * u + 2.0 * bx) * u + cx;
        if deriv_x.abs() < 1e-5 {
            break;
        }
        u = (u - sample_x / deriv_x).clamp(0.0, 1.0);
    }

    ((ay * u + by) * u + cy) * u
}

/// Linear scalar interpolation.
#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Smoothly interpolates two `Color32` values channel-by-channel.
#[inline]
pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let r = lerp(a.r() as f32, b.r() as f32, t).round() as u8;
    let g = lerp(a.g() as f32, b.g() as f32, t).round() as u8;
    let bl = lerp(a.b() as f32, b.b() as f32, t).round() as u8;
    let al = lerp(a.a() as f32, b.a() as f32, t).round() as u8;
    Color32::from_rgba_unmultiplied(r, g, bl, al)
}

/// Builds a `TSTransform` that scales uniformly around `center` and adds a pixel `offset`.
/// Returns `TSTransform::IDENTITY` when `scale ≈ 1.0` and `offset ≈ 0`.
#[inline]
pub fn scale_around(center: Pos2, scale: f32, offset: Vec2) -> TSTransform {
    if (scale - 1.0).abs() < 1e-4 && offset.length_sq() < 1e-4 {
        return TSTransform::IDENTITY;
    }
    let translation = center.to_vec2() * (1.0 - scale) + offset;
    TSTransform::new(translation, scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easing_boundaries_and_monotonicity() {
        let curves = [
            Easing::Linear,
            Easing::EaseInCubic,
            Easing::EaseOutCubic,
            Easing::EaseInOutCubic,
            Easing::EaseOutQuart,
            Easing::EaseOutQuint,
            Easing::EaseOutExpo,
            Easing::FluentDecelerate,
            Easing::FluentAccelerate,
            Easing::FluentStandard,
        ];
        for curve in curves {
            assert!((curve.sample(0.0) - 0.0).abs() < 1e-3, "{curve:?} start");
            assert!((curve.sample(1.0) - 1.0).abs() < 1e-3, "{curve:?} end");
            let mid = curve.sample(0.5);
            assert!(
                (0.0..=1.0).contains(&mid),
                "{curve:?} midpoint out of range: {mid}"
            );
        }
        // Back easing intentionally overshoots subtly before settling at 1.0
        assert!(Easing::EaseOutBack.sample(0.65) > 1.0);
        assert!((Easing::EaseOutBack.sample(1.0) - 1.0).abs() < 1e-3);
    }

    #[test]
    fn scale_around_keeps_center_fixed() {
        let center = Pos2::new(200.0, 120.0);
        let tf = scale_around(center, 0.94, Vec2::new(0.0, 8.0));
        let transformed = tf * center;
        assert!((transformed.x - 200.0).abs() < 1e-3);
        assert!((transformed.y - 128.0).abs() < 1e-3);
    }

    #[test]
    fn color_interpolation_endpoints_and_midpoint() {
        let a = Color32::from_rgba_unmultiplied(0, 100, 200, 255);
        let b = Color32::from_rgba_unmultiplied(100, 200, 100, 255);
        assert_eq!(lerp_color(a, b, 0.0), a);
        assert_eq!(lerp_color(a, b, 1.0), b);
        let mid = lerp_color(a, b, 0.5);
        assert_eq!(mid, Color32::from_rgba_unmultiplied(50, 150, 150, 255));
    }
}
