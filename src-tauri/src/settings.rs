//! Local settings, persisted as JSON in the app config directory.

use crate::protocol::{is_reserved_slug, MAX_SLUG_LEN};
use chrono::{DateTime, Duration, NaiveTime, TimeZone};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const MAX_PINNED: usize = 3;
pub const MAX_RECENT: usize = 8;
pub const DEFAULT_PICKER_HOTKEY: &str = "Alt+Shift+P";
/// Name of the hand-out file with the office server URL and shared token.
pub const OFFICE_CONFIG_FILE: &str = "office-poke.json";

/// Build-time default for the server URL (`OFFICE_POKE_SERVER_URL`); empty
/// means the user enters it or imports the office config file.
pub fn default_server_url() -> String {
    option_env!("OFFICE_POKE_SERVER_URL")
        .unwrap_or("")
        .to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Pinned {
    pub slug: String,
    #[serde(default)]
    pub hotkey: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub server_url: String,
    pub token: String,
    pub name: String,
    /// Fixed once set: it is the person's address (`poke-<slug>`).
    pub slug: String,
    /// Small data-URL photo, or `None` for initials.
    pub avatar: Option<String>,
    pub install_id: String,
    pub favourites: Vec<String>,
    pub recent: Vec<String>,
    pub pinned: Vec<Pinned>,
    pub picker_hotkey: String,
    pub launch_at_login: bool,
    pub sound: bool,
    pub snoozed_until: Option<i64>,
    /// People hidden from this user's list (local only).
    pub hidden: Vec<String>,
    /// Sound for each poke type (names from src/sounds.js) and 0..1 volume.
    pub sound_attention: String,
    pub sound_come_here: String,
    pub volume: f64,
    /// The app version that last ran, to say "Updated to …" once.
    pub last_version: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            server_url: default_server_url(),
            token: String::new(),
            name: String::new(),
            slug: String::new(),
            avatar: None,
            install_id: uuid::Uuid::new_v4().simple().to_string(),
            favourites: vec![],
            recent: vec![],
            pinned: vec![],
            picker_hotkey: DEFAULT_PICKER_HOTKEY.into(),
            launch_at_login: true,
            sound: false,
            snoozed_until: None,
            hidden: vec![],
            sound_attention: "soft_chime".into(),
            sound_come_here: "doorbell".into(),
            volume: 0.6,
            last_version: None,
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Settings {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(
            &tmp,
            serde_json::to_vec_pretty(self).expect("settings serialize"),
        )?;
        std::fs::rename(tmp, path)
    }

    pub fn has_connection(&self) -> bool {
        !self.server_url.is_empty() && !self.token.is_empty()
    }

    pub fn is_configured(&self) -> bool {
        self.has_connection() && !self.slug.is_empty() && !self.name.trim().is_empty()
    }

    pub fn is_snoozed(&self, now: i64) -> bool {
        self.snoozed_until.is_some_and(|t| t > now)
    }

    pub fn push_recent(&mut self, slug: &str) {
        self.recent.retain(|s| s != slug);
        self.recent.insert(0, slug.to_string());
        self.recent.truncate(MAX_RECENT);
    }

    pub fn toggle_favourite(&mut self, slug: &str) -> bool {
        if let Some(i) = self.favourites.iter().position(|s| s == slug) {
            self.favourites.remove(i);
            false
        } else {
            self.favourites.push(slug.to_string());
            true
        }
    }
}

/// Sound names the app knows (synthesised in src/sounds.js).
pub const SOUND_NAMES: &[&str] = &[
    "tone",
    "two_tone",
    "soft_chime",
    "ping",
    "boop",
    "doorbell",
    "knock",
];

/// Should we say "Updated to `current`"? `last` is the version stored by the
/// previous run; `had_settings` tells an upgrade from a version that didn't
/// store it yet (0.2.2 and older) apart from a fresh install.
pub fn just_updated(last: Option<&str>, current: &str, had_settings: bool) -> bool {
    match last {
        Some(v) => v != current,
        None => had_settings,
    }
}

/// The file handed out to the office: `{"server_url": "...", "token": "tk_..."}`.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct OfficeConfig {
    pub server_url: String,
    pub token: String,
}

impl OfficeConfig {
    pub fn parse(json: &str) -> Result<OfficeConfig, String> {
        let mut c: OfficeConfig = serde_json::from_str(json)
            .map_err(|e| format!("Not an Office Poke config file: {e}"))?;
        c.server_url = normalize_server_url(&c.server_url)?;
        c.token = c.token.trim().to_string();
        if c.token.is_empty() {
            return Err("The config file has no token".into());
        }
        Ok(c)
    }
}

pub fn normalize_server_url(raw: &str) -> Result<String, String> {
    let s = raw.trim().trim_end_matches('/');
    if !(s.starts_with("https://") || s.starts_with("http://")) || s.len() < 10 {
        return Err("The server URL must start with https:// (or http:// for testing)".into());
    }
    Ok(s.to_string())
}

/// Turn a display name into a topic-safe slug: "Sam Lee" -> "sam-lee".
/// Names with no ASCII letters fall back to a short id from the install.
pub fn slugify(name: &str, install_id: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars() {
        let c = fold_accent(c).to_ascii_lowercase();
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let mut out: String = out
        .trim_matches('-')
        .chars()
        .take(MAX_SLUG_LEN - 3)
        .collect();
    out = out.trim_end_matches('-').to_string();
    if out.is_empty() {
        out = format!("p-{}", install_id.chars().take(6).collect::<String>());
    }
    if is_reserved_slug(&out) {
        out = format!("p-{out}");
    }
    out
}

fn fold_accent(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => 'a',
        'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => 'i',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' => 'o',
        'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' => 'u',
        'ñ' | 'Ñ' => 'n',
        'ç' | 'Ç' => 'c',
        'ý' | 'ÿ' | 'Ý' => 'y',
        _ => c,
    }
}

/// Make `base` unique against slugs already claimed by other installs.
pub fn unique_slug(base: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(base) {
        return base.to_string();
    }
    (2..1000)
        .map(|n| format!("{base}-{n}"))
        .find(|s| !taken(s))
        .unwrap_or_else(|| format!("{base}-{}", uuid::Uuid::new_v4().simple()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SnoozeChoice {
    Min30,
    Hour1,
    EndOfDay,
    Off,
}

/// When a snooze started at `now` ends. End of day is the next local midnight.
pub fn snooze_until<Tz: TimeZone>(choice: SnoozeChoice, now: DateTime<Tz>) -> Option<i64> {
    match choice {
        SnoozeChoice::Min30 => Some((now + Duration::minutes(30)).timestamp()),
        SnoozeChoice::Hour1 => Some((now + Duration::hours(1)).timestamp()),
        SnoozeChoice::EndOfDay => {
            let tomorrow = now.date_naive().succ_opt()?.and_time(NaiveTime::MIN);
            now.timezone()
                .from_local_datetime(&tomorrow)
                .earliest()
                .map(|t| t.timestamp())
        }
        SnoozeChoice::Off => None,
    }
}

/// The next time it is `hour:minute` locally: today if that is still at
/// least a minute away, otherwise tomorrow.
pub fn busy_until_time<Tz: TimeZone>(now: DateTime<Tz>, hour: u32, minute: u32) -> Option<i64> {
    let at = NaiveTime::from_hms_opt(hour, minute, 0)?;
    let tz = now.timezone();
    let today = tz
        .from_local_datetime(&now.date_naive().and_time(at))
        .earliest()?;
    if today.timestamp() > now.timestamp() + 60 {
        return Some(today.timestamp());
    }
    let tomorrow = now.date_naive().succ_opt()?.and_time(at);
    tz.from_local_datetime(&tomorrow)
        .earliest()
        .map(|t| t.timestamp())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    #[test]
    fn slugify_names() {
        assert_eq!(slugify("Sam Lee", "abcdef12"), "sam-lee");
        assert_eq!(slugify("  José  Ñúñez ", "x"), "jose-nunez");
        assert_eq!(slugify("O'Brien-Smith", "x"), "o-brien-smith");
        assert_eq!(slugify("东浩", "abcdef12"), "p-abcdef");
        assert_eq!(slugify("Roster", "x"), "p-roster");
        assert_eq!(slugify("Reply Guy", "x"), "p-reply-guy");
        let long = slugify(&"a".repeat(200), "x");
        assert!(long.len() <= MAX_SLUG_LEN);
        assert!(crate::protocol::valid_slug(&slugify("Sam Lee", "x")));
    }

    #[test]
    fn unique_slug_appends_counter() {
        let taken = ["alex", "alex-2"];
        assert_eq!(unique_slug("alex", |s| taken.contains(&s)), "alex-3");
        assert_eq!(unique_slug("bob", |s| taken.contains(&s)), "bob");
    }

    #[test]
    fn snooze_times() {
        let tz = FixedOffset::east_opt(8 * 3600).unwrap();
        let now = tz.with_ymd_and_hms(2026, 12, 7, 15, 10, 0).unwrap();
        assert_eq!(
            snooze_until(SnoozeChoice::Min30, now),
            Some(now.timestamp() + 1800)
        );
        assert_eq!(
            snooze_until(SnoozeChoice::Hour1, now),
            Some(now.timestamp() + 3600)
        );
        let midnight = tz.with_ymd_and_hms(2026, 12, 8, 0, 0, 0).unwrap();
        assert_eq!(
            snooze_until(SnoozeChoice::EndOfDay, now),
            Some(midnight.timestamp())
        );
        assert_eq!(snooze_until(SnoozeChoice::Off, now), None);
    }

    #[test]
    fn office_config_parsing() {
        let c =
            OfficeConfig::parse(r#"{"server_url":"https://poke.example.com/","token":" tk_abc "}"#)
                .unwrap();
        assert_eq!(c.server_url, "https://poke.example.com");
        assert_eq!(c.token, "tk_abc");
        assert!(OfficeConfig::parse(r#"{"server_url":"poke.example.com","token":"t"}"#).is_err());
        assert!(
            OfficeConfig::parse(r#"{"server_url":"https://poke.example.com","token":""}"#).is_err()
        );
        assert!(OfficeConfig::parse("nope").is_err());
    }

    #[test]
    fn settings_roundtrip_and_defaults() {
        let dir = std::env::temp_dir().join(format!("op-test-{}", uuid::Uuid::new_v4()));
        let path = dir.join("settings.json");
        let fresh = Settings::load(&path);
        assert_eq!(fresh.picker_hotkey, DEFAULT_PICKER_HOTKEY);
        assert!(!fresh.sound, "sound is off by default");
        assert!(!fresh.is_configured());

        let mut s = fresh.clone();
        s.server_url = "https://x.example".into();
        s.token = "tk".into();
        s.name = "Sam Lee".into();
        s.slug = "sam-lee".into();
        s.save(&path).unwrap();
        let back = Settings::load(&path);
        assert_eq!(back, s);
        assert!(back.is_configured());
        std::fs::remove_dir_all(dir).ok();

        // Old files missing new fields still load.
        let partial: Settings = serde_json::from_str(r#"{"name":"A"}"#).unwrap();
        assert_eq!(partial.picker_hotkey, DEFAULT_PICKER_HOTKEY);
    }

    #[test]
    fn recent_and_favourites() {
        let mut s = Settings::default();
        for x in ["a", "b", "a", "c"] {
            s.push_recent(x);
        }
        assert_eq!(s.recent, vec!["c", "a", "b"]);
        for i in 0..20 {
            s.push_recent(&format!("p{i}"));
        }
        assert_eq!(s.recent.len(), MAX_RECENT);
        assert!(s.toggle_favourite("a"));
        assert!(!s.toggle_favourite("a"));
        assert!(s.favourites.is_empty());
    }

    #[test]
    fn busy_until_a_time() {
        let tz = FixedOffset::east_opt(8 * 3600).unwrap();
        let now = tz.with_ymd_and_hms(2026, 12, 8, 15, 10, 0).unwrap();
        let today_1630 = tz.with_ymd_and_hms(2026, 12, 8, 16, 30, 0).unwrap();
        let tomorrow_0900 = tz.with_ymd_and_hms(2026, 12, 9, 9, 0, 0).unwrap();
        assert_eq!(busy_until_time(now, 16, 30), Some(today_1630.timestamp()));
        // Already past today -> tomorrow.
        assert_eq!(busy_until_time(now, 9, 0), Some(tomorrow_0900.timestamp()));
        // "Now" (within a minute) also means tomorrow.
        assert_eq!(
            busy_until_time(now, 15, 10),
            Some(
                tz.with_ymd_and_hms(2026, 12, 9, 15, 10, 0)
                    .unwrap()
                    .timestamp()
            )
        );
        assert_eq!(busy_until_time(now, 25, 0), None);
    }

    #[test]
    fn update_notice_rules() {
        assert!(just_updated(Some("0.2.2"), "0.2.3", true));
        assert!(!just_updated(Some("0.2.3"), "0.2.3", true));
        // Upgrading from a version that didn't record itself.
        assert!(just_updated(None, "0.2.3", true));
        // Fresh install.
        assert!(!just_updated(None, "0.2.3", false));
    }

    #[test]
    fn sound_defaults() {
        let s = Settings::default();
        assert!(!s.sound, "sound stays off by default");
        assert!(SOUND_NAMES.contains(&s.sound_attention.as_str()));
        assert!(SOUND_NAMES.contains(&s.sound_come_here.as_str()));
        assert!((0.0..=1.0).contains(&s.volume));
    }

    #[test]
    fn snooze_state() {
        let mut s = Settings::default();
        assert!(!s.is_snoozed(100));
        s.snoozed_until = Some(200);
        assert!(s.is_snoozed(100));
        assert!(!s.is_snoozed(200));
    }
}
