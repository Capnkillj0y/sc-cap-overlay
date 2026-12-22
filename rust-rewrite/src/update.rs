//! Rust preview release policy; no stable/Python release may enter this channel.
use crate::audio::AudioResult;
use semver::Version;
use serde_json::Value;
use std::{fs, path::Path};
use url::Url;
pub const REPO: &str = "Capnkillj0y/sc-cap-overlay";
pub const ASSET: &str = "RWR-X-3-Preview.exe";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const MAX_EXE: usize = 128 * 1024 * 1024;
pub const API: &str =
    "https://api.github.com/repos/Capnkillj0y/sc-cap-overlay/releases?per_page=100";
#[derive(Debug, Clone)]
pub struct Release {
    pub version: Version,
    pub exe: String,
    pub checksum: String,
    pub size: usize,
}
pub fn trusted_url(raw: &str) -> AudioResult<Url> {
    let url = Url::parse(raw)?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port_or_known_default() != Some(443)
        || url.fragment().is_some()
        || !matches!(
            url.host_str(),
            Some(
                "github.com"
                    | "api.github.com"
                    | "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
            )
        )
    {
        return Err("Untrusted update URL".into());
    }
    Ok(url)
}
fn preview(v: &Version) -> bool {
    v.major == 3
        && v.build.is_empty()
        && v.pre
            .as_str()
            .strip_prefix("alpha.")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}
pub fn select(data: &[u8], current: &str) -> AudioResult<Option<Release>> {
    let current = Version::parse(current)?;
    if !preview(&current) {
        return Err("Not a Rust alpha build".into());
    }
    let rows: Vec<Value> = serde_json::from_slice(data)?;
    let mut best: Option<Release> = None;
    for r in rows {
        if r["draft"].as_bool() != Some(false) || r["prerelease"].as_bool() != Some(true) {
            continue;
        }
        let Some(tag) = r["tag_name"].as_str() else {
            continue;
        };
        let Some(v) = tag.strip_prefix('v').and_then(|s| Version::parse(s).ok()) else {
            continue;
        };
        if !preview(&v) || v <= current || best.as_ref().is_some_and(|b| b.version >= v) {
            continue;
        }
        let find = |name: &str| {
            r["assets"].as_array()?.iter().find(|a| {
                a["name"].as_str() == Some(name) && a["state"].as_str() == Some("uploaded")
            })
        };
        let Some(exe) = find(ASSET) else { continue };
        let Some(sum) = find(&format!("{ASSET}.sha256")) else {
            continue;
        };
        let size = exe["size"].as_u64().unwrap_or(0);
        if !(1024..=MAX_EXE as u64).contains(&size)
            || !(1..=1024).contains(&sum["size"].as_u64().unwrap_or(0))
        {
            continue;
        }
        let prefix = format!("https://github.com/{REPO}/releases/download/{tag}/");
        let exact = |a: &Value, name: &str| -> AudioResult<String> {
            let url = a["browser_download_url"]
                .as_str()
                .ok_or("Missing asset URL")?;
            if url != format!("{prefix}{name}") {
                return Err("Unexpected release asset URL".into());
            }
            trusted_url(url)?;
            Ok(url.to_owned())
        };
        best = Some(Release {
            version: v,
            exe: exact(exe, ASSET)?,
            checksum: exact(sum, &format!("{ASSET}.sha256"))?,
            size: size as usize,
        });
    }
    Ok(best)
}
pub fn checksum(data: &[u8]) -> AudioResult<String> {
    let s = std::str::from_utf8(data)?;
    let mut words = s.split_whitespace();
    let hash = words.next().ok_or("Missing SHA-256")?;
    if hash.len() != 64
        || !hash.bytes().all(|b| b.is_ascii_hexdigit())
        || words.next().map(|n| n.trim_start_matches('*')) != Some(ASSET)
        || words.next().is_some()
    {
        return Err("Invalid SHA-256 manifest".into());
    }
    Ok(hash.to_ascii_lowercase())
}
pub fn validate_exe(data: &[u8], size: usize) -> AudioResult<()> {
    if data.len() != size || !(1024..=MAX_EXE).contains(&size) || !data.starts_with(b"MZ") {
        return Err("Invalid Windows update executable".into());
    }
    let offset = u32::from_le_bytes(data[60..64].try_into()?) as usize;
    if data.get(offset..offset.saturating_add(6)) != Some(b"PE\0\0\x64\x86") {
        return Err("Update is not a Windows x64 PE".into());
    }
    Ok(())
}
/// Preserve the original before swapping. Caller owns rollback on startup failure.
pub fn swap(target: &Path, staged: &Path, backup: &Path) -> AudioResult<()> {
    if backup.exists() || !target.is_file() || !staged.is_file() {
        return Err("Invalid update staging".into());
    }
    fs::rename(target, backup)?;
    if let Err(e) = fs::rename(staged, target) {
        fs::rename(backup, target)?;
        return Err(e.into());
    }
    Ok(())
}
