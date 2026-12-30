# 花花 · 武侠灵枢中枢 (Huahua Wuxia UI)

Snapshot of the live wuxia *shuimo* frontend currently served on `:8950` (`DECK_KIOSK=huahua`).

## Contents

- `static/index.html`, `static/style.css`, `static/app.js` — frontend markup, styling, and WebSocket/polling client.
- `static/fonts/MaShanZheng-Regular.ttf`, `static/fonts/ZCOOLXiaoWei-Regular.ttf` — bundled Chinese calligraphy fonts (SIL Open Font License).
- `huahua-ui-bridge.py` — pure-stdlib HTTP + RFC6455 WebSocket bridge serving `static/` and `/api/state` backed by the live daemon snapshot (`:8930/api/snapshot`) and TTS SSE events (`:8931/events`), without duplicating mic/wake/TTS.
- `huahua-ui.service` — systemd user unit for the bridge (`127.0.0.1:8950`).
- `deck-kiosk-launch` — kiosk launcher supporting `DECK_KIOSK=huahua|native|chromium|firefox`.

## Run

```bash
HUAHUA_STATIC_DIR="$PWD/huahua-wuxia/static" python3 -u huahua-wuxia/huahua-ui-bridge.py
```

Environment overrides: `HUAHUA_UI_HOST` (`127.0.0.1`), `HUAHUA_UI_PORT` (`8950`), `HUAHUA_STATIC_DIR`, `DECK_SNAPSHOT_URL`, `DECK_EVENTS_URL`, `HUAHUA_WEATHER_CITY`, `HUAHUA_WEATHER_LAT`, `HUAHUA_WEATHER_LON`.
