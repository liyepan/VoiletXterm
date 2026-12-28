//! config.json / sessions.json in the same directory and format as v2.x.
use std::fs;
use std::path::{Path, PathBuf};

use crate::model::{AppConfig, SessionProfile};

pub fn default_config_dir() -> PathBuf {
    if cfg!(windows) {
        if let Some(appdata) = std::env::var_os("APPDATA").filter(|v| !v.is_empty()) {
            return PathBuf::from(appdata).join("VoiletXterm");
        }
    }
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(xdg).join("VoiletXterm");
    }
    home_dir().join(".config").join("VoiletXterm")
}

pub fn home_dir() -> PathBuf {
    if cfg!(windows) {
        if let Some(p) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
            return PathBuf::from(p);
        }
    }
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

pub fn user_name() -> String {
    let key = if cfg!(windows) { "USERNAME" } else { "USER" };
    std::env::var(key)
        .ok()
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var(if cfg!(windows) { "USER" } else { "USERNAME" }).ok())
        .unwrap_or_else(|| "user".into())
}

#[derive(Clone)]
pub struct ConfigStore {
    pub config_dir: PathBuf,
}

impl ConfigStore {
    pub fn new() -> Self {
        Self { config_dir: default_config_dir() }
    }

    pub fn load_config(&self) -> AppConfig {
        fs::read_to_string(self.config_dir.join("config.json"))
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save_config(&self, config: &AppConfig) {
        if let Ok(text) = serde_json::to_string_pretty(config) {
            let _ = fs::create_dir_all(&self.config_dir);
            atomic_write(&self.config_dir.join("config.json"), text.as_bytes());
        }
    }

    pub fn load_sessions(&self) -> Vec<SessionProfile> {
        fs::read_to_string(self.config_dir.join("sessions.json"))
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save_sessions(&self, sessions: &[SessionProfile]) {
        if let Ok(text) = serde_json::to_string_pretty(sessions) {
            let _ = fs::create_dir_all(&self.config_dir);
            atomic_write(&self.config_dir.join("sessions.json"), text.as_bytes());
        }
    }
}

pub fn atomic_write(target: &Path, content: &[u8]) {
    let tmp = target.with_file_name(format!("{}.tmp", target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
    if fs::write(&tmp, content).is_err() {
        return;
    }
    if fs::rename(&tmp, target).is_err() {
        let _ = fs::remove_file(target);
        let _ = fs::rename(&tmp, target);
    }
}
