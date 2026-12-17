//! Settings sections added by Agent 04: Launcher (quick search, recent applications, folder
//! stacks), Profiles, and the confirm-to-reset row. They are `impl SettingsView` blocks so they
//! can use the view's editing state; the plain controls come from `ui::components`.

use gpui::prelude::*;
use gpui::{AnyElement, Context, FontWeight, KeyDownEvent, SharedString, Window, div, px, rgba};

use crate::app::edit_config;
use crate::config::features::{
    RECENT_LIMIT_RANGE, SHORTCUT_PRESETS, STACK_ENTRIES_RANGE, StackView,
};
use crate::config::profiles::{MAX_PROFILE_NAME, MAX_PROFILES, ProfileTemplate};
use crate::config::settings::Config;
use crate::ui::components::{button, pill, row, section, segmented, stepper, toggle};
use crate::ui::settings_view::SettingsView;
use crate::ui::theme;

impl SettingsView {
    /// Quick search, recent applications and folder stacks.
    pub(super) fn launcher_section(&self, config: &Config) -> AnyElement {
        let model = &self.model;
        let search_on = config.search.enabled;
        let shortcut = config.search.shortcut.clone();
        let shortcuts = div().flex().flex_wrap().justify_end().gap(px(4.)).children(
            SHORTCUT_PRESETS.iter().enumerate().map(|(index, preset)| {
                let preset: &'static str = preset;
                let m = model.clone();
                let selected = preset == shortcut;
                pill(
                    SharedString::from(format!("shortcut-{index}")),
                    preset,
                    false,
                )
                .when(selected, |p| p.bg(rgba(theme::ACCENT)))
                .on_click(move |_, _, cx| {
                    edit_config(&m, cx, move |c| c.search.shortcut = preset.to_owned())
                })
            }),
        );
        let recent = &config.recent;
        let (limit, entries) = (recent.limit, recent.entries.len());
        let stacks = &config.stacks;
        let max_entries = stacks.max_entries;
        section(
            "Launcher",
            vec![
                row(
                    "Quick Search",
                    Some("A search box opened with a global keyboard shortcut."),
                    false,
                    {
                        let m = model.clone();
                        toggle("search-on", search_on, move |on, cx| {
                            edit_config(&m, cx, |c| c.search.enabled = on)
                        })
                    },
                ),
                row(
                    "Search shortcut",
                    Some("Pick a combination that no other program uses."),
                    false,
                    shortcuts,
                ),
                row(
                    "Recent applications",
                    Some("Remember what you launched; shown in Quick Search and the tray menu."),
                    false,
                    {
                        let m = model.clone();
                        toggle("recent-on", recent.enabled, move |on, cx| {
                            edit_config(&m, cx, |c| c.recent.enabled = on)
                        })
                    },
                ),
                row("Recent items to keep", None, false, {
                    let (down, up) = (model.clone(), model.clone());
                    stepper(
                        "recent-limit",
                        limit.to_string(),
                        move |cx| {
                            edit_config(&down, cx, move |c| {
                                c.recent.limit = limit.saturating_sub(1).max(RECENT_LIMIT_RANGE.0)
                            })
                        },
                        move |cx| {
                            edit_config(&up, cx, move |c| {
                                c.recent.limit = (limit + 1).min(RECENT_LIMIT_RANGE.1)
                            })
                        },
                    )
                }),
                row("Recent history", None, false, {
                    let m = model.clone();
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(
                            div()
                                .text_color(rgba(theme::MUTED))
                                .child(format!("{entries} stored")),
                        )
                        .child(button("recent-clear", "Clear history", false, move |cx| {
                            edit_config(&m, cx, |c| c.recent.clear())
                        }))
                }),
                row(
                    "Folder stack layout",
                    Some("How a folder on the dock lists its contents."),
                    false,
                    {
                        let m = model.clone();
                        segmented("stack-view", &StackView::ALL, stacks.view, move |v, cx| {
                            edit_config(&m, cx, move |c| c.stacks.view = v)
                        })
                    },
                ),
                row("Show hidden files in stacks", None, false, {
                    let m = model.clone();
                    toggle("stack-hidden", stacks.show_hidden, move |on, cx| {
                        edit_config(&m, cx, |c| c.stacks.show_hidden = on)
                    })
                }),
                row(
                    "Maximum entries per stack",
                    Some("Larger folders are cut off; the popup says so."),
                    false,
                    {
                        let (down, up) = (model.clone(), model.clone());
                        stepper(
                            "stack-max",
                            max_entries.to_string(),
                            move |cx| {
                                edit_config(&down, cx, move |c| {
                                    c.stacks.max_entries =
                                        max_entries.saturating_sub(20).max(STACK_ENTRIES_RANGE.0)
                                })
                            },
                            move |cx| {
                                edit_config(&up, cx, move |c| {
                                    c.stacks.max_entries =
                                        (max_entries + 20).min(STACK_ENTRIES_RANGE.1)
                                })
                            },
                        )
                    },
                ),
            ],
        )
        .into_any_element()
    }

    /// Create / rename / duplicate / delete / switch.
    pub(super) fn profiles_section(&self, config: &Config, cx: &mut Context<Self>) -> AnyElement {
        let model = &self.model;
        let active = config.profiles.active;
        let count = config.profiles.list.len();
        let mut rows: Vec<AnyElement> = Vec::new();
        for profile in &config.profiles.list {
            let id = profile.id;
            let is_active = id == active;
            let editing = match &self.profile_editing {
                Some((edit_id, text)) if *edit_id == id => Some(text.clone()),
                _ => None,
            };
            let confirm_delete = self.pending_delete == Some(id);
            let title: AnyElement = match editing {
                Some(text) => div()
                    .id(SharedString::from(format!("profile-edit-{id}")))
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(Self::on_key))
                    .px(px(8.))
                    .py(px(4.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(rgba(theme::ACCENT))
                    .child(format!("{text}|"))
                    .into_any_element(),
                None => div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .font_weight(if is_active {
                                FontWeight::BOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .child(profile.name.clone()),
                    )
                    .when(is_active, |d| {
                        d.child(
                            div()
                                .text_size(px(10.))
                                .text_color(rgba(theme::ACCENT))
                                .child("ACTIVE"),
                        )
                    })
                    .into_any_element(),
            };
            let name = profile.name.clone();
            let mut actions = div().flex().flex_wrap().justify_end().gap(px(4.));
            if !is_active {
                let m = model.clone();
                actions = actions.child(
                    pill(
                        SharedString::from(format!("profile-switch-{id}")),
                        "Switch",
                        false,
                    )
                    .on_click(move |_, _, cx| m.update(cx, |m, cx| m.switch_profile(id, cx))),
                );
            }
            actions = actions
                .child(
                    pill(
                        SharedString::from(format!("profile-rename-{id}")),
                        "Rename",
                        false,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.begin_profile_edit(id, name.clone(), window, cx)
                    })),
                )
                .child({
                    let m = model.clone();
                    pill(
                        SharedString::from(format!("profile-dup-{id}")),
                        "Duplicate",
                        false,
                    )
                    .on_click(move |_, _, cx| {
                        m.update(cx, |m, cx| {
                            m.profile_op(cx, |c| c.duplicate_profile(id).map(|_| ()))
                        })
                    })
                })
                .child({
                    let m = model.clone();
                    let view = cx.entity();
                    pill(
                        SharedString::from(format!("profile-del-{id}")),
                        if confirm_delete {
                            "Confirm delete"
                        } else {
                            "Delete"
                        },
                        confirm_delete,
                    )
                    .on_click(move |_, _, cx| {
                        if count <= 1 {
                            m.update(cx, |m, cx| m.profile_op(cx, |c| c.delete_profile(id)));
                        } else if confirm_delete {
                            view.update(cx, |this, cx| {
                                this.pending_delete = None;
                                cx.notify();
                            });
                            m.update(cx, |m, cx| m.profile_op(cx, |c| c.delete_profile(id)));
                        } else {
                            view.update(cx, |this, cx| {
                                this.pending_delete = Some(id);
                                cx.notify();
                            });
                        }
                    })
                });
            rows.push(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
                    .px(px(14.))
                    .py(px(8.))
                    .child(title)
                    .child(actions)
                    .into_any_element(),
            );
        }
        rows.push(
            div()
                .px(px(14.))
                .pt(px(4.))
                .text_size(px(11.))
                .text_color(rgba(theme::MUTED))
                .child(format!(
                    "Each profile has its own applications, layout, appearance and animations ({count}/{MAX_PROFILES}). Names are limited to {MAX_PROFILE_NAME} characters."
                ))
                .into_any_element(),
        );
        rows.push(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(6.))
                .px(px(14.))
                .py(px(10.))
                .child(div().text_color(rgba(theme::MUTED)).child("Create:"))
                .children(
                    ProfileTemplate::ALL
                        .iter()
                        .enumerate()
                        .map(|(index, template)| {
                            let m = model.clone();
                            let template = *template;
                            pill(
                                SharedString::from(format!("profile-new-{index}")),
                                match template {
                                    ProfileTemplate::Blank => "Empty".to_owned(),
                                    other => other.name().to_owned(),
                                },
                                false,
                            )
                            .on_click(move |_, _, cx| {
                                m.update(cx, |m, cx| {
                                    m.profile_op(cx, |c| {
                                        let id = c.create_profile_auto(template)?;
                                        c.switch_profile(id);
                                        Ok(())
                                    })
                                })
                            })
                        }),
                )
                .into_any_element(),
        );
        section("Profiles", rows).into_any_element()
    }

    /// "Reset all settings" with a second confirming click.
    pub(super) fn reset_settings_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let armed = self.pending_reset;
        let (m, view) = (self.model.clone(), cx.entity());
        row(
            "Reset settings",
            Some(
                "Restores every option to its default. Profiles and the active dock items are kept.",
            ),
            false,
            button(
                "reset-all",
                if armed {
                    "Click again to confirm"
                } else {
                    "Reset settings"
                },
                true,
                move |cx| {
                    if armed {
                        view.update(cx, |this, cx| {
                            this.pending_reset = false;
                            cx.notify();
                        });
                        edit_config(&m, cx, |c| c.reset_settings());
                    } else {
                        view.update(cx, |this, cx| {
                            this.pending_reset = true;
                            cx.notify();
                        });
                    }
                },
            ),
        )
    }

    pub(super) fn begin_profile_edit(
        &mut self,
        id: u32,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.editing = None;
        self.profile_editing = Some((id, name));
        self.pending_delete = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Key handling while a profile name is being edited. Returns `true` when it consumed the key.
    pub(super) fn profile_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Some((id, text)) = &mut self.profile_editing else {
            return false;
        };
        let stroke = &event.keystroke;
        match stroke.key.as_str() {
            "enter" => {
                let (id, text) = (*id, text.clone());
                self.profile_editing = None;
                self.model.update(cx, |m, cx| {
                    m.profile_op(cx, |c| c.rename_profile(id, &text))
                });
            }
            "escape" => self.profile_editing = None,
            "backspace" => {
                text.pop();
            }
            _ => {
                let plain = !stroke.modifiers.control && !stroke.modifiers.platform;
                if plain
                    && let Some(ch) = &stroke.key_char
                    && !ch.chars().any(char::is_control)
                    && text.chars().count() < MAX_PROFILE_NAME
                {
                    text.push_str(ch);
                }
            }
        }
        cx.notify();
        true
    }
}
