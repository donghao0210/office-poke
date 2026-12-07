//! Wire format. Everything travels as ntfy messages whose `message` field is a
//! JSON envelope (see docs/PROTOCOL.md). Topics stay plain so a microcontroller
//! can subscribe to `poke-<slug>` and treat any message there as a poke.

use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u8 = 1;
pub const ROSTER_TOPIC: &str = "poke-roster";
/// Longest slug that keeps `poke-reply-<slug>` inside ntfy's 64-char topic limit.
pub const MAX_SLUG_LEN: usize = 40;
pub const MAX_NOTE_LEN: usize = 140;

pub fn poke_topic(slug: &str) -> String {
    format!("poke-{slug}")
}

pub fn reply_topic(slug: &str) -> String {
    format!("poke-reply-{slug}")
}

/// The two kinds of poke. `Attention` is the light "look up" nudge;
/// `ComeHere` is the full-screen "please come over".
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum PokeKind {
    #[default]
    Attention,
    ComeHere,
}

impl PokeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            PokeKind::Attention => "attention",
            PokeKind::ComeHere => "come_here",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// Attention: "👍 Listening".
    Listening,
    /// Come here: "Coming!".
    Coming,
    /// Come here: "2 min".
    TwoMin,
    /// Come here: "Can't now".
    CantNow,
    /// Dismissed with Esc / a click without choosing.
    Seen,
    /// Automatic: the receiver is snoozed.
    Busy,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    #[default]
    Available,
    Snoozed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Payload {
    Poke {
        id: String,
        #[serde(default)]
        poke: PokeKind,
        from: String,
        from_name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
        ts: i64,
    },
    Reply {
        poke_id: String,
        from: String,
        from_name: String,
        answer: Answer,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        until: Option<i64>,
        ts: i64,
    },
    Hello(Hello),
    /// "Remove me from everyone's list" on `poke-roster`. Sent by an app
    /// whose user leaves, or by an admin clean-up with `install_id: "*"`.
    Bye {
        slug: String,
        #[serde(default)]
        install_id: String,
        ts: i64,
    },
}

/// Roster announcement on `poke-roster`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Hello {
    pub slug: String,
    pub name: String,
    /// Small data-URL image. Only sent on start, on change and once a day;
    /// heartbeats carry `avatar_id` alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    /// Short hash of the avatar; `None` means "no photo, use initials".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_id: Option<String>,
    #[serde(default)]
    pub status: Status,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snoozed_until: Option<i64>,
    pub install_id: String,
    #[serde(default)]
    pub version: String,
    pub ts: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Envelope {
    pub v: u8,
    #[serde(flatten)]
    pub payload: Payload,
}

impl Envelope {
    pub fn new(payload: Payload) -> Self {
        Self {
            v: PROTOCOL_VERSION,
            payload,
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("envelope serializes")
    }
}

/// One line of ntfy's `/json` stream.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct NtfyEvent {
    pub id: String,
    pub time: i64,
    pub event: String,
    #[serde(default)]
    pub topic: String,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
}

/// What an ntfy event means for us.
#[derive(Debug, Clone, PartialEq)]
pub enum Incoming {
    Poke {
        id: String,
        kind: PokeKind,
        from: String,
        from_name: String,
        note: Option<String>,
        sent_at: i64,
    },
    Reply {
        poke_id: String,
        from: String,
        from_name: String,
        answer: Answer,
        until: Option<i64>,
    },
    Hello(Hello, i64),
    Bye {
        slug: String,
        install_id: String,
        at: i64,
    },
}

/// Classify an ntfy event addressed to `me`. Unknown or malformed events are
/// dropped, except that plain text on our poke topic (for example a `curl`
/// from a script) is still shown as an Attention poke.
pub fn classify(ev: &NtfyEvent, me: &str) -> Option<Incoming> {
    if ev.event != "message" {
        return None;
    }
    let raw = ev.message.as_deref().unwrap_or("");
    let parsed: Option<Envelope> = serde_json::from_str(raw).ok();

    if ev.topic == poke_topic(me) {
        return match parsed.map(|e| e.payload) {
            Some(Payload::Poke {
                id,
                poke,
                from,
                from_name,
                note,
                ts,
            }) => Some(Incoming::Poke {
                id,
                kind: poke,
                from,
                from_name,
                note: note.map(|n| clip(&n, MAX_NOTE_LEN)),
                sent_at: if ts > 0 { ts } else { ev.time },
            }),
            Some(_) => None,
            None => Some(Incoming::Poke {
                id: ev.id.clone(),
                kind: PokeKind::Attention,
                from: String::new(),
                from_name: ev.title.clone().unwrap_or_else(|| "Someone".into()),
                note: (!raw.trim().is_empty()).then(|| clip(raw.trim(), MAX_NOTE_LEN)),
                sent_at: ev.time,
            }),
        };
    }
    if ev.topic == reply_topic(me) {
        if let Some(Payload::Reply {
            poke_id,
            from,
            from_name,
            answer,
            until,
            ..
        }) = parsed.map(|e| e.payload)
        {
            return Some(Incoming::Reply {
                poke_id,
                from,
                from_name,
                answer,
                until,
            });
        }
        return None;
    }
    if ev.topic == ROSTER_TOPIC {
        match parsed.map(|e| e.payload) {
            Some(Payload::Hello(h)) if valid_slug(&h.slug) && !h.name.trim().is_empty() => {
                return Some(Incoming::Hello(h, ev.time));
            }
            Some(Payload::Bye {
                slug, install_id, ..
            }) if valid_slug(&slug) => {
                return Some(Incoming::Bye {
                    slug,
                    install_id,
                    at: ev.time,
                });
            }
            _ => {}
        }
    }
    None
}

pub fn valid_slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_SLUG_LEN
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !s.starts_with('-')
        && !s.ends_with('-')
        && !is_reserved_slug(s)
}

/// Slugs that would collide with our own fixed topics.
pub fn is_reserved_slug(s: &str) -> bool {
    s == "roster" || s == "reply" || s.starts_with("reply-")
}

pub fn clip(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(topic: &str, message: &str) -> NtfyEvent {
        NtfyEvent {
            id: "abc".into(),
            time: 1_700_000_000,
            event: "message".into(),
            topic: topic.into(),
            message: Some(message.into()),
            title: Some("Sam Lee".into()),
        }
    }

    #[test]
    fn topics() {
        assert_eq!(poke_topic("alice"), "poke-alice");
        assert_eq!(reply_topic("alice"), "poke-reply-alice");
        // Longest slug still fits ntfy's 64-char topic limit.
        assert!(reply_topic(&"a".repeat(MAX_SLUG_LEN)).len() <= 64);
    }

    #[test]
    fn poke_roundtrip_carries_kind() {
        let env = Envelope::new(Payload::Poke {
            id: "p1".into(),
            poke: PokeKind::ComeHere,
            from: "sam".into(),
            from_name: "Sam Lee".into(),
            note: Some("bring the laptop".into()),
            ts: 5,
        });
        let json = env.to_json();
        assert!(json.contains(r#""kind":"poke""#));
        assert!(json.contains(r#""poke":"come_here""#));
        assert!(json.contains(r#""v":1"#));
        match classify(&ev("poke-alice", &json), "alice") {
            Some(Incoming::Poke {
                kind,
                from,
                note,
                sent_at,
                ..
            }) => {
                assert_eq!(kind, PokeKind::ComeHere);
                assert_eq!(from, "sam");
                assert_eq!(note.as_deref(), Some("bring the laptop"));
                assert_eq!(sent_at, 5);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn poke_without_kind_defaults_to_attention() {
        let json = r#"{"v":1,"kind":"poke","id":"x","from":"a","from_name":"A","ts":1}"#;
        match classify(&ev("poke-bob", json), "bob") {
            Some(Incoming::Poke { kind, .. }) => assert_eq!(kind, PokeKind::Attention),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn plain_text_on_poke_topic_is_an_attention_poke() {
        match classify(&ev("poke-bob", "lunch?"), "bob") {
            Some(Incoming::Poke {
                kind,
                from_name,
                note,
                ..
            }) => {
                assert_eq!(kind, PokeKind::Attention);
                assert_eq!(from_name, "Sam Lee");
                assert_eq!(note.as_deref(), Some("lunch?"));
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn other_topics_and_events_are_ignored() {
        assert_eq!(classify(&ev("poke-carol", "hi"), "bob"), None);
        let mut keep = ev("poke-bob", "hi");
        keep.event = "keepalive".into();
        assert_eq!(classify(&keep, "bob"), None);
        // Garbage on the reply and roster topics is dropped, not shown.
        assert_eq!(classify(&ev("poke-reply-bob", "hi"), "bob"), None);
        assert_eq!(classify(&ev("poke-roster", "hi"), "bob"), None);
    }

    #[test]
    fn reply_and_hello_parse() {
        let r = Envelope::new(Payload::Reply {
            poke_id: "p1".into(),
            from: "alice".into(),
            from_name: "Alice".into(),
            answer: Answer::TwoMin,
            until: None,
            ts: 1,
        });
        assert!(matches!(
            classify(&ev("poke-reply-bob", &r.to_json()), "bob"),
            Some(Incoming::Reply {
                answer: Answer::TwoMin,
                ..
            })
        ));

        let h = Envelope::new(Payload::Hello(Hello {
            slug: "alice".into(),
            name: "Alice".into(),
            install_id: "i".into(),
            ts: 1,
            ..Default::default()
        }));
        assert!(matches!(
            classify(&ev("poke-roster", &h.to_json()), "bob"),
            Some(Incoming::Hello(_, 1_700_000_000))
        ));

        let bad = Envelope::new(Payload::Hello(Hello {
            slug: "Not A Slug".into(),
            name: "x".into(),
            ..Default::default()
        }));
        assert_eq!(classify(&ev("poke-roster", &bad.to_json()), "bob"), None);
    }

    #[test]
    fn bye_parses() {
        let json = r#"{"v":1,"kind":"bye","slug":"test-bot","install_id":"*","ts":5}"#;
        assert_eq!(
            classify(&ev("poke-roster", json), "bob"),
            Some(Incoming::Bye {
                slug: "test-bot".into(),
                install_id: "*".into(),
                at: 1_700_000_000
            })
        );
        let bad = r#"{"v":1,"kind":"bye","slug":"Not A Slug","ts":5}"#;
        assert_eq!(classify(&ev("poke-roster", bad), "bob"), None);
    }

    #[test]
    fn slug_rules() {
        assert!(valid_slug("sam-lee"));
        assert!(valid_slug("a1"));
        assert!(!valid_slug(""));
        assert!(!valid_slug("-a"));
        assert!(!valid_slug("Alice"));
        assert!(!valid_slug("roster"));
        assert!(!valid_slug("reply-x"));
        assert!(!valid_slug(&"a".repeat(MAX_SLUG_LEN + 1)));
    }

    #[test]
    fn notes_are_clipped() {
        let long = "x".repeat(500);
        match classify(&ev("poke-bob", &long), "bob") {
            Some(Incoming::Poke { note: Some(n), .. }) => assert_eq!(n.len(), MAX_NOTE_LEN),
            other => panic!("unexpected {other:?}"),
        }
    }
}
