// صفحة «لقطاتي»: كل اللقطات اللي سجلتها.

import { invoke, listen, fileSrc } from "./api.js";
import { $, toast, confirmDialog, fmtShort, fmtSize, fmtDate } from "./ui.js";

let clips = [];
let query = "";
let onOpen = () => {};

const ICON_VIDEO = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="5" width="15" height="14" rx="2"/><path d="m17 10 5-3v10l-5-3z"/></svg>';
const ICON_PLAY = '<svg viewBox="0 0 24 24" fill="currentColor"><path d="M7 4v16l13-8z"/></svg>';

export function getClips() { return clips; }

export async function refreshClips() {
  try {
    clips = await invoke("list_clips");
  } catch (e) {
    toast("ما قدرت أقرأ اللقطات: " + e, "err");
    clips = [];
  }
  render();
}

function render() {
  const grid = $("#clips-grid");
  const list = clips.filter((c) => !query || c.name.toLowerCase().includes(query));
  $("#clips-count").textContent = clips.length;
  const total = clips.reduce((s, c) => s + c.size, 0);
  $("#clips-summary").textContent = clips.length ? `${clips.length} لقطة · ${fmtSize(total)}` : "";
  $("#clips-empty").classList.toggle("hidden", clips.length > 0);
  grid.classList.toggle("hidden", clips.length === 0);

  grid.innerHTML = "";
  const frag = document.createDocumentFragment();
  for (const c of list) {
    const card = document.createElement("article");
    card.className = "clip";
    const thumb = c.thumb
      ? `<img loading="lazy" src="${fileSrc(c.thumb)}?v=${c.modified}" alt="" />`
      : ICON_VIDEO;
    card.innerHTML = `
      <div class="clip-thumb">
        ${thumb}
        ${c.duration ? `<span class="clip-dur">${fmtShort(c.duration)}</span>` : ""}
        <div class="clip-play"><span>${ICON_PLAY}</span></div>
      </div>
      <div class="clip-body">
        <div class="clip-name ellipsis"></div>
        <div class="clip-meta"><span>${fmtDate(c.modified)}</span><span>${fmtSize(c.size)}</span></div>
      </div>
      <div class="clip-actions">
        <button class="btn btn-ghost" data-act="edit">تعديل</button>
        <button class="btn btn-ghost" data-act="folder">المجلد</button>
        <button class="btn btn-danger" data-act="delete">حذف</button>
      </div>`;
    card.querySelector(".clip-name").textContent = c.name;
    card.querySelector(".clip-name").title = c.name;
    card.addEventListener("click", async (e) => {
      const act = e.target.closest("[data-act]")?.dataset.act;
      if (act === "delete") {
        e.stopPropagation();
        await deleteClip(c);
      } else if (act === "folder") {
        e.stopPropagation();
        invoke("open_clips_folder", { select: c.path });
      } else {
        onOpen(c);
      }
    });
    frag.appendChild(card);
  }
  grid.appendChild(frag);
}

export async function deleteClip(c) {
  const ok = await confirmDialog("حذف اللقطة؟", `بتنحذف «${c.name}» نهائيًا من جهازك.`, "احذف", true);
  if (!ok) return false;
  try {
    await invoke("delete_clip", { path: c.path });
    toast("انحذفت اللقطة", "ok");
    return true;
  } catch (e) {
    toast("ما قدرت أحذفها: " + e, "err");
    return false;
  }
}

export function initClips(openEditor) {
  onOpen = openEditor;
  $("#clips-search").addEventListener("input", (e) => {
    query = e.target.value.trim().toLowerCase();
    render();
  });
  $("#clips-folder").addEventListener("click", () => invoke("open_clips_folder", { select: null }));
  listen("clips-changed", () => refreshClips());
  refreshClips();
}
