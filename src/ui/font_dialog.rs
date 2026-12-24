use crate::storage::config::{ColorSeed, ThemeMode};
use crate::term::fonts::BUNDLED_FONT_FAMILY;
use crate::ui::md3;
use crate::ui::text_input::{TextInput, TextInputEvent};
use crate::ui::theme::UiPalette;
use gpui::{
    div, prelude::*, px, rgba, Context, Entity, EventEmitter, FontWeight, MouseButton,
    SharedString, Window,
};

#[derive(Debug, Clone)]
pub enum FontDialogEvent {
    Apply {
        font_family: String,
        font_size: f32,
        auto_copy: bool,
        theme_mode: ThemeMode,
        color_seed: ColorSeed,
    },
    Cancel,
}

pub struct FontDialog {
    font_input: Entity<TextInput>,
    font_size: f32,
    auto_copy: bool,
    theme_mode: ThemeMode,
    color_seed: ColorSeed,
    palette: UiPalette,
}

impl EventEmitter<FontDialogEvent> for FontDialog {}

impl FontDialog {
    pub fn new(
        font_family: &str,
        font_size: f32,
        auto_copy: bool,
        theme_mode: ThemeMode,
        color_seed: ColorSeed,
        palette: UiPalette,
        cx: &mut Context<Self>,
    ) -> Self {
        let font_input =
            cx.new(|cx| TextInput::new(BUNDLED_FONT_FAMILY, font_family, false, palette, cx));
        cx.subscribe(&font_input, |this, _, ev, cx| match ev {
            TextInputEvent::Escape => cx.emit(FontDialogEvent::Cancel),
            TextInputEvent::Submit => this.emit_apply(cx),
            TextInputEvent::Changed(_) => {}
        })
        .detach();
        Self {
            font_input,
            font_size,
            auto_copy,
            theme_mode,
            color_seed,
            palette,
        }
    }

    fn emit_apply(&self, cx: &mut Context<Self>) {
        let family = self.font_input.read(cx).value().trim().to_string();
        let font_family = if family.is_empty() {
            BUNDLED_FONT_FAMILY.to_string()
        } else {
            family
        };
        cx.emit(FontDialogEvent::Apply {
            font_family,
            font_size: self.font_size,
            auto_copy: self.auto_copy,
            theme_mode: self.theme_mode,
            color_seed: self.color_seed,
        });
    }
}

impl Render for FontDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let current_font = self.font_input.read(cx).value().trim().to_string();

        div()
            .id("font-dialog-scrim")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(p.scrim)
            .on_click(cx.listener(|_, _, _, cx| {
                cx.emit(FontDialogEvent::Cancel);
            }))
            .child(
                div()
                    .id("font-dialog-card")
                    .w(px(470.0))
                    .rounded(px(24.0))
                    .bg(p.surface_container_high)
                    .border_1()
                    .border_color(p.outline_variant)
                    .shadow_lg()
                    .p(px(24.0))
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(|_, _, cx| cx.stop_propagation())
                    // Header
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(px(18.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.on_surface)
                                            .child("外观与终端设置"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(p.on_surface_muted)
                                            .child("Material You 主题色、明暗模式与终端字体"),
                                    ),
                            )
                            .child(
                                div()
                                    .id("font-dialog-close")
                                    .w(px(34.0))
                                    .h(px(34.0))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_color(p.on_surface_variant)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(p.state_hover))
                                    .active(move |s| s.bg(p.state_pressed))
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        cx.emit(FontDialogEvent::Cancel);
                                    }))
                                    .child("✕"),
                            ),
                    )
                    // Material You Color Seed picker
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.on_surface_variant)
                                    .child("Material You 主题色"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap(px(8.0))
                                    .children(ColorSeed::ALL.into_iter().map(|seed| {
                                        let selected = self.color_seed == seed;
                                        let swatch = rgba((seed.swatch_rgb() << 8) | 0xff);
                                        div()
                                            .id(SharedString::from(format!("seed-{:?}", seed)))
                                            .h(px(34.0))
                                            .px(px(12.0))
                                            .rounded_full()
                                            .border_1()
                                            .border_color(if selected {
                                                p.primary
                                            } else {
                                                p.outline_variant
                                            })
                                            .bg(if selected {
                                                p.primary_container
                                            } else {
                                                p.surface_container_low
                                            })
                                            .flex()
                                            .items_center()
                                            .gap(px(7.0))
                                            .text_size(px(12.5))
                                            .font_weight(if selected {
                                                FontWeight::SEMIBOLD
                                            } else {
                                                FontWeight::NORMAL
                                            })
                                            .text_color(if selected {
                                                p.on_primary_container
                                            } else {
                                                p.on_surface
                                            })
                                            .cursor_pointer()
                                            .hover(move |s| s.bg(p.surface_container_highest))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.color_seed = seed;
                                                cx.notify();
                                            }))
                                            .child(
                                                div()
                                                    .w(px(12.0))
                                                    .h(px(12.0))
                                                    .rounded_full()
                                                    .bg(swatch),
                                            )
                                            .child(seed.label())
                                    })),
                            ),
                    )
                    // Theme Mode picker
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.on_surface_variant)
                                    .child("明暗模式"),
                            )
                            .child(
                                div().flex().gap(px(8.0)).children(
                                    [
                                        ThemeMode::System,
                                        ThemeMode::Auto,
                                        ThemeMode::Light,
                                        ThemeMode::Dark,
                                    ]
                                    .into_iter()
                                    .map(|m| {
                                        let selected = self.theme_mode == m;
                                        md3::filter_chip(
                                            SharedString::from(format!("mode-{:?}", m)),
                                            format!("{} {}", m.icon(), m.label()),
                                            selected,
                                            p,
                                        )
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.theme_mode = m;
                                            cx.notify();
                                        }))
                                    }),
                                ),
                            ),
                    )
                    // Font Family
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.on_surface_variant)
                                    .child("终端字体（内置 JetBrains Mono NL）"),
                            )
                            .child(self.font_input.clone())
                            .child(
                                div().flex().flex_wrap().gap(px(6.0)).children(
                                    [
                                        BUNDLED_FONT_FAMILY,
                                        "monospace",
                                        "Cascadia Mono",
                                        "Fira Code",
                                    ]
                                    .into_iter()
                                    .enumerate()
                                    .map(|(i, name)| {
                                        let selected = current_font == name;
                                        md3::filter_chip(
                                            SharedString::from(format!("font-preset-{i}")),
                                            name,
                                            selected,
                                            p,
                                        )
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.font_input.update(cx, |inp, cx| {
                                                inp.set_value(name, cx);
                                            });
                                        }))
                                    }),
                                ),
                            ),
                    )
                    // Font Size stepper
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.on_surface_variant)
                                    .child("终端字号"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        md3::tonal_button("font-minus", "－", p).on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.font_size = (this.font_size - 1.0).max(8.0);
                                                cx.notify();
                                            }),
                                        ),
                                    )
                                    .child(
                                        div()
                                            .w(px(60.0))
                                            .flex()
                                            .justify_center()
                                            .text_size(px(13.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.on_surface)
                                            .child(format!("{:.1} px", self.font_size)),
                                    )
                                    .child(
                                        md3::tonal_button("font-plus", "＋", p).on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.font_size = (this.font_size + 1.0).min(36.0);
                                                cx.notify();
                                            }),
                                        ),
                                    )
                                    .child(
                                        md3::text_button("font-reset", "重置", p).on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.font_size = 13.5;
                                                cx.notify();
                                            }),
                                        ),
                                    ),
                            ),
                    )
                    // Auto-copy switch
                    .child(
                        md3::toggle_switch(
                            "auto-copy-switch",
                            self.auto_copy,
                            "鼠标选中文字后自动复制到剪贴板",
                            p,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.auto_copy = !this.auto_copy;
                            cx.notify();
                        })),
                    )
                    // Footer
                    .child(
                        div()
                            .pt(px(8.0))
                            .border_t_1()
                            .border_color(p.outline_variant)
                            .flex()
                            .justify_end()
                            .gap(px(8.0))
                            .child(md3::text_button("font-cancel", "取消", p).on_click(
                                cx.listener(|_, _, _, cx| {
                                    cx.emit(FontDialogEvent::Cancel);
                                }),
                            ))
                            .child(md3::filled_button("font-apply", "应用设置", p).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.emit_apply(cx);
                                }),
                            )),
                    ),
            )
    }
}
