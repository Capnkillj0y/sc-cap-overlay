mod native_hud;
mod native_update;
pub use native_update::{apply as apply_update, smoke as updater_smoke};
pub use platform::credential_smoke;
mod platform;
mod worker;
use rwr_x_core::audio::AudioResult;
use serde_json::Value;
use std::{
    borrow::Cow,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::windows::{IconExtWindows, WindowBuilderExtWindows},
    window::{Icon, WindowBuilder},
};
use tokio::sync::mpsc;
use wry::{
    http::{Response, StatusCode},
    WebContext, WebViewBuilder,
};

// Only enabled by the explicit CI smoke mode; never log telemetry or IPC payloads.
pub fn smoke_log(message: &str) {
    use std::io::Write;
    if let Some(path) = std::env::var_os("RWR_SMOKE_LOG") {
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(file, "{message}");
        }
    }
}
const PAGE: &str = "http://rwr.localhost/orbit.html";
fn valid_page(url: &str) -> bool {
    url == PAGE || url == "rwr://localhost/orbit.html"
}
const CSP:&str="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src 'self' data:; base-uri 'none'; form-action 'none'; frame-src 'none'; connect-src 'none'";
const BRIDGE: &str = r#"
(() => {
let readyTimer;
const send = message => window.chrome.webview.postMessage(JSON.stringify(message));
Object.defineProperty(window,'rwrBridge',{value:{
  postMessage: message => {
    if (message.action === 'ready' && !readyTimer)
      readyTimer = setInterval(() => send({action:'ready'}), 500);
    send(message);
  },
  addEventListener: (type,callback) => {
    if(type==='message') window.__rwrReceive = data => {
      clearInterval(readyTimer);
      readyTimer = undefined;
      callback({data});
    };
  }
},writable:false,configurable:false});
})();
"#;
fn reply(status: StatusCode, mime: &str, data: Cow<'static, [u8]>) -> Response<Cow<'static, [u8]>> {
    Response::builder()
        .status(status)
        .header("Content-Type", mime)
        .header("Content-Security-Policy", CSP)
        .header("X-Content-Type-Options", "nosniff")
        .header("Cache-Control", "no-store")
        .body(data)
        .expect("fixed protocol response")
}
enum UiEvent {
    Message(String),
    HudChanged,
    Checked(Result<Option<rwr_x_core::update::Release>, String>),
    Staged(Result<std::path::PathBuf, String>),
}
fn confirm(title: &str, description: &str) -> bool {
    rfd::MessageDialog::new()
        .set_title(title)
        .set_description(description)
        .set_buttons(rfd::MessageButtons::YesNo)
        .show()
        == rfd::MessageDialogResult::Yes
}
pub fn run(
    smoke: bool,
    installed_smoke: bool,
    health: Option<std::path::PathBuf>,
) -> AudioResult<()> {
    if smoke { smoke_log("Starting Windows RWR-X"); }
    platform::app_identity()?;
    let instance = platform::Instance::acquire()?;
    let scratch = if smoke && !installed_smoke {
        Some(tempfile::tempdir()?)
    } else {
        None
    };
    let data = if let Some(ref folder) = scratch {
        folder.path().to_path_buf()
    } else {
        platform::data_dir()?
    };
    if installed_smoke && data.join("telemetry-key.dpapi").exists() {
        if platform::read_key(&data)?.is_none() { return Err("Legacy protected key unavailable".into()); }
        smoke_log("Existing DPAPI telemetry key readable");
    }
    let root = platform::resource_dir(&data)?;
    if !smoke {
        native_update::cleanup();
    }
    if smoke { smoke_log("Resources initialized"); }
    let event_loop = EventLoopBuilder::<UiEvent>::with_user_event().build();
    let icon = Icon::from_path(root.join("sc_capacitor.ico"), None).ok();
    let window = WindowBuilder::new()
        .with_title("RWR-X / Advanced Combat Warning System")
        .with_inner_size(LogicalSize::new(1160.0, 750.0))
        .with_min_inner_size(LogicalSize::new(900.0, 580.0))
        .with_window_icon(icon.clone())
        .with_taskbar_icon(icon)
        .build(&event_loop)?;
    if smoke { smoke_log("Main window created"); }
    let view: worker::Shared = Arc::new(Mutex::new(worker::View::default()));
    let mut hud = native_hud::NativeHud::open().ok();
    if smoke {
        hud.as_mut()
            .ok_or("Native HUD initialization failed")?
            .smoke_check()?;
        smoke_log("Native HUD smoke passed");
    }
    if let Ok(mut v) = view.lock() {
        v.hud_available = hud.is_some();
    }
    let content = view.clone();
    let proxy = event_loop.create_proxy();
    let hud_proxy = proxy.clone();
    let update_proxy = proxy.clone();
    let check = move || {
        let p = update_proxy.clone();
        std::thread::spawn(move || {
            let result = native_update::check().map_err(|e| e.to_string());
            let _ = p.send_event(UiEvent::Checked(result));
        });
    };
    let stage_proxy = proxy.clone();
    let stage_update = move |release| {
        let p = stage_proxy.clone();
        std::thread::spawn(move || {
            let result = native_update::stage(release).map_err(|e| e.to_string());
            if let Err(e) = p.send_event(UiEvent::Staged(result)) {
                if let UiEvent::Staged(Ok(path)) = e.0 {
                    let _ = std::fs::remove_dir_all(path);
                }
            }
        });
    };
    // Put the bridge in the local document before its first inline script.
    // WebView2 initialization scripts can race the document on older Wry versions.
    let html = (if smoke { rwr_x_core::preview_ui::smoke_html() } else { rwr_x_core::preview_ui::html() }).replacen(
        "<script>", &format!("<script>{BRIDGE}</script><script>"), 1,
    );
    let mut context = WebContext::new(Some(data.join("webview")));
    if smoke { smoke_log("Creating WebView"); }
    let webview = WebViewBuilder::with_web_context(&mut context)
        .with_background_color((4, 19, 38, 255))
        .with_custom_protocol("rwr".into(), move |_, request| {
            if smoke && request.uri().path() == "/orbit.html" {
                smoke_log("Orbit HTML requested");
            }
            if request.method() != wry::http::Method::GET {
                return reply(
                    StatusCode::METHOD_NOT_ALLOWED,
                    "text/plain",
                    Cow::Borrowed(b""),
                );
            }
            match request.uri().path() {
                "/orbit.html" => reply(
                    StatusCode::OK,
                    "text/html; charset=utf-8",
                    Cow::Owned(html.as_bytes().to_vec()),
                ),
                "/planet.png" => reply(
                    StatusCode::OK,
                    "image/png",
                    Cow::Borrowed(include_bytes!("../../../../assets/orbit-planet.png")),
                ),
                path => {
                    let art = content.lock().ok().and_then(|v| v.art.clone());
                    if let Some(art) =
                        art.filter(|a| path.strip_prefix('/') == Some(a.name.as_str()))
                    {
                        reply(StatusCode::OK, "image/webp", Cow::Owned(art.bytes.to_vec()))
                    } else {
                        reply(
                            StatusCode::NOT_FOUND,
                            "text/plain",
                            Cow::Borrowed(b"Not found"),
                        )
                    }
                }
            }
        })
        .with_navigation_handler(move |url| {
            let allowed = valid_page(&url);
            if smoke { smoke_log(&format!("Navigation accepted: {allowed} ({url})")); }
            allowed
        })
        .with_new_window_req_handler(|_| false)
        .with_download_started_handler(|_, _| false)
        .with_devtools(false)
        .with_ipc_handler(move |request| {
            // Wry gives us the sender origin. No arbitrary UI navigation or IPC from third-party pages.
            let allowed = valid_page(&request.uri().to_string()) && request.body().len() <= 4096;
            if smoke && !allowed { smoke_log(&format!("IPC rejected: {}", request.uri())); }
            if allowed {
                let _ = proxy.send_event(UiEvent::Message(request.body().clone()));
            }
        })
        .with_url("rwr://localhost/orbit.html")
        .build(&window)?;
    if smoke { smoke_log("WebView created"); }
    let (tx, rx) = mpsc::channel(64);
    let mut worker = Some(worker::spawn(
        root,
        data.clone(),
        view.clone(),
        rx,
        smoke,
        move || {
            let _ = hud_proxy.send_event(UiEvent::HudChanged);
        },
    ));
    let mut ready = false;
    let mut received = false;
    let mut painted = false;
    let startup_deadline = Instant::now() + Duration::from_secs(45);
    let mut next_snapshot_retry = Instant::now();
    let mut previous: Option<Arc<Value>> = None;
    let mut waiting_for_game = false;
    let mut previous_waiting = false;
    let mut previous_status = String::new();
    let mut last_hud = None;
    let mut next_hud_check = Instant::now();
    let mut busy = false;
    let mut update_status = String::new();
    let mut next_offer_check = Instant::now();
    let mut offered = None;
    let mut staged = None;
    let mut auto_at = (!smoke && native_update::eligible() && health.is_none())
        .then(|| Instant::now() + Duration::from_secs(4));
    let marker = data.join("orbit-version.txt");
    let version = rwr_x_core::update::VERSION;
    let notes = include_str!("../../../RELEASE_NOTES.md");
    let show_notes = !smoke
        && (health.is_some()
            || (!marker.is_file() && data.join("rwr.json").is_file())
            || std::fs::read_to_string(&marker)
                .ok()
                .and_then(|s| semver::Version::parse(s.trim()).ok())
                .is_some_and(|v| v < semver::Version::parse(version).unwrap()));
    if smoke { smoke_log("Entering event loop"); }
    event_loop.run(move |event, _, control| {
        let _guard = (&instance, &scratch);
        match event {
            Event::UserEvent(UiEvent::Message(raw)) => {
                let Ok(msg) = serde_json::from_str::<Value>(&raw) else {
                    return;
                };
                match msg.get("action").and_then(Value::as_str).unwrap_or("") {
                    "ready" => {
                        if !ready {
                            if smoke { smoke_log("UI ready"); }
                            ready = true;
                            previous = None;
                        }
                    }
                    "received" => {
                        received = true;
                        if smoke { smoke_log("UI received snapshot"); }
                    }
                    "import" => {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("RWR tones", &["zip"])
                            .pick_file()
                        {
                            let _ = tx.try_send(worker::Command::Import(path));
                        }
                    }
                    "folder" => {
                        let _ = std::process::Command::new("explorer.exe")
                            .arg(&data)
                            .spawn();
                    }
                    "painted" if smoke => {
                        smoke_log("UI first paint verified");
                        let _ = tx.try_send(worker::Command::Exit);
                        *control = ControlFlow::Exit;
                    }
                    "scriptError" if smoke || health.is_some() => {
                        if smoke { smoke_log(&format!("UI script error at line {:?}", msg.get("value").and_then(Value::as_u64))); }
                        std::process::exit(2)
                    },
                    "painted" => {
                        painted = true;
                        if native_update::eligible() {
                            if let Ok(exe) = std::env::current_exe().and_then(|p| p.canonicalize()) {
                                if let Some(root) = exe.parent() { native_update::sync_installed_version(root, version); }
                            }
                        }
                        if let Some(ref stage) = health {
                            if native_update::health_marker(stage).is_err() { std::process::exit(1); }
                        }
                    }
                    "notesDisplayed" => { if !smoke { let _ = std::fs::write(&marker, version); } }
                    "updates" => {
                        if smoke { return; }
                        auto_at = None;
                        if !native_update::eligible() { update_status = "Updates require the packaged RWR-X EXE".into(); }
                        else if !busy && offered.is_none() && staged.is_none() {
                            busy = true; update_status = "Checking for RWR-X updates…".into(); check();
                        }
                    }
                    "scriptError" => {}
                    _ => {
                        let _ = tx.try_send(worker::Command::Ui(msg));
                    }
                }
            }
            Event::UserEvent(UiEvent::Checked(result)) => {
                busy = false;
                match result {
                    Ok(Some(r)) => { update_status = format!("v{} available",r.version); offered = Some(r); }
                    Ok(None) => update_status = "RWR-X is up to date".into(),
                    Err(e) => update_status = format!("Update check failed: {e}"),
                }
            }
            Event::UserEvent(UiEvent::Staged(result)) => {
                busy = false;
                match result {
                    Ok(p) => { update_status = "Update verified".into(); staged = Some(p); }
                    Err(e) => update_status = format!("Update download failed: {e}"),
                }
            }
            Event::UserEvent(UiEvent::HudChanged) => {}
            Event::MainEventsCleared => {
                if auto_at.is_some_and(|t|Instant::now() >= t) {
                    auto_at=None; busy=true; update_status="Checking for RWR-X updates…".into(); check();
                }
                // Never pop update dialogs or restart during a running game.
                if (offered.is_some() || staged.is_some()) && Instant::now() >= next_offer_check {
                    next_offer_check = Instant::now() + Duration::from_secs(2);
                    waiting_for_game = platform::game_running();
                    if !waiting_for_game {
                    if let Some(r)=offered.take() {
                        if confirm("RWR-X update", &format!("v{} is available. Download the verified RWR-X update?", r.version)) {
                            busy=true; update_status="Downloading update…".into(); stage_update(r);
                        } else { update_status="Update postponed".into(); }
                    }
                    if let Some(p)=staged.take() {
                        if confirm("RWR-X update verified", "Close RWR-X, install the update and restart? Your settings will be retained.") && !platform::game_running() {
                            match native_update::launch(&p) {
                                Ok(()) => { if let Some(h)=hud.as_mut(){h.hide_all();} let _=tx.try_send(worker::Command::Exit); *control=ControlFlow::Exit; return; }
                                Err(e) => update_status=format!("Unable to start updater: {e}"),
                            }
                        } else { update_status="Update postponed".into(); }
                        let _=std::fs::remove_dir_all(p);
                    }
                    }
                }
                let (active, current) = view.lock().map(|v| {
                    let display=v.hud_heartbeat.filter(|t|t.elapsed()<Duration::from_secs(1))
                        .map(|_|v.hud).filter(|d|d.slots.iter().any(Option::is_some));
                    (display,v.data.clone())
                }).unwrap_or_default();
                if let Some(native) = hud.as_mut() {
                    if active != last_hud || (active.is_some() && Instant::now() >= next_hud_check) {
                        if let Some(display) = active {
                            if native.sync(display).is_err() {
                                native.hide_all();
                                hud = None;
                                if let Ok(mut v) = view.lock() { v.hud_available = false; }
                                let _ = tx.try_send(worker::Command::HudUnavailable);
                            }
                        } else { native.hide_all(); }
                        last_hud=active;
                        next_hud_check=Instant::now()+Duration::from_millis(100);
                    }
                }
                // Only schedule a wake for actual deadlines. Worker/IPC events wake the loop
                // naturally, and visible HUDs retain the heartbeat watchdog.
                let offer_deadline=(offered.is_some()||staged.is_some()).then_some(next_offer_check);
                let hud_deadline=(active.is_some()&&hud.is_some()).then_some(next_hud_check);
                let now = Instant::now();
                if smoke && now >= startup_deadline {
                    smoke_log(&format!("Startup deadline: ready={ready}, received={received}, snapshot={}", current.is_some()));
                    std::process::exit(3);
                }
                // A bounded startup watchdog keeps the event loop responsive to the
                // initial WebView handshake without restoring idle polling afterward.
                let startup_tick = (!painted && now < startup_deadline)
                    .then_some(now + Duration::from_millis(250));
                *control=[auto_at,offer_deadline,hud_deadline,startup_tick].into_iter().flatten().min()
                    .map(ControlFlow::WaitUntil).unwrap_or(ControlFlow::Wait);
                if !ready { return; }
                if let Some(current)=current {
                    let fresh=previous.as_ref().is_none_or(|p|!Arc::ptr_eq(p,&current));
                    let retry_initial = !received && Instant::now() >= next_snapshot_retry;
                    if fresh || previous_status!=update_status || previous_waiting!=waiting_for_game || retry_initial {
                        let mut payload=if fresh || retry_initial { (*current).clone() } else { serde_json::json!({}) };
                        payload["updateWaiting"]=serde_json::json!(waiting_for_game);
                        payload["updates"]=serde_json::json!(update_status);
                        if previous.is_none() || retry_initial {
                            payload["releaseNotes"]=serde_json::json!(notes);
                            payload["releaseVersion"]=serde_json::json!(version);
                            payload["showNotes"]=serde_json::json!(show_notes);
                        }
                        // Serialize only when visible data or the status changed.
                        if !received { next_snapshot_retry = Instant::now() + Duration::from_millis(500); }
                        if smoke && previous.is_none() { smoke_log("Sending first dashboard snapshot"); }
                        if webview.evaluate_script(&format!("if (window.__rwrReceive) window.__rwrReceive({payload});")).is_ok() {
                            previous=Some(current);
                            previous_waiting=waiting_for_game;
                            previous_status.clone_from(&update_status);
                        } else {
                            // A transient WebView failure must not suppress future delivery.
                            let retry=Instant::now()+Duration::from_millis(250);
                            if !matches!(*control,ControlFlow::WaitUntil(t) if t<=retry) {
                                *control=ControlFlow::WaitUntil(retry);
                            }
                        }
                    }
                }
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if let Some(native) = hud.as_mut() {
                    native.hide_all();
                }
                if let Some(p)=staged.take(){let _=std::fs::remove_dir_all(p);}
                // Close the command channel even if pending commands filled it.
                let _ = tx.try_send(worker::Command::Exit);
                *control = ControlFlow::Exit;
            }
            Event::LoopDestroyed => {
                let _ = tx.try_send(worker::Command::Exit);
                if let Some(handle) = worker.take() {
                    if handle.is_finished() {
                        let _ = handle.join();
                    }
                }
            }
            _ => {}
        }
    })
}
