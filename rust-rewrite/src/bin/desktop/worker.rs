use super::platform;
use rwr_x_core::{
    art::{ArtCache, ShipArt},
    audio::{windows::NativeOutput, AudioResult, Bank, Channel, Clip, Controller, Output},
    engine::Engine,
    hud::{Anchor, Display, Hud, Layout},
    orbit::{self, Action},
    preferences::Preferences,
    session::{self, NetworkEvent},
};
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::mpsc;

#[derive(Default)]
pub struct View {
    pub data: Option<Arc<Value>>,
    pub art: Option<ShipArt>,
    pub hud: Display,
    pub hud_heartbeat: Option<Instant>,
    pub hud_available: bool,
}
pub type Shared = Arc<Mutex<View>>;
pub enum Command {
    Ui(Value),
    Import(PathBuf),
    Exit,
    HudUnavailable,
}
/// Keep the audio device warm during a game session, but release it offline.
/// The first manual preview opens the device on demand and failed opens are retryable.
#[derive(Default)]
struct Device {
    native: Option<NativeOutput>,
}
impl Device {
    fn ensure(&mut self) -> AudioResult<()> {
        if self.native.is_none() {
            self.native = Some(NativeOutput::open()?);
        }
        Ok(())
    }
    fn release(&mut self) {
        self.native = None;
    }
}
impl Output for Device {
    fn play(&mut self, ch: Channel, clip: Clip, repeat: bool, volume: f32) -> AudioResult<()> {
        self.ensure()?;
        self.native
            .as_mut()
            .ok_or("Audio device unavailable")?
            .play(ch, clip, repeat, volume)
    }
    fn stop(&mut self, ch: Channel) {
        if let Some(o) = self.native.as_mut() {
            o.stop(ch);
        }
    }
    fn busy(&self, ch: Channel) -> bool {
        self.native.as_ref().is_some_and(|o| o.busy(ch))
    }
    fn set_volume(&mut self, ch: Channel, volume: f32) {
        if let Some(o) = self.native.as_mut() {
            o.set_volume(ch, volume);
        }
    }
}
struct Connection {
    generation: u64,
    task: Option<tokio::task::JoinHandle<()>>,
    pending: Option<String>,
    key: Option<String>,
    paused: bool,
    needs_key: bool,
    status: &'static str,
}
impl Connection {
    fn new(data: &std::path::Path) -> Self {
        Self {
            generation: 0,
            task: None,
            pending: None,
            key: platform::read_key(data).ok().flatten(),
            paused: false,
            needs_key: false,
            status: "Offline",
        }
    }
    fn stop(&mut self, e: &mut Engine) {
        if let Some(t) = self.task.take() {
            t.abort();
        }
        self.generation = self.generation.wrapping_add(1);
        self.pending = None;
        e.disconnect();
    }
    fn start(
        &mut self,
        e: &mut Engine,
        key: String,
        save: bool,
        tx: &mpsc::Sender<(u64, NetworkEvent)>,
    ) {
        self.stop(e);
        self.paused = false;
        self.needs_key = false;
        self.status = "Connecting";
        self.pending = save.then(|| key.clone());
        self.task = Some(tokio::spawn(session::run(key, self.generation, tx.clone())));
    }
}
pub fn spawn(
    root: PathBuf,
    data: PathBuf,
    view: Shared,
    mut rx: mpsc::Receiver<Command>,
    smoke: bool,
    wake: impl Fn() + Send + 'static,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let runtime = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(v) => v,
            Err(_) => return,
        };
        runtime.block_on(async move{
            let prefs_path=data.join("rwr.json");
            let layout_path=data.join("config.json");
            let mut layout=Layout::load(&layout_path);
            let mut hud=Hud::default();
            hud.style=layout.style;
            let mut prefs=Preferences::load(&prefs_path).unwrap_or_default();
            let mut conn=if smoke {Connection{generation:0,task:None,pending:None,key:None,paused:true,needs_key:false,status:"Offline"}}else{Connection::new(&data)};
            let device=Device::default();
            let mut note="Monitoring active across all pages.".to_owned();
            let mut audio=Controller::new(Bank::new(&root,&data),device);
            audio.apply(&[rwr_x_core::engine::Event::Volume(prefs.settings.volume)],0);
            let mut engine=Engine::default();
            let mut art=ArtCache::new(&root);
            let mut log=VecDeque::<String>::new();
            let (net_tx,mut net_rx)=mpsc::channel(256);
            // Active warning cadence is unchanged; offline idle work runs four times/second.
            let mut fast=true;
            let mut next_tick=tokio::time::Instant::now();
            let mut dashboard=orbit::DashboardCache::default();
            let start=Instant::now();let mut last_ui=0;let mut last_game_check=0;let mut game_open=false;
            let mut last_signature=String::new();
            let mut log_text=String::new();
            let mut last_audio_use=0;
            loop {
                let ms=||start.elapsed().as_millis() as u64;
                tokio::select! {
                    command=rx.recv()=>{
                        // Settings, previews and disconnects are processed immediately even in idle mode.
                        next_tick=tokio::time::Instant::now();
                        last_ui=0;
                        match command{
                        Some(Command::Exit)|None=>break,
                        Some(Command::HudUnavailable)=>note="Native HUD unavailable • audio warnings remain active".into(),
                        Some(Command::Import(p))=>{note=if audio.import(&p).is_ok(){"Recorded tone pack loaded"}else{"Invalid tone pack; previous pack retained"}.into();}
                        Some(Command::Ui(msg))=>{
                            match msg.get("action").and_then(Value::as_str).unwrap_or(""){
                                "connect" if conn.task.is_none()=>{
                                    if let Some(key)=msg.get("value").and_then(Value::as_str).map(str::trim).filter(|k|platform::valid_key(k)){
                                        last_audio_use=ms();
                                        if audio.output_mut().ensure().is_err(){note="Audio unavailable • check Windows playback device".into();}
                                        conn.start(&mut engine,key.to_owned(),true,&net_tx);
                                    }else{note="Enter a valid telemetry passphrase".into();}
                                }
                                "disconnect"=>{conn.stop(&mut engine);conn.paused=true;conn.status="Offline";}
                                "forget"=>{conn.stop(&mut engine);conn.paused=true;conn.key=None;conn.status="Offline";
                                    note=if platform::forget_key(&data).is_ok(){"Saved telemetry key removed"}else{"Unable to remove telemetry key"}.into();}
                                "position"=>{
                                    if let Some(anchor)=msg.get("value").and_then(Value::as_u64).and_then(Anchor::from_index){
                                        if layout.save_anchor(&layout_path,anchor).is_err(){note="Unable to save HUD position".into();}
                                        hud.style=layout.style;
                                        hud.position_preview(layout.preview_value,ms());
                                    }
                                }
                                "monitor"|"calibrate"=>note="Capacitor OCR is available only in the legacy Python app".into(),
                                "updates"=>note="Updates are handled by the native host".into(),
                                "reset"=>{prefs.settings=Default::default(); if prefs.save(&prefs_path).is_err(){note="Unable to save settings".into();}else{note="Alert settings reset to defaults".into();}} ,
                                _=>match orbit::dispatch(&mut prefs.settings,&msg){
                                    Some(Action::SettingsChanged)=>{if prefs.save(&prefs_path).is_err(){note="Unable to save settings".into();}}
                                    Some(Action::Preview(p))=>{if audio.preview(p,ms()).is_err(){note="Audio preview unavailable".into();}}
                                    Some(Action::StopPreview)=>{audio.stop_preview();hud.clear_previews();}
                                    Some(Action::HudPreview(index))=>{hud.preview(index,ms());}
                                    _=>{}
                                }
                            }
                        }
                    }},
                    item=net_rx.recv()=>if let Some((gen,event))=item{
                        if gen!=conn.generation{continue;}
                        if !fast { next_tick=tokio::time::Instant::now(); fast=true; }
                        match event{
                            NetworkEvent::Frame(frame,received)=>{
                                if received.elapsed()>Duration::from_secs(1){continue;}
                                conn.status="Connected";
                                if !matches!(frame.missile,rwr_x_core::telemetry::Annunciator::Unknown(_)){
                                if let Some(key)=conn.pending.take(){
                                    note=match platform::save_key(&data,&key){Ok(method)=>format!("Telemetry key saved • {method}"),Err(_)=>"Connected • unable to save telemetry key".into()};
                                    conn.key=Some(key);
                                }}
                                engine.ingest(frame,prefs.settings,received.saturating_duration_since(start).as_millis() as u64);
                            }
                            NetworkEvent::Retrying=>{engine.disconnect();conn.status="Waiting for telemetry";next_tick=tokio::time::Instant::now();last_ui=0;}
                            NetworkEvent::Rejected=>{conn.stop(&mut engine);conn.needs_key=true;conn.status="Passphrase rejected";note="Enter a fresh game telemetry passphrase".into();next_tick=tokio::time::Instant::now();last_ui=0;}
                        }
                    },
                    _=tokio::time::sleep_until(next_tick)=>{
                        let tick_started=tokio::time::Instant::now();
                        let now=ms();
                        if now>=last_game_check{
                            last_game_check=now+3000;
                            let active=!smoke&&platform::game_running();
                            if active&&!game_open {
                                if audio.output_mut().ensure().is_err(){note="Audio unavailable • check Windows playback device".into();}
                            }
                            if active&&!game_open&&!conn.paused&&!conn.needs_key&&conn.task.is_none(){
                                if let Some(key)=conn.key.clone(){conn.start(&mut engine,key,false,&net_tx);}
                            }
                            if !active&&game_open{conn.stop(&mut engine);conn.paused=false;conn.status="Offline";}
                            game_open=active;
                        }
                        let (events,errors)=audio.tick(&mut engine,prefs.settings,now);
                        hud.apply(&events,now);
                        if engine.current().is_none(){hud.clear_live();}
                        let display=hud.display(now);
                        let mut changed=false;
                        if let Ok(mut v)=view.lock(){
                            changed=v.hud!=display;
                            v.hud=display;
                            v.hud_heartbeat=Some(Instant::now());
                        }
                        if !errors.is_empty() && note!="Audio playback unavailable"{note="Audio playback unavailable".into();}
                        if game_open || engine.current().is_some() || audio.preview_active() {
                            last_audio_use=now;
                        } else if now.saturating_sub(last_audio_use)>=5000 {
                            audio.output_mut().release();
                        }
                        if now>=last_ui{
                            last_ui=now+150;
                            let f=engine.current();
                            let available=view.lock().map(|v|v.hud_available).unwrap_or(false);
                            let meta=orbit::DashboardMeta{
                                settings:prefs.settings,running:conn.task.is_some(),source:audio.bank.source(),
                                note:&note,feed:if conn.task.is_some()&&f.is_none(){"Waiting for telemetry"}else{conn.status},
                                key_status:if conn.needs_key{"Passphrase rejected"}else if conn.key.is_some(){"Saved telemetry key available"}else{"No telemetry key saved"},
                                position:hud.style.anchor.label(),hud_available:available,
                            };
                            if dashboard.changed(f,meta) {
                                let selected=art.select(f.map(|f|f.ship.as_str()).unwrap_or(""));
                                let mut snap=orbit::snapshot(f,prefs.settings,meta.running,meta.source,
                                    selected.as_ref().map_or("",|a|a.name.as_str()),selected.as_ref().map_or("",|a|a.label.as_str()));
                                let signature=f.map(|f|format!("{} | {:?} | {:?} | {:?}",f.ship,f.missile,f.radar,f.ammo)).unwrap_or_else(||conn.status.into());
                                if signature!=last_signature{
                                    log.push_front(signature.clone());log.truncate(50);last_signature=signature;
                                    log_text=log.iter().cloned().collect::<Vec<_>>().join("\n");
                                }
                                snap["log"]=json!(log_text);
                                snap["feed"]=json!(meta.feed);
                                snap["note"]=json!(meta.note);
                                snap["position"]=json!(meta.position);
                                snap["hudLayoutAvailable"]=json!(meta.hud_available);
                                snap["keyStatus"]=json!(meta.key_status);
                                if let Ok(mut v)=view.lock(){v.data=Some(Arc::new(snap));v.art=selected;}
                                changed=true;
                            }
                        }
                        if changed {wake();}
                        // Keep regular timing while frames or any manual preview/overlay are live.
                        // Frames and commands wake the timer immediately if it is idle.
                        fast=engine.current().is_some() || audio.preview_active() || display.slots.iter().any(Option::is_some);
                        next_tick=(tick_started+Duration::from_millis(if fast {30}else{250})).max(tokio::time::Instant::now());
                    }
                }
            }
            conn.stop(&mut engine);audio.shutdown();
        });
    })
}
