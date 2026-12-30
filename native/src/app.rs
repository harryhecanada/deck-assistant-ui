use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Layout, Margin, Rect, RichText, ScrollArea, Stroke,
    TextEdit, Vec2,
};
use serde_json::json;

use crate::avatar::{
    normalize_audio_level, paint_avatar, resolve_layer_key, AvatarRenderParams, AvatarTextureCache,
};
use crate::client::{BackendClient, BackendCommand, BackendEvent};
use crate::theme::{emotion_colors, paint_shuimo_backdrop, Palette, ResolvedTheme, ThemeMode};
use crate::time_util::local_now;
use crate::types::{
    default_catalog_avatars, format_duration, AvatarInfo, SmartEntity, Timer, TimerStatus,
    UiSnapshot, EMOTIONS,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Ambient,
    Home,
    Timers,
    Assistant,
    Settings,
}

impl Tab {
    const ALL: [Tab; 5] = [
        Tab::Ambient,
        Tab::Home,
        Tab::Timers,
        Tab::Assistant,
        Tab::Settings,
    ];

    fn label(self) -> &'static str {
        match self {
            Tab::Ambient => "Ambient",
            Tab::Home => "Home",
            Tab::Timers => "Timers",
            Tab::Assistant => "Assistant",
            Tab::Settings => "Settings",
        }
    }
}

pub struct BenchConfig {
    pub secs: f64,
    pub started_at: Instant,
    pub first_frame_ms: Option<f64>,
    pub frames: u64,
    pub done: bool,
}

pub struct DeckApp {
    client: BackendClient,
    api_base: String,
    tab: Tab,
    ws_connected: bool,
    snapshot: UiSnapshot,
    snapshot_at: Instant,
    avatars: Vec<AvatarInfo>,
    textures: AvatarTextureCache,
    theme_mode: ThemeMode,
    last_theme: Option<ResolvedTheme>,
    started_at: Instant,

    // Controls state
    brightness_draft: u8,
    volume_draft: u8,
    prompt_input: String,
    prompt_busy: bool,
    streaming_reply: String,
    timer_label_input: String,
    timer_minutes_input: String,
    toast: Option<(String, Instant)>,

    bench: Option<BenchConfig>,
}

impl DeckApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        api_base: String,
        bench_secs: Option<f64>,
        process_start: Instant,
    ) -> Self {
        let client = BackendClient::start(api_base.clone(), cc.egui_ctx.clone());
        let initial_theme = ThemeMode::Auto.resolve(None, local_now().hour);
        Palette::for_theme(initial_theme).apply_to_egui(&cc.egui_ctx);

        let bench = bench_secs.map(|secs| BenchConfig {
            secs: secs.max(0.1),
            started_at: process_start,
            first_frame_ms: None,
            frames: 0,
            done: false,
        });

        Self {
            client,
            api_base,
            tab: Tab::Ambient,
            ws_connected: false,
            snapshot: UiSnapshot::default(),
            snapshot_at: Instant::now(),
            avatars: default_catalog_avatars(),
            textures: AvatarTextureCache::default(),
            theme_mode: ThemeMode::Auto,
            last_theme: Some(initial_theme),
            started_at: Instant::now(),
            brightness_draft: 75,
            volume_draft: 60,
            prompt_input: String::new(),
            prompt_busy: false,
            streaming_reply: String::new(),
            timer_label_input: String::new(),
            timer_minutes_input: "5".to_string(),
            toast: None,
            bench,
        }
    }

    fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now() + Duration::from_secs(4)));
    }

    fn process_events(&mut self, ctx: &egui::Context) {
        for ev in self.client.drain_events() {
            match ev {
                BackendEvent::WsConnected(connected) => {
                    self.ws_connected = connected;
                    if connected {
                        self.textures.clear_failed();
                    }
                }
                BackendEvent::Snapshot(snap) => {
                    self.brightness_draft = snap.device.brightness_pct;
                    self.volume_draft = snap.device.volume_pct;
                    self.snapshot = snap;
                    self.snapshot_at = Instant::now();
                }
                BackendEvent::AudioTick {
                    audio_rms_db,
                    audio_level,
                    assistant_state,
                    watchdog_health,
                    avatar_emotion,
                } => {
                    self.snapshot.audio_rms_db = audio_rms_db;
                    self.snapshot.audio_level = audio_level;
                    if !assistant_state.is_empty() {
                        self.snapshot.assistant_state = assistant_state;
                    }
                    if !watchdog_health.is_empty() {
                        self.snapshot.watchdog_health = watchdog_health;
                    }
                    if let Some(em) = avatar_emotion {
                        if !em.is_empty() {
                            self.snapshot.avatar_emotion = em;
                        }
                    }
                }
                BackendEvent::HarnessDelta { delta } => {
                    self.streaming_reply.push_str(&delta);
                }
                BackendEvent::HarnessDone => {
                    self.streaming_reply.clear();
                }
                BackendEvent::TimerRinging(timer) => {
                    let label = if timer.label.trim().is_empty() {
                        "Timer".to_string()
                    } else {
                        timer.label.clone()
                    };
                    self.show_toast(format!("{label} is ringing!"));
                }
                BackendEvent::Avatars { active_id, avatars } => {
                    self.avatars = merge_avatar_catalog(avatars);
                    if !active_id.is_empty() {
                        self.snapshot.active_avatar = active_id;
                    }
                }
                BackendEvent::AvatarImage { key, image } => {
                    self.textures.insert(ctx, key, image);
                }
                BackendEvent::AvatarImageFailed { key } => {
                    self.textures.mark_failed(&key);
                }
                BackendEvent::PromptFinished { ok, message } => {
                    self.prompt_busy = false;
                    self.streaming_reply.clear();
                    if !ok {
                        if let Some(msg) = message {
                            self.show_toast(msg);
                        }
                    }
                }
                BackendEvent::Toast(msg) => {
                    self.show_toast(msg);
                }
            }
        }
    }

    fn active_avatar_info(&self) -> AvatarInfo {
        self.avatars
            .iter()
            .find(|a| a.id == self.snapshot.active_avatar)
            .cloned()
            .unwrap_or_else(|| default_catalog_avatars().into_iter().next().unwrap())
    }

    fn live_remaining_secs(&self, timer: &Timer) -> u64 {
        if timer.status == TimerStatus::Running {
            let elapsed = self.snapshot_at.elapsed().as_secs();
            timer.remaining_secs.saturating_sub(elapsed)
        } else {
            timer.remaining_secs
        }
    }

    fn render_avatar_widget(&mut self, ui: &mut egui::Ui, diameter: f32) {
        let info = self.active_avatar_info();
        let state = self.snapshot.assistant_state.clone();
        let emotion = self.snapshot.avatar_emotion.clone();
        let layer_key = resolve_layer_key(&info, &state, &emotion);

        if let Some(ref key) = layer_key {
            if let Some(req_key) = self.textures.take_fetch_key(key) {
                self.client
                    .send(BackendCommand::FetchAvatarImage { key: req_key });
            }
        }

        let texture = layer_key
            .as_deref()
            .and_then(|k| self.textures.get_or_request(k));
        let lvl = normalize_audio_level(self.snapshot.audio_level, self.snapshot.audio_rms_db);
        let time_secs = self.started_at.elapsed().as_secs_f64();

        paint_avatar(
            ui,
            AvatarRenderParams {
                info: &info,
                state: &state,
                emotion: &emotion,
                audio_level: lvl,
                time_secs,
                diameter,
                texture,
            },
        );
    }

    fn card_frame(p: &Palette) -> Frame {
        Frame::new()
            .fill(p.surface)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(CornerRadius::same(18))
            .inner_margin(Margin::same(18))
    }

    fn render_pill(&self, ui: &mut egui::Ui, label: &str, color: Color32, text_color: Color32) {
        Frame::new()
            .fill(color.gamma_multiply(0.22))
            .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.65)))
            .corner_radius(CornerRadius::same(20))
            .inner_margin(Margin::symmetric(12, 5))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(label)
                        .size(13.0)
                        .strong()
                        .color(text_color),
                );
            });
    }

    fn render_ambient(&mut self, ui: &mut egui::Ui, p: &Palette) {
        let now = local_now();
        let avail = ui.available_size();
        let compact = avail.x < 920.0;

        ui.vertical(|ui| {
            ui.add_space(if compact { 6.0 } else { 18.0 });

            ui.horizontal(|ui| {
                let left_w = (ui.available_width() * if compact { 0.56 } else { 0.54 }).max(320.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(left_w, 340.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.add_space(if compact { 12.0 } else { 30.0 });
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(now.hh_mm())
                                    .size(if compact { 82.0 } else { 124.0 })
                                    .strong()
                                    .color(p.text),
                            );
                            ui.add_space(8.0);
                            ui.vertical(|ui| {
                                ui.add_space(if compact { 46.0 } else { 78.0 });
                                ui.label(
                                    RichText::new(now.ss())
                                        .size(if compact { 26.0 } else { 34.0 })
                                        .color(p.muted),
                                );
                            });
                        });

                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(now.date_label())
                                .size(if compact { 20.0 } else { 26.0 })
                                .color(p.muted),
                        );
                        ui.add_space(16.0);

                        let (em_primary, _) =
                            emotion_colors(&self.snapshot.avatar_emotion, &self.snapshot.assistant_state);
                        ui.horizontal_wrapped(|ui| {
                            self.render_pill(
                                ui,
                                &capitalize(&self.snapshot.assistant_state),
                                em_primary,
                                p.text,
                            );
                            self.render_pill(
                                ui,
                                &format!("Emotion: {}", self.snapshot.avatar_emotion),
                                p.violet,
                                p.text,
                            );
                            if self.snapshot.training.enabled {
                                self.render_pill(ui, "REC", p.danger, p.danger_text);
                            }
                            if self.snapshot.device.mic_muted {
                                self.render_pill(ui, "Mic Muted", p.warn, p.warn_text);
                            }
                            if self.snapshot.device.dnd {
                                self.render_pill(ui, "DND", p.warn, p.warn_text);
                            }
                        });
                    },
                );

                // Hero circular avatar stage on right
                ui.with_layout(Layout::top_down(Align::Center), |ui| {
                    let avatar_diam = if compact { 210.0 } else { 280.0 };
                    self.render_avatar_widget(ui, avatar_diam);
                    let info = self.active_avatar_info();
                    ui.add_space(4.0);
                    ui.label(RichText::new(&info.name).size(16.0).strong().color(p.text));
                    if info.is_web_3d() {
                        ui.label(
                            RichText::new("3D web avatar (browser/companion)")
                                .size(12.0)
                                .color(p.muted),
                        );
                    }
                });
            });

            ui.add_space(if compact { 12.0 } else { 24.0 });

            // Bottom summary row: Mic level meter + Weather card + Timers card
            let gap = 14.0;
            let total_w = ui.available_width();
            let card_w = ((total_w - gap * 2.0) / 3.0).max(200.0);

            ui.horizontal(|ui| {
                // Mic level meter
                Self::card_frame(p).show(ui, |ui| {
                    ui.set_min_width(card_w - 36.0);
                    ui.set_max_width(card_w - 36.0);
                    ui.set_min_height(98.0);
                    ui.label(RichText::new("MICROPHONE").size(12.0).strong().color(p.muted));
                    ui.add_space(6.0);
                    let lvl = normalize_audio_level(
                        self.snapshot.audio_level,
                        self.snapshot.audio_rms_db,
                    );
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{:.0} dB", self.snapshot.audio_rms_db))
                                .size(24.0)
                                .strong()
                                .color(p.text),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let label = if self.snapshot.device.mic_muted {
                                "Muted"
                            } else {
                                "Live"
                            };
                            let col = if self.snapshot.device.mic_muted {
                                p.warn
                            } else {
                                p.ok
                            };
                            ui.label(RichText::new(label).size(13.0).strong().color(col));
                        });
                    });
                    ui.add_space(8.0);
                    let (bar_rect, _) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), 12.0),
                        egui::Sense::hover(),
                    );
                    ui.painter()
                        .rect_filled(bar_rect, CornerRadius::same(6), p.track);
                    if lvl > 0.005 {
                        let fill_w = (bar_rect.width() * lvl).max(8.0);
                        let fill_rect = Rect::from_min_size(
                            bar_rect.min,
                            Vec2::new(fill_w, bar_rect.height()),
                        );
                        let meter_col = if lvl > 0.78 {
                            p.warn
                        } else if self.snapshot.assistant_state == "listening" {
                            p.ok
                        } else {
                            p.accent
                        };
                        ui.painter()
                            .rect_filled(fill_rect, CornerRadius::same(6), meter_col);
                    }
                });

                ui.add_space(gap);

                // Weather / Environment summary card
                let weather = self
                    .snapshot
                    .entities
                    .iter()
                    .find(|e| e.domain == "weather")
                    .cloned();
                Self::card_frame(p).show(ui, |ui| {
                    ui.set_min_width(card_w - 36.0);
                    ui.set_max_width(card_w - 36.0);
                    ui.set_min_height(98.0);
                    ui.label(RichText::new("WEATHER").size(12.0).strong().color(p.muted));
                    ui.add_space(6.0);
                    if let Some(w) = weather {
                        let temp = w.temperature_display().unwrap_or_else(|| "—".to_string());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(temp).size(30.0).strong().color(p.text));
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(capitalize(&w.state))
                                    .size(18.0)
                                    .color(p.accent),
                            );
                        });
                        ui.label(RichText::new(&w.name).size(13.0).color(p.muted));
                    } else {
                        ui.label(RichText::new("Assistant Ready").size(22.0).strong().color(p.text));
                        let ha = if self.snapshot.ha_connected {
                            "HA connected"
                        } else {
                            "Demo mode"
                        };
                        ui.label(
                            RichText::new(format!("{} entities · {ha}", self.snapshot.entities.len()))
                                .size(13.0)
                                .color(p.muted),
                        );
                    }
                });

                ui.add_space(gap);

                // Timers summary card
                let active_timers: Vec<&Timer> = self
                    .snapshot
                    .timers
                    .iter()
                    .filter(|t| matches!(t.status, TimerStatus::Running | TimerStatus::Ringing))
                    .collect();
                let next_timer = active_timers.iter().min_by_key(|t| self.live_remaining_secs(t));
                let card_resp = Self::card_frame(p)
                    .show(ui, |ui| {
                        ui.set_min_width(card_w - 36.0);
                        ui.set_max_width(card_w - 36.0);
                        ui.set_min_height(98.0);
                        ui.label(RichText::new("TIMERS").size(12.0).strong().color(p.muted));
                        ui.add_space(6.0);
                        if let Some(t) = next_timer {
                            let rem = self.live_remaining_secs(t);
                            let col = if t.status == TimerStatus::Ringing {
                                p.danger
                            } else {
                                p.text
                            };
                            ui.label(
                                RichText::new(format_duration(rem))
                                    .size(28.0)
                                    .strong()
                                    .color(col),
                            );
                            let lbl = if t.label.trim().is_empty() {
                                "Timer"
                            } else {
                                t.label.as_str()
                            };
                            ui.label(
                                RichText::new(format!("{lbl} · {} active", active_timers.len()))
                                    .size(13.0)
                                    .color(p.muted),
                            );
                        } else {
                            ui.label(RichText::new("None active").size(22.0).strong().color(p.text));
                            ui.label(
                                RichText::new("Tap to add quick timer")
                                    .size(13.0)
                                    .color(p.muted),
                            );
                        }
                    })
                    .response;
                if card_resp.interact(egui::Sense::click()).clicked() {
                    self.tab = Tab::Timers;
                }
            });
        });
    }

    fn render_home(&mut self, ui: &mut egui::Ui, p: &Palette) {
        ui.horizontal(|ui| {
            ui.heading(RichText::new("Smart Home").size(28.0).strong().color(p.text));
            ui.add_space(12.0);
            let badge = if self.snapshot.ha_connected {
                "Home Assistant Connected"
            } else {
                "Local Demo Entities"
            };
            let col = if self.snapshot.ha_connected {
                p.ok
            } else {
                p.muted
            };
            self.render_pill(ui, badge, col, p.text);
        });
        ui.add_space(14.0);

        let entities: Vec<SmartEntity> = self
            .snapshot
            .entities
            .iter()
            .filter(|e| e.domain != "weather")
            .cloned()
            .collect();

        if entities.is_empty() {
            Self::card_frame(p).show(ui, |ui| {
                ui.set_min_width(ui.available_width() - 36.0);
                ui.label(
                    RichText::new(if self.ws_connected {
                        "No smart-home entities configured yet."
                    } else {
                        "Waiting for connection to deck-assistantd..."
                    })
                    .size(16.0)
                    .color(p.muted),
                );
            });
            return;
        }

        ScrollArea::vertical().show(ui, |ui| {
            let cols = if ui.available_width() >= 960.0 {
                3
            } else if ui.available_width() >= 620.0 {
                2
            } else {
                1
            };
            let gap = 14.0;
            let card_w = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;

            for chunk in entities.chunks(cols) {
                ui.horizontal(|ui| {
                    for (idx, ent) in chunk.iter().enumerate() {
                        if idx > 0 {
                            ui.add_space(gap);
                        }
                        self.render_entity_card(ui, p, ent, card_w);
                    }
                });
                ui.add_space(gap);
            }
        });
    }

    fn render_entity_card(&mut self, ui: &mut egui::Ui, p: &Palette, ent: &SmartEntity, width: f32) {
        let active = ent.is_active();
        let border = if active { p.warn.gamma_multiply(0.75) } else { p.border };
        let fill = if active {
            p.warn.gamma_multiply(0.14)
        } else {
            p.surface
        };

        let frame = Frame::new()
            .fill(fill)
            .stroke(Stroke::new(1.2_f32, border))
            .corner_radius(CornerRadius::same(18))
            .inner_margin(Margin::same(16));

        let resp = frame
            .show(ui, |ui| {
                ui.set_min_width((width - 34.0).max(160.0));
                ui.set_max_width((width - 34.0).max(160.0));
                ui.set_min_height(106.0);

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(ent.domain.to_ascii_uppercase())
                            .size(11.0)
                            .strong()
                            .color(if active { p.warn } else { p.muted }),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(capitalize(&ent.state))
                                .size(13.0)
                                .strong()
                                .color(if active { p.warn_text } else { p.muted }),
                        );
                    });
                });
                ui.add_space(6.0);
                ui.label(RichText::new(&ent.name).size(19.0).strong().color(p.text));

                let mut sub = Vec::new();
                if !ent.room.is_empty() {
                    sub.push(ent.room.clone());
                }
                if let Some(b) = ent.brightness_pct() {
                    sub.push(format!("{b}%"));
                }
                if let Some(t) = ent.temperature_display() {
                    sub.push(t);
                }
                if let Some(m) = ent.media_summary() {
                    sub.push(m);
                }
                if !sub.is_empty() {
                    ui.label(RichText::new(sub.join(" · ")).size(13.0).color(p.muted));
                }

                ui.add_space(10.0);
                let btn_label = match ent.domain.as_str() {
                    "media_player" => {
                        if active {
                            "Pause"
                        } else {
                            "Play"
                        }
                    }
                    "climate" => "Cycle Mode",
                    _ => {
                        if active {
                            "Turn Off"
                        } else {
                            "Turn On"
                        }
                    }
                };
                if ui
                    .add_sized([ui.available_width(), 38.0], egui::Button::new(btn_label))
                    .clicked()
                {
                    let (service, data) = match ent.domain.as_str() {
                        "media_player" => ("media_play_pause", json!({})),
                        "climate" => {
                            let next = match ent.state.as_str() {
                                "off" => "heat",
                                "heat" => "cool",
                                "cool" => "auto",
                                _ => "off",
                            };
                            ("set_hvac_mode", json!({ "hvac_mode": next }))
                        }
                        _ => ("toggle", json!({})),
                    };
                    self.client.send(BackendCommand::SmartHomeAction {
                        entity_id: ent.entity_id.clone(),
                        service: service.to_string(),
                        data,
                    });
                }
            })
            .response;
        let _ = resp;
    }

    fn render_timers(&mut self, ui: &mut egui::Ui, p: &Palette) {
        ui.heading(RichText::new("Timers").size(28.0).strong().color(p.text));
        ui.add_space(12.0);

        // Quick presets & custom timer creator
        Self::card_frame(p).show(ui, |ui| {
            ui.set_min_width(ui.available_width() - 36.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Quick start:").size(15.0).strong().color(p.muted));
                for (label, secs) in [("1m", 60u64), ("5m", 300), ("10m", 600), ("15m", 900)] {
                    if ui
                        .add_sized([82.0, 42.0], egui::Button::new(RichText::new(label).size(16.0).strong()))
                        .clicked()
                    {
                        self.client.send(BackendCommand::CreateTimer {
                            label: format!("{label} timer"),
                            duration_secs: secs,
                        });
                    }
                }
                ui.add_space(18.0);
                ui.add(
                    TextEdit::singleline(&mut self.timer_label_input)
                        .hint_text("Label (optional)")
                        .desired_width(180.0),
                );
                ui.add(
                    TextEdit::singleline(&mut self.timer_minutes_input)
                        .hint_text("min")
                        .desired_width(62.0),
                );
                ui.label(RichText::new("min").color(p.muted));
                if ui
                    .add_sized([92.0, 38.0], egui::Button::new("Start"))
                    .clicked()
                {
                    if let Ok(mins) = self.timer_minutes_input.trim().parse::<f64>() {
                        if mins > 0.0 && mins.is_finite() {
                            let secs = (mins * 60.0).round() as u64;
                            let lbl = if self.timer_label_input.trim().is_empty() {
                                format!("{mins:.0}m timer")
                            } else {
                                self.timer_label_input.trim().to_string()
                            };
                            self.client.send(BackendCommand::CreateTimer {
                                label: lbl,
                                duration_secs: secs.max(1),
                            });
                            self.timer_label_input.clear();
                        }
                    }
                }
            });
        });

        ui.add_space(14.0);

        let timers = self.snapshot.timers.clone();
        if timers.is_empty() {
            Self::card_frame(p).show(ui, |ui| {
                ui.set_min_width(ui.available_width() - 36.0);
                ui.label(
                    RichText::new("No timers yet. Tap a preset above to start one.")
                        .size(16.0)
                        .color(p.muted),
                );
            });
            return;
        }

        ScrollArea::vertical().show(ui, |ui| {
            for t in &timers {
                let rem = self.live_remaining_secs(t);
                let progress = if t.duration_secs > 0 {
                    (rem as f32 / t.duration_secs as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let (status_label, status_col) = match t.status {
                    TimerStatus::Running => ("Running", p.accent),
                    TimerStatus::Paused => ("Paused", p.warn),
                    TimerStatus::Ringing => ("Ringing!", p.danger),
                    TimerStatus::Dismissed => ("Dismissed", p.muted),
                    TimerStatus::Unknown => ("Unknown", p.muted),
                };

                Self::card_frame(p).show(ui, |ui| {
                    ui.set_min_width(ui.available_width() - 36.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            let lbl = if t.label.trim().is_empty() {
                                "Timer"
                            } else {
                                t.label.as_str()
                            };
                            ui.label(RichText::new(lbl).size(19.0).strong().color(p.text));
                            ui.add_space(2.0);
                            self.render_pill(ui, status_label, status_col, p.text);
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add_sized([84.0, 40.0], egui::Button::new("Delete"))
                                .clicked()
                            {
                                self.client.send(BackendCommand::DeleteTimer {
                                    id: t.id.clone(),
                                });
                            }
                            if t.status == TimerStatus::Ringing {
                                if ui
                                    .add_sized([92.0, 40.0], egui::Button::new("Dismiss"))
                                    .clicked()
                                {
                                    self.client.send(BackendCommand::TimerAction {
                                        id: t.id.clone(),
                                        action: "dismiss",
                                    });
                                }
                            } else if t.status == TimerStatus::Running {
                                if ui
                                    .add_sized([84.0, 40.0], egui::Button::new("Pause"))
                                    .clicked()
                                {
                                    self.client.send(BackendCommand::TimerAction {
                                        id: t.id.clone(),
                                        action: "pause",
                                    });
                                }
                            } else if t.status == TimerStatus::Paused {
                                if ui
                                    .add_sized([84.0, 40.0], egui::Button::new("Resume"))
                                    .clicked()
                                {
                                    self.client.send(BackendCommand::TimerAction {
                                        id: t.id.clone(),
                                        action: "resume",
                                    });
                                }
                            }
                            ui.add_space(16.0);
                            ui.label(
                                RichText::new(format_duration(rem))
                                    .size(34.0)
                                    .strong()
                                    .color(if t.status == TimerStatus::Ringing {
                                        p.danger
                                    } else {
                                        p.text
                                    }),
                            );
                        });
                    });
                    ui.add_space(10.0);
                    let (bar, _) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), 8.0),
                        egui::Sense::hover(),
                    );
                    ui.painter()
                        .rect_filled(bar, CornerRadius::same(4), p.track);
                    if progress > 0.0 {
                        let fill_rect =
                            Rect::from_min_size(bar.min, Vec2::new(bar.width() * progress, bar.height()));
                        ui.painter()
                            .rect_filled(fill_rect, CornerRadius::same(4), status_col);
                    }
                });
                ui.add_space(10.0);
            }
        });
    }

    fn render_assistant(&mut self, ui: &mut egui::Ui, p: &Palette) {
        // Header strip with compact avatar preview, emotion/state pills, and Wake trigger
        Self::card_frame(p).show(ui, |ui| {
            ui.set_min_width(ui.available_width() - 36.0);
            ui.horizontal(|ui| {
                self.render_avatar_widget(ui, 82.0);
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new("Assistant").size(24.0).strong().color(p.text));
                    ui.add_space(4.0);
                    let (em_col, _) =
                        emotion_colors(&self.snapshot.avatar_emotion, &self.snapshot.assistant_state);
                    ui.horizontal_wrapped(|ui| {
                        self.render_pill(
                            ui,
                            &capitalize(&self.snapshot.assistant_state),
                            em_col,
                            p.text,
                        );
                        self.render_pill(
                            ui,
                            &format!("Emotion: {}", self.snapshot.avatar_emotion),
                            p.violet,
                            p.text,
                        );
                    });
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let wake_lbl = if self.snapshot.assistant_state == "listening" {
                        "Stop Listening"
                    } else {
                        "Wake"
                    };
                    let btn = egui::Button::new(RichText::new(wake_lbl).size(16.0).strong())
                        .fill(if self.snapshot.assistant_state == "listening" {
                            p.ok.gamma_multiply(0.30)
                        } else {
                            p.accent_deep.gamma_multiply(0.50)
                        });
                    if ui.add_sized([140.0, 48.0], btn).clicked() {
                        self.client.send(BackendCommand::TriggerWake);
                    }
                });
            });
        });

        ui.add_space(12.0);

        // Conversation history
        let input_row_h = 62.0;
        let history_h = (ui.available_height() - input_row_h - 10.0).max(160.0);
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), history_h),
            Layout::top_down(Align::Min),
            |ui| {
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        if self.snapshot.conversation.is_empty() && self.streaming_reply.is_empty() {
                            ui.add_space(24.0);
                            ui.label(
                                RichText::new("Say hello or type a prompt below to talk to deck-assistant.")
                                    .size(16.0)
                                    .color(p.muted),
                            );
                        }
                        for turn in &self.snapshot.conversation {
                            let is_user = turn.role == "user";
                            let bg = if is_user {
                                p.user_bubble
                            } else {
                                p.assistant_bubble
                            };
                            ui.with_layout(
                                if is_user {
                                    Layout::right_to_left(Align::Min)
                                } else {
                                    Layout::left_to_right(Align::Min)
                                },
                                |ui| {
                                    Frame::new()
                                        .fill(bg)
                                        .stroke(Stroke::new(1.0_f32, p.border))
                                        .corner_radius(CornerRadius::same(16))
                                        .inner_margin(Margin::symmetric(14, 10))
                                        .show(ui, |ui| {
                                            ui.set_max_width(ui.available_width() * 0.78);
                                            ui.vertical(|ui| {
                                                ui.label(
                                                    RichText::new(if is_user { "You" } else { "Assistant" })
                                                        .size(11.0)
                                                        .strong()
                                                        .color(p.muted),
                                                );
                                                ui.label(
                                                    RichText::new(&turn.text)
                                                        .size(16.0)
                                                        .color(p.text),
                                                );
                                            });
                                        });
                                },
                            );
                            ui.add_space(8.0);
                        }

                        if !self.streaming_reply.is_empty() {
                            Frame::new()
                                .fill(p.assistant_bubble)
                                .stroke(Stroke::new(1.0_f32, p.accent.gamma_multiply(0.7)))
                                .corner_radius(CornerRadius::same(16))
                                .inner_margin(Margin::symmetric(14, 10))
                                .show(ui, |ui| {
                                    ui.set_max_width(ui.available_width() * 0.78);
                                    ui.label(
                                        RichText::new("Assistant (streaming...)")
                                            .size(11.0)
                                            .strong()
                                            .color(p.accent),
                                    );
                                    ui.label(
                                        RichText::new(&self.streaming_reply)
                                            .size(16.0)
                                            .color(p.text),
                                    );
                                });
                        }
                    });
            },
        );

        ui.add_space(8.0);

        // Prompt input row
        let mut send_now = false;
        ui.horizontal(|ui| {
            let input_w = (ui.available_width() - 122.0).max(200.0);
            let resp = ui.add_sized(
                [input_w, 48.0],
                TextEdit::singleline(&mut self.prompt_input)
                    .hint_text("Ask anything or run a local command...")
                    .margin(Margin::symmetric(14, 12)),
            );
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                send_now = true;
            }
            let send_btn = egui::Button::new(
                RichText::new(if self.prompt_busy { "Sending..." } else { "Send" })
                    .size(16.0)
                    .strong(),
            )
            .fill(p.accent_deep.gamma_multiply(0.55));
            if ui
                .add_enabled(!self.prompt_busy, send_btn)
                .clicked()
            {
                send_now = true;
            }
        });

        if send_now {
            let text = self.prompt_input.trim().to_string();
            if !text.is_empty() && !self.prompt_busy {
                self.prompt_input.clear();
                self.prompt_busy = true;
                self.streaming_reply.clear();
                self.client.send(BackendCommand::SendPrompt { text });
            }
        }
    }

    fn render_settings(&mut self, ui: &mut egui::Ui, p: &Palette) {
        ui.heading(RichText::new("Settings").size(28.0).strong().color(p.text));
        ui.add_space(12.0);

        ScrollArea::vertical().show(ui, |ui| {
            // Display & Audio
            Self::card_frame(p).show(ui, |ui| {
                ui.set_min_width(ui.available_width() - 36.0);
                ui.label(
                    RichText::new("DISPLAY & AUDIO")
                        .size(12.0)
                        .strong()
                        .color(p.muted),
                );
                ui.add_space(10.0);

                ui.horizontal(|ui| {
                    ui.label(RichText::new("Brightness").size(16.0).color(p.text));
                    ui.add_space(12.0);
                    let resp = ui.add(
                        egui::Slider::new(&mut self.brightness_draft, 0..=100).suffix("%"),
                    );
                    if resp.drag_stopped() || (resp.changed() && !resp.dragged()) {
                        self.client.send(BackendCommand::SetBrightness {
                            percent: self.brightness_draft,
                        });
                    }
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Volume").size(16.0).color(p.text));
                    ui.add_space(34.0);
                    let resp = ui.add(
                        egui::Slider::new(&mut self.volume_draft, 0..=100).suffix("%"),
                    );
                    if resp.drag_stopped() || (resp.changed() && !resp.dragged()) {
                        self.client.send(BackendCommand::SetVolume {
                            percent: self.volume_draft,
                            muted: None,
                        });
                    }
                });

                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    let mic = self.snapshot.device.mic_muted;
                    if toggle_button(ui, p, if mic { "Mic Muted" } else { "Mic On" }, mic, true) {
                        self.client.send(BackendCommand::SetMicMute { muted: !mic });
                    }
                    let dnd = self.snapshot.device.dnd;
                    if toggle_button(ui, p, if dnd { "DND On" } else { "DND Off" }, dnd, false) {
                        self.client.send(BackendCommand::SetDnd {
                            enabled: Some(!dnd),
                            night_mode: None,
                        });
                    }
                    let dim = self.snapshot.device.night_mode;
                    if toggle_button(
                        ui,
                        p,
                        if dim { "Dim Screen: On" } else { "Dim Screen: Off" },
                        dim,
                        false,
                    ) {
                        self.client.send(BackendCommand::SetDnd {
                            enabled: None,
                            night_mode: Some(!dim),
                        });
                    }
                });
            });

            ui.add_space(12.0);

            // Theme & Ambient Lux
            Self::card_frame(p).show(ui, |ui| {
                ui.set_min_width(ui.available_width() - 36.0);
                ui.label(
                    RichText::new("THEME & ENVIRONMENT")
                        .size(12.0)
                        .strong()
                        .color(p.muted),
                );
                ui.add_space(10.0);
                let resolved = self
                    .theme_mode
                    .resolve(self.snapshot.suggested_theme.as_deref(), local_now().hour);
                ui.horizontal_wrapped(|ui| {
                    for mode in [ThemeMode::Auto, ThemeMode::Night, ThemeMode::Day] {
                        let active = self.theme_mode == mode;
                        if toggle_button(ui, p, mode.label(), active, false) {
                            self.theme_mode = mode;
                        }
                    }
                    ui.add_space(12.0);
                    let r_label = match resolved {
                        ResolvedTheme::Day => "Active: Day (paper-ink)",
                        ResolvedTheme::Night => "Active: Night (shuimo)",
                    };
                    ui.label(RichText::new(r_label).size(14.0).color(p.muted));
                });

                if let Some(lux) = self.snapshot.ambient_lux {
                    ui.add_space(8.0);
                    let suggested = self
                        .snapshot
                        .suggested_theme
                        .as_deref()
                        .unwrap_or("—");
                    ui.label(
                        RichText::new(format!("Ambient light: {lux:.1} lux · suggested: {suggested}"))
                            .size(14.0)
                            .color(p.accent),
                    );
                }
            });

            ui.add_space(12.0);

            // Avatar Picker
            let catalog = self.avatars.clone();
            Self::card_frame(p).show(ui, |ui| {
                ui.set_min_width(ui.available_width() - 36.0);
                ui.label(
                    RichText::new("AVATAR PICKER")
                        .size(12.0)
                        .strong()
                        .color(p.muted),
                );
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    for av in &catalog {
                        let selected = self.snapshot.active_avatar == av.id;
                        let badge = if av.is_web_3d() {
                            format!("{} [3D web]", av.id)
                        } else {
                            av.id.clone()
                        };
                        let btn = egui::Button::new(
                            RichText::new(&badge)
                                .size(15.0)
                                .strong()
                                .color(if selected { Color32::WHITE } else { p.text }),
                        )
                        .fill(if selected {
                            p.accent_deep.gamma_multiply(0.65)
                        } else {
                            p.surface_strong
                        })
                        .stroke(Stroke::new(
                            if selected { 1.8 } else { 1.0_f32 },
                            if selected { p.accent } else { p.border },
                        ));
                        if ui.add_sized([0.0, 42.0], btn).clicked() {
                            self.snapshot.active_avatar = av.id.clone();
                            self.client.send(BackendCommand::SelectAvatar {
                                id: av.id.clone(),
                            });
                        }
                    }
                });
                ui.add_space(8.0);
                let active_info = self.active_avatar_info();
                ui.label(
                    RichText::new(&active_info.description)
                        .size(13.0)
                        .color(p.muted),
                );
                if active_info.is_web_3d() {
                    ui.label(
                        RichText::new(
                            "Note: 3D web avatars (huahua-three, huahua-bevy) use a browser or native companion; this lightweight frontend renders a procedural fallback.",
                        )
                        .size(13.0)
                        .color(p.warn),
                    );
                }
            });

            ui.add_space(12.0);

            // Emotion Preview
            Self::card_frame(p).show(ui, |ui| {
                ui.set_min_width(ui.available_width() - 36.0);
                ui.label(
                    RichText::new("EMOTION PREVIEW")
                        .size(12.0)
                        .strong()
                        .color(p.muted),
                );
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    for &em in EMOTIONS {
                        let selected = self.snapshot.avatar_emotion == em;
                        let (em_col, _) = emotion_colors(em, "idle");
                        let btn = egui::Button::new(
                            RichText::new(capitalize(em))
                                .size(14.0)
                                .strong()
                                .color(if selected { Color32::WHITE } else { p.text }),
                        )
                        .fill(if selected {
                            em_col.gamma_multiply(0.45)
                        } else {
                            p.surface_strong
                        })
                        .stroke(Stroke::new(
                            if selected { 1.6 } else { 1.0_f32 },
                            if selected { em_col } else { p.border },
                        ));
                        if ui.add_sized([0.0, 38.0], btn).clicked() {
                            self.snapshot.avatar_emotion = em.to_string();
                            self.client.send(BackendCommand::SetEmotion {
                                emotion: em.to_string(),
                            });
                        }
                    }
                });
            });

            ui.add_space(12.0);

            // Connection metadata footer
            Self::card_frame(p).show(ui, |ui| {
                ui.set_min_width(ui.available_width() - 36.0);
                ui.label(
                    RichText::new(format!(
                        "Backend: {} · status: {} · harness: {}",
                        self.api_base,
                        if self.ws_connected { "Live" } else { "Offline" },
                        self.snapshot.harness_kind
                    ))
                    .size(13.0)
                    .color(p.muted),
                );
            });
            ui.add_space(16.0);
        });
    }

    fn render_bottom_nav(&mut self, ui: &mut egui::Ui, p: &Palette) {
        Frame::new()
            .fill(p.nav_bg)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(CornerRadius::same(22))
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for tab in Tab::ALL {
                        let active = self.tab == tab;
                        let btn = egui::Button::new(
                            RichText::new(tab.label())
                                .size(16.0)
                                .strong()
                                .color(if active {
                                    if p.is_day {
                                        Color32::from_rgb(0x0e, 0x3b, 0x66)
                                    } else {
                                        Color32::WHITE
                                    }
                                } else {
                                    p.muted
                                }),
                        )
                        .fill(if active {
                            p.accent.gamma_multiply(0.24)
                        } else {
                            Color32::TRANSPARENT
                        })
                        .stroke(if active {
                            Stroke::new(1.4_f32, p.border_bright)
                        } else {
                            Stroke::NONE
                        })
                        .corner_radius(CornerRadius::same(14));
                        if ui.add_sized([124.0, 44.0], btn).clicked() {
                            self.tab = tab;
                        }
                    }

                    // Live connection indicator on right edge
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (dot_col, text) = if self.ws_connected {
                            (p.ok, "Live")
                        } else {
                            (p.danger, "Offline")
                        };
                        ui.label(RichText::new(text).size(14.0).strong().color(p.muted));
                        let (dot_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
                        ui.painter()
                            .circle_filled(dot_rect.center(), 5.5, dot_col);
                        if self.ws_connected {
                            ui.painter()
                                .circle_filled(dot_rect.center(), 8.5, dot_col.gamma_multiply(0.24));
                        }
                    });
                });
            });
    }
}

impl eframe::App for DeckApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.process_events(ctx);

        let now = local_now();
        let resolved = self
            .theme_mode
            .resolve(self.snapshot.suggested_theme.as_deref(), now.hour);
        if self.last_theme != Some(resolved) {
            self.last_theme = Some(resolved);
            Palette::for_theme(resolved).apply_to_egui(ctx);
        }
        let palette = Palette::for_theme(resolved);

        // Expire toast
        if let Some((_, until)) = &self.toast {
            if Instant::now() >= *until {
                self.toast = None;
            }
        }

        // Main stage + bottom nav bar
        egui::CentralPanel::default()
            .frame(Frame::new().fill(palette.bg))
            .show(ctx, |ui| {
                let full_rect = ui.max_rect();
                paint_shuimo_backdrop(ui.painter(), full_rect, &palette);

                let content_rect = full_rect.shrink2(Vec2::new(24.0, 18.0));
                let nav_h = 68.0;
                let main_rect = Rect::from_min_max(
                    content_rect.min,
                    egui::pos2(content_rect.max.x, (content_rect.max.y - nav_h - 12.0).max(content_rect.min.y + 100.0)),
                );
                let nav_rect = Rect::from_min_max(
                    egui::pos2(content_rect.min.x, content_rect.max.y - nav_h),
                    content_rect.max,
                );

                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(main_rect), |ui| {
                    match self.tab {
                        Tab::Ambient => self.render_ambient(ui, &palette),
                        Tab::Home => self.render_home(ui, &palette),
                        Tab::Timers => self.render_timers(ui, &palette),
                        Tab::Assistant => self.render_assistant(ui, &palette),
                        Tab::Settings => self.render_settings(ui, &palette),
                    }
                });

                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(nav_rect), |ui| {
                    self.render_bottom_nav(ui, &palette);
                });

                // Optional toast banner
                if let Some((msg, _)) = &self.toast {
                    let toast_pos = egui::pos2(full_rect.center().x, full_rect.top() + 34.0);
                    let galley = ui.painter().layout_no_wrap(
                        msg.clone(),
                        egui::FontId::proportional(15.0),
                        palette.text,
                    );
                    let t_rect = Rect::from_center_size(
                        toast_pos,
                        galley.size() + Vec2::new(32.0, 18.0),
                    );
                    ui.painter()
                        .rect_filled(t_rect, CornerRadius::same(14), palette.surface_strong);
                    ui.painter()
                        .rect_stroke(t_rect, CornerRadius::same(14), Stroke::new(1.2_f32, palette.border_bright), egui::StrokeKind::Inside);
                    ui.painter().galley(
                        t_rect.min + Vec2::new(16.0, 9.0),
                        galley,
                        palette.text,
                    );
                }

                // Dim screen overlay (night_mode)
                if self.snapshot.device.night_mode {
                    ui.painter().rect_filled(
                        full_rect,
                        0.0,
                        Color32::from_rgba_unmultiplied(0x0c, 0x05, 0x02, 0x7a),
                    );
                }
            });

        // Animation / clock repaint cadence & optional benchmark accounting
        if let Some(ref mut bench) = self.bench {
            if bench.first_frame_ms.is_none() {
                bench.first_frame_ms = Some(bench.started_at.elapsed().as_secs_f64() * 1000.0);
            }
            bench.frames += 1;
            let elapsed = bench.started_at.elapsed().as_secs_f64();
            if elapsed >= bench.secs && !bench.done {
                bench.done = true;
                let avg_fps = bench.frames as f64 / elapsed.max(0.001);
                let ttff = bench.first_frame_ms.unwrap_or(0.0);
                println!(
                    "BENCH frames={} avg_fps={:.2} ttff_ms={:.2} elapsed_secs={:.2}",
                    bench.frames, avg_fps, ttff, elapsed
                );
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                ctx.request_repaint();
            }
        } else {
            let active_anim = matches!(
                self.snapshot.assistant_state.as_str(),
                "listening" | "speaking" | "processing" | "working"
            ) || self.tab == Tab::Ambient;
            if active_anim {
                ctx.request_repaint_after(Duration::from_millis(33));
            } else {
                ctx.request_repaint_after(Duration::from_millis(250));
            }
        }
    }
}

fn toggle_button(
    ui: &mut egui::Ui,
    p: &Palette,
    label: &str,
    active: bool,
    warn_when_active: bool,
) -> bool {
    let accent = if warn_when_active { p.warn } else { p.accent };
    let btn = egui::Button::new(
        RichText::new(label)
            .size(15.0)
            .strong()
            .color(if active {
                if p.is_day {
                    p.text
                } else {
                    Color32::WHITE
                }
            } else {
                p.text
            }),
    )
    .fill(if active {
        accent.gamma_multiply(0.28)
    } else {
        p.surface_strong
    })
    .stroke(Stroke::new(
        if active { 1.5 } else { 1.0_f32 },
        if active { accent } else { p.border },
    ));
    ui.add_sized([0.0, 42.0], btn).clicked()
}

fn merge_avatar_catalog(mut live: Vec<AvatarInfo>) -> Vec<AvatarInfo> {
    for fallback in default_catalog_avatars() {
        if !live.iter().any(|a| a.id == fallback.id) {
            live.push(fallback);
        }
    }
    live
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}
