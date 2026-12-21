//! UpdateHub Advanced Motion Engine (`egui` + `wgpu` + custom WGSL).
//!
//! Provides:
//! - Centralized [`AnimationManager`] with frame-time-based [`Tween`], [`Spring`],
//!   [`PresenceController`], and [`PageTransitionController`].
//! - Windows native reduced-motion detection (`SPI_GETCLIENTAREAANIMATION`).
//! - Hardware-accelerated single-draw-call WGSL ambient canvas effects (`gpu_backdrop`).

pub mod easing;
pub mod gpu_backdrop;
pub mod manager;

pub use easing::{Easing, lerp, lerp_color, scale_around};
pub use gpu_backdrop::{BackdropUniforms, init_gpu_backdrop, paint_gpu_backdrop};
pub use manager::{
    AnimationManager, MotionFrame, PageTransitionController, PresenceController, Spring, Tween,
    animate_badge_pop, animate_hover, animate_hover_and_press, animate_press, animate_scalar,
    current_motion_frame, request_continuous_animation,
};

/// Queries the Windows OS accessibility setting (`SPI_GETCLIENTAREAANIMATION`) to determine
/// whether the user prefers reduced motion ("Animation effects" turned off in Windows Settings).
#[cfg(windows)]
pub fn detect_reduced_motion() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };

    let mut animations_enabled: i32 = 1;
    // SAFETY: `animations_enabled` is a valid aligned 4-byte `BOOL` output buffer for `SPI_GETCLIENTAREAANIMATION`.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut animations_enabled as *mut i32).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
    };
    ok && animations_enabled == 0
}

#[cfg(not(windows))]
pub fn detect_reduced_motion() -> bool {
    false
}
