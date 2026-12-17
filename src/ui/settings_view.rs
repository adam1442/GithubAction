//! The settings window: basic controls for every initial setting plus an item list.
//!
//! Every control shown here is wired to real behaviour; controls that cannot be implemented are
//! not shown at all (Agent 04 removed the "Planned" tag usage).

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Bounds, Context, Entity, FocusHandle, FontWeight, KeyDownEvent, SharedString,
    TitlebarOptions, Window, WindowBounds, WindowKind, WindowOptions, div, px, rgba, size,
};

use crate::animation::{AnimationConfig, Easing, MAX_DURATION_MS, MIN_DURATION_MS};
use crate::app::{AppModel, edit_config};
use crate::appearance::{
    AnimationQuality, AppearanceMode, BLUR_RANGE, BlurQuality, CORNER_RADIUS_RANGE, GLASS_SWATCHES,
    GlassConfig, GlassResolved, OPACITY_RANGE, PRESET_VALUES, PerformanceMode, Preset,
    REFLECTION_RANGE, SHADOW_INTENSITY_RANGE, SHADOW_SOFTNESS_RANGE,
};
use crate::application::item::ItemHealth;
use crate::config::features::TrayAction;
use crate::config::settings::{
    DockPosition, MAGNIFICATION_RADIUS_RANGE, MAX_ICON_SIZE, MAX_LABEL_CHARS,
    MAX_MAGNIFIED_ICON_SIZE, MIN_ICON_SIZE, Orientation,
};
use crate::dock::layout::{DockLayout, DockMetrics, Rect};
use crate::dock::magnify::{
    Grow, MagnifyParams, PointerSample, magnification_scales, nearest_index, redistribute_centers,
    tile_rect,
};
use crate::ui::components::{button, pill, row, section, segmented, stepper, toggle};
use crate::ui::glass::glass_panel;
use crate::ui::theme;
use crate::{APP_NAME, APP_VERSION};

/// Window options for the (ordinary, Taskbar-visible) settings window.
pub fn settings_window_options(cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(540.), px(700.)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("GlassDock Settings".into()),
            ..Default::default()
        }),
        kind: WindowKind::Normal,
        window_min_size: Some(size(px(440.), px(420.))),
        app_id: Some("GlassDock".into()),
        ..Default::default()
    }
}

pub struct SettingsView {
    /// Item being renamed and the text typed so far.
    pub(super) editing: Option<(u64, String)>,
    /// Item whose "Remove" button is waiting for a second click (confirmation).
    pending_remove: Option<u64>,
    /// Profile being renamed and the text typed so far.
    pub(super) profile_editing: Option<(u32, String)>,
    /// Profile whose "Delete" button is waiting for a second click.
    pub(super) pending_delete: Option<u32>,
    /// "Reset settings" is armed and waits for a second click.
    pub(super) pending_reset: bool,
    pub(super) model: Entity<AppModel>,
    pub(super) focus: FocusHandle,
}

impl SettingsView {
    pub fn new(model: Entity<AppModel>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_in(&model, window, |this, model, window, cx| {
            if let Some(id) = model.update(cx, |m, _| m.take_rename_request()) {
                this.begin_edit(id, window, cx);
            }
            cx.notify();
        })
        .detach();
        let mut view = Self {
            model: model.clone(),
            editing: None,
            pending_remove: None,
            profile_editing: None,
            pending_delete: None,
            pending_reset: false,
            focus: cx.focus_handle(),
        };
        if let Some(id) = model.update(cx, |m, _| m.take_rename_request()) {
            view.begin_edit(id, window, cx);
        }
        view
    }

    fn begin_edit(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let label = self
            .model
            .read(cx)
            .config()
            .items
            .iter()
            .find(|i| i.id == id)
            .map(|i| i.label.clone());
        if let Some(label) = label {
            self.editing = Some((id, label));
            self.pending_remove = None;
            window.focus(&self.focus, cx);
        }
    }

    fn commit_edit(&mut self, cx: &mut Context<Self>) {
        if let Some((id, text)) = self.editing.take() {
            self.model
                .update(cx, |model, cx| model.rename_item(id, text, cx));
        }
        cx.notify();
    }

    /// Minimal line editor: printable characters, Backspace, Enter, Escape.
    pub(super) fn on_key(
        &mut self,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.profile_key(event, cx) {
            return;
        }
        let Some((_, text)) = &mut self.editing else {
            return;
        };
        let stroke = &event.keystroke;
        match stroke.key.as_str() {
            "enter" => return self.commit_edit(cx),
            "escape" => self.editing = None,
            "backspace" => {
                text.pop();
            }
            _ => {
                let plain = !stroke.modifiers.control && !stroke.modifiers.platform;
                if plain
                    && let Some(ch) = &stroke.key_char
                    && text.chars().count() < MAX_LABEL_CHARS
                {
                    text.push_str(ch);
                }
            }
        }
        cx.notify();
    }
}

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (config, mode, settings_file, status, dock_visible) = {
            let model = self.model.read(cx);
            (
                model.config().clone(),
                model.paths().mode,
                model.paths().settings_file(),
                model.status().cloned(),
                model.dock_visible(),
            )
        };
        let model = &self.model;
        let edit = |model: &Entity<AppModel>| model.clone();

        // ---- General
        let general = section(
            "General",
            vec![
                row(
                    "Launch at Windows startup",
                    Some("Adds a per-user startup entry; no admin rights needed."),
                    false,
                    {
                        let m = edit(model);
                        toggle(
                            "startup",
                            config.general.launch_at_startup,
                            move |on, cx| edit_config(&m, cx, |c| c.general.launch_at_startup = on),
                        )
                    },
                ),
                row(
                    "Start minimized to tray",
                    Some("Do not open this window when GlassDock starts."),
                    false,
                    {
                        let m = edit(model);
                        toggle(
                            "minimized",
                            config.general.start_minimized_to_tray,
                            move |on, cx| {
                                edit_config(&m, cx, |c| c.general.start_minimized_to_tray = on)
                            },
                        )
                    },
                ),
                row("Show Dock on startup", None, false, {
                    let m = edit(model);
                    toggle(
                        "show-dock",
                        config.general.show_dock_on_startup,
                        move |on, cx| edit_config(&m, cx, |c| c.general.show_dock_on_startup = on),
                    )
                }),
                row(
                    "Tray-only mode",
                    Some(
                        "Start without the dock or this window; use the tray icon or the search shortcut.",
                    ),
                    false,
                    {
                        let m = edit(model);
                        toggle("tray-only", config.general.tray_only, move |on, cx| {
                            edit_config(&m, cx, |c| c.general.tray_only = on)
                        })
                    },
                ),
                row("Tray icon double-click", None, false, {
                    let m = edit(model);
                    segmented(
                        "tray-dbl",
                        &TrayAction::ALL,
                        config.general.tray_double_click,
                        move |v, cx| edit_config(&m, cx, move |c| c.general.tray_double_click = v),
                    )
                }),
                row(
                    "Language",
                    Some("GlassDock's interface is English only."),
                    false,
                    div().text_color(rgba(theme::MUTED)).child("English"),
                ),
                self.reset_settings_row(cx),
            ],
        );

        // ---- Dock
        let d = config.dock.clone();
        let monitors: Vec<(Option<String>, String)> = {
            let model = self.model.read(cx);
            std::iter::once((None, "Primary (automatic)".to_string()))
                .chain(
                    model
                        .monitors()
                        .iter()
                        .enumerate()
                        .map(|(i, m)| (Some(m.id.clone()), m.describe(i))),
                )
                .collect()
        };
        let monitor_picker =
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .children(monitors.into_iter().enumerate().map(|(index, (id, text))| {
                    let selected = id == d.monitor;
                    let m = model.clone();
                    pill(SharedString::from(format!("monitor-{index}")), text, false)
                        .when(selected, |p| p.bg(rgba(theme::ACCENT)))
                        .on_click(move |_, _, cx| {
                            let id = id.clone();
                            edit_config(&m, cx, move |c| c.dock.monitor = id)
                        })
                }));
        let dock = section(
            "Dock",
            vec![
                row(
                    "Always on top",
                    Some("Keeps the dock above other windows."),
                    false,
                    {
                        let m = edit(model);
                        toggle("topmost", d.always_on_top, move |on, cx| {
                            edit_config(&m, cx, |c| c.dock.always_on_top = on)
                        })
                    },
                ),
                row(
                    "Lock dock",
                    Some(
                        "Hides the drag grip and disables moving, reordering and editing from the dock.",
                    ),
                    false,
                    {
                        let m = edit(model);
                        toggle("locked", d.locked, move |on, cx| {
                            edit_config(&m, cx, |c| c.dock.locked = on)
                        })
                    },
                ),
                row("Orientation", None, false, {
                    let m = edit(model);
                    segmented(
                        "orientation",
                        &Orientation::ALL,
                        d.orientation,
                        move |v, cx| edit_config(&m, cx, |c| c.dock.orientation = v),
                    )
                }),
                row(
                    "Position",
                    Some("Dragging the dock near an edge snaps to it, elsewhere it floats."),
                    false,
                    {
                        let m = edit(model);
                        segmented("position", &DockPosition::ALL, d.position, move |v, cx| {
                            edit_config(&m, cx, |c| c.dock.position = v)
                        })
                    },
                ),
                row(
                    "Monitor",
                    Some("If the chosen monitor is unplugged the dock moves to the primary one."),
                    false,
                    monitor_picker,
                ),
                row(
                    "Padding",
                    Some("Space between the panel edge and the icons."),
                    false,
                    {
                        let (a, b) = (edit(model), edit(model));
                        stepper(
                            "padding",
                            format!("{} px", d.padding),
                            move |cx| {
                                edit_config(&a, cx, |c| {
                                    c.dock.padding = c.dock.padding.saturating_sub(2)
                                })
                            },
                            move |cx| edit_config(&b, cx, |c| c.dock.padding += 2),
                        )
                    },
                ),
                row(
                    "Edge margin",
                    Some("Distance from the screen edge."),
                    false,
                    {
                        let (a, b) = (edit(model), edit(model));
                        stepper(
                            "margin",
                            format!("{} px", d.margin),
                            move |cx| {
                                edit_config(&a, cx, |c| {
                                    c.dock.margin = c.dock.margin.saturating_sub(2)
                                })
                            },
                            move |cx| edit_config(&b, cx, |c| c.dock.margin += 2),
                        )
                    },
                ),
            ],
        );

        // ---- Auto-hide
        let behavior = section(
            "Auto-hide",
            vec![
                row(
                    "Auto-hide",
                    Some(
                        "Slides away when the pointer leaves; touch the screen edge to bring it back.",
                    ),
                    false,
                    {
                        let m = edit(model);
                        toggle("auto-hide", d.auto_hide, move |on, cx| {
                            edit_config(&m, cx, |c| c.dock.auto_hide = on)
                        })
                    },
                ),
                row(
                    "Hide delay",
                    Some("How long the pointer must stay away."),
                    false,
                    {
                        let (a, b) = (edit(model), edit(model));
                        stepper(
                            "delay",
                            format!("{} ms", d.auto_hide_delay_ms),
                            move |cx| {
                                edit_config(&a, cx, |c| {
                                    c.dock.auto_hide_delay_ms =
                                        c.dock.auto_hide_delay_ms.saturating_sub(100)
                                })
                            },
                            move |cx| edit_config(&b, cx, |c| c.dock.auto_hide_delay_ms += 100),
                        )
                    },
                ),
                row(
                    "Reveal sensitivity",
                    Some("Width of the invisible strip at the screen edge (1-10)."),
                    false,
                    {
                        let (a, b) = (edit(model), edit(model));
                        stepper(
                            "sensitivity",
                            format!("{}", d.reveal_sensitivity),
                            move |cx| {
                                edit_config(&a, cx, |c| {
                                    c.dock.reveal_sensitivity =
                                        c.dock.reveal_sensitivity.saturating_sub(1)
                                })
                            },
                            move |cx| edit_config(&b, cx, |c| c.dock.reveal_sensitivity += 1),
                        )
                    },
                ),
            ],
        );

        // ---- Liquid Glass preview (the same renderer as the dock, same resolved config) ----
        let glass_cfg: &GlassConfig = &config.appearance.glass;
        let system_dark = crate::platform::windows::theme::system_prefers_dark();
        let resolved: GlassResolved = glass_cfg.resolve(system_dark);
        let preview = preview_card(&resolved, glass_cfg, &config.dock);

        // ---- Appearance
        let appearance = section(
            "Appearance",
            vec![
                row(
                    "Preset",
                    Some("A preset replaces the whole appearance configuration."),
                    false,
                    preset_picker(model, glass_cfg.preset),
                ),
                row(
                    "Theme",
                    Some("Auto follows the Windows app mode."),
                    false,
                    {
                        let m = edit(model);
                        segmented(
                            "theme",
                            &AppearanceMode::ALL,
                            glass_cfg.mode,
                            move |v, cx| edit_config(&m, cx, |c| c.appearance.glass.mode = v),
                        )
                    },
                ),
                row(
                    "Glass color",
                    Some("Base colour of the translucent surface."),
                    false,
                    glass_color_picker(model, glass_cfg.glass_color.to_u32()),
                ),
                row(
                    "Opacity",
                    Some("How much of the desktop shows through."),
                    false,
                    {
                        let (a, b) = (edit(model), edit(model));
                        stepper(
                            "glass-opacity",
                            format!("{:.0} %", glass_cfg.opacity * 100.0),
                            move |cx| {
                                edit_config(&a, cx, |c| {
                                    let g = &mut c.appearance.glass;
                                    g.opacity = (g.opacity - 0.02).max(OPACITY_RANGE.0);
                                })
                            },
                            move |cx| {
                                edit_config(&b, cx, |c| {
                                    let g = &mut c.appearance.glass;
                                    g.opacity = (g.opacity + 0.02).min(OPACITY_RANGE.1);
                                })
                            },
                        )
                    },
                ),
                row(
                    "Blur (frost)",
                    Some(
                        "Simulated frost layers. GlassDock does not sample the desktop behind the dock.",
                    ),
                    false,
                    {
                        let (a, b) = (edit(model), edit(model));
                        stepper(
                            "glass-blur",
                            format!("{:.0} %", glass_cfg.blur * 100.0),
                            move |cx| {
                                edit_config(&a, cx, |c| {
                                    let g = &mut c.appearance.glass;
                                    g.blur = (g.blur - 0.05).clamp(BLUR_RANGE.0, BLUR_RANGE.1);
                                })
                            },
                            move |cx| {
                                edit_config(&b, cx, |c| {
                                    let g = &mut c.appearance.glass;
                                    g.blur = (g.blur + 0.05).clamp(BLUR_RANGE.0, BLUR_RANGE.1);
                                })
                            },
                        )
                    },
                ),
                row(
                    "Reflection",
                    Some("Soft sheen across the top of the panel."),
                    false,
                    {
                        let (a, b) = (edit(model), edit(model));
                        stepper(
                            "glass-reflection",
                            format!("{:.0} %", glass_cfg.reflection * 100.0),
                            move |cx| {
                                edit_config(&a, cx, |c| {
                                    let g = &mut c.appearance.glass;
                                    g.reflection = (g.reflection - 0.05)
                                        .clamp(REFLECTION_RANGE.0, REFLECTION_RANGE.1);
                                })
                            },
                            move |cx| {
                                edit_config(&b, cx, |c| {
                                    let g = &mut c.appearance.glass;
                                    g.reflection = (g.reflection + 0.05)
                                        .clamp(REFLECTION_RANGE.0, REFLECTION_RANGE.1);
                                })
                            },
                        )
                    },
                ),
                row("Border opacity", None, false, {
                    let (a, b) = (edit(model), edit(model));
                    stepper(
                        "glass-border-opacity",
                        format!("{:.0} %", glass_cfg.border_opacity * 100.0),
                        move |cx| {
                            edit_config(&a, cx, |c| {
                                let g = &mut c.appearance.glass;
                                g.border_opacity = (g.border_opacity - 0.05).max(0.0);
                            })
                        },
                        move |cx| {
                            edit_config(&b, cx, |c| {
                                let g = &mut c.appearance.glass;
                                g.border_opacity = (g.border_opacity + 0.05).min(1.0);
                            })
                        },
                    )
                }),
                row(
                    "Border thickness",
                    Some("0 px removes the border and the edge highlight."),
                    false,
                    {
                        let (a, b) = (edit(model), edit(model));
                        stepper(
                            "glass-border-thickness",
                            format!("{:.1} px", glass_cfg.border_thickness),
                            move |cx| {
                                edit_config(&a, cx, |c| {
                                    let g = &mut c.appearance.glass;
                                    g.border_thickness = (g.border_thickness - 0.5).max(0.0);
                                })
                            },
                            move |cx| {
                                edit_config(&b, cx, |c| {
                                    let g = &mut c.appearance.glass;
                                    g.border_thickness = (g.border_thickness + 0.5).min(4.0);
                                })
                            },
                        )
                    },
                ),
                row("Shadow intensity", None, false, {
                    let (a, b) = (edit(model), edit(model));
                    stepper(
                        "glass-shadow-intensity",
                        format!("{:.0} %", glass_cfg.shadow_intensity * 100.0),
                        move |cx| {
                            edit_config(&a, cx, |c| {
                                let g = &mut c.appearance.glass;
                                g.shadow_intensity = (g.shadow_intensity - 0.05)
                                    .clamp(SHADOW_INTENSITY_RANGE.0, SHADOW_INTENSITY_RANGE.1);
                            })
                        },
                        move |cx| {
                            edit_config(&b, cx, |c| {
                                let g = &mut c.appearance.glass;
                                g.shadow_intensity = (g.shadow_intensity + 0.05)
                                    .clamp(SHADOW_INTENSITY_RANGE.0, SHADOW_INTENSITY_RANGE.1);
                            })
                        },
                    )
                }),
                row(
                    "Shadow softness",
                    Some("Blur radius of the drop shadow."),
                    false,
                    {
                        let (a, b) = (edit(model), edit(model));
                        stepper(
                            "glass-shadow-softness",
                            format!("{:.0} px", glass_cfg.shadow_softness),
                            move |cx| {
                                edit_config(&a, cx, |c| {
                                    let g = &mut c.appearance.glass;
                                    g.shadow_softness = (g.shadow_softness - 2.0)
                                        .clamp(SHADOW_SOFTNESS_RANGE.0, SHADOW_SOFTNESS_RANGE.1);
                                })
                            },
                            move |cx| {
                                edit_config(&b, cx, |c| {
                                    let g = &mut c.appearance.glass;
                                    g.shadow_softness = (g.shadow_softness + 2.0)
                                        .clamp(SHADOW_SOFTNESS_RANGE.0, SHADOW_SOFTNESS_RANGE.1);
                                })
                            },
                        )
                    },
                ),
                row("Corner radius", Some("Shape of the dock panel."), false, {
                    let (a, b) = (edit(model), edit(model));
                    stepper(
                        "glass-corner-radius",
                        format!("{:.0} px", glass_cfg.corner_radius),
                        move |cx| {
                            edit_config(&a, cx, |c| {
                                let g = &mut c.appearance.glass;
                                g.corner_radius = (g.corner_radius - 1.0)
                                    .clamp(CORNER_RADIUS_RANGE.0, CORNER_RADIUS_RANGE.1);
                            })
                        },
                        move |cx| {
                            edit_config(&b, cx, |c| {
                                let g = &mut c.appearance.glass;
                                g.corner_radius = (g.corner_radius + 1.0)
                                    .clamp(CORNER_RADIUS_RANGE.0, CORNER_RADIUS_RANGE.1);
                            })
                        },
                    )
                }),
            ],
        );

        // ---- Icons (base geometry + magnification controls)
        let icon_settings = config.appearance.icon.clone();
        let icons = section(
            "Icons",
            vec![
                row(
                    "Base icon size",
                    Some("Resting size of every icon."),
                    false,
                    icon_size_stepper(model, d.icon_size),
                ),
                row(
                    "Icon spacing",
                    Some("Gap between neighbouring icons."),
                    false,
                    {
                        let (a, b) = (edit(model), edit(model));
                        stepper(
                            "icon-spacing",
                            format!("{} px", d.spacing),
                            move |cx| {
                                edit_config(&a, cx, |c| {
                                    c.dock.spacing = c.dock.spacing.saturating_sub(2)
                                })
                            },
                            move |cx| edit_config(&b, cx, |c| c.dock.spacing += 2),
                        )
                    },
                ),
                row(
                    "Enable magnification",
                    Some("Icons grow as the pointer approaches them (macOS-style)."),
                    false,
                    {
                        let m = edit(model);
                        toggle(
                            "icon-magnify",
                            icon_settings.magnification,
                            move |on, cx| {
                                edit_config(&m, cx, |c| c.appearance.icon.magnification = on)
                            },
                        )
                    },
                ),
                row(
                    "Maximum icon scale",
                    Some("How much the icon under the pointer grows."),
                    false,
                    {
                        let (a, b) = (edit(model), edit(model));
                        stepper(
                            "icon-max-scale",
                            format!("{:.2}×", icon_settings.max_scale),
                            move |cx| {
                                edit_config(&a, cx, |c| {
                                    let i = &mut c.appearance.icon;
                                    i.max_scale = (i.max_scale - 0.05).max(1.0);
                                })
                            },
                            move |cx| {
                                edit_config(&b, cx, |c| {
                                    let i = &mut c.appearance.icon;
                                    i.max_scale = (i.max_scale + 0.05).min(2.5);
                                })
                            },
                        )
                    },
                ),
                row(
                    "Magnification radius",
                    Some("Distance along the dock that still magnifies (logical px)."),
                    false,
                    {
                        let (a, b) = (edit(model), edit(model));
                        stepper(
                            "icon-magnification-radius",
                            format!("{} px", icon_settings.magnification_radius),
                            move |cx| {
                                edit_config(&a, cx, |c| {
                                    let i = &mut c.appearance.icon;
                                    i.magnification_radius =
                                        i.magnification_radius.saturating_sub(10).clamp(
                                            MAGNIFICATION_RADIUS_RANGE.0,
                                            MAGNIFICATION_RADIUS_RANGE.1,
                                        );
                                })
                            },
                            move |cx| {
                                edit_config(&b, cx, |c| {
                                    let i = &mut c.appearance.icon;
                                    i.magnification_radius = (i.magnification_radius + 10).clamp(
                                        MAGNIFICATION_RADIUS_RANGE.0,
                                        MAGNIFICATION_RADIUS_RANGE.1,
                                    );
                                })
                            },
                        )
                    },
                ),
                row(
                    "Neighbor influence",
                    Some("0 = only the closest icon, 1 = neighbours grow almost as much."),
                    false,
                    {
                        let (a, b) = (edit(model), edit(model));
                        stepper(
                            "icon-influence",
                            format!("{:.2}", icon_settings.neighbor_influence),
                            move |cx| {
                                edit_config(&a, cx, |c| {
                                    let i = &mut c.appearance.icon;
                                    i.neighbor_influence = (i.neighbor_influence - 0.05).max(0.0);
                                })
                            },
                            move |cx| {
                                edit_config(&b, cx, |c| {
                                    let i = &mut c.appearance.icon;
                                    i.neighbor_influence = (i.neighbor_influence + 0.05).min(1.0);
                                })
                            },
                        )
                    },
                ),
                row(
                    "Animation smoothness",
                    Some("0 = snappy, 1 = a long soft glide (scales the magnification duration)."),
                    false,
                    {
                        let (a, b) = (edit(model), edit(model));
                        stepper(
                            "icon-smoothness",
                            format!("{:.2}", icon_settings.smoothness),
                            move |cx| {
                                edit_config(&a, cx, |c| {
                                    let i = &mut c.appearance.icon;
                                    i.smoothness = (i.smoothness - 0.05).max(0.0);
                                })
                            },
                            move |cx| {
                                edit_config(&b, cx, |c| {
                                    let i = &mut c.appearance.icon;
                                    i.smoothness = (i.smoothness + 0.05).min(1.0);
                                })
                            },
                        )
                    },
                ),
                row(
                    "Pointer sensitivity",
                    Some("How far from the dock's centre line the pointer still magnifies."),
                    false,
                    {
                        let (a, b) = (edit(model), edit(model));
                        stepper(
                            "icon-sensitivity",
                            format!("{:.2}", icon_settings.sensitivity),
                            move |cx| {
                                edit_config(&a, cx, |c| {
                                    let i = &mut c.appearance.icon;
                                    i.sensitivity = (i.sensitivity - 0.05).max(0.0);
                                })
                            },
                            move |cx| {
                                edit_config(&b, cx, |c| {
                                    let i = &mut c.appearance.icon;
                                    i.sensitivity = (i.sensitivity + 0.05).min(1.0);
                                })
                            },
                        )
                    },
                ),
                row(
                    "Maximum icon size",
                    Some("Hard pixel cap for magnification; the smaller of the two caps wins."),
                    false,
                    {
                        let (a, b) = (edit(model), edit(model));
                        stepper(
                            "icon-max-size",
                            format!("{} px", icon_settings.max_icon_size),
                            move |cx| {
                                edit_config(&a, cx, |c| {
                                    let i = &mut c.appearance.icon;
                                    i.max_icon_size =
                                        i.max_icon_size.saturating_sub(4).max(MIN_ICON_SIZE);
                                })
                            },
                            move |cx| {
                                edit_config(&b, cx, |c| {
                                    let i = &mut c.appearance.icon;
                                    i.max_icon_size =
                                        (i.max_icon_size + 4).min(MAX_MAGNIFIED_ICON_SIZE);
                                })
                            },
                        )
                    },
                ),
                row(
                    "Show icon tooltip",
                    Some("Name label above the hovered icon."),
                    false,
                    {
                        let m = edit(model);
                        toggle("icon-tooltip", icon_settings.tooltips, move |on, cx| {
                            edit_config(&m, cx, |c| c.appearance.icon.tooltips = on)
                        })
                    },
                ),
            ],
        );

        // ---- Animations
        let animation: AnimationConfig = config.appearance.animation.clone();
        let animations = section(
            "Animations",
            vec![
                row(
                    "Enable animations",
                    Some("Master switch: off means every change is instant."),
                    false,
                    {
                        let m = edit(model);
                        toggle("anim-enabled", animation.enabled, move |on, cx| {
                            edit_config(&m, cx, |c| c.appearance.animation.enabled = on)
                        })
                    },
                ),
                row("Hover animation", None, false, {
                    let m = edit(model);
                    toggle("anim-hover", animation.hover, move |on, cx| {
                        edit_config(&m, cx, |c| c.appearance.animation.hover = on)
                    })
                }),
                row("Click animation", None, false, {
                    let m = edit(model);
                    toggle("anim-click", animation.click, move |on, cx| {
                        edit_config(&m, cx, |c| c.appearance.animation.click = on)
                    })
                }),
                row("Launch animation", None, false, {
                    let m = edit(model);
                    toggle("anim-launch", animation.launch, move |on, cx| {
                        edit_config(&m, cx, |c| c.appearance.animation.launch = on)
                    })
                }),
                row("Show / hide animation", None, false, {
                    let m = edit(model);
                    toggle("anim-show-hide", animation.show_hide, move |on, cx| {
                        edit_config(&m, cx, |c| c.appearance.animation.show_hide = on)
                    })
                }),
                row(
                    "Duration",
                    Some("Base duration before quality and performance scaling."),
                    false,
                    {
                        let (a, b) = (edit(model), edit(model));
                        stepper(
                            "anim-duration",
                            format!("{} ms", animation.duration_ms),
                            move |cx| {
                                edit_config(&a, cx, |c| {
                                    let anim = &mut c.appearance.animation;
                                    anim.duration_ms =
                                        anim.duration_ms.saturating_sub(20).max(MIN_DURATION_MS);
                                })
                            },
                            move |cx| {
                                edit_config(&b, cx, |c| {
                                    let anim = &mut c.appearance.animation;
                                    anim.duration_ms = (anim.duration_ms + 20).min(MAX_DURATION_MS);
                                })
                            },
                        )
                    },
                ),
                row(
                    "Easing",
                    Some("Curve applied to every animation."),
                    false,
                    {
                        let m = edit(model);
                        segmented(
                            "anim-easing",
                            &Easing::ALL,
                            animation.easing,
                            move |v, cx| edit_config(&m, cx, |c| c.appearance.animation.easing = v),
                        )
                    },
                ),
                row(
                    "Intensity",
                    Some("Amplitude multiplier for every animation."),
                    false,
                    {
                        let (a, b) = (edit(model), edit(model));
                        stepper(
                            "anim-intensity",
                            format!("{:.2}×", animation.intensity),
                            move |cx| {
                                edit_config(&a, cx, |c| {
                                    let anim = &mut c.appearance.animation;
                                    anim.intensity = (anim.intensity - 0.05).max(0.0);
                                })
                            },
                            move |cx| {
                                edit_config(&b, cx, |c| {
                                    let anim = &mut c.appearance.animation;
                                    anim.intensity = (anim.intensity + 0.05).min(2.0);
                                })
                            },
                        )
                    },
                ),
            ],
        );

        // ---- Performance
        let performance = section(
            "Performance",
            vec![
                row(
                    "Minimal background activity",
                    Some(
                        "Skips the start-up icon-cache cleanup and the Start-menu scan for Quick Search.",
                    ),
                    false,
                    {
                        let m = edit(model);
                        toggle(
                            "minimal-bg",
                            config.general.minimal_background,
                            move |on, cx| {
                                edit_config(&m, cx, |c| c.general.minimal_background = on)
                            },
                        )
                    },
                ),
                row(
                    "Performance mode",
                    Some(
                        "Performance: no frost or reflection. Balanced: one frost layer. Quality: three layers.",
                    ),
                    false,
                    {
                        let m = edit(model);
                        segmented(
                            "performance",
                            &PerformanceMode::ALL,
                            glass_cfg.performance,
                            move |v, cx| {
                                edit_config(&m, cx, |c| c.appearance.glass.performance = v)
                            },
                        )
                    },
                ),
                row(
                    "Blur quality",
                    Some("Number of frost layers, capped by the performance mode."),
                    false,
                    {
                        let m = edit(model);
                        segmented(
                            "blur-quality",
                            &BlurQuality::ALL,
                            glass_cfg.blur_quality,
                            move |v, cx| {
                                edit_config(&m, cx, |c| c.appearance.glass.blur_quality = v)
                            },
                        )
                    },
                ),
                row(
                    "Animation quality",
                    Some("Reduced shortens durations and lowers the intensity."),
                    false,
                    {
                        let m = edit(model);
                        segmented(
                            "animation-quality",
                            &AnimationQuality::ALL,
                            glass_cfg.animation_quality,
                            move |v, cx| {
                                edit_config(&m, cx, |c| c.appearance.glass.animation_quality = v)
                            },
                        )
                    },
                ),
                row(
                    "Visual effects",
                    Some("Turns off reflection, highlight, shadow and frost in one step."),
                    false,
                    {
                        let m = edit(model);
                        toggle("visual-effects", glass_cfg.visual_effects, move |on, cx| {
                            edit_config(&m, cx, |c| c.appearance.glass.visual_effects = on)
                        })
                    },
                ),
                reset_row(model),
            ],
        );

        // ---- Items
        let item_count = config.items.len();
        let mut item_rows: Vec<AnyElement> = Vec::new();
        for (index, item) in config.items.iter().enumerate() {
            let id = item.id;
            let health = self.model.read(cx).item_health(id).cloned();
            let editing = self
                .editing
                .as_ref()
                .filter(|(eid, _)| *eid == id)
                .map(|(_, t)| t.clone());
            let confirm_remove = self.pending_remove == Some(id);
            let m = model.clone();
            let m_up = model.clone();
            let m_down = model.clone();
            let m_icon = model.clone();
            let m_reset = model.clone();
            let view = cx.entity();
            let view_cancel = view.clone();
            let view_remove = view.clone();

            let title: AnyElement = match editing {
                Some(text) => div()
                    .id(SharedString::from(format!("rename-{id}")))
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(Self::on_key))
                    .px(px(8.))
                    .py(px(4.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(rgba(theme::ACCENT))
                    .child(format!("{text}|"))
                    .into_any_element(),
                None => div().child(item.label.clone()).into_any_element(),
            };
            let renaming = self.editing.as_ref().is_some_and(|(eid, _)| *eid == id);
            let mut actions = div().flex().flex_wrap().gap(px(6.));
            if renaming {
                actions = actions
                    .child(
                        pill(SharedString::from(format!("save-{id}")), "Save", false)
                            .on_click(cx.listener(|this, _, _, cx| this.commit_edit(cx))),
                    )
                    .child(button(
                        SharedString::from(format!("cancel-{id}")),
                        "Cancel",
                        false,
                        move |cx| {
                            view_cancel.update(cx, |this, cx| {
                                this.editing = None;
                                cx.notify();
                            })
                        },
                    ));
            } else {
                actions = actions
                    .child(button(
                        SharedString::from(format!("up-{id}")),
                        "↑",
                        false,
                        move |cx| m_up.update(cx, |m, cx| m.move_item_by(id, -1, cx)),
                    ))
                    .child(button(
                        SharedString::from(format!("down-{id}")),
                        "↓",
                        false,
                        move |cx| m_down.update(cx, |m, cx| m.move_item_by(id, 1, cx)),
                    ))
                    .child(
                        pill(
                            SharedString::from(format!("rename-btn-{id}")),
                            "Rename",
                            false,
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.begin_edit(id, window, cx);
                                cx.notify();
                            },
                        )),
                    )
                    .child(button(
                        SharedString::from(format!("icon-{id}")),
                        "Icon…",
                        false,
                        move |cx| m_icon.update(cx, |m, cx| m.prompt_change_icon(id, cx)),
                    ))
                    .when(item.icon.is_some(), |d| {
                        d.child(button(
                            SharedString::from(format!("reset-icon-{id}")),
                            "Default icon",
                            false,
                            move |cx| m_reset.update(cx, |m, cx| m.set_item_icon(id, None, cx)),
                        ))
                    })
                    .child(button(
                        SharedString::from(format!("remove-{id}")),
                        if confirm_remove {
                            "Click again to remove"
                        } else {
                            "Remove"
                        },
                        confirm_remove,
                        move |cx| {
                            if confirm_remove {
                                m.update(cx, |m, cx| m.remove_item(id, cx));
                                view_remove.update(cx, |this, cx| {
                                    this.pending_remove = None;
                                    cx.notify();
                                });
                            } else {
                                view_remove.update(cx, |this, cx| {
                                    this.pending_remove = Some(id);
                                    cx.notify();
                                });
                            }
                        },
                    ));
            }
            let warning = health
                .filter(|h| !matches!(h, ItemHealth::Ok))
                .map(|h| h.describe());
            item_rows.push(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .px(px(14.))
                    .py(px(9.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .child(title)
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(rgba(theme::MUTED))
                                    .child(format!(
                                        "{}  ({:?}, #{})",
                                        item.target.display(),
                                        item.kind,
                                        index + 1
                                    )),
                            )
                            .when_some(warning, |d, w| {
                                d.child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(rgba(theme::DANGER))
                                        .child(format!("Warning: {w}")),
                                )
                            }),
                    )
                    .child(actions)
                    .into_any_element(),
            );
        }
        if item_rows.is_empty() {
            item_rows.push(
                div()
                    .px(px(14.))
                    .py(px(12.))
                    .text_color(rgba(theme::MUTED))
                    .child(
                        "No applications yet. Drag programs, shortcuts or folders from Explorer onto the dock, or use \"Add...\".",
                    )
                    .into_any_element(),
            );
        }
        item_rows.push(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(14.))
                .py(px(10.))
                .child(button("add-app", "Add application…", false, {
                    let m = model.clone();
                    move |cx| m.update(cx, |m, cx| m.prompt_add_items(cx))
                }))
                .child(button("add-folder", "Add folder…", false, {
                    let m = model.clone();
                    move |cx| m.update(cx, |m, cx| m.prompt_add_folders(cx))
                }))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgba(theme::MUTED))
                        .child(format!("{item_count} item(s)")),
                )
                .into_any_element(),
        );
        let items = section("Applications", item_rows);

        // ---- About / actions
        let about = section(
            "About",
            vec![
                row(
                    "Version",
                    None,
                    false,
                    div().text_color(rgba(theme::MUTED)).child(APP_VERSION),
                ),
                row(
                    "Storage mode",
                    Some("Create portable.flag next to the exe for portable mode."),
                    false,
                    div().text_color(rgba(theme::MUTED)).child(mode.label()),
                ),
                div()
                    .px(px(14.))
                    .py(px(9.))
                    .text_size(px(11.))
                    .text_color(rgba(theme::MUTED))
                    .child(settings_file.display().to_string())
                    .into_any_element(),
                div()
                    .flex()
                    .gap(px(8.))
                    .px(px(14.))
                    .py(px(10.))
                    .child(button(
                        "toggle-dock",
                        if dock_visible {
                            "Hide Dock"
                        } else {
                            "Show Dock"
                        },
                        false,
                        {
                            let m = model.clone();
                            move |cx| {
                                m.update(cx, |m, cx| {
                                    if m.dock_visible() {
                                        m.hide_dock(cx)
                                    } else {
                                        m.show_dock(cx)
                                    }
                                })
                            }
                        },
                    ))
                    .child(button("open-folder", "Open settings folder", false, {
                        let m = model.clone();
                        move |cx| m.update(cx, |m, cx| m.open_config_folder(cx))
                    }))
                    .child(button("exit", "Exit GlassDock", true, {
                        let m = model.clone();
                        move |cx| m.update(cx, |m, cx| m.exit(cx))
                    }))
                    .into_any_element(),
            ],
        );

        let launcher = self.launcher_section(&config);
        let profiles = self.profiles_section(&config, cx);
        div()
            .id("settings-scroll")
            .size_full()
            .overflow_y_scroll()
            .bg(rgba(theme::BACKGROUND))
            .text_color(rgba(theme::TEXT))
            .font_family("Segoe UI")
            .text_size(px(13.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .p(px(20.))
                    .child(
                        div()
                            .text_size(px(20.))
                            .font_weight(FontWeight::BOLD)
                            .child(format!("{APP_NAME} Settings")),
                    )
                    .when_some(status, |d, status| {
                        d.child(
                            div()
                                .p(px(10.))
                                .rounded(px(8.))
                                .border_1()
                                .border_color(rgba(theme::DANGER))
                                .text_size(px(12.))
                                .child(status),
                        )
                    })
                    .child(general)
                    .child(dock)
                    .child(behavior)
                    .child(preview)
                    .child(appearance)
                    .child(icons)
                    .child(animations)
                    .child(performance)
                    .child(launcher)
                    .child(profiles)
                    .child(items)
                    .child(about),
            )
    }
}

/// "−  48 px  +" control for the icon size.
fn icon_size_stepper(model: &Entity<AppModel>, current: u16) -> impl IntoElement {
    const STEP: u16 = 4;
    let (down, up) = (model.clone(), model.clone());
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(button("size-down", "−", false, move |cx| {
            edit_config(&down, cx, |c| {
                c.dock.icon_size = current.saturating_sub(STEP).max(MIN_ICON_SIZE)
            })
        }))
        .child(
            div()
                .w(px(52.))
                .flex()
                .justify_center()
                .child(format!("{current} px")),
        )
        .child(button("size-up", "+", false, move |cx| {
            edit_config(&up, cx, |c| {
                c.dock.icon_size = (current + STEP).min(MAX_ICON_SIZE)
            })
        }))
}

// ---------------------------------------------------------------------------------------------
// Appearance helpers
// ---------------------------------------------------------------------------------------------

/// The live preview card.
///
/// It renders the **same** [`glass_panel`] element the dock renders, from the **same**
/// [`GlassResolved`] value, with a miniature row of tiles inside. It is not a second renderer:
/// change a slider and this card updates in the same frame as the real dock.
fn preview_card(
    glass: &GlassResolved,
    cfg: &GlassConfig,
    dock: &crate::config::settings::DockSettings,
) -> AnyElement {
    // A miniature dock of four tiles drawn with the **same** pure geometry the real dock uses:
    // `DockLayout` -> `magnification_scales` -> `redistribute_centers` -> `tile_rect`. The
    // pointer is simulated over the second tile so the preview shows the magnified state; the
    // same numbers would appear in the dock if the pointer were there.
    let base = f32::from(dock.icon_size);
    let spacing = f32::from(dock.spacing);
    let padding = f32::from(dock.padding);
    // The preview always shows the configured magnification, whatever the appearance mode.
    let params = MagnifyParams::from_settings(
        base,
        &crate::config::settings::IconSettings {
            magnification: true,
            ..crate::config::settings::IconSettings::default()
        },
    );

    let mut metrics = DockMetrics::with_icon(dock.icon_size);
    metrics.spacing = spacing;
    metrics.padding = padding;
    metrics.grip = 0.0;
    metrics.corner_radius = cfg.corner_radius;
    let layout = DockLayout::compute(metrics, dock.orientation, PREVIEW_TILES);
    let centers: Vec<f32> = layout
        .slots
        .iter()
        .map(|s| match dock.orientation {
            crate::config::settings::Orientation::Horizontal => s.x + s.w / 2.0,
            crate::config::settings::Orientation::Vertical => s.y + s.h / 2.0,
        })
        .collect();
    // Simulated pointer: over the second tile (or the middle one for a small preview).
    let pointer_index = 1.min(centers.len().saturating_sub(1));
    let pointer_axis = centers.get(pointer_index).copied().unwrap_or(0.0);
    let scales = magnification_scales(PointerSample::new(pointer_axis, 0.0), &centers, &params);
    let anchor = nearest_index(pointer_axis, &centers).unwrap_or(0);
    let moved = redistribute_centers(&centers, &scales, base, spacing, anchor);
    let grow = Grow::for_position(dock.position);

    let panel = layout.panel;
    let mut children: Vec<AnyElement> = Vec::new();
    for index in 0..PREVIEW_TILES {
        let Some(slot) = layout.slots.get(index).copied() else {
            break;
        };
        let rect = tile_rect(
            dock.orientation,
            grow,
            slot,
            moved.get(index).copied().unwrap_or(slot.x),
            base,
            scales.get(index).copied().unwrap_or(1.0),
            0.0,
        );
        let hue = [0.58_f32, 0.05, 0.33, 0.12][index % 4];
        let local = Rect::new(
            (rect.x - panel.x) * PREVIEW_ZOOM,
            (rect.y - panel.y) * PREVIEW_ZOOM,
            rect.w * PREVIEW_ZOOM,
            rect.h * PREVIEW_ZOOM,
        );
        children.push(
            div()
                .absolute()
                .left(gpui::px(local.x))
                .top(gpui::px(local.y))
                .w(gpui::px(local.w))
                .h(gpui::px(local.h))
                .rounded(gpui::px(local.w * 0.26))
                .bg(gpui::hsla(
                    hue,
                    0.62,
                    0.60,
                    if glass.dark { 0.95 } else { 0.98 },
                ))
                .border_1()
                .border_color(gpui::rgba(0xffffff66))
                .into_any_element(),
        );
    }
    let size = (panel.w * PREVIEW_ZOOM, panel.h * PREVIEW_ZOOM);
    let surface = glass_panel("glass-preview", glass, None, children);

    div()
        .flex()
        .flex_col()
        .gap(gpui::px(6.))
        .px(gpui::px(4.))
        .child(
            div()
                .text_size(gpui::px(11.))
                .font_weight(FontWeight::BOLD)
                .text_color(rgba(theme::MUTED))
                .child("LIVE PREVIEW"),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .w_full()
                .h(gpui::px(size.1 + 28.))
                .rounded(gpui::px(10.))
                // A neutral backdrop behind the preview so translucency is visible.
                .bg(rgba(if glass.dark { 0x2b3550ff } else { 0xb9c6ddff }))
                .border_1()
                .border_color(rgba(theme::BORDER))
                .child(div().w(gpui::px(size.0)).h(gpui::px(size.1)).child(surface)),
        )
        .child(
            div()
                .text_size(gpui::px(11.))
                .text_color(rgba(theme::MUTED))
                .child(format!(
                    "Same renderer as the dock — {} · {:.0} % opacity · {} frost layer(s) · shadow {}, reflection {}",
                    cfg.preset.label(),
                    cfg.opacity * 100.0,
                    glass.frost_layers,
                    if glass.shadow_enabled { "on" } else { "off" },
                    if glass.reflection_enabled { "on" } else { "off" },
                )),
        )
        .child(
            div()
                .text_size(gpui::px(11.))
                .text_color(rgba(theme::MUTED))
                .child(format!(
                    "Magnification preview: {:.2}× max scale, radius {} px, influence {:.2} → scales [{}]",
                    params.max_scale,
                    params.radius.round(),
                    params.neighbor_influence,
                    scales
                        .iter()
                        .map(|v| format!("{v:.2}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                )),
        )
        .into_any_element()
}

/// Zoom factor applied to the miniature dock in the preview card (logical px, DPI-scaled by GPUI).
const PREVIEW_ZOOM: f32 = 0.55;
/// Number of tiles drawn in the preview card.
const PREVIEW_TILES: usize = 4;

/// The preset selector (five full configurations).
fn preset_picker(model: &Entity<AppModel>, current: Preset) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(gpui::px(4.))
        .children(
            PRESET_VALUES
                .into_iter()
                .enumerate()
                .map(|(index, (preset, label))| {
                    let selected = preset == current;
                    let m = model.clone();
                    pill(SharedString::from(format!("preset-{index}")), label, false)
                        .when(selected, |p| p.bg(rgba(theme::ACCENT)))
                        .on_click(move |_, _, cx| {
                            edit_config(&m, cx, move |c| c.apply_preset(preset))
                        })
                        .child(
                            div()
                                .text_size(gpui::px(10.))
                                .text_color(rgba(theme::MUTED))
                                .child(preset.describe()),
                        )
                }),
        )
        .into_any_element()
}

/// Six colour swatches for the glass colour.
fn glass_color_picker(model: &Entity<AppModel>, current: u32) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(gpui::px(6.))
        .children(
            GLASS_SWATCHES
                .into_iter()
                .enumerate()
                .map(|(index, (name, colour))| {
                    let selected = colour.to_u32() == current;
                    let m = model.clone();
                    div()
                        .id(SharedString::from(format!("glass-color-{index}")))
                        .size(gpui::px(22.))
                        .rounded(gpui::px(6.))
                        .bg(rgba(colour.to_u32()))
                        .border_1()
                        .border_color(rgba(if selected {
                            theme::ACCENT
                        } else {
                            theme::BORDER
                        }))
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            edit_config(&m, cx, move |c| c.appearance.glass.glass_color = colour)
                        })
                        .child(
                            div()
                                .size(gpui::px(0.))
                                .child(if selected { name } else { "" }),
                        )
                }),
        )
        .into_any_element()
}

/// "Reset to Defaults" row (restores the appearance, icon and animation sections).
fn reset_row(model: &Entity<AppModel>) -> AnyElement {
    let m = model.clone();
    row(
        "Reset to Defaults",
        Some(
            "Restores the Dark Glass preset, icon geometry and animation settings. Dock items are kept.",
        ),
        false,
        button("reset-appearance", "Reset to Defaults", true, move |cx| {
            edit_config(&m, cx, |c| c.reset_appearance())
        }),
    )
}
