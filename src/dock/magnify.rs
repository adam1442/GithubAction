//! macOS-style dock magnification mathematics. **Pure functions, no GUI types, no Win32.**
//!
//! Everything here works in **logical pixels**; the renderer converts to physical pixels only at
//! the very last step (GPUI does that for us), which is what makes the effect identical at 100 %,
//! 125 %, 150 % and 200 % Windows scaling: the numbers below never change with DPI.
//!
//! # The model
//!
//! 1. [`magnification_scales`] turns a pointer position into one scale factor per item:
//!    the item nearest to the pointer gets the full `max_scale`, and the effect falls off
//!    monotonically with the distance along the dock axis until it reaches `1.0` exactly at
//!    `radius`. `neighbor_influence` (0..1) controls how *wide* that falloff is: `0` makes only
//!    the closest icon grow (steep), `1` gives neighbours almost the same scale (broad, flat).
//!    `sensitivity` (0..1) controls how far the pointer may be from the dock's centre line
//!    (perpendicular distance) and still magnify.
//! 2. [`redistribute_centers`] re-lays the (magnified) icons along the dock axis so that they
//!    **never overlap** and the order never changes. The item under the pointer stays under the
//!    pointer; icons grow away from it. With every scale equal to `1.0` the result is exactly the
//!    resting layout, so leaving the dock causes no jump.
//! 3. [`tile_rect`] turns a centre + scale into the rectangle the renderer draws. Icons grow
//!    *away from the screen edge* the dock is anchored to (`Grow`), which is what keeps the
//!    panel's on-screen position stable while the window reserves headroom for the effect.
//! 4. [`headroom`] answers "how much extra window room does the current configuration need?",
//!    used by `dock::layout` so the dock container adapts to magnification and tooltips.
//!
//! None of these functions allocate anything beyond the returned `Vec`, none of them touch the
//! clock, and all of them are deterministic - the animation layer decides *when* a value is
//! applied, the renderer decides *how*, and this module decides *what*.

use crate::config::settings::{DockPosition, IconSettings, Orientation};
use crate::dock::layout::Rect;

/// Permitted range for the maximum icon scale multiplier.
pub const MAX_SCALE_RANGE: (f32, f32) = (1.0, 2.5);
/// Permitted range for the neighbour influence (0 = only the closest icon, 1 = broad).
pub const INFLUENCE_RANGE: (f32, f32) = (0.0, 1.0);
/// Permitted range for the pointer sensitivity.
pub const SENSITIVITY_RANGE: (f32, f32) = (0.0, 1.0);
/// Permitted range for the animation smoothness (0 = snappy, 1 = soft).
pub const SMOOTHNESS_RANGE: (f32, f32) = (0.0, 1.0);
/// Extra window room (logical px) reserved on the far side of a dock for tooltips.
pub const TOOLTIP_HEADROOM: f32 = 26.0;
/// Largest headroom the layout will ever reserve for magnification (logical px per side).
pub const MAX_HEADROOM: f32 = 96.0;

/// A pointer sample relative to the dock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerSample {
    /// Pointer position along the dock axis (x for a horizontal dock, y for a vertical one),
    /// in logical pixels in dock-window coordinates.
    pub axis: f32,
    /// Perpendicular distance from the centre line of the dock, in logical pixels (`>= 0`).
    pub perpendicular: f32,
}

impl PointerSample {
    pub fn new(axis: f32, perpendicular: f32) -> Self {
        Self {
            axis,
            perpendicular: perpendicular.abs(),
        }
    }
}

/// The magnification configuration, already normalised to logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MagnifyParams {
    /// Resting icon edge length (logical px).
    pub base: f32,
    /// Largest scale factor any icon may reach (`1.0` = no visible magnification).
    pub max_scale: f32,
    /// Distance along the dock axis inside which icons start to grow (logical px).
    pub radius: f32,
    /// Falloff breadth, `0..=1`.
    pub neighbor_influence: f32,
    /// Perpendicular tolerance, `0..=1`.
    pub sensitivity: f32,
}

impl MagnifyParams {
    /// Builds the parameters from the persisted icon settings.
    ///
    /// The effective maximum scale is the smaller of `icon.max_scale` and the legacy
    /// `icon.max_icon_size / base` cap, so both controls in the settings window are honoured.
    pub fn from_settings(base: f32, icon: &IconSettings) -> Self {
        let base = if base.is_finite() && base > 0.0 {
            base
        } else {
            48.0
        };
        let by_pixels =
            (f32::from(icon.max_icon_size) / base).clamp(MAX_SCALE_RANGE.0, MAX_SCALE_RANGE.1);
        let max_scale = if icon.max_scale.is_finite() {
            icon.max_scale.clamp(MAX_SCALE_RANGE.0, MAX_SCALE_RANGE.1)
        } else {
            MAX_SCALE_RANGE.1
        }
        .min(by_pixels);
        Self {
            base,
            max_scale: max_scale.max(MAX_SCALE_RANGE.0),
            radius: f32::from(icon.magnification_radius).max(0.0),
            neighbor_influence: if icon.neighbor_influence.is_finite() {
                icon.neighbor_influence.clamp(0.0, 1.0)
            } else {
                0.0
            },
            sensitivity: if icon.sensitivity.is_finite() {
                icon.sensitivity.clamp(0.0, 1.0)
            } else {
                0.0
            },
        }
    }

    /// A degenerate configuration that never magnifies (used when the feature is disabled).
    pub fn disabled(base: f32) -> Self {
        Self {
            base,
            max_scale: 1.0,
            radius: 0.0,
            neighbor_influence: 0.0,
            sensitivity: 0.0,
        }
    }

    /// Whether magnification can do anything at all.
    pub fn is_active(&self) -> bool {
        self.max_scale > 1.0001 && self.radius > 0.0
    }

    /// Largest icon edge length in logical pixels.
    pub fn max_size(&self) -> f32 {
        self.base * self.max_scale
    }

    /// Perpendicular distance (logical px) within which the pointer still magnifies.
    ///
    /// `sensitivity = 0` → 0.75 × the base icon size (must be right over the dock);
    /// `sensitivity = 1` → 2 × the base icon size (a generous band above/below the dock).
    pub fn cross_tolerance(&self) -> f32 {
        self.base * (0.75 + 1.25 * self.sensitivity)
    }

    /// Falloff exponent: `influence = 0` → 3 (steep, only the closest icon), `1` → 1 (linear,
    /// broad). Kept as a function so the maths can be unit-tested independently.
    pub fn falloff_exponent(&self) -> f32 {
        (3.0 - 2.0 * self.neighbor_influence).clamp(0.5, 4.0)
    }
}

/// Scale factor for one item at `distance` (along the dock axis) from the pointer.
pub fn scale_at_distance(distance: f32, params: &MagnifyParams) -> f32 {
    if !params.is_active() || !distance.is_finite() {
        return 1.0;
    }
    let d = distance.abs();
    if d <= 0.0 {
        return params.max_scale;
    }
    if d >= params.radius {
        return 1.0;
    }
    let t = d / params.radius;
    let falloff = (1.0 - t).powf(params.falloff_exponent());
    // Clamp for safety: NaN/∞ inputs must never escape this function.
    1.0 + (params.max_scale - 1.0) * falloff.clamp(0.0, 1.0)
}

/// Per-item scale factors for the given pointer sample and item centres.
///
/// The item closest to the pointer reaches `max_scale`, every other item falls off monotonically
/// with its distance along the dock axis, and any item at or beyond `radius` is exactly `1.0`.
/// The perpendicular distance attenuates the whole set linearly to zero at
/// [`MagnifyParams::cross_tolerance`].
pub fn magnification_scales(
    pointer: PointerSample,
    centers: &[f32],
    params: &MagnifyParams,
) -> Vec<f32> {
    if !params.is_active() || centers.is_empty() {
        return vec![1.0; centers.len()];
    }
    if !pointer.axis.is_finite() || !pointer.perpendicular.is_finite() {
        return vec![1.0; centers.len()];
    }
    let tolerance = params.cross_tolerance().max(f32::EPSILON);
    let cross = (1.0 - pointer.perpendicular / tolerance).clamp(0.0, 1.0);
    if cross <= 0.0 {
        return vec![1.0; centers.len()];
    }
    centers
        .iter()
        .map(|c| {
            if !c.is_finite() {
                return 1.0;
            }
            let s = scale_at_distance(pointer.axis - *c, params);
            1.0 + (s - 1.0) * cross
        })
        .collect()
}

/// Index of the item closest to the pointer along the dock axis (`None` for an empty dock).
pub fn nearest_index(pointer_axis: f32, centers: &[f32]) -> Option<usize> {
    centers
        .iter()
        .enumerate()
        .filter(|(_, c)| c.is_finite())
        .min_by(|a, b| {
            (a.1 - pointer_axis)
                .abs()
                .total_cmp(&(b.1 - pointer_axis).abs())
        })
        .map(|(index, _)| index)
}

/// Re-lays the items along the dock axis after magnification.
///
/// * Item `anchor` keeps its resting centre (so the icon under the pointer stays under it).
/// * Widths come from the magnified sizes; the gap between neighbours stays exactly `spacing`,
///   so icons can never overlap and the visual order is always the item order.
/// * With all scales equal to `1.0` the result is exactly `resting`, so entering and leaving the
///   dock produces no jump.
pub fn redistribute_centers(
    resting: &[f32],
    scales: &[f32],
    base: f32,
    spacing: f32,
    anchor: usize,
) -> Vec<f32> {
    let n = resting.len();
    if n == 0 || scales.len() != n {
        return resting.to_vec();
    }
    let anchor = anchor.min(n - 1);
    let size = |i: usize| base * scales.get(i).copied().unwrap_or(1.0).max(0.0);
    let mut out = resting.to_vec();
    out[anchor] = resting[anchor];
    for i in (anchor + 1)..n {
        out[i] = out[i - 1] + size(i - 1) / 2.0 + spacing + size(i) / 2.0;
    }
    for i in (0..anchor).rev() {
        out[i] = out[i + 1] - size(i + 1) / 2.0 - spacing - size(i) / 2.0;
    }
    out
}

/// Which way an icon grows (and lifts) when it is magnified.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grow {
    /// Toward the start of the cross axis: up for a horizontal dock, left for a vertical one.
    TowardStart,
    /// Toward the end of the cross axis: down for a horizontal dock, right for a vertical one.
    TowardEnd,
    /// Symmetrically around the resting centre (floating docks).
    Center,
}

impl Grow {
    /// Growth direction for a dock anchored at `position`.
    ///
    /// A bottom dock grows upward, a top dock downward, a left dock rightward and a right dock
    /// leftward - always away from the screen edge, so the panel's on-screen position is stable
    /// and the window's headroom is used on the far side.
    pub fn for_position(position: DockPosition) -> Self {
        match position {
            DockPosition::Bottom | DockPosition::Right => Self::TowardStart,
            DockPosition::Top | DockPosition::Left => Self::TowardEnd,
            DockPosition::Floating => Self::Center,
        }
    }

    /// Unit vector of the growth / lift direction in window coordinates.
    pub fn axis_vector(self, orientation: Orientation) -> (f32, f32) {
        match (orientation, self) {
            (Orientation::Horizontal, Self::TowardStart) => (0.0, -1.0),
            (Orientation::Horizontal, Self::TowardEnd) => (0.0, 1.0),
            (Orientation::Vertical, Self::TowardStart) => (-1.0, 0.0),
            (Orientation::Vertical, Self::TowardEnd) => (1.0, 0.0),
            _ => (0.0, 0.0),
        }
    }
}

/// The rectangle for one tile at `scale`, centred on `center_axis` along the dock axis.
///
/// `slot` is the resting slot (only its cross-axis extent is used, to keep the icon hugging the
/// anchored edge). With `scale == 1.0` and `lift_px == 0.0` the result is exactly `slot`.
pub fn tile_rect(
    orientation: Orientation,
    grow: Grow,
    slot: Rect,
    center_axis: f32,
    base: f32,
    scale: f32,
    lift_px: f32,
) -> Rect {
    let scale = if scale.is_finite() {
        scale.clamp(0.0, 8.0)
    } else {
        1.0
    };
    let size = base * scale;
    let lift = if lift_px.is_finite() { lift_px } else { 0.0 };
    let (dx, dy) = grow.axis_vector(orientation);
    match orientation {
        Orientation::Horizontal => {
            let x = center_axis - size / 2.0 + dx * lift;
            let y = match grow {
                Grow::TowardStart => slot.bottom() - size,
                Grow::TowardEnd => slot.y,
                Grow::Center => slot.y + slot.h / 2.0 - size / 2.0,
            } + dy * lift;
            Rect::new(x, y, size, size)
        }
        Orientation::Vertical => {
            let y = center_axis - size / 2.0 + dy * lift;
            let x = match grow {
                Grow::TowardStart => slot.right() - size,
                Grow::TowardEnd => slot.x,
                Grow::Center => slot.x + slot.w / 2.0 - size / 2.0,
            } + dx * lift;
            Rect::new(x, y, size, size)
        }
    }
}

/// Extra window room the current configuration needs, in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Headroom {
    /// Extra room on **each** end of the dock's main axis.
    pub main_each: f32,
    /// Extra room on the far side of the cross axis (away from the anchored screen edge).
    pub cross_far: f32,
}

/// Computes the headroom `dock::layout` must reserve.
///
/// The existing `padding` and `SHADOW_MARGIN` already give some slack, so only the excess is
/// reserved. Tooltips add a fixed strip on the far side of the cross axis.
pub fn headroom(
    base: f32,
    params: &MagnifyParams,
    padding: f32,
    shadow_margin: f32,
    tooltips: bool,
) -> Headroom {
    let growth = (params.max_size() - base).max(0.0);
    let magnify_cross = if params.is_active() {
        (growth - padding - shadow_margin).max(0.0)
    } else {
        0.0
    };
    let cross_far = if tooltips {
        magnify_cross.max(TOOLTIP_HEADROOM)
    } else {
        magnify_cross
    };
    let main_each = if params.is_active() {
        // Half of the growth per end, minus the slack that padding + shadow margin already give.
        (growth / 2.0 - padding - shadow_margin).max(0.0)
    } else {
        0.0
    };
    Headroom {
        main_each: main_each.min(MAX_HEADROOM),
        cross_far: cross_far.min(MAX_HEADROOM),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::settings::DEFAULT_MAGNIFICATION_RADIUS;

    fn params() -> MagnifyParams {
        MagnifyParams {
            base: 48.0,
            max_scale: 1.5,
            radius: 120.0,
            neighbor_influence: 0.5, // exponent 2
            sensitivity: 0.75,       // tolerance 81 px
        }
    }

    /// Five icons at the default 48 px + 8 px spacing, pointer exactly over icon #3.
    const FIVE: [f32; 5] = [112.0, 168.0, 224.0, 280.0, 336.0];

    #[test]
    fn worked_example_pointer_over_the_third_icon() {
        let scales = magnification_scales(PointerSample::new(224.0, 0.0), &FIVE, &params());
        assert_eq!(scales.len(), 5);
        // Closest icon: exactly the maximum scale.
        assert_eq!(scales[2], 1.5);
        // Symmetric falloff.
        assert!((scales[1] - 1.1422).abs() < 1e-3, "{:?}", scales);
        assert!((scales[3] - 1.1422).abs() < 1e-3, "{:?}", scales);
        assert!((scales[0] - 1.0022).abs() < 1e-3, "{:?}", scales);
        assert!((scales[4] - 1.0022).abs() < 1e-3, "{:?}", scales);
        assert!((scales[1] - scales[3]).abs() < 1e-6, "must be symmetric");
        assert!((scales[0] - scales[4]).abs() < 1e-6, "must be symmetric");
        // Monotonic falloff away from the pointer.
        assert!(scales[0] <= scales[1] && scales[1] <= scales[2]);
        assert!(scales[4] <= scales[3] && scales[3] <= scales[2]);
        // Every scale stays inside [1.0, max_scale].
        for s in scales {
            assert!((1.0..=1.5).contains(&s), "scale {s} out of range");
        }
    }

    #[test]
    fn icons_beyond_the_radius_are_exactly_one() {
        let p = params();
        // Icon 0 is 224 px away from the pointer, far outside the 120 px radius.
        let scales = magnification_scales(PointerSample::new(224.0, 0.0), &[0.0], &p);
        assert_eq!(scales, vec![1.0]);
        // Exactly at the radius the effect is over as well.
        assert_eq!(scale_at_distance(120.0, &p), 1.0);
        assert_eq!(scale_at_distance(-120.0, &p), 1.0);
        assert_eq!(scale_at_distance(5000.0, &p), 1.0);
    }

    #[test]
    fn falloff_is_monotonic_over_the_whole_radius() {
        let p = params();
        let mut previous = p.max_scale;
        for step in 0..=240 {
            let d = step as f32 / 2.0; // 0 .. 120 logical px
            let s = scale_at_distance(d, &p);
            assert!(
                s <= previous + 1e-6,
                "not monotonic at d={d}: {previous} -> {s}"
            );
            assert!(s >= 1.0 && s <= p.max_scale, "out of range at d={d}: {s}");
            previous = s;
        }
    }

    #[test]
    fn neighbour_influence_controls_the_breadth_of_the_falloff() {
        let mut narrow = params();
        narrow.neighbor_influence = 0.0; // exponent 3
        let mut broad = params();
        broad.neighbor_influence = 1.0; // exponent 1
        assert_eq!(narrow.falloff_exponent(), 3.0);
        assert_eq!(broad.falloff_exponent(), 1.0);
        // 56 px away from the pointer: the broad setting gives the neighbour more growth.
        let a = scale_at_distance(56.0, &narrow);
        let b = scale_at_distance(56.0, &broad);
        assert!(b > a, "broad {b} should exceed narrow {a}");
        assert!(a > 1.0 && b > 1.0);
        // Both still reach exactly the maximum directly under the pointer.
        assert_eq!(scale_at_distance(0.0, &narrow), narrow.max_scale);
        assert_eq!(scale_at_distance(0.0, &broad), broad.max_scale);
        // Influence is clamped to 0..1 and repairs non-finite values.
        let mut icon = IconSettings::default();
        icon.neighbor_influence = 9.0;
        assert_eq!(
            MagnifyParams::from_settings(48.0, &icon).neighbor_influence,
            1.0
        );
        icon.neighbor_influence = f32::NAN;
        assert!(
            MagnifyParams::from_settings(48.0, &icon)
                .neighbor_influence
                .is_finite()
        );
    }

    #[test]
    fn perpendicular_distance_attenuates_to_zero() {
        let p = params();
        let on_axis = scale_at_distance(0.0, &p);
        let tolerance = p.cross_tolerance();
        assert!((tolerance - 81.0).abs() < 1e-3, "tolerance was {tolerance}");
        let half = magnification_scales(PointerSample::new(224.0, tolerance / 2.0), &FIVE, &p);
        assert!((half[2] - (1.0 + (on_axis - 1.0) * 0.5)).abs() < 1e-4);
        let outside = magnification_scales(PointerSample::new(224.0, tolerance + 1.0), &FIVE, &p);
        assert_eq!(
            outside,
            vec![1.0; 5],
            "no growth outside the tolerance band"
        );
        // Sensitivity widens the band.
        let mut sensitive = params();
        sensitive.sensitivity = 1.0;
        assert!(sensitive.cross_tolerance() > p.cross_tolerance());
        let mut dull = params();
        dull.sensitivity = 0.0;
        assert!(dull.cross_tolerance() < p.cross_tolerance());
    }

    #[test]
    fn disabled_or_degenerate_parameters_never_magnify() {
        let off = MagnifyParams::disabled(48.0);
        assert!(!off.is_active());
        assert_eq!(off.max_scale, 1.0);
        assert_eq!(
            magnification_scales(PointerSample::new(0.0, 0.0), &FIVE, &off),
            vec![1.0; 5]
        );
        // A radius of zero or a max scale of 1.0 is inert.
        let mut p = params();
        p.radius = 0.0;
        assert!(!p.is_active());
        p = params();
        p.max_scale = 1.0;
        assert!(!p.is_active());
        // Empty input is safe.
        assert!(magnification_scales(PointerSample::new(0.0, 0.0), &[], &params()).is_empty());
        // Non-finite input never escapes.
        let junk = magnification_scales(
            PointerSample::new(f32::NAN, f32::NAN),
            &[f32::NAN, 0.0],
            &params(),
        );
        assert!(
            junk.iter()
                .all(|s| s.is_finite() && (1.0..=1.5).contains(s))
        );
    }

    #[test]
    fn parameters_respect_both_the_scale_and_the_pixel_cap() {
        let mut icon = IconSettings::default();
        icon.max_scale = 2.5;
        icon.max_icon_size = 84; // 84 / 48 = 1.75 → the pixel cap wins
        let p = MagnifyParams::from_settings(48.0, &icon);
        assert!(
            (p.max_scale - 1.75).abs() < 1e-3,
            "max_scale was {}",
            p.max_scale
        );
        assert!((p.max_size() - 84.0).abs() < 1e-3);
        // The scale cap wins when it is the smaller of the two.
        icon.max_icon_size = 192;
        icon.max_scale = 1.4;
        let p = MagnifyParams::from_settings(48.0, &icon);
        assert!((p.max_scale - 1.4).abs() < 1e-3);
        // Never below 1.0 even for nonsense input.
        icon.max_scale = 0.1;
        assert_eq!(
            MagnifyParams::from_settings(48.0, &icon).max_scale,
            MAX_SCALE_RANGE.0
        );
    }

    #[test]
    fn dpi_scaling_equivalence_logical_maths_is_physical_maths() {
        // DPI rule: the magnification maths runs entirely in **logical** pixels and is converted
        // to physical pixels only at the render boundary. So the same physical situation (every
        // coordinate multiplied by the DPI factor) must yield *identical* scale factors after
        // dividing by the factor, and the rendered rectangle must be the logical rectangle times
        // the factor.
        let p = params();
        let logical = magnification_scales(PointerSample::new(224.0, 0.0), &FIVE, &p);
        for dpi in [1.0_f32, 1.25, 1.5, 2.0] {
            // Physical mouse position as Windows reports it → logical dock coordinates.
            let physical_pointer = (224.0 * dpi, 0.0);
            let logical_pointer = (physical_pointer.0 / dpi, physical_pointer.1 / dpi);
            let physical = magnification_scales(
                PointerSample::new(logical_pointer.0, logical_pointer.1),
                &FIVE,
                &p,
            );
            for (a, b) in logical.iter().zip(&physical) {
                assert!((a - b).abs() < 1e-6, "dpi {dpi}: {a} vs {b}");
            }
            // And the drawn rectangle is the logical rectangle times the DPI factor.
            let slot = Rect::new(10.0, 10.0, 48.0, 48.0);
            let logical_rect = tile_rect(
                Orientation::Horizontal,
                Grow::TowardStart,
                slot,
                10.0 + 24.0,
                48.0,
                p.max_scale,
                0.0,
            );
            let scaled_slot = Rect::new(slot.x * dpi, slot.y * dpi, slot.w * dpi, slot.h * dpi);
            let physical_rect = tile_rect(
                Orientation::Horizontal,
                Grow::TowardStart,
                scaled_slot,
                (10.0 + 24.0) * dpi,
                48.0 * dpi,
                p.max_scale,
                0.0,
            );
            assert!((physical_rect.w - logical_rect.w * dpi).abs() < 1e-3);
            assert!((physical_rect.x - logical_rect.x * dpi).abs() < 1e-3);
        }
    }

    #[test]
    fn redistribution_keeps_the_order_and_never_overlaps() {
        let resting = FIVE.to_vec();
        let scales = magnification_scales(PointerSample::new(224.0, 0.0), &resting, &params());
        let moved = redistribute_centers(&resting, &scales, 48.0, 8.0, 2);
        // The anchored icon stays exactly where it was.
        assert_eq!(moved[2], resting[2]);
        // Order is preserved and strictly increasing.
        for pair in moved.windows(2) {
            assert!(pair[1] > pair[0], "order broken: {moved:?}");
        }
        // The gap between two neighbouring icons is exactly the configured spacing, so their
        // magnified rectangles can never overlap.
        for i in 0..4 {
            let half_a = 48.0 * scales[i] / 2.0;
            let half_b = 48.0 * scales[i + 1] / 2.0;
            let gap = moved[i + 1] - moved[i] - half_a - half_b;
            assert!((gap - 8.0).abs() < 1e-3, "gap {gap} at pair {i}: {moved:?}");
        }
        // Neighbours are pushed away from the pointer, not toward it.
        assert!(moved[1] < resting[1] && moved[0] < resting[0]);
        assert!(moved[3] > resting[3] && moved[4] > resting[4]);
    }

    #[test]
    fn redistribution_without_magnification_is_the_identity() {
        let resting = FIVE.to_vec();
        let ones = vec![1.0; 5];
        for anchor in 0..5 {
            let moved = redistribute_centers(&resting, &ones, 48.0, 8.0, anchor);
            for (a, b) in moved.iter().zip(&resting) {
                assert!((a - b).abs() < 1e-4, "anchor {anchor}: {moved:?}");
            }
        }
        // Degenerate inputs are returned unchanged.
        assert_eq!(
            redistribute_centers(&resting, &[1.0], 48.0, 8.0, 0),
            resting
        );
        assert!(redistribute_centers(&[], &[], 48.0, 8.0, 0).is_empty());
        // An out-of-range anchor is clamped instead of panicking.
        let moved = redistribute_centers(&resting, &ones, 48.0, 8.0, 99);
        assert_eq!(moved.len(), 5);
    }

    #[test]
    fn tile_rect_at_rest_is_exactly_the_slot() {
        for orientation in [Orientation::Horizontal, Orientation::Vertical] {
            for grow in [Grow::TowardStart, Grow::TowardEnd, Grow::Center] {
                let slot = Rect::new(30.0, 40.0, 48.0, 48.0);
                let center = match orientation {
                    Orientation::Horizontal => slot.x + 24.0,
                    Orientation::Vertical => slot.y + 24.0,
                };
                let rect = tile_rect(orientation, grow, slot, center, 48.0, 1.0, 0.0);
                assert!(
                    (rect.x - slot.x).abs() < 1e-4,
                    "{orientation:?} {grow:?}: {rect:?}"
                );
                assert!(
                    (rect.y - slot.y).abs() < 1e-4,
                    "{orientation:?} {grow:?}: {rect:?}"
                );
                assert!((rect.w - 48.0).abs() < 1e-4);
                assert!((rect.h - 48.0).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn tile_rect_grows_away_from_the_anchored_edge() {
        let slot = Rect::new(30.0, 40.0, 48.0, 48.0);
        let center = slot.x + 24.0;
        // Bottom dock: grows upward → the bottom edge stays put.
        let bottom = tile_rect(
            Orientation::Horizontal,
            Grow::TowardStart,
            slot,
            center,
            48.0,
            1.5,
            0.0,
        );
        assert!((bottom.bottom() - slot.bottom()).abs() < 1e-4);
        assert!((bottom.h - 72.0).abs() < 1e-4);
        assert!(
            (bottom.x + bottom.w / 2.0 - center).abs() < 1e-4,
            "centre must not move"
        );
        // Top dock: grows downward → the top edge stays put.
        let top = tile_rect(
            Orientation::Horizontal,
            Grow::TowardEnd,
            slot,
            center,
            48.0,
            1.5,
            0.0,
        );
        assert!((top.y - slot.y).abs() < 1e-4);
        // Floating: grows around the centre.
        let floating = tile_rect(
            Orientation::Horizontal,
            Grow::Center,
            slot,
            center,
            48.0,
            1.5,
            0.0,
        );
        assert!((floating.y + floating.h / 2.0 - (slot.y + 24.0)).abs() < 1e-4);
        // Vertical dock, left-anchored: grows rightward → the left edge stays put.
        let vslot = Rect::new(30.0, 400.0, 48.0, 48.0);
        let vcenter = vslot.y + 24.0;
        let left = tile_rect(
            Orientation::Vertical,
            Grow::TowardEnd,
            vslot,
            vcenter,
            48.0,
            2.0,
            0.0,
        );
        assert!((left.x - vslot.x).abs() < 1e-4);
        assert!((left.w - 96.0).abs() < 1e-4);
        // A lift moves the tile along the growth direction only.
        let lifted = tile_rect(
            Orientation::Horizontal,
            Grow::TowardStart,
            slot,
            center,
            48.0,
            1.0,
            4.0,
        );
        assert!((lifted.y - (slot.y - 4.0)).abs() < 1e-4);
        assert!((lifted.x - slot.x).abs() < 1e-4);
        // Non-finite scale falls back to 1.0 and never produces NaN.
        let junk = tile_rect(
            Orientation::Horizontal,
            Grow::Center,
            slot,
            center,
            48.0,
            f32::NAN,
            f32::NAN,
        );
        assert!(junk.x.is_finite() && junk.y.is_finite() && junk.w.is_finite());
    }

    #[test]
    fn grow_direction_follows_the_dock_position() {
        assert_eq!(Grow::for_position(DockPosition::Bottom), Grow::TowardStart);
        assert_eq!(Grow::for_position(DockPosition::Right), Grow::TowardStart);
        assert_eq!(Grow::for_position(DockPosition::Top), Grow::TowardEnd);
        assert_eq!(Grow::for_position(DockPosition::Left), Grow::TowardEnd);
        assert_eq!(Grow::for_position(DockPosition::Floating), Grow::Center);
        // Unit vectors.
        assert_eq!(
            Grow::TowardStart.axis_vector(Orientation::Horizontal),
            (0.0, -1.0)
        );
        assert_eq!(
            Grow::TowardEnd.axis_vector(Orientation::Vertical),
            (1.0, 0.0)
        );
        assert_eq!(
            Grow::Center.axis_vector(Orientation::Horizontal),
            (0.0, 0.0)
        );
    }

    #[test]
    fn headroom_is_zero_for_the_default_configuration() {
        let mut icon = IconSettings::default();
        icon.max_scale = 1.5;
        icon.magnification_radius = DEFAULT_MAGNIFICATION_RADIUS;
        let p = MagnifyParams::from_settings(48.0, &icon);
        // 1.5 x 48 = 72: growth 24 → 12 per end, and padding + shadow margin already cover it.
        let h = headroom(48.0, &p, 10.0, 14.0, false);
        assert_eq!(
            h.main_each, 0.0,
            "default settings must not enlarge the window"
        );
        assert_eq!(h.cross_far, 0.0);
        // Tooltips reserve their strip.
        let with_tooltip = headroom(48.0, &p, 10.0, 14.0, true);
        assert_eq!(with_tooltip.cross_far, TOOLTIP_HEADROOM);
        assert_eq!(with_tooltip.main_each, 0.0);
    }

    #[test]
    fn headroom_grows_with_the_maximum_scale_and_is_capped() {
        let mut icon = IconSettings::default();
        icon.max_icon_size = 192;
        icon.max_scale = 2.5;
        let p = MagnifyParams::from_settings(48.0, &icon);
        let h = headroom(48.0, &p, 10.0, 14.0, false);
        // growth = 72 → 36 - 24 = 12 per end; cross 72 - 24 = 48.
        assert!((h.main_each - 12.0).abs() < 1e-3, "{}", h.main_each);
        assert!((h.cross_far - 48.0).abs() < 1e-3, "{}", h.cross_far);
        assert!(h.main_each > 0.0 && h.cross_far > 0.0);
        // Disabled magnification reserves nothing (except the tooltip strip).
        let off = MagnifyParams::disabled(48.0);
        let h = headroom(48.0, &off, 10.0, 14.0, false);
        assert_eq!(h, Headroom::default());
        assert_eq!(
            headroom(48.0, &off, 10.0, 14.0, true).cross_far,
            TOOLTIP_HEADROOM
        );
        // Absurd scales stay inside MAX_HEADROOM.
        icon.max_scale = 2.5;
        let p = MagnifyParams::from_settings(200.0, &icon);
        let h = headroom(200.0, &p, 0.0, 0.0, true);
        assert!(h.main_each <= MAX_HEADROOM && h.cross_far <= MAX_HEADROOM);
    }

    #[test]
    fn nearest_index_picks_the_closest_icon() {
        assert_eq!(nearest_index(224.0, &FIVE), Some(2));
        assert_eq!(nearest_index(0.0, &FIVE), Some(0));
        assert_eq!(nearest_index(1000.0, &FIVE), Some(4));
        assert_eq!(nearest_index(196.0, &FIVE), Some(1));
        assert_eq!(nearest_index(10.0, &[]), None);
        assert_eq!(nearest_index(10.0, &[f32::NAN]), None);
    }
}
