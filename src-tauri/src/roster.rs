//! The colleague list, built from `poke-roster` announcements.

use crate::protocol::{Hello, Status};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

/// People not heard from for this long drop off the list.
pub const ROSTER_TTL_SECS: i64 = 7 * 24 * 3600;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Person {
    pub slug: String,
    pub name: String,
    pub avatar: Option<String>,
    pub avatar_id: Option<String>,
    pub status: Status,
    pub snoozed_until: Option<i64>,
    pub install_id: String,
    pub last_seen: i64,
}

impl Person {
    pub fn busy_until(&self, now: i64) -> Option<i64> {
        match (self.status, self.snoozed_until) {
            (Status::Snoozed, Some(t)) if t > now => Some(t),
            _ => None,
        }
    }
}

/// What the UI gets for each colleague.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PersonView {
    pub slug: String,
    pub name: String,
    pub avatar: Option<String>,
    pub favourite: bool,
    pub recent: bool,
    pub busy_until: Option<i64>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Roster {
    pub people: HashMap<String, Person>,
    /// ntfy time of the newest roster message seen, for incremental polls.
    pub newest: i64,
    /// slug -> time of the `bye` that removed it. An announcement from
    /// before that time (a replay) doesn't bring the person back.
    #[serde(default)]
    pub gone: HashMap<String, i64>,
}

impl Roster {
    pub fn load(path: &Path) -> Roster {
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
        std::fs::write(&tmp, serde_json::to_vec(self).expect("roster serialize"))?;
        std::fs::rename(tmp, path)
    }

    /// Apply an announcement seen at `seen_at` (ntfy server time). Returns
    /// true if the visible list changed.
    pub fn apply(&mut self, h: &Hello, seen_at: i64) -> bool {
        self.newest = self.newest.max(seen_at);
        if self.gone.get(&h.slug).is_some_and(|&t| seen_at <= t) {
            return false;
        }
        if let Some(p) = self.people.get(&h.slug) {
            // A slug belongs to the install that announced it most recently;
            // ignore anything older than what we already have.
            if seen_at < p.last_seen {
                return false;
            }
        }
        let prev = self.people.get(&h.slug).cloned();
        let avatar = match (&h.avatar, &h.avatar_id, &prev) {
            (Some(a), _, _) => Some(a.clone()),
            (None, None, _) => None,
            // Heartbeat without the image: keep ours if it is the same photo.
            (None, Some(id), Some(p)) if p.avatar_id.as_ref() == Some(id) => p.avatar.clone(),
            (None, Some(_), _) => None,
        };
        let next = Person {
            slug: h.slug.clone(),
            name: h.name.trim().to_string(),
            avatar,
            avatar_id: h.avatar_id.clone(),
            status: h.status,
            snoozed_until: h.snoozed_until,
            install_id: h.install_id.clone(),
            last_seen: seen_at,
        };
        let changed = prev.as_ref().map(|p| Person {
            last_seen: 0,
            ..p.clone()
        }) != Some(Person {
            last_seen: 0,
            ..next.clone()
        });
        self.people.insert(h.slug.clone(), next);
        changed
    }

    /// Note a "busy" auto-reply so the list shows it before the next roster beat.
    pub fn mark_busy(&mut self, slug: &str, until: Option<i64>) {
        if let Some(p) = self.people.get_mut(slug) {
            p.status = Status::Snoozed;
            p.snoozed_until = until;
        }
    }

    /// Apply a `bye` seen at `at`. It removes the slug if it was announced
    /// by the same install (or `install_id` is `*`, an admin clean-up) no
    /// later than the bye. Returns true if the list changed.
    pub fn apply_bye(&mut self, slug: &str, install_id: &str, at: i64) -> bool {
        self.newest = self.newest.max(at);
        let removes = match self.people.get(slug) {
            Some(p) => (install_id == "*" || p.install_id == install_id) && p.last_seen <= at,
            None => true,
        };
        if !removes {
            return false;
        }
        let t = self.gone.entry(slug.to_string()).or_insert(at);
        *t = (*t).max(at);
        self.people.remove(slug).is_some()
    }

    pub fn prune(&mut self, now: i64) -> bool {
        self.gone.retain(|_, t| *t > now - ROSTER_TTL_SECS);
        let before = self.people.len();
        self.people
            .retain(|_, p| p.last_seen > now - ROSTER_TTL_SECS);
        before != self.people.len()
    }

    /// Is `slug` held by a different install?
    pub fn slug_taken(&self, slug: &str, install_id: &str) -> bool {
        self.people
            .get(slug)
            .is_some_and(|p| p.install_id != install_id)
    }

    pub fn get(&self, slug: &str) -> Option<&Person> {
        self.people.get(slug)
    }

    /// Favourites first, then recent (most recent first), then everyone else
    /// alphabetically. Excludes `me`.
    pub fn list(
        &self,
        me: &str,
        favourites: &[String],
        recent: &[String],
        now: i64,
    ) -> Vec<PersonView> {
        let rank = |p: &Person| -> (u8, usize, String) {
            if favourites.contains(&p.slug) {
                (0, 0, p.name.to_lowercase())
            } else if let Some(i) = recent.iter().position(|s| *s == p.slug) {
                (1, i, String::new())
            } else {
                (2, 0, p.name.to_lowercase())
            }
        };
        let mut people: Vec<&Person> = self.people.values().filter(|p| p.slug != me).collect();
        people.sort_by_key(|p| rank(p));
        people
            .into_iter()
            .map(|p| PersonView {
                slug: p.slug.clone(),
                name: p.name.clone(),
                avatar: p.avatar.clone(),
                favourite: favourites.contains(&p.slug),
                recent: recent.contains(&p.slug),
                busy_until: p.busy_until(now),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hello(slug: &str, name: &str) -> Hello {
        Hello {
            slug: slug.into(),
            name: name.into(),
            install_id: format!("inst-{slug}"),
            ts: 0,
            ..Default::default()
        }
    }

    #[test]
    fn ordering_favourites_recent_then_alpha() {
        let mut r = Roster::default();
        for (s, n) in [
            ("zoe", "Zoe"),
            ("amy", "Amy"),
            ("bob", "Bob"),
            ("cat", "Cat"),
            ("me", "Me"),
        ] {
            r.apply(&hello(s, n), 100);
        }
        let favs = vec!["zoe".to_string()];
        let recent = vec!["cat".to_string(), "zoe".to_string()];
        let order: Vec<_> = r
            .list("me", &favs, &recent, 100)
            .into_iter()
            .map(|p| p.slug)
            .collect();
        assert_eq!(order, vec!["zoe", "cat", "amy", "bob"]);
    }

    #[test]
    fn older_announcements_do_not_override() {
        let mut r = Roster::default();
        r.apply(&hello("amy", "Amy New"), 200);
        assert!(!r.apply(&hello("amy", "Amy Old"), 100));
        assert_eq!(r.get("amy").unwrap().name, "Amy New");
    }

    #[test]
    fn heartbeat_keeps_matching_avatar() {
        let mut r = Roster::default();
        let mut full = hello("amy", "Amy");
        full.avatar = Some("data:image/jpeg;base64,AAA".into());
        full.avatar_id = Some("h1".into());
        r.apply(&full, 100);

        let mut beat = hello("amy", "Amy");
        beat.avatar_id = Some("h1".into());
        assert!(!r.apply(&beat, 200), "same data, nothing visible changed");
        assert_eq!(
            r.get("amy").unwrap().avatar.as_deref(),
            Some("data:image/jpeg;base64,AAA")
        );

        // Photo removed -> initials.
        assert!(r.apply(&hello("amy", "Amy"), 300));
        assert_eq!(r.get("amy").unwrap().avatar, None);
    }

    #[test]
    fn busy_and_prune() {
        let mut r = Roster::default();
        let mut h = hello("amy", "Amy");
        h.status = Status::Snoozed;
        h.snoozed_until = Some(500);
        r.apply(&h, 100);
        assert_eq!(r.list("me", &[], &[], 400)[0].busy_until, Some(500));
        assert_eq!(r.list("me", &[], &[], 600)[0].busy_until, None);

        r.apply(&hello("old", "Old"), 100);
        r.apply(&hello("new", "New"), 100 + ROSTER_TTL_SECS);
        assert!(r.prune(100 + ROSTER_TTL_SECS + 1));
        assert!(r.get("old").is_none());
        assert!(r.get("new").is_some());
    }

    #[test]
    fn bye_removes_and_wins_on_replay() {
        let mut r = Roster::default();
        // Replay of the server cache: hello, then bye, in order.
        r.apply(&hello("test-bot", "Test Bot"), 100);
        assert!(r.apply_bye("test-bot", "inst-test-bot", 200));
        assert!(r.get("test-bot").is_none());
        // The same cached hello replayed again (a later poll) stays gone.
        assert!(!r.apply(&hello("test-bot", "Test Bot"), 100));
        assert!(r.get("test-bot").is_none());
        // A new announcement after the bye brings them back.
        assert!(r.apply(&hello("test-bot", "Test Bot"), 300));
    }

    #[test]
    fn bye_needs_the_same_install_or_admin() {
        let mut r = Roster::default();
        r.apply(&hello("alex", "Alex"), 100);
        assert!(!r.apply_bye("alex", "someone-else", 200));
        assert!(r.get("alex").is_some());
        assert!(r.apply_bye("alex", "*", 200));
        assert!(r.get("alex").is_none());
        // A bye older than the latest hello is ignored.
        r.apply(&hello("sam", "Sam"), 500);
        assert!(!r.apply_bye("sam", "*", 400));
        assert!(r.get("sam").is_some());
    }

    #[test]
    fn slug_ownership() {
        let mut r = Roster::default();
        r.apply(&hello("alex", "Alex"), 1);
        assert!(r.slug_taken("alex", "someone-else"));
        assert!(!r.slug_taken("alex", "inst-alex"));
        assert!(!r.slug_taken("free", "x"));
    }

    #[test]
    fn mark_busy_from_reply() {
        let mut r = Roster::default();
        r.apply(&hello("amy", "Amy"), 1);
        r.mark_busy("amy", Some(1000));
        assert_eq!(r.list("me", &[], &[], 10)[0].busy_until, Some(1000));
    }
}
