//! Liquid Glass appearance engine (platform independent, unit-tested).
//!
//! This module owns **everything visual** about the dock surface:
//!
//! * [`GlassConfig`] - the single, serde-serializable appearance configuration (opacity, tint,
//!   blur intensity, saturation, brightness, border, corner radius, shadow, reflection,
//!   highlight, glass colour, appearance mode, performance mode, effect quality knobs).
//! * [`Preset`] - five named presets (Light Glass, Dark Glass, Frosted Glass, Clear Glass,
//!   Solid Performance); each one is a **full** configuration value, not an overlay.
//! * [`GlassResolved`] - the concrete, in-range render parameters derived from a [`GlassConfig`]
//!   by [`GlassConfig::resolve`]. The GPUI layer (`ui/glass.rs`) reads *only* this struct, so
//!   there is exactly one place where appearance settings become pixels and no hard-coded
//!   glass/border/shadow constants in the view.
//! * [`PerformanceMode`] - maps to a [`PerformanceProfile`] (which effects are on, how many
//!   simulated frost layers are allowed, how animation is scaled). The rendering path honours
//!   these flags; they are not decorative.
//!
//! # Honesty about blur
//!
//! GlassDock performs **no live background sampling**: there is no DWM blur-behind, no acrylic
//! and no Mica call. "Blur" here means a *simulated frost*: up to three stacked, very soft
//! translucent layers plus a soft vertical gradient. `docs/rendering.md` describes the exact
//! stack that is rendered.

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------------------------
// Ranges and defaults
// ---------------------------------------------------------------------------------------------

/// Permitted range for the glass opacity (0 = fully transparent, 1 = opaque).
pub const OPACITY_RANGE: (f32, f32) = (0.20, 1.0);
/// Permitted range for the blur (frost) intensity.
pub const BLUR_RANGE: (f32, f32) = (0.0, 1.0);
/// Permitted range for the saturation multiplier.
pub const SATURATION_RANGE: (f32, f32) = (0.0, 2.0);
/// Permitted range for the brightness multiplier.
pub const BRIGHTNESS_RANGE: (f32, f32) = (0.5, 1.5);
/// Permitted range for the border opacity.
pub const BORDER_OPACITY_RANGE: (f32, f32) = (0.0, 1.0);
/// Permitted range for the border thickness (logical px).
pub const BORDER_THICKNESS_RANGE: (f32, f32) = (0.0, 4.0);
/// Permitted range for the panel corner radius (logical px).
pub const CORNER_RADIUS_RANGE: (f32, f32) = (0.0, 64.0);
/// Permitted range for the shadow intensity.
pub const SHADOW_INTENSITY_RANGE: (f32, f32) = (0.0, 1.0);
/// Permitted range for the shadow softness (logical px, used as the blur radius).
pub const SHADOW_SOFTNESS_RANGE: (f32, f32) = (0.0, 64.0);
/// Permitted range for the reflection intensity.
pub const REFLECTION_RANGE: (f32, f32) = (0.0, 1.0);
/// Permitted range for the edge highlight intensity.
pub const HIGHLIGHT_RANGE: (f32, f32) = (0.0, 1.0);

/// Default glass opacity.
pub const DEFAULT_OPACITY: f32 = 0.74;
/// Default blur (frost) intensity.
pub const DEFAULT_BLUR: f32 = 0.55;
/// Default corner radius in logical pixels (matches the historical dock default).
pub const DEFAULT_CORNER_RADIUS: f32 = 22.0;

// ---------------------------------------------------------------------------------------------
// Colour
// ---------------------------------------------------------------------------------------------

/// An sRGB colour with straight alpha, serialized as `{ "r": .., "g": .., "b": .., "a": .. }`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    /// Opaque colour from components.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Colour from components including alpha.
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Packs the colour into GPUI's `0xRRGGBBAA` representation (`gpui::rgba`).
    pub const fn to_u32(self) -> u32 {
        ((self.r as u32) << 24) | ((self.g as u32) << 16) | ((self.b as u32) << 8) | self.a as u32
    }

    /// Same colour with a new alpha derived from a `0.0..=1.0` factor.
    pub fn with_alpha(self, alpha: f32) -> Self {
        Self {
            a: (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
            ..self
        }
    }

    /// Same colour with the stored alpha multiplied by a `0.0..=1.0` factor (kept as-is when the
    /// colour is already translucent).
    pub fn fade(self, factor: f32) -> Self {
        let a = f32::from(self.a) / 255.0 * factor.clamp(0.0, 1.0);
        self.with_alpha(a)
    }

    /// Linear interpolation towards `other` (`t = 0` yields `self`).
    pub fn mix(self, other: Rgba, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let lerp = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
        Self {
            r: lerp(self.r, other.r),
            g: lerp(self.g, other.g),
            b: lerp(self.b, other.b),
            a: lerp(self.a, other.a),
        }
    }

    /// Mixes towards white by `t`.
    pub fn lighten(self, t: f32) -> Self {
        self.mix(Rgba::rgb(255, 255, 255), t)
    }

    /// Mixes towards black by `t`.
    pub fn darken(self, t: f32) -> Self {
        self.mix(Rgba::rgb(0, 0, 0), t)
    }

    /// Perceived luminance in `0.0..=1.0` (Rec. 601 weights).
    pub fn luminance(self) -> f32 {
        (0.299 * f32::from(self.r) + 0.587 * f32::from(self.g) + 0.114 * f32::from(self.b)) / 255.0
    }

    /// Applies a saturation and brightness multiplier to the RGB channels (alpha is preserved).
    ///
    /// Saturation is applied around the pixel's own luminance so that colours keep their
    /// perceived brightness; brightness scales all three channels afterwards.
    pub fn adjust(self, saturation: f32, brightness: f32) -> Self {
        let luma =
            0.299 * f32::from(self.r) + 0.587 * f32::from(self.g) + 0.114 * f32::from(self.b);
        let sat = saturation.clamp(SATURATION_RANGE.0, SATURATION_RANGE.1);
        let bri = brightness.clamp(BRIGHTNESS_RANGE.0, BRIGHTNESS_RANGE.1);
        let channel = |c: u8| {
            let c = f32::from(c);
            let adjusted = (luma + (c - luma) * sat) * bri;
            adjusted.round().clamp(0.0, 255.0) as u8
        };
        Self {
            r: channel(self.r),
            g: channel(self.g),
            b: channel(self.b),
            a: self.a,
        }
    }
}

/// Every preset as `(preset, label)`, in the order the settings window lists them.
pub const PRESET_VALUES: [(Preset, &str); 5] = Preset::ALL;

/// Ready-made glass colours offered by the settings window ("Glass color").
pub const GLASS_SWATCHES: [(&str, Rgba); 6] = [
    ("Graphite", Rgba::rgb(0x2c, 0x31, 0x3e)),
    ("Slate Blue", Rgba::rgb(0x2a, 0x3c, 0x60)),
    ("Ocean", Rgba::rgb(0x21, 0x4c, 0x58)),
    ("Violet", Rgba::rgb(0x3b, 0x30, 0x5c)),
    ("Warm Sand", Rgba::rgb(0x55, 0x47, 0x3a)),
    ("Frost White", Rgba::rgb(0xdc, 0xe3, 0xef)),
];

// ---------------------------------------------------------------------------------------------
// Enums
// ---------------------------------------------------------------------------------------------

/// Appearance mode: forced light, forced dark or follow Windows.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AppearanceMode {
    /// Follow the Windows "app mode" (registry value `AppsUseLightTheme`).
    #[default]
    Auto,
    Light,
    Dark,
}

impl AppearanceMode {
    pub const ALL: [(Self, &'static str); 3] = [
        (Self::Light, "Light"),
        (Self::Dark, "Dark"),
        (Self::Auto, "Auto"),
    ];

    /// Resolves the mode to "should the surface be dark?".
    pub fn is_dark(self, system_dark: bool) -> bool {
        match self {
            Self::Light => false,
            Self::Dark => true,
            Self::Auto => system_dark,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Light => "Light",
            Self::Dark => "Dark",
            Self::Auto => "Auto",
        }
    }
}

/// Trade-off between visual richness and resource usage.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PerformanceMode {
    /// Cheapest path: no frost layers, no reflection, small shadow, reduced animation.
    Performance,
    /// Moderate transparency, one frost layer, controlled shadow.
    #[default]
    Balanced,
    /// Full effect stack: three frost layers, reflection, richer shadow.
    Quality,
}

impl PerformanceMode {
    pub const ALL: [(Self, &'static str); 3] = [
        (Self::Performance, "Performance"),
        (Self::Balanced, "Balanced"),
        (Self::Quality, "Quality"),
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Performance => "Performance",
            Self::Balanced => "Balanced",
            Self::Quality => "Quality",
        }
    }

    /// The concrete feature flags the renderer must honour.
    pub fn profile(self) -> PerformanceProfile {
        match self {
            Self::Performance => PerformanceProfile {
                reflection: false,
                highlight: true,
                shadow: true,
                layered_frost: false,
                max_frost_layers: 0,
                animation_scale: 0.6,
                shadow_softness_cap: 12.0,
                blur_gain: 0.0,
            },
            Self::Balanced => PerformanceProfile {
                reflection: true,
                highlight: true,
                shadow: true,
                layered_frost: true,
                max_frost_layers: 1,
                animation_scale: 1.0,
                shadow_softness_cap: 28.0,
                blur_gain: 0.6,
            },
            Self::Quality => PerformanceProfile {
                reflection: true,
                highlight: true,
                shadow: true,
                layered_frost: true,
                max_frost_layers: 3,
                animation_scale: 1.0,
                shadow_softness_cap: SHADOW_SOFTNESS_RANGE.1,
                blur_gain: 1.0,
            },
        }
    }
}

/// Feature flags derived from a [`PerformanceMode`]. Pure data, unit-tested.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PerformanceProfile {
    /// Draw the soft top reflection gradient.
    pub reflection: bool,
    /// Draw the inner edge highlight.
    pub highlight: bool,
    /// Draw the drop shadow.
    pub shadow: bool,
    /// Stack soft translucent "frost" layers at all.
    pub layered_frost: bool,
    /// Hard cap on the number of frost layers (0 = none).
    pub max_frost_layers: u8,
    /// Multiplier applied to animation durations (1.0 = as configured, lower = snappier).
    pub animation_scale: f32,
    /// Upper bound for the shadow blur radius, in logical pixels.
    pub shadow_softness_cap: f32,
    /// Multiplier applied to the requested blur intensity (0.0 = frost is skipped entirely).
    pub blur_gain: f32,
}

/// How many simulated frost layers the user allows.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BlurQuality {
    Low,
    #[default]
    Medium,
    High,
}

impl BlurQuality {
    pub const ALL: [(Self, &'static str); 3] = [
        (Self::Low, "Low"),
        (Self::Medium, "Medium"),
        (Self::High, "High"),
    ];

    /// Layers requested by this quality level (before the performance-mode cap).
    pub fn layers(self) -> u8 {
        match self {
            Self::Low => 1,
            Self::Medium => 2,
            Self::High => 3,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
        }
    }
}

/// How much animation work the user allows.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AnimationQuality {
    /// Shortened, step-poor animation (intensity halved, durations scaled down).
    Reduced,
    #[default]
    Normal,
    /// Full durations; Part 2 may add extra choreography steps at this level.
    Full,
}

impl AnimationQuality {
    pub const ALL: [(Self, &'static str); 3] = [
        (Self::Reduced, "Reduced"),
        (Self::Normal, "Normal"),
        (Self::Full, "Full"),
    ];

    /// Multiplier applied on top of the configured duration.
    pub fn duration_scale(self) -> f32 {
        match self {
            Self::Reduced => 0.6,
            Self::Normal => 1.0,
            Self::Full => 1.0,
        }
    }

    /// Multiplier applied on top of the configured animation intensity.
    pub fn intensity_scale(self) -> f32 {
        match self {
            Self::Reduced => 0.7,
            Self::Normal => 1.0,
            Self::Full => 1.0,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Reduced => "Reduced",
            Self::Normal => "Normal",
            Self::Full => "Full",
        }
    }
}

/// Named Liquid Glass presets. Each variant describes a **complete** configuration.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    LightGlass,
    #[default]
    DarkGlass,
    FrostedGlass,
    ClearGlass,
    SolidPerformance,
}

impl Preset {
    pub const ALL: [(Self, &'static str); 5] = [
        (Self::LightGlass, "Light Glass"),
        (Self::DarkGlass, "Dark Glass"),
        (Self::FrostedGlass, "Frosted Glass"),
        (Self::ClearGlass, "Clear Glass"),
        (Self::SolidPerformance, "Solid Performance"),
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::LightGlass => "Light Glass",
            Self::DarkGlass => "Dark Glass",
            Self::FrostedGlass => "Frosted Glass",
            Self::ClearGlass => "Clear Glass",
            Self::SolidPerformance => "Solid Performance",
        }
    }

    /// A one-line description shown in the settings window.
    pub fn describe(self) -> &'static str {
        match self {
            Self::LightGlass => "Bright frosted panel for light desktops.",
            Self::DarkGlass => "Balanced dark glass with a soft sheen (default).",
            Self::FrostedGlass => "Strong frost, muted colours, heavy shadow.",
            Self::ClearGlass => "Very transparent panel with a crisp border.",
            Self::SolidPerformance => "Nearly opaque, no frost or reflection: lowest cost.",
        }
    }

    /// Builds the full configuration for this preset.
    pub fn config(self) -> GlassConfig {
        let mut cfg = GlassConfig::blank();
        cfg.preset = self;
        match self {
            Self::LightGlass => {
                cfg.mode = AppearanceMode::Light;
                cfg.opacity = 0.78;
                cfg.glass_color = Rgba::rgb(0xf2, 0xf5, 0xfb);
                cfg.tint = Rgba::rgb(0xd8, 0xe2, 0xf2);
                cfg.blur = 0.70;
                cfg.saturation = 1.05;
                cfg.brightness = 1.02;
                cfg.border_opacity = 0.55;
                cfg.border_thickness = 1.0;
                cfg.corner_radius = 22.0;
                cfg.shadow_intensity = 0.35;
                cfg.shadow_softness = 24.0;
                cfg.reflection = 0.45;
                cfg.highlight = 0.55;
                cfg.performance = PerformanceMode::Balanced;
                cfg.blur_quality = BlurQuality::Medium;
                cfg.animation_quality = AnimationQuality::Normal;
            }
            Self::DarkGlass => {
                cfg.mode = AppearanceMode::Dark;
                cfg.opacity = 0.74;
                cfg.glass_color = Rgba::rgb(0x2c, 0x31, 0x3e);
                cfg.tint = Rgba::rgb(0x15, 0x19, 0x24);
                cfg.blur = 0.55;
                cfg.saturation = 1.0;
                cfg.brightness = 1.0;
                cfg.border_opacity = 0.35;
                cfg.border_thickness = 1.0;
                cfg.corner_radius = 22.0;
                cfg.shadow_intensity = 0.55;
                cfg.shadow_softness = 28.0;
                cfg.reflection = 0.60;
                cfg.highlight = 0.45;
                cfg.performance = PerformanceMode::Balanced;
                cfg.blur_quality = BlurQuality::Medium;
                cfg.animation_quality = AnimationQuality::Normal;
            }
            Self::FrostedGlass => {
                cfg.mode = AppearanceMode::Auto;
                cfg.opacity = 0.86;
                cfg.glass_color = Rgba::rgb(0x8f, 0x9a, 0xb0);
                cfg.tint = Rgba::rgb(0x5d, 0x69, 0x80);
                cfg.blur = 1.0;
                cfg.saturation = 0.65;
                cfg.brightness = 1.0;
                cfg.border_opacity = 0.45;
                cfg.border_thickness = 1.0;
                cfg.corner_radius = 26.0;
                cfg.shadow_intensity = 0.65;
                cfg.shadow_softness = 36.0;
                cfg.reflection = 0.35;
                cfg.highlight = 0.60;
                cfg.performance = PerformanceMode::Balanced;
                cfg.blur_quality = BlurQuality::High;
                cfg.animation_quality = AnimationQuality::Normal;
            }
            Self::ClearGlass => {
                cfg.mode = AppearanceMode::Auto;
                cfg.opacity = 0.42;
                cfg.glass_color = Rgba::rgb(0xa9, 0xc4, 0xe8);
                cfg.tint = Rgba::rgb(0x6c, 0x86, 0xad);
                cfg.blur = 0.30;
                cfg.saturation = 1.15;
                cfg.brightness = 1.0;
                cfg.border_opacity = 0.70;
                cfg.border_thickness = 1.0;
                cfg.corner_radius = 24.0;
                cfg.shadow_intensity = 0.40;
                cfg.shadow_softness = 20.0;
                cfg.reflection = 1.0;
                cfg.highlight = 0.85;
                cfg.performance = PerformanceMode::Quality;
                cfg.blur_quality = BlurQuality::Medium;
                cfg.animation_quality = AnimationQuality::Full;
            }
            Self::SolidPerformance => {
                cfg.mode = AppearanceMode::Auto;
                cfg.opacity = 0.96;
                cfg.glass_color = Rgba::rgb(0x24, 0x27, 0x30);
                cfg.tint = Rgba::rgb(0x1a, 0x1c, 0x22);
                cfg.blur = 0.0;
                cfg.saturation = 1.0;
                cfg.brightness = 1.0;
                cfg.border_opacity = 0.30;
                cfg.border_thickness = 1.0;
                cfg.corner_radius = 18.0;
                cfg.shadow_intensity = 0.25;
                cfg.shadow_softness = 10.0;
                cfg.reflection = 0.0;
                cfg.highlight = 0.20;
                cfg.performance = PerformanceMode::Performance;
                cfg.blur_quality = BlurQuality::Low;
                cfg.animation_quality = AnimationQuality::Reduced;
            }
        }
        cfg.visual_effects = true;
        cfg
    }
}

// ---------------------------------------------------------------------------------------------
// Configuration
// ---------------------------------------------------------------------------------------------

/// The complete Liquid Glass appearance configuration.
///
/// Every field has a serde default and is clamped by [`GlassConfig::sanitize`], so a malformed
/// value can never break the layout or crash the renderer.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct GlassConfig {
    /// Last preset applied (informational: tells the UI which preset button is highlighted).
    pub preset: Preset,
    /// Opacity of the glass fill, `0.0..=1.0`.
    pub opacity: f32,
    /// Background tint (bottom of the vertical gradient).
    pub tint: Rgba,
    /// Blur (frost) intensity, `0.0..=1.0`.
    pub blur: f32,
    /// Saturation multiplier applied to the glass fill, `0.0..=2.0`.
    pub saturation: f32,
    /// Brightness multiplier applied to the glass fill, `0.5..=1.5`.
    pub brightness: f32,
    /// Border opacity, `0.0..=1.0`.
    pub border_opacity: f32,
    /// Border thickness in logical pixels, `0.0..=4.0`.
    pub border_thickness: f32,
    /// Panel corner radius in logical pixels, `0.0..=64.0`.
    pub corner_radius: f32,
    /// Drop-shadow intensity, `0.0..=1.0`.
    pub shadow_intensity: f32,
    /// Drop-shadow softness in logical pixels (used as the blur radius), `0.0..=64.0`.
    pub shadow_softness: f32,
    /// Top reflection intensity, `0.0..=1.0`.
    pub reflection: f32,
    /// Inner edge highlight intensity, `0.0..=1.0`.
    pub highlight: f32,
    /// Base glass colour.
    pub glass_color: Rgba,
    /// Light / Dark / Auto.
    pub mode: AppearanceMode,
    /// Performance / Balanced / Quality.
    pub performance: PerformanceMode,
    /// How many frost layers the user allows (capped by the performance mode).
    pub blur_quality: BlurQuality,
    /// How much animation work the user allows.
    pub animation_quality: AnimationQuality,
    /// Master switch for the optional effects (reflection, highlight, shadow, frost layers).
    pub visual_effects: bool,
}

impl Default for GlassConfig {
    fn default() -> Self {
        Preset::DarkGlass.config()
    }
}

impl GlassConfig {
    /// Neutral in-range starting point (used to build presets).
    fn blank() -> Self {
        Self {
            preset: Preset::DarkGlass,
            opacity: DEFAULT_OPACITY,
            tint: Rgba::rgb(0x15, 0x19, 0x24),
            blur: DEFAULT_BLUR,
            saturation: 1.0,
            brightness: 1.0,
            border_opacity: 0.35,
            border_thickness: 1.0,
            corner_radius: DEFAULT_CORNER_RADIUS,
            shadow_intensity: 0.5,
            shadow_softness: 24.0,
            reflection: 0.5,
            highlight: 0.45,
            glass_color: Rgba::rgb(0x2c, 0x31, 0x3e),
            mode: AppearanceMode::Auto,
            performance: PerformanceMode::Balanced,
            blur_quality: BlurQuality::Medium,
            animation_quality: AnimationQuality::Normal,
            visual_effects: true,
        }
    }

    /// Clamps every numeric field into its permitted range and replaces non-finite values with
    /// the defaults. Called by `Config::sanitize`.
    pub fn sanitize(&mut self) {
        fn fix(value: &mut f32, range: (f32, f32), fallback: f32) {
            if !value.is_finite() {
                *value = fallback;
            }
            *value = value.clamp(range.0, range.1);
        }
        let d = GlassConfig::blank();
        fix(&mut self.opacity, OPACITY_RANGE, d.opacity);
        fix(&mut self.blur, BLUR_RANGE, d.blur);
        fix(&mut self.saturation, SATURATION_RANGE, d.saturation);
        fix(&mut self.brightness, BRIGHTNESS_RANGE, d.brightness);
        fix(
            &mut self.border_opacity,
            BORDER_OPACITY_RANGE,
            d.border_opacity,
        );
        fix(
            &mut self.border_thickness,
            BORDER_THICKNESS_RANGE,
            d.border_thickness,
        );
        fix(
            &mut self.corner_radius,
            CORNER_RADIUS_RANGE,
            d.corner_radius,
        );
        fix(
            &mut self.shadow_intensity,
            SHADOW_INTENSITY_RANGE,
            d.shadow_intensity,
        );
        fix(
            &mut self.shadow_softness,
            SHADOW_SOFTNESS_RANGE,
            d.shadow_softness,
        );
        fix(&mut self.reflection, REFLECTION_RANGE, d.reflection);
        fix(&mut self.highlight, HIGHLIGHT_RANGE, d.highlight);
    }

    /// Whether `sanitize` would change anything (used by tests).
    pub fn is_in_range(&self) -> bool {
        let clean = {
            let mut copy = self.clone();
            copy.sanitize();
            copy
        };
        clean == *self
    }

    /// True when the surface should be rendered dark.
    pub fn is_dark(&self, system_dark: bool) -> bool {
        self.mode.is_dark(system_dark)
    }

    /// Applies a preset (replaces the whole configuration).
    pub fn apply_preset(&mut self, preset: Preset) {
        *self = preset.config();
    }

    /// Derives the concrete render parameters. This is the **only** place where appearance
    /// settings become pixel values; the view consumes [`GlassResolved`] and nothing else.
    pub fn resolve(&self, system_dark: bool) -> GlassResolved {
        let dark = self.is_dark(system_dark);
        let profile = self.performance.profile();
        let effects_on = self.visual_effects;

        // --- fill -------------------------------------------------------------------------
        // The glass colour is the top of the gradient; the tint is the bottom. The appearance
        // mode pushes the surface towards white (light) or deep black (dark).
        let shaped = if dark {
            self.glass_color.darken(0.10)
        } else {
            self.glass_color.lighten(0.18)
        };
        let shaped_bottom = if dark {
            self.tint.darken(0.10)
        } else {
            self.tint.lighten(0.30)
        };
        let top_rgb = shaped.adjust(self.saturation, self.brightness);
        let bottom_rgb = shaped_bottom.adjust(self.saturation, self.brightness);
        let fill_top = top_rgb.with_alpha(self.opacity).to_u32();
        let fill_bottom = bottom_rgb
            .with_alpha((self.opacity * 0.94).clamp(0.0, 1.0))
            .to_u32();

        // --- frost layers -----------------------------------------------------------------
        let blur_effective = (self.blur * profile.blur_gain).clamp(0.0, 1.0);
        let frost_layers = if effects_on && profile.layered_frost {
            let wanted = f32::from(self.blur_quality.layers());
            let layers = (wanted * blur_effective).round().clamp(0.0, 255.0) as u8;
            layers.min(profile.max_frost_layers)
        } else {
            0
        };
        let frost_color = if dark {
            Rgba::rgb(255, 255, 255).with_alpha(0.030 + 0.045 * blur_effective)
        } else {
            Rgba::rgb(255, 255, 255).with_alpha(0.060 + 0.070 * blur_effective)
        };

        // --- border -----------------------------------------------------------------------
        let border_rgb = if dark {
            Rgba::rgb(255, 255, 255)
        } else {
            Rgba::rgb(255, 255, 255)
        };
        let border_strength = if dark { 0.85 } else { 0.95 };
        let border_color = border_rgb
            .with_alpha((self.border_opacity * border_strength).clamp(0.0, 1.0))
            .to_u32();

        // --- shadow -----------------------------------------------------------------------
        let shadow_enabled = effects_on && profile.shadow && self.shadow_intensity > 0.001;
        let shadow_softness = self.shadow_softness.min(profile.shadow_softness_cap);
        let shadow_alpha = if shadow_enabled {
            (self.shadow_intensity * if dark { 0.55 } else { 0.35 }).clamp(0.0, 1.0)
        } else {
            0.0
        };

        // --- highlight --------------------------------------------------------------------
        let highlight_enabled = effects_on
            && profile.highlight
            && self.highlight > 0.001
            && self.border_thickness > 0.0;
        let highlight_alpha = if highlight_enabled {
            (self.highlight * if dark { 0.32 } else { 0.50 }).clamp(0.0, 1.0)
        } else {
            0.0
        };

        // --- reflection -------------------------------------------------------------------
        let reflection_enabled = effects_on && profile.reflection && self.reflection > 0.001;
        let reflection_alpha = if reflection_enabled {
            (self.reflection * if dark { 0.16 } else { 0.26 }).clamp(0.0, 1.0)
        } else {
            0.0
        };

        GlassResolved {
            dark,
            performance: self.performance,
            profile,
            corner_radius: self.corner_radius,
            border_thickness: self.border_thickness,
            border_color,
            fill_top,
            fill_bottom,
            frost_layers,
            frost_color: frost_color.to_u32(),
            shadow_enabled,
            shadow_color: Rgba::rgba(0, 0, 0, 255).with_alpha(shadow_alpha).to_u32(),
            shadow_blur: shadow_softness,
            shadow_offset_y: shadow_softness * 0.22,
            highlight_enabled,
            highlight_color: Rgba::rgb(255, 255, 255)
                .with_alpha(highlight_alpha)
                .to_u32(),
            reflection_enabled,
            reflection_color: Rgba::rgb(255, 255, 255)
                .with_alpha(reflection_alpha)
                .to_u32(),
            blur_radius: blur_effective * 28.0,
            animation_scale: profile.animation_scale,
            opacity: self.opacity,
        }
    }
}

/// Resolved render parameters. See [`GlassConfig::resolve`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassResolved {
    /// Whether the surface is rendered in dark mode.
    pub dark: bool,
    /// Performance mode that produced these parameters.
    pub performance: PerformanceMode,
    /// Feature flags for that mode.
    pub profile: PerformanceProfile,
    /// Panel corner radius (logical px).
    pub corner_radius: f32,
    /// Border thickness (logical px); `0.0` draws no border.
    pub border_thickness: f32,
    /// Border colour (`0xRRGGBBAA`).
    pub border_color: u32,
    /// Top of the vertical glass gradient (`0xRRGGBBAA`).
    pub fill_top: u32,
    /// Bottom of the vertical glass gradient (`0xRRGGBBAA`).
    pub fill_bottom: u32,
    /// Number of soft translucent frost layers to stack (already capped by the mode).
    pub frost_layers: u8,
    /// Colour of one frost layer.
    pub frost_color: u32,
    /// Whether the drop shadow is drawn.
    pub shadow_enabled: bool,
    /// Drop shadow colour.
    pub shadow_color: u32,
    /// Drop shadow blur radius (logical px).
    pub shadow_blur: f32,
    /// Drop shadow vertical offset (logical px).
    pub shadow_offset_y: f32,
    /// Whether the inner edge highlight is drawn.
    pub highlight_enabled: bool,
    /// Inner edge highlight colour.
    pub highlight_color: u32,
    /// Whether the top reflection is drawn.
    pub reflection_enabled: bool,
    /// Top reflection colour.
    pub reflection_color: u32,
    /// Effective blur radius in logical pixels (`0.0` in Performance mode). Informational: used
    /// to soften the frost layers, **not** a live backdrop blur.
    pub blur_radius: f32,
    /// Multiplier the animation engine applies (from the performance mode).
    pub animation_scale: f32,
    /// Configured glass opacity (kept for readability checks and tests).
    pub opacity: f32,
}

// ---------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgba_packs_into_gpui_rrggbbaa() {
        assert_eq!(Rgba::rgba(0x12, 0x34, 0x56, 0x78).to_u32(), 0x12345678);
        assert_eq!(
            Rgba::rgb(255, 255, 255).with_alpha(0.0).to_u32(),
            0xffffff00
        );
        assert_eq!(
            Rgba::rgb(255, 255, 255).with_alpha(1.0).to_u32(),
            0xffffffff
        );
    }

    #[test]
    fn rgba_mix_and_adjust_are_clamped() {
        let black = Rgba::rgb(0, 0, 0);
        let white = Rgba::rgb(255, 255, 255);
        assert_eq!(black.mix(white, 0.5), Rgba::rgb(128, 128, 128));
        assert_eq!(black.mix(white, 0.0), black);
        assert_eq!(black.mix(white, 2.0), white);
        let grey = Rgba::rgb(120, 120, 120);
        // A fully desaturated colour stays grey; brightness scales it.
        let desaturated = Rgba::rgb(200, 100, 50).adjust(0.0, 1.0);
        assert_eq!(desaturated.r, desaturated.g);
        assert_eq!(desaturated.g, desaturated.b);
        let dim = grey.adjust(1.0, 0.5);
        assert_eq!(dim.r, 60);
        let blown = grey.adjust(1.0, 9.0);
        assert_eq!(
            blown.r,
            (120.0 * BRIGHTNESS_RANGE.1).round().min(255.0) as u8
        );
    }

    #[test]
    fn every_preset_is_a_valid_in_range_configuration() {
        let mut seen = Vec::new();
        for (preset, label) in Preset::ALL {
            let cfg = preset.config();
            assert_eq!(cfg.preset, preset, "{label} must record itself");
            assert!(
                cfg.is_in_range(),
                "{label} produced an out-of-range configuration: {cfg:?}"
            );
            // Independent range assertions (do not trust `is_in_range` alone).
            assert!((OPACITY_RANGE.0..=OPACITY_RANGE.1).contains(&cfg.opacity));
            assert!((BLUR_RANGE.0..=BLUR_RANGE.1).contains(&cfg.blur));
            assert!((SATURATION_RANGE.0..=SATURATION_RANGE.1).contains(&cfg.saturation));
            assert!((BRIGHTNESS_RANGE.0..=BRIGHTNESS_RANGE.1).contains(&cfg.brightness));
            assert!(
                (BORDER_OPACITY_RANGE.0..=BORDER_OPACITY_RANGE.1).contains(&cfg.border_opacity)
            );
            assert!(
                (BORDER_THICKNESS_RANGE.0..=BORDER_THICKNESS_RANGE.1)
                    .contains(&cfg.border_thickness)
            );
            assert!((CORNER_RADIUS_RANGE.0..=CORNER_RADIUS_RANGE.1).contains(&cfg.corner_radius));
            assert!(
                (SHADOW_INTENSITY_RANGE.0..=SHADOW_INTENSITY_RANGE.1)
                    .contains(&cfg.shadow_intensity)
            );
            assert!(
                (SHADOW_SOFTNESS_RANGE.0..=SHADOW_SOFTNESS_RANGE.1).contains(&cfg.shadow_softness)
            );
            assert!((REFLECTION_RANGE.0..=REFLECTION_RANGE.1).contains(&cfg.reflection));
            assert!((HIGHLIGHT_RANGE.0..=HIGHLIGHT_RANGE.1).contains(&cfg.highlight));
            // The rendered surface must stay readable: sufficient opacity everywhere.
            assert!(
                cfg.opacity >= OPACITY_RANGE.0,
                "{label} is too transparent to keep icons readable"
            );
            assert_eq!(preset.label(), label);
            assert!(!preset.describe().is_empty());
            seen.push(cfg);
        }
        // The five presets must be distinguishable from each other.
        for i in 0..seen.len() {
            for j in (i + 1)..seen.len() {
                assert_ne!(seen[i], seen[j], "presets {i} and {j} are identical");
            }
        }
    }

    #[test]
    fn presets_encode_the_intended_character() {
        let light = Preset::LightGlass.config();
        let dark = Preset::DarkGlass.config();
        let frosted = Preset::FrostedGlass.config();
        let clear = Preset::ClearGlass.config();
        let solid = Preset::SolidPerformance.config();

        assert_eq!(light.mode, AppearanceMode::Light);
        assert_eq!(dark.mode, AppearanceMode::Dark);
        assert!(light.glass_color.luminance() > dark.glass_color.luminance());
        assert!(frosted.blur > dark.blur, "Frosted must be the frostiest");
        assert!(
            clear.opacity < dark.opacity,
            "Clear must be more transparent"
        );
        assert!(clear.opacity >= OPACITY_RANGE.0);
        assert_eq!(solid.blur, 0.0);
        assert_eq!(solid.reflection, 0.0);
        assert_eq!(solid.performance, PerformanceMode::Performance);
        assert!(solid.opacity > 0.9);
    }

    #[test]
    fn default_is_the_dark_glass_preset() {
        assert_eq!(GlassConfig::default(), Preset::DarkGlass.config());
        assert_eq!(GlassConfig::default().preset, Preset::DarkGlass);
    }

    #[test]
    fn apply_preset_replaces_the_whole_configuration() {
        let mut cfg = Preset::LightGlass.config();
        cfg.opacity = 0.33;
        cfg.apply_preset(Preset::SolidPerformance);
        assert_eq!(cfg, Preset::SolidPerformance.config());
    }

    #[test]
    fn sanitize_clamps_and_repairs_non_finite_values() {
        let mut cfg = GlassConfig::default();
        cfg.opacity = 99.0;
        cfg.blur = -5.0;
        cfg.saturation = f32::NAN;
        cfg.brightness = 0.0;
        cfg.border_opacity = 3.0;
        cfg.border_thickness = 12.0;
        cfg.corner_radius = -8.0;
        cfg.shadow_intensity = 4.0;
        cfg.shadow_softness = 500.0;
        cfg.reflection = -1.0;
        cfg.highlight = 9.0;
        cfg.sanitize();
        assert_eq!(cfg.opacity, OPACITY_RANGE.1);
        assert_eq!(cfg.blur, BLUR_RANGE.0);
        assert_eq!(cfg.saturation, GlassConfig::blank().saturation);
        assert_eq!(cfg.brightness, BRIGHTNESS_RANGE.0);
        assert_eq!(cfg.border_opacity, BORDER_OPACITY_RANGE.1);
        assert_eq!(cfg.border_thickness, BORDER_THICKNESS_RANGE.1);
        assert_eq!(cfg.corner_radius, CORNER_RADIUS_RANGE.0);
        assert_eq!(cfg.shadow_intensity, SHADOW_INTENSITY_RANGE.1);
        assert_eq!(cfg.shadow_softness, SHADOW_SOFTNESS_RANGE.1);
        assert_eq!(cfg.reflection, REFLECTION_RANGE.0);
        assert_eq!(cfg.highlight, HIGHLIGHT_RANGE.1);
        assert!(cfg.is_in_range());
    }

    #[test]
    fn config_json_round_trips() {
        for (preset, label) in Preset::ALL {
            let cfg = preset.config();
            let json = serde_json::to_string(&cfg).unwrap();
            let back: GlassConfig = serde_json::from_str(&json).unwrap();
            assert_eq!(cfg, back, "{label} did not survive a JSON round-trip");
        }
    }

    #[test]
    fn missing_fields_fall_back_to_defaults() {
        let cfg: GlassConfig = serde_json::from_str(r#"{"opacity":0.5}"#).unwrap();
        assert_eq!(cfg.opacity, 0.5);
        assert_eq!(cfg.corner_radius, GlassConfig::default().corner_radius);
        assert_eq!(cfg.mode, GlassConfig::default().mode);
        assert_eq!(cfg.performance, GlassConfig::default().performance);
    }

    #[test]
    fn appearance_mode_resolution() {
        assert!(AppearanceMode::Dark.is_dark(false));
        assert!(!AppearanceMode::Light.is_dark(true));
        assert!(AppearanceMode::Auto.is_dark(true));
        assert!(!AppearanceMode::Auto.is_dark(false));
        for (mode, label) in AppearanceMode::ALL {
            assert_eq!(mode.label(), label);
        }
    }

    #[test]
    fn performance_mode_mapping_yields_the_intended_flags() {
        let perf = PerformanceMode::Performance.profile();
        let balanced = PerformanceMode::Balanced.profile();
        let quality = PerformanceMode::Quality.profile();

        // Performance: no expensive frost, no reflection, minimal shadow, reduced animation.
        assert!(!perf.layered_frost);
        assert_eq!(perf.max_frost_layers, 0);
        assert!(!perf.reflection);
        assert!(perf.shadow);
        assert!(perf.shadow_softness_cap <= 12.0);
        assert!(perf.animation_scale < 1.0);
        assert_eq!(perf.blur_gain, 0.0);

        // Balanced: moderate.
        assert!(balanced.layered_frost);
        assert_eq!(balanced.max_frost_layers, 1);
        assert!(balanced.reflection);
        assert_eq!(balanced.animation_scale, 1.0);
        assert!(balanced.blur_gain > 0.0 && balanced.blur_gain < 1.0);
        assert!(balanced.shadow_softness_cap >= perf.shadow_softness_cap);

        // Quality: full effects.
        assert!(quality.layered_frost);
        assert_eq!(quality.max_frost_layers, 3);
        assert!(quality.reflection);
        assert_eq!(quality.blur_gain, 1.0);
        assert_eq!(quality.shadow_softness_cap, SHADOW_SOFTNESS_RANGE.1);
        assert!(quality.shadow_softness_cap > balanced.shadow_softness_cap);
    }

    #[test]
    fn resolve_honours_the_performance_mode() {
        let mut cfg = Preset::FrostedGlass.config();
        cfg.blur = 1.0;
        cfg.blur_quality = BlurQuality::High;
        cfg.reflection = 1.0;
        cfg.shadow_softness = 64.0;

        cfg.performance = PerformanceMode::Performance;
        let perf = cfg.resolve(true);
        assert_eq!(perf.frost_layers, 0);
        assert!(!perf.reflection_enabled);
        assert_eq!(perf.blur_radius, 0.0);
        assert_eq!(perf.shadow_blur, 12.0, "shadow softness must be capped");
        assert!(perf.shadow_enabled);
        assert!(perf.animation_scale < 1.0);

        cfg.performance = PerformanceMode::Balanced;
        let balanced = cfg.resolve(true);
        assert_eq!(balanced.frost_layers, 1);
        assert!(balanced.reflection_enabled);
        assert!(balanced.blur_radius > 0.0);
        assert_eq!(balanced.shadow_blur, 28.0);

        cfg.performance = PerformanceMode::Quality;
        let quality = cfg.resolve(true);
        assert_eq!(quality.frost_layers, 3);
        assert!(quality.reflection_enabled);
        assert_eq!(quality.shadow_blur, 64.0);
        assert!(quality.blur_radius > balanced.blur_radius);
    }

    #[test]
    fn resolve_honours_blur_quality_and_blur_intensity() {
        let mut cfg = Preset::FrostedGlass.config();
        cfg.performance = PerformanceMode::Quality;
        cfg.blur_quality = BlurQuality::High;
        cfg.blur = 1.0;
        assert_eq!(cfg.resolve(true).frost_layers, 3);
        cfg.blur = 0.0;
        assert_eq!(cfg.resolve(true).frost_layers, 0);
        cfg.blur = 1.0;
        cfg.blur_quality = BlurQuality::Low;
        assert_eq!(cfg.resolve(true).frost_layers, 1);
    }

    #[test]
    fn resolve_honours_the_visual_effects_master_switch() {
        let mut cfg = Preset::ClearGlass.config();
        cfg.performance = PerformanceMode::Quality;
        assert!(cfg.resolve(false).reflection_enabled);
        cfg.visual_effects = false;
        let off = cfg.resolve(false);
        assert_eq!(off.frost_layers, 0);
        assert!(!off.reflection_enabled);
        assert!(!off.highlight_enabled);
        assert!(!off.shadow_enabled);
        assert_eq!(off.reflection_color & 0xff, 0, "no reflection alpha");
        assert_eq!(off.shadow_color & 0xff, 0, "no shadow alpha");
        // The fill itself must still be drawn.
        assert_ne!(off.fill_top & 0xff, 0);
    }

    #[test]
    fn resolve_applies_mode_to_the_fill_and_alpha_to_the_opacity() {
        let mut cfg = Preset::DarkGlass.config();
        cfg.opacity = 0.5;
        cfg.mode = AppearanceMode::Dark;
        let dark = cfg.resolve(false);
        cfg.mode = AppearanceMode::Light;
        let light = cfg.resolve(true);
        assert!(dark.dark && !light.dark);
        assert_eq!(dark.fill_top & 0xff, 128);
        assert!(light.opacity == 0.5);
        // A light surface must be brighter than a dark one.
        let l = (light.fill_top >> 24) & 0xff;
        let d = (dark.fill_top >> 24) & 0xff;
        assert!(
            l > d,
            "light fill {l} should be brighter than dark fill {d}"
        );
    }

    #[test]
    fn resolve_returns_zero_width_border_colour_when_border_is_off() {
        let mut cfg = Preset::DarkGlass.config();
        cfg.border_opacity = 0.0;
        cfg.border_thickness = 0.0;
        let r = cfg.resolve(true);
        assert_eq!(r.border_color & 0xff, 0);
        assert_eq!(r.border_thickness, 0.0);
        assert!(!r.highlight_enabled, "no highlight without a border");
    }

    #[test]
    fn readable_contrast_under_every_preset() {
        // The glass fill must stay translucent but never vanish: an alpha floor keeps icons
        // readable regardless of the preset or performance mode.
        for (preset, label) in Preset::ALL {
            for system_dark in [true, false] {
                let cfg = preset.config();
                let r = cfg.resolve(system_dark);
                let alpha = r.fill_top & 0xff;
                assert!(
                    alpha >= (OPACITY_RANGE.0 * 255.0).round() as u32,
                    "{label} fill alpha {alpha} too low"
                );
            }
        }
    }
}
