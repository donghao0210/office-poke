//! "Diagnostics…" (tray menu): a plain-text report of every Office Poke
//! window, the monitors, and (on Windows) what is actually on top of the
//! upper band of each screen, so a user can send it when something on their
//! machine behaves oddly. It contains no token, names or messages.

use tauri::{AppHandle, Manager};

pub fn report(app: &AppHandle) -> String {
    let mut out = String::new();
    let line = |out: &mut String, s: String| {
        out.push_str(&s);
        out.push('\n');
    };
    line(
        &mut out,
        format!(
            "Office Poke {} diagnostics, {} {}, webview {}",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            tauri::webview_version().unwrap_or_else(|e| format!("unavailable ({e})"))
        ),
    );
    line(
        &mut out,
        format!("time: {}", chrono::Local::now().to_rfc3339()),
    );

    line(&mut out, "\n== Monitors (physical px) ==".into());
    for m in app.available_monitors().unwrap_or_default() {
        let (p, s, w) = (m.position(), m.size(), m.work_area());
        line(
            &mut out,
            format!(
                "{}: pos {},{} size {}x{} scale {} work area {},{} {}x{}",
                m.name().cloned().unwrap_or_else(|| "?".into()),
                p.x,
                p.y,
                s.width,
                s.height,
                m.scale_factor(),
                w.position.x,
                w.position.y,
                w.size.width,
                w.size.height
            ),
        );
    }
    if let Some(m) = app.primary_monitor().ok().flatten() {
        line(
            &mut out,
            format!("primary: {}", m.name().cloned().unwrap_or_default()),
        );
    }

    line(
        &mut out,
        "\n== Office Poke windows (as Tauri sees them) ==".into(),
    );
    let mut labels: Vec<_> = app.webview_windows().into_iter().collect();
    labels.sort_by(|a, b| a.0.cmp(&b.0));
    for (label, w) in labels {
        let pos = w
            .outer_position()
            .map(|p| format!("{},{}", p.x, p.y))
            .unwrap_or_default();
        let size = w
            .outer_size()
            .map(|s| format!("{}x{}", s.width, s.height))
            .unwrap_or_default();
        line(
            &mut out,
            format!(
                "{label}: visible={} pos {pos} size {size} scale {}",
                w.is_visible().unwrap_or(false),
                w.scale_factor().unwrap_or(0.0)
            ),
        );
    }

    #[cfg(windows)]
    win::append(app, &mut out);
    out
}

/// Write the report next to the log file and return its path.
pub fn write(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    let text = report(app);
    log::info!("diagnostics:\n{text}");
    let dir = app.path().app_log_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("office-poke-diagnostics.txt");
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(windows)]
mod win {
    use std::collections::HashSet;
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT, TRUE};
    use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    /// Our process and all its descendants (the WebView2 processes).
    fn our_pids() -> HashSet<u32> {
        let me = unsafe { GetCurrentProcessId() };
        let mut pairs = vec![];
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if !snap.is_null() && snap as isize != -1 {
                let mut e: PROCESSENTRY32W = std::mem::zeroed();
                e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
                if Process32FirstW(snap, &mut e) != 0 {
                    loop {
                        pairs.push((e.th32ProcessID, e.th32ParentProcessID));
                        if Process32NextW(snap, &mut e) == 0 {
                            break;
                        }
                    }
                }
                windows_sys::Win32::Foundation::CloseHandle(snap);
            }
        }
        let mut set: HashSet<u32> = [me].into();
        loop {
            let before = set.len();
            for (pid, parent) in &pairs {
                if set.contains(parent) {
                    set.insert(*pid);
                }
            }
            if set.len() == before {
                break;
            }
        }
        set
    }

    fn text(hwnd: HWND, class: bool) -> String {
        let mut buf = [0u16; 256];
        let n = unsafe {
            if class {
                GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32)
            } else {
                GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32)
            }
        };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }

    fn describe(hwnd: HWND) -> String {
        unsafe {
            let mut r: RECT = std::mem::zeroed();
            GetWindowRect(hwnd, &mut r);
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            let mut cloaked: u32 = 0;
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED as u32,
                &mut cloaked as *mut u32 as *mut _,
                std::mem::size_of::<u32>() as u32,
            );
            let flags: Vec<&str> = [
                (WS_EX_TOPMOST, "TOPMOST"),
                (WS_EX_LAYERED, "LAYERED"),
                (WS_EX_TRANSPARENT, "TRANSPARENT"),
                (WS_EX_NOACTIVATE, "NOACTIVATE"),
                (WS_EX_TOOLWINDOW, "TOOLWINDOW"),
            ]
            .iter()
            .filter(|(f, _)| ex & f != 0)
            .map(|(_, n)| *n)
            .collect();
            format!(
                "hwnd {:#x} pid {pid} class \"{}\" title \"{}\" visible={} cloaked={} rect {},{} {}x{} ex [{}]",
                hwnd as usize,
                text(hwnd, true),
                text(hwnd, false),
                IsWindowVisible(hwnd) != 0,
                cloaked != 0,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                flags.join(" ")
            )
        }
    }

    struct Ctx {
        pids: HashSet<u32>,
        found: Vec<HWND>,
    }

    unsafe extern "system" fn collect(hwnd: HWND, lp: LPARAM) -> BOOL {
        let ctx = &mut *(lp as *mut Ctx);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if ctx.pids.contains(&pid) {
            ctx.found.push(hwnd);
        }
        TRUE
    }

    pub fn append(app: &tauri::AppHandle, out: &mut String) {
        let pids = our_pids();
        out.push_str(&format!(
            "\n== All top-level windows of Office Poke and its WebView2 processes (pids {:?}) ==\n",
            pids
        ));
        let mut ctx = Ctx {
            pids: pids.clone(),
            found: vec![],
        };
        unsafe { EnumWindows(Some(collect), &mut ctx as *mut Ctx as LPARAM) };
        for hwnd in &ctx.found {
            out.push_str(&describe(*hwnd));
            out.push('\n');
        }

        out.push_str("\n== What is on top along the upper band of each monitor ==\n");
        out.push_str("(x as % of monitor width, y = 10, 30 and 60 px from the top; * = an Office Poke window)\n");
        for m in app.available_monitors().unwrap_or_default() {
            let (p, s) = (m.position(), m.size());
            for dy in [10, 30, 60] {
                for pct in (40..=100).step_by(5) {
                    let x = p.x + (s.width as i32 * pct / 100).min(s.width as i32 - 2);
                    let y = p.y + dy;
                    let hwnd = unsafe { WindowFromPoint(POINT { x, y }) };
                    let top = unsafe { GetAncestor(hwnd, GA_ROOT) };
                    let mut pid = 0u32;
                    unsafe { GetWindowThreadProcessId(top, &mut pid) };
                    let ours = if pids.contains(&pid) { "*" } else { " " };
                    out.push_str(&format!("{ours} {:>3}% y{dy:<3} {}\n", pct, describe(top)));
                }
            }
        }
    }
}
