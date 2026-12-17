//! GPUI rendering of the Liquid Glass surface (Windows only).
//!
//! **There is exactly one glass renderer in GlassDock**: [`glass_panel`]. The dock view calls it
//! for its panel; the settings window's preview calls the very same function with the very same
//! [`GlassResolved`] value. The preview is therefore not a mock-up of the dock - it *is* the dock
//! surface, rendered from the same configuration through the same code.
//!
//! Every visual number (opacity, corner radius, border thickness/colour, shadow blur/offset,
//! frost layer count, highlight and reflection alpha) comes from [`GlassResolved`], which is
//! produced by [`crate::appearance::GlassConfig::resolve`]. Nothing here is a hard-coded glass
//! constant, which is what makes presets, the sliders and the performance modes take effect on
//! the next frame.
//!
//! # What is actually drawn
//!
//! ```text
//! panel (rounded, border_width = config.border_thickness)
//!   ├─ drop shadow (config.shadow_*, capped by the performance mode)
//!   ├─ vertical glass gradient   fill_top -> fill_bottom   (translucent, config.opacity)
//!   ├─ N frost layers            rounded, translucent white  (N = config.frost_layers)
//!   ├─ inner edge highlight      inset ring, rounded         (config.highlight_*)
//!   ├─ top reflection            upper-half vertical gradient (config.reflection)
//!   └─ children (grip, tiles, action tiles, drop marker)
//! ```
//!
//! The frost layers are **not** a backdrop filter: they are soft translucent white washes that
//! lighten whatever is behind the translucent fill. GlassDock performs no live background
//! sampling, no DWM blur, no acrylic and no Mica. See `docs/rendering.md`.

use gpui::prelude::*;
use gpui::{
    BoxShadow, Div, Point, Stateful, div, linear_color_stop, linear_gradient, point, px, rgba,
};

use crate::appearance::{GlassResolved, Rgba};

/// Builds the glass surface for the panel rectangle.
///
/// The returned element is sized by the caller (`size_full` is applied here, so the caller only
/// has to position it).
///
/// * `highlighted` swaps the border colour for an accent-ish white while a file drag hovers the
///   dock; pass `None` for the configured border.
/// * `children` are drawn on top of the glass and inside the rounded clip.
pub fn glass_panel(
    id: &'static str,
    glass: &GlassResolved,
    highlighted: Option<u32>,
    children: Vec<gpui::AnyElement>,
) -> Stateful<Div> {
    let radius = px(glass.corner_radius);
    let border = highlighted.unwrap_or(glass.border_color);
    let mut panel = div()
        .id(id)
        .size_full()
        .relative()
        .overflow_hidden()
        .rounded(radius)
        .border_width(px(glass.border_thickness))
        .border_color(rgba(border))
        .bg(linear_gradient(
            180.0,
            linear_color_stop(rgba(glass.fill_top), 0.0),
            linear_color_stop(rgba(glass.fill_bottom), 1.0),
        ));

    if glass.shadow_enabled {
        panel = panel.shadow(vec![BoxShadow {
            color: rgba(glass.shadow_color).into(),
            offset: point(px(0.0), px(glass.shadow_offset_y)),
            blur_radius: px(glass.shadow_blur),
            spread_radius: px(0.0),
            inset: false,
        }]);
    }

    // Frost layers: nested rounded rectangles with a tiny inset, so the stack reads as depth
    // rather than as one flat wash. The count is already capped by the performance mode.
    let mut layers: Vec<gpui::AnyElement> = Vec::new();
    for index in 0..glass.frost_layers {
        let inset = f32::from(index) * 1.5;
        layers.push(
            div()
                .absolute()
                .top(px(inset))
                .left(px(inset))
                .right(px(inset))
                .bottom(px(inset))
                .rounded(px((glass.corner_radius - inset).max(0.0)))
                .bg(rgba(glass.frost_color))
                .into_any_element(),
        );
    }

    if glass.highlight_enabled {
        layers.push(
            div()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .right(px(0.0))
                .bottom(px(0.0))
                .rounded(radius)
                .border_width(px(glass.border_thickness.max(1.0)))
                .border_color(rgba(glass.highlight_color))
                .into_any_element(),
        );
    }

    if glass.reflection_enabled {
        layers.push(
            div()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .right(px(0.0))
                .bottom(px(0.0))
                .rounded(radius)
                .child(
                    div()
                        .absolute()
                        .top(px(0.0))
                        .left(px(0.0))
                        .right(px(0.0))
                        .h(px(glass.corner_radius.max(16.0)))
                        .rounded(radius)
                        .bg(linear_gradient(
                            180.0,
                            linear_color_stop(rgba(glass.reflection_color), 0.0),
                            linear_color_stop(rgba(glass.reflection_color) & 0xffff_ff00, 1.0),
                        )),
                )
                .into_any_element(),
        );
    }

    panel.children(layers).children(children)
}

/// A `1 px` hairline used by the settings window (not the dock) to separate rows.
pub fn hairline(color: u32) -> impl IntoElement {
    div().h(px(1.0)).w_full().bg(rgba(color))
}

/// Swatches shown in the "Glass color" row: the configured swatches plus the current value.
pub fn swatch_ids() -> Vec<&'static str> {
    crate::appearance::GLASS_SWATCHES
        .iter()
        .map(|(name, _)| *name)
        .collect()
}

/// Rounds a logical length to a whole pixel (keeps borders crisp at 100 % / 125 % / 150 % / 200 %).
pub fn crisp(value: f32) -> f32 {
    if value.is_finite() {
        value.round()
    } else {
        0.0
    }
}

/// `Point` helper kept for Part 2 (magnified slot origins are computed as points).
pub fn point_of(x: f32, y: f32) -> Point<gpui::Pixels> {
    point(px(x), px(y))
}

/// Converts a configured colour into GPUI's `rgb`-style u32 (convenience for views).
pub fn color_of(color: Rgba) -> u32 {
    color.to_u32()
}
