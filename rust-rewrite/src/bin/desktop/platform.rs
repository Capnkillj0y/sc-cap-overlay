//! Windows preview paths and credentials are independent of the installed v2 app.
use rwr_x_core::audio::AudioResult;
use std::{
    ffi::c_void,
    path::{Path, PathBuf},
    ptr,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE},
    Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
        CRED_TYPE_GENERIC,
    },
    System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    },
};
const TARGET: &str = "RWR-X 3 Preview/Telemetry/127.0.0.1:2942";
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn app_identity() -> AudioResult<()> {
    let id = wide("RWRX.RustPreview.Desktop");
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
pub fn read_key() -> AudioResult<Option<String>> {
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
pub fn save_key(key: &str) -> AudioResult<()> {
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
    if read_key()?.as_deref() != Some(key) {
        return Err("Credential verification failed".into());
    }
    Ok(())
}
pub fn forget_key() -> AudioResult<()> {
    let target = wide(TARGET);
    if unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0 {
        let e = std::io::Error::last_os_error();
        if e.raw_os_error() != Some(1168) {
            return Err(e.into());
        }
    }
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
    // The preview never writes to the production directory.
    let base = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA missing")?;
    let base = PathBuf::from(base);
    let folder = base.join("RWR-X 3 Preview");
    std::fs::create_dir_all(&folder)?;
    let old = base.join("SC Capacitor Overlay");
    for name in ["rwr.json", "RWR-Tones.zip", "config.json"] {
        let src = old.join(name);
        let dst = folder.join(name);
        if !dst.exists() && src.is_file() {
            // Create a new destination only; never replace production files.
            if let Ok(mut f) = std::fs::File::open(src) {
                let size = f.metadata()?.len();
                if size <= 4_000_000 {
                    let mut staged = tempfile::NamedTempFile::new_in(&folder)?;
                    std::io::copy(&mut f, &mut staged)?;
                    let _ = staged.persist_noclobber(dst);
                }
            }
        }
    }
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

/// A preview-specific mutex avoids two copies competing over settings or sounds.
pub struct Instance(HANDLE);
impl Instance {
    pub fn acquire() -> AudioResult<Self> {
        let name = wide("Local\\RWR-X-3-Preview");
        let h = unsafe {
            windows_sys::Win32::System::Threading::CreateMutexW(ptr::null(), 0, name.as_ptr())
        };
        if h.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        let already = unsafe { GetLastError() } == 183;
        let guard = Self(h);
        if already {
            return Err("RWR-X 3 Preview is already running".into());
        }
        Ok(guard)
    }
}
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
