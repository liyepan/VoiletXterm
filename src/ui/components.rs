//! Reusable NSH native UI components built on `nsh_base` controls and `nsh_base::theme()` tokens.
use std::rc::Rc;

use nsh_base::{button as base_button, input as base_input, switch as base_switch, theme, tooltip as base_tooltip};
use nsh_core::element::{AdaptiveColor, IntoElement};
use nsh_core::prelude::*;

use crate::ui::icons::{Icon, lucide};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Outline,
    Ghost,
    Destructive,
}

pub fn radius_control() -> Points {
    px(6.0)
}

pub fn radius_card() -> Points {
    px(8.0)
}

pub fn resolve_hsla(color: AdaptiveColor) -> nsh_core::color::Hsla {
    if dark() { color.dark } else { color.light }
}

/// Restrained desktop button wrapping `nsh_base::button()`.
pub fn ui_button(
    label: impl Into<SharedString>,
    variant: ButtonVariant,
    on_click: impl Fn() + 'static,
) -> impl IntoElement {
    let label: SharedString = label.into();
    let t = theme();
    let (bg, fg, border_col, hover_bg) = match variant {
        ButtonVariant::Primary => (t.primary, t.primary_foreground, AdaptiveColor::TRANSPARENT, t.primary),
        ButtonVariant::Secondary => (t.secondary, t.secondary_foreground, t.border, t.accent),
        ButtonVariant::Outline => (AdaptiveColor::TRANSPARENT, t.foreground, t.border, t.accent),
        ButtonVariant::Ghost => (AdaptiveColor::TRANSPARENT, t.muted_foreground, AdaptiveColor::TRANSPARENT, t.accent),
        ButtonVariant::Destructive => (t.destructive, t.primary_foreground, AdaptiveColor::TRANSPARENT, t.destructive),
    };
    let is_solid = matches!(variant, ButtonVariant::Primary | ButtonVariant::Destructive);
    let hover_fg = match variant {
        ButtonVariant::Ghost => t.accent_foreground,
        _ => fg,
    };
    let ring = t.ring;
    base_button()
        .on_press(move || on_click())
        .h(px(30.0))
        .px(px(12.0))
        .rounded(radius_control())
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .flex_shrink(0.0)
        .bg(bg)
        .border(px(1.0))
        .border_color(border_col)
        .cursor_pointer()
        .hover(move |s| if is_solid { s.opacity(0.9) } else { s.bg(hover_bg) })
        .active(move |s| s.opacity(0.8))
        .focus_visible(move |s| s.border_color(ring))
        .child(
            text(label)
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .whitespace_nowrap()
                .text_color(fg)
                .hover(move |s| s.text_color(hover_fg)),
        )
}

/// Compact desktop button with a leading Lucide icon, wrapping `nsh_base::button()`.
pub fn ui_button_with_icon(
    icon: Icon,
    label: impl Into<SharedString>,
    variant: ButtonVariant,
    on_click: impl Fn() + 'static,
) -> impl IntoElement {
    let label: SharedString = label.into();
    let t = theme();
    let (bg, fg, border_col, hover_bg) = match variant {
        ButtonVariant::Primary => (t.primary, t.primary_foreground, AdaptiveColor::TRANSPARENT, t.primary),
        ButtonVariant::Secondary => (t.secondary, t.secondary_foreground, t.border, t.accent),
        ButtonVariant::Outline => (AdaptiveColor::TRANSPARENT, t.foreground, t.border, t.accent),
        ButtonVariant::Ghost => (AdaptiveColor::TRANSPARENT, t.muted_foreground, AdaptiveColor::TRANSPARENT, t.accent),
        ButtonVariant::Destructive => (t.destructive, t.primary_foreground, AdaptiveColor::TRANSPARENT, t.destructive),
    };
    let is_solid = matches!(variant, ButtonVariant::Primary | ButtonVariant::Destructive);
    let ring = t.ring;
    base_button()
        .on_press(move || on_click())
        .h(px(30.0))
        .px(px(12.0))
        .rounded(radius_control())
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .flex_shrink(0.0)
        .bg(bg)
        .border(px(1.0))
        .border_color(border_col)
        .cursor_pointer()
        .hover(move |s| if is_solid { s.opacity(0.9) } else { s.bg(hover_bg) })
        .active(move |s| s.opacity(0.8))
        .focus_visible(move |s| s.border_color(ring))
        .child(lucide(icon, 14.0, fg))
        .child(
            text(label)
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .whitespace_nowrap()
                .text_color(fg),
        )
}

/// Compact desktop icon button wrapping `nsh_base::button()` + `nsh_base::tooltip()`.
pub fn ui_icon_button(
    icon: Icon,
    tip: &'static str,
    enabled: impl Fn() -> bool + 'static,
    active_state: impl Fn() -> bool + 'static,
    size_px: f32,
    icon_px: f32,
    on_click: impl Fn() + 'static,
) -> impl IntoElement {
    let t = theme();
    let accent = t.accent;
    let muted = t.muted;
    let ring = t.ring;
    let fg_active = t.foreground;
    let fg_idle = t.muted_foreground;
    let pop_bg = t.popover;
    let pop_fg = t.popover_foreground;
    let border = t.border;

    let enabled = Rc::new(enabled);
    let active_state = Rc::new(active_state);
    let en_dis = enabled.clone();
    let en_op = enabled.clone();
    let act_sel = active_state.clone();
    let act_bg = active_state.clone();
    let act_fg = active_state.clone();

    base_button()
        .disabled(move || !en_dis())
        .selected(move || act_sel())
        .accessibility_label(Some(SharedString::from(tip)))
        .on_press(move || on_click())
        .size(px(size_px))
        .rounded(radius_control())
        .items_center()
        .justify_center()
        .flex_shrink(0.0)
        .cursor_pointer()
        .bg(move || if act_bg() { accent } else { AdaptiveColor::TRANSPARENT })
        .opacity(move || if en_op() { 1.0f32 } else { 0.35f32 })
        .hover(move |s| s.bg(accent))
        .active(move |s| s.bg(muted))
        .focus_visible(move |s| s.border(px(1.0)).border_color(ring))
        .child(lucide(icon, icon_px, move || if act_fg() { fg_active } else { fg_idle }))
        .child(
            base_tooltip()
                .px(px(8.0))
                .py(px(4.0))
                .rounded(px(5.0))
                .bg(pop_bg)
                .border(px(1.0))
                .border_color(border)
                .child(text(tip).text_size(px(11.5)).text_color(pop_fg)),
        )
}

/// Small inline icon button without tooltip overlay (e.g. session list row actions).
pub fn ui_row_icon_button(
    icon: Icon,
    label: &'static str,
    destructive: bool,
    on_click: impl Fn() + 'static,
) -> impl IntoElement {
    let t = theme();
    let accent = t.accent;
    let ring = t.ring;
    let fg = if destructive { t.destructive } else { t.muted_foreground };
    base_button()
        .accessibility_label(Some(SharedString::from(label)))
        .on_press(move || on_click())
        .size(px(24.0))
        .rounded(px(5.0))
        .items_center()
        .justify_center()
        .flex_shrink(0.0)
        .cursor_pointer()
        .hover(move |s| s.bg(accent))
        .active(move |s| s.opacity(0.75))
        .focus_visible(move |s| s.border(px(1.0)).border_color(ring))
        .child(lucide(icon, 13.5, fg))
}

/// Choice / segmented option button wrapping `nsh_base::button()`.
pub fn ui_option(
    label: impl Into<SharedString>,
    selected: impl Fn() -> bool + 'static,
    on_click: impl Fn() + 'static,
) -> impl IntoElement {
    let label: SharedString = label.into();
    let t = theme();
    let primary = t.primary;
    let primary_fg = t.primary_foreground;
    let border = t.border;
    let fg = t.foreground;
    let ring = t.ring;

    let sel = Rc::new(selected);
    let s1 = sel.clone();
    let s2 = sel.clone();
    let s3 = sel.clone();
    let s4 = sel.clone();
    base_button()
        .selected(move || s1())
        .on_press(move || on_click())
        .h(px(28.0))
        .px(px(10.0))
        .rounded(radius_control())
        .items_center()
        .justify_center()
        .flex_shrink(0.0)
        .cursor_pointer()
        .border(px(1.0))
        .border_color(move || if s2() { primary } else { border })
        .bg(move || if s3() { primary } else { AdaptiveColor::TRANSPARENT })
        .hover(move |s| s.opacity(0.9))
        .focus_visible(move |s| s.border_color(ring))
        .child(
            text(label)
                .text_size(px(12.5))
                .font_weight(FontWeight::MEDIUM)
                .whitespace_nowrap()
                .text_color(move || if s4() { primary_fg } else { fg }),
        )
}

/// Native NSH switch wrapping `nsh_base::switch()`.
pub fn ui_switch(checked: Signal<bool>, label: &'static str, on_change: impl Fn(bool) + 'static) -> impl IntoElement {
    let t = theme();
    let primary = t.primary;
    let input_col = t.input;
    let bg = t.background;
    let fg = t.foreground;

    base_switch()
        .checked(move || checked.get())
        .accessibility_label(Some(SharedString::from(label)))
        .on_change(move |v: &bool| {
            checked.set(*v);
            on_change(*v);
        })
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .cursor_pointer()
        .track_style(move |s| {
            s
                .w(px(36.0))
                .h(px(20.0))
                .p(px(2.0))
                .rounded(px(10.0))
                .flex_row()
                .items_center()
                .bg(if checked.get() { primary } else { input_col })
        })
        .thumb_style(move |s| {
            s
                .size(px(16.0))
                .rounded(px(8.0))
                .bg(bg)
                .ml(if checked.get() { px(16.0) } else { px(0.0) })
        })
        .child(text(label).text_size(px(13.0)).text_color(fg))
}

/// Desktop text input wrapping `nsh_base::input()`.
pub fn ui_input(
    value: Signal<String>,
    placeholder: &'static str,
    masked: bool,
) -> impl IntoElement {
    let t = theme();
    let ring = t.ring;
    let input_col = t.input;
    let muted_fg = t.muted_foreground;
    let focused = signal(false);
    base_input()
        .h(px(32.0))
        .px(px(10.0))
        .rounded(radius_control())
        .border(px(1.0))
        .border_color(move || if focused.get() { ring } else { input_col })
        .bg(t.background)
        .text_size(px(13.0))
        .text_color(t.foreground)
        .placeholder(placeholder)
        .placeholder_color(move || resolve_hsla(muted_fg))
        .masked(masked)
        .value(move || value.get())
        .on_change(move |v: &str| value.set(v.to_string()))
        .on_focus(move || focused.set(true))
        .on_blur(move || focused.set(false))
}

pub fn field_label(s: &'static str) -> impl IntoElement {
    let t = theme();
    text(s)
        .text_size(px(12.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(t.muted_foreground)
}

pub fn section_heading(s: &'static str) -> impl IntoElement {
    let t = theme();
    text(s)
        .text_size(px(12.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.foreground)
}

/// Restrained NSH modal dialog backdrop + card container.
pub fn ui_dialog_backdrop(
    width_px: f32,
    title: &'static str,
    on_close: Rc<dyn Fn()>,
    body: impl IntoElement,
    footer: impl IntoElement,
) -> impl IntoElement {
    let t = theme();
    let close_hdr = on_close.clone();
    view()
        .absolute()
        .inset_0()
        .bg(rgba(0x00000073))
        .items_center()
        .justify_center()
        .child(
            view()
                .w(px(width_px))
                .max_w(px(width_px))
                .bg(t.card)
                .border(px(1.0))
                .border_color(t.border)
                .rounded(radius_card())
                .flex_col()
                .child(
                    view()
                        .h(px(46.0))
                        .px(px(16.0))
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .border_b(px(1.0))
                        .border_color(t.border)
                        .child(
                            text(title)
                                .text_size(px(14.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.card_foreground),
                        )
                        .child(ui_row_icon_button(Icon::X, "关闭", false, move || close_hdr())),
                )
                .child(
                    view()
                        .p(px(16.0))
                        .flex_col()
                        .gap(px(12.0))
                        .child(body),
                )
                .child(
                    view()
                        .px(px(16.0))
                        .py(px(12.0))
                        .border_t(px(1.0))
                        .border_color(t.border)
                        .flex_row()
                        .items_center()
                        .justify_end()
                        .gap(px(8.0))
                        .child(footer),
                ),
        )
}
