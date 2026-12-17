//! The two small pop-up windows: the quick-search launcher and the folder-stack popup.
//!
//! Both are borderless, opaque, activatable `PopUp` windows that close themselves when they lose
//! activation (a click anywhere else) or on Escape. They hold no timers and no background
//! tasks: they only react to keyboard/mouse events, so an open pop-up costs nothing while idle.

use std::path::PathBuf;
use std::sync::Arc;

use gpui::prelude::*;
use gpui::{
    Bounds, Context, Entity, FocusHandle, FontWeight, KeyDownEvent, Pixels, SharedString,
    Subscription, Window, WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, div,
    px, rgba,
};

use crate::app::AppModel;
use crate::application::folder_stack::{Listing, StackEntry};
use crate::application::search::{Candidate, MAX_RESULTS, rank};
use crate::config::features::StackView as StackLayout;
use crate::ui::components::button;
use crate::ui::theme;

/// Window options shared by both pop-ups.
pub fn popup_options(bounds: Bounds<Pixels>) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: true,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Opaque,
        app_id: Some("GlassDock".into()),
        ..Default::default()
    }
}

/// Appends typed text to `text` for a key event, returning `true` if the text changed.
/// Handles printable characters and Backspace; everything else is ignored.
fn edit_text(text: &mut String, event: &KeyDownEvent, max_chars: usize) -> bool {
    let stroke = &event.keystroke;
    if stroke.key == "backspace" {
        return text.pop().is_some();
    }
    if stroke.modifiers.control || stroke.modifiers.platform || stroke.modifiers.alt {
        return false;
    }
    match &stroke.key_char {
        Some(ch) if !ch.chars().any(char::is_control) && text.chars().count() < max_chars => {
            text.push_str(ch);
            true
        }
        _ => false,
    }
}

// ---------------------------------------------------------------------------------------------
// Quick search
// ---------------------------------------------------------------------------------------------

pub struct SearchView {
    model: Entity<AppModel>,
    query: String,
    candidates: Vec<Candidate>,
    hits: Vec<usize>,
    selected: usize,
    focus: FocusHandle,
    activated: bool,
    _deactivation: Subscription,
}

impl SearchView {
    pub fn new(
        model: Entity<AppModel>,
        candidates: Vec<Candidate>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let subscription = cx.observe_window_activation(window, |this, window, _cx| {
            if window.is_window_active() {
                this.activated = true;
            } else if this.activated {
                // Clicked somewhere else: dismiss. (Not before the first activation, so a
                // spurious "inactive" notification during creation cannot close the window.)
                window.remove_window();
            }
        });
        let mut view = Self {
            model,
            query: String::new(),
            candidates,
            hits: Vec::new(),
            selected: 0,
            focus,
            activated: false,
            _deactivation: subscription,
        };
        view.refilter();
        view
    }

    /// Replaces the candidate list (called when the Start-menu scan finishes).
    pub fn set_candidates(&mut self, candidates: Vec<Candidate>, cx: &mut Context<Self>) {
        self.candidates = candidates;
        self.refilter();
        cx.notify();
    }

    fn refilter(&mut self) {
        self.hits = rank(&self.query, &self.candidates, MAX_RESULTS);
        self.selected = self.selected.min(self.hits.len().saturating_sub(1));
    }

    fn launch(&mut self, position: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(&index) = self.hits.get(position) {
            let candidate = self.candidates[index].clone();
            self.model
                .update(cx, |model, cx| model.launch_candidate(candidate, cx));
            window.remove_window();
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "escape" => return window.remove_window(),
            "enter" => return self.launch(self.selected, window, cx),
            "down" | "tab" => {
                if !self.hits.is_empty() {
                    self.selected = (self.selected + 1) % self.hits.len();
                }
            }
            "up" => {
                if !self.hits.is_empty() {
                    self.selected = (self.selected + self.hits.len() - 1) % self.hits.len();
                }
            }
            _ => {
                if edit_text(&mut self.query, event, 64) {
                    self.selected = 0;
                    self.refilter();
                }
            }
        }
        cx.notify();
    }
}

impl Render for SearchView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let empty_query = self.query.trim().is_empty();
        let rows: Vec<_> = self
            .hits
            .iter()
            .enumerate()
            .map(|(position, &index)| {
                let candidate = &self.candidates[index];
                let selected = position == self.selected;
                let initial = candidate
                    .label
                    .chars()
                    .next()
                    .map(|c| c.to_uppercase().to_string())
                    .unwrap_or_default();
                div()
                    .id(SharedString::from(format!("hit-{position}")))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(10.))
                    .py(px(7.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .when(selected, |d| d.bg(rgba(theme::SURFACE_HIGH)))
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.launch(position, window, cx)),
                    )
                    .child(
                        div()
                            .size(px(28.))
                            .rounded(px(7.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(rgba(theme::ACCENT))
                            .text_color(rgba(theme::WHITE))
                            .font_weight(FontWeight::BOLD)
                            .child(initial),
                    )
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .child(candidate.label.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgba(theme::MUTED))
                            .child(candidate.source.label()),
                    )
            })
            .collect();
        let has_rows = !rows.is_empty();
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .bg(rgba(theme::BACKGROUND))
            .border_1()
            .border_color(rgba(theme::BORDER))
            .text_color(rgba(theme::TEXT))
            .font_family("Segoe UI")
            .text_size(px(14.))
            .flex()
            .flex_col()
            .p(px(10.))
            .gap(px(8.))
            .child(
                div()
                    .px(px(10.))
                    .py(px(9.))
                    .rounded(px(8.))
                    .bg(rgba(theme::SURFACE))
                    .text_size(px(16.))
                    .child(if self.query.is_empty() {
                        div()
                            .text_color(rgba(theme::MUTED))
                            .child("Search applications and dock items...")
                    } else {
                        div().child(format!("{}|", self.query))
                    }),
            )
            .when(has_rows && empty_query, |d| {
                d.child(
                    div()
                        .px(px(10.))
                        .text_size(px(11.))
                        .text_color(rgba(theme::MUTED))
                        .child("Suggestions"),
                )
            })
            .child(div().flex().flex_col().gap(px(2.)).children(rows))
            .when(!has_rows, |d| {
                d.child(
                    div()
                        .px(px(10.))
                        .py(px(8.))
                        .text_color(rgba(theme::MUTED))
                        .child(if empty_query {
                            "Nothing to suggest yet. Add items to the dock or start typing."
                        } else {
                            "No matches."
                        }),
                )
            })
            .child(div().flex_1())
            .child(
                div()
                    .px(px(10.))
                    .text_size(px(11.))
                    .text_color(rgba(theme::MUTED))
                    .child("Enter to launch   Up/Down to choose   Esc to close"),
            )
    }
}

// ---------------------------------------------------------------------------------------------
// Folder stack
// ---------------------------------------------------------------------------------------------

pub struct StackPopup {
    model: Entity<AppModel>,
    /// Folders entered so far; the last one is shown. Index 0 is the dock item's folder.
    trail: Vec<PathBuf>,
    listing: Result<Arc<Listing>, String>,
    layout: StackLayout,
    focus: FocusHandle,
    activated: bool,
    _deactivation: Subscription,
}

impl StackPopup {
    pub fn new(
        model: Entity<AppModel>,
        folder: PathBuf,
        layout: StackLayout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let subscription = cx.observe_window_activation(window, |this, window, _cx| {
            if window.is_window_active() {
                this.activated = true;
            } else if this.activated {
                window.remove_window();
            }
        });
        let listing = model.update(cx, |m, _| m.stack_listing(&folder));
        Self {
            model,
            trail: vec![folder],
            listing,
            layout,
            focus,
            activated: false,
            _deactivation: subscription,
        }
    }

    fn current(&self) -> &PathBuf {
        self.trail.last().expect("the trail is never empty")
    }

    fn enter(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.listing = self.model.update(cx, |m, _| m.stack_listing(&folder));
        self.trail.push(folder);
        cx.notify();
    }

    fn up(&mut self, cx: &mut Context<Self>) {
        if self.trail.len() > 1 {
            self.trail.pop();
            let folder = self.current().clone();
            self.listing = self.model.update(cx, |m, _| m.stack_listing(&folder));
            cx.notify();
        }
    }

    fn open_entry(&mut self, entry: &StackEntry, window: &mut Window, cx: &mut Context<Self>) {
        if entry.is_dir {
            self.enter(entry.path.clone(), cx);
        } else {
            let path = entry.path.clone();
            self.model.update(cx, |m, cx| m.open_path(path, cx));
            window.remove_window();
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "escape" => window.remove_window(),
            "backspace" => self.up(cx),
            _ => {}
        }
    }
}

/// Small coloured tile standing in for a file-type icon (no per-file icon extraction, so opening
/// a big folder never triggers shell icon lookups).
fn glyph(entry: &StackEntry, side: f32) -> gpui::Div {
    let (background, text) = if entry.is_dir {
        (0xd9a441ff, String::new())
    } else {
        let ext = entry
            .path
            .extension()
            .map(|e| e.to_string_lossy().to_uppercase())
            .unwrap_or_default();
        (theme::SURFACE_HIGH, ext.chars().take(4).collect())
    };
    div()
        .size(px(side))
        .rounded(px(if entry.is_dir { 6. } else { 5. }))
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(background))
        .text_size(px(side * 0.28))
        .text_color(rgba(theme::MUTED))
        .child(text)
}

impl Render for StackPopup {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self
            .current()
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.current().display().to_string());
        let can_go_up = self.trail.len() > 1;
        let folder_to_open = self.current().clone();
        let header = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .overflow_hidden()
                    .font_weight(FontWeight::BOLD)
                    .child(title),
            )
            .when(can_go_up, |d| {
                d.child(button("stack-up", "Back", false, {
                    let view = cx.entity();
                    move |cx| view.update(cx, |this, cx| this.up(cx))
                }))
            })
            .child(
                div().child(
                    div()
                        .id("stack-open")
                        .px(px(10.))
                        .py(px(5.))
                        .rounded(px(7.))
                        .border_1()
                        .border_color(rgba(theme::BORDER))
                        .bg(rgba(theme::SURFACE_HIGH))
                        .text_size(px(12.))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let path = folder_to_open.clone();
                            this.model.update(cx, |m, cx| m.open_path(path, cx));
                            window.remove_window();
                        }))
                        .child("Open in Explorer"),
                ),
            );

        let body = match &self.listing {
            Err(message) => div()
                .p(px(10.))
                .text_color(rgba(theme::DANGER))
                .child(message.clone())
                .into_any_element(),
            Ok(listing) if listing.entries.is_empty() => div()
                .p(px(10.))
                .text_color(rgba(theme::MUTED))
                .child("This folder is empty.")
                .into_any_element(),
            Ok(listing) => {
                let cells: Vec<_> = listing
                    .entries
                    .iter()
                    .enumerate()
                    .map(|(index, entry)| {
                        let target = entry.clone();
                        let click = cx.listener(move |this, _, window, cx| {
                            this.open_entry(&target, window, cx)
                        });
                        let base = div()
                            .id(SharedString::from(format!("entry-{index}")))
                            .rounded(px(8.))
                            .cursor_pointer()
                            .hover(|d| d.bg(rgba(theme::SURFACE_HIGH)))
                            .on_click(click);
                        match self.layout {
                            StackLayout::Grid => base
                                .w(px(84.))
                                .p(px(6.))
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(px(4.))
                                .child(glyph(entry, 44.))
                                .child(
                                    div()
                                        .w_full()
                                        .h(px(30.))
                                        .overflow_hidden()
                                        .text_size(px(11.))
                                        .text_center()
                                        .child(entry.name.clone()),
                                )
                                .into_any_element(),
                            StackLayout::List => base
                                .w_full()
                                .px(px(8.))
                                .py(px(4.))
                                .flex()
                                .items_center()
                                .gap(px(10.))
                                .child(glyph(entry, 24.))
                                .child(div().flex_1().overflow_hidden().child(entry.name.clone()))
                                .into_any_element(),
                        }
                    })
                    .collect();
                let container = div().flex().gap(px(2.));
                let container = match self.layout {
                    StackLayout::Grid => container.flex_row().flex_wrap(),
                    StackLayout::List => container.flex_col().gap(px(0.)),
                };
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(container.children(cells))
                    .when(listing.truncated, |d| {
                        d.child(
                            div()
                                .px(px(8.))
                                .text_size(px(11.))
                                .text_color(rgba(theme::MUTED))
                                .child(format!(
                                    "Showing the first {} of {}+ items. Use \"Open in Explorer\" to see everything.",
                                    listing.entries.len(),
                                    listing.total
                                )),
                        )
                    })
                    .into_any_element()
            }
        };

        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .bg(rgba(theme::BACKGROUND))
            .border_1()
            .border_color(rgba(theme::BORDER))
            .text_color(rgba(theme::TEXT))
            .font_family("Segoe UI")
            .text_size(px(13.))
            .flex()
            .flex_col()
            .p(px(10.))
            .gap(px(8.))
            .child(header)
            .child(
                div()
                    .id("stack-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .child(body),
            )
    }
}
