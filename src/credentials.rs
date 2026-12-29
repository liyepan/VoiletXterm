//! SSH passwords, stored compatibly with v2.x / v3.0:
//! - Linux: Secret Service over D-Bus in-process (secret-service crate, same attributes
//!   service=com.linuxacme.voiletxterm / account=<id> that secret-tool used), fallback 0600 AES-256-GCM vault.
//! - Windows: native Win32 DPAPI (CryptProtectData / CryptUnprotectData) in dpapi/<id>.bin, fallback vault.
//! - macOS: keychain via security, fallback vault.
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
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
            #[cfg(target_os = "linux")]
            linux_secrets::delete(session_id);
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

    #[cfg(windows)]
    fn win_dpapi_store(&self, session_id: &str, password: &str) -> bool {
        let Some(enc) = win_dpapi::protect(password.as_bytes()) else {
            return false;
        };
        let file = self.dpapi_file(session_id);
        let _ = fs::create_dir_all(file.parent().unwrap_or(Path::new(".")));
        fs::write(&file, enc).is_ok()
    }

    #[cfg(not(windows))]
    fn win_dpapi_store(&self, _session_id: &str, _password: &str) -> bool {
        false
    }

    #[cfg(windows)]
    fn win_dpapi_load(&self, session_id: &str) -> Option<String> {
        let file = self.dpapi_file(session_id);
        let enc = fs::read(&file).ok()?;
        let dec = win_dpapi::unprotect(&enc)?;
        String::from_utf8(dec).ok()
    }

    #[cfg(not(windows))]
    fn win_dpapi_load(&self, _session_id: &str) -> Option<String> {
        None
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
        let key = self.derive_key();
        let Ok(cipher) = Aes256Gcm::new_from_slice(&key) else { return BTreeMap::new() };
        let nonce = Nonce::from_slice(&raw[..12]);
        let Ok(plain) = cipher.decrypt(nonce, &raw[12..]) else { return BTreeMap::new() };
        serde_json::from_slice(&plain).unwrap_or_default()
    }

    fn write_vault(&self, map: &BTreeMap<String, String>) {
        let _ = fs::create_dir_all(&self.config_dir);
        let Ok(plain) = serde_json::to_vec(map) else { return };
        let key = self.derive_key();
        let Ok(cipher) = Aes256Gcm::new_from_slice(&key) else { return };
        let mut iv = [0u8; 12];
        fill_random(&mut iv);
        let Ok(ct) = cipher.encrypt(Nonce::from_slice(&iv), plain.as_slice()) else { return };
        let mut out = Vec::with_capacity(12 + ct.len());
        out.extend_from_slice(&iv);
        out.extend_from_slice(&ct);
        let target = self.vault_file();
        let tmp = target.with_extension("dat.tmp");
        if fs::write(&tmp, &out).is_ok() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
            }
            let _ = fs::rename(&tmp, &target);
        }
    }
}

#[cfg(windows)]
mod win_dpapi {
    use std::ffi::c_void;
    use std::ptr;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *const c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *const c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
    }

    pub fn protect(plain: &[u8]) -> Option<Vec<u8>> {
        let in_blob = DataBlob {
            cb_data: u32::try_from(plain.len()).ok()?,
            pb_data: plain.as_ptr() as *mut u8,
        };
        let mut out_blob = DataBlob { cb_data: 0, pb_data: ptr::null_mut() };
        let ok = unsafe {
            CryptProtectData(
                &in_blob,
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 || out_blob.pb_data.is_null() {
            return None;
        }
        let slice = unsafe { std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize) };
        let res = slice.to_vec();
        unsafe { LocalFree(out_blob.pb_data as *mut c_void) };
        Some(res)
    }

    pub fn unprotect(enc: &[u8]) -> Option<Vec<u8>> {
        let in_blob = DataBlob {
            cb_data: u32::try_from(enc.len()).ok()?,
            pb_data: enc.as_ptr() as *mut u8,
        };
        let mut out_blob = DataBlob { cb_data: 0, pb_data: ptr::null_mut() };
        let ok = unsafe {
            CryptUnprotectData(
                &in_blob,
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 || out_blob.pb_data.is_null() {
            return None;
        }
        let slice = unsafe { std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize) };
        let res = slice.to_vec();
        unsafe { LocalFree(out_blob.pb_data as *mut c_void) };
        Some(res)
    }
}

fn absolute(p: &Path) -> PathBuf {
    fs::canonicalize(p).unwrap_or_else(|_| {
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            std::env::current_dir().map(|d| d.join(p)).unwrap_or_else(|_| p.to_path_buf())
        }
    })
}

fn fill_random(buf: &mut [u8]) {
    #[cfg(unix)]
    {
        use std::io::Read;
        if let Ok(mut f) = fs::File::open("/dev/urandom") {
            if f.read_exact(buf).is_ok() {
                return;
            }
        }
    }
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seed = format!("{t}-{}-{:p}", std::process::id(), buf.as_ptr());
    let h = Sha256::digest(seed.as_bytes());
    buf.copy_from_slice(&h[..buf.len()]);
}

fn run_with_stdin(program: &str, args: &[&str], stdin: &[u8]) -> std::io::Result<(bool, String)> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn()?;
    if let Some(mut s) = child.stdin.take() {
        let _ = s.write_all(stdin);
    }
    let out = child.wait_with_output()?;
    Ok((out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned()))
}

#[cfg(target_os = "linux")]
mod linux_secrets {
    use std::collections::HashMap;
    use std::sync::mpsc;
    use std::time::Duration;

    use secret_service::blocking::SecretService;
    use secret_service::EncryptionType;

    use super::SERVICE_NAME;

    /// Runs a Secret Service call on its own thread with a timeout, so a missing or
    /// unresponsive keyring daemon never blocks the UI for long.
    fn with_timeout<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
        if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none()
            && !crate::storage::home_dir().join(".dbus").exists()
        {
            // zbus falls back to ~/.dbus/session-bus; without either there is no session bus.
            let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from);
            if !runtime.map(|d| d.join("bus").exists()).unwrap_or(false) {
                return None;
            }
        }
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("voiletxterm-secrets".into())
            .spawn(move || {
                let _ = tx.send(f());
            })
            .ok()?;
        rx.recv_timeout(Duration::from_secs(2)).ok()
    }

    fn attrs(session_id: &str) -> HashMap<&str, &str> {
        HashMap::from([("service", SERVICE_NAME), ("account", session_id)])
    }

    pub fn store(session_id: &str, password: &str) -> bool {
        let (id, pw) = (session_id.to_string(), password.to_string());
        with_timeout(move || {
            let ss = SecretService::connect(EncryptionType::Dh).ok()?;
            let collection = ss.get_default_collection().ok()?;
            collection.ensure_unlocked().ok()?;
            let label = format!("VoiletXterm SSH ({id})");
            collection
                .create_item(&label, attrs(&id), pw.as_bytes(), true, "text/plain")
                .ok()?;
            Some(true)
        })
        .flatten()
        .unwrap_or(false)
    }

    pub fn load(session_id: &str) -> Option<String> {
        let id = session_id.to_string();
        with_timeout(move || {
            let ss = SecretService::connect(EncryptionType::Dh).ok()?;
            let found = ss.search_items(attrs(&id)).ok()?;
            for locked in &found.locked {
                let _ = locked.unlock();
            }
            let item = found.unlocked.first().or_else(|| found.locked.first())?;
            let secret = item.get_secret().ok()?;
            String::from_utf8(secret).ok()
        })
        .flatten()
    }

    pub fn delete(session_id: &str) {
        let id = session_id.to_string();
        with_timeout(move || {
            let ss = SecretService::connect(EncryptionType::Dh).ok()?;
            let found = ss.search_items(attrs(&id)).ok()?;
            for item in found.unlocked.iter().chain(found.locked.iter()) {
                let _ = item.delete();
            }
            Some(())
        });
    }
}

fn linux_secret_store(session_id: &str, password: &str) -> bool {
    #[cfg(target_os = "linux")]
    {
        linux_secrets::store(session_id, password)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (session_id, password);
        false
    }
}

fn linux_secret_load(session_id: &str) -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        linux_secrets::load(session_id)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = session_id;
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
