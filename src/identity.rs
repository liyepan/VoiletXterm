//! Private copies of SSH identity files.
//!
//! OpenSSH refuses private keys that other users can read ("UNPROTECTED
//! PRIVATE KEY FILE"). Keys picked from the Desktop, Downloads or a USB
//! stick on Windows often inherit such permissions, and keys copied from
//! Windows to Linux often end up 0644. Instead of changing the user's file,
//! each SSH connection gets a copy in an app-owned folder that only the
//! current user can access; the copy is passed to `ssh -i` and removed when
//! the session ends. The saved session keeps the original path.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::storage::default_config_dir;

const PREFIX: &str = "vxkey-";
static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Folder holding the private copies: `<config dir>/keys`.
pub fn copies_dir() -> PathBuf {
    default_config_dir().join("keys")
}

/// A prepared private copy; dropping it deletes the copy.
#[derive(Debug)]
pub struct IdentityCopy {
    dir: PathBuf,
    file: PathBuf,
}

impl IdentityCopy {
    /// Path of the private copy (pass to `ssh -i`).
    pub fn path(&self) -> &Path {
        &self.file
    }
}

impl Drop for IdentityCopy {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn unique_name() -> String {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{PREFIX}{}-{t}-{n}", std::process::id())
}

/// Copies `original` into a new private folder. Fails (and leaves nothing
/// behind) if the source cannot be read or the copy cannot be protected.
pub fn prepare(original: &Path) -> io::Result<IdentityCopy> {
    prepare_in(&copies_dir(), original)
}

pub fn prepare_in(base: &Path, original: &Path) -> io::Result<IdentityCopy> {
    fs::create_dir_all(base)?;
    restrict_dir(base)?;
    let dir = base.join(unique_name());
    fs::create_dir(&dir)?;
    let result = (|| {
        restrict_dir(&dir)?;
        // Keep the file name: ssh looks for "<identity>-cert.pub" beside it.
        let name = original
            .file_name()
            .map(|n| n.to_owned())
            .unwrap_or_else(|| "identity".into());
        let file = dir.join(&name);
        fs::copy(original, &file)?;
        restrict_file(&file)?;
        let mut cert_name = name.clone();
        cert_name.push("-cert.pub");
        let cert = original.with_file_name(&cert_name);
        if cert.is_file() {
            let dst = dir.join(&cert_name);
            fs::copy(&cert, &dst)?;
            restrict_file(&dst)?;
        }
        Ok(file)
    })();
    match result {
        Ok(file) => Ok(IdentityCopy { dir, file }),
        Err(e) => {
            let _ = fs::remove_dir_all(&dir);
            Err(e)
        }
    }
}

/// Removes copies left behind by earlier runs that crashed or were killed.
/// Copies of this process and of other running VoiletXterm processes stay.
pub fn cleanup_stale() {
    cleanup_stale_in(&copies_dir());
}

pub fn cleanup_stale_in(base: &Path) {
    let Ok(entries) = fs::read_dir(base) else { return };
    let me = std::process::id();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let Some(rest) = name.strip_prefix(PREFIX) else { continue };
        let pid = rest.split('-').next().and_then(|p| p.parse::<u32>().ok());
        let keep = match pid {
            Some(p) => p == me || process_alive(p),
            None => false,
        };
        if !keep {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(unix)]
fn process_alive(pid: u32) -> bool {
    unsafe extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    if unsafe { kill(pid as i32, 0) } == 0 {
        return true;
    }
    io::Error::last_os_error().raw_os_error() == Some(1) // EPERM: exists, not ours
}

#[cfg(windows)]
fn process_alive(pid: u32) -> bool {
    win::process_alive(pid)
}

#[cfg(not(any(unix, windows)))]
fn process_alive(_pid: u32) -> bool {
    true
}

#[cfg(unix)]
fn restrict_dir(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
}

#[cfg(unix)]
fn restrict_file(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
}

#[cfg(windows)]
fn restrict_dir(path: &Path) -> io::Result<()> {
    win::restrict_to_current_user(path)
}

#[cfg(windows)]
fn restrict_file(path: &Path) -> io::Result<()> {
    win::restrict_to_current_user(path)
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr;

    const TOKEN_QUERY: u32 = 0x0008;
    const TOKEN_USER_CLASS: u32 = 1;
    const SE_FILE_OBJECT: u32 = 1;
    const DACL_SECURITY_INFORMATION: u32 = 0x0000_0004;
    const PROTECTED_DACL_SECURITY_INFORMATION: u32 = 0x8000_0000;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const STILL_ACTIVE: u32 = 259;
    const ERROR_ACCESS_DENIED: i32 = 5;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn CloseHandle(h: *mut c_void) -> i32;
        fn LocalFree(h: *mut c_void) -> *mut c_void;
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn GetExitCodeProcess(h: *mut c_void, code: *mut u32) -> i32;
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn OpenProcessToken(process: *mut c_void, access: u32, token: *mut *mut c_void) -> i32;
        fn GetTokenInformation(
            token: *mut c_void,
            class: u32,
            info: *mut c_void,
            len: u32,
            ret_len: *mut u32,
        ) -> i32;
        fn ConvertSidToStringSidW(sid: *mut c_void, out: *mut *mut u16) -> i32;
        fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl: *const u16,
            revision: u32,
            sd: *mut *mut c_void,
            sd_size: *mut u32,
        ) -> i32;
        fn GetSecurityDescriptorDacl(
            sd: *const c_void,
            present: *mut i32,
            dacl: *mut *mut c_void,
            defaulted: *mut i32,
        ) -> i32;
        fn SetNamedSecurityInfoW(
            name: *mut u16,
            object_type: u32,
            info: u32,
            owner: *mut c_void,
            group: *mut c_void,
            dacl: *mut c_void,
            sacl: *mut c_void,
        ) -> u32;
    }

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
    }

    fn wide_str(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// SID of the user running this process, as `S-1-...`.
    fn current_user_sid() -> io::Result<String> {
        unsafe {
            let mut token: *mut c_void = ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut len = 0u32;
            GetTokenInformation(token, TOKEN_USER_CLASS, ptr::null_mut(), 0, &mut len);
            let mut buf = vec![0u8; len.max(1) as usize];
            let ok = GetTokenInformation(token, TOKEN_USER_CLASS, buf.as_mut_ptr() as *mut c_void, len, &mut len);
            CloseHandle(token);
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            // TOKEN_USER starts with SID_AND_ATTRIBUTES { PSID Sid; DWORD Attributes; }.
            let sid = ptr::read_unaligned(buf.as_ptr() as *const *mut c_void);
            let mut s: *mut u16 = ptr::null_mut();
            if ConvertSidToStringSidW(sid, &mut s) == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut n = 0usize;
            while *s.add(n) != 0 {
                n += 1;
            }
            let out = String::from_utf16_lossy(std::slice::from_raw_parts(s, n));
            LocalFree(s as *mut c_void);
            Ok(out)
        }
    }

    /// Replaces the DACL with a protected one granting full access only to
    /// the current user (and, for folders, inherited by children).
    pub fn restrict_to_current_user(path: &Path) -> io::Result<()> {
        let sid = current_user_sid()?;
        let sddl = wide_str(&format!("D:P(A;OICI;FA;;;{sid})"));
        unsafe {
            let mut sd: *mut c_void = ptr::null_mut();
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), 1, &mut sd, ptr::null_mut()) == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut present = 0i32;
            let mut dacl: *mut c_void = ptr::null_mut();
            let mut defaulted = 0i32;
            let ok = GetSecurityDescriptorDacl(sd, &mut present, &mut dacl, &mut defaulted);
            let res = if ok == 0 || present == 0 {
                Err(io::Error::other("no DACL in security descriptor"))
            } else {
                let mut name = wide(path);
                let rc = SetNamedSecurityInfoW(
                    name.as_mut_ptr(),
                    SE_FILE_OBJECT,
                    DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    dacl,
                    ptr::null_mut(),
                );
                if rc == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(rc as i32)) }
            };
            LocalFree(sd);
            res
        }
    }

    pub fn process_alive(pid: u32) -> bool {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return io::Error::last_os_error().raw_os_error() == Some(ERROR_ACCESS_DENIED);
            }
            let mut code = 0u32;
            let ok = GetExitCodeProcess(h, &mut code);
            CloseHandle(h);
            ok != 0 && code == STILL_ACTIVE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_base(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vx-identity-{tag}-{}-{}", std::process::id(), unique_name()));
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn copy_is_private_and_removed_on_drop() {
        let base = temp_base("priv");
        // Non-ASCII folder and file name, like the user's 杂项\Key\server.txt.
        let src_dir = base.join("杂项").join("Key");
        fs::create_dir_all(&src_dir).unwrap();
        let src = src_dir.join("server.txt");
        fs::write(&src, b"-----BEGIN OPENSSH PRIVATE KEY-----\ntest\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&src, fs::Permissions::from_mode(0o644)).unwrap();
        }
        let copies = base.join("keys");
        let copy_path;
        {
            let copy = prepare_in(&copies, &src).unwrap();
            copy_path = copy.path().to_path_buf();
            assert_eq!(copy_path.file_name().unwrap(), "server.txt");
            assert_eq!(fs::read(&copy_path).unwrap(), fs::read(&src).unwrap());
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                assert_eq!(fs::metadata(&copy_path).unwrap().permissions().mode() & 0o777, 0o600);
                assert_eq!(fs::metadata(copy_path.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
                assert_eq!(fs::metadata(&src).unwrap().permissions().mode() & 0o777, 0o644);
            }
        }
        assert!(!copy_path.exists(), "copy removed when the session ends");
        assert!(src.exists(), "original untouched");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn stale_copies_are_cleaned_but_live_ones_kept() {
        let base = temp_base("stale");
        let dead = base.join(format!("{PREFIX}4294967294-1-0"));
        let mine = base.join(format!("{PREFIX}{}-1-0", std::process::id()));
        fs::create_dir_all(&dead).unwrap();
        fs::create_dir_all(&mine).unwrap();
        fs::write(dead.join("k"), b"x").unwrap();
        cleanup_stale_in(&base);
        assert!(!dead.exists());
        assert!(mine.exists());
        let _ = fs::remove_dir_all(&base);
    }

    /// Real key with permissions that are too open: ssh-keygen rejects the
    /// original but accepts the app's private copy.
    #[cfg(unix)]
    #[test]
    fn ssh_keygen_accepts_private_copy_of_open_key() {
        use std::process::Command;
        if Command::new("ssh-keygen").arg("-?").output().is_err() {
            eprintln!("ssh-keygen not available; skipped");
            return;
        }
        let base = temp_base("keygen");
        let src_dir = base.join("杂项").join("Key");
        fs::create_dir_all(&src_dir).unwrap();
        let src = src_dir.join("server.txt");
        let st = Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", "", "-f"])
            .arg(&src)
            .status()
            .unwrap();
        assert!(st.success());
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&src, fs::Permissions::from_mode(0o644)).unwrap();
        let orig = Command::new("ssh-keygen").arg("-y").arg("-f").arg(&src).output().unwrap();
        let orig_err = String::from_utf8_lossy(&orig.stderr).into_owned();
        assert!(!orig.status.success(), "original with 0644 should be rejected");
        assert!(orig_err.contains("UNPROTECTED PRIVATE KEY FILE"), "{orig_err}");

        let copies = base.join("keys");
        let copy = prepare_in(&copies, &src).unwrap();
        let fixed = Command::new("ssh-keygen").arg("-y").arg("-f").arg(copy.path()).output().unwrap();
        assert!(fixed.status.success(), "{}", String::from_utf8_lossy(&fixed.stderr));
        let expected = fs::read_to_string(src.with_file_name("server.txt.pub")).unwrap();
        let got = String::from_utf8_lossy(&fixed.stdout).into_owned();
        assert_eq!(got.split_whitespace().take(2).collect::<Vec<_>>(), expected.split_whitespace().take(2).collect::<Vec<_>>());
        assert_eq!(fs::metadata(&src).unwrap().permissions().mode() & 0o777, 0o644, "original permissions untouched");
        drop(copy);
        let _ = fs::remove_dir_all(&base);
    }

    /// Windows: a real key whose ACL lets Everyone read it is rejected by
    /// ssh-keygen; the app's private copy (protected DACL, current user only)
    /// is accepted. The original file and its ACL stay untouched.
    #[cfg(windows)]
    #[test]
    fn ssh_keygen_accepts_private_copy_of_open_key() {
        use std::os::windows::process::CommandExt;
        use std::process::Command;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let keygen = PathBuf::from("C:\\Windows\\System32\\OpenSSH\\ssh-keygen.exe");
        let keygen = if keygen.exists() { keygen } else { PathBuf::from("ssh-keygen") };
        let base = temp_base("keygen");
        let src_dir = base.join("杂项").join("Key");
        fs::create_dir_all(&src_dir).unwrap();
        let src = src_dir.join("server.txt");
        let st = Command::new(&keygen)
            .creation_flags(CREATE_NO_WINDOW)
            .args(["-q", "-t", "ed25519", "-N", "", "-f"])
            .arg(&src)
            .status()
            .expect("ssh-keygen available");
        assert!(st.success());
        let ic = Command::new("icacls")
            .creation_flags(CREATE_NO_WINDOW)
            .arg(&src)
            .args(["/grant", "*S-1-1-0:(R)"])
            .output()
            .unwrap();
        assert!(ic.status.success(), "{}", String::from_utf8_lossy(&ic.stderr));
        let acl_before = Command::new("icacls").creation_flags(CREATE_NO_WINDOW).arg(&src).output().unwrap().stdout;

        let orig = Command::new(&keygen).creation_flags(CREATE_NO_WINDOW).arg("-y").arg("-f").arg(&src).output().unwrap();
        let orig_err = String::from_utf8_lossy(&orig.stderr).into_owned();
        println!("original: status={} stderr={}", orig.status, orig_err);
        assert!(!orig.status.success(), "original readable by Everyone should be rejected");
        assert!(orig_err.contains("UNPROTECTED PRIVATE KEY FILE"), "{orig_err}");

        let copies = base.join("keys");
        let copy = prepare_in(&copies, &src).unwrap();
        let acl_copy = Command::new("icacls").creation_flags(CREATE_NO_WINDOW).arg(copy.path()).output().unwrap();
        println!("copy ACL: {}", String::from_utf8_lossy(&acl_copy.stdout));
        let fixed = Command::new(&keygen).creation_flags(CREATE_NO_WINDOW).arg("-y").arg("-f").arg(copy.path()).output().unwrap();
        println!("copy: status={} stderr={}", fixed.status, String::from_utf8_lossy(&fixed.stderr));
        assert!(fixed.status.success(), "{}", String::from_utf8_lossy(&fixed.stderr));
        let expected = fs::read_to_string(src.with_file_name("server.txt.pub")).unwrap();
        let got = String::from_utf8_lossy(&fixed.stdout).into_owned();
        assert_eq!(got.split_whitespace().take(2).collect::<Vec<_>>(), expected.split_whitespace().take(2).collect::<Vec<_>>());
        let acl_after = Command::new("icacls").creation_flags(CREATE_NO_WINDOW).arg(&src).output().unwrap().stdout;
        assert_eq!(acl_before, acl_after, "original ACL untouched");
        drop(copy);
        let _ = fs::remove_dir_all(&base);
    }
}
