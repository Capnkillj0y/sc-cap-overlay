use rwr_x_core::update::*;
use serde_json::json;
fn release(tag: &str, prerelease: bool, draft: bool) -> serde_json::Value {
    let asset = |name: &str, size| json!({"name":name,"state":"uploaded","size":size,"browser_download_url":format!("https://github.com/{REPO}/releases/download/{tag}/{name}")});
    json!({"tag_name":tag,"draft":draft,"prerelease":prerelease,"assets":[asset(ASSET,4096),asset(&format!("{ASSET}.sha256"),100)]})
}
#[test]
fn selects_only_newer_stable_rust_release() {
    let rows = json!([
        release("v3.0.1", false, false),
        release("v3.0.10", false, false),
        release("v3.1.0", false, true),
        release("v2.99.9", false, false),
        release("v3.0.0", false, false),
        release("v4.0.0-alpha.1", true, false)
    ]);
    assert!(select(&serde_json::to_vec(&vec![release("v3.0.1", false, false)]).unwrap(), "3.0.0").unwrap().is_some());
    let r = select(&serde_json::to_vec(&rows).unwrap(), "3.0.0")
        .unwrap().unwrap();
    assert_eq!(r.version.to_string(), "3.0.10");
    assert!(select(&serde_json::to_vec(&rows).unwrap(), "3.0.10")
        .unwrap().is_none());
}
#[test]
fn reject_other_repo_or_untrusted_urls() {
    let mut r = release("v3.0.1", false, false);
    r["assets"][0]["browser_download_url"] = json!(
        "https://github.com/another/repo/releases/download/v3.0.1/SC_Capacitor_Overlay.exe"
    );
    assert!(select(&serde_json::to_vec(&vec![r]).unwrap(), "3.0.0").is_err());
    for bad in [
        "http://github.com/a",
        "https://github.com.evil.test/a",
        "https://user@github.com/a",
        "https://github.com:444/a",
        "https://evil.githubusercontent.com/a",
    ] {
        assert!(trusted_url(bad).is_err(), "{bad}");
    }
    assert!(trusted_url("https://release-assets.githubusercontent.com/a?token=x").is_ok());
}
#[test]
fn rejects_incomplete_and_preview_assets() {
    let mut r = release("v3.0.1", false, false);
    r["assets"][0]["name"] = json!("RWR-X-3-Preview.exe");
    assert!(select(&serde_json::to_vec(&vec![r]).unwrap(), "3.0.0")
        .unwrap()
        .is_none());
}
#[test]
fn checksum_and_exe_validation() {
    let hash = "AB".repeat(32);
    assert_eq!(
        checksum(format!("{hash} *{ASSET}\n").as_bytes()).unwrap(),
        hash.to_lowercase()
    );
    assert!(checksum(format!("{hash} other.exe").as_bytes()).is_err());
    assert!(checksum(format!("{hash} {ASSET} extra").as_bytes()).is_err());
    let mut exe = vec![0; 1024];
    exe[0..2].copy_from_slice(b"MZ");
    exe[60..64].copy_from_slice(&128u32.to_le_bytes());
    exe[128..134].copy_from_slice(b"PE\0\0\x64\x86");
    assert!(validate_exe(&exe, 1024).is_ok());
    assert!(validate_exe(&exe, 2048).is_err());
    exe[132] = 0;
    assert!(validate_exe(&exe, 1024).is_err());
}
#[test]
fn swap_keeps_original() {
    let d = tempfile::tempdir().unwrap();
    let target = d.path().join(ASSET);
    let staged = d.path().join("new.exe");
    let backup = d.path().join("previous.exe");
    std::fs::write(&target, b"old").unwrap();
    std::fs::write(&staged, b"new").unwrap();
    swap(&target, &staged, &backup).unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"new");
    assert_eq!(std::fs::read(&backup).unwrap(), b"old");
    assert!(swap(&target, &staged, &backup).is_err());
}
