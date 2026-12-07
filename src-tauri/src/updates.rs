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
                &format!("⬇️ Installing Office Poke {}…", update.version),
            );
            log::info!(
                "installing update {} (from {})",
                update.version,
                env!("CARGO_PKG_VERSION")
            );
            // On Windows the updater starts the installer and exits this
            // process itself; the installer relaunches the app. On macOS we
            // restart here.
            match update.download_and_install(|_, _| {}, || {}).await {
                Ok(()) => {
                    log::info!("update installed, restarting");
                    app.restart()
                }
                Err(e) => {
                    log::error!("update failed: {e}");
                    crate::toast::show(app, &format!("⚠️ Update failed: {e}"))
                }
            }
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
    fn each_version_is_announced_once() {
        let mut seen = None;
        assert!(should_announce(&mut seen, "0.2.1"));
        assert!(!should_announce(&mut seen, "0.2.1"));
        assert!(should_announce(&mut seen, "0.2.2"));
    }
}
