//! كل ما يخص FFmpeg: إيجاده، اختيار الترميز الأخف، قراءة أجهزة الصوت، والصور المصغّرة.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tauri::Manager;

/// أمر FFmpeg بدون ما تطلع نافذة سوداء في ويندوز.
pub fn command(ffmpeg: &Path) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(ffmpeg);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

/// يدوّر على FFmpeg: داخل البرنامج أولًا، بعدين جنب الملف التنفيذي، بعدين في النظام.
pub fn locate(app: &tauri::AppHandle) -> PathBuf {
    let exe_name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(res) = app.path().resource_dir() {
        candidates.push(res.join("bin").join(exe_name));
        candidates.push(res.join(exe_name));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(exe_name));
            candidates.push(dir.join("bin").join(exe_name));
        }
    }
    // وقت التطوير
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("bin").join(exe_name));
    // أماكن شائعة في ماك ولينكس
    for p in ["/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg", "/usr/bin/ffmpeg"] {
        candidates.push(PathBuf::from(p));
    }

    for c in candidates {
        if c.is_file() {
            ensure_executable(&c);
            return c;
        }
    }
    PathBuf::from(exe_name)
}

#[cfg(unix)]
fn ensure_executable(p: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = std::fs::metadata(p) {
        let mut perm = meta.permissions();
        if perm.mode() & 0o111 == 0 {
            perm.set_mode(0o755);
            let _ = std::fs::set_permissions(p, perm);
        }
    }
}
#[cfg(not(unix))]
fn ensure_executable(_p: &Path) {}

pub fn is_working(ffmpeg: &Path) -> bool {
    command(ffmpeg)
        .arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// يجرّب ترميز كرت الشاشة (أخف بكثير على المعالج)، ولو ما اشتغل يرجع للترميز العادي.
pub fn detect_encoder(ffmpeg: &Path) -> String {
    let list: &[&str] = if cfg!(target_os = "macos") {
        &["h264_videotoolbox"]
    } else if cfg!(windows) {
        &["h264_nvenc", "h264_qsv", "h264_amf"]
    } else {
        &["h264_nvenc"]
    };
    for enc in list {
        if test_encoder(ffmpeg, enc) {
            return enc.to_string();
        }
    }
    "libx264".to_string()
}

fn test_encoder(ffmpeg: &Path, enc: &str) -> bool {
    command(ffmpeg)
        .args([
            "-hide_banner", "-loglevel", "error",
            "-f", "lavfi", "-i", "color=c=black:s=1280x720:r=30",
            "-frames:v", "10", "-c:v", enc, "-f", "null", "-",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// إعدادات الترميز حسب الجودة. q: 0 = خفيف، 1 = متوسط، 2 = عالي
pub fn encoder_args(enc: &str, quality: u8, fps: u32) -> Vec<String> {
    let cq = match quality { 0 => 30, 1 => 25, _ => 20 };
    let mut a: Vec<String> = match enc {
        "h264_nvenc" => vec!["-c:v", "h264_nvenc", "-preset", "p2", "-rc", "vbr", "-cq", &cq.to_string(), "-b:v", "0"]
            .into_iter().map(String::from).collect(),
        "h264_qsv" => vec!["-c:v", "h264_qsv", "-preset", "veryfast", "-global_quality", &cq.to_string()]
            .into_iter().map(String::from).collect(),
        "h264_amf" => vec!["-c:v", "h264_amf", "-usage", "lowlatency", "-quality", "speed", "-rc", "cqp",
            "-qp_i", &cq.to_string(), "-qp_p", &cq.to_string()]
            .into_iter().map(String::from).collect(),
        "h264_videotoolbox" => {
            let br = match quality { 0 => "6M", 1 => "12M", _ => "20M" };
            vec!["-c:v", "h264_videotoolbox", "-realtime", "1", "-b:v", br]
                .into_iter().map(String::from).collect()
        }
        _ => vec!["-c:v", "libx264", "-preset", "ultrafast", "-crf", &(cq - 2).to_string()]
            .into_iter().map(String::from).collect(),
    };
    a.push("-g".into());
    a.push((fps.max(1) * 2).to_string());
    a
}

/// صيغة البكسل اللي يحبها كل ترميز
pub fn pix_fmt_for(enc: &str) -> &'static str {
    if enc == "libx264" { "yuv420p" } else { "nv12" }
}

/// قائمة أجهزة الصوت (مايك / Stereo Mix ...)
pub fn list_audio_devices(ffmpeg: &Path) -> Vec<String> {
    if cfg!(windows) {
        let out = command(ffmpeg)
            .args(["-hide_banner", "-list_devices", "true", "-f", "dshow", "-i", "dummy"])
            .stdin(Stdio::null())
            .output();
        let Ok(out) = out else { return vec![] };
        let text = String::from_utf8_lossy(&out.stderr);
        let mut devices = Vec::new();
        let mut in_audio_section = false;
        for line in text.lines() {
            if line.contains("DirectShow audio devices") { in_audio_section = true; continue; }
            if line.contains("DirectShow video devices") { in_audio_section = false; continue; }
            if line.contains("Alternative name") { continue; }
            let is_audio = line.contains("(audio)") || (in_audio_section && line.contains('"'));
            if is_audio {
                if let Some(name) = between_quotes(line) {
                    if !devices.contains(&name) { devices.push(name); }
                }
            }
        }
        devices
    } else if cfg!(target_os = "macos") {
        let out = command(ffmpeg)
            .args(["-hide_banner", "-f", "avfoundation", "-list_devices", "true", "-i", ""])
            .stdin(Stdio::null())
            .output();
        let Ok(out) = out else { return vec![] };
        let text = String::from_utf8_lossy(&out.stderr);
        let mut devices = Vec::new();
        let mut in_audio = false;
        for line in text.lines() {
            if line.contains("audio devices") { in_audio = true; continue; }
            if line.contains("video devices") { in_audio = false; continue; }
            if in_audio {
                // [AVFoundation indev @ 0x..] [0] MacBook Pro Microphone
                if let Some(pos) = line.rfind("] ") {
                    let name = line[pos + 2..].trim().to_string();
                    if !name.is_empty() { devices.push(name); }
                }
            }
        }
        devices
    } else {
        vec!["default".to_string()]
    }
}

fn between_quotes(s: &str) -> Option<String> {
    let start = s.find('"')? + 1;
    let end = s[start..].find('"')? + start;
    Some(s[start..end].to_string())
}

/// معلومات سريعة عن ملف فيديو: المدة وهل فيه صوت
pub struct ProbeInfo {
    pub duration: Option<f64>,
    pub has_audio: bool,
}

pub fn probe(ffmpeg: &Path, file: &Path) -> ProbeInfo {
    let out = command(ffmpeg)
        .arg("-hide_banner")
        .arg("-i")
        .arg(file)
        .stdin(Stdio::null())
        .output();
    let text = out.map(|o| String::from_utf8_lossy(&o.stderr).to_string()).unwrap_or_default();
    let has_audio = text.contains("Audio:");
    let duration = text
        .lines()
        .find_map(|l| l.trim().strip_prefix("Duration: "))
        .and_then(|rest| rest.split(',').next())
        .and_then(parse_hms);
    ProbeInfo { duration, has_audio }
}

fn parse_hms(s: &str) -> Option<f64> {
    let parts: Vec<&str> = s.trim().split(':').collect();
    if parts.len() != 3 { return None; }
    let h: f64 = parts[0].parse().ok()?;
    let m: f64 = parts[1].parse().ok()?;
    let sec: f64 = parts[2].parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + sec)
}

/// صورة مصغرة + ملف معلومات صغير (المدة) لكل لقطة
pub fn make_thumb_and_meta(ffmpeg: &Path, video: &Path, thumbs_dir: &Path) {
    let _ = std::fs::create_dir_all(thumbs_dir);
    let Some(stem) = video.file_stem().map(|s| s.to_string_lossy().to_string()) else { return };
    let info = probe(ffmpeg, video);
    let at = info.duration.map(|d| (d * 0.25).min(3.0)).unwrap_or(0.0);
    let thumb = thumbs_dir.join(format!("{stem}.jpg"));
    let _ = command(ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-y", "-ss", &format!("{at:.2}")])
        .arg("-i").arg(video)
        .args(["-frames:v", "1", "-vf", "scale=480:-2", "-q:v", "5"])
        .arg(&thumb)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let meta = serde_json::json!({ "duration": info.duration, "hasAudio": info.has_audio });
    let _ = std::fs::write(thumbs_dir.join(format!("{stem}.json")), meta.to_string());
}
