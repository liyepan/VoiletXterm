use gpui::{rgba, Hsla};

#[derive(Debug, Clone, Copy)]
pub struct UiPalette {
    pub is_dark: bool,
    pub window_bg: Hsla,
    pub sidebar_bg: Hsla,
    pub topbar_bg: Hsla,
    pub panel_bg: Hsla,
    pub panel_hover: Hsla,
    pub panel_active: Hsla,
    pub input_bg: Hsla,
    pub border: Hsla,
    pub border_focus: Hsla,
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_fg: Hsla,
    pub danger: Hsla,
    pub danger_bg: Hsla,
    #[allow(dead_code)]
    pub success: Hsla,
    #[allow(dead_code)]
    pub warning: Hsla,
    pub badge_ssh_bg: Hsla,
    pub badge_ssh_fg: Hsla,
    pub badge_telnet_bg: Hsla,
    pub badge_telnet_fg: Hsla,
    pub badge_serial_bg: Hsla,
    pub badge_serial_fg: Hsla,
    pub modal_backdrop: Hsla,
}

fn hex(v: u32) -> Hsla {
    rgba((v << 8) | 0xff).into()
}

fn hexa(v: u32) -> Hsla {
    rgba(v).into()
}

impl UiPalette {
    pub fn dark() -> Self {
        Self {
            is_dark: true,
            window_bg: hex(0x16181f),
            sidebar_bg: hex(0x1b1e27),
            topbar_bg: hex(0x181b23),
            panel_bg: hex(0x222633),
            panel_hover: hex(0x2a2f3f),
            panel_active: hex(0x31374a),
            input_bg: hex(0x14171f),
            border: hex(0x2d3242),
            border_focus: hex(0x7c5cff),
            text_primary: hex(0xe8ecf5),
            text_secondary: hex(0xa8b1c7),
            text_muted: hex(0x6e778f),
            accent: hex(0x7c5cff),
            accent_hover: hex(0x9074ff),
            accent_fg: hex(0xffffff),
            danger: hex(0xf87171),
            danger_bg: hexa(0xf8717126),
            success: hex(0x4ade80),
            warning: hex(0xfbbf24),
            badge_ssh_bg: hexa(0x7c5cff2e),
            badge_ssh_fg: hex(0xb39dff),
            badge_telnet_bg: hexa(0x38bdf82e),
            badge_telnet_fg: hex(0x7dd3fc),
            badge_serial_bg: hexa(0x4ade802e),
            badge_serial_fg: hex(0x86efac),
            modal_backdrop: hexa(0x090b10aa),
        }
    }

    pub fn light() -> Self {
        Self {
            is_dark: false,
            window_bg: hex(0xf3f5f9),
            sidebar_bg: hex(0xe9edf5),
            topbar_bg: hex(0xedf0f7),
            panel_bg: hex(0xffffff),
            panel_hover: hex(0xe2e7f2),
            panel_active: hex(0xd7dff0),
            input_bg: hex(0xffffff),
            border: hex(0xd0d7e5),
            border_focus: hex(0x6b4eff),
            text_primary: hex(0x181c26),
            text_secondary: hex(0x4a5368),
            text_muted: hex(0x7a8399),
            accent: hex(0x6b4eff),
            accent_hover: hex(0x5b3ef0),
            accent_fg: hex(0xffffff),
            danger: hex(0xdc2626),
            danger_bg: hexa(0xdc26261f),
            success: hex(0x16a34a),
            warning: hex(0xd97706),
            badge_ssh_bg: hexa(0x6b4eff20),
            badge_ssh_fg: hex(0x5b3ef0),
            badge_telnet_bg: hexa(0x0284c720),
            badge_telnet_fg: hex(0x0369a1),
            badge_serial_bg: hexa(0x16a34a20),
            badge_serial_fg: hex(0x15803d),
            modal_backdrop: hexa(0x11152066),
        }
    }

    pub fn for_dark(dark: bool) -> Self {
        if dark {
            Self::dark()
        } else {
            Self::light()
        }
    }
}
