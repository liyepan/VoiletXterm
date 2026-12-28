//! One terminal pane: engine + transport, with a thread-safe API for the UI.
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use alacritty_terminal::selection::SelectionType;

use crate::credentials::CredentialStore;
use crate::model::SessionProfile;
use crate::term::{CursorKind, Engine, Frame, Mods, Palette, TermEvent, encode_key, encode_paste};
use crate::transport::{EventSink, Transport, TransportEvent, start_local, start_transport};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    Connecting,
    Connected,
    Disconnected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
}

impl MouseButton {
    fn code(self) -> u8 {
        match self {
            MouseButton::Left => 0,
            MouseButton::Middle => 1,
            MouseButton::Right => 2,
        }
    }
}

enum Source {
    Remote(SessionProfile, CredentialStore),
    Local { program: String, args: Vec<String> },
}

pub struct PaneController {
    pub id: String,
    pub profile: Option<SessionProfile>,
    source: Source,
    engine: Mutex<Engine>,
    transport: Mutex<Option<Arc<dyn Transport>>>,
    events: Mutex<VecDeque<TransportEvent>>,
    state: Mutex<SessionState>,
    status: Mutex<String>,
    title: Mutex<Option<String>>,
    revision: AtomicU64,
    scrollback: usize,
    desired_size: Mutex<(u16, u16)>,
    closed: AtomicBool,
    pub auto_copy: AtomicBool,
    selecting: AtomicBool,
    last_click: Mutex<Option<(std::time::Instant, usize, usize, u32)>>,
    pressed_button: Mutex<Option<MouseButton>>,
}

impl PaneController {
    pub fn new(profile: SessionProfile, credentials: CredentialStore, scrollback: usize) -> Arc<Self> {
        let title = profile.effective_title();
        Arc::new(Self {
            id: crate::model::new_id(),
            source: Source::Remote(profile.clone(), credentials),
            profile: Some(profile),
            engine: Mutex::new(Engine::new(80, 24, scrollback)),
            transport: Mutex::new(None),
            events: Mutex::new(VecDeque::new()),
            state: Mutex::new(SessionState::Connecting),
            status: Mutex::new(format!("正在连接 {title} ...")),
            title: Mutex::new(None),
            revision: AtomicU64::new(1),
            scrollback,
            desired_size: Mutex::new((80, 24)),
            closed: AtomicBool::new(false),
            auto_copy: AtomicBool::new(true),
            selecting: AtomicBool::new(false),
            last_click: Mutex::new(None),
            pressed_button: Mutex::new(None),
        })
    }

    pub fn new_local(program: &str, args: &[String], scrollback: usize) -> Arc<Self> {
        Arc::new(Self {
            id: crate::model::new_id(),
            source: Source::Local { program: program.to_string(), args: args.to_vec() },
            profile: None,
            engine: Mutex::new(Engine::new(80, 24, scrollback)),
            transport: Mutex::new(None),
            events: Mutex::new(VecDeque::new()),
            state: Mutex::new(SessionState::Connecting),
            status: Mutex::new("正在启动本地终端 ...".into()),
            title: Mutex::new(None),
            revision: AtomicU64::new(1),
            scrollback,
            desired_size: Mutex::new((80, 24)),
            closed: AtomicBool::new(false),
            auto_copy: AtomicBool::new(true),
            selecting: AtomicBool::new(false),
            last_click: Mutex::new(None),
            pressed_button: Mutex::new(None),
        })
    }

    fn bump(&self) {
        self.revision.fetch_add(1, Ordering::SeqCst);
    }

    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::SeqCst)
    }

    pub fn title(&self) -> String {
        if let Some(t) = self.title.lock().unwrap().clone() {
            if !t.trim().is_empty() {
                return t;
            }
        }
        match &self.profile {
            Some(p) => p.effective_title(),
            None => "本地终端".into(),
        }
    }

    pub fn state(&self) -> SessionState {
        *self.state.lock().unwrap()
    }

    pub fn status(&self) -> String {
        self.status.lock().unwrap().clone()
    }

    pub fn connect(self: &Arc<Self>) {
        let (cols, rows) = *self.desired_size.lock().unwrap();
        let queue = Arc::new(Mutex::new(()));
        let _ = queue;
        let me = Arc::downgrade(self);
        let sink: EventSink = Arc::new(move |ev| {
            if let Some(me) = me.upgrade() {
                me.events.lock().unwrap().push_back(ev);
                me.bump();
            }
        });
        let t = match &self.source {
            Source::Remote(profile, creds) => start_transport(profile, creds.clone(), cols, rows, sink),
            Source::Local { program, args } => start_local(program, args, cols, rows, sink),
        };
        if let Some(old) = self.transport.lock().unwrap().replace(t) {
            old.close();
        }
    }

    pub fn reconnect(self: &Arc<Self>) {
        self.engine.lock().unwrap().feed_str("\r\n\x1b[36m[VoiletXterm] 正在重新连接...\x1b[0m\r\n");
        *self.state.lock().unwrap() = SessionState::Connecting;
        self.closed.store(false, Ordering::SeqCst);
        self.connect();
        self.bump();
    }

    /// Applies transport events. Returns clipboard text the program asked to store.
    pub fn poll(&self) -> Vec<String> {
        let pending: Vec<TransportEvent> = self.events.lock().unwrap().drain(..).collect();
        let mut clipboard = Vec::new();
        if pending.is_empty() {
            return clipboard;
        }
        let mut replies: Vec<Vec<u8>> = Vec::new();
        {
            let mut engine = self.engine.lock().unwrap();
            for ev in pending {
                match ev {
                    TransportEvent::Connected => {
                        *self.state.lock().unwrap() = SessionState::Connected;
                        *self.status.lock().unwrap() = "已连接".into();
                    }
                    TransportEvent::Data(bytes) => engine.feed(&bytes),
                    TransportEvent::Disconnected(reason) => {
                        *self.state.lock().unwrap() = SessionState::Disconnected;
                        let reason = if reason.is_empty() { "连接已断开".to_string() } else { reason };
                        engine.feed_str(&format!("\r\n\x1b[90m[VoiletXterm] {reason} — 按 r 或点击重连\x1b[0m\r\n"));
                        *self.status.lock().unwrap() = reason;
                    }
                }
            }
            for ev in engine.take_events() {
                match ev {
                    TermEvent::PtyWrite(s) => replies.push(s.into_bytes()),
                    TermEvent::Title(t) => *self.title.lock().unwrap() = Some(t),
                    TermEvent::ResetTitle => *self.title.lock().unwrap() = None,
                    TermEvent::ClipboardStore(s) => clipboard.push(s),
                    _ => {}
                }
            }
        }
        for r in replies {
            self.write_transport(&r);
        }
        self.bump();
        clipboard
    }

    fn write_transport(&self, bytes: &[u8]) {
        if let Some(t) = self.transport.lock().unwrap().as_ref() {
            t.write(bytes);
        }
    }

    /// Sends user input; typing returns to the live screen and clears selection.
    pub fn send_input(&self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        if self.state() == SessionState::Disconnected {
            if bytes == b"r" || bytes == b"R" {
                // handled by UI via reconnect; still ignore here
            }
            return;
        }
        {
            let mut e = self.engine.lock().unwrap();
            e.scroll_to_bottom();
            e.clear_selection();
        }
        let mut data = bytes.to_vec();
        if let Some(p) = &self.profile {
            if p.protocol == crate::model::Protocol::SERIAL && p.local_echo {
                self.engine.lock().unwrap().feed(&data);
            }
        }
        if data == b"\r" {
            // nothing special
        }
        data.shrink_to_fit();
        self.write_transport(&data);
        self.bump();
    }

    pub fn send_text(&self, text: &str) {
        self.send_input(text.as_bytes());
    }

    /// Handles a non-text key. Returns true if it was consumed.
    pub fn key(&self, key: &str, mods: Mods) -> bool {
        if self.state() == SessionState::Disconnected && (key == "r" || key == "R") && !mods.ctrl {
            return false;
        }
        if mods.shift && !mods.ctrl && !mods.alt && (key == "PageUp" || key == "PageDown") {
            self.engine.lock().unwrap().scroll_page(key == "PageUp");
            self.bump();
            return true;
        }
        let app_cursor = self.engine.lock().unwrap().app_cursor();
        if let Some(bytes) = encode_key(key, mods, app_cursor) {
            self.send_input(&bytes);
            return true;
        }
        false
    }

    pub fn paste(&self, text: &str) {
        let bracketed = self.engine.lock().unwrap().bracketed_paste();
        let bytes = encode_paste(text, bracketed);
        if self.state() == SessionState::Disconnected {
            return;
        }
        {
            let mut e = self.engine.lock().unwrap();
            e.scroll_to_bottom();
        }
        self.write_transport(&bytes);
        self.bump();
    }

    pub fn copy_selection(&self) -> Option<String> {
        self.engine.lock().unwrap().selected_text()
    }

    pub fn has_selection(&self) -> bool {
        self.engine.lock().unwrap().has_selection()
    }

    pub fn clear_selection(&self) {
        self.engine.lock().unwrap().clear_selection();
        self.bump();
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        let cols = cols.max(2);
        let rows = rows.max(1);
        let mut d = self.desired_size.lock().unwrap();
        if *d == (cols, rows) {
            return;
        }
        *d = (cols, rows);
        drop(d);
        self.engine.lock().unwrap().resize(cols as usize, rows as usize);
        if let Some(t) = self.transport.lock().unwrap().as_ref() {
            t.resize(cols, rows);
        }
        self.bump();
    }

    pub fn size(&self) -> (u16, u16) {
        *self.desired_size.lock().unwrap()
    }

    pub fn frame(&self) -> Frame {
        self.engine.lock().unwrap().frame()
    }

    pub fn screen_text(&self) -> String {
        self.engine.lock().unwrap().screen_text()
    }

    pub fn set_palette(&self, palette: Palette) {
        self.engine.lock().unwrap().palette = palette;
        self.bump();
    }

    pub fn cursor_kind(&self) -> CursorKind {
        self.engine.lock().unwrap().frame().cursor
    }

    // ---------------- mouse ----------------

    fn cell_at(x: f32, y: f32, cw: f32, lh: f32, cols: usize, rows: usize) -> (usize, usize, bool) {
        let colf = (x / cw.max(1.0)).max(0.0);
        let col = (colf.floor() as usize).min(cols.saturating_sub(1));
        let row = ((y / lh.max(1.0)).floor().max(0.0) as usize).min(rows.saturating_sub(1));
        let right_half = colf - colf.floor() > 0.5;
        (col, row, right_half)
    }

    pub fn mouse_reporting(&self) -> bool {
        self.engine.lock().unwrap().mouse_reporting()
    }

    /// Pointer pressed. Coordinates are in points relative to the grid origin.
    pub fn mouse_down(&self, x: f32, y: f32, cw: f32, lh: f32, button: MouseButton, mods: Mods) {
        let (cols, rows, report) = {
            let e = self.engine.lock().unwrap();
            (e.cols(), e.rows(), None::<()>)
        };
        let _ = report;
        let (col, row, right) = Self::cell_at(x, y, cw, lh, cols, rows);
        *self.pressed_button.lock().unwrap() = Some(button);
        if !mods.shift && self.mouse_reporting() {
            let bytes = self.engine.lock().unwrap().mouse_report(button.code(), col, row, true, false, mods.shift, mods.alt, mods.ctrl);
            if let Some(b) = bytes {
                self.write_transport(&b);
            }
            return;
        }
        if button != MouseButton::Left {
            return;
        }
        let now = std::time::Instant::now();
        let clicks = {
            let mut last = self.last_click.lock().unwrap();
            let n = match *last {
                Some((t, c, r, n)) if now.duration_since(t).as_millis() < 400 && c == col && r == row => n + 1,
                _ => 1,
            };
            *last = Some((now, col, row, n));
            n
        };
        let ty = match clicks % 3 {
            2 => SelectionType::Semantic,
            0 => SelectionType::Lines,
            _ => SelectionType::Simple,
        };
        let mut e = self.engine.lock().unwrap();
        if ty == SelectionType::Simple {
            e.clear_selection();
            e.selection_start(col, row, ty, right);
            self.selecting.store(false, Ordering::SeqCst);
        } else {
            e.selection_start(col, row, ty, false);
            self.selecting.store(true, Ordering::SeqCst);
        }
        drop(e);
        self.bump();
    }

    pub fn mouse_move(&self, x: f32, y: f32, cw: f32, lh: f32, mods: Mods) {
        let pressed = *self.pressed_button.lock().unwrap();
        let (cols, rows) = {
            let e = self.engine.lock().unwrap();
            (e.cols(), e.rows())
        };
        let (col, row, right) = Self::cell_at(x, y, cw, lh, cols, rows);
        if !mods.shift && self.mouse_reporting() {
            let button = pressed.map(|b| b.code()).unwrap_or(3);
            let bytes = self.engine.lock().unwrap().mouse_report(button, col, row, true, true, mods.shift, mods.alt, mods.ctrl);
            if let Some(b) = bytes {
                self.write_transport(&b);
            }
            return;
        }
        if pressed != Some(MouseButton::Left) {
            return;
        }
        let mut e = self.engine.lock().unwrap();
        if !self.selecting.load(Ordering::SeqCst) {
            // start a drag selection from the press point if none exists yet
            if !e.has_selection() && e.frame().lines.iter().flatten().all(|c| !c.selected) {
                // selection may be empty (click without drag); create it lazily
            }
            self.selecting.store(true, Ordering::SeqCst);
        }
        e.selection_update(col, row, right);
        drop(e);
        self.bump();
    }

    /// Returns selected text if auto-copy should copy it.
    pub fn mouse_up(&self, x: f32, y: f32, cw: f32, lh: f32, button: MouseButton, mods: Mods) -> Option<String> {
        let pressed = self.pressed_button.lock().unwrap().take();
        let (cols, rows) = {
            let e = self.engine.lock().unwrap();
            (e.cols(), e.rows())
        };
        let (col, row, _) = Self::cell_at(x, y, cw, lh, cols, rows);
        if !mods.shift && self.mouse_reporting() {
            let b = pressed.unwrap_or(button);
            let bytes = self.engine.lock().unwrap().mouse_report(b.code(), col, row, false, false, mods.shift, mods.alt, mods.ctrl);
            if let Some(bytes) = bytes {
                self.write_transport(&bytes);
            }
            return None;
        }
        self.selecting.store(false, Ordering::SeqCst);
        self.bump();
        if self.auto_copy.load(Ordering::SeqCst) {
            self.copy_selection()
        } else {
            None
        }
    }

    /// Wheel: lines positive = up. Reports to the program when it asked for the mouse,
    /// sends arrow keys on the alternate screen, otherwise scrolls the scrollback.
    pub fn wheel(&self, lines: f32, x: f32, y: f32, cw: f32, lh: f32, mods: Mods) {
        if lines == 0.0 {
            return;
        }
        let (cols, rows) = {
            let e = self.engine.lock().unwrap();
            (e.cols(), e.rows())
        };
        let (col, row, _) = Self::cell_at(x, y, cw, lh, cols, rows);
        let steps = lines.abs().ceil().max(1.0) as usize;
        let up = lines > 0.0;
        if !mods.shift && self.mouse_reporting() {
            for _ in 0..steps {
                let bytes = self.engine.lock().unwrap().mouse_report(if up { 64 } else { 65 }, col, row, true, false, false, mods.alt, mods.ctrl);
                if let Some(b) = bytes {
                    self.write_transport(&b);
                }
            }
            return;
        }
        let alt = self.engine.lock().unwrap().alt_screen();
        if alt && !mods.shift {
            let app = self.engine.lock().unwrap().app_cursor();
            let key = if up { "ArrowUp" } else { "ArrowDown" };
            if let Some(b) = encode_key(key, Mods::default(), app) {
                for _ in 0..steps.min(5) {
                    self.write_transport(&b);
                }
            }
            return;
        }
        let delta = (steps as i32) * 3;
        self.engine.lock().unwrap().scroll_lines(if up { delta } else { -delta });
        self.bump();
    }

    // ---------------- search ----------------

    pub fn set_search(&self, query: &str) {
        self.engine.lock().unwrap().set_search(query);
        self.bump();
    }

    pub fn next_search(&self) {
        self.engine.lock().unwrap().next_search();
        self.bump();
    }

    pub fn prev_search(&self) {
        self.engine.lock().unwrap().prev_search();
        self.bump();
    }

    pub fn search_status(&self) -> (usize, usize) {
        let e = self.engine.lock().unwrap();
        (e.active_search.map_or(0, |i| i + 1), e.search_matches.len())
    }

    pub fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        if let Some(t) = self.transport.lock().unwrap().take() {
            t.close();
        }
    }

    /// (background, cursor) colors of the current palette.
    pub fn palette_colors(&self) -> (u32, u32) {
        let e = self.engine.lock().unwrap();
        (e.palette.bg, e.palette.cursor)
    }

    pub fn scrollback(&self) -> usize {
        self.scrollback
    }
}

impl Drop for PaneController {
    fn drop(&mut self) {
        if let Some(t) = self.transport.lock().unwrap().take() {
            t.close();
        }
    }
}
