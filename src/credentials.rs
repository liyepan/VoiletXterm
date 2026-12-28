//! SSH passwords, stored exactly like v2.x:
//! - Linux: secret-tool (service com.linuxacme.voiletxterm), fallback 0600 AES-256-GCM vault.
//! - Windows: per-session DPAPI files dpapi/<id>.bin (PowerShell ProtectedData), fallback vault.
//! - macOS: keychain via security, fallback vault.
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use sha2::{Digest, Sha256};

use crate::storage::{home_dir, user_name};

pub const SERVICE_NAME: &str = "com.linuxacme.voiletxterm";

#[derive(Clone)]
pub struct CredentialStore {
    pub config_dir: PathBuf,
}

impl CredentialStore {
    pub fn new(config_dir: PathBuf) -> Self {
        Self { config_dir }
    }

    fn vault_file(&self) -> PathBuf {
        self.config_dir.join(".vault.dat")
    }

    pub fn save_password(&self, session_id: &str, password: &str) {
        if password.is_empty() {
            self.delete_password(session_id);
            return;
        }
        let stored = if cfg!(target_os = "linux") {
            linux_secret_store(session_id, password)
        } else if cfg!(target_os = "macos") {
            mac_store(session_id, password)
        } else if cfg!(windows) {
            self.win_dpapi_store(session_id, password)
        } else {
            false
        };
        if !stored {
            let mut map = self.read_vault();
            map.insert(session_id.to_string(), password.to_string());
            self.write_vault(&map);
        }
    }

    pub fn load_password(&self, session_id: &str) -> Option<String> {
        let from_os = if cfg!(target_os = "linux") {
            linux_secret_load(session_id)
        } else if cfg!(target_os = "macos") {
            mac_load(session_id)
        } else if cfg!(windows) {
            self.win_dpapi_load(session_id)
        } else {
            None
        };
        from_os.or_else(|| self.read_vault().get(session_id).cloned())
    }

    pub fn delete_password(&self, session_id: &str) {
        if cfg!(target_os = "linux") {
            let _ = Command::new("secret-tool")
                .args(["clear", "service", SERVICE_NAME, "account", session_id])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        } else if cfg!(target_os = "macos") {
            let _ = Command::new("security")
                .args(["delete-generic-password", "-s", SERVICE_NAME, "-a", session_id])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        } else if cfg!(windows) {
            let _ = fs::remove_file(self.dpapi_file(session_id));
        }
        if self.vault_file().exists() {
            let mut map = self.read_vault();
            if map.remove(session_id).is_some() {
                self.write_vault(&map);
            }
        }
    }

    fn dpapi_file(&self, session_id: &str) -> PathBuf {
        let safe: String = session_id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-' { c } else { '_' })
            .collect();
        self.config_dir.join("dpapi").join(format!("{safe}.bin"))
    }

    fn win_dpapi_store(&self, session_id: &str, password: &str) -> bool {
        let file = self.dpapi_file(session_id);
        let _ = fs::create_dir_all(file.parent().unwrap_or(Path::new(".")));
        let b64 = base64::engine::general_purpose::STANDARD.encode(password.as_bytes());
        let escaped = file.to_string_lossy().replace('\'', "''");
        let script = format!(
            "Add-Type -AssemblyName System.Security\n$bytes = [Convert]::FromBase64String([Console]::In.ReadToEnd().Trim())\n$enc = [Security.Cryptography.ProtectedData]::Protect($bytes, $null, [Security.Cryptography.DataProtectionScope]::CurrentUser)\n[IO.File]::WriteAllBytes('{escaped}', $enc)"
        );
        run_with_stdin("powershell", &["-NoProfile", "-NonInteractive", "-Command", &script], b64.as_bytes())
            .map(|(ok, _)| ok)
            .unwrap_or(false)
    }

    fn win_dpapi_load(&self, session_id: &str) -> Option<String> {
        let file = self.dpapi_file(session_id);
        if !file.exists() {
            return None;
        }
        let escaped = file.to_string_lossy().replace('\'', "''");
        let script = format!(
            "Add-Type -AssemblyName System.Security\n$enc = [IO.File]::ReadAllBytes('{escaped}')\n$dec = [Security.Cryptography.ProtectedData]::Unprotect($enc, $null, [Security.Cryptography.DataProtectionScope]::CurrentUser)\n[Convert]::ToBase64String($dec)"
        );
        let Ok((ok, out)) = run_with_stdin("powershell", &["-NoProfile", "-NonInteractive", "-Command", &script], b"") else { return None };
        let out = out.trim();
        if ok && !out.is_empty() {
            let bytes = base64::engine::general_purpose::STANDARD.decode(out).ok()?;
            String::from_utf8(bytes).ok()
        } else {
            None
        }
    }

    fn derive_key(&self) -> [u8; 32] {
        let material = format!(
            "VoiletXterm-Vault-v2|{}|{}|{}",
            user_name(),
            home_dir().to_string_lossy(),
            absolute(&self.config_dir).to_string_lossy()
        );
        Sha256::digest(material.as_bytes()).into()
    }

    fn read_vault(&self) -> BTreeMap<String, String> {
        let Ok(raw) = fs::read(self.vault_file()) else { return BTreeMap::new() };
        if raw.len() <= 12 {
            return BTreeMap::new();
        }
        let cipher = Aes256Gcm::new((&self.derive_key()).into());
        match cipher.decrypt(Nonce::from_slice(&raw[..12]), &raw[12..]) {
            Ok(plain) => serde_json::from_slice(&plain).unwrap_or_default(),
            Err(_) => BTreeMap::new(),
        }
    }

    fn write_vault(&self, map: &BTreeMap<String, String>) {
        let _ = fs::create_dir_all(&self.config_dir);
        let plain = serde_json::to_vec(map).unwrap_or_default();
        let mut iv = [0u8; 12];
        getrandom_bytes(&mut iv);
        let cipher = Aes256Gcm::new((&self.derive_key()).into());
        let Ok(enc) = cipher.encrypt(Nonce::from_slice(&iv), plain.as_slice()) else { return };
        let mut out = iv.to_vec();
        out.extend(enc);
        let path = self.vault_file();
        if fs::write(&path, out).is_ok() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
            }
        }
    }
}

fn absolute(p: &Path) -> PathBuf {
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().map(|c| c.join(p)).unwrap_or_else(|_| p.to_path_buf())
    }
}

fn getrandom_bytes(buf: &mut [u8]) {
    use std::io::Read;
    if let Ok(mut f) = fs::File::open("/dev/urandom") {
        if f.read_exact(buf).is_ok() {
            return;
        }
    }
    use std::time::{SystemTime, UNIX_EPOCH};
    let t = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let seed = format!("{t}-{}-{:p}", std::process::id(), buf.as_ptr());
    let h = Sha256::digest(seed.as_bytes());
    buf.copy_from_slice(&h[..buf.len()]);
}

fn run_with_stdin(program: &str, args: &[&str], stdin: &[u8]) -> std::io::Result<(bool, String)> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    if let Some(mut s) = child.stdin.take() {
        let _ = s.write_all(stdin);
    }
    let out = child.wait_with_output()?;
    Ok((out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned()))
}

fn linux_secret_store(session_id: &str, password: &str) -> bool {
    run_with_stdin(
        "secret-tool",
        &["store", &format!("--label=VoiletXterm SSH ({session_id})"), "service", SERVICE_NAME, "account", session_id],
        password.as_bytes(),
    )
    .map(|(ok, _)| ok)
    .unwrap_or(false)
}

fn linux_secret_load(session_id: &str) -> Option<String> {
    let Ok((ok, out)) = run_with_stdin("secret-tool", &["lookup", "service", SERVICE_NAME, "account", session_id], b"") else { return None };
    if ok && !out.is_empty() {
        Some(out.trim_end_matches(['\r', '\n']).to_string())
    } else {
        None
    }
}

fn mac_store(session_id: &str, password: &str) -> bool {
    Command::new("security")
        .args(["add-generic-password", "-U", "-s", SERVICE_NAME, "-a", session_id, "-w", password])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn mac_load(session_id: &str) -> Option<String> {
    let Ok((ok, out)) = run_with_stdin("security", &["find-generic-password", "-s", SERVICE_NAME, "-a", session_id, "-w"], b"") else { return None };
    if ok && !out.is_empty() {
        Some(out.trim_end_matches(['\r', '\n']).to_string())
    } else {
        None
    }
}
