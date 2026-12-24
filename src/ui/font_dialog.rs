use crate::term::fonts::BUNDLED_FONT_FAMILY;
use crate::ui::text_input::TextInput;
use crate::ui::theme::UiPalette;
use gpui::{div, prelude::*, px, Context, Entity, EventEmitter, MouseButton, Window};

#[derive(Debug, Clone)]
pub enum FontDialogEvent {
    Apply {
        font_family: String,
        font_size: f32,
        auto_copy: bool,
    },
    Cancel,
}

pub struct FontDialog {
    font_input: Entity<TextInput>,
    font_size: f32,
    auto_copy: bool,
    palette: UiPalette,
}

impl EventEmitter<FontDialogEvent> for FontDialog {}

impl FontDialog {
    pub fn new(
        font_family: &str,
        font_size: f32,
        auto_copy: bool,
        palette: UiPalette,
        cx: &mut Context<Self>,
    ) -> Self {
        let font_input = cx.new(|cx| TextInput::new(BUNDLED_FONT_FAMILY, font_family, false, palette, cx));
        Self {
            font_input,
            font_size,
            auto_copy,
            palette,
        }
    }
}

impl Render for FontDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(p.modal_backdrop)
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .child(
                div()
                    .w(px(420.0))
                    .rounded(px(12.0))
                    .bg(p.panel_bg)
                    .border_1()
                    .border_color(p.border)
                    .shadow_lg()
                    .p(px(20.0))
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(15.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .child("终端字体与行为"),
                            )
                            .child(
                                div()
                                    .px(px(8.0))
                                    .py(px(3.0))
                                    .rounded(px(5.0))
                                    .text_color(p.text_muted)
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|_, _, _, cx| {
                                            cx.emit(FontDialogEvent::Cancel);
                                        }),
                                    )
                                    .child("✕"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(p.text_secondary)
                                    .child("终端字体（内置 JetBrains Mono NL）"),
                            )
                            .child(self.font_input.clone())
                            .child(
                                div()
                                    .flex()
                                    .gap(px(6.0))
                                    .children([BUNDLED_FONT_FAMILY, "monospace", "Cascadia Mono", "Fira Code"].into_iter().map(|name| {
                                        div()
                                            .px(px(8.0))
                                            .py(px(3.0))
                                            .rounded(px(4.0))
                                            .bg(p.window_bg)
                                            .border_1()
                                            .border_color(p.border)
                                            .text_size(px(11.5))
                                            .text_color(p.text_secondary)
                                            .cursor_pointer()
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _, _, cx| {
                                                    this.font_input.update(cx, |inp, cx| {
                                                        inp.set_value(name, cx);
                                                    });
                                                }),
                                            )
                                            .child(name)
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(p.text_secondary)
                                    .child("终端字号"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .px(px(10.0))
                                            .py(px(4.0))
                                            .rounded(px(5.0))
                                            .bg(p.panel_hover)
                                            .text_color(p.text_primary)
                                            .cursor_pointer()
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|this, _, _, cx| {
                                                    this.font_size = (this.font_size - 1.0).max(8.0);
                                                    cx.notify();
                                                }),
                                            )
                                            .child("-"),
                                    )
                                    .child(
                                        div()
                                            .w(px(52.0))
                                            .flex()
                                            .justify_center()
                                            .text_size(px(13.0))
                                            .text_color(p.text_primary)
                                            .child(format!("{:.1} px", self.font_size)),
                                    )
                                    .child(
                                        div()
                                            .px(px(10.0))
                                            .py(px(4.0))
                                            .rounded(px(5.0))
                                            .bg(p.panel_hover)
                                            .text_color(p.text_primary)
                                            .cursor_pointer()
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|this, _, _, cx| {
                                                    this.font_size = (this.font_size + 1.0).min(36.0);
                                                    cx.notify();
                                                }),
                                            )
                                            .child("+"),
                                    )
                                    .child(
                                        div()
                                            .px(px(8.0))
                                            .py(px(4.0))
                                            .rounded(px(5.0))
                                            .bg(p.window_bg)
                                            .text_size(px(12.0))
                                            .text_color(p.text_secondary)
                                            .cursor_pointer()
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|this, _, _, cx| {
                                                    this.font_size = 13.5;
                                                    cx.notify();
                                                }),
                                            )
                                            .child("重置"),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.auto_copy = !this.auto_copy;
                                    cx.notify();
                                }),
                            )
                            .child(
                                div()
                                    .w(px(16.0))
                                    .h(px(16.0))
                                    .rounded(px(4.0))
                                    .border_1()
                                    .border_color(if self.auto_copy { p.accent } else { p.border })
                                    .bg(if self.auto_copy { p.accent } else { p.input_bg })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(11.0))
                                    .text_color(p.accent_fg)
                                    .child(if self.auto_copy { "✓" } else { "" }),
                            )
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(p.text_secondary)
                                    .child("鼠标选中文字后自动复制到剪贴板"),
                            ),
                    )
                    .child(
                        div()
                            .pt(px(4.0))
                            .flex()
                            .justify_end()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .px(px(14.0))
                                    .py(px(7.0))
                                    .rounded(px(6.0))
                                    .bg(p.panel_hover)
                                    .text_size(px(13.0))
                                    .text_color(p.text_primary)
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|_, _, _, cx| {
                                            cx.emit(FontDialogEvent::Cancel);
                                        }),
                                    )
                                    .child("取消"),
                            )
                            .child(
                                div()
                                    .px(px(16.0))
                                    .py(px(7.0))
                                    .rounded(px(6.0))
                                    .bg(p.accent)
                                    .text_size(px(13.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(p.accent_fg)
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| {
                                            let family = this.font_input.read(cx).value().trim().to_string();
                                            let font_family = if family.is_empty() {
                                                BUNDLED_FONT_FAMILY.to_string()
                                            } else {
                                                family
                                            };
                                            cx.emit(FontDialogEvent::Apply {
                                                font_family,
                                                font_size: this.font_size,
                                                auto_copy: this.auto_copy,
                                            });
                                        }),
                                    )
                                    .child("应用"),
                            ),
                    ),
            )
    }
}
