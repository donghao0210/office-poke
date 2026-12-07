//! Live round trip against a real ntfy server (server/docker-compose.yml).
//! Skipped unless OFFICE_POKE_TEST_SERVER and OFFICE_POKE_TEST_TOKEN are set:
//!
//!   OFFICE_POKE_TEST_SERVER=http://127.0.0.1:18080 OFFICE_POKE_TEST_TOKEN=tk_... \
//!     cargo test --test ntfy_live -- --nocapture

use futures_util::StreamExt;
use office_poke_lib::ntfy::{LineBuffer, Ntfy, NtfyError};
use office_poke_lib::protocol::*;
use std::time::Duration;

fn server() -> Option<(String, String)> {
    Some((
        std::env::var("OFFICE_POKE_TEST_SERVER").ok()?,
        std::env::var("OFFICE_POKE_TEST_TOKEN").ok()?,
    ))
}

fn unique(prefix: &str) -> String {
    format!(
        "{prefix}{}",
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    )
}

#[tokio::test]
async fn poke_reply_and_roster_round_trip() {
    let Some((url, token)) = server() else {
        eprintln!("skipped: OFFICE_POKE_TEST_SERVER not set");
        return;
    };
    let http = reqwest::Client::new();
    let ntfy = Ntfy::new(http.clone(), &url, &token);
    let bob = unique("bob-");

    // Bob subscribes to his topics.
    let topics = vec![
        poke_topic(&bob),
        reply_topic(&bob),
        ROSTER_TOPIC.to_string(),
    ];
    let resp = ntfy.subscribe(&topics, None).await.expect("subscribe");
    let mut stream = resp.bytes_stream();

    // Alice pokes Bob (Come here, with a note).
    let poke = Envelope::new(Payload::Poke {
        id: "p1".into(),
        poke: PokeKind::ComeHere,
        from: "alice".into(),
        from_name: "Alice".into(),
        note: Some("bring the laptop".into()),
        ts: chrono::Utc::now().timestamp(),
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    ntfy.publish(
        &poke_topic(&bob),
        &poke.to_json(),
        Some("🙋 Alice needs you to come over"),
        5,
        &["wave"],
    )
    .await
    .expect("publish poke");

    let mut lines = LineBuffer::default();
    let got = tokio::time::timeout(Duration::from_secs(10), async {
        while let Some(Ok(chunk)) = stream.next().await {
            for line in lines.push(&chunk) {
                let ev: NtfyEvent = serde_json::from_str(&line).unwrap();
                if let Some(inc) = classify(&ev, &bob) {
                    return inc;
                }
            }
        }
        panic!("stream ended");
    })
    .await
    .expect("poke arrives within 10 s");
    match got {
        Incoming::Poke {
            id,
            kind,
            from,
            note,
            ..
        } => {
            assert_eq!(id, "p1");
            assert_eq!(kind, PokeKind::ComeHere);
            assert_eq!(from, "alice");
            assert_eq!(note.as_deref(), Some("bring the laptop"));
        }
        other => panic!("unexpected {other:?}"),
    }

    // Roster announcements are cached and can be polled.
    let hello = Envelope::new(Payload::Hello(Hello {
        slug: bob.clone(),
        name: "Bob".into(),
        install_id: "test".into(),
        ts: 1,
        ..Default::default()
    }));
    ntfy.publish(ROSTER_TOPIC, &hello.to_json(), None, 1, &[])
        .await
        .expect("announce");
    let cached = ntfy.poll(ROSTER_TOPIC, "all").await.expect("poll roster");
    assert!(cached
        .iter()
        .any(|ev| matches!(classify(ev, "x"), Some(Incoming::Hello(h, _)) if h.slug == bob)));
}

#[tokio::test]
async fn wrong_token_and_other_topics_are_refused() {
    let Some((url, token)) = server() else {
        eprintln!("skipped: OFFICE_POKE_TEST_SERVER not set");
        return;
    };
    let http = reqwest::Client::new();
    let bad = Ntfy::new(http.clone(), &url, "tk_aaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    assert_eq!(
        bad.publish("poke-x", "hi", None, 3, &[]).await,
        Err(NtfyError::Unauthorized)
    );
    let anon = Ntfy::new(http.clone(), &url, "");
    assert!(anon.poll(ROSTER_TOPIC, "all").await.is_err());
    let good = Ntfy::new(http, &url, &token);
    assert_eq!(
        good.publish("not-a-poke-topic", "hi", None, 3, &[]).await,
        Err(NtfyError::Unauthorized)
    );
}
