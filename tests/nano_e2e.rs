#![cfg(unix)]
//! Real GNU nano end-to-end test: portable-pty + alacritty_terminal through PaneController.
use std::sync::Arc;
use std::time::{Duration, Instant};

use voiletxterm::controller::{PaneController, SessionState};
use voiletxterm::term::Mods;

fn wait_for(pane: &PaneController, what: &str, pred: impl Fn(&str) -> bool) {
    let start = Instant::now();
    loop {
        pane.poll();
        let text = pane.screen_text();
        if pred(&text) {
            return;
        }
        if start.elapsed() > Duration::from_secs(10) {
            panic!("timed out waiting for {what}. Screen:\n{text}");
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

#[test]
fn nano_edit_save_and_exit() {
    if !std::path::Path::new("/usr/bin/nano").exists() {
        eprintln!("nano not installed; skipping");
        return;
    }
    let dir = std::env::temp_dir().join(format!("voiletxterm-nano-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("note.txt");
    let _ = std::fs::remove_file(&file);

    // Isolate nano from the user's nanorc.
    unsafe { std::env::set_var("TERM", "xterm-256color") };

    let args = vec!["-I".to_string(), file.to_string_lossy().into_owned()];
    let pane: Arc<PaneController> = PaneController::new_local("/usr/bin/nano", &args, 1000);
    pane.resize(80, 24);
    pane.connect();
    wait_for(&pane, "nano to start", |t| t.contains("GNU nano") || t.contains("^X"));
    assert!(pane.screen_text().contains("note.txt") || pane.screen_text().contains("New Buffer"), "{}", pane.screen_text());

    let none = Mods::default();
    for ch in "Hello from VoiletXterm".chars() {
        pane.send_text(&ch.to_string());
    }
    pane.key("Enter", none);
    pane.send_text("第二行 nano test");
    wait_for(&pane, "typed text", |t| t.contains("Hello from VoiletXterm") && t.contains("第二行 nano test"));

    // Ctrl+O, then Enter confirms the file name.
    pane.key("o", Mods { ctrl: true, ..none });
    wait_for(&pane, "write prompt", |t| t.contains("Write to File") || t.contains("File Name to Write") || t.contains("要写入的文件名"));
    pane.key("Enter", none);
    wait_for(&pane, "written", |t| t.contains("Wrote") || t.contains("已写入"));

    // Ctrl+X exits.
    pane.key("x", Mods { ctrl: true, ..none });
    let start = Instant::now();
    while pane.state() != SessionState::Disconnected && start.elapsed() < Duration::from_secs(10) {
        pane.poll();
        std::thread::sleep(Duration::from_millis(30));
    }
    pane.poll();
    assert_eq!(pane.state(), SessionState::Disconnected, "nano should exit after Ctrl+X\n{}", pane.screen_text());

    eprintln!("FINAL:\n{}", pane.screen_text());
    let saved = std::fs::read_to_string(&file).expect("file saved by nano");
    assert_eq!(saved, "Hello from VoiletXterm\n第二行 nano test\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn local_shell_runs_commands_and_resizes() {
    let pane = PaneController::new_local("/bin/sh", &[], 1000);
    pane.resize(80, 24);
    pane.connect();
    std::thread::sleep(Duration::from_millis(300));
    pane.send_text("echo vx-$((40+2))\r");
    wait_for(&pane, "shell output", |t| t.contains("vx-42"));
    pane.resize(100, 30);
    pane.send_text("stty size\r");
    wait_for(&pane, "resized", |t| t.contains("30 100"));
    pane.send_text("exit\r");
    pane.close();
}
