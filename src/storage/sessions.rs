use crate::storage::config::config_dir;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SessionType {
    #[default]
    Ssh,
    Telnet,
    Serial,
}

impl SessionType {
    pub fn badge(self) -> &'static str {
        match self {
            Self::Ssh => "SSH",
            Self::Telnet => "TEL",
            Self::Serial => "SER",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Ssh => "SSH",
            Self::Telnet => "Telnet",
            Self::Serial => "串口",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionSpec {
    pub id: String,
    pub session_type: SessionType,
    pub name: String,

    // SSH / Telnet
    pub host: String,
    pub port: u16,
    pub user: String,
    pub key_file: String,
    pub jump_host: String,
    pub remote_command: String,
    pub extra_options: Vec<String>,

    // Never serialized; password is kept in OS keyring / encrypted credential store.
    #[serde(skip)]
    pub password: String,
    pub save_password: bool,

    // Serial
    pub serial_port: String,
    pub baud_rate: u32,
    pub data_bits: u8,
    pub stop_bits: u8,
    pub parity: String,
    pub flow_control: String,
    pub local_echo: bool,
}

impl Default for SessionSpec {
    fn default() -> Self {
        Self {
            id: generate_id(),
            session_type: SessionType::Ssh,
            name: String::new(),
            host: String::new(),
            port: 22,
            user: String::new(),
            key_file: String::new(),
            jump_host: String::new(),
            remote_command: String::new(),
            extra_options: Vec::new(),
            password: String::new(),
            save_password: false,
            serial_port: String::new(),
            baud_rate: 115_200,
            data_bits: 8,
            stop_bits: 1,
            parity: "none".to_string(),
            flow_control: "none".to_string(),
            local_echo: false,
        }
    }
}

pub fn generate_id() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    let v: u64 = rng.r#gen();
    format!("sess_{v:016x}")
}

impl SessionSpec {
    pub fn credential_key(&self) -> String {
        match self.session_type {
            SessionType::Serial => format!("serial://{}", self.serial_port),
            SessionType::Telnet => format!("telnet://{}:{}", self.host, self.port),
            SessionType::Ssh => {
                let u = if self.user.is_empty() { "default" } else { &self.user };
                format!("ssh://{}@{}:{}", u, self.host, self.port)
            }
        }
    }

    pub fn display_name(&self) -> String {
        if !self.name.trim().is_empty() {
            return self.name.trim().to_string();
        }
        match self.session_type {
            SessionType::Serial => {
                if self.serial_port.is_empty() {
                    "串口".to_string()
                } else {
                    self.serial_port.clone()
                }
            }
            SessionType::Telnet => {
                if self.host.is_empty() {
                    "Telnet".to_string()
                } else {
                    format!("telnet://{}:{}", self.host, self.port)
                }
            }
            SessionType::Ssh => {
                if self.host.is_empty() {
                    "SSH".to_string()
                } else if self.user.is_empty() {
                    self.host.clone()
                } else {
                    format!("{}@{}", self.user, self.host)
                }
            }
        }
    }

    pub fn summary(&self) -> String {
        match self.session_type {
            SessionType::Ssh => {
                if self.user.is_empty() {
                    format!("SSH {}:{}", self.host, self.port)
                } else {
                    format!("SSH {}@{}:{}", self.user, self.host, self.port)
                }
            }
            SessionType::Telnet => format!("Telnet {}:{}", self.host, self.port),
            SessionType::Serial => {
                let p = if self.serial_port.is_empty() { "?" } else { &self.serial_port };
                format!("串口 {} @ {}", p, self.baud_rate)
            }
        }
    }

    pub fn is_valid(&self) -> bool {
        match self.session_type {
            SessionType::Ssh | SessionType::Telnet => !self.host.trim().is_empty() && self.port > 0,
            SessionType::Serial => !self.serial_port.trim().is_empty() && self.baud_rate > 0,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SessionStore {
    sessions: Vec<SessionSpec>,
    path: PathBuf,
}

impl SessionStore {
    pub fn load() -> Self {
        Self::load_from(config_dir().join("sessions.json"))
    }

    pub fn load_from(path: PathBuf) -> Self {
        let sessions = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Vec<SessionSpec>>(&raw).ok())
            .unwrap_or_default();
        Self { sessions, path }
    }

    pub fn sessions(&self) -> &[SessionSpec] {
        &self.sessions
    }

    pub fn upsert(&mut self, mut spec: SessionSpec) -> Result<()> {
        if spec.id.is_empty() {
            spec.id = generate_id();
        }
        if let Some(existing) = self.sessions.iter_mut().find(|s| s.id == spec.id) {
            *existing = spec;
        } else {
            self.sessions.push(spec);
        }
        self.save()
    }

    pub fn remove(&mut self, id: &str) -> Result<Option<SessionSpec>> {
        if let Some(idx) = self.sessions.iter().position(|s| s.id == id) {
            let removed = self.sessions.remove(idx);
            self.save()?;
            return Ok(Some(removed));
        }
        Ok(None)
    }

    pub fn save(&self) -> Result<()> {
        save_sessions_to(&self.path, &self.sessions)
    }
}

fn save_sessions_to(path: &Path, sessions: &[SessionSpec]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(sessions)?;
    fs::write(path, json)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_store_never_serializes_password() {
        let dir = std::env::temp_dir().join(format!("vx_sess_test_{}", std::process::id()));
        let path = dir.join("sessions.json");
        let mut store = SessionStore::load_from(path.clone());
        let spec = SessionSpec {
            name: "Prod".into(),
            host: "10.0.0.1".into(),
            port: 2222,
            user: "admin".into(),
            password: "super-secret-password".into(),
            save_password: true,
            ..Default::default()
        };
        store.upsert(spec).unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("super-secret-password"));

        let reloaded = SessionStore::load_from(path);
        assert_eq!(reloaded.sessions().len(), 1);
        assert_eq!(reloaded.sessions()[0].host, "10.0.0.1");
        assert!(reloaded.sessions()[0].password.is_empty());
        assert!(reloaded.sessions()[0].save_password);
        let _ = fs::remove_dir_all(&dir);
    }
}
