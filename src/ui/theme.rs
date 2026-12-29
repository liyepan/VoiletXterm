//! Native Shell theme helpers and terminal palette.
use crate::model::ThemeMode;

/// Resolves whether the UI is dark.
pub fn is_dark(mode: ThemeMode, system_dark: bool, hour: u32) -> bool {
    match mode {
        ThemeMode::SYSTEM => system_dark,
        ThemeMode::AUTO => !(6..18).contains(&hour),
        ThemeMode::LIGHT => false,
        ThemeMode::DARK => true,
    }
}

/// Returns the local clock hour (0..=23) using native OS calls without spawning any subprocess.
pub fn local_hour() -> u32 {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct SystemTime {
            year: u16,
            month: u16,
            day_of_week: u16,
            day: u16,
            hour: u16,
            minute: u16,
            second: u16,
            milliseconds: u16,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetLocalTime(lp_system_time: *mut SystemTime);
        }
        let mut st = SystemTime {
            year: 0,
            month: 0,
            day_of_week: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0,
            milliseconds: 0,
        };
        unsafe { GetLocalTime(&mut st) };
        return (st.hour as u32).min(23);
    }
    #[cfg(unix)]
    {
        #[repr(C)]
        struct Tm {
            tm_sec: i32,
            tm_min: i32,
            tm_hour: i32,
            tm_mday: i32,
            tm_mon: i32,
            tm_year: i32,
            tm_wday: i32,
            tm_yday: i32,
            tm_isdst: i32,
            tm_gmtoff: isize,
            tm_zone: *const i8,
        }
        unsafe extern "C" {
            fn time(t: *mut i64) -> i64;
            fn localtime_r(timep: *const i64, result: *mut Tm) -> *mut Tm;
        }
        let now = unsafe { time(std::ptr::null_mut()) };
        let mut tm = std::mem::MaybeUninit::<Tm>::zeroed();
        let ptr = unsafe { localtime_r(&now, tm.as_mut_ptr()) };
        if !ptr.is_null() {
            let tm = unsafe { tm.assume_init() };
            return (tm.tm_hour.clamp(0, 23)) as u32;
        }
    }
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    ((secs / 3600) % 24) as u32
}

/// Neutral terminal palette aligned with NSH's default dark/light surfaces.
pub fn terminal_palette(dark: bool) -> crate::term::Palette {
    let mut p = if dark { crate::term::Palette::dark() } else { crate::term::Palette::light() };
    p.bg = if dark { 0x0A0A0A } else { 0xFFFFFF };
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
        assert!(local_hour() < 24);
    }
}
