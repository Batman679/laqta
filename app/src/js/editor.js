// محرر اللقطات: قص، صوت، موسيقى، إضاءة، سرعة، حفظ، حذف.

import { invoke, listen, fileSrc } from "./api.js";
import { $, toast, busy, fmtShort, bindSeg, confirmDialog } from "./ui.js";
import { deleteClip } from "./clips.js";

const E = {
  clip: null,
  duration: 0,
  start: 0,
  end: 0,
  speed: 1,
  music: null,
  musicMode: "mix",
};

let goBack = () => {};
let speedSeg, musicSeg;
const video = () => $("#ed-video");

// ---------------- فتح لقطة ----------------

export function openEditor(clip) {
  E.clip = clip;
  E.duration = clip.duration || 0;
  E.start = 0;
  E.end = E.duration;
  resetControls();
  $("#ed-name").value = clip.name;
  const v = video();
  v.src = fileSrc(clip.path) + "?v=" + clip.modified;
  v.load();
  updateTrimUI();
}

/** نفك الفيديو عن الملف (ويندوز ما يخلي نحذف/نستبدل ملف مفتوح) */
export function closeEditor() {
  const v = video();
  v.pause();
  v.removeAttribute("src");
  v.load();
}

function resetControls() {
  $("#ed-mute").checked = false;
  setSlider("ed-volume", 100);
  setSlider("ed-music-volume", 80);
  resetLook();
  E.speed = 1;
  speedSeg.set("1");
  E.music = null;
  E.musicMode = "mix";
  musicSeg.set("mix");
  renderMusic();
  applyPreview();
}

function resetLook() {
  setSlider("ed-brightness", 100);
  setSlider("ed-contrast", 100);
  setSlider("ed-saturation", 100);
  applyPreview();
}

function setSlider(id, val) {
  $("#" + id).value = val;
  $("#" + id + "-v").textContent = val + "%";
}

// ---------------- المعاينة المباشرة ----------------

function applyPreview() {
  const v = video();
  const b = $("#ed-brightness").value / 100;
  const c = $("#ed-contrast").value / 100;
  const s = $("#ed-saturation").value / 100;
  v.style.filter = `brightness(${b}) contrast(${c}) saturate(${s})`;
  v.playbackRate = E.speed;
  v.muted = $("#ed-mute").checked || (E.music && E.musicMode === "replace");
  v.volume = Math.min(1, $("#ed-volume").value / 100);
}

// ---------------- القص ----------------

function pctToTime(p) { return (p / 1000) * E.duration; }
function timeToPct(t) { return E.duration ? (t / E.duration) * 1000 : 0; }

function updateTrimUI() {
  $("#tl-start").value = timeToPct(E.start);
  $("#tl-end").value = timeToPct(E.end);
  const l = E.duration ? (E.start / E.duration) * 100 : 0;
  const r = E.duration ? 100 - (E.end / E.duration) * 100 : 0;
  const range = $("#tl-range");
  range.style.left = l + "%";
  range.style.right = r + "%";
  $("#trim-from").textContent = fmtShort(E.start);
  $("#trim-to").textContent = fmtShort(E.end);
  $("#trim-len").textContent = fmtShort((E.end - E.start) / E.speed);
}

function updateHead() {
  const v = video();
  const t = v.currentTime || 0;
  $("#tl-head").style.left = (E.duration ? (t / E.duration) * 100 : 0) + "%";
  $("#ed-time").textContent = `${fmtShort(t)} / ${fmtShort(E.duration)}`;
  // التشغيل داخل الجزء المقصوص فقط
  if (!v.paused && E.end > 0 && t >= E.end - 0.05) {
    v.pause();
    v.currentTime = E.start;
  }
}

// ---------------- الموسيقى ----------------

function renderMusic() {
  const name = E.music ? E.music.split(/[\\/]/).pop() : "ما اخترت صوت";
  $("#ed-music-name").textContent = name;
  $("#ed-music-name").title = E.music || "";
  $("#ed-clear-music").classList.toggle("hidden", !E.music);
  $("#music-opts").classList.toggle("off", !E.music);
}

// ---------------- الحفظ ----------------

async function save(replace) {
  if (!E.clip) return;
  if (E.end - E.start < 0.3) return toast("المقطع قصير جدًا", "err");

  if (replace) {
    const ok = await confirmDialog("حفظ فوق الأصلية؟", "اللقطة الأصلية بتتغير ومو ممكن ترجعها.", "احفظ فوقها", true);
    if (!ok) return;
  }

  const opts = {
    path: E.clip.path,
    start: E.start,
    end: E.end,
    mute: $("#ed-mute").checked,
    volume: $("#ed-volume").value / 100,
    music: E.music,
    musicVolume: $("#ed-music-volume").value / 100,
    musicReplace: E.musicMode === "replace",
    brightness: $("#ed-brightness").value / 100,
    contrast: $("#ed-contrast").value / 100,
    saturation: $("#ed-saturation").value / 100,
    speed: E.speed,
    replace,
  };

  closeEditor();
  busy.show(replace ? "جاري حفظ التعديلات…" : "جاري حفظ لقطة جديدة…");
  try {
    const newPath = await invoke("edit_clip", { opts });
    busy.hide();
    toast("انحفظت ✓", "ok");
    const name = newPath.split(/[\\/]/).pop().replace(/\.mp4$/i, "");
    openEditor({ ...E.clip, path: newPath, name, modified: Date.now(), duration: (E.end - E.start) / E.speed });
  } catch (e) {
    busy.hide();
    toast("ما انحفظت:\n" + e, "err", 9000);
    openEditor(E.clip);
  }
}

async function rename() {
  const name = $("#ed-name").value.trim();
  if (!E.clip || !name || name === E.clip.name) return;
  const keepTime = video().currentTime;
  closeEditor();
  try {
    const newPath = await invoke("rename_clip", { path: E.clip.path, name });
    E.clip = { ...E.clip, path: newPath, name };
    toast("تغيّر الاسم ✓", "ok");
  } catch (e) {
    toast(String(e), "err");
    $("#ed-name").value = E.clip.name;
  }
  const v = video();
  v.src = fileSrc(E.clip.path) + "?v=" + Date.now();
  v.currentTime = keepTime;
}

// ---------------- التشغيل ----------------

export function initEditor(back) {
  goBack = back;
  const v = video();

  speedSeg = bindSeg($("#speed-seg"), "1", (val) => {
    E.speed = Number(val);
    applyPreview();
    updateTrimUI();
  });
  musicSeg = bindSeg($("#music-mode"), "mix", (val) => {
    E.musicMode = val;
    applyPreview();
  });

  v.addEventListener("loadedmetadata", () => {
    if (isFinite(v.duration) && v.duration > 0) {
      const wasFull = !E.end || E.end >= E.duration - 0.01;
      E.duration = v.duration;
      if (wasFull) E.end = v.duration;
      E.end = Math.min(E.end, E.duration);
      updateTrimUI();
    }
    applyPreview();
  });
  v.addEventListener("timeupdate", updateHead);
  v.addEventListener("play", () => $("#ed-play").classList.add("playing"));
  v.addEventListener("pause", () => $("#ed-play").classList.remove("playing"));
  v.addEventListener("click", () => togglePlay());

  function togglePlay() {
    if (!v.src) return;
    if (v.paused) {
      if (v.currentTime < E.start || v.currentTime >= E.end - 0.05) v.currentTime = E.start;
      v.play().catch(() => {});
    } else v.pause();
  }
  $("#ed-play").addEventListener("click", togglePlay);

  // مسافة = تشغيل/إيقاف
  document.addEventListener("keydown", (e) => {
    if (!$("#view-editor").classList.contains("active")) return;
    if (e.target.matches("input[type=text], input:not([type]), textarea, .name-input")) return;
    if (e.code === "Space") { e.preventDefault(); togglePlay(); }
  });

  $("#tl-start").addEventListener("input", (e) => {
    E.start = Math.min(pctToTime(+e.target.value), E.end - 0.3);
    E.start = Math.max(0, E.start);
    v.currentTime = E.start;
    updateTrimUI();
  });
  $("#tl-end").addEventListener("input", (e) => {
    E.end = Math.max(pctToTime(+e.target.value), E.start + 0.3);
    E.end = Math.min(E.duration, E.end);
    v.currentTime = E.end;
    updateTrimUI();
  });
  // الضغط على التايملاين ينقل التشغيل
  $("#timeline").addEventListener("mousedown", (e) => {
    if (e.target.matches("input")) return;
    const r = e.currentTarget.getBoundingClientRect();
    v.currentTime = ((e.clientX - r.left) / r.width) * E.duration;
  });

  $("#ed-set-start").addEventListener("click", () => {
    E.start = Math.min(v.currentTime, E.end - 0.3);
    updateTrimUI();
  });
  $("#ed-set-end").addEventListener("click", () => {
    E.end = Math.max(v.currentTime, E.start + 0.3);
    updateTrimUI();
  });
  $("#ed-reset-trim").addEventListener("click", () => {
    E.start = 0;
    E.end = E.duration;
    updateTrimUI();
  });

  for (const id of ["ed-volume", "ed-music-volume", "ed-brightness", "ed-contrast", "ed-saturation"]) {
    $("#" + id).addEventListener("input", (e) => {
      $("#" + id + "-v").textContent = e.target.value + "%";
      applyPreview();
    });
  }
  $("#ed-mute").addEventListener("change", applyPreview);
  $("#ed-reset-look").addEventListener("click", resetLook);

  $("#ed-pick-music").addEventListener("click", async () => {
    const f = await invoke("pick_audio_file");
    if (f) {
      E.music = f;
      renderMusic();
      applyPreview();
    }
  });
  $("#ed-clear-music").addEventListener("click", () => {
    E.music = null;
    renderMusic();
    applyPreview();
  });

  $("#ed-save-new").addEventListener("click", () => save(false));
  $("#ed-save-replace").addEventListener("click", () => save(true));
  $("#ed-name").addEventListener("change", rename);
  $("#ed-name").addEventListener("keydown", (e) => { if (e.key === "Enter") e.target.blur(); });
  $("#ed-reveal").addEventListener("click", () => invoke("open_clips_folder", { select: E.clip?.path }));
  $("#ed-delete").addEventListener("click", async () => {
    if (!E.clip) return;
    const t = v.currentTime;
    closeEditor();
    const deleted = await deleteClip(E.clip);
    if (deleted) {
      E.clip = null;
      goBack();
    } else {
      v.src = fileSrc(E.clip.path) + "?v=" + Date.now();
      v.currentTime = t;
    }
  });
  $("#ed-back").addEventListener("click", () => {
    closeEditor();
    goBack();
  });

  listen("edit-progress", (p) => busy.set(p));
}
