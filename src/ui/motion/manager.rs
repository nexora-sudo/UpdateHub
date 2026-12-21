//! Centralized `AnimationManager`, frame-time controllers (`Tween`, `Spring`,
//! `PresenceController`, `PageTransitionController`), and lifecycle-managed widget channels.

use crate::core::models::{PerformanceMode, PerformanceSettings};
use crate::ui::components::sidebar::NavPage;
use crate::ui::motion::easing::{Easing, lerp};
use egui::{Context, Id};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Maximum per-frame delta time (50 ms) to prevent jumps after window minimize/resume.
const MAX_FRAME_DT: f32 = 0.05;
/// Number of idle frames before an unused widget animation channel is garbage-collected.
const WIDGET_GC_IDLE_FRAMES: u64 = 120;
/// Idle settle window (seconds) after user interaction before ambient GPU motion sleeps.
const AMBIENT_IDLE_SETTLE_SECS: f32 = 1.2;
/// Frame pacing interval for non-interactive continuous animations in Balanced mode (~30 FPS).
const BALANCED_CONTINUOUS_PACE: Duration = Duration::from_millis(33);
/// Frame pacing interval for active animations when the window is unfocused (~8 FPS).
const UNFOCUSED_CONTINUOUS_PACE: Duration = Duration::from_millis(125);

/// Frame-time-based scalar interpolation controller.
#[derive(Debug, Clone, Copy)]
pub struct Tween {
    from: f32,
    to: f32,
    elapsed: f32,
    duration: f32,
    easing: Easing,
}

impl Tween {
    /// Creates a settled tween already resting at `value`.
    pub const fn settled(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            elapsed: 1.0,
            duration: 1.0,
            easing: Easing::FluentDecelerate,
        }
    }

    /// Starts a new tween from `from` to `to` over `duration` seconds.
    pub fn new(from: f32, to: f32, duration: f32, easing: Easing) -> Self {
        Self {
            from,
            to,
            elapsed: 0.0,
            duration: duration.max(1e-4),
            easing,
        }
    }

    /// Retargets smoothly from the current value to `new_target`.
    pub fn retarget(&mut self, new_target: f32, duration: f32, easing: Easing, instant: bool) {
        if (self.to - new_target).abs() < 1e-4 && self.is_finished() {
            return;
        }
        if instant || duration <= 1e-4 {
            self.from = new_target;
            self.to = new_target;
            self.elapsed = 1.0;
            self.duration = 1.0;
            return;
        }
        self.from = self.value();
        self.to = new_target;
        self.elapsed = 0.0;
        self.duration = duration;
        self.easing = easing;
    }

    /// Advances the tween by `dt` seconds. Returns `true` if still animating.
    #[inline]
    pub fn step(&mut self, dt: f32) -> bool {
        if self.elapsed < self.duration {
            self.elapsed = (self.elapsed + dt.max(0.0)).min(self.duration);
            self.elapsed < self.duration
        } else {
            false
        }
    }

    /// Normalized linear progress in `0.0..=1.0`.
    #[inline]
    pub fn progress(&self) -> f32 {
        (self.elapsed / self.duration).clamp(0.0, 1.0)
    }

    /// Current eased value.
    #[inline]
    pub fn value(&self) -> f32 {
        if self.is_finished() {
            self.to
        } else {
            lerp(self.from, self.to, self.easing.sample(self.progress()))
        }
    }

    #[inline]
    pub fn target(&self) -> f32 {
        self.to
    }

    #[inline]
    pub fn is_finished(&self) -> bool {
        self.elapsed >= self.duration
    }
}

/// Critically/under-damped second-order spring controller with refresh-rate-independent substepping.
#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    pub stiffness: f32,
    pub damping: f32,
    pub precision: f32,
}

impl Spring {
    /// Creates a spring resting at `initial` with custom stiffness and damping.
    pub const fn new(initial: f32, stiffness: f32, damping: f32) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
            stiffness,
            damping,
            precision: 0.001,
        }
    }

    /// Snappy Fluent UI spring for hover/press/indicator transitions.
    pub const fn snappy(initial: f32) -> Self {
        Self::new(initial, 360.0, 32.0)
    }

    /// Smooth, gently settled spring for pointer glow and card elevation.
    pub const fn smooth(initial: f32) -> Self {
        Self::new(initial, 210.0, 26.0)
    }

    /// Updates target (snapping immediately when `reduced_motion` is true).
    #[inline]
    pub fn set_target(&mut self, target: f32, reduced_motion: bool) {
        self.target = target;
        if reduced_motion {
            self.value = target;
            self.velocity = 0.0;
        }
    }

    /// Snaps the spring immediately to `value` with zero velocity.
    #[inline]
    pub fn snap(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    /// Advances the spring physics using fixed-ceiling substeps for identical behavior
    /// at 60Hz, 120Hz, 144Hz, and 240Hz. Returns `true` if still moving.
    pub fn step(&mut self, dt: f32) -> bool {
        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }

        let dt = dt.clamp(0.0, MAX_FRAME_DT);
        if dt <= 0.0 {
            return true;
        }

        // Substep at <= 4 ms to guarantee stability even at low frame rates.
        const MAX_SUBSTEP: f32 = 0.004;
        let steps = ((dt / MAX_SUBSTEP).ceil() as u32).clamp(1, 16);
        let h = dt / steps as f32;

        for _ in 0..steps {
            let displacement = self.value - self.target;
            let accel = -self.stiffness * displacement - self.damping * self.velocity;
            self.velocity += accel * h;
            self.value += self.velocity * h;
        }

        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            false
        } else {
            true
        }
    }

    #[inline]
    pub fn is_settled(&self) -> bool {
        (self.value - self.target).abs() <= self.precision
            && self.velocity.abs() <= self.precision * 4.0
    }
}

/// Lifecycle state machine for animated entrance & dismissal (modals, toasts, banners).
#[derive(Debug, Clone, Copy)]
pub struct PresenceController {
    visible_target: bool,
    progress: f32,
    enter_duration: f32,
    exit_duration: f32,
    enter_easing: Easing,
    exit_easing: Easing,
}

impl PresenceController {
    pub const fn new(enter_duration: f32, exit_duration: f32) -> Self {
        Self {
            visible_target: false,
            progress: 0.0,
            enter_duration,
            exit_duration,
            enter_easing: Easing::FluentDecelerate,
            exit_easing: Easing::FluentAccelerate,
        }
    }

    /// Sets whether the element should be visible and advances its lifecycle by `dt`.
    /// Returns `true` while transitioning.
    pub fn update(&mut self, should_show: bool, dt: f32, reduced_motion: bool) -> bool {
        self.visible_target = should_show;
        if reduced_motion {
            self.progress = if should_show { 1.0 } else { 0.0 };
            return false;
        }

        let target = if should_show { 1.0 } else { 0.0 };
        if (self.progress - target).abs() < 1e-4 {
            self.progress = target;
            return false;
        }

        if should_show {
            self.progress = (self.progress + dt / self.enter_duration.max(1e-4)).min(1.0);
        } else {
            self.progress = (self.progress - dt / self.exit_duration.max(1e-4)).max(0.0);
        }

        (self.progress - target).abs() >= 1e-4
    }

    /// Returns `true` if the widget should remain mounted (either visible or still animating out).
    #[inline]
    pub fn is_mounted(&self) -> bool {
        self.visible_target || self.progress > 0.001
    }

    /// Smoothly eased visibility factor in `0.0..=1.0`.
    #[inline]
    pub fn factor(&self) -> f32 {
        if self.visible_target {
            self.enter_easing.sample(self.progress)
        } else {
            // Mirror exit curve so fade-out accelerates naturally toward 0
            1.0 - self.exit_easing.sample(1.0 - self.progress)
        }
    }

    #[inline]
    pub fn opacity(&self) -> f32 {
        self.factor().clamp(0.0, 1.0)
    }

    /// Subtle Fluent modal scale: enters from `min_scale` → `1.0`, exits `1.0` → `min_scale`.
    #[inline]
    pub fn scale(&self, min_scale: f32) -> f32 {
        lerp(min_scale, 1.0, self.factor())
    }

    /// Subtle vertical slide in pixels (positive = rises upward into place on entrance).
    #[inline]
    pub fn y_offset(&self, travel_px: f32) -> f32 {
        lerp(travel_px, 0.0, self.factor())
    }

    #[inline]
    pub fn is_animating(&self) -> bool {
        let target = if self.visible_target { 1.0 } else { 0.0 };
        (self.progress - target).abs() >= 1e-4
    }
}

/// Manages directional fade + subtle horizontal slide transitions between `NavPage` views.
#[derive(Debug, Clone, Copy)]
pub struct PageTransitionController {
    active_page: NavPage,
    tween: Tween,
    /// `+1.0` slides gently from right -> center; `-1.0` slides gently from left -> center.
    direction: f32,
}

impl PageTransitionController {
    const DURATION_SECS: f32 = 0.22;
    const SLIDE_DISTANCE_PX: f32 = 16.0;

    pub fn new(initial: NavPage) -> Self {
        Self {
            active_page: initial,
            tween: Tween::settled(1.0),
            direction: 1.0,
        }
    }

    fn page_index(page: NavPage) -> usize {
        match page {
            NavPage::Overview => 0,
            NavPage::Applications => 1,
            NavPage::Updates => 2,
            NavPage::History => 3,
            NavPage::Settings => 4,
            NavPage::About => 5,
        }
    }

    /// Notifies the controller of the active page and advances transition timing.
    /// Returns `true` if a page transition is currently in progress.
    pub fn update(&mut self, current: NavPage, dt: f32, reduced_motion: bool) -> bool {
        if current != self.active_page {
            let old_idx = Self::page_index(self.active_page);
            let new_idx = Self::page_index(current);
            self.direction = if new_idx >= old_idx { 1.0 } else { -1.0 };
            self.active_page = current;
            if reduced_motion {
                self.tween = Tween::settled(1.0);
            } else {
                self.tween = Tween::new(0.0, 1.0, Self::DURATION_SECS, Easing::FluentDecelerate);
            }
        }
        self.tween.step(dt)
    }

    /// Current page opacity (`0.0..=1.0`), ramping cleanly on transition.
    #[inline]
    pub fn opacity(&self) -> f32 {
        if self.tween.is_finished() {
            1.0
        } else {
            // Ramp opacity slightly ahead of slide so text becomes legible immediately
            (self.tween.value() * 1.15).clamp(0.0, 1.0)
        }
    }

    /// Subtle horizontal offset in logical pixels (`0.0` when settled).
    #[inline]
    pub fn slide_x(&self) -> f32 {
        if self.tween.is_finished() {
            0.0
        } else {
            (1.0 - self.tween.value()) * Self::SLIDE_DISTANCE_PX * self.direction
        }
    }

    #[inline]
    pub fn is_active(&self) -> bool {
        !self.tween.is_finished()
    }
}

/// Snapshot of frame timing, window visibility, and active performance flags published once
/// per frame to `egui::Context` for zero-overhead widget microinteractions.
#[derive(Debug, Clone, Copy)]
pub struct MotionFrame {
    pub dt: f32,
    pub elapsed: f32,
    pub frame_index: u64,
    pub reduced_motion: bool,
    pub page_transitions: bool,
    pub microinteractions: bool,
    pub card_shadows: bool,
    pub activity_animations: bool,
    pub window_focused: bool,
    pub window_minimized: bool,
}

impl MotionFrame {
    #[inline]
    pub const fn allow_microinteractions(self) -> bool {
        self.microinteractions && !self.reduced_motion && !self.window_minimized
    }

    #[inline]
    pub const fn allow_card_shadows(self) -> bool {
        self.card_shadows && !self.window_minimized
    }

    #[inline]
    pub const fn allow_activity_animations(self) -> bool {
        self.activity_animations && !self.reduced_motion && !self.window_minimized
    }
}

impl Default for MotionFrame {
    fn default() -> Self {
        Self {
            dt: 1.0 / 60.0,
            elapsed: 0.0,
            frame_index: 0,
            reduced_motion: false,
            page_transitions: true,
            microinteractions: true,
            card_shadows: true,
            activity_animations: true,
            window_focused: true,
            window_minimized: false,
        }
    }
}

/// Internal per-widget animation channel stored inside [`WidgetMotionStore`].
#[derive(Debug, Clone, Copy)]
struct WidgetChannel {
    spring: Spring,
    last_touched_frame: u64,
}

/// Per-widget pulse channel for badge value-change micro-pops (zero heap String storage).
#[derive(Debug, Clone, Copy)]
struct BadgePulseChannel {
    last_text_hash: u64,
    pulse: Tween,
    last_touched_frame: u64,
}

/// Shared widget-level microinteraction state synced with [`AnimationManager`] via `egui::Context`.
#[derive(Default, Clone)]
pub(crate) struct WidgetMotionStore {
    pub frame: MotionFrame,
    channels: HashMap<u64, WidgetChannel>,
    badge_pulses: HashMap<u64, BadgePulseChannel>,
    pub any_active_this_frame: bool,
    pub any_pointer_interaction: bool,
    pub continuous_activity_this_frame: bool,
}

impl WidgetMotionStore {
    #[inline]
    fn key(id: Id, salt: u64) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        id.hash(&mut h);
        salt.hash(&mut h);
        h.finish()
    }

    #[inline]
    fn hash_str(text: &str) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        text.hash(&mut h);
        h.finish()
    }

    pub fn clear(&mut self) {
        self.channels.clear();
        self.badge_pulses.clear();
        self.any_active_this_frame = false;
        self.any_pointer_interaction = false;
        self.continuous_activity_this_frame = false;
    }

    pub fn step_spring(
        &mut self,
        id: Id,
        salt: u64,
        target: f32,
        stiffness: f32,
        damping: f32,
    ) -> (f32, bool) {
        self.step_spring_resting(id, salt, target, None, stiffness, damping)
    }

    /// Steps a spring channel lazily: when `evict_at` matches `target` and no channel exists yet,
    /// skips HashMap insertion completely, and evicts the channel once it settles back to rest.
    pub fn step_spring_resting(
        &mut self,
        id: Id,
        salt: u64,
        target: f32,
        evict_at: Option<f32>,
        stiffness: f32,
        damping: f32,
    ) -> (f32, bool) {
        let frame = self.frame;
        if !frame.allow_microinteractions() {
            return (target, false);
        }

        let k = Self::key(id, salt);
        if let Some(rest) = evict_at
            && (target - rest).abs() <= 0.0025
            && !self.channels.contains_key(&k)
        {
            return (rest, false);
        }

        let entry = self.channels.entry(k).or_insert_with(|| {
            let mut s = Spring::new(evict_at.unwrap_or(target), stiffness, damping);
            s.precision = 0.0025;
            WidgetChannel {
                spring: s,
                last_touched_frame: frame.frame_index,
            }
        });
        entry.last_touched_frame = frame.frame_index;
        entry.spring.stiffness = stiffness;
        entry.spring.damping = damping;
        entry.spring.set_target(target, false);
        let moving = entry.spring.step(frame.dt);
        let val = entry.spring.value;

        if moving {
            self.any_active_this_frame = true;
        } else if let Some(rest) = evict_at
            && (val - rest).abs() <= 0.0025
        {
            self.channels.remove(&k);
            return (rest, false);
        }

        (val, moving)
    }

    /// Triggers a subtle pop animation (`0.0 -> 1.0`) whenever a badge's text changes.
    pub fn step_badge_pulse(&mut self, id: Id, text: &str) -> f32 {
        let frame = self.frame;
        if !frame.allow_microinteractions() {
            return 1.0;
        }
        let k = Self::key(id, 0xBADC_E001);
        let text_hash = Self::hash_str(text);
        let entry = self
            .badge_pulses
            .entry(k)
            .or_insert_with(|| BadgePulseChannel {
                last_text_hash: text_hash,
                pulse: Tween::settled(1.0),
                last_touched_frame: frame.frame_index,
            });
        entry.last_touched_frame = frame.frame_index;

        if entry.last_text_hash != text_hash {
            entry.last_text_hash = text_hash;
            entry.pulse = Tween::new(0.0, 1.0, 0.24, Easing::EaseOutBack);
        }
        if entry.pulse.step(frame.dt) {
            self.any_active_this_frame = true;
        }
        entry.pulse.value()
    }

    /// Prunes channels that have not been rendered in `WIDGET_GC_IDLE_FRAMES` frames.
    pub fn gc_stale(&mut self) {
        let current = self.frame.frame_index;
        self.channels
            .retain(|_, ch| current.saturating_sub(ch.last_touched_frame) <= WIDGET_GC_IDLE_FRAMES);
        self.badge_pulses
            .retain(|_, ch| current.saturating_sub(ch.last_touched_frame) <= WIDGET_GC_IDLE_FRAMES);
    }

    #[cfg(test)]
    pub fn channel_count(&self) -> usize {
        self.channels.len() + self.badge_pulses.len()
    }
}

/// Centralized motion engine coordinating frame delta time, page transitions,
/// sidebar indicator physics, modals/toasts presence, theme crossfade, GPU ambient lighting,
/// performance feature gating, background/minimized throttling, and idle-friendly repaint scheduling.
pub struct AnimationManager {
    last_frame_instant: Option<Instant>,
    pub dt: f32,
    pub elapsed: f32,
    pub frame_index: u64,
    pub reduced_motion: bool,
    pub performance: PerformanceSettings,
    pub window_focused: bool,
    pub window_minimized: bool,

    // Centralized application-level controllers
    pub page: PageTransitionController,
    pub sidebar_indicator_y: Spring,
    sidebar_indicator_initialized: bool,
    pub self_update_modal: PresenceController,
    pub uninstall_modal: PresenceController,
    pub toast_presence: PresenceController,
    pub last_toast_content: Option<(bool, String)>,
    pub update_banner_presence: PresenceController,
    pub theme_darkness: Tween,

    // Smooth GPU shader parameters (pointer reveal lighting + scan activity energy + idle sleep)
    pub pointer_x: Spring,
    pub pointer_y: Spring,
    pub scan_energy: Spring,
    pub modal_dim: Spring,
    last_pointer_pos: Option<egui::Pos2>,
    ambient_settle_remaining: f32,
    interactive_active_this_frame: bool,
    ambient_active_this_frame: bool,
}

impl AnimationManager {
    /// Creates a new `AnimationManager` initialized to the initial theme and reduced-motion state.
    pub fn new(initial_dark: bool, reduced_motion: bool) -> Self {
        Self::with_performance(initial_dark, reduced_motion, PerformanceSettings::default())
    }

    /// Creates a new `AnimationManager` with persisted [`PerformanceSettings`].
    pub fn with_performance(
        initial_dark: bool,
        reduced_motion: bool,
        performance: PerformanceSettings,
    ) -> Self {
        let mut sidebar_indicator_y = Spring::new(0.0, 420.0, 34.0);
        sidebar_indicator_y.precision = 0.12;

        let initial_ambient = if reduced_motion
            || (!performance.effective_particles() && !performance.effective_pointer_light())
        {
            0.0
        } else {
            1.0
        };

        Self {
            last_frame_instant: None,
            dt: 1.0 / 60.0,
            elapsed: 0.0,
            frame_index: 0,
            reduced_motion,
            performance,
            window_focused: true,
            window_minimized: false,
            page: PageTransitionController::new(NavPage::Overview),
            sidebar_indicator_y,
            sidebar_indicator_initialized: false,
            self_update_modal: PresenceController::new(0.22, 0.15),
            uninstall_modal: PresenceController::new(0.20, 0.14),
            toast_presence: PresenceController::new(0.22, 0.18),
            last_toast_content: None,
            update_banner_presence: PresenceController::new(0.24, 0.16),
            theme_darkness: Tween::settled(if initial_dark { 1.0 } else { 0.0 }),
            pointer_x: Spring::smooth(0.5),
            pointer_y: Spring::smooth(0.32),
            scan_energy: Spring::smooth(0.0),
            modal_dim: Spring::snappy(0.0),
            last_pointer_pos: None,
            ambient_settle_remaining: initial_ambient,
            interactive_active_this_frame: false,
            ambient_active_this_frame: false,
        }
    }

    /// Applies updated [`PerformanceSettings`] immediately and prunes disabled animation state.
    pub fn set_performance(&mut self, performance: PerformanceSettings, ctx: &Context) {
        self.performance = performance;

        if !self.effective_microinteractions() {
            ctx.data_mut(|data| {
                let store = data.get_temp_mut_or_default::<WidgetMotionStore>(Id::NULL);
                store.clear();
            });
            self.sidebar_indicator_y
                .snap(self.sidebar_indicator_y.target);
        }

        if !self.effective_page_transitions() {
            self.theme_darkness
                .retarget(self.theme_darkness.target(), 0.0, Easing::Linear, true);
            self.page.update(self.page.active_page, 0.0, true);
            self.self_update_modal
                .update(self.self_update_modal.visible_target, 0.0, true);
            self.uninstall_modal
                .update(self.uninstall_modal.visible_target, 0.0, true);
            self.toast_presence
                .update(self.toast_presence.visible_target, 0.0, true);
            self.update_banner_presence.update(
                self.update_banner_presence.visible_target,
                0.0,
                true,
            );
        }

        if !self.performance.gpu_backdrop {
            self.ambient_settle_remaining = 0.0;
            self.scan_energy.snap(0.0);
            self.modal_dim.snap(0.0);
            self.pointer_x.snap(0.5);
            self.pointer_y.snap(0.32);
        } else {
            if !self.effective_pointer_light() {
                self.pointer_x.snap(self.pointer_x.target);
                self.pointer_y.snap(self.pointer_y.target);
            }
            if !self.effective_particles() && !self.effective_pointer_light() {
                self.ambient_settle_remaining = 0.0;
            } else {
                self.ambient_settle_remaining = self.ambient_settle_remaining.max(0.8);
            }
        }

        ctx.request_repaint();
    }

    #[inline]
    pub fn effective_page_transitions(&self) -> bool {
        self.performance.page_transitions && !self.reduced_motion && !self.window_minimized
    }

    #[inline]
    pub fn effective_microinteractions(&self) -> bool {
        self.performance.widget_microinteractions && !self.reduced_motion && !self.window_minimized
    }

    #[inline]
    pub fn effective_card_shadows(&self) -> bool {
        self.performance.card_elevation_shadows && !self.window_minimized
    }

    #[inline]
    pub fn effective_activity_animations(&self) -> bool {
        self.performance.activity_animations && !self.reduced_motion && !self.window_minimized
    }

    #[inline]
    pub fn effective_particles(&self) -> bool {
        self.performance.effective_particles()
            && !self.reduced_motion
            && self.window_focused
            && !self.window_minimized
    }

    #[inline]
    pub fn effective_pointer_light(&self) -> bool {
        self.performance.effective_pointer_light()
            && !self.reduced_motion
            && self.window_focused
            && !self.window_minimized
    }

    #[inline]
    pub fn should_render_gpu_backdrop(&self) -> bool {
        self.performance.gpu_backdrop && !self.window_minimized
    }

    #[inline]
    pub fn effective_particle_intensity(&self) -> f32 {
        if self.effective_particles() {
            0.85
        } else {
            0.0
        }
    }

    #[inline]
    pub fn effective_pointer_light_intensity(&self) -> f32 {
        if self.effective_pointer_light() {
            1.0
        } else {
            0.0
        }
    }

    #[inline]
    pub fn effective_animate_orbs(&self) -> bool {
        self.performance.gpu_backdrop
            && !self.reduced_motion
            && self.window_focused
            && !self.window_minimized
            && (self.performance.effective_particles()
                || self.performance.effective_pointer_light()
                || (self.performance.activity_animations && self.scan_energy.value > 0.01))
    }

    /// Starts a new animation frame: measures clamped wall-clock `dt`, tracks viewport focus/minimize,
    /// steps centralized controllers according to active [`PerformanceSettings`], and publishes
    /// [`MotionFrame`] into `ctx`.
    #[allow(clippy::too_many_arguments)]
    pub fn begin_frame(
        &mut self,
        ctx: &Context,
        current_page: NavPage,
        is_dark: bool,
        is_busy_activity: bool,
        self_update_modal_open: bool,
        uninstall_modal_open: bool,
        toast_active: Option<&(bool, String)>,
        show_update_banner: bool,
    ) {
        let borrowed = toast_active.map(|(ok, msg)| (*ok, msg.as_str()));
        self.begin_frame_borrowed(
            ctx,
            current_page,
            is_dark,
            is_busy_activity,
            self_update_modal_open,
            uninstall_modal_open,
            borrowed,
            show_update_banner,
        );
    }

    /// Zero-allocation variant of [`Self::begin_frame`] borrowing the active toast message slice.
    #[allow(clippy::too_many_arguments)]
    pub fn begin_frame_borrowed(
        &mut self,
        ctx: &Context,
        current_page: NavPage,
        is_dark: bool,
        is_busy_activity: bool,
        self_update_modal_open: bool,
        uninstall_modal_open: bool,
        toast_active: Option<(bool, &str)>,
        show_update_banner: bool,
    ) {
        let now = Instant::now();
        let raw_dt = self
            .last_frame_instant
            .map(|prev| now.saturating_duration_since(prev).as_secs_f32())
            .unwrap_or(1.0 / 60.0);
        self.last_frame_instant = Some(now);
        self.dt = raw_dt.clamp(0.0005, MAX_FRAME_DT);
        self.frame_index = self.frame_index.wrapping_add(1);

        let (minimized, focused, pointer_pos) = ctx.input(|i| {
            let vp = i.viewport();
            (
                vp.minimized.unwrap_or(false),
                vp.focused.unwrap_or(true),
                i.pointer.hover_pos(),
            )
        });
        self.window_minimized = minimized;
        self.window_focused = focused;

        let snap_transitions = !self.effective_page_transitions();
        let allow_pointer_light = self.effective_pointer_light();
        let allow_particles = self.effective_particles();
        let allow_gpu_backdrop = self.should_render_gpu_backdrop();
        let allow_activity = self.effective_activity_animations();

        let mut interactive_active = false;
        let mut ambient_active = false;

        // Track pointer movement ONLY when cursor ambient light is active and the window is focused.
        if allow_pointer_light {
            if let Some(pos) = pointer_pos {
                let moved = self
                    .last_pointer_pos
                    .is_none_or(|prev| prev.distance_sq(pos) > 2.25);
                if moved {
                    let screen_rect = ctx.content_rect();
                    self.last_pointer_pos = Some(pos);
                    let u = ((pos.x - screen_rect.min.x) / screen_rect.width().max(1.0))
                        .clamp(0.0, 1.0);
                    let v = ((pos.y - screen_rect.min.y) / screen_rect.height().max(1.0))
                        .clamp(0.0, 1.0);
                    self.pointer_x.set_target(u, false);
                    self.pointer_y.set_target(v, false);
                    self.ambient_settle_remaining = AMBIENT_IDLE_SETTLE_SECS;
                }
            }
            interactive_active |= self.pointer_x.step(self.dt);
            interactive_active |= self.pointer_y.step(self.dt);
        }

        // Theme crossfade (Dark <-> Light)
        let target_dark = if is_dark { 1.0 } else { 0.0 };
        if (self.theme_darkness.target() - target_dark).abs() > 0.01 {
            self.theme_darkness.retarget(
                target_dark,
                0.24,
                Easing::FluentStandard,
                snap_transitions,
            );
            if allow_particles || allow_pointer_light {
                self.ambient_settle_remaining = AMBIENT_IDLE_SETTLE_SECS;
            }
        }
        interactive_active |= self.theme_darkness.step(self.dt);

        // Page transition
        let page_anim = self.page.update(current_page, self.dt, snap_transitions);
        if page_anim && (allow_particles || allow_pointer_light) {
            self.ambient_settle_remaining = self.ambient_settle_remaining.max(0.9);
        }
        interactive_active |= page_anim;

        // Modal & notification presence lifecycles
        interactive_active |=
            self.self_update_modal
                .update(self_update_modal_open, self.dt, snap_transitions);
        interactive_active |=
            self.uninstall_modal
                .update(uninstall_modal_open, self.dt, snap_transitions);

        if let Some((ok, msg)) = toast_active {
            let changed = self
                .last_toast_content
                .as_ref()
                .is_none_or(|(prev_ok, prev_msg)| *prev_ok != ok || prev_msg != msg);
            if changed {
                self.last_toast_content = Some((ok, msg.to_string()));
            }
        }
        let toast_anim =
            self.toast_presence
                .update(toast_active.is_some(), self.dt, snap_transitions);
        if !self.toast_presence.is_mounted() {
            self.last_toast_content = None;
        }
        interactive_active |= toast_anim;

        interactive_active |=
            self.update_banner_presence
                .update(show_update_banner, self.dt, snap_transitions);

        // Backdrop modal dim & scan/update ambient glow energy (only stepped when GPU backdrop is on)
        if allow_gpu_backdrop {
            let modal_target = if self_update_modal_open || uninstall_modal_open {
                1.0
            } else {
                0.0
            };
            self.modal_dim.set_target(modal_target, snap_transitions);
            interactive_active |= self.modal_dim.step(self.dt);

            let scan_target = if is_busy_activity && allow_activity && focused {
                1.0
            } else {
                0.0
            };
            self.scan_energy
                .set_target(scan_target, !allow_activity || !focused);
            interactive_active |= self.scan_energy.step(self.dt);

            // Advance ambient shader clock ONLY while focused and an animated shader effect is enabled.
            let gpu_scan_wave = is_busy_activity && allow_activity && focused;
            if gpu_scan_wave {
                self.ambient_settle_remaining = self.ambient_settle_remaining.max(0.6);
            }
            if focused
                && (allow_particles || allow_pointer_light || gpu_scan_wave)
                && self.ambient_settle_remaining > 0.0
            {
                let speed =
                    (self.ambient_settle_remaining / AMBIENT_IDLE_SETTLE_SECS).clamp(0.0, 1.0);
                self.elapsed += self.dt * (0.25 + 0.75 * speed);
                self.ambient_settle_remaining = (self.ambient_settle_remaining - self.dt).max(0.0);
                ambient_active = true;
            } else if !focused || minimized {
                self.ambient_settle_remaining = 0.0;
            }
        } else {
            self.ambient_settle_remaining = 0.0;
        }

        self.interactive_active_this_frame = interactive_active;
        self.ambient_active_this_frame = ambient_active;

        // Publish lightweight frame state to context for widget microinteractions
        let frame_snapshot = MotionFrame {
            dt: self.dt,
            elapsed: self.elapsed,
            frame_index: self.frame_index,
            reduced_motion: self.reduced_motion,
            page_transitions: self.performance.page_transitions,
            microinteractions: self.performance.widget_microinteractions,
            card_shadows: self.performance.card_elevation_shadows,
            activity_animations: self.performance.activity_animations,
            window_focused: self.window_focused,
            window_minimized: self.window_minimized,
        };
        ctx.data_mut(|data| {
            let store = data.get_temp_mut_or_default::<WidgetMotionStore>(Id::NULL);
            store.frame = frame_snapshot;
            store.any_active_this_frame = false;
            store.any_pointer_interaction = false;
            store.continuous_activity_this_frame = false;
        });
    }

    /// Updates the smoothly sliding sidebar active indicator target Y coordinate.
    pub fn update_sidebar_indicator(&mut self, target_center_y: f32) -> f32 {
        if !self.sidebar_indicator_initialized || !self.effective_microinteractions() {
            self.sidebar_indicator_y.snap(target_center_y);
            self.sidebar_indicator_initialized = true;
        } else {
            self.sidebar_indicator_y.set_target(target_center_y, false);
            if self.sidebar_indicator_y.step(self.dt) {
                self.interactive_active_this_frame = true;
            }
        }
        self.sidebar_indicator_y.value
    }

    /// Nudges the ambient GPU settle window gently (e.g., on user button click or toggle).
    pub fn pulse_ambient(&mut self) {
        if self.effective_particles() || self.effective_pointer_light() {
            self.ambient_settle_remaining = self.ambient_settle_remaining.max(1.0);
        }
    }

    /// Finishes the frame: collects widget animation activity, runs periodic GC,
    /// and schedules the next frame repaint **only** if visible animations genuinely require it,
    /// automatically throttling or suspending effects when unfocused or minimized.
    pub fn end_frame(&mut self, ctx: &Context, _external_busy: bool) {
        let mut widgets_active = false;
        let mut pointer_interacted = false;
        let mut continuous_activity = false;

        ctx.data_mut(|data| {
            let store = data.get_temp_mut_or_default::<WidgetMotionStore>(Id::NULL);
            widgets_active = store.any_active_this_frame;
            pointer_interacted = store.any_pointer_interaction;
            continuous_activity = store.continuous_activity_this_frame;
            if self.frame_index.is_multiple_of(120) {
                store.gc_stale();
            }
        });

        if pointer_interacted && (self.effective_particles() || self.effective_pointer_light()) {
            self.ambient_settle_remaining = self.ambient_settle_remaining.max(0.9);
        }

        // Never waste GPU/CPU scheduling continuous repaints while minimized; async events still wake UI.
        if self.window_minimized {
            return;
        }

        let interactive_needed = self.interactive_active_this_frame || widgets_active;
        let continuous_needed = self.ambient_active_this_frame || continuous_activity;

        if interactive_needed {
            if self.window_focused {
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(UNFOCUSED_CONTINUOUS_PACE);
            }
        } else if continuous_needed {
            if !self.window_focused {
                ctx.request_repaint_after(UNFOCUSED_CONTINUOUS_PACE);
            } else if self.performance.detected_mode() == PerformanceMode::Balanced {
                ctx.request_repaint_after(BALANCED_CONTINUOUS_PACE);
            } else {
                ctx.request_repaint();
            }
        }
    }

    /// Returns whether any centralized controller is currently animating.
    #[inline]
    pub fn has_active_animations(&self) -> bool {
        self.interactive_active_this_frame || self.ambient_active_this_frame
    }
}

/// Reads the current frame's `MotionFrame` snapshot from `egui::Context`.
pub fn current_motion_frame(ctx: &Context) -> MotionFrame {
    ctx.data(|data| {
        data.get_temp::<WidgetMotionStore>(Id::NULL)
            .map(|s| s.frame)
            .unwrap_or_default()
    })
}

/// Registers that a visible continuous activity animation (spinner, shimmer, ripple) needs pacing.
pub fn request_continuous_animation(ctx: &Context) {
    ctx.data_mut(|data| {
        let store = data.get_temp_mut_or_default::<WidgetMotionStore>(Id::NULL);
        if store.frame.allow_activity_animations() {
            store.continuous_activity_this_frame = true;
        }
    });
}

/// Animates a smooth hover factor (`0.0..=1.0`) for an interactive widget.
/// Allocates zero state when idle or when microinteractions are disabled.
pub fn animate_hover(ctx: &Context, id: Id, hovered: bool) -> f32 {
    ctx.data_mut(|data| {
        let store = data.get_temp_mut_or_default::<WidgetMotionStore>(Id::NULL);
        let (val, moving) = store.step_spring_resting(
            id,
            0xA0B1,
            if hovered { 1.0 } else { 0.0 },
            Some(0.0),
            340.0,
            32.0,
        );
        if moving {
            store.any_pointer_interaction = true;
        }
        val.clamp(0.0, 1.0)
    })
}

/// Animates a snappy press factor (`0.0..=1.0`) for a clickable button or card.
pub fn animate_press(ctx: &Context, id: Id, pressed: bool) -> f32 {
    ctx.data_mut(|data| {
        let store = data.get_temp_mut_or_default::<WidgetMotionStore>(Id::NULL);
        let (val, moving) = store.step_spring_resting(
            id,
            0xA0B2,
            if pressed { 1.0 } else { 0.0 },
            Some(0.0),
            520.0,
            36.0,
        );
        if moving {
            store.any_pointer_interaction = true;
        }
        val.clamp(0.0, 1.0)
    })
}

/// Animates hover and press factors together in a single `egui::Context` lock acquisition.
pub fn animate_hover_and_press(ctx: &Context, id: Id, hovered: bool, pressed: bool) -> (f32, f32) {
    ctx.data_mut(|data| {
        let store = data.get_temp_mut_or_default::<WidgetMotionStore>(Id::NULL);
        if !store.frame.allow_microinteractions() {
            return (
                if hovered { 1.0 } else { 0.0 },
                if pressed { 1.0 } else { 0.0 },
            );
        }
        let (hover_t, h_mov) = store.step_spring_resting(
            id,
            0xA0B1,
            if hovered { 1.0 } else { 0.0 },
            Some(0.0),
            340.0,
            32.0,
        );
        let (press_t, p_mov) = store.step_spring_resting(
            id,
            0xA0B2,
            if pressed { 1.0 } else { 0.0 },
            Some(0.0),
            520.0,
            36.0,
        );
        if h_mov || p_mov {
            store.any_pointer_interaction = true;
        }
        (hover_t.clamp(0.0, 1.0), press_t.clamp(0.0, 1.0))
    })
}

/// Animates an arbitrary scalar smoothly using a spring tied to `(id, salt)`.
pub fn animate_scalar(ctx: &Context, id: Id, salt: u64, target: f32) -> f32 {
    ctx.data_mut(|data| {
        let store = data.get_temp_mut_or_default::<WidgetMotionStore>(Id::NULL);
        store.step_spring(id, salt, target, 260.0, 28.0).0
    })
}

/// Animates a badge micro-pop (`0.0 -> ~1.06 -> 1.0`) whenever its displayed text changes.
pub fn animate_badge_pop(ctx: &Context, id: Id, text: &str) -> f32 {
    ctx.data_mut(|data| {
        let store = data.get_temp_mut_or_default::<WidgetMotionStore>(Id::NULL);
        store.step_badge_pulse(id, text)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tween_interpolates_and_settles() {
        let mut tw = Tween::new(0.0, 100.0, 0.2, Easing::FluentDecelerate);
        assert!(!tw.is_finished());
        assert!((tw.value() - 0.0).abs() < 1e-4);

        assert!(tw.step(0.1));
        assert!(tw.value() > 50.0 && tw.value() < 100.0);

        assert!(!tw.step(0.15));
        assert!(tw.is_finished());
        assert!((tw.value() - 100.0).abs() < 1e-4);
    }

    #[test]
    fn spring_is_refresh_rate_consistent_and_settles() {
        let mut s60 = Spring::snappy(0.0);
        let mut s144 = Spring::snappy(0.0);
        s60.set_target(1.0, false);
        s144.set_target(1.0, false);

        // Simulate 0.15 seconds at 60Hz vs 144Hz
        for _ in 0..9 {
            s60.step(1.0 / 60.0);
        }
        for _ in 0..22 {
            s144.step(1.0 / 144.0);
        }
        assert!(
            (s60.value - s144.value).abs() < 0.05,
            "60Hz ({}) vs 144Hz ({}) diverged",
            s60.value,
            s144.value
        );

        // Ensure it settles cleanly to target within 1 second
        for _ in 0..60 {
            s60.step(1.0 / 60.0);
        }
        assert!(s60.is_settled());
        assert!((s60.value - 1.0).abs() < 1e-4);
    }

    #[test]
    fn presence_controller_handles_enter_and_exit_lifecycle() {
        let mut p = PresenceController::new(0.2, 0.15);
        assert!(!p.is_mounted());

        // Enter
        assert!(p.update(true, 0.1, false));
        assert!(p.is_mounted());
        assert!(p.opacity() > 0.0 && p.opacity() < 1.0);
        assert!(!p.update(true, 0.15, false));
        assert!((p.opacity() - 1.0).abs() < 1e-4);

        // Exit stays mounted while fading out, then unmounts cleanly
        assert!(p.update(false, 0.075, false));
        assert!(p.is_mounted());
        assert!(p.opacity() > 0.0 && p.opacity() < 1.0);
        assert!(!p.update(false, 0.1, false));
        assert!(!p.is_mounted());
        assert!((p.opacity() - 0.0).abs() < 1e-4);
    }

    #[test]
    fn page_transition_direction_and_reduced_motion() {
        let mut ctrl = PageTransitionController::new(NavPage::Overview);
        assert!(!ctrl.is_active());

        // Forward navigation slides from positive X toward 0
        assert!(ctrl.update(NavPage::Updates, 0.016, false));
        assert!(ctrl.slide_x() > 0.0);

        // Backward navigation slides from negative X toward 0
        assert!(ctrl.update(NavPage::Applications, 0.016, false));
        assert!(ctrl.slide_x() < 0.0);

        // Reduced motion snaps instantaneously
        assert!(!ctrl.update(NavPage::Settings, 0.016, true));
        assert!((ctrl.slide_x() - 0.0).abs() < 1e-4);
        assert!((ctrl.opacity() - 1.0).abs() < 1e-4);
    }

    #[test]
    fn widget_motion_store_garbage_collects_stale_channels() {
        let mut store = WidgetMotionStore::default();
        store.frame.frame_index = 1;
        store.step_spring(Id::unique("btn_a"), 1, 1.0, 300.0, 30.0);
        store.step_badge_pulse(Id::unique("badge_a"), "3");
        assert_eq!(store.channel_count(), 2);

        store.frame.frame_index = 250;
        store.gc_stale();
        assert_eq!(store.channel_count(), 0);
    }

    #[test]
    fn lazy_hover_channels_avoid_allocating_when_idle_and_evict_when_settled() {
        let mut store = WidgetMotionStore::default();
        store.frame.frame_index = 1;
        store.frame.dt = 1.0 / 60.0;

        // Idle hover (target == 0.0) should allocate ZERO channels
        let (val, moving) =
            store.step_spring_resting(Id::unique("idle_card"), 0xA0B1, 0.0, Some(0.0), 340.0, 32.0);
        assert_eq!(val, 0.0);
        assert!(!moving);
        assert_eq!(store.channel_count(), 0);

        // Hovering allocates 1 active channel
        let (_, moving_in) =
            store.step_spring_resting(Id::unique("idle_card"), 0xA0B1, 1.0, Some(0.0), 340.0, 32.0);
        assert!(moving_in);
        assert_eq!(store.channel_count(), 1);

        // Returning to 0.0 and settling evicts the channel cleanly (and clamped helpers stay in 0..=1)
        for f in 2..120 {
            store.frame.frame_index = f;
            let (v, _) = store.step_spring_resting(
                Id::unique("idle_card"),
                0xA0B1,
                0.0,
                Some(0.0),
                340.0,
                32.0,
            );
            assert!(v.clamp(0.0, 1.0) >= 0.0 && v.clamp(0.0, 1.0) <= 1.0);
        }
        assert_eq!(store.channel_count(), 0);

        // Disabling microinteractions snaps immediately with zero allocations
        store.frame.microinteractions = false;
        let (snap_val, snap_mov) =
            store.step_spring_resting(Id::unique("off_btn"), 0xA0B1, 1.0, Some(0.0), 340.0, 32.0);
        assert_eq!(snap_val, 1.0);
        assert!(!snap_mov);
        assert_eq!(store.channel_count(), 0);
    }
}
