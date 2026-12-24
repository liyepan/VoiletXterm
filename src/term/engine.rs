use crate::term::palette::{resolve_color, TERM_BG_RGB, TERM_FG_RGB};
use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::vte::ansi::{CursorShape, Processor};
use parking_lot::Mutex;
use std::sync::Arc;

#[derive(Debug, Clone, Copy)]
pub struct TermSize {
    pub cols: usize,
    pub rows: usize,
}

impl Dimensions for TermSize {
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

#[derive(Default)]
struct EventBridge {
    title: Mutex<Option<String>>,
    pty_writes: Mutex<Vec<Vec<u8>>>,
}

#[derive(Clone, Default)]
struct BridgeHandle(Arc<EventBridge>);

impl EventListener for BridgeHandle {
    fn send_event(&self, event: Event) {
        match event {
            Event::Title(t) => {
                *self.0.title.lock() = Some(t);
            }
            Event::ResetTitle => {
                *self.0.title.lock() = None;
            }
            Event::PtyWrite(s) => {
                self.0.pty_writes.lock().push(s.into_bytes());
            }
            _ => {}
        }
    }
}

#[derive(Debug, Clone)]
pub struct RenderCell {
    pub c: char,
    pub fg: (u8, u8, u8),
    pub bg: (u8, u8, u8),
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub wide: bool,
    pub wide_spacer: bool,
}

#[derive(Debug, Clone)]
pub struct RenderSnapshot {
    pub cols: usize,
    pub rows: usize,
    pub cells: Vec<Vec<RenderCell>>,
    pub cursor_col: usize,
    pub cursor_row: usize,
    pub cursor_visible: bool,
    pub cursor_shape: CursorShape,
    pub display_offset: usize,
    #[allow(dead_code)]
    pub history_size: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridPos {
    pub row: usize,
    pub col: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchMatch {
    /// Absolute line index in alacritty grid (negative = scrollback, 0..rows = screen).
    pub line: i32,
    pub col_start: usize,
    pub col_end: usize,
}

pub struct TerminalEngine {
    term: Term<BridgeHandle>,
    parser: Processor,
    bridge: BridgeHandle,
    cols: usize,
    rows: usize,
}

impl TerminalEngine {
    pub fn new(cols: usize, rows: usize, scrollback: usize) -> Self {
        let cols = cols.max(2);
        let rows = rows.max(1);
        let mut config = Config::default();
        config.scrolling_history = scrollback;
        let bridge = BridgeHandle::default();
        let term = Term::new(config, &TermSize { cols, rows }, bridge.clone());
        Self {
            term,
            parser: Processor::new(),
            bridge,
            cols,
            rows,
        }
    }

    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        self.parser.advance(&mut self.term, bytes);
        let mut writes = self.bridge.0.pty_writes.lock();
        std::mem::take(&mut *writes)
    }

    pub fn title(&self) -> Option<String> {
        self.bridge.0.title.lock().clone()
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        let cols = cols.max(2);
        let rows = rows.max(1);
        if cols == self.cols && rows == self.rows {
            return;
        }
        self.cols = cols;
        self.rows = rows;
        self.term.resize(TermSize { cols, rows });
    }

    pub fn cols(&self) -> usize {
        self.cols
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn scroll_display(&mut self, delta: i32) {
        self.term.scroll_display(Scroll::Delta(delta));
    }

    pub fn scroll_to_bottom(&mut self) {
        self.term.scroll_display(Scroll::Bottom);
    }

    pub fn scroll_to_line(&mut self, abs_line: i32) {
        let target_offset = if abs_line < 0 {
            (-abs_line) as usize
        } else {
            0
        };
        let current = self.term.grid().display_offset();
        let delta = target_offset as i32 - current as i32;
        if delta != 0 {
            self.term.scroll_display(Scroll::Delta(delta));
        }
    }

    #[allow(dead_code)]
    pub fn display_offset(&self) -> usize {
        self.term.grid().display_offset()
    }

    #[allow(dead_code)]
    pub fn mode(&self) -> TermMode {
        *self.term.mode()
    }

    pub fn snapshot(&self) -> RenderSnapshot {
        let grid = self.term.grid();
        let display_offset = grid.display_offset();
        let history_size = grid.history_size();
        let mut cells = Vec::with_capacity(self.rows);

        for view_row in 0..self.rows {
            let line_idx = Line(view_row as i32 - display_offset as i32);
            let mut row_cells = Vec::with_capacity(self.cols);
            for col in 0..self.cols {
                let cell = &grid[Point::new(line_idx, Column(col))];
                let flags = cell.flags;
                let mut fg = resolve_color(cell.fg);
                let mut bg = resolve_color(cell.bg);
                if flags.contains(Flags::INVERSE) {
                    std::mem::swap(&mut fg, &mut bg);
                }
                if flags.contains(Flags::DIM) {
                    fg = (
                        (fg.0 as u16 * 2 / 3) as u8,
                        (fg.1 as u16 * 2 / 3) as u8,
                        (fg.2 as u16 * 2 / 3) as u8,
                    );
                }
                if flags.contains(Flags::HIDDEN) {
                    fg = bg;
                }
                row_cells.push(RenderCell {
                    c: if cell.c == '\0' { ' ' } else { cell.c },
                    fg,
                    bg,
                    bold: flags.contains(Flags::BOLD),
                    italic: flags.contains(Flags::ITALIC),
                    underline: flags.intersects(
                        Flags::UNDERLINE
                            | Flags::DOUBLE_UNDERLINE
                            | Flags::UNDERCURL
                            | Flags::DOTTED_UNDERLINE
                            | Flags::DASHED_UNDERLINE,
                    ),
                    strikethrough: flags.contains(Flags::STRIKEOUT),
                    wide: flags.contains(Flags::WIDE_CHAR),
                    wide_spacer: flags.contains(Flags::WIDE_CHAR_SPACER),
                });
            }
            cells.push(row_cells);
        }

        let content = self.term.renderable_content();
        let cursor = content.cursor;
        let cursor_row_i32 = cursor.point.line.0 + display_offset as i32;
        let cursor_in_view = cursor_row_i32 >= 0 && (cursor_row_i32 as usize) < self.rows;
        let cursor_visible = cursor_in_view
            && cursor.shape != CursorShape::Hidden
            && self.term.mode().contains(TermMode::SHOW_CURSOR);

        RenderSnapshot {
            cols: self.cols,
            rows: self.rows,
            cells,
            cursor_col: cursor.point.column.0.min(self.cols.saturating_sub(1)),
            cursor_row: cursor_row_i32.max(0) as usize,
            cursor_visible,
            cursor_shape: cursor.shape,
            display_offset,
            history_size,
        }
    }

    pub fn extract_text(&self, start: GridPos, end: GridPos) -> String {
        let (a, b) = normalize_range(start, end);
        let snap = self.snapshot();
        let mut lines = Vec::new();
        for row in a.row..=b.row.min(snap.rows.saturating_sub(1)) {
            let c_start = if row == a.row { a.col } else { 0 };
            let c_end = if row == b.row {
                b.col.min(snap.cols.saturating_sub(1))
            } else {
                snap.cols.saturating_sub(1)
            };
            let mut s = String::new();
            for col in c_start..=c_end {
                let cell = &snap.cells[row][col];
                if !cell.wide_spacer {
                    s.push(cell.c);
                }
            }
            lines.push(s.trim_end_matches(' ').to_string());
        }
        lines.join("\n")
    }

    pub fn word_bounds_at(&self, pos: GridPos) -> (GridPos, GridPos) {
        let snap = self.snapshot();
        if pos.row >= snap.rows || pos.col >= snap.cols {
            return (pos, pos);
        }
        let is_word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | ':' | '~');
        let row = &snap.cells[pos.row];
        if !is_word(row[pos.col].c) {
            return (pos, pos);
        }
        let mut left = pos.col;
        while left > 0 && is_word(row[left - 1].c) {
            left -= 1;
        }
        let mut right = pos.col;
        while right + 1 < snap.cols && is_word(row[right + 1].c) {
            right += 1;
        }
        (
            GridPos { row: pos.row, col: left },
            GridPos { row: pos.row, col: right },
        )
    }

    pub fn search(&self, query: &str) -> Vec<SearchMatch> {
        let q = query.trim();
        if q.is_empty() {
            return Vec::new();
        }
        let needle = q.to_lowercase();
        let grid = self.term.grid();
        let history = grid.history_size() as i32;
        let mut matches = Vec::new();

        for line_i in -history..(self.rows as i32) {
            let mut line_chars: Vec<(usize, char)> = Vec::with_capacity(self.cols);
            for col in 0..self.cols {
                let cell = &grid[Point::new(Line(line_i), Column(col))];
                if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                    continue;
                }
                let ch = if cell.c == '\0' { ' ' } else { cell.c };
                line_chars.push((col, ch));
            }
            let lower: String = line_chars.iter().map(|(_, c)| *c).collect::<String>().to_lowercase();
            let mut search_from = 0usize;
            while let Some(byte_idx) = lower[search_from..].find(&needle) {
                let abs_byte = search_from + byte_idx;
                let char_start = lower[..abs_byte].chars().count();
                let char_len = needle.chars().count();
                if char_start < line_chars.len() && char_len > 0 {
                    let col_start = line_chars[char_start].0;
                    let end_char_idx = (char_start + char_len - 1).min(line_chars.len() - 1);
                    let col_end = line_chars[end_char_idx].0;
                    matches.push(SearchMatch {
                        line: line_i,
                        col_start,
                        col_end,
                    });
                }
                search_from = abs_byte + needle.len().max(1);
                if search_from >= lower.len() {
                    break;
                }
            }
        }
        matches
    }

    pub fn encode_key(
        &self,
        key: &str,
        key_char: Option<&str>,
        ctrl: bool,
        alt: bool,
        shift: bool,
    ) -> Option<Vec<u8>> {
        let app_cursor = self.term.mode().contains(TermMode::APP_CURSOR);

        let mod_bits = (if shift { 1 } else { 0 })
            + (if alt { 2 } else { 0 })
            + (if ctrl { 4 } else { 0 });
        let mod_param = if mod_bits > 0 { Some(1 + mod_bits) } else { None };

        let seq: Option<Vec<u8>> = match key {
            "enter" => Some(b"\r".to_vec()),
            "tab" => Some(if shift { b"\x1b[Z".to_vec() } else { b"\t".to_vec() }),
            "backspace" => Some(if alt { b"\x1b\x7f".to_vec() } else { vec![0x7f] }),
            "escape" => Some(vec![0x1b]),
            "space" => {
                if ctrl {
                    Some(vec![0x00])
                } else if alt {
                    Some(b"\x1b ".to_vec())
                } else {
                    Some(b" ".to_vec())
                }
            }
            "up" => Some(encode_cursor('A', app_cursor, mod_param)),
            "down" => Some(encode_cursor('B', app_cursor, mod_param)),
            "right" => Some(encode_cursor('C', app_cursor, mod_param)),
            "left" => Some(encode_cursor('D', app_cursor, mod_param)),
            "home" => Some(encode_cursor('H', app_cursor, mod_param)),
            "end" => Some(encode_cursor('F', app_cursor, mod_param)),
            "insert" => Some(encode_tilde(2, mod_param)),
            "delete" => Some(encode_tilde(3, mod_param)),
            "pageup" => Some(encode_tilde(5, mod_param)),
            "pagedown" => Some(encode_tilde(6, mod_param)),
            "f1" => Some(encode_ss3_or_csi('P', mod_param)),
            "f2" => Some(encode_ss3_or_csi('Q', mod_param)),
            "f3" => Some(encode_ss3_or_csi('R', mod_param)),
            "f4" => Some(encode_ss3_or_csi('S', mod_param)),
            "f5" => Some(encode_tilde(15, mod_param)),
            "f6" => Some(encode_tilde(17, mod_param)),
            "f7" => Some(encode_tilde(18, mod_param)),
            "f8" => Some(encode_tilde(19, mod_param)),
            "f9" => Some(encode_tilde(20, mod_param)),
            "f10" => Some(encode_tilde(21, mod_param)),
            "f11" => Some(encode_tilde(23, mod_param)),
            "f12" => Some(encode_tilde(24, mod_param)),
            _ => None,
        };

        if seq.is_some() {
            return seq;
        }

        if ctrl && key.len() == 1 {
            let ch = key.as_bytes()[0];
            let ctrl_byte = match ch {
                b'a'..=b'z' => Some(ch - b'a' + 1),
                b'A'..=b'Z' => Some(ch - b'A' + 1),
                b'[' | b'3' => Some(0x1b),
                b'\\' | b'4' => Some(0x1c),
                b']' | b'5' => Some(0x1d),
                b'^' | b'6' => Some(0x1e),
                b'_' | b'7' => Some(0x1f),
                b'@' | b'2' => Some(0x00),
                _ => None,
            };
            if let Some(b) = ctrl_byte {
                return if alt { Some(vec![0x1b, b]) } else { Some(vec![b]) };
            }
        }

        if let Some(text) = key_char {
            if !text.is_empty() && !ctrl {
                let mut out = Vec::new();
                if alt {
                    out.push(0x1b);
                }
                out.extend_from_slice(text.as_bytes());
                return Some(out);
            }
        }

        if key.len() == 1 && !ctrl {
            let mut out = Vec::new();
            if alt {
                out.push(0x1b);
            }
            out.extend_from_slice(key.as_bytes());
            return Some(out);
        }

        None
    }
}

fn encode_cursor(letter: char, app_cursor: bool, mod_param: Option<u8>) -> Vec<u8> {
    if let Some(m) = mod_param {
        format!("\x1b[1;{m}{letter}").into_bytes()
    } else if app_cursor {
        format!("\x1bO{letter}").into_bytes()
    } else {
        format!("\x1b[{letter}").into_bytes()
    }
}

fn encode_ss3_or_csi(letter: char, mod_param: Option<u8>) -> Vec<u8> {
    if let Some(m) = mod_param {
        format!("\x1b[1;{m}{letter}").into_bytes()
    } else {
        format!("\x1bO{letter}").into_bytes()
    }
}

fn encode_tilde(code: u8, mod_param: Option<u8>) -> Vec<u8> {
    if let Some(m) = mod_param {
        format!("\x1b[{code};{m}~").into_bytes()
    } else {
        format!("\x1b[{code}~").into_bytes()
    }
}

pub fn normalize_range(a: GridPos, b: GridPos) -> (GridPos, GridPos) {
    if (a.row, a.col) <= (b.row, b.col) {
        (a, b)
    } else {
        (b, a)
    }
}

#[allow(dead_code)]
pub fn default_colors() -> ((u8, u8, u8), (u8, u8, u8)) {
    (TERM_FG_RGB, TERM_BG_RGB)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vt100_colors_osc_and_scrollback() {
        let mut eng = TerminalEngine::new(40, 10, 5000);
        eng.feed(b"\x1b]2;My Remote Host\x07");
        eng.feed(b"\x1b[38;2;255;128;0mHello \xe4\xb8\xad\xe6\x96\x87\x1b[0m\r\n");
        assert_eq!(eng.title().as_deref(), Some("My Remote Host"));

        let snap = eng.snapshot();
        assert_eq!(snap.cells[0][0].c, 'H');
        assert_eq!(snap.cells[0][0].fg, (255, 128, 0));
        assert_eq!(snap.cells[0][6].c, '中');
        assert!(snap.cells[0][6].wide);
        assert!(snap.cells[0][7].wide_spacer);

        let matches = eng.search("hello");
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].line, 0);
        assert_eq!(matches[0].col_start, 0);
    }

    #[test]
    fn encodes_decckm_and_ctrl_keys() {
        let mut eng = TerminalEngine::new(80, 24, 1000);
        assert_eq!(eng.encode_key("up", None, false, false, false), Some(b"\x1b[A".to_vec()));
        eng.feed(b"\x1b[?1h");
        assert_eq!(eng.encode_key("up", None, false, false, false), Some(b"\x1bOA".to_vec()));
        assert_eq!(eng.encode_key("c", None, true, false, false), Some(vec![0x03]));
        assert_eq!(eng.encode_key("f5", None, false, false, false), Some(b"\x1b[15~".to_vec()));
    }
}
