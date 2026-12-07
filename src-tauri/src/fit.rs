//! Size windows from what their page actually renders.
//!
//! Each page measures its content after layout (and again once fonts have
//! loaded) and calls `fit_content` with the size it needs in CSS pixels,
//! which are the same as Tauri's logical pixels. It also reports its current
//! viewport. If the viewport is smaller than the window's inner size (a frame
//! inset, or rounding at 125 %/150 %/175 % scaling on Windows), the window
//! grows by that difference, so nothing at the bottom or right is cropped.

use crate::platform::{CARD, PICKER, TOAST};
use std::collections::HashMap;
use std::sync::Mutex;
use tauri::{AppHandle, LogicalSize, WebviewWindow};

/// label -> (width, height, item count the size was measured for)
type SizeMap = HashMap<String, (f64, f64, usize)>;
static SIZES: Mutex<Option<SizeMap>> = Mutex::new(None);

/// The measured size for `label`, if it was measured for `count` items.
pub fn get(label: &str, count: usize) -> Option<(f64, f64)> {
    let sizes = SIZES.lock().unwrap();
    let (w, h, n) = *sizes.as_ref()?.get(label)?;
    (n == count || label == PICKER).then_some((w, h))
}

fn set(label: &str, size: (f64, f64), count: usize) {
    SIZES
        .lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .insert(label.to_string(), (size.0, size.1, count));
}

/// Window size that gives the page a `need` viewport, when a window whose
/// inner size is `window_inner` currently shows a `viewport`-sized page.
pub fn target(need: (f64, f64), window_inner: (f64, f64), viewport: (f64, f64)) -> (f64, f64) {
    let inset_w = (window_inner.0 - viewport.0).max(0.0);
    let inset_h = (window_inner.1 - viewport.1).max(0.0);
    ((need.0 + inset_w).ceil(), (need.1 + inset_h).ceil())
}

#[tauri::command]
pub fn fit_content(
    app: AppHandle,
    window: WebviewWindow,
    width: f64,
    height: f64,
    count: usize,
    viewport_width: f64,
    viewport_height: f64,
) {
    if !(width.is_finite() && height.is_finite()) || width < 10.0 || height < 10.0 {
        return;
    }
    let scale = window.scale_factor().unwrap_or(1.0);
    let inner = window
        .inner_size()
        .map(|s| s.to_logical::<f64>(scale))
        .map(|s| (s.width, s.height))
        .unwrap_or((viewport_width, viewport_height));
    let size = target((width, height), inner, (viewport_width, viewport_height));
    let label = window.label().to_string();
    set(&label, size, count);
    match label.as_str() {
        CARD => crate::app::layout_card(&app),
        TOAST => crate::toast::relayout(&app),
        PICKER => {
            let _ = window.set_size(LogicalSize::new(size.0, size.1));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_inset_means_exact_size() {
        assert_eq!(
            target((432.0, 152.0), (432.0, 140.0), (432.0, 140.0)),
            (432.0, 152.0)
        );
    }

    #[test]
    fn inset_is_added_back() {
        // The viewport is 12 px shorter than the window (frame inset).
        assert_eq!(
            target((432.0, 152.0), (432.0, 152.0), (432.0, 140.0)),
            (432.0, 164.0)
        );
        // Fractional scaling: the viewport lost a fraction of a pixel.
        assert_eq!(
            target((432.0, 152.0), (432.0, 152.0), (431.2, 151.2)),
            (433.0, 153.0)
        );
    }

    #[test]
    fn sizes_are_per_count_except_picker() {
        set("card", (10.0, 20.0), 2);
        assert_eq!(get("card", 2), Some((10.0, 20.0)));
        assert_eq!(get("card", 1), None);
        set("picker", (396.0, 476.0), 0);
        assert_eq!(get("picker", 5), Some((396.0, 476.0)));
    }
}
