//! Session transports: SSH (system ssh in a PTY/ConPTY), Telnet (TCP + RFC 854),
//! serial ports, and a local shell (used by tests and for local work).
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};

use crate::credentials::CredentialStore;
use crate::model::{Protocol, SerialFlowControl, SerialParity, SessionProfile};
use crate::storage::home_dir;
use crate::telnet::TelnetProtocol;

#[derive(Debug, Clone, PartialEq)]
pub enum TransportEvent {
    Connected,
    Data(Vec<u8>),
    Disconnected(String),
}

pub type EventSink = Arc<dyn Fn(TransportEvent) + Send + Sync>;

pub trait Transport: Send + Sync {
    fn write(&self, bytes: &[u8]);
    fn resize(&self, cols: u16, rows: u16);
    fn close(&self);
}

/// Starts the transport for a profile on a background thread.
pub fn start_transport(
    profile: &SessionProfile,
    credentials: CredentialStore,
    cols: u16,
    rows: u16,
    sink: EventSink,
) -> Arc<dyn Transport> {
    match profile.protocol {
        Protocol::SSH => {
            let t = Arc::new(PtyTransport::ssh(profile.clone(), credentials));
            t.start(cols, rows, sink);
            t
        }
        Protocol::TELNET => {
            let t = Arc::new(TelnetTransport::new(profile.clone()));
            t.start(cols, rows, sink);
            t
        }
        Protocol::SERIAL => {
            let t = Arc::new(SerialTransport::new(profile.clone()));
            t.start(sink);
            t
        }
    }
}

/// Starts a local program (e.g. the user's shell or nano) in a PTY.
pub fn start_local(
    program: &str,
    args: &[String],
    cols: u16,
    rows: u16,
    sink: EventSink,
) -> Arc<dyn Transport> {
    let t = Arc::new(PtyTransport::local(program.to_string(), args.to_vec()));
    t.start(cols, rows, sink);
    t
}

pub fn default_shell() -> String {
    if cfg!(windows) {
        std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into())
    } else {
        std::env::var("SHELL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/bin/bash".into())
    }
}

// ---------------------------------------------------------------- PTY

enum PtyKind {
    Ssh { profile: SessionProfile, credentials: CredentialStore },
    Local { program: String, args: Vec<String> },
}

pub struct PtyTransport {
    kind: PtyKind,
    master: Mutex<Option<Box<dyn MasterPty + Send>>>,
    writer: Mutex<Option<Box<dyn Write + Send>>>,
    killer: Mutex<Option<Box<dyn ChildKiller + Send + Sync>>>,
    desired: Mutex<(u16, u16)>,
    closed: AtomicBool,
    askpass_dir: Mutex<Option<PathBuf>>,
    identity_copy: Mutex<Option<crate::identity::IdentityCopy>>,
}

impl PtyTransport {
    fn ssh(profile: SessionProfile, credentials: CredentialStore) -> Self {
        Self::new(PtyKind::Ssh { profile, credentials })
    }

    fn local(program: String, args: Vec<String>) -> Self {
        Self::new(PtyKind::Local { program, args })
    }

    fn new(kind: PtyKind) -> Self {
        Self {
            kind,
            master: Mutex::new(None),
            writer: Mutex::new(None),
            killer: Mutex::new(None),
            desired: Mutex::new((80, 24)),
            closed: AtomicBool::new(false),
            askpass_dir: Mutex::new(None),
            identity_copy: Mutex::new(None),
        }
    }

    fn start(self: &Arc<Self>, cols: u16, rows: u16, sink: EventSink) {
        *self.desired.lock().unwrap() = (cols.max(2), rows.max(1));
        let me = self.clone();
        std::thread::Builder::new()
            .name("voiletxterm-pty".into())
            .spawn(move || me.run(sink))
            .ok();
    }

    fn build_command(&self) -> Result<CommandBuilder, String> {
        match &self.kind {
            PtyKind::Local { program, args } => {
                let mut cmd = CommandBuilder::new(program);
                for a in args {
                    cmd.arg(a);
                }
                cmd.cwd(home_dir());
                Ok(cmd)
            }
            PtyKind::Ssh { profile, credentials } => {
                let ssh_bin = if cfg!(windows) {
                    let sys = PathBuf::from("C:\\Windows\\System32\\OpenSSH\\ssh.exe");
                    if sys.exists() { sys.to_string_lossy().into_owned() } else { "ssh".into() }
                } else {
                    "ssh".to_string()
                };
                let mut cmd = CommandBuilder::new(ssh_bin);
                if profile.port > 0 && profile.port != 22 {
                    cmd.arg("-p");
                    cmd.arg(profile.port.to_string());
                }
                if !profile.identity_file.trim().is_empty() {
                    let original = PathBuf::from(expand_home(profile.identity_file.trim()));
                    cmd.arg("-i");
                    // Use a private copy so keys readable by other users still
                    // work; fall back to the original if copying fails.
                    match crate::identity::prepare(&original) {
                        Ok(copy) => {
                            cmd.arg(copy.path().as_os_str().to_owned());
                            *self.identity_copy.lock().unwrap() = Some(copy);
                        }
                        Err(_) => {
                            cmd.arg(original.as_os_str().to_owned());
                        }
                    }
                }
                for a in split_args(&profile.extra_ssh_args) {
                    cmd.arg(a);
                }
                let host = profile.host.trim();
                if host.is_empty() {
                    return Err("未指定主机".into());
                }
                let target = if !profile.username.trim().is_empty() {
                    format!("{}@{}", profile.username.trim(), host)
                } else {
                    host.to_string()
                };
                cmd.arg(target);
                cmd.cwd(home_dir());

                if profile.has_saved_password && credentials.load_password(&profile.id).is_some_and(|p| !p.is_empty()) {
                    if let Ok(exe) = std::env::current_exe() {
                        let dir = make_askpass_helper(&exe)?;
                        let helper = dir.join(if cfg!(windows) { "askpass.cmd" } else { "askpass.sh" });
                        cmd.env("SSH_ASKPASS", helper.to_string_lossy().into_owned());
                        cmd.env("SSH_ASKPASS_REQUIRE", "force");
                        cmd.env("VOILETXTERM_ASKPASS_SESSION_ID", profile.id.clone());
                        if std::env::var_os("DISPLAY").is_none() {
                            cmd.env("DISPLAY", ":0");
                        }
                        *self.askpass_dir.lock().unwrap() = Some(dir);
                    }
                }
                Ok(cmd)
            }
        }
    }

    fn run(&self, sink: EventSink) {
        let mut cmd = match self.build_command() {
            Ok(c) => c,
            Err(e) => {
                self.cleanup_askpass();
                sink(TransportEvent::Disconnected(format!("SSH 启动失败: {e}")));
                return;
            }
        };
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        if !cfg!(windows) && std::env::var_os("LANG").is_none() {
            cmd.env("LANG", "en_US.UTF-8");
        }

        let (cols, rows) = *self.desired.lock().unwrap();
        let pty_system = native_pty_system();
        let pair = match pty_system.openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 }) {
            Ok(p) => p,
            Err(e) => {
                self.cleanup_askpass();
                sink(TransportEvent::Disconnected(format!("无法创建伪终端: {e}")));
                return;
            }
        };
        let mut child = match pair.slave.spawn_command(cmd) {
            Ok(c) => c,
            Err(e) => {
                self.cleanup_askpass();
                sink(TransportEvent::Disconnected(format!("启动失败: {e}")));
                return;
            }
        };
        drop(pair.slave);
        let mut reader = match pair.master.try_clone_reader() {
            Ok(r) => r,
            Err(e) => {
                self.cleanup_askpass();
                sink(TransportEvent::Disconnected(format!("无法读取伪终端: {e}")));
                return;
            }
        };
        let writer = pair.master.take_writer().ok();
        *self.writer.lock().unwrap() = writer;
        *self.killer.lock().unwrap() = Some(child.clone_killer());
        *self.master.lock().unwrap() = Some(pair.master);

        // Apply a resize that arrived while the pty was being created.
        let (lc, lr) = *self.desired.lock().unwrap();
        if (lc, lr) != (cols, rows) {
            if let Some(m) = self.master.lock().unwrap().as_ref() {
                let _ = m.resize(PtySize { rows: lr, cols: lc, pixel_width: 0, pixel_height: 0 });
            }
        }
        if self.closed.load(Ordering::SeqCst) {
            if let Some(k) = self.killer.lock().unwrap().as_mut() {
                let _ = k.kill();
            }
        }

        sink(TransportEvent::Connected);

        let mut buf = [0u8; 8192];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => sink(TransportEvent::Data(buf[..n].to_vec())),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break, // EIO on Linux when the child exits
            }
        }
        let status = child.wait().ok();
        self.cleanup_askpass();
        if !self.closed.load(Ordering::SeqCst) {
            let code = status.map(|s| s.exit_code() as i64).unwrap_or(-1);
            let what = match self.kind {
                PtyKind::Ssh { .. } => "SSH 进程已退出",
                PtyKind::Local { .. } => "进程已退出",
            };
            sink(TransportEvent::Disconnected(format!("{what} (code={code})")));
        }
    }

    fn cleanup_askpass(&self) {
        if let Some(dir) = self.askpass_dir.lock().unwrap().take() {
            let _ = std::fs::remove_dir_all(dir);
        }
        // Drops the private key copy, which deletes it.
        drop(self.identity_copy.lock().unwrap().take());
    }
}

impl Transport for PtyTransport {
    fn write(&self, bytes: &[u8]) {
        if let Some(w) = self.writer.lock().unwrap().as_mut() {
            let _ = w.write_all(bytes);
            let _ = w.flush();
        }
    }

    fn resize(&self, cols: u16, rows: u16) {
        let size = (cols.max(2), rows.max(1));
        *self.desired.lock().unwrap() = size;
        if let Some(m) = self.master.lock().unwrap().as_ref() {
            let _ = m.resize(PtySize { rows: size.1, cols: size.0, pixel_width: 0, pixel_height: 0 });
        }
    }

    fn close(&self) {
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Some(k) = self.killer.lock().unwrap().as_mut() {
            let _ = k.kill();
        }
        self.cleanup_askpass();
    }
}

/// Writes a helper script that re-invokes this binary with --askpass. The
/// password itself is never written to disk: --askpass reads it from the
/// credential store using VOILETXTERM_ASKPASS_SESSION_ID.
fn make_askpass_helper(exe: &std::path::Path) -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join(format!("voiletxterm-askpass-{}-{}", std::process::id(), crate::model::new_id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    }
    if cfg!(windows) {
        let script = dir.join("askpass.cmd");
        let content = format!("@echo off\r\n\"{}\" --askpass %*\r\n", exe.display());
        std::fs::write(&script, content).map_err(|e| e.to_string())?;
    } else {
        let script = dir.join("askpass.sh");
        let escaped = exe.to_string_lossy().replace('\'', "'\\''");
        let content = format!("#!/bin/sh\nexec '{escaped}' --askpass \"$@\"\n");
        std::fs::write(&script, content).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700));
        }
    }
    Ok(dir)
}

pub fn expand_home(path: &str) -> String {
    if path == "~" || path.starts_with("~/") || (cfg!(windows) && path.starts_with("~\\")) {
        format!("{}{}", home_dir().to_string_lossy(), &path[1..])
    } else {
        path.to_string()
    }
}

pub fn split_args(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut has = false;
    for ch in raw.chars() {
        match quote {
            Some(q) => {
                if ch == q {
                    quote = None;
                } else {
                    current.push(ch);
                }
            }
            None => {
                if ch == '"' || ch == '\'' {
                    quote = Some(ch);
                    has = true;
                } else if ch.is_whitespace() {
                    if has || !current.is_empty() {
                        out.push(std::mem::take(&mut current));
                        has = false;
                    }
                } else {
                    current.push(ch);
                }
            }
        }
    }
    if has || !current.is_empty() {
        out.push(current);
    }
    out
}

// ---------------------------------------------------------------- Telnet

pub struct TelnetTransport {
    profile: SessionProfile,
    stream: Mutex<Option<TcpStream>>,
    protocol: Mutex<TelnetProtocol>,
    closed: AtomicBool,
}

impl TelnetTransport {
    fn new(profile: SessionProfile) -> Self {
        Self {
            profile,
            stream: Mutex::new(None),
            protocol: Mutex::new(TelnetProtocol::new(80, 24)),
            closed: AtomicBool::new(false),
        }
    }

    fn start(self: &Arc<Self>, cols: u16, rows: u16, sink: EventSink) {
        *self.protocol.lock().unwrap() = TelnetProtocol::new(cols, rows);
        let me = self.clone();
        std::thread::Builder::new()
            .name("voiletxterm-telnet".into())
            .spawn(move || me.run(sink))
            .ok();
    }

    fn write_raw(&self, bytes: &[u8]) {
        if let Some(s) = self.stream.lock().unwrap().as_mut() {
            let _ = s.write_all(bytes);
            let _ = s.flush();
        }
    }

    fn run(&self, sink: EventSink) {
        let host = self.profile.host.trim().to_string();
        let port = if self.profile.port > 0 { self.profile.port as u16 } else { 23 };
        let addr = match (host.as_str(), port).to_socket_addrs().ok().and_then(|mut a| a.next()) {
            Some(a) => a,
            None => {
                sink(TransportEvent::Disconnected(format!("Telnet 连接失败: 无法解析主机 {host}")));
                return;
            }
        };
        let sock = match TcpStream::connect_timeout(&addr, Duration::from_secs(10)) {
            Ok(s) => s,
            Err(e) => {
                if !self.closed.load(Ordering::SeqCst) {
                    sink(TransportEvent::Disconnected(format!("Telnet 连接失败: {e}")));
                }
                return;
            }
        };
        let _ = sock.set_nodelay(true);
        let mut reader = match sock.try_clone() {
            Ok(r) => r,
            Err(e) => {
                sink(TransportEvent::Disconnected(format!("Telnet 连接失败: {e}")));
                return;
            }
        };
        *self.stream.lock().unwrap() = Some(sock);
        if self.closed.load(Ordering::SeqCst) {
            self.close();
            return;
        }
        sink(TransportEvent::Connected);
        let mut buf = [0u8; 4096];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    let res = self.protocol.lock().unwrap().process_incoming(&buf[..n]);
                    if !res.replies.is_empty() {
                        self.write_raw(&res.replies);
                    }
                    if !res.display.is_empty() {
                        sink(TransportEvent::Data(res.display));
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        if !self.closed.load(Ordering::SeqCst) {
            sink(TransportEvent::Disconnected("Telnet 远端关闭了连接".into()));
        }
    }
}

impl Transport for TelnetTransport {
    fn write(&self, bytes: &[u8]) {
        let escaped = TelnetProtocol::escape_outgoing(bytes);
        self.write_raw(&escaped);
    }

    fn resize(&self, cols: u16, rows: u16) {
        let msg = self.protocol.lock().unwrap().update_window_size(cols, rows);
        if let Some(m) = msg {
            self.write_raw(&m);
        }
    }

    fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        if let Some(s) = self.stream.lock().unwrap().take() {
            let _ = s.shutdown(std::net::Shutdown::Both);
        }
    }
}

// ---------------------------------------------------------------- Serial

pub struct SerialTransport {
    profile: SessionProfile,
    port: Mutex<Option<Box<dyn serialport::SerialPort>>>,
    closed: AtomicBool,
}

impl SerialTransport {
    fn new(profile: SessionProfile) -> Self {
        Self { profile, port: Mutex::new(None), closed: AtomicBool::new(false) }
    }

    fn start(self: &Arc<Self>, sink: EventSink) {
        let me = self.clone();
        std::thread::Builder::new()
            .name("voiletxterm-serial".into())
            .spawn(move || me.run(sink))
            .ok();
    }

    fn run(&self, sink: EventSink) {
        let p = &self.profile;
        let parity = match p.parity {
            SerialParity::NONE => serialport::Parity::None,
            SerialParity::EVEN => serialport::Parity::Even,
            SerialParity::ODD => serialport::Parity::Odd,
        };
        let stop = if p.stop_bits == 2 { serialport::StopBits::Two } else { serialport::StopBits::One };
        let data = match p.data_bits {
            5 => serialport::DataBits::Five,
            6 => serialport::DataBits::Six,
            7 => serialport::DataBits::Seven,
            _ => serialport::DataBits::Eight,
        };
        let flow = match p.flow_control {
            SerialFlowControl::NONE => serialport::FlowControl::None,
            SerialFlowControl::RTS_CTS => serialport::FlowControl::Hardware,
            SerialFlowControl::XON_XOFF => serialport::FlowControl::Software,
        };
        let opened = serialport::new(p.serial_port.trim(), p.baud_rate.max(1) as u32)
            .parity(parity)
            .stop_bits(stop)
            .data_bits(data)
            .flow_control(flow)
            .timeout(Duration::from_millis(150))
            .open();
        let port = match opened {
            Ok(port) => port,
            Err(e) => {
                sink(TransportEvent::Disconnected(format!(
                    "无法打开串口 {}（请检查设备是否存在或权限是否足够）: {}",
                    p.serial_port, e
                )));
                return;
            }
        };
        let mut reader = match port.try_clone() {
            Ok(r) => r,
            Err(e) => {
                sink(TransportEvent::Disconnected(format!("串口异常: {e}")));
                return;
            }
        };
        *self.port.lock().unwrap() = Some(port);
        if self.closed.load(Ordering::SeqCst) {
            return;
        }
        sink(TransportEvent::Connected);
        let mut buf = [0u8; 4096];
        loop {
            if self.closed.load(Ordering::SeqCst) {
                return;
            }
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => sink(TransportEvent::Data(buf[..n].to_vec())),
                Err(e) if e.kind() == std::io::ErrorKind::TimedOut || e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        if !self.closed.load(Ordering::SeqCst) {
            sink(TransportEvent::Disconnected("串口已断开".into()));
        }
    }
}

impl Transport for SerialTransport {
    fn write(&self, bytes: &[u8]) {
        if let Some(p) = self.port.lock().unwrap().as_mut() {
            let _ = p.write_all(bytes);
            let _ = p.flush();
        }
    }
    fn resize(&self, _cols: u16, _rows: u16) {}
    fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        self.port.lock().unwrap().take();
    }
}

pub fn list_serial_ports() -> Vec<(String, String)> {
    serialport::available_ports()
        .map(|ports| {
            ports
                .into_iter()
                .map(|p| {
                    let desc = match &p.port_type {
                        serialport::SerialPortType::UsbPort(info) => {
                            info.product.clone().or_else(|| info.manufacturer.clone()).unwrap_or_else(|| "USB".into())
                        }
                        serialport::SerialPortType::PciPort => "PCI".into(),
                        serialport::SerialPortType::BluetoothPort => "Bluetooth".into(),
                        _ => String::new(),
                    };
                    (p.port_name, desc)
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_extra_args() {
        assert_eq!(split_args("-J jumpbox -o \"StrictHostKeyChecking no\""), vec!["-J", "jumpbox", "-o", "StrictHostKeyChecking no"]);
        assert!(split_args("   ").is_empty());
    }

    #[test]
    fn telnet_transport_roundtrip() {
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            s.write_all(&[255, 253, 31, b'h', b'i']).unwrap();
            let mut got = Vec::new();
            s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            let mut buf = [0u8; 64];
            while got.len() < 12 {
                match s.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => got.extend_from_slice(&buf[..n]),
                }
            }
            got
        });
        let profile = SessionProfile { protocol: Protocol::TELNET, host: "127.0.0.1".into(), port: port as i32, ..Default::default() };
        let events = Arc::new(Mutex::new(Vec::new()));
        let ev2 = events.clone();
        let sink: EventSink = Arc::new(move |e| ev2.lock().unwrap().push(e));
        let creds = CredentialStore::new(std::env::temp_dir().join("vx-none"));
        let t = start_transport(&profile, creds, 80, 24, sink);
        std::thread::sleep(Duration::from_millis(500));
        t.close();
        let got = server.join().unwrap();
        assert!(got.starts_with(&[255, 251, 31]), "client should accept NAWS: {got:?}");
        let evs = events.lock().unwrap();
        assert!(evs.contains(&TransportEvent::Connected));
        assert!(evs.iter().any(|e| matches!(e, TransportEvent::Data(d) if d == b"hi")));
    }
}
