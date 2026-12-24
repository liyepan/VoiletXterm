#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

mod cli;
mod session;
mod storage;
mod term;
mod ui;

use crate::cli::{parse_args, print_help};
use crate::term::fonts::register_bundled_fonts;
use crate::ui::main_window::MainWindow;
use gpui::{px, size, App, AppContext, Bounds, TitlebarOptions, WindowBounds, WindowOptions};
use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().collect();

    // Handle OpenSSH SSH_ASKPASS invocation without launching the GUI.
    if let Ok(secret) = std::env::var("VOILET_ASKPASS_PASSWORD") {
        let explicit_askpass = args.get(1).is_some_and(|a| a == "--askpass");
        let prompt_arg = args.len() == 2;
        if !secret.is_empty() && (explicit_askpass || prompt_arg) {
            let mut stdout = std::io::stdout().lock();
            let _ = stdout.write_all(secret.as_bytes());
            let _ = stdout.write_all(b"\n");
            let _ = stdout.flush();
            return;
        }
    }

    let cli = parse_args(args);
    if cli.show_help {
        print_help();
        return;
    }
    if cli.show_version {
        println!("VoiletXterm {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    let theme_override = cli.theme_override;
    let initial_targets = cli.initial_targets;

    gpui_platform::application()
        .with_quit_mode(gpui::QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            register_bundled_fonts(cx);

            let bounds = Bounds::centered(None, size(px(1180.0), px(740.0)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("VoiletXterm".into()),
                    ..Default::default()
                }),
                app_id: Some("voiletxterm".to_string()),
                ..Default::default()
            };

            let opening = cx.open_window(options, move |window, cx| {
                cx.new(|cx| MainWindow::new(theme_override, initial_targets, window, cx))
            });
            cx.spawn(async move |cx| {
                if let Err(err) = opening.await {
                    eprintln!("VoiletXterm failed to open window: {err:#}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
            cx.activate(true);
        });
}
