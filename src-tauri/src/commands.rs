//! Commands the web views call, plus helpers shared with the tray and hotkeys.

use crate::app::{self, now, AppState, CardItem, Conn};
use crate::platform::PICKER;
use crate::protocol::{Answer, PokeKind};
use crate::roster::PersonView;
use crate::settings::{
    self, normalize_server_url, slugify, unique_slug, OfficeConfig, Pinned, SnoozeChoice,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_autostart::ManagerExt as _;

/// Biggest avatar data URL we accept: it must fit in one ntfy message (4 KB).
pub const MAX_AVATAR_CHARS: usize = 3000;

#[derive(Serialize)]
pub struct Me {
    name: String,
    slug: String,
    avatar: Option<String>,
    snoozed_until: Option<i64>,
}

#[derive(Serialize)]
pub struct StateView {
    configured: bool,
    me: Me,
    conn: Conn,
    people: Vec<PersonView>,
    server_url: String,
    has_token: bool,
    pinned: Vec<Pinned>,
    picker_hotkey: String,
    launch_at_login: bool,
    sound: bool,
    sound_attention: String,
    sound_come_here: String,
    volume: f64,
    sounds: Vec<&'static str>,
    version: String,
    hidden: Vec<HiddenPerson>,
}

#[derive(Serialize)]
pub struct HiddenPerson {
    slug: String,
    name: String,
}

#[tauri::command]
pub fn get_state(st: State<'_, AppState>) -> StateView {
    let s = st.settings();
    let t = now();
    StateView {
        configured: s.is_configured(),
        me: Me {
            name: s.name.clone(),
            slug: s.slug.clone(),
            avatar: s.avatar.clone(),
            snoozed_until: s.snoozed_until.filter(|u| *u > t),
        },
        conn: st.conn.lock().unwrap().clone(),
        people: st.people(),
        server_url: s.server_url.clone(),
        has_token: !s.token.is_empty(),
        pinned: s.pinned.clone(),
        picker_hotkey: s.picker_hotkey.clone(),
        launch_at_login: s.launch_at_login,
        sound: s.sound,
        sound_attention: s.sound_attention.clone(),
        sound_come_here: s.sound_come_here.clone(),
        volume: s.volume,
        sounds: settings::SOUND_NAMES.to_vec(),
        version: env!("CARGO_PKG_VERSION").into(),
        hidden: {
            let r = st.roster.lock().unwrap();
            s.hidden
                .iter()
                .map(|slug| HiddenPerson {
                    slug: slug.clone(),
                    name: r
                        .get(slug)
                        .map(|p| p.name.clone())
                        .unwrap_or_else(|| slug.clone()),
                })
                .collect()
        },
    }
}

#[tauri::command]
pub async fn poke(
    app: AppHandle,
    slug: String,
    kind: PokeKind,
    note: Option<String>,
) -> Result<String, String> {
    app::send_poke(&app, &slug, kind, note).await
}

/// Poke from the tray or a hotkey, where there is no window to show the result.
pub fn poke_and_toast(app: &AppHandle, slug: String, kind: PokeKind, note: Option<String>) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let msg = match app::send_poke(&app, &slug, kind, note).await {
            Ok(name) => match kind {
                PokeKind::Attention => format!("👀 Poked {name}"),
                PokeKind::ComeHere => format!("🙋 Asked {name} to come over"),
            },
            Err(e) => format!("⚠️ {e}"),
        };
        crate::toast::show(&app, &msg);
    });
}

#[derive(Serialize)]
pub struct CardsView {
    cards: Vec<CardItem>,
    sound: bool,
    sound_attention: String,
    sound_come_here: String,
    volume: f64,
}

#[tauri::command]
pub fn get_cards(st: State<'_, AppState>) -> CardsView {
    let s = st.settings();
    CardsView {
        cards: st.cards.lock().unwrap().clone(),
        sound: s.sound,
        sound_attention: s.sound_attention,
        sound_come_here: s.sound_come_here,
        volume: s.volume,
    }
}

/// The receiver answers a card (or dismisses a Come here card: `seen`).
///
/// Returns at once: the reply is published in the background so the card
/// never waits on the network. The card stays until the page has shown its
/// "sent" state and calls `dismiss_card`. A failed send shows a toast.
#[tauri::command]
pub fn answer(app: AppHandle, poke_id: String, answer: Answer) {
    let from = {
        let st = app.state::<AppState>();
        let cards = st.cards.lock().unwrap();
        cards
            .iter()
            .find(|c| c.poke_id == poke_id)
            .map(|c| (c.from.clone(), c.from_name.clone()))
    };
    let Some((from, from_name)) = from.filter(|(f, _)| !f.is_empty()) else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        if let Err(e) = app::send_reply(&app, &poke_id, &from, answer, None).await {
            crate::toast::show(&app, &format!("⚠️ Couldn't answer {from_name}: {e}"));
        }
    });
}

/// Attention card timed out or was closed without a reply.
#[tauri::command]
pub fn dismiss_card(app: AppHandle, poke_id: String) {
    app::remove_card(&app, &poke_id);
}

#[tauri::command]
pub fn get_toasts(t: State<'_, crate::toast::Toasts>) -> Vec<crate::toast::ToastItem> {
    t.0.lock().unwrap().clone()
}

/// Open a toast's link ("What's new"). The page only passes the toast id;
/// the URL comes from the app, so a page can't open arbitrary links.
#[tauri::command]
pub fn open_toast_link(app: AppHandle, id: u64) {
    use tauri_plugin_opener::OpenerExt;
    let link = app
        .state::<crate::toast::Toasts>()
        .0
        .lock()
        .unwrap()
        .iter()
        .find(|t| t.id == id)
        .and_then(|t| t.link.clone());
    if let Some(url) = link {
        if let Err(e) = app.opener().open_url(url, None::<&str>) {
            log::warn!("opening link failed: {e}");
        }
    }
    crate::toast::dismiss(&app, id);
}

#[tauri::command]
pub fn dismiss_toast(app: AppHandle, id: u64) {
    crate::toast::dismiss(&app, id);
}

#[tauri::command]
pub fn toggle_favourite(app: AppHandle, slug: String) -> bool {
    let st = app.state::<AppState>();
    let on = st.settings.lock().unwrap().toggle_favourite(&slug);
    st.save_settings();
    let _ = app.emit("state-changed", ());
    on
}

/// "Hide from my list" (local only; undo in Settings).
#[tauri::command]
pub fn set_hidden(app: AppHandle, slug: String, hidden: bool) {
    let st = app.state::<AppState>();
    {
        let mut s = st.settings.lock().unwrap();
        s.hidden.retain(|x| *x != slug);
        if hidden {
            s.hidden.push(slug);
        }
    }
    st.save_settings();
    crate::tray::rebuild(&app);
    let _ = app.emit("state-changed", ());
}

/// "Leave Office Poke": tell everyone to drop us, then forget who we are on
/// this computer (the server and token stay, so rejoining is just a name).
#[tauri::command]
pub async fn leave_office_poke(app: AppHandle) -> Result<(), String> {
    let st = app.state::<AppState>();
    let s = st.settings();
    if !s.slug.is_empty() {
        if let Some(ntfy) = st.ntfy() {
            let body = crate::protocol::Envelope::new(crate::protocol::Payload::Bye {
                slug: s.slug.clone(),
                install_id: s.install_id.clone(),
                ts: now(),
            })
            .to_json();
            ntfy.publish(
                crate::protocol::ROSTER_TOPIC,
                &body,
                Some(&format!("{} left Office Poke", s.name)),
                1,
                &[],
            )
            .await
            .map_err(|e| format!("Couldn't tell the others: {e}"))?;
        }
    }
    {
        let mut s = st.settings.lock().unwrap();
        s.name.clear();
        s.slug.clear();
        s.avatar = None;
        s.recent.clear();
        s.pinned.clear();
        s.snoozed_until = None;
    }
    st.save_settings();
    crate::hotkeys::apply(&app);
    crate::app::restart_connection(&app);
    crate::tray::rebuild(&app);
    let _ = app.emit("state-changed", ());
    Ok(())
}

#[tauri::command]
pub fn hide_picker(app: AppHandle) {
    app::hide_picker(&app);
}

// Async on purpose: on Windows a synchronous command runs on the main thread,
// and creating a window there deadlocks WebView2 (blank window, app frozen).
#[tauri::command]
pub async fn open_settings(app: AppHandle) {
    app::hide_picker(&app);
    open_settings_window(&app);
}

/// Set (or clear) the profile photo and tell everyone straight away, without
/// waiting for Save. `avatar` is a small square JPEG data URL made by the
/// settings page.
#[tauri::command]
pub async fn set_avatar(app: AppHandle, avatar: Option<String>) -> Result<(), String> {
    if let Some(a) = &avatar {
        if !a.starts_with("data:image/") || a.len() > MAX_AVATAR_CHARS {
            return Err("That photo is too large; pick another or use initials".into());
        }
    }
    let st = app.state::<AppState>();
    st.settings.lock().unwrap().avatar = avatar;
    st.save_settings();
    let _ = app.emit("state-changed", ());
    if st.settings().is_configured() {
        app::announce(&app, true).await;
    }
    Ok(())
}

/// Close the calling window properly (destroys the native window and its
/// webview together). Pages use this instead of the DOM `window.close()`.
/// The long-lived windows (picker, card, edge, toast) are only hidden.
#[tauri::command]
pub async fn close_window(app: AppHandle, window: tauri::WebviewWindow) {
    let label = window.label().to_string();
    log::info!("closing window {label}");
    match label.as_str() {
        crate::platform::PICKER => app::hide_picker(&app),
        crate::platform::CARD | crate::platform::EDGE | crate::platform::TOAST => {}
        _ => {
            crate::diag::forget(&label);
            if let Err(e) = window.destroy() {
                log::warn!("closing {label} failed: {e}");
            }
        }
    }
}

/// Open (or bring forward) the settings window.
///
/// Safe to call from anywhere: the window is always built on a background
/// task. On Windows, building a webview window inside a synchronous command
/// or an event handler (such as the tray menu) deadlocks WebView2: the window
/// stays blank white and the whole app stops responding. That was the
/// 0.2.1 "blank settings, Not Responding" report.
pub fn open_settings_window(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Some(w) = app.get_webview_window("settings") {
            if crate::diag::is_ready("settings") {
                crate::platform::activate_app(&app);
                let _ = w.show();
                let _ = w.set_focus();
                return;
            }
            // A settings window whose page never loaded or has gone (the
            // blank-window case): don't revive it, replace it.
            log::warn!("settings window has no live page; recreating it");
            let _ = w.destroy();
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        crate::diag::expect_page(&app, "settings");
        match WebviewWindowBuilder::new(&app, "settings", WebviewUrl::App("settings.html".into()))
            .title("Office Poke settings")
            .inner_size(520.0, 720.0)
            .min_inner_size(420.0, 480.0)
            .center()
            .focused(true)
            // Let the page receive dropped image files (photo); Tauri's own
            // file-drop handling would swallow them.
            .disable_drag_drop_handler()
            .build()
        {
            Ok(_) => {
                log::info!("settings window opened");
                crate::platform::activate_app(&app);
            }
            Err(e) => log::error!("settings window failed: {e}"),
        }
    });
}

#[tauri::command]
pub fn set_snooze(app: AppHandle, choice: SnoozeChoice) {
    apply_snooze(&app, choice);
}

/// "Busy until HH:MM" from the picker's status menu: today, or tomorrow if
/// that time has already passed. Returns the end time.
#[tauri::command]
pub fn set_busy_until_time(app: AppHandle, hour: u32, minute: u32) -> Result<i64, String> {
    let until = settings::busy_until_time(chrono::Local::now(), hour, minute)
        .ok_or("That isn't a valid time")?;
    apply_snooze_until(&app, Some(until));
    Ok(until)
}

pub fn apply_snooze(app: &AppHandle, choice: SnoozeChoice) {
    apply_snooze_until(app, settings::snooze_until(choice, chrono::Local::now()));
}

/// Set (or clear) the snooze, save it, update the tray and every window, and
/// tell everyone at once; tell them again when it runs out.
pub fn apply_snooze_until(app: &AppHandle, until: Option<i64>) {
    let st = app.state::<AppState>();
    st.settings.lock().unwrap().snoozed_until = until;
    st.save_settings();
    crate::tray::rebuild(app);
    let _ = app.emit("state-changed", ());
    let app2 = app.clone();
    tauri::async_runtime::spawn(async move {
        app::announce(&app2, false).await;
        // Tell everyone again when the snooze runs out.
        if let Some(u) = until {
            let wait = (u - now()).max(0) as u64 + 2;
            tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
            let still = app2
                .state::<AppState>()
                .settings
                .lock()
                .unwrap()
                .snoozed_until
                == Some(u);
            if still {
                app2.state::<AppState>()
                    .settings
                    .lock()
                    .unwrap()
                    .snoozed_until = None;
                app2.state::<AppState>().save_settings();
                crate::tray::rebuild(&app2);
                let _ = app2.emit("state-changed", ());
                app::announce(&app2, false).await;
            }
        }
    });
}

#[derive(Deserialize)]
pub struct SettingsInput {
    server_url: String,
    /// Empty keeps the current token.
    token: String,
    name: String,
    avatar: Option<String>,
    pinned: Vec<Pinned>,
    picker_hotkey: String,
    launch_at_login: bool,
    sound: bool,
    #[serde(default)]
    sound_attention: Option<String>,
    #[serde(default)]
    sound_come_here: Option<String>,
    #[serde(default)]
    volume: Option<f64>,
}

#[derive(Serialize)]
pub struct SaveResult {
    slug: String,
    hotkey_problems: Vec<String>,
}

#[tauri::command]
pub async fn save_settings(app: AppHandle, input: SettingsInput) -> Result<SaveResult, String> {
    let st = app.state::<AppState>();
    let old = st.settings();
    let mut new = old.clone();

    new.server_url = normalize_server_url(&input.server_url)?;
    if !input.token.trim().is_empty() {
        new.token = input.token.trim().to_string();
    }
    if new.token.is_empty() {
        return Err("Enter the office token (or import the config file)".into());
    }
    let name = input.name.trim();
    if name.is_empty() {
        return Err("Enter your name".into());
    }
    new.name = crate::protocol::clip(name, 60);
    if let Some(a) = &input.avatar {
        if !a.starts_with("data:image/") || a.len() > MAX_AVATAR_CHARS {
            return Err("That photo is too large; pick another or use initials".into());
        }
    }
    new.avatar = input.avatar;
    new.pinned = input
        .pinned
        .into_iter()
        .filter(|p| !p.slug.is_empty())
        .map(|p| Pinned {
            slug: p.slug,
            hotkey: p.hotkey.filter(|h| !h.trim().is_empty()),
        })
        .take(settings::MAX_PINNED)
        .collect();
    new.picker_hotkey = input.picker_hotkey.trim().to_string();
    new.launch_at_login = input.launch_at_login;
    new.sound = input.sound;
    let known = |n: &Option<String>| {
        n.as_deref()
            .filter(|n| settings::SOUND_NAMES.contains(n))
            .map(str::to_string)
    };
    if let Some(n) = known(&input.sound_attention) {
        new.sound_attention = n;
    }
    if let Some(n) = known(&input.sound_come_here) {
        new.sound_come_here = n;
    }
    if let Some(v) = input.volume.filter(|v| v.is_finite()) {
        new.volume = v.clamp(0.0, 1.0);
    }
    crate::hotkeys::plan(&new)?;

    let connection_changed = new.server_url != old.server_url || new.token != old.token;
    if connection_changed {
        // The roster belongs to the server; start over.
        *st.roster.lock().unwrap() = Default::default();
    }
    *st.settings.lock().unwrap() = new.clone();

    if new.slug.is_empty() {
        // Pick a free address against the roster we can see right now.
        app::refresh_roster(&app).await;
        let base = slugify(&new.name, &new.install_id);
        let slug = {
            let r = st.roster.lock().unwrap();
            unique_slug(&base, |s| r.slug_taken(s, &new.install_id))
        };
        st.settings.lock().unwrap().slug = slug;
    }
    st.save_settings();

    let hotkey_problems = crate::hotkeys::apply(&app);
    apply_autostart(&app, new.launch_at_login);
    crate::tray::rebuild(&app);

    let slug = st.settings.lock().unwrap().slug.clone();
    if connection_changed || old.slug != slug || !old.is_configured() {
        app::restart_connection(&app);
    } else {
        let app2 = app.clone();
        tauri::async_runtime::spawn(async move { app::announce(&app2, true).await });
    }
    let _ = app.emit("state-changed", ());
    Ok(SaveResult {
        slug,
        hotkey_problems,
    })
}

pub fn apply_autostart(app: &AppHandle, on: bool) {
    let al = app.autolaunch();
    let res = if on { al.enable() } else { al.disable() };
    if let Err(e) = res {
        log::warn!("launch at login: {e}");
    }
}

/// Read the hand-out config file (contents passed from the settings page).
#[tauri::command]
pub fn parse_office_config(json: String) -> Result<(String, String), String> {
    let c = OfficeConfig::parse(&json)?;
    Ok((c.server_url, c.token))
}

/// Check that the server and token work before saving.
#[tauri::command]
pub async fn test_connection(
    app: AppHandle,
    server_url: String,
    token: String,
) -> Result<String, String> {
    let st = app.state::<AppState>();
    let url = normalize_server_url(&server_url)?;
    let token = if token.trim().is_empty() {
        st.settings().token
    } else {
        token.trim().to_string()
    };
    if token.is_empty() {
        return Err("No token yet".into());
    }
    let ntfy = crate::ntfy::Ntfy::new(st.http.clone(), &url, &token);
    let events = ntfy
        .poll(crate::protocol::ROSTER_TOPIC, "all")
        .await
        .map_err(|e| e.to_string())?;
    let people: std::collections::HashSet<_> = events
        .iter()
        .filter_map(|e| match crate::protocol::classify(e, "") {
            Some(crate::protocol::Incoming::Hello(h, _)) => Some(h.slug),
            _ => None,
        })
        .collect();
    Ok(format!(
        "Connected. {} colleague(s) on the roster.",
        people.len()
    ))
}

#[tauri::command]
pub async fn check_updates(app: AppHandle) {
    crate::updates::check(&app, true).await;
}

/// On first launch, pick up an `office-poke.json` handed out next to the
/// installer (home or Downloads folder).
pub fn import_handout_config(app: &AppHandle) {
    let st = app.state::<AppState>();
    if st.settings.lock().unwrap().has_connection() {
        return;
    }
    let dirs = [
        app.path().home_dir().ok(),
        app.path().download_dir().ok(),
        app.path().desktop_dir().ok(),
    ];
    for dir in dirs.into_iter().flatten() {
        let path = dir.join(settings::OFFICE_CONFIG_FILE);
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        match OfficeConfig::parse(&text) {
            Ok(c) => {
                let mut s = st.settings.lock().unwrap();
                s.server_url = c.server_url;
                s.token = c.token;
                drop(s);
                st.save_settings();
                log::info!("imported {}", path.display());
                return;
            }
            Err(e) => log::warn!("ignoring {}: {e}", path.display()),
        }
    }
}

/// The picker window gets hidden when it loses focus.
pub fn on_picker_blur(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(PICKER) {
        if w.is_visible().unwrap_or(false) {
            app::hide_picker(app);
        }
    }
}
