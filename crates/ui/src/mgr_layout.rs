#![allow(dead_code)] // Temporary until Task C wires mgr_win.rs.

use rinotes_core::model::{Note, NoteId, Visibility};
use rinotes_core::store::derive_title;

use crate::theme::THEME_IDS;

pub const HEADER_HEIGHT_DIP: f32 = 56.0;
pub const FILTER_HEIGHT_DIP: f32 = 40.0;
pub const QUICK_BAR_HEIGHT_DIP: f32 = 60.0;
pub const OUTER_PAD_DIP: f32 = 16.0;
pub const GRID_GUTTER_DIP: f32 = 12.0;
pub const CARD_MIN_HEIGHT_DIP: f32 = 108.0;
pub const CARD_MAX_HEIGHT_DIP: f32 = 208.0;
pub const CARD_RADIUS_DIP: f32 = 12.0;
pub const CARD_ACTION_SIZE_DIP: f32 = 26.0;
pub const SCROLLBAR_WIDTH_DIP: f32 = 6.0;
pub const SCROLLBAR_MIN_THUMB_DIP: f32 = 32.0;
pub const SETTINGS_MAX_WIDTH_DIP: f32 = 560.0;
pub const COMPACT_FILTER_BREAKPOINT_W: f32 = 520.0;
const SETTINGS_CARD_GAP_DIP: f32 = 10.0;
pub const TITLE_MAX_CHARS: usize = 48;
pub const PREVIEW_MAX_CHARS: usize = 180;
pub const PREVIEW_MAX_LINES: usize = 4;

const HEADER_BTN_SIZE: f32 = 34.0;
const SEARCH_PILL_HEIGHT: f32 = 38.0;
const SEARCH_PILL_MAX_W: f32 = 440.0;
const FILTER_CHIP_HEIGHT: f32 = 26.0;
const QUICK_PILL_HEIGHT: f32 = 42.0;
const QUICK_PILL_MAX_W: f32 = 580.0;
const TOGGLE_W: f32 = 46.0;
const TOGGLE_H: f32 = 26.0;
const STEPPER_BTN_SIZE: f32 = 30.0;
const STEPPER_VAL_W: f32 = 68.0;
const SWATCH_SIZE: f32 = 30.0;

/// Logical DIP rectangle with half-open `[left, right) x [top, bottom)` containment semantics.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectF {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl RectF {
    pub const fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub fn from_xywh(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self {
            left: x,
            top: y,
            right: x + w.max(0.0),
            bottom: y + h.max(0.0),
        }
    }

    pub fn width(&self) -> f32 {
        (self.right - self.left).max(0.0)
    }

    pub fn height(&self) -> f32 {
        (self.bottom - self.top).max(0.0)
    }

    pub fn center_x(&self) -> f32 {
        (self.left + self.right) * 0.5
    }

    pub fn center_y(&self) -> f32 {
        (self.top + self.bottom) * 0.5
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }

    pub fn inset(&self, dx: f32, dy: f32) -> Self {
        let mid_x = self.center_x();
        let mid_y = self.center_y();
        let left = (self.left + dx).min(mid_x);
        let right = (self.right - dx).max(mid_x);
        let top = (self.top + dy).min(mid_y);
        let bottom = (self.bottom - dy).max(mid_y);
        Self {
            left,
            top,
            right,
            bottom,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManagerTab {
    Notes,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutMode {
    Grid,
    List,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisibilityFilter {
    All,
    Expanded,
    RolledUp,
    Hidden,
}

impl VisibilityFilter {
    pub const ALL: [Self; 4] = [Self::All, Self::Expanded, Self::RolledUp, Self::Hidden];

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "Tất cả",
            Self::Expanded => "Đang mở",
            Self::RolledUp => "Cuộn gọn",
            Self::Hidden => "Đang ẩn",
        }
    }

    pub const fn compact_label(self) -> &'static str {
        match self {
            Self::All => "Tất cả",
            Self::Expanded => "Mở",
            Self::RolledUp => "Cuộn",
            Self::Hidden => "Ẩn",
        }
    }

    pub const fn matches(self, visibility: Visibility) -> bool {
        match self {
            Self::All => true,
            Self::Expanded => matches!(visibility, Visibility::Expanded),
            Self::RolledUp => matches!(visibility, Visibility::RolledUp),
            Self::Hidden => matches!(visibility, Visibility::Hidden),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CardItemLayout {
    pub note_id: NoteId,
    pub rect: RectF,
    pub title: String,
    pub preview: String,
    pub is_empty_note: bool,
    pub visibility: Visibility,
    pub theme: String,
    pub status_pill_rect: RectF,
    pub color_btn: RectF,
    pub toggle_vis_btn: RectF,
    pub delete_btn: RectF,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NotesViewLayout {
    pub width: f32,
    pub height: f32,
    pub header_rect: RectF,
    pub brand_rect: RectF,
    pub search_pill_rect: RectF,
    pub search_edit_rect: RectF,
    pub search_clear_btn: Option<RectF>,
    pub layout_toggle_btn: RectF,
    pub settings_btn: RectF,
    pub filter_strip_rect: RectF,
    pub compact_filters: bool,
    pub filter_chips: [(VisibilityFilter, RectF, usize); 4],
    pub show_all_btn: RectF,
    pub hide_all_btn: RectF,
    pub viewport_rect: RectF,
    pub content_height: f32,
    pub max_scroll: f32,
    pub scroll_y: f32,
    pub scrollbar_track: Option<RectF>,
    pub scrollbar_thumb: Option<RectF>,
    pub cards: Vec<CardItemLayout>,
    pub quick_bar_rect: RectF,
    pub quick_pill_rect: RectF,
    pub quick_edit_rect: RectF,
    pub new_note_cta_btn: RectF,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SettingsViewLayout {
    pub width: f32,
    pub height: f32,
    pub header_rect: RectF,
    pub back_btn: RectF,
    pub saved_badge_rect: RectF,
    pub viewport_rect: RectF,
    pub size_card_rect: RectF,
    pub width_minus_btn: RectF,
    pub width_value_rect: RectF,
    pub width_plus_btn: RectF,
    pub height_minus_btn: RectF,
    pub height_value_rect: RectF,
    pub height_plus_btn: RectF,
    pub theme_card_rect: RectF,
    pub theme_swatches: [(String, RectF); 5],
    pub behavior_card_rect: RectF,
    pub always_on_top_toggle_rect: RectF,
    pub storage_card_rect: RectF,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManagerHit {
    None,
    SearchPill,
    SearchClear,
    LayoutToggle,
    OpenSettings,
    BackToNotes,
    FilterChip(VisibilityFilter),
    ShowAll,
    HideAll,
    QuickPill,
    QuickNewNote,
    ScrollbarTrack,
    ScrollbarThumb,
    CardBody(NoteId),
    CardColor(NoteId),
    CardToggleVisibility(NoteId),
    CardDelete(NoteId),
    SettingWidthMinus,
    SettingWidthPlus,
    SettingHeightMinus,
    SettingHeightPlus,
    SettingTheme(String),
    SettingToggleAlwaysOnTop,
}

/// Returns the filter chip display label for full or compact narrow-window mode.
pub const fn filter_chip_label(filter: VisibilityFilter, compact: bool) -> &'static str {
    if compact {
        filter.compact_label()
    } else {
        filter.label()
    }
}

/// Counts `[All, Expanded, RolledUp, Hidden]` notes from `notes`.
pub fn filter_counts(notes: &[Note]) -> [usize; 4] {
    let mut expanded = 0usize;
    let mut rolled_up = 0usize;
    let mut hidden = 0usize;
    for note in notes {
        match note.visibility {
            Visibility::Expanded => expanded += 1,
            Visibility::RolledUp => rolled_up += 1,
            Visibility::Hidden => hidden += 1,
        }
    }
    [notes.len(), expanded, rolled_up, hidden]
}

/// Extracts Vietnamese-safe title and multi-line preview text from raw note content.
pub(crate) fn extract_title_and_preview(content: &str) -> (String, String, bool) {
    let mut non_empty = content.lines().map(str::trim).filter(|l| !l.is_empty());
    if non_empty.next().is_none() {
        return (String::new(), String::new(), true);
    }

    let title = derive_title(content, TITLE_MAX_CHARS);
    let mut preview_lines: Vec<String> = Vec::new();
    let mut used_chars = 0usize;
    let mut truncated = false;

    for line in non_empty {
        if preview_lines.len() >= PREVIEW_MAX_LINES {
            truncated = true;
            break;
        }
        let sep_cost = usize::from(!preview_lines.is_empty());
        let remaining = PREVIEW_MAX_CHARS.saturating_sub(used_chars + sep_cost);
        if remaining == 0 {
            truncated = true;
            break;
        }
        let line_chars = line.chars().count();
        if line_chars > remaining {
            let sliced: String = line.chars().take(remaining).collect();
            preview_lines.push(sliced);
            truncated = true;
            break;
        }
        used_chars += sep_cost + line_chars;
        preview_lines.push(line.to_string());
    }

    let mut preview = preview_lines.join("\n");
    if truncated && !preview.is_empty() {
        preview.push('…');
    }
    (title, preview, false)
}

fn estimate_card_height(title: &str, preview: &str, is_empty: bool, card_width: f32) -> f32 {
    if is_empty {
        return CARD_MIN_HEIGHT_DIP;
    }

    let inner_w = (card_width - 28.0).max(80.0);
    let title_cpl = (inner_w / 7.2).max(10.0);
    let title_lines = (title.chars().count() as f32 / title_cpl).ceil().clamp(1.0, 2.0);
    let extra_title_h = (title_lines - 1.0) * 18.0;

    let preview_h = if preview.is_empty() {
        0.0
    } else {
        let body_cpl = (inner_w / 6.3).max(12.0);
        let est_lines: f32 = preview
            .lines()
            .map(|line| (line.chars().count() as f32 / body_cpl).ceil().max(1.0))
            .sum();
        est_lines.min(4.5) * 17.5 + 4.0
    };

    (CARD_MIN_HEIGHT_DIP + extra_title_h + preview_h).clamp(CARD_MIN_HEIGHT_DIP, CARD_MAX_HEIGHT_DIP)
}

struct CardContent<'a> {
    note: &'a Note,
    title: String,
    preview: String,
    is_empty_note: bool,
}

fn place_masonry(
    items: &[CardContent<'_>],
    avail_w: f32,
    layout_mode: LayoutMode,
) -> (Vec<(RectF, usize)>, f32) {
    if items.is_empty() {
        return (Vec::new(), 0.0);
    }

    let cols: usize = match layout_mode {
        LayoutMode::List => 1,
        LayoutMode::Grid => {
            if avail_w >= 760.0 {
                3
            } else if avail_w >= 360.0 {
                2
            } else {
                1
            }
        }
    };

    let total_gutters = GRID_GUTTER_DIP * (cols.saturating_sub(1) as f32);
    let col_w = ((avail_w - total_gutters) / cols as f32).max(100.0);
    let mut col_heights = vec![0.0_f32; cols];
    let mut placements = Vec::with_capacity(items.len());
    let top_pad = 12.0_f32;

    for (idx, item) in items.iter().enumerate() {
        let col = col_heights
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
            .map(|(i, _)| i)
            .unwrap_or(0);
        let x = OUTER_PAD_DIP + col as f32 * (col_w + GRID_GUTTER_DIP);
        let doc_y = top_pad + col_heights[col];
        let h = estimate_card_height(&item.title, &item.preview, item.is_empty_note, col_w);
        col_heights[col] += h + GRID_GUTTER_DIP;
        placements.push((RectF::from_xywh(x, doc_y, col_w, h), idx));
    }

    let tallest = col_heights
        .into_iter()
        .fold(0.0_f32, f32::max);
    let content_height = top_pad + (tallest - GRID_GUTTER_DIP).max(0.0) + 16.0;
    (placements, content_height)
}

pub fn compute_notes_view(
    width: f32,
    height: f32,
    notes: &[Note],
    filter: VisibilityFilter,
    layout_mode: LayoutMode,
    has_search_text: bool,
    scroll_y: f32,
) -> NotesViewLayout {
    let w = width.max(0.0);
    let h = height.max(0.0);

    // Header bar (56 DIP).
    let header_rect = RectF::from_xywh(0.0, 0.0, w, HEADER_HEIGHT_DIP);
    let brand_w = if w < 380.0 { 32.0 } else { 98.0 };
    let brand_rect = RectF::from_xywh(OUTER_PAD_DIP, 12.0, brand_w, 32.0);

    let btn_y = (HEADER_HEIGHT_DIP - HEADER_BTN_SIZE) * 0.5;
    let settings_btn = RectF::from_xywh(
        (w - OUTER_PAD_DIP - HEADER_BTN_SIZE).max(0.0),
        btn_y,
        HEADER_BTN_SIZE,
        HEADER_BTN_SIZE,
    );
    let layout_toggle_btn = RectF::from_xywh(
        (settings_btn.left - 6.0 - HEADER_BTN_SIZE).max(0.0),
        btn_y,
        HEADER_BTN_SIZE,
        HEADER_BTN_SIZE,
    );

    let search_left_limit = brand_rect.right + 12.0;
    let search_right_limit = (layout_toggle_btn.left - 12.0).max(search_left_limit);
    let search_avail = (search_right_limit - search_left_limit).max(0.0);
    let search_w = search_avail.min(SEARCH_PILL_MAX_W);
    let search_x = search_left_limit + (search_avail - search_w) * 0.5;
    let search_y = (HEADER_HEIGHT_DIP - SEARCH_PILL_HEIGHT) * 0.5;
    let search_pill_rect = RectF::from_xywh(search_x, search_y, search_w, SEARCH_PILL_HEIGHT);

    let search_clear_btn = if has_search_text && search_pill_rect.width() >= 90.0 {
        let size = 24.0;
        Some(RectF::from_xywh(
            search_pill_rect.right - 6.0 - size,
            search_pill_rect.center_y() - size * 0.5,
            size,
            size,
        ))
    } else {
        None
    };

    let edit_left = (search_pill_rect.left + 34.0).min(search_pill_rect.right);
    let edit_right = match search_clear_btn {
        Some(clear) => (clear.left - 4.0).max(edit_left),
        None => (search_pill_rect.right - 12.0).max(edit_left),
    };
    let search_edit_rect = RectF::new(
        edit_left,
        search_pill_rect.top + 8.0,
        edit_right,
        (search_pill_rect.bottom - 8.0).max(search_pill_rect.top + 8.0),
    );

    // Filter strip (40 DIP).
    let filter_strip_rect = RectF::from_xywh(0.0, HEADER_HEIGHT_DIP, w, FILTER_HEIGHT_DIP);
    let compact_filters = w < COMPACT_FILTER_BREAKPOINT_W;
    let counts = filter_counts(notes);
    let chip_y = HEADER_HEIGHT_DIP + (FILTER_HEIGHT_DIP - FILTER_CHIP_HEIGHT) * 0.5;

    let (hide_all_w, show_all_w, btn_gap, chip_gap, chip_pad, min_chip_w) = if compact_filters {
        (FILTER_CHIP_HEIGHT, FILTER_CHIP_HEIGHT, 4.0_f32, 4.0_f32, 18.0_f32, 40.0_f32)
    } else {
        (56.0_f32, 60.0_f32, 6.0_f32, 6.0_f32, 24.0_f32, 56.0_f32)
    };
    let hide_all_btn = RectF::from_xywh(
        (w - OUTER_PAD_DIP - hide_all_w).max(0.0),
        chip_y,
        hide_all_w,
        FILTER_CHIP_HEIGHT,
    );
    let show_all_btn = RectF::from_xywh(
        (hide_all_btn.left - btn_gap - show_all_w).max(0.0),
        chip_y,
        show_all_w,
        FILTER_CHIP_HEIGHT,
    );

    let mut chip_x = OUTER_PAD_DIP;
    let chip_max_right = (show_all_btn.left - 8.0).max(OUTER_PAD_DIP);
    let mut filter_chips = [
        (VisibilityFilter::All, RectF::new(0.0, 0.0, 0.0, 0.0), 0),
        (VisibilityFilter::Expanded, RectF::new(0.0, 0.0, 0.0, 0.0), 0),
        (VisibilityFilter::RolledUp, RectF::new(0.0, 0.0, 0.0, 0.0), 0),
        (VisibilityFilter::Hidden, RectF::new(0.0, 0.0, 0.0, 0.0), 0),
    ];
    for (i, &vis_filter) in VisibilityFilter::ALL.iter().enumerate() {
        let count = counts[i];
        let digits = count.to_string().len() as f32;
        let label_chars = filter_chip_label(vis_filter, compact_filters).chars().count() as f32;
        let ideal_w = (label_chars * 6.4 + digits * 6.8 + chip_pad).max(min_chip_w);
        let right = (chip_x + ideal_w).min(chip_max_right);
        let rect = if right > chip_x {
            RectF::new(chip_x, chip_y, right, chip_y + FILTER_CHIP_HEIGHT)
        } else {
            RectF::new(chip_x, chip_y, chip_x, chip_y)
        };
        filter_chips[i] = (vis_filter, rect, count);
        chip_x = right + chip_gap;
    }

    // Scrollable viewport between filter strip and bottom quick bar.
    let viewport_top = HEADER_HEIGHT_DIP + FILTER_HEIGHT_DIP;
    let viewport_bottom = (h - QUICK_BAR_HEIGHT_DIP).max(viewport_top);
    let viewport_rect = RectF::new(0.0, viewport_top, w, viewport_bottom);

    let filtered_items: Vec<CardContent<'_>> = notes
        .iter()
        .filter(|note| filter.matches(note.visibility))
        .map(|note| {
            let (title, preview, is_empty_note) = extract_title_and_preview(&note.content);
            CardContent {
                note,
                title,
                preview,
                is_empty_note,
            }
        })
        .collect();

    // First pass checks whether scrolling is needed so the scrollbar never overlaps card buttons.
    let full_avail_w = (w - OUTER_PAD_DIP * 2.0).max(100.0);
    let (mut placements, mut content_height) =
        place_masonry(&filtered_items, full_avail_w, layout_mode);
    let needs_scrollbar = content_height > viewport_rect.height() + 0.5 && viewport_rect.height() > 20.0;
    if needs_scrollbar {
        let sb_avail_w = (full_avail_w - SCROLLBAR_WIDTH_DIP - 6.0).max(100.0);
        let recomputed = place_masonry(&filtered_items, sb_avail_w, layout_mode);
        placements = recomputed.0;
        content_height = recomputed.1;
    }

    let max_scroll = (content_height - viewport_rect.height()).max(0.0);
    let safe_scroll = if scroll_y.is_finite() { scroll_y } else { 0.0 };
    let clamped_scroll = safe_scroll.clamp(0.0, max_scroll);

    let (scrollbar_track, scrollbar_thumb) = if max_scroll > 0.5 && viewport_rect.height() > 20.0 {
        let track = RectF::new(
            (w - 10.0).max(0.0),
            viewport_top + 6.0,
            (w - 4.0).max(0.0),
            viewport_bottom - 6.0,
        );
        let track_h = track.height();
        let thumb_h = ((viewport_rect.height() / content_height.max(1.0)) * track_h)
            .clamp(SCROLLBAR_MIN_THUMB_DIP.min(track_h), track_h);
        let thumb_top = track.top + (clamped_scroll / max_scroll) * (track_h - thumb_h);
        let thumb = RectF::from_xywh(track.left, thumb_top, track.width(), thumb_h);
        (Some(track), Some(thumb))
    } else {
        (None, None)
    };

    let mut cards = Vec::with_capacity(placements.len());
    for (doc_rect, idx) in placements {
        let item = &filtered_items[idx];
        let rect = RectF::from_xywh(
            doc_rect.left,
            viewport_top + doc_rect.top - clamped_scroll,
            doc_rect.width(),
            doc_rect.height(),
        );

        let btn_y = rect.bottom - 8.0 - CARD_ACTION_SIZE_DIP;
        let delete_btn = RectF::from_xywh(
            rect.right - 8.0 - CARD_ACTION_SIZE_DIP,
            btn_y,
            CARD_ACTION_SIZE_DIP,
            CARD_ACTION_SIZE_DIP,
        );
        let toggle_vis_btn = RectF::from_xywh(
            delete_btn.left - 2.0 - CARD_ACTION_SIZE_DIP,
            btn_y,
            CARD_ACTION_SIZE_DIP,
            CARD_ACTION_SIZE_DIP,
        );
        let color_btn = RectF::from_xywh(
            toggle_vis_btn.left - 2.0 - CARD_ACTION_SIZE_DIP,
            btn_y,
            CARD_ACTION_SIZE_DIP,
            CARD_ACTION_SIZE_DIP,
        );

        let pill_left = rect.left + 10.0;
        let pill_right = (pill_left + 74.0).min((color_btn.left - 6.0).max(pill_left));
        let status_pill_rect = RectF::new(pill_left, rect.bottom - 30.0, pill_right, rect.bottom - 8.0);

        cards.push(CardItemLayout {
            note_id: item.note.id.clone(),
            rect,
            title: item.title.clone(),
            preview: item.preview.clone(),
            is_empty_note: item.is_empty_note,
            visibility: item.note.visibility,
            theme: item.note.style.theme.clone(),
            status_pill_rect,
            color_btn,
            toggle_vis_btn,
            delete_btn,
        });
    }

    // Bottom Quick-Note Bar (60 DIP).
    let quick_bar_rect = RectF::from_xywh(0.0, viewport_bottom, w, (h - viewport_bottom).max(0.0));
    let quick_avail_w = (w - OUTER_PAD_DIP * 2.0).max(0.0);
    let quick_w = quick_avail_w.min(QUICK_PILL_MAX_W);
    let quick_x = (w - quick_w) * 0.5;
    let quick_y = viewport_bottom + (QUICK_BAR_HEIGHT_DIP - QUICK_PILL_HEIGHT) * 0.5;
    let quick_pill_rect = RectF::from_xywh(quick_x, quick_y, quick_w, QUICK_PILL_HEIGHT);

    let cta_w = 72.0_f32;
    let cta_h = 30.0_f32;
    let new_note_cta_btn = RectF::from_xywh(
        (quick_pill_rect.right - 6.0 - cta_w).max(quick_pill_rect.left),
        quick_pill_rect.center_y() - cta_h * 0.5,
        cta_w.min(quick_pill_rect.width()),
        cta_h,
    );

    let quick_edit_left = (quick_pill_rect.left + 14.0).min(quick_pill_rect.right);
    let quick_edit_right = (new_note_cta_btn.left - 8.0).max(quick_edit_left);
    let quick_edit_rect = RectF::new(
        quick_edit_left,
        quick_pill_rect.top + 9.0,
        quick_edit_right,
        (quick_pill_rect.bottom - 9.0).max(quick_pill_rect.top + 9.0),
    );

    NotesViewLayout {
        width: w,
        height: h,
        header_rect,
        brand_rect,
        search_pill_rect,
        search_edit_rect,
        search_clear_btn,
        layout_toggle_btn,
        settings_btn,
        filter_strip_rect,
        compact_filters,
        filter_chips,
        show_all_btn,
        hide_all_btn,
        viewport_rect,
        content_height,
        max_scroll,
        scroll_y: clamped_scroll,
        scrollbar_track,
        scrollbar_thumb,
        cards,
        quick_bar_rect,
        quick_pill_rect,
        quick_edit_rect,
        new_note_cta_btn,
    }
}

pub fn compute_settings_view(width: f32, height: f32) -> SettingsViewLayout {
    let w = width.max(0.0);
    let h = height.max(0.0);

    let header_rect = RectF::from_xywh(0.0, 0.0, w, HEADER_HEIGHT_DIP);
    let back_btn = RectF::from_xywh(OUTER_PAD_DIP, 12.0, 108.0, 32.0);
    let saved_w = 88.0_f32;
    let saved_badge_rect = RectF::from_xywh((w - OUTER_PAD_DIP - saved_w).max(0.0), 14.0, saved_w, 28.0);
    let viewport_rect = RectF::new(0.0, HEADER_HEIGHT_DIP, w, h.max(HEADER_HEIGHT_DIP));

    let col_w = (w - OUTER_PAD_DIP * 2.0).clamp(200.0, SETTINGS_MAX_WIDTH_DIP);
    let col_x = ((w - col_w) * 0.5).max(0.0);
    let mut y = HEADER_HEIGHT_DIP + 12.0;

    // Card 1: default dimensions (compact so all 4 cards fit inside 400x500 DIP).
    let size_card_rect = RectF::from_xywh(col_x, y, col_w, 112.0);
    let stepper_total_w = STEPPER_BTN_SIZE * 2.0 + STEPPER_VAL_W + 8.0;
    let stepper_left = (size_card_rect.right - 18.0 - stepper_total_w).max(size_card_rect.left + 12.0);

    let row1_y = size_card_rect.top + 36.0;
    let width_minus_btn = RectF::from_xywh(stepper_left, row1_y, STEPPER_BTN_SIZE, STEPPER_BTN_SIZE);
    let width_value_rect = RectF::from_xywh(
        width_minus_btn.right + 4.0,
        row1_y,
        STEPPER_VAL_W,
        STEPPER_BTN_SIZE,
    );
    let width_plus_btn = RectF::from_xywh(
        width_value_rect.right + 4.0,
        row1_y,
        STEPPER_BTN_SIZE,
        STEPPER_BTN_SIZE,
    );

    let row2_y = size_card_rect.top + 72.0;
    let height_minus_btn = RectF::from_xywh(stepper_left, row2_y, STEPPER_BTN_SIZE, STEPPER_BTN_SIZE);
    let height_value_rect = RectF::from_xywh(
        height_minus_btn.right + 4.0,
        row2_y,
        STEPPER_VAL_W,
        STEPPER_BTN_SIZE,
    );
    let height_plus_btn = RectF::from_xywh(
        height_value_rect.right + 4.0,
        row2_y,
        STEPPER_BTN_SIZE,
        STEPPER_BTN_SIZE,
    );

    y = size_card_rect.bottom + SETTINGS_CARD_GAP_DIP;

    // Card 2: default theme swatches.
    let theme_card_rect = RectF::from_xywh(col_x, y, col_w, 84.0);
    let swatch_gap = 12.0_f32;
    let swatch_x0 = theme_card_rect.left + 18.0;
    let swatch_y = theme_card_rect.top + 40.0;
    let theme_swatches: [(String, RectF); 5] = std::array::from_fn(|i| {
        let sx = swatch_x0 + i as f32 * (SWATCH_SIZE + swatch_gap);
        (
            THEME_IDS[i].to_string(),
            RectF::from_xywh(sx, swatch_y, SWATCH_SIZE, SWATCH_SIZE),
        )
    });

    y = theme_card_rect.bottom + SETTINGS_CARD_GAP_DIP;

    // Card 3: display behavior.
    let behavior_card_rect = RectF::from_xywh(col_x, y, col_w, 68.0);
    let always_on_top_toggle_rect = RectF::from_xywh(
        (behavior_card_rect.right - 18.0 - TOGGLE_W).max(behavior_card_rect.left + 12.0),
        behavior_card_rect.top + 33.0,
        TOGGLE_W,
        TOGGLE_H,
    );

    y = behavior_card_rect.bottom + SETTINGS_CARD_GAP_DIP;

    // Card 4: storage & roadmap.
    let storage_card_rect = RectF::from_xywh(col_x, y, col_w, 102.0);

    SettingsViewLayout {
        width: w,
        height: h,
        header_rect,
        back_btn,
        saved_badge_rect,
        viewport_rect,
        size_card_rect,
        width_minus_btn,
        width_value_rect,
        width_plus_btn,
        height_minus_btn,
        height_value_rect,
        height_plus_btn,
        theme_card_rect,
        theme_swatches,
        behavior_card_rect,
        always_on_top_toggle_rect,
        storage_card_rect,
    }
}

pub fn hit_test_notes(layout: &NotesViewLayout, x: f32, y: f32) -> ManagerHit {
    if let Some(clear) = layout.search_clear_btn
        && clear.contains(x, y)
    {
        return ManagerHit::SearchClear;
    }
    if layout.search_pill_rect.contains(x, y) {
        return ManagerHit::SearchPill;
    }
    if layout.layout_toggle_btn.contains(x, y) {
        return ManagerHit::LayoutToggle;
    }
    if layout.settings_btn.contains(x, y) {
        return ManagerHit::OpenSettings;
    }

    for (filter, rect, _) in &layout.filter_chips {
        if rect.contains(x, y) {
            return ManagerHit::FilterChip(*filter);
        }
    }
    if layout.show_all_btn.contains(x, y) {
        return ManagerHit::ShowAll;
    }
    if layout.hide_all_btn.contains(x, y) {
        return ManagerHit::HideAll;
    }

    if layout.new_note_cta_btn.contains(x, y) {
        return ManagerHit::QuickNewNote;
    }
    if layout.quick_pill_rect.contains(x, y) {
        return ManagerHit::QuickPill;
    }

    if let Some(thumb) = layout.scrollbar_thumb
        && thumb.contains(x, y)
    {
        return ManagerHit::ScrollbarThumb;
    }
    if let Some(track) = layout.scrollbar_track
        && track.contains(x, y)
    {
        return ManagerHit::ScrollbarTrack;
    }

    if layout.viewport_rect.contains(x, y) {
        for card in layout.cards.iter().rev() {
            if !card.rect.contains(x, y) {
                continue;
            }
            if card.color_btn.contains(x, y) {
                return ManagerHit::CardColor(card.note_id.clone());
            }
            if card.toggle_vis_btn.contains(x, y) {
                return ManagerHit::CardToggleVisibility(card.note_id.clone());
            }
            if card.delete_btn.contains(x, y) {
                return ManagerHit::CardDelete(card.note_id.clone());
            }
            return ManagerHit::CardBody(card.note_id.clone());
        }
    }

    ManagerHit::None
}

pub fn hit_test_settings(layout: &SettingsViewLayout, x: f32, y: f32) -> ManagerHit {
    if layout.back_btn.contains(x, y) {
        return ManagerHit::BackToNotes;
    }
    if layout.width_minus_btn.contains(x, y) {
        return ManagerHit::SettingWidthMinus;
    }
    if layout.width_plus_btn.contains(x, y) {
        return ManagerHit::SettingWidthPlus;
    }
    if layout.height_minus_btn.contains(x, y) {
        return ManagerHit::SettingHeightMinus;
    }
    if layout.height_plus_btn.contains(x, y) {
        return ManagerHit::SettingHeightPlus;
    }
    for (theme_id, rect) in &layout.theme_swatches {
        if rect.contains(x, y) {
            return ManagerHit::SettingTheme(theme_id.clone());
        }
    }
    if layout.always_on_top_toggle_rect.contains(x, y) {
        return ManagerHit::SettingToggleAlwaysOnTop;
    }
    ManagerHit::None
}

#[cfg(test)]
mod tests {
    use rinotes_core::model::{NoteKind, NoteRect, NoteStyle};

    use super::*;

    fn make_note(id: &str, content: &str, visibility: Visibility, theme: &str) -> Note {
        Note {
            id: id.to_string(),
            content: content.to_string(),
            created_at: 1,
            updated_at: 1,
            rect: NoteRect {
                x: 0,
                y: 0,
                width: 280,
                height: 260,
            },
            visibility,
            was_rolled_up: matches!(visibility, Visibility::RolledUp),
            always_on_top: true,
            style: NoteStyle {
                theme: theme.to_string(),
                ..NoteStyle::default()
            },
            kind: NoteKind::PlainText,
            checklist: Vec::new(),
        }
    }

    #[test]
    fn masonry_grid_balances_two_columns_and_switches_to_list_mode() {
        let notes = vec![
            make_note("n1", "Short", Visibility::Expanded, "pastel_yellow"),
            make_note(
                "n2",
                "Long\nLine one with lots of text here to increase card height\nLine two more text\nLine three more text\nLine four extra text",
                Visibility::Expanded,
                "pastel_blue",
            ),
            make_note("n3", "Third card", Visibility::Expanded, "pastel_mint"),
            make_note("n4", "Fourth card", Visibility::Expanded, "pastel_pink"),
        ];

        // 2-column masonry at 520 DIP.
        let grid2 = compute_notes_view(520.0, 600.0, &notes, VisibilityFilter::All, LayoutMode::Grid, false, 0.0);
        assert_eq!(grid2.cards.len(), 4);
        assert!(grid2.cards[0].rect.left < grid2.cards[1].rect.left, "n2 goes in col 1");
        assert!(
            (grid2.cards[2].rect.left - grid2.cards[0].rect.left).abs() < 0.01,
            "n3 must be placed into the shorter col 0"
        );
        assert!(
            (grid2.cards[3].rect.left - grid2.cards[1].rect.left).abs() < 0.01,
            "n4 moves back to col 1 once n1+n3 exceeds max-height n2"
        );
        assert!((grid2.cards[2].rect.top - (grid2.cards[0].rect.bottom + GRID_GUTTER_DIP)).abs() < 0.01);
        assert!((grid2.cards[3].rect.top - (grid2.cards[1].rect.bottom + GRID_GUTTER_DIP)).abs() < 0.01);

        // 3-column masonry at >= 760 DIP avail width (820 - 32 = 788).
        let grid3 = compute_notes_view(820.0, 600.0, &notes, VisibilityFilter::All, LayoutMode::Grid, false, 0.0);
        assert_eq!(grid3.cards.len(), 4);
        let distinct_xs = [
            grid3.cards[0].rect.left,
            grid3.cards[1].rect.left,
            grid3.cards[2].rect.left,
        ];
        assert!(distinct_xs[0] < distinct_xs[1] && distinct_xs[1] < distinct_xs[2]);
        assert!((grid3.cards[3].rect.left - grid3.cards[0].rect.left).abs() < 0.01);

        // List mode forces 1 full-width column.
        let list = compute_notes_view(820.0, 600.0, &notes, VisibilityFilter::All, LayoutMode::List, false, 0.0);
        assert_eq!(list.cards.len(), 4);
        for pair in list.cards.windows(2) {
            assert!((pair[0].rect.left - pair[1].rect.left).abs() < 0.01);
            assert!((pair[0].rect.width() - pair[1].rect.width()).abs() < 0.01);
            assert!(pair[1].rect.top > pair[0].rect.bottom);
        }
    }

    #[test]
    fn filter_counts_and_visibility_filtering_work_accurately() {
        let notes = vec![
            make_note("e1", "Exp 1", Visibility::Expanded, "pastel_yellow"),
            make_note("e2", "Exp 2", Visibility::Expanded, "pastel_blue"),
            make_note("r1", "Rolled", Visibility::RolledUp, "pastel_mint"),
            make_note("h1", "Hidden", Visibility::Hidden, "pastel_pink"),
        ];

        assert_eq!(filter_counts(&notes), [4, 2, 1, 1]);

        let rolled = compute_notes_view(
            560.0,
            600.0,
            &notes,
            VisibilityFilter::RolledUp,
            LayoutMode::Grid,
            true,
            0.0,
        );
        assert_eq!(rolled.cards.len(), 1);
        assert_eq!(rolled.cards[0].note_id, "r1");
        assert_eq!(rolled.filter_chips[0].2, 4);
        assert_eq!(rolled.filter_chips[1].2, 2);
        assert_eq!(rolled.filter_chips[2].2, 1);
        assert_eq!(rolled.filter_chips[3].2, 1);
        assert!(rolled.search_clear_btn.is_some());

        let hidden = compute_notes_view(
            560.0,
            600.0,
            &notes,
            VisibilityFilter::Hidden,
            LayoutMode::Grid,
            false,
            0.0,
        );
        assert_eq!(hidden.cards.len(), 1);
        assert_eq!(hidden.cards[0].note_id, "h1");
        assert!(hidden.search_clear_btn.is_none());
    }

    #[test]
    fn scroll_clamping_and_card_hit_testing_prioritize_footer_buttons_over_card_body() {
        let notes: Vec<Note> = (0..12)
            .map(|i| {
                make_note(
                    &format!("n{i}"),
                    &format!("Note {i}\nBody line one\nBody line two"),
                    Visibility::Expanded,
                    "pastel_yellow",
                )
            })
            .collect();

        let layout = compute_notes_view(
            520.0,
            400.0,
            &notes,
            VisibilityFilter::All,
            LayoutMode::Grid,
            true,
            9999.0,
        );
        assert!(layout.max_scroll > 0.0);
        assert!((layout.scroll_y - layout.max_scroll).abs() < 0.001);
        assert!(layout.scrollbar_track.is_some());
        assert!(layout.scrollbar_thumb.is_some());

        // Scrolled-off top card sits above viewport_rect and must NOT intercept header/filter hits.
        let top_card = &layout.cards[0];
        assert!(top_card.rect.top < layout.viewport_rect.top);
        assert_eq!(
            hit_test_notes(&layout, layout.search_pill_rect.center_x(), layout.search_pill_rect.center_y()),
            ManagerHit::SearchPill
        );
        let clear = layout.search_clear_btn.expect("clear btn present");
        assert_eq!(hit_test_notes(&layout, clear.center_x(), clear.center_y()), ManagerHit::SearchClear);
        assert_eq!(
            hit_test_notes(&layout, layout.new_note_cta_btn.center_x(), layout.new_note_cta_btn.center_y()),
            ManagerHit::QuickNewNote
        );
        assert_eq!(
            hit_test_notes(&layout, layout.quick_edit_rect.center_x(), layout.quick_edit_rect.center_y()),
            ManagerHit::QuickPill
        );

        // Visible card near bottom: footer buttons take precedence over CardBody.
        let visible_card = layout
            .cards
            .iter()
            .find(|c| {
                c.rect.top >= layout.viewport_rect.top && c.rect.bottom <= layout.viewport_rect.bottom
            })
            .expect("at least one fully visible card");
        assert_eq!(
            hit_test_notes(&layout, visible_card.color_btn.center_x(), visible_card.color_btn.center_y()),
            ManagerHit::CardColor(visible_card.note_id.clone())
        );
        assert_eq!(
            hit_test_notes(&layout, visible_card.toggle_vis_btn.center_x(), visible_card.toggle_vis_btn.center_y()),
            ManagerHit::CardToggleVisibility(visible_card.note_id.clone())
        );
        assert_eq!(
            hit_test_notes(&layout, visible_card.delete_btn.center_x(), visible_card.delete_btn.center_y()),
            ManagerHit::CardDelete(visible_card.note_id.clone())
        );
        assert_eq!(
            hit_test_notes(&layout, visible_card.rect.center_x(), visible_card.rect.top + 20.0),
            ManagerHit::CardBody(visible_card.note_id.clone())
        );

        // Card scrolled strictly behind the quick bar must not capture hits outside viewport_rect.
        let at_top = compute_notes_view(
            520.0,
            400.0,
            &notes,
            VisibilityFilter::All,
            LayoutMode::Grid,
            false,
            0.0,
        );
        let below_card = at_top
            .cards
            .iter()
            .find(|c| c.rect.bottom > at_top.viewport_rect.bottom)
            .expect("some card extends below viewport");
        let clipped_y = (at_top.viewport_rect.bottom + 2.0).min(below_card.rect.bottom - 1.0);
        assert!(clipped_y >= at_top.viewport_rect.bottom);
        assert!(!matches!(
            hit_test_notes(&at_top, below_card.rect.center_x(), clipped_y),
            ManagerHit::CardBody(_)
                | ManagerHit::CardColor(_)
                | ManagerHit::CardToggleVisibility(_)
                | ManagerHit::CardDelete(_)
        ));
    }

    #[test]
    fn settings_view_hit_testing_hits_steppers_swatches_toggle_and_back_button() {
        let s = compute_settings_view(600.0, 560.0);
        assert_eq!(hit_test_settings(&s, s.back_btn.center_x(), s.back_btn.center_y()), ManagerHit::BackToNotes);
        assert_eq!(
            hit_test_settings(&s, s.width_minus_btn.center_x(), s.width_minus_btn.center_y()),
            ManagerHit::SettingWidthMinus
        );
        assert_eq!(
            hit_test_settings(&s, s.width_plus_btn.center_x(), s.width_plus_btn.center_y()),
            ManagerHit::SettingWidthPlus
        );
        assert_eq!(
            hit_test_settings(&s, s.height_minus_btn.center_x(), s.height_minus_btn.center_y()),
            ManagerHit::SettingHeightMinus
        );
        assert_eq!(
            hit_test_settings(&s, s.height_plus_btn.center_x(), s.height_plus_btn.center_y()),
            ManagerHit::SettingHeightPlus
        );
        for (theme_id, rect) in &s.theme_swatches {
            assert_eq!(
                hit_test_settings(&s, rect.center_x(), rect.center_y()),
                ManagerHit::SettingTheme(theme_id.clone())
            );
        }
        assert_eq!(
            hit_test_settings(
                &s,
                s.always_on_top_toggle_rect.center_x(),
                s.always_on_top_toggle_rect.center_y()
            ),
            ManagerHit::SettingToggleAlwaysOnTop
        );
        assert_eq!(hit_test_settings(&s, 2.0, 2.0), ManagerHit::None);
    }

    #[test]
    fn vietnamese_preview_extraction_never_slices_mid_char() {
        let long_vn = "Tiêu đề tiếng Việt có đầy đủ dấu\n".to_string()
            + &"Ghi chú tiếng Việt kiểm thử cắt chuỗi an toàn ở ranh giới ký tự đêệổữăấ ".repeat(6);
        let (title, preview, is_empty) = extract_title_and_preview(&long_vn);
        assert!(!is_empty);
        assert_eq!(title, "Tiêu đề tiếng Việt có đầy đủ dấu");
        assert!(preview.ends_with('…'));
        assert!(preview.chars().count() <= PREVIEW_MAX_CHARS + 1);
        assert!(preview.contains("tiếng Việt"));

        let (empty_title, empty_preview, empty_flag) = extract_title_and_preview("   \n\t\n  ");
        assert!(empty_flag);
        assert!(empty_title.is_empty());
        assert!(empty_preview.is_empty());
    }

    #[test]
    fn settings_and_filter_chips_fit_cleanly_at_400x500_dip() {
        let s = compute_settings_view(400.0, 500.0);
        assert!(
            s.storage_card_rect.bottom <= 486.0,
            "settings cards must fit inside 500 DIP height: bottom={}",
            s.storage_card_rect.bottom
        );
        assert!(s.size_card_rect.bottom < s.theme_card_rect.top);
        assert!(s.theme_card_rect.bottom < s.behavior_card_rect.top);
        assert!(s.behavior_card_rect.bottom < s.storage_card_rect.top);

        let notes = vec![
            make_note("e1", "Exp", Visibility::Expanded, "pastel_yellow"),
            make_note("r1", "Roll", Visibility::RolledUp, "pastel_blue"),
            make_note("h1", "Hide", Visibility::Hidden, "pastel_pink"),
        ];
        let layout = compute_notes_view(
            400.0,
            500.0,
            &notes,
            VisibilityFilter::All,
            LayoutMode::Grid,
            false,
            f32::NAN,
        );
        assert!(layout.compact_filters);
        assert_eq!(layout.scroll_y, 0.0);

        for (i, (filter, rect, _)) in layout.filter_chips.iter().enumerate() {
            assert!(
                rect.width() >= 36.0,
                "chip {filter:?} too narrow at 400 DIP: {rect:?}"
            );
            assert!(
                rect.right <= layout.show_all_btn.left,
                "chip {filter:?} overlaps show_all_btn: {rect:?} vs {:?}",
                layout.show_all_btn
            );
            if i + 1 < layout.filter_chips.len() {
                assert!(
                    rect.right <= layout.filter_chips[i + 1].1.left,
                    "chip {filter:?} overlaps next chip"
                );
            }
        }
        assert!(layout.show_all_btn.right <= layout.hide_all_btn.left);

        let hidden_chip = layout.filter_chips[3].1;
        assert_eq!(
            hit_test_notes(&layout, hidden_chip.center_x(), hidden_chip.center_y()),
            ManagerHit::FilterChip(VisibilityFilter::Hidden)
        );
    }

    #[test]
    fn non_finite_scroll_y_resets_to_zero() {
        let notes = vec![make_note("n1", "One", Visibility::Expanded, "pastel_yellow")];
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let l = compute_notes_view(
                520.0,
                400.0,
                &notes,
                VisibilityFilter::All,
                LayoutMode::Grid,
                false,
                bad,
            );
            assert_eq!(l.scroll_y, 0.0);
        }
    }
}
