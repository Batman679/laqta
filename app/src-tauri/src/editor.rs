//! محرر اللقطات: قص، كتم/تعديل الصوت، إضافة صوت، إضاءة وتباين وتشبع، وسرعة.

use crate::clips;
use crate::ffmpeg;
use crate::recorder::AppState;
use serde::Deserialize;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tauri::{AppHandle, Emitter, Manager};

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct EditOptions {
    pub path: String,
    pub start: f64,
    pub end: f64,
    #[serde(default)]
    pub mute: bool,
    #[serde(default = "one")]
    pub volume: f64,
    #[serde(default)]
    pub music: Option<String>,
    #[serde(default = "one")]
    pub music_volume: f64,
    #[serde(default)]
    pub music_replace: bool,
    #[serde(default = "one")]
    pub brightness: f64,
    #[serde(default = "one")]
    pub contrast: f64,
    #[serde(default = "one")]
    pub saturation: f64,
    #[serde(default = "one")]
    pub speed: f64,
    /// true = يستبدل الأصلية، false = يحفظ نسخة جديدة
    #[serde(default)]
    pub replace: bool,
}
fn one() -> f64 { 1.0 }

fn near(a: f64, b: f64) -> bool { (a - b).abs() < 0.005 }

/// سلسلة atempo (كل وحدة لازم تكون بين 0.5 و 2)
fn atempo_chain(speed: f64) -> String {
    let mut parts = Vec::new();
    let mut s = speed;
    while s > 2.0 { parts.push("atempo=2.0".to_string()); s /= 2.0; }
    while s < 0.5 { parts.push("atempo=0.5".to_string()); s /= 0.5; }
    parts.push(format!("atempo={s:.4}"));
    parts.join(",")
}

pub fn run(app: &AppHandle, o: EditOptions) -> Result<String, String> {
    let state = app.state::<AppState>();
    let src = clips::inside_clips(&state, Path::new(&o.path))?;
    let info = ffmpeg::probe(&state.ffmpeg, &src);
    let total = info.duration.unwrap_or(o.end);

    let start = o.start.max(0.0);
    let end = if o.end <= 0.0 { total } else { o.end };
    if end - start < 0.2 {
        return Err("المقطع قصير جدًا".into());
    }
    let speed = o.speed.clamp(0.25, 4.0);
    let out_dur = (end - start) / speed;

    let stem = src.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "clip".into());
    let dir = src.parent().map(PathBuf::from).unwrap_or_else(|| state.clips_dir.clone());
    let out = if o.replace {
        dir.join(format!("{stem}.__tmp.mp4"))
    } else {
        let stamp = chrono::Local::now().format("%H-%M-%S").to_string();
        dir.join(format!("{stem}_edit_{stamp}.mp4"))
    };

    // نسخ سريع فقط لو ما فيه أي تغيير (القص الدقيق يحتاج إعادة ترميز)
    let untrimmed = start < 0.05 && (end - total).abs() < 0.1;
    let simple = untrimmed && !o.mute && near(o.volume, 1.0) && o.music.is_none()
        && near(o.brightness, 1.0) && near(o.contrast, 1.0) && near(o.saturation, 1.0) && near(speed, 1.0);

    let mut args: Vec<String> = vec!["-hide_banner", "-loglevel", "error", "-y", "-progress", "pipe:1", "-nostats"]
        .into_iter().map(String::from).collect();
    args.extend(["-ss".into(), format!("{start:.3}"), "-i".into(), src.to_string_lossy().to_string()]);

    if simple {
        // نسخة طبق الأصل بدون إعادة ترميز
        args.extend(["-t".into(), format!("{:.3}", end - start)]);
        args.extend(["-map", "0", "-c", "copy", "-avoid_negative_ts", "make_zero", "-movflags", "+faststart"].map(String::from));
    } else {
        let music = match &o.music {
            Some(m) if Path::new(m).is_file() => Some(m.clone()),
            Some(_) => return Err("ملف الصوت مو موجود".into()),
            None => None,
        };
        if let Some(m) = &music {
            args.extend(["-i".into(), m.clone()]);
        }

        // ---- الصورة ----
        let mut vchain: Vec<String> = Vec::new();
        if !near(speed, 1.0) { vchain.push(format!("setpts=PTS/{speed:.4}")); }
        if !(near(o.brightness, 1.0) && near(o.contrast, 1.0) && near(o.saturation, 1.0)) {
            let b = ((o.brightness - 1.0) * 0.5).clamp(-1.0, 1.0);
            vchain.push(format!("eq=brightness={b:.3}:contrast={:.3}:saturation={:.3}",
                o.contrast.clamp(0.0, 3.0), o.saturation.clamp(0.0, 3.0)));
        }
        if vchain.is_empty() { vchain.push("null".into()); }
        let mut graph = vec![format!("[0:v]{}[v]", vchain.join(","))];

        // ---- الصوت ----
        let use_orig = info.has_audio && !o.mute && !(music.is_some() && o.music_replace);
        let mut labels: Vec<&str> = Vec::new();
        if use_orig {
            let mut a = Vec::new();
            if !near(speed, 1.0) { a.push(atempo_chain(speed)); }
            a.push(format!("volume={:.3}", o.volume.clamp(0.0, 4.0)));
            graph.push(format!("[0:a]{}[a0]", a.join(",")));
            labels.push("[a0]");
        }
        if music.is_some() {
            graph.push(format!("[1:a]volume={:.3}[a1]", o.music_volume.clamp(0.0, 4.0)));
            labels.push("[a1]");
        }
        let audio_label = match labels.len() {
            0 => None,
            1 => Some(labels[0].to_string()),
            _ => {
                graph.push("[a0][a1]amix=inputs=2:duration=first:dropout_transition=0:normalize=0[aout]".into());
                Some("[aout]".to_string())
            }
        };

        args.extend(["-filter_complex".into(), graph.join(";"), "-map".into(), "[v]".into()]);
        match &audio_label {
            Some(l) => {
                args.extend(["-map".into(), l.clone(), "-c:a".into(), "aac".into(), "-b:a".into(), "192k".into()]);
            }
            None => args.push("-an".into()),
        }
        let enc = state.encoder();
        args.extend(ffmpeg::encoder_args(&enc, 2, 60));
        args.extend(["-pix_fmt".into(), ffmpeg::pix_fmt_for(&enc).into()]);
        args.extend(["-t".into(), format!("{out_dur:.3}"), "-movflags".into(), "+faststart".into()]);
    }
    args.push(out.to_string_lossy().to_string());

    // ---- التشغيل + نسبة التقدم ----
    let _ = std::fs::create_dir_all(state.logs_dir());
    let log_path = state.logs_dir().join("edit.log");
    let log = File::create(&log_path).map_err(|e| e.to_string())?;
    let mut child = ffmpeg::command(&state.ffmpeg)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(log))
        .spawn()
        .map_err(|e| format!("ما اشتغل FFmpeg: {e}"))?;

    if let Some(stdout) = child.stdout.take() {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some(v) = line.strip_prefix("out_time_us=").or_else(|| line.strip_prefix("out_time_ms=")) {
                if let Ok(us) = v.trim().parse::<f64>() {
                    let p = (us / 1_000_000.0 / out_dur.max(0.1)).clamp(0.0, 1.0);
                    let _ = app.emit("edit-progress", p);
                }
            }
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let ok = status.success() && std::fs::metadata(&out).map(|m| m.len() > 1024).unwrap_or(false);
    if !ok {
        let _ = std::fs::remove_file(&out);
        let err = std::fs::read_to_string(&log_path).unwrap_or_default();
        let err: String = err.lines().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
        return Err(if err.is_empty() { "صار خطأ أثناء الحفظ".into() } else { err });
    }

    // ---- الاستبدال أو الحفظ كنسخة ----
    let final_path = if o.replace {
        let _ = std::fs::remove_file(&src);
        std::fs::rename(&out, &src).map_err(|e| format!("ما قدرت أستبدل الملف (يمكن مفتوح؟): {e}"))?;
        src.clone()
    } else {
        out
    };
    ffmpeg::make_thumb_and_meta(&state.ffmpeg, &final_path, &state.thumbs_dir());
    let _ = app.emit("edit-progress", 1.0f64);
    let _ = app.emit("clips-changed", ());
    Ok(final_path.to_string_lossy().to_string())
}
