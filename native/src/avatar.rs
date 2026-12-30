use std::collections::{HashMap, HashSet};

use eframe::egui::{self, Color32, Pos2, Rect, Stroke, TextureHandle, Vec2};

use crate::theme::emotion_colors;
use crate::types::{AvatarInfo, AvatarLayers};

#[derive(Default)]
pub struct AvatarTextureCache {
    textures: HashMap<String, TextureHandle>,
    in_flight: HashSet<String>,
    failed: HashSet<String>,
}

impl AvatarTextureCache {
    pub fn clear_failed(&mut self) {
        self.failed.clear();
    }

    pub fn insert(&mut self, ctx: &egui::Context, key: String, image: egui::ColorImage) {
        self.in_flight.remove(&key);
        self.failed.remove(&key);
        let tex = ctx.load_texture(&key, image, egui::TextureOptions::LINEAR);
        self.textures.insert(key, tex);
    }

    pub fn mark_failed(&mut self, key: &str) {
        self.in_flight.remove(key);
        self.failed.insert(key.to_string());
    }

    /// Returns a cached texture if ready, or marks a fetch needed by returning `Err(key)`.
    pub fn get_or_request<'a>(&'a mut self, key: &str) -> Option<&'a TextureHandle> {
        self.textures.get(key)
    }

    pub fn take_fetch_key(&mut self, key: &str) -> Option<String> {
        if self.textures.contains_key(key)
            || self.in_flight.contains(key)
            || self.failed.contains(key)
        {
            return None;
        }
        self.in_flight.insert(key.to_string());
        Some(key.to_string())
    }
}

pub fn resolve_layer_key(info: &AvatarInfo, state: &str, emotion: &str) -> Option<String> {
    if !info.is_image_layers() {
        return None;
    }
    let layers = info.layers.as_ref()?;
    let file = resolve_layer_file(layers, state, emotion)?;
    let rel = file.trim_start_matches('/');
    Some(format!("{}/{rel}", info.id))
}

fn resolve_layer_file<'a>(
    layers: &'a AvatarLayers,
    state: &str,
    emotion: &str,
) -> Option<&'a str> {
    let norm_em = emotion.trim().to_ascii_lowercase();
    if norm_em != "neutral" {
        if let Some(em_file) = layers.emotions.get(&norm_em).map(String::as_str) {
            if !em_file.is_empty() {
                return Some(em_file);
            }
        }
    }

    match state.trim().to_ascii_lowercase().as_str() {
        "listening" => layers
            .listening
            .as_deref()
            .filter(|s| !s.is_empty())
            .or_else(|| layers.idle.as_deref().filter(|s| !s.is_empty())),
        "speaking" => layers
            .speaking
            .as_deref()
            .filter(|s| !s.is_empty())
            .or_else(|| layers.listening.as_deref().filter(|s| !s.is_empty()))
            .or_else(|| layers.idle.as_deref().filter(|s| !s.is_empty())),
        "processing" | "working" => layers
            .working
            .as_deref()
            .filter(|s| !s.is_empty())
            .or_else(|| layers.idle.as_deref().filter(|s| !s.is_empty())),
        _ => layers
            .idle
            .as_deref()
            .filter(|s| !s.is_empty())
            .or_else(|| layers.listening.as_deref().filter(|s| !s.is_empty()))
            .or_else(|| layers.speaking.as_deref().filter(|s| !s.is_empty()))
            .or_else(|| layers.working.as_deref().filter(|s| !s.is_empty())),
    }
}

pub fn normalize_audio_level(level: f32, rms_db: f32) -> f32 {
    if level.is_finite() && level > 0.0 {
        level.clamp(0.0, 1.0)
    } else if rms_db.is_finite() {
        ((rms_db + 60.0) / 60.0).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

pub struct AvatarRenderParams<'a> {
    pub info: &'a AvatarInfo,
    pub state: &'a str,
    pub emotion: &'a str,
    pub audio_level: f32,
    pub time_secs: f64,
    pub diameter: f32,
    pub texture: Option<&'a TextureHandle>,
}

pub fn paint_avatar(ui: &mut egui::Ui, params: AvatarRenderParams<'_>) -> egui::Response {
    let outer = params.diameter + 28.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(outer), egui::Sense::hover());
    let painter = ui.painter_at(rect.expand(24.0));
    let center = rect.center();
    let t = params.time_secs as f32;
    let lvl = params.audio_level.clamp(0.0, 1.0);
    let st = params.state.trim().to_ascii_lowercase();
    let em = params.emotion.trim().to_ascii_lowercase();

    let (primary, secondary) = emotion_colors(&em, &st);

    let speak_pulse = if st == "speaking" {
        (t * 9.0).sin().abs() * (0.045 + lvl * 0.09)
    } else if st == "listening" {
        (t * 4.5).sin().abs() * (0.03 + lvl * 0.06)
    } else {
        (t * 1.4).sin() * 0.015
    };

    let base_r = params.diameter * 0.5;
    let r = base_r * (1.0 + speak_pulse);

    // Emotion-tinted outer glow rings
    painter.circle_filled(center, r + 18.0 + lvl * 14.0, primary.gamma_multiply(0.11));
    painter.circle_filled(center, r + 9.0 + lvl * 8.0, secondary.gamma_multiply(0.16));

    if matches!(st.as_str(), "speaking" | "listening" | "processing" | "working") {
        let wave = (t * if st == "speaking" { 3.2 } else { 1.6 }).fract();
        let wave_r = r + 4.0 + wave * 20.0;
        let alpha = (1.0 - wave) * 0.45;
        painter.circle_stroke(center, wave_r, Stroke::new(2.0_f32, primary.gamma_multiply(alpha)));
    }

    let kind = params.info.kind.to_ascii_lowercase();
    if let Some(tex) = params.texture {
        // Circular portrait image with emotion-tinted border rim
        let img_rect = Rect::from_center_size(center, Vec2::splat(r * 2.0));
        let uv = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0));
        painter.image(tex.id(), img_rect, uv, Color32::WHITE);
        painter.circle_stroke(center, r + 1.5, Stroke::new(3.0_f32, primary.gamma_multiply(0.92)));
        painter.circle_stroke(center, r + 5.0, Stroke::new(1.2_f32, secondary.gamma_multiply(0.45)));
    } else if kind == "face" {
        paint_face(&painter, center, r, &st, &em, lvl, t, primary, secondary);
    } else {
        paint_orb(&painter, center, r, &st, lvl, t, primary, secondary);
    }

    response
}

fn paint_orb(
    painter: &egui::Painter,
    center: Pos2,
    r: f32,
    state: &str,
    lvl: f32,
    t: f32,
    primary: Color32,
    secondary: Color32,
) {
    // Soft deep shell
    painter.circle_filled(center, r, Color32::from_rgba_unmultiplied(0x10, 0x1a, 0x2e, 0xe0));
    // Inner glowing gradient approximation
    painter.circle_filled(center, r * 0.94, secondary.gamma_multiply(0.42));
    painter.circle_filled(
        center + Vec2::new(-r * 0.14, -r * 0.14),
        r * 0.72,
        primary.gamma_multiply(0.68),
    );
    painter.circle_filled(
        center + Vec2::new(-r * 0.2, -r * 0.22),
        r * 0.40,
        Color32::from_rgba_unmultiplied(0xf0, 0xf8, 0xff, 0x55),
    );
    // Specular shine
    painter.circle_filled(
        center + Vec2::new(-r * 0.30, -r * 0.34),
        r * 0.18,
        Color32::from_rgba_unmultiplied(0xff, 0xff, 0xff, 0x85),
    );

    // Outer orbital ring & satellite dot
    let speed = match state {
        "processing" | "working" => 2.8,
        "speaking" => 1.8,
        "listening" => 1.2,
        _ => 0.55,
    };
    let orbit_r = r + 6.0;
    painter.circle_stroke(center, orbit_r, Stroke::new(1.5_f32, primary.gamma_multiply(0.55)));
    let angle = t * speed;
    let sat = center + Vec2::new(angle.cos() * orbit_r, angle.sin() * orbit_r);
    painter.circle_filled(sat, 4.5 + lvl * 2.5, Color32::WHITE.gamma_multiply(0.92));
    painter.circle_filled(sat, 8.5 + lvl * 3.0, primary.gamma_multiply(0.35));

    // Rim stroke
    painter.circle_stroke(center, r, Stroke::new(2.5_f32, primary.gamma_multiply(0.9)));
}

fn paint_face(
    painter: &egui::Painter,
    center: Pos2,
    r: f32,
    state: &str,
    emotion: &str,
    lvl: f32,
    t: f32,
    primary: Color32,
    secondary: Color32,
) {
    let s = r / 68.0; // match 180x180 design space proportions (head r=68)
    let bob_y = if state == "speaking" {
        (t * 10.0).sin() * 2.0 * s
    } else {
        (t * 1.5).sin() * 1.5 * s
    };
    let c = center + Vec2::new(0.0, bob_y);

    // Head body + rim
    painter.circle_filled(c, r, Color32::from_rgb(0x16, 0x24, 0x3b));
    painter.circle_filled(c, r * 0.94, secondary.gamma_multiply(0.18));
    painter.circle_stroke(c, r, Stroke::new(3.0_f32, primary.gamma_multiply(0.92)));

    // Forehead sheen
    painter.circle_filled(
        c + Vec2::new(-20.0 * s, -34.0 * s),
        14.0 * s,
        Color32::from_rgba_unmultiplied(0xff, 0xff, 0xff, 0x18),
    );

    // Periodic blink every ~4.2s
    let blink_phase = t % 4.2;
    let blink_scale = if blink_phase > 4.02 { 0.14 } else { 1.0 };

    let eye_rx = match emotion {
        "surprised" => 9.8 * s,
        "excited" => 9.2 * s,
        _ => 8.2 * s,
    };
    let eye_ry = match (state, emotion) {
        (_, "surprised") => 12.0 * s,
        ("listening", _) => 11.0 * s,
        (_, "happy") => 8.2 * s,
        (_, "sad") => 7.8 * s,
        _ => 10.0 * s,
    } * blink_scale;

    let ink = Color32::from_rgb(0xf2, 0xf7, 0xff);
    let left_eye = c + Vec2::new(-26.0 * s, -5.0 * s);
    let right_eye = c + Vec2::new(26.0 * s, -5.0 * s);

    // Brows
    let (lb_a, lb_b, rb_a, rb_b) = match emotion {
        "happy" | "excited" => (
            Vec2::new(-38.0, -24.0),
            Vec2::new(-14.0, -26.0),
            Vec2::new(14.0, -26.0),
            Vec2::new(38.0, -24.0),
        ),
        "sad" => (
            Vec2::new(-38.0, -19.0),
            Vec2::new(-14.0, -26.0),
            Vec2::new(14.0, -26.0),
            Vec2::new(38.0, -19.0),
        ),
        "curious" => (
            Vec2::new(-38.0, -22.0),
            Vec2::new(-14.0, -24.0),
            Vec2::new(14.0, -28.0),
            Vec2::new(38.0, -25.0),
        ),
        "surprised" => (
            Vec2::new(-39.0, -29.0),
            Vec2::new(-13.0, -31.0),
            Vec2::new(13.0, -31.0),
            Vec2::new(39.0, -29.0),
        ),
        _ => (
            Vec2::new(-38.0, -23.0),
            Vec2::new(-14.0, -24.0),
            Vec2::new(14.0, -24.0),
            Vec2::new(38.0, -23.0),
        ),
    };
    let brow_stroke = Stroke::new((3.4 * s).max(1.8), primary.gamma_multiply(0.95));
    painter.line_segment([c + lb_a * s, c + lb_b * s], brow_stroke);
    painter.line_segment([c + rb_a * s, c + rb_b * s], brow_stroke);

    // Eyes
    for eye_c in [left_eye, right_eye] {
        paint_ellipse(painter, eye_c, eye_rx, eye_ry.max(1.5), ink);
        if blink_scale > 0.5 {
            painter.circle_filled(
                eye_c + Vec2::new(2.8 * s, -3.4 * s),
                2.6 * s,
                primary,
            );
        }
    }

    // Blush for happy/excited
    if matches!(emotion, "happy" | "excited") {
        let blush = Color32::from_rgba_unmultiplied(0xff, 0x80, 0x99, 0x45);
        paint_ellipse(painter, c + Vec2::new(-40.0 * s, 10.0 * s), 8.5 * s, 4.8 * s, blush);
        paint_ellipse(painter, c + Vec2::new(40.0 * s, 10.0 * s), 8.5 * s, 4.8 * s, blush);
    }

    // Mouth
    let mouth_c = c + Vec2::new(0.0, 22.0 * s);
    let mouth_stroke = Stroke::new((3.6 * s).max(2.0), ink);
    let open = if state == "speaking" {
        (lvl * 16.0 + (t * 14.0).sin().abs() * 5.0).clamp(2.5, 16.0)
    } else {
        0.0
    };

    if state == "speaking" && open > 4.0 {
        paint_ellipse(painter, mouth_c, 13.5 * s, open * 0.58 * s, primary.gamma_multiply(0.85));
    } else if emotion == "surprised" {
        paint_ellipse(painter, mouth_c, 7.5 * s, 8.8 * s, primary.gamma_multiply(0.85));
    } else {
        let curve = match emotion {
            "happy" => 11.0,
            "excited" => 14.5,
            "sad" => -9.0,
            "curious" | "thinking" | "working" => 2.0,
            _ => match state {
                "error" => -8.0,
                "listening" => 6.0,
                _ => 5.0,
            },
        };
        let pts: Vec<Pos2> = (0..=12)
            .map(|i| {
                let u = (i as f32 / 12.0) * 2.0 - 1.0; // -1..1
                let x = u * 19.0 * s;
                let y = (1.0 - u * u) * curve * s;
                let tilt = if emotion == "curious" { -u * 3.0 * s } else { 0.0 };
                mouth_c + Vec2::new(x, y + tilt)
            })
            .collect();
        painter.add(egui::Shape::line(pts, mouth_stroke));
    }

    // Floating thinking dots when working
    if matches!(state, "processing" | "working") {
        for i in 0..3 {
            let phase = (t * 4.5 + i as f32 * 0.7).sin() * 0.5 + 0.5;
            let dot_pos = c + Vec2::new((36.0 + i as f32 * 12.0) * s, (-36.0 - i as f32 * 6.0) * s);
            painter.circle_filled(
                dot_pos,
                (3.5 + phase * 2.5) * s,
                primary.gamma_multiply(0.55 + phase * 0.45),
            );
        }
    }
}

fn paint_ellipse(painter: &egui::Painter, center: Pos2, rx: f32, ry: f32, color: Color32) {
    let steps = 20;
    let pts: Vec<Pos2> = (0..steps)
        .map(|i| {
            let a = (i as f32 / steps as f32) * std::f32::consts::TAU;
            center + Vec2::new(a.cos() * rx, a.sin() * ry)
        })
        .collect();
    painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
}
