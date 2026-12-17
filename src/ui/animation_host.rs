//! Drives the shared animation engine from GPUI's frame callback (Windows only).
//!
//! `AppModel` owns one [`AnimationHost`]. The dock view calls [`AnimationHost::begin_frame`] at
//! the top of its render, reads the driver, and calls [`AnimationHost::request_next_frame`] at
//! the end of its render - which schedules the *next* frame **only if** the driver still has an
//! active channel.
//!
//! Consequence: an idle dock schedules **no frames at all**. The chain looks like this:
//!
//! ```text
//! something animates -> view renders -> request_next_frame() -> window.on_next_frame(cb)
//!      cb: note_frame() + cx.notify() -> view renders again -> ... -> end_frame() == false
//!      -> nothing scheduled -> dock is idle again
//! ```
//!
//! # Extension point for Agent 03B
//!
//! Part 2 starts an animation from an event handler (hover, click, launch, add/remove, show/hide)
//! by calling `model.animate_channel(id, target)` (or `animate_channel_with_overshoot`). That
//! call updates the shared [`AnimationDriver`](crate::animation::AnimationDriver) and calls
//! `cx.notify()`, which renders one frame; the frame chain above then runs until the channel
//! settles. No new timer and no new render path is needed.

use std::time::Instant;

use gpui::{App, EntityId, Window};

use crate::animation::{AnimationConfig, AnimationDriver, AnimationPlan, ChannelId, Timeline};
use crate::appearance::{AnimationQuality, GlassConfig};
use crate::config::IconSettings;

/// Owns the frame clock and the animation channels for the whole application.
pub struct AnimationHost {
    timeline: Timeline,
    /// Plan used for the magnification channels: the shared plan with the duration scaled by
    /// `IconSettings::motion_scale` (the "Smoothness" control).
    magnify_plan: AnimationPlan,
    started: Instant,
    /// Number of `on_next_frame` callbacks scheduled (diagnostics).
    scheduled: u32,
    /// Set while a next-frame request is already in flight, so a single frame is never requested
    /// twice.
    in_flight: bool,
    /// Plan the timeline was last configured with; used to avoid needless rebuilds.
    plan: AnimationPlan,
}

impl AnimationHost {
    /// Creates the host from the persisted configuration.
    pub fn new(glass: &GlassConfig, animation: &AnimationConfig, icon: &IconSettings) -> Self {
        let plan = plan_for(glass, animation);
        let magnify_plan = magnify_plan_for(glass, animation, icon);
        let timeline = Timeline::new(plan);
        Self {
            timeline,
            magnify_plan,
            started: Instant::now(),
            scheduled: 0,
            in_flight: false,
            plan,
        }
    }

    /// Re-applies the configuration (called from `AppModel::update_config`). When animations are
    /// switched off the driver settles every channel immediately, which also stops the frame
    /// chain.
    pub fn configure(
        &mut self,
        glass: &GlassConfig,
        animation: &AnimationConfig,
        icon: &IconSettings,
    ) {
        let plan = plan_for(glass, animation);
        self.magnify_plan = magnify_plan_for(glass, animation, icon);
        if plan == self.plan {
            return;
        }
        self.plan = plan;
        self.timeline.driver_mut().set_plan(plan);
    }

    /// `true` when the shared plan currently allows any animation at all.
    pub fn animations_enabled(&self) -> bool {
        self.timeline.driver().plan().enabled
    }

    /// Plan for a magnification channel (duration scaled by the Smoothness control).
    pub fn magnify_plan(&self) -> AnimationPlan {
        self.magnify_plan
    }

    /// Milliseconds since the host was created.
    fn now_ms(&self) -> f32 {
        self.started.elapsed().as_secs_f32() * 1000.0
    }

    /// Starts a frame: advances the animation clock by the real time elapsed since the previous
    /// frame and returns the driver for reading channel values.
    pub fn begin_frame(&mut self) -> &AnimationDriver {
        self.in_flight = false;
        let now = self.now_ms();
        self.timeline.begin_frame(now)
    }

    /// The driver's clock in milliseconds; used to read channel values outside a frame.
    pub fn clock_ms(&mut self) -> f32 {
        let now = self.now_ms();
        self.timeline.begin_frame(now);
        self.timeline.driver().now_ms()
    }

    /// Ends a frame. Returns `true` when another frame is required (some channel is still
    /// moving) and `false` when the dock is idle. **This is the idle-suppression guarantee.**
    pub fn end_frame(&mut self) -> bool {
        self.timeline.end_frame()
    }

    /// `true` while the given channel is still running.
    pub fn channel_active(&self, id: ChannelId) -> bool {
        self.timeline.driver().channel_exists(id) && self.timeline.driver().is_active_channel(id)
    }

    /// `true` when nothing is animating and no frame is pending.
    pub fn is_idle(&self) -> bool {
        self.timeline.is_idle()
    }

    /// Current value of a channel.
    pub fn value(&self, id: ChannelId) -> f32 {
        self.timeline.driver().value(id)
    }

    /// The active plan (duration, easing, intensity, per-feature switches).
    pub fn plan(&self) -> &AnimationPlan {
        self.timeline.driver().plan()
    }

    /// Read-only access to the driver.
    pub fn driver(&self) -> &AnimationDriver {
        self.timeline.driver()
    }

    /// Creates a channel settled at `value`. Idempotent: a channel that already exists keeps its
    /// state, so a re-render never resets an animation in flight.
    pub fn insert_channel(&mut self, id: ChannelId, value: f32) {
        if !self.has_channel(id) {
            self.timeline.driver_mut().insert(id, value);
        }
    }

    /// Whether a channel exists.
    pub fn has_channel(&self, id: ChannelId) -> bool {
        self.channel_ids().contains(&id)
    }

    /// Snapshot of the channel ids currently owned by the driver.
    pub fn channel_ids(&self) -> Vec<ChannelId> {
        self.timeline
            .driver()
            .channels_snapshot()
            .into_iter()
            .map(|(id, _)| id)
            .collect()
    }

    /// Animates a channel towards `target` from its current value. Returns `true` when a frame
    /// chain must be started.
    pub fn animate_to(&mut self, id: ChannelId, target: f32) -> bool {
        self.timeline.driver_mut().animate_to(id, target)
    }

    /// Animates a channel with a bounce extent (`Launch` choreography).
    pub fn animate_with_overshoot(&mut self, id: ChannelId, target: f32, overshoot: f32) -> bool {
        self.timeline
            .driver_mut()
            .animate_with_overshoot(id, target, overshoot)
    }

    /// Animates a channel with an explicit plan (magnification uses the smoothness-scaled plan).
    pub fn animate_to_with(&mut self, id: ChannelId, target: f32, plan: &AnimationPlan) -> bool {
        self.timeline.driver_mut().animate_to_with(id, target, plan)
    }

    /// Updates a channel target without restarting a motion that is already heading there.
    ///
    /// This is the safe way to apply a value that is recomputed every frame (magnification):
    /// unchanged targets are ignored, changed targets start a new glide from the **current**
    /// value, so there is never a jump or a stutter.
    pub fn retarget(&mut self, id: ChannelId, target: f32, plan: &AnimationPlan) -> bool {
        let driver = self.timeline.driver_mut();
        if !driver.channel_exists(id) {
            driver.insert(id, target);
            return false;
        }
        driver.retarget_with(id, target, plan)
    }

    /// Removes one channel (its tile was removed).
    pub fn remove_channel(&mut self, id: ChannelId) {
        self.timeline.driver_mut().remove_channel(id);
    }

    /// Drops every channel (the dock was rebuilt).
    pub fn clear_channels(&mut self) {
        self.timeline.driver_mut().clear();
    }

    /// Completes every channel immediately (dock hidden or animations disabled).
    pub fn settle_all(&mut self) {
        self.timeline.driver_mut().settle_all();
    }

    /// Registers the next-frame callback. GPUI drains it once after the current frame, then
    /// calls `note_frame` + `cx.notify()` so the view renders again. Nothing is scheduled when
    /// [`AnimationHost::end_frame`] returned `false`.
    pub fn request_next_frame(
        &mut self,
        window: &mut Window,
        cx: &mut App,
        entity_id: EntityId,
    ) {
        if self.in_flight {
            return;
        }
        self.in_flight = true;
        self.scheduled = self.scheduled.saturating_add(1);
        window.on_next_frame(move |_window, cx| {
            // One `cx.notify()` per callback: GPUI does not dirty the window for a next-frame
            // callback, so this is what makes the view render again.
            SIGNAL_FRAMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            cx.notify(entity_id);
        });
    }

    /// How many next-frame callbacks were requested since start (tests / diagnostics).
    pub fn scheduled_frames(&self) -> u32 {
        self.scheduled
    }

    /// Resets the diagnostic counter.
    pub fn reset_scheduled_frames(&mut self) {
        self.scheduled = 0;
    }
}

/// Counts how many times a scheduled frame callback actually ran (diagnostics only; the dock
/// never reads it while rendering).
pub static SIGNAL_FRAMES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Plan for magnification channels: the shared plan with the duration scaled by the
/// "Smoothness" control (`0` = snappy 0.5x, `0.5` = 1.0x, `1` = a long 1.7x glide).
pub fn magnify_plan_for(
    glass: &GlassConfig,
    animation: &AnimationConfig,
    icon: &IconSettings,
) -> AnimationPlan {
    plan_for(glass, animation).scaled(icon.motion_scale())
}

/// Resolves the animation plan from the persisted configuration.
///
/// Combines three inputs, exactly as documented in `animation.rs`:
///
/// * the master switch and per-feature switches (`AnimationConfig`),
/// * the configured duration / intensity / easing,
/// * the quality scaling from `AnimationQuality` and the performance scaling from
///   `PerformanceMode::profile().animation_scale`.
pub fn plan_for(glass: &GlassConfig, animation: &AnimationConfig) -> AnimationPlan {
    let performance_scale = glass.performance.profile().animation_scale;
    animation.plan(glass.animation_quality, performance_scale)
}

/// Convenience used by views: the quality level currently configured.
pub fn animation_quality(glass: &GlassConfig) -> AnimationQuality {
    glass.animation_quality
}

/// Default channel for the dock reveal fade (kept here so the view and Part 2 agree on the id).
pub const REVEAL_CHANNEL: ChannelId = ChannelId::REVEAL;
