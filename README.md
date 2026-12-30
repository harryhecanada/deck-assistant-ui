# deck-assistant-ui

Default Rust + Leptos (CSR) WASM frontend for the Steam Deck 7-inch `1280×800` smart display, speaking `deck-assistantd` HTTP & WebSocket API **v1**.

> Replaces the earlier static JavaScript frontend as the default `deck-assistant-ui` repo. Alternate frontends (such as `huahua`) can continue speaking the same HTTP/WS API v1 contract.

## Prerequisites

- Rust with the `wasm32-unknown-unknown` target:
  ```bash
  rustup target add wasm32-unknown-unknown
  ```
- [Trunk](https://trunkrs.dev/):
  ```bash
  cargo install trunk
  ```

## Local Development & Preview

Run a local dev server pointed at your Steam Deck daemon:

```bash
trunk serve
```

Then open:

```text
http://127.0.0.1:8080/?api=http://steamdeck.local:8930
```

The API base URL is persisted in `localStorage` under `deckApiBase`. To revert to same-origin mode:

```text
http://127.0.0.1:8080/?api=reset
```

## Production Build

```bash
trunk build --release
```

Output is written to `dist/`.

## Deploy to Steam Deck

```bash
./scripts/deploy-to-deck.sh
```

This builds `dist/` with `trunk build --release` and syncs it to `steamdeck:.local/share/deck-assistant/ui/` via `rsync -az --delete`. Because `deck-assistantd` serves static UI assets with `Cache-Control: no-cache`, no daemon restart is required.

## Views

- **Ambient**: Large live clock & date, assistant state pill, auto-scaling mic level bar, active timer count, weather entity summary, and Wake button.
- **Home**: Domain filter pills (All, Lights, Switches, Climate, Vacuum, Media, Scripts) with paginated big-card grid (6 cards per page) wired to `POST /api/smarthome/action`.
- **Timers**: Quick presets (+1m, +5m, +10m, +15m, +30m), custom label/minutes input, and active timer cards with Pause/Resume/Dismiss/Delete.
- **Assistant**: Scrollable conversation log with live streaming delta preview, Wake button, mic meter, text prompt input, and Wake Word Studio (sample counts + Record Wake / Record Noise).
- **Settings**: Brightness & Volume sliders, Mic Mute / DND / Night Mode toggles, Home Assistant connection status & entity count, and Switch to Game Mode (`gamescope`) / Desktop (`plasma`).
