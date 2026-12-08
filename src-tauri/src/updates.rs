//! Self-update from the release feed (Tauri updater, signed with our updater key).

use tauri::AppHandle;
use tauri_plugin_updater::UpdaterExt;

/// Where `latest.json` lives. Set `OFFICE_POKE_UPDATE_URL` at build time to
/// point somewhere else (see README, "Updates").
pub fn feed_url() -> &'static str {
    option_env!("OFFICE_POKE_UPDATE_URL").unwrap_or(
        "https://github.com/donghao0210/office-poke/releases/latest/download/latest.json",
    )
}

/// How often running apps look for a new release in the background.
pub const BACKGROUND_EVERY: std::time::Duration = std::time::Duration::from_secs(6 * 3600);

/// The newest version already mentioned by a background check.
static NOTIFIED: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// True (and remembered) the first time `version` is seen.
fn should_announce(notified: &mut Option<String>, version: &str) -> bool {
    if notified.as_deref() == Some(version) {
        return false;
    }
    *notified = Some(version.to_string());
    true
}

/// Check 20 s after start, then every 6 hours, for as long as the app runs.
pub async fn background_loop(app: AppHandle) {
    tokio::time::sleep(std::time::Duration::from_secs(20)).await;
    loop {
        check(&app, false).await;
        tokio::time::sleep(BACKGROUND_EVERY).await;
    }
}

/// Release notes for a version.
pub fn release_notes_url(version: &str) -> String {
    let feed = feed_url();
    // https://github.com/<owner>/<repo>/releases/latest/download/latest.json
    let base = feed
        .split("/releases/")
        .next()
        .unwrap_or("https://github.com/donghao0210/office-poke");
    format!("{base}/releases/tag/v{version}")
}

/// After an update: "✅ Updated to Office Poke X" with "What's new", once.
pub fn announce_if_updated(app: &AppHandle, had_settings: bool) {
    use tauri::Manager;
    let current = env!("CARGO_PKG_VERSION");
    let st = app.state::<crate::app::AppState>();
    let last = st.settings.lock().unwrap().last_version.clone();
    if crate::settings::just_updated(last.as_deref(), current, had_settings) {
        log::info!(
            "updated from {} to {current}",
            last.as_deref().unwrap_or("an older version")
        );
        crate::toast::show_with_link(
            app,
            &format!("✅ Updated to Office Poke {current}"),
            "What's new",
            &release_notes_url(current),
            15_000,
        );
    }
    if last.as_deref() != Some(current) {
        st.settings.lock().unwrap().last_version = Some(current.to_string());
        st.save_settings();
    }
}

/// Install a downloaded update.
///
/// On Windows the updater launches the installer and then ends the process
/// with `std::process::exit`. Doing that from a background thread while
/// WebView2 windows are open can leave the process hung (and the installer
/// waiting for it). So: run it on the main thread, after closing every
/// window. On macOS the bundle is swapped in place and we restart.
fn install_on_main_thread(app: &AppHandle, update: tauri_plugin_updater::Update, bytes: Vec<u8>) {
    #[cfg(windows)]
    use tauri::Manager;
    let app2 = app.clone();
    let _ = app.run_on_main_thread(move || {
        #[cfg(windows)]
        for (label, w) in app2.webview_windows() {
            log::info!("closing {label} before installing");
            let _ = w.destroy();
        }
        match update.install(&bytes) {
            Ok(()) => {
                // Windows never gets here (the updater exits the process).
                log::info!("update installed, restarting");
                app2.restart();
            }
            Err(e) => {
                log::error!("update install failed: {e}");
                // On Windows the windows are gone; start fresh.
                #[cfg(windows)]
                app2.restart();
                #[cfg(not(windows))]
                crate::toast::show(&app2, &format!("⚠️ Update failed: {e}"));
            }
        }
    });
}

/// Check for an update. `interactive` (from the menu) installs it and
/// restarts; the quiet background check only mentions it (once per version).
pub async fn check(app: &AppHandle, interactive: bool) {
    let result = async {
        let url = feed_url()
            .parse()
            .map_err(|e| format!("bad update URL: {e}"))?;
        let updater = app
            .updater_builder()
            .endpoints(vec![url])
            .map_err(|e| e.to_string())?
            .build()
            .map_err(|e| e.to_string())?;
        updater.check().await.map_err(|e| e.to_string())
    }
    .await;

    match result {
        Ok(Some(update)) if interactive => {
            crate::toast::show(
                app,
                &format!(
                    "⬇️ Updating to Office Poke {}… the app will restart",
                    update.version
                ),
            );
            log::info!(
                "installing update {} (from {})",
                update.version,
                env!("CARGO_PKG_VERSION")
            );
            // On Windows the updater starts the installer and exits this
            // process itself; the installer relaunches the app. On macOS we
            // restart here.
            let bytes = match update.download(|_, _| {}, || {}).await {
                Ok(b) => b,
                Err(e) => {
                    log::error!("update download failed: {e}");
                    crate::toast::show(app, &format!("⚠️ Update failed: {e}"));
                    return;
                }
            };
            log::info!("update downloaded ({} bytes), installing", bytes.len());
            install_on_main_thread(app, update, bytes);
        }
        Ok(Some(update)) => {
            // Background checks mention each new version once, not every 6 h.
            if should_announce(&mut NOTIFIED.lock().unwrap(), &update.version) {
                crate::toast::show(
                    app,
                    &format!(
                        "Office Poke {} is available: tray menu → Check for updates",
                        update.version
                    ),
                );
            }
        }
        Ok(None) if interactive => crate::toast::show(app, "✅ Office Poke is up to date"),
        Ok(None) => {}
        Err(e) if interactive => {
            crate::toast::show(app, &format!("⚠️ Can't check for updates: {e}"))
        }
        Err(e) => log::warn!("update check: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_notes_link() {
        assert!(release_notes_url("0.2.3").ends_with("/office-poke/releases/tag/v0.2.3"));
        assert!(release_notes_url("0.2.3").starts_with("https://github.com/"));
    }

    #[test]
    fn each_version_is_announced_once() {
        let mut seen = None;
        assert!(should_announce(&mut seen, "0.2.1"));
        assert!(!should_announce(&mut seen, "0.2.1"));
        assert!(should_announce(&mut seen, "0.2.2"));
    }
}
