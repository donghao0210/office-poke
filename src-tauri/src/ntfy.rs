//! Minimal ntfy client: publish, poll and the `/json` subscription stream.

use crate::protocol::NtfyEvent;
use serde::Serialize;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub enum NtfyError {
    /// 401/403: the token is wrong, revoked or lacks access.
    Unauthorized,
    /// 429 from the server.
    RateLimited,
    Http(u16, String),
    Network(String),
}

impl std::fmt::Display for NtfyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NtfyError::Unauthorized => write!(f, "The office token was rejected"),
            NtfyError::RateLimited => {
                write!(f, "The server is rate limiting us, try again shortly")
            }
            NtfyError::Http(code, body) => write!(f, "Server error {code}: {body}"),
            // Details (often a long URL) go to the log, not the UI.
            NtfyError::Network(_) => write!(f, "Can't reach the server"),
        }
    }
}

#[derive(Clone)]
pub struct Ntfy {
    http: reqwest::Client,
    base: String,
    token: String,
}

#[derive(Serialize)]
struct PublishBody<'a> {
    topic: &'a str,
    message: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<&'a str>,
    priority: u8,
    tags: &'a [&'a str],
}

impl Ntfy {
    pub fn new(http: reqwest::Client, base: &str, token: &str) -> Self {
        Self {
            http,
            base: base.trim_end_matches('/').to_string(),
            token: token.to_string(),
        }
    }

    async fn check(resp: reqwest::Response) -> Result<reqwest::Response, NtfyError> {
        let code = resp.status().as_u16();
        match code {
            200..=299 => Ok(resp),
            401 | 403 => Err(NtfyError::Unauthorized),
            429 => Err(NtfyError::RateLimited),
            _ => {
                let body = resp.text().await.unwrap_or_default();
                Err(NtfyError::Http(code, body.chars().take(200).collect()))
            }
        }
    }

    pub async fn publish(
        &self,
        topic: &str,
        message: &str,
        title: Option<&str>,
        priority: u8,
        tags: &[&str],
    ) -> Result<(), NtfyError> {
        let body = PublishBody {
            topic,
            message,
            title,
            priority,
            tags,
        };
        let resp = self
            .http
            .post(&self.base)
            .bearer_auth(&self.token)
            .timeout(Duration::from_secs(15))
            .json(&body)
            .send()
            .await
            .map_err(|e| NtfyError::Network(e.to_string()))?;
        Self::check(resp).await.map(|_| ())
    }

    /// Fetch cached messages on `topic` since `since` (`all`, a unix time or
    /// a message id) without holding a connection open.
    pub async fn poll(&self, topic: &str, since: &str) -> Result<Vec<NtfyEvent>, NtfyError> {
        let url = format!("{}/{}/json", self.base, topic);
        let resp = self
            .http
            .get(url)
            .query(&[("poll", "1"), ("since", since)])
            .bearer_auth(&self.token)
            .timeout(Duration::from_secs(60))
            .send()
            .await
            .map_err(|e| NtfyError::Network(e.to_string()))?;
        let text = Self::check(resp)
            .await?
            .text()
            .await
            .map_err(|e| NtfyError::Network(e.to_string()))?;
        Ok(text
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect())
    }

    /// Open the long-lived JSON stream for several topics.
    pub async fn subscribe(
        &self,
        topics: &[String],
        since: Option<&str>,
    ) -> Result<reqwest::Response, NtfyError> {
        let url = format!("{}/{}/json", self.base, topics.join(","));
        let mut req = self.http.get(url).bearer_auth(&self.token);
        if let Some(s) = since {
            req = req.query(&[("since", s)]);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| NtfyError::Network(e.to_string()))?;
        Self::check(resp).await
    }
}

/// Splits a byte stream into complete lines.
#[derive(Default)]
pub struct LineBuffer {
    buf: Vec<u8>,
}

impl LineBuffer {
    pub fn push(&mut self, chunk: &[u8]) -> Vec<String> {
        self.buf.extend_from_slice(chunk);
        let mut lines = vec![];
        while let Some(pos) = self.buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=pos).collect();
            let line = String::from_utf8_lossy(&line[..line.len() - 1])
                .trim()
                .to_string();
            if !line.is_empty() {
                lines.push(line);
            }
        }
        // A runaway line without a newline is not ntfy talking; drop it.
        if self.buf.len() > 1 << 20 {
            self.buf.clear();
        }
        lines
    }
}

/// Reconnect delay: 1 s, 2 s, 4 s ... capped at 60 s, plus up to 1 s jitter.
pub fn backoff(attempt: u32, jitter_ms: u64) -> Duration {
    let secs = 1u64 << attempt.min(6);
    Duration::from_secs(secs.min(60)) + Duration::from_millis(jitter_ms % 1000)
}

/// ntfy sends a keepalive every 45 s by default; treat silence beyond this as
/// a dead connection.
pub const STREAM_IDLE_TIMEOUT: Duration = Duration::from_secs(100);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_buffer_handles_split_chunks() {
        let mut lb = LineBuffer::default();
        assert!(lb.push(b"{\"id\":\"a\"").is_empty());
        assert_eq!(
            lb.push(b"}\n{\"id\":\"b\"}\n\n{\"id"),
            vec![r#"{"id":"a"}"#, r#"{"id":"b"}"#]
        );
        assert_eq!(lb.push(b"\":\"c\"}\r\n"), vec![r#"{"id":"c"}"#]);
    }

    #[test]
    fn backoff_grows_and_caps() {
        assert_eq!(backoff(0, 0), Duration::from_secs(1));
        assert_eq!(backoff(1, 0), Duration::from_secs(2));
        assert_eq!(backoff(3, 250), Duration::from_millis(8250));
        assert_eq!(backoff(6, 0), Duration::from_secs(60));
        assert_eq!(backoff(50, 0), Duration::from_secs(60));
    }

    #[test]
    fn parses_ntfy_lines() {
        let line = r#"{"id":"hwQ2YpKdmg","time":1635528741,"expires":1635571941,"event":"message","topic":"poke-bob","message":"hi","title":"T"}"#;
        let ev: NtfyEvent = serde_json::from_str(line).unwrap();
        assert_eq!(ev.topic, "poke-bob");
        let keep = r#"{"id":"x","time":1,"event":"keepalive","topic":"poke-bob"}"#;
        let ev: NtfyEvent = serde_json::from_str(keep).unwrap();
        assert_eq!(ev.message, None);
    }
}
