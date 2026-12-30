use eframe::egui::{self, Color32, CornerRadius, Stroke, Visuals};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Auto,
    Night,
    Day,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedTheme {
    Night,
    Day,
}

impl ThemeMode {
    pub fn resolve(self, suggested: Option<&str>, local_hour: u32) -> ResolvedTheme {
        match self {
            ThemeMode::Night => ResolvedTheme::Night,
            ThemeMode::Day => ResolvedTheme::Day,
            ThemeMode::Auto => match suggested.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
                Some("day") => ResolvedTheme::Day,
                Some("night") => ResolvedTheme::Night,
                _ => {
                    if (6..18).contains(&local_hour) {
                        ResolvedTheme::Day
                    } else {
                        ResolvedTheme::Night
                    }
                }
            },
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::Auto => "Auto",
            ThemeMode::Night => "Night",
            ThemeMode::Day => "Day",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub is_day: bool,
    pub bg: Color32,
    pub bg_deep: Color32,
    pub mountain_far: Color32,
    pub mountain_mid: Color32,
    pub mountain_near: Color32,
    pub surface: Color32,
    pub surface_strong: Color32,
    pub surface_subtle: Color32,
    pub nav_bg: Color32,
    pub border: Color32,
    pub border_bright: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub accent_deep: Color32,
    pub violet: Color32,
    pub ok: Color32,
    pub warn: Color32,
    pub warn_text: Color32,
    pub danger: Color32,
    pub danger_text: Color32,
    pub track: Color32,
    pub user_bubble: Color32,
    pub assistant_bubble: Color32,
}

impl Palette {
    pub fn for_theme(theme: ResolvedTheme) -> Self {
        match theme {
            ResolvedTheme::Night => Self {
                is_day: false,
                bg: Color32::from_rgb(0x0f, 0x17, 0x26),
                bg_deep: Color32::from_rgb(0x07, 0x0b, 0x14),
                mountain_far: Color32::from_rgba_unmultiplied(0x1f, 0x2e, 0x4a, 0x5c),
                mountain_mid: Color32::from_rgba_unmultiplied(0x16, 0x22, 0x39, 0x7a),
                mountain_near: Color32::from_rgba_unmultiplied(0x0b, 0x11, 0x1e, 0x99),
                surface: Color32::from_rgba_unmultiplied(0x1b, 0x27, 0x3d, 0xcc),
                surface_strong: Color32::from_rgba_unmultiplied(0x26, 0x35, 0x52, 0xe0),
                surface_subtle: Color32::from_rgba_unmultiplied(0xff, 0xff, 0xff, 0x10),
                nav_bg: Color32::from_rgba_unmultiplied(0x0d, 0x14, 0x22, 0xe8),
                border: Color32::from_rgba_unmultiplied(0xff, 0xff, 0xff, 0x1e),
                border_bright: Color32::from_rgba_unmultiplied(0x72, 0xc2, 0xff, 0x8c),
                text: Color32::from_rgb(0xf5, 0xf8, 0xff),
                muted: Color32::from_rgb(0x9e, 0xb0, 0xcc),
                accent: Color32::from_rgb(0x5c, 0xb8, 0xff),
                accent_deep: Color32::from_rgb(0x2b, 0x7f, 0xff),
                violet: Color32::from_rgb(0x7b, 0x6b, 0xff),
                ok: Color32::from_rgb(0x3d, 0xdc, 0x97),
                warn: Color32::from_rgb(0xff, 0xbe, 0x5c),
                warn_text: Color32::from_rgb(0xff, 0xf3, 0xd6),
                danger: Color32::from_rgb(0xff, 0x55, 0x70),
                danger_text: Color32::from_rgb(0xff, 0xd9, 0xdf),
                track: Color32::from_rgba_unmultiplied(0xff, 0xff, 0xff, 0x28),
                user_bubble: Color32::from_rgba_unmultiplied(0x2b, 0x7f, 0xff, 0x42),
                assistant_bubble: Color32::from_rgba_unmultiplied(0x1f, 0x2d, 0x47, 0xd8),
            },
            ResolvedTheme::Day => Self {
                is_day: true,
                bg: Color32::from_rgb(0xed, 0xf2, 0xf5),
                bg_deep: Color32::from_rgb(0xe0, 0xe7, 0xee),
                mountain_far: Color32::from_rgba_unmultiplied(0x9a, 0xae, 0xc2, 0x44),
                mountain_mid: Color32::from_rgba_unmultiplied(0x7d, 0x93, 0xaa, 0x4d),
                mountain_near: Color32::from_rgba_unmultiplied(0x5f, 0x76, 0x8f, 0x47),
                surface: Color32::from_rgba_unmultiplied(0xff, 0xff, 0xff, 0xc2),
                surface_strong: Color32::from_rgba_unmultiplied(0xff, 0xff, 0xff, 0xe8),
                surface_subtle: Color32::from_rgba_unmultiplied(0x18, 0x2a, 0x40, 0x10),
                nav_bg: Color32::from_rgba_unmultiplied(0xf7, 0xfa, 0xfc, 0xec),
                border: Color32::from_rgba_unmultiplied(0x18, 0x2a, 0x40, 0x24),
                border_bright: Color32::from_rgba_unmultiplied(0x22, 0x74, 0xc2, 0x8c),
                text: Color32::from_rgb(0x15, 0x20, 0x30),
                muted: Color32::from_rgb(0x4b, 0x5c, 0x73),
                accent: Color32::from_rgb(0x1d, 0x78, 0xc2),
                accent_deep: Color32::from_rgb(0x15, 0x5e, 0xa1),
                violet: Color32::from_rgb(0x58, 0x52, 0xc4),
                ok: Color32::from_rgb(0x14, 0x9e, 0x67),
                warn: Color32::from_rgb(0xd9, 0x82, 0x12),
                warn_text: Color32::from_rgb(0x7a, 0x47, 0x00),
                danger: Color32::from_rgb(0xc8, 0x2e, 0x48),
                danger_text: Color32::from_rgb(0x8c, 0x16, 0x2b),
                track: Color32::from_rgba_unmultiplied(0x18, 0x2a, 0x40, 0x2b),
                user_bubble: Color32::from_rgba_unmultiplied(0x1d, 0x78, 0xc2, 0x29),
                assistant_bubble: Color32::from_rgba_unmultiplied(0xff, 0xff, 0xff, 0xd8),
            },
        }
    }

    pub fn apply_to_egui(&self, ctx: &egui::Context) {
        let mut visuals = if self.is_day {
            Visuals::light()
        } else {
            Visuals::dark()
        };
        visuals.panel_fill = self.bg;
        visuals.window_fill = self.surface_strong;
        visuals.faint_bg_color = self.surface_subtle;
        visuals.extreme_bg_color = if self.is_day {
            Color32::from_rgb(0xfb, 0xfd, 0xff)
        } else {
            self.bg_deep
        };
        visuals.override_text_color = Some(self.text);
        visuals.selection.bg_fill = self.accent_deep;
        visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);

        let r = CornerRadius::same(12);
        visuals.widgets.noninteractive.bg_fill = self.surface;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.border);
        visuals.widgets.noninteractive.corner_radius = r;
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, self.text);

        visuals.widgets.inactive.bg_fill = self.surface;
        visuals.widgets.inactive.weak_bg_fill = self.surface;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, self.border);
        visuals.widgets.inactive.corner_radius = r;
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, self.text);

        visuals.widgets.hovered.bg_fill = self.surface_strong;
        visuals.widgets.hovered.weak_bg_fill = self.surface_strong;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.2_f32, self.border_bright);
        visuals.widgets.hovered.corner_radius = r;
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, self.text);

        visuals.widgets.active.bg_fill = self.accent.gamma_multiply(0.28);
        visuals.widgets.active.weak_bg_fill = self.accent.gamma_multiply(0.28);
        visuals.widgets.active.bg_stroke = Stroke::new(1.5_f32, self.accent);
        visuals.widgets.active.corner_radius = r;
        visuals.widgets.active.fg_stroke = Stroke::new(1.2_f32, self.text);

        visuals.widgets.open.bg_fill = self.surface_strong;
        visuals.widgets.open.corner_radius = r;

        ctx.set_visuals(visuals);
    }
}

pub fn emotion_colors(emotion: &str, state: &str) -> (Color32, Color32) {
    match state.trim().to_ascii_lowercase().as_str() {
        "listening" => {
            return (
                Color32::from_rgb(0x3d, 0xdc, 0x97),
                Color32::from_rgb(0x5c, 0xb8, 0xff),
            );
        }
        "speaking" => {
            return (
                Color32::from_rgb(0x8e, 0x7d, 0xff),
                Color32::from_rgb(0x5c, 0xb8, 0xff),
            );
        }
        "processing" | "working" => {
            return (
                Color32::from_rgb(0xff, 0xbe, 0x5c),
                Color32::from_rgb(0x5c, 0xb8, 0xff),
            );
        }
        "error" => {
            return (
                Color32::from_rgb(0xff, 0x55, 0x70),
                Color32::from_rgb(0xff, 0x8a, 0x65),
            );
        }
        _ => {}
    }

    match emotion.trim().to_ascii_lowercase().as_str() {
        "happy" | "excited" => (
            Color32::from_rgb(0xff, 0xbe, 0x5c),
            Color32::from_rgb(0xff, 0x9a, 0x3c),
        ),
        "curious" | "thinking" => (
            Color32::from_rgb(0x63, 0xe2, 0xea),
            Color32::from_rgb(0x5c, 0xb8, 0xff),
        ),
        "sad" => (
            Color32::from_rgb(0x6d, 0x8d, 0xb8),
            Color32::from_rgb(0x4e, 0x64, 0x87),
        ),
        "surprised" => (
            Color32::from_rgb(0xff, 0x6e, 0x5a),
            Color32::from_rgb(0xe0, 0x4a, 0x3f),
        ),
        "working" => (
            Color32::from_rgb(0x3d, 0xdc, 0x97),
            Color32::from_rgb(0x38, 0xbd, 0xf8),
        ),
        _ => (
            Color32::from_rgb(0x5c, 0xb8, 0xff),
            Color32::from_rgb(0x7b, 0x6b, 0xff),
        ),
    }
}

pub fn paint_shuimo_backdrop(painter: &egui::Painter, rect: egui::Rect, p: &Palette) {
    painter.rect_filled(rect, 0.0, p.bg);

    // Subtle radial-like glow in upper left
    let glow_center = egui::pos2(rect.left() + rect.width() * 0.16, rect.top() + rect.height() * 0.12);
    let glow_r = rect.width().max(rect.height()) * 0.55;
    let glow_color = if p.is_day {
        Color32::from_rgba_unmultiplied(0xff, 0xff, 0xff, 0x50)
    } else {
        Color32::from_rgba_unmultiplied(0x1e, 0x34, 0x5e, 0x40)
    };
    painter.circle_filled(glow_center, glow_r * 0.72, glow_color);
    painter.circle_filled(glow_center, glow_r * 0.42, glow_color);

    // Layered shanshui ink-wash mountain silhouettes along the bottom edge
    let w = rect.width();
    let base_y = rect.bottom();
    let layers: [(Color32, &[(f32, f32)]); 3] = [
        (
            p.mountain_far,
            &[
                (0.00, 0.24),
                (0.14, 0.34),
                (0.28, 0.22),
                (0.45, 0.39),
                (0.62, 0.25),
                (0.79, 0.36),
                (0.92, 0.23),
                (1.00, 0.27),
            ],
        ),
        (
            p.mountain_mid,
            &[
                (0.00, 0.16),
                (0.18, 0.26),
                (0.36, 0.14),
                (0.54, 0.25),
                (0.72, 0.16),
                (0.88, 0.28),
                (1.00, 0.19),
            ],
        ),
        (
            p.mountain_near,
            &[
                (0.00, 0.11),
                (0.22, 0.16),
                (0.42, 0.08),
                (0.64, 0.14),
                (0.82, 0.09),
                (1.00, 0.13),
            ],
        ),
    ];

    for (color, profile) in layers {
        let mut pts = Vec::with_capacity(profile.len() + 2);
        pts.push(egui::pos2(rect.left(), base_y));
        for &(nx, ny) in profile {
            pts.push(egui::pos2(rect.left() + nx * w, base_y - ny * rect.height()));
        }
        pts.push(egui::pos2(rect.right(), base_y));
        painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
    }
}
