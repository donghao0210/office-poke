//! Diagnostics: the log file, start-up facts, and a watchdog that notices when
//! a window's page never loads (the classic symptom of a missing or broken
//! Microsoft Edge WebView2 runtime on Windows: a blank white window).
//!
//! Log file (rotated at 1 MB, three old files kept; never contains the token):
//! - Windows: %LOCALAPPDATA%\io.github.donghao0210.officepoke\logs\office-poke.log
//! - macOS:   ~/Library/Logs/io.github.donghao0210.officepoke/office-poke.log
//! - Linux:   ~/.local/share/io.github.donghao0210.officepoke/logs/office-poke.log

use std::collections::HashSet;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Manager};

/// How long a page gets to load before we call it broken.
const PAGE_TIMEOUT: Duration = Duration::from_secs(15);

static READY: Mutex<Option<HashSet<String>>> = Mutex::new(None);
static WARNED: Mutex<bool> = Mutex::new(false);

pub fn log_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    use tauri_plugin_log::{RotationStrategy, Target, TargetKind};
    tauri_plugin_log::Builder::new()
        .clear_targets()
        .targets([
            Target::new(TargetKind::LogDir {
                file_name: Some("office-poke".into()),
            }),
            Target::new(TargetKind::Stderr),
        ])
        .level(log::LevelFilter::Info)
        // Dependencies are chatty at info level.
        .level_for("tao", log::LevelFilter::Warn)
        .level_for("wry", log::LevelFilter::Warn)
        .level_for("reqwest", log::LevelFilter::Warn)
        .level_for("hyper", log::LevelFilter::Warn)
        .level_for("hyper_util", log::LevelFilter::Warn)
        .max_file_size(1_000_000)
        .rotation_strategy(RotationStrategy::KeepSome(3))
        .build()
}

/// One line about this run, so a log from someone's PC says what it was.
pub fn log_startup(app: &AppHandle) {
    let webview = tauri::webview_version().unwrap_or_else(|e| format!("unavailable ({e})"));
    log::info!(
        "Office Poke {} starting on {} {} (webview {webview}); log dir {}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        app.path()
            .app_log_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
    );
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("panic: {info}");
        default_hook(info);
    }));
}

/// Pages forward uncaught script errors here so they land in the log file.
#[tauri::command]
pub fn page_error(window: tauri::WebviewWindow, message: String) {
    let message: String = message.chars().take(500).collect();
    log::error!("script error in {}: {message}", window.label());
}

/// Pages call this when their script has run.
#[tauri::command]
pub fn page_ready(window: tauri::WebviewWindow) {
    log::info!("page ready: {}", window.label());
    READY
        .lock()
        .unwrap()
        .get_or_insert_with(HashSet::new)
        .insert(window.label().to_string());
}

/// Has this window's page loaded (and not been closed since)?
pub fn is_ready(label: &str) -> bool {
    READY
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|s| s.contains(label))
}

/// Forget a window's page (it is being closed).
pub fn forget(label: &str) {
    if let Some(set) = READY.lock().unwrap().as_mut() {
        set.remove(label);
    }
}

/// Start the watchdog for a window that is about to be created.
pub fn expect_page(app: &AppHandle, label: &str) {
    let app = app.clone();
    let label = label.to_string();
    if let Some(set) = READY.lock().unwrap().as_mut() {
        set.remove(&label);
    }
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(PAGE_TIMEOUT).await;
        let ready = READY
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|s| s.contains(&label));
        let exists = app.get_webview_window(&label).is_some();
        if !ready && exists {
            page_never_loaded(&label);
        }
    });
}

fn page_never_loaded(label: &str) {
    let webview = tauri::webview_version().unwrap_or_else(|e| format!("unavailable ({e})"));
    log::error!(
        "the {label} window's page did not load within {}s (webview {webview}); \
         WebView2 may be missing or broken",
        PAGE_TIMEOUT.as_secs()
    );
    let mut warned = WARNED.lock().unwrap();
    if *warned {
        return;
    }
    *warned = true;
    drop(warned);
    #[cfg(windows)]
    {
        let text = format!(
            "Office Poke can't show its window.\n\n\
             The Microsoft Edge WebView2 Runtime it uses seems to be missing or \
             broken (version: {webview}).\n\n\
             To fix it: Settings > Apps > Installed apps > Microsoft Edge WebView2 \
             Runtime > Modify > Repair, or install it from \
             https://developer.microsoft.com/microsoft-edge/webview2/ \
             (Evergreen Bootstrapper), then restart Office Poke."
        );
        // A message box blocks its own thread only, never the UI thread.
        std::thread::spawn(move || win32::message_box("Office Poke", &text));
    }
}

#[cfg(windows)]
mod win32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_TOPMOST,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn message_box(title: &str, text: &str) {
        let (t, m) = (wide(title), wide(text));
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                m.as_ptr(),
                t.as_ptr(),
                MB_OK | MB_ICONWARNING | MB_TOPMOST | MB_SETFOREGROUND,
            );
        }
    }
}
