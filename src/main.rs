mod api;
mod avatar;
mod types;

use js_sys::Date;
use leptos::prelude::*;
use serde_json::json;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;

use crate::avatar::AvatarStage;
use crate::types::{SmartEntity, Timer, TimerStatus, UiSnapshot, WakeSamplesResponse, WsEvent};

const THEME_MODE_KEY: &str = "deckThemeMode";
const EMOTION_PREVIEWS: [&str; 8] = [
    "neutral",
    "happy",
    "curious",
    "surprised",
    "sad",
    "thinking",
    "working",
    "excited",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum ThemeMode {
    Auto,
    Night,
    Day,
}

impl ThemeMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Night => "night",
            Self::Day => "day",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Night => "Night",
            Self::Day => "Day",
        }
    }

    fn from_saved(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "night" | "dark" => Self::Night,
            "day" | "light" => Self::Day,
            _ => Self::Auto,
        }
    }
}

fn load_theme_mode() -> ThemeMode {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item(THEME_MODE_KEY).ok().flatten())
        .map(|v| ThemeMode::from_saved(&v))
        .unwrap_or(ThemeMode::Auto)
}

fn save_theme_mode(mode: ThemeMode) {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = storage.set_item(THEME_MODE_KEY, mode.as_str());
    }
}

fn resolve_theme(mode: ThemeMode, suggested: Option<&str>) -> &'static str {
    match mode {
        ThemeMode::Day => "day",
        ThemeMode::Night => "night",
        ThemeMode::Auto => {
            if let Some(raw) = suggested {
                match raw.trim().to_ascii_lowercase().as_str() {
                    "day" | "light" => return "day",
                    "night" | "dark" => return "night",
                    _ => {}
                }
            }
            let hour = Date::new_0().get_hours();
            if (6..18).contains(&hour) {
                "day"
            } else {
                "night"
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Ambient,
    Home,
    Timers,
    Assistant,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DomainFilter {
    All,
    Light,
    Switch,
    Climate,
    Vacuum,
    MediaPlayer,
    Script,
}

impl DomainFilter {
    fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Light => "Lights",
            Self::Switch => "Switches",
            Self::Climate => "Climate",
            Self::Vacuum => "Vacuum",
            Self::MediaPlayer => "Media",
            Self::Script => "Scripts",
        }
    }

    fn matches(self, domain: &str) -> bool {
        match self {
            Self::All => true,
            Self::Light => domain == "light",
            Self::Switch => domain == "switch",
            Self::Climate => domain == "climate",
            Self::Vacuum => domain == "vacuum",
            Self::MediaPlayer => domain == "media_player",
            Self::Script => domain == "script",
        }
    }
}

fn format_clock() -> (String, String) {
    let now = Date::new_0();
    let hours = now.get_hours();
    let minutes = now.get_minutes();
    let time_str = format!("{hours:02}:{minutes:02}");

    let weekdays = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let dow = weekdays
        .get(now.get_day() as usize)
        .copied()
        .unwrap_or("");
    let mon = months
        .get(now.get_month() as usize)
        .copied()
        .unwrap_or("");
    let day = now.get_date();
    let date_str = format!("{dow}, {mon} {day}");
    (time_str, date_str)
}

fn format_duration(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

fn format_uptime(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}h {m}m")
    } else if m > 0 {
        format!("{m}m {s}s")
    } else {
        format!("{s}s")
    }
}

fn compute_mic_pct(level: f32, rms_db: f32) -> f32 {
    let norm = if level.is_finite() && level > 0.0 {
        level.clamp(0.0, 1.0)
    } else if rms_db.is_finite() {
        ((rms_db + 60.0) / 60.0).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (norm * 100.0).clamp(2.0, 100.0)
}

fn timer_status_label(status: &TimerStatus) -> &'static str {
    match status {
        TimerStatus::Running => "Running",
        TimerStatus::Paused => "Paused",
        TimerStatus::Ringing => "Ringing",
        TimerStatus::Dismissed => "Dismissed",
        TimerStatus::Unknown => "Unknown",
    }
}

fn entity_service(entity: &SmartEntity) -> (&'static str, serde_json::Value) {
    match entity.domain.as_str() {
        "script" => ("turn_on", json!({})),
        "media_player" => {
            if entity.state.eq_ignore_ascii_case("playing") {
                ("media_pause", json!({}))
            } else {
                ("media_play", json!({}))
            }
        }
        "vacuum" => {
            if entity.state.eq_ignore_ascii_case("cleaning") {
                ("return_to_base", json!({}))
            } else {
                ("start", json!({}))
            }
        }
        _ => {
            if entity.is_active() {
                ("turn_off", json!({}))
            } else {
                ("turn_on", json!({}))
            }
        }
    }
}

fn show_toast(toast: WriteSignal<Option<String>>, msg: String) {
    toast.set(Some(msg.clone()));
    if let Some(window) = web_sys::window() {
        let cb = Closure::once_into_js(move || {
            toast.update(|cur| {
                if cur.as_deref() == Some(msg.as_str()) {
                    *cur = None;
                }
            });
        });
        let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
            cb.unchecked_ref(),
            3200,
        );
    }
}

#[component]
fn App() -> impl IntoView {
    let api_base = StoredValue::new(api::resolve_api_base());
    let (active_tab, set_active_tab) = signal(Tab::Ambient);
    let (snapshot, set_snapshot) = signal(UiSnapshot::default());
    let (ws_connected, set_ws_connected) = signal(false);
    let (streaming_reply, set_streaming_reply) = signal(String::new());
    let (ringing_banner, set_ringing_banner) = signal(Option::<Timer>::None);
    let (toast, set_toast) = signal(Option::<String>::None);
    let (clock, set_clock) = signal(format_clock());
    let (wake_samples, set_wake_samples) = signal(WakeSamplesResponse::default());
    let (wake_busy, set_wake_busy) = signal(false);
    let (training_busy, set_training_busy) = signal(false);
    let (avatars, set_avatars) = signal(avatar::builtin_avatars());
    let (active_avatar_id, set_active_avatar_id) =
        signal(avatar::load_saved_avatar_id().unwrap_or_else(|| "orb".to_string()));
    let (avatar_busy, set_avatar_busy) = signal(false);
    let (theme_mode, set_theme_mode) = signal(load_theme_mode());

    // Home view state
    let (domain_filter, set_domain_filter) = signal(DomainFilter::All);
    let (home_page, set_home_page) = signal(0usize);

    // Timers view state
    let (custom_label, set_custom_label) = signal(String::new());
    let (custom_minutes, set_custom_minutes) = signal("5".to_string());

    // Assistant view state
    let (prompt_input, set_prompt_input) = signal(String::new());
    let (prompt_busy, set_prompt_busy) = signal(false);

    let resolved_theme = Memo::new(move |_| {
        // Depend on clock so Auto mode updates when the hour crosses 06:00 or 18:00.
        let _ = clock.get();
        let snap = snapshot.get();
        resolve_theme(theme_mode.get(), snap.suggested_theme.as_deref())
    });

    let night_mode = Memo::new(move |_| snapshot.get().device.night_mode);

    // Apply night-mode class and data-theme on <body>
    Effect::new(move |_| {
        let night = night_mode.get();
        let theme = resolved_theme.get();
        if let Some(body) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.body())
        {
            let cl = body.class_list();
            if night {
                let _ = cl.add_1("night-mode");
            } else {
                let _ = cl.remove_1("night-mode");
            }
            let _ = body.set_attribute("data-theme", theme);
        }
    });

    // Startup: clock tick, initial REST snapshot, wake samples, WebSocket stream
    Effect::new(move |_| {
        // 1s clock interval
        if let Some(window) = web_sys::window() {
            let cb = Closure::wrap(Box::new(move || {
                set_clock.set(format_clock());
            }) as Box<dyn FnMut()>);
            let _ = window.set_interval_with_callback_and_timeout_and_arguments_0(
                cb.as_ref().unchecked_ref(),
                1000,
            );
            cb.forget();
        }

        let base = api_base.get_value();

        // Initial snapshot
        let base_snap = base.clone();
        spawn_local(async move {
            match api::get_snapshot(&base_snap).await {
                Ok(snap) => {
                    if !snap.active_avatar.is_empty()
                        && active_avatar_id.get_untracked() != snap.active_avatar
                    {
                        avatar::save_avatar_id(&snap.active_avatar);
                        set_active_avatar_id.set(snap.active_avatar.clone());
                    }
                    let ring = snap
                        .timers
                        .iter()
                        .find(|t| t.status == TimerStatus::Ringing)
                        .cloned();
                    set_ringing_banner.set(ring);
                    set_snapshot.set(snap);
                }
                Err(e) => show_toast(set_toast, format!("Snapshot failed: {e}")),
            }
        });

        // Initial avatars list (falls back silently to built-ins if endpoint isn't available yet)
        let base_avatars = base.clone();
        spawn_local(async move {
            if let Ok(resp) = api::get_avatars(&base_avatars).await {
                if !resp.avatars.is_empty() {
                    set_avatars.set(resp.avatars);
                }
                if !resp.active_id.is_empty()
                    && active_avatar_id.get_untracked() != resp.active_id
                {
                    avatar::save_avatar_id(&resp.active_id);
                    set_active_avatar_id.set(resp.active_id);
                }
            }
        });

        // Initial wake samples
        let base_wake = base.clone();
        spawn_local(async move {
            if let Ok(samples) = api::get_wake_samples(&base_wake).await {
                set_wake_samples.set(samples);
            }
        });

        // WebSocket live updates
        let base_ws = base.clone();
        api::connect_ws(
            base_ws,
            move |evt| match evt {
                WsEvent::Snapshot { snapshot: snap } => {
                    if !snap.active_avatar.is_empty()
                        && active_avatar_id.get_untracked() != snap.active_avatar
                    {
                        avatar::save_avatar_id(&snap.active_avatar);
                        set_active_avatar_id.set(snap.active_avatar.clone());
                    }
                    let ring = snap
                        .timers
                        .iter()
                        .find(|t| t.status == TimerStatus::Ringing)
                        .cloned();
                    set_ringing_banner.set(ring);
                    set_snapshot.set(snap);
                }
                WsEvent::AudioTick {
                    audio_rms_db,
                    audio_level,
                    assistant_state,
                    watchdog_health,
                    avatar_emotion,
                } => {
                    set_snapshot.update(|s| {
                        s.audio_rms_db = audio_rms_db;
                        s.audio_level = audio_level;
                        if !assistant_state.is_empty() {
                            s.assistant_state = assistant_state;
                        }
                        if !watchdog_health.is_empty() {
                            s.watchdog_health = watchdog_health;
                        }
                        if let Some(em) = avatar_emotion {
                            if !em.is_empty() {
                                s.avatar_emotion = em;
                            }
                        }
                    });
                }
                WsEvent::HarnessDelta { delta, .. } => {
                    set_streaming_reply.update(|buf| buf.push_str(&delta));
                }
                WsEvent::HarnessDone { .. } => {
                    set_streaming_reply.set(String::new());
                }
                WsEvent::TimerRinging { timer } => {
                    set_ringing_banner.set(Some(timer));
                }
                WsEvent::Unknown => {}
            },
            move |connected| {
                set_ws_connected.set(connected);
            },
        );
    });

    // Actions
    let trigger_wake = move |_| {
        let base = api_base.get_value();
        spawn_local(async move {
            match api::post_voice_wake(&base, "toggle").await {
                Ok(resp) => set_snapshot.set(resp.snapshot),
                Err(e) => show_toast(set_toast, format!("Wake error: {e}")),
            }
        });
    };

    let dismiss_timer = move |id: String| {
        let base = api_base.get_value();
        spawn_local(async move {
            match api::timer_action(&base, &id, "dismiss").await {
                Ok(resp) => {
                    set_ringing_banner.set(
                        resp.snapshot
                            .timers
                            .iter()
                            .find(|t| t.status == TimerStatus::Ringing)
                            .cloned(),
                    );
                    set_snapshot.set(resp.snapshot);
                }
                Err(e) => show_toast(set_toast, format!("Dismiss error: {e}")),
            }
        });
    };

    let create_timer_secs = move |label: String, duration_secs: u64| {
        let base = api_base.get_value();
        spawn_local(async move {
            match api::create_timer(&base, &label, duration_secs).await {
                Ok(resp) => {
                    show_toast(set_toast, format!("Started {label}"));
                    set_snapshot.set(resp.snapshot);
                }
                Err(e) => show_toast(set_toast, format!("Timer error: {e}")),
            }
        });
    };

    let run_timer_action = move |id: String, action: &'static str| {
        let base = api_base.get_value();
        spawn_local(async move {
            match api::timer_action(&base, &id, action).await {
                Ok(resp) => {
                    set_ringing_banner.set(
                        resp.snapshot
                            .timers
                            .iter()
                            .find(|t| t.status == TimerStatus::Ringing)
                            .cloned(),
                    );
                    set_snapshot.set(resp.snapshot);
                }
                Err(e) => show_toast(set_toast, format!("Timer error: {e}")),
            }
        });
    };

    let remove_timer = move |id: String| {
        let base = api_base.get_value();
        spawn_local(async move {
            match api::delete_timer(&base, &id).await {
                Ok(resp) => set_snapshot.set(resp.snapshot),
                Err(e) => show_toast(set_toast, format!("Delete error: {e}")),
            }
        });
    };

    let send_prompt = move || {
        let text = prompt_input.get().trim().to_string();
        if text.is_empty() || prompt_busy.get() {
            return;
        }
        set_prompt_input.set(String::new());
        set_prompt_busy.set(true);
        set_streaming_reply.set(String::new());
        let base = api_base.get_value();
        spawn_local(async move {
            match api::post_voice_prompt(&base, &text).await {
                Ok(resp) => {
                    set_snapshot.set(resp.snapshot);
                    set_streaming_reply.set(String::new());
                }
                Err(e) => show_toast(set_toast, format!("Prompt error: {e}")),
            }
            set_prompt_busy.set(false);
        });
    };

    let record_sample = move |label: &'static str| {
        if wake_busy.get() {
            return;
        }
        set_wake_busy.set(true);
        let base = api_base.get_value();
        spawn_local(async move {
            match api::record_wake_sample(&base, label, 1.0, 3.0).await {
                Ok(resp) => {
                    if resp.ok {
                        show_toast(
                            set_toast,
                            format!(
                                "Saved {label} sample ({} wake / {} neg)",
                                resp.wake_count, resp.neg_count
                            ),
                        );
                        set_wake_samples.update(|w| {
                            w.wake_count = resp.wake_count;
                            w.neg_count = resp.neg_count;
                            w.total = resp.total;
                        });
                    } else {
                        show_toast(
                            set_toast,
                            resp.error
                                .unwrap_or_else(|| "Wake record failed".to_string()),
                        );
                    }
                }
                Err(e) => show_toast(set_toast, format!("Record error: {e}")),
            }
            set_wake_busy.set(false);
        });
    };

    let toggle_training_mode = move |_| {
        if training_busy.get() {
            return;
        }
        let current = snapshot.get().training;
        if !current.available {
            return;
        }
        let target = !current.enabled;
        set_training_busy.set(true);
        let base = api_base.get_value();
        spawn_local(async move {
            match api::toggle_training(&base, target).await {
                Ok(resp) => {
                    let msg = if resp.training.enabled {
                        "Training Mode started"
                    } else {
                        "Training Mode stopped"
                    };
                    set_snapshot.set(resp.snapshot);
                    show_toast(set_toast, msg.to_string());
                }
                Err(e) => show_toast(set_toast, format!("Training error: {e}")),
            }
            set_training_busy.set(false);
        });
    };

    let switch_session = move |target: &'static str| {
        let base = api_base.get_value();
        spawn_local(async move {
            match api::session_switch(&base, target).await {
                Ok(resp) => show_toast(
                    set_toast,
                    if resp.message.is_empty() {
                        format!("Switching to {target}…")
                    } else {
                        resp.message
                    },
                ),
                Err(e) => show_toast(set_toast, format!("Session error: {e}")),
            }
        });
    };

    let choose_avatar = move |id: String| {
        if avatar_busy.get() {
            return;
        }
        avatar::save_avatar_id(&id);
        set_active_avatar_id.set(id.clone());
        set_snapshot.update(|s| s.active_avatar = id.clone());
        set_avatar_busy.set(true);
        let base = api_base.get_value();
        spawn_local(async move {
            match api::select_avatar(&base, &id).await {
                Ok(resp) => {
                    let chosen = if resp.active_id.is_empty() {
                        id.clone()
                    } else {
                        resp.active_id
                    };
                    avatar::save_avatar_id(&chosen);
                    set_active_avatar_id.set(chosen);
                    set_snapshot.set(resp.snapshot);
                }
                Err(e) => {
                    show_toast(set_toast, format!("Avatar saved locally ({e})"));
                }
            }
            set_avatar_busy.set(false);
        });
    };

    let choose_emotion = move |emotion: &'static str| {
        set_snapshot.update(|s| s.avatar_emotion = emotion.to_string());
        let base = api_base.get_value();
        spawn_local(async move {
            if let Err(e) = api::set_avatar_emotion(&base, emotion).await {
                show_toast(set_toast, format!("Emotion preview local ({e})"));
            }
        });
    };

    let assistant_state_sig = Signal::derive(move || snapshot.get().assistant_state);
    let avatar_emotion_sig = Signal::derive(move || snapshot.get().avatar_emotion);
    let audio_level_sig = Signal::derive(move || snapshot.get().audio_level);
    let audio_rms_db_sig = Signal::derive(move || snapshot.get().audio_rms_db);

    // Derived values
    let mic_pct = move || {
        let s = snapshot.get();
        compute_mic_pct(s.audio_level, s.audio_rms_db)
    };

    let active_timer_count = move || {
        snapshot
            .get()
            .timers
            .iter()
            .filter(|t| t.status == TimerStatus::Running || t.status == TimerStatus::Ringing)
            .count()
    };

    let weather_entity = move || {
        snapshot
            .get()
            .entities
            .into_iter()
            .find(|e| e.domain == "weather")
    };

    let state_class = move || {
        let st = snapshot.get().assistant_state.to_ascii_lowercase();
        format!("pill-badge {st}")
    };

    let state_label = move || {
        let st = snapshot.get().assistant_state;
        if st.is_empty() {
            "idle".to_string()
        } else {
            st
        }
    };

    let filtered_entities = move || {
        let filter = domain_filter.get();
        snapshot
            .get()
            .entities
            .into_iter()
            .filter(|e| filter.matches(&e.domain))
            .collect::<Vec<_>>()
    };

    view! {
        <div class="app" data-theme=move || resolved_theme.get()>
            <main class="main">
                {move || match active_tab.get() {
                    Tab::Ambient => view! {
                        <section class="ambient-shell">
                            <div class="ambient-clock-zone">
                                <div class="ambient-hero-row">
                                    <div class="ambient-hero-text">
                                        <div class="hero-clock">{move || clock.get().0}</div>
                                        <div class="hero-date">{move || clock.get().1}</div>
                                    </div>
                                    <AvatarStage
                                        avatars=avatars.into()
                                        active_id=active_avatar_id.into()
                                        assistant_state=assistant_state_sig
                                        emotion=avatar_emotion_sig
                                        audio_level=audio_level_sig
                                        audio_rms_db=audio_rms_db_sig
                                        api_base=api_base.get_value()
                                    />
                                </div>
                                <div class="ambient-mic-box">
                                    <div class="ambient-mic-label">
                                        <span>"Mic Level"</span>
                                        <span>{move || format!("{:.0} dB", snapshot.get().audio_rms_db)}</span>
                                    </div>
                                    <div class="rms-bar">
                                        <span
                                            class="rms-fill"
                                            style=move || format!("width: {:.1}%;", mic_pct())
                                        ></span>
                                    </div>
                                </div>
                            </div>

                            <div class="ambient-right-zone">
                                <div class="ambient-stat-row">
                                    <span class="ambient-stat-label">"Assistant"</span>
                                    <div class="ambient-badges">
                                        {move || snapshot.get().training.enabled.then(|| view! {
                                            <span class="rec-pill">
                                                <span class="rec-dot"></span>
                                                "REC"
                                            </span>
                                        })}
                                        <span class=state_class>{state_label}</span>
                                    </div>
                                </div>

                                {move || match weather_entity() {
                                    Some(w) => {
                                        let temp = w
                                            .temperature_display()
                                            .unwrap_or_else(|| "—".to_string());
                                        let cond = w.state.clone();
                                        let name = w.name.clone();
                                        view! {
                                            <div class="card weather-hero">
                                                <div class="weather-temp">{temp}</div>
                                                <div class="weather-cond">{cond}</div>
                                                <div class="weather-sub">{name}</div>
                                            </div>
                                        }.into_any()
                                    }
                                    None => view! {
                                        <div class="card weather-hero">
                                            <div class="weather-cond">"Assistant"</div>
                                            <div class="weather-sub">
                                                {move || format!(
                                                    "{} entities · {}",
                                                    snapshot.get().entities.len(),
                                                    if snapshot.get().ha_connected { "HA connected" } else { "Demo mode" }
                                                )}
                                            </div>
                                        </div>
                                    }.into_any(),
                                }}

                                <div
                                    class=move || {
                                        if ringing_banner.get().is_some() {
                                            "ambient-stat-row ringing"
                                        } else {
                                            "ambient-stat-row"
                                        }
                                    }
                                    on:click=move |_| set_active_tab.set(Tab::Timers)
                                >
                                    <span class="ambient-stat-label">"Active Timers"</span>
                                    <span class="ambient-stat-value">{active_timer_count}</span>
                                </div>

                                <button class="primary wake-hero-btn" on:click=trigger_wake>
                                    {move || {
                                        if snapshot.get().assistant_state == "listening" {
                                            "Listening… Tap to Stop"
                                        } else {
                                            "Wake Assistant"
                                        }
                                    }}
                                </button>
                            </div>
                        </section>
                    }.into_any(),

                    Tab::Home => {
                        const PAGE_SIZE: usize = 6;
                        view! {
                            <section class="home-shell">
                                <div class="home-bar">
                                    <div class="sub-tabs">
                                        {[
                                            DomainFilter::All,
                                            DomainFilter::Light,
                                            DomainFilter::Switch,
                                            DomainFilter::Climate,
                                            DomainFilter::Vacuum,
                                            DomainFilter::MediaPlayer,
                                            DomainFilter::Script,
                                        ]
                                        .into_iter()
                                        .map(|f| {
                                            view! {
                                                <button
                                                    class=move || {
                                                        if domain_filter.get() == f {
                                                            "sub-tab active"
                                                        } else {
                                                            "sub-tab"
                                                        }
                                                    }
                                                    on:click=move |_| {
                                                        set_domain_filter.set(f);
                                                        set_home_page.set(0);
                                                    }
                                                >
                                                    {f.label()}
                                                </button>
                                            }
                                        })
                                        .collect_view()}
                                    </div>

                                    <div class="pager-bar">
                                        <button
                                            on:click=move |_| {
                                                set_home_page.update(|p| *p = p.saturating_sub(1));
                                            }
                                            disabled=move || home_page.get() == 0
                                        >
                                            "Prev"
                                        </button>
                                        <span class="page-label">
                                            {move || {
                                                let total = filtered_entities().len();
                                                let pages = total.div_ceil(PAGE_SIZE).max(1);
                                                let p = home_page.get().min(pages - 1);
                                                format!("{} / {}", p + 1, pages)
                                            }}
                                        </span>
                                        <button
                                            on:click=move |_| {
                                                let total = filtered_entities().len();
                                                let pages = total.div_ceil(PAGE_SIZE).max(1);
                                                set_home_page.update(|p| {
                                                    if *p + 1 < pages {
                                                        *p += 1;
                                                    }
                                                });
                                            }
                                            disabled=move || {
                                                let total = filtered_entities().len();
                                                let pages = total.div_ceil(PAGE_SIZE).max(1);
                                                home_page.get() + 1 >= pages
                                            }
                                        >
                                            "Next"
                                        </button>
                                    </div>
                                </div>

                                <div class="tile-grid">
                                    {move || {
                                        let list = filtered_entities();
                                        if list.is_empty() {
                                            return view! {
                                                <div class="empty-state">"No smart home entities in this filter."</div>
                                            }.into_any();
                                        }
                                        let pages = list.len().div_ceil(PAGE_SIZE).max(1);
                                        let page = home_page.get().min(pages - 1);
                                        let slice = list
                                            .into_iter()
                                            .skip(page * PAGE_SIZE)
                                            .take(PAGE_SIZE)
                                            .collect::<Vec<_>>();

                                        slice
                                            .into_iter()
                                            .map(|entity| {
                                                let is_on = entity.is_active();
                                                let subtitle = if entity.room.is_empty() {
                                                    entity.domain.clone()
                                                } else {
                                                    entity.room.clone()
                                                };
                                                let state_text = if let Some(b) = entity.brightness_pct() {
                                                    format!("{} · {b}%", entity.state)
                                                } else if let Some(t) = entity.temperature_display() {
                                                    format!("{} · {t}", entity.state)
                                                } else {
                                                    entity.state.clone()
                                                };
                                                let eid = entity.entity_id.clone();
                                                let (svc, data) = entity_service(&entity);
                                                view! {
                                                    <button
                                                        class=if is_on { "big-tile is-on" } else { "big-tile" }
                                                        on:click=move |_| {
                                                            let base = api_base.get_value();
                                                            let eid = eid.clone();
                                                            let data = data.clone();
                                                            spawn_local(async move {
                                                                match api::smarthome_action(&base, &eid, svc, data).await {
                                                                    Ok(resp) => set_snapshot.set(resp.snapshot),
                                                                    Err(e) => show_toast(set_toast, format!("Action error: {e}")),
                                                                }
                                                            });
                                                        }
                                                    >
                                                        <div class="tile-top">
                                                            <div>
                                                                <div class="tile-name">{entity.name}</div>
                                                                <div class="tile-room">{subtitle}</div>
                                                            </div>
                                                            <span class="tile-domain">{entity.domain}</span>
                                                        </div>
                                                        <div class="tile-bottom">
                                                            <span class="tile-state-pill">{state_text}</span>
                                                        </div>
                                                    </button>
                                                }
                                            })
                                            .collect_view()
                                            .into_any()
                                    }}
                                </div>
                            </section>
                        }.into_any()
                    }

                    Tab::Timers => view! {
                        <section class="timers-shell">
                            <div class="card presets-card">
                                <h2 class="card-heading">"Quick Timers"</h2>
                                <div class="preset-grid">
                                    <button class="preset-btn" on:click=move |_| create_timer_secs("1 min".into(), 60)>"+1m"</button>
                                    <button class="preset-btn" on:click=move |_| create_timer_secs("5 min".into(), 300)>"+5m"</button>
                                    <button class="preset-btn" on:click=move |_| create_timer_secs("10 min".into(), 600)>"+10m"</button>
                                    <button class="preset-btn" on:click=move |_| create_timer_secs("15 min".into(), 900)>"+15m"</button>
                                    <button class="preset-btn wide" on:click=move |_| create_timer_secs("30 min".into(), 1800)>"+30m"</button>
                                </div>

                                <div class="custom-timer-form">
                                    <div class="custom-timer-row">
                                        <input
                                            class="input"
                                            type="text"
                                            placeholder="Label (e.g. Pasta)"
                                            prop:value=move || custom_label.get()
                                            on:input=move |ev| set_custom_label.set(event_target_value(&ev))
                                        />
                                        <input
                                            class="input"
                                            type="number"
                                            min="1"
                                            max="600"
                                            placeholder="Min"
                                            prop:value=move || custom_minutes.get()
                                            on:input=move |ev| set_custom_minutes.set(event_target_value(&ev))
                                        />
                                    </div>
                                    <button
                                        class="primary"
                                        on:click=move |_| {
                                            let mins = custom_minutes.get().trim().parse::<u64>().unwrap_or(5).max(1);
                                            let raw_label = custom_label.get();
                                            let label = if raw_label.trim().is_empty() {
                                                format!("{mins} min timer")
                                            } else {
                                                raw_label.trim().to_string()
                                            };
                                            set_custom_label.set(String::new());
                                            create_timer_secs(label, mins * 60);
                                        }
                                    >
                                        "Start Custom Timer"
                                    </button>
                                </div>
                            </div>

                            <div class="card active-timers-card">
                                <h2 class="card-heading">"Active Timers"</h2>
                                <div class="timer-list">
                                    {move || {
                                        let timers = snapshot.get().timers;
                                        if timers.is_empty() {
                                            return view! {
                                                <div class="empty-state">"No active timers. Tap a preset to start one."</div>
                                            }.into_any();
                                        }
                                        timers
                                            .into_iter()
                                            .map(|t| {
                                                let id_toggle = t.id.clone();
                                                let id_dismiss = t.id.clone();
                                                let id_del = t.id.clone();
                                                let is_ringing = t.status == TimerStatus::Ringing;
                                                let is_paused = t.status == TimerStatus::Paused;
                                                view! {
                                                    <div class=if is_ringing { "timer-card ringing" } else { "timer-card" }>
                                                        <div class="timer-card-head">
                                                            <span class="timer-label">{t.label}</span>
                                                            <span class="timer-status">{timer_status_label(&t.status)}</span>
                                                        </div>
                                                        <div class="timer-digits">{format_duration(t.remaining_secs)}</div>
                                                        <div class="timer-btns">
                                                            {if is_ringing {
                                                                view! {
                                                                    <button
                                                                        class="primary"
                                                                        on:click=move |_| run_timer_action(id_dismiss.clone(), "dismiss")
                                                                    >
                                                                        "Dismiss"
                                                                    </button>
                                                                }.into_any()
                                                            } else if is_paused {
                                                                view! {
                                                                    <button
                                                                        class="primary"
                                                                        on:click=move |_| run_timer_action(id_toggle.clone(), "resume")
                                                                    >
                                                                        "Resume"
                                                                    </button>
                                                                }.into_any()
                                                            } else {
                                                                view! {
                                                                    <button
                                                                        on:click=move |_| run_timer_action(id_toggle.clone(), "pause")
                                                                    >
                                                                        "Pause"
                                                                    </button>
                                                                }.into_any()
                                                            }}
                                                            <button
                                                                class="danger"
                                                                on:click=move |_| remove_timer(id_del.clone())
                                                            >
                                                                "Delete"
                                                            </button>
                                                        </div>
                                                    </div>
                                                }
                                            })
                                            .collect_view()
                                            .into_any()
                                    }}
                                </div>
                            </div>
                        </section>
                    }.into_any(),

                    Tab::Assistant => view! {
                        <section class="assistant-shell">
                            <div class="card chat-card">
                                <div class="chat-header">
                                    <h2 class="card-heading">"Conversation"</h2>
                                    <span class=state_class>{state_label}</span>
                                </div>

                                <div class="turns-list">
                                    {move || {
                                        let turns = snapshot.get().conversation;
                                        let stream = streaming_reply.get();
                                        if turns.is_empty() && stream.is_empty() {
                                            return view! {
                                                <div class="empty-state">"Ask Hermes anything or tap Wake to speak."</div>
                                            }.into_any();
                                        }
                                        view! {
                                            <>
                                                {turns
                                                    .into_iter()
                                                    .map(|turn| {
                                                        let is_user = turn.role.eq_ignore_ascii_case("user");
                                                        let cls = if is_user { "turn-bubble user" } else { "turn-bubble assistant" };
                                                        let role_txt = if is_user { "You" } else { "Hermes" };
                                                        view! {
                                                            <div class=cls>
                                                                <div class="turn-role">{role_txt}</div>
                                                                <div>{turn.text}</div>
                                                            </div>
                                                        }
                                                    })
                                                    .collect_view()}
                                                {(!stream.is_empty()).then(|| view! {
                                                    <div class="turn-bubble assistant streaming">
                                                        <div class="turn-role">"Hermes (streaming…)"</div>
                                                        <div>{stream}</div>
                                                    </div>
                                                })}
                                            </>
                                        }.into_any()
                                    }}
                                </div>

                                <div class="prompt-row">
                                    <input
                                        class="input"
                                        type="text"
                                        placeholder="Type a message or command…"
                                        prop:value=move || prompt_input.get()
                                        on:input=move |ev| set_prompt_input.set(event_target_value(&ev))
                                        on:keydown=move |ev| {
                                            if ev.key() == "Enter" {
                                                send_prompt();
                                            }
                                        }
                                    />
                                    <button
                                        class="primary"
                                        disabled=move || prompt_busy.get()
                                        on:click=move |_| send_prompt()
                                    >
                                        {move || if prompt_busy.get() { "Sending…" } else { "Send" }}
                                    </button>
                                </div>
                            </div>

                            <div class="side-stack">
                                <div class="card mic-card">
                                    <div class="assistant-avatar-row">
                                        <AvatarStage
                                            avatars=avatars.into()
                                            active_id=active_avatar_id.into()
                                            assistant_state=assistant_state_sig
                                            emotion=avatar_emotion_sig
                                            audio_level=audio_level_sig
                                            audio_rms_db=audio_rms_db_sig
                                            api_base=api_base.get_value()
                                            compact=true
                                        />
                                        <div class="assistant-avatar-controls">
                                            <button class="primary wake-hero-btn" on:click=trigger_wake>
                                                {move || {
                                                    if snapshot.get().assistant_state == "listening" {
                                                        "Stop Listening"
                                                    } else {
                                                        "Wake Assistant"
                                                    }
                                                }}
                                            </button>
                                            <div class="ambient-mic-label">
                                                <span>"Live Mic Meter"</span>
                                                <span>{move || format!("{:.0} dB", snapshot.get().audio_rms_db)}</span>
                                            </div>
                                            <div class="rms-bar">
                                                <span
                                                    class="rms-fill"
                                                    style=move || format!("width: {:.1}%;", mic_pct())
                                                ></span>
                                            </div>
                                        </div>
                                    </div>
                                </div>

                                <div class="card wake-studio-card">
                                    <h2 class="card-heading">"Wake Word Studio"</h2>
                                    <div class="wake-counts">
                                        <div class="wake-stat">
                                            <div class="wake-stat-num">{move || wake_samples.get().wake_count}</div>
                                            <div class="wake-stat-label">"Wake"</div>
                                        </div>
                                        <div class="wake-stat">
                                            <div class="wake-stat-num">{move || wake_samples.get().neg_count}</div>
                                            <div class="wake-stat-label">"Noise"</div>
                                        </div>
                                        <div class="wake-stat">
                                            <div class="wake-stat-num">{move || wake_samples.get().total}</div>
                                            <div class="wake-stat-label">"Total"</div>
                                        </div>
                                    </div>
                                    <div class="wake-btn-row">
                                        <button
                                            class="primary"
                                            disabled=move || wake_busy.get()
                                            on:click=move |_| record_sample("wake")
                                        >
                                            {move || if wake_busy.get() { "Recording…" } else { "Record Wake" }}
                                        </button>
                                        <button
                                            disabled=move || wake_busy.get()
                                            on:click=move |_| record_sample("neg")
                                        >
                                            "Record Noise"
                                        </button>
                                    </div>
                                    <div class="training-row">
                                        <div class="training-head">
                                            <div class="training-title-wrap">
                                                <span class="training-title">"Training Mode"</span>
                                                {move || {
                                                    let t = snapshot.get().training;
                                                    if !t.available {
                                                        view! { <span class="pill-badge training-badge off">"Not configured"</span> }.into_any()
                                                    } else if t.enabled {
                                                        view! {
                                                            <span class="rec-pill">
                                                                <span class="rec-dot"></span>
                                                                "REC"
                                                            </span>
                                                        }.into_any()
                                                    } else {
                                                        view! { <span class="pill-badge training-badge off">"OFF"</span> }.into_any()
                                                    }
                                                }}
                                            </div>
                                            <span class="training-meta">
                                                {move || {
                                                    let t = snapshot.get().training;
                                                    format!("{} clips • {:.1} MB", t.clips_count, t.disk_mb)
                                                }}
                                            </span>
                                        </div>
                                        <button
                                            class=move || {
                                                let t = snapshot.get().training;
                                                if t.enabled { "danger training-toggle-btn" } else { "on-state training-toggle-btn" }
                                            }
                                            disabled=move || !snapshot.get().training.available || training_busy.get()
                                            on:click=toggle_training_mode
                                        >
                                            {move || {
                                                if training_busy.get() {
                                                    "Updating…"
                                                } else if snapshot.get().training.enabled {
                                                    "Stop Training"
                                                } else {
                                                    "Start Training"
                                                }
                                            }}
                                        </button>
                                    </div>
                                </div>
                                <div class="emotion-preview-row">
                                    <span class="emotion-preview-label">"Emotion Preview"</span>
                                    <div class="emotion-pills">
                                        {EMOTION_PREVIEWS
                                            .into_iter()
                                            .map(|em| {
                                                view! {
                                                    <button
                                                        class=move || {
                                                            let cur = snapshot.get().avatar_emotion;
                                                            let cur_norm = if cur.is_empty() { "neutral" } else { cur.as_str() };
                                                            if cur_norm.eq_ignore_ascii_case(em) {
                                                                "emotion-pill active"
                                                            } else {
                                                                "emotion-pill"
                                                            }
                                                        }
                                                        on:click=move |_| choose_emotion(em)
                                                    >
                                                        {em}
                                                    </button>
                                                }
                                            })
                                            .collect_view()}
                                    </div>
                                </div>
                            </div>
                        </section>
                    }.into_any(),

                    Tab::Settings => view! {
                        <section class="settings-shell">
                            <div class="card settings-card">
                                <h2 class="card-heading">"Device Controls"</h2>

                                <div class="slider-block">
                                    <div class="ctrl-row">
                                        <span>"Brightness"</span>
                                        <span>{move || format!("{}%", snapshot.get().device.brightness_pct)}</span>
                                    </div>
                                    <input
                                        class="big-slider"
                                        type="range"
                                        min="0"
                                        max="100"
                                        prop:value=move || snapshot.get().device.brightness_pct.to_string()
                                        on:input=move |ev| {
                                            if let Ok(pct) = event_target_value(&ev).parse::<u8>() {
                                                set_snapshot.update(|s| s.device.brightness_pct = pct);
                                            }
                                        }
                                        on:change=move |ev| {
                                            if let Ok(pct) = event_target_value(&ev).parse::<u8>() {
                                                let base = api_base.get_value();
                                                spawn_local(async move {
                                                    if let Ok(env) = api::set_brightness(&base, pct).await {
                                                        set_snapshot.set(env.snapshot);
                                                    }
                                                });
                                            }
                                        }
                                    />
                                </div>

                                <div class="slider-block">
                                    <div class="ctrl-row">
                                        <span>"Volume"</span>
                                        <span>{move || format!("{}%", snapshot.get().device.volume_pct)}</span>
                                    </div>
                                    <input
                                        class="big-slider"
                                        type="range"
                                        min="0"
                                        max="100"
                                        prop:value=move || snapshot.get().device.volume_pct.to_string()
                                        on:input=move |ev| {
                                            if let Ok(pct) = event_target_value(&ev).parse::<u8>() {
                                                set_snapshot.update(|s| s.device.volume_pct = pct);
                                            }
                                        }
                                        on:change=move |ev| {
                                            if let Ok(pct) = event_target_value(&ev).parse::<u8>() {
                                                let base = api_base.get_value();
                                                spawn_local(async move {
                                                    if let Ok(env) = api::set_volume(&base, pct, None).await {
                                                        set_snapshot.set(env.snapshot);
                                                    }
                                                });
                                            }
                                        }
                                    />
                                </div>

                                <div class="toggle-grid">
                                    <button
                                        class=move || if snapshot.get().device.mic_muted { "danger" } else { "" }
                                        on:click=move |_| {
                                            let next = !snapshot.get().device.mic_muted;
                                            let base = api_base.get_value();
                                            spawn_local(async move {
                                                match api::set_mic_mute(&base, next).await {
                                                    Ok(env) => set_snapshot.set(env.snapshot),
                                                    Err(e) => show_toast(set_toast, format!("Mic error: {e}")),
                                                }
                                            });
                                        }
                                    >
                                        {move || if snapshot.get().device.mic_muted { "Mic Muted" } else { "Mic On" }}
                                    </button>
                                    <button
                                        class=move || if snapshot.get().device.dnd { "on-state" } else { "" }
                                        on:click=move |_| {
                                            let next = !snapshot.get().device.dnd;
                                            let base = api_base.get_value();
                                            spawn_local(async move {
                                                match api::set_dnd(&base, Some(next), None).await {
                                                    Ok(env) => set_snapshot.set(env.snapshot),
                                                    Err(e) => show_toast(set_toast, format!("DND error: {e}")),
                                                }
                                            });
                                        }
                                    >
                                        {move || if snapshot.get().device.dnd { "DND On" } else { "DND Off" }}
                                    </button>
                                    <button
                                        class=move || if snapshot.get().device.night_mode { "active" } else { "" }
                                        on:click=move |_| {
                                            let next = !snapshot.get().device.night_mode;
                                            let base = api_base.get_value();
                                            spawn_local(async move {
                                                match api::set_dnd(&base, None, Some(next)).await {
                                                    Ok(env) => set_snapshot.set(env.snapshot),
                                                    Err(e) => show_toast(set_toast, format!("Dim error: {e}")),
                                                }
                                            });
                                        }
                                    >
                                        {move || if snapshot.get().device.night_mode { "Dim On" } else { "Dim Off" }}
                                    </button>
                                </div>
                                <div class="theme-block">
                                    <div class="ctrl-row">
                                        <span>"Theme"</span>
                                        <span class="theme-resolved-label">
                                            {move || if resolved_theme.get() == "day" { "Day" } else { "Night" }}
                                        </span>
                                    </div>
                                    <div class="toggle-grid">
                                        {[ThemeMode::Auto, ThemeMode::Night, ThemeMode::Day]
                                            .into_iter()
                                            .map(|mode| {
                                                view! {
                                                    <button
                                                        class=move || if theme_mode.get() == mode { "active" } else { "" }
                                                        on:click=move |_| {
                                                            save_theme_mode(mode);
                                                            set_theme_mode.set(mode);
                                                        }
                                                    >
                                                        {mode.label()}
                                                    </button>
                                                }
                                            })
                                            .collect_view()}
                                    </div>
                                </div>
                            </div>

                            <div class="card settings-card">
                                <h2 class="card-heading">"System & Home Assistant"</h2>

                                <div class="status-kv">
                                    <span class="status-k">"Home Assistant"</span>
                                    <span class="status-v">
                                        {move || if snapshot.get().ha_connected { "Connected" } else { "Demo Mode" }}
                                    </span>
                                </div>
                                <div class="status-kv">
                                    <span class="status-k">"Entities"</span>
                                    <span class="status-v">{move || snapshot.get().entities.len()}</span>
                                </div>
                                <div class="status-kv">
                                    <span class="status-k">"Watchdog"</span>
                                    <span class="status-v">{move || snapshot.get().watchdog_health}</span>
                                </div>
                                <div class="status-kv">
                                    <span class="status-k">"Daemon Uptime"</span>
                                    <span class="status-v">{move || format_uptime(snapshot.get().uptime_secs)}</span>
                                </div>
                                {move || snapshot.get().ambient_lux.map(|lux| view! {
                                    <div class="status-kv">
                                        <span class="status-k">"Ambient Light"</span>
                                        <span class="status-v">{format!("{lux:.0} lx")}</span>
                                    </div>
                                })}

                                <div class="exit-grid">
                                    <button class="primary" on:click=move |_| switch_session("gamescope")>
                                        "Game Mode"
                                    </button>
                                    <button on:click=move |_| switch_session("plasma")>
                                        "Desktop"
                                    </button>
                                </div>
                            </div>

                            <div class="card settings-card avatar-picker-card">
                                <div class="avatar-picker-head">
                                    <h2 class="card-heading">"Avatar"</h2>
                                    <span class="avatar-picker-sub">
                                        {move || {
                                            let cur = active_avatar_id.get();
                                            let name = avatars
                                                .get()
                                                .into_iter()
                                                .find(|a| a.id == cur)
                                                .map(|a| a.name)
                                                .unwrap_or(cur);
                                            format!("Active: {name}")
                                        }}
                                    </span>
                                </div>
                                <div class="avatar-picker-grid">
                                    {move || {
                                        let list = avatars.get();
                                        let cur_id = active_avatar_id.get();
                                        list.into_iter()
                                            .map(|av| {
                                                let is_active = av.id == cur_id;
                                                let id_click = av.id.clone();
                                                let kind_label = if av.kind.is_empty() {
                                                    "orb".to_string()
                                                } else {
                                                    av.kind.clone()
                                                };
                                                let tag_label = if av.builtin {
                                                    format!("{kind_label} · built-in")
                                                } else {
                                                    kind_label
                                                };
                                                view! {
                                                    <button
                                                        class=if is_active {
                                                            "avatar-choice active"
                                                        } else {
                                                            "avatar-choice"
                                                        }
                                                        disabled=move || avatar_busy.get()
                                                        on:click=move |_| choose_avatar(id_click.clone())
                                                    >
                                                        <div class="avatar-choice-top">
                                                            <span class="avatar-choice-name">{av.name}</span>
                                                            <span class="avatar-choice-kind">{tag_label}</span>
                                                        </div>
                                                        {(!av.description.is_empty()).then(|| view! {
                                                            <span class="avatar-choice-desc">{av.description}</span>
                                                        })}
                                                    </button>
                                                }
                                            })
                                            .collect_view()
                                    }}
                                </div>
                                <div class="emotion-preview-row">
                                    <span class="emotion-preview-label">"Emotion Preview"</span>
                                    <div class="emotion-pills">
                                        {EMOTION_PREVIEWS
                                            .into_iter()
                                            .map(|em| {
                                                view! {
                                                    <button
                                                        class=move || {
                                                            let cur = snapshot.get().avatar_emotion;
                                                            let cur_norm = if cur.is_empty() { "neutral" } else { cur.as_str() };
                                                            if cur_norm.eq_ignore_ascii_case(em) {
                                                                "emotion-pill active"
                                                            } else {
                                                                "emotion-pill"
                                                            }
                                                        }
                                                        on:click=move |_| choose_emotion(em)
                                                    >
                                                        {em}
                                                    </button>
                                                }
                                            })
                                            .collect_view()}
                                    </div>
                                </div>
                            </div>
                        </section>
                    }.into_any(),
                }}
            </main>

            <nav class="bottom-nav">
                <div class="conn-pill">
                    <span class=move || if ws_connected.get() { "dot" } else { "dot err" }></span>
                    <span>{move || if ws_connected.get() { "Live" } else { "Reconnecting" }}</span>
                </div>

                <div class="nav-tabs">
                    <button
                        class=move || if active_tab.get() == Tab::Ambient { "tab-btn active" } else { "tab-btn" }
                        on:click=move |_| set_active_tab.set(Tab::Ambient)
                    >
                        "Ambient"
                    </button>
                    <button
                        class=move || if active_tab.get() == Tab::Home { "tab-btn active" } else { "tab-btn" }
                        on:click=move |_| set_active_tab.set(Tab::Home)
                    >
                        "Home"
                    </button>
                    <button
                        class=move || if active_tab.get() == Tab::Timers { "tab-btn active" } else { "tab-btn" }
                        on:click=move |_| set_active_tab.set(Tab::Timers)
                    >
                        "Timers"
                    </button>
                    <button
                        class=move || if active_tab.get() == Tab::Assistant { "tab-btn active" } else { "tab-btn" }
                        on:click=move |_| set_active_tab.set(Tab::Assistant)
                    >
                        "Assistant"
                    </button>
                    <button
                        class=move || if active_tab.get() == Tab::Settings { "tab-btn active" } else { "tab-btn" }
                        on:click=move |_| set_active_tab.set(Tab::Settings)
                    >
                        "Settings"
                    </button>
                </div>

                <div class="conn-pill">
                    <div class="rms-bar compact">
                        <span
                            class="rms-fill"
                            style=move || format!("width: {:.1}%;", mic_pct())
                        ></span>
                    </div>
                </div>
            </nav>

            {move || ringing_banner.get().map(|timer| {
                let id = timer.id.clone();
                view! {
                    <div class="ring-banner">
                        <div class="ring-banner-title">{format!("Timer Done: {}", timer.label)}</div>
                        <button class="ring-banner-btn" on:click=move |_| dismiss_timer(id.clone())>
                            "Dismiss"
                        </button>
                    </div>
                }
            })}

            {move || toast.get().map(|msg| view! {
                <div class="toast">{msg}</div>
            })}
        </div>
    }
}

fn main() {
    leptos::mount::mount_to_body(|| view! { <App /> });
}
