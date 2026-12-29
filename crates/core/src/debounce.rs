pub const DEFAULT_SAVE_DELAY_MS: u64 = 400;

/// Trailing-edge debouncer that batches rapid edits before persisting to disk.
#[derive(Debug, Clone)]
pub struct SaveDebouncer {
    delay_ms: u64,
    dirty: bool,
    deadline_ms: u64,
}

impl SaveDebouncer {
    pub fn new(delay_ms: u64) -> Self {
        Self {
            delay_ms,
            dirty: false,
            deadline_ms: 0,
        }
    }

    pub fn mark_dirty(&mut self, now_ms: u64) {
        self.dirty = true;
        self.deadline_ms = now_ms.saturating_add(self.delay_ms);
    }

    pub fn poll_due(&mut self, now_ms: u64) -> bool {
        if self.dirty && now_ms >= self.deadline_ms {
            self.dirty = false;
            true
        } else {
            false
        }
    }

    pub fn flush_now(&mut self) -> bool {
        if self.dirty {
            self.dirty = false;
            true
        } else {
            false
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debouncer_waits_for_delay_and_flushes_immediately_on_exit() {
        let mut debouncer = SaveDebouncer::new(DEFAULT_SAVE_DELAY_MS);
        assert!(!debouncer.is_dirty());
        assert!(!debouncer.poll_due(1_000));
        assert!(!debouncer.flush_now());

        debouncer.mark_dirty(100);
        assert!(debouncer.is_dirty());
        assert!(!debouncer.poll_due(499));

        // Trailing reset pushes the deadline to 300 + 400 = 700.
        debouncer.mark_dirty(300);
        assert!(!debouncer.poll_due(500));
        assert!(!debouncer.poll_due(699));
        assert!(debouncer.poll_due(700));
        assert!(!debouncer.is_dirty());
        assert!(!debouncer.poll_due(1_000));

        // Immediate flush on exit fires once and clears dirty state.
        debouncer.mark_dirty(2_000);
        assert!(debouncer.is_dirty());
        assert!(debouncer.flush_now());
        assert!(!debouncer.is_dirty());
        assert!(!debouncer.flush_now());
    }
}
