#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#[cfg(windows)]
#[path = "desktop/mod.rs"]
mod desktop;
#[cfg(windows)]
fn main() {
    // A v2 PyInstaller helper can pass its temporary DLL directory to us.
    // Restore Windows defaults before loading WebView2 or spawning children.
    unsafe { windows_sys::Win32::System::LibraryLoader::SetDllDirectoryW(std::ptr::null()); }
    let from_python = std::env::var_os("PYINSTALLER_RESET_ENVIRONMENT").is_some()
        && std::env::args_os().len() == 1;
    for key in ["_PYI_APPLICATION_HOME_DIR", "_PYI_ARCHIVE_FILE", "_PYI_PARENT_PROCESS_LEVEL", "PYINSTALLER_RESET_ENVIRONMENT"] {
        std::env::remove_var(key);
    }
    // Windows can map runtime DLLs from the inherited search path before main.
    // Release those mappings by exiting this first process immediately.
    if from_python {
        if let Ok(exe) = std::env::current_exe() {
            if std::process::Command::new(exe).spawn().is_ok() { return; }
        }
    }
    let args: Vec<_> = std::env::args_os().collect();
    if args.get(1).is_some_and(|s| s == "--credential-smoke") {
        std::process::exit(if desktop::credential_smoke().is_ok() {0} else {1});
    }
    if args.get(1).is_some_and(|s| s == "--updater-smoke") {
        std::process::exit(if desktop::updater_smoke().is_ok() {
            0
        } else {
            1
        });
    }
    if args.get(1).is_some_and(|s| s == "--apply-update") {
        if let Err(e) = desktop::apply_update() {
            rfd::MessageDialog::new()
                .set_title("RWR-X update failed")
                .set_description(format!(
                    "{e}\nCheck the application folder for the previous executable if necessary."
                ))
                .show();
            std::process::exit(1);
        }
        return;
    }
    let installed_smoke = args.iter().any(|a| a == "--installed-smoke");
    let smoke = installed_smoke || args.iter().any(|a| a == "--smoke");
    let health = if args.get(1).is_some_and(|s| s == "--update-health") {
        args.get(2).map(std::path::PathBuf::from)
    } else {
        None
    };
    if let Err(error) = desktop::run(smoke, installed_smoke, health) {
        if smoke {
            desktop::smoke_log(&format!("Startup failed: {error}"));
            std::process::exit(1);
        }
        eprintln!("RWR-X startup failed: {error}");
        rfd::MessageDialog::new().set_title("RWR-X 3.0").set_description("Unable to initialize the Windows dashboard. Verify that Microsoft Edge WebView2 is installed. If you upgraded from v2, your previous executable is retained as .previous.").show();
    }
}
#[cfg(not(windows))]
fn main() {
    eprintln!("The RWR-X desktop runs on Windows. Use cargo test for portable core tests.");
}
