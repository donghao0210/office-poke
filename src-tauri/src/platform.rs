//! Platform glue for windows that must float above everything without taking
//! focus.
//!
//! - macOS: the card, the edge, the toast and the picker become `NSPanel`s
//!   (tauri-nspanel) at screen-saver level, joined to all Spaces and allowed
//!   beside full-screen apps. Card and edge are non-activating: showing or
//!   clicking them never activates Office Poke, so the app being typed in keeps
//!   focus.
//! - Windows: the card, edge and toast are created `focusable(false)` (tao sets
//!   `WS_EX_NOACTIVATE`) and shown with `SW_SHOWNOACTIVATE` + `HWND_TOPMOST`.
//! - Linux (dev only): best effort with plain always-on-top windows.

use tauri::{AppHandle, Manager, WebviewWindow};

pub const PICKER: &str = "picker";
pub const CARD: &str = "card";
pub const EDGE: &str = "edge";
pub const TOAST: &str = "toast";

#[cfg(target_os = "macos")]
mod mac {
    use tauri_nspanel::{tauri_panel, CollectionBehavior, PanelLevel, StyleMask, WebviewWindowExt};

    tauri_panel! {
        // Card: can become key only when clicked (so Esc works after a click).
        panel!(CardPanel {
            config: {
                can_become_key_window: true,
                is_floating_panel: true
            }
        })
        // Edge: never key, never main.
        panel!(EdgePanel {
            config: {
                can_become_key_window: false,
                is_floating_panel: true
            }
        })
        // Picker: takes keys (the user summoned it) without activating the app.
        panel!(PickerPanel {
            config: {
                can_become_key_window: true,
                is_floating_panel: true
            }
        })
    }

    fn behaviour() -> CollectionBehavior {
        CollectionBehavior::new()
            .can_join_all_spaces()
            .full_screen_auxiliary()
            .stationary()
            .ignores_cycle()
    }

    pub fn make_panel(win: &tauri::WebviewWindow, label: &str) -> tauri::Result<()> {
        let panel = match label {
            super::CARD | super::TOAST => win.to_panel::<CardPanel>()?,
            super::EDGE => win.to_panel::<EdgePanel>()?,
            _ => win.to_panel::<PickerPanel>()?,
        };
        panel.set_level(PanelLevel::ScreenSaver.value());
        let _ = panel.add_style_mask(StyleMask::empty().nonactivating_panel().into());
        panel.set_collection_behavior(behaviour().into());
        panel.set_hides_on_deactivate(false);
        // Only the rounded card may show: clear, non-opaque background and
        // no native shadow (AppKit draws it around the whole rectangle).
        // The cards draw their own CSS shadow.
        panel.set_transparent(true);
        panel.set_has_shadow(false);
        if label == super::EDGE {
            panel.set_ignores_mouse_events(true);
        }
        Ok(())
    }
}

/// Turn freshly built windows into the right native kind. Call on the main
/// thread (in `setup`).
#[cfg_attr(target_os = "linux", allow(unused_variables))]
pub fn prepare(win: &WebviewWindow) {
    #[cfg(target_os = "macos")]
    if let Err(e) = mac::make_panel(win, win.label()) {
        log::warn!("could not make {} a panel: {e}", win.label());
    }
    // Windows: start parked (click-through, off-screen, 1x1) until needed.
    #[cfg(windows)]
    park(win);
    // On Linux (GTK) this panics on a window that was never shown, so it is
    // applied after showing instead (see show_passive).
    #[cfg(not(target_os = "linux"))]
    if win.label() == EDGE {
        let _ = win.set_ignore_cursor_events(true);
    }
}

/// Bring Office Poke to the front (macOS). The app is a menu-bar app that is
/// normally never active, so a window or a file dialog it opens can end up
/// behind other apps; call this before showing Settings.
pub fn activate_app(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    {
        let _ = app.run_on_main_thread(|| {
            use tauri_nspanel::objc2::{class, msg_send, runtime::AnyObject};
            unsafe {
                let ns_app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
                if let Some(ns_app) = ns_app.as_ref() {
                    let _: () = msg_send![ns_app, activateIgnoringOtherApps: true];
                }
            }
        });
    }
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// Show a card/edge window without activating the app or taking focus.
pub fn show_passive(app: &AppHandle, label: &'static str) {
    let app2 = app.clone();
    let _ = app.run_on_main_thread(move || {
        #[cfg(target_os = "macos")]
        {
            use tauri_nspanel::ManagerExt;
            if let Ok(panel) = app2.get_webview_panel(label) {
                panel.order_front_regardless();
                return;
            }
        }
        let Some(win) = app2.get_webview_window(label) else {
            return;
        };
        #[cfg(windows)]
        {
            // Idle overlays are parked click-through (see park); the card and
            // toast take clicks while they show something, the glow never.
            let _ = win.set_ignore_cursor_events(label == EDGE);
            if let Ok(hwnd) = win.hwnd() {
                win32::show_no_activate(hwnd.0 as _);
                return;
            }
        }
        let _ = win.show();
        let _ = win.set_always_on_top(true);
        if label == EDGE {
            let _ = win.set_ignore_cursor_events(true);
        }
    });
}

/// Show the picker and give it keyboard focus (the user asked for it).
pub fn show_focused(app: &AppHandle, label: &'static str) {
    let app2 = app.clone();
    let _ = app.run_on_main_thread(move || {
        #[cfg(target_os = "macos")]
        {
            use tauri_nspanel::ManagerExt;
            if let Ok(panel) = app2.get_webview_panel(label) {
                panel.show_and_make_key();
                return;
            }
        }
        if let Some(win) = app2.get_webview_window(label) {
            #[cfg(windows)]
            let _ = win.set_ignore_cursor_events(false);
            let _ = win.show();
            let _ = win.set_always_on_top(true);
            let _ = win.set_focus();
        }
    });
}

pub fn hide(app: &AppHandle, label: &'static str) {
    let app2 = app.clone();
    let _ = app.run_on_main_thread(move || {
        #[cfg(target_os = "macos")]
        {
            use tauri_nspanel::ManagerExt;
            if let Ok(panel) = app2.get_webview_panel(label) {
                panel.hide();
                return;
            }
        }
        if let Some(win) = app2.get_webview_window(label) {
            // Windows: the overlays were shown with a raw ShowWindow (so they
            // never take focus), which tao doesn't know about; tao's hide()
            // then thinks the window is already hidden and does nothing. Hide
            // it ourselves, and drop it from the topmost band. (Before 0.2.5
            // the invisible toast stayed over the top-right corner and ate
            // clicks on other apps' minimize/maximize buttons.)
            #[cfg(windows)]
            park(&win);
            #[cfg(windows)]
            if let Ok(hwnd) = win.hwnd() {
                win32::hide(hwnd.0 as _);
            }
            let _ = win.hide();
        }
    });
}

/// Where idle windows wait on Windows: far off every monitor.
pub const PARK_AT: (i32, i32) = (-32000, -32000);

/// Make an idle overlay harmless even if something keeps it "visible" (for
/// example a screen-capture or monitoring hook): click-through
/// (WS_EX_TRANSPARENT | WS_EX_LAYERED via tao), off every monitor, and 1x1 px.
/// It is placed and sized again right before it is shown.
#[cfg(windows)]
pub fn park(win: &WebviewWindow) {
    use tauri::{PhysicalPosition, PhysicalSize};
    let _ = win.set_ignore_cursor_events(true);
    let _ = win.set_size(PhysicalSize::new(1u32, 1u32));
    let _ = win.set_position(PhysicalPosition::new(PARK_AT.0, PARK_AT.1));
}

/// Overlays that are visible but have nothing to show. `visible` and
/// `has_content` are (label, flag) pairs for the card, edge and toast.
pub fn stray_overlays(
    visible: &[(&'static str, bool)],
    has_content: &[(&'static str, bool)],
) -> Vec<&'static str> {
    visible
        .iter()
        .filter(|(label, vis)| {
            *vis && !has_content
                .iter()
                .any(|(l, content)| l == label && *content)
        })
        .map(|(label, _)| *label)
        .collect()
}

#[cfg(windows)]
mod win32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SWP_SHOWWINDOW, SW_SHOWNOACTIVATE,
    };

    pub fn hide(hwnd: windows_sys::Win32::Foundation::HWND) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_NOTOPMOST, SW_HIDE};
        unsafe {
            ShowWindow(hwnd, SW_HIDE);
            SetWindowPos(
                hwnd,
                HWND_NOTOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    pub fn show_no_activate(hwnd: windows_sys::Win32::Foundation::HWND) {
        unsafe {
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
}

/// Logical rectangle helpers for placing windows on the monitor under the cursor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn contains(&self, px: f64, py: f64) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

/// Where the poke card goes: top-centre of `screen` (the work area, so
/// already below the menu bar), pushed down if the cursor is over that spot
/// so a click in progress can't land on it.
pub fn card_rect(screen: Rect, w: f64, h: f64, cursor: Option<(f64, f64)>) -> Rect {
    let top_margin = 12.0;
    let mut r = Rect {
        x: screen.x + (screen.w - w) / 2.0,
        y: screen.y + top_margin,
        w,
        h,
    };
    if let Some((cx, cy)) = cursor {
        let guard = Rect {
            x: r.x - 24.0,
            y: r.y - 24.0,
            w: r.w + 48.0,
            h: r.h + 48.0,
        };
        if guard.contains(cx, cy) {
            r.y = cy + 48.0;
            // Not off the bottom of the screen.
            r.y = r.y.min(screen.y + screen.h - h - 12.0);
            if (Rect {
                x: r.x,
                y: r.y,
                w,
                h,
            })
            .contains(cx, cy)
            {
                // Cursor is near the bottom: go above it instead.
                r.y = (cy - h - 48.0).max(screen.y);
            }
        }
    }
    r
}

/// A logical point (x, y).
pub type Point = (f64, f64);

// ---------------------------------------------------------------------------
// Monitors.
//
// Windows are placed in the platform's *global* coordinate space, which
// differs:
// - macOS: points (logical). tao reports monitor rects as points x that
//   monitor's own scale, the cursor as points x the PRIMARY monitor's scale,
//   the tray icon as points x its own screen's scale, `monitor_from_point`
//   expects points, and `set_position(Physical)` divides by the window's
//   current scale. So on macOS we convert everything to points and place
//   windows with logical positions.
// - Windows/Linux: physical pixels. Positions and sizes are physical, and
//   `set_position(Logical)` would multiply by the window's CURRENT monitor's
//   scale, which is wrong when it moves to a monitor with another scale. So
//   we place windows with physical positions and sizes for the target monitor.
//
// Layout itself is done in "local" coordinates: logical pixels relative to
// the target monitor's top-left corner. That keeps the layout code the same
// on every platform and for every scale factor.

const MAC: bool = cfg!(target_os = "macos");

/// One monitor, in global units (points on macOS, physical px elsewhere).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    /// The whole monitor.
    pub full: Rect,
    /// The part not covered by the menu bar, Dock or taskbar.
    pub work: Rect,
    pub scale: f64,
    /// Global units per logical pixel: 1 on macOS (points), else `scale`.
    pub unit: f64,
}

impl Screen {
    /// Global rect -> local logical rect.
    pub fn to_local(&self, r: Rect) -> Rect {
        let u = self.unit;
        Rect {
            x: (r.x - self.full.x) / u,
            y: (r.y - self.full.y) / u,
            w: r.w / u,
            h: r.h / u,
        }
    }

    /// Local logical point -> global point.
    pub fn to_global(&self, (x, y): Point) -> Point {
        let u = self.unit;
        (self.full.x + x * u, self.full.y + y * u)
    }

    /// The whole monitor and its work area, in local logical units.
    pub fn local_full(&self) -> Rect {
        self.to_local(self.full)
    }
    pub fn local_work(&self) -> Rect {
        self.to_local(self.work)
    }
}

fn to_screen(m: &tauri::Monitor) -> Screen {
    let scale = m.scale_factor();
    let k = if MAC { scale } else { 1.0 };
    let (pos, size) = (m.position(), m.size());
    let full = Rect {
        x: pos.x as f64 / k,
        y: pos.y as f64 / k,
        w: size.width as f64 / k,
        h: size.height as f64 / k,
    };
    let wa = m.work_area();
    let mut work = Rect {
        x: wa.position.x as f64 / k,
        y: wa.position.y as f64 / k,
        w: wa.size.width as f64 / k,
        h: wa.size.height as f64 / k,
    };
    if work.w < 50.0 || work.h < 50.0 {
        work = full;
    }
    Screen {
        full,
        work,
        scale,
        unit: if MAC { 1.0 } else { scale },
    }
}

pub fn screens(app: &AppHandle) -> Vec<Screen> {
    app.available_monitors()
        .map(|ms| ms.iter().map(to_screen).collect())
        .unwrap_or_default()
}

fn primary(app: &AppHandle) -> Option<Screen> {
    app.primary_monitor().ok().flatten().map(|m| to_screen(&m))
}

/// The screen containing `p` (global units); else the nearest one.
pub fn screen_at(list: &[Screen], p: Point) -> Option<Screen> {
    if let Some(s) = list.iter().find(|s| s.full.contains(p.0, p.1)) {
        return Some(*s);
    }
    let dist = |s: &Screen| {
        let dx = (s.full.x - p.0).max(p.0 - (s.full.x + s.full.w)).max(0.0);
        let dy = (s.full.y - p.1).max(p.1 - (s.full.y + s.full.h)).max(0.0);
        dx * dx + dy * dy
    };
    list.iter()
        .min_by(|a, b| dist(a).total_cmp(&dist(b)))
        .copied()
}

/// The cursor in global units.
pub fn cursor_global(app: &AppHandle) -> Option<Point> {
    let c = app.cursor_position().ok()?;
    if MAC {
        // tao scales the cursor (in points) by the PRIMARY monitor's scale.
        let k = app
            .primary_monitor()
            .ok()
            .flatten()
            .map(|m| m.scale_factor())
            .unwrap_or(1.0);
        Some((c.x / k, c.y / k))
    } else {
        Some((c.x, c.y))
    }
}

/// The monitor under the mouse (falls back to the primary monitor), and the
/// cursor in that monitor's local logical coordinates.
pub fn cursor_screen(app: &AppHandle) -> Option<(Screen, Option<Point>)> {
    let list = screens(app);
    let cursor = cursor_global(app);
    let screen = cursor
        .and_then(|c| screen_at(&list, c))
        .or_else(|| primary(app))
        .or_else(|| list.first().copied())?;
    let local = cursor.map(|(x, y)| {
        let r = screen.to_local(Rect {
            x,
            y,
            w: 0.0,
            h: 0.0,
        });
        (r.x, r.y)
    });
    Some((screen, local))
}

/// The monitor a tray icon is on, and the icon in that monitor's local
/// logical coordinates. `pos`/`size` are tauri's (physical) tray rect.
pub fn tray_icon_screen(list: &[Screen], pos: Point, size: Point) -> Option<(Screen, Rect)> {
    tray_icon_screen_on(list, pos, size, MAC)
}

fn tray_icon_screen_on(
    list: &[Screen],
    pos: Point,
    size: Point,
    mac: bool,
) -> Option<(Screen, Rect)> {
    let found = if mac {
        // The rect is points x the scale of the screen the icon is on: find
        // the screen whose scale puts the icon inside it.
        list.iter().copied().find(|s| {
            let (cx, cy) = (
                (pos.0 + size.0 / 2.0) / s.scale,
                (pos.1 + size.1 / 2.0) / s.scale,
            );
            s.full.contains(cx, cy)
        })
    } else {
        screen_at(list, (pos.0 + size.0 / 2.0, pos.1 + size.1 / 2.0))
    }?;
    let k = if mac { found.scale } else { 1.0 };
    let icon = found.to_local(Rect {
        x: pos.0 / k,
        y: pos.1 / k,
        w: size.0 / k,
        h: size.1 / k,
    });
    Some((found, icon))
}

/// Move and size `win` to `local` (logical, relative to `screen`).
pub fn place(win: &WebviewWindow, screen: &Screen, local: Rect) {
    use tauri::{LogicalPosition, LogicalSize, PhysicalPosition, PhysicalSize};
    let (gx, gy) = screen.to_global((local.x, local.y));
    for step in placement_steps(MAC) {
        let _ = match (step, MAC) {
            (Step::Size, true) => win.set_size(LogicalSize::new(local.w, local.h)),
            (Step::Move, true) => win.set_position(LogicalPosition::new(gx, gy)),
            (Step::Size, false) => win.set_size(PhysicalSize::new(
                (local.w * screen.scale).round() as u32,
                (local.h * screen.scale).round() as u32,
            )),
            (Step::Move, false) => {
                win.set_position(PhysicalPosition::new(gx.round() as i32, gy.round() as i32))
            }
        };
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    Size,
    Move,
}

/// The order to size and move a window in.
///
/// - macOS: size FIRST. AppKit resizes a window keeping its bottom-left
///   corner fixed, so resizing after moving shifts the top edge; a glow
///   window grown to a full monitor would end up mostly above the screen
///   (the 0.2.4 "glow box doesn't fit the second monitor" bug).
/// - Windows/Linux: move first (Windows may rescale the window to the new
///   monitor's DPI on the way), then size for that monitor, then move again.
pub fn placement_steps(mac: bool) -> &'static [Step] {
    if mac {
        &[Step::Size, Step::Move]
    } else {
        &[Step::Move, Step::Size, Step::Move]
    }
}

/// Window position for a popover anchored to a tray / menu-bar icon.
///
/// The window is `w`×`h` with a transparent `pad` around the visible card.
/// The card opens just below the icon when the icon is in the top half of
/// the screen (macOS menu bar, a top taskbar) and just above it otherwise
/// (Windows taskbar at the bottom), centred on the icon and kept on screen.
pub fn popover_pos(screen: Rect, icon: Rect, w: f64, h: f64, pad: f64) -> (f64, f64) {
    let gap = 6.0;
    let mut x = icon.x + icon.w / 2.0 - w / 2.0;
    let mut y = if icon.y + icon.h / 2.0 < screen.y + screen.h / 2.0 {
        icon.y + icon.h + gap - pad
    } else {
        icon.y - gap - h + pad
    };
    // Keep the visible card on screen (the padding may hang over the edge).
    x = x.clamp(screen.x - pad + 4.0, screen.x + screen.w - w + pad - 4.0);
    y = y.clamp(screen.y - pad, screen.y + screen.h - h + pad);
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect {
        x: 0.0,
        y: 0.0,
        w: 1440.0,
        h: 900.0,
    };

    #[test]
    fn popover_under_menu_bar_icon() {
        // macOS: icon in the menu bar near the right edge.
        let icon = Rect {
            x: 1200.0,
            y: 0.0,
            w: 24.0,
            h: 24.0,
        };
        let (x, y) = popover_pos(SCREEN, icon, 396.0, 476.0, 18.0);
        assert_eq!(y, 24.0 + 6.0 - 18.0);
        assert_eq!(x, 1212.0 - 198.0);
    }

    #[test]
    fn popover_above_taskbar_icon_and_on_screen() {
        // Windows: icon in the taskbar at the bottom-right corner.
        let icon = Rect {
            x: 1420.0,
            y: 870.0,
            w: 20.0,
            h: 30.0,
        };
        let (x, y) = popover_pos(SCREEN, icon, 396.0, 476.0, 18.0);
        assert_eq!(y, 870.0 - 6.0 - 476.0 + 18.0);
        // Pushed left so the visible card stays on screen.
        assert!(x + 396.0 - 18.0 <= 1440.0);
    }

    #[test]
    fn card_is_top_centre() {
        let r = card_rect(SCREEN, 420.0, 140.0, Some((10.0, 800.0)));
        assert_eq!(
            r,
            Rect {
                x: 510.0,
                y: 12.0,
                w: 420.0,
                h: 140.0
            }
        );
    }

    #[test]
    fn card_moves_out_from_under_the_cursor() {
        let r = card_rect(SCREEN, 420.0, 140.0, Some((700.0, 100.0)));
        assert!(!r.contains(700.0, 100.0));
        assert!(r.y > 100.0);
    }

    #[test]
    fn card_stays_on_screen_when_cursor_is_low() {
        // A tall stack with the cursor in the guard zone near the bottom.
        let r = card_rect(SCREEN, 420.0, 700.0, Some((700.0, 760.0)));
        assert!(!r.contains(700.0, 760.0));
        assert!(r.y >= 0.0);
    }

    #[test]
    fn second_monitor_offsets() {
        let right = Rect {
            x: 1440.0,
            y: -200.0,
            w: 1920.0,
            h: 1080.0,
        };
        let r = card_rect(right, 420.0, 140.0, None);
        assert_eq!(r.x, 1440.0 + 750.0);
        assert_eq!(r.y, -188.0);
    }

    fn scr(x: f64, y: f64, w: f64, h: f64, scale: f64, mac: bool) -> Screen {
        let full = Rect { x, y, w, h };
        Screen {
            full,
            work: full,
            scale,
            unit: if mac { 1.0 } else { scale },
        }
    }

    #[test]
    fn mac_sizes_before_moving() {
        assert_eq!(placement_steps(true), &[Step::Size, Step::Move]);
        assert_eq!(
            placement_steps(false),
            &[Step::Move, Step::Size, Step::Move]
        );
    }

    #[test]
    fn stray_overlays_are_found() {
        let visible = [(CARD, true), (EDGE, true), (TOAST, true)];
        // No cards, one toast: card and edge are strays, the toast isn't.
        let content = [(CARD, false), (EDGE, false), (TOAST, true)];
        assert_eq!(stray_overlays(&visible, &content), vec![CARD, EDGE]);
        let hidden = [(CARD, false), (EDGE, false), (TOAST, false)];
        assert!(stray_overlays(&hidden, &content).is_empty());
    }

    #[test]
    fn screen_at_handles_negative_and_gaps() {
        // A monitor left of and above the main one (negative coordinates).
        let list = [
            scr(0.0, 0.0, 1440.0, 900.0, 2.0, true),
            scr(-1920.0, -300.0, 1920.0, 1080.0, 1.0, true),
        ];
        assert_eq!(screen_at(&list, (-100.0, -200.0)), Some(list[1]));
        assert_eq!(screen_at(&list, (100.0, 100.0)), Some(list[0]));
        // Outside every monitor: nearest wins.
        assert_eq!(screen_at(&list, (-2500.0, 0.0)), Some(list[1]));
    }

    #[test]
    fn local_and_global_round_trip_with_scale() {
        // Windows: a 150 % monitor right of a 100 % one, physical px.
        let s = scr(1920.0, 0.0, 3840.0, 2160.0, 1.5, false);
        let local = s.local_full();
        assert_eq!((local.w, local.h), (2560.0, 1440.0));
        assert_eq!(s.to_global((100.0, 10.0)), (1920.0 + 150.0, 15.0));
        // macOS: points, no scaling.
        let m = scr(-1440.0, 0.0, 1440.0, 900.0, 2.0, true);
        assert_eq!(m.to_global((100.0, 10.0)), (-1340.0, 10.0));
    }

    #[test]
    fn tray_icon_on_the_right_mac_screen() {
        // Retina built-in (2x) at 0,0 and a 1x external to the right.
        let list = [
            scr(0.0, 0.0, 1512.0, 982.0, 2.0, true),
            scr(1512.0, 0.0, 2560.0, 1440.0, 1.0, true),
        ];
        // Icon on the external's menu bar at x=3900 pt -> tray rect is x1.
        let (s, icon) = tray_icon_screen_on(&list, (3900.0, 0.0), (24.0, 24.0), true).unwrap();
        assert_eq!(s, list[1]);
        assert_eq!((icon.x, icon.y), (3900.0 - 1512.0, 0.0));
        // Icon on the built-in at x=1200 pt -> tray rect is x2 (2400 px).
        let (s, icon) = tray_icon_screen_on(&list, (2400.0, 0.0), (48.0, 48.0), true).unwrap();
        assert_eq!(s, list[0]);
        assert_eq!((icon.x, icon.w), (1200.0, 24.0));
    }

    #[test]
    fn tray_icon_on_the_right_windows_screen() {
        // 150 % main at 0,0 and 100 % secondary left of it, physical px.
        let list = [
            scr(0.0, 0.0, 2880.0, 1620.0, 1.5, false),
            scr(-1920.0, 0.0, 1920.0, 1080.0, 1.0, false),
        ];
        let (s, icon) = tray_icon_screen_on(&list, (2700.0, 1560.0), (36.0, 60.0), false).unwrap();
        assert_eq!(s, list[0]);
        assert_eq!((icon.x, icon.y, icon.w), (1800.0, 1040.0, 24.0));
        let (s, _) = tray_icon_screen_on(&list, (-100.0, 1040.0), (24.0, 40.0), false).unwrap();
        assert_eq!(s, list[1]);
    }

    #[test]
    fn popover_stays_inside_a_left_monitor() {
        // Taskbar icon at the far left of a secondary monitor (local coords).
        let s = scr(-1920.0, 0.0, 1920.0, 1080.0, 1.0, false);
        let icon = Rect {
            x: 4.0,
            y: 1050.0,
            w: 24.0,
            h: 30.0,
        };
        let (x, y) = popover_pos(s.local_work(), icon, 396.0, 476.0, 18.0);
        let card_left = x + 18.0;
        assert!(card_left >= 0.0, "card starts inside the monitor");
        assert!(y + 476.0 - 18.0 <= 1080.0);
        let (gx, _) = s.to_global((x, y));
        assert!(gx >= -1920.0 - 18.0);
    }
}
