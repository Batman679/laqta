// صفحة التسجيل: الأوضاع الثلاثة، المدة، الإعدادات، وزر التسجيل.

import { invoke, listen } from "./api.js";
import { $, $$, toast, fmtClock, durationLabel, bindSeg, store } from "./ui.js";

// المدد (بالثواني) — الحد الأقصى 24 ساعة
const DURATIONS = [60, 120, 180, 300, 600, 900, 1200, 1800, 3600, 7200, 10800, 21600, 43200, 86400];

const MODE_NAMES = { screen: "تصوير الشاشة", window: "تصوير لعبة / نافذة", game: "تسجيل الألعاب تلقائي" };

const S = {
  mode: store.get("mode", "screen"),
  duration: store.get("duration", 300),
  fps: store.get("fps", 60),
  quality: store.get("quality", 1),
  maxHeight: store.get("maxHeight", 1080),
  monitor: store.get("monitor", 0),
  audio: store.get("audio", []),
  games: store.get("games", ""),
  cursor: store.get("cursor", true),
  windowTitle: "",
  os: "windows",
  status: { recording: false, watching: false },
  busy: false,
};

function save() {
  for (const k of ["mode", "duration", "fps", "quality", "maxHeight", "monitor", "audio", "games", "cursor"]) store.set(k, S[k]);
}

// ---------------- بناء الواجهة ----------------

function renderDurations() {
  const box = $("#duration-list");
  box.innerHTML = "";
  for (const d of DURATIONS) {
    const b = document.createElement("button");
    b.textContent = durationLabel(d);
    b.classList.toggle("on", d === S.duration);
    b.addEventListener("click", () => {
      S.duration = d;
      save();
      renderDurations();
      updateMeta();
    });
    box.appendChild(b);
  }
}

function renderModes() {
  $$("#modes .mode").forEach((m) => m.classList.toggle("active", m.dataset.mode === S.mode));
  $("#field-window").classList.toggle("hidden", S.mode !== "window");
  $("#field-games").classList.toggle("hidden", S.mode !== "game");
  $("#field-monitor").classList.toggle("hidden", S.mode === "window");
  if (S.mode === "window") loadWindows();
  updateMeta();
}

function updateMeta() {
  $("#vf-mode").textContent = MODE_NAMES[S.mode];
  $("#vf-limit").textContent = (S.mode === "game" ? "حد كل لقطة: " : "الحد: ") + durationLabel(S.duration);
}

async function loadWindows() {
  const sel = $("#window-select");
  const prev = sel.value;
  try {
    const list = await invoke("list_windows");
    sel.innerHTML = '<option value="">— اختر —</option>';
    for (const w of list) {
      const o = document.createElement("option");
      o.value = w.title;
      o.textContent = w.title;
      sel.appendChild(o);
    }
    if (prev && list.some((w) => w.title === prev)) sel.value = prev;
  } catch (e) {
    toast("ما قدرت أجيب قائمة النوافذ: " + e, "err");
  }
}

async function loadAudio() {
  const box = $("#audio-list");
  let devices = [];
  try { devices = await invoke("list_audio_devices"); } catch {}
  box.innerHTML = "";
  if (!devices.length) {
    box.innerHTML = '<p class="muted small">ما لقيت أجهزة صوت.</p>';
  }
  // نشيل الأجهزة المحفوظة اللي ما عادت موجودة
  S.audio = S.audio.filter((a) => devices.includes(a));
  for (const d of devices) {
    const lab = document.createElement("label");
    const cb = document.createElement("input");
    cb.type = "checkbox";
    cb.checked = S.audio.includes(d);
    cb.addEventListener("change", () => {
      S.audio = cb.checked ? [...S.audio, d] : S.audio.filter((x) => x !== d);
      save();
    });
    const span = document.createElement("span");
    span.textContent = d;
    lab.append(cb, span);
    box.appendChild(lab);
  }
  const hint = $("#audio-hint");
  if (S.os === "windows") {
    const hasMix = devices.some((d) => /stereo|mix|استريو|what u hear|loopback|cable/i.test(d));
    hint.textContent = hasMix
      ? "اختر «Stereo Mix» عشان يسجل صوت اللعبة، و«Microphone» لصوتك."
      : "لتسجيل صوت اللعبة: فعّل «Stereo Mix» من إعدادات الصوت في ويندوز (لوحة الصوت ← التسجيل ← إظهار الأجهزة المعطلة).";
  } else if (S.os === "macos") {
    hint.textContent = "في الماك يُستخدم أول جهاز تختاره فقط.";
  } else {
    hint.textContent = "";
  }
}

function renderMonitors(monitors) {
  const sel = $("#monitor-select");
  sel.innerHTML = "";
  (monitors.length ? monitors : [{ w: 0, h: 0 }]).forEach((m, i) => {
    const o = document.createElement("option");
    o.value = i;
    o.textContent = `الشاشة ${i + 1}` + (m.w ? ` — ${m.w}×${m.h}` : "") + (i === 0 ? " (الرئيسية)" : "");
    sel.appendChild(o);
  });
  if (S.monitor >= sel.options.length) S.monitor = 0;
  sel.value = S.monitor;
}

// ---------------- التسجيل ----------------

function buildOptions() {
  return {
    mode: S.mode,
    monitor: Number(S.monitor) || 0,
    windowTitle: S.mode === "window" ? $("#window-select").value : null,
    fps: Number(S.fps),
    quality: Number(S.quality),
    maxHeight: Number(S.maxHeight),
    durationSecs: S.duration,
    audioDevices: S.audio,
    gameNames: S.games.split(/[\n,]/).map((x) => x.trim()).filter(Boolean),
    cursor: !!S.cursor,
  };
}

export async function toggle() {
  if (S.busy) return;
  const active = S.status.recording || S.status.watching;
  if (active) return stop();
  return start();
}

async function start() {
  const opts = buildOptions();
  if (opts.mode === "window" && !opts.windowTitle) {
    toast("اختر اللعبة أو النافذة أول من الإعدادات.", "err");
    return;
  }
  S.busy = true;
  $("#rec-button").disabled = true;
  $("#vf-info").textContent = "جاري التشغيل…";
  try {
    await invoke("start_recording", { opts });
    if (opts.mode === "game") toast("الوضع التلقائي شغال ✓ أي لعبة تفتحها بتنسجل لحالها.", "ok");
  } catch (e) {
    toast("ما قدر يبدأ التسجيل:\n" + e, "err", 8000);
  } finally {
    S.busy = false;
    $("#rec-button").disabled = false;
    poll();
  }
}

async function stop() {
  S.busy = true;
  $("#rec-button").disabled = true;
  $("#vf-info").textContent = "جاري الحفظ…";
  try {
    await invoke("stop_recording");
  } catch (e) {
    toast(String(e), "err");
  } finally {
    setTimeout(() => {
      S.busy = false;
      $("#rec-button").disabled = false;
      poll();
    }, 600);
  }
}

function lockSettings(locked) {
  $$("#modes .mode").forEach((m) => (m.disabled = locked || (m.dataset.mode === "window" && S.os !== "windows")));
  $$("#duration-list button").forEach((b) => (b.disabled = locked));
  $$(".settings select, .settings textarea, .settings input").forEach((el) => (el.disabled = locked));
  $$(".settings .seg").forEach((el) => el.classList.toggle("locked", locked));
}

function renderStatus(st) {
  S.status = st;
  const vf = $("#viewfinder");
  vf.classList.toggle("recording", st.recording);
  vf.classList.toggle("watching", st.watching && !st.recording);
  lockSettings(st.recording || st.watching);

  $("#timer").textContent = fmtClock(st.recording ? st.elapsed : 0);
  const pct = st.recording && st.limit ? Math.min(100, (st.elapsed / st.limit) * 100) : 0;
  $("#limit-fill").style.width = pct + "%";

  let info = "جاهز";
  let hint = 'اضغط عشان تبدأ التسجيل · أو <kbd>Alt</kbd> + <kbd>F9</kbd>';
  if (st.stopping) info = "جاري الحفظ…";
  else if (st.recording && st.watching) info = `يسجّل: ${st.game || st.label}`;
  else if (st.recording) info = "يسجّل الحين";
  else if (st.watching) info = "بانتظار لعبة…";

  if (st.watching) hint = "الوضع التلقائي شغال — اضغط عشان توقفه";
  else if (st.recording) hint = "اضغط عشان توقف وتحفظ";
  if (!S.busy) $("#vf-info").textContent = info;
  $("#vf-hint").innerHTML = hint;
}

let pollTimer = null;
async function poll() {
  clearTimeout(pollTimer);
  try {
    renderStatus(await invoke("rec_status"));
  } catch {}
  pollTimer = setTimeout(poll, 1000);
}

// ---------------- التشغيل ----------------

export async function initRecorder(info) {
  S.os = info.os;
  if (S.os !== "windows") {
    const w = $("#mode-window");
    w.disabled = true;
    w.title = "متوفر في ويندوز فقط";
    if (S.mode === "window") S.mode = "screen";
  }

  renderDurations();
  renderMonitors(info.monitors || []);
  renderModes();

  $$("#modes .mode").forEach((m) =>
    m.addEventListener("click", () => {
      S.mode = m.dataset.mode;
      save();
      renderModes();
    })
  );
  $("#rec-button").addEventListener("click", toggle);
  $("#refresh-windows").addEventListener("click", loadWindows);
  $("#monitor-select").addEventListener("change", (e) => { S.monitor = Number(e.target.value); save(); });
  $("#games-input").value = S.games;
  $("#games-input").addEventListener("input", (e) => { S.games = e.target.value; save(); });
  $("#cursor-toggle").checked = S.cursor;
  $("#cursor-toggle").addEventListener("change", (e) => { S.cursor = e.target.checked; save(); });
  $("#open-folder").addEventListener("click", () => invoke("open_clips_folder", { select: null }));

  bindSeg($("#fps-seg"), S.fps, (v) => { S.fps = Number(v); save(); });
  bindSeg($("#quality-seg"), S.quality, (v) => { S.quality = Number(v); save(); });
  bindSeg($("#res-seg"), S.maxHeight, (v) => { S.maxHeight = Number(v); save(); });

  listen("rec-stopped", (p) => {
    if (p && p.file) toast("انحفظت اللقطة ✓ تلقاها في «لقطاتي»", "ok");
    poll();
  });
  listen("rec-error", (msg) => toast("مشكلة في التسجيل:\n" + msg, "err", 9000));
  listen("game-detected", (g) => toast(`🎮 بدأ تسجيل ${g}`, "ok"));
  listen("hotkey-toggle", () => toggle());

  loadAudio();
  poll();
}
