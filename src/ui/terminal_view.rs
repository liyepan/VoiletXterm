//! Custom terminal view: draws the alacritty grid on an NSH canvas, takes
//! typing and IME through a hidden NSH input (as nsh-base's Terminal does),
//! and binds non-text keys while that input has focus.
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use nsh_core::canvas::CanvasTextBaseline;
use nsh_core::prelude::*;
use nsh_base::input;

use crate::controller::{MouseButton, PaneController};
use crate::term::{CursorKind, Mods};

pub const FONT_FAMILY: &str = "JetBrains Mono NL";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppShortcut {
    Copy,
    Paste,
    Search,
    Split,
    ZoomIn,
    ZoomOut,
    ZoomReset,
}

pub type ShortcutHandler = Rc<dyn Fn(AppShortcut)>;
pub type CopyHandler = Rc<dyn Fn(String)>;

#[derive(Clone)]
pub struct TerminalViewProps {
    pub pane: Arc<PaneController>,
    /// Font size in points (zoom changes it).
    pub font_size: Signal<f32>,
    /// Bumped by the app to move keyboard focus into this pane.
    pub focus_token: Signal<u64>,
    /// Whether this pane is the active pane (draws the active cursor).
    pub active: Signal<bool>,
    pub on_shortcut: ShortcutHandler,
    pub on_activate: Rc<dyn Fn()>,
    /// Called with text that should go to the clipboard (auto-copy on select).
    pub on_auto_copy: CopyHandler,
    /// Revision signal bumped by a poll timer so the canvas redraws.
    pub tick: Signal<u64>,
}

/// Tracks the hidden input's text so only newly typed text is sent.
#[derive(Default)]
struct SinkText {
    sent: String,
    composing: bool,
    pending: Option<String>,
}

impl SinkText {
    fn changed(&mut self, text: &str) -> String {
        if self.composing {
            self.pending = Some(text.to_owned());
            return String::new();
        }
        self.commit(text)
    }

    fn composed(&mut self, composing: bool) -> String {
        self.composing = composing;
        if composing {
            return String::new();
        }
        match self.pending.take() {
            Some(text) => self.commit(&text),
            None => String::new(),
        }
    }

    fn commit(&mut self, text: &str) -> String {
        if text.len() < self.sent.len() && self.sent.starts_with(text) {
            let removed = self.sent[text.len()..].chars().count();
            text.clone_into(&mut self.sent);
            return "\x7f".repeat(removed);
        }
        let shared: usize = self.sent.chars().zip(text.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum();
        let typed = text[shared..].to_owned();
        text.clone_into(&mut self.sent);
        typed
    }
}

/// Whether a terminal's hidden input holds the keyboard focus.
pub static TERMINAL_FOCUSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Ctrl+Q presses taken by the platform hook before NSH could drop them.
pub static CTRL_Q_PENDING: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn mods_of(m: &nsh_core::keymap::Modifiers) -> Mods {
    Mods { shift: m.shift, alt: m.alt, ctrl: m.ctrl }
}

fn color(c: u32) -> nsh_core::Rgba {
    rgb(c)
}

fn cell_metrics(font_size: f32) -> (f32, f32) {
    let font = format!("{font_size}px \"{FONT_FAMILY}\", monospace");
    let w = measure_text(&font, "M").0;
    let w = if w > 1.0 { w } else { font_size * 0.6 };
    (w, (font_size * 1.35).round())
}

const PAD: f32 = 8.0;

/// All non-text keys bound while the hidden input has focus.
fn bound_keys() -> Vec<(String, String, Mods)> {
    let mut out: Vec<(String, String, Mods)> = Vec::new();
    let none = Mods::default();
    for (k, name) in [
        ("enter", "Enter"),
        ("backspace", "Backspace"),
        ("tab", "Tab"),
        ("escape", "Escape"),
        ("up", "ArrowUp"),
        ("down", "ArrowDown"),
        ("right", "ArrowRight"),
        ("left", "ArrowLeft"),
        ("home", "Home"),
        ("end", "End"),
        ("insert", "Insert"),
        ("delete", "Delete"),
        ("pageup", "PageUp"),
        ("pagedown", "PageDown"),
    ] {
        out.push((k.to_string(), name.to_string(), none));
    }
    for i in (1..=12).filter(|i| *i != 11) {
        out.push((format!("f{i}"), format!("F{i}"), none));
    }
    let combos: [(&str, Mods); 7] = [
        ("shift+", Mods { shift: true, ..none }),
        ("alt+", Mods { alt: true, ..none }),
        ("shift+alt+", Mods { shift: true, alt: true, ..none }),
        ("ctrl+", Mods { ctrl: true, ..none }),
        ("ctrl+shift+", Mods { ctrl: true, shift: true, ..none }),
        ("ctrl+alt+", Mods { ctrl: true, alt: true, ..none }),
        ("ctrl+shift+alt+", Mods { ctrl: true, shift: true, alt: true, ..none }),
    ];
    for (prefix, m) in combos {
        for (k, name) in [
            ("up", "ArrowUp"),
            ("down", "ArrowDown"),
            ("right", "ArrowRight"),
            ("left", "ArrowLeft"),
            ("home", "Home"),
            ("end", "End"),
            ("insert", "Insert"),
            ("delete", "Delete"),
            ("pageup", "PageUp"),
            ("pagedown", "PageDown"),
            ("enter", "Enter"),
            ("backspace", "Backspace"),
            ("tab", "Tab"),
        ] {
            // Ctrl+Shift+* app shortcuts are bound separately.
            if m.ctrl && m.shift && matches!(k, "c" | "v") {
                continue;
            }
            out.push((format!("{prefix}{k}"), name.to_string(), m));
        }
        for i in (1..=12).filter(|i| *i != 11 && !(*i == 4 && prefix.starts_with("alt"))) {
            out.push((format!("{prefix}f{i}"), format!("F{i}"), m));
        }
    }
    // Ctrl+letter and Alt+letter / Alt+symbol.
    for c in 'a'..='z' {
        if c != 'q' { out.push((format!("ctrl+{c}"), c.to_string(), Mods { ctrl: true, ..none })); }
        out.push((format!("ctrl+alt+{c}"), c.to_string(), Mods { ctrl: true, alt: true, ..none }));
        out.push((format!("alt+{c}"), c.to_string(), Mods { alt: true, ..none }));
        out.push((format!("ctrl+shift+alt+{c}"), c.to_string(), Mods { ctrl: true, shift: true, alt: true, ..none }));
    }
    for c in ["[", "]", "\\", "/", "-", " ", "2"] {
        let key = if c == " " { "space".to_string() } else { c.to_string() };
        out.push((format!("ctrl+{key}"), c.to_string(), Mods { ctrl: true, ..none }));
    }
    out
}

pub fn terminal_view(props: TerminalViewProps) -> impl IntoElement {
    let sink = element_ref();
    let sink_text = Rc::new(RefCell::new(SinkText::default()));
    let focused = signal(false);
    let area = signal((0.0f32, 0.0f32));
    let metrics = signal((8.0f32, 18.0f32));
    let pressed_mods = Rc::new(RefCell::new(Mods::default()));
    // Middle/right button currently held (NSH has no aux press-down event,
    // so the press is seen on the first move with the button held, or
    // synthesized on release for a click without movement).
    let aux_down: Rc<RefCell<Option<MouseButton>>> = Rc::new(RefCell::new(None));

    // Poll the pane for output and keep the canvas fresh.
    {
        let pane = props.pane.clone();
        let tick = props.tick;
        set_interval(Duration::from_millis(16), move || {
            let before = pane.revision();
            let copies = pane.poll(); let had_copies = !copies.is_empty();
            for c in copies {
                let _ = set_clipboard_text(c);
            }
            let after = pane.revision();
            if before != after || had_copies {
                tick.update(|t| *t += 1);
            }
        });
    }

    // Focus when asked.
    {
        let token = props.focus_token;
        let sink = sink.clone();
        effect(move || {
            token.get();
            sink.focus();
        });
    }

    // Key bindings while focused.
    {
        let pane = props.pane.clone();
        let on_shortcut = props.on_shortcut.clone();
        let tick = props.tick;
        effect(move || {
            if !focused.get() {
                return;
            }
            let opts = KeyOptions { when: nsh_core::keymap::When::Always, repeat: true, for_focus: true, ..Default::default() };
            for (keys, name, m) in bound_keys() {
                let pane = pane.clone();
                on_key_with(&keys, opts, move |_| {
                    pane.poll();
                    pane.key(&name, m);
                    tick.update(|t| *t += 1);
                });
            }
            for (keys, action) in [
                ("ctrl+shift+c", AppShortcut::Copy),
                ("ctrl+shift+v", AppShortcut::Paste),
                ("ctrl+shift+f", AppShortcut::Search),
                ("ctrl+shift+d", AppShortcut::Split),
                ("ctrl+=", AppShortcut::ZoomIn),
                ("ctrl+shift+=", AppShortcut::ZoomIn),
                ("ctrl+plus", AppShortcut::ZoomIn),
                ("ctrl+-", AppShortcut::ZoomOut),
                ("ctrl+0", AppShortcut::ZoomReset),
            ] {
                let h = on_shortcut.clone();
                on_key_with(keys, opts, move |_| h(action));
            }
        });
    }

    let font_size = props.font_size;
    let tick = props.tick;
    let pane_draw = props.pane.clone();
    let active = props.active;
    let draw = move || {
        tick.get();
        let fs = font_size.get();
        let (cw, lh) = cell_metrics(fs);
        let frame = pane_draw.frame();
        let palette = pane_draw.palette_colors();
        let mut p = Painter::new().fill_color(color(palette.0)).fill_rect(0.0, 0.0, 100000.0, 100000.0);
        // backgrounds
        for (r, line) in frame.lines.iter().enumerate() {
            let y = PAD + r as f32 * lh;
            for cell in line {
                if let Some(bg) = cell.bg {
                    let w = cw * if cell.wide { 2.0 } else { 1.0 };
                    p = p.fill_color(color(bg)).fill_rect(PAD + cell.col as f32 * cw, y, w + 0.5, lh + 0.5);
                }
            }
        }
        // cursor (under text if block, drawn as block behind)
        let show_cursor = frame.cursor != CursorKind::Hidden && frame.cursor_row < frame.rows;
        let is_active = active.get() && focused.get();
        if show_cursor && frame.cursor == CursorKind::Block && is_active {
            p = p
                .fill_color(color(palette.1))
                .fill_rect(PAD + frame.cursor_col as f32 * cw, PAD + frame.cursor_row as f32 * lh, cw, lh);
        }
        // glyphs
        p = p.text_baseline(CanvasTextBaseline::Middle);
        for (r, line) in frame.lines.iter().enumerate() {
            let y = PAD + r as f32 * lh + lh / 2.0;
            for cell in line {
                if cell.text.trim().is_empty() {
                    continue;
                }
                let weight = if cell.bold { "bold " } else { "" };
                let style = if cell.italic { "italic " } else { "" };
                let mut fg = cell.fg;
                if show_cursor && frame.cursor == CursorKind::Block && is_active && r == frame.cursor_row && cell.col == frame.cursor_col {
                    fg = palette.0;
                }
                p = p
                    .font(&format!("{style}{weight}{fs}px \"{FONT_FAMILY}\", monospace"))
                    .fill_color(color(fg))
                    .fill_text(&cell.text, PAD + cell.col as f32 * cw, y);
                if cell.underline {
                    p = p.fill_color(color(fg)).fill_rect(PAD + cell.col as f32 * cw, y + lh / 2.0 - 2.0, cw * if cell.wide { 2.0 } else { 1.0 }, 1.0);
                }
                if cell.strikeout {
                    p = p.fill_color(color(fg)).fill_rect(PAD + cell.col as f32 * cw, y, cw * if cell.wide { 2.0 } else { 1.0 }, 1.0);
                }
            }
        }
        if show_cursor && !(frame.cursor == CursorKind::Block && is_active) {
            let x = PAD + frame.cursor_col as f32 * cw;
            let y = PAD + frame.cursor_row as f32 * lh;
            p = match frame.cursor {
                CursorKind::Underline => p.fill_color(color(palette.1)).fill_rect(x, y + lh - 2.0, cw, 2.0),
                CursorKind::Beam => p.fill_color(color(palette.1)).fill_rect(x, y, 2.0, lh),
                _ => p.stroke_color(color(palette.1)).line_width(1.0).stroke_rect(bounds(point(px(x + 0.5), px(y + 0.5)), size(px(cw - 1.0), px(lh - 1.0)))),
            };
        }
        p
    };

    // Resize grid to layout.
    let pane_layout = props.pane.clone();
    let on_layout = move |b: &Bounds<Points>| {
        let (w, h) = (b.size.width.0, b.size.height.0);
        area.set((w, h));
        let fs = font_size.get_untracked();
        let (cw, lh) = cell_metrics(fs);
        metrics.set((cw, lh));
        if w > PAD * 2.0 + cw && h > PAD * 2.0 + lh {
            let cols = ((w - PAD * 2.0) / cw).floor() as u16;
            let rows = ((h - PAD * 2.0) / lh).floor() as u16;
            pane_layout.resize(cols, rows);
        }
    };
    // React to font size changes.
    {
        let pane = props.pane.clone();
        effect(move || {
            let fs = font_size.get();
            let (cw, lh) = cell_metrics(fs);
            metrics.set((cw, lh));
            let (w, h) = area.get_untracked();
            if w > PAD * 2.0 + cw && h > PAD * 2.0 + lh {
                pane.resize(((w - PAD * 2.0) / cw).floor() as u16, ((h - PAD * 2.0) / lh).floor() as u16);
            }
            tick.update(|t| *t += 1);
        });
    }

    let pane_down = props.pane.clone();
    let pane_move = props.pane.clone();
    let pane_up = props.pane.clone();
    let pane_wheel = props.pane.clone();
    let zoom = props.on_shortcut.clone();
    let activate_down = props.on_activate.clone();
    let auto_copy = props.on_auto_copy.clone();
    let sink_down = sink.clone();
    let mods_down = pressed_mods.clone();
    let aux_down_move = aux_down.clone();
    let aux_down_up = aux_down.clone();
    let mods_move = pressed_mods.clone();
    let mods_up = pressed_mods.clone();

    let sink_change = props.pane.clone();
    let sink_compose = props.pane.clone();
    let sink_paste = props.pane.clone();
    let sink_submit = props.pane.clone();
    let st_change = sink_text.clone();
    let st_compose = sink_text.clone();
    let tick_input = props.tick;

    let hidden_input = input()
        .element_ref(&sink)
        .absolute()
        .left(px(PAD))
        .top(px(PAD))
        .w(px(1.0))
        .h(px(18.0))
        .pointer_events(PointerEvents::None)
        .p_0()
        .border(px(0.0))
        .bg(AdaptiveColor::TRANSPARENT)
        .text_color(AdaptiveColor::TRANSPARENT)
        .opacity(0.02)
        .caret(false)
        .auto_correct(false)
        .auto_capitalize(AutoCapitalize::None)
        .paste_behavior(PasteBehavior::Report)
        .submit_behavior(SubmitBehavior::Submit)
        .value(String::new())
        .label("终端")
        .on_change(move |text: &str| {
            let typed = st_change.borrow_mut().changed(text);
            if !typed.is_empty() {
                sink_change.send_text(&typed);
                tick_input.update(|t| *t += 1);
            }
        })
        .on_composition_change(move |c: &Composition| {
            let typed = st_compose.borrow_mut().composed(c.composing);
            if !typed.is_empty() {
                sink_compose.send_text(&typed);
            }
        })
        .on_paste(move |p: &PasteEvent| {
            sink_paste.paste(&p.text);
        })
        .on_submit(move |_: &str| {
            sink_submit.key("Enter", Mods::default());
        })
        .on_focus(move || {
            focused.set(true);
            crate::ui::terminal_view::TERMINAL_FOCUSED.store(true, std::sync::atomic::Ordering::Relaxed);
        })
        .on_blur(move || {
            focused.set(false);
            crate::ui::terminal_view::TERMINAL_FOCUSED.store(false, std::sync::atomic::Ordering::Relaxed);
        });

    let pane_keys = props.pane.clone();
    let tick_keys = props.tick;
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .overflow_hidden()
        .relative()
        .capture_keys(nsh_core::keyboard::KeyCapture::Keys(
            ["ctrl+q", "f11"].iter().map(|k| nsh_core::keymap::Keystroke::parse_with(k, false).unwrap()).collect::<Vec<_>>().into(),
        ))
        .on_key_down(move |e: &nsh_core::KeyEvent| {
            let k = e.key.to_lowercase();
            let m = e.modifiers;
            #[cfg(not(target_os = "linux"))]
            if m.ctrl && !m.alt && !m.shift && k == "q" {
                pane_keys.poll();
                pane_keys.key("q", Mods { ctrl: true, ..Mods::default() });
                tick_keys.update(|t| *t += 1);
                return;
            }
            if k == "f11" && !m.ctrl && !m.alt && !m.shift {
                pane_keys.poll();
                pane_keys.key("F11", Mods::default());
                tick_keys.update(|t| *t += 1);
            }
        })
        .on_layout(on_layout)
        .on_press_down(move |e: &PressEvent| {
            activate_down();
            sink_down.focus();
            let m = mods_of(&e.modifiers);
            *mods_down.borrow_mut() = m;
            let (cw, lh) = metrics.get_untracked();
            pane_down.mouse_down(e.position.x.0 - PAD, e.position.y.0 - PAD, cw, lh, MouseButton::Left, m);
            tick.update(|t| *t += 1);
        })
        .on_mouse_move(move |e: &MouseEvent| {
            let aux = match e.pressed_button {
                Some(nsh_core::prelude::MouseButton::Middle) => Some(MouseButton::Middle),
                Some(nsh_core::prelude::MouseButton::Right) => Some(MouseButton::Right),
                _ => None,
            };
            if let Some(btn) = aux {
                let (cw, lh) = metrics.get_untracked();
                let m = mods_of(&e.modifiers);
                if aux_down_move.borrow().is_none() {
                    *aux_down_move.borrow_mut() = Some(btn);
                    *mods_move.borrow_mut() = m;
                    pane_move.mouse_down(e.position.x.0 - PAD, e.position.y.0 - PAD, cw, lh, btn, m);
                }
                pane_move.mouse_move(e.position.x.0 - PAD, e.position.y.0 - PAD, cw, lh, m);
                tick.update(|t| *t += 1);
            } else if e.pressed_button.is_some() {
                let (cw, lh) = metrics.get_untracked();
                let m = *mods_move.borrow();
                pane_move.mouse_move(e.position.x.0 - PAD, e.position.y.0 - PAD, cw, lh, m);
                tick.update(|t| *t += 1);
            } else if pane_move.mouse_reporting() {
                let (cw, lh) = metrics.get_untracked();
                pane_move.mouse_move(e.position.x.0 - PAD, e.position.y.0 - PAD, cw, lh, mods_of(&e.modifiers));
            }
        })
        .on_mouse_up(move |e: &MouseEvent| {
            let (cw, lh) = metrics.get_untracked();
            let m = *mods_up.borrow();
            let button = match e.button {
                Some(nsh_core::prelude::MouseButton::Middle) => MouseButton::Middle,
                Some(nsh_core::prelude::MouseButton::Right) => MouseButton::Right,
                _ => MouseButton::Left,
            };
            if button != MouseButton::Left {
                let m = mods_of(&e.modifiers);
                let seen = aux_down_up.borrow_mut().take();
                if seen.is_none() {
                    // Click without movement: report the press now.
                    pane_up.mouse_down(e.position.x.0 - PAD, e.position.y.0 - PAD, cw, lh, button, m);
                }
                let reporting = pane_up.mouse_reporting() && !m.shift;
                pane_up.mouse_up(e.position.x.0 - PAD, e.position.y.0 - PAD, cw, lh, button, m);
                if !reporting && button == MouseButton::Middle {
                    // Middle click pastes the clipboard, as in most terminals.
                    let pane = pane_up.clone();
                    spawn(async move {
                        let text = clipboard_text().await;
                        if !text.is_empty() {
                            pane.paste(&text);
                        }
                    });
                }
                tick.update(|t| *t += 1);
                return;
            }
            if let Some(text) = pane_up.mouse_up(e.position.x.0 - PAD, e.position.y.0 - PAD, cw, lh, button, m) {
                auto_copy(text);
            }
            tick.update(|t| *t += 1);
        })
        .on_wheel(move |e: &WheelEvent| {
            let lines = match e.delta {
                WheelDelta::Lines(p) => p.y,
                WheelDelta::Points(p) => p.y.0 / 20.0,
            };
            let m = mods_of(&e.modifiers);
            if m.ctrl {
                zoom(if lines > 0.0 { AppShortcut::ZoomIn } else if lines < 0.0 { AppShortcut::ZoomOut } else { return });
                return;
            }
            let (cw, lh) = metrics.get_untracked();
            pane_wheel.wheel(lines, e.position.x.0 - PAD, e.position.y.0 - PAD, cw, lh, m);
            tick.update(|t| *t += 1);
        })
        .child(canvas(draw).absolute().top_0().left_0().right_0().bottom_0())
        .child(hidden_input)
}
