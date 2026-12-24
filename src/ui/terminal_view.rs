use crate::session::{connect, Transport, TransportEvent};
use crate::storage::credentials::CredentialStore;
use crate::storage::sessions::SessionSpec;
use crate::term::engine::{normalize_range, GridPos, SearchMatch, TerminalEngine};
use crate::term::palette::{
    rgb_to_hsla, term_bg, term_cursor, TERM_BG_RGB, TERM_SEARCH_ACTIVE_RGBA,
    TERM_SEARCH_MATCH_RGBA, TERM_SELECTION_RGBA,
};
use crate::ui::text_input::{TextInput, TextInputEvent};
use crate::ui::theme::UiPalette;
use alacritty_terminal::vte::ansi::CursorShape;
use gpui::{
    canvas, div, fill, point, prelude::*, px, rgba, size, Bounds, ClipboardItem, Context,
    ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable, Font,
    FontStyle, FontWeight, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, Point, ScrollDelta, ScrollEvent, SharedString, StrikethroughStyle, TextAlign,
    TextRun, UTF16Selection, UnderlineStyle, Window,
};
use parking_lot::Mutex;
use std::ops::Range;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub enum TerminalViewEvent {
    TitleChanged(String),
    ConnectionStateChanged(bool),
    FontSizeDelta(f32),
    Focused,
}

#[derive(Debug, Clone, Copy)]
struct CellMetrics {
    cell_w: f32,
    cell_h: f32,
    origin_x: f32,
    origin_y: f32,
}

impl Default for CellMetrics {
    fn default() -> Self {
        Self {
            cell_w: 8.4,
            cell_h: 18.0,
            origin_x: 0.0,
            origin_y: 0.0,
        }
    }
}

pub struct TerminalView {
    focus_handle: FocusHandle,
    spec: SessionSpec,
    engine: Arc<Mutex<TerminalEngine>>,
    transport: Option<Arc<Box<dyn Transport>>>,
    connected: bool,
    disconnect_reason: Option<String>,
    title: String,
    font_family: SharedString,
    font_size: f32,
    auto_copy: bool,
    palette: UiPalette,
    metrics: Arc<Mutex<CellMetrics>>,
    selection: Option<(GridPos, GridPos)>,
    selecting: bool,
    ime_preedit: String,
    search_open: bool,
    search_input: Entity<TextInput>,
    search_matches: Vec<SearchMatch>,
    search_index: usize,
    scrollback_lines: usize,
}

impl EventEmitter<TerminalViewEvent> for TerminalView {}

impl Focusable for TerminalView {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl TerminalView {
    pub fn new(
        spec: SessionSpec,
        font_family: String,
        font_size: f32,
        auto_copy: bool,
        scrollback_lines: usize,
        palette: UiPalette,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let search_input = cx.new(|cx| TextInput::new("搜索终端内容...", "", false, palette, cx));
        cx.subscribe(&search_input, |this, _input, ev, cx| match ev {
            TextInputEvent::Changed(q) => {
                this.run_search(q, cx);
            }
            TextInputEvent::Submit => {
                this.next_match(cx);
            }
            TextInputEvent::Escape => {
                this.search_open = false;
                this.search_matches.clear();
                cx.notify();
            }
        })
        .detach();

        let title = spec.display_name();
        let mut view = Self {
            focus_handle,
            spec,
            engine: Arc::new(Mutex::new(TerminalEngine::new(100, 30, scrollback_lines))),
            transport: None,
            connected: false,
            disconnect_reason: None,
            title,
            font_family: font_family.into(),
            font_size,
            auto_copy,
            palette,
            metrics: Arc::new(Mutex::new(CellMetrics::default())),
            selection: None,
            selecting: false,
            ime_preedit: String::new(),
            search_open: false,
            search_input,
            search_matches: Vec::new(),
            search_index: 0,
            scrollback_lines,
        };
        view.start_connection(cx);
        view
    }

    #[allow(dead_code)]
    pub fn title(&self) -> &str {
        &self.title
    }

    #[allow(dead_code)]
    pub fn is_connected(&self) -> bool {
        self.connected
    }

    #[allow(dead_code)]
    pub fn spec(&self) -> &SessionSpec {
        &self.spec
    }

    pub fn set_appearance(
        &mut self,
        font_family: String,
        font_size: f32,
        auto_copy: bool,
        palette: UiPalette,
        cx: &mut Context<Self>,
    ) {
        self.font_family = font_family.into();
        self.font_size = font_size;
        self.auto_copy = auto_copy;
        self.palette = palette;
        self.search_input.update(cx, |inp, cx| inp.set_palette(palette, cx));
        cx.notify();
    }

    pub fn toggle_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_open = !self.search_open;
        if self.search_open {
            let fh = self.search_input.read(cx).focus_handle(cx);
            window.focus(&fh, cx);
        } else {
            self.search_matches.clear();
            window.focus(&self.focus_handle, cx);
        }
        cx.notify();
    }

    pub fn copy_selection(&self, cx: &mut Context<Self>) {
        if let Some((a, b)) = self.selection {
            let text = self.engine.lock().extract_text(a, b);
            if !text.is_empty() {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
        }
    }

    pub fn paste_clipboard(&mut self, cx: &mut Context<Self>) {
        if let Some(item) = cx.read_from_clipboard() {
            if let Some(text) = item.text() {
                self.send_text(&text);
            }
        }
    }

    pub fn close_transport(&mut self) {
        if let Some(t) = self.transport.take() {
            t.close();
        }
        self.connected = false;
    }

    pub fn start_connection(&mut self, cx: &mut Context<Self>) {
        self.close_transport();
        self.disconnect_reason = None;
        self.selection = None;

        // Hydrate saved password from credential store if needed
        let mut launch_spec = self.spec.clone();
        if launch_spec.password.is_empty() && launch_spec.save_password {
            if let Some(pw) = CredentialStore::load(&launch_spec.credential_key()) {
                launch_spec.password = pw;
            }
        }

        let (cols, rows) = {
            let eng = self.engine.lock();
            (eng.cols() as u16, eng.rows() as u16)
        };

        let (tx, rx) = smol::channel::unbounded::<TransportEvent>();
        match connect(&launch_spec, cols, rows, tx) {
            Ok(transport) => {
                self.transport = Some(Arc::new(transport));
                self.connected = true;
                cx.emit(TerminalViewEvent::ConnectionStateChanged(true));
                cx.notify();

                cx.spawn(async move |weak, cx| {
                    while let Ok(ev) = rx.recv().await {
                        let keep_going = weak
                            .update(cx, |this, cx| match ev {
                                TransportEvent::Data(bytes) => {
                                    let (replies, new_title) = {
                                        let mut eng = this.engine.lock();
                                        let replies = eng.feed(&bytes);
                                        let title = eng.title();
                                        (replies, title)
                                    };
                                    if let Some(tr) = &this.transport {
                                        for r in replies {
                                            let _ = tr.write(&r);
                                        }
                                    }
                                    if let Some(t) = new_title {
                                        if !t.is_empty() && t != this.title {
                                            this.title = t.clone();
                                            cx.emit(TerminalViewEvent::TitleChanged(t));
                                        }
                                    }
                                    cx.notify();
                                    true
                                }
                                TransportEvent::Closed(reason) => {
                                    this.connected = false;
                                    this.transport = None;
                                    this.disconnect_reason = Some(reason.clone());
                                    let banner = format!(
                                        "\r\n\x1b[90m--- {reason}（按 r 重新连接）---\x1b[0m\r\n"
                                    );
                                    this.engine.lock().feed(banner.as_bytes());
                                    cx.emit(TerminalViewEvent::ConnectionStateChanged(false));
                                    cx.notify();
                                    false
                                }
                            })
                            .unwrap_or(false);
                        if !keep_going {
                            break;
                        }
                    }
                })
                .detach();
            }
            Err(err) => {
                self.connected = false;
                let msg = format!("{err:#}");
                self.disconnect_reason = Some(msg.clone());
                let banner = format!("\r\n\x1b[31m连接失败: {msg}\x1b[0m\r\n\x1b[90m按 r 重试连接\x1b[0m\r\n");
                self.engine.lock().feed(banner.as_bytes());
                cx.emit(TerminalViewEvent::ConnectionStateChanged(false));
                cx.notify();
            }
        }
    }

    fn send_bytes(&mut self, bytes: &[u8]) {
        if let Some(tr) = &self.transport {
            self.engine.lock().scroll_to_bottom();
            let _ = tr.write(bytes);
        }
    }

    fn send_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let normalized = text.replace("\r\n", "\r").replace('\n', "\r");
        self.send_bytes(normalized.as_bytes());
    }

    fn run_search(&mut self, query: &str, cx: &mut Context<Self>) {
        self.search_matches = self.engine.lock().search(query);
        self.search_index = self.search_matches.len().saturating_sub(1);
        self.jump_to_current_match();
        cx.notify();
    }

    fn next_match(&mut self, cx: &mut Context<Self>) {
        if self.search_matches.is_empty() {
            return;
        }
        self.search_index = (self.search_index + 1) % self.search_matches.len();
        self.jump_to_current_match();
        cx.notify();
    }

    fn prev_match(&mut self, cx: &mut Context<Self>) {
        if self.search_matches.is_empty() {
            return;
        }
        self.search_index = if self.search_index == 0 {
            self.search_matches.len() - 1
        } else {
            self.search_index - 1
        };
        self.jump_to_current_match();
        cx.notify();
    }

    fn jump_to_current_match(&self) {
        if let Some(m) = self.search_matches.get(self.search_index) {
            self.engine.lock().scroll_to_line(m.line);
        }
    }

    fn point_to_grid(&self, pos: Point<Pixels>) -> GridPos {
        let m = *self.metrics.lock();
        let eng = self.engine.lock();
        let col = (((f32::from(pos.x) - m.origin_x) / m.cell_w).floor().max(0.0) as usize)
            .min(eng.cols().saturating_sub(1));
        let row = (((f32::from(pos.y) - m.origin_y) / m.cell_h).floor().max(0.0) as usize)
            .min(eng.rows().saturating_sub(1));
        GridPos { row, col }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let ctrl = ks.modifiers.control;
        let alt = ks.modifiers.alt;
        let shift = ks.modifiers.shift;

        // Let Ctrl+Shift+* shortcuts bubble up to MainWindow (copy/paste/search/new/close/split)
        if ctrl && shift {
            return;
        }
        // Let Ctrl+Plus / Ctrl+Minus / Ctrl+0 zoom bubble up
        if ctrl && matches!(ks.key.as_str(), "+" | "=" | "-" | "0") {
            return;
        }

        if !self.connected {
            if !ctrl && !alt && ks.key.eq_ignore_ascii_case("r") {
                let (cols, rows) = {
                    let e = self.engine.lock();
                    (e.cols(), e.rows())
                };
                self.engine = Arc::new(Mutex::new(TerminalEngine::new(
                    cols,
                    rows,
                    self.scrollback_lines,
                )));
                self.start_connection(cx);
                cx.stop_propagation();
            }
            return;
        }

        // Scrollback shortcuts: Shift+PageUp / Shift+PageDown
        if shift && ks.key == "pageup" {
            let rows = self.engine.lock().rows() as i32;
            self.engine.lock().scroll_display(rows / 2);
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if shift && ks.key == "pagedown" {
            let rows = self.engine.lock().rows() as i32;
            self.engine.lock().scroll_display(-(rows / 2));
            cx.notify();
            cx.stop_propagation();
            return;
        }

        let bytes = self.engine.lock().encode_key(
            ks.key.as_str(),
            ks.key_char.as_deref(),
            ctrl,
            alt,
            shift,
        );
        if let Some(data) = bytes {
            self.selection = None;
            self.send_bytes(&data);
            cx.notify();
            cx.stop_propagation();
        }
    }

    fn on_mouse_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
        cx.emit(TerminalViewEvent::Focused);
        match ev.button {
            MouseButton::Left => {
                let pos = self.point_to_grid(ev.position);
                if ev.click_count >= 3 {
                    let cols = self.engine.lock().cols().saturating_sub(1);
                    self.selection = Some((
                        GridPos { row: pos.row, col: 0 },
                        GridPos { row: pos.row, col: cols },
                    ));
                    self.selecting = false;
                    if self.auto_copy {
                        self.copy_selection(cx);
                    }
                } else if ev.click_count == 2 {
                    let (a, b) = self.engine.lock().word_bounds_at(pos);
                    self.selection = Some((a, b));
                    self.selecting = false;
                    if self.auto_copy {
                        self.copy_selection(cx);
                    }
                } else {
                    self.selection = Some((pos, pos));
                    self.selecting = true;
                }
                cx.notify();
            }
            MouseButton::Middle => {
                self.paste_clipboard(cx);
            }
            _ => {}
        }
    }

    fn on_mouse_move(&mut self, ev: &MouseMoveEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if self.selecting {
            let pos = self.point_to_grid(ev.position);
            if let Some((start, _)) = self.selection {
                self.selection = Some((start, pos));
                cx.notify();
            }
        }
    }

    fn on_mouse_up(&mut self, ev: &MouseUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if ev.button == MouseButton::Left && self.selecting {
            self.selecting = false;
            if let Some((a, b)) = self.selection {
                if a == b {
                    self.selection = None;
                } else if self.auto_copy {
                    self.copy_selection(cx);
                }
            }
            cx.notify();
        }
    }

    fn on_scroll_wheel(
        &mut self,
        ev: &ScrollEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dy = match ev.delta {
            ScrollDelta::Lines(pt) => pt.y,
            ScrollDelta::Pixels(pt) => f32::from(pt.y) / 18.0,
        };
        if ev.modifiers.control {
            if dy > 0.0 {
                cx.emit(TerminalViewEvent::FontSizeDelta(1.0));
            } else if dy < 0.0 {
                cx.emit(TerminalViewEvent::FontSizeDelta(-1.0));
            }
            return;
        }
        let lines = (dy * 3.0).round() as i32;
        if lines != 0 {
            self.engine.lock().scroll_display(lines);
            cx.notify();
        }
    }
}

impl EntityInputHandler for TerminalView {
    fn text_for_range(
        &mut self,
        _range: Range<usize>,
        _adjusted_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        Some(self.ime_preedit.clone())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let len = self.ime_preedit.encode_utf16().count();
        Some(UTF16Selection {
            range: len..len,
            reversed: false,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        if self.ime_preedit.is_empty() {
            None
        } else {
            Some(0..self.ime_preedit.encode_utf16().count())
        }
    }

    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.ime_preedit.clear();
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        _range: Option<Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ime_preedit.clear();
        if !text.is_empty() {
            self.send_text(text);
        }
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _range: Option<Range<usize>>,
        new_text: &str,
        _new_selected_range: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ime_preedit = new_text.to_string();
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let snap = self.engine.lock().snapshot();
        let m = *self.metrics.lock();
        let x = element_bounds.origin.x + px(snap.cursor_col as f32 * m.cell_w);
        let y = element_bounds.origin.y + px(snap.cursor_row as f32 * m.cell_h);
        Some(Bounds::new(point(x, y), size(px(m.cell_w), px(m.cell_h))))
    }

    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(0)
    }
}

impl Render for TerminalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let engine = Arc::clone(&self.engine);
        let transport = self.transport.clone();
        let metrics_arc = Arc::clone(&self.metrics);
        let font_family = self.font_family.clone();
        let font_size = self.font_size;
        let selection = self.selection.map(|(a, b)| normalize_range(a, b));
        let search_matches = self.search_matches.clone();
        let search_index = self.search_index;
        let ime_preedit = self.ime_preedit.clone();
        let focused = self.focus_handle.is_focused(window);
        let entity_for_ime = cx.entity().clone();
        let p = self.palette;

        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(term_bg())
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::on_mouse_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_scroll(cx.listener(Self::on_scroll_wheel))
            .when(self.search_open, |el| {
                let match_info = if self.search_matches.is_empty() {
                    "0 / 0".to_string()
                } else {
                    format!("{} / {}", self.search_index + 1, self.search_matches.len())
                };
                el.child(
                    div()
                        .absolute()
                        .top(px(8.0))
                        .right(px(12.0))
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(px(8.0))
                        .bg(p.panel_bg)
                        .border_1()
                        .border_color(p.border)
                        .shadow_md()
                        .child(div().w(px(210.0)).child(self.search_input.clone()))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(p.text_secondary)
                                .min_w(px(44.0))
                                .child(match_info),
                        )
                        .child(
                            div()
                                .px(px(6.0))
                                .py(px(3.0))
                                .rounded(px(4.0))
                                .bg(p.panel_hover)
                                .text_size(px(12.0))
                                .text_color(p.text_primary)
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.prev_match(cx);
                                        cx.stop_propagation();
                                    }),
                                )
                                .child("↑"),
                        )
                        .child(
                            div()
                                .px(px(6.0))
                                .py(px(3.0))
                                .rounded(px(4.0))
                                .bg(p.panel_hover)
                                .text_size(px(12.0))
                                .text_color(p.text_primary)
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.next_match(cx);
                                        cx.stop_propagation();
                                    }),
                                )
                                .child("↓"),
                        )
                        .child(
                            div()
                                .px(px(6.0))
                                .py(px(3.0))
                                .rounded(px(4.0))
                                .bg(p.panel_hover)
                                .text_size(px(12.0))
                                .text_color(p.text_primary)
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, window, cx| {
                                        this.search_open = false;
                                        this.search_matches.clear();
                                        window.focus(&this.focus_handle, cx);
                                        cx.notify();
                                        cx.stop_propagation();
                                    }),
                                )
                                .child("✕"),
                        ),
                )
            })
            .child(
                div()
                    .flex_1()
                    .size_full()
                    .p(px(6.0))
                    .child(
                        canvas(
                            move |bounds, window, cx| {
                                window.handle_input(
                                    &entity_for_ime.read(cx).focus_handle,
                                    ElementInputHandler::new(bounds, entity_for_ime.clone()),
                                    cx,
                                );

                                let base_font = Font {
                                    family: font_family.clone(),
                                    features: Default::default(),
                                    fallbacks: None,
                                    weight: FontWeight::NORMAL,
                                    style: FontStyle::Normal,
                                };
                                let run = TextRun {
                                    len: 1,
                                    font: base_font.clone(),
                                    color: rgb_to_hsla(255, 255, 255),
                                    background_color: None,
                                    underline: None,
                                    strikethrough: None,
                                };
                                let shaped_m = window.text_system().shape_line(
                                    SharedString::from("M"),
                                    px(font_size),
                                    &[run],
                                    None,
                                );
                                let cell_w = f32::from(shaped_m.width).max(6.0);
                                let cell_h = (font_size * 1.38).ceil().max(12.0);

                                *metrics_arc.lock() = CellMetrics {
                                    cell_w,
                                    cell_h,
                                    origin_x: f32::from(bounds.origin.x),
                                    origin_y: f32::from(bounds.origin.y),
                                };

                                let target_cols =
                                    ((f32::from(bounds.size.width) / cell_w).floor() as usize)
                                        .max(10);
                                let target_rows =
                                    ((f32::from(bounds.size.height) / cell_h).floor() as usize)
                                        .max(3);

                                let snap = {
                                    let mut eng = engine.lock();
                                    if eng.cols() != target_cols || eng.rows() != target_rows {
                                        eng.resize(target_cols, target_rows);
                                        if let Some(tr) = &transport {
                                            let _ = tr.resize(target_cols as u16, target_rows as u16);
                                        }
                                    }
                                    eng.snapshot()
                                };
                                (snap, cell_w, cell_h, font_family)
                            },
                            move |bounds, (snap, cell_w, cell_h, font_family), window, cx| {
                                let ox = f32::from(bounds.origin.x);
                                let oy = f32::from(bounds.origin.y);

                                // 1. Paint non-default cell backgrounds, selection, and search highlights
                                for (r, row) in snap.cells.iter().enumerate() {
                                    let y = oy + r as f32 * cell_h;
                                    let abs_line = r as i32 - snap.display_offset as i32;

                                    for (c, cell) in row.iter().enumerate() {
                                        let x = ox + c as f32 * cell_w;
                                        if cell.bg != TERM_BG_RGB {
                                            let w = if cell.wide { cell_w * 2.0 } else { cell_w };
                                            window.paint_quad(fill(
                                                Bounds::new(
                                                    point(px(x), px(y)),
                                                    size(px(w + 0.5), px(cell_h + 0.5)),
                                                ),
                                                rgb_to_hsla(cell.bg.0, cell.bg.1, cell.bg.2),
                                            ));
                                        }

                                        if let Some((sa, sb)) = selection {
                                            let in_sel = (r, c) >= (sa.row, sa.col)
                                                && (r, c) <= (sb.row, sb.col);
                                            if in_sel {
                                                window.paint_quad(fill(
                                                    Bounds::new(
                                                        point(px(x), px(y)),
                                                        size(px(cell_w + 0.5), px(cell_h)),
                                                    ),
                                                    rgba(TERM_SELECTION_RGBA),
                                                ));
                                            }
                                        }
                                    }

                                    // Search match overlays on this row
                                    for (idx, m) in search_matches.iter().enumerate() {
                                        if m.line == abs_line {
                                            let x = ox + m.col_start as f32 * cell_w;
                                            let span = (m.col_end.saturating_sub(m.col_start) + 1)
                                                as f32
                                                * cell_w;
                                            let color = if idx == search_index {
                                                rgba(TERM_SEARCH_ACTIVE_RGBA)
                                            } else {
                                                rgba(TERM_SEARCH_MATCH_RGBA)
                                            };
                                            window.paint_quad(fill(
                                                Bounds::new(
                                                    point(px(x), px(y)),
                                                    size(px(span), px(cell_h)),
                                                ),
                                                color,
                                            ));
                                        }
                                    }
                                }

                                // 2. Paint text rows using batched TextRuns
                                for (r, row) in snap.cells.iter().enumerate() {
                                    let y = oy + r as f32 * cell_h;
                                    let mut line_str = String::with_capacity(row.len());
                                    let mut runs: Vec<TextRun> = Vec::new();
                                    let mut has_visible = false;

                                    for cell in row.iter() {
                                        if cell.wide_spacer {
                                            continue;
                                        }
                                        let ch = cell.c;
                                        if ch != ' ' || cell.underline || cell.strikethrough {
                                            has_visible = true;
                                        }
                                        let char_len = ch.len_utf8();
                                        line_str.push(ch);

                                        let fg = rgb_to_hsla(cell.fg.0, cell.fg.1, cell.fg.2);
                                        let weight = if cell.bold {
                                            FontWeight::BOLD
                                        } else {
                                            FontWeight::NORMAL
                                        };
                                        let style = if cell.italic {
                                            FontStyle::Italic
                                        } else {
                                            FontStyle::Normal
                                        };
                                        let underline = if cell.underline {
                                            Some(UnderlineStyle {
                                                color: Some(fg),
                                                thickness: px(1.0),
                                                wavy: false,
                                            })
                                        } else {
                                            None
                                        };
                                        let strikethrough = if cell.strikethrough {
                                            Some(StrikethroughStyle {
                                                color: Some(fg),
                                                thickness: px(1.0),
                                            })
                                        } else {
                                            None
                                        };

                                        let can_merge = runs.last().is_some_and(|last| {
                                            last.color == fg
                                                && last.font.weight == weight
                                                && last.font.style == style
                                                && last.underline.is_some() == underline.is_some()
                                                && last.strikethrough.is_some()
                                                    == strikethrough.is_some()
                                        });
                                        if can_merge {
                                            if let Some(last) = runs.last_mut() {
                                                last.len += char_len;
                                            }
                                        } else {
                                            runs.push(TextRun {
                                                len: char_len,
                                                font: Font {
                                                    family: font_family.clone(),
                                                    features: Default::default(),
                                                    fallbacks: None,
                                                    weight,
                                                    style,
                                                },
                                                color: fg,
                                                background_color: None,
                                                underline,
                                                strikethrough,
                                            });
                                        }
                                    }

                                    if has_visible && !line_str.is_empty() {
                                        let shaped = window.text_system().shape_line(
                                            SharedString::from(line_str),
                                            px(font_size),
                                            &runs,
                                            Some(px(cell_w)),
                                        );
                                        let _ = shaped.paint(
                                            point(px(ox), px(y)),
                                            px(cell_h),
                                            TextAlign::Left,
                                            None,
                                            window,
                                            cx,
                                        );
                                    }
                                }

                                // 3. Paint cursor
                                if snap.cursor_visible {
                                    let cx_pos = ox + snap.cursor_col as f32 * cell_w;
                                    let cy_pos = oy + snap.cursor_row as f32 * cell_h;
                                    let cursor_bounds = match snap.cursor_shape {
                                        CursorShape::Underline => Bounds::new(
                                            point(px(cx_pos), px(cy_pos + cell_h - 2.0)),
                                            size(px(cell_w), px(2.0)),
                                        ),
                                        CursorShape::Beam => Bounds::new(
                                            point(px(cx_pos), px(cy_pos)),
                                            size(px(2.0), px(cell_h)),
                                        ),
                                        _ => Bounds::new(
                                            point(px(cx_pos), px(cy_pos)),
                                            size(px(cell_w), px(cell_h)),
                                        ),
                                    };
                                    let mut cursor_color = term_cursor();
                                    cursor_color.a = if focused { 0.72 } else { 0.30 };
                                    window.paint_quad(fill(cursor_bounds, cursor_color));
                                }

                                // 4. Paint IME preedit text at cursor if active
                                if !ime_preedit.is_empty() {
                                    let cx_pos = ox + snap.cursor_col as f32 * cell_w;
                                    let cy_pos = oy + snap.cursor_row as f32 * cell_h;
                                    let run = TextRun {
                                        len: ime_preedit.len(),
                                        font: Font {
                                            family: font_family.clone(),
                                            features: Default::default(),
                                            fallbacks: None,
                                            weight: FontWeight::NORMAL,
                                            style: FontStyle::Normal,
                                        },
                                        color: rgb_to_hsla(255, 255, 255),
                                        background_color: Some(rgb_to_hsla(0x3a, 0x2f, 0x73)),
                                        underline: Some(UnderlineStyle {
                                            color: Some(rgb_to_hsla(0x9d, 0x85, 0xff)),
                                            thickness: px(1.5),
                                            wavy: false,
                                        }),
                                        strikethrough: None,
                                    };
                                    let shaped = window.text_system().shape_line(
                                        SharedString::from(ime_preedit),
                                        px(font_size),
                                        &[run],
                                        None,
                                    );
                                    let _ = shaped.paint(
                                        point(px(cx_pos), px(cy_pos)),
                                        px(cell_h),
                                        TextAlign::Left,
                                        None,
                                        window,
                                        cx,
                                    );
                                }
                            },
                        )
                        .size_full(),
                    ),
            )
            .when(!self.connected, |el| {
                let reason = self
                    .disconnect_reason
                    .clone()
                    .unwrap_or_else(|| "连接已断开".to_string());
                el.child(
                    div()
                        .h(px(30.0))
                        .px(px(12.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .bg(p.danger_bg)
                        .border_t_1()
                        .border_color(p.border)
                        .text_size(px(12.0))
                        .child(div().text_color(p.danger).child(format!("● {reason}")))
                        .child(
                            div()
                                .px(px(10.0))
                                .py(px(3.0))
                                .rounded(px(4.0))
                                .bg(p.accent)
                                .text_color(p.accent_fg)
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, window, cx| {
                                        this.start_connection(cx);
                                        window.focus(&this.focus_handle, cx);
                                        cx.stop_propagation();
                                    }),
                                )
                                .child("按 r 或点击重连"),
                        ),
                )
            })
    }
}
