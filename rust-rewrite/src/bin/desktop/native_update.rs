//! WinHTTP and CNG use Windows TLS trust and hashing. No external updater process
//! or shell scripts; the old executable is copied into same-volume staging.
use rwr_x_core::{
    audio::AudioResult,
    update::{self, Release, ASSET},
};
use serde_json::json;
use std::{
    ffi::c_void,
    fs, io,
    path::{Path, PathBuf},
    process::{Child, Command},
    ptr,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, HANDLE, WAIT_OBJECT_0},
    Networking::WinHttp::*,
    Security::Cryptography::*,
    System::Threading::{CreateMutexW, OpenMutexW, OpenProcess, WaitForSingleObject},
};
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn ok(n: i32) -> AudioResult<()> {
    if n == 0 {
        Err(io::Error::last_os_error().into())
    } else {
        Ok(())
    }
}
struct Http(*mut c_void);
impl Http {
    fn new(h: *mut c_void) -> AudioResult<Self> {
        if h.is_null() {
            Err(io::Error::last_os_error().into())
        } else {
            Ok(Self(h))
        }
    }
}
impl Drop for Http {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn get(raw: &str, limit: usize) -> AudioResult<Vec<u8>> {
    let mut url = update::trusted_url(raw)?;
    let started = Instant::now();
    unsafe {
        let session = Http::new(WinHttpOpen(
            wide("RWR-X-3-Preview-Updater").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            ptr::null(),
            ptr::null(),
            0,
        ))?;
        ok(WinHttpSetTimeouts(session.0, 10000, 10000, 10000, 15000))?;
        for _ in 0..=5 {
            let host = url.host_str().ok_or("Missing host")?;
            let conn = Http::new(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0))?;
            let mut path = url.path().to_owned();
            if let Some(q) = url.query() {
                path.push('?');
                path.push_str(q);
            }
            let request = Http::new(WinHttpOpenRequest(
                conn.0,
                wide("GET").as_ptr(),
                wide(&path).as_ptr(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                WINHTTP_FLAG_SECURE,
            ))?;
            let policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
            ok(WinHttpSetOption(
                request.0,
                WINHTTP_OPTION_REDIRECT_POLICY,
                (&policy as *const u32).cast(),
                4,
            ))?;
            let accept = if host == "api.github.com" {
                "Accept: application/vnd.github+json\r\n"
            } else {
                "Accept: application/octet-stream\r\n"
            };
            ok(WinHttpSendRequest(
                request.0,
                wide(accept).as_ptr(),
                u32::MAX,
                ptr::null(),
                0,
                0,
                0,
            ))?;
            ok(WinHttpReceiveResponse(request.0, ptr::null_mut()))?;
            let mut status = 0u32;
            let mut len = 4;
            ok(WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                ptr::null(),
                (&mut status as *mut u32).cast(),
                &mut len,
                ptr::null_mut(),
            ))?;
            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                let mut buf = [0u16; 8192];
                let mut bytes = (buf.len() * 2) as u32;
                ok(WinHttpQueryHeaders(
                    request.0,
                    WINHTTP_QUERY_LOCATION,
                    ptr::null(),
                    buf.as_mut_ptr().cast(),
                    &mut bytes,
                    ptr::null_mut(),
                ))?;
                let location = String::from_utf16(
                    &buf[..buf.iter().position(|n| *n == 0).unwrap_or(buf.len())],
                )?;
                url = update::trusted_url(url.join(&location)?.as_str())?;
                continue;
            }
            if status != 200 {
                return Err(format!("GitHub returned HTTP {status}").into());
            }
            let mut data = Vec::new();
            let mut buf = [0u8; 64 * 1024];
            loop {
                if started.elapsed() > Duration::from_secs(180) {
                    return Err("Update download timed out".into());
                }
                let mut n = 0;
                ok(WinHttpReadData(
                    request.0,
                    buf.as_mut_ptr().cast(),
                    buf.len() as u32,
                    &mut n,
                ))?;
                if n == 0 {
                    return Ok(data);
                }
                if data.len() + n as usize > limit {
                    return Err("Update download exceeds limit".into());
                }
                data.extend_from_slice(&buf[..n as usize]);
            }
        }
    }
    Err("Too many update redirects".into())
}
fn sha(data: &[u8]) -> AudioResult<String> {
    unsafe {
        let mut alg = ptr::null_mut();
        if BCryptOpenAlgorithmProvider(&mut alg, BCRYPT_SHA256_ALGORITHM, ptr::null(), 0) < 0 {
            return Err("SHA-256 unavailable".into());
        }
        let mut output = [0u8; 32];
        let rc = BCryptHash(
            alg,
            ptr::null(),
            0,
            data.as_ptr(),
            u32::try_from(data.len())?,
            output.as_mut_ptr(),
            32,
        );
        BCryptCloseAlgorithmProvider(alg, 0);
        if rc < 0 {
            return Err("SHA-256 failed".into());
        }
        Ok(output.iter().map(|b| format!("{b:02x}")).collect())
    }
}
pub fn check() -> AudioResult<Option<Release>> {
    update::select(&get(update::API, 4 * 1024 * 1024)?, update::VERSION)
}
pub fn eligible() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|s| s == ASSET))
        .unwrap_or(false)
}
pub fn stage(release: Release) -> AudioResult<PathBuf> {
    if !eligible() {
        return Err("Run the packaged Rust preview EXE to install updates".into());
    }
    let exe = std::env::current_exe()?.canonicalize()?;
    let parent = exe.parent().ok_or("No executable folder")?;
    let sum = update::checksum(&get(&release.checksum, 1024)?)?;
    let bytes = get(&release.exe, release.size)?;
    update::validate_exe(&bytes, release.size)?;
    if sha(&bytes)? != sum {
        return Err("Download SHA-256 mismatch; current app unchanged".into());
    }
    let stage = tempfile::Builder::new()
        .prefix(".rwr3-update-")
        .tempdir_in(parent)?;
    fs::write(stage.path().join("new.exe"), &bytes)?;
    fs::copy(&exe, stage.path().join("helper.exe"))?;
    fs::write(
        stage.path().join("manifest.json"),
        serde_json::to_vec(
            &json!({"pid":std::process::id(),"sha256":sum,"size":release.size,"version":release.version.to_string()}),
        )?,
    )?;
    Ok(stage.into_path())
}
pub fn launch(stage: &Path) -> AudioResult<()> {
    Command::new(stage.join("helper.exe"))
        .arg("--apply-update")
        .current_dir(stage)
        .spawn()?;
    Ok(())
}
fn wait_parent(pid: u32) -> AudioResult<()> {
    unsafe {
        let h = OpenProcess(0x00100000, 0, pid);
        if h.is_null() {
            let e = io::Error::last_os_error();
            return if e.raw_os_error() == Some(87) {
                Ok(())
            } else {
                Err(e.into())
            };
        }
        let result = WaitForSingleObject(h, 60000);
        CloseHandle(h);
        if result != WAIT_OBJECT_0 {
            return Err("Original app did not close; update cancelled".into());
        }
    }
    Ok(())
}
fn restored(target: &Path, backup: &Path) -> AudioResult<()> {
    if target.exists() {
        fs::remove_file(target)?;
    }
    fs::rename(backup, target)?;
    Ok(())
}
fn healthy(child: &mut Child, marker: &Path, expected: &str) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(60) {
        if !matches!(child.try_wait(), Ok(None)) {
            return false;
        }
        if fs::read_to_string(marker).ok().as_deref() == Some(expected) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    false
}
// Match the installer AppMutex so an installer/uninstaller will not race a swap.
struct UpdateGuard(HANDLE);
impl UpdateGuard {
    fn acquire() -> AudioResult<Self> {
        let h = unsafe { CreateMutexW(ptr::null(), 0, wide("Local\\RWR-X-3-Update").as_ptr()) };
        if h.is_null() {
            return Err(io::Error::last_os_error().into());
        }
        let already = unsafe { GetLastError() } == 183;
        let guard = Self(h);
        if already {
            return Err("Another preview update is in progress".into());
        }
        // The installer exposes SetupMutex. Fail closed on access errors.
        let setup = unsafe { OpenMutexW(0x00100000, 0, wide("Local\\RWR-X-3-Setup").as_ptr()) };
        if !setup.is_null() {
            unsafe {
                CloseHandle(setup);
            }
            return Err("Close the RWR-X preview installer before updating".into());
        }
        let e = io::Error::last_os_error();
        if e.raw_os_error() != Some(2) {
            return Err(e.into());
        }
        Ok(guard)
    }
}
impl Drop for UpdateGuard {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
/// Refresh Installed Apps only if this EXE is actually in the registered Rust
/// preview directory. Portable copies never create or modify uninstall entries.
fn sync_installed_version(root: &Path, version: &str) {
    use windows_sys::Win32::System::Registry::*;
    let key_name = wide(
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{D6DDB272-B08C-4CEF-8E88-86579EAF5399}_is1",
    );
    unsafe {
        let mut key = ptr::null_mut();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            key_name.as_ptr(),
            0,
            KEY_QUERY_VALUE | KEY_SET_VALUE | KEY_WOW64_64KEY,
            &mut key,
        ) != 0
        {
            return;
        }
        let mut loc = [0u16; 32768];
        let mut bytes = (loc.len() * 2) as u32;
        if RegGetValueW(
            key,
            ptr::null(),
            wide("InstallLocation").as_ptr(),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            loc.as_mut_ptr().cast(),
            &mut bytes,
        ) == 0
        {
            use std::os::windows::ffi::OsStringExt;
            let len = loc.iter().position(|c| *c == 0).unwrap_or(loc.len());
            let path = PathBuf::from(std::ffi::OsString::from_wide(&loc[..len]));
            if path.canonicalize().is_ok_and(|p| p == root) {
                let value = wide(version);
                let _ = RegSetValueExW(
                    key,
                    wide("DisplayVersion").as_ptr(),
                    0,
                    REG_SZ,
                    value.as_ptr().cast(),
                    (value.len() * 2) as u32,
                );
            }
        }
        RegCloseKey(key);
    }
}
pub fn apply() -> AudioResult<()> {
    let _guard = UpdateGuard::acquire()?;
    let exe = std::env::current_exe()?.canonicalize()?;
    let stage = exe.parent().ok_or("Missing staging folder")?;
    if exe.file_name().and_then(|s| s.to_str()) != Some("helper.exe")
        || !stage
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.starts_with(".rwr3-update-"))
    {
        return Err("Invalid helper location".into());
    }
    let root = stage.parent().ok_or("Missing application folder")?;
    let target = root.join(ASSET);
    let backup = stage.join("previous.exe");
    let staged = stage.join("new.exe");
    let raw = fs::read(stage.join("manifest.json"))?;
    if raw.len() > 4096 {
        return Err("Invalid update manifest".into());
    }
    let m: serde_json::Value = serde_json::from_slice(&raw)?;
    let pid = u32::try_from(m["pid"].as_u64().ok_or("No process id")?)?;
    let size = usize::try_from(m["size"].as_u64().ok_or("Missing size")?)?;
    let version = m["version"].as_str().ok_or("Missing version")?;
    if fs::metadata(&staged)?.len() != size as u64 || size > update::MAX_EXE {
        return Err("Invalid staged size".into());
    }
    if semver::Version::parse(version)? <= semver::Version::parse(update::VERSION)? {
        return Err("Staged version is not newer".into());
    }
    let bytes = fs::read(&staged)?;
    update::validate_exe(&bytes, size)?;
    if Some(sha(&bytes)?.as_str()) != m["sha256"].as_str() {
        return Err("Staged SHA-256 mismatch".into());
    }
    wait_parent(pid)?;
    update::swap(&target, &staged, &backup)?;
    let marker = stage.join("healthy");
    let _ = fs::remove_file(&marker);
    let child = Command::new(&target)
        .arg("--update-health")
        .arg(stage)
        .current_dir(root)
        .spawn();
    let success = match child {
        Ok(mut c) => {
            let result = healthy(&mut c, &marker, version);
            if !result {
                let _ = c.kill();
                let _ = c.wait();
            }
            result
        }
        Err(_) => false,
    };
    if !success {
        restored(&target, &backup)?;
        let _ = Command::new(&target).current_dir(root).spawn();
        return Err("New build did not start successfully. Previous executable restored.".into());
    }
    sync_installed_version(root, version);
    // Keep the last working executable. Failure to rotate does not invalidate a healthy update.
    let previous = root.join(format!("{ASSET}.previous"));
    if !previous.exists() || fs::remove_file(&previous).is_ok() {
        let _ = fs::rename(&backup, &previous);
    }
    if !backup.exists() {
        fs::write(stage.join("complete"), b"ok")?;
    }
    Ok(())
}
pub fn health_marker(stage: &Path) -> AudioResult<()> {
    let exe = std::env::current_exe()?.canonicalize()?;
    let stage = stage.canonicalize()?;
    if stage.parent() != exe.parent()
        || !stage
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.starts_with(".rwr3-update-"))
        || !stage.join("manifest.json").is_file()
    {
        return Err("Unexpected update health path".into());
    }
    fs::write(stage.join("healthy"), update::VERSION)?;
    Ok(())
}
pub fn cleanup() {
    if !eligible() {
        return;
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(root) = exe.parent() {
            if let Ok(entries) = fs::read_dir(root) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if entry.file_type().is_ok_and(|t| t.is_dir())
                        && p.file_name()
                            .and_then(|s| s.to_str())
                            .is_some_and(|s| s.starts_with(".rwr3-update-"))
                        && p.join("complete").is_file()
                        && !p.join("previous.exe").exists()
                    {
                        let _ = fs::remove_dir_all(p);
                    }
                }
            }
        }
    }
}

/// Windows-runner sanity check; no network, real settings, or executable replacement.
pub fn smoke() -> AudioResult<()> {
    if sha(b"abc")? != "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad" {
        return Err("Windows CNG SHA-256 failed self-test".into());
    }
    let dir = tempfile::tempdir()?;
    let target = dir.path().join(ASSET);
    let staged = dir.path().join("new.exe");
    let backup = dir.path().join("old.exe");
    fs::write(&target, b"old")?;
    fs::write(&staged, b"new")?;
    update::swap(&target, &staged, &backup)?;
    if fs::read(&target)? != b"new" {
        return Err("Windows swap failed".into());
    }
    restored(&target, &backup)?;
    if fs::read(&target)? != b"old" {
        return Err("Windows rollback failed".into());
    }
    Ok(())
}
