//! Small passive toast (top-right) for the caller: replies and "No answer yet".

use crate::platform::{self, TOAST};
use tauri::{AppHandle, Emitter, Manager};

pub const TOAST_W: f64 = 340.0;
pub const TOAST_H: f64 = 76.0;
const MAX_TOASTS: usize = 3;
static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

#[derive(Default)]
pub struct Toasts(pub std::sync::Mutex<Vec<ToastItem>>);

#[derive(Clone, serde::Serialize)]
pub struct ToastItem {
    pub id: u64,
    pub text: String,
    /// Optional link shown as a button (opened by the app, not the page).
    #[serde(skip)]
    pub link: Option<String>,
    pub link_label: Option<String>,
    /// How long the toast stays, in ms.
    pub ttl_ms: u64,
}

pub fn show(app: &AppHandle, text: &str) {
    push(app, text, None, 6000);
}

/// A toast with a link button, e.g. "What's new".
pub fn show_with_link(app: &AppHandle, text: &str, label: &str, url: &str, ttl_ms: u64) {
    push(app, text, Some((label, url)), ttl_ms);
}

fn push(app: &AppHandle, text: &str, link: Option<(&str, &str)>, ttl_ms: u64) {
    let toasts = app.state::<Toasts>();
    let n = {
        let mut list = toasts.0.lock().unwrap();
        let id = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        list.push(ToastItem {
            id,
            text: text.to_string(),
            link: link.map(|(_, u)| u.to_string()),
            link_label: link.map(|(l, _)| l.to_string()),
            ttl_ms,
        });
        let len = list.len();
        if len > MAX_TOASTS {
            list.drain(..len - MAX_TOASTS);
        }
        list.len()
    };
    layout(app, n);
    let _ = app.emit_to(TOAST, "toasts-changed", ());
    platform::show_passive(app, TOAST);
}

pub fn dismiss(app: &AppHandle, id: u64) {
    let toasts = app.state::<Toasts>();
    let n = {
        let mut list = toasts.0.lock().unwrap();
        list.retain(|t| t.id != id);
        list.len()
    };
    if n == 0 {
        platform::hide(app, TOAST);
    } else {
        layout(app, n);
    }
    let _ = app.emit_to(TOAST, "toasts-changed", ());
}

/// Transparent margin around the toasts inside their window (body padding).
pub const TOAST_MARGIN: f64 = 6.0;

pub fn relayout(app: &AppHandle) {
    let n = app.state::<Toasts>().0.lock().unwrap().len();
    if n > 0 {
        layout(app, n);
    }
}

fn layout(app: &AppHandle, n: usize) {
    let Some((screen, _)) = platform::cursor_screen(app) else {
        return;
    };
    let (tw, th) = crate::fit::get(TOAST, n).unwrap_or((
        TOAST_W + 2.0 * TOAST_MARGIN,
        TOAST_H * n as f64 + 8.0 * (n as f64 - 1.0) + 2.0 * TOAST_MARGIN,
    ));
    // Top-right of the visible area of the monitor with the mouse.
    let wk = screen.local_work();
    if let Some(w) = app.get_webview_window(TOAST) {
        let r = platform::Rect {
            x: wk.x + wk.w - tw - 16.0 + TOAST_MARGIN,
            y: wk.y + 12.0 - TOAST_MARGIN,
            w: tw,
            h: th,
        };
        platform::place(&w, &screen, r);
    }
}
