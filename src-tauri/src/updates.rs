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

/// Check for an update. `interactive` (from the menu) installs it and
/// restarts; the quiet start-up check only mentions it.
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
            match update.download_and_install(|_, _| {}, || {}).await {
                Ok(()) => app.restart(),
                Err(e) => crate::toast::show(app, &format!("⚠️ Update failed: {e}")),
            }
        }
        Ok(Some(update)) => crate::toast::show(
            app,
            &format!(
                "Office Poke {} is available: tray menu → Check for updates",
                update.version
            ),
        ),
        Ok(None) if interactive => crate::toast::show(app, "✅ Office Poke is up to date"),
        Ok(None) => {}
        Err(e) if interactive => {
            crate::toast::show(app, &format!("⚠️ Can't check for updates: {e}"))
        }
        Err(e) => eprintln!("office-poke: update check: {e}"),
    }
}
