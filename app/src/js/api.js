// وسيط بين الواجهة وبرنامج Rust. لو انفتحت الصفحة في متصفح عادي (للتجربة) يشتغل بوضع تجريبي.

const T = window.__TAURI__;
export const inTauri = !!(T && T.core);

export function invoke(cmd, args = {}) {
  if (inTauri) return T.core.invoke(cmd, args);
  return mock(cmd, args);
}

export function listen(event, cb) {
  if (inTauri) return T.event.listen(event, (e) => cb(e.payload));
  return Promise.resolve(() => {});
}

export function fileSrc(path) {
  if (!path) return "";
  return inTauri ? T.core.convertFileSrc(path) : path;
}

// ---------------- وضع تجريبي (بدون Tauri) ----------------
let mockRec = null;
const mockClips = [
  { path: "demo1.mp4", name: "VALORANT_2026-12-13_21-10-04", size: 182_000_000, modified: Date.now() - 3600e3, thumb: null, duration: 312 },
  { path: "demo2.mp4", name: "screen_2026-12-12_18-22-40", size: 48_000_000, modified: Date.now() - 86400e3, thumb: null, duration: 95 },
  { path: "demo3.mp4", name: "cs2_2026-12-10_23-05-11", size: 610_000_000, modified: Date.now() - 3 * 86400e3, thumb: null, duration: 1250 },
];
async function mock(cmd, args) {
  switch (cmd) {
    case "init_info": return { os: "windows", ffmpegOk: true, encoder: "h264_nvenc", clipsDir: "C:\\Users\\you\\Videos\\Laqta", monitors: [{ x: 0, y: 0, w: 1920, h: 1080 }, { x: 1920, y: 0, w: 2560, h: 1440 }], maxSecs: 86400 };
    case "get_encoder": return "h264_nvenc";
    case "list_windows": return [{ title: "VALORANT", pid: 1 }, { title: "Minecraft 1.21", pid: 2 }, { title: "Discord", pid: 3 }];
    case "list_audio_devices": return ["Microphone (Realtek Audio)", "Stereo Mix (Realtek Audio)"];
    case "start_recording":
      mockRec = { started: Date.now(), limit: args.opts.durationSecs, watching: args.opts.mode === "game" };
      return "";
    case "stop_recording": mockRec = null; return null;
    case "rec_status":
      if (!mockRec) return { recording: false, elapsed: 0, limit: 0, label: "", watching: false, game: null, file: null, stopping: false };
      return { recording: !mockRec.watching, elapsed: Math.floor((Date.now() - mockRec.started) / 1000), limit: mockRec.limit, label: "screen", watching: mockRec.watching, game: null, file: null, stopping: false };
    case "list_clips": return mockClips;
    case "pick_audio_file": return "C:\\Music\\beat.mp3";
    case "edit_clip": await new Promise((r) => setTimeout(r, 800)); return args.opts.path;
    default: return null;
  }
}
