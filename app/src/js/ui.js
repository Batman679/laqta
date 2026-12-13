// أدوات مشتركة للواجهة: تنبيهات، نوافذ تأكيد، تنسيق الوقت والحجم.

export const $ = (sel, root = document) => root.querySelector(sel);
export const $$ = (sel, root = document) => [...root.querySelectorAll(sel)];

export function toast(msg, kind = "", ms = 4200) {
  const box = $("#toasts");
  const el = document.createElement("div");
  el.className = "toast " + kind;
  el.textContent = msg;
  box.appendChild(el);
  setTimeout(() => el.remove(), ms);
}

export function confirmDialog(title, text, okLabel = "تمام", danger = false) {
  return new Promise((resolve) => {
    const modal = $("#modal");
    $("#modal-title").textContent = title;
    $("#modal-text").textContent = text;
    const ok = $("#modal-ok");
    const cancel = $("#modal-cancel");
    ok.textContent = okLabel;
    ok.className = "btn " + (danger ? "btn-danger" : "btn-primary");
    modal.classList.remove("hidden");
    const done = (v) => {
      modal.classList.add("hidden");
      ok.onclick = cancel.onclick = null;
      resolve(v);
    };
    ok.onclick = () => done(true);
    cancel.onclick = () => done(false);
  });
}

export const busy = {
  show(title) {
    $("#busy-title").textContent = title;
    this.set(0);
    $("#busy").classList.remove("hidden");
  },
  set(p) {
    const pct = Math.round(Math.max(0, Math.min(1, p)) * 100);
    $("#busy-fill").style.width = pct + "%";
    $("#busy-pct").textContent = pct + "%";
  },
  hide() { $("#busy").classList.add("hidden"); },
};

const pad = (n) => String(Math.floor(n)).padStart(2, "0");

export function fmtClock(sec) {
  sec = Math.max(0, Math.floor(sec || 0));
  return `${pad(sec / 3600)}:${pad((sec % 3600) / 60)}:${pad(sec % 60)}`;
}

export function fmtShort(sec) {
  sec = Math.max(0, sec || 0);
  const h = Math.floor(sec / 3600);
  const m = Math.floor((sec % 3600) / 60);
  const s = Math.floor(sec % 60);
  return h > 0 ? `${h}:${pad(m)}:${pad(s)}` : `${pad(m)}:${pad(s)}`;
}

export function fmtSize(bytes) {
  if (bytes > 1024 ** 3) return (bytes / 1024 ** 3).toFixed(2) + " GB";
  if (bytes > 1024 ** 2) return (bytes / 1024 ** 2).toFixed(1) + " MB";
  return Math.max(1, Math.round(bytes / 1024)) + " KB";
}

export function fmtDate(ms) {
  try {
    return new Intl.DateTimeFormat("ar-SA-u-nu-latn-ca-gregory", { dateStyle: "medium", timeStyle: "short" }).format(new Date(ms));
  } catch {
    return new Date(ms).toLocaleString();
  }
}

export function durationLabel(sec) {
  const m = sec / 60;
  const names = { 1: "دقيقة", 2: "دقيقتين", 15: "ربع ساعة", 30: "نص ساعة", 60: "ساعة", 120: "ساعتين" };
  if (names[m]) return names[m];
  if (m < 60) return m <= 10 ? `${m} دقائق` : `${m} دقيقة`;
  const h = m / 60;
  return h <= 10 ? `${h} ساعات` : `${h} ساعة`;
}

/** أزرار الاختيار (seg): يرجع القيمة المختارة ويشغّل onChange */
export function bindSeg(el, initial, onChange) {
  const buttons = $$("button", el);
  const set = (v) => buttons.forEach((b) => b.classList.toggle("on", b.dataset.v === String(v)));
  if (initial !== undefined && initial !== null) set(initial);
  buttons.forEach((b) =>
    b.addEventListener("click", () => {
      set(b.dataset.v);
      onChange && onChange(b.dataset.v);
    })
  );
  return { set };
}

/** حفظ الإعدادات على الجهاز */
export const store = {
  get(key, def) {
    try {
      const v = localStorage.getItem("laqta." + key);
      return v === null ? def : JSON.parse(v);
    } catch { return def; }
  },
  set(key, val) {
    try { localStorage.setItem("laqta." + key, JSON.stringify(val)); } catch {}
  },
};
