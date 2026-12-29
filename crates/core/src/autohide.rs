use std::collections::HashMap;

use crate::model::NoteId;
use crate::settings::{MAX_AUTO_HIDE_MINUTES, MIN_AUTO_HIDE_MINUTES};

const MS_PER_MINUTE: u64 = 60_000;

/// Tracks last user-interaction timestamps for visible notes to drive idle auto-hide.
#[derive(Debug, Default)]
pub struct AutoHideTracker {
    last_activity_ms: HashMap<NoteId, u64>,
}

impl AutoHideTracker {
    /// Records activity for `id` at `now_ms`.
    pub fn touch(&mut self, id: &str, now_ms: u64) {
        if let Some(ts) = self.last_activity_ms.get_mut(id) {
            *ts = now_ms;
        } else {
            self.last_activity_ms.insert(id.to_owned(), now_ms);
        }
    }

    /// Stops tracking `id`.
    pub fn remove(&mut self, id: &str) {
        self.last_activity_ms.remove(id);
    }

    /// Clears stale entries and refreshes all currently visible notes to `now_ms`.
    pub fn reset_all<'a>(&mut self, visible_ids: impl IntoIterator<Item = &'a str>, now_ms: u64) {
        self.last_activity_ms.clear();
        for id in visible_ids {
            self.last_activity_ms.insert(id.to_owned(), now_ms);
        }
    }

    /// Returns visible note IDs whose recorded idle duration meets or exceeds `timeout_minutes`.
    /// Notes that have not yet been touched are skipped to avoid spurious auto-hiding.
    pub fn collect_expired(
        &self,
        visible_ids: &[NoteId],
        now_ms: u64,
        enabled: bool,
        timeout_minutes: u32,
    ) -> Vec<NoteId> {
        if !enabled {
            return Vec::new();
        }

        let timeout_ms = (timeout_minutes.clamp(MIN_AUTO_HIDE_MINUTES, MAX_AUTO_HIDE_MINUTES)
            as u64)
            .saturating_mul(MS_PER_MINUTE);

        let mut expired = Vec::new();
        for id in visible_ids {
            if let Some(&ts) = self.last_activity_ms.get(id.as_str())
                && now_ms.saturating_sub(ts) >= timeout_ms
            {
                expired.push(id.clone());
            }
        }
        expired
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(values: &[&str]) -> Vec<NoteId> {
        values.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn disabled_returns_empty() {
        let mut tracker = AutoHideTracker::default();
        tracker.touch("n1", 0);
        let expired = tracker.collect_expired(&ids(&["n1"]), 10 * MS_PER_MINUTE, false, 1);
        assert!(expired.is_empty());
    }

    #[test]
    fn active_and_untouched_notes_do_not_expire() {
        let mut tracker = AutoHideTracker::default();
        tracker.touch("active", 10_000);
        let visible = ids(&["active", "untouched"]);
        let expired = tracker.collect_expired(&visible, 10_000 + 5 * MS_PER_MINUTE - 1, true, 5);
        assert!(expired.is_empty());
    }

    #[test]
    fn idle_note_expires_after_exact_timeout_and_touch_resets_clock() {
        let mut tracker = AutoHideTracker::default();
        tracker.touch("n1", 1_000);
        let visible = ids(&["n1"]);

        assert!(tracker
            .collect_expired(&visible, 1_000 + 5 * MS_PER_MINUTE - 1, true, 5)
            .is_empty());
        assert_eq!(
            tracker.collect_expired(&visible, 1_000 + 5 * MS_PER_MINUTE, true, 5),
            vec!["n1".to_owned()]
        );

        tracker.touch("n1", 1_000 + 5 * MS_PER_MINUTE);
        assert!(tracker
            .collect_expired(&visible, 1_000 + 10 * MS_PER_MINUTE - 1, true, 5)
            .is_empty());
        assert_eq!(
            tracker.collect_expired(&visible, 1_000 + 10 * MS_PER_MINUTE, true, 5),
            vec!["n1".to_owned()]
        );
    }

    #[test]
    fn reset_all_refreshes_visible_and_drops_hidden_entries() {
        let mut tracker = AutoHideTracker::default();
        tracker.touch("hidden", 0);
        tracker.touch("shown", 0);

        let now = 30 * MS_PER_MINUTE;
        tracker.reset_all(["shown"], now);

        let expired = tracker.collect_expired(&ids(&["hidden", "shown"]), now + MS_PER_MINUTE, true, 5);
        assert!(expired.is_empty());

        let later = now + 5 * MS_PER_MINUTE;
        let expired_later = tracker.collect_expired(&ids(&["hidden", "shown"]), later, true, 5);
        assert_eq!(expired_later, vec!["shown".to_owned()]);
    }

    #[test]
    fn remove_stops_tracking_note() {
        let mut tracker = AutoHideTracker::default();
        tracker.touch("n1", 0);
        tracker.remove("n1");

        let expired = tracker.collect_expired(&ids(&["n1"]), 60 * MS_PER_MINUTE, true, 1);
        assert!(expired.is_empty());
    }
}
