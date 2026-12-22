#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#[cfg(windows)]
#[path = "desktop/mod.rs"]
mod desktop;
#[cfg(windows)]
fn main() {
    let args: Vec<_> = std::env::args_os().collect();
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
                    "{e}\nCheck the preview folder for the previous executable if necessary."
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
        eprintln!("RWR-X preview startup failed: {error}");
        rfd::MessageDialog::new().set_title("RWR-X 3.0 Preview").set_description("Unable to initialize the Windows dashboard. Verify that WebView2 and the preview assets are installed.").show();
    }
}
#[cfg(not(windows))]
fn main() {
    eprintln!("The RWR-X desktop preview runs on Windows. Use cargo test for portable core tests.");
}
