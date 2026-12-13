//! التسجيل: تشغيل FFmpeg وإيقافه بأمان، ومراقبته عشان ما يخرب أي ملف.

use crate::ffmpeg;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RecOptions {
    /// "screen" | "window" | "game"
    pub mode: String,
    #[serde(default)]
    pub monitor: usize,
    #[serde(default)]
    pub window_title: Option<String>,
    #[serde(default = "default_fps")]
    pub fps: u32,
    /// 0 خفيف، 1 متوسط، 2 عالي
    #[serde(default = "default_quality")]
    pub quality: u8,
    /// 0 = الدقة الأصلية، أو 1080 / 720
    #[serde(default)]
    pub max_height: u32,
    /// مدة التسجيل بالثواني (الحد 24 ساعة)
    pub duration_secs: u64,
    #[serde(default)]
    pub audio_devices: Vec<String>,
    #[serde(default)]
    pub game_names: Vec<String>,
    #[serde(default = "default_true")]
    pub cursor: bool,
}
fn default_fps() -> u32 { 60 }
fn default_quality() -> u8 { 1 }
fn default_true() -> bool { true }

pub const MAX_SECS: u64 = 24 * 60 * 60;

pub struct Session {
    #[allow(dead_code)]
    pub id: u64,
    pub child: Child,
    pub stdin: Option<ChildStdin>,
    pub path: PathBuf,
    pub started: Instant,
    pub limit: u64,
    pub label: String,
    pub stop_at: Option<Instant>,
    pub by_watcher: bool,
}

pub struct AppState {
    pub ffmpeg: PathBuf,
    pub clips_dir: PathBuf,
    pub encoder: Mutex<Option<String>>,
    pub session: Mutex<Option<Session>>,
    pub watching: AtomicBool,
    pub current_game: Mutex<Option<String>>,
    pub next_id: AtomicU64,
}

impl AppState {
    pub fn thumbs_dir(&self) -> PathBuf { self.clips_dir.join("_thumbs") }
    pub fn logs_dir(&self) -> PathBuf { self.clips_dir.join("_logs") }

    pub fn encoder(&self) -> String {
        if let Some(e) = self.encoder.lock().unwrap().clone() {
            return e;
        }
        let e = ffmpeg::detect_encoder(&self.ffmpeg);
        *self.encoder.lock().unwrap() = Some(e.clone());
        e
    }
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub recording: bool,
    pub elapsed: u64,
    pub limit: u64,
    pub label: String,
    pub watching: bool,
    pub game: Option<String>,
    pub file: Option<String>,
    pub stopping: bool,
}

pub fn status(state: &AppState) -> Status {
    let s = state.session.lock().unwrap();
    let game = state.current_game.lock().unwrap().clone();
    match s.as_ref() {
        Some(sess) => Status {
            recording: true,
            elapsed: sess.started.elapsed().as_secs(),
            limit: sess.limit,
            label: sess.label.clone(),
            watching: state.watching.load(Ordering::SeqCst),
            game,
            file: Some(sess.path.to_string_lossy().to_string()),
            stopping: sess.stop_at.is_some(),
        },
        None => Status {
            recording: false,
            elapsed: 0,
            limit: 0,
            label: String::new(),
            watching: state.watching.load(Ordering::SeqCst),
            game,
            file: None,
            stopping: false,
        },
    }
}

fn sanitize(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' { c } else { '_' })
        .collect();
    let t = cleaned.trim().trim_matches('_').to_string();
    let t: String = t.chars().take(40).collect();
    if t.is_empty() { "clip".into() } else { t }
}

/// شاشة: الموقع والحجم الحقيقي
#[derive(Clone, Copy, Debug, Serialize)]
pub struct MonitorGeo { pub x: i32, pub y: i32, pub w: u32, pub h: u32 }

pub fn monitors(app: &AppHandle) -> Vec<MonitorGeo> {
    let list = app
        .get_webview_window("main")
        .and_then(|w| w.available_monitors().ok())
        .unwrap_or_default();
    list.iter()
        .map(|m| MonitorGeo { x: m.position().x, y: m.position().y, w: m.size().width, h: m.size().height })
        .collect()
}

/// يبني محاولات التشغيل: الأفضل أولًا، وبعدها بدائل لو الأولى ما اشتغلت.
fn build_attempts(opts: &RecOptions, enc: &str, mon: Option<MonitorGeo>, out: &Path) -> Vec<Vec<String>> {
    let fps = opts.fps.clamp(10, 240);
    let limit = opts.duration_secs.clamp(1, MAX_SECS);
    let mut captures: Vec<(Vec<String>, String)> = Vec::new(); // (input args, video filter prefix)
    let cursor = if opts.cursor { "1" } else { "0" };
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<String>>();

    if cfg!(windows) {
        let window_mode = opts.mode == "window" && opts.window_title.as_deref().map(|t| !t.is_empty()).unwrap_or(false);
        if window_mode {
            let title = format!("title={}", opts.window_title.clone().unwrap_or_default());
            captures.push((s(&["-f", "gdigrab", "-framerate", &fps.to_string(), "-draw_mouse", cursor, "-i", &title]), String::new()));
        } else {
            // ddagrab: يسحب الصورة من كرت الشاشة مباشرة (أخف بكثير)
            let dd = format!("ddagrab=output_idx={}:framerate={}:draw_mouse={}", opts.monitor, fps, cursor);
            captures.push((s(&["-f", "lavfi", "-i", &dd]), "hwdownload,format=bgra,".into()));
            // بديل: gdigrab على نفس الشاشة
            let mut gdi = s(&["-f", "gdigrab", "-framerate", &fps.to_string(), "-draw_mouse", cursor]);
            if let Some(m) = mon {
                gdi.extend(s(&["-offset_x", &m.x.to_string(), "-offset_y", &m.y.to_string(), "-video_size", &format!("{}x{}", m.w, m.h)]));
            }
            gdi.extend(s(&["-i", "desktop"]));
            captures.push((gdi, String::new()));
        }
    } else if cfg!(target_os = "macos") {
        let mut input = format!("Capture screen {}", opts.monitor);
        if let Some(a) = opts.audio_devices.first() {
            input.push(':');
            input.push_str(a);
        } else {
            input.push_str(":none");
        }
        captures.push((s(&["-f", "avfoundation", "-capture_cursor", cursor, "-framerate", &fps.to_string(), "-i", &input]), String::new()));
    } else {
        let display = std::env::var("DISPLAY").unwrap_or_else(|_| ":0".into());
        let mut v = s(&["-f", "x11grab", "-framerate", &fps.to_string(), "-draw_mouse", cursor]);
        let mut input = format!("{display}");
        if let Some(m) = mon {
            v.extend(s(&["-video_size", &format!("{}x{}", m.w, m.h)]));
            input = format!("{display}+{},{}", m.x, m.y);
        }
        v.extend(s(&["-i", &input]));
        captures.push((v, String::new()));
    }

    // الصوت
    let mut audio_inputs: Vec<String> = Vec::new();
    let mut audio_count = 0usize;
    if cfg!(windows) {
        for d in &opts.audio_devices {
            audio_inputs.extend(s(&["-f", "dshow", "-audio_buffer_size", "50", "-thread_queue_size", "1024", "-i", &format!("audio={d}")]));
            audio_count += 1;
        }
    } else if !cfg!(target_os = "macos") {
        for d in &opts.audio_devices {
            audio_inputs.extend(s(&["-f", "pulse", "-thread_queue_size", "1024", "-i", d]));
            audio_count += 1;
        }
    }
    let mac_audio = cfg!(target_os = "macos") && !opts.audio_devices.is_empty();

    // تصغير الدقة لو طلبها (أخف على الجهاز وحجم أصغر)
    let encoders: Vec<String> = if enc == "libx264" { vec![enc.into()] } else { vec![enc.into(), "libx264".into()] };

    let mut attempts = Vec::new();
    for enc_name in &encoders {
        for (cap, prefix) in &captures {
            let mut a = s(&["-hide_banner", "-loglevel", "warning", "-y", "-thread_queue_size", "1024"]);
            a.extend(cap.clone());
            a.extend(audio_inputs.clone());

            let mut vf = prefix.clone();
            if opts.max_height > 0 {
                vf.push_str(&format!("scale=-2:'min({},ih)':flags=fast_bilinear,", opts.max_height));
            } else {
                // الترميز يحتاج أبعاد زوجية
                vf.push_str("scale=trunc(iw/2)*2:trunc(ih/2)*2:flags=fast_bilinear,");
            }
            vf.push_str(&format!("format={}", ffmpeg::pix_fmt_for(enc_name)));

            a.extend(s(&["-map", "0:v", "-vf", &vf]));
            if mac_audio {
                a.extend(s(&["-map", "0:a"]));
            } else if audio_count == 1 {
                a.extend(s(&["-map", "1:a"]));
            } else if audio_count > 1 {
                let ins: String = (1..=audio_count).map(|i| format!("[{i}:a]")).collect();
                let fc = format!("{ins}amix=inputs={audio_count}:duration=longest:normalize=0[aout]");
                a.extend(s(&["-filter_complex", &fc, "-map", "[aout]"]));
            }
            a.extend(ffmpeg::encoder_args(enc_name, opts.quality, fps));
            if mac_audio || audio_count > 0 {
                a.extend(s(&["-c:a", "aac", "-b:a", "160k"]));
            }
            a.extend(s(&[
                "-t", &limit.to_string(),
                "-max_muxing_queue_size", "2048",
                // MP4 مقسّم: لو انطفى الجهاز فجأة الملف يبقى سليم
                "-movflags", "+frag_keyframe+empty_moov+default_base_moof",
                "-f", "mp4",
            ]));
            a.push(out.to_string_lossy().to_string());
            attempts.push(a);
        }
    }
    attempts
}

fn tail_of(path: &Path, max: usize) -> String {
    let t = std::fs::read_to_string(path).unwrap_or_default();
    let lines: Vec<&str> = t.lines().filter(|l| !l.trim().is_empty()).collect();
    let start = lines.len().saturating_sub(max);
    lines[start..].join("\n")
}

/// يبدأ التسجيل. يرجع مسار الملف.
pub fn start(app: &AppHandle, opts: &RecOptions, label: &str, by_watcher: bool) -> Result<PathBuf, String> {
    let state = app.state::<AppState>();
    if state.session.lock().unwrap().is_some() {
        return Err("فيه تسجيل شغال الحين".into());
    }
    std::fs::create_dir_all(&state.clips_dir).map_err(|e| format!("ما قدرت أسوي مجلد اللقطات: {e}"))?;
    let _ = std::fs::create_dir_all(state.logs_dir());

    let stamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string();
    let name = format!("{}_{}.mp4", sanitize(label), stamp);
    let out = state.clips_dir.join(&name);
    let log_path = state.logs_dir().join("record.log");

    let enc = state.encoder();
    let mons = monitors(app);
    let mon = mons.get(opts.monitor).copied().or_else(|| mons.first().copied());
    let attempts = build_attempts(opts, &enc, mon, &out);

    let mut last_err = String::from("ما اشتغل التسجيل");
    for args in attempts {
        let log = File::create(&log_path).map_err(|e| e.to_string())?;
        let spawned = ffmpeg::command(&state.ffmpeg)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::from(log))
            .spawn();
        let mut child = match spawned {
            Ok(c) => c,
            Err(e) => {
                last_err = format!("ما لقيت FFmpeg: {e}");
                continue;
            }
        };
        // نعطيه لحظة ونشوف إذا طاح على طول
        std::thread::sleep(Duration::from_millis(1500));
        match child.try_wait() {
            Ok(Some(_)) => {
                last_err = tail_of(&log_path, 6);
                let _ = std::fs::remove_file(&out);
                continue;
            }
            _ => {}
        }
        let stdin = child.stdin.take();
        let id = state.next_id.fetch_add(1, Ordering::SeqCst);
        *state.session.lock().unwrap() = Some(Session {
            id,
            child,
            stdin,
            path: out.clone(),
            started: Instant::now(),
            limit: opts.duration_secs.clamp(1, MAX_SECS),
            label: label.to_string(),
            stop_at: None,
            by_watcher,
        });
        let _ = app.emit("rec-started", out.to_string_lossy().to_string());
        return Ok(out);
    }
    Err(last_err)
}

/// يوقف التسجيل بهدوء (يرسل q لـ FFmpeg عشان يقفل الملف صح)
pub fn stop(app: &AppHandle) {
    let state = app.state::<AppState>();
    let mut guard = state.session.lock().unwrap();
    if let Some(sess) = guard.as_mut() {
        if sess.stop_at.is_none() {
            if let Some(mut stdin) = sess.stdin.take() {
                let _ = stdin.write_all(b"q");
                let _ = stdin.flush();
            }
            sess.stop_at = Some(Instant::now());
        }
    }
}

/// خيط واحد خفيف يراقب التسجيل كل نص ثانية
pub fn spawn_monitor(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(500));
        let state = app.state::<AppState>();
        let finished = {
            let mut guard = state.session.lock().unwrap();
            let mut done = false;
            if let Some(sess) = guard.as_mut() {
                match sess.child.try_wait() {
                    Ok(Some(_)) | Err(_) => done = true,
                    Ok(None) => {
                        // لو ما وقف خلال 8 ثواني بعد طلب الإيقاف، نقفله غصب
                        if let Some(t) = sess.stop_at {
                            if t.elapsed() > Duration::from_secs(8) {
                                let _ = sess.child.kill();
                                let _ = sess.child.wait();
                                done = true;
                            }
                        }
                    }
                }
            }
            if done { guard.take() } else { None }
        };
        if let Some(sess) = finished {
            finalize(&app, &sess);
        }
    });
}

fn finalize(app: &AppHandle, sess: &Session) {
    let state = app.state::<AppState>();
    let size = std::fs::metadata(&sess.path).map(|m| m.len()).unwrap_or(0);
    if size < 2048 {
        let _ = std::fs::remove_file(&sess.path);
        let err = tail_of(&state.logs_dir().join("record.log"), 4);
        let _ = app.emit("rec-error", if err.is_empty() { "التسجيل ما انحفظ".to_string() } else { err });
    } else {
        ffmpeg::make_thumb_and_meta(&state.ffmpeg, &sess.path, &state.thumbs_dir());
    }
    let _ = app.emit("rec-stopped", serde_json::json!({
        "file": sess.path.to_string_lossy(),
        "label": sess.label,
        "byWatcher": sess.by_watcher,
    }));
    let _ = app.emit("clips-changed", ());
}

/// عند إغلاق البرنامج: نوقف التسجيل ونتأكد ما يبقى FFmpeg شغال بالخلفية
pub fn shutdown(app: &AppHandle) {
    let state = app.state::<AppState>();
    state.watching.store(false, Ordering::SeqCst);
    stop(app);
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        let mut guard = state.session.lock().unwrap();
        let Some(sess) = guard.as_mut() else { return };
        match sess.child.try_wait() {
            Ok(Some(_)) | Err(_) => { guard.take(); return; }
            Ok(None) => {
                if Instant::now() > deadline {
                    let _ = sess.child.kill();
                    let _ = sess.child.wait();
                    guard.take();
                    return;
                }
            }
        }
        drop(guard);
        std::thread::sleep(Duration::from_millis(150));
    }
}

