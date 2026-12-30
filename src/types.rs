use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TimerStatus {
    #[default]
    Running,
    Paused,
    Ringing,
    Dismissed,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Timer {
    pub id: String,
    pub label: String,
    pub duration_secs: u64,
    pub remaining_secs: u64,
    pub status: TimerStatus,
    pub created_at_unix: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Alarm {
    pub id: String,
    pub label: String,
    pub hour: u8,
    pub minute: u8,
    pub enabled: bool,
    pub days: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceState {
    pub brightness_pct: u8,
    pub volume_pct: u8,
    pub speaker_muted: bool,
    pub mic_muted: bool,
    pub dnd: bool,
    pub night_mode: bool,
}

impl Default for DeviceState {
    fn default() -> Self {
        Self {
            brightness_pct: 75,
            volume_pct: 60,
            speaker_muted: false,
            mic_muted: false,
            dnd: false,
            night_mode: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SmartEntity {
    pub entity_id: String,
    pub domain: String,
    pub name: String,
    pub room: String,
    pub state: String,
    pub attributes: Value,
}

impl SmartEntity {
    pub fn is_active(&self) -> bool {
        matches!(
            self.state.to_ascii_lowercase().as_str(),
            "on" | "playing" | "cleaning" | "heat" | "cool" | "auto" | "heat_cool"
        )
    }

    pub fn brightness_pct(&self) -> Option<u64> {
        self.attributes
            .get("brightness_pct")
            .and_then(|v| v.as_u64())
            .or_else(|| {
                self.attributes
                    .get("brightness")
                    .and_then(|v| v.as_u64())
                    .map(|b| (b * 100) / 255)
            })
    }

    pub fn temperature_display(&self) -> Option<String> {
        let temp = self
            .attributes
            .get("temperature")
            .or_else(|| self.attributes.get("current_temperature"))
            .and_then(|v| v.as_f64())?;
        let unit = self
            .attributes
            .get("temperature_unit")
            .and_then(|v| v.as_str())
            .unwrap_or("°");
        Some(format!("{temp:.0}{unit}"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ConversationTurn {
    pub id: u64,
    pub role: String,
    pub text: String,
    pub source: String,
    pub timestamp_unix: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct TrainingStatus {
    pub available: bool,
    pub enabled: bool,
    pub clips_count: usize,
    pub disk_mb: f32,
    pub inbox_dir: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AvatarLayers {
    pub idle: Option<String>,
    pub listening: Option<String>,
    pub speaking: Option<String>,
    pub working: Option<String>,
    #[serde(default)]
    pub emotions: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AvatarInfo {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub builtin: bool,
    pub entry: Option<String>,
    pub fps_cap: u32,
    pub description: String,
    pub layers: Option<AvatarLayers>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AvatarsResponse {
    pub active_id: String,
    pub avatars: Vec<AvatarInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AvatarSelectResponse {
    pub active_id: String,
    pub snapshot: UiSnapshot,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiSnapshot {
    pub api_version: u32,
    pub assistant_state: String,
    pub audio_rms_db: f32,
    pub audio_level: f32,
    pub watchdog_health: String,
    pub device: DeviceState,
    pub timers: Vec<Timer>,
    pub alarms: Vec<Alarm>,
    pub entities: Vec<SmartEntity>,
    pub conversation: Vec<ConversationTurn>,
    pub session: String,
    pub uptime_secs: u64,
    pub harness_kind: String,
    pub ha_connected: bool,
    pub ha_url: Option<String>,
    pub media_ducked: bool,
    pub training: TrainingStatus,
    pub active_avatar: String,
    pub avatar_emotion: String,
    #[serde(default)]
    pub ambient_lux: Option<f32>,
    #[serde(default)]
    pub suggested_theme: Option<String>,
}

impl Default for UiSnapshot {
    fn default() -> Self {
        Self {
            api_version: 1,
            assistant_state: "idle".to_string(),
            audio_rms_db: -60.0,
            audio_level: 0.0,
            watchdog_health: "unknown".to_string(),
            device: DeviceState::default(),
            timers: Vec::new(),
            alarms: Vec::new(),
            entities: Vec::new(),
            conversation: Vec::new(),
            session: "assistant".to_string(),
            uptime_secs: 0,
            harness_kind: "stdio_cli".to_string(),
            ha_connected: false,
            ha_url: None,
            media_ducked: false,
            training: TrainingStatus::default(),
            active_avatar: "orb".to_string(),
            avatar_emotion: "neutral".to_string(),
            ambient_lux: None,
            suggested_theme: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct WakeSamplesResponse {
    pub dir: String,
    pub total: usize,
    pub wake_count: usize,
    pub neg_count: usize,
    pub recent: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct WakeRecordResponse {
    pub ok: bool,
    pub path: Option<String>,
    pub error: Option<String>,
    pub wake_count: usize,
    pub neg_count: usize,
    pub total: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WsEvent {
    Snapshot {
        snapshot: UiSnapshot,
    },
    AudioTick {
        #[serde(default)]
        audio_rms_db: f32,
        #[serde(default)]
        audio_level: f32,
        #[serde(default)]
        assistant_state: String,
        #[serde(default)]
        watchdog_health: String,
        #[serde(default)]
        avatar_emotion: Option<String>,
    },
    HarnessDelta {
        #[serde(default)]
        turn_id: u64,
        #[serde(default)]
        delta: String,
    },
    HarnessDone {
        #[serde(default)]
        turn_id: u64,
        #[serde(default)]
        reply: String,
    },
    TimerRinging {
        timer: Timer,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SnapshotEnvelope {
    pub snapshot: UiSnapshot,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PromptResponse {
    pub handled_locally: bool,
    pub reply: String,
    pub snapshot: UiSnapshot,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct WakeActionResponse {
    pub assistant_state: String,
    pub changed: bool,
    pub snapshot: UiSnapshot,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct TimerResponse {
    pub timer: Timer,
    pub snapshot: UiSnapshot,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DeleteTimerResponse {
    pub deleted: String,
    pub snapshot: UiSnapshot,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SmartHomeActionResponse {
    pub ok: bool,
    pub message: String,
    pub snapshot: UiSnapshot,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SessionSwitchResponse {
    pub ok: bool,
    pub target: String,
    pub dry_run: bool,
    pub steps: Vec<String>,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct TrainingToggleResponse {
    pub training: TrainingStatus,
    pub snapshot: UiSnapshot,
}
