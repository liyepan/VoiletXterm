use crate::ui::theme::UiPalette;
use gpui::{
    div, prelude::*, px, ElementId, FontWeight, SharedString, Stateful, Div,
};

/// MD3 Filled Button — high-emphasis primary pill action.
pub fn filled_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    p: UiPalette,
) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(36.0))
        .px(px(18.0))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .bg(p.primary)
        .text_color(p.on_primary)
        .text_size(px(13.0))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(move |s| s.bg(p.primary_hover))
        .active(move |s| s.bg(p.primary_active))
        .child(label.into())
}

/// MD3 Filled Tonal Button — medium-emphasis pill action.
pub fn tonal_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    p: UiPalette,
) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(34.0))
        .px(px(14.0))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .bg(p.secondary_container)
        .text_color(p.on_secondary_container)
        .text_size(px(12.5))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(move |s| s.bg(p.secondary_container_hover))
        .active(move |s| s.bg(p.secondary_container_active))
        .child(label.into())
}

/// MD3 Outlined Button — secondary pill action with crisp outline.
pub fn outlined_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    p: UiPalette,
) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(34.0))
        .px(px(14.0))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .border_1()
        .border_color(p.outline)
        .text_color(p.on_surface)
        .text_size(px(12.5))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(move |s| s.bg(p.state_hover))
        .active(move |s| s.bg(p.state_pressed))
        .child(label.into())
}

/// MD3 Text Button — low-emphasis pill action (e.g. Cancel).
pub fn text_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    p: UiPalette,
) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(34.0))
        .px(px(12.0))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .text_color(p.primary)
        .text_size(px(13.0))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(move |s| s.bg(p.state_hover))
        .active(move |s| s.bg(p.state_pressed))
        .child(label.into())
}

/// MD3 Icon / Compact Pill Button for toolbars.
pub fn icon_pill_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    p: UiPalette,
) -> Stateful<Div> {
    let bg = if selected {
        p.primary_container
    } else {
        p.surface_container_high
    };
    let fg = if selected {
        p.on_primary_container
    } else {
        p.on_surface_variant
    };
    let hover_bg = if selected {
        p.primary_container_hover
    } else {
        p.surface_container_highest
    };
    let active_bg = if selected {
        p.primary_container_active
    } else {
        p.secondary_container
    };

    div()
        .id(id)
        .h(px(32.0))
        .px(px(12.0))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(5.0))
        .bg(bg)
        .text_color(fg)
        .text_size(px(12.0))
        .font_weight(if selected {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .active(move |s| s.bg(active_bg))
        .child(label.into())
}

/// MD3 Filter Chip — rounded 8px selectable chip with optional checkmark.
pub fn filter_chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    p: UiPalette,
) -> Stateful<Div> {
    let label_str: SharedString = label.into();
    let bg = if selected {
        p.secondary_container
    } else {
        p.surface_container_low
    };
    let fg = if selected {
        p.on_secondary_container
    } else {
        p.on_surface_variant
    };
    let border = if selected {
        p.secondary_container
    } else {
        p.outline_variant
    };

    div()
        .id(id)
        .h(px(30.0))
        .px(px(11.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(border)
        .bg(bg)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(4.0))
        .text_size(px(12.0))
        .font_weight(if selected {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        })
        .text_color(fg)
        .cursor_pointer()
        .hover(move |s| {
            if selected {
                s.bg(p.secondary_container_hover)
            } else {
                s.bg(p.surface_container_high)
            }
        })
        .active(move |s| s.bg(p.secondary_container_active))
        .when(selected, |el| el.child("✓"))
        .child(label_str)
}

/// MD3 Switch — authentic Material Design 3 pill toggle switch with thumb.
pub fn toggle_switch(
    id: impl Into<ElementId>,
    checked: bool,
    label: impl Into<SharedString>,
    p: UiPalette,
) -> Stateful<Div> {
    let track_bg = if checked {
        p.primary
    } else {
        p.surface_container_highest
    };
    let track_border = if checked { p.primary } else { p.outline };
    let thumb_bg = if checked { p.on_primary } else { p.outline };
    let thumb_size = if checked { px(18.0) } else { px(14.0) };

    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(10.0))
        .py(px(4.0))
        .cursor_pointer()
        .child(
            div()
                .w(px(44.0))
                .h(px(26.0))
                .px(px(3.0))
                .rounded_full()
                .bg(track_bg)
                .border_1()
                .border_color(track_border)
                .flex()
                .items_center()
                .when(checked, |el| el.justify_end())
                .when(!checked, |el| el.justify_start())
                .child(div().w(thumb_size).h(thumb_size).rounded_full().bg(thumb_bg)),
        )
        .child(
            div()
                .text_size(px(13.0))
                .text_color(p.on_surface)
                .child(label.into()),
        )
}
