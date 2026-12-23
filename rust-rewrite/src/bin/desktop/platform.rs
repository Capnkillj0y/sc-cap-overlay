//! Stable Windows identity, compatible with existing 2.x installations.
use rwr_x_core::audio::AudioResult;
use std::{
    ffi::c_void,
    path::{Path, PathBuf},
    ptr,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE},
    Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
        CRED_TYPE_GENERIC,
    },
    System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    },
};
const TARGET: &str = "SC Capacitor Overlay/Telemetry/127.0.0.1:2942";
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn app_identity() -> AudioResult<()> {
    let id = wide("SCCapacitor.GlassCockpit.Desktop");
    let status = unsafe {
        windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(id.as_ptr())
    };
    if status < 0 {
        return Err(format!("Unable to set Windows app identity: {status:#x}").into());
    }
    Ok(())
}
pub fn valid_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= 512 && key.bytes().all(|b| (32..=126).contains(&b))
}
fn read_credential() -> AudioResult<Option<String>> {
    let target = wide(TARGET);
    let mut cred: *mut CREDENTIALW = ptr::null_mut();
    unsafe {
        if CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut cred) == 0 {
            let e = std::io::Error::last_os_error();
            return if e.raw_os_error() == Some(1168) {
                Ok(None)
            } else {
                Err(e.into())
            };
        }
        let c = &*cred;
        let result = if c.CredentialBlobSize > 0
            && c.CredentialBlobSize <= 1024
            && c.CredentialBlobSize % 2 == 0
            && !c.CredentialBlob.is_null()
        {
            let data = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize);
            let units: Vec<u16> = data
                .chunks_exact(2)
                .map(|b| u16::from_le_bytes([b[0], b[1]]))
                .collect();
            String::from_utf16(&units).ok().filter(|k| valid_key(k))
        } else {
            None
        };
        CredFree(cred.cast::<c_void>());
        Ok(result)
    }
}
fn save_credential(key: &str) -> AudioResult<()> {
    if !valid_key(key) {
        return Err("Invalid telemetry key".into());
    }
    let mut target = wide(TARGET);
    let mut user = wide("LocalTelemetry");
    let mut blob: Vec<u8> = key.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut c: CREDENTIALW = unsafe { std::mem::zeroed() };
    c.Type = CRED_TYPE_GENERIC;
    c.TargetName = target.as_mut_ptr();
    c.UserName = user.as_mut_ptr();
    c.Persist = CRED_PERSIST_LOCAL_MACHINE;
    c.CredentialBlobSize = blob.len() as u32;
    c.CredentialBlob = blob.as_mut_ptr();
    let ok = unsafe { CredWriteW(&c, 0) };
    blob.fill(0);
    if ok == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    if read_credential()?.as_deref() != Some(key) {
        return Err("Credential verification failed".into());
    }
    Ok(())
}
fn forget_credential() -> AudioResult<()> {
    let target = wide(TARGET);
    if unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0 {
        let e = std::io::Error::last_os_error();
        if e.raw_os_error() != Some(1168) {
            return Err(e.into());
        }
    }
    Ok(())
}
// Python v2 stored its fallback as a user-scoped DPAPI UTF-8 blob.
// Keep its precedence and format so a rollback can still read the saved key.
fn dpapi(bytes: &[u8], protect: bool) -> AudioResult<Vec<u8>> {
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN},
    };
    let mut input = bytes.to_vec();
    let blob = CRYPT_INTEGER_BLOB { cbData: input.len() as u32, pbData: input.as_mut_ptr() };
    let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: ptr::null_mut() };
    let ok = unsafe {
        if protect {
            CryptProtectData(&blob, ptr::null(), ptr::null(), ptr::null_mut(), ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut output)
        } else {
            CryptUnprotectData(&blob, ptr::null_mut(), ptr::null(), ptr::null_mut(), ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut output)
        }
    };
    input.fill(0);
    if ok == 0 { return Err(std::io::Error::last_os_error().into()); }
    let result = if !output.pbData.is_null() && output.cbData > 0 {
        let data = unsafe { std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize) };
        let result = data.to_vec();
        data.fill(0);
        result
    } else { Vec::new() };
    if !output.pbData.is_null() { unsafe { LocalFree(output.pbData.cast()); } }
    Ok(result)
}
fn read_dpapi(path: &Path) -> AudioResult<Option<String>> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?.take(16 * 1024 + 1);
    let mut raw = Vec::new();
    file.read_to_end(&mut raw)?;
    if raw.len() > 16 * 1024 { return Err("Protected key file too large".into()); }
    let value = String::from_utf8(dpapi(&raw, false)?)?;
    Ok(valid_key(&value).then_some(value))
}
pub fn read_key(data: &Path) -> AudioResult<Option<String>> {
    let path = data.join("telemetry-key.dpapi");
    match read_dpapi(&path) {
        Ok(key) => Ok(key),
        Err(_) if !path.exists() => read_credential(),
        Err(e) => Err(e),
    }
}
pub fn save_key(data: &Path, key: &str) -> AudioResult<&'static str> {
    use std::io::Write;
    if !valid_key(key) { return Err("Invalid telemetry key".into()); }
    let path = data.join("telemetry-key.dpapi");
    if save_credential(key).is_ok() && remove_key_file(&path).is_ok() {
        return Ok("Credential Manager");
    }
    let encrypted = dpapi(key.as_bytes(), true)?;
    let mut temp = tempfile::NamedTempFile::new_in(data)?;
    temp.write_all(&encrypted)?;
    temp.as_file().sync_all()?;
    if read_dpapi(temp.path())?.as_deref() != Some(key) {
        return Err("Protected key verification failed".into());
    }
    temp.persist(path)?;
    Ok("Windows DPAPI")
}
fn remove_key_file(path: &Path) -> AudioResult<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}
pub fn forget_key(data: &Path) -> AudioResult<()> {
    let credential = forget_credential();
    let fallback = remove_key_file(&data.join("telemetry-key.dpapi"));
    credential.and(fallback)
}
/// Test DPAPI compatibility without writing the user's real credentials.
pub fn credential_smoke() -> AudioResult<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("telemetry-key.dpapi");
    let secret = "local-smoke-fixture";
    std::fs::write(&path, dpapi(secret.as_bytes(), true)?)?;
    if read_key(dir.path())?.as_deref() != Some(secret) { return Err("DPAPI compatibility test failed".into()); }
    remove_key_file(&path)?;
    Ok(())
}
/// Read process names only, without opening the game process.
pub fn game_running() -> bool {
    unsafe {
        let h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if h == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(h, &mut e);
        let mut found = false;
        while ok != 0 {
            let len = e
                .szExeFile
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(e.szExeFile.len());
            if String::from_utf16_lossy(&e.szExeFile[..len]).eq_ignore_ascii_case("StarCitizen.exe")
            {
                found = true;
                break;
            }
            ok = Process32NextW(h, &mut e);
        }
        CloseHandle(h);
        found
    }
}
pub fn data_dir() -> AudioResult<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA missing")?;
    let folder = PathBuf::from(base).join("SC Capacitor Overlay");
    std::fs::create_dir_all(&folder)?;
    Ok(folder)
}
include!(concat!(env!("OUT_DIR"), "/bundled.rs"));
pub fn resource_dir(data: &Path) -> AudioResult<PathBuf> {
    use std::io::Write;
    let root = data.join("resources").join(rwr_x_core::update::VERSION);
    for (name, bytes) in BUNDLED {
        let dst = root.join(name);
        // Versioned resources keep the previous executable's assets intact.
        if dst
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() == bytes.len() as u64)
        {
            continue;
        }
        let parent = dst.parent().ok_or("No resource parent")?;
        std::fs::create_dir_all(parent)?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
        tmp.write_all(bytes)?;
        tmp.persist(&dst)?;
    }
    Ok(root)
}

/// Reuse the v2 mutex and actually own it, preventing mixed-version duplicate audio.
pub struct Instance(HANDLE);
impl Instance {
    pub fn acquire() -> AudioResult<Self> {
        let name = wide("Local\\SCCapacitor.GlassCockpit.Desktop.SingleInstance");
        let h = unsafe {
            windows_sys::Win32::System::Threading::CreateMutexW(ptr::null(), 0, name.as_ptr())
        };
        if h.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        let result = unsafe { windows_sys::Win32::System::Threading::WaitForSingleObject(h, 0) };
        if result != 0 && result != 0x80 {
            unsafe { CloseHandle(h); }
            return Err("RWR-X is already running or could not acquire its lock".into());
        }
        Ok(Self(h))
    }
}
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::System::Threading::ReleaseMutex(self.0);
            CloseHandle(self.0);
        }
    }
}
