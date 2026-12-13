// نقطة البداية: الموافقة، التنقل بين الصفحات، وتشغيل باقي الأجزاء.

import { invoke, listen } from "./api.js";
import { $, $$, toast, store } from "./ui.js";
import { initRecorder } from "./recorder.js";
import { initClips, refreshClips } from "./clips.js";
import { initEditor, openEditor, closeEditor } from "./editor.js";

const ENCODER_NAMES = {
  h264_nvenc: "كرت NVIDIA",
  h264_qsv: "كرت Intel",
  h264_amf: "كرت AMD",
  h264_videotoolbox: "ترميز الماك",
  libx264: "المعالج",
};

function showView(name) {
  $$(".view").forEach((v) => v.classList.toggle("active", v.id === "view-" + name));
  $$(".tab").forEach((t) => t.classList.toggle("active", t.dataset.view === name || (name === "editor" && t.dataset.view === "clips")));
  if (name !== "editor") closeEditor();
  if (name === "clips") refreshClips();
}

function setEncoder(enc) {
  const chip = $("#enc-chip");
  chip.textContent = "الترميز: " + (ENCODER_NAMES[enc] || enc);
  chip.classList.add("ok");
  chip.title = enc === "libx264"
    ? "ما لقينا ترميز كرت شاشة، نستخدم المعالج بإعدادات خفيفة"
    : "يستخدم كرت الشاشة عشان يكون التسجيل خفيف";
}

function askConsent() {
  return new Promise((resolve) => {
    if (store.get("consent", false)) return resolve();
    const box = $("#consent");
    box.classList.remove("hidden");
    $("#consent-yes").onclick = () => {
      store.set("consent", true);
      box.classList.add("hidden");
      resolve();
    };
    $("#consent-no").onclick = () => {
      toast("بدون موافقتك ما يقدر البرنامج يسجّل. تقدر توافق متى ما بغيت.", "err", 6000);
    };
  });
}

async function boot() {
  // منع قائمة الزر اليمين الافتراضية
  document.addEventListener("contextmenu", (e) => {
    if (!e.target.closest("input, textarea")) e.preventDefault();
  });

  $$(".tab").forEach((t) => t.addEventListener("click", () => showView(t.dataset.view)));

  await askConsent();

  let info;
  try {
    info = await invoke("init_info");
  } catch (e) {
    toast("صار خطأ في تشغيل البرنامج: " + e, "err", 10000);
    return;
  }
  if (!info.ffmpegOk) {
    toast("ما لقيت FFmpeg — التسجيل ما راح يشتغل. أعد تثبيت البرنامج.", "err", 15000);
  }

  if (info.encoder) setEncoder(info.encoder);
  else {
    $("#enc-chip").textContent = "يفحص كرت الشاشة…";
    listen("encoder-ready", setEncoder);
    invoke("get_encoder").then(setEncoder).catch(() => {});
  }

  initEditor(() => showView("clips"));
  initClips((clip) => {
    showView("editor");
    openEditor(clip);
  });
  await initRecorder(info);
}

boot();
