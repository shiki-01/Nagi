//! `revision` による古い非同期通知の破棄（セッションごと）。

use std::collections::HashMap;

#[derive(Debug, Default)]
pub struct RevisionGate {
    latest: HashMap<String, u32>,
}

impl RevisionGate {
    /// 同期応答の revision を記録する（巻き戻さない）
    pub fn record(&mut self, session: &str, revision: u32) {
        let cur = self.latest.entry(session.to_string()).or_insert(0);
        *cur = (*cur).max(revision);
    }

    /// 非同期通知を採用してよいか。古ければ `false`、同じか新しければ記録して `true`
    pub fn accept(&mut self, session: &str, revision: u32) -> bool {
        match self.latest.get(session) {
            Some(&cur) if revision < cur => false,
            _ => {
                self.latest.insert(session.to_string(), revision);
                true
            }
        }
    }

    /// エンジン再起動時は revision が 0 から振り直されるので全消去する
    pub fn reset(&mut self) {
        self.latest.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discards_older_accepts_equal_or_newer() {
        let mut g = RevisionGate::default();
        g.record("s", 5);
        assert!(!g.accept("s", 4));
        assert!(g.accept("s", 5));
        assert!(g.accept("s", 6));
        assert!(!g.accept("s", 5));
    }

    #[test]
    fn record_never_goes_backwards_and_sessions_are_independent() {
        let mut g = RevisionGate::default();
        g.record("s", 9);
        g.record("s", 3);
        assert!(!g.accept("s", 8));
        assert!(g.accept("t", 1));
    }

    #[test]
    fn reset_forgets_everything() {
        let mut g = RevisionGate::default();
        g.record("s", 9);
        g.reset();
        assert!(g.accept("s", 1));
    }
}
