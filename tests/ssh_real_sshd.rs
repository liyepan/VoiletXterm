//! Tests against a real OpenSSH sshd (started by the test harness on 127.0.0.1).
//! Enabled when VX_SSHD_DIR points at the directory with keys; skipped otherwise.
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use voiletxterm::credentials::CredentialStore;
use voiletxterm::model::{Protocol, SessionProfile};
use voiletxterm::transport::{start_transport, EventSink, Transport, TransportEvent};

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>, Arc<Mutex<Option<String>>>);

impl Log {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
    }
    fn wait_for(&self, needle: &str, secs: u64) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(secs) {
            if self.text().contains(needle) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }
}

fn dir() -> Option<PathBuf> {
    std::env::var_os("VX_SSHD_DIR").map(PathBuf::from)
}

fn profile(port: i32, identity: &str) -> SessionProfile {
    SessionProfile {
        id: "real".into(),
        name: "real".into(),
        protocol: Protocol::SSH,
        host: "127.0.0.1".into(),
        port,
        username: "box".into(),
        identity_file: identity.into(),
        ..Default::default()
    }
}

fn connect(p: &SessionProfile) -> (Arc<dyn Transport>, Log) {
    let log = Log::default();
    let l = log.clone();
    let sink: EventSink = Arc::new(move |ev| match ev {
        TransportEvent::Data(d) => l.0.lock().unwrap().extend(d),
        TransportEvent::Connected => l.0.lock().unwrap().extend(b"[CONNECTED]".to_vec()),
        TransportEvent::Disconnected(r) => {
            l.0.lock().unwrap().extend(format!("[DISCONNECTED {r}]").into_bytes());
            *l.1.lock().unwrap() = Some(r);
        }
    });
    let t = start_transport(p, CredentialStore::new(std::env::temp_dir().join("vx-real-creds")), 80, 24, sink);
    (t, log)
}

fn known_hosts() -> PathBuf {
    PathBuf::from(std::env::var_os("VOILETXTERM_KNOWN_HOSTS").expect("known hosts env"))
}

/// Connects, accepts the host key if asked, waits for the shell marker.
fn login(port: i32, identity: &str) -> (Arc<dyn Transport>, Log) {
    let (t, log) = connect(&profile(port, identity));
    let start = Instant::now();
    let mut answered = false;
    while start.elapsed() < Duration::from_secs(15) {
        let txt = log.text();
        if !answered && txt.contains("(yes/no)") {
            t.write(b"yes\r");
            answered = true;
        }
        if txt.contains("[CONNECTED]") || txt.contains("REMOTE HOST IDENTIFICATION") || txt.contains("[DISCONNECTED") {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    (t, log)
}

fn shell_ok(t: &Arc<dyn Transport>, log: &Log, marker: &str) {
    assert!(log.text().contains("[CONNECTED]"), "not connected: {}", log.text());
    t.write(format!("echo {marker}\r").as_bytes());
    assert!(log.text().matches(marker).count() >= 2 || { std::thread::sleep(Duration::from_secs(3)); log.text().matches(marker).count() >= 2 }, "no shell output: {}", log.text());
}

#[test]
fn real_sshd_keys_hostkeys_resize_and_nano() {
    let Some(d) = dir() else {
        eprintln!("VX_SSHD_DIR not set; skipped");
        return;
    };
    let kh = known_hosts();
    let _ = std::fs::remove_file(&kh);

    // Ed25519 user key on port 22220 (server offers ed25519, ecdsa and rsa host keys).
    let key = d.join("user_ed25519");
    let (t, log) = login(22220, key.to_str().unwrap());
    assert!(log.text().contains("(yes/no)"), "first contact should ask: {}", log.text());
    shell_ok(&t, &log, "VXMARK_ED25519");
    // interactive + resize
    t.resize(132, 43);
    t.write(b"stty size\r");
    assert!(log.wait_for("43 132", 10), "resize not applied: {}", log.text());
    // nano over the ssh session
    t.write(b"nano -I /tmp/vx320-sshd/nano-test.txt\r");
    assert!(log.wait_for("GNU nano", 10), "nano did not start: {}", log.text());
    t.write(b"hello from nano over builtin ssh");
    std::thread::sleep(Duration::from_millis(500));
    t.write(b"\x0f"); // Ctrl+O
    std::thread::sleep(Duration::from_millis(500));
    t.write(b"\r");
    std::thread::sleep(Duration::from_millis(800));
    t.write(b"\x18"); // Ctrl+X
    std::thread::sleep(Duration::from_millis(800));
    let saved = std::fs::read_to_string("/tmp/vx320-sshd/nano-test.txt").unwrap_or_default();
    assert!(saved.contains("hello from nano over builtin ssh"), "nano save failed: {saved:?}\n{}", log.text());
    t.close();

    // Second connection: host key already known, no prompt.
    let (t, log) = login(22220, key.to_str().unwrap());
    assert!(!log.text().contains("(yes/no)"), "known host should not ask: {}", log.text());
    shell_ok(&t, &log, "VXMARK_KNOWN");
    t.close();

    // RSA and ECDSA user keys, CRLF key file, ppk.
    for (name, marker) in [
        ("user_rsa", "VXMARK_RSA"),
        ("user_ecdsa", "VXMARK_ECDSA"),
        ("user_ed25519_crlf", "VXMARK_CRLF"),
        ("user_ed25519.ppk", "VXMARK_PPK"),
        ("user_rsa.ppk", "VXMARK_PPK_RSA"),
    ] {
        let k = d.join(name);
        let (t, log) = login(22220, k.to_str().unwrap());
        shell_ok(&t, &log, marker);
        t.close();
    }

    // Host key pinned to RSA, then ECDSA only.
    for (port, marker) in [(22221, "VXMARK_HOST_RSA"), (22222, "VXMARK_HOST_ECDSA")] {
        let (t, log) = login(port, key.to_str().unwrap());
        assert!(log.text().contains("(yes/no)"), "port {port}: {}", log.text());
        shell_ok(&t, &log, marker);
        t.close();
    }
    let text = std::fs::read_to_string(&kh).unwrap();
    assert!(text.contains("ssh-rsa"), "{text}");
    assert!(text.contains("ecdsa-sha2"), "{text}");

    // Hashed known_hosts entry is recognised.
    let hashed = d.join("known_hosts_hashed");
    let _ = std::fs::remove_file(&hashed);
    let status = std::process::Command::new("ssh-keygen")
        .args(["-H", "-f"])
        .arg(&kh)
        .status()
        .unwrap();
    assert!(status.success());
    std::fs::rename(d.join("known_hosts.old"), &hashed).ok();
    let content = std::fs::read_to_string(&kh).unwrap();
    assert!(content.contains("|1|"), "ssh-keygen -H should hash: {content}");
    let (t, log) = login(22220, key.to_str().unwrap());
    assert!(!log.text().contains("(yes/no)") && !log.text().contains("CHANGED"), "hashed entry not matched: {}", log.text());
    shell_ok(&t, &log, "VXMARK_HASHED");
    t.close();
}

#[test]
fn real_sshd_default_identity_and_encrypted_passphrase() {
    let Some(d) = dir() else { return };
    // Default key ~/.ssh/id_ed25519 (HOME points at the test home).
    let (t, log) = login(22220, "");
    shell_ok(&t, &log, "VXMARK_DEFAULT");
    t.close();

    // Encrypted key: passphrase prompt, input hidden.
    let k = d.join("user_enc");
    let (t, log) = connect(&profile(22220, k.to_str().unwrap()));
    assert!(log.wait_for("密码短语", 15), "{}", log.text());
    t.write(b"phrase123\r");
    assert!(log.wait_for("[CONNECTED]", 10), "{}", log.text());
    assert!(!log.text().contains("phrase123"), "passphrase echoed: {}", log.text());
    shell_ok(&t, &log, "VXMARK_ENC");
    t.close();
}
