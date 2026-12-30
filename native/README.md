# deck-assistant-ui-native

Lightweight, pure-native Linux frontend (`eframe` + `egui`, zero browser engine) for [`deck-assistantd`](../deck-assistant). Connects directly over HTTP and WebSocket with a dark *shuimo* midnight-indigo (`#0f1726`) and Day paper-ink (`#edf2f5`) theme.

## Build

Default build enables X11 (works cleanly on X11 and XWayland without `wayland-client.pc`):

```sh
cargo build --release
```

To also enable native Wayland support (requires `libwayland-client` at runtime):

```sh
cargo build --release --features wayland
```

## Usage

```sh
# Connect to local daemon (default http://127.0.0.1:8930)
./target/release/deck-assistant-ui-native

# Custom daemon URL (or set DECK_API_BASE)
./target/release/deck-assistant-ui-native --api http://192.168.1.50:8930

# Borderless kiosk mode for smart displays
./target/release/deck-assistant-ui-native --kiosk

# Windowed custom size
./target/release/deck-assistant-ui-native --size 1024x600

# Benchmark rendering throughput and time-to-first-frame
./target/release/deck-assistant-ui-native --bench-secs 5
```

`--bench-secs N` renders continuously for `N` seconds, prints:

```text
BENCH frames=<count> avg_fps=<fps> ttff_ms=<ms> elapsed_secs=<s>
```

and exits cleanly.

## Views

- **Ambient:** Clock, date, circular active avatar (`image_layers` portraits from `/avatars/{id}/...` with emotion-tinted glow and speaking pulse, or procedural `orb`/`face` fallback), mic level meter, weather summary, and next-timer card.
- **Home:** Smart-home entity grid with one-tap toggle.
- **Timers:** Quick presets (`1m`, `5m`, `10m`, `15m`), custom timer creation, and pause/resume/dismiss/delete controls.
- **Assistant:** Compact avatar preview, live streaming conversation history, prompt input, and Wake trigger.
- **Settings:** Brightness/volume sliders, Mic Mute / DND / Dim Screen toggles, Theme (`Auto`/`Night`/`Day` obeying `snapshot.suggested_theme`), ambient lux readout, Avatar Picker (`orb`, `face`, `huahua`, `huahua-three`, `huahua-bevy`), and Emotion Preview pills.

> **Note:** 3D web avatars (`huahua-three`, `huahua-bevy`) require a browser or native companion; selecting them here previews the procedural fallback while still persisting the selection on the daemon.
