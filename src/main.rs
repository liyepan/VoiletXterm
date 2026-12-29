//! VoiletXterm 3.0 entry point (Native Shell).

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use voiletxterm::cli::{CliAction, parse};
use voiletxterm::credentials::CredentialStore;
use voiletxterm::storage::ConfigStore;
use voiletxterm::ui::app::{App, LaunchOptions, set_launch_options};

#[cfg(target_os = "linux")]
use nsh_platform_linux as platform;
#[cfg(target_os = "windows")]
use nsh_platform_windows as platform;

const FONT_REGULAR: &[u8] = include_bytes!("../resources/fonts/JetBrainsMonoNL-Regular.ttf");
const FONT_MEDIUM: &[u8] = include_bytes!("../resources/fonts/JetBrainsMonoNL-Medium.ttf");
const FONT_SEMIBOLD: &[u8] = include_bytes!("../resources/fonts/JetBrainsMonoNL-SemiBold.ttf");
const FONT_BOLD: &[u8] = include_bytes!("../resources/fonts/JetBrainsMonoNL-Bold.ttf");
const FONT_ITALIC: &[u8] = include_bytes!("../resources/fonts/JetBrainsMonoNL-Italic.ttf");
const FONT_BOLD_ITALIC: &[u8] = include_bytes!("../resources/fonts/JetBrainsMonoNL-BoldItalic.ttf");

/// On Windows the binary is a GUI subsystem app, so CLI output needs the
/// parent console attached (when started from a terminal).
fn attach_console() {
    #[cfg(windows)]
    unsafe {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn AttachConsole(pid: u32) -> i32;
        }
        AttachConsole(u32::MAX); // ATTACH_PARENT_PROCESS
    }
}

fn print_line(text: &str, stderr: bool) {
    use std::io::Write;
    if stderr {
        let _ = writeln!(std::io::stderr(), "{text}");
    } else {
        let _ = writeln!(std::io::stdout(), "{text}");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match parse(&args) {
        CliAction::PrintAndExit { text, exit_code } => {
            attach_console();
            print_line(&text, exit_code != 0);
            std::process::exit(exit_code);
        }
        CliAction::AskPass => {
            let session_id = std::env::var("VOILETXTERM_ASKPASS_SESSION_ID").unwrap_or_default();
            if !session_id.trim().is_empty() {
                let store = CredentialStore::new(ConfigStore::new().config_dir.clone());
                if let Some(pwd) = store.load_password(session_id.trim()) {
                    if !pwd.is_empty() {
                        print_line(&pwd, false);
                        std::process::exit(0);
                    }
                }
            }
            std::process::exit(1);
        }
        CliAction::LaunchUi { theme_override, initial_sessions } => {
            voiletxterm::identity::cleanup_stale();
            set_launch_options(LaunchOptions { theme_override, initial_sessions });
            launch();
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn launch() {
    let config = ConfigStore::new().load_config();
    let width = (config.window_width_dp as i32).clamp(720, 3840);
    let height = (config.window_height_dp as i32).clamp(480, 2160);
    let root = platform::Root::of::<App>()
        .font(FONT_REGULAR)
        .font(FONT_MEDIUM)
        .font(FONT_SEMIBOLD)
        .font(FONT_BOLD)
        .font(FONT_ITALIC)
        .font(FONT_BOLD_ITALIC);
    let _ = platform::run_app(
        platform::AppSource::Rust(root),
        platform::AppOptions {
            title: "VoiletXterm".to_owned(),
            app_id: "com.linuxacme.voiletxterm".to_owned(),
            size: (width, height),
            ..Default::default()
        },
    );
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn launch() {
    eprintln!("VoiletXterm supports Linux and Windows.");
    std::process::exit(1);
}
