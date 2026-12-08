//! Office Poke: poke a colleague from the tray, over a self-hosted ntfy server.

pub mod app;
pub mod commands;
pub mod diag;
pub mod diag_report;
pub mod fit;
pub mod hotkeys;
pub mod ntfy;
pub mod platform;
pub mod protocol;
pub mod ratelimit;
pub mod roster;
pub mod settings;
pub mod toast;
pub mod tray;
pub mod updates;

use app::AppState;
use platform::{CARD, EDGE, PICKER, TOAST};
use tauri::{Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_global_shortcut::ShortcutState;

pub fn run() {
    let builder = tauri::Builder::default()
        // Must be first: a second launch just opens the picker of the first.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // `office-poke --diagnostics` writes the diagnostics report from
            // the running copy (same as tray menu → Diagnostics…).
            if args.iter().any(|a| a == "--diagnostics") {
                log::info!("second launch with --diagnostics");
                tray::run_diagnostics(app);
                return;
            }
            log::info!("second launch: showing the running instance");
            app::show_picker(app, app::PickerAnchor::Tray(None));
        }))
        .plugin(diag::log_plugin())
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    match hotkeys::action_for(app, shortcut) {
                        Some(hotkeys::Action::OpenPicker) => {
                            app::show_picker(app, app::PickerAnchor::Centre)
                        }
                        Some(hotkeys::Action::Poke { slug, kind }) => {
                            commands::poke_and_toast(app, slug, kind, None)
                        }
                        None => {}
                    }
                })
                .build(),
        )
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_updater::Builder::new().build());

    #[cfg(target_os = "macos")]
    let builder = builder.plugin(tauri_nspanel::init());

    builder
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            diag::page_ready,
            diag::page_error,
            commands::close_window,
            commands::set_avatar,
            commands::set_busy_until_time,
            commands::open_toast_link,
            commands::set_hidden,
            commands::leave_office_poke,
            fit::fit_content,
            commands::poke,
            commands::get_cards,
            commands::answer,
            commands::dismiss_card,
            commands::get_toasts,
            commands::dismiss_toast,
            commands::toggle_favourite,
            commands::hide_picker,
            commands::open_settings,
            commands::set_snooze,
            commands::save_settings,
            commands::parse_office_config,
            commands::test_connection,
            commands::check_updates,
        ])
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let config_dir = app.path().app_config_dir()?;
            // Before loading: tells an upgrade from a fresh install.
            let had_settings = config_dir.join("settings.json").exists();
            app.manage(AppState::new(config_dir));
            app.manage(toast::Toasts::default());
            let handle = app.handle().clone();
            diag::log_startup(&handle);

            diag::expect_page(&handle, platform::PICKER);
            create_windows(&handle)?;
            tauri::async_runtime::spawn(app::overlay_watchdog(handle.clone()));
            commands::import_handout_config(&handle);
            tray::create(&handle)?;
            updates::announce_if_updated(&handle, had_settings);
            let problems = hotkeys::apply(&handle);
            if !problems.is_empty() {
                toast::show(
                    &handle,
                    &format!("⚠️ Hotkey not available: {}", problems.join(", ")),
                );
            }

            let configured = app.state::<AppState>().settings().is_configured();
            if configured {
                let launch = app.state::<AppState>().settings().launch_at_login;
                commands::apply_autostart(&handle, launch);
                app::restart_connection(&handle);
                tauri::async_runtime::spawn(updates::background_loop(handle.clone()));
            } else {
                commands::open_settings_window(&handle);
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Office Poke")
        .run(|_app, event| {
            // A tray app keeps running with no windows open.
            if let RunEvent::ExitRequested {
                api, code: None, ..
            } = event
            {
                api.prevent_exit();
            }
        });
}

/// The picker, card, edge and toast windows live for the whole session,
/// hidden until needed.
fn create_windows(app: &tauri::AppHandle) -> tauri::Result<()> {
    let picker = WebviewWindowBuilder::new(app, PICKER, WebviewUrl::App("picker.html".into()))
        .title("Office Poke")
        .inner_size(app::PICKER_W, app::PICKER_H)
        // macOS: the first click on an inactive window acts at once instead
        // of only focusing it.
        .accept_first_mouse(true)
        .decorations(false)
        .transparent(true)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .visible(false)
        // No native shadow: on macOS it is drawn around the whole square
        // window. The panel's rounded card has a CSS shadow instead.
        .shadow(false)
        .build()?;
    let h = app.clone();
    picker.on_window_event(move |e| {
        if let WindowEvent::Focused(false) = e {
            commands::on_picker_blur(&h);
        }
    });
    platform::prepare(&picker);

    // Start each window at its one-item size; pages then measure themselves
    // (see fit.rs). On Linux/GTK a window can't shrink below its first size.
    let card_size = (
        app::CARD_W + 2.0 * app::CARD_MARGIN,
        app::CARD_H + 2.0 * app::CARD_MARGIN,
    );
    let toast_size = (
        toast::TOAST_W + 2.0 * toast::TOAST_MARGIN,
        toast::TOAST_H + 2.0 * toast::TOAST_MARGIN,
    );
    for (label, page, size) in [
        (EDGE, "edge.html", card_size),
        (CARD, "card.html", card_size),
        (TOAST, "toast.html", toast_size),
    ] {
        let w = WebviewWindowBuilder::new(app, label, WebviewUrl::App(page.into()))
            .title("Office Poke")
            .inner_size(size.0, size.1)
            // macOS: the card belongs to an app that is never active, so
            // without this the first click would only focus the webview.
            .accept_first_mouse(true)
            .decorations(false)
            .transparent(true)
            .resizable(false)
            .skip_taskbar(true)
            .always_on_top(true)
            .visible_on_all_workspaces(true)
            .focused(false)
            // Windows: not focusable = WS_EX_NOACTIVATE. macOS: the panel class decides.
            .focusable(cfg!(target_os = "macos") && label != EDGE)
            .shadow(false)
            .visible(false)
            .build()?;
        platform::prepare(&w);
    }
    Ok(())
}
