use std::cell::RefCell;
use std::rc::Rc;

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{
    Headers, MessageEvent, Request, RequestInit, RequestMode, Response, UrlSearchParams, WebSocket,
};

use crate::types::{
    AvatarSelectResponse, AvatarsResponse, DeleteTimerResponse, PromptResponse,
    SessionSwitchResponse, SmartHomeActionResponse, SnapshotEnvelope, TimerResponse,
    TrainingToggleResponse, UiSnapshot, WakeActionResponse, WakeRecordResponse,
    WakeSamplesResponse, WsEvent,
};

const API_BASE_KEY: &str = "deckApiBase";

pub fn resolve_api_base() -> String {
    let Some(window) = web_sys::window() else {
        return String::new();
    };
    let storage = window.local_storage().ok().flatten();

    if let Ok(search) = window.location().search() {
        if let Ok(params) = UrlSearchParams::new_with_str(&search) {
            if let Some(raw) = params.get("api") {
                let trimmed = raw.trim().trim_end_matches('/').to_string();
                if trimmed.eq_ignore_ascii_case("reset") || trimmed.is_empty() {
                    if let Some(st) = &storage {
                        let _ = st.remove_item(API_BASE_KEY);
                    }
                    return String::new();
                }
                if let Some(st) = &storage {
                    let _ = st.set_item(API_BASE_KEY, &trimmed);
                }
                return trimmed;
            }
        }
    }

    if let Some(st) = storage {
        if let Ok(Some(saved)) = st.get_item(API_BASE_KEY) {
            let trimmed = saved.trim().trim_end_matches('/').to_string();
            if !trimmed.is_empty() {
                return trimmed;
            }
        }
    }

    String::new()
}

pub fn ws_url(api_base: &str) -> String {
    if !api_base.is_empty() {
        if let Some(rest) = api_base.strip_prefix("https://") {
            return format!("wss://{rest}/ws");
        }
        if let Some(rest) = api_base.strip_prefix("http://") {
            return format!("ws://{rest}/ws");
        }
        if api_base.starts_with("ws://") || api_base.starts_with("wss://") {
            return format!("{api_base}/ws");
        }
        return format!("ws://{api_base}/ws");
    }

    if let Some(window) = web_sys::window() {
        let loc = window.location();
        let proto = loc.protocol().unwrap_or_else(|_| "http:".into());
        let host = loc.host().unwrap_or_else(|_| "127.0.0.1:8930".into());
        let scheme = if proto == "https:" { "wss" } else { "ws" };
        return format!("{scheme}://{host}/ws");
    }

    "ws://127.0.0.1:8930/ws".to_string()
}

fn full_url(api_base: &str, path: &str) -> String {
    format!("{api_base}{path}")
}

async fn request_json<T: DeserializeOwned, B: Serialize>(
    method: &str,
    url: &str,
    body: Option<&B>,
) -> Result<T, String> {
    let opts = RequestInit::new();
    opts.set_method(method);
    opts.set_mode(RequestMode::Cors);

    let headers = Headers::new().map_err(|e| format!("{e:?}"))?;
    headers
        .set("Accept", "application/json")
        .map_err(|e| format!("{e:?}"))?;

    if let Some(payload) = body {
        let json_str = serde_json::to_string(payload).map_err(|e| e.to_string())?;
        headers
            .set("Content-Type", "application/json")
            .map_err(|e| format!("{e:?}"))?;
        opts.set_body(&wasm_bindgen::JsValue::from_str(&json_str));
    }

    opts.set_headers(&headers);

    let request = Request::new_with_str_and_init(url, &opts).map_err(|e| format!("{e:?}"))?;
    let window = web_sys::window().ok_or_else(|| "no window".to_string())?;
    let resp_value = JsFuture::from(window.fetch_with_request(&request))
        .await
        .map_err(|e| format!("network error: {e:?}"))?;
    let resp: Response = resp_value.dyn_into().map_err(|_| "invalid response")?;
    let status = resp.status();
    let text_js = JsFuture::from(resp.text().map_err(|e| format!("{e:?}"))?)
        .await
        .map_err(|e| format!("body read error: {e:?}"))?;
    let text = text_js.as_string().unwrap_or_default();

    if !resp.ok() {
        return Err(format!("HTTP {status}: {text}"));
    }

    serde_json::from_str::<T>(&text).map_err(|e| format!("json parse error: {e}"))
}

pub async fn get_snapshot(base: &str) -> Result<UiSnapshot, String> {
    let url = full_url(base, "/api/snapshot");
    request_json::<UiSnapshot, ()>("GET", &url, None).await
}

pub async fn post_voice_prompt(base: &str, text: &str) -> Result<PromptResponse, String> {
    let url = full_url(base, "/api/voice/prompt");
    let body = json!({ "text": text });
    request_json("POST", &url, Some(&body)).await
}

pub async fn post_voice_wake(base: &str, action: &str) -> Result<WakeActionResponse, String> {
    let url = full_url(base, "/api/voice/wake");
    let body = json!({ "action": action });
    request_json("POST", &url, Some(&body)).await
}

pub async fn create_timer(
    base: &str,
    label: &str,
    duration_secs: u64,
) -> Result<TimerResponse, String> {
    let url = full_url(base, "/api/timers");
    let body = json!({
        "label": label,
        "duration_secs": duration_secs,
    });
    request_json("POST", &url, Some(&body)).await
}

pub async fn timer_action(base: &str, id: &str, action: &str) -> Result<TimerResponse, String> {
    let url = full_url(base, &format!("/api/timers/{id}/{action}"));
    let body = json!({});
    request_json("POST", &url, Some(&body)).await
}

pub async fn delete_timer(base: &str, id: &str) -> Result<DeleteTimerResponse, String> {
    let url = full_url(base, &format!("/api/timers/{id}"));
    request_json::<DeleteTimerResponse, ()>("DELETE", &url, None).await
}

pub async fn set_brightness(base: &str, percent: u8) -> Result<SnapshotEnvelope, String> {
    let url = full_url(base, "/api/device/brightness");
    let body = json!({ "percent": percent });
    request_json("POST", &url, Some(&body)).await
}

pub async fn set_volume(
    base: &str,
    percent: u8,
    muted: Option<bool>,
) -> Result<SnapshotEnvelope, String> {
    let url = full_url(base, "/api/device/volume");
    let mut body = json!({ "percent": percent });
    if let Some(m) = muted {
        body["muted"] = json!(m);
    }
    request_json("POST", &url, Some(&body)).await
}

pub async fn set_mic_mute(base: &str, muted: bool) -> Result<SnapshotEnvelope, String> {
    let url = full_url(base, "/api/device/mic-mute");
    let body = json!({ "muted": muted });
    request_json("POST", &url, Some(&body)).await
}

pub async fn set_dnd(
    base: &str,
    enabled: Option<bool>,
    night_mode: Option<bool>,
) -> Result<SnapshotEnvelope, String> {
    let url = full_url(base, "/api/device/dnd");
    let mut body = serde_json::Map::new();
    if let Some(e) = enabled {
        body.insert("enabled".into(), json!(e));
    }
    if let Some(n) = night_mode {
        body.insert("night_mode".into(), json!(n));
    }
    let val = Value::Object(body);
    request_json("POST", &url, Some(&val)).await
}

pub async fn smarthome_action(
    base: &str,
    entity_id: &str,
    service: &str,
    data: Value,
) -> Result<SmartHomeActionResponse, String> {
    let url = full_url(base, "/api/smarthome/action");
    let body = json!({
        "entity_id": entity_id,
        "service": service,
        "data": data,
    });
    request_json("POST", &url, Some(&body)).await
}

pub async fn session_switch(base: &str, target: &str) -> Result<SessionSwitchResponse, String> {
    let url = full_url(base, "/api/session/switch");
    let body = json!({
        "target": target,
        "dry_run": false,
    });
    request_json("POST", &url, Some(&body)).await
}

pub async fn get_wake_samples(base: &str) -> Result<WakeSamplesResponse, String> {
    let url = full_url(base, "/api/wake/samples");
    request_json::<WakeSamplesResponse, ()>("GET", &url, None).await
}

pub async fn record_wake_sample(
    base: &str,
    label: &str,
    distance_m: f32,
    duration_secs: f32,
) -> Result<WakeRecordResponse, String> {
    let url = full_url(base, "/api/wake/record");
    let body = json!({
        "label": label,
        "distance_m": distance_m,
        "duration_secs": duration_secs,
    });
    request_json("POST", &url, Some(&body)).await
}

pub async fn toggle_training(base: &str, enabled: bool) -> Result<TrainingToggleResponse, String> {
    let url = full_url(base, "/api/training/toggle");
    let body = json!({ "enabled": enabled });
    request_json("POST", &url, Some(&body)).await
}

pub async fn get_avatars(base: &str) -> Result<AvatarsResponse, String> {
    let url = full_url(base, "/api/avatars");
    request_json::<AvatarsResponse, ()>("GET", &url, None).await
}

pub async fn select_avatar(base: &str, id: &str) -> Result<AvatarSelectResponse, String> {
    let url = full_url(base, "/api/avatar/select");
    let body = json!({ "id": id });
    request_json("POST", &url, Some(&body)).await
}

pub async fn set_avatar_emotion(base: &str, emotion: &str) -> Result<serde_json::Value, String> {
    let url = full_url(base, "/api/avatar/emotion");
    let body = json!({ "emotion": emotion });
    request_json("POST", &url, Some(&body)).await
}

struct WsClosures {
    _onopen: Closure<dyn FnMut()>,
    _onmessage: Closure<dyn FnMut(MessageEvent)>,
    _onerror: Closure<dyn FnMut()>,
    _onclose: Option<Closure<dyn FnMut()>>,
}

pub fn connect_ws<F, S>(api_base: String, on_event: F, on_status: S)
where
    F: Fn(WsEvent) + Clone + 'static,
    S: Fn(bool) + Clone + 'static,
{
    let url = ws_url(&api_base);
    let Ok(ws) = WebSocket::new(&url) else {
        on_status(false);
        schedule_reconnect(api_base, on_event, on_status);
        return;
    };

    let on_status_open = on_status.clone();
    let onopen = Closure::wrap(Box::new(move || {
        on_status_open(true);
    }) as Box<dyn FnMut()>);
    ws.set_onopen(Some(onopen.as_ref().unchecked_ref()));

    let on_event_msg = on_event.clone();
    let onmessage = Closure::wrap(Box::new(move |evt: MessageEvent| {
        if let Some(txt) = evt.data().as_string() {
            if let Ok(parsed) = serde_json::from_str::<WsEvent>(&txt) {
                on_event_msg(parsed);
            }
        }
    }) as Box<dyn FnMut(MessageEvent)>);
    ws.set_onmessage(Some(onmessage.as_ref().unchecked_ref()));

    let on_status_err = on_status.clone();
    let onerror = Closure::wrap(Box::new(move || {
        on_status_err(false);
    }) as Box<dyn FnMut()>);
    ws.set_onerror(Some(onerror.as_ref().unchecked_ref()));

    let closures = Rc::new(RefCell::new(Some(WsClosures {
        _onopen: onopen,
        _onmessage: onmessage,
        _onerror: onerror,
        _onclose: None,
    })));

    let ws_close = ws.clone();
    let closures_close = Rc::clone(&closures);
    let api_base_close = api_base.clone();
    let on_event_close = on_event.clone();
    let on_status_close = on_status.clone();
    let onclose = Closure::once(move || {
        ws_close.set_onopen(None);
        ws_close.set_onmessage(None);
        ws_close.set_onerror(None);
        ws_close.set_onclose(None);
        // Drop all closures (including `onclose`) on the next microtask so we
        // don't drop the currently executing `Closure` re-entrantly.
        spawn_local(async move {
            let _ = closures_close.borrow_mut().take();
        });
        on_status_close(false);
        schedule_reconnect(api_base_close, on_event_close, on_status_close);
    });
    ws.set_onclose(Some(onclose.as_ref().unchecked_ref()));
    if let Some(holder) = closures.borrow_mut().as_mut() {
        holder._onclose = Some(onclose);
    };
}

fn schedule_reconnect<F, S>(api_base: String, on_event: F, on_status: S)
where
    F: Fn(WsEvent) + Clone + 'static,
    S: Fn(bool) + Clone + 'static,
{
    let Some(window) = web_sys::window() else {
        return;
    };
    let cb = Closure::once_into_js(move || {
        spawn_local(async move {
            connect_ws(api_base, on_event, on_status);
        });
    });
    let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
        cb.unchecked_ref(),
        2000,
    );
}
