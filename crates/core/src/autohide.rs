use std::collections::HashMap;

use crate::geometry::MonitorRect;
use crate::model::{NoteId, NoteRect};
use crate::settings::{MAX_AUTO_HIDE_MINUTES, MIN_AUTO_HIDE_MINUTES};

const MS_PER_MINUTE: u64 = 60_000;

/// Minimum continuous unobstructed dwell duration before a docked note auto-reveals.
pub const AUTO_REVEAL_DELAY_MS: u64 = 1500;

/// Returns `true` when positive-area rectangles `a` and `b` overlap.
pub fn rects_intersect(a: NoteRect, b: MonitorRect) -> bool {
    if a.width <= 0 || a.height <= 0 || b.right <= b.left || b.bottom <= b.top {
        return false;
    }
    let a_right = a.x.saturating_add(a.width);
    let a_bottom = a.y.saturating_add(a.height);
    a.x < b.right && a_right > b.left && a.y < b.bottom && a_bottom > b.top
}

/// Returns `true` when no blocking application window overlaps `note_rect`.
/// An empty `blocking_windows` slice (e.g. all apps minimized) always returns `true`.
pub fn is_note_area_clear(note_rect: NoteRect, blocking_windows: &[MonitorRect]) -> bool {
    !blocking_windows.iter().any(|&w| rects_intersect(note_rect, w))
}

/// Tracks how long each docked note's expanded screen region has remained continuously unobstructed.
#[derive(Debug, Default)]
pub struct DockRevealTracker {
    clear_since_ms: HashMap<NoteId, u64>,
}

impl DockRevealTracker {
    /// Stops tracking `id`.
    pub fn remove(&mut self, id: &str) {
        self.clear_since_ms.remove(id);
    }

    /// Clears all pending reveal dwell timers.
    pub fn clear(&mut self) {
        self.clear_since_ms.clear();
    }

    /// Updates dwell state for currently docked notes and returns IDs unobstructed for at least `delay_ms`.
    pub fn poll_ready_to_reveal(
        &mut self,
        docked_notes: &[(NoteId, NoteRect)],
        blocking_windows: &[MonitorRect],
        now_ms: u64,
        delay_ms: u64,
    ) -> Vec<NoteId> {
        self.clear_since_ms
            .retain(|id, _| docked_notes.iter().any(|(d_id, _)| d_id == id));

        let mut ready = Vec::new();
        for (id, rect) in docked_notes {
            if is_note_area_clear(*rect, blocking_windows) {
                let since = *self.clear_since_ms.entry(id.clone()).or_insert(now_ms);
                if now_ms.saturating_sub(since) >= delay_ms {
                    ready.push(id.clone());
                    self.clear_since_ms.remove(id);
                }
            } else {
                self.clear_since_ms.remove(id);
            }
        }
        ready
    }
}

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

    #[test]
    fn is_note_area_clear_detects_overlap_and_empty_desktop() {
        let note = NoteRect {
            x: 100,
            y: 100,
            width: 280,
            height: 260,
        };
        assert!(is_note_area_clear(note, &[]));

        let beside = MonitorRect {
            left: 380,
            top: 100,
            right: 800,
            bottom: 600,
        };
        assert!(is_note_area_clear(note, &[beside]));

        let overlapping = MonitorRect {
            left: 379,
            top: 150,
            right: 900,
            bottom: 500,
        };
        assert!(!is_note_area_clear(note, &[beside, overlapping]));
    }

    #[test]
    fn dock_reveal_waits_1500ms_and_resets_if_window_returns_early() {
        let note_rect = NoteRect {
            x: 100,
            y: 100,
            width: 280,
            height: 260,
        };
        let docked = vec![("n1".to_owned(), note_rect)];
        let blocker = [MonitorRect {
            left: 0,
            top: 0,
            right: 500,
            bottom: 500,
        }];
        let mut tracker = DockRevealTracker::default();

        assert!(
            tracker
                .poll_ready_to_reveal(&docked, &[], 1_000, AUTO_REVEAL_DELAY_MS)
                .is_empty()
        );
        assert!(
            tracker
                .poll_ready_to_reveal(&docked, &[], 2_499, AUTO_REVEAL_DELAY_MS)
                .is_empty()
        );

        // Window returns before 1500 ms -> dwell timer must reset.
        assert!(
            tracker
                .poll_ready_to_reveal(&docked, &blocker, 2_499, AUTO_REVEAL_DELAY_MS)
                .is_empty()
        );
        assert!(
            tracker
                .poll_ready_to_reveal(&docked, &[], 3_000, AUTO_REVEAL_DELAY_MS)
                .is_empty()
        );
        assert!(
            tracker
                .poll_ready_to_reveal(&docked, &[], 4_499, AUTO_REVEAL_DELAY_MS)
                .is_empty()
        );
        assert_eq!(
            tracker.poll_ready_to_reveal(&docked, &[], 4_500, AUTO_REVEAL_DELAY_MS),
            vec!["n1".to_owned()]
        );
    }

    #[test]
    fn dock_reveal_reveals_unobstructed_note_while_keeping_covered_note_docked() {
        let clear_note = NoteRect {
            x: 1500,
            y: 40,
            width: 280,
            height: 260,
        };
        let covered_note = NoteRect {
            x: 100,
            y: 100,
            width: 280,
            height: 260,
        };
        let docked = vec![
            ("clear".to_owned(), clear_note),
            ("covered".to_owned(), covered_note),
        ];
        let left_app = [MonitorRect {
            left: 0,
            top: 0,
            right: 900,
            bottom: 900,
        }];
        let mut tracker = DockRevealTracker::default();

        assert!(
            tracker
                .poll_ready_to_reveal(&docked, &left_app, 500, AUTO_REVEAL_DELAY_MS)
                .is_empty()
        );
        let ready = tracker.poll_ready_to_reveal(&docked, &left_app, 2_000, AUTO_REVEAL_DELAY_MS);
        assert_eq!(ready, vec!["clear".to_owned()]);
    }
}
