use std::io::{ErrorKind, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use eframe::egui::{self, ColorImage};
use image::imageops::FilterType;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{connect, Error as WsError, Message};

use crate::types::{
    AvatarInfo, AvatarSelectResponse, AvatarsResponse, DeleteTimerResponse, PromptResponse,
    SmartHomeActionResponse, SnapshotEnvelope, Timer, TimerResponse, UiSnapshot,
    WakeActionResponse, WsEvent,
};

#[derive(Debug)]
pub enum BackendCommand {
    FetchAvatars,
    FetchAvatarImage {
        key: String,
    },
    SendPrompt {
        text: String,
    },
    TriggerWake,
    SelectAvatar {
        id: String,
    },
    SetEmotion {
        emotion: String,
    },
    SetBrightness {
        percent: u8,
    },
    SetVolume {
        percent: u8,
        muted: Option<bool>,
    },
    SetMicMute {
        muted: bool,
    },
    SetDnd {
        enabled: Option<bool>,
        night_mode: Option<bool>,
    },
    CreateTimer {
        label: String,
        duration_secs: u64,
    },
    TimerAction {
        id: String,
        action: &'static str,
    },
    DeleteTimer {
        id: String,
    },
    SmartHomeAction {
        entity_id: String,
        service: String,
        data: Value,
    },
}

pub enum BackendEvent {
    WsConnected(bool),
    Snapshot(UiSnapshot),
    AudioTick {
        audio_rms_db: f32,
        audio_level: f32,
        assistant_state: String,
        watchdog_health: String,
        avatar_emotion: Option<String>,
    },
    HarnessDelta {
        delta: String,
    },
    HarnessDone,
    TimerRinging(Timer),
    Avatars {
        active_id: String,
        avatars: Vec<AvatarInfo>,
    },
    AvatarImage {
        key: String,
        image: ColorImage,
    },
    AvatarImageFailed {
        key: String,
    },
    PromptFinished {
        ok: bool,
        message: Option<String>,
    },
    Toast(String),
}

pub struct BackendClient {
    cmd_tx: mpsc::Sender<BackendCommand>,
    event_rx: mpsc::Receiver<BackendEvent>,
    shutdown: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl BackendClient {
    pub fn start(api_base: String, ctx: egui::Context) -> Self {
        let base = api_base.trim().trim_end_matches('/').to_string();
        let (cmd_tx, cmd_rx) = mpsc::channel::<BackendCommand>();
        let (event_tx, event_rx) = mpsc::channel::<BackendEvent>();
        let shutdown = Arc::new(AtomicBool::new(false));

        let ws_base = base.clone();
        let ws_tx = event_tx.clone();
        let ws_cmd_tx = cmd_tx.clone();
        let ws_ctx = ctx.clone();
        let ws_shutdown = Arc::clone(&shutdown);
        let ws_thread = thread::Builder::new()
            .name("deck-ws".into())
            .spawn(move || ws_loop(ws_base, ws_tx, ws_cmd_tx, ws_ctx, ws_shutdown))
            .expect("spawn ws thread");

        let http_thread = thread::Builder::new()
            .name("deck-http".into())
            .spawn(move || http_loop(base, cmd_rx, event_tx, ctx))
            .expect("spawn http thread");

        Self {
            cmd_tx,
            event_rx,
            shutdown,
            threads: vec![ws_thread, http_thread],
        }
    }

    pub fn send(&self, cmd: BackendCommand) {
        let _ = self.cmd_tx.send(cmd);
    }

    pub fn drain_events(&self) -> Vec<BackendEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.event_rx.try_recv() {
            out.push(ev);
        }
        out
    }
}

impl Drop for BackendClient {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        let _ = self.threads.drain(..).count();
    }
}

fn to_ws_url(api_base: &str) -> String {
    let trimmed = api_base.trim().trim_end_matches('/');
    if let Some(rest) = trimmed.strip_prefix("https://") {
        format!("wss://{rest}/ws")
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        format!("ws://{rest}/ws")
    } else if trimmed.starts_with("ws://") || trimmed.starts_with("wss://") {
        format!("{trimmed}/ws")
    } else {
        format!("ws://{trimmed}/ws")
    }
}

fn emit(tx: &mpsc::Sender<BackendEvent>, ctx: &egui::Context, ev: BackendEvent) {
    let _ = tx.send(ev);
    ctx.request_repaint();
}

fn ws_loop(
    api_base: String,
    tx: mpsc::Sender<BackendEvent>,
    cmd_tx: mpsc::Sender<BackendCommand>,
    ctx: egui::Context,
    shutdown: Arc<AtomicBool>,
) {
    let url = to_ws_url(&api_base);
    let mut connected_reported = false;

    while !shutdown.load(Ordering::Relaxed) {
        match connect(&url) {
            Ok((mut socket, _resp)) => {
                if let MaybeTlsStream::Plain(tcp) = socket.get_mut() {
                    let _ = tcp.set_read_timeout(Some(Duration::from_millis(400)));
                    let _ = tcp.set_write_timeout(Some(Duration::from_secs(2)));
                }
                connected_reported = true;
                emit(&tx, &ctx, BackendEvent::WsConnected(true));
                let _ = cmd_tx.send(BackendCommand::FetchAvatars);

                while !shutdown.load(Ordering::Relaxed) {
                    match socket.read() {
                        Ok(Message::Text(text)) => {
                            if let Ok(ev) = serde_json::from_str::<WsEvent>(&text) {
                                match ev {
                                    WsEvent::Snapshot { snapshot } => {
                                        emit(&tx, &ctx, BackendEvent::Snapshot(snapshot));
                                    }
                                    WsEvent::AudioTick {
                                        audio_rms_db,
                                        audio_level,
                                        assistant_state,
                                        watchdog_health,
                                        avatar_emotion,
                                    } => {
                                        emit(
                                            &tx,
                                            &ctx,
                                            BackendEvent::AudioTick {
                                                audio_rms_db,
                                                audio_level,
                                                assistant_state,
                                                watchdog_health,
                                                avatar_emotion,
                                            },
                                        );
                                    }
                                    WsEvent::HarnessDelta { delta, .. } => {
                                        emit(&tx, &ctx, BackendEvent::HarnessDelta { delta });
                                    }
                                    WsEvent::HarnessDone { .. } => {
                                        emit(&tx, &ctx, BackendEvent::HarnessDone);
                                    }
                                    WsEvent::TimerRinging { timer } => {
                                        emit(&tx, &ctx, BackendEvent::TimerRinging(timer));
                                    }
                                    WsEvent::Unknown => {}
                                }
                            }
                        }
                        Ok(Message::Ping(data)) => {
                            let _ = socket.send(Message::Pong(data));
                        }
                        Ok(Message::Close(_)) => break,
                        Ok(_) => {}
                        Err(WsError::Io(ref e))
                            if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                        {
                            continue;
                        }
                        Err(_) => break,
                    }
                }
                let _ = socket.close(None);
            }
            Err(_) => {
                if connected_reported {
                    connected_reported = false;
                    emit(&tx, &ctx, BackendEvent::WsConnected(false));
                }
            }
        }

        if connected_reported {
            connected_reported = false;
            emit(&tx, &ctx, BackendEvent::WsConnected(false));
        }

        // Sleep 2s before reconnect, waking quickly on shutdown.
        for _ in 0..20 {
            if shutdown.load(Ordering::Relaxed) {
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
}

fn make_agent(read_timeout_secs: u64) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(3))
        .timeout_read(Duration::from_secs(read_timeout_secs))
        .timeout_write(Duration::from_secs(5))
        .build()
}

fn get_json<T: DeserializeOwned>(agent: &ureq::Agent, url: &str) -> Result<T, String> {
    let resp = agent
        .get(url)
        .set("Accept", "application/json")
        .call()
        .map_err(|e| format_ureq_err(e))?;
    resp.into_json::<T>()
        .map_err(|e| format!("JSON parse error: {e}"))
}

fn post_json<T: DeserializeOwned>(
    agent: &ureq::Agent,
    url: &str,
    body: &Value,
) -> Result<T, String> {
    let resp = agent
        .post(url)
        .set("Accept", "application/json")
        .set("Content-Type", "application/json")
        .send_json(body)
        .map_err(|e| format_ureq_err(e))?;
    resp.into_json::<T>()
        .map_err(|e| format!("JSON parse error: {e}"))
}

fn delete_json<T: DeserializeOwned>(agent: &ureq::Agent, url: &str) -> Result<T, String> {
    let resp = agent
        .delete(url)
        .set("Accept", "application/json")
        .call()
        .map_err(|e| format_ureq_err(e))?;
    resp.into_json::<T>()
        .map_err(|e| format!("JSON parse error: {e}"))
}

fn format_ureq_err(err: ureq::Error) -> String {
    match err {
        ureq::Error::Status(code, resp) => {
            let body = resp.into_string().unwrap_or_default();
            if body.is_empty() {
                format!("HTTP {code}")
            } else {
                format!("HTTP {code}: {}", body.chars().take(120).collect::<String>())
            }
        }
        ureq::Error::Transport(t) => t.to_string(),
    }
}

fn http_loop(
    base: String,
    rx: mpsc::Receiver<BackendCommand>,
    tx: mpsc::Sender<BackendEvent>,
    ctx: egui::Context,
) {
    let agent = make_agent(8);

    while let Ok(cmd) = rx.recv() {
        match cmd {
            BackendCommand::FetchAvatars => {
                let url = format!("{base}/api/avatars");
                match get_json::<AvatarsResponse>(&agent, &url) {
                    Ok(resp) => emit(
                        &tx,
                        &ctx,
                        BackendEvent::Avatars {
                            active_id: resp.active_id,
                            avatars: resp.avatars,
                        },
                    ),
                    Err(e) => emit(&tx, &ctx, BackendEvent::Toast(format!("Avatars: {e}"))),
                }
            }
            BackendCommand::FetchAvatarImage { key } => {
                let url = format!("{base}/avatars/{key}");
                let tx_img = tx.clone();
                let ctx_img = ctx.clone();
                let img_agent = agent.clone();
                // Decode portraits off the command loop so UI actions stay instantaneous.
                thread::spawn(move || {
                    match fetch_and_decode_circle_image(&img_agent, &url, 512) {
                        Ok(image) => emit(&tx_img, &ctx_img, BackendEvent::AvatarImage { key, image }),
                        Err(_) => emit(&tx_img, &ctx_img, BackendEvent::AvatarImageFailed { key }),
                    }
                });
            }
            BackendCommand::SendPrompt { text } => {
                let url = format!("{base}/api/voice/prompt");
                let tx_p = tx.clone();
                let ctx_p = ctx.clone();
                thread::spawn(move || {
                    let prompt_agent = make_agent(95);
                    match post_json::<PromptResponse>(&prompt_agent, &url, &json!({ "text": text })) {
                        Ok(resp) => {
                            emit(&tx_p, &ctx_p, BackendEvent::Snapshot(resp.snapshot));
                            emit(
                                &tx_p,
                                &ctx_p,
                                BackendEvent::PromptFinished {
                                    ok: true,
                                    message: None,
                                },
                            );
                        }
                        Err(e) => {
                            emit(
                                &tx_p,
                                &ctx_p,
                                BackendEvent::PromptFinished {
                                    ok: false,
                                    message: Some(format!("Prompt error: {e}")),
                                },
                            );
                        }
                    }
                });
            }
            BackendCommand::TriggerWake => {
                let url = format!("{base}/api/voice/wake");
                match post_json::<WakeActionResponse>(&agent, &url, &json!({ "action": "trigger" })) {
                    Ok(resp) => emit(&tx, &ctx, BackendEvent::Snapshot(resp.snapshot)),
                    Err(e) => emit(&tx, &ctx, BackendEvent::Toast(format!("Wake: {e}"))),
                }
            }
            BackendCommand::SelectAvatar { id } => {
                let url = format!("{base}/api/avatar/select");
                match post_json::<AvatarSelectResponse>(&agent, &url, &json!({ "id": id })) {
                    Ok(resp) => emit(&tx, &ctx, BackendEvent::Snapshot(resp.snapshot)),
                    Err(e) => emit(&tx, &ctx, BackendEvent::Toast(format!("Avatar: {e}"))),
                }
            }
            BackendCommand::SetEmotion { emotion } => {
                let url = format!("{base}/api/avatar/emotion");
                match post_json::<SnapshotEnvelope>(&agent, &url, &json!({ "emotion": emotion })) {
                    Ok(resp) => emit(&tx, &ctx, BackendEvent::Snapshot(resp.snapshot)),
                    Err(e) => emit(&tx, &ctx, BackendEvent::Toast(format!("Emotion: {e}"))),
                }
            }
            BackendCommand::SetBrightness { percent } => {
                let url = format!("{base}/api/device/brightness");
                match post_json::<SnapshotEnvelope>(&agent, &url, &json!({ "percent": percent })) {
                    Ok(resp) => emit(&tx, &ctx, BackendEvent::Snapshot(resp.snapshot)),
                    Err(e) => emit(&tx, &ctx, BackendEvent::Toast(format!("Brightness: {e}"))),
                }
            }
            BackendCommand::SetVolume { percent, muted } => {
                let url = format!("{base}/api/device/volume");
                let mut body = json!({ "percent": percent });
                if let Some(m) = muted {
                    body["muted"] = json!(m);
                }
                match post_json::<SnapshotEnvelope>(&agent, &url, &body) {
                    Ok(resp) => emit(&tx, &ctx, BackendEvent::Snapshot(resp.snapshot)),
                    Err(e) => emit(&tx, &ctx, BackendEvent::Toast(format!("Volume: {e}"))),
                }
            }
            BackendCommand::SetMicMute { muted } => {
                let url = format!("{base}/api/device/mic-mute");
                match post_json::<SnapshotEnvelope>(&agent, &url, &json!({ "muted": muted })) {
                    Ok(resp) => emit(&tx, &ctx, BackendEvent::Snapshot(resp.snapshot)),
                    Err(e) => emit(&tx, &ctx, BackendEvent::Toast(format!("Mic mute: {e}"))),
                }
            }
            BackendCommand::SetDnd { enabled, night_mode } => {
                let url = format!("{base}/api/device/dnd");
                let mut body = serde_json::Map::new();
                if let Some(e) = enabled {
                    body.insert("enabled".into(), json!(e));
                }
                if let Some(n) = night_mode {
                    body.insert("night_mode".into(), json!(n));
                }
                match post_json::<SnapshotEnvelope>(&agent, &url, &Value::Object(body)) {
                    Ok(resp) => emit(&tx, &ctx, BackendEvent::Snapshot(resp.snapshot)),
                    Err(e) => emit(&tx, &ctx, BackendEvent::Toast(format!("DND: {e}"))),
                }
            }
            BackendCommand::CreateTimer {
                label,
                duration_secs,
            } => {
                let url = format!("{base}/api/timers");
                let body = json!({ "label": label, "duration_secs": duration_secs });
                match post_json::<TimerResponse>(&agent, &url, &body) {
                    Ok(resp) => emit(&tx, &ctx, BackendEvent::Snapshot(resp.snapshot)),
                    Err(e) => emit(&tx, &ctx, BackendEvent::Toast(format!("Timer: {e}"))),
                }
            }
            BackendCommand::TimerAction { id, action } => {
                let url = format!("{base}/api/timers/{id}/{action}");
                match post_json::<TimerResponse>(&agent, &url, &json!({})) {
                    Ok(resp) => emit(&tx, &ctx, BackendEvent::Snapshot(resp.snapshot)),
                    Err(e) => emit(&tx, &ctx, BackendEvent::Toast(format!("Timer {action}: {e}"))),
                }
            }
            BackendCommand::DeleteTimer { id } => {
                let url = format!("{base}/api/timers/{id}");
                match delete_json::<DeleteTimerResponse>(&agent, &url) {
                    Ok(resp) => emit(&tx, &ctx, BackendEvent::Snapshot(resp.snapshot)),
                    Err(e) => emit(&tx, &ctx, BackendEvent::Toast(format!("Delete timer: {e}"))),
                }
            }
            BackendCommand::SmartHomeAction {
                entity_id,
                service,
                data,
            } => {
                let url = format!("{base}/api/smarthome/action");
                let body = json!({
                    "entity_id": entity_id,
                    "service": service,
                    "data": data,
                });
                match post_json::<SmartHomeActionResponse>(&agent, &url, &body) {
                    Ok(resp) => emit(&tx, &ctx, BackendEvent::Snapshot(resp.snapshot)),
                    Err(e) => emit(&tx, &ctx, BackendEvent::Toast(format!("Home action: {e}"))),
                }
            }
        }
    }
}

fn fetch_and_decode_circle_image(
    agent: &ureq::Agent,
    url: &str,
    max_dim: u32,
) -> Result<ColorImage, String> {
    let resp = agent.get(url).call().map_err(format_ureq_err)?;
    let mut bytes = Vec::new();
    resp.into_reader()
        .take(16 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;

    let decoded = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
    let (w, h) = (decoded.width(), decoded.height());
    let side = w.min(h);
    let x = (w - side) / 2;
    let y = (h - side) / 2;
    let cropped = decoded.crop_imm(x, y, side, side);
    let sized = if side > max_dim {
        cropped.resize_exact(max_dim, max_dim, FilterType::Triangle)
    } else {
        cropped
    };

    let mut rgba = sized.to_rgba8();
    let s = rgba.width() as f32;
    let half = s * 0.5;
    let radius = half - 1.0;
    for (px, py, pixel) in rgba.enumerate_pixels_mut() {
        let dx = px as f32 + 0.5 - half;
        let dy = py as f32 + 0.5 - half;
        let dist = (dx * dx + dy * dy).sqrt();
        if dist >= radius + 1.0 {
            pixel.0[3] = 0;
        } else if dist > radius - 1.0 {
            let t = ((radius + 1.0 - dist) * 0.5).clamp(0.0, 1.0);
            pixel.0[3] = ((pixel.0[3] as f32) * t).round() as u8;
        }
    }

    let size = [rgba.width() as usize, rgba.height() as usize];
    Ok(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}
