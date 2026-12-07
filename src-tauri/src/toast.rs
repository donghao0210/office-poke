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

fn layout(app: &AppHandle, n: usize) {
    let Some((screen, _)) = platform::cursor_screen(app) else {
        return;
    };
    let h = TOAST_H * n as f64 + 8.0 * (n as f64 - 1.0);
    if let Some(w) = app.get_webview_window(TOAST) {
        let _ = w.set_size(LogicalSize::new(TOAST_W, h));
        let _ = w.set_position(LogicalPosition::new(
            screen.x + screen.w - TOAST_W - 16.0,
            screen.y + 36.0,
        ));
    }
}
