//! «لقطاتي»: عرض اللقطات، حذفها، تغيير اسمها، وفتح مجلدها.

use crate::recorder::AppState;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub modified: u64,
    pub thumb: Option<String>,
    pub duration: Option<f64>,
}

pub fn list(state: &AppState) -> Vec<Clip> {
    let recording_now = state.session.lock().unwrap().as_ref().map(|s| s.path.clone());
    let thumbs = state.thumbs_dir();
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(&state.clips_dir) else { return out };
    for e in rd.flatten() {
        let p = e.path();
        let is_mp4 = p.extension().map(|x| x.eq_ignore_ascii_case("mp4")).unwrap_or(false);
        if !is_mp4 || Some(&p) == recording_now.as_ref() {
            continue;
        }
        if p.to_string_lossy().contains(".__tmp") {
            continue;
        }
        let meta = match e.metadata() { Ok(m) => m, Err(_) => continue };
        let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let thumb = thumbs.join(format!("{stem}.jpg"));
        let duration = std::fs::read_to_string(thumbs.join(format!("{stem}.json")))
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| v.get("duration").and_then(|d| d.as_f64()));
        out.push(Clip {
            path: p.to_string_lossy().to_string(),
            name: stem,
            size: meta.len(),
            modified: meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0),
            thumb: if thumb.is_file() { Some(thumb.to_string_lossy().to_string()) } else { None },
            duration,
        });
    }
    out.sort_by(|a, b| b.modified.cmp(&a.modified));
    out
}

/// نتأكد إن الملف داخل مجلد اللقطات (حماية من حذف أي ملف ثاني بالغلط)
pub fn inside_clips(state: &AppState, p: &Path) -> Result<PathBuf, String> {
    let base = std::fs::canonicalize(&state.clips_dir).map_err(|e| e.to_string())?;
    let full = std::fs::canonicalize(p).map_err(|_| "الملف مو موجود".to_string())?;
    if full.starts_with(&base) { Ok(full) } else { Err("الملف خارج مجلد اللقطات".into()) }
}

fn side_files(state: &AppState, video: &Path) -> Vec<PathBuf> {
    let stem = video.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    vec![
        state.thumbs_dir().join(format!("{stem}.jpg")),
        state.thumbs_dir().join(format!("{stem}.json")),
    ]
}

pub fn delete(state: &AppState, path: &str) -> Result<(), String> {
    let full = inside_clips(state, Path::new(path))?;
    std::fs::remove_file(&full).map_err(|e| format!("ما قدرت أحذف الملف: {e}"))?;
    for f in side_files(state, &full) {
        let _ = std::fs::remove_file(f);
    }
    Ok(())
}

pub fn rename(state: &AppState, path: &str, new_name: &str) -> Result<String, String> {
    let full = inside_clips(state, Path::new(path))?;
    let clean: String = new_name
        .chars()
        .filter(|c| !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect();
    let clean = clean.trim();
    if clean.is_empty() {
        return Err("الاسم فاضي".into());
    }
    let target = state.clips_dir.join(format!("{clean}.mp4"));
    if target.exists() {
        return Err("فيه لقطة بنفس الاسم".into());
    }
    let old_side = side_files(state, &full);
    std::fs::rename(&full, &target).map_err(|e| format!("ما قدرت أغير الاسم: {e}"))?;
    let new_side = side_files(state, &target);
    for (o, n) in old_side.iter().zip(new_side.iter()) {
        let _ = std::fs::rename(o, n);
    }
    Ok(target.to_string_lossy().to_string())
}

/// يفتح مجلد اللقطات (أو يحدد ملف معيّن) في مستكشف الملفات
pub fn open_folder(state: &AppState, select: Option<String>) {
    let _ = std::fs::create_dir_all(&state.clips_dir);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut c = std::process::Command::new("explorer");
        match select {
            Some(f) => { c.raw_arg(format!("/select,\"{f}\"")); }
            None => { c.arg(&state.clips_dir); }
        }
        let _ = c.spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let mut c = std::process::Command::new("open");
        match select {
            Some(f) => { c.arg("-R").arg(f); }
            None => { c.arg(&state.clips_dir); }
        }
        let _ = c.spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = select;
        let _ = std::process::Command::new("xdg-open").arg(&state.clips_dir).spawn();
    }
}
