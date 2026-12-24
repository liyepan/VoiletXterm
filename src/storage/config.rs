use anyhow::Result;
use chrono::Timelike;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    System,
    Auto,
    Light,
    Dark,
}

impl ThemeMode {
    pub fn from_cli(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "system" => Some(Self::System),
            "auto" | "schedule" => Some(Self::Auto),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "跟随系统",
            Self::Auto => "按时间",
            Self::Light => "浅色",
            Self::Dark => "深色",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::System => "◐",
            Self::Auto => "◔",
            Self::Light => "☀",
            Self::Dark => "☾",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::System => Self::Auto,
            Self::Auto => Self::Light,
            Self::Light => Self::Dark,
            Self::Dark => Self::System,
        }
    }

    pub fn schedule_prefers_dark(hour: u32) -> bool {
        !(6..18).contains(&hour)
    }

    pub fn resolve_dark(self, system_dark: bool) -> bool {
        match self {
            Self::System => system_dark,
            Self::Auto => Self::schedule_prefers_dark(chrono::Local::now().hour()),
            Self::Light => false,
            Self::Dark => true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ColorSeed {
    #[default]
    Violet,
    Ocean,
    Emerald,
    Rose,
}

impl ColorSeed {
    pub const ALL: [Self; 4] = [Self::Violet, Self::Ocean, Self::Emerald, Self::Rose];

    pub fn label(self) -> &'static str {
        match self {
            Self::Violet => "紫罗兰",
            Self::Ocean => "深海蓝",
            Self::Emerald => "翡翠青",
            Self::Rose => "玫瑰金",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Violet => Self::Ocean,
            Self::Ocean => Self::Emerald,
            Self::Emerald => Self::Rose,
            Self::Rose => Self::Violet,
        }
    }

    pub fn swatch_rgb(self) -> u32 {
        match self {
            Self::Violet => 0x8b6eff,
            Self::Ocean => 0x4285f4,
            Self::Emerald => 0x26a67a,
            Self::Rose => 0xe0607e,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub theme_mode: ThemeMode,
    pub color_seed: ColorSeed,
    pub sidebar_width: f32,
    pub sidebar_visible: bool,
    pub terminal_font_family: String,
    pub terminal_font_size: f32,
    pub auto_copy_selection: bool,
    pub scrollback_lines: usize,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme_mode: ThemeMode::System,
            color_seed: ColorSeed::Violet,
            sidebar_width: 268.0,
            sidebar_visible: true,
            terminal_font_family: "JetBrains Mono NL".to_string(),
            terminal_font_size: 13.5,
            auto_copy_selection: false,
            scrollback_lines: 5000,
        }
    }
}

pub fn config_dir() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("VoiletXterm")
}

impl AppConfig {
    pub fn path() -> PathBuf {
        config_dir().join("config.json")
    }

    pub fn load() -> Self {
        Self::load_from(&Self::path())
    }

    pub fn load_from(path: &std::path::Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        let mut cfg: Self = serde_json::from_str(&raw).unwrap_or_default();
        cfg.sidebar_width = cfg.sidebar_width.clamp(190.0, 520.0);
        cfg.terminal_font_size = cfg.terminal_font_size.clamp(8.0, 36.0);
        cfg.scrollback_lines = cfg.scrollback_lines.clamp(500, 100_000);
        cfg
    }

    pub fn save(&self) -> Result<()> {
        self.save_to(&Self::path())
    }

    pub fn save_to(&self, path: &std::path::Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        fs::write(path, json)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule_dark_hours() {
        assert!(ThemeMode::schedule_prefers_dark(0));
        assert!(ThemeMode::schedule_prefers_dark(5));
        assert!(!ThemeMode::schedule_prefers_dark(6));
        assert!(!ThemeMode::schedule_prefers_dark(12));
        assert!(!ThemeMode::schedule_prefers_dark(17));
        assert!(ThemeMode::schedule_prefers_dark(18));
        assert!(ThemeMode::schedule_prefers_dark(23));
    }

    #[test]
    fn config_roundtrip_with_color_seed() {
        let dir = std::env::temp_dir().join(format!("vx_cfg_test_{}", std::process::id()));
        let path = dir.join("config.json");
        let cfg = AppConfig {
            theme_mode: ThemeMode::Light,
            color_seed: ColorSeed::Ocean,
            sidebar_width: 300.0,
            terminal_font_size: 15.0,
            auto_copy_selection: true,
            ..Default::default()
        };
        cfg.save_to(&path).unwrap();
        let loaded = AppConfig::load_from(&path);
        assert_eq!(loaded.theme_mode, ThemeMode::Light);
        assert_eq!(loaded.color_seed, ColorSeed::Ocean);
        assert_eq!(loaded.sidebar_width, 300.0);
        assert_eq!(loaded.terminal_font_size, 15.0);
        assert!(loaded.auto_copy_selection);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn color_seed_cycles_through_all_seeds() {
        let mut s = ColorSeed::Violet;
        let mut seen = Vec::new();
        for _ in 0..4 {
            seen.push(s);
            s = s.next();
        }
        assert_eq!(seen, ColorSeed::ALL);
        assert_eq!(s, ColorSeed::Violet);
    }
}
