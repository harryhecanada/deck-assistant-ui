#!/usr/bin/env python3
"""Pure-stdlib UI bridge for the original Huahua Wuxia frontend (~/huahua/static).

Serves:
  GET /              -> ~/huahua/static/index.html
  GET /static/<file> -> ~/huahua/static/<file> (path-traversal safe)
  GET /api/state     -> live JSON state matching ~/huahua/static/app.js
  GET /health        -> {"ok": true}
  GET /ws            -> RFC6455 WebSocket push for instant wake/state updates

Reads from the existing live services without duplicating mic/wake/TTS:
  - http://127.0.0.1:8930/api/snapshot (deck-assistantd)
  - http://127.0.0.1:8931/events       (deck-tts-server SSE from sidecar.py)
"""
from __future__ import annotations

import base64
import datetime
import glob
import hashlib
import http.server
import json
import mimetypes
import os
import socket
import socketserver
import struct
import subprocess
import threading
import time
import urllib.parse
import urllib.request
from pathlib import Path
from typing import Any

HOST = os.environ.get("HUAHUA_UI_HOST", "127.0.0.1")
PORT = int(os.environ.get("HUAHUA_UI_PORT", "8950"))
STATIC_DIR = Path(os.environ.get("HUAHUA_STATIC_DIR", str(Path.home() / "huahua" / "static"))).resolve()
SNAPSHOT_URL = os.environ.get("DECK_SNAPSHOT_URL", "http://127.0.0.1:8930/api/snapshot")
EVENTS_URL = os.environ.get("DECK_EVENTS_URL", "http://127.0.0.1:8931/events")
WEATHER_CITY = os.environ.get("HUAHUA_WEATHER_CITY", "温哥华")
WEATHER_LAT = float(os.environ.get("HUAHUA_WEATHER_LAT", "49.2827"))
WEATHER_LON = float(os.environ.get("HUAHUA_WEATHER_LON", "-123.1207"))

ASSISTANT_NAME = "花花"
WAKE_WORD = "花花"
DEFAULT_REPLY = f"云山静候，轻唤「{WAKE_WORD}」即可传令。"

WS_GUID = "258EAFA5-E914-47DA-95AB-C5AB0DC85B11"

STATUS_LABELS = {
    "idle": "静候唤名",
    "awake": "剑意初醒",
    "listening": "倾听中",
    "thinking": "思索中",
    "speaking": "回答中",
}

HA_WEATHER_ZH = {
    "clear-night": "晴夜",
    "cloudy": "阴",
    "exceptional": "异常天气",
    "fog": "雾",
    "hail": "冰雹",
    "lightning": "雷电",
    "lightning-rainy": "雷阵雨",
    "partlycloudy": "多云",
    "pouring": "大雨",
    "rainy": "小雨",
    "snowy": "小雪",
    "snowy-rainy": "雨夹雪",
    "sunny": "晴",
    "windy": "大风",
    "windy-variant": "强风多云",
    "unavailable": "暂不可用",
    "unknown": "探查中",
}

MIME_MAP = {
    ".html": "text/html; charset=utf-8",
    ".css": "text/css; charset=utf-8",
    ".js": "application/javascript; charset=utf-8",
    ".json": "application/json; charset=utf-8",
    ".svg": "image/svg+xml",
    ".png": "image/png",
    ".jpg": "image/jpeg",
    ".jpeg": "image/jpeg",
    ".webp": "image/webp",
    ".ico": "image/x-icon",
    ".ttf": "font/ttf",
    ".otf": "font/otf",
    ".woff": "font/woff",
    ".woff2": "font/woff2",
}


def _read_text(path: Path) -> str | None:
    try:
        return path.read_text(encoding="utf-8").strip()
    except Exception:
        return None


def read_battery() -> tuple[int | None, bool, str]:
    cap_str = _read_text(Path("/sys/class/power_supply/BAT1/capacity"))
    status_raw = _read_text(Path("/sys/class/power_supply/BAT1/status")) or "Unknown"
    ac_str = _read_text(Path("/sys/class/power_supply/ACAD/online"))

    pct = int(cap_str) if cap_str and cap_str.isdigit() else None
    ac_online = ac_str == "1" if ac_str is not None else (status_raw in ("Charging", "Full", "Not charging"))
    status_map = {
        "Charging": "插电充电中",
        "Full": "已充满·插电",
        "Not charging": "常开插电中",
        "Discharging": "电池供电",
    }
    return pct, ac_online, status_map.get(status_raw, status_raw)


def read_temperature_c() -> float | None:
    preferred = ("k10temp", "amdgpu", "steamdeck_hwmon", "acpitz")
    found: dict[str, float] = {}
    for name_path in glob.glob("/sys/class/hwmon/hwmon*/name"):
        hw_dir = Path(name_path).parent
        name = _read_text(Path(name_path)) or ""
        if name in preferred:
            for temp_file in sorted(hw_dir.glob("temp*_input")):
                val = _read_text(temp_file)
                if val and val.lstrip("-").isdigit():
                    c = int(val) / 1000.0
                    if 5.0 < c < 120.0:
                        found[name] = round(c, 1)
                        break
    for key in preferred:
        if key in found:
            return found[key]
    tz = _read_text(Path("/sys/class/thermal/thermal_zone0/temp"))
    if tz and tz.isdigit():
        return round(int(tz) / 1000.0, 1)
    return None


def read_uptime_str() -> str:
    raw = _read_text(Path("/proc/uptime"))
    if not raw:
        return ""
    try:
        secs = max(0, int(float(raw.split()[0])))
    except Exception:
        return ""
    days, rem = divmod(secs, 86400)
    hours, rem = divmod(rem, 3600)
    mins = rem // 60
    if days > 0:
        return f"{days}天{hours}时"
    if hours > 0:
        return f"{hours}时{mins}分"
    return f"{mins}分钟"


def read_wifi() -> tuple[bool, str, int | None]:
    try:
        res = subprocess.run(
            ["nmcli", "-t", "-f", "ACTIVE,SSID,SIGNAL", "dev", "wifi", "list", "--rescan", "no"],
            capture_output=True,
            text=True,
            timeout=2.5,
            check=False,
        )
        if res.returncode == 0:
            for line in res.stdout.splitlines():
                parts = line.split(":")
                if len(parts) >= 3 and parts[0] == "yes":
                    ssid = parts[1] or "已连接"
                    sig = int(parts[2]) if parts[2].isdigit() else None
                    return True, ssid, sig
    except Exception:
        pass
    for p in glob.glob("/sys/class/net/wl*/operstate"):
        if _read_text(Path(p)) == "up":
            return True, "WiFi 已连", None
    return False, "未连接", None


def map_assistant_status(raw: str | None) -> str:
    val = (raw or "").strip().lower()
    if val in ("awake", "wake"):
        return "awake"
    if val in ("listening", "listen", "recording", "speech_start"):
        return "listening"
    if val in ("thinking", "working", "processing", "transcript"):
        return "thinking"
    if val in ("speaking", "speak", "reply"):
        return "speaking"
    return "idle"


def _is_default_english_greeting(text: str) -> bool:
    low = text.strip().lower()
    return low.startswith("deck assistant ready") or 'say "hey deck"' in low


class WSClient:
    def __init__(self, conn: socket.socket) -> None:
        self.conn = conn
        self.lock = threading.Lock()
        self.closed = False

    def send_frame(self, opcode: int, payload: bytes) -> bool:
        if self.closed:
            return False
        length = len(payload)
        if length < 126:
            header = struct.pack("!BB", 0x80 | opcode, length)
        elif length < 65536:
            header = struct.pack("!BBH", 0x80 | opcode, 126, length)
        else:
            header = struct.pack("!BBQ", 0x80 | opcode, 127, length)
        try:
            with self.lock:
                self.conn.sendall(header + payload)
            return True
        except Exception:
            self.closed = True
            return False

    def send_json(self, obj: dict[str, Any]) -> bool:
        return self.send_frame(0x1, json.dumps(obj, ensure_ascii=False).encode("utf-8"))

    def close(self) -> None:
        if not self.closed:
            self.closed = True
            try:
                self.conn.close()
            except Exception:
                pass


class BridgeState:
    def __init__(self) -> None:
        self._lock = threading.Lock()
        self._ws_lock = threading.Lock()
        self._ws_clients: list[WSClient] = []

        self._snapshot: dict[str, Any] = {}
        self._snapshot_ok = False
        self._sse_status: str | None = None
        self._sse_status_ts = 0.0
        self._sse_user_text = ""
        self._sse_reply_text = ""
        self._last_action = ""

        self._wifi_cache: tuple[bool, str, int | None] = (False, "探查中", None)
        self._wifi_ts = 0.0
        self._sys_cache: dict[str, Any] = {
            "battery_pct": None,
            "ac_online": True,
            "charging_status": "未知",
            "temp_c": None,
            "wifi_ssid": "探查中",
            "wifi_signal": None,
            "wifi_connected": False,
            "uptime_str": "",
            "brightness_pct": 70,
        }
        self._sys_ts = 0.0

        self._weather_hl_cache: tuple[float | None, float | None] = (None, None)
        self._weather_hl_ts = 0.0
        self._weather_updated_at = ""
        self._last_sig: tuple[Any, ...] | None = None
        self._last_broadcast_ts = 0.0

    def add_ws(self, client: WSClient) -> None:
        with self._ws_lock:
            self._ws_clients.append(client)
        client.send_json({"type": "snapshot", "data": self.build_state()})

    def remove_ws(self, client: WSClient) -> None:
        with self._ws_lock:
            if client in self._ws_clients:
                self._ws_clients.remove(client)
        client.close()

    def broadcast(self, msg: dict[str, Any]) -> None:
        with self._ws_lock:
            clients = list(self._ws_clients)
        if not clients:
            return
        dead: list[WSClient] = []
        for c in clients:
            if not c.send_json(msg):
                dead.append(c)
        if dead:
            with self._ws_lock:
                for c in dead:
                    if c in self._ws_clients:
                        self._ws_clients.remove(c)
                    c.close()

    def _refresh_system(self, brightness_pct: int) -> dict[str, Any]:
        now = time.monotonic()
        if now - self._sys_ts >= 5.0:
            pct, ac_online, ch_status = read_battery()
            temp_c = read_temperature_c()
            uptime_str = read_uptime_str()
            if now - self._wifi_ts >= 15.0 or self._wifi_ts == 0.0:
                self._wifi_cache = read_wifi()
                self._wifi_ts = now
            wifi_connected, wifi_ssid, wifi_signal = self._wifi_cache
            self._sys_cache = {
                "battery_pct": pct,
                "ac_online": ac_online,
                "charging_status": ch_status,
                "temp_c": temp_c,
                "wifi_ssid": wifi_ssid,
                "wifi_signal": wifi_signal,
                "wifi_connected": wifi_connected,
                "uptime_str": uptime_str,
                "brightness_pct": brightness_pct,
            }
            self._sys_ts = now
        else:
            self._sys_cache["brightness_pct"] = brightness_pct
        return dict(self._sys_cache)

    def _refresh_daily_hl_if_needed(self) -> tuple[float | None, float | None]:
        now = time.monotonic()
        if self._weather_hl_ts > 0 and now - self._weather_hl_ts < 1800.0:
            return self._weather_hl_cache
        self._weather_hl_ts = now
        url = (
            "https://api.open-meteo.com/v1/forecast"
            f"?latitude={WEATHER_LAT}&longitude={WEATHER_LON}"
            "&daily=temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=1"
        )
        try:
            with urllib.request.urlopen(url, timeout=5) as resp:
                data = json.loads(resp.read().decode("utf-8"))
            daily = data.get("daily") or {}
            hi = (daily.get("temperature_2m_max") or [None])[0]
            lo = (daily.get("temperature_2m_min") or [None])[0]
            self._weather_hl_cache = (
                round(float(hi), 1) if hi is not None else None,
                round(float(lo), 1) if lo is not None else None,
            )
        except Exception:
            pass
        return self._weather_hl_cache

    def _extract_weather(self, entities: list[dict[str, Any]]) -> dict[str, Any]:
        w_ent = next(
            (e for e in entities if str(e.get("entity_id", "")).startswith("weather.")),
            None,
        )
        if not w_ent:
            return {
                "city": WEATHER_CITY,
                "temp_c": None,
                "condition": "探查中",
                "high_c": None,
                "low_c": None,
                "humidity": None,
                "wind_kmh": None,
                "cached": not self._snapshot_ok,
                "updated_at": self._weather_updated_at,
            }
        attrs = w_ent.get("attributes") or {}
        state_raw = str(w_ent.get("state") or "unknown").lower()
        temp_raw = attrs.get("temperature")
        hum_raw = attrs.get("humidity")
        wind_raw = attrs.get("wind_speed")

        high_c: float | None = None
        low_c: float | None = None
        forecast = attrs.get("forecast")
        if isinstance(forecast, list) and forecast:
            f0 = forecast[0] if isinstance(forecast[0], dict) else {}
            if f0.get("temperature") is not None:
                high_c = round(float(f0["temperature"]), 1)
            if f0.get("templow") is not None:
                low_c = round(float(f0["templow"]), 1)
        if high_c is None or low_c is None:
            cached_hi, cached_lo = self._weather_hl_cache
            if high_c is None:
                high_c = cached_hi
            if low_c is None:
                low_c = cached_lo

        temp_c = round(float(temp_raw), 1) if isinstance(temp_raw, (int, float)) else None
        if temp_c is not None:
            if high_c is not None and temp_c > high_c:
                high_c = temp_c
            if low_c is not None and temp_c < low_c:
                low_c = temp_c

        return {
            "city": WEATHER_CITY,
            "temp_c": temp_c,
            "condition": HA_WEATHER_ZH.get(state_raw, state_raw),
            "high_c": high_c,
            "low_c": low_c,
            "humidity": int(round(float(hum_raw))) if isinstance(hum_raw, (int, float)) else None,
            "wind_kmh": round(float(wind_raw), 1) if isinstance(wind_raw, (int, float)) else None,
            "cached": state_raw in ("unavailable", "unknown"),
            "updated_at": self._weather_updated_at or datetime.datetime.now().strftime("%H:%M"),
        }

    def _extract_smarthome(self, ha_connected: bool, entities: list[dict[str, Any]]) -> dict[str, Any]:
        lights = [e for e in entities if str(e.get("entity_id", "")).startswith("light.")]
        on_lights = [e for e in lights if e.get("state") == "on"]
        if lights:
            summary = f"灯火 {len(on_lights)}/{len(lights)} 亮"
        elif ha_connected:
            summary = f"已连 {len(entities)} 项"
        else:
            summary = "灵枢待连"
        return {
            "connected": ha_connected,
            "lights_on": len(on_lights),
            "lights_total": len(lights),
            "summary": summary,
            "last_action": self._last_action,
        }

    def _extract_conversation(self, conv: Any) -> tuple[str, str]:
        user_text = ""
        reply_text = ""
        if isinstance(conv, list):
            for entry in conv:
                if not isinstance(entry, dict):
                    continue
                role = entry.get("role")
                text = str(entry.get("text") or "").strip()
                if not text:
                    continue
                if role == "user":
                    user_text = text
                elif role == "assistant" and not _is_default_english_greeting(text):
                    reply_text = text
        return user_text, reply_text

    def build_state(self) -> dict[str, Any]:
        with self._lock:
            snap = dict(self._snapshot)
            snap_ok = self._snapshot_ok
            sse_status = self._sse_status
            sse_status_ts = self._sse_status_ts
            sse_user = self._sse_user_text
            sse_reply = self._sse_reply_text

        entities = snap.get("entities") if isinstance(snap.get("entities"), list) else []
        device = snap.get("device") if isinstance(snap.get("device"), dict) else {}
        ha_connected = bool(snap.get("ha_connected", False))
        brightness_pct = int(device.get("brightness_pct", 70) or 70)
        audio_level = round(float(snap.get("audio_level", 0.0) or 0.0), 4)

        suggested_theme = snap.get("suggested_theme")
        if suggested_theme in ("night", "dark"):
            night_mode = True
        elif suggested_theme in ("day", "light"):
            night_mode = False
        else:
            hour = datetime.datetime.now().hour
            night_mode = hour >= 19 or hour < 7

        # Prefer live SSE status from sidecar, expire stale non-idle after 60s
        now = time.monotonic()
        if sse_status and (sse_status == "idle" or (now - sse_status_ts) < 60.0):
            status = sse_status
        else:
            status = map_assistant_status(snap.get("assistant_state"))

        conv_user, conv_reply = self._extract_conversation(snap.get("conversation"))
        last_user_text = sse_user or conv_user
        last_reply_text = sse_reply or conv_reply or DEFAULT_REPLY

        weather = self._extract_weather(entities)
        system = self._refresh_system(brightness_pct)
        smarthome = self._extract_smarthome(ha_connected, entities)

        return {
            "assistant_name": ASSISTANT_NAME,
            "wake_word": WAKE_WORD,
            "status": status,
            "status_label": STATUS_LABELS.get(status, "静候唤名"),
            "night_mode": night_mode,
            "brightness_pct": brightness_pct,
            "audio_level": audio_level,
            "offline": not (snap_ok and ha_connected),
            "weather": weather,
            "system": system,
            "smarthome": smarthome,
            "music": {
                "playing": False,
                "paused": False,
                "track": "未奏乐",
                "volume": 65,
            },
            "last_user_text": last_user_text,
            "last_reply_text": last_reply_text,
            "updated_at": time.time(),
        }

    def update_snapshot(self, snap: dict[str, Any]) -> None:
        with self._lock:
            self._snapshot = snap
            self._snapshot_ok = True
            self._weather_updated_at = datetime.datetime.now().strftime("%H:%M")
        self._maybe_broadcast(force=False)

    def mark_snapshot_error(self) -> None:
        with self._lock:
            self._snapshot_ok = False

    def handle_sse_event(self, evt: dict[str, Any]) -> None:
        etype = str(evt.get("type") or "").strip().lower()
        text = str(evt.get("text") or "").strip()
        now = time.monotonic()
        emit_wake = False

        with self._lock:
            if etype == "wake":
                self._sse_status = "awake"
                self._sse_status_ts = now
                emit_wake = True
            elif etype in ("listening", "speech_start"):
                self._sse_status = "listening"
                self._sse_status_ts = now
            elif etype == "transcript":
                if evt.get("ok", True) and text:
                    self._sse_user_text = text
                    self._sse_status = "thinking"
                    self._sse_status_ts = now
                else:
                    self._sse_status = "idle"
                    self._sse_status_ts = now
            elif etype == "working":
                self._sse_status = "thinking"
                self._sse_status_ts = now
            elif etype == "reply":
                if text:
                    self._sse_reply_text = text
                self._sse_status = "speaking"
                self._sse_status_ts = now
            elif etype == "speak_start":
                if text:
                    self._sse_reply_text = text
                self._sse_status = "speaking"
                self._sse_status_ts = now
            elif etype == "speak_end":
                # Keep current state until next event (listening or finish) avoids flicker on ACK
                self._sse_status_ts = now
            elif etype == "error":
                if text:
                    self._sse_reply_text = text
                self._sse_status = "idle"
                self._sse_status_ts = now
            elif etype == "finish":
                self._sse_status = "idle"
                self._sse_status_ts = now
            else:
                return

        if emit_wake:
            self.broadcast({"type": "event", "event": "wake", "data": evt})
        self._maybe_broadcast(force=True)

    def _maybe_broadcast(self, force: bool) -> None:
        state = self.build_state()
        sig = (
            state["status"],
            state["night_mode"],
            state["brightness_pct"],
            state["offline"],
            state["last_user_text"],
            state["last_reply_text"],
            state["weather"].get("temp_c"),
            state["weather"].get("condition"),
            state["weather"].get("high_c"),
            state["weather"].get("low_c"),
            state["smarthome"].get("summary"),
            state["system"].get("battery_pct"),
            state["system"].get("temp_c"),
            state["system"].get("wifi_ssid"),
            state["system"].get("wifi_signal"),
        )
        now = time.monotonic()
        if force or sig != self._last_sig or (now - self._last_broadcast_ts) >= 5.0:
            self._last_sig = sig
            self._last_broadcast_ts = now
            self.broadcast({"type": "snapshot", "data": state})

    def snapshot_poller_loop(self) -> None:
        while True:
            try:
                with urllib.request.urlopen(SNAPSHOT_URL, timeout=4) as resp:
                    data = json.loads(resp.read().decode("utf-8"))
                if isinstance(data, dict):
                    self.update_snapshot(data)
            except Exception:
                self.mark_snapshot_error()
            time.sleep(2.0)

    def weather_hl_loop(self) -> None:
        while True:
            self._refresh_daily_hl_if_needed()
            time.sleep(600.0)

    def sse_listener_loop(self) -> None:
        while True:
            try:
                req = urllib.request.Request(EVENTS_URL, headers={"Accept": "text/event-stream"})
                with urllib.request.urlopen(req, timeout=45) as resp:
                    data_lines: list[str] = []
                    for raw_line in resp:
                        line = raw_line.decode("utf-8", errors="replace").rstrip("\r\n")
                        if not line:
                            if data_lines:
                                payload = "\n".join(data_lines)
                                data_lines.clear()
                                try:
                                    evt = json.loads(payload)
                                    if isinstance(evt, dict):
                                        self.handle_sse_event(evt)
                                except Exception:
                                    pass
                        elif line.startswith("data:"):
                            data_lines.append(line[5:].lstrip())
            except Exception:
                time.sleep(2.0)


BRIDGE = BridgeState()


def _safe_static_path(rel_path: str) -> Path | None:
    if "\x00" in rel_path:
        return None
    rel_clean = urllib.parse.unquote(rel_path).lstrip("/")
    if not rel_clean:
        return None
    try:
        candidate = (STATIC_DIR / rel_clean).resolve()
        if not candidate.is_relative_to(STATIC_DIR):
            return None
        if not candidate.is_file():
            return None
        return candidate
    except Exception:
        return None


def _read_ws_frame(conn: socket.socket) -> tuple[int, bytes] | None:
    def recv_exact(n: int) -> bytes | None:
        buf = bytearray()
        while len(buf) < n:
            chunk = conn.recv(n - len(buf))
            if not chunk:
                return None
            buf.extend(chunk)
        return bytes(buf)

    hdr = recv_exact(2)
    if not hdr:
        return None
    opcode = hdr[0] & 0x0F
    masked = bool(hdr[1] & 0x80)
    length = hdr[1] & 0x7F
    if length == 126:
        ext = recv_exact(2)
        if not ext:
            return None
        length = struct.unpack("!H", ext)[0]
    elif length == 127:
        ext = recv_exact(8)
        if not ext:
            return None
        length = struct.unpack("!Q", ext)[0]
    if length > 1024 * 1024:
        return None
    mask_key = recv_exact(4) if masked else b""
    if masked and not mask_key:
        return None
    payload = recv_exact(length) if length > 0 else b""
    if payload is None:
        return None
    if masked:
        payload = bytes(b ^ mask_key[i % 4] for i, b in enumerate(payload))
    return opcode, payload


class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, format: str, *args: Any) -> None:
        pass

    def _send_bytes(self, code: int, content_type: str, body: bytes, cache_control: str = "no-store") -> None:
        self.send_response(code)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", cache_control)
        self.end_headers()
        self.wfile.write(body)

    def _handle_ws(self) -> None:
        key = self.headers.get("Sec-WebSocket-Key")
        if not key or self.headers.get("Upgrade", "").lower() != "websocket":
            self._send_bytes(400, "text/plain; charset=utf-8", b"bad websocket upgrade")
            return
        accept = base64.b64encode(hashlib.sha1((key.strip() + WS_GUID).encode("ascii")).digest()).decode("ascii")
        resp = (
            "HTTP/1.1 101 Switching Protocols\r\n"
            "Upgrade: websocket\r\n"
            "Connection: Upgrade\r\n"
            f"Sec-WebSocket-Accept: {accept}\r\n"
            "\r\n"
        )
        self.connection.sendall(resp.encode("ascii"))
        self.connection.settimeout(None)
        client = WSClient(self.connection)
        BRIDGE.add_ws(client)
        try:
            while True:
                frame = _read_ws_frame(self.connection)
                if frame is None:
                    break
                opcode, payload = frame
                if opcode == 0x8:  # close
                    client.send_frame(0x8, b"")
                    break
                if opcode == 0x9:  # ping -> pong
                    client.send_frame(0xA, payload)
        except Exception:
            pass
        finally:
            BRIDGE.remove_ws(client)
        self.close_connection = True

    def do_HEAD(self) -> None:
        self.send_response(200)
        self.end_headers()

    def do_GET(self) -> None:
        parsed = urllib.parse.urlparse(self.path)
        path = parsed.path

        if path == "/ws":
            self._handle_ws()
            return

        if path == "/health":
            self._send_bytes(200, "application/json; charset=utf-8", b'{"ok":true}')
            return

        if path == "/api/state":
            body = json.dumps(BRIDGE.build_state(), ensure_ascii=False).encode("utf-8")
            self._send_bytes(200, "application/json; charset=utf-8", body, cache_control="no-store")
            return

        if path in ("/", "/index.html"):
            target = _safe_static_path("index.html")
            if not target:
                self._send_bytes(404, "text/plain; charset=utf-8", b"index.html not found")
                return
            self._send_bytes(200, "text/html; charset=utf-8", target.read_bytes(), cache_control="no-store")
            return

        if path.startswith("/static/"):
            rel = path[len("/static/"):]
            target = _safe_static_path(rel)
            if not target:
                self._send_bytes(404, "text/plain; charset=utf-8", b"not found")
                return
            ext = target.suffix.lower()
            ctype = MIME_MAP.get(ext) or mimetypes.guess_type(target.name)[0] or "application/octet-stream"
            cache = "public, max-age=86400" if ext in (".ttf", ".otf", ".woff", ".woff2") else "no-store"
            self._send_bytes(200, ctype, target.read_bytes(), cache_control=cache)
            return

        self._send_bytes(404, "text/plain; charset=utf-8", b"not found")


class ThreadedServer(socketserver.ThreadingMixIn, http.server.HTTPServer):
    daemon_threads = True
    allow_reuse_address = True


def main() -> None:
    threading.Thread(target=BRIDGE.snapshot_poller_loop, name="snapshot-poller", daemon=True).start()
    threading.Thread(target=BRIDGE.weather_hl_loop, name="weather-hl", daemon=True).start()
    threading.Thread(target=BRIDGE.sse_listener_loop, name="sse-listener", daemon=True).start()
    print(f"huahua-ui-bridge listening on http://{HOST}:{PORT} serving {STATIC_DIR}", flush=True)
    ThreadedServer((HOST, PORT), Handler).serve_forever()


if __name__ == "__main__":
    main()
