//! Material-inspired color scheme: four seed palettes, light and dark.
use nsh_core::prelude::*;

use crate::model::{SeedPalette, ThemeMode};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colors {
    pub dark: bool,
    pub primary: u32,
    pub on_primary: u32,
    pub primary_container: u32,
    pub on_primary_container: u32,
    pub secondary_container: u32,
    pub on_secondary_container: u32,
    pub background: u32,
    pub surface: u32,
    pub surface_container: u32,
    pub surface_container_high: u32,
    pub surface_container_highest: u32,
    pub on_surface: u32,
    pub on_surface_variant: u32,
    pub outline: u32,
    pub outline_variant: u32,
    pub error: u32,
    pub error_container: u32,
    pub on_error_container: u32,
    pub terminal_bg: u32,
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |shift: u32| {
        let x = ((a >> shift) & 0xff) as f32;
        let y = ((b >> shift) & 0xff) as f32;
        ((x + (y - x) * t).round() as u32) & 0xff
    };
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

pub fn c(v: u32) -> Rgba {
    rgb(v)
}

pub fn with_alpha(v: u32, alpha: u8) -> Rgba {
    rgba(((v & 0xffffff) << 8) | alpha as u32)
}

/// Resolves whether the UI is dark.
pub fn is_dark(mode: ThemeMode, system_dark: bool, hour: u32) -> bool {
    match mode {
        ThemeMode::SYSTEM => system_dark,
        ThemeMode::AUTO => !(6..18).contains(&hour),
        ThemeMode::LIGHT => false,
        ThemeMode::DARK => true,
    }
}

pub fn local_hour() -> u32 {
    #[cfg(unix)]
    {
        if let Ok(out) = std::process::Command::new("date").arg("+%H").output() {
            if let Ok(h) = String::from_utf8_lossy(&out.stdout).trim().parse::<u32>() {
                return h;
            }
        }
    }
    #[cfg(windows)]
    {
        if let Ok(out) = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", "(Get-Date).Hour"])
            .output()
        {
            if let Ok(h) = String::from_utf8_lossy(&out.stdout).trim().parse::<u32>() {
                return h;
            }
        }
    }
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    ((secs / 3600) % 24) as u32
}

pub fn colors(seed: SeedPalette, dark: bool) -> Colors {
    let accent = seed.accent();
    if dark {
        let primary = mix(accent, 0xFFFFFF, 0.55);
        let bg = mix(0x121016, accent, 0.06);
        Colors {
            dark: true,
            primary,
            on_primary: mix(accent, 0x000000, 0.55),
            primary_container: mix(accent, 0x000000, 0.35),
            on_primary_container: mix(accent, 0xFFFFFF, 0.8),
            secondary_container: mix(accent, 0x1C1A22, 0.55),
            on_secondary_container: mix(accent, 0xFFFFFF, 0.85),
            background: bg,
            surface: bg,
            surface_container: mix(0x1D1A23, accent, 0.08),
            surface_container_high: mix(0x26222E, accent, 0.10),
            surface_container_highest: mix(0x302B3A, accent, 0.12),
            on_surface: 0xE6E1E9,
            on_surface_variant: 0xCAC4D0,
            outline: 0x948F99,
            outline_variant: 0x49454F,
            error: 0xF2B8B5,
            error_container: 0x8C1D18,
            on_error_container: 0xF9DEDC,
            terminal_bg: mix(0x0F0D13, accent, 0.04),
        }
    } else {
        Colors {
            dark: false,
            primary: accent,
            on_primary: 0xFFFFFF,
            primary_container: mix(accent, 0xFFFFFF, 0.82),
            on_primary_container: mix(accent, 0x000000, 0.45),
            secondary_container: mix(accent, 0xFFFFFF, 0.78),
            on_secondary_container: mix(accent, 0x000000, 0.5),
            background: mix(0xFEF7FF, accent, 0.02),
            surface: mix(0xFEF7FF, accent, 0.02),
            surface_container: mix(0xF3EDF7, accent, 0.05),
            surface_container_high: mix(0xECE6F0, accent, 0.07),
            surface_container_highest: mix(0xE6E0E9, accent, 0.08),
            on_surface: 0x1D1B20,
            on_surface_variant: 0x49454F,
            outline: 0x79747E,
            outline_variant: 0xCAC4D0,
            error: 0xB3261E,
            error_container: 0xF9DEDC,
            on_error_container: 0x410E0B,
            terminal_bg: mix(0xFFFFFF, accent, 0.015),
        }
    }
}

pub fn terminal_palette(seed: SeedPalette, dark: bool) -> crate::term::Palette {
    let mut p = if dark { crate::term::Palette::dark() } else { crate::term::Palette::light() };
    p.bg = colors(seed, dark).terminal_bg;
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_modes() {
        assert!(is_dark(ThemeMode::DARK, false, 12));
        assert!(!is_dark(ThemeMode::LIGHT, true, 2));
        assert!(is_dark(ThemeMode::SYSTEM, true, 12));
        assert!(!is_dark(ThemeMode::AUTO, true, 6));
        assert!(is_dark(ThemeMode::AUTO, false, 18));
        assert!(is_dark(ThemeMode::AUTO, false, 3));
        let l = colors(SeedPalette::OCEAN, false);
        let d = colors(SeedPalette::OCEAN, true);
        assert!(!l.dark && d.dark);
        assert_eq!(l.primary, 0x0061A4);
    }
}
