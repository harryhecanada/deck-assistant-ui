/* Huahua Wuxia Canvas (Ink-Wash Mountains + Sword-Qi Luminous Streams) & Live State Sync */

(() => {
  const SHICHEN = ["子时", "丑时", "寅时", "卯时", "辰时", "巳时", "午时", "未时", "申时", "酉时", "戌时", "亥时"];
  const WEEKDAYS = ["星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"];

  const uiState = {
    voice: "idle",
    nightMode: false,
    audioLevel: 0,
    wakePulse: 0,
  };

  // ---------------- Clock & Shichen ----------------
  function updateClock() {
    const now = new Date();
    const hh = String(now.getHours()).padStart(2, "0");
    const mm = String(now.getMinutes()).padStart(2, "0");
    const ss = String(now.getSeconds()).padStart(2, "0");
    document.getElementById("clock-hm").textContent = `${hh}:${mm}`;
    document.getElementById("clock-sec").textContent = ss;
    document.getElementById("date-text").textContent =
      `${now.getFullYear()}年${now.getMonth() + 1}月${now.getDate()}日`;
    document.getElementById("weekday-text").textContent = WEEKDAYS[now.getDay()];
    const scIdx = Math.floor((now.getHours() + 1) / 2) % 12;
    document.getElementById("shichen-text").textContent = SHICHEN[scIdx];
  }
  updateClock();
  setInterval(updateClock, 1000);

  // ---------------- State Rendering ----------------
  function applySnapshot(s) {
    if (!s) return;
    uiState.voice = s.status || "idle";
    uiState.nightMode = Boolean(s.night_mode);
    uiState.audioLevel = Number(s.audio_level || 0);

    document.body.dataset.mode = uiState.nightMode ? "night" : "day";
    document.body.dataset.voice = uiState.voice;

    document.getElementById("assistant-name").textContent = s.assistant_name || "花花";
    document.getElementById("wake-word-hint").textContent = s.wake_word || "花花";
    document.getElementById("status-label").textContent = s.status_label || "静候唤名";

    const modePill = document.getElementById("mode-pill");
    const bright = s.brightness_pct ?? 70;
    modePill.innerHTML = `${uiState.nightMode ? "夜巡" : "白昼"} · <span id="brightness-top">${bright}</span>%`;

    const netPill = document.getElementById("net-pill");
    if (s.offline) {
      netPill.textContent = "离线守静";
      netPill.classList.add("offline");
    } else {
      netPill.textContent = "灵网通畅";
      netPill.classList.remove("offline");
    }

    // Emblem state text & seal glyph
    const glyphMap = { idle: "静", awake: "醒", listening: "听", thinking: "悟", speaking: "传" };
    const titleMap = {
      idle: "剑心澄明 · 静待唤名",
      awake: "剑意初醒 · 凝神待命",
      listening: "侧耳倾听 · 请讲指令",
      thinking: "运功推演 · 须臾即答",
      speaking: "清音传诏 · 敬禀大侠",
    };
    document.getElementById("emblem-char").textContent = glyphMap[uiState.voice] || "静";
    document.getElementById("emblem-title").textContent = titleMap[uiState.voice] || titleMap.idle;

    // Weather
    const w = s.weather || {};
    document.getElementById("weather-city").textContent = w.city || "温哥华";
    document.getElementById("weather-temp").textContent =
      w.temp_c !== null && w.temp_c !== undefined ? `${Math.round(w.temp_c)}°` : "--°";
    document.getElementById("weather-cond").textContent = w.condition || "探查中";
    const hi = w.high_c !== null && w.high_c !== undefined ? `${Math.round(w.high_c)}°` : "--°";
    const lo = w.low_c !== null && w.low_c !== undefined ? `${Math.round(w.low_c)}°` : "--°";
    document.getElementById("weather-hl").textContent = `${hi} / ${lo}`;
    document.getElementById("weather-hum").textContent =
      w.humidity !== null && w.humidity !== undefined ? `${w.humidity}%` : "--%";
    document.getElementById("weather-wind").textContent =
      w.wind_kmh !== null && w.wind_kmh !== undefined ? `${w.wind_kmh} km/h` : "-- km/h";
    document.getElementById("weather-updated").textContent = w.cached
      ? `离线缓存 ${w.updated_at || ""}`
      : `更新于 ${w.updated_at || "刚刚"}`;

    // System status
    const sys = s.system || {};
    document.getElementById("sys-battery").textContent =
      sys.battery_pct !== null && sys.battery_pct !== undefined ? `${sys.battery_pct}%` : "--%";
    document.getElementById("sys-charge").textContent = sys.charging_status || "常开插电";
    document.getElementById("power-tag").textContent = sys.ac_online ? "常开插电" : "电池运行";
    document.getElementById("sys-temp").textContent =
      sys.temp_c !== null && sys.temp_c !== undefined ? `${Math.round(sys.temp_c)}°C` : "--°C";
    document.getElementById("sys-uptime").textContent = sys.uptime_str ? `已守 ${sys.uptime_str}` : "运行中";
    document.getElementById("sys-wifi").textContent = sys.wifi_ssid || "未连接";
    document.getElementById("sys-wifi-sig").textContent = sys.wifi_connected
      ? `信号 ${sys.wifi_signal ?? "--"}%`
      : "离线待机";

    // Music & Smart Home
    const m = s.music || {};
    const musicBadge = document.getElementById("music-badge");
    musicBadge.textContent = m.playing ? "奏" : "静";
    musicBadge.classList.toggle("active", Boolean(m.playing));
    document.getElementById("music-track").textContent = m.track || "未奏乐";

    const sh = s.smarthome || {};
    const haBadge = document.getElementById("ha-badge");
    haBadge.textContent = sh.connected ? "通" : "离";
    haBadge.classList.toggle("active", Boolean(sh.connected));
    document.getElementById("ha-summary").textContent = sh.summary || "灵枢待连";
    if (sh.last_action) {
      document.getElementById("ha-last").textContent = sh.last_action;
    }

    // Subtitles
    const userEl = document.getElementById("subtitle-user");
    const replyEl = document.getElementById("subtitle-reply");
    userEl.textContent = s.last_user_text ? `大侠：${s.last_user_text}` : "";
    replyEl.textContent = s.last_reply_text || `云山静候，轻唤「${s.wake_word || "花花"}」即可传令。`;
  }

  // ---------------- WebSocket + Polling Resilience ----------------
  let ws = null;
  function connectWS() {
    const proto = location.protocol === "https:" ? "wss" : "ws";
    ws = new WebSocket(`${proto}://${location.host}/ws`);
    ws.onmessage = (ev) => {
      try {
        const msg = JSON.parse(ev.data);
        if (msg.type === "snapshot") applySnapshot(msg.data);
        if (msg.type === "event" && msg.event === "wake") {
          uiState.wakePulse = 1.0;
        }
      } catch (_) {}
    };
    ws.onclose = () => setTimeout(connectWS, 2000);
    ws.onerror = () => {
      try { ws.close(); } catch (_) {}
    };
  }
  connectWS();

  // Initial fetch & fallback poll (never crashes offline)
  async function pollState() {
    try {
      const r = await fetch("/api/state");
      if (r.ok) applySnapshot(await r.json());
    } catch (_) {}
  }
  pollState();
  setInterval(pollState, 5000);

  // ---------------- Wuxia Ink-Wash Mountains & Sword-Qi Canvas ----------------
  const canvas = document.getElementById("wuxia-canvas");
  const ctx = canvas.getContext("2d");

  let W = window.innerWidth;
  let H = window.innerHeight;
  function resize() {
    W = canvas.width = window.innerWidth;
    H = canvas.height = window.innerHeight;
  }
  window.addEventListener("resize", resize);
  resize();

  // Mountain silhouettes (deterministic ink-wash contours)
  function drawMountainLayer(baseY, amp, freq1, freq2, phase, fillStyle, mistGradTop) {
    ctx.beginPath();
    ctx.moveTo(0, H);
    for (let x = 0; x <= W; x += 12) {
      const nx = x / W;
      const ridge =
        Math.sin(nx * freq1 + phase) * amp +
        Math.sin(nx * freq2 + phase * 1.7) * (amp * 0.48) +
        Math.cos(nx * (freq1 * 2.1) - phase) * (amp * 0.22);
      const y = baseY - Math.abs(ridge);
      ctx.lineTo(x, y);
    }
    ctx.lineTo(W, H);
    ctx.closePath();

    const grad = ctx.createLinearGradient(0, baseY - amp * 1.6, 0, H);
    grad.addColorStop(0, fillStyle);
    grad.addColorStop(0.72, mistGradTop);
    grad.addColorStop(1, "rgba(0,0,0,0)");
    ctx.fillStyle = grad;
    ctx.fill();
  }

  // Sword-Qi luminous arc ribbons (pre-seeded across screen so always graceful & visible)
  const swordStreams = [
    { phase: 0.42, speed: 0.0042, yRatio: 0.28, amp: 38, len: 0.42 },
    { phase: 0.88, speed: 0.0052, yRatio: 0.48, amp: 52, len: 0.45 },
    { phase: 1.24, speed: 0.0038, yRatio: 0.64, amp: 44, len: 0.38 },
    { phase: 0.16, speed: 0.0048, yRatio: 0.78, amp: 34, len: 0.40 },
  ];

  // Ink / gold floating particles
  const motes = Array.from({ length: 28 }, (_, i) => ({
    x: ((i * 97) % 100) / 100,
    y: ((i * 53) % 100) / 100,
    r: 1.4 + (i % 4) * 0.9,
    vx: 0.00018 + (i % 5) * 0.00008,
    vy: -0.00012 - (i % 3) * 0.00006,
    alpha: 0.2 + (i % 4) * 0.12,
  }));

  let t = 0;
  function renderFrame() {
    t += 0.014;
    const night = uiState.nightMode;
    const active = uiState.voice !== "idle";
    const speedMul = active ? 2.4 : 1.0;

    ctx.clearRect(0, 0, W, H);

    // 1. Distant ink-wash sun / moon halo
    const orbX = W * 0.72;
    const orbY = H * 0.22;
    const orbGrad = ctx.createRadialGradient(orbX, orbY, 8, orbX, orbY, 155);
    if (night) {
      orbGrad.addColorStop(0, "rgba(232, 224, 198, 0.24)");
      orbGrad.addColorStop(0.45, "rgba(110, 165, 158, 0.09)");
      orbGrad.addColorStop(1, "rgba(0, 0, 0, 0)");
    } else {
      orbGrad.addColorStop(0, "rgba(184, 50, 39, 0.16)");
      orbGrad.addColorStop(0.42, "rgba(184, 50, 39, 0.05)");
      orbGrad.addColorStop(1, "rgba(0, 0, 0, 0)");
    }
    ctx.fillStyle = orbGrad;
    ctx.beginPath();
    ctx.arc(orbX, orbY, 155, 0, Math.PI * 2);
    ctx.fill();

    // 2. Layered Ink-Wash Mountains
    if (night) {
      drawMountainLayer(H * 0.70, 128, 4.4, 9.2, 0.4, "rgba(48, 68, 76, 0.58)", "rgba(18, 26, 30, 0.20)");
      drawMountainLayer(H * 0.82, 102, 5.2, 11.4, 2.2, "rgba(30, 44, 52, 0.72)", "rgba(12, 18, 22, 0.30)");
      drawMountainLayer(H * 0.92, 74, 6.4, 13.8, 4.1, "rgba(16, 24, 30, 0.84)", "rgba(8, 12, 15, 0.48)");
    } else {
      drawMountainLayer(H * 0.70, 128, 4.4, 9.2, 0.4, "rgba(136, 129, 114, 0.36)", "rgba(235, 227, 208, 0.08)");
      drawMountainLayer(H * 0.82, 102, 5.2, 11.4, 2.2, "rgba(92, 87, 78, 0.42)", "rgba(225, 215, 195, 0.14)");
      drawMountainLayer(H * 0.92, 74, 6.4, 13.8, 4.1, "rgba(52, 49, 44, 0.38)", "rgba(218, 206, 182, 0.18)");
    }

    // 3. Drifting Mist Band
    const mistY = H * 0.77 + Math.sin(t * 0.35) * 10;
    const mistGrad = ctx.createLinearGradient(0, mistY - 60, 0, mistY + 60);
    const mistColor = night ? "rgba(120, 165, 162, 0.06)" : "rgba(252, 248, 238, 0.48)";
    mistGrad.addColorStop(0, "rgba(0,0,0,0)");
    mistGrad.addColorStop(0.5, mistColor);
    mistGrad.addColorStop(1, "rgba(0,0,0,0)");
    ctx.fillStyle = mistGrad;
    ctx.fillRect(0, mistY - 60, W, 120);

    // 4. Sword-Qi Luminous Streams (剑气流光动画)
    for (const s of swordStreams) {
      s.phase += s.speed * speedMul;
      const head = (s.phase % 1.65) - 0.3;
      const tail = head - s.len;
      const steps = 38;

      ctx.save();
      ctx.beginPath();
      let headX = 0, headY = 0;
      for (let i = 0; i <= steps; i++) {
        const u = tail + (head - tail) * (i / steps);
        const x = u * W;
        const y =
          H * s.yRatio +
          Math.sin(u * 5.2 + t * 0.8 + s.yRatio * 6) * s.amp -
          Math.cos(u * 2.5 - t * 0.5) * (s.amp * 0.35);
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
        if (i === steps) {
          headX = x;
          headY = y;
        }
      }

      const strokeGrad = ctx.createLinearGradient(tail * W, 0, head * W, 0);
      if (active) {
        strokeGrad.addColorStop(0, "rgba(184, 50, 39, 0)");
        strokeGrad.addColorStop(0.55, night ? "rgba(90, 198, 182, 0.32)" : "rgba(40, 118, 108, 0.28)");
        strokeGrad.addColorStop(0.88, night ? "rgba(235, 190, 108, 0.72)" : "rgba(184, 50, 39, 0.58)");
        strokeGrad.addColorStop(1, "rgba(255, 245, 214, 0.92)");
      } else {
        strokeGrad.addColorStop(0, "rgba(40, 103, 95, 0)");
        strokeGrad.addColorStop(0.55, night ? "rgba(90, 198, 182, 0.34)" : "rgba(40, 103, 95, 0.34)");
        strokeGrad.addColorStop(0.88, night ? "rgba(226, 196, 132, 0.68)" : "rgba(166, 120, 38, 0.56)");
        strokeGrad.addColorStop(1, night ? "rgba(255, 248, 224, 0.92)" : "rgba(184, 50, 39, 0.72)");
      }

      ctx.strokeStyle = strokeGrad;
      ctx.lineWidth = active ? 3.8 : 2.8;
      ctx.lineCap = "round";
      ctx.shadowBlur = active ? 16 : 9;
      ctx.shadowColor = active
        ? (night ? "rgba(235, 190, 108, 0.65)" : "rgba(184, 50, 39, 0.45)")
        : (night ? "rgba(90, 182, 168, 0.45)" : "rgba(40, 103, 95, 0.30)");
      ctx.stroke();

      // Sword-tip luminous spark
      if (headX > 0 && headX < W) {
        ctx.beginPath();
        ctx.arc(headX, headY, active ? 3.8 : 2.4, 0, Math.PI * 2);
        ctx.fillStyle = night ? "rgba(255, 244, 212, 0.88)" : "rgba(184, 50, 39, 0.68)";
        ctx.fill();
      }
      ctx.restore();
    }

    // 5. Wake-Up Sword-Qi Ripple Shockwave
    if (uiState.wakePulse > 0.01) {
      const r = (1.0 - uiState.wakePulse) * 420 + 40;
      ctx.save();
      ctx.beginPath();
      ctx.arc(W * 0.14, H * 0.69, r, 0, Math.PI * 2);
      ctx.strokeStyle = night
        ? `rgba(218, 190, 128, ${uiState.wakePulse * 0.65})`
        : `rgba(184, 50, 39, ${uiState.wakePulse * 0.52})`;
      ctx.lineWidth = 3.5;
      ctx.stroke();
      ctx.restore();
      uiState.wakePulse *= 0.94;
    }

    // 6. Floating Ink & Gold Dust Motes
    for (const m of motes) {
      m.x = (m.x + m.vx * speedMul) % 1;
      m.y = (m.y + m.vy * speedMul + 1) % 1;
      ctx.beginPath();
      ctx.arc(m.x * W, m.y * H, m.r, 0, Math.PI * 2);
      ctx.fillStyle = night
        ? `rgba(218, 198, 152, ${m.alpha})`
        : `rgba(72, 62, 48, ${m.alpha * 0.55})`;
      ctx.fill();
    }

    requestAnimationFrame(renderFrame);
  }
  requestAnimationFrame(renderFrame);
})();
