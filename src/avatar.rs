use leptos::prelude::*;
use serde_json::json;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};

use crate::types::{AvatarInfo, AvatarLayers};

const AVATAR_ID_KEY: &str = "deckActiveAvatar";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AvatarState {
    Idle,
    Listening,
    Speaking,
    Working,
    Error,
}

impl AvatarState {
    pub fn from_assistant_state(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "listening" => Self::Listening,
            "speaking" => Self::Speaking,
            "processing" | "working" => Self::Working,
            "error" => Self::Error,
            _ => Self::Idle,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Listening => "listening",
            Self::Speaking => "speaking",
            Self::Working => "working",
            Self::Error => "error",
        }
    }
}

pub fn builtin_avatars() -> Vec<AvatarInfo> {
    vec![
        AvatarInfo {
            id: "orb".to_string(),
            name: "Orb".to_string(),
            kind: "orb".to_string(),
            builtin: true,
            entry: None,
            fps_cap: 30,
            description: "Glowing audio-reactive orb with emotion tinting".to_string(),
            layers: None,
        },
        AvatarInfo {
            id: "face".to_string(),
            name: "Face".to_string(),
            kind: "face".to_string(),
            builtin: true,
            entry: None,
            fps_cap: 30,
            description: "Expressive vector face with blinking and lip-sync".to_string(),
            layers: None,
        },
    ]
}

pub fn load_saved_avatar_id() -> Option<String> {
    let storage = web_sys::window()?.local_storage().ok()??;
    let val = storage.get_item(AVATAR_ID_KEY).ok()??;
    let trimmed = val.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

pub fn save_avatar_id(id: &str) {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = storage.set_item(AVATAR_ID_KEY, id);
    }
}

fn normalize_emotion(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "happy" => "happy",
        "curious" => "curious",
        "working" => "working",
        "sad" => "sad",
        "surprised" => "surprised",
        "thinking" => "thinking",
        "excited" => "excited",
        _ => "neutral",
    }
}

fn normalize_audio_level(level: f32, rms_db: f32) -> f32 {
    if level.is_finite() && level > 0.0 {
        level.clamp(0.0, 1.0)
    } else if rms_db.is_finite() {
        ((rms_db + 60.0) / 60.0).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn resolve_layer_file<'a>(
    layers: &'a AvatarLayers,
    state: AvatarState,
    emotion: &str,
) -> Option<&'a str> {
    if emotion != "neutral" {
        if let Some(em_file) = layers.emotions.get(emotion).map(String::as_str) {
            if !em_file.is_empty() {
                return Some(em_file);
            }
        }
    }

    match state {
        AvatarState::Listening => layers
            .listening
            .as_deref()
            .filter(|s| !s.is_empty())
            .or_else(|| layers.idle.as_deref().filter(|s| !s.is_empty())),
        AvatarState::Speaking => layers
            .speaking
            .as_deref()
            .filter(|s| !s.is_empty())
            .or_else(|| layers.listening.as_deref().filter(|s| !s.is_empty()))
            .or_else(|| layers.idle.as_deref().filter(|s| !s.is_empty())),
        AvatarState::Working => layers
            .working
            .as_deref()
            .filter(|s| !s.is_empty())
            .or_else(|| layers.idle.as_deref().filter(|s| !s.is_empty())),
        AvatarState::Idle | AvatarState::Error => layers
            .idle
            .as_deref()
            .filter(|s| !s.is_empty())
            .or_else(|| layers.listening.as_deref().filter(|s| !s.is_empty()))
            .or_else(|| layers.speaking.as_deref().filter(|s| !s.is_empty()))
            .or_else(|| layers.working.as_deref().filter(|s| !s.is_empty())),
    }
}

fn avatar_asset_url(api_base: &str, id: &str, file: &str) -> String {
    let base = api_base.trim_end_matches('/');
    let rel = file.trim_start_matches('/');
    format!("{base}/avatars/{id}/{rel}")
}

fn mouth_path_for(emotion: &str, state: AvatarState, level: f32) -> String {
    let open = if state == AvatarState::Speaking {
        (level * 18.0).clamp(2.0, 18.0)
    } else if state == AvatarState::Listening {
        3.0
    } else {
        0.0
    };

    if state == AvatarState::Speaking && open > 4.5 {
        let ry = (open * 0.62).clamp(3.0, 11.5);
        let rx = match emotion {
            "surprised" => 10.5,
            "happy" | "excited" => 18.0,
            "sad" => 11.0,
            _ => 14.5 + open * 0.18,
        };
        let cy = 114.0 + ry * 0.25;
        return format!(
            "M {:.1} {:.1} A {:.1} {:.1} 0 1 0 {:.1} {:.1} A {:.1} {:.1} 0 1 0 {:.1} {:.1} Z",
            90.0 - rx,
            cy,
            rx,
            ry,
            90.0 + rx,
            cy,
            rx,
            ry,
            90.0 - rx,
            cy
        );
    }

    match emotion {
        "happy" => "M 67 110 Q 90 128 113 110".to_string(),
        "excited" => "M 64 108 Q 90 132 116 108".to_string(),
        "sad" => "M 69 120 Q 90 106 111 120".to_string(),
        "surprised" => "M 82 114 A 8 9 0 1 0 98 114 A 8 9 0 1 0 82 114 Z".to_string(),
        "curious" => "M 74 114 Q 90 112 108 109".to_string(),
        "thinking" | "working" => "M 76 114 Q 88 115 104 112".to_string(),
        _ => match state {
            AvatarState::Listening => "M 76 113 Q 90 119 104 113".to_string(),
            AvatarState::Error => "M 72 119 Q 90 109 108 119".to_string(),
            _ => "M 72 113 Q 90 118 108 113".to_string(),
        },
    }
}

fn brow_paths_for(emotion: &str, state: AvatarState) -> (&'static str, &'static str) {
    match emotion {
        "happy" | "excited" => ("M 50 61 Q 63 55 76 60", "M 104 60 Q 117 55 130 61"),
        "sad" => ("M 50 67 Q 63 62 76 59", "M 104 59 Q 117 62 130 67"),
        "curious" => ("M 50 64 Q 63 60 76 62", "M 104 58 Q 117 51 130 57"),
        "surprised" => ("M 49 56 Q 63 48 77 55", "M 103 55 Q 117 48 131 56"),
        "thinking" | "working" => ("M 51 63 Q 63 63 76 60", "M 104 60 Q 117 55 130 60"),
        _ => match state {
            AvatarState::Listening => ("M 50 60 Q 63 54 76 59", "M 104 59 Q 117 54 130 60"),
            AvatarState::Working => ("M 51 63 Q 63 63 76 60", "M 104 60 Q 117 55 130 60"),
            AvatarState::Error => ("M 50 60 Q 63 65 76 68", "M 104 68 Q 117 65 130 60"),
            _ => ("M 51 64 Q 63 60 76 63", "M 104 63 Q 117 60 130 64"),
        },
    }
}

#[component]
fn OrbAvatar(
    state: Signal<AvatarState>,
    emotion: Signal<&'static str>,
    level: Signal<f32>,
) -> impl IntoView {
    let orb_style = move || {
        let lvl = level.get();
        let st = state.get();
        let scale = match st {
            AvatarState::Speaking => 1.0 + lvl * 0.24,
            AvatarState::Listening => 1.04 + lvl * 0.14,
            _ => 1.0 + lvl * 0.06,
        };
        let glow = match st {
            AvatarState::Speaking => 24.0 + lvl * 34.0,
            AvatarState::Listening => 22.0 + lvl * 20.0,
            _ => 18.0 + lvl * 12.0,
        };
        format!(
            "--orb-scale: {scale:.3}; --orb-glow: {glow:.1}px; --audio-lvl: {lvl:.3};"
        )
    };

    view! {
        <div
            class=move || format!("avatar-orb state-{} emotion-{}", state.get().as_str(), emotion.get())
            style=orb_style
            aria-label="Assistant orb avatar"
        >
            <div class="avatar-orb-ring"></div>
            <div class="avatar-orb-orbit">
                <span class="avatar-orb-sat"></span>
            </div>
            <div class="avatar-orb-core">
                <div class="avatar-orb-shine"></div>
            </div>
        </div>
    }
}

#[component]
fn FaceAvatar(
    state: Signal<AvatarState>,
    emotion: Signal<&'static str>,
    level: Signal<f32>,
) -> impl IntoView {
    let is_filled_mouth = move || {
        let st = state.get();
        let em = emotion.get();
        let lvl = level.get();
        em == "surprised" || (st == AvatarState::Speaking && (lvl * 18.0).clamp(2.0, 18.0) > 4.5)
    };

    let eye_rx = move || match emotion.get() {
        "surprised" => 10.0,
        "excited" => 9.5,
        _ => 8.5,
    };

    let eye_ry = move || match (state.get(), emotion.get()) {
        (_, "surprised") => 12.5,
        (AvatarState::Listening, _) => 11.5,
        (_, "happy") => 8.5,
        (_, "sad") => 8.0,
        _ => 10.5,
    };

    let show_blush = move || matches!(emotion.get(), "happy" | "excited");
    let show_working_dots = move || state.get() == AvatarState::Working;

    view! {
        <div
            class=move || format!("avatar-face state-{} emotion-{}", state.get().as_str(), emotion.get())
            style=move || format!("--audio-lvl: {:.3};", level.get())
            aria-label="Assistant face avatar"
        >
            <svg viewBox="0 0 180 180" class="avatar-face-svg" xmlns="http://www.w3.org/2000/svg">
                <circle class="face-halo" cx="90" cy="90" r="82" />
                <circle class="face-head" cx="90" cy="90" r="68" />
                <ellipse class="face-highlight" cx="68" cy="52" rx="22" ry="11" />

                <g class="face-brows">
                    <path class="face-brow" d=move || brow_paths_for(emotion.get(), state.get()).0 />
                    <path class="face-brow" d=move || brow_paths_for(emotion.get(), state.get()).1 />
                </g>

                <g class="face-eyes">
                    <g class="face-eye-group">
                        <ellipse class="face-eye" cx="63" cy="84" rx=eye_rx ry=eye_ry />
                        <circle class="face-eye-spark" cx="66" cy="80" r="2.8" />
                    </g>
                    <g class="face-eye-group">
                        <ellipse class="face-eye" cx="117" cy="84" rx=eye_rx ry=eye_ry />
                        <circle class="face-eye-spark" cx="120" cy="80" r="2.8" />
                    </g>
                </g>

                {move || show_blush().then(|| view! {
                    <g class="face-blush">
                        <ellipse cx="47" cy="100" rx="9" ry="5.5" />
                        <ellipse cx="133" cy="100" rx="9" ry="5.5" />
                    </g>
                })}

                <path
                    class=move || if is_filled_mouth() { "face-mouth filled" } else { "face-mouth" }
                    d=move || mouth_path_for(emotion.get(), state.get(), level.get())
                />

                {move || show_working_dots().then(|| view! {
                    <g class="face-thinking-dots">
                        <circle class="think-dot d1" cx="136" cy="40" r="4" />
                        <circle class="think-dot d2" cx="149" cy="34" r="5" />
                        <circle class="think-dot d3" cx="163" cy="28" r="6" />
                    </g>
                })}
            </svg>
        </div>
    }
}

fn clear_timeout_handle(handle: StoredValue<Option<i32>>) {
    if let Some(id) = handle.try_get_value().flatten() {
        if let Some(window) = web_sys::window() {
            window.clear_timeout_with_handle(id);
        }
        handle.try_set_value(None);
    }
}

#[component]
fn ImageLayersAvatar(
    info: AvatarInfo,
    api_base: String,
    state: Signal<AvatarState>,
    emotion: Signal<&'static str>,
    level: Signal<f32>,
) -> impl IntoView {
    let layers = info.layers.clone();
    let id = info.id.clone();

    let target_src = Signal::derive(move || {
        let l = layers.as_ref()?;
        let file = resolve_layer_file(l, state.get(), emotion.get())?;
        Some(avatar_asset_url(&api_base, &id, file))
    });

    let has_layers = Memo::new(move |_| target_src.get().is_some());

    let (slot_a, set_slot_a) = signal(Option::<String>::None);
    let (slot_b, set_slot_b) = signal(Option::<String>::None);
    let (show_a, set_show_a) = signal(true);

    let flip_timer = StoredValue::new(Option::<i32>::None);
    let pending_gen = StoredValue::new(0u32);
    let pending_show_a = StoredValue::new(Option::<bool>::None);

    on_cleanup(move || {
        clear_timeout_handle(flip_timer);
    });

    let schedule_flip = move |target_show_a: bool, gen: u32| {
        clear_timeout_handle(flip_timer);
        if let Some(window) = web_sys::window() {
            let cb = Closure::once_into_js(move || {
                flip_timer.try_set_value(None);
                if pending_gen.try_get_value() == Some(gen) {
                    let _ = set_show_a.try_set(target_show_a);
                    pending_show_a.try_set_value(None);
                }
            });
            if let Ok(handle) = window.set_timeout_with_callback_and_timeout_and_arguments_0(
                cb.unchecked_ref(),
                16,
            ) {
                flip_timer.try_set_value(Some(handle));
            }
        } else if pending_gen.try_get_value() == Some(gen) {
            let _ = set_show_a.try_set(target_show_a);
            pending_show_a.try_set_value(None);
        }
    };

    Effect::new(move |_| {
        let Some(next) = target_src.get() else {
            return;
        };
        if slot_a.get_untracked().is_none() && slot_b.get_untracked().is_none() {
            set_slot_a.set(Some(next));
            set_show_a.set(true);
            return;
        }
        if show_a.get_untracked() {
            if slot_a.get_untracked().as_deref() != Some(next.as_str()) {
                let gen = pending_gen.get_value().wrapping_add(1);
                pending_gen.set_value(gen);
                pending_show_a.set_value(Some(false));
                clear_timeout_handle(flip_timer);
                if slot_b.get_untracked().as_deref() == Some(next.as_str()) {
                    schedule_flip(false, gen);
                } else {
                    set_slot_b.set(Some(next));
                }
            } else {
                pending_gen.set_value(pending_gen.get_value().wrapping_add(1));
                pending_show_a.set_value(None);
                clear_timeout_handle(flip_timer);
            }
        } else if slot_b.get_untracked().as_deref() != Some(next.as_str()) {
            let gen = pending_gen.get_value().wrapping_add(1);
            pending_gen.set_value(gen);
            pending_show_a.set_value(Some(true));
            clear_timeout_handle(flip_timer);
            if slot_a.get_untracked().as_deref() == Some(next.as_str()) {
                schedule_flip(true, gen);
            } else {
                set_slot_a.set(Some(next));
            }
        } else {
            pending_gen.set_value(pending_gen.get_value().wrapping_add(1));
            pending_show_a.set_value(None);
            clear_timeout_handle(flip_timer);
        }
    });

    let alt_name = info.name.clone();

    view! {
        {move || {
            if !has_layers.get() {
                view! {
                    <OrbAvatar state=state emotion=emotion level=level />
                }.into_any()
            } else {
                let alt_a = alt_name.clone();
                let alt_b = alt_name.clone();
                view! {
                    <div
                        class=move || format!("avatar-layers state-{} emotion-{}", state.get().as_str(), emotion.get())
                        style=move || format!("--audio-lvl: {:.3};", level.get())
                    >
                        <img
                            class=move || if show_a.get() && slot_a.get().is_some() { "avatar-layer-img is-visible" } else { "avatar-layer-img" }
                            src=move || slot_a.get()
                            alt=alt_a
                            draggable="false"
                            on:load=move |_| {
                                if pending_show_a.try_get_value().flatten() == Some(true) {
                                    if let Some(gen) = pending_gen.try_get_value() {
                                        schedule_flip(true, gen);
                                    }
                                }
                            }
                        />
                        <img
                            class=move || if !show_a.get() && slot_b.get().is_some() { "avatar-layer-img is-visible" } else { "avatar-layer-img" }
                            src=move || slot_b.get()
                            alt=alt_b
                            draggable="false"
                            on:load=move |_| {
                                if pending_show_a.try_get_value().flatten() == Some(false) {
                                    if let Some(gen) = pending_gen.try_get_value() {
                                        schedule_flip(false, gen);
                                    }
                                }
                            }
                        />
                    </div>
                }.into_any()
            }
        }}
    }
}

#[component]
fn IframeAvatar(
    info: AvatarInfo,
    api_base: String,
    state: Signal<AvatarState>,
    emotion: Signal<&'static str>,
    level: Signal<f32>,
    rms_db: Signal<f32>,
) -> impl IntoView {
    let Some(entry) = info.entry.clone().filter(|s| !s.trim().is_empty()) else {
        return view! {
            <OrbAvatar state=state emotion=emotion level=level />
        }
        .into_any();
    };

    let src = avatar_asset_url(&api_base, &info.id, &entry);
    let fps_cap = if info.fps_cap == 0 { 30 } else { info.fps_cap };
    let iframe_ref: NodeRef<leptos::html::Iframe> = NodeRef::new();

    let post_state = move |st: AvatarState, em: &str, lvl: f32, db: f32| {
        let Some(iframe) = iframe_ref.get_untracked() else {
            return;
        };
        let Some(win) = iframe.content_window() else {
            return;
        };
        let payload = json!({
            "source": "deck-assistant",
            "type": "avatar_state",
            "state": st.as_str(),
            "emotion": em,
            "audio_level": lvl,
            "audio_rms_db": db,
            "fps_cap": fps_cap,
        });
        if let Ok(js_msg) = js_sys::JSON::parse(&payload.to_string()) {
            let _ = win.post_message(&js_msg, "*");
        } else {
            let _ = win.post_message(&JsValue::from_str(&payload.to_string()), "*");
        }
    };

    Effect::new(move |_| {
        let st = state.get();
        let em = emotion.get();
        let lvl = level.get();
        let db = rms_db.get();
        post_state(st, em, lvl, db);
    });

    view! {
        <div class=move || format!("avatar-iframe-wrap state-{} emotion-{}", state.get().as_str(), emotion.get())>
            <iframe
                node_ref=iframe_ref
                class="avatar-iframe"
                src=src
                title=info.name.clone()
                sandbox="allow-scripts"
                on:load=move |_| {
                    post_state(
                        state.get_untracked(),
                        emotion.get_untracked(),
                        level.get_untracked(),
                        rms_db.get_untracked(),
                    );
                }
            ></iframe>
        </div>
    }
    .into_any()
}

#[component]
pub fn AvatarStage(
    avatars: Signal<Vec<AvatarInfo>>,
    active_id: Signal<String>,
    assistant_state: Signal<String>,
    emotion: Signal<String>,
    audio_level: Signal<f32>,
    audio_rms_db: Signal<f32>,
    api_base: String,
    #[prop(optional)] compact: bool,
) -> impl IntoView {
    let state = Signal::derive(move || AvatarState::from_assistant_state(&assistant_state.get()));
    let norm_emotion = Signal::derive(move || normalize_emotion(&emotion.get()));
    let norm_level = Signal::derive(move || normalize_audio_level(audio_level.get(), audio_rms_db.get()));

    let active_info = Memo::new(move |_| {
        let id = active_id.get();
        avatars
            .get()
            .into_iter()
            .find(|a| a.id == id)
            .unwrap_or_else(|| builtin_avatars().into_iter().next().unwrap())
    });

    let prev_state = StoredValue::new(state.get_untracked());
    let seal_gen = StoredValue::new(0u32);
    let seal_timer = StoredValue::new(Option::<i32>::None);
    let (show_seal, set_show_seal) = signal(false);

    on_cleanup(move || {
        clear_timeout_handle(seal_timer);
    });

    Effect::new(move |_| {
        let next = state.get();
        let prev = prev_state.get_value();
        prev_state.set_value(next);

        if prev == AvatarState::Working
            && matches!(next, AvatarState::Idle | AvatarState::Speaking)
        {
            let gen = seal_gen.get_value().wrapping_add(1);
            seal_gen.set_value(gen);
            set_show_seal.set(true);
            clear_timeout_handle(seal_timer);

            if let Some(window) = web_sys::window() {
                let cb = Closure::once_into_js(move || {
                    seal_timer.try_set_value(None);
                    if seal_gen.try_get_value() == Some(gen) {
                        let _ = set_show_seal.try_set(false);
                    }
                });
                if let Ok(handle) = window.set_timeout_with_callback_and_timeout_and_arguments_0(
                    cb.unchecked_ref(),
                    1850,
                ) {
                    seal_timer.try_set_value(Some(handle));
                }
            }
        }
    });

    let stage_class = move || {
        let size = if compact { "compact" } else { "hero" };
        format!(
            "avatar-stage {size} state-{} emotion-{}",
            state.get().as_str(),
            norm_emotion.get()
        )
    };

    view! {
        <div class=stage_class data-emotion=move || norm_emotion.get()>
            {move || {
                let info = active_info.get();
                let kind = info.kind.to_ascii_lowercase();
                match kind.as_str() {
                    "face" => view! {
                        <FaceAvatar state=state emotion=norm_emotion level=norm_level />
                    }.into_any(),
                    "image_layers" | "pngtuber" => view! {
                        <ImageLayersAvatar
                            info=info
                            api_base=api_base.clone()
                            state=state
                            emotion=norm_emotion
                            level=norm_level
                        />
                    }.into_any(),
                    "iframe" | "live2d" | "vrm" => view! {
                        <IframeAvatar
                            info=info
                            api_base=api_base.clone()
                            state=state
                            emotion=norm_emotion
                            level=norm_level
                            rms_db=audio_rms_db
                        />
                    }.into_any(),
                    _ => view! {
                        <OrbAvatar state=state emotion=norm_emotion level=norm_level />
                    }.into_any(),
                }
            }}
            {move || show_seal.get().then(|| view! {
                <div class="avatar-seal" aria-hidden="true">"办妥"</div>
            })}
        </div>
    }
}
