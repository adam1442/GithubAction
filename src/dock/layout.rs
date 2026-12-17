//! Reusable dock layout model. Pure geometry: no GUI types, no Win32.
//!
//! All values are **logical pixels** (DPI-independent) unless a function says otherwise; the
//! platform layer multiplies by the monitor scale factor. [`DockLayout::compute`] derives *every*
//! rectangle (window, panel, grip, one slot per tile) from a small set of [`DockMetrics`], an
//! [`Orientation`] and a tile count, so no icon position is ever hard-coded. The same model
//! drives rendering, content-aware window sizing and pointer hit-testing (drag insertion), which
//! keeps all three guaranteed-consistent.
//!
//! # Headroom (Agent 03B)
//!
//! Magnification and tooltips need room that the resting panel does not have. Instead of a second
//! layout model, `DockLayout` keeps **one** model and reserves extra room on two sides:
//!
//! * `header` - extra length on the main axis *before* the first tile (after the shadow margin),
//! * `footer` - extra length on the main axis *after* the last tile,
//! * `cross_far` - extra thickness on the cross axis, on the side *away* from the screen edge the
//!   dock is anchored to (`cross_far_at_start` says which side that is).
//!
//! The panel keeps its visual thickness (`icon + 2*padding`) and is simply shifted into the extra
//! room, so the dock still hugs its screen edge exactly as before while the window provides space
//! above (or beside) it for magnified icons, their lift and their tooltips. With no headroom the
//! layout is byte-for-byte the Agent 01/02 layout.

use crate::config::settings::{DockPosition, DockSettings, IconSettings, Orientation, ScreenPoint};
use crate::dock::magnify::{Grow, Headroom, MagnifyParams, headroom};

/// Default padding between the glass panel edge and the first/last tile.
pub const PANEL_PADDING: f32 = 10.0;
/// Default gap between neighbouring tiles.
pub const ITEM_GAP: f32 = 8.0;
/// Transparent margin around the panel reserved for the drop shadow.
///
/// The shadow itself is drawn from the Liquid Glass configuration (`shadow_softness`), which is
/// clamped by the performance mode; this margin only guarantees the window is bigger than the
/// panel so that the shadow is not clipped. It is deliberately a constant: it is a window-sizing
/// concern, not an appearance setting.
pub const SHADOW_MARGIN: f32 = 14.0;
/// Default distance between the (shadow-inclusive) window and the work-area edge.
pub const WINDOW_EDGE_GAP: f32 = 4.0;
/// Thickness of the drag grip at the start of the dock (the draggable "window control area").
pub const GRIP_SIZE: f32 = 12.0;
/// Number of built-in action tiles appended after the application tiles ("Add" and "Settings").
pub const ACTION_TILES: usize = 2;
/// Thickness of the insertion marker shown while dragging.
pub const MARKER_THICKNESS: f32 = 3.0;
/// Distance (logical px) from a work-area edge within which a released dock snaps to the edge.
pub const SNAP_DISTANCE: f32 = 28.0;

/// A rectangle in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    pub fn origin(&self) -> (f32, f32) {
        (self.x, self.y)
    }
    pub fn size(&self) -> (f32, f32) {
        (self.w, self.h)
    }
    pub fn scaled(&self, factor: f32) -> Rect {
        Rect::new(
            self.x * factor,
            self.y * factor,
            self.w * factor,
            self.h * factor,
        )
    }
}

/// Everything the layout depends on besides the tile count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DockMetrics {
    pub icon: f32,
    pub spacing: f32,
    pub padding: f32,
    /// Distance between the window and the work-area edge it is anchored to.
    pub margin: f32,
    pub corner_radius: f32,
    /// Length of the drag grip along the main axis; `0.0` when the dock is locked.
    pub grip: f32,
    /// Extra main-axis room between the shadow margin and the grip/first tile (`0.0` by default).
    pub header: f32,
    /// Extra main-axis room after the last tile (`0.0` by default).
    pub footer: f32,
    /// Extra cross-axis thickness on the far side of the dock (`0.0` by default).
    pub cross_far: f32,
    /// `true` when `cross_far` sits at the start of the cross axis (the top/left of the window).
    pub cross_far_at_start: bool,
}

impl DockMetrics {
    /// Metrics for the persisted dock settings (no headroom: the resting layout).
    pub fn from_settings(dock: &DockSettings) -> Self {
        Self {
            icon: f32::from(dock.icon_size),
            spacing: f32::from(dock.spacing),
            padding: f32::from(dock.padding),
            margin: f32::from(dock.margin),
            corner_radius: f32::from(dock.corner_radius),
            grip: if dock.locked { 0.0 } else { GRIP_SIZE },
            header: 0.0,
            footer: 0.0,
            cross_far: 0.0,
            cross_far_at_start: false,
        }
    }

    /// Metrics for the persisted dock settings **including the room magnification and tooltips
    /// need** - this is what `AppModel` uses to size the real window.
    pub fn with_headroom(dock: &DockSettings, icon: &IconSettings) -> Self {
        let mut metrics = Self::from_settings(dock);
        metrics.apply_headroom(dock, icon);
        metrics
    }

    /// Computes and stores the headroom from the magnification configuration.
    ///
    /// The grow direction is derived from the dock position: a bottom/right dock grows toward the
    /// start of the cross axis (extra room on top/left of the window), a top/left dock toward the
    /// end, and a floating dock around its centre. Because a floating dock's on-screen position
    /// is top-left anchored, it keeps the extra room on the far side as well and its panel is
    /// shifted by half of it, so the visual centre barely moves.
    pub fn apply_headroom(&mut self, dock: &DockSettings, icon: &IconSettings) {
        let grow = Grow::for_position(dock.position);
        let params = if icon.magnification {
            MagnifyParams::from_settings(self.icon, icon)
        } else {
            MagnifyParams::disabled(self.icon)
        };
        let room = headroom(
            self.icon,
            &params,
            self.padding,
            SHADOW_MARGIN,
            icon.tooltips,
        );
        self.header = room.main_each;
        self.footer = room.main_each;
        let (far_at_start, far) = match grow {
            Grow::TowardStart => (true, room.cross_far),
            Grow::TowardEnd => (false, room.cross_far),
            Grow::Center => (false, room.cross_far / 2.0),
        };
        self.cross_far_at_start = far_at_start && far > 0.0;
        self.cross_far = far;
    }

    /// The headroom this metric set reserves.
    pub fn headroom(&self) -> Headroom {
        Headroom {
            main_each: self.header.max(self.footer),
            cross_far: self.cross_far,
        }
    }

    /// Default metrics for `icon_size` (Agent 01 behaviour).
    pub fn with_icon(icon_size: u16) -> Self {
        Self {
            icon: f32::from(icon_size),
            spacing: ITEM_GAP,
            padding: PANEL_PADDING,
            margin: WINDOW_EDGE_GAP,
            corner_radius: f32::from(icon_size) * 0.45,
            grip: GRIP_SIZE,
            header: 0.0,
            footer: 0.0,
            cross_far: 0.0,
            cross_far_at_start: false,
        }
    }
}

/// A fully computed dock layout. Slot rectangles are relative to the dock window's top-left.
#[derive(Clone, Debug, PartialEq)]
pub struct DockLayout {
    pub metrics: DockMetrics,
    pub orientation: Orientation,
    /// Window size including the shadow margin.
    pub window: (f32, f32),
    /// The visible glass panel (window minus shadow margin).
    pub panel: Rect,
    /// The drag grip, when the dock is unlocked.
    pub grip: Option<Rect>,
    /// One rectangle per tile, in order (application tiles first, then the action tiles).
    pub slots: Vec<Rect>,
}

impl DockLayout {
    /// Computes the layout for `tiles` tiles. Zero tiles still yields a valid (one-slot) size.
    pub fn compute(metrics: DockMetrics, orientation: Orientation, tiles: usize) -> Self {
        let horizontal = orientation == Orientation::Horizontal;
        let n = tiles.max(1) as f32;
        let has_grip = metrics.grip > 0.0;
        let grip_span = if has_grip {
            metrics.grip + metrics.spacing
        } else {
            0.0
        };
        // Main-axis length of the tile row itself (grip + tiles + gaps + padding). The panel is
        // exactly this long plus the shadow margin; the headroom is added *outside* the panel.
        let row =
            grip_span + n * metrics.icon + (n - 1.0) * metrics.spacing + 2.0 * metrics.padding;
        let along = row + 2.0 * SHADOW_MARGIN + metrics.header + metrics.footer;
        // Cross-axis thickness of the panel (padding on both sides of one icon).
        let panel_across = metrics.icon + 2.0 * metrics.padding;
        let across = panel_across + 2.0 * SHADOW_MARGIN + metrics.cross_far;
        let window = if horizontal {
            (along, across)
        } else {
            (across, along)
        };
        // The panel keeps its visual size (`row` x `panel_across`) and is shifted into the headroom
        // on the far side of the cross axis, so the dock still hugs its screen edge. The shadow
        // margin always stays between the panel and the window edge.
        let panel_main_start = metrics.header + SHADOW_MARGIN;
        let panel_cross_start = if metrics.cross_far_at_start {
            SHADOW_MARGIN + metrics.cross_far
        } else {
            SHADOW_MARGIN
        };
        let panel = if horizontal {
            Rect::new(panel_main_start, panel_cross_start, row, panel_across)
        } else {
            Rect::new(panel_cross_start, panel_main_start, panel_across, row)
        };

        let start = metrics.header + SHADOW_MARGIN + metrics.padding;
        let cross = SHADOW_MARGIN + metrics.padding + metrics.cross_far;
        let rect_at = |main: f32, length: f32, thickness: f32| {
            if horizontal {
                Rect::new(main, cross, length, thickness)
            } else {
                Rect::new(cross, main, thickness, length)
            }
        };
        let mut cursor = start;
        let grip = has_grip.then(|| {
            let r = rect_at(cursor, metrics.grip, metrics.icon);
            cursor += metrics.grip + metrics.spacing;
            r
        });
        let slots = (0..tiles)
            .map(|_| {
                let r = rect_at(cursor, metrics.icon, metrics.icon);
                cursor += metrics.icon + metrics.spacing;
                r
            })
            .collect();
        Self {
            metrics,
            orientation,
            window,
            panel,
            grip,
            slots,
        }
    }

    fn main_axis(&self, x: f32, y: f32) -> f32 {
        match self.orientation {
            Orientation::Horizontal => x,
            Orientation::Vertical => y,
        }
    }

    /// Index of the slot under the point (window coordinates), if any (resting layout).
    pub fn slot_at(&self, x: f32, y: f32) -> Option<usize> {
        self.slots.iter().position(|s| s.contains(x, y))
    }

    /// Index of the tile under the point when `slots` are the **magnified** rectangles.
    ///
    /// Magnified tiles can extend above the resting panel, so hit-testing has to use the same
    /// rectangles that were drawn. Falls back to the resting slots when `slots` is empty.
    pub fn slot_at_in(slots: &[Rect], x: f32, y: f32) -> Option<usize> {
        slots.iter().position(|s| s.contains(x, y))
    }

    /// Pointer position along the dock axis, in window coordinates.
    pub fn axis_of(&self, x: f32, y: f32) -> f32 {
        self.main_axis(x, y)
    }

    /// Perpendicular distance from the dock's cross-axis centre line, in window coordinates.
    pub fn cross_distance(&self, x: f32, y: f32) -> f32 {
        match self.orientation {
            Orientation::Horizontal => (y - (self.panel.y + self.panel.h / 2.0)).abs(),
            Orientation::Vertical => (x - (self.panel.x + self.panel.w / 2.0)).abs(),
        }
    }

    /// Total headroom reserved by this layout (the amount of window room that exists only for
    /// magnification and tooltips).
    pub fn headroom(&self) -> (f32, f32, f32) {
        (
            self.metrics.header,
            self.metrics.footer,
            self.metrics.cross_far,
        )
    }

    /// Insertion gap (`0..=items`) nearest to the point, considering only the first `items`
    /// slots (the application tiles). Gap `i` means "in front of item `i`".
    pub fn gap_index(&self, x: f32, y: f32, items: usize) -> usize {
        let main = self.main_axis(x, y);
        self.slots
            .iter()
            .take(items)
            .filter(|s| self.main_axis(s.x + s.w / 2.0, s.y + s.h / 2.0) < main)
            .count()
    }

    /// Thin rectangle marking insertion gap `gap` (window coordinates).
    pub fn gap_marker(&self, gap: usize, items: usize) -> Option<Rect> {
        let first = self.slots.first()?;
        let half_gap = self.metrics.spacing / 2.0;
        let main = if gap < items.min(self.slots.len()) {
            let s = &self.slots[gap];
            self.main_axis(s.x, s.y) - half_gap
        } else if items > 0 {
            let s = &self.slots[items.min(self.slots.len()) - 1];
            self.main_axis(s.right(), s.bottom()) + half_gap
        } else {
            self.main_axis(first.x, first.y) - half_gap
        };
        let t = MARKER_THICKNESS;
        Some(match self.orientation {
            Orientation::Horizontal => Rect::new(main - t / 2.0, first.y, t, first.h),
            Orientation::Vertical => Rect::new(first.x, main - t / 2.0, first.w, t),
        })
    }
}

/// Window size (including shadow margin) for `tiles` tiles of `icon_size` pixels, with default
/// spacing and padding. Kept for Agent 01 compatibility; new code uses [`DockLayout`].
pub fn dock_size(icon_size: u16, orientation: Orientation, tiles: usize) -> (f32, f32) {
    DockLayout::compute(DockMetrics::with_icon(icon_size), orientation, tiles).window
}

/// Top-left window origin for `position` inside `area` (normally the monitor work area, i.e.
/// excluding the taskbar), keeping `margin` between window and edge.
///
/// `Floating` places the window at `custom` **relative to the area's top-left** and falls back
/// to bottom-centre when unset. The result is clamped so the window never leaves `area`.
pub fn place_window(
    area: Rect,
    size: (f32, f32),
    position: DockPosition,
    custom: Option<ScreenPoint>,
    margin: f32,
) -> (f32, f32) {
    let (w, h) = size;
    let centre_x = area.x + (area.w - w) / 2.0;
    let centre_y = area.y + (area.h - h) / 2.0;
    let bottom_y = area.y + area.h - h - margin;
    let (x, y) = match position {
        DockPosition::Top => (centre_x, area.y + margin),
        DockPosition::Bottom => (centre_x, bottom_y),
        DockPosition::Left => (area.x + margin, centre_y),
        DockPosition::Right => (area.x + area.w - w - margin, centre_y),
        DockPosition::Floating => match custom {
            Some(p) => (area.x + p.x, area.y + p.y),
            None => (centre_x, bottom_y),
        },
    };
    clamp_into(area, size, (x, y))
}

/// Agent 01 entry point: `custom` is an absolute coordinate and the margin is
/// [`WINDOW_EDGE_GAP`].
pub fn anchor_origin(
    area: Rect,
    size: (f32, f32),
    position: DockPosition,
    custom: Option<ScreenPoint>,
) -> (f32, f32) {
    let relative = custom.map(|p| ScreenPoint {
        x: p.x - area.x,
        y: p.y - area.y,
    });
    place_window(area, size, position, relative, WINDOW_EDGE_GAP)
}

/// Keeps a window of `size` fully inside `area` (if it is larger, it pins to the top-left).
pub fn clamp_into(area: Rect, size: (f32, f32), origin: (f32, f32)) -> (f32, f32) {
    let max_x = (area.x + area.w - size.0).max(area.x);
    let max_y = (area.y + area.h - size.1).max(area.y);
    (origin.0.clamp(area.x, max_x), origin.1.clamp(area.y, max_y))
}

/// The edge of `area` nearest to a window, with its distance.
pub fn nearest_edge(area: Rect, origin: (f32, f32), size: (f32, f32)) -> (DockPosition, f32) {
    [
        (DockPosition::Left, (origin.0 - area.x).abs()),
        (
            DockPosition::Right,
            (area.right() - (origin.0 + size.0)).abs(),
        ),
        (DockPosition::Top, (origin.1 - area.y).abs()),
        (
            DockPosition::Bottom,
            (area.bottom() - (origin.1 + size.1)).abs(),
        ),
    ]
    .into_iter()
    .min_by(|a, b| a.1.total_cmp(&b.1))
    .expect("four candidates")
}

/// If a released window is within `threshold` of a work-area edge, returns that edge so the
/// dock can snap to it; otherwise `None` (the dock stays floating).
pub fn snap_position(
    area: Rect,
    origin: (f32, f32),
    size: (f32, f32),
    threshold: f32,
) -> Option<DockPosition> {
    let (edge, distance) = nearest_edge(area, origin, size);
    (distance <= threshold).then_some(edge)
}

/// Width of the invisible reveal strip for an auto-hidden dock, in logical pixels.
/// Sensitivity `1..=10` maps to 3..=12 px; it never exceeds the shadow margin so the strip never
/// covers the (hidden) panel area.
pub fn reveal_strip_px(sensitivity: u8) -> f32 {
    (2.0 + f32::from(sensitivity.clamp(1, 10))).min(SHADOW_MARGIN)
}

/// The thin window rectangle an auto-hidden dock collapses to: `strip` pixels thick, flush with
/// `edge` of `area`, aligned with the dock's normal position along the edge. Because the hidden
/// window is only this big it never blocks the Taskbar or other applications.
pub fn hidden_strip(
    area: Rect,
    origin: (f32, f32),
    size: (f32, f32),
    edge: DockPosition,
    strip: f32,
) -> Rect {
    match edge {
        DockPosition::Top | DockPosition::Floating => Rect::new(origin.0, area.y, size.0, strip),
        DockPosition::Bottom => Rect::new(origin.0, area.bottom() - strip, size.0, strip),
        DockPosition::Left => Rect::new(area.x, origin.1, strip, size.1),
        DockPosition::Right => Rect::new(area.right() - strip, origin.1, strip, size.1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 1920.0,
        h: 1040.0,
    };

    fn layout(n: usize, o: Orientation) -> DockLayout {
        DockLayout::compute(DockMetrics::with_icon(48), o, n)
    }

    #[test]
    fn size_grows_with_tiles_and_swaps_for_vertical() {
        let (w, h) = dock_size(48, Orientation::Horizontal, 3);
        assert_eq!(h, 48.0 + 20.0 + 28.0);
        assert_eq!(w, GRIP_SIZE + 8.0 + 3.0 * 48.0 + 2.0 * 8.0 + 20.0 + 28.0);
        let (vw, vh) = dock_size(48, Orientation::Vertical, 3);
        assert_eq!((vw, vh), (h, w));
    }

    #[test]
    fn zero_tiles_still_has_a_valid_size() {
        let (w, _) = dock_size(48, Orientation::Horizontal, 0);
        assert!(w > 0.0);
        assert!(layout(0, Orientation::Horizontal).slots.is_empty());
    }

    #[test]
    fn slots_are_evenly_spaced_and_inside_the_panel() {
        for orientation in [Orientation::Horizontal, Orientation::Vertical] {
            let l = layout(7, orientation);
            assert_eq!(l.slots.len(), 7);
            for pair in l.slots.windows(2) {
                let step = match orientation {
                    Orientation::Horizontal => pair[1].x - pair[0].x,
                    Orientation::Vertical => pair[1].y - pair[0].y,
                };
                assert_eq!(step, 48.0 + 8.0);
            }
            for s in &l.slots {
                assert!(s.x >= l.panel.x && s.right() <= l.panel.right());
                assert!(s.y >= l.panel.y && s.bottom() <= l.panel.bottom());
            }
            // The last tile ends exactly `padding` before the panel edge.
            let last = l.slots.last().unwrap();
            let end = match orientation {
                Orientation::Horizontal => l.panel.right() - last.right(),
                Orientation::Vertical => l.panel.bottom() - last.bottom(),
            };
            assert_eq!(end, 10.0);
        }
    }

    #[test]
    fn adding_and_removing_tiles_resizes_by_one_slot_step() {
        let a = layout(4, Orientation::Horizontal).window.0;
        let b = layout(5, Orientation::Horizontal).window.0;
        let c = layout(3, Orientation::Horizontal).window.0;
        assert_eq!(b - a, 56.0);
        assert_eq!(a - c, 56.0);
    }

    #[test]
    fn custom_metrics_change_the_size() {
        let mut m = DockMetrics::with_icon(64);
        m.spacing = 0.0;
        m.padding = 0.0;
        m.grip = 0.0;
        let l = DockLayout::compute(m, Orientation::Horizontal, 3);
        assert_eq!(l.window, (3.0 * 64.0 + 28.0, 64.0 + 28.0));
        assert!(l.grip.is_none());
        assert_eq!(l.slots[1].x - l.slots[0].x, 64.0);
    }

    #[test]
    fn headroom_enlarges_the_window_but_not_the_panel() {
        use crate::config::settings::IconSettings;
        let mut dock = DockSettings {
            position: DockPosition::Bottom,
            ..DockSettings::default()
        };
        dock.icon_size = 48;
        dock.spacing = 8;
        dock.padding = 10;
        dock.corner_radius = 22;

        let mut icon = IconSettings::default();
        icon.max_scale = 2.5;
        icon.max_icon_size = 192;
        icon.tooltips = true;

        let resting = DockLayout::compute(
            DockMetrics::from_settings(&dock),
            Orientation::Horizontal,
            5,
        );
        let grown = DockLayout::compute(
            DockMetrics::with_headroom(&dock, &icon),
            Orientation::Horizontal,
            5,
        );
        // The panel keeps its exact resting size: only its position in the window moves.
        assert_eq!(grown.panel.w, resting.panel.w);
        assert_eq!(grown.panel.h, resting.panel.h);
        // The window gained room on the far (upper) side: the panel moves down inside it.
        assert!(grown.window.1 > resting.window.1, "window must grow");
        assert!(
            grown.panel.y > resting.panel.y,
            "panel must move away from the edge"
        );
        // Bottom edge of the panel stays at the same distance from the bottom of the window.
        let resting_bottom_gap = resting.window.1 - resting.panel.bottom();
        let grown_bottom_gap = grown.window.1 - grown.panel.bottom();
        assert_eq!(resting_bottom_gap, grown_bottom_gap);
        // At a 2.5x scale the max size also needs main-axis room on both ends.
        assert!(grown.window.0 > resting.window.0);
        assert_eq!(grown.metrics.header, grown.metrics.footer);
        // Tiles keep their size, order and spacing.
        assert_eq!(grown.slots.len(), 5);
        for pair in grown.slots.windows(2) {
            assert_eq!(pair[1].x - pair[0].x, 48.0 + 8.0);
        }
        // The magnified tile still fits inside the window when anchored on its resting centre.
        let grow = Grow::for_position(dock.position);
        let room = grown.headroom();
        assert!(room.2 >= 48.0);
        let magnified = crate::dock::magnify::tile_rect(
            Orientation::Horizontal,
            grow,
            grown.slots[2],
            grown.slots[2].x + 24.0,
            48.0,
            2.5,
            0.0,
        );
        assert!(
            magnified.y >= 0.0 && magnified.bottom() <= grown.window.1,
            "magnified tile {magnified:?} must stay inside the window {:?}",
            grown.window
        );
    }

    #[test]
    fn headroom_follows_the_anchored_edge() {
        use crate::config::settings::IconSettings;
        let mut icon = IconSettings::default();
        icon.max_scale = 2.5;
        icon.max_icon_size = 192;

        // A top dock grows downward: the panel stays at the top, room is added below.
        let mut top = DockSettings::default();
        top.position = DockPosition::Top;
        let l = DockLayout::compute(
            DockMetrics::with_headroom(&top, &icon),
            Orientation::Horizontal,
            3,
        );
        let resting =
            DockLayout::compute(DockMetrics::from_settings(&top), Orientation::Horizontal, 3);
        assert_eq!(l.panel.y, resting.panel.y, "top dock must stay at the top");
        assert!(l.window.1 > resting.window.1);
        assert_eq!(
            l.window.1 - l.panel.bottom(),
            resting.window.1 - resting.panel.bottom() + l.metrics.cross_far
        );

        // A left dock (vertical) grows rightward.
        let mut left = DockSettings::default();
        left.position = DockPosition::Left;
        let l = DockLayout::compute(
            DockMetrics::with_headroom(&left, &icon),
            Orientation::Vertical,
            3,
        );
        let resting =
            DockLayout::compute(DockMetrics::from_settings(&left), Orientation::Vertical, 3);
        assert_eq!(l.panel.x, resting.panel.x);
        assert!(l.window.0 > resting.window.0);
        assert_eq!(l.panel.w, resting.panel.w);
    }

    #[test]
    fn no_headroom_reproduces_the_resting_layout_exactly() {
        use crate::config::settings::IconSettings;
        let dock = DockSettings::default();
        // Default icon settings with tooltips off reserve nothing.
        let mut icon = IconSettings::default();
        icon.tooltips = false;
        let a = DockLayout::compute(
            DockMetrics::from_settings(&dock),
            Orientation::Horizontal,
            4,
        );
        let b = DockLayout::compute(
            DockMetrics::with_headroom(&dock, &icon),
            Orientation::Horizontal,
            4,
        );
        assert_eq!(a, b, "the default configuration must not change the layout");
        // Disabled magnification reserves nothing either, even at an extreme scale.
        icon.max_scale = 2.5;
        icon.max_icon_size = 192;
        icon.magnification = false;
        let c = DockLayout::compute(
            DockMetrics::with_headroom(&dock, &icon),
            Orientation::Horizontal,
            4,
        );
        assert_eq!(a, c);
    }

    #[test]
    fn adding_an_item_keeps_every_other_slot_stable() {
        // Layout stability invariant for the add/remove animation: inserting a tile shifts the
        // tiles after it by exactly one slot step and leaves the ones before it untouched.
        let m = DockMetrics::with_icon(48);
        let before = DockLayout::compute(m, Orientation::Horizontal, 4);
        let after = DockLayout::compute(m, Orientation::Horizontal, 5);
        for pair in after.slots.windows(2) {
            assert_eq!(pair[1].x - pair[0].x, 56.0);
        }
        // The first tile does not move at all when an item is appended at the end.
        assert_eq!(after.slots[0], before.slots[0]);
        // The panel grows by exactly one slot step.
        assert_eq!(after.panel.w - before.panel.w, 56.0);
        // Nothing else changes size.
        assert_eq!(after.panel.h, before.panel.h);
        assert_eq!(after.window.1, before.window.1);
    }

    #[test]
    fn hit_testing_uses_the_rectangles_that_were_drawn() {
        let l = DockLayout::compute(DockMetrics::with_icon(48), Orientation::Horizontal, 3);
        let slot = l.slots[1];
        assert_eq!(
            DockLayout::slot_at_in(&l.slots, slot.x + 5.0, slot.y + 5.0),
            Some(1)
        );
        // A magnified rectangle that sticks out above the panel is still hit-testable.
        let magnified = Rect::new(slot.x - 10.0, slot.y - 20.0, 68.0, 68.0);
        let slots = vec![l.slots[0], magnified, l.slots[2]];
        assert_eq!(
            DockLayout::slot_at_in(&slots, slot.x, slot.y - 15.0),
            Some(1)
        );
        assert_eq!(DockLayout::slot_at_in(&slots, 0.0, 0.0), None);
        // Axis / cross helpers.
        assert_eq!(l.axis_of(12.0, 99.0), 12.0);
        assert!((l.cross_distance(0.0, l.panel.y + l.panel.h / 2.0)).abs() < 1e-3);
    }

    #[test]
    fn locked_settings_remove_the_grip() {
        let mut s = DockSettings::default();
        let open = DockMetrics::from_settings(&s);
        s.locked = true;
        let locked = DockMetrics::from_settings(&s);
        let a = DockLayout::compute(open, Orientation::Horizontal, 2);
        let b = DockLayout::compute(locked, Orientation::Horizontal, 2);
        assert!(a.grip.is_some() && b.grip.is_none());
        assert_eq!(a.window.0 - b.window.0, GRIP_SIZE + ITEM_GAP);
    }

    #[test]
    fn gap_index_follows_the_pointer_between_items() {
        let l = layout(5, Orientation::Horizontal); // 3 items + 2 action tiles
        let y = l.slots[0].y + 10.0;
        assert_eq!(l.gap_index(l.slots[0].x - 5.0, y, 3), 0);
        assert_eq!(
            l.gap_index(l.slots[0].right() + 2.0, y, 3),
            1,
            "between 0 and 1"
        );
        assert_eq!(
            l.gap_index(l.slots[1].x + 30.0, y, 3),
            2,
            "right half of item 1"
        );
        assert_eq!(
            l.gap_index(l.slots[2].right() + 500.0, y, 3),
            3,
            "past the end"
        );
        // Action tiles never count as insertion targets.
        assert_eq!(l.gap_index(l.slots[4].x, y, 3), 3);
    }

    #[test]
    fn gap_index_works_vertically() {
        let l = layout(4, Orientation::Vertical);
        let x = l.slots[0].x + 10.0;
        assert_eq!(l.gap_index(x, l.slots[0].y - 4.0, 2), 0);
        assert_eq!(l.gap_index(x, l.slots[1].y + 40.0, 2), 2);
    }

    #[test]
    fn gap_marker_sits_between_slots() {
        let l = layout(5, Orientation::Horizontal);
        let m = l.gap_marker(1, 3).unwrap();
        let mid = (l.slots[0].right() + l.slots[1].x) / 2.0;
        assert!((m.x + m.w / 2.0 - mid).abs() < 0.01);
        assert_eq!(m.h, 48.0);
        let end = l.gap_marker(3, 3).unwrap();
        assert!(end.x > l.slots[2].right());
        // Empty dock: marker in front of the first slot.
        let empty = layout(2, Orientation::Horizontal);
        assert!(empty.gap_marker(0, 0).unwrap().x < empty.slots[0].x);
        assert!(
            layout(0, Orientation::Horizontal)
                .gap_marker(0, 0)
                .is_none()
        );
    }

    #[test]
    fn slot_hit_testing() {
        let l = layout(3, Orientation::Horizontal);
        let s = l.slots[1];
        assert_eq!(l.slot_at(s.x + 1.0, s.y + 1.0), Some(1));
        assert_eq!(
            l.slot_at(s.right() + 1.0, s.y + 1.0),
            None,
            "gap between tiles"
        );
    }

    #[test]
    fn bottom_is_centred_above_the_work_area_edge() {
        let size = dock_size(48, Orientation::Horizontal, 4);
        let (x, y) = anchor_origin(AREA, size, DockPosition::Bottom, None);
        assert!((x + size.0 / 2.0 - 960.0).abs() < 0.01);
        assert!((y + size.1 - (1040.0 - WINDOW_EDGE_GAP)).abs() < 0.01);
    }

    #[test]
    fn margin_moves_edge_positions() {
        let size = (200.0, 100.0);
        let (_, y) = place_window(AREA, size, DockPosition::Bottom, None, 20.0);
        assert_eq!(y + 100.0, 1020.0);
        let (x, _) = place_window(AREA, size, DockPosition::Left, None, 20.0);
        assert_eq!(x, 20.0);
        let (_, y) = place_window(AREA, size, DockPosition::Top, None, 0.0);
        assert_eq!(y, 0.0);
    }

    #[test]
    fn side_positions_are_vertically_centred() {
        let size = dock_size(48, Orientation::Vertical, 4);
        let (lx, ly) = anchor_origin(AREA, size, DockPosition::Left, None);
        let (rx, ry) = anchor_origin(AREA, size, DockPosition::Right, None);
        assert_eq!(lx, WINDOW_EDGE_GAP);
        assert_eq!(rx + size.0, 1920.0 - WINDOW_EDGE_GAP);
        assert_eq!(ly, ry);
    }

    #[test]
    fn floating_is_relative_to_the_area_and_clamped() {
        let size = (200.0, 100.0);
        let p = ScreenPoint { x: 300.0, y: 200.0 };
        assert_eq!(
            place_window(AREA, size, DockPosition::Floating, Some(p), 4.0),
            (300.0, 200.0)
        );
        let second = Rect::new(1920.0, 0.0, 1280.0, 1000.0);
        assert_eq!(
            place_window(second, size, DockPosition::Floating, Some(p), 4.0),
            (2220.0, 200.0)
        );
        let off = ScreenPoint {
            x: 5000.0,
            y: -50.0,
        };
        assert_eq!(
            place_window(AREA, size, DockPosition::Floating, Some(off), 4.0),
            (1720.0, 0.0)
        );
        // Legacy absolute entry point.
        assert_eq!(
            anchor_origin(AREA, size, DockPosition::Floating, Some(p)),
            (300.0, 200.0)
        );
    }

    #[test]
    fn oversized_window_pins_to_top_left() {
        let tiny = Rect::new(10.0, 20.0, 50.0, 50.0);
        assert_eq!(clamp_into(tiny, (100.0, 100.0), (30.0, 30.0)), (10.0, 20.0));
    }

    #[test]
    fn snapping_picks_the_nearest_edge_within_the_threshold() {
        let size = (400.0, 100.0);
        assert_eq!(
            snap_position(AREA, (500.0, 930.0), size, 28.0),
            Some(DockPosition::Bottom)
        );
        assert_eq!(
            snap_position(AREA, (10.0, 400.0), size, 28.0),
            Some(DockPosition::Left)
        );
        assert_eq!(
            snap_position(AREA, (1000.0, 300.0), size, 28.0),
            None,
            "middle of the screen stays floating"
        );
        // Near a corner the closer edge wins.
        assert_eq!(
            snap_position(AREA, (4.0, 10.0), size, 28.0),
            Some(DockPosition::Left)
        );
    }

    #[test]
    fn hidden_strip_is_thin_flush_with_the_edge_and_never_blocks_the_rest() {
        let size = (400.0, 100.0);
        let origin = (760.0, 936.0);
        let r = hidden_strip(AREA, origin, size, DockPosition::Bottom, 6.0);
        assert_eq!(r, Rect::new(760.0, 1034.0, 400.0, 6.0));
        let r = hidden_strip(AREA, (4.0, 300.0), (100.0, 400.0), DockPosition::Left, 6.0);
        assert_eq!(r, Rect::new(0.0, 300.0, 6.0, 400.0));
        let r = hidden_strip(
            AREA,
            (1816.0, 300.0),
            (100.0, 400.0),
            DockPosition::Right,
            6.0,
        );
        assert_eq!((r.x, r.w), (1914.0, 6.0));
        let r = hidden_strip(AREA, origin, size, DockPosition::Top, 6.0);
        assert_eq!((r.y, r.h), (0.0, 6.0));
    }

    #[test]
    fn reveal_strip_scales_with_sensitivity_but_stays_inside_the_shadow() {
        assert!(reveal_strip_px(1) < reveal_strip_px(10));
        assert!(reveal_strip_px(10) <= SHADOW_MARGIN);
        assert_eq!(reveal_strip_px(0), reveal_strip_px(1));
        assert_eq!(reveal_strip_px(200), reveal_strip_px(10));
    }
}
