use std::{env, fs, path::PathBuf};
fn main() {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("..");
    let mut files = vec![
        "sc_capacitor.ico".to_owned(),
        "assets/Altitude.wav".into(),
        "assets/PullUp.wav".into(),
        "assets/Radar-Chirp.wav".into(),
    ];
    for folder in ["aegis", "anvil", "kruger", "origin", "drake", "ship-art"] {
        let dir = root.join("assets").join(folder);
        println!("cargo:rerun-if-changed={}", dir.display());
        for e in fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_file()
                && matches!(
                    p.extension().and_then(|s| s.to_str()),
                    Some("wav" | "mp3" | "zip")
                )
            {
                files.push(format!(
                    "assets/{folder}/{}",
                    p.file_name().unwrap().to_str().unwrap()
                ));
            }
        }
    }
    files.sort();
    let mut output = String::from("pub static BUNDLED: &[(&str, &[u8])] = &[\n");
    for f in files {
        let p = root.join(&f).canonicalize().unwrap();
        println!("cargo:rerun-if-changed={}", p.display());
        output += &format!("({f:?}, include_bytes!({:?})),\n", p.to_str().unwrap());
    }
    output += "];\n";
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("bundled.rs"),
        output,
    )
    .unwrap();
    windows_resources(&root);
}

/// Embed icon and version in the shipping Windows executable, not just the UI.
/// The Windows CI runner provides the SDK resource compiler explicitly.
fn windows_resources(root: &std::path::Path) {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc")
    {
        return;
    }
    println!("cargo:rerun-if-env-changed=RWR_RC");
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let (core, alpha) = version
        .split_once("-alpha.")
        .expect("preview alpha version");
    let numbers: Vec<u16> = core
        .split('.')
        .chain([alpha])
        .map(|s| s.parse().expect("version component must be a u16"))
        .collect();
    assert_eq!(numbers.len(), 4);
    let dotted = numbers
        .iter()
        .map(u16::to_string)
        .collect::<Vec<_>>()
        .join(".");
    let comma = dotted.replace('.', ",");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let icon = root.join("sc_capacitor.ico");
    // Copy locally so rc.exe never needs to interpret an escaped absolute path.
    fs::copy(icon, out.join("rwr.ico")).unwrap();
    let rc = format!(
        r#"1 ICON "rwr.ico"
1 VERSIONINFO
FILEVERSION {comma}
PRODUCTVERSION {comma}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x2L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904B0"
  BEGIN
   VALUE "CompanyName", "RWR-X\0"
   VALUE "FileDescription", "RWR-X 3 Preview - Advanced Combat Warning System\0"
   VALUE "FileVersion", "{version}\0"
   VALUE "InternalName", "RWR-X-3-Preview\0"
   VALUE "OriginalFilename", "RWR-X-3-Preview.exe\0"
   VALUE "ProductName", "RWR-X 3 Preview\0"
   VALUE "ProductVersion", "{version}\0"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x409, 1200
 END
END
"#
    );
    fs::write(out.join("rwr.rc"), rc).unwrap();
    let compiler = env::var_os("RWR_RC").unwrap_or_else(|| "rc.exe".into());
    let status = std::process::Command::new(compiler)
        .current_dir(&out)
        .args(["/nologo", "/fo", "rwr.res", "rwr.rc"])
        .status()
        .expect("Windows SDK rc.exe required; set RWR_RC or use a VS developer prompt");
    assert!(status.success(), "Windows resource compiler failed");
    println!(
        "cargo:rustc-link-arg-bin=rwr-x={}",
        out.join("rwr.res").display()
    );
}
