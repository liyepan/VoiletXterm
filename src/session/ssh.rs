use crate::session::{Transport, TransportEvent};
use crate::storage::sessions::SessionSpec;
use anyhow::{Context, Result};
use parking_lot::Mutex;
use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use std::io::{Read, Write};
use std::sync::Arc;
use std::thread;

pub struct SshTransport {
    master: Mutex<Box<dyn MasterPty + Send>>,
    writer: Mutex<Box<dyn Write + Send>>,
    child: Arc<Mutex<Box<dyn portable_pty::Child + Send + Sync>>>,
}

impl SshTransport {
    pub fn connect(
        spec: &SessionSpec,
        cols: u16,
        rows: u16,
        tx: smol::channel::Sender<TransportEvent>,
    ) -> Result<Self> {
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: rows.max(1),
                cols: cols.max(1),
                pixel_width: 0,
                pixel_height: 0,
            })
            .context("打开伪终端 (PTY) 失败")?;

        let mut cmd = CommandBuilder::new(ssh_program());
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");

        if !spec.password.is_empty() {
            if let Ok(exe) = std::env::current_exe() {
                cmd.env("SSH_ASKPASS", exe.to_string_lossy().to_string());
                cmd.env("SSH_ASKPASS_REQUIRE", "force");
                cmd.env("VOILET_ASKPASS_PASSWORD", &spec.password);
                if std::env::var_os("DISPLAY").is_none() {
                    cmd.env("DISPLAY", "voiletxterm:0");
                }
            }
        }

        if spec.port != 22 && spec.port > 0 {
            cmd.arg("-p");
            cmd.arg(spec.port.to_string());
        }
        if !spec.key_file.trim().is_empty() {
            cmd.arg("-i");
            cmd.arg(spec.key_file.trim());
        }
        if !spec.jump_host.trim().is_empty() {
            cmd.arg("-J");
            cmd.arg(spec.jump_host.trim());
        }
        for opt in &spec.extra_options {
            if !opt.trim().is_empty() {
                cmd.arg(opt.trim());
            }
        }

        let target = if spec.user.trim().is_empty() {
            spec.host.trim().to_string()
        } else {
            format!("{}@{}", spec.user.trim(), spec.host.trim())
        };
        cmd.arg(target);

        if !spec.remote_command.trim().is_empty() {
            cmd.arg(spec.remote_command.trim());
        }

        let child = pair
            .slave
            .spawn_command(cmd)
            .context("启动系统 ssh 客户端失败（请确认 ssh 在 PATH 中）")?;
        drop(pair.slave);

        let mut reader = pair.master.try_clone_reader().context("克隆 PTY reader 失败")?;
        let writer = pair.master.take_writer().context("获取 PTY writer 失败")?;
        let child_arc = Arc::new(Mutex::new(child));
        let child_wait = Arc::clone(&child_arc);

        thread::Builder::new()
            .name("vx-ssh-reader".into())
            .spawn(move || {
                let mut buf = [0u8; 8192];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            if tx.send_blocking(TransportEvent::Data(buf[..n].to_vec())).is_err() {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                let reason = match child_wait.lock().wait() {
                    Ok(status) if status.success() => "SSH 会话已结束".to_string(),
                    Ok(status) => format!("SSH 已退出 ({status})"),
                    Err(e) => format!("SSH 连接已断开 ({e})"),
                };
                let _ = tx.send_blocking(TransportEvent::Closed(reason));
            })
            .context("创建 SSH 读取线程失败")?;

        Ok(Self {
            master: Mutex::new(pair.master),
            writer: Mutex::new(writer),
            child: child_arc,
        })
    }
}

impl Transport for SshTransport {
    fn write(&self, data: &[u8]) -> Result<()> {
        let mut w = self.writer.lock();
        w.write_all(data)?;
        w.flush()?;
        Ok(())
    }

    fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        self.master.lock().resize(PtySize {
            rows: rows.max(1),
            cols: cols.max(1),
            pixel_width: 0,
            pixel_height: 0,
        })?;
        Ok(())
    }

    fn close(&self) {
        let _ = self.child.lock().kill();
    }
}

fn ssh_program() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "ssh.exe"
    }
    #[cfg(not(target_os = "windows"))]
    {
        "ssh"
    }
}
