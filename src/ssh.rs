//! Built-in SSH client (russh, pure Rust): no system ssh, PTY or ConPTY.
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use russh::client::{self, Handle, KeyboardInteractiveAuthResponse};
use russh::keys::{HashAlg, PrivateKey, PrivateKeyWithHashAlg, PublicKey};
use russh::{ChannelMsg, Disconnect};
use tokio::sync::mpsc;

use crate::credentials::CredentialStore;
use crate::model::SessionProfile;
use crate::storage::{home_dir, user_name};
use crate::transport::{EventSink, Transport, TransportEvent, expand_home, split_args};

enum Cmd {
    Input(Vec<u8>),
    Resize(u16, u16),
    Close,
}

pub struct SshTransport {
    tx: Mutex<Option<mpsc::UnboundedSender<Cmd>>>,
    closed: AtomicBool,
}

impl SshTransport {
    pub fn start(
        profile: SessionProfile,
        credentials: CredentialStore,
        cols: u16,
        rows: u16,
        sink: EventSink,
    ) -> Arc<Self> {
        let (tx, rx) = mpsc::unbounded_channel();
        let me = Arc::new(Self { tx: Mutex::new(Some(tx)), closed: AtomicBool::new(false) });
        std::thread::Builder::new()
            .name("voiletxterm-ssh".into())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build();
                match rt {
                    Ok(rt) => rt.block_on(run_session(profile, credentials, cols, rows, sink, rx)),
                    Err(e) => sink(TransportEvent::Disconnected(format!("SSH 启动失败: {e}"))),
                }
            })
            .ok();
        me
    }

    fn send(&self, cmd: Cmd) {
        if let Some(tx) = self.tx.lock().unwrap().as_ref() {
            let _ = tx.send(cmd);
        }
    }
}

impl Transport for SshTransport {
    fn write(&self, bytes: &[u8]) {
        if !bytes.is_empty() {
            self.send(Cmd::Input(bytes.to_vec()));
        }
    }
    fn resize(&self, cols: u16, rows: u16) {
        self.send(Cmd::Resize(cols.max(2), rows.max(1)));
    }
    fn close(&self) {
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        self.send(Cmd::Close);
        *self.tx.lock().unwrap() = None;
    }
}

#[derive(Clone, Copy, PartialEq)]
enum PromptMode {
    Line,
    Secret,
}

struct Prompter {
    rx: mpsc::UnboundedReceiver<Cmd>,
    sink: EventSink,
    pending: VecDeque<u8>,
    last_resize: Option<(u16, u16)>,
}

impl Prompter {
    fn out(&self, s: &str) {
        (self.sink)(TransportEvent::Data(s.as_bytes().to_vec()));
    }

    async fn read_line(&mut self, prompt: &str, mode: PromptMode) -> Option<String> {
        self.out(prompt);
        let mut buf: Vec<u8> = Vec::new();
        loop {
            let bytes = if !self.pending.is_empty() {
                self.pending.drain(..).collect::<Vec<u8>>()
            } else {
                match self.rx.recv().await? {
                    Cmd::Close => return None,
                    Cmd::Resize(c, r) => {
                        self.last_resize = Some((c, r));
                        continue;
                    }
                    Cmd::Input(bytes) => bytes,
                }
            };
            let mut i = 0;
            while i < bytes.len() {
                let b = bytes[i];
                match b {
                    b'\r' | b'\n' => {
                        let mut j = i + 1;
                        if b == b'\r' && bytes.get(j) == Some(&b'\n') {
                            j += 1;
                        }
                        self.pending.extend(bytes[j..].iter().copied());
                        self.out("\r\n");
                        return Some(String::from_utf8_lossy(&buf).into_owned());
                    }
                    0x7f | 0x08 => {
                        if buf.pop().is_some() && mode == PromptMode::Line {
                            self.out("\x08 \x08");
                        }
                    }
                    0x03 => {
                        self.out("^C\r\n");
                        return None;
                    }
                    _ => {
                        buf.push(b);
                        if mode == PromptMode::Line {
                            (self.sink)(TransportEvent::Data(vec![b]));
                        }
                    }
                }
                i += 1;
            }
        }
    }
}

// ---------------------------------------------------------------- known hosts

pub fn known_hosts_path() -> PathBuf {
    if let Some(p) = std::env::var_os("VOILETXTERM_KNOWN_HOSTS").filter(|v| !v.is_empty()) {
        return PathBuf::from(p);
    }
    home_dir().join(".ssh").join("known_hosts")
}

#[derive(Debug, PartialEq)]
pub enum HostCheck {
    Known,
    Unknown,
    Changed { line: usize },
    Revoked,
}

fn host_port_id(host: &str, port: u16) -> String {
    if port == 22 { host.to_string() } else { format!("[{host}]:{port}") }
}

fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    fn go(p: &[char], t: &[char]) -> bool {
        match p.first() {
            None => t.is_empty(),
            Some('*') => (0..=t.len()).any(|i| go(&p[1..], &t[i..])),
            Some('?') => !t.is_empty() && go(&p[1..], &t[1..]),
            Some(c) => t.first() == Some(c) && go(&p[1..], &t[1..]),
        }
    }
    go(&p, &t)
}

fn hashed_match(entry: &str, host: &str) -> bool {
    use base64::Engine;
    use hmac::{Hmac, KeyInit, Mac};
    use sha1::Sha1;
    let parts: Vec<&str> = entry.split('|').collect();
    if parts.len() != 4 || parts[1] != "1" {
        return false;
    }
    let dec = |s: &str| base64::engine::general_purpose::STANDARD.decode(s).ok();
    let (Some(salt), Some(hash)) = (dec(parts[2]), dec(parts[3])) else { return false };
    let Ok(mut mac) = Hmac::<Sha1>::new_from_slice(&salt) else { return false };
    mac.update(host.as_bytes());
    mac.verify_slice(&hash).is_ok()
}

fn host_field_matches(field: &str, id: &str) -> bool {
    let mut matched = false;
    for pat in field.split(',') {
        let (neg, pat) = match pat.strip_prefix('!') {
            Some(p) => (true, p),
            None => (false, pat),
        };
        let m = if pat.starts_with("|1|") { hashed_match(pat, id) } else { glob_match(pat, id) };
        if m {
            if neg {
                return false;
            }
            matched = true;
        }
    }
    matched
}

fn parse_known_hosts_line(line: &str) -> Option<(String, String, PublicKey)> {
    let mut rest = line.trim();
    if rest.is_empty() || rest.starts_with('#') {
        return None;
    }
    let mut marker = String::new();
    if rest.starts_with('@') {
        let (m, r) = rest.split_once(char::is_whitespace)?;
        marker = m.to_string();
        rest = r.trim_start();
    }
    let mut it = rest.split_whitespace();
    let hosts = it.next()?.to_string();
    let algo = it.next()?;
    let b64 = it.next()?;
    let key = PublicKey::from_openssh(&format!("{algo} {b64}")).ok()?;
    Some((marker, hosts, key))
}

pub fn check_known_hosts(path: &Path, host: &str, port: u16, key: &PublicKey) -> HostCheck {
    let Ok(text) = std::fs::read_to_string(path) else { return HostCheck::Unknown };
    let id = host_port_id(host, port);
    let mut changed = None;
    for (i, line) in text.lines().enumerate() {
        let Some((marker, hosts, recorded)) = parse_known_hosts_line(line) else { continue };
        if marker == "@cert-authority" || !host_field_matches(&hosts, &id) {
            continue;
        }
        if recorded.key_data() == key.key_data() {
            if marker == "@revoked" {
                return HostCheck::Revoked;
            }
            return HostCheck::Known;
        }
        if changed.is_none() || recorded.algorithm() == key.algorithm() {
            changed = Some(i + 1);
        }
    }
    match changed {
        Some(line) => HostCheck::Changed { line },
        None => HostCheck::Unknown,
    }
}

fn host_line(host: &str, port: u16, key: &PublicKey) -> Option<String> {
    let k = key.to_openssh().ok()?;
    Some(format!("{} {}", host_port_id(host, port), k))
}

pub fn append_known_host(path: &Path, host: &str, port: u16, key: &PublicKey) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut prefix = String::new();
    if let Ok(existing) = std::fs::read(path) {
        if !existing.is_empty() && !existing.ends_with(b"\n") {
            prefix.push('\n');
        }
    }
    let Some(line) = host_line(host, port, key) else { return Ok(()) };
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
    write!(f, "{prefix}{line}\n")
}

pub fn replace_known_host(path: &Path, host: &str, port: u16, key: &PublicKey) -> std::io::Result<()> {
    let id = host_port_id(host, port);
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let mut kept: Vec<&str> = Vec::new();
    for line in text.lines() {
        let remove = parse_known_hosts_line(line)
            .map(|(marker, hosts, _)| marker != "@cert-authority" && host_field_matches(&hosts, &id))
            .unwrap_or(false);
        if !remove {
            kept.push(line);
        }
    }
    let mut out = kept.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    if let Some(line) = host_line(host, port, key) {
        out.push_str(&line);
        out.push('\n');
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("voiletxterm-tmp");
    std::fs::write(&tmp, out)?;
    std::fs::rename(&tmp, path)
}

fn key_type_name(key: &PublicKey) -> String {
    let a = key.algorithm().to_string();
    match a.as_str() {
        "ssh-ed25519" => "ED25519".into(),
        "ssh-rsa" => "RSA".into(),
        s if s.starts_with("ecdsa-") => "ECDSA".into(),
        s => s.to_uppercase(),
    }
}

async fn verify_host_key(
    prompter: &Arc<tokio::sync::Mutex<Prompter>>,
    host: &str,
    port: u16,
    key: &PublicKey,
) -> bool {
    let path = known_hosts_path();
    let mut p = prompter.lock().await;
    let display = if port == 22 { host.to_string() } else { format!("[{host}]:{port}") };
    let fp = key.fingerprint(HashAlg::Sha256).to_string();
    match check_known_hosts(&path, host, port, key) {
        HostCheck::Known => true,
        HostCheck::Revoked => {
            p.out(&format!(
                "\r\n[1;31m警告：主机 {display} 的密钥已被标记为吊销（@revoked），已拒绝连接。[0m\r\n"
            ));
            false
        }
        HostCheck::Unknown => {
            p.out(&format!(
                "无法确认主机 {display} 的身份。\r\n{} 密钥指纹为 {fp}。\r\n",
                key_type_name(key)
            ));
            loop {
                match p.read_line("是否继续连接 (yes/no)? ", PromptMode::Line).await {
                    Some(a) => match a.trim().to_lowercase().as_str() {
                        "yes" | "y" => {
                            if let Err(e) = append_known_host(&path, host, port, key) {
                                p.out(&format!("警告：无法写入 known_hosts：{e}\r\n"));
                            } else {
                                p.out(&format!("已将 {display} 加入已知主机列表。\r\n"));
                            }
                            return true;
                        }
                        "no" | "n" | "" => {
                            p.out("已取消连接。\r\n");
                            return false;
                        }
                        _ => p.out("请输入 yes 或 no。\r\n"),
                    },
                    None => return false,
                }
            }
        }
        HostCheck::Changed { line } => {
            p.out(&format!(
                "\r\n\x1b[1;31m@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@\r\n\
@    警告：远程主机身份已更改！(REMOTE HOST IDENTIFICATION HAS CHANGED)    @\r\n\
@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@\x1b[0m\r\n\
可能有人正在进行中间人攻击，也可能是服务器重装或更换了主机密钥。\r\n\
服务器 {display} 发送的 {} 密钥指纹为\r\n{fp}\r\n\
与 {} 第 {line} 行记录的密钥不一致。\r\n\
\x1b[1m为安全起见，默认拒绝连接。\x1b[0m只有在你确认服务器确实更换了密钥时，才应替换旧记录。\r\n",
                key_type_name(key),
                path.display()
            ));
            loop {
                match p
                    .read_line("输入 yes 替换旧主机密钥并继续，输入 no 取消连接: ", PromptMode::Line)
                    .await
                {
                    Some(a) => match a.trim().to_lowercase().as_str() {
                        "yes" => {
                            return match replace_known_host(&path, host, port, key) {
                                Ok(()) => {
                                    p.out("已替换保存的主机密钥。\r\n");
                                    true
                                }
                                Err(e) => {
                                    p.out(&format!("无法更新 known_hosts：{e}，已取消连接。\r\n"));
                                    false
                                }
                            };
                        }
                        "no" | "n" | "" => {
                            p.out("主机密钥验证失败，已取消连接。\r\n");
                            return false;
                        }
                        _ => p.out("请输入 yes 或 no。\r\n"),
                    },
                    None => return false,
                }
            }
        }
    }
}

#[derive(Clone)]
struct ClientHandler {
    host: String,
    port: u16,
    prompter: Arc<tokio::sync::Mutex<Prompter>>,
    rejected: Arc<AtomicBool>,
}

impl client::Handler for ClientHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        key: &russh::keys::PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let pk: PublicKey = match key {
            russh::keys::PublicKeyOrCertificate::PublicKey { key, .. } => key.clone(),
            russh::keys::PublicKeyOrCertificate::Certificate(cert) => {
                PublicKey::new(cert.public_key().clone(), "")
            }
        };
        let ok = verify_host_key(&self.prompter, &self.host, self.port, &pk).await;
        if !ok {
            self.rejected.store(true, Ordering::SeqCst);
        }
        Ok(ok)
    }
}

// ---------------------------------------------------------------- targets

#[derive(Debug, Clone)]
struct Target {
    host: String,
    port: u16,
    user: Option<String>,
    identity: Option<String>,
}

fn parse_jump(spec: &str) -> Option<Target> {
    let spec = spec.trim();
    if spec.is_empty() || spec.eq_ignore_ascii_case("none") {
        return None;
    }
    let spec = spec.strip_prefix("ssh://").unwrap_or(spec);
    let (user, rest) = match spec.rfind('@') {
        Some(i) => (Some(spec[..i].to_string()).filter(|u| !u.is_empty()), &spec[i + 1..]),
        None => (None, spec),
    };
    let (host, port) = if let Some(r) = rest.strip_prefix('[') {
        let (h, tail) = r.split_once(']')?;
        let port = tail.strip_prefix(':').and_then(|p| p.parse().ok()).unwrap_or(22);
        (h.to_string(), port)
    } else if rest.matches(':').count() == 1 {
        let (h, p) = rest.split_once(':').unwrap();
        (h.to_string(), p.parse().unwrap_or(22))
    } else {
        (rest.to_string(), 22)
    };
    if host.is_empty() {
        return None;
    }
    Some(Target { host, port, user, identity: None })
}

fn resolve(profile: &SessionProfile) -> (Vec<Target>, Target) {
    let mut host = profile.host.trim().to_string();
    let mut port: u16 = if profile.port == 0 { 22 } else { profile.port.max(0) as u16 };
    let mut port_explicit = profile.port != 0 && profile.port != 22;
    let mut user = Some(profile.username.trim().to_string()).filter(|u| !u.is_empty());
    let mut identity = Some(profile.identity_file.trim().to_string()).filter(|s| !s.is_empty());
    let mut jumps: Vec<String> = Vec::new();

    let args = split_args(&profile.extra_ssh_args);
    let mut i = 0;
    while i < args.len() {
        let a = args[i].clone();
        let mut value = |inline_from: usize| -> Option<String> {
            if a.len() > inline_from {
                Some(a[inline_from..].to_string())
            } else {
                i += 1;
                args.get(i).cloned()
            }
        };
        if a == "-J" || a.starts_with("-J") {
            if let Some(v) = value(2) {
                jumps.extend(v.split(',').map(|s| s.to_string()));
            }
        } else if a == "-l" || a.starts_with("-l") {
            if let Some(v) = value(2) {
                user = Some(v);
            }
        } else if a == "-p" || a.starts_with("-p") {
            if let Some(v) = value(2) {
                if let Ok(p) = v.parse() {
                    port = p;
                    port_explicit = true;
                }
            }
        } else if a == "-i" || a.starts_with("-i") {
            if let Some(v) = value(2) {
                identity = Some(v);
            }
        } else if a == "-o" || a.starts_with("-o") {
            let v = if a == "-o" {
                i += 1;
                args.get(i).cloned().unwrap_or_default()
            } else {
                a[2..].to_string()
            };
            let (k, val) = v.split_once('=').unwrap_or((v.as_str(), ""));
            match k.to_lowercase().as_str() {
                "proxyjump" => jumps.extend(val.split(',').map(|s| s.to_string())),
                "user" => user = Some(val.to_string()),
                "port" => {
                    if let Ok(p) = val.parse() {
                        port = p;
                        port_explicit = true;
                    }
                }
                "identityfile" => identity = Some(val.to_string()),
                "hostname" => host = val.to_string(),
                _ => {}
            }
        }
        i += 1;
    }

    if let Ok(cfg) = russh_config::parse_home(&host) {
        let hc = &cfg.host_config;
        if let Some(h) = hc.hostname.clone() {
            host = h;
        }
        if user.is_none() {
            user = hc.user.clone();
        }
        if !port_explicit {
            if let Some(p) = hc.port {
                port = p;
            }
        }
        if identity.is_none() {
            identity = hc
                .identity_file
                .as_ref()
                .and_then(|v| v.first())
                .map(|p| p.to_string_lossy().into_owned());
        }
        if jumps.is_empty() {
            if let Some(j) = hc.proxy_jump.clone() {
                jumps.extend(j.split(',').map(|s| s.to_string()));
            }
        }
    }

    let jump_targets = jumps.iter().filter_map(|j| parse_jump(j)).collect();
    (jump_targets, Target { host, port, user, identity })
}

// ---------------------------------------------------------------- keys

fn default_identities() -> Vec<PathBuf> {
    let ssh = home_dir().join(".ssh");
    ["id_ed25519", "id_ecdsa", "id_rsa"]
        .iter()
        .map(|n| ssh.join(n))
        .filter(|p| p.is_file())
        .collect()
}

enum KeyLoad {
    Ok(PrivateKey),
    Encrypted,
    Failed(String),
}

fn is_encrypted_text(text: &str) -> bool {
    text.contains("aes256-ctr")
        || text.contains("aes256-cbc")
        || text.lines().any(|l| l.starts_with("Proc-Type:") && l.contains("ENCRYPTED"))
        || text.lines().any(|l| l.starts_with("Encryption:") && !l.contains("none"))
}

fn load_key(path: &Path, passphrase: Option<&str>) -> KeyLoad {
    let text = match std::fs::read(path) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(e) => return KeyLoad::Failed(format!("无法读取私钥 {}：{e}", path.display())),
    };
    match russh::keys::decode_secret_key(&text, passphrase) {
        Ok(k) => KeyLoad::Ok(k),
        Err(e) => {
            if matches!(e, russh::keys::Error::KeyIsEncrypted) || is_encrypted_text(&text) {
                KeyLoad::Encrypted
            } else {
                KeyLoad::Failed(format!("无法解析私钥 {}：{e}", path.display()))
            }
        }
    }
}

// ---------------------------------------------------------------- auth

async fn authenticate(
    handle: &mut Handle<ClientHandler>,
    prompter: &Arc<tokio::sync::Mutex<Prompter>>,
    user: &str,
    identity: Option<&str>,
    saved_password: Option<String>,
    label: &str,
) -> Result<(), String> {
    let explicit = identity.is_some();
    let keys: Vec<PathBuf> = match identity {
        Some(id) => vec![PathBuf::from(expand_home(id))],
        None => default_identities(),
    };
    for path in keys {
        if !path.is_file() {
            if explicit {
                prompter.lock().await.out(&format!("警告：找不到私钥文件 {}\r\n", path.display()));
            }
            continue;
        }
        let mut loaded = load_key(&path, None);
        let mut tries = 0;
        while matches!(loaded, KeyLoad::Encrypted) && tries < 3 {
            let prompt = format!("输入私钥 {} 的密码短语{label}: ", path.display());
            let Some(pass) = prompter.lock().await.read_line(&prompt, PromptMode::Secret).await else {
                return Err("已取消".into());
            };
            loaded = load_key(&path, Some(&pass));
            tries += 1;
            if matches!(loaded, KeyLoad::Encrypted) {
                prompter.lock().await.out("密码短语不正确。\r\n");
            }
        }
        match loaded {
            KeyLoad::Ok(key) => {
                let hash = handle.best_supported_rsa_hash().await.ok().flatten().flatten();
                let key = PrivateKeyWithHashAlg::new(Arc::new(key), hash);
                match handle.authenticate_publickey(user, key).await {
                    Ok(r) if r.success() => return Ok(()),
                    Ok(_) => {
                        if explicit {
                            prompter.lock().await.out(&format!("服务器拒绝了私钥 {}\r\n", path.display()));
                        }
                    }
                    Err(e) => return Err(format!("公钥认证出错: {e}")),
                }
            }
            KeyLoad::Encrypted => {
                prompter.lock().await.out(&format!("无法解密私钥 {}\r\n", path.display()));
            }
            KeyLoad::Failed(msg) => {
                prompter.lock().await.out(&format!("{msg}\r\n"));
            }
        }
    }

    let mut password = saved_password;
    for attempt in 0..3 {
        let pw = match password.take() {
            Some(p) if !p.is_empty() => p,
            _ => {
                let prompt = format!("{user}{label} 的密码: ");
                match prompter.lock().await.read_line(&prompt, PromptMode::Secret).await {
                    Some(p) => p,
                    None => return Err("已取消".into()),
                }
            }
        };
        match handle.authenticate_password(user, pw.clone()).await {
            Ok(r) if r.success() => return Ok(()),
            Ok(_) => {}
            Err(e) => return Err(format!("密码认证出错: {e}")),
        }
        if keyboard_interactive(handle, prompter, user, &pw).await? {
            return Ok(());
        }
        if attempt < 2 {
            prompter.lock().await.out("认证失败，请重试。\r\n");
        }
    }
    Err("认证失败 (Permission denied)".into())
}

async fn keyboard_interactive(
    handle: &mut Handle<ClientHandler>,
    prompter: &Arc<tokio::sync::Mutex<Prompter>>,
    user: &str,
    password: &str,
) -> Result<bool, String> {
    let mut resp = handle
        .authenticate_keyboard_interactive_start(user, None::<String>)
        .await
        .map_err(|e| format!("键盘交互认证出错: {e}"))?;
    let mut used_password = false;
    loop {
        match resp {
            KeyboardInteractiveAuthResponse::Success => return Ok(true),
            KeyboardInteractiveAuthResponse::Failure { .. } => return Ok(false),
            KeyboardInteractiveAuthResponse::InfoRequest { name, instructions, prompts } => {
                {
                    let p = prompter.lock().await;
                    if !name.trim().is_empty() {
                        p.out(&format!("{name}\r\n"));
                    }
                    if !instructions.trim().is_empty() {
                        p.out(&format!("{instructions}\r\n"));
                    }
                }
                let mut answers = Vec::new();
                for pr in prompts {
                    let lp = pr.prompt.to_lowercase();
                    let looks_like_password = lp.contains("password") || pr.prompt.contains("密码");
                    if !used_password && !password.is_empty() && looks_like_password && !pr.echo {
                        used_password = true;
                        answers.push(password.to_string());
                        continue;
                    }
                    let mode = if pr.echo { PromptMode::Line } else { PromptMode::Secret };
                    match prompter.lock().await.read_line(&pr.prompt, mode).await {
                        Some(a) => answers.push(a),
                        None => return Err("已取消".into()),
                    }
                }
                resp = handle
                    .authenticate_keyboard_interactive_respond(answers)
                    .await
                    .map_err(|e| format!("键盘交互认证出错: {e}"))?;
            }
        }
    }
}

// ---------------------------------------------------------------- session

async fn connect_target(
    target: &Target,
    prompter: Arc<tokio::sync::Mutex<Prompter>>,
    via: Option<russh::Channel<client::Msg>>,
) -> Result<Handle<ClientHandler>, String> {
    let rejected = Arc::new(AtomicBool::new(false));
    let handler = ClientHandler {
        host: target.host.clone(),
        port: target.port,
        prompter,
        rejected: rejected.clone(),
    };
    let mut config = client::Config::default();
    config.inactivity_timeout = None;
    config.keepalive_interval = Some(Duration::from_secs(30));
    let config = Arc::new(config);
    let result = match via {
        Some(channel) => client::connect_stream(config, channel.into_stream(), handler).await,
        None => client::connect(config, (target.host.as_str(), target.port), handler).await,
    };
    result.map_err(|e| {
        if rejected.load(Ordering::SeqCst) {
            "主机密钥验证未通过".to_string()
        } else {
            format!("无法连接 {}:{}: {e}", target.host, target.port)
        }
    })
}

async fn run_session(
    profile: SessionProfile,
    credentials: CredentialStore,
    cols: u16,
    rows: u16,
    sink: EventSink,
    rx: mpsc::UnboundedReceiver<Cmd>,
) {
    let prompter = Arc::new(tokio::sync::Mutex::new(Prompter {
        rx,
        sink: sink.clone(),
        pending: VecDeque::new(),
        last_resize: None,
    }));
    if let Err(reason) = run_session_inner(&profile, &credentials, cols, rows, &sink, prompter).await {
        sink(TransportEvent::Disconnected(reason));
    }
}

async fn run_session_inner(
    profile: &SessionProfile,
    credentials: &CredentialStore,
    cols: u16,
    rows: u16,
    sink: &EventSink,
    prompter: Arc<tokio::sync::Mutex<Prompter>>,
) -> Result<(), String> {
    if profile.host.trim().is_empty() {
        return Err("未指定主机".into());
    }
    let (jumps, target) = resolve(profile);
    let default_user = user_name();
    let saved_password = if profile.has_saved_password {
        credentials.load_password(&profile.id).filter(|p| !p.is_empty())
    } else {
        None
    };

    let mut jump_handles: Vec<Handle<ClientHandler>> = Vec::new();
    let mut via: Option<russh::Channel<client::Msg>> = None;
    let mut chain: Vec<Target> = jumps;
    chain.push(target.clone());
    let last = chain.len() - 1;
    for idx in 0..chain.len() {
        let mut hop = chain[idx].clone();
        if hop.user.is_none() {
            hop.user = target.user.clone().or_else(|| Some(default_user.clone()));
        }
        if idx == last {
            hop.identity = target.identity.clone();
        } else if hop.identity.is_none() {
            // Jump hosts use their own ~/.ssh/config identity or defaults.
            if let Ok(cfg) = russh_config::parse_home(&hop.host) {
                hop.identity = cfg
                    .host_config
                    .identity_file
                    .as_ref()
                    .and_then(|v| v.first())
                    .map(|p| p.to_string_lossy().into_owned());
                if chain[idx].user.is_none() {
                    if let Some(u) = cfg.host_config.user.clone() {
                        hop.user = Some(u);
                    }
                }
            }
        }
        let label = if idx == last { String::new() } else { format!("（跳板机 {}）", hop.host) };
        prompter.lock().await.out(&format!("正在连接 {}:{}...\r\n", hop.host, hop.port));
        let mut handle = connect_target(&hop, prompter.clone(), via.take()).await?;
        let user = hop.user.clone().unwrap_or_else(|| default_user.clone());
        let pw = if idx == last { saved_password.clone() } else { None };
        authenticate(&mut handle, &prompter, &user, hop.identity.as_deref(), pw, &label).await?;
        if idx != last {
            let next = &chain[idx + 1];
            let channel = handle
                .channel_open_direct_tcpip(next.host.clone(), next.port as u32, "127.0.0.1", 0)
                .await
                .map_err(|e| format!("跳板机无法连接 {}:{}: {e}", next.host, next.port))?;
            via = Some(channel);
            jump_handles.push(handle);
        } else {
            return run_shell(handle, prompter, cols, rows, sink, jump_handles).await;
        }
    }
    Err("SSH 连接失败".into())
}

async fn run_shell(
    handle: Handle<ClientHandler>,
    prompter: Arc<tokio::sync::Mutex<Prompter>>,
    cols: u16,
    rows: u16,
    sink: &EventSink,
    _jumps: Vec<Handle<ClientHandler>>,
) -> Result<(), String> {
    let (mut rx, pending, last_resize) = {
        let mut p = prompter.lock().await;
        let pending: Vec<u8> = p.pending.drain(..).collect();
        let last_resize = p.last_resize.take();
        let (_tx, dummy) = mpsc::unbounded_channel();
        let rx = std::mem::replace(&mut p.rx, dummy);
        (rx, pending, last_resize)
    };
    let (cols, rows) = last_resize.unwrap_or((cols, rows));

    let mut channel = handle
        .channel_open_session()
        .await
        .map_err(|e| format!("无法打开会话: {e}"))?;
    channel
        .request_pty(true, "xterm-256color", cols as u32, rows as u32, 0, 0, &[])
        .await
        .map_err(|e| format!("请求伪终端失败: {e}"))?;
    channel
        .request_shell(true)
        .await
        .map_err(|e| format!("请求 shell 失败: {e}"))?;
    sink(TransportEvent::Connected);

    if !pending.is_empty() {
        let _ = channel.data_bytes(pending).await;
    }

    let mut exit: Option<u32> = None;
    loop {
        let cmd = tokio::select! {
            c = rx.recv() => c,
            msg = channel.wait() => {
                match msg {
                    Some(ChannelMsg::Data { data }) => sink(TransportEvent::Data(data.to_vec())),
                    Some(ChannelMsg::ExtendedData { data, .. }) => sink(TransportEvent::Data(data.to_vec())),
                    Some(ChannelMsg::ExitStatus { exit_status }) => exit = Some(exit_status),
                    Some(ChannelMsg::Close) | None => break,
                    _ => {}
                }
                continue;
            }
        };
        match cmd {
            None | Some(Cmd::Close) => {
                let _ = channel.close().await;
                let _ = handle.disconnect(Disconnect::ByApplication, "", "en").await;
                return Ok(());
            }
            Some(Cmd::Input(bytes)) => {
                if channel.data_bytes(bytes).await.is_err() {
                    break;
                }
            }
            Some(Cmd::Resize(c, r)) => {
                let _ = channel.window_change(c as u32, r as u32, 0, 0).await;
            }
        }
    }
    let _ = handle.disconnect(Disconnect::ByApplication, "", "en").await;
    match exit {
        Some(code) => Err(format!("SSH 会话已结束 (code={code})")),
        None => Err("SSH 连接已断开".into()),
    }
}
