//! Procedural application icon.
//!
//! The tray icon is rendered at runtime instead of being embedded as an `.ico` resource. This
//! avoids needing a resource compiler (`rc.exe`) for the icon, scales crisply to any DPI, and
//! adds no binary assets. A real branded `.ico` can replace it later without API changes.

/// Renders a glassy rounded-square icon with a miniature dock, as top-down **straight-alpha
/// BGRA** (the pixel order Win32 expects for 32-bit icons).
pub fn render_icon_bgra(size: u32) -> Vec<u8> {
    const SAMPLES: u32 = 3; // 3x3 supersampling for anti-aliased edges.
    let s = size as f32;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for py in 0..size {
        for px in 0..size {
            let (mut r, mut g, mut b, mut a) = (0.0f32, 0.0, 0.0, 0.0);
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let x = (px as f32 + (sx as f32 + 0.5) / SAMPLES as f32) / s;
                    let y = (py as f32 + (sy as f32 + 0.5) / SAMPLES as f32) / s;
                    let (sr, sg, sb, sa) = shade(x, y);
                    // Accumulate premultiplied colour.
                    r += sr * sa;
                    g += sg * sa;
                    b += sb * sa;
                    a += sa;
                }
            }
            let n = (SAMPLES * SAMPLES) as f32;
            let alpha = a / n;
            let (r, g, b) = if a > 0.0 {
                (r / a, g / a, b / a)
            } else {
                (0.0, 0.0, 0.0)
            };
            out.extend_from_slice(&[to_u8(b), to_u8(g), to_u8(r), to_u8(alpha)]);
        }
    }
    out
}

fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Signed distance to a rounded rectangle (negative inside).
fn rounded_rect_sdf(x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32, radius: f32) -> f32 {
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (hx, hy) = ((x1 - x0) / 2.0 - radius, (y1 - y0) / 2.0 - radius);
    let (dx, dy) = ((x - cx).abs() - hx, (y - cy).abs() - hy);
    (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - radius
}

/// Colour of one sample at normalised coordinates (0..1), straight alpha.
fn shade(x: f32, y: f32) -> (f32, f32, f32, f32) {
    if rounded_rect_sdf(x, y, 0.03, 0.03, 0.97, 0.97, 0.24) > 0.0 {
        return (0.0, 0.0, 0.0, 0.0);
    }
    // Vertical blue gradient.
    let t = y;
    let mut c = (
        0.49 + (0.20 - 0.49) * t,
        0.75 + (0.36 - 0.75) * t,
        1.00 + (0.86 - 1.00) * t,
    );
    // Glass highlight over the upper part.
    if y < 0.46 {
        let k = 0.28 * (1.0 - y / 0.46);
        c = (
            c.0 + (1.0 - c.0) * k,
            c.1 + (1.0 - c.1) * k,
            c.2 + (1.0 - c.2) * k,
        );
    }
    // Miniature dock bar.
    if rounded_rect_sdf(x, y, 0.16, 0.62, 0.84, 0.82, 0.09) < 0.0 {
        c = (0.97, 0.98, 1.0);
    }
    // Three "app" dots above the bar.
    for cx in [0.30, 0.50, 0.70] {
        if ((x - cx).powi(2) + (y - 0.40).powi(2)).sqrt() < 0.085 {
            c = (1.0, 1.0, 1.0);
        }
    }
    (c.0, c.1, c.2, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buffer_has_expected_size() {
        assert_eq!(render_icon_bgra(16).len(), 16 * 16 * 4);
        assert_eq!(render_icon_bgra(32).len(), 32 * 32 * 4);
    }

    #[test]
    fn corners_are_transparent_and_centre_is_opaque() {
        let size = 32usize;
        let px = render_icon_bgra(size as u32);
        let alpha = |x: usize, y: usize| px[(y * size + x) * 4 + 3];
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(size - 1, size - 1), 0);
        assert_eq!(alpha(size / 2, size / 2), 255);
    }
}
