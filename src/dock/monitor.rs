//! Platform-independent multi-monitor model and placement maths.
//!
//! The Win32 layer (`platform::windows::monitor`) enumerates displays into [`MonitorInfo`]
//! values in **physical pixels** (virtual-screen coordinates; the process is Per-Monitor-V2 DPI
//! aware). Everything here is pure so selection, fallback and per-monitor scaling are unit-tested
//! on any host.

use crate::config::settings::{DockPosition, ScreenPoint};
use crate::dock::layout::{Rect, place_window};

/// One display.
#[derive(Clone, Debug, PartialEq)]
pub struct MonitorInfo {
    /// Stable device name such as `\\.\DISPLAY1`. Persisted in the settings.
    pub id: String,
    /// Full monitor rectangle, physical pixels.
    pub bounds: Rect,
    /// Monitor minus Taskbar and other app bars, physical pixels.
    pub work_area: Rect,
    /// DPI scale factor (1.0 = 96 DPI, 1.5 = 144 DPI, ...).
    pub scale: f32,
    pub primary: bool,
}

impl MonitorInfo {
    /// Human-readable description for the settings window.
    pub fn describe(&self, index: usize) -> String {
        format!(
            "Display {}{} - {}x{} @ {}%",
            index + 1,
            if self.primary { " (primary)" } else { "" },
            self.bounds.w.round() as i32,
            self.bounds.h.round() as i32,
            (self.scale * 100.0).round() as i32
        )
    }
}

/// Picks the monitor to host the dock: the one named `wanted`, else the primary monitor, else the
/// first one. `None` only when no monitor exists at all. This is also the **disconnect recovery**
/// path: a persisted id that is no longer present silently falls back to the primary monitor.
pub fn select_monitor<'a>(
    monitors: &'a [MonitorInfo],
    wanted: Option<&str>,
) -> Option<&'a MonitorInfo> {
    wanted
        .and_then(|id| monitors.iter().find(|m| m.id == id))
        .or_else(|| monitors.iter().find(|m| m.primary))
        .or_else(|| monitors.first())
}

/// The monitor containing the physical point, or the nearest one (a dock dragged into a gap
/// between displays still belongs somewhere).
pub fn monitor_for_point(monitors: &[MonitorInfo], x: f32, y: f32) -> Option<&MonitorInfo> {
    monitors
        .iter()
        .find(|m| m.bounds.contains(x, y))
        .or_else(|| {
            monitors.iter().min_by(|a, b| {
                distance_to(&a.bounds, x, y).total_cmp(&distance_to(&b.bounds, x, y))
            })
        })
}

fn distance_to(r: &Rect, x: f32, y: f32) -> f32 {
    let dx = (r.x - x).max(0.0).max(x - r.right());
    let dy = (r.y - y).max(0.0).max(y - r.bottom());
    dx.hypot(dy)
}

/// Physical window rectangle for a dock of logical size `size` on `monitor`.
///
/// Sizes and margins are converted with **that monitor's** scale factor, so a dock moved between
/// a 100 % and a 150 % display keeps the same apparent size. `custom` is the persisted logical
/// offset from the monitor's work-area origin.
pub fn place_on_monitor(
    monitor: &MonitorInfo,
    size: (f32, f32),
    position: DockPosition,
    custom: Option<ScreenPoint>,
    margin: f32,
) -> Rect {
    let s = monitor.scale.max(0.5);
    let physical_size = (size.0 * s, size.1 * s);
    let custom_physical = custom.map(|p| ScreenPoint {
        x: p.x * s,
        y: p.y * s,
    });
    let (x, y) = place_window(
        monitor.work_area,
        physical_size,
        position,
        custom_physical,
        margin * s,
    );
    Rect::new(x, y, physical_size.0.round(), physical_size.1.round())
}

/// Converts a physical window origin back to the persisted logical offset relative to
/// `monitor`'s work area.
pub fn offset_for_origin(monitor: &MonitorInfo, origin: (f32, f32)) -> ScreenPoint {
    let s = monitor.scale.max(0.5);
    ScreenPoint {
        x: (origin.0 - monitor.work_area.x) / s,
        y: (origin.1 - monitor.work_area.y) / s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_monitors() -> Vec<MonitorInfo> {
        vec![
            MonitorInfo {
                id: r"\\.\DISPLAY1".into(),
                bounds: Rect::new(0.0, 0.0, 1920.0, 1080.0),
                work_area: Rect::new(0.0, 0.0, 1920.0, 1040.0),
                scale: 1.0,
                primary: true,
            },
            MonitorInfo {
                id: r"\\.\DISPLAY2".into(),
                bounds: Rect::new(1920.0, -200.0, 2880.0, 1800.0),
                work_area: Rect::new(1920.0, -200.0, 2880.0, 1760.0),
                scale: 1.5,
                primary: false,
            },
        ]
    }

    #[test]
    fn selection_prefers_the_saved_monitor_then_primary_then_first() {
        let m = two_monitors();
        assert_eq!(
            select_monitor(&m, Some(r"\\.\DISPLAY2")).unwrap().id,
            m[1].id
        );
        assert_eq!(select_monitor(&m, None).unwrap().id, m[0].id);
        // Disconnected monitor: fall back to the primary one.
        assert_eq!(
            select_monitor(&m, Some(r"\\.\DISPLAY9")).unwrap().id,
            m[0].id
        );
        // No primary flag at all: first monitor.
        let mut none_primary = m.clone();
        none_primary[0].primary = false;
        assert_eq!(select_monitor(&none_primary, None).unwrap().id, m[0].id);
        assert!(select_monitor(&[], None).is_none());
    }

    #[test]
    fn point_lookup_handles_negative_coordinates_and_gaps() {
        let m = two_monitors();
        assert_eq!(monitor_for_point(&m, 100.0, 100.0).unwrap().id, m[0].id);
        assert_eq!(monitor_for_point(&m, 2000.0, -100.0).unwrap().id, m[1].id);
        // Below both monitors: nearest by distance.
        assert_eq!(monitor_for_point(&m, 100.0, 1500.0).unwrap().id, m[0].id);
        assert_eq!(monitor_for_point(&m, 4700.0, 5000.0).unwrap().id, m[1].id);
    }

    #[test]
    fn placement_uses_the_target_monitors_scale() {
        let m = two_monitors();
        let size = (400.0, 100.0);
        let a = place_on_monitor(&m[0], size, DockPosition::Bottom, None, 4.0);
        assert_eq!((a.w, a.h), (400.0, 100.0));
        assert_eq!(a.bottom(), 1040.0 - 4.0);
        let b = place_on_monitor(&m[1], size, DockPosition::Bottom, None, 4.0);
        assert_eq!((b.w, b.h), (600.0, 150.0), "150 % scaling");
        assert_eq!(b.bottom(), 1560.0 - 6.0);
        assert!(b.x >= m[1].work_area.x && b.right() <= m[1].work_area.right());
        // Centred on the second monitor.
        assert!((b.x + b.w / 2.0 - (1920.0 + 1440.0)).abs() < 1.0);
    }

    #[test]
    fn floating_offsets_round_trip_between_logical_and_physical() {
        let m = two_monitors();
        let size = (400.0, 100.0);
        let origin = (1920.0 + 300.0, -200.0 + 150.0);
        let offset = offset_for_origin(&m[1], origin);
        assert_eq!((offset.x, offset.y), (200.0, 100.0));
        let r = place_on_monitor(&m[1], size, DockPosition::Floating, Some(offset), 4.0);
        assert_eq!((r.x, r.y), origin);
    }

    #[test]
    fn floating_offset_is_clamped_when_the_monitor_got_smaller() {
        let mut m = two_monitors();
        let offset = ScreenPoint {
            x: 4000.0,
            y: 3000.0,
        };
        m[0].work_area = Rect::new(0.0, 0.0, 1280.0, 720.0);
        let r = place_on_monitor(
            &m[0],
            (400.0, 100.0),
            DockPosition::Floating,
            Some(offset),
            4.0,
        );
        assert!(r.right() <= 1280.0 && r.bottom() <= 720.0);
    }

    #[test]
    fn describe_mentions_primary_and_scale() {
        let m = two_monitors();
        assert_eq!(m[0].describe(0), "Display 1 (primary) - 1920x1080 @ 100%");
        assert_eq!(m[1].describe(1), "Display 2 - 2880x1800 @ 150%");
    }
}
