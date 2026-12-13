//! الوضع التلقائي: أي لعبة تشتغل يبدأ تسجيلها، ولما تقفل يوقف.
//! يفحص كل 3 ثواني فقط عشان يكون خفيف جدًا.

use crate::recorder::{self, AppState, RecOptions};
use crate::winlist;
use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use sysinfo::{Pid, ProcessRefreshKind, System};
use tauri::{AppHandle, Emitter, Manager};

/// ألعاب معروفة (أسماء ملفات التشغيل)
pub const KNOWN_GAMES: &[&str] = &[
    "valorant-win64-shipping.exe", "cs2.exe", "csgo.exe", "fortniteclient-win64-shipping.exe",
    "gta5.exe", "gta5_enhanced.exe", "rdr2.exe", "r5apex.exe", "r5apex_dx12.exe", "overwatch.exe",
    "robloxplayerbeta.exe", "league of legends.exe", "dota2.exe", "rocketleague.exe",
    "fc25.exe", "fc26.exe", "fifa23.exe", "cod.exe", "modernwarfare.exe", "blackops6.exe",
    "tslgame.exe", "eldenring.exe", "cyberpunk2077.exe", "fallguys_client_game.exe",
    "minecraft.windows.exe", "rainbowsix.exe", "rainbowsix_vulkan.exe", "destiny2.exe",
    "pubg.exe", "marvel-win64-shipping.exe", "deltaforce-win64-shipping.exe",
    "eafc25.exe", "nba2k25.exe", "forzahorizon5.exe", "witcher3.exe", "hogwartslegacy.exe",
    "palworld-win64-shipping.exe", "helldivers2.exe", "thefinals.exe", "warzone.exe",
];

/// برامج ما نعتبرها ألعاب حتى لو كانت بملء الشاشة
const NOT_GAMES: &[&str] = &[
    "explorer.exe", "laqta.exe", "chrome.exe", "msedge.exe", "firefox.exe", "opera.exe", "brave.exe",
    "vlc.exe", "mpc-hc64.exe", "potplayermini64.exe", "applicationframehost.exe", "searchhost.exe",
    "shellexperiencehost.exe", "startmenuexperiencehost.exe", "lockapp.exe", "textinputhost.exe",
    "powerpnt.exe", "zoom.exe", "ms-teams.exe", "teams.exe", "obs64.exe", "msedgewebview2.exe",
    "steamwebhelper.exe", "code.exe", "winword.exe", "excel.exe", "photos.exe", "netflix.exe",
];

fn pretty(name: &str) -> String {
    let n = name.trim_end_matches(".exe").trim_end_matches(".EXE");
    let n = n.replace("-Win64-Shipping", "").replace("-win64-shipping", "").replace("_", " ");
    n.trim().to_string()
}

fn detect(sys: &mut System, wanted: &HashSet<String>) -> Option<String> {
    sys.refresh_processes_specifics(ProcessRefreshKind::new());

    // 1) لعبة من القائمة شغالة
    for p in sys.processes().values() {
        let n = p.name().to_lowercase();
        if wanted.contains(&n) {
            return Some(pretty(p.name()));
        }
    }
    // 2) (ويندوز) أي برنامج بملء الشاشة وما هو من البرامج العادية
    if let Some(pid) = winlist::foreground_fullscreen_pid() {
        if let Some(p) = sys.process(Pid::from_u32(pid)) {
            let n = p.name().to_lowercase();
            if !NOT_GAMES.contains(&n.as_str()) {
                return Some(pretty(p.name()));
            }
        }
    }
    None
}

pub fn start_watch(app: AppHandle, opts: RecOptions) {
    let state = app.state::<AppState>();
    if state.watching.swap(true, Ordering::SeqCst) {
        return; // شغال من قبل
    }
    let _ = app.emit("watch-changed", true);

    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let mut wanted: HashSet<String> = KNOWN_GAMES.iter().map(|s| s.to_string()).collect();
        for g in &opts.game_names {
            let mut g = g.trim().to_lowercase();
            if g.is_empty() { continue; }
            if !g.ends_with(".exe") && cfg!(windows) { g.push_str(".exe"); }
            wanted.insert(g);
        }

        let mut sys = System::new();
        let mut misses = 0u8;
        let mut cooldown_until: Option<Instant> = None;
        let mut screen_opts = opts.clone();
        screen_opts.mode = "screen".into();

        while state.watching.load(Ordering::SeqCst) {
            let found = detect(&mut sys, &wanted);
            let recording = state.session.lock().unwrap().is_some();

            match found {
                Some(game) => {
                    misses = 0;
                    *state.current_game.lock().unwrap() = Some(game.clone());
                    let cooled = cooldown_until.map(|t| Instant::now() > t).unwrap_or(true);
                    if !recording && cooled {
                        match recorder::start(&app, &screen_opts, &game, true) {
                            Ok(_) => {
                                let _ = app.emit("game-detected", game);
                            }
                            Err(e) => {
                                let _ = app.emit("rec-error", e);
                                cooldown_until = Some(Instant::now() + Duration::from_secs(30));
                            }
                        }
                    }
                }
                None => {
                    let by_watcher = state.session.lock().unwrap().as_ref().map(|s| s.by_watcher).unwrap_or(false);
                    if by_watcher {
                        misses += 1;
                        if misses >= 2 {
                            recorder::stop(&app);
                            misses = 0;
                        }
                    }
                    if !recording {
                        *state.current_game.lock().unwrap() = None;
                    }
                }
            }

            // ننتظر 3 ثواني بخطوات صغيرة عشان الإيقاف يكون سريع
            for _ in 0..12 {
                if !state.watching.load(Ordering::SeqCst) { break; }
                std::thread::sleep(Duration::from_millis(250));
            }
        }

        // لما يطفي الوضع التلقائي، نوقف أي تسجيل بدأه هو
        let by_watcher = state.session.lock().unwrap().as_ref().map(|s| s.by_watcher).unwrap_or(false);
        if by_watcher {
            recorder::stop(&app);
        }
        *state.current_game.lock().unwrap() = None;
        let _ = app.emit("watch-changed", false);
    });
}

pub fn stop_watch(app: &AppHandle) {
    app.state::<AppState>().watching.store(false, Ordering::SeqCst);
}
