use crate::ui::theme::UiPalette;
use gpui::{
    div, prelude::*, px, Bounds, ClipboardItem, Context, ElementInputHandler, EntityInputHandler,
    EventEmitter, FocusHandle, Focusable, KeyDownEvent, MouseButton, MouseDownEvent, Pixels, Point,
    SharedString, UTF16Selection, Window,
};
use std::ops::Range;

#[derive(Debug, Clone)]
pub enum TextInputEvent {
    Changed(String),
    Submit,
    Escape,
}

pub struct TextInput {
    focus_handle: FocusHandle,
    value: String,
    cursor: usize,
    marked_range: Option<Range<usize>>,
    placeholder: SharedString,
    password: bool,
    palette: UiPalette,
}

impl EventEmitter<TextInputEvent> for TextInput {}

impl Focusable for TextInput {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl TextInput {
    pub fn new(
        placeholder: impl Into<SharedString>,
        initial: impl Into<String>,
        password: bool,
        palette: UiPalette,
        cx: &mut Context<Self>,
    ) -> Self {
        let value = initial.into();
        let cursor = value.len();
        Self {
            focus_handle: cx.focus_handle(),
            value,
            cursor,
            marked_range: None,
            placeholder: placeholder.into(),
            password,
            palette,
        }
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn set_value(&mut self, value: impl Into<String>, cx: &mut Context<Self>) {
        self.value = value.into();
        self.cursor = self.value.len();
        self.marked_range = None;
        cx.notify();
    }

    pub fn set_palette(&mut self, palette: UiPalette, cx: &mut Context<Self>) {
        self.palette = palette;
        cx.notify();
    }

    fn utf16_to_utf8(&self, utf16_offset: usize) -> usize {
        let mut u16_count = 0;
        for (idx, ch) in self.value.char_indices() {
            if u16_count >= utf16_offset {
                return idx;
            }
            u16_count += ch.len_utf16();
        }
        self.value.len()
    }

    fn utf8_to_utf16(&self, utf8_offset: usize) -> usize {
        self.value[..utf8_offset.min(self.value.len())]
            .chars()
            .map(|c| c.len_utf16())
            .sum()
    }

    fn prev_char_boundary(&self, idx: usize) -> usize {
        self.value[..idx.min(self.value.len())]
            .char_indices()
            .next_back()
            .map(|(i, _)| i)
            .unwrap_or(0)
    }

    fn next_char_boundary(&self, idx: usize) -> usize {
        let idx = idx.min(self.value.len());
        self.value[idx..]
            .chars()
            .next()
            .map(|c| idx + c.len_utf8())
            .unwrap_or(self.value.len())
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let ctrl = ks.modifiers.control || ks.modifiers.platform;
        match ks.key.as_str() {
            "enter" => {
                cx.emit(TextInputEvent::Submit);
                cx.stop_propagation();
            }
            "escape" => {
                cx.emit(TextInputEvent::Escape);
                cx.stop_propagation();
            }
            "backspace" => {
                if self.cursor > 0 {
                    let prev = self.prev_char_boundary(self.cursor);
                    self.value.replace_range(prev..self.cursor, "");
                    self.cursor = prev;
                    cx.emit(TextInputEvent::Changed(self.value.clone()));
                    cx.notify();
                }
                cx.stop_propagation();
            }
            "delete" => {
                if self.cursor < self.value.len() {
                    let next = self.next_char_boundary(self.cursor);
                    self.value.replace_range(self.cursor..next, "");
                    cx.emit(TextInputEvent::Changed(self.value.clone()));
                    cx.notify();
                }
                cx.stop_propagation();
            }
            "left" => {
                self.cursor = self.prev_char_boundary(self.cursor);
                cx.notify();
                cx.stop_propagation();
            }
            "right" => {
                self.cursor = self.next_char_boundary(self.cursor);
                cx.notify();
                cx.stop_propagation();
            }
            "home" => {
                self.cursor = 0;
                cx.notify();
                cx.stop_propagation();
            }
            "end" => {
                self.cursor = self.value.len();
                cx.notify();
                cx.stop_propagation();
            }
            "a" if ctrl => {
                self.cursor = self.value.len();
                cx.notify();
                cx.stop_propagation();
            }
            "v" if ctrl => {
                if let Some(item) = cx.read_from_clipboard() {
                    if let Some(text) = item.text() {
                        let clean = text.replace(['\r', '\n'], "");
                        self.value.insert_str(self.cursor, &clean);
                        self.cursor += clean.len();
                        cx.emit(TextInputEvent::Changed(self.value.clone()));
                        cx.notify();
                    }
                }
                cx.stop_propagation();
            }
            "c" if ctrl => {
                if !self.password {
                    cx.write_to_clipboard(ClipboardItem::new_string(self.value.clone()));
                }
                cx.stop_propagation();
            }
            "u" if ctrl => {
                self.value.drain(..self.cursor);
                self.cursor = 0;
                cx.emit(TextInputEvent::Changed(self.value.clone()));
                cx.notify();
                cx.stop_propagation();
            }
            _ => {
                if !ctrl && !ks.modifiers.alt {
                    if let Some(ch) = &ks.key_char {
                        if !ch.is_empty() && !ch.chars().all(|c| c.is_control()) {
                            self.value.insert_str(self.cursor, ch);
                            self.cursor += ch.len();
                            cx.emit(TextInputEvent::Changed(self.value.clone()));
                            cx.notify();
                            cx.stop_propagation();
                        }
                    }
                }
            }
        }
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let start = self.utf16_to_utf8(range.start);
        let end = self.utf16_to_utf8(range.end);
        *adjusted_range = Some(self.utf8_to_utf16(start)..self.utf8_to_utf16(end));
        Some(self.value[start..end].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let pos = self.utf8_to_utf16(self.cursor);
        Some(UTF16Selection {
            range: pos..pos,
            reversed: false,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.marked_range
            .as_ref()
            .map(|r| self.utf8_to_utf16(r.start)..self.utf8_to_utf16(r.end))
    }

    fn unmark_text(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        self.marked_range = None;
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let r = range
            .map(|r| self.utf16_to_utf8(r.start)..self.utf16_to_utf8(r.end))
            .or_else(|| self.marked_range.take())
            .unwrap_or(self.cursor..self.cursor);
        let clean = text.replace(['\r', '\n'], "");
        self.value.replace_range(r.clone(), &clean);
        self.cursor = r.start + clean.len();
        self.marked_range = None;
        cx.emit(TextInputEvent::Changed(self.value.clone()));
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new_text: &str,
        _new_selected_range: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let r = range
            .map(|r| self.utf16_to_utf8(r.start)..self.utf16_to_utf8(r.end))
            .or_else(|| self.marked_range.take())
            .unwrap_or(self.cursor..self.cursor);
        self.value.replace_range(r.clone(), new_text);
        self.cursor = r.start + new_text.len();
        if !new_text.is_empty() {
            self.marked_range = Some(r.start..self.cursor);
        } else {
            self.marked_range = None;
        }
        cx.emit(TextInputEvent::Changed(self.value.clone()));
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(element_bounds)
    }

    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.utf8_to_utf16(self.cursor))
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus_handle.is_focused(window);
        let p = self.palette;

        let (before_cursor, after_cursor) = if self.password {
            let chars_before = self.value[..self.cursor.min(self.value.len())].chars().count();
            let total = self.value.chars().count();
            ("•".repeat(chars_before), "•".repeat(total.saturating_sub(chars_before)))
        } else {
            let c = self.cursor.min(self.value.len());
            (self.value[..c].to_string(), self.value[c..].to_string())
        };

        let focus_for_click = self.focus_handle.clone();
        let entity_for_ime = cx.entity().clone();

        div()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(MouseButton::Left, move |_ev: &MouseDownEvent, window, cx| {
                window.focus(&focus_for_click, cx);
                cx.stop_propagation();
            })
            .h(px(36.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .rounded(px(10.0))
            .bg(p.surface_container_lowest)
            .when(focused, |el| el.border_2().border_color(p.primary))
            .when(!focused, |el| el.border_1().border_color(p.outline_variant))
            .hover(move |s| {
                if focused {
                    s
                } else {
                    s.border_color(p.outline)
                }
            })
            .text_size(px(13.0))
            .overflow_hidden()
            .cursor_text()
            .child(
                gpui::canvas(
                    move |bounds, window, cx| {
                        window.handle_input(
                            &entity_for_ime.read(cx).focus_handle,
                            ElementInputHandler::new(bounds, entity_for_ime.clone()),
                            cx,
                        );
                    },
                    |_bounds, _, _window, _cx| {},
                )
                .absolute()
                .inset_0(),
            )
            .child(if self.value.is_empty() && !focused {
                div()
                    .text_color(p.on_surface_muted)
                    .child(self.placeholder.clone())
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .items_center()
                    .text_color(p.on_surface)
                    .child(before_cursor)
                    .when(focused, |el| {
                        el.child(div().w(px(2.0)).h(px(17.0)).rounded_full().bg(p.primary))
                    })
                    .child(after_cursor)
                    .into_any_element()
            })
    }
}
