//! Terminal engine on alacritty_terminal: emulation, scrollback, selection,
//! search, mouse reporting, and key encoding. UI independent.
use std::sync::{Arc, Mutex};

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{Config, Term, TermMode, viewport_to_point};
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor, Processor, Rgb};

#[derive(Clone, Default)]
pub struct Listener {
    pub events: Arc<Mutex<Vec<TermEvent>>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TermEvent {
    PtyWrite(String),
    Title(String),
    ResetTitle,
    Bell,
    ClipboardStore(String),
    Exit,
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        let mapped = match event {
            Event::PtyWrite(s) => TermEvent::PtyWrite(s),
            Event::Title(t) => TermEvent::Title(t),
            Event::ResetTitle => TermEvent::ResetTitle,
            Event::Bell => TermEvent::Bell,
            Event::ClipboardStore(_, s) => TermEvent::ClipboardStore(s),
            Event::Exit => TermEvent::Exit,
            _ => return,
        };
        self.events.lock().unwrap().push(mapped);
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    pub cols: usize,
    pub rows: usize,
}

impl Size {
    pub fn new(cols: usize, rows: usize) -> Self {
        Self { cols: cols.max(2), rows: rows.max(1) }
    }
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.rows
    }
    fn screen_lines(&self) -> usize {
        self.rows
    }
    fn columns(&self) -> usize {
        self.cols
    }
}

/// Palette used to resolve colors for drawing.
#[derive(Debug, Clone)]
pub struct Palette {
    pub fg: u32,
    pub bg: u32,
    pub ansi: [u32; 16],
    pub selection_bg: u32,
    pub selection_fg: Option<u32>,
    pub search_bg: u32,
    pub search_active_bg: u32,
    pub cursor: u32,
}

impl Palette {
    pub fn dark() -> Self {
        Self {
            fg: 0xE6E1E5,
            bg: 0x141218,
            ansi: [
                0x1E1C24, 0xF28B82, 0x81C995, 0xFDD663, 0x8AB4F8, 0xC58AF9, 0x78D9EC, 0xE6E1E5,
                0x5F5B6B, 0xF6AEA9, 0xA8DAB5, 0xFDE293, 0xAECBFA, 0xD7AEFB, 0xA1E4F2, 0xFFFFFF,
            ],
            selection_bg: 0x4F46A5,
            selection_fg: None,
            search_bg: 0x7A5C00,
            search_active_bg: 0xF59E0B,
            cursor: 0xD0BCFF,
        }
    }

    pub fn light() -> Self {
        Self {
            fg: 0x1D1B20,
            bg: 0xFFFBFE,
            ansi: [
                0x1D1B20, 0xB3261E, 0x1E7B3C, 0x8A6D00, 0x0B57D0, 0x8E24AA, 0x00796B, 0xC7C7C7,
                0x5F5B6B, 0xD93025, 0x188038, 0xB08D00, 0x1A73E8, 0xA142F4, 0x0097A7, 0xFFFFFF,
            ],
            selection_bg: 0xD0BCFF,
            selection_fg: Some(0x1D1B20),
            search_bg: 0xFFE08A,
            search_active_bg: 0xFFB300,
            cursor: 0x6750A4,
        }
    }
}

fn indexed_rgb(idx: u8, ansi: &[u32; 16]) -> u32 {
    let idx = idx as usize;
    if idx < 16 {
        ansi[idx]
    } else if idx < 232 {
        let c = idx - 16;
        let comp = |v: usize| if v == 0 { 0 } else { 55 + v as u32 * 40 };
        (comp(c / 36) << 16) | (comp((c / 6) % 6) << 8) | comp(c % 6)
    } else {
        let g = 8 + (idx as u32 - 232) * 10;
        (g << 16) | (g << 8) | g
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RenderCell {
    pub col: usize,
    pub text: String,
    pub fg: u32,
    pub bg: Option<u32>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikeout: bool,
    pub wide: bool,
    pub selected: bool,
    /// 0 = none, 1 = match, 2 = active match
    pub search: u8,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CursorKind {
    Block,
    Underline,
    Beam,
    Hidden,
}

#[derive(Debug, Clone)]
pub struct Frame {
    pub cols: usize,
    pub rows: usize,
    pub lines: Vec<Vec<RenderCell>>,
    pub cursor_col: usize,
    pub cursor_row: usize,
    pub cursor: CursorKind,
    pub display_offset: usize,
    pub history: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SearchMatch {
    pub start: Point,
    pub end: Point,
}

pub struct Engine {
    term: Term<Listener>,
    parser: Processor,
    listener: Listener,
    pub size: Size,
    pub palette: Palette,
    search_query: String,
    pub search_matches: Vec<SearchMatch>,
    pub active_search: Option<usize>,
    last_report: Option<(usize, usize)>,
}

impl Engine {
    pub fn new(cols: usize, rows: usize, scrollback: usize) -> Self {
        let size = Size::new(cols, rows);
        let listener = Listener::default();
        let config = Config { scrolling_history: scrollback, ..Config::default() };
        let term = Term::new(config, &size, listener.clone());
        Self {
            term,
            parser: Processor::new(),
            listener,
            size,
            palette: Palette::dark(),
            search_query: String::new(),
            search_matches: Vec::new(),
            active_search: None,
            last_report: None,
        }
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.term, bytes);
        if !self.search_query.is_empty() {
            self.recompute_search(true);
        }
    }

    pub fn feed_str(&mut self, s: &str) {
        self.feed(s.as_bytes());
    }

    pub fn take_events(&mut self) -> Vec<TermEvent> {
        std::mem::take(&mut *self.listener.events.lock().unwrap())
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        let size = Size::new(cols, rows);
        if size == self.size {
            return;
        }
        self.size = size;
        self.term.resize(size);
    }

    pub fn cols(&self) -> usize {
        self.size.cols
    }
    pub fn rows(&self) -> usize {
        self.size.rows
    }

    pub fn mode(&self) -> TermMode {
        *self.term.mode()
    }

    pub fn bracketed_paste(&self) -> bool {
        self.term.mode().contains(TermMode::BRACKETED_PASTE)
    }

    pub fn app_cursor(&self) -> bool {
        self.term.mode().contains(TermMode::APP_CURSOR)
    }

    pub fn mouse_reporting(&self) -> bool {
        self.term.mode().intersects(TermMode::MOUSE_MODE)
    }

    pub fn alt_screen(&self) -> bool {
        self.term.mode().contains(TermMode::ALT_SCREEN)
    }

    pub fn display_offset(&self) -> usize {
        self.term.grid().display_offset()
    }

    pub fn history_size(&self) -> usize {
        let g = self.term.grid();
        g.total_lines().saturating_sub(g.screen_lines())
    }

    /// Positive scrolls up into history.
    pub fn scroll_lines(&mut self, delta: i32) {
        self.term.scroll_display(Scroll::Delta(delta));
    }

    pub fn scroll_page(&mut self, up: bool) {
        self.term.scroll_display(if up { Scroll::PageUp } else { Scroll::PageDown });
    }

    pub fn scroll_to_bottom(&mut self) {
        self.term.scroll_display(Scroll::Bottom);
    }

    // ---------------- selection ----------------

    fn point_at(&self, col: usize, row: usize) -> Point {
        let col = col.min(self.size.cols - 1);
        let row = row.min(self.size.rows - 1);
        viewport_to_point(self.display_offset(), Point::new(row, Column(col)))
    }

    pub fn selection_start(&mut self, col: usize, row: usize, ty: SelectionType, right_half: bool) {
        let p = self.point_at(col, row);
        let side = if right_half { Side::Right } else { Side::Left };
        self.term.selection = Some(Selection::new(ty, p, side));
    }

    pub fn selection_update(&mut self, col: usize, row: usize, right_half: bool) {
        let p = self.point_at(col, row);
        let side = if right_half { Side::Right } else { Side::Left };
        if let Some(sel) = self.term.selection.as_mut() {
            sel.update(p, side);
        }
    }

    pub fn clear_selection(&mut self) {
        self.term.selection = None;
    }

    pub fn selected_text(&self) -> Option<String> {
        self.term.selection_to_string().filter(|s| !s.is_empty())
    }

    pub fn has_selection(&self) -> bool {
        self.selected_text().is_some()
    }

    // ---------------- search ----------------

    pub fn set_search(&mut self, query: &str) {
        self.search_query = query.to_string();
        self.recompute_search(false);
        self.scroll_to_active_match();
    }

    pub fn search_query(&self) -> &str {
        &self.search_query
    }

    fn line_text(&self, line: Line) -> (String, Vec<usize>) {
        let row = &self.term.grid()[line];
        let mut text = String::new();
        let mut cols = Vec::new();
        for c in 0..self.size.cols {
            let cell = &row[Column(c)];
            if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                continue;
            }
            let ch = if cell.c == '\0' { ' ' } else { cell.c };
            for lc in ch.to_lowercase() {
                text.push(lc);
                cols.push(c);
            }
            if let Some(zw) = cell.zerowidth() {
                for z in zw {
                    for lc in z.to_lowercase() {
                        text.push(lc);
                        cols.push(c);
                    }
                }
            }
        }
        (text, cols)
    }

    fn recompute_search(&mut self, keep_active: bool) {
        let prev = self.active_search;
        self.search_matches.clear();
        let q = self.search_query.to_lowercase();
        if q.is_empty() {
            self.active_search = None;
            return;
        }
        let history = self.history_size() as i32;
        let qc: Vec<char> = q.chars().collect();
        let qlen = qc.len();
        for l in -history..self.size.rows as i32 {
            let line = Line(l);
            let (text, cols) = self.line_text(line);
            let chars: Vec<char> = text.chars().collect();
            if chars.len() < qlen {
                continue;
            }
            let mut i = 0;
            while i + qlen <= chars.len() {
                if chars[i..i + qlen] == qc[..] {
                    let start = cols[i];
                    let end = cols[i + qlen - 1];
                    self.search_matches.push(SearchMatch {
                        start: Point::new(line, Column(start)),
                        end: Point::new(line, Column(end)),
                    });
                    i += qlen;
                } else {
                    i += 1;
                }
            }
        }
        self.active_search = if self.search_matches.is_empty() {
            None
        } else if keep_active && prev.is_some_and(|p| p < self.search_matches.len()) {
            prev
        } else {
            Some(self.search_matches.len() - 1)
        };
    }

    pub fn next_search(&mut self) {
        if self.search_matches.is_empty() {
            return;
        }
        self.active_search = Some(self.active_search.map_or(0, |i| (i + 1) % self.search_matches.len()));
        self.scroll_to_active_match();
    }

    pub fn prev_search(&mut self) {
        if self.search_matches.is_empty() {
            return;
        }
        let n = self.search_matches.len();
        self.active_search = Some(self.active_search.map_or(n - 1, |i| if i == 0 { n - 1 } else { i - 1 }));
        self.scroll_to_active_match();
    }

    fn scroll_to_active_match(&mut self) {
        let Some(m) = self.active_search.and_then(|i| self.search_matches.get(i)).copied() else { return };
        self.term.scroll_to_point(m.start);
    }

    // ---------------- mouse reporting ----------------

    /// Encodes a mouse event for the program if mouse reporting is on.
    /// button: 0 left, 1 middle, 2 right, 3 no button, 64/65 wheel.
    /// Returns None when reporting is off, Shift is held, or the event is
    /// not reported in the current mode.
    #[allow(clippy::too_many_arguments)]
    pub fn mouse_report(&mut self, button: u8, col: usize, row: usize, pressed: bool, motion: bool, shift: bool, alt: bool, ctrl: bool) -> Option<Vec<u8>> {
        let mode = *self.term.mode();
        if !mode.intersects(TermMode::MOUSE_MODE) || shift {
            return None;
        }
        if motion {
            if button == 3 && !mode.contains(TermMode::MOUSE_MOTION) {
                return None;
            }
            if !mode.intersects(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION) {
                return None;
            }
            if self.last_report == Some((col, row)) {
                return None;
            }
        }
        self.last_report = Some((col, row));
        let mut cb = button as u32;
        if motion {
            cb += 32;
        }
        if alt {
            cb += 8;
        }
        if ctrl {
            cb += 16;
        }
        let x = col + 1;
        let y = row + 1;
        if mode.contains(TermMode::SGR_MOUSE) {
            Some(format!("\x1b[<{};{};{}{}", cb, x, y, if pressed { 'M' } else { 'm' }).into_bytes())
        } else {
            let cb = if pressed { cb } else { 3 + (cb & !3) };
            let enc = |v: usize| -> u8 { (v.min(223) as u8) + 32 };
            let mut out = b"\x1b[M".to_vec();
            out.push((cb as u8).wrapping_add(32));
            out.push(enc(x));
            out.push(enc(y));
            Some(out)
        }
    }

    // ---------------- rendering ----------------

    fn resolve(&self, color: Color, is_fg: bool, bold: bool, colors: &alacritty_terminal::term::color::Colors) -> Option<u32> {
        match color {
            Color::Spec(Rgb { r, g, b }) => Some(((r as u32) << 16) | ((g as u32) << 8) | b as u32),
            Color::Indexed(i) => {
                if let Some(Rgb { r, g, b }) = colors[i as usize] {
                    return Some(((r as u32) << 16) | ((g as u32) << 8) | b as u32);
                }
                let i = if is_fg && bold && i < 8 { i + 8 } else { i };
                Some(indexed_rgb(i, &self.palette.ansi))
            }
            Color::Named(n) => {
                if let Some(Rgb { r, g, b }) = colors[n] {
                    return Some(((r as u32) << 16) | ((g as u32) << 8) | b as u32);
                }
                let v = n as usize;
                match n {
                    NamedColor::Foreground | NamedColor::BrightForeground => Some(self.palette.fg),
                    NamedColor::Background => None,
                    NamedColor::Cursor => Some(self.palette.cursor),
                    _ if v < 16 => Some(indexed_rgb(v as u8, &self.palette.ansi)),
                    _ if (259..267).contains(&v) => {
                        let base = self.palette.ansi[v - 259];
                        Some((((base >> 16) & 0xff) * 2 / 3 << 16) | (((base >> 8) & 0xff) * 2 / 3 << 8) | ((base & 0xff) * 2 / 3))
                    }
                    _ => Some(self.palette.fg),
                }
            }
        }
    }

    pub fn frame(&self) -> Frame {
        let content = self.term.renderable_content();
        let display_offset = content.display_offset;
        let selection = content.selection;
        let colors = content.colors;
        let cursor = content.cursor;
        let mode = content.mode;
        let mut lines: Vec<Vec<RenderCell>> = (0..self.size.rows).map(|_| Vec::new()).collect();
        let active = self.active_search.and_then(|i| self.search_matches.get(i)).copied();

        for indexed in content.display_iter {
            let point = indexed.point;
            let Some(vp) = alacritty_terminal::term::point_to_viewport(display_offset, point) else { continue };
            if vp.line >= self.size.rows {
                continue;
            }
            let cell = indexed.cell;
            if cell.flags.contains(Flags::WIDE_CHAR_SPACER) || cell.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER) {
                continue;
            }
            let bold = cell.flags.contains(Flags::BOLD);
            let mut fg = self.resolve(cell.fg, true, bold, colors).unwrap_or(self.palette.fg);
            let mut bg = self.resolve(cell.bg, false, false, colors);
            if cell.flags.contains(Flags::INVERSE) {
                let new_bg = fg;
                fg = bg.unwrap_or(self.palette.bg);
                bg = Some(new_bg);
            }
            if cell.flags.contains(Flags::DIM) {
                fg = (((fg >> 16) & 0xff) * 2 / 3 << 16) | (((fg >> 8) & 0xff) * 2 / 3 << 8) | ((fg & 0xff) * 2 / 3);
            }
            let selected = selection.is_some_and(|s| s.contains(point));
            if selected {
                bg = Some(self.palette.selection_bg);
                if let Some(sf) = self.palette.selection_fg {
                    fg = sf;
                }
            }
            let mut search = 0u8;
            if !self.search_matches.is_empty() {
                let hit = |m: &SearchMatch| m.start.line == point.line && point.column >= m.start.column && point.column <= m.end.column;
                if active.is_some_and(|m| hit(&m)) {
                    search = 2;
                } else if self.search_matches.iter().any(hit) {
                    search = 1;
                }
                if search == 2 {
                    bg = Some(self.palette.search_active_bg);
                    fg = 0x000000;
                } else if search == 1 && !selected {
                    bg = Some(self.palette.search_bg);
                }
            }
            let hidden = cell.flags.contains(Flags::HIDDEN);
            let mut text = String::new();
            if !hidden {
                text.push(if cell.c == '\0' { ' ' } else { cell.c });
                if let Some(zw) = cell.zerowidth() {
                    text.extend(zw.iter());
                }
            } else {
                text.push(' ');
            }
            let default_bg = matches!(cell.bg, Color::Named(NamedColor::Background)) && !cell.flags.contains(Flags::INVERSE);
            if default_bg && !selected && search == 0 {
                bg = None;
            }
            lines[vp.line].push(RenderCell {
                col: vp.column.0,
                text,
                fg,
                bg,
                bold,
                italic: cell.flags.contains(Flags::ITALIC),
                underline: cell.flags.intersects(Flags::ALL_UNDERLINES),
                strikeout: cell.flags.contains(Flags::STRIKEOUT),
                wide: cell.flags.contains(Flags::WIDE_CHAR),
                selected,
                search,
            });
        }

        let cursor_kind = if !mode.contains(TermMode::SHOW_CURSOR) || display_offset != 0 {
            CursorKind::Hidden
        } else {
            match cursor.shape {
                CursorShape::Hidden => CursorKind::Hidden,
                CursorShape::Block | CursorShape::HollowBlock => CursorKind::Block,
                CursorShape::Underline => CursorKind::Underline,
                CursorShape::Beam => CursorKind::Beam,
            }
        };
        let (cursor_row, cursor_col) = alacritty_terminal::term::point_to_viewport(display_offset, cursor.point)
            .map(|p| (p.line, p.column.0))
            .unwrap_or((0, 0));
        Frame {
            cols: self.size.cols,
            rows: self.size.rows,
            lines,
            cursor_col,
            cursor_row,
            cursor: cursor_kind,
            display_offset,
            history: self.history_size(),
        }
    }

    /// Plain text of the visible screen (tests).
    pub fn screen_text(&self) -> String {
        let f = self.frame();
        f.lines
            .iter()
            .map(|line| {
                let mut s = String::new();
                let mut col = 0;
                for c in line {
                    while col < c.col {
                        s.push(' ');
                        col += 1;
                    }
                    s.push_str(&c.text);
                    col += if c.wide { 2 } else { 1 };
                }
                s.trim_end().to_string()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

// ---------------- key encoding ----------------

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Mods {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
}

impl Mods {
    /// xterm modifier parameter: 1 + shift + 2*alt + 4*ctrl.
    pub fn param(self) -> u8 {
        1 + self.shift as u8 + 2 * self.alt as u8 + 4 * self.ctrl as u8
    }
    pub fn any(self) -> bool {
        self.shift || self.alt || self.ctrl
    }
}

/// Encodes a non-text key. key uses DOM names ("ArrowUp", "Enter", "F5", "a").
/// Returns None when the key produces text that the hidden input delivers instead.
pub fn encode_key(key: &str, m: Mods, app_cursor: bool) -> Option<Vec<u8>> {
    let cursor = |c: char| -> Vec<u8> {
        if m.any() {
            format!("\x1b[1;{}{}", m.param(), c).into_bytes()
        } else if app_cursor {
            format!("\x1bO{c}").into_bytes()
        } else {
            format!("\x1b[{c}").into_bytes()
        }
    };
    let tilde = |n: u8| -> Vec<u8> {
        if m.any() {
            format!("\x1b[{};{}~", n, m.param()).into_bytes()
        } else {
            format!("\x1b[{}~", n).into_bytes()
        }
    };
    let meta = |b: Vec<u8>| -> Vec<u8> {
        if m.alt {
            let mut v = vec![0x1b];
            v.extend(b);
            v
        } else {
            b
        }
    };
    let out: Vec<u8> = match key {
        "ArrowUp" | "Up" => return Some(cursor('A')),
        "ArrowDown" | "Down" => return Some(cursor('B')),
        "ArrowRight" | "Right" => {
            if m.alt && !m.ctrl && !m.shift {
                return Some(b"\x1bf".to_vec());
            }
            return Some(cursor('C'));
        }
        "ArrowLeft" | "Left" => {
            if m.alt && !m.ctrl && !m.shift {
                return Some(b"\x1bb".to_vec());
            }
            return Some(cursor('D'));
        }
        "Home" => return Some(cursor('H')),
        "End" => return Some(cursor('F')),
        "Insert" => return Some(tilde(2)),
        "Delete" => return Some(tilde(3)),
        "PageUp" => return Some(tilde(5)),
        "PageDown" => return Some(tilde(6)),
        "Enter" => meta(b"\r".to_vec()),
        "Escape" => meta(b"\x1b".to_vec()),
        "Tab" => {
            if m.shift && !m.ctrl && !m.alt {
                b"\x1b[Z".to_vec()
            } else {
                meta(b"\t".to_vec())
            }
        }
        "Backspace" => {
            let b = if m.ctrl { 0x08 } else { 0x7f };
            meta(vec![b])
        }
        "F1" => return Some(fkey(0, m)),
        "F2" => return Some(fkey(1, m)),
        "F3" => return Some(fkey(2, m)),
        "F4" => return Some(fkey(3, m)),
        "F5" => return Some(fkey(4, m)),
        "F6" => return Some(fkey(5, m)),
        "F7" => return Some(fkey(6, m)),
        "F8" => return Some(fkey(7, m)),
        "F9" => return Some(fkey(8, m)),
        "F10" => return Some(fkey(9, m)),
        "F11" => return Some(fkey(10, m)),
        "F12" => return Some(fkey(11, m)),
        _ => {
            let mut chars = key.chars();
            let (Some(ch), None) = (chars.next(), chars.next()) else { return None };
            if m.ctrl {
                let lower = ch.to_ascii_lowercase();
                let b = match lower {
                    'a'..='z' => lower as u8 - b'a' + 1,
                    ' ' | '2' | '@' => 0,
                    '[' | '3' => 27,
                    '\\' | '4' => 28,
                    ']' | '5' => 29,
                    '^' | '6' => 30,
                    '_' | '7' | '/' | '-' => 31,
                    '8' | '?' => 127,
                    _ => return None,
                };
                meta(vec![b])
            } else if m.alt {
                let mut s = String::from("\x1b");
                s.push(ch);
                s.into_bytes()
            } else {
                return None;
            }
        }
    };
    Some(out)
}

fn fkey(i: usize, m: Mods) -> Vec<u8> {
    if i < 4 {
        let c = ['P', 'Q', 'R', 'S'][i];
        if m.any() {
            format!("\x1b[1;{}{}", m.param(), c).into_bytes()
        } else {
            format!("\x1bO{c}").into_bytes()
        }
    } else {
        let n = [15, 17, 18, 19, 20, 21, 23, 24][i - 4];
        if m.any() {
            format!("\x1b[{};{}~", n, m.param()).into_bytes()
        } else {
            format!("\x1b[{}~", n).into_bytes()
        }
    }
}

pub fn encode_paste(text: &str, bracketed: bool) -> Vec<u8> {
    let normalized = text.replace("\r\n", "\r").replace('\n', "\r");
    if bracketed {
        let cleaned = normalized.replace("\x1b[201~", "").replace("\x1b[200~", "");
        let mut out = b"\x1b[200~".to_vec();
        out.extend(cleaned.into_bytes());
        out.extend(b"\x1b[201~");
        out
    } else {
        normalized.into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_keys() {
        let none = Mods::default();
        assert_eq!(encode_key("ArrowUp", none, false).unwrap(), b"\x1b[A");
        assert_eq!(encode_key("ArrowUp", none, true).unwrap(), b"\x1bOA");
        assert_eq!(encode_key("ArrowLeft", Mods { ctrl: true, ..none }, false).unwrap(), b"\x1b[1;5D");
        assert_eq!(encode_key("o", Mods { ctrl: true, ..none }, false).unwrap(), vec![0x0f]);
        assert_eq!(encode_key("x", Mods { ctrl: true, ..none }, false).unwrap(), vec![0x18]);
        assert_eq!(encode_key("c", Mods { ctrl: true, ..none }, false).unwrap(), vec![0x03]);
        assert_eq!(encode_key("b", Mods { alt: true, ..none }, false).unwrap(), b"\x1bb");
        assert_eq!(encode_key("F5", none, false).unwrap(), b"\x1b[15~");
        assert_eq!(encode_key("F1", none, false).unwrap(), b"\x1bOP");
        assert_eq!(encode_key("Tab", Mods { shift: true, ..none }, false).unwrap(), b"\x1b[Z");
        assert_eq!(encode_key("Backspace", none, false).unwrap(), vec![0x7f]);
        assert_eq!(encode_key("Delete", none, false).unwrap(), b"\x1b[3~");
        assert_eq!(encode_key("Home", none, true).unwrap(), b"\x1bOH");
        assert_eq!(encode_key("PageUp", Mods { shift: true, ..none }, false).unwrap(), b"\x1b[5;2~");
        assert!(encode_key("a", none, false).is_none());
        assert_eq!(encode_paste("a\r\nb\n", true), b"\x1b[200~a\rb\r\x1b[201~");
        assert_eq!(encode_paste("x\ny", false), b"x\ry");
    }

    #[test]
    fn emulates_output_alt_screen_and_colors() {
        let mut e = Engine::new(20, 5, 100);
        e.feed_str("hello \x1b[31mred\x1b[0m\r\nsecond");
        let t = e.screen_text();
        assert!(t.starts_with("hello red"), "{t}");
        assert!(t.contains("second"));
        let f = e.frame();
        let red = f.lines[0].iter().find(|c| c.text == "r").unwrap();
        assert_eq!(red.fg, Palette::dark().ansi[1]);
        e.feed_str("\x1b[?1049h\x1b[Halt");
        assert!(e.alt_screen());
        assert!(e.screen_text().starts_with("alt"));
        e.feed_str("\x1b[?1049l");
        assert!(!e.alt_screen());
        assert!(e.screen_text().starts_with("hello red"));
    }

    #[test]
    fn answers_queries_and_tracks_modes() {
        let mut e = Engine::new(20, 5, 100);
        e.feed_str("\x1b[6n");
        let ev = e.take_events();
        assert!(ev.iter().any(|x| matches!(x, TermEvent::PtyWrite(s) if s.starts_with("\x1b[1;1R"))), "{ev:?}");
        e.feed_str("\x1b[?2004h\x1b[?1h\x1b[?1000h\x1b[?1006h");
        assert!(e.bracketed_paste());
        assert!(e.app_cursor());
        assert!(e.mouse_reporting());
        let r = e.mouse_report(0, 4, 2, true, false, false, false, false).unwrap();
        assert_eq!(r, b"\x1b[<0;5;3M");
        let r = e.mouse_report(0, 4, 2, false, false, false, false, false).unwrap();
        assert_eq!(r, b"\x1b[<0;5;3m");
        assert!(e.mouse_report(0, 4, 2, true, false, true, false, false).is_none(), "shift bypasses reporting");
        e.feed_str("\x1b]0;my title\x07");
        assert!(e.take_events().contains(&TermEvent::Title("my title".into())));
    }

    #[test]
    fn selection_scrollback_and_search() {
        let mut e = Engine::new(20, 3, 100);
        for i in 0..10 {
            e.feed_str(&format!("line {i} needle\r\n"));
        }
        assert!(e.history_size() > 0);
        e.scroll_lines(3);
        assert_eq!(e.display_offset(), 3);
        e.scroll_to_bottom();
        assert_eq!(e.display_offset(), 0);
        e.selection_start(0, 0, SelectionType::Lines, false);
        assert!(e.has_selection());
        let sel = e.selected_text().unwrap();
        assert!(sel.contains("line"), "{sel}");
        e.clear_selection();
        assert!(!e.has_selection());
        e.set_search("NEEDLE");
        assert_eq!(e.search_matches.len(), 10);
        let last = e.active_search.unwrap();
        e.prev_search();
        assert_eq!(e.active_search.unwrap(), last - 1);
        e.set_search("");
        assert!(e.search_matches.is_empty());
    }

    #[test]
    fn wide_chars_and_resize() {
        let mut e = Engine::new(10, 3, 10);
        e.feed_str("中文a");
        let f = e.frame();
        assert!(f.lines[0][0].wide);
        assert_eq!(f.lines[0][1].col, 2);
        e.resize(40, 10);
        assert_eq!((e.cols(), e.rows()), (40, 10));
        assert!(e.screen_text().starts_with("中文a"));
    }
}
