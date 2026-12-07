//! Client-side poke rate limit, per target and per poke kind.

use crate::protocol::PokeKind;
use std::collections::{HashMap, VecDeque};

/// (max pokes, window in seconds) for each kind. Come here is stricter.
pub fn limit_for(kind: PokeKind) -> (usize, i64) {
    match kind {
        PokeKind::Attention => (3, 60),
        PokeKind::ComeHere => (2, 120),
    }
}

#[derive(Default)]
pub struct RateLimiter {
    hits: HashMap<(String, PokeKind), VecDeque<i64>>,
}

impl RateLimiter {
    /// Record a poke at `now` (unix seconds) if allowed; otherwise return
    /// how many seconds until the next one is allowed.
    pub fn try_hit(&mut self, target: &str, kind: PokeKind, now: i64) -> Result<(), i64> {
        let (max, window) = limit_for(kind);
        let q = self.hits.entry((target.to_string(), kind)).or_default();
        while q.front().is_some_and(|&t| t <= now - window) {
            q.pop_front();
        }
        if q.len() >= max {
            let wait = q.front().map(|&t| t + window - now).unwrap_or(1);
            return Err(wait.max(1));
        }
        q.push_back(now);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attention_allows_three_a_minute_per_target() {
        let mut rl = RateLimiter::default();
        assert!(rl.try_hit("bob", PokeKind::Attention, 0).is_ok());
        assert!(rl.try_hit("bob", PokeKind::Attention, 10).is_ok());
        assert!(rl.try_hit("bob", PokeKind::Attention, 20).is_ok());
        assert_eq!(rl.try_hit("bob", PokeKind::Attention, 30), Err(30));
        // Other targets are independent.
        assert!(rl.try_hit("alice", PokeKind::Attention, 30).is_ok());
        // The window slides.
        assert!(rl.try_hit("bob", PokeKind::Attention, 60).is_ok());
    }

    #[test]
    fn come_here_is_stricter_and_separate() {
        let mut rl = RateLimiter::default();
        assert!(rl.try_hit("bob", PokeKind::ComeHere, 0).is_ok());
        assert!(rl.try_hit("bob", PokeKind::ComeHere, 1).is_ok());
        assert_eq!(rl.try_hit("bob", PokeKind::ComeHere, 2), Err(118));
        // Attention still allowed while Come here is limited.
        assert!(rl.try_hit("bob", PokeKind::Attention, 2).is_ok());
        assert!(rl.try_hit("bob", PokeKind::ComeHere, 120).is_ok());
    }

    #[test]
    fn blocked_attempts_do_not_extend_the_window() {
        let mut rl = RateLimiter::default();
        for t in 0..3 {
            rl.try_hit("bob", PokeKind::Attention, t).unwrap();
        }
        for t in 3..59 {
            assert!(rl.try_hit("bob", PokeKind::Attention, t).is_err());
        }
        assert!(rl.try_hit("bob", PokeKind::Attention, 60).is_ok());
    }
}
