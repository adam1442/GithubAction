//! Small stateless controls used by the settings window.
//!
//! Each control is a plain function returning an element and takes a callback, so state lives in
//! `AppModel` and the controls stay trivially reusable (and replaceable by the future design
//! system) without any per-control entities.

use gpui::prelude::*;
use gpui::{AnyElement, App, ElementId, FontWeight, SharedString, div, px, rgba};

use crate::ui::theme;

/// An on/off switch.
pub fn toggle(
    id: impl Into<ElementId>,
    on: bool,
    on_change: impl Fn(bool, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .w(px(40.))
        .h(px(22.))
        .p(px(2.))
        .rounded_full()
        .flex()
        .items_center()
        .bg(rgba(if on { theme::ACCENT } else { theme::TRACK }))
        .when(on, |d| d.justify_end())
        .cursor_pointer()
        .on_click(move |_, _, cx| on_change(!on, cx))
        .child(div().size(px(18.)).rounded_full().bg(rgba(theme::WHITE)))
}

/// A row of mutually exclusive options.
pub fn segmented<T: Copy + PartialEq + 'static>(
    id: &'static str,
    options: &[(T, &'static str)],
    current: T,
    on_select: impl Fn(T, &mut App) + Clone + 'static,
) -> impl IntoElement {
    div()
        .flex()
        .gap(px(2.))
        .p(px(2.))
        .rounded(px(8.))
        .bg(rgba(theme::SURFACE_HIGH))
        .children(options.iter().enumerate().map(|(index, (value, label))| {
            let value = *value;
            let on_select = on_select.clone();
            div()
                .id(SharedString::from(format!("{id}-{index}")))
                .px(px(10.))
                .py(px(4.))
                .rounded(px(6.))
                .text_size(px(12.))
                .cursor_pointer()
                .when(value == current, |d| {
                    d.bg(rgba(theme::ACCENT)).text_color(rgba(theme::WHITE))
                })
                .on_click(move |_, _, cx| on_select(value, cx))
                .child(*label)
        }))
}

/// Unstyled-behaviour pill (no click handler): lets callers attach `cx.listener(...)` handlers.
pub fn pill(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    danger: bool,
) -> gpui::Stateful<gpui::Div> {
    let background = if danger {
        theme::DANGER
    } else {
        theme::SURFACE_HIGH
    };
    div()
        .id(id)
        .px(px(12.))
        .py(px(6.))
        .rounded(px(7.))
        .border_1()
        .border_color(rgba(theme::BORDER))
        .bg(rgba(background))
        .text_size(px(12.))
        .cursor_pointer()
        .hover(|d| d.border_color(rgba(theme::ACCENT)))
        .child(label.into())
}

/// A "−  value  +" control.
pub fn stepper(
    id: &'static str,
    text: String,
    on_down: impl Fn(&mut App) + 'static,
    on_up: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(button(
            SharedString::from(format!("{id}-down")),
            "−",
            false,
            on_down,
        ))
        .child(div().min_w(px(60.)).flex().justify_center().child(text))
        .child(button(
            SharedString::from(format!("{id}-up")),
            "+",
            false,
            on_up,
        ))
}

/// A push button.
pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    danger: bool,
    on_click: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    let background = if danger {
        theme::DANGER
    } else {
        theme::SURFACE_HIGH
    };
    div()
        .id(id)
        .px(px(12.))
        .py(px(6.))
        .rounded(px(7.))
        .border_1()
        .border_color(rgba(theme::BORDER))
        .bg(rgba(background))
        .text_size(px(12.))
        .cursor_pointer()
        .hover(|d| d.border_color(rgba(theme::ACCENT)))
        .on_click(move |_, _, cx| on_click(cx))
        .child(label.into())
}

/// A small outlined tag, used to mark settings whose behaviour is not implemented yet.
pub fn chip(text: &'static str) -> impl IntoElement {
    div()
        .px(px(6.))
        .py(px(1.))
        .rounded(px(4.))
        .border_1()
        .border_color(rgba(theme::BORDER))
        .text_size(px(10.))
        .text_color(rgba(theme::MUTED))
        .child(text)
}

/// A labelled settings row: title (+ optional hint and "Planned" tag) on the left, control right.
pub fn row(
    label: &'static str,
    hint: Option<&'static str>,
    planned: bool,
    control: impl IntoElement,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .px(px(14.))
        .py(px(9.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(label)
                        .when(planned, |d| d.child(chip("Planned"))),
                )
                .when_some(hint, |d, hint| {
                    d.child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgba(theme::MUTED))
                            .child(hint),
                    )
                }),
        )
        .child(control)
        .into_any_element()
}

/// A titled card containing `rows`.
pub fn section(title: &'static str, rows: Vec<AnyElement>) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .px(px(4.))
                .text_size(px(11.))
                .font_weight(FontWeight::BOLD)
                .text_color(rgba(theme::MUTED))
                .child(title.to_uppercase()),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .rounded(px(10.))
                .border_1()
                .border_color(rgba(theme::BORDER))
                .bg(rgba(theme::SURFACE))
                .children(rows),
        )
}
