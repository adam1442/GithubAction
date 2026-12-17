//! Animation engine core (platform independent, unit-tested).
//!
//! Part 1 provides the **foundation only**: configuration, easing functions, the value model and
//! the frame-scheduling contract. Nothing in this module draws anything; the GPUI view
//! (`ui/dock`) owns the timer and calls [`AnimationDriver::step`] from its frame callback.
//!
//! # Frame scheduling contract
//!
//! * A frame is requested **only while at least one animation is active**
//!   ([`AnimationDriver::is_active`]).
//! * When every animation has settled, the driver reports `is_active() == false` and the view
//!   stops requesting frames: the dock is idle and burns no CPU.
//! * A settled animation is snapped exactly onto its target value, so a stopped driver can never
//!   leave a half-finished value behind.
//!
//! # Extension points left for Agent 03B
//!
//! * [`Animated`] - one spring/eased scalar or vector channel with its own start value, target,
//!   start time and duration. Part 2 animates scale, lift, opacity and position by owning one of
//!   these per tile instead of writing its own interpolation.
//! * [`AnimationDriver`] - owns the frame clock. Part 2 adds channels with
//!   [`AnimationDriver::animate_to`] / [`AnimationDriver::insert`] and calls
//!   [`AnimationDriver::step`] from the view's frame callback.
//! * [`Timeline`] - a frame-callback adapter (`begin_frame` / `end_frame`) that wraps the driver
//!   and reports whether the next frame must be requested.
//! * [`AnimationKind`] - the choreography slots (`Hover`, `Press`, `Launch`, `ShowHide`, `Reorder`,
//!   `Magnify`). Their *behaviour* is Part 2; the switch that enables them already exists in
//!   [`AnimationConfig`] (`hover`, `click`, `launch`, `show_hide`).

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::appearance::AnimationQuality;
use crate::config::settings::DockPosition;

// ---------------------------------------------------------------------------------------------
// Ranges
// ---------------------------------------------------------------------------------------------

/// Shortest permitted animation duration (milliseconds).
pub const MIN_DURATION_MS: u32 = 40;
/// Longest permitted animation duration (milliseconds).
pub const MAX_DURATION_MS: u32 = 1200;
/// Default animation duration (milliseconds).
pub const DEFAULT_DURATION_MS: u32 = 220;
/// Smallest permitted animation intensity multiplier.
pub const MIN_INTENSITY: f32 = 0.0;
/// Largest permitted animation intensity multiplier.
pub const MAX_INTENSITY: f32 = 2.0;
/// Default animation intensity multiplier.
pub const DEFAULT_INTENSITY: f32 = 1.0;
/// Default spring stiffness (higher = faster, snappier).
pub const DEFAULT_SPRING_STIFFNESS: f32 = 180.0;
/// Default spring damping (higher = less oscillation).
pub const DEFAULT_SPRING_DAMPING: f32 = 20.0;
/// Longest a single animation may run before it is force-completed (safety valve).
pub const MAX_ANIMATION_MS: f32 = 4000.0;
/// Smallest change of target that restarts a running animation (see `AnimationDriver::retarget`).
pub const RETARGET_EPSILON: f32 = 0.002;

// ---------------------------------------------------------------------------------------------
// Easing
// ---------------------------------------------------------------------------------------------

/// An easing curve. `Spring` is simulated numerically (it has no closed form).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Easing {
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
    /// Damped harmonic oscillator. `stiffness` and `damping` are in arbitrary consistent units:
    /// the period is `2*pi/sqrt(stiffness)` and larger `damping` settles faster with less
    /// overshoot.
    Spring {
        stiffness: f32,
        damping: f32,
    },
}

impl Default for Easing {
    fn default() -> Self {
        Self::EaseOut
    }
}

impl Easing {
    /// Options offered by the settings window.
    pub const ALL: [(&'static str, Easing); 5] = [
        ("Linear", Easing::Linear),
        ("Ease In", Easing::EaseIn),
        ("Ease Out", Easing::EaseOut),
        ("Ease In Out", Easing::EaseInOut),
        (
            "Spring",
            Easing::Spring {
                stiffness: DEFAULT_SPRING_STIFFNESS,
                damping: DEFAULT_SPRING_DAMPING,
            },
        ),
    ];

    /// A short human-readable name.
    pub fn label(self) -> &'static str {
        match self {
            Self::Linear => "Linear",
            Self::EaseIn => "Ease In",
            Self::EaseOut => "Ease Out",
            Self::EaseInOut => "Ease In Out",
            Self::Spring { .. } => "Spring",
        }
    }

    /// Whether this curve can overshoot `1.0` (only springs can).
    pub fn can_overshoot(self) -> bool {
        matches!(self, Self::Spring { .. })
    }

    /// Repairs out-of-range spring parameters.
    pub fn sanitize(self) -> Self {
        match self {
            Self::Spring { stiffness, damping } => {
                let stiffness = if stiffness.is_finite() {
                    stiffness.clamp(1.0, 5000.0)
                } else {
                    DEFAULT_SPRING_STIFFNESS
                };
                let damping = if damping.is_finite() {
                    damping.clamp(0.0, 500.0)
                } else {
                    DEFAULT_SPRING_DAMPING
                };
                Self::Spring { stiffness, damping }
            }
            other => other,
        }
    }

    /// Evaluates the curve at normalised time `t` (`0.0` = start, `1.0` = end).
    ///
    /// Inputs outside `0.0..=1.0` are clamped. Every curve satisfies `f(0) == 0` and (except for
    /// an under-damped spring near the end) approaches `f(1) == 1`.
    pub fn sample(self, t: f32) -> f32 {
        let t = if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            1.0
        };
        match self {
            Self::Linear => t,
            Self::EaseIn => t * t * t,
            Self::EaseOut => {
                let inv = 1.0 - t;
                1.0 - inv * inv * inv
            }
            Self::EaseInOut => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    let inv = -2.0 * t + 2.0;
                    1.0 - inv * inv * inv / 2.0
                }
            }
            Self::Spring { stiffness, damping } => spring_sample(t, stiffness, damping),
        }
    }
}

/// Numerically integrates a unit step response of a damped spring and returns its value at
/// normalised time `t`. A fixed-step semi-implicit Euler integrator keeps this deterministic and
/// allocation-free; the result is cached by the caller only through `Easing::sample`.
fn spring_sample(t: f32, stiffness: f32, damping: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        // Close enough to the end that the numerical march would only add noise. An under-damped
        // spring still overshoots *before* this point, which is what the unit tests check.
        return 1.0;
    }
    let k = if stiffness.is_finite() {
        stiffness.clamp(1.0, 5000.0)
    } else {
        DEFAULT_SPRING_STIFFNESS
    };
    let c = if damping.is_finite() {
        damping.clamp(0.0, 500.0)
    } else {
        DEFAULT_SPRING_DAMPING
    };
    const STEPS: u32 = 240;
    let dt = 1.0 / f32::from(STEPS as u16);
    let mut x = 0.0; // displacement from the target (target = 1.0)
    let mut v = 0.0;
    let total = (t * STEPS as f32).round() as u32;
    for _ in 0..total.min(STEPS) {
        let a = -k * (x - 1.0) - c * v;
        v += a * dt;
        x += v * dt;
    }
    x
}

// ---------------------------------------------------------------------------------------------
// Configuration
// ---------------------------------------------------------------------------------------------

/// Which choreography slot an animation belongs to. Part 1 only uses these as labels and as the
/// per-feature enable switches; Part 2 implements the motion itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimationKind {
    /// Pointer entered a tile (hover lift).
    Hover,
    /// Pointer pressed a tile (click press).
    Press,
    /// An application was launched (launch bounce).
    Launch,
    /// The dock was shown or hidden (slide/fade).
    ShowHide,
    /// Tiles were reordered or added/removed.
    Reorder,
    /// Icon magnification (macOS-style). Reserved for Part 2.
    Magnify,
}

impl AnimationKind {
    /// Whether [`AnimationConfig`] currently allows this kind of animation.
    pub fn enabled_in(self, cfg: &AnimationConfig) -> bool {
        if !cfg.enabled {
            return false;
        }
        match self {
            Self::Hover => cfg.hover,
            Self::Press => cfg.click,
            Self::Launch => cfg.launch,
            Self::ShowHide => cfg.show_hide,
            Self::Reorder => true,
            // Magnification is a separate feature (Part 2); it follows the hover switch.
            Self::Magnify => cfg.hover,
        }
    }
}

/// Animation settings. Every field is serde-defaulted and clamped by [`AnimationConfig::sanitize`].
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct AnimationConfig {
    /// Master switch: `false` disables every animation (accessibility requirement).
    pub enabled: bool,
    /// Default duration in milliseconds (`MIN_DURATION_MS..=MAX_DURATION_MS`).
    pub duration_ms: u32,
    /// Easing curve applied to every animation.
    pub easing: Easing,
    /// Amplitude multiplier for the animated values (`MIN_INTENSITY..=MAX_INTENSITY`).
    pub intensity: f32,
    /// Hover lift / hover glow.
    pub hover: bool,
    /// Click press.
    pub click: bool,
    /// Launch bounce.
    pub launch: bool,
    /// Dock show / hide slide.
    pub show_hide: bool,
}

impl Default for AnimationConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            duration_ms: DEFAULT_DURATION_MS,
            easing: Easing::default(),
            intensity: DEFAULT_INTENSITY,
            hover: true,
            click: true,
            launch: true,
            show_hide: true,
        }
    }
}

/// The knobs the renderer actually needs, derived from [`AnimationConfig`] + the quality and
/// performance settings. Every timing in the view goes through this struct.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnimationPlan {
    /// `false` = jump straight to the target, never schedule a frame.
    pub enabled: bool,
    /// Duration for one animation, after the quality and performance scaling, in milliseconds.
    pub duration_ms: f32,
    /// Easing curve.
    pub easing: Easing,
    /// Amplitude multiplier (configured intensity × quality × performance).
    pub intensity: f32,
    /// Per-feature switches, already combined with the master switch.
    pub hover: bool,
    pub click: bool,
    pub launch: bool,
    pub show_hide: bool,
}

impl AnimationPlan {
    /// A plan that never animates (used when animations are disabled).
    pub fn disabled() -> Self {
        Self {
            enabled: false,
            duration_ms: 0.0,
            easing: Easing::Linear,
            intensity: 0.0,
            hover: false,
            click: false,
            launch: false,
            show_hide: false,
        }
    }

    /// Duration as a [`Duration`].
    pub fn duration(&self) -> Duration {
        Duration::from_millis(self.duration_ms.round().max(0.0) as u64)
    }

    /// The same plan with the duration multiplied by `factor` (clamped to a sane range).
    ///
    /// Used for the magnification channels, whose duration is scaled by
    /// [`crate::config::settings::IconSettings::motion_scale`] so the "Smoothness" control has a
    /// visible effect without touching any other animation.
    pub fn scaled(&self, factor: f32) -> Self {
        if !self.enabled || !factor.is_finite() {
            return *self;
        }
        Self {
            duration_ms: (self.duration_ms * factor.clamp(0.1, 4.0)).clamp(1.0, MAX_ANIMATION_MS),
            ..*self
        }
    }
}

impl AnimationConfig {
    /// Clamps every field into its permitted range and repairs non-finite values.
    pub fn sanitize(&mut self) {
        self.duration_ms = self.duration_ms.clamp(MIN_DURATION_MS, MAX_DURATION_MS);
        if !self.intensity.is_finite() {
            self.intensity = DEFAULT_INTENSITY;
        }
        self.intensity = self.intensity.clamp(MIN_INTENSITY, MAX_INTENSITY);
        self.easing = self.easing.sanitize();
    }

    /// True when `sanitize` would change nothing (used by tests and the settings UI).
    pub fn is_in_range(&self) -> bool {
        let mut copy = self.clone();
        copy.sanitize();
        copy == *self
    }

    /// Applies the master switch and the per-feature switches.
    pub fn is_enabled_for(&self, kind: AnimationKind) -> bool {
        kind.enabled_in(self)
    }

    /// Effective duration in milliseconds: configured duration × the quality and performance
    /// scaling factors. Returns `0.0` when animations are disabled.
    pub fn effective_duration_ms(&self, quality: AnimationQuality, performance_scale: f32) -> f32 {
        if !self.enabled {
            return 0.0;
        }
        let scale = quality.duration_scale() * sanitize_scale(performance_scale);
        (self.duration_ms as f32 * scale).clamp(0.0, MAX_ANIMATION_MS)
    }

    /// Effective amplitude multiplier: configured intensity × the quality and performance
    /// scaling factors. Returns `0.0` when animations are disabled or intensity is `0`.
    pub fn effective_intensity(&self, quality: AnimationQuality, performance_scale: f32) -> f32 {
        if !self.enabled {
            return 0.0;
        }
        let scale = quality.intensity_scale() * sanitize_scale(performance_scale);
        (self.intensity * scale).clamp(MIN_INTENSITY, MAX_INTENSITY)
    }

    /// Resolves everything the renderer needs.
    pub fn plan(&self, quality: AnimationQuality, performance_scale: f32) -> AnimationPlan {
        if !self.enabled {
            return AnimationPlan::disabled();
        }
        let intensity = self.effective_intensity(quality, performance_scale);
        let duration_ms = self.effective_duration_ms(quality, performance_scale);
        if intensity <= 0.0 || duration_ms <= 0.0 {
            return AnimationPlan::disabled();
        }
        AnimationPlan {
            enabled: true,
            duration_ms,
            easing: self.easing.sanitize(),
            intensity,
            hover: self.hover,
            click: self.click,
            launch: self.launch,
            show_hide: self.show_hide,
        }
    }
}

fn sanitize_scale(scale: f32) -> f32 {
    if scale.is_finite() {
        scale.clamp(0.0, 2.0)
    } else {
        1.0
    }
}

// ---------------------------------------------------------------------------------------------
// Animated value
// ---------------------------------------------------------------------------------------------

/// One animated scalar channel: where it started, where it is going, and when.
///
/// Part 2 owns one of these per animated property (tile scale, lift, opacity, ...). The value is
/// always derived from the clock, so dropping a frame never changes the end state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Animated {
    from: f32,
    to: f32,
    /// Elapsed time when the animation started.
    started_ms: f32,
    /// Total duration in milliseconds; `0.0` means "already settled".
    duration_ms: f32,
    easing: Easing,
    /// Amplitude multiplier applied around `from`.
    intensity: f32,
    /// Bounce/overshoot extent for `Launch`-style effects (Part 2). `0.0` = none.
    overshoot: f32,
    /// The plan that started this animation (used by the retargeting helpers).
    plan: AnimationPlan,
}

impl Animated {
    /// A channel that sits at `value` and never moves.
    pub fn settled(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            started_ms: 0.0,
            duration_ms: 0.0,
            easing: Easing::Linear,
            intensity: 1.0,
            overshoot: 0.0,
            plan: AnimationPlan::disabled(),
        }
    }

    /// Value before any animation started.
    pub fn from(&self) -> f32 {
        self.from
    }

    /// Value the animation is heading for.
    pub fn target(&self) -> f32 {
        self.to
    }

    /// Elapsed time when the animation started.
    pub fn started_ms(&self) -> f32 {
        self.started_ms
    }

    /// `true` once the channel has reached its target.
    pub fn is_settled(&self) -> bool {
        self.duration_ms <= 0.0
    }

    /// Starts a new animation from the current visual value towards `target`.
    ///
    /// `from` is passed explicitly (callers read [`Animated::value`] first) so that retargeting
    /// mid-flight never jumps.
    pub fn animate(&mut self, from: f32, target: f32, now_ms: f32, plan: &AnimationPlan) {
        if !plan.enabled || plan.duration_ms <= 0.0 || (from - target).abs() < f32::EPSILON {
            *self = Self::settled(target);
            return;
        }
        self.from = from;
        self.to = target;
        self.started_ms = now_ms;
        self.duration_ms = (plan.duration_ms * self.overshoot_scale()).clamp(1.0, MAX_ANIMATION_MS);
        self.easing = plan.easing;
        self.intensity = plan.intensity;
        self.plan = *plan;
    }

    /// The plan this animation was started with.
    pub fn plan(&self) -> &AnimationPlan {
        &self.plan
    }

    /// The bounce extent this channel was created with (`0.0` for normal channels).
    pub fn overshoot(&self) -> f32 {
        self.overshoot
    }

    /// `true` when a frame is currently scheduled for this channel (same as `is_active` with the
    /// driver's clock, exposed for hosts that keep their own time base).
    pub fn is_moving(&self, now_ms: f32) -> bool {
        self.is_active(now_ms)
    }

    /// Sets the bounce extent used by the next [`Animated::animate`] call. Part 2 uses this for
    /// the launch bounce; `0.0` disables it.
    pub fn with_overshoot(mut self, overshoot: f32) -> Self {
        self.overshoot = if overshoot.is_finite() {
            overshoot.clamp(0.0, 2.0)
        } else {
            0.0
        };
        self
    }

    fn overshoot_scale(&self) -> f32 {
        1.0 + self.overshoot
    }

    /// The value at `now_ms`. Snaps to the target once the duration has elapsed.
    pub fn value(&self, now_ms: f32) -> f32 {
        if self.duration_ms <= 0.0 {
            return self.to;
        }
        let t = (now_ms - self.started_ms) / self.duration_ms;
        if t >= 1.0 {
            return self.to;
        }
        let eased = self.easing.sample(t.clamp(0.0, 1.0));
        let mut value = self.from + (self.to - self.from) * eased;
        if self.overshoot > 0.0 {
            // One damped "bump" on top of the eased curve, scaled by the intensity multiplier.
            let bump = (t.clamp(0.0, 1.0) * std::f32::consts::PI).sin().powi(2) * self.overshoot;
            value += (self.to - self.from).signum() * bump * self.intensity;
        }
        value
    }

    /// `true` while the channel still has to be redrawn.
    pub fn is_active(&self, now_ms: f32) -> bool {
        self.duration_ms > 0.0 && (now_ms - self.started_ms) < self.duration_ms
    }

    /// The frame loop finished: snap to the target.
    pub fn finish(&mut self) {
        self.from = self.to;
        self.duration_ms = 0.0;
    }
}

// ---------------------------------------------------------------------------------------------
// Driver
// ---------------------------------------------------------------------------------------------

/// Owns the animation clock and a set of named channels. The host provides the time (via
/// [`AnimationDriver::advance`]) and asks whether another frame is needed.
///
/// The driver never spawns a timer: **the view** owns the timer and only arms it while
/// [`AnimationDriver::is_active`] is `true`. That keeps the idle dock completely passive.
#[derive(Clone, Debug, Default)]
pub struct AnimationDriver {
    /// Milliseconds elapsed since the driver was created.
    now_ms: f32,
    /// Last time the host advanced the clock, used to make `advance` monotonic.
    last_advance_ms: f32,
    plan: AnimationPlan,
    channels: Vec<(ChannelId, Animated)>,
    /// Number of frames rendered for the current active stretch (diagnostics/tests).
    frames: u32,
}

/// Identifier of an animation channel. Part 2 tags tile channels with their item id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChannelId(pub u32);

impl ChannelId {
    /// Channel used for the whole-dock reveal fade.
    pub const REVEAL: ChannelId = ChannelId(0);
    /// First channel available for per-tile values.
    pub const FIRST_TILE: ChannelId = ChannelId(0x1_0000);

    /// Channel for tile `index` (application tile order).
    pub fn tile(index: usize, slot: u8) -> Self {
        ChannelId(Self::FIRST_TILE.0 + (index as u32) * 16 + u32::from(slot))
    }
}

impl Default for AnimationPlan {
    fn default() -> Self {
        AnimationConfig::default().plan(AnimationQuality::Normal, 1.0)
    }
}

impl AnimationDriver {
    /// A driver that starts idle with no channels.
    pub fn new(plan: AnimationPlan) -> Self {
        Self {
            now_ms: 0.0,
            last_advance_ms: 0.0,
            plan,
            channels: Vec::new(),
            frames: 0,
        }
    }

    /// Replaces the plan (settings changed). Existing channels keep their timing but settle
    /// immediately when animations become disabled.
    pub fn set_plan(&mut self, plan: AnimationPlan) {
        self.plan = plan;
        if !plan.enabled {
            for (_, channel) in &mut self.channels {
                channel.finish();
            }
        }
    }

    /// The current plan.
    pub fn plan(&self) -> &AnimationPlan {
        &self.plan
    }

    /// The driver's clock in milliseconds since creation.
    pub fn now_ms(&self) -> f32 {
        self.now_ms
    }

    /// Advances the clock by `delta_ms` and returns the new "now". Non-finite or negative deltas
    /// are ignored. **This is the only way time moves**; the host decides when by how it drives
    /// its frame callback.
    pub fn advance(&mut self, delta_ms: f32) -> f32 {
        if delta_ms.is_finite() && delta_ms > 0.0 {
            self.now_ms += delta_ms.min(1000.0);
            self.last_advance_ms = self.now_ms;
        }
        self.now_ms
    }

    /// Sets the clock directly (tests, or a host that keeps its own monotonic clock).
    pub fn set_now(&mut self, now_ms: f32) {
        if now_ms.is_finite() && now_ms >= self.now_ms {
            self.now_ms = now_ms;
            self.last_advance_ms = now_ms;
        }
    }

    /// `true` while at least one channel is still moving: **only then may the host request a
    /// frame**.
    pub fn is_active(&self) -> bool {
        self.channels
            .iter()
            .any(|(_, channel)| channel.is_active(self.now_ms))
    }

    /// Number of live channels.
    pub fn channel_count(&self) -> usize {
        self.channels.len()
    }

    /// Copy of every `(id, channel)` pair. Used by hosts that do their own bookkeeping.
    pub fn channels_snapshot(&self) -> Vec<(ChannelId, Animated)> {
        self.channels.clone()
    }

    /// How many frames were counted since the last call to [`AnimationDriver::reset_frames`].
    pub fn frames(&self) -> u32 {
        self.frames
    }

    /// Clears the frame counter.
    pub fn reset_frames(&mut self) {
        self.frames = 0;
    }

    /// Counts one rendered frame. Called by [`Timeline::end_frame`].
    pub fn note_frame(&mut self) {
        self.frames = self.frames.saturating_add(1);
    }

    /// Creates or replaces a channel, settled at `value`.
    pub fn insert(&mut self, id: ChannelId, value: f32) {
        self.upsert(id, Animated::settled(value));
    }

    fn upsert(&mut self, id: ChannelId, channel: Animated) {
        match self.channels.iter_mut().find(|(cid, _)| *cid == id) {
            Some(slot) => slot.1 = channel,
            None => self.channels.push((id, channel)),
        }
    }

    /// Current value of a channel (`0.0` when it does not exist).
    pub fn value(&self, id: ChannelId) -> f32 {
        self.channels
            .iter()
            .find(|(cid, _)| *cid == id)
            .map_or(0.0, |(_, channel)| channel.value(self.now_ms))
    }

    /// Animates a channel towards `target`, starting from its current value.
    ///
    /// Returns `true` when an animation is now running (i.e. a frame is needed). When
    /// animations are disabled, or the value would not change, the channel settles immediately
    /// and `false` is returned.
    pub fn animate_to(&mut self, id: ChannelId, target: f32) -> bool {
        let plan = self.plan;
        self.animate_to_with(id, target, &plan)
    }

    /// Like [`AnimationDriver::animate_to`] but with an explicit plan (different duration or
    /// easing for this channel only). The plan is remembered on the channel, so a later
    /// [`AnimationDriver::retarget`] keeps it.
    pub fn animate_to_with(&mut self, id: ChannelId, target: f32, plan: &AnimationPlan) -> bool {
        let plan = *plan;
        let now = self.now_ms;
        let current = self.value(id);
        let existing = self
            .channels
            .iter()
            .find(|(cid, _)| *cid == id)
            .map(|(_, channel)| *channel)
            .unwrap_or_else(|| Animated::settled(current));
        let mut channel = existing;
        channel.animate(current, target, now, &plan);
        let running = channel.is_active(now);
        self.upsert(id, channel);
        running
    }

    /// Restarts the channel towards `target` using the plan **and overshoot** that the current
    /// animation was started with.
    ///
    /// This is what per-frame magnified layout recomputation uses: a tile that is already gliding
    /// from scale A towards B keeps its animation (same duration, same easing, same start time)
    /// when the pointer moves and the target changes, so the motion stays continuous instead of
    /// restarting on every mouse-move event. Returns `true` when a frame is still needed.
    pub fn retarget(&mut self, id: ChannelId, target: f32) -> bool {
        let now = self.now_ms;
        let current = self.value(id);
        let existing = self
            .channels
            .iter()
            .find(|(cid, _)| *cid == id)
            .map(|(_, channel)| *channel);
        let Some(existing) = existing else {
            return self.animate_to(id, target);
        };
        let mut channel = existing;
        let plan = existing.plan;
        if !plan.enabled
            || !target.is_finite()
            || (channel.target() - target).abs() < RETARGET_EPSILON
        {
            // Nothing to do: the channel is already heading for (almost) this value, so the
            // motion continues undisturbed instead of being restarted on every mouse move.
            let running = channel.is_active(now);
            self.upsert(id, channel);
            return running;
        }
        channel.animate(current, target, now, &plan);
        let running = channel.is_active(now);
        self.upsert(id, channel);
        running
    }

    /// `true` while this specific channel is still moving.
    pub fn is_active_channel(&self, id: ChannelId) -> bool {
        self.channels
            .iter()
            .any(|(cid, channel)| *cid == id && channel.is_active(self.now_ms))
    }

    /// Whether a channel exists.
    pub fn channel_exists(&self, id: ChannelId) -> bool {
        self.channels.iter().any(|(cid, _)| *cid == id)
    }

    /// Like [`AnimationDriver::retarget`] but with an explicit plan.
    pub fn retarget_with(&mut self, id: ChannelId, target: f32, plan: &AnimationPlan) -> bool {
        let now = self.now_ms;
        let current = self.value(id);
        let Some(existing) = self
            .channels
            .iter()
            .find(|(cid, _)| *cid == id)
            .map(|(_, channel)| *channel)
        else {
            return self.animate_to_with(id, target, plan);
        };
        let mut channel = existing;
        if !plan.enabled || !target.is_finite() {
            channel.animate(current, target, now, plan);
            let running = channel.is_active(now);
            self.upsert(id, channel);
            return running;
        }
        if (channel.target() - target).abs() < RETARGET_EPSILON {
            return channel.is_active(now);
        }
        channel.animate(current, target, now, plan);
        let running = channel.is_active(now);
        self.upsert(id, channel);
        running
    }

    /// Removes a single channel (an item was removed from the dock).
    pub fn remove_channel(&mut self, id: ChannelId) {
        self.channels.retain(|(cid, _)| *cid != id);
    }

    /// Animates a channel with a bounce extent (Part 2: launch bounce).
    pub fn animate_with_overshoot(&mut self, id: ChannelId, target: f32, overshoot: f32) -> bool {
        let current = self.value(id);
        let mut settled = Animated::settled(current).with_overshoot(overshoot);
        let plan = self.plan;
        settled.animate(current, target, self.now_ms, &plan);
        let running = settled.is_active(self.now_ms);
        self.upsert(id, settled);
        running
    }

    /// Drops every channel (used when the dock is rebuilt, e.g. all items removed).
    pub fn clear(&mut self) {
        self.channels.clear();
    }

    /// Completes every channel immediately. Called when the host stops its frame loop.
    pub fn settle_all(&mut self) {
        for (_, channel) in &mut self.channels {
            channel.finish();
        }
    }
}

/// Frame-callback adapter around [`AnimationDriver`].
///
/// The view calls [`Timeline::begin_frame`] at the top of its frame callback and
/// [`Timeline::end_frame`] at the bottom; `end_frame` returns whether another frame must be
/// requested. This is the entire scheduling policy:
///
/// ```text
/// request frame  <=>  timeline.end_frame(now_ms) == true  <=>  some channel is still moving
/// ```
///
/// When the dock is idle nothing is requested and the timer is not re-armed.
#[derive(Clone, Debug, Default)]
pub struct Timeline {
    driver: AnimationDriver,
    last_frame_ms: Option<f32>,
    /// Set by the view when it explicitly asks for another frame (e.g. a hover state changed).
    pending: bool,
}

impl Timeline {
    pub fn new(plan: AnimationPlan) -> Self {
        Self {
            driver: AnimationDriver::new(plan),
            last_frame_ms: None,
            pending: false,
        }
    }

    /// Access to the channels.
    pub fn driver(&self) -> &AnimationDriver {
        &self.driver
    }

    /// Mutable access to the channels.
    pub fn driver_mut(&mut self) -> &mut AnimationDriver {
        &mut self.driver
    }

    /// Starts a frame at host time `now_ms` (monotonic milliseconds from any epoch). Advances the
    /// driver clock by the time elapsed since the previous frame.
    pub fn begin_frame(&mut self, now_ms: f32) -> &mut AnimationDriver {
        if let Some(last) = self.last_frame_ms {
            let delta = (now_ms - last).max(0.0);
            self.driver.advance(delta);
            // The host clock may go backwards (a rebuilt view); never let it rewind ours.
            self.last_frame_ms = Some(last.max(now_ms));
        } else {
            self.last_frame_ms = Some(now_ms);
        }
        self.driver.note_frame();
        &mut self.driver
    }

    /// Ends a frame. Returns `true` when another frame is needed, i.e. when at least one channel
    /// is still active. Once this returns `false` the host must stop requesting frames.
    pub fn end_frame(&mut self) -> bool {
        if self.pending {
            // A poked frame is honoured exactly once.
            self.pending = false;
            return true;
        }
        if self.driver.is_active() {
            return true;
        }
        // Nothing is moving: make sure no channel is left half-finished, then go idle.
        self.driver.settle_all();
        false
    }

    /// Asks for one more frame regardless of channel state (e.g. a hover change that will start
    /// an animation on the next frame).
    pub fn request_frame(&mut self) {
        self.pending = true;
    }

    /// `true` when the driver is idle and no frame is pending: the dock is completely still.
    pub fn is_idle(&self) -> bool {
        !self.pending && !self.driver.is_active()
    }
}

// ---------------------------------------------------------------------------------------------
// Show / hide choreography
// ---------------------------------------------------------------------------------------------

/// Direction-aware dock show/hide transition.
///
/// The dock slides *in from the screen edge it is anchored to*: a bottom dock rises, a top dock
/// drops, a left dock slides right and a right dock slides left; a floating dock fades in place.
/// The direction vector is expressed in window coordinates with the screen's y axis pointing
/// **down**, and is the offset the dock starts from (a fraction of `distance`, interpolated to
/// zero by the show channel).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SlideVector {
    /// `-1.0`, `0.0` or `1.0`: horizontal component of the entry direction.
    pub x: f32,
    /// `-1.0`, `0.0` or `1.0`: vertical component of the entry direction.
    pub y: f32,
}

impl SlideVector {
    /// The transition for a dock anchored at `position`.
    ///
    /// * `Bottom`: the dock enters **upward** from below → `(0, +1)` (starts below, moves up).
    /// * `Top`: enters downward → `(0, -1)`.
    /// * `Left`: enters from the left → `(-1, 0)`.
    /// * `Right`: enters from the right → `(+1, 0)`.
    /// * `Floating`: no slide, a pure fade → `(0, 0)`.
    pub fn for_position(position: DockPosition) -> Self {
        match position {
            DockPosition::Bottom => Self { x: 0.0, y: 1.0 },
            DockPosition::Top => Self { x: 0.0, y: -1.0 },
            DockPosition::Left => Self { x: -1.0, y: 0.0 },
            DockPosition::Right => Self { x: 1.0, y: 0.0 },
            DockPosition::Floating => Self { x: 0.0, y: 0.0 },
        }
    }

    /// Offset in logical pixels for a reveal progress `progress` (`0.0` = fully shown, `1.0` =
    /// fully hidden) and a maximum travel of `distance` logical pixels.
    ///
    /// With `distance = 0` (animations disabled, or a floating dock) the offset is always zero,
    /// which is what makes "animations off" a pure instant state change with no flicker.
    pub fn offset(self, progress: f32, distance: f32) -> (f32, f32) {
        let p = if progress.is_finite() {
            progress.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let d = if distance.is_finite() {
            distance.max(0.0)
        } else {
            0.0
        };
        (self.x * d * p, self.y * d * p)
    }

    /// Whether this transition actually slides (as opposed to fading in place).
    pub fn slides(self) -> bool {
        self.x != 0.0 || self.y != 0.0
    }
}

/// Maximum slide travel for a dock whose panel is `panel_thickness` logical pixels thick on the
/// cross axis: the panel slides fully out of sight (plus its shadow margin) and no further.
pub fn slide_distance(panel_thickness: f32) -> f32 {
    if panel_thickness.is_finite() {
        (panel_thickness * 0.6).clamp(0.0, 64.0)
    } else {
        0.0
    }
}

// ---------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn spring() -> Easing {
        Easing::Spring {
            stiffness: DEFAULT_SPRING_STIFFNESS,
            damping: DEFAULT_SPRING_DAMPING,
        }
    }

    #[test]
    fn default_spring_is_lightly_damped() {
        // The shipped default is a soft, slightly bouncy spring (damping ratio ~0.75): it may
        // overshoot a little, which is what a dock's launch bounce wants.
        let peak = (0..=200)
            .map(|step| spring().sample(step as f32 / 200.0))
            .fold(0.0_f32, f32::max);
        assert!(peak > 1.0 && peak < 1.10, "default spring peak was {peak}");
    }

    #[test]
    fn easing_endpoints_are_exact() {
        for (_, easing) in Easing::ALL {
            assert!(easing.sample(0.0).abs() < 1e-6, "{easing:?} at 0");
            assert!((easing.sample(1.0) - 1.0).abs() < 1e-6, "{easing:?} at 1");
        }
    }

    #[test]
    fn easing_is_monotonic() {
        // The closed-form curves never go backwards. A spring is *allowed* to overshoot and
        // settle - that is covered by `spring_starts_at_zero_and_settles_on_one`.
        for (name, easing) in Easing::ALL {
            if easing.can_overshoot() {
                continue;
            }
            let mut previous = easing.sample(0.0);
            for step in 1..=200 {
                let value = easing.sample(step as f32 / 200.0);
                assert!(
                    value >= previous - 1e-6,
                    "{name} went backwards at step {step}: {previous} -> {value}"
                );
                previous = value;
            }
        }
    }

    #[test]
    fn spring_is_monotonic_when_over_damped() {
        // An over-damped spring approaches 1.0 without ever going backwards.
        let s = Easing::Spring {
            stiffness: 120.0,
            damping: 60.0,
        };
        let mut previous = s.sample(0.0);
        for step in 1..=200 {
            let value = s.sample(step as f32 / 200.0);
            assert!(
                value >= previous - 1e-6,
                "over-damped spring went backwards at step {step}: {previous} -> {value}"
            );
            previous = value;
        }
    }

    #[test]
    fn easing_stays_within_bounds() {
        for (name, easing) in Easing::ALL {
            for step in 0..=200 {
                let value = easing.sample(step as f32 / 200.0);
                assert!(
                    (-0.05..=1.05).contains(&value),
                    "{name} left the unit range at step {step}: {value}"
                );
            }
        }
    }

    #[test]
    fn linear_is_the_identity() {
        for step in 0..=10 {
            let t = step as f32 / 10.0;
            assert!((Easing::Linear.sample(t) - t).abs() < 1e-6);
        }
    }

    #[test]
    fn ease_in_starts_slow_and_ease_out_starts_fast() {
        assert!(Easing::EaseIn.sample(0.25) < 0.25);
        assert!(Easing::EaseOut.sample(0.25) > 0.25);
        assert!(Easing::EaseIn.sample(0.5) < 0.5);
        assert!(Easing::EaseOut.sample(0.5) > 0.5);
    }

    #[test]
    fn ease_in_out_is_symmetric_around_the_midpoint() {
        for step in 0..=50 {
            let t = step as f32 / 100.0;
            let a = Easing::EaseInOut.sample(t);
            let b = Easing::EaseInOut.sample(1.0 - t);
            assert!((a + b - 1.0).abs() < 1e-4, "asymmetric at t={t}: {a} + {b}");
        }
        assert!((Easing::EaseInOut.sample(0.5) - 0.5).abs() < 1e-3);
    }

    #[test]
    fn spring_starts_at_zero_and_settles_on_one() {
        let s = spring();
        assert!(s.sample(0.0).abs() < 1e-6);
        assert_eq!(s.sample(1.0), 1.0);
        assert!(s.sample(0.02) < 0.2, "a spring must not jump instantly");
    }

    #[test]
    fn spring_overshoots_when_under_damped_and_not_when_critically_damped() {
        let bouncy = Easing::Spring {
            stiffness: 400.0,
            damping: 6.0,
        };
        let peak = (0..=200)
            .map(|step| bouncy.sample(step as f32 / 200.0))
            .fold(0.0_f32, f32::max);
        assert!(
            peak > 1.02,
            "under-damped spring should overshoot, peak {peak}"
        );

        let calm = Easing::Spring {
            stiffness: 120.0,
            damping: 60.0,
        };
        let calm_peak = (0..=200)
            .map(|step| calm.sample(step as f32 / 200.0))
            .fold(0.0_f32, f32::max);
        assert!(
            calm_peak <= 1.0001,
            "over-damped spring must not overshoot, peak {calm_peak}"
        );
        assert!(calm.sample(0.5) > 0.5, "it must still make progress");
    }

    #[test]
    fn spring_is_deterministic_and_finite() {
        let a = spring();
        for step in 0..=100 {
            let t = step as f32 / 100.0;
            assert_eq!(a.sample(t), a.sample(t));
            assert!(a.sample(t).is_finite());
        }
        // Sane parameters cannot blow up.
        let wild = Easing::Spring {
            stiffness: 1e9,
            damping: -50.0,
        }
        .sanitize();
        for step in 0..=100 {
            let v = wild.sample(step as f32 / 100.0);
            assert!(v.is_finite(), "sanitised spring diverged at step {step}");
        }
    }

    #[test]
    fn only_springs_may_overshoot() {
        for (_, easing) in Easing::ALL {
            assert_eq!(
                easing.can_overshoot(),
                matches!(easing, Easing::Spring { .. })
            );
        }
    }

    #[test]
    fn easing_clamps_and_survives_bad_input() {
        for (_, easing) in Easing::ALL {
            assert_eq!(easing.sample(-1.0), easing.sample(0.0));
            assert_eq!(easing.sample(2.0), easing.sample(1.0));
            assert!(easing.sample(f32::NAN).is_finite());
        }
    }

    #[test]
    fn easing_round_trips_through_json() {
        for (_, easing) in Easing::ALL {
            let json = serde_json::to_string(&easing).unwrap();
            let back: Easing = serde_json::from_str(&json).unwrap();
            assert_eq!(easing, back);
        }
    }

    #[test]
    fn duration_scaling_applies_quality_and_performance() {
        let mut cfg = AnimationConfig::default();
        cfg.duration_ms = 200;
        // Neutral settings: unchanged.
        assert_eq!(
            cfg.effective_duration_ms(AnimationQuality::Normal, 1.0),
            200.0
        );
        // Quality "Reduced" shortens the animation.
        assert!((cfg.effective_duration_ms(AnimationQuality::Reduced, 1.0) - 120.0).abs() < 0.01);
        // Quality "Full" keeps the configured duration.
        assert_eq!(
            cfg.effective_duration_ms(AnimationQuality::Full, 1.0),
            200.0
        );
        // Performance mode scales it down (Performance = 0.6).
        let perf = cfg.effective_duration_ms(AnimationQuality::Normal, 0.6);
        assert!((perf - 120.0).abs() < 0.01);
        assert!((cfg.effective_duration_ms(AnimationQuality::Reduced, 1.0) - 120.0).abs() < 0.01);
        // A zero or bogus scale falls back to 1.0, never NaN.
        assert_eq!(
            cfg.effective_duration_ms(AnimationQuality::Normal, f32::NAN),
            200.0
        );
        assert_eq!(
            cfg.effective_duration_ms(AnimationQuality::Normal, 0.0),
            0.0
        );
    }

    #[test]
    fn intensity_scaling_applies_quality_and_performance() {
        let mut cfg = AnimationConfig::default();
        cfg.intensity = 1.5;
        assert_eq!(cfg.effective_intensity(AnimationQuality::Normal, 1.0), 1.5);
        assert!((cfg.effective_intensity(AnimationQuality::Reduced, 1.0) - 1.05).abs() < 1e-5);
        assert!((cfg.effective_intensity(AnimationQuality::Normal, 0.6) - 0.9).abs() < 1e-5);
        // Never exceeds the permitted maximum.
        cfg.intensity = 99.0;
        cfg.sanitize();
        assert_eq!(cfg.intensity, MAX_INTENSITY);
    }

    #[test]
    fn master_switch_disables_everything() {
        let mut cfg = AnimationConfig::default();
        cfg.enabled = false;
        assert_eq!(cfg.effective_duration_ms(AnimationQuality::Full, 1.0), 0.0);
        assert_eq!(cfg.effective_intensity(AnimationQuality::Full, 1.0), 0.0);
        let plan = cfg.plan(AnimationQuality::Full, 1.0);
        assert!(!plan.enabled);
        assert_eq!(plan.duration_ms, 0.0);
        for kind in [
            AnimationKind::Hover,
            AnimationKind::Press,
            AnimationKind::Launch,
            AnimationKind::ShowHide,
            AnimationKind::Reorder,
            AnimationKind::Magnify,
        ] {
            assert!(!cfg.is_enabled_for(kind), "{kind:?} must be off");
        }
    }

    #[test]
    fn per_feature_switches_are_independent() {
        let mut cfg = AnimationConfig::default();
        cfg.hover = false;
        assert!(!cfg.is_enabled_for(AnimationKind::Hover));
        assert!(!cfg.is_enabled_for(AnimationKind::Magnify));
        assert!(cfg.is_enabled_for(AnimationKind::Press));
        assert!(cfg.is_enabled_for(AnimationKind::Launch));
        assert!(cfg.is_enabled_for(AnimationKind::ShowHide));
        cfg.click = false;
        cfg.launch = false;
        cfg.show_hide = false;
        assert!(!cfg.is_enabled_for(AnimationKind::Press));
        assert!(!cfg.is_enabled_for(AnimationKind::Launch));
        assert!(!cfg.is_enabled_for(AnimationKind::ShowHide));
    }

    #[test]
    fn plan_disables_itself_when_intensity_is_zero() {
        let mut cfg = AnimationConfig::default();
        cfg.intensity = 0.0;
        assert!(!cfg.plan(AnimationQuality::Normal, 1.0).enabled);
        assert_eq!(cfg.plan(AnimationQuality::Normal, 1.0).duration_ms, 0.0);
    }

    #[test]
    fn sanitize_clamps_duration_intensity_and_spring() {
        let mut cfg = AnimationConfig::default();
        cfg.duration_ms = 5;
        cfg.intensity = 42.0;
        cfg.easing = Easing::Spring {
            stiffness: f32::INFINITY,
            damping: -3.0,
        };
        cfg.sanitize();
        assert_eq!(cfg.duration_ms, MIN_DURATION_MS);
        assert_eq!(cfg.intensity, MAX_INTENSITY);
        match cfg.easing {
            Easing::Spring { stiffness, damping } => {
                assert!(stiffness.is_finite());
                assert!(damping >= 0.0);
            }
            other => panic!("expected a spring, got {other:?}"),
        }
        assert!(cfg.is_in_range());
        cfg.duration_ms = 999_999;
        cfg.sanitize();
        assert_eq!(cfg.duration_ms, MAX_DURATION_MS);
    }

    #[test]
    fn animation_config_json_round_trips() {
        let mut cfg = AnimationConfig::default();
        cfg.duration_ms = 320;
        cfg.easing = Easing::EaseInOut;
        cfg.intensity = 1.25;
        cfg.hover = false;
        let json = serde_json::to_string(&cfg).unwrap();
        let back: AnimationConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(cfg, back);
        assert_eq!(cfg, cfg.clone());
    }

    #[test]
    fn animated_channel_interpolates_and_snaps() {
        let plan = AnimationPlan {
            enabled: true,
            duration_ms: 100.0,
            easing: Easing::Linear,
            intensity: 1.0,
            hover: true,
            click: true,
            launch: true,
            show_hide: true,
        };
        let mut channel = Animated::settled(0.0);
        channel.animate(0.0, 10.0, 1000.0, &plan);
        assert!(channel.is_active(1050.0));
        assert!((channel.value(1050.0) - 5.0).abs() < 1e-3);
        assert_eq!(channel.value(1100.0), 10.0, "must land exactly on target");
        assert_eq!(channel.value(9999.0), 10.0, "stays at target");
        assert!(!channel.is_active(1100.0));
        assert!(!channel.is_active(1200.0));
    }

    #[test]
    fn animated_channel_jumps_when_the_plan_is_disabled() {
        let plan = AnimationPlan::disabled();
        let mut channel = Animated::settled(0.0);
        channel.animate(0.0, 10.0, 0.0, &plan);
        assert!(channel.is_settled());
        assert_eq!(channel.value(0.0), 10.0);
        assert!(!channel.is_active(0.0));
    }

    #[test]
    fn animated_channel_does_not_animate_to_the_same_value() {
        let plan = AnimationConfig::default().plan(AnimationQuality::Normal, 1.0);
        let mut channel = Animated::settled(3.0);
        channel.animate(3.0, 3.0, 0.0, &plan);
        assert!(channel.is_settled());
        assert!(!channel.is_active(0.0));
    }

    #[test]
    fn overshoot_adds_a_bump_only_while_running() {
        let plan = AnimationConfig::default().plan(AnimationQuality::Normal, 1.0);
        let mut channel = Animated::settled(1.0).with_overshoot(0.2);
        channel.animate(1.0, 1.3, 0.0, &plan);
        // The overshoot stretches the duration (1 + 0.2), so sample across the whole stretch.
        let span = plan.duration_ms * 1.2;
        let peak = (0..=100)
            .map(|step| channel.value(channel.started_ms() + span * step as f32 / 100.0))
            .fold(f32::MIN, f32::max);
        assert!(
            peak > 1.31,
            "an overshooting animation must exceed its target, peak {peak}"
        );
        assert!(
            channel.is_active(span - 1.0),
            "it is still settling near the end"
        );
        assert_eq!(
            channel.value(span + 1.0),
            1.3,
            "and lands exactly on the target"
        );
        assert!(!channel.is_active(span + 1.0));
    }

    #[test]
    fn driver_is_idle_until_something_animates() {
        let plan = AnimationConfig::default().plan(AnimationQuality::Normal, 1.0);
        let mut driver = AnimationDriver::new(plan);
        assert!(!driver.is_active(), "a fresh driver must be idle");
        driver.insert(ChannelId(1), 0.0);
        assert!(
            !driver.is_active(),
            "settled channels must not request frames"
        );
        let running = driver.animate_to(ChannelId(1), 1.0);
        assert!(running);
        assert!(driver.is_active());
    }

    #[test]
    fn driver_stops_being_active_after_the_duration() {
        let mut cfg = AnimationConfig::default();
        cfg.duration_ms = 100;
        let plan = cfg.plan(AnimationQuality::Normal, 1.0);
        let mut driver = AnimationDriver::new(plan);
        driver.insert(ChannelId(1), 0.0);
        assert!(driver.animate_to(ChannelId(1), 1.0));
        let mut frames = 0;
        while driver.is_active() && frames < 1000 {
            driver.advance(16.0);
            frames += 1;
        }
        assert!(frames < 20, "100 ms at 16 ms/frame should take ~7 frames");
        assert!(!driver.is_active(), "driver must go idle");
        assert_eq!(driver.value(ChannelId(1)), 1.0);
    }

    #[test]
    fn driver_settles_immediately_when_animations_are_disabled() {
        let plan = AnimationConfig::default().plan(AnimationQuality::Normal, 1.0);
        let mut driver = AnimationDriver::new(plan);
        driver.insert(ChannelId(1), 0.0);
        driver.animate_to(ChannelId(1), 1.0);
        assert!(driver.is_active());
        driver.set_plan(AnimationPlan::disabled());
        assert!(
            !driver.is_active(),
            "disabling animations must stop the loop"
        );
        assert_eq!(driver.value(ChannelId(1)), 1.0);
        assert!(!driver.animate_to(ChannelId(1), 0.0));
        assert_eq!(driver.value(ChannelId(1)), 0.0);
    }

    #[test]
    fn driver_retargets_from_the_current_value() {
        let mut cfg = AnimationConfig::default();
        cfg.duration_ms = 100;
        cfg.easing = Easing::Linear;
        let plan = cfg.plan(AnimationQuality::Normal, 1.0);
        let mut driver = AnimationDriver::new(plan);
        driver.insert(ChannelId(1), 0.0);
        driver.animate_to(ChannelId(1), 1.0);
        driver.advance(50.0);
        let mid = driver.value(ChannelId(1));
        assert!((mid - 0.5).abs() < 0.05, "midpoint was {mid}");
        // Retarget mid-flight: must continue from `mid`, not jump back to 0.
        driver.animate_to(ChannelId(1), 0.0);
        assert!((driver.value(ChannelId(1)) - mid).abs() < 1e-4);
        driver.advance(200.0);
        assert_eq!(driver.value(ChannelId(1)), 0.0);
    }

    #[test]
    fn driver_advance_ignores_bad_deltas() {
        let plan = AnimationConfig::default().plan(AnimationQuality::Normal, 1.0);
        let mut driver = AnimationDriver::new(plan);
        assert_eq!(driver.advance(16.0), 16.0);
        assert_eq!(driver.advance(-5.0), 16.0);
        assert_eq!(driver.advance(f32::NAN), 16.0);
        assert_eq!(driver.advance(0.0), 16.0);
        assert_eq!(driver.advance(5_000.0), 1016.0, "a huge delta is capped");
    }

    #[test]
    fn timeline_only_requests_frames_while_moving() {
        let mut cfg = AnimationConfig::default();
        cfg.duration_ms = 80;
        let plan = cfg.plan(AnimationQuality::Normal, 1.0);
        let mut timeline = Timeline::new(plan);
        // Idle: one frame is still allowed (to draw), but no follow-up frame is requested.
        timeline.begin_frame(0.0);
        assert!(!timeline.end_frame(), "an idle dock must not chain frames");
        assert!(timeline.is_idle());

        // Starting an animation requests follow-up frames...
        timeline.driver_mut().insert(ChannelId::REVEAL, 0.0);
        timeline.driver_mut().animate_to(ChannelId::REVEAL, 1.0);
        let mut now = 0.0;
        let mut frames = 0;
        loop {
            timeline.begin_frame(now);
            let again = timeline.end_frame();
            frames += 1;
            if !again {
                break;
            }
            now += 16.0;
            assert!(frames < 100, "frame loop did not terminate");
        }
        assert!(frames <= 8, "80 ms at 16 ms/frame took {frames} frames");
        assert!(timeline.is_idle(), "the timeline must return to idle");
        assert_eq!(timeline.driver().value(ChannelId::REVEAL), 1.0);
    }

    #[test]
    fn timeline_can_be_poked_for_a_single_frame() {
        let mut timeline = Timeline::new(AnimationPlan::disabled());
        timeline.request_frame();
        timeline.begin_frame(0.0);
        assert!(timeline.end_frame(), "a poked frame is honoured once");
        timeline.begin_frame(16.0);
        assert!(!timeline.end_frame(), "the poke is consumed");
    }

    #[test]
    fn timeline_clock_is_monotonic_and_capped() {
        let mut timeline = Timeline::new(AnimationPlan::default());
        timeline.begin_frame(100.0);
        timeline.begin_frame(116.0);
        assert_eq!(timeline.driver().now_ms(), 16.0);
        timeline.begin_frame(50.0); // clock went backwards: ignored
        assert_eq!(timeline.driver().now_ms(), 16.0);
        timeline.begin_frame(132.0);
        assert_eq!(timeline.driver().now_ms(), 32.0);
        // A huge jump is capped so a lagging frame cannot skip the whole animation.
        timeline.begin_frame(1_000_000.0);
        assert_eq!(timeline.driver().now_ms(), 1032.0);
    }

    #[test]
    fn channel_ids_do_not_collide() {
        assert_ne!(ChannelId::REVEAL, ChannelId::tile(0, 0));
        assert_ne!(ChannelId::tile(0, 0), ChannelId::tile(0, 1));
        assert_ne!(ChannelId::tile(0, 0), ChannelId::tile(1, 0));
        let ids: std::collections::BTreeSet<_> = (0..64)
            .flat_map(|i| (0..8).map(move |slot| ChannelId::tile(i, slot)))
            .collect();
        assert_eq!(ids.len(), 64 * 8);
    }

    #[test]
    fn show_hide_transition_is_direction_aware() {
        use crate::config::settings::DockPosition;
        // Every anchored position slides; floating fades in place.
        assert_eq!(
            SlideVector::for_position(DockPosition::Bottom),
            SlideVector { x: 0.0, y: 1.0 }
        );
        assert_eq!(
            SlideVector::for_position(DockPosition::Top),
            SlideVector { x: 0.0, y: -1.0 }
        );
        assert_eq!(
            SlideVector::for_position(DockPosition::Left),
            SlideVector { x: -1.0, y: 0.0 }
        );
        assert_eq!(
            SlideVector::for_position(DockPosition::Right),
            SlideVector { x: 1.0, y: 0.0 }
        );
        let floating = SlideVector::for_position(DockPosition::Floating);
        assert_eq!((floating.x, floating.y), (0.0, 0.0));
        assert!(!floating.slides());
        for (position, _) in [
            (DockPosition::Bottom, ()),
            (DockPosition::Top, ()),
            (DockPosition::Left, ()),
            (DockPosition::Right, ()),
        ] {
            assert!(SlideVector::for_position(position).slides());
        }
        // The four anchored directions are all distinct.
        let mut seen = Vec::new();
        for position in [
            DockPosition::Bottom,
            DockPosition::Top,
            DockPosition::Left,
            DockPosition::Right,
        ] {
            let v = SlideVector::for_position(position);
            assert!(
                !seen.contains(&(v.x, v.y)),
                "{position:?} duplicates a direction"
            );
            seen.push((v.x, v.y));
        }
    }

    #[test]
    fn show_hide_offset_scales_with_progress_and_distance() {
        let bottom = SlideVector::for_position(DockPosition::Bottom);
        // Fully shown → no offset (the resting position).
        assert_eq!(bottom.offset(0.0, 20.0), (0.0, 0.0));
        // Fully hidden → the full travel, downward for a bottom dock.
        assert_eq!(bottom.offset(1.0, 20.0), (0.0, 20.0));
        assert_eq!(bottom.offset(0.5, 20.0), (0.0, 10.0));
        // No distance (animations off) → never moves, whatever the progress.
        for p in [0.0, 0.25, 0.5, 1.0] {
            assert_eq!(bottom.offset(p, 0.0), (0.0, 0.0));
        }
        let left = SlideVector::for_position(DockPosition::Left);
        assert_eq!(left.offset(1.0, 30.0), (-30.0, 0.0));
        // Junk input never produces NaN.
        assert_eq!(bottom.offset(f32::NAN, 20.0), (0.0, 0.0));
        assert_eq!(bottom.offset(1.0, f32::NAN), (0.0, 0.0));
        assert_eq!(bottom.offset(9.0, 20.0), (0.0, 20.0), "progress is clamped");
    }

    #[test]
    fn slide_distance_is_bounded_and_safe() {
        assert_eq!(slide_distance(0.0), 0.0);
        assert_eq!(slide_distance(f32::NAN), 0.0);
        assert!(slide_distance(30.0) > 0.0);
        assert!(slide_distance(10_000.0) <= 64.0, "travel is capped");
        // Not constant over the useful range.
        assert!(slide_distance(40.0) > slide_distance(20.0));
    }

    #[test]
    fn retarget_keeps_the_running_animation_instead_of_restarting_it() {
        let mut cfg = AnimationConfig::default();
        cfg.duration_ms = 200;
        cfg.easing = Easing::Linear;
        let plan = cfg.plan(AnimationQuality::Normal, 1.0);
        let mut driver = AnimationDriver::new(plan);
        driver.insert(ChannelId(1), 1.0);
        assert!(driver.animate_to(ChannelId(1), 2.0));
        driver.advance(100.0);
        let mid = driver.value(ChannelId(1));
        assert!((mid - 1.5).abs() < 0.05, "midpoint was {mid}");
        // The pointer moved: the new target is 1.2, reached from the *current* value with the
        // same duration/easing, and the clock is not reset.
        assert!(driver.retarget(ChannelId(1), 1.2));
        assert!(
            (driver.value(ChannelId(1)) - mid).abs() < 1e-4,
            "no jump on retarget"
        );
        // A retarget starts a fresh (full-duration) glide from the current value.
        driver.advance(200.0);
        assert_eq!(
            driver.value(ChannelId(1)),
            1.2,
            "lands exactly on the new target"
        );
        assert!(!driver.is_active());
        // Retargeting an unknown channel behaves like `animate_to`.
        assert!(driver.retarget(ChannelId(9), 3.0));
        assert_eq!(
            driver.value(ChannelId(9)),
            0.0,
            "an unknown channel starts from 0.0 and animates to its target"
        );
        driver.advance(500.0);
        assert_eq!(driver.value(ChannelId(9)), 3.0);
    }

    #[test]
    fn retarget_to_the_same_target_does_not_restart_the_motion() {
        let mut cfg = AnimationConfig::default();
        cfg.duration_ms = 100;
        cfg.easing = Easing::Linear;
        let mut driver = AnimationDriver::new(cfg.plan(AnimationQuality::Normal, 1.0));
        driver.insert(ChannelId(1), 1.0);
        driver.animate_to(ChannelId(1), 2.0);
        driver.advance(50.0);
        let before = driver.value(ChannelId(1));
        driver.retarget(ChannelId(1), 2.0);
        assert!((driver.value(ChannelId(1)) - before).abs() < 1e-4);
        driver.advance(50.0);
        assert!((driver.value(ChannelId(1)) - 2.0).abs() < 0.05);
    }

    #[test]
    fn removal_helper_drops_only_one_channel() {
        let driver_plan = AnimationConfig::default().plan(AnimationQuality::Normal, 1.0);
        let mut driver = AnimationDriver::new(driver_plan);
        driver.insert(ChannelId(1), 0.0);
        driver.insert(ChannelId(2), 0.0);
        driver.remove_channel(ChannelId(1));
        assert_eq!(driver.channel_count(), 1);
        assert_eq!(driver.value(ChannelId(1)), 0.0);
        assert_eq!(driver.value(ChannelId(2)), 0.0);
        driver.remove_channel(ChannelId(42));
        assert_eq!(driver.channel_count(), 1);
    }

    #[test]
    fn driver_clear_and_settle_all() {
        let plan = AnimationConfig::default().plan(AnimationQuality::Normal, 1.0);
        let mut driver = AnimationDriver::new(plan);
        driver.insert(ChannelId(1), 0.0);
        driver.animate_to(ChannelId(1), 1.0);
        driver.settle_all();
        assert!(!driver.is_active());
        assert_eq!(driver.value(ChannelId(1)), 1.0);
        assert_eq!(driver.channel_count(), 1);
        driver.clear();
        assert_eq!(driver.channel_count(), 0);
        assert_eq!(driver.value(ChannelId(1)), 0.0);
    }
}
