// يخفي نافذة الأوامر السوداء في ويندوز
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autogame;
mod clips;
mod editor;
mod ffmpeg;
mod recorder;
mod winlist;

use recorder::{AppState, RecOptions};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct InitInfo {
    os: String,
    ffmpeg_ok: bool,
    encoder: Option<String>,
    clips_dir: String,
    monitors: Vec<recorder::MonitorGeo>,
    max_secs: u64,
}

#[tauri::command]
async fn init_info(app: AppHandle, state: State<'_, AppState>) -> Result<InitInfo, String> {
    Ok(InitInfo {
        os: std::env::consts::OS.to_string(),
        ffmpeg_ok: ffmpeg::is_working(&state.ffmpeg),
        encoder: state.encoder.lock().unwrap().clone(),
        clips_dir: state.clips_dir.to_string_lossy().to_string(),
        monitors: recorder::monitors(&app),
        max_secs: recorder::MAX_SECS,
    })
}

#[tauri::command]
async fn get_encoder(state: State<'_, AppState>) -> Result<String, String> {
    Ok(state.encoder())
}

#[tauri::command]
async fn list_windows() -> Result<Vec<winlist::WinInfo>, String> {
    let mut w = winlist::list_windows();
    w.retain(|x| !x.title.contains("Laqta") && !x.title.contains("لقطة"));
    Ok(w)
}

#[tauri::command]
async fn list_audio_devices(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    Ok(ffmpeg::list_audio_devices(&state.ffmpeg))
}

#[tauri::command]
async fn start_recording(app: AppHandle, opts: RecOptions) -> Result<String, String> {
    if opts.mode == "game" {
        autogame::start_watch(app, opts);
        return Ok(String::new());
    }
    let label = match opts.mode.as_str() {
        "window" => opts.window_title.clone().unwrap_or_else(|| "window".into()),
        _ => "screen".to_string(),
    };
    recorder::start(&app, &opts, &label, false).map(|p| p.to_string_lossy().to_string())
}

#[tauri::command]
async fn stop_recording(app: AppHandle) -> Result<(), String> {
    autogame::stop_watch(&app);
    recorder::stop(&app);
    Ok(())
}

#[tauri::command]
fn rec_status(state: State<'_, AppState>) -> recorder::Status {
    recorder::status(&state)
}

#[tauri::command]
async fn list_clips(state: State<'_, AppState>) -> Result<Vec<clips::Clip>, String> {
    Ok(clips::list(&state))
}

#[tauri::command]
async fn delete_clip(app: AppHandle, state: State<'_, AppState>, path: String) -> Result<(), String> {
    clips::delete(&state, &path)?;
    let _ = app.emit("clips-changed", ());
    Ok(())
}

#[tauri::command]
async fn rename_clip(app: AppHandle, state: State<'_, AppState>, path: String, name: String) -> Result<String, String> {
    let p = clips::rename(&state, &path, &name)?;
    let _ = app.emit("clips-changed", ());
    Ok(p)
}

#[tauri::command]
async fn open_clips_folder(state: State<'_, AppState>, select: Option<String>) -> Result<(), String> {
    clips::open_folder(&state, select);
    Ok(())
}

#[tauri::command]
async fn pick_audio_file(app: AppHandle) -> Result<Option<String>, String> {
    let picked = app
        .dialog()
        .file()
        .set_title("اختر ملف صوت")
        .add_filter("صوت", &["mp3", "wav", "m4a", "aac", "ogg", "flac", "opus"])
        .blocking_pick_file();
    Ok(picked.and_then(|f| f.into_path().ok()).map(|p| p.to_string_lossy().to_string()))
}

#[tauri::command]
async fn edit_clip(app: AppHandle, opts: editor::EditOptions) -> Result<String, String> {
    editor::run(&app, opts)
}

fn clips_dir(app: &AppHandle) -> std::path::PathBuf {
    let base = app
        .path()
        .video_dir()
        .or_else(|_| app.path().home_dir().map(|h| h.join("Videos")))
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join("Laqta")
}

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        let _ = app.emit("hotkey-toggle", ());
                    }
                })
                .build(),
        )
        .setup(|app| {
            let handle = app.handle().clone();
            let ff = ffmpeg::locate(&handle);
            let dir = clips_dir(&handle);
            let _ = std::fs::create_dir_all(&dir);

            app.manage(AppState {
                ffmpeg: ff,
                clips_dir: dir,
                encoder: Mutex::new(None),
                session: Mutex::new(None),
                watching: AtomicBool::new(false),
                current_game: Mutex::new(None),
                next_id: AtomicU64::new(1),
            });

            // نحدد أخف ترميز بالخلفية عشان البرنامج يفتح بسرعة
            let h2 = handle.clone();
            std::thread::spawn(move || {
                let enc = h2.state::<AppState>().encoder();
                let _ = h2.emit("encoder-ready", enc);
            });

            recorder::spawn_monitor(handle.clone());

            // Alt+F9 يبدأ/يوقف التسجيل (لو كان محجوز من برنامج ثاني نتجاهله)
            let _ = handle.global_shortcut().register("Alt+F9");

            if let Some(w) = app.get_webview_window("main") {
                let _ = w.maximize();
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            init_info,
            get_encoder,
            list_windows,
            list_audio_devices,
            start_recording,
            stop_recording,
            rec_status,
            list_clips,
            delete_clip,
            rename_clip,
            open_clips_folder,
            pick_audio_file,
            edit_clip,
        ])
        .build(tauri::generate_context!())
        .expect("ما قدر البرنامج يشتغل");

    app.run(|handle, event| {
        if let RunEvent::Exit = event {
            recorder::shutdown(handle);
        }
    });
}
