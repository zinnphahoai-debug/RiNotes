use crate::model::NoteRect;
use crate::settings::{AppSettings, MIN_NOTE_HEIGHT, MIN_NOTE_WIDTH};

pub const ROLLED_UP_HEIGHT_DIP: i32 = 46;
pub const BUBBLE_SIZE_DIP: i32 = 48;
pub const CASCADE_STEP_DIP: i32 = 24;
pub const DEFAULT_SCREEN_MARGIN_DIP: i32 = 24;

/// Screen-space work area rectangle of a display monitor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl MonitorRect {
    pub fn width(&self) -> i32 {
        self.right.saturating_sub(self.left).max(0)
    }

    pub fn height(&self) -> i32 {
        self.bottom.saturating_sub(self.top).max(0)
    }

    pub fn center(&self) -> (i64, i64) {
        (
            (i64::from(self.left) + i64::from(self.right)) / 2,
            (i64::from(self.top) + i64::from(self.bottom)) / 2,
        )
    }
}

fn intersection_area(rect: NoteRect, mon: MonitorRect) -> i64 {
    let r_left = i64::from(rect.x);
    let r_top = i64::from(rect.y);
    let r_right = r_left + i64::from(rect.width.max(0));
    let r_bottom = r_top + i64::from(rect.height.max(0));

    let ix = (r_right.min(i64::from(mon.right)) - r_left.max(i64::from(mon.left))).max(0);
    let iy = (r_bottom.min(i64::from(mon.bottom)) - r_top.max(i64::from(mon.top))).max(0);
    ix * iy
}

fn squared_center_distance(rect: NoteRect, mon: MonitorRect) -> i64 {
    let rect_cx = i64::from(rect.x) + i64::from(rect.width.max(0)) / 2;
    let rect_cy = i64::from(rect.y) + i64::from(rect.height.max(0)) / 2;
    let (mon_cx, mon_cy) = mon.center();
    let dx = rect_cx - mon_cx;
    let dy = rect_cy - mon_cy;
    dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))
}

/// Clamps a note rectangle so it stays fully visible inside the best matching monitor work area.
pub fn clamp_rect_to_monitors(rect: NoteRect, monitors: &[MonitorRect]) -> NoteRect {
    if monitors.is_empty() {
        return NoteRect {
            x: rect.x,
            y: rect.y,
            width: rect.width.max(MIN_NOTE_WIDTH),
            height: rect.height.max(MIN_NOTE_HEIGHT),
        };
    }

    let best_by_area = monitors
        .iter()
        .copied()
        .map(|mon| (mon, intersection_area(rect, mon)))
        .filter(|(_, area)| *area > 0)
        .max_by_key(|(_, area)| *area)
        .map(|(mon, _)| mon);

    let mon = best_by_area.unwrap_or_else(|| {
        monitors
            .iter()
            .copied()
            .min_by_key(|mon| squared_center_distance(rect, *mon))
            .expect("monitors is non-empty")
    });

    let mon_w = mon.width();
    let mon_h = mon.height();
    let width = rect.width.clamp(MIN_NOTE_WIDTH.min(mon_w), mon_w);
    let height = rect.height.clamp(MIN_NOTE_HEIGHT.min(mon_h), mon_h);
    let max_x = mon.right.saturating_sub(width).max(mon.left);
    let max_y = mon.bottom.saturating_sub(height).max(mon.top);
    let x = rect.x.clamp(mon.left, max_x);
    let y = rect.y.clamp(mon.top, max_y);

    NoteRect {
        x,
        y,
        width,
        height,
    }
}

/// Places a starter note near the top-right corner of the primary monitor work area.
pub fn default_starter_rect(primary: MonitorRect, settings: &AppSettings) -> NoteRect {
    let raw = NoteRect {
        x: primary
            .right
            .saturating_sub(settings.default_width)
            .saturating_sub(DEFAULT_SCREEN_MARGIN_DIP),
        y: primary.top.saturating_add(DEFAULT_SCREEN_MARGIN_DIP),
        width: settings.default_width,
        height: settings.default_height,
    };
    clamp_rect_to_monitors(raw, &[primary])
}

/// Offsets a new note diagonally from an anchor note and clamps it to available monitors.
pub fn cascade_new_note_rect(
    anchor: NoteRect,
    monitors: &[MonitorRect],
    settings: &AppSettings,
) -> NoteRect {
    cascade_offset_or_wrap(
        anchor,
        settings.default_width,
        settings.default_height,
        CASCADE_STEP_DIP,
        DEFAULT_SCREEN_MARGIN_DIP,
        monitors,
    )
}

/// Offsets a new note diagonally from `anchor` by `step` pixels. When clamping against the
/// bottom or right edge of the anchor's monitor prevents movement, wraps back to the monitor's
/// top-left corner (inset by `margin`) so repeated creations never pile on the exact same spot.
pub fn cascade_offset_or_wrap(
    anchor: NoteRect,
    width: i32,
    height: i32,
    step: i32,
    margin: i32,
    monitors: &[MonitorRect],
) -> NoteRect {
    let raw = NoteRect {
        x: anchor.x.saturating_add(step),
        y: anchor.y.saturating_add(step),
        width,
        height,
    };
    let clamped = clamp_rect_to_monitors(raw, monitors);
    if !monitors.is_empty() && clamped.x == anchor.x && clamped.y == anchor.y {
        let mon = monitors
            .iter()
            .copied()
            .max_by_key(|m| intersection_area(anchor, *m))
            .unwrap_or(monitors[0]);
        let wrapped = NoteRect {
            x: mon.left.saturating_add(margin),
            y: mon.top.saturating_add(margin),
            width,
            height,
        };
        return clamp_rect_to_monitors(wrapped, &[mon]);
    }
    clamped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{MIN_NOTE_HEIGHT, MIN_NOTE_WIDTH};

    #[test]
    fn clamp_rect_preserves_negative_left_monitor_and_recovers_disconnected_monitor() {
        let left = MonitorRect {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1080,
        };
        let primary = MonitorRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };

        let on_left = NoteRect {
            x: -800,
            y: 100,
            width: 280,
            height: 260,
        };
        assert_eq!(clamp_rect_to_monitors(on_left, &[left, primary]), on_left);

        let recovered = clamp_rect_to_monitors(on_left, &[primary]);
        assert_eq!(
            recovered,
            NoteRect {
                x: 0,
                y: 100,
                width: 280,
                height: 260,
            }
        );

        let small = MonitorRect {
            left: 0,
            top: 0,
            right: 320,
            bottom: 240,
        };
        let huge = NoteRect {
            x: -50,
            y: 500,
            width: 1000,
            height: 900,
        };
        assert_eq!(
            clamp_rect_to_monitors(huge, &[small]),
            NoteRect {
                x: 0,
                y: 0,
                width: 320,
                height: 240,
            }
        );

        let tiny = NoteRect {
            x: -100,
            y: 20,
            width: 10,
            height: 10,
        };
        assert_eq!(
            clamp_rect_to_monitors(tiny, &[]),
            NoteRect {
                x: -100,
                y: 20,
                width: MIN_NOTE_WIDTH,
                height: MIN_NOTE_HEIGHT,
            }
        );
    }

    #[test]
    fn default_starter_and_cascade_rects_stay_inside_work_area() {
        let primary = MonitorRect {
            left: 0,
            top: 0,
            right: 1280,
            bottom: 720,
        };
        let settings = AppSettings::default();

        let starter = default_starter_rect(primary, &settings);
        assert_eq!(
            starter,
            NoteRect {
                x: 1280 - settings.default_width - DEFAULT_SCREEN_MARGIN_DIP,
                y: DEFAULT_SCREEN_MARGIN_DIP,
                width: settings.default_width,
                height: settings.default_height,
            }
        );

        let corner_anchor = NoteRect {
            x: 1280 - settings.default_width,
            y: 720 - settings.default_height,
            width: settings.default_width,
            height: settings.default_height,
        };
        let cascaded = cascade_new_note_rect(corner_anchor, &[primary], &settings);
        assert_eq!(cascaded.width, settings.default_width);
        assert_eq!(cascaded.height, settings.default_height);
        assert!(cascaded.x >= primary.left);
        assert!(cascaded.y >= primary.top);
        assert!(cascaded.x + cascaded.width <= primary.right);
        assert!(cascaded.y + cascaded.height <= primary.bottom);

        let mid_anchor = NoteRect {
            x: 100,
            y: 120,
            width: settings.default_width,
            height: settings.default_height,
        };
        let mid_cascaded = cascade_new_note_rect(mid_anchor, &[primary], &settings);
        assert_eq!(mid_cascaded.x, 100 + CASCADE_STEP_DIP);
        assert_eq!(mid_cascaded.y, 120 + CASCADE_STEP_DIP);
    }

    #[test]
    fn cascade_offset_or_wrap_wraps_to_top_left_when_corner_clamped() {
        let left = MonitorRect {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1080,
        };
        let primary = MonitorRect {
            left: 0,
            top: 0,
            right: 1280,
            bottom: 720,
        };
        let settings = AppSettings::default();

        let corner = NoteRect {
            x: primary.right - settings.default_width,
            y: primary.bottom - settings.default_height,
            width: settings.default_width,
            height: settings.default_height,
        };
        let wrapped = cascade_new_note_rect(corner, &[left, primary], &settings);
        assert_eq!(wrapped.x, DEFAULT_SCREEN_MARGIN_DIP);
        assert_eq!(wrapped.y, DEFAULT_SCREEN_MARGIN_DIP);

        let left_corner = NoteRect {
            x: left.right - settings.default_width,
            y: left.bottom - settings.default_height,
            width: settings.default_width,
            height: settings.default_height,
        };
        let wrapped_left = cascade_new_note_rect(left_corner, &[left, primary], &settings);
        assert_eq!(wrapped_left.x, left.left + DEFAULT_SCREEN_MARGIN_DIP);
        assert_eq!(wrapped_left.y, left.top + DEFAULT_SCREEN_MARGIN_DIP);
    }
}
