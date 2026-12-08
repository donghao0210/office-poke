//! Tray / menu-bar icon and its menu.

use crate::app::{self, now, AppState};
use crate::protocol::PokeKind;
use crate::settings::SnoozeChoice;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

const TRAY_ID: &str = "main";

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png"))?;
    TrayIconBuilder::with_id(TRAY_ID)
        .icon_templated(icon)
        .tooltip("Office Poke")
        .menu(&build_menu(app)?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, ev| on_menu(app, ev.id().as_ref()))
        .on_tray_icon_event(|tray, ev| match ev {
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                rect,
                ..
            } => app::toggle_picker_from_tray(tray.app_handle(), rect),
            // Remember where the icon is, for "Poke someone…" in the menu.
            TrayIconEvent::Click { rect, .. }
            | TrayIconEvent::Enter { rect, .. }
            | TrayIconEvent::Move { rect, .. } => app::remember_tray_rect(rect),
            _ => {}
        })
        .build(app)?;
    Ok(())
}

/// Rebuild the menu after pinned people, names or snooze change.
pub fn rebuild(app: &AppHandle) {
    let app2 = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let (Some(tray), Ok(menu)) = (app2.tray_by_id(TRAY_ID), build_menu(&app2)) {
            let _ = tray.set_menu(Some(menu));
        }
    });
}

fn build_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let st = app.state::<AppState>();
    let s = st.settings();
    let menu = Menu::new(app)?;

    let status = match (s.is_configured(), s.is_snoozed(now())) {
        (false, _) => "Not set up yet".to_string(),
        (true, true) => format!(
            "🔕 Snoozed {}",
            app::until_text(s.snoozed_until.unwrap_or(0))
        ),
        (true, false) => format!("{} · available", s.name),
    };
    menu.append(&MenuItem::with_id(
        app,
        "status",
        status,
        false,
        None::<&str>,
    )?)?;
    menu.append(&MenuItem::with_id(
        app,
        "open",
        "Poke someone…",
        true,
        None::<&str>,
    )?)?;

    if !s.pinned.is_empty() {
        menu.append(&PredefinedMenuItem::separator(app)?)?;
        let roster = st.roster.lock().unwrap();
        let come_here = Submenu::new(app, "🙋 Come here", true)?;
        for p in s.pinned.iter().take(crate::settings::MAX_PINNED) {
            let name = roster
                .get(&p.slug)
                .map(|x| x.name.clone())
                .unwrap_or_else(|| p.slug.clone());
            let busy = roster
                .get(&p.slug)
                .and_then(|x| x.busy_until(now()))
                .is_some();
            let suffix = if busy { " (busy)" } else { "" };
            let id = format!("poke:attention:{}", p.slug);
            menu.append(&MenuItem::with_id(
                app,
                id,
                format!("👀 {name}{suffix}"),
                true,
                None::<&str>,
            )?)?;
            let id = format!("poke:come_here:{}", p.slug);
            come_here.append(&MenuItem::with_id(
                app,
                id,
                format!("{name}{suffix}"),
                true,
                None::<&str>,
            )?)?;
        }
        menu.append(&come_here)?;
    }

    menu.append(&PredefinedMenuItem::separator(app)?)?;
    // Same choices and words as the status chip in the picker.
    let snoozed = s.is_snoozed(now());
    let status_title = if snoozed {
        format!(
            "Status: 🔕 Busy {}",
            app::until_text(s.snoozed_until.unwrap_or(0))
        )
    } else {
        "Status: ● Available".to_string()
    };
    let snooze = Submenu::with_items(
        app,
        status_title,
        true,
        &[
            &MenuItem::with_id(app, "snooze:off", "● Available", snoozed, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "snooze:min30", "Busy for 30 min", true, None::<&str>)?,
            &MenuItem::with_id(app, "snooze:hour1", "Busy for 1 hour", true, None::<&str>)?,
            &MenuItem::with_id(
                app,
                "snooze:end_of_day",
                "Busy for the rest of today",
                true,
                None::<&str>,
            )?,
        ],
    )?;
    menu.append(&snooze)?;
    menu.append(&MenuItem::with_id(
        app,
        "settings",
        "Settings…",
        true,
        None::<&str>,
    )?)?;
    menu.append(&MenuItem::with_id(
        app,
        "update",
        "Check for updates",
        true,
        None::<&str>,
    )?)?;
    menu.append(&MenuItem::with_id(
        app,
        "diagnostics",
        "Diagnostics…",
        true,
        None::<&str>,
    )?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(
        app,
        "quit",
        "Quit Office Poke",
        true,
        None::<&str>,
    )?)?;
    Ok(menu)
}

fn on_menu(app: &AppHandle, id: &str) {
    match id {
        "open" => app::show_picker(app, app::PickerAnchor::Tray(None)),
        "settings" => crate::commands::open_settings_window(app),
        "update" => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move { crate::updates::check(&app, true).await });
        }
        "diagnostics" => run_diagnostics(app),
        "quit" => app.exit(0),
        _ => {
            if let Some(rest) = id.strip_prefix("snooze:") {
                let choice = match rest {
                    "min30" => SnoozeChoice::Min30,
                    "hour1" => SnoozeChoice::Hour1,
                    "end_of_day" => SnoozeChoice::EndOfDay,
                    _ => SnoozeChoice::Off,
                };
                crate::commands::apply_snooze(app, choice);
            } else if let Some(rest) = id.strip_prefix("poke:") {
                let (kind, slug) = match rest.split_once(':') {
                    Some(("come_here", slug)) => (PokeKind::ComeHere, slug),
                    Some((_, slug)) => (PokeKind::Attention, slug),
                    None => return,
                };
                crate::commands::poke_and_toast(app, slug.to_string(), kind, None);
            }
        }
    }
}

/// Write the diagnostics report and open it in the default text editor
/// (off the event-handler thread).
pub fn run_diagnostics(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        match crate::diag_report::write(&app) {
            Ok(path) => {
                use tauri_plugin_opener::OpenerExt;
                let shown = path.display().to_string();
                if app.opener().open_path(shown.clone(), None::<&str>).is_err() {
                    crate::toast::show(&app, &format!("Diagnostics saved: {shown}"));
                }
            }
            Err(e) => crate::toast::show(&app, &format!("⚠️ Diagnostics failed: {e}")),
        }
    });
}
