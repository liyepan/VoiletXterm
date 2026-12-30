//! Integration tests for the built-in SSH client against an in-process russh server.
use std::net::TcpListener as StdListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use russh::keys::{Algorithm, PrivateKey, PublicKey};
use russh::server::{self, Auth, Msg, Server as _, Session};
use russh::{Channel, ChannelId};
use voiletxterm::credentials::CredentialStore;
use voiletxterm::model::{Protocol, SessionProfile};
use voiletxterm::transport::{start_transport, EventSink, Transport, TransportEvent};

#[derive(Clone, Default)]
struct Log {
    out: Arc<Mutex<Vec<u8>>>,
    events: Arc<Mutex<Vec<String>>>,
    sizes: Arc<Mutex<Vec<(u32, u32)>>>,
    received: Arc<Mutex<Vec<u8>>>,
    disconnected: Arc<Mutex<Option<String>>>,
}

impl Log {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.out.lock().unwrap()).into_owned()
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
    fn wait_disconnect(&self, secs: u64) -> Option<String> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(secs) {
            if let Some(r) = self.disconnected.lock().unwrap().clone() {
                return Some(r);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        None
    }
}

#[derive(Clone)]
struct TestServer {
    log: Log,
    password: String,
    allowed_key: Option<PublicKey>,
    keyboard: bool,
}

impl server::Server for TestServer {
    type Handler = Self;
    fn new_client(&mut self, _: Option<std::net::SocketAddr>) -> Self {
        self.clone()
    }
}

impl server::Handler for TestServer {
    type Error = russh::Error;

    async fn auth_password(&mut self, _user: &str, password: &str) -> Result<Auth, Self::Error> {
        if !self.keyboard && password == self.password {
            Ok(Auth::Accept)
        } else {
            Ok(Auth::Reject { proceed_with_methods: None, partial_success: false })
        }
    }

    async fn auth_publickey(&mut self, _user: &str, key: russh::server::VerifiedPublicKey<'_>,
    ) -> Result<Auth, Self::Error> {
        match &self.allowed_key {
            Some(k) if k.key_data() == key.public_key.key_data() => Ok(Auth::Accept),
            _ => Ok(Auth::Reject { proceed_with_methods: None, partial_success: false }),
        }
    }

    async fn auth_keyboard_interactive<'a>(
        &'a mut self,
        _user: &str,
        _submethods: &str,
        response: Option<server::Response<'a>>,
    ) -> Result<Auth, Self::Error> {
        if !self.keyboard {
            return Ok(Auth::Reject { proceed_with_methods: None, partial_success: false });
        }
        match response {
            None => Ok(Auth::Partial {
                name: "test".into(),
                instructions: "".into(),
                prompts: vec![("Password: ".into(), false)].into(),
            }),
            Some(mut r) => {
                let ans = r.next().map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
                if ans == self.password {
                    Ok(Auth::Accept)
                } else {
                    Ok(Auth::Reject { proceed_with_methods: None, partial_success: false })
                }
            }
        }
    }

    async fn channel_open_session(
        &mut self,
        _channel: Channel<Msg>,
        reply: server::ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        reply.accept().await;
        Ok(())
    }

    async fn pty_request(
        &mut self,
        channel: ChannelId,
        _term: &str,
        col_width: u32,
        row_height: u32,
        _pw: u32,
        _ph: u32,
        _modes: &[(russh::Pty, u32)],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.log.sizes.lock().unwrap().push((col_width, row_height));
        self.log.events.lock().unwrap().push("pty".into());
        session.channel_success(channel)?;
        Ok(())
    }

    async fn shell_request(&mut self, channel: ChannelId, session: &mut Session) -> Result<(), Self::Error> {
        session.channel_success(channel)?;
        session.data(channel, &b"READY\r\n"[..])?;
        Ok(())
    }

    async fn window_change_request(
        &mut self,
        _channel: ChannelId,
        col_width: u32,
        row_height: u32,
        _pw: u32,
        _ph: u32,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.log.sizes.lock().unwrap().push((col_width, row_height));
        Ok(())
    }

    async fn data(&mut self, channel: ChannelId, data: &[u8], session: &mut Session) -> Result<(), Self::Error> {
        self.log.received.lock().unwrap().extend_from_slice(data);
        let mut echo = b"ECHO:".to_vec();
        echo.extend_from_slice(data);
        session.data(channel, echo)?;
        Ok(())
    }
}

struct ServerHandle {
    port: u16,
    log: Log,
    shutdown: russh::server::RunningServerHandle,
}

fn free_port() -> u16 {
    StdListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

fn start_server(host_key: PrivateKey, password: &str, allowed_key: Option<PublicKey>, keyboard: bool) -> ServerHandle {
    let port = free_port();
    let log = Log::default();
    let (tx, rx) = std::sync::mpsc::channel();
    let pw = password.to_string();
    let log2 = log.clone();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        rt.block_on(async move {
            let mut config = server::Config::default();
            config.keys = vec![host_key];
            config.auth_rejection_time = Duration::from_millis(10);
            config.auth_rejection_time_initial = Some(Duration::from_millis(0));
            let config = Arc::new(config);
            let socket = tokio::net::TcpListener::bind(("127.0.0.1", port)).await.unwrap();
            let mut srv = TestServer { log: log2, password: pw, allowed_key, keyboard };
            let running = srv.run_on_socket(config, &socket);
            tx.send(running.handle()).unwrap();
            let _ = running.await;
        });
    });
    let shutdown = rx.recv_timeout(Duration::from_secs(10)).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    ServerHandle { port, log, shutdown }
}

fn temp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("vx-ssh-{tag}-{}-{}", std::process::id(), rand_suffix()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn rand_suffix() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
}

fn new_key() -> PrivateKey {
    PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap()
}

fn profile(port: u16, identity: Option<&PathBuf>) -> SessionProfile {
    SessionProfile {
        id: format!("t-{port}"),
        name: "test".into(),
        protocol: Protocol::SSH,
        host: "127.0.0.1".into(),
        port: port as i32,
        username: "tester".into(),
        identity_file: identity.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
        ..Default::default()
    }
}

fn connect(p: &SessionProfile) -> (Arc<dyn Transport>, Log) {
    let log = Log::default();
    let l = log.clone();
    let sink: EventSink = Arc::new(move |ev| match ev {
        TransportEvent::Data(d) => l.out.lock().unwrap().extend(d),
        TransportEvent::Connected => l.events.lock().unwrap().push("connected".into()),
        TransportEvent::Disconnected(r) => *l.disconnected.lock().unwrap() = Some(r),
    });
    let store = CredentialStore::new(temp_dir("creds"));
    let t = start_transport(p, store, 80, 24, sink);
    (t, log)
}

/// Serializes tests because they share process environment (known_hosts path).
static ENV_LOCK: Mutex<()> = Mutex::new(());

fn setup_env(dir: &PathBuf) {
    unsafe {
        std::env::set_var("VOILETXTERM_KNOWN_HOSTS", dir.join("known_hosts"));
        std::env::set_var("HOME", dir);
        std::env::set_var("USERPROFILE", dir);
    }
}

fn accept_host(t: &Arc<dyn Transport>, log: &Log) {
    assert!(log.wait_for("(yes/no)", 10), "no host key prompt: {}", log.text());
    t.write(b"yes\r");
}

#[test]
fn password_login_echo_and_resize() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("pw");
    setup_env(&dir);
    let srv = start_server(new_key(), "s3cret", None, false);
    let (t, log) = connect(&profile(srv.port, None));
    accept_host(&t, &log);
    assert!(log.wait_for("密码", 10), "{}", log.text());
    t.write(b"s3cret\r");
    assert!(log.wait_for("READY", 10), "{}", log.text());
    t.write(b"hello");
    assert!(log.wait_for("ECHO:hello", 10), "{}", log.text());
    t.resize(120, 40);
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) && !srv.log.sizes.lock().unwrap().contains(&(120, 40)) {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(srv.log.sizes.lock().unwrap().contains(&(80, 24)), "pty size: {:?}", srv.log.sizes.lock().unwrap());
    assert!(srv.log.sizes.lock().unwrap().contains(&(120, 40)), "resize: {:?}", srv.log.sizes.lock().unwrap());
    let kh = std::fs::read_to_string(dir.join("known_hosts")).unwrap();
    assert!(kh.contains("127.0.0.1") || kh.contains("[127.0.0.1]"), "{kh}");
    t.close();
    srv.shutdown.shutdown("done".into());
}

#[test]
fn keyboard_interactive_login() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("kbd");
    setup_env(&dir);
    let srv = start_server(new_key(), "kbdpass", None, true);
    let (t, log) = connect(&profile(srv.port, None));
    accept_host(&t, &log);
    assert!(log.wait_for("密码", 10), "{}", log.text());
    t.write(b"kbdpass\r");
    assert!(log.wait_for("READY", 10), "{}", log.text());
    t.close();
    srv.shutdown.shutdown("done".into());
}

fn key_login_case(tag: &str, encrypted: bool, ppk: bool) {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir(tag);
    setup_env(&dir);
    let user_key = new_key();
    let key_dir = dir.join("杂项").join("Key");
    std::fs::create_dir_all(&key_dir).unwrap();
    let key_path = key_dir.join(if ppk { "server.ppk" } else { "server.txt" });
    let text = if ppk {
        panic!("ppk generation unsupported")
    } else {
        let enc = if encrypted { russh::keys::ssh_key::LineEnding::LF } else { russh::keys::ssh_key::LineEnding::LF };
        let _ = enc;
        if encrypted {
            user_key.encrypt(&mut rand::rng(), "keypass").unwrap().to_openssh(russh::keys::ssh_key::LineEnding::LF).unwrap().to_string()
        } else {
            user_key.to_openssh(russh::keys::ssh_key::LineEnding::LF).unwrap().to_string()
        }
    };
    std::fs::write(&key_path, text).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&key_path, std::fs::Permissions::from_mode(0o644)).unwrap();
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("icacls")
            .creation_flags(0x0800_0000)
            .arg(&key_path)
            .args(["/grant", "*S-1-1-0:(R)"])
            .output();
    }
    let srv = start_server(new_key(), "unused", Some(user_key.public_key().clone()), false);
    let (t, log) = connect(&profile(srv.port, Some(&key_path)));
    accept_host(&t, &log);
    if encrypted {
        assert!(log.wait_for("密码短语", 10), "{}", log.text());
        t.write(if ppk { b"ppkpass\r" } else { b"keypass\r" });
    }
    assert!(log.wait_for("READY", 10), "{}", log.text());
    t.close();
    srv.shutdown.shutdown("done".into());
}

#[test]
fn key_login_with_open_permissions() {
    key_login_case("key", false, false);
}

#[test]
fn encrypted_openssh_key_prompts_for_passphrase() {
    key_login_case("enc", true, false);
}


#[test]
fn resize_during_host_key_prompt_does_not_block_input() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("resize-prompt");
    setup_env(&dir);
    let srv = start_server(new_key(), "s3cret", None, false);
    let (t, log) = connect(&profile(srv.port, None));
    assert!(log.wait_for("(yes/no)", 10), "{}", log.text());
    // Window layout resizes while the prompt is waiting must not block prompt input.
    t.resize(132, 42);
    t.resize(120, 40);
    t.write(b"yes\r");
    assert!(log.wait_for("密码", 10), "prompt stuck after resize: {}", log.text());
    t.write(b"s3cret\r");
    assert!(log.wait_for("READY", 10), "{}", log.text());
    t.close();
    srv.shutdown.shutdown("done".into());
}

#[test]
fn host_key_changed_warns_and_replaces() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("host-changed");
    setup_env(&dir);
    let kh = dir.join("known_hosts");

    // First server with key1
    let key1 = new_key();
    let srv1 = start_server(key1.clone(), "pw1", None, false);
    let port = srv1.port;
    let (t, log) = connect(&profile(port, None));
    accept_host(&t, &log);
    assert!(log.wait_for("密码", 10), "{}", log.text());
    t.write(b"pw1\r");
    assert!(log.wait_for("READY", 10), "{}", log.text());
    t.close();
    srv1.shutdown.shutdown("done".into());

    // Start a second server with key2 and pre-record key1 for its port in known_hosts
    let key2 = new_key();
    let srv2 = start_server(key2, "pw2", None, false);
    voiletxterm::ssh::append_known_host(&kh, "127.0.0.1", srv2.port, key1.public_key()).unwrap();

    // Default rejection when answering no
    let (t, log) = connect(&profile(srv2.port, None));
    assert!(log.wait_for("REMOTE HOST IDENTIFICATION HAS CHANGED", 10), "{}", log.text());
    t.write(b"no\r");
    assert!(log.wait_disconnect(10).is_some(), "should disconnect on no: {}", log.text());
    t.close();

    // Explicit yes replaces the stored key and allows login
    let (t, log) = connect(&profile(srv2.port, None));
    assert!(log.wait_for("REMOTE HOST IDENTIFICATION HAS CHANGED", 10), "{}", log.text());
    t.write(b"yes\r");
    assert!(log.wait_for("已替换保存的主机密钥", 10), "{}", log.text());
    assert!(log.wait_for("密码", 10), "{}", log.text());
    t.write(b"pw2\r");
    assert!(log.wait_for("READY", 10), "{}", log.text());
    t.close();
    srv2.shutdown.shutdown("done".into());
}

#[test]
fn single_char_typing_and_backspace_sent_once() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = temp_dir("single-char");
    setup_env(&dir);
    let srv = start_server(new_key(), "pw", None, false);
    let (t, log) = connect(&profile(srv.port, None));
    accept_host(&t, &log);
    assert!(log.wait_for("密码", 10), "{}", log.text());
    t.write(b"pw\r");
    assert!(log.wait_for("READY", 10), "{}", log.text());

    let sequence: &[u8] = b"sudo andf\x7f\x7f\x7f\x7fdnf\rclear\rx";
    for &b in sequence {
        t.write(&[b]);
        std::thread::sleep(Duration::from_millis(10));
    }
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if srv.log.received.lock().unwrap().len() >= sequence.len() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(100));
    let got = srv.log.received.lock().unwrap().clone();
    assert_eq!(got, sequence, "server received unexpected bytes: {:?}", String::from_utf8_lossy(&got));
    t.close();
    srv.shutdown.shutdown("done".into());
}
