//! Data model, field-compatible with the Kotlin v2.x JSON files.
use serde::{Deserialize, Serialize};

pub const APP_NAME: &str = "VoiletXterm";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Protocol {
    #[default]
    SSH,
    TELNET,
    SERIAL,
}

impl Protocol {
    pub const ALL_PROTOCOLS: [Protocol; 3] = [Protocol::SSH, Protocol::TELNET, Protocol::SERIAL];
    pub fn display_name(self) -> &'static str {
        match self {
            Protocol::SSH => "SSH",
            Protocol::TELNET => "Telnet",
            Protocol::SERIAL => "串口",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    SYSTEM,
    AUTO,
    LIGHT,
    DARK,
}

impl ThemeMode {
    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::SYSTEM => "跟随系统",
            ThemeMode::AUTO => "按时间自动 (06:00–18:00)",
            ThemeMode::LIGHT => "浅色",
            ThemeMode::DARK => "深色",
        }
    }
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_lowercase().as_str() {
            "system" => Some(ThemeMode::SYSTEM),
            "auto" => Some(ThemeMode::AUTO),
            "light" => Some(ThemeMode::LIGHT),
            "dark" => Some(ThemeMode::DARK),
            _ => None,
        }
    }
    pub const ALL: [ThemeMode; 4] = [ThemeMode::SYSTEM, ThemeMode::AUTO, ThemeMode::LIGHT, ThemeMode::DARK];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SeedPalette {
    #[default]
    VIOLET,
    OCEAN,
    EMERALD,
    ROSE,
}

impl SeedPalette {
    pub fn label(self) -> &'static str {
        match self {
            SeedPalette::VIOLET => "紫罗兰",
            SeedPalette::OCEAN => "深海蓝",
            SeedPalette::EMERALD => "翡翠青",
            SeedPalette::ROSE => "玫瑰金",
        }
    }
    pub fn accent(self) -> u32 {
        match self {
            SeedPalette::VIOLET => 0x6750A4,
            SeedPalette::OCEAN => 0x0061A4,
            SeedPalette::EMERALD => 0x006C4C,
            SeedPalette::ROSE => 0x984061,
        }
    }
    pub const ALL: [SeedPalette; 4] = [SeedPalette::VIOLET, SeedPalette::OCEAN, SeedPalette::EMERALD, SeedPalette::ROSE];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SerialParity {
    #[default]
    NONE,
    EVEN,
    ODD,
}

impl SerialParity {
    pub fn label(self) -> &'static str {
        match self {
            SerialParity::NONE => "None",
            SerialParity::EVEN => "Even",
            SerialParity::ODD => "Odd",
        }
    }
    pub fn letter(self) -> char {
        match self {
            SerialParity::NONE => 'N',
            SerialParity::EVEN => 'E',
            SerialParity::ODD => 'O',
        }
    }
    pub const ALL: [SerialParity; 3] = [SerialParity::NONE, SerialParity::EVEN, SerialParity::ODD];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SerialFlowControl {
    #[default]
    NONE,
    RTS_CTS,
    XON_XOFF,
}

impl SerialFlowControl {
    pub fn label(self) -> &'static str {
        match self {
            SerialFlowControl::NONE => "None",
            SerialFlowControl::RTS_CTS => "RTS/CTS",
            SerialFlowControl::XON_XOFF => "XON/XOFF",
        }
    }
    pub const ALL: [SerialFlowControl; 3] = [SerialFlowControl::NONE, SerialFlowControl::RTS_CTS, SerialFlowControl::XON_XOFF];
}

fn d_port() -> i32 { 22 }
fn d_baud() -> i32 { 115200 }
fn d_data_bits() -> i32 { 8 }
fn d_stop_bits() -> i32 { 1 }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SessionProfile {
    pub id: String,
    pub name: String,
    pub protocol: Protocol,
    pub host: String,
    #[serde(default = "d_port")]
    pub port: i32,
    pub username: String,
    pub identity_file: String,
    pub extra_ssh_args: String,
    pub has_saved_password: bool,
    pub serial_port: String,
    #[serde(default = "d_baud")]
    pub baud_rate: i32,
    #[serde(default = "d_data_bits")]
    pub data_bits: i32,
    pub parity: SerialParity,
    #[serde(default = "d_stop_bits")]
    pub stop_bits: i32,
    pub flow_control: SerialFlowControl,
    pub local_echo: bool,
    pub group: String,
    pub last_used_at: i64,
}

impl Default for SessionProfile {
    fn default() -> Self {
        Self {
            id: new_id(),
            name: String::new(),
            protocol: Protocol::SSH,
            host: String::new(),
            port: 22,
            username: String::new(),
            identity_file: String::new(),
            extra_ssh_args: String::new(),
            has_saved_password: false,
            serial_port: String::new(),
            baud_rate: 115200,
            data_bits: 8,
            parity: SerialParity::NONE,
            stop_bits: 1,
            flow_control: SerialFlowControl::NONE,
            local_echo: false,
            group: String::new(),
            last_used_at: 0,
        }
    }
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

impl SessionProfile {
    pub fn effective_title(&self) -> String {
        if !self.name.trim().is_empty() {
            return self.name.trim().to_string();
        }
        match self.protocol {
            Protocol::SSH => {
                let user_prefix = if !self.username.trim().is_empty() { format!("{}@", self.username) } else { String::new() };
                let port_suffix = if self.port != 22 && self.port > 0 { format!(":{}", self.port) } else { String::new() };
                let host = if self.host.trim().is_empty() { "ssh" } else { self.host.as_str() };
                format!("{user_prefix}{host}{port_suffix}")
            }
            Protocol::TELNET => {
                let port_suffix = if self.port != 23 && self.port > 0 { format!(":{}", self.port) } else { String::new() };
                let host = if self.host.trim().is_empty() { "host" } else { self.host.as_str() };
                format!("telnet://{host}{port_suffix}")
            }
            Protocol::SERIAL => {
                let p = if self.serial_port.trim().is_empty() { "serial" } else { self.serial_port.as_str() };
                format!("{p}@{}", self.baud_rate)
            }
        }
    }

    pub fn subtitle(&self) -> String {
        match self.protocol {
            Protocol::SSH => {
                let user_part = if !self.username.trim().is_empty() { format!("{}@", self.username) } else { String::new() };
                format!("{user_part}{}:{}", self.host, self.port)
            }
            Protocol::TELNET => format!("{}:{}", self.host, self.port),
            Protocol::SERIAL => format!("{} · {} {}{}{}", self.serial_port, self.baud_rate, self.data_bits, self.parity.letter(), self.stop_bits),
        }
    }
}

fn d_font_family() -> String { "JetBrains Mono NL".into() }
fn d_font_size() -> f32 { 14.0 }
fn d_scrollback() -> i32 { 5000 }
fn d_true() -> bool { true }
fn d_sidebar_width() -> f32 { 268.0 }
fn d_window_w() -> f32 { 1280.0 }
fn d_window_h() -> f32 { 820.0 }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    pub theme_mode: ThemeMode,
    pub seed_palette: SeedPalette,
    #[serde(default = "d_font_family")]
    pub font_family: String,
    #[serde(default = "d_font_size")]
    pub font_size_sp: f32,
    #[serde(default = "d_scrollback")]
    pub scrollback_lines: i32,
    #[serde(default = "d_true")]
    pub auto_copy_on_select: bool,
    #[serde(default = "d_true")]
    pub sidebar_visible: bool,
    #[serde(default = "d_sidebar_width")]
    pub sidebar_width_dp: f32,
    #[serde(default = "d_window_w")]
    pub window_width_dp: f32,
    #[serde(default = "d_window_h")]
    pub window_height_dp: f32,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme_mode: ThemeMode::SYSTEM,
            seed_palette: SeedPalette::VIOLET,
            font_family: d_font_family(),
            font_size_sp: 14.0,
            scrollback_lines: 5000,
            auto_copy_on_select: true,
            sidebar_visible: true,
            sidebar_width_dp: 268.0,
            window_width_dp: 1280.0,
            window_height_dp: 820.0,
        }
    }
}
