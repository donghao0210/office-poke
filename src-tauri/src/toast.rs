//! Small passive toast (top-right) for the caller: replies and "No answer yet".

use crate::platform::{self, TOAST};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager};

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
}

pub fn show(app: &AppHandle, text: &str) {
    let toasts = app.state::<Toasts>();
    let n = {
        let mut list = toasts.0.lock().unwrap();
        let id = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        list.push(ToastItem {
            id,
            text: text.to_string(),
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
    let n = app.state::<Toasts>().0.lock().unwrap().len().max(1);
    layout(app, n);
}

fn layout(app: &AppHandle, n: usize) {
    let Some((screen, _)) = platform::cursor_screen(app) else {
        return;
    };
    let (tw, th) = crate::fit::get(TOAST, n).unwrap_or((
        TOAST_W + 2.0 * TOAST_MARGIN,
        TOAST_H * n as f64 + 8.0 * (n as f64 - 1.0) + 2.0 * TOAST_MARGIN,
    ));
    if let Some(w) = app.get_webview_window(TOAST) {
        let _ = w.set_size(LogicalSize::new(tw, th));
        let _ = w.set_position(LogicalPosition::new(
            screen.x + screen.w - tw - 16.0 + TOAST_MARGIN,
            screen.y + 36.0 - TOAST_MARGIN,
        ));
    }
}
