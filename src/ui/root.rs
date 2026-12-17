//! The dock view.
//!
//! Every rectangle comes from [`DockLayout`] (the same pure model that sizes the window and
//! hit-tests drops), so tiles are positioned from data, never from hard-coded coordinates. Slot
//! rectangles are *window* coordinates; the children of the glass panel are therefore offset by
//! the panel origin so they stay positioned from the same data.
//!
//! Interaction summary
//!
//! * Left click on a tile launches it; right click opens the native item menu.
//! * The grip is a native `HTCAPTION` area: dragging it moves the window (and nothing else does,
//!   so clicking icons can never reposition the dock). Locked docks have no grip.
//! * Dragging a tile reorders it (`DraggedItem`); dragging files from Explorer adds them
//!   (`ExternalPaths`, delivered by GPUI's OLE `IDropTarget`). Both show an insertion marker, and
//!   unsupported files turn the panel border red.
//! * When auto-hide has collapsed the dock, the window is only a thin reveal strip and this view
//!   renders nothing.
//!
//! # Magnification and choreography (Agent 03B)
//!
//! * The pointer position is reported to `AppModel::pointer_moved`, which computes per-tile scale
//!   and lift targets with `dock::magnify::magnification_scales` and animates them through the
//!   shared driver (`AnimationHost::retarget`, so a moving pointer never restarts a glide).
//! * Every frame the view asks `AppModel::tile_geometry()` for the rectangles to draw. That
//!   function re-runs `redistribute_centers` + `tile_rect` on the *animated* scales, so the icons
//!   grow around the pointer without ever overlapping and without changing their order.
//! * The tiles are drawn as children of the glass panel, so a magnified icon is clipped by the
//!   panel unless the layout reserved headroom for it - which is exactly what
//!   `DockMetrics::with_headroom` does (see `dock::layout`).
//! * Tooltips are drawn above the panel, inside the same window and inside the reserved
//!   headroom; there is no second window.
//!
//! # Liquid Glass + animation (Agent 03A)
//!
//! The panel is drawn by [`crate::ui::glass::glass_panel`] from the configuration resolved by
//! `AppModel::glass()`; the settings window's preview calls the same function, so there is one
//! renderer. The whole-dock reveal fade is driven by the shared animation engine: this view calls
//! `begin_animation_frame` once per frame, and requests the *next* frame only while the driver
//! still has an active channel (`end_frame() == true`). An idle dock therefore schedules **no**
//! frames.

use std::sync::Arc;

use gpui::prelude::*;
use gpui::{
    AnyElement, Context, DragMoveEvent, Entity, ExternalPaths, FontWeight, Image, MouseButton,
    ObjectFit, SharedString, Stateful, Window, WindowControlArea, div, hsla, img,
    linear_color_stop, linear_gradient, px, rgba,
};

use crate::app::AppModel;
use crate::application::item::quick_class;
use crate::config::settings::Orientation;
use crate::dock::layout::{DockLayout, Rect, SHADOW_MARGIN};
use crate::ui::glass::glass_panel;

/// Geometry helpers: the magnified rectangles are computed by `AppModel::tile_geometry`, which
/// delegates the maths to the pure, unit-tested functions in `dock::magnify`.

const ACCENT: u32 = 0x7cc4ffff;
const REJECT: u32 = 0xff6b6bff;

/// What the pointer is currently doing with a drag over the dock.
#[derive(Clone, Copy, Debug, PartialEq)]
struct DropVisual {
    gap: usize,
    valid: bool,
}

/// Drag payload (and drag ghost view) for reordering tiles.
#[derive(Clone)]
struct DraggedItem {
    id: u64,
    label: SharedString,
    size: f32,
    icon: Option<Arc<Image>>,
}

impl Render for DraggedItem {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size(px(self.size)).opacity(0.8).child(tile_face(
            self.size,
            &self.label,
            self.icon.clone(),
            true,
        ))
    }
}

/// Everything the view needs about one item, copied out of the model for this frame.
struct TileData {
    id: u64,
    label: SharedString,
    icon: Option<Arc<Image>>,
    healthy: bool,
}

/// Root view of the dock window.
pub struct DockView {
    model: Entity<AppModel>,
    /// Layout of the last frame, used to hit-test drags without recomputing it.
    layout: DockLayout,
    item_count: usize,
    locked: bool,
    drop: Option<DropVisual>,
    /// Item ids in dock order at the last frame (index -> id).
    tile_ids: Vec<u64>,
}

impl DockView {
    pub fn new(model: Entity<AppModel>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Re-render only when the model changes: the dock is idle (no redraws) otherwise.
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        let moved_model = model.clone();
        cx.observe_window_bounds(window, move |_, _, cx| {
            moved_model.update(cx, |model, cx| model.on_dock_bounds_changed(cx));
        })
        .detach();
        let layout = model.read(cx).layout();
        Self {
            model,
            layout,
            item_count: 0,
            locked: false,
            drop: None,
            tile_ids: Vec::new(),
        }
    }

    /// The pointer moved inside the dock window: report its position along the dock axis to the
    /// model, which recomputes the magnification targets. Cheap: the model ignores repeats.
    fn pointer_moved(
        &mut self,
        event: &gpui::MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let layout = self.model.read(cx).layout();
        let axis = layout.axis_of(f32::from(event.position.x), f32::from(event.position.y));
        self.model.update(cx, |model, cx| {
            model.pointer_moved(Some(axis), cx);
        });
    }

    /// Index of the application tile with this item id (used to tag its animation channels).
    fn item_index(&self, id: u64) -> usize {
        self.tile_ids
            .iter()
            .position(|tile_id| *tile_id == id)
            .unwrap_or(0)
    }

    fn set_drop(&mut self, visual: Option<DropVisual>, cx: &mut Context<Self>) {
        if self.drop != visual {
            self.drop = visual;
            cx.notify();
        }
    }

    fn gap_for(&self, position: gpui::Point<gpui::Pixels>) -> usize {
        self.layout.gap_index(
            f32::from(position.x),
            f32::from(position.y),
            self.item_count,
        )
    }

    fn external_drag_move(
        &mut self,
        event: &DragMoveEvent<ExternalPaths>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Extension-only check: no file access while the pointer moves.
        let valid = event
            .drag(cx)
            .paths()
            .iter()
            .any(|p| quick_class(p).is_ok());
        let gap = self.gap_for(event.event.position);
        self.set_drop(Some(DropVisual { gap, valid }), cx);
        self.model.update(cx, |model, cx| model.drag_activity(cx));
    }

    fn external_drop(
        &mut self,
        paths: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let gap = self.gap_for(window.mouse_position());
        self.drop = None;
        let paths = paths.paths().to_vec();
        self.model
            .update(cx, |model, cx| model.handle_drop(paths, gap, cx));
        cx.notify();
    }

    fn item_drag_move(
        &mut self,
        event: &DragMoveEvent<DraggedItem>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let gap = self.gap_for(event.event.position);
        self.set_drop(Some(DropVisual { gap, valid: true }), cx);
        self.model.update(cx, |model, cx| model.drag_activity(cx));
    }

    fn item_drop(&mut self, item: &DraggedItem, window: &mut Window, cx: &mut Context<Self>) {
        let gap = self.gap_for(window.mouse_position());
        let id = item.id;
        self.drop = None;
        self.model
            .update(cx, |model, cx| model.move_item(id, gap, cx));
        cx.notify();
    }
}

impl Render for DockView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hover_model = self.model.clone();
        let root = div()
            .id("dock-root")
            .size_full()
            .relative()
            .on_hover(move |hovered, _, cx| {
                hover_model.update(cx, |model, cx| model.pointer_over_dock(*hovered, cx));
            })
            .on_mouse_move(cx.listener(Self::pointer_moved))
            .on_drag_move::<ExternalPaths>(cx.listener(Self::external_drag_move))
            .on_drag_move::<DraggedItem>(cx.listener(Self::item_drag_move))
            .on_drop::<ExternalPaths>(cx.listener(Self::external_drop))
            .on_drop::<DraggedItem>(cx.listener(Self::item_drop));

        let (layout, dock, tiles, revealed, glass, reveal_opacity, geometry, slide, hovered) = {
            let model = self.model.read(cx);
            let config = model.config();
            let tiles: Vec<TileData> = config
                .items
                .iter()
                .map(|item| TileData {
                    id: item.id,
                    label: item.label.clone().into(),
                    icon: model.icon_for(item),
                    healthy: model.item_health(item.id).is_none_or(|h| h.is_ok()),
                })
                .collect();
            (
                model.layout(),
                config.dock.clone(),
                tiles,
                model.revealed(),
                model.glass(),
                model.reveal_opacity(),
                model.tile_geometry(),
                model.slide_state(),
                model.hovered_index(),
            )
        };
        // Advance the animation clock once per frame. No animation is started here: the reveal
        // fade and the interaction choreography are started by the model.
        self.model
            .update(cx, |model, _| model.begin_animation_frame());
        self.layout = layout.clone();
        self.item_count = tiles.len();
        self.locked = dock.locked;
        self.tile_ids = tiles.iter().map(|tile| tile.id).collect();

        if !revealed {
            // Collapsed to the reveal strip: nothing to draw.
            return root.into_any_element();
        }

        let icon = layout.metrics.icon;
        let vertical = layout.orientation == Orientation::Vertical;
        let drop = self.drop.filter(|_| cx.has_active_drag());
        // A drag over the dock swaps the configured border colour for an accent / reject colour.
        let border_override = match drop {
            Some(DropVisual { valid: true, .. }) => Some(ACCENT),
            Some(DropVisual { valid: false, .. }) => Some(REJECT),
            None => None,
        };

        // Children of the glass panel (grip, tiles, action tiles, insertion marker), positioned
        // relative to the panel's own top-left corner.
        let mut children: Vec<AnyElement> = Vec::new();

        // Drag grip (a native caption area; absent when the dock is locked).
        if let Some(grip) = layout.grip {
            children.push(
                at(div().id("dock-grip"), relative_to_panel(grip))
                    .window_control_area(WindowControlArea::Drag)
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(3.))
                    .when(vertical, |d| d.flex_row())
                    .when(!vertical, |d| d.flex_col())
                    .cursor_grab()
                    .children(
                        (0..3).map(|_| div().size(px(3.)).rounded_full().bg(rgba(0xffffff88))),
                    )
                    .into_any_element(),
            );
        }

        // Application tiles, drawn at their **magnified** rectangles.
        for (index, tile) in tiles.iter().enumerate() {
            let Some(slot) = layout.slots.get(index).copied() else {
                break;
            };
            let rect = geometry.rects.get(index).copied().unwrap_or(slot);
            let scale = geometry.scales.get(index).copied().unwrap_or(1.0);
            children.push(
                self.item_tile(tile, relative_to_panel(rect), icon, dock.locked, scale)
                    .into_any_element(),
            );
        }

        // Action tiles: add + settings.
        let action_start = tiles.len();
        if let Some(slot) = layout.slots.get(action_start).copied() {
            let model = self.model.clone();
            let rect = geometry.rects.get(action_start).copied().unwrap_or(slot);
            let slot = relative_to_panel(rect);
            children.push(
                action_tile("action-add", slot, "+", 0.58)
                    .on_click(move |_, _, cx| {
                        model.update(cx, |model, cx| model.prompt_add_items(cx));
                    })
                    .into_any_element(),
            );
        }
        if let Some(slot) = layout.slots.get(action_start + 1).copied() {
            let model = self.model.clone();
            let rect = geometry
                .rects
                .get(action_start + 1)
                .copied()
                .unwrap_or(slot);
            let slot = relative_to_panel(rect);
            children.push(
                action_tile("action-settings", slot, "≡", 0.0)
                    .on_click(move |_, _, cx| {
                        model.update(cx, |model, cx| model.open_settings(cx));
                    })
                    .into_any_element(),
            );
        }

        // Insertion marker.
        if let Some(DropVisual { gap, valid: true }) = drop
            && let Some(marker) = layout.gap_marker(gap, tiles.len())
        {
            let marker = dragged_marker(&layout, &geometry, gap, tiles.len()).unwrap_or(marker);
            children.push(
                at(div(), relative_to_panel(marker))
                    .rounded_full()
                    .bg(rgba(ACCENT))
                    .into_any_element(),
            );
        }

        // The glass surface: one renderer, driven entirely by the resolved configuration.
        let panel = layout.panel;
        let surface = at(
            glass_panel("dock-glass", &glass, border_override, children),
            panel,
        )
        .opacity(reveal_opacity);

        // Direction-aware show / hide slide (bottom dock rises, top dock drops, left/right slide
        // horizontally, floating fades in place). The offset is zero when animations are off.
        let (vector, progress, distance) = slide;
        let (slide_x, slide_y) = vector.offset(progress, distance);
        let surface = if slide_x != 0.0 || slide_y != 0.0 {
            let slide_layer = div()
                .absolute()
                .left(px(slide_x))
                .top(px(slide_y))
                .w_full()
                .h_full()
                .child(surface)
                .into_any_element();
            slide_layer
        } else {
            surface.into_any_element()
        };

        // Tooltip for the hovered tile, drawn above the panel inside the reserved headroom.
        let tooltips_on = self.model.read(cx).config().appearance.icon.tooltips;
        let tooltip = if tooltips_on {
            tooltip_for(&layout, &geometry, &tiles, hovered)
        } else {
            None
        };

        // Request the next frame **only** while a channel is still animating. When `end_frame`
        // returns false the chain stops and the dock is idle (no timer, no redraws).
        let mut more_frames = self
            .model
            .update(cx, |model, _| model.animations_mut().end_frame());
        // Launch bounces return to rest on the following frame (keeps the bounce finite).
        if more_frames {
            more_frames |= self.model.update(cx, |model, _| model.tick_choreography());
        }
        if more_frames {
            self.model.update(cx, |model, cx| {
                let entity_id = cx.entity_id();
                model
                    .animations_mut()
                    .request_next_frame(window, cx, entity_id)
            });
        }

        let mut layer = div().absolute().inset_0().child(surface);
        if let Some(tip) = tooltip {
            layer = layer.child(tip);
        }
        root.child(layer).into_any_element()
    }
}

impl DockView {
    fn item_tile(
        &self,
        tile: &TileData,
        slot: Rect,
        icon: f32,
        locked: bool,
        scale: f32,
    ) -> impl IntoElement {
        let id = tile.id;
        let launch = self.model.clone();
        let menu = self.model.clone();
        let press = self.model.clone();
        let release = self.model.clone();
        let index = self.item_index(id);
        let element = at(div().id(SharedString::from(format!("item-{id}"))), slot)
            .rounded(px(icon * 0.24))
            .cursor_pointer()
            .hover(|style| style.bg(rgba(0xffffff26)))
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                press.update(cx, |model, cx| model.set_pressed(Some(index), cx));
            })
            .on_mouse_up(MouseButton::Left, move |_, _, cx| {
                release.update(cx, |model, cx| model.set_pressed(None, cx));
            })
            .on_click(move |_, _, cx| {
                launch.update(cx, |model, cx| model.launch_item(id, cx));
            })
            .on_mouse_down(MouseButton::Right, move |_, _, cx| {
                menu.update(cx, |model, cx| model.show_item_menu(id, cx));
            })
            .child(tile_face(
                icon * scale,
                &tile.label,
                tile.icon.clone(),
                false,
            ))
            .when(!tile.healthy, |d| {
                // Amber badge: the target no longer exists (see HANDOFF.md, item health).
                d.child(
                    div()
                        .absolute()
                        .top(px(-2.))
                        .right(px(-2.))
                        .size(px(14.))
                        .rounded_full()
                        .bg(rgba(0xffb020ff))
                        .border_1()
                        .border_color(rgba(0x000000aa))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(10.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgba(0x000000ff))
                        .child("!"),
                )
            });
        let payload = DraggedItem {
            id,
            label: tile.label.clone(),
            size: icon,
            icon: tile.icon.clone(),
        };
        element.when(!locked, move |d| {
            d.on_drag(payload, |item, _, _, cx| cx.new(|_| item.clone()))
        })
    }
}

/// Converts a window-coordinate rectangle into a panel-relative one (the glass panel is the
/// parent of the tiles, so its contents are laid out from the panel's top-left corner).
fn relative_to_panel(rect: Rect) -> Rect {
    Rect::new(
        rect.x - SHADOW_MARGIN,
        rect.y - SHADOW_MARGIN,
        rect.w,
        rect.h,
    )
}

/// The tooltip for the hovered tile: its name, drawn in a small glass pill above the icon.
///
/// It lives inside the dock window (in the headroom the layout reserved), so there is no second
/// window to manage and it can never be clipped by the panel. Returns `None` when tooltips are
/// switched off in the settings or nothing is hovered.
fn tooltip_for(
    layout: &DockLayout,
    geometry: &crate::app::TileGeometry,
    tiles: &[TileData],
    hovered: Option<usize>,
) -> Option<AnyElement> {
    let index = hovered?;
    let tile = tiles.get(index)?;
    let rect = geometry.rects.get(index)?;
    let panel = layout.panel;
    let tip_w = 132.0_f32;
    let tip_h = 22.0_f32;
    // Above the panel when the dock is at the bottom or floating; below it otherwise.
    let above = panel.y >= layout.window.1 / 2.0;
    let center_x = rect.x + rect.w / 2.0;
    let x = (center_x - tip_w / 2.0).clamp(4.0, (layout.window.0 - tip_w - 4.0).max(4.0));
    let y = if above {
        (rect.y - tip_h - 2.0).clamp(2.0, (layout.window.1 - tip_h - 2.0).max(2.0))
    } else {
        (rect.bottom() + 2.0).clamp(2.0, (layout.window.1 - tip_h - 2.0).max(2.0))
    };
    Some(
        at(div(), Rect::new(x, y, tip_w, tip_h))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(11.0))
            .bg(rgba(0x14171fff))
            .border_1()
            .border_color(rgba(0xffffff40))
            .text_color(rgba(0xffffffff))
            .text_size(px(11.0))
            .font_weight(FontWeight::MEDIUM)
            .child(tile.label.clone())
            .into_any_element(),
    )
}

/// Insertion marker between the *magnified* tiles, so the marker always sits where the icons
/// actually are. Falls back to the resting marker when the geometry has no entry for `gap`.
fn dragged_marker(
    layout: &DockLayout,
    geometry: &crate::app::TileGeometry,
    gap: usize,
    items: usize,
) -> Option<Rect> {
    let first = geometry.rects.first()?;
    let half = layout.metrics.spacing / 2.0;
    let vertical = layout.orientation == Orientation::Vertical;
    let anchor = if gap < items {
        geometry.rects.get(gap)?
    } else {
        geometry.rects.get(items.saturating_sub(1))?
    };
    let main = if gap < items {
        if vertical {
            anchor.y - half
        } else {
            anchor.x - half
        }
    } else if vertical {
        anchor.bottom() + half
    } else {
        anchor.right() + half
    };
    let t = 3.0_f32;
    Some(if vertical {
        Rect::new(first.x, main - t / 2.0, first.w, t)
    } else {
        Rect::new(main - t / 2.0, first.y, t, first.h)
    })
}

/// Positions `element` absolutely at `rect` (in the coordinate space of its parent).
fn at<E: Styled>(element: E, rect: Rect) -> E {
    element
        .absolute()
        .left(px(rect.x))
        .top(px(rect.y))
        .w(px(rect.w))
        .h(px(rect.h))
}

/// The icon image, or the coloured-initial fallback when no icon is available.
fn tile_face(size: f32, label: &str, icon: Option<Arc<Image>>, ghost: bool) -> AnyElement {
    match icon {
        Some(image) => div()
            .size_full()
            .p(px(size * 0.04))
            .child(img(image).size_full().object_fit(ObjectFit::Contain))
            .into_any_element(),
        None => {
            let hue = hue(label);
            div()
                .size(px(size))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(size * 0.24))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(hsla(hue, 0.65, 0.62, 1.0), 0.),
                    linear_color_stop(hsla((hue + 0.04) % 1.0, 0.70, 0.42, 1.0), 1.),
                ))
                .border_1()
                .border_color(rgba(if ghost { 0xffffffaa } else { 0xffffff55 }))
                .text_color(rgba(0xffffffff))
                .text_size(px(size * 0.42))
                .font_weight(FontWeight::BOLD)
                .child(initial(label))
                .into_any_element()
        }
    }
}

fn action_tile(
    id: &'static str,
    slot: Rect,
    glyph: &'static str,
    hue_value: f32,
) -> Stateful<gpui::Div> {
    let size = slot.w;
    at(div().id(id), slot)
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(size * 0.24))
        .bg(linear_gradient(
            180.,
            linear_color_stop(hsla(hue_value, 0.65, 0.62, 1.0), 0.),
            linear_color_stop(hsla((hue_value + 0.04) % 1.0, 0.70, 0.42, 1.0), 1.),
        ))
        .border_1()
        .border_color(rgba(0xffffff55))
        .text_color(rgba(0xffffffff))
        .text_size(px(size * 0.42))
        .font_weight(FontWeight::BOLD)
        .cursor_pointer()
        .hover(|style| style.border_color(rgba(0xffffffd0)))
        .child(glyph)
}

/// First alphanumeric character of `label`, upper-cased (or `?`).
fn initial(label: &str) -> SharedString {
    label
        .chars()
        .find(|c| c.is_alphanumeric())
        .map_or("?".to_string(), |c| c.to_uppercase().collect())
        .into()
}

/// Stable hue in `0.0..1.0` derived from the label (FNV-1a), so each app keeps its colour.
fn hue(label: &str) -> f32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in label.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    (hash % 360) as f32 / 360.0
}

/// Margin between window edge and panel. The glass shadow lives inside this margin (see
/// [`crate::ui::glass`] and `docs/rendering.md`), so the window never has to grow for it.
pub const SHADOW_MARGIN_PX: f32 = SHADOW_MARGIN;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_skips_symbols_and_uppercases() {
        assert_eq!(initial("  (notepad)").as_ref(), "N");
        assert_eq!(initial("***").as_ref(), "?");
    }

    #[test]
    fn hue_is_stable_and_in_range() {
        assert_eq!(hue("Firefox"), hue("Firefox"));
        assert!((0.0..1.0).contains(&hue("Anything")));
    }
}
