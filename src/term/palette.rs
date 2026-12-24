use alacritty_terminal::vte::ansi::{Color, NamedColor, Rgb};
use gpui::{rgba, Hsla};

pub const TERM_BG_RGB: (u8, u8, u8) = (0x12, 0x14, 0x1a);
pub const TERM_FG_RGB: (u8, u8, u8) = (0xe6, 0xed, 0xf3);
pub const TERM_CURSOR_RGB: (u8, u8, u8) = (0x8b, 0x73, 0xff);
pub const TERM_SELECTION_RGBA: u32 = 0x7c5cff55;
pub const TERM_SEARCH_MATCH_RGBA: u32 = 0xd99b2666;
pub const TERM_SEARCH_ACTIVE_RGBA: u32 = 0xf59e0bcc;

const ANSI_16: [(u8, u8, u8); 16] = [
    (0x1e, 0x22, 0x2a), // Black
    (0xe0, 0x6c, 0x75), // Red
    (0x98, 0xc3, 0x79), // Green
    (0xe5, 0xc0, 0x7b), // Yellow
    (0x61, 0xaf, 0xef), // Blue
    (0xc6, 0x78, 0xdd), // Magenta
    (0x56, 0xb6, 0xc2), // Cyan
    (0xd0, 0xd7, 0xde), // White
    (0x5c, 0x63, 0x70), // BrightBlack
    (0xff, 0x7b, 0x86), // BrightRed
    (0xb5, 0xe8, 0x90), // BrightGreen
    (0xff, 0xd6, 0x8a), // BrightYellow
    (0x79, 0xc0, 0xff), // BrightBlue
    (0xd8, 0x96, 0xff), // BrightMagenta
    (0x70, 0xd6, 0xe3), // BrightCyan
    (0xff, 0xff, 0xff), // BrightWhite
];

pub fn rgb_to_hsla(r: u8, g: u8, b: u8) -> Hsla {
    let hex = ((r as u32) << 24) | ((g as u32) << 16) | ((b as u32) << 8) | 0xff;
    rgba(hex).into()
}

pub fn term_bg() -> Hsla {
    rgb_to_hsla(TERM_BG_RGB.0, TERM_BG_RGB.1, TERM_BG_RGB.2)
}

#[allow(dead_code)]
pub fn term_fg() -> Hsla {
    rgb_to_hsla(TERM_FG_RGB.0, TERM_FG_RGB.1, TERM_FG_RGB.2)
}

pub fn term_cursor() -> Hsla {
    rgb_to_hsla(TERM_CURSOR_RGB.0, TERM_CURSOR_RGB.1, TERM_CURSOR_RGB.2)
}

pub fn resolve_color(color: Color) -> (u8, u8, u8) {
    match color {
        Color::Spec(Rgb { r, g, b }) => (r, g, b),
        Color::Named(named) => match named {
            NamedColor::Black | NamedColor::DimBlack => ANSI_16[0],
            NamedColor::Red | NamedColor::DimRed => ANSI_16[1],
            NamedColor::Green | NamedColor::DimGreen => ANSI_16[2],
            NamedColor::Yellow | NamedColor::DimYellow => ANSI_16[3],
            NamedColor::Blue | NamedColor::DimBlue => ANSI_16[4],
            NamedColor::Magenta | NamedColor::DimMagenta => ANSI_16[5],
            NamedColor::Cyan | NamedColor::DimCyan => ANSI_16[6],
            NamedColor::White | NamedColor::DimWhite => ANSI_16[7],
            NamedColor::BrightBlack => ANSI_16[8],
            NamedColor::BrightRed => ANSI_16[9],
            NamedColor::BrightGreen => ANSI_16[10],
            NamedColor::BrightYellow => ANSI_16[11],
            NamedColor::BrightBlue => ANSI_16[12],
            NamedColor::BrightMagenta => ANSI_16[13],
            NamedColor::BrightCyan => ANSI_16[14],
            NamedColor::BrightWhite => ANSI_16[15],
            NamedColor::Foreground | NamedColor::BrightForeground | NamedColor::DimForeground => {
                TERM_FG_RGB
            }
            NamedColor::Background => TERM_BG_RGB,
            NamedColor::Cursor => TERM_CURSOR_RGB,
        },
        Color::Indexed(idx) => {
            if idx < 16 {
                ANSI_16[idx as usize]
            } else if idx < 232 {
                let n = idx - 16;
                let r = n / 36;
                let g = (n % 36) / 6;
                let b = n % 6;
                let scale = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
                (scale(r), scale(g), scale(b))
            } else {
                let gray = 8 + (idx - 232) * 10;
                (gray, gray, gray)
            }
        }
    }
}
