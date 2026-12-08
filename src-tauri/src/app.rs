//! App state and the behaviour that ties ntfy, the roster and the windows together.

use crate::ntfy::{backoff, LineBuffer, Ntfy, NtfyError, STREAM_IDLE_TIMEOUT};
use crate::platform::{self, CARD, EDGE, PICKER};
use crate::protocol::{
    self, classify, poke_topic, reply_topic, Answer, Envelope, Hello, Incoming, Payload, PokeKind,
    Status, ROSTER_TOPIC,
};
use crate::ratelimit::RateLimiter;
use crate::roster::{PersonView, Roster};
use crate::settings::Settings;
use futures_util::StreamExt;
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

/// Ignore pokes older than this (for example replayed after a reconnect).
const MAX_POKE_AGE_SECS: i64 = 120;
const NO_ANSWER_AFTER: Duration = Duration::from_secs(60);
const ATTENTION_AUTO_HIDE: Duration = Duration::from_secs(15);
const HEARTBEAT_EVERY: Duration = Duration::from_secs(30 * 60);
/// Send the full avatar in a heartbeat at least this often.
const FULL_HELLO_EVERY_SECS: i64 = 24 * 3600;
pub const CARD_W: f64 = 420.0;
pub const CARD_H: f64 = 140.0;
/// Transparent margin around the card stack inside its window (matches the
/// body padding in card.html), so rounding never clips the card's edge.
pub const CARD_MARGIN: f64 = 6.0;
const MAX_CARDS: usize = 3;

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

#[derive(Debug, Clone, Serialize)]
pub struct CardItem {
    pub poke_id: String,
    pub kind: PokeKind,
    pub from: String,
    pub from_name: String,
    pub avatar: Option<String>,
    pub note: Option<String>,
    pub received_at: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Conn {
    NotConfigured,
    Connecting,
    Connected,
    Error { message: String },
}

struct Pending {
    target_name: String,
}

pub struct AppState {
    pub settings_path: PathBuf,
    pub roster_path: PathBuf,
    pub settings: Mutex<Settings>,
    pub roster: Mutex<Roster>,
    limiter: Mutex<RateLimiter>,
    pending: Mutex<HashMap<String, Pending>>,
    pub cards: Mutex<Vec<CardItem>>,
    seen: Mutex<VecDeque<String>>,
    pub conn: Mutex<Conn>,
    generation: AtomicU64,
    last_full_hello: Mutex<i64>,
    pub http: reqwest::Client,
    /// Global shortcut id -> action.
    pub shortcuts: Mutex<HashMap<u32, crate::hotkeys::Action>>,
}

impl AppState {
    pub fn new(config_dir: PathBuf) -> Self {
        let settings_path = config_dir.join("settings.json");
        let roster_path = config_dir.join("roster.json");
        let settings = Settings::load(&settings_path);
        let mut roster = Roster::load(&roster_path);
        roster.prune(now());
        Self {
            settings_path,
            roster_path,
            settings: Mutex::new(settings),
            roster: Mutex::new(roster),
            limiter: Mutex::default(),
            pending: Mutex::default(),
            cards: Mutex::default(),
            seen: Mutex::default(),
            conn: Mutex::new(Conn::NotConfigured),
            generation: AtomicU64::new(0),
            last_full_hello: Mutex::new(0),
            http: reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(10))
                .user_agent(concat!("office-poke/", env!("CARGO_PKG_VERSION")))
                .build()
                .expect("http client"),
            shortcuts: Mutex::default(),
        }
    }

    pub fn settings(&self) -> Settings {
        self.settings.lock().unwrap().clone()
    }

    pub fn ntfy(&self) -> Option<Ntfy> {
        let s = self.settings.lock().unwrap();
        s.has_connection()
            .then(|| Ntfy::new(self.http.clone(), &s.server_url, &s.token))
    }

    pub fn save_settings(&self) {
        let s = self.settings.lock().unwrap();
        if let Err(e) = s.save(&self.settings_path) {
            log::warn!("saving settings failed: {e}");
        }
    }

    fn save_roster(&self) {
        let r = self.roster.lock().unwrap();
        if let Err(e) = r.save(&self.roster_path) {
            log::warn!("saving roster failed: {e}");
        }
    }

    pub fn people(&self) -> Vec<PersonView> {
        let s = self.settings.lock().unwrap();
        let mut list = self
            .roster
            .lock()
            .unwrap()
            .list(&s.slug, &s.favourites, &s.recent, now());
        list.retain(|p| !s.hidden.contains(&p.slug));
        list
    }

    fn first_seen(&self, id: &str) -> bool {
        let mut seen = self.seen.lock().unwrap();
        if seen.iter().any(|s| s == id) {
            return false;
        }
        seen.push_back(id.to_string());
        if seen.len() > 200 {
            seen.pop_front();
        }
        true
    }
}

fn state(app: &AppHandle) -> tauri::State<'_, AppState> {
    app.state::<AppState>()
}

fn set_conn(app: &AppHandle, c: Conn) {
    let st = state(app);
    let mut cur = st.conn.lock().unwrap();
    if *cur != c {
        *cur = c;
        drop(cur);
        let _ = app.emit("state-changed", ());
    }
}

// ---------------------------------------------------------------------------
// Connection: roster poll, announcements and the subscription stream.

/// (Re)start everything network-related. Any older loops notice the new
/// generation and stop.
pub fn restart_connection(app: &AppHandle) {
    let st = state(app);
    let gen = st.generation.fetch_add(1, Ordering::SeqCst) + 1;
    if !st.settings.lock().unwrap().is_configured() {
        set_conn(app, Conn::NotConfigured);
        return;
    }
    set_conn(app, Conn::Connecting);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        refresh_roster(&app).await;
        announce(&app, true).await;
        let app2 = app.clone();
        tauri::async_runtime::spawn(async move { heartbeat_loop(app2, gen).await });
        stream_loop(app, gen).await;
    });
}

fn current(app: &AppHandle, gen: u64) -> bool {
    state(app).generation.load(Ordering::SeqCst) == gen
}

/// Pull roster announcements since the last one we saw (all cached ones on
/// first run).
pub async fn refresh_roster(app: &AppHandle) {
    let st = state(app);
    let Some(ntfy) = st.ntfy() else { return };
    let since = {
        let r = st.roster.lock().unwrap();
        if r.newest > 0 {
            (r.newest - 60).to_string()
        } else {
            "all".to_string()
        }
    };
    match ntfy.poll(ROSTER_TOPIC, &since).await {
        Ok(events) => {
            let me = st.settings.lock().unwrap().slug.clone();
            {
                let mut r = st.roster.lock().unwrap();
                for ev in &events {
                    match classify(ev, &me) {
                        Some(Incoming::Hello(h, t)) => {
                            r.apply(&h, t);
                        }
                        Some(Incoming::Bye {
                            slug,
                            install_id,
                            at,
                        }) => {
                            r.apply_bye(&slug, &install_id, at);
                        }
                        _ => {}
                    }
                }
                r.prune(now());
            }
            st.save_roster();
            let _ = app.emit("state-changed", ());
            crate::tray::rebuild(app);
        }
        Err(e) => log::warn!("roster poll failed: {e}"),
    }
}

/// Publish our roster entry. `full` includes the avatar image.
pub async fn announce(app: &AppHandle, full: bool) {
    let st = state(app);
    let Some(ntfy) = st.ntfy() else { return };
    let s = st.settings();
    if !s.is_configured() {
        return;
    }
    let t = now();
    let full = full || t - *st.last_full_hello.lock().unwrap() > FULL_HELLO_EVERY_SECS;
    let snoozed = s.is_snoozed(t);
    let hello = Hello {
        slug: s.slug.clone(),
        name: s.name.clone(),
        avatar: if full { s.avatar.clone() } else { None },
        avatar_id: s.avatar.as_deref().map(avatar_id),
        status: if snoozed {
            Status::Snoozed
        } else {
            Status::Available
        },
        snoozed_until: if snoozed { s.snoozed_until } else { None },
        install_id: s.install_id.clone(),
        version: env!("CARGO_PKG_VERSION").into(),
        ts: t,
    };
    let body = Envelope::new(Payload::Hello(hello)).to_json();
    match ntfy
        .publish(
            ROSTER_TOPIC,
            &body,
            Some(&format!("{} is on Office Poke", s.name)),
            1,
            &[],
        )
        .await
    {
        Ok(()) => {
            if full {
                *st.last_full_hello.lock().unwrap() = t;
            }
        }
        Err(e) => log::warn!("announce failed: {e}"),
    }
}

/// Stable short id of an avatar image (FNV-1a), so heartbeats can say "same photo".
pub fn avatar_id(data: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in data.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

async fn heartbeat_loop(app: AppHandle, gen: u64) {
    loop {
        tokio::time::sleep(HEARTBEAT_EVERY).await;
        if !current(&app, gen) {
            return;
        }
        // Snooze may have expired since the last beat; the beat carries the
        // fresh status either way.
        announce(&app, false).await;
        let changed = state(&app).roster.lock().unwrap().prune(now());
        if changed {
            state(&app).save_roster();
            let _ = app.emit("state-changed", ());
        }
    }
}

async fn stream_loop(app: AppHandle, gen: u64) {
    let mut attempt: u32 = 0;
    let mut last_id: Option<String> = None;
    while current(&app, gen) {
        let st = state(&app);
        let Some(ntfy) = st.ntfy() else { return };
        let me = st.settings.lock().unwrap().slug.clone();
        let topics = vec![poke_topic(&me), reply_topic(&me), ROSTER_TOPIC.to_string()];
        match ntfy.subscribe(&topics, last_id.as_deref()).await {
            Ok(resp) => {
                let mut body = resp.bytes_stream();
                let mut lines = LineBuffer::default();
                loop {
                    let next = tokio::time::timeout(STREAM_IDLE_TIMEOUT, body.next()).await;
                    if !current(&app, gen) {
                        return;
                    }
                    let chunk = match next {
                        Ok(Some(Ok(c))) => c,
                        Ok(Some(Err(e))) => {
                            log::warn!("stream error: {e}");
                            break;
                        }
                        Ok(None) => break,
                        Err(_) => {
                            log::info!("stream idle, reconnecting");
                            break;
                        }
                    };
                    for line in lines.push(&chunk) {
                        let Ok(ev) = serde_json::from_str::<protocol::NtfyEvent>(&line) else {
                            continue;
                        };
                        if ev.event == "open" {
                            attempt = 0;
                            set_conn(&app, Conn::Connected);
                            continue;
                        }
                        if ev.event == "message" {
                            last_id = Some(ev.id.clone());
                        }
                        if let Some(inc) = classify(&ev, &me) {
                            handle_incoming(&app, inc).await;
                        }
                    }
                }
                set_conn(&app, Conn::Connecting);
            }
            Err(NtfyError::Unauthorized) => {
                set_conn(
                    &app,
                    Conn::Error {
                        message: NtfyError::Unauthorized.to_string(),
                    },
                );
                // Keep retrying slowly: the token may be fixed server-side.
                attempt = attempt.max(5);
            }
            Err(e) => {
                log::warn!("subscribe failed: {e:?}");
                set_conn(
                    &app,
                    Conn::Error {
                        message: e.to_string(),
                    },
                );
            }
        }
        let jitter = (now() as u64).wrapping_mul(2654435761) % 1000;
        tokio::time::sleep(backoff(attempt, jitter)).await;
        attempt = attempt.saturating_add(1);
    }
}

async fn handle_incoming(app: &AppHandle, inc: Incoming) {
    let st = state(app);
    match inc {
        Incoming::Bye {
            slug,
            install_id,
            at,
        } => {
            let changed = st.roster.lock().unwrap().apply_bye(&slug, &install_id, at);
            if changed {
                st.save_roster();
                let _ = app.emit("state-changed", ());
                crate::tray::rebuild(app);
            }
        }
        Incoming::Hello(h, t) => {
            let changed = st.roster.lock().unwrap().apply(&h, t);
            if changed {
                st.save_roster();
                let _ = app.emit("state-changed", ());
                crate::tray::rebuild(app);
            }
        }
        Incoming::Poke {
            id,
            kind,
            from,
            from_name,
            note,
            sent_at,
        } => {
            if now() - sent_at > MAX_POKE_AGE_SECS || !st.first_seen(&id) {
                return;
            }
            let s = st.settings();
            if s.is_snoozed(now()) {
                if !from.is_empty() {
                    let _ = send_reply(app, &id, &from, Answer::Busy, s.snoozed_until).await;
                }
                return;
            }
            let (avatar, name) = {
                let r = st.roster.lock().unwrap();
                match r.get(&from) {
                    Some(p) => (p.avatar.clone(), p.name.clone()),
                    None => (None, from_name.clone()),
                }
            };
            let item = CardItem {
                poke_id: id,
                kind,
                from,
                from_name: name,
                avatar,
                note,
                received_at: now(),
            };
            show_card(app, item);
        }
        Incoming::Reply {
            poke_id,
            from,
            from_name,
            answer,
            until,
        } => {
            let pending = st.pending.lock().unwrap().remove(&poke_id);
            let name = pending
                .as_ref()
                .map(|p| p.target_name.clone())
                .unwrap_or(from_name);
            if answer == Answer::Busy {
                st.roster.lock().unwrap().mark_busy(&from, until);
                let _ = app.emit("state-changed", ());
            }
            crate::toast::show(app, &reply_text(&name, answer, until));
        }
    }
}

pub fn reply_text(name: &str, answer: Answer, until: Option<i64>) -> String {
    match answer {
        Answer::Listening => format!("👍 {name} is listening"),
        Answer::Coming => format!("🏃 {name}: Coming!"),
        Answer::TwoMin => format!("⏱ {name}: in 2 min"),
        Answer::CantNow => format!("✋ {name} can't come now"),
        Answer::Seen => format!("👀 {name} saw your poke"),
        Answer::Busy => match until {
            Some(t) => format!("🔕 {name} is busy {}", until_text(t)),
            None => format!("🔕 {name} is busy"),
        },
    }
}

/// "until 10:30", "for the rest of today", "until tomorrow 09:00" or
/// "until Mon 09:00" for a snooze ending at `t`, seen from now.
pub fn until_text(t: i64) -> String {
    until_text_at(t, chrono::Local::now())
}

pub fn until_text_at<Tz: chrono::TimeZone>(t: i64, now: chrono::DateTime<Tz>) -> String
where
    Tz::Offset: std::fmt::Display,
{
    use chrono::{Datelike, Duration, Timelike};
    let Some(end) = now.timezone().timestamp_opt(t, 0).single() else {
        return String::new();
    };
    let today = now.date_naive();
    let tomorrow = today + Duration::days(1);
    let hm = end.format("%H:%M");
    if end.date_naive() == tomorrow && end.hour() == 0 && end.minute() == 0 {
        // "End of day" snoozes end at the next midnight.
        "for the rest of today".to_string()
    } else if end.date_naive() == today {
        format!("until {hm}")
    } else if end.date_naive() == tomorrow {
        format!("until tomorrow {hm}")
    } else {
        format!("until {} {hm}", end.weekday())
    }
}

pub fn local_hm(t: i64) -> String {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_opt(t, 0)
        .single()
        .map(|d| d.format("%H:%M").to_string())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Sending.

pub async fn send_poke(
    app: &AppHandle,
    target: &str,
    kind: PokeKind,
    note: Option<String>,
) -> Result<String, String> {
    let st = state(app);
    let s = st.settings();
    if !s.is_configured() {
        return Err("Set up Office Poke first".into());
    }
    if target == s.slug {
        return Err("That's you".into());
    }
    let target_name = st
        .roster
        .lock()
        .unwrap()
        .get(target)
        .map(|p| p.name.clone())
        .ok_or_else(|| "Unknown colleague".to_string())?;
    if let Err(wait) = st.limiter.lock().unwrap().try_hit(target, kind, now()) {
        return Err(format!("Easy! You can poke {target_name} again in {wait}s"));
    }
    let note = note
        .map(|n| protocol::clip(n.trim(), protocol::MAX_NOTE_LEN))
        .filter(|n| !n.is_empty());
    let id = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
    let title = match kind {
        PokeKind::Attention => format!("👀 {} wants your attention", s.name),
        PokeKind::ComeHere => format!("🙋 {} needs you to come over", s.name),
    };
    let body = Envelope::new(Payload::Poke {
        id: id.clone(),
        poke: kind,
        from: s.slug.clone(),
        from_name: s.name.clone(),
        note,
        ts: now(),
    })
    .to_json();
    let ntfy = st.ntfy().ok_or("Not connected")?;
    let priority = if kind == PokeKind::ComeHere { 5 } else { 4 };
    ntfy.publish(
        &poke_topic(target),
        &body,
        Some(&title),
        priority,
        &["wave"],
    )
    .await
    .map_err(|e| e.to_string())?;

    if kind == PokeKind::ComeHere {
        st.pending.lock().unwrap().insert(
            id.clone(),
            Pending {
                target_name: target_name.clone(),
            },
        );
    }
    {
        let mut s = st.settings.lock().unwrap();
        s.push_recent(target);
    }
    st.save_settings();
    crate::tray::rebuild(app);

    if kind == PokeKind::ComeHere {
        let app2 = app.clone();
        let id2 = id.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(NO_ANSWER_AFTER).await;
            let st = state(&app2);
            let p = st.pending.lock().unwrap().remove(&id2);
            if let Some(p) = p {
                crate::toast::show(&app2, &format!("⌛ No answer yet from {}", p.target_name));
            }
        });
    }
    Ok(target_name)
}

pub async fn send_reply(
    app: &AppHandle,
    poke_id: &str,
    to: &str,
    answer: Answer,
    until: Option<i64>,
) -> Result<(), String> {
    let st = state(app);
    let s = st.settings();
    let ntfy = st.ntfy().ok_or("Not connected")?;
    let body = Envelope::new(Payload::Reply {
        poke_id: poke_id.into(),
        from: s.slug.clone(),
        from_name: s.name.clone(),
        answer,
        until,
        ts: now(),
    })
    .to_json();
    let title = reply_text(&s.name, answer, until);
    ntfy.publish(&reply_topic(to), &body, Some(&title), 3, &[])
        .await
        .map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// Card + edge.

pub fn show_card(app: &AppHandle, item: CardItem) {
    let st = state(app);
    let kind = item.kind;
    {
        let mut cards = st.cards.lock().unwrap();
        // A newer poke from the same person replaces the older one.
        cards.retain(|c| !(c.from == item.from && !item.from.is_empty()));
        cards.insert(0, item);
        cards.truncate(MAX_CARDS);
    }
    layout_card(app);
    let _ = app.emit_to(CARD, "cards-changed", ());
    let _ = app.emit_to(EDGE, "cards-changed", ());
    platform::show_passive(app, EDGE);
    platform::show_passive(app, CARD);

    if kind == PokeKind::Attention {
        let app2 = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(ATTENTION_AUTO_HIDE).await;
            expire_attention(&app2);
        });
    }
}

/// Drop Attention cards that have been up long enough; hide if none remain.
fn expire_attention(app: &AppHandle) {
    let st = state(app);
    let cutoff = now() - ATTENTION_AUTO_HIDE.as_secs() as i64 + 1;
    {
        let mut cards = st.cards.lock().unwrap();
        cards.retain(|c| c.kind == PokeKind::ComeHere || c.received_at > cutoff);
    }
    after_cards_changed(app);
}

pub fn remove_card(app: &AppHandle, poke_id: &str) {
    state(app)
        .cards
        .lock()
        .unwrap()
        .retain(|c| c.poke_id != poke_id);
    after_cards_changed(app);
}

/// Safety net: every few seconds, hide any overlay (card, edge glow, toast)
/// that is visible with nothing to show, and log it. An overlay left on
/// screen, even fully transparent, is topmost and can swallow clicks meant
/// for other apps.
pub async fn overlay_watchdog(app: AppHandle) {
    use crate::platform::TOAST;
    loop {
        tokio::time::sleep(Duration::from_secs(3)).await;
        let visible = |label| {
            app.get_webview_window(label)
                .and_then(|w| w.is_visible().ok())
                .unwrap_or(false)
        };
        let has_cards = !state(&app).cards.lock().unwrap().is_empty();
        let has_toasts = !app
            .state::<crate::toast::Toasts>()
            .0
            .lock()
            .unwrap()
            .is_empty();
        let strays = platform::stray_overlays(
            &[
                (CARD, visible(CARD)),
                (EDGE, visible(EDGE)),
                (TOAST, visible(TOAST)),
            ],
            &[(CARD, has_cards), (EDGE, has_cards), (TOAST, has_toasts)],
        );
        for label in strays {
            log::warn!("{label} window was visible with nothing to show; hiding it");
            platform::hide(&app, label);
        }
    }
}

fn after_cards_changed(app: &AppHandle) {
    let empty = state(app).cards.lock().unwrap().is_empty();
    if empty {
        platform::hide(app, CARD);
        platform::hide(app, EDGE);
    } else {
        layout_card(app);
    }
    let _ = app.emit_to(CARD, "cards-changed", ());
    let _ = app.emit_to(EDGE, "cards-changed", ());
}

/// Size and place the card and the edge on the monitor under the cursor.
pub fn layout_card(app: &AppHandle) {
    let count = state(app).cards.lock().unwrap().len();
    if count == 0 {
        // Idle: leave the windows parked (a late fit from the page must not
        // move them back on screen).
        return;
    }
    let n = count as f64;
    // Until the page has measured itself for this many cards, estimate.
    let (w, h) = crate::fit::get(CARD, count).unwrap_or((
        CARD_W + 2.0 * CARD_MARGIN,
        CARD_H * n + 12.0 * (n - 1.0) + 2.0 * CARD_MARGIN,
    ));
    // The monitor the receiver is using: the one under their mouse.
    let Some((screen, cursor)) = platform::cursor_screen(app) else {
        return;
    };
    let r = platform::card_rect(screen.local_work(), w, h, cursor);
    if let Some(w) = app.get_webview_window(CARD) {
        platform::place(&w, &screen, r);
    }
    if let Some(w) = app.get_webview_window(EDGE) {
        platform::place(&w, &screen, screen.local_full());
    }
}

// ---------------------------------------------------------------------------
// Picker.

/// Picker window size (logical). The visible card is inset by
/// `PICKER_PAD` on every side; the rest of the window is transparent.
pub const PICKER_W: f64 = 420.0;
pub const PICKER_H: f64 = 476.0;
pub const PICKER_PAD: f64 = 18.0;

/// Where the picker opens from.
pub enum PickerAnchor {
    /// The tray / menu-bar icon: a popover under (macOS) or above (Windows
    /// taskbar) the icon. `None` uses the last known icon position.
    Tray(Option<tauri::Rect>),
    /// The global hotkey: centred on the screen with the mouse.
    Centre,
}

static LAST_TRAY_RECT: Mutex<Option<tauri::Rect>> = Mutex::new(None);
static PICKER_HIDDEN_AT: Mutex<Option<std::time::Instant>> = Mutex::new(None);

pub fn remember_tray_rect(rect: tauri::Rect) {
    *LAST_TRAY_RECT.lock().unwrap() = Some(rect);
}

fn picker_visible(app: &AppHandle) -> bool {
    app.get_webview_window(PICKER)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false)
}

/// Tray icon click: open the popover, or close it if it is open. Clicking the
/// icon first takes focus from the popover (which hides it), so a click that
/// lands right after such a hide counts as "close", not "reopen".
pub fn toggle_picker_from_tray(app: &AppHandle, rect: tauri::Rect) {
    remember_tray_rect(rect);
    let just_hidden = PICKER_HIDDEN_AT
        .lock()
        .unwrap()
        .is_some_and(|t| t.elapsed() < Duration::from_millis(350));
    if picker_visible(app) {
        hide_picker(app);
    } else if !just_hidden {
        show_picker(app, PickerAnchor::Tray(Some(rect)));
    }
}

pub fn show_picker(app: &AppHandle, anchor: PickerAnchor) {
    let (mode, tray) = match anchor {
        PickerAnchor::Tray(r) => ("tray", r.or(*LAST_TRAY_RECT.lock().unwrap())),
        PickerAnchor::Centre => ("hotkey", None),
    };
    if let Some(w) = app.get_webview_window(PICKER) {
        // Tray: under (or above) the icon that was clicked, on its monitor.
        // Hotkey (or no known icon): centred on the monitor with the mouse.
        let placed = tray.and_then(|r| tray_popover(app, r)).or_else(|| {
            platform::cursor_screen(app).map(|(screen, _)| {
                let wk = screen.local_work();
                let r = platform::Rect {
                    x: wk.x + (wk.w - PICKER_W) / 2.0,
                    y: wk.y + (wk.h - PICKER_H) / 3.0,
                    w: PICKER_W,
                    h: PICKER_H,
                };
                (screen, r)
            })
        });
        if let Some((screen, r)) = placed {
            platform::place(&w, &screen, r);
        }
    }
    let _ = app.emit_to(PICKER, "picker-shown", mode);
    platform::show_focused(app, PICKER);
}

/// The popover's monitor and rect (local logical) for a tray icon rect.
fn tray_popover(app: &AppHandle, rect: tauri::Rect) -> Option<(platform::Screen, platform::Rect)> {
    let pos = rect.position.to_physical::<f64>(1.0);
    let size = rect.size.to_physical::<f64>(1.0);
    let (screen, icon) = platform::tray_icon_screen(
        &platform::screens(app),
        (pos.x, pos.y),
        (size.width, size.height),
    )?;
    let (x, y) = platform::popover_pos(screen.local_work(), icon, PICKER_W, PICKER_H, PICKER_PAD);
    Some((
        screen,
        platform::Rect {
            x,
            y,
            w: PICKER_W,
            h: PICKER_H,
        },
    ))
}

pub fn hide_picker(app: &AppHandle) {
    if picker_visible(app) {
        *PICKER_HIDDEN_AT.lock().unwrap() = Some(std::time::Instant::now());
    }
    platform::hide(app, PICKER);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reply_texts() {
        assert_eq!(reply_text("Amy", Answer::Coming, None), "🏃 Amy: Coming!");
        assert_eq!(
            reply_text("Amy", Answer::Listening, None),
            "👍 Amy is listening"
        );
        assert!(reply_text("Amy", Answer::Busy, Some(0)).starts_with("🔕 Amy is busy until "));
    }

    #[test]
    fn until_texts() {
        use chrono::{FixedOffset, TimeZone};
        let tz = FixedOffset::east_opt(8 * 3600).unwrap();
        let now = tz.with_ymd_and_hms(2026, 12, 8, 9, 15, 0).unwrap(); // a Tuesday
        let at = |d, h, m| {
            tz.with_ymd_and_hms(2026, 12, d, h, m, 0)
                .unwrap()
                .timestamp()
        };
        assert_eq!(until_text_at(at(8, 10, 30), now), "until 10:30");
        assert_eq!(until_text_at(at(9, 0, 0), now), "for the rest of today");
        assert_eq!(until_text_at(at(9, 9, 0), now), "until tomorrow 09:00");
        assert_eq!(until_text_at(at(11, 9, 0), now), "until Fri 09:00");
    }

    #[test]
    fn avatar_ids_are_stable() {
        assert_eq!(avatar_id("abc"), avatar_id("abc"));
        assert_ne!(avatar_id("abc"), avatar_id("abd"));
        assert_eq!(avatar_id("abc").len(), 16);
    }
}
