use crate::storage::config::config_dir;
use anyhow::Result;
use base64::Engine as _;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

const SERVICE_NAME: &str = "VoiletXterm";

pub struct CredentialStore;

impl CredentialStore {
    pub fn store(key: &str, password: &str) -> Result<()> {
        if password.is_empty() {
            return Self::remove(key);
        }
        if let Ok(entry) = keyring::Entry::new(SERVICE_NAME, key) {
            if entry.set_password(password).is_ok() {
                return Ok(());
            }
        }
        fallback_store(key, password)
    }

    pub fn load(key: &str) -> Option<String> {
        if let Ok(entry) = keyring::Entry::new(SERVICE_NAME, key) {
            if let Ok(pw) = entry.get_password() {
                if !pw.is_empty() {
                    return Some(pw);
                }
            }
        }
        fallback_load(key)
    }

    pub fn remove(key: &str) -> Result<()> {
        if let Ok(entry) = keyring::Entry::new(SERVICE_NAME, key) {
            let _ = entry.delete_credential();
        }
        let _ = fallback_remove(key);
        Ok(())
    }
}

fn fallback_path() -> PathBuf {
    config_dir().join("credentials.enc")
}

fn machine_key() -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"VoiletXterm-v1-fallback-key:");
    if let Ok(user) = std::env::var("USER").or_else(|_| std::env::var("USERNAME")) {
        hasher.update(user.as_bytes());
    }
    if let Some(home) = dirs::home_dir() {
        hasher.update(home.to_string_lossy().as_bytes());
    }
    hasher.finalize().into()
}

fn xor_stream(data: &[u8], nonce: &[u8; 16], key: &[u8; 32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut counter: u32 = 0;
    let mut offset = 0;
    while offset < data.len() {
        let mut h = Sha256::new();
        h.update(key);
        h.update(nonce);
        h.update(counter.to_le_bytes());
        let block = h.finalize();
        for b in block {
            if offset >= data.len() {
                break;
            }
            out.push(data[offset] ^ b);
            offset += 1;
        }
        counter = counter.wrapping_add(1);
    }
    out
}

fn load_fallback_map() -> BTreeMap<String, String> {
    let Ok(raw) = fs::read_to_string(fallback_path()) else {
        return BTreeMap::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_fallback_map(map: &BTreeMap<String, String>) -> Result<()> {
    let path = fallback_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let raw = serde_json::to_string_pretty(map)?;
    fs::write(&path, raw)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn fallback_store(key: &str, password: &str) -> Result<()> {
    use rand::RngCore;
    let mut nonce = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut nonce);
    let cipher = xor_stream(password.as_bytes(), &nonce, &machine_key());
    let mut payload = Vec::with_capacity(16 + cipher.len());
    payload.extend_from_slice(&nonce);
    payload.extend_from_slice(&cipher);
    let encoded = base64::engine::general_purpose::STANDARD.encode(payload);

    let mut map = load_fallback_map();
    map.insert(key.to_string(), encoded);
    save_fallback_map(&map)
}

fn fallback_load(key: &str) -> Option<String> {
    let map = load_fallback_map();
    let encoded = map.get(key)?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(encoded).ok()?;
    if bytes.len() < 16 {
        return None;
    }
    let mut nonce = [0u8; 16];
    nonce.copy_from_slice(&bytes[..16]);
    let plain = xor_stream(&bytes[16..], &nonce, &machine_key());
    String::from_utf8(plain).ok()
}

fn fallback_remove(key: &str) -> Result<()> {
    let mut map = load_fallback_map();
    map.remove(key);
    save_fallback_map(&map)
}
