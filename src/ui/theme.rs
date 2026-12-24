use crate::storage::config::ColorSeed;
use gpui::{rgba, Hsla};

/// Google Material Design 3 (Material You) tonal color system.
#[derive(Debug, Clone, Copy)]
pub struct UiPalette {
    pub is_dark: bool,
    #[allow(dead_code)]
    pub seed: ColorSeed,

    // Surface elevation hierarchy
    pub surface: Hsla,
    pub surface_container_lowest: Hsla,
    pub surface_container_low: Hsla,
    pub surface_container: Hsla,
    pub surface_container_high: Hsla,
    pub surface_container_highest: Hsla,

    // Typography & icons on surfaces
    pub on_surface: Hsla,
    pub on_surface_variant: Hsla,
    pub on_surface_muted: Hsla,

    // Primary accent roles
    pub primary: Hsla,
    pub primary_hover: Hsla,
    pub primary_active: Hsla,
    pub on_primary: Hsla,
    pub primary_container: Hsla,
    pub primary_container_hover: Hsla,
    pub primary_container_active: Hsla,
    pub on_primary_container: Hsla,

    // Secondary tonal roles
    pub secondary_container: Hsla,
    pub secondary_container_hover: Hsla,
    pub secondary_container_active: Hsla,
    pub on_secondary_container: Hsla,

    // Outlines & state layers
    pub outline: Hsla,
    pub outline_variant: Hsla,
    pub state_hover: Hsla,
    pub state_pressed: Hsla,
    pub scrim: Hsla,

    // Semantic roles
    pub error: Hsla,
    pub error_container: Hsla,
    pub on_error_container: Hsla,
    #[allow(dead_code)]
    pub success: Hsla,

    // Protocol tonal chips
    pub badge_ssh_bg: Hsla,
    pub badge_ssh_fg: Hsla,
    pub badge_telnet_bg: Hsla,
    pub badge_telnet_fg: Hsla,
    pub badge_serial_bg: Hsla,
    pub badge_serial_fg: Hsla,
}

fn hex(v: u32) -> Hsla {
    rgba((v << 8) | 0xff).into()
}

fn hexa(v: u32) -> Hsla {
    rgba(v).into()
}

impl UiPalette {
    pub fn build(seed: ColorSeed, dark: bool) -> Self {
        if dark {
            Self::dark(seed)
        } else {
            Self::light(seed)
        }
    }

    pub fn dark(seed: ColorSeed) -> Self {
        let (
            surface,
            lowest,
            low,
            container,
            high,
            highest,
            primary,
            primary_hover,
            primary_active,
            on_primary,
            primary_container,
            primary_container_hover,
            primary_container_active,
            on_primary_container,
            secondary_container,
            secondary_container_hover,
            secondary_container_active,
            on_secondary_container,
            outline,
            outline_variant,
        ) = match seed {
            ColorSeed::Violet => (
                0x141218, 0x0f0d13, 0x1d1b20, 0x211f26, 0x2b2930, 0x36343b,
                0xd0bcff, 0xdccdff, 0xb69df8, 0x381e72,
                0x4f378b, 0x5c439c, 0x432d7a, 0xeaddff,
                0x332d41, 0x3f3850, 0x4a425d, 0xe8def8,
                0x938f99, 0x49454f,
            ),
            ColorSeed::Ocean => (
                0x111318, 0x0c0e13, 0x191c22, 0x1d2027, 0x272a32, 0x32353e,
                0xa8c7fa, 0xbed5ff, 0x8ab4f8, 0x062e6f,
                0x0842a0, 0x1452b5, 0x063585, 0xd3e3fd,
                0x283344, 0x324055, 0x3d4c66, 0xd3e3fd,
                0x8e9199, 0x43474e,
            ),
            ColorSeed::Emerald => (
                0x101412, 0x0b0f0d, 0x181d1a, 0x1c211e, 0x262c28, 0x313733,
                0x6dd58c, 0x85e0a0, 0x54be74, 0x00391c,
                0x00522c, 0x0a6439, 0x004223, 0xb7f3c8,
                0x25382e, 0x2f463a, 0x395446, 0xcbe9d7,
                0x8a938c, 0x404943,
            ),
            ColorSeed::Rose => (
                0x191113, 0x130c0e, 0x22191b, 0x261d1f, 0x31272a, 0x3c3235,
                0xffb2be, 0xffc6cf, 0xf29aa9, 0x5f1125,
                0x7d293b, 0x913549, 0x692030, 0xffd9de,
                0x44292e, 0x52343a, 0x603f46, 0xffd9de,
                0x9c8d90, 0x514346,
            ),
        };

        Self {
            is_dark: true,
            seed,
            surface: hex(surface),
            surface_container_lowest: hex(lowest),
            surface_container_low: hex(low),
            surface_container: hex(container),
            surface_container_high: hex(high),
            surface_container_highest: hex(highest),
            on_surface: hex(0xe6e1e5),
            on_surface_variant: hex(0xcac4d0),
            on_surface_muted: hex(0x938f99),
            primary: hex(primary),
            primary_hover: hex(primary_hover),
            primary_active: hex(primary_active),
            on_primary: hex(on_primary),
            primary_container: hex(primary_container),
            primary_container_hover: hex(primary_container_hover),
            primary_container_active: hex(primary_container_active),
            on_primary_container: hex(on_primary_container),
            secondary_container: hex(secondary_container),
            secondary_container_hover: hex(secondary_container_hover),
            secondary_container_active: hex(secondary_container_active),
            on_secondary_container: hex(on_secondary_container),
            outline: hex(outline),
            outline_variant: hex(outline_variant),
            state_hover: hexa(0xffffff14),
            state_pressed: hexa(0xffffff24),
            scrim: hexa(0x00000099),
            error: hex(0xf2b8b5),
            error_container: hex(0x8c1d18),
            on_error_container: hex(0xf9dedc),
            success: hex(0x6dd58c),
            badge_ssh_bg: hex(primary_container),
            badge_ssh_fg: hex(on_primary_container),
            badge_telnet_bg: hex(0x004a77),
            badge_telnet_fg: hex(0xc2e7ff),
            badge_serial_bg: hex(0x0f5223),
            badge_serial_fg: hex(0xc4eed0),
        }
    }

    pub fn light(seed: ColorSeed) -> Self {
        let (
            surface,
            lowest,
            low,
            container,
            high,
            highest,
            primary,
            primary_hover,
            primary_active,
            on_primary,
            primary_container,
            primary_container_hover,
            primary_container_active,
            on_primary_container,
            secondary_container,
            secondary_container_hover,
            secondary_container_active,
            on_secondary_container,
            outline,
            outline_variant,
        ) = match seed {
            ColorSeed::Violet => (
                0xfef7ff, 0xffffff, 0xf7f2fa, 0xf3edf7, 0xece6f0, 0xe6e0e9,
                0x6750a4, 0x765eb6, 0x563f91, 0xffffff,
                0xeaddff, 0xdfd0fa, 0xd0bcff, 0x21005d,
                0xe8def8, 0xdcd0f0, 0xcfc1e8, 0x1d192b,
                0x79747e, 0xcac4d0,
            ),
            ColorSeed::Ocean => (
                0xf9f9ff, 0xffffff, 0xf2f4fb, 0xeceff8, 0xe6e9f2, 0xe0e3ec,
                0x0b57d0, 0x1b66de, 0x0847ad, 0xffffff,
                0xd3e3fd, 0xc2d8fc, 0xa8c7fa, 0x041e49,
                0xdbe4f5, 0xccd8ee, 0xbdcce6, 0x132238,
                0x74777f, 0xc4c6d0,
            ),
            ColorSeed::Emerald => (
                0xf6fbf5, 0xffffff, 0xeff5ee, 0xe9efe8, 0xe3eae2, 0xdde4dc,
                0x006c4c, 0x0c7c5b, 0x00583d, 0xffffff,
                0x89f8c7, 0x76ebba, 0x62dca9, 0x002114,
                0xd1e8da, 0xc2decd, 0xb2d4c0, 0x0d2017,
                0x707973, 0xc0c9c2,
            ),
            ColorSeed::Rose => (
                0xfff8f8, 0xffffff, 0xfdf0f1, 0xf7eaeb, 0xf1e4e5, 0xebdedf,
                0x9c4146, 0xae4f54, 0x853439, 0xffffff,
                0xffdad9, 0xffc8c6, 0xffb3b1, 0x400009,
                0xf5dde0, 0xebcfd3, 0xe0c0c5, 0x2c1518,
                0x857374, 0xd7c1c2,
            ),
        };

        Self {
            is_dark: false,
            seed,
            surface: hex(surface),
            surface_container_lowest: hex(lowest),
            surface_container_low: hex(low),
            surface_container: hex(container),
            surface_container_high: hex(high),
            surface_container_highest: hex(highest),
            on_surface: hex(0x1d1b20),
            on_surface_variant: hex(0x49454f),
            on_surface_muted: hex(0x79747e),
            primary: hex(primary),
            primary_hover: hex(primary_hover),
            primary_active: hex(primary_active),
            on_primary: hex(on_primary),
            primary_container: hex(primary_container),
            primary_container_hover: hex(primary_container_hover),
            primary_container_active: hex(primary_container_active),
            on_primary_container: hex(on_primary_container),
            secondary_container: hex(secondary_container),
            secondary_container_hover: hex(secondary_container_hover),
            secondary_container_active: hex(secondary_container_active),
            on_secondary_container: hex(on_secondary_container),
            outline: hex(outline),
            outline_variant: hex(outline_variant),
            state_hover: hexa(0x1d1b2012),
            state_pressed: hexa(0x1d1b2022),
            scrim: hexa(0x00000066),
            error: hex(0xb3261e),
            error_container: hex(0xf9dedc),
            on_error_container: hex(0x410e0b),
            success: hex(0x146c2e),
            badge_ssh_bg: hex(primary_container),
            badge_ssh_fg: hex(on_primary_container),
            badge_telnet_bg: hex(0xc2e7ff),
            badge_telnet_fg: hex(0x001d35),
            badge_serial_bg: hex(0xc4eed0),
            badge_serial_fg: hex(0x072711),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md3_palettes_distinct_per_seed_and_mode() {
        let v_dark = UiPalette::build(ColorSeed::Violet, true);
        let o_dark = UiPalette::build(ColorSeed::Ocean, true);
        let v_light = UiPalette::build(ColorSeed::Violet, false);
        assert!(v_dark.is_dark);
        assert!(!v_light.is_dark);
        assert_ne!(v_dark.primary, o_dark.primary);
        assert_ne!(v_dark.surface, v_light.surface);
        for seed in ColorSeed::ALL {
            let d = UiPalette::build(seed, true);
            let l = UiPalette::build(seed, false);
            assert_eq!(d.seed, seed);
            assert_eq!(l.seed, seed);
            assert_ne!(d.primary, d.on_primary);
            assert_ne!(l.primary, l.on_primary);
        }
    }
}
