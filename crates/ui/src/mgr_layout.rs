use rinotes_core::model::{Note, NoteId, Visibility};
use rinotes_core::settings::AUTO_HIDE_PRESETS;
use rinotes_core::store::derive_title;

use crate::theme::THEME_IDS;

pub const HEADER_HEIGHT_DIP: f32 = 52.0;
pub const SEARCH_ROW_HEIGHT_DIP: f32 = 44.0;
pub const FILTER_HEIGHT_DIP: f32 = 34.0;
pub const OUTER_PAD_DIP: f32 = 14.0;
pub const CARD_GAP_DIP: f32 = 10.0;
pub const CARD_MIN_HEIGHT_DIP: f32 = 88.0;
pub const CARD_MAX_HEIGHT_DIP: f32 = 172.0;
pub const CARD_RADIUS_DIP: f32 = 6.0;
pub const CARD_ACCENT_BAR_DIP: f32 = 5.0;
pub const SCROLLBAR_WIDTH_DIP: f32 = 6.0;
pub const SCROLLBAR_RESERVE_DIP: f32 = 10.0;
pub const SCROLLBAR_MIN_THUMB_DIP: f32 = 32.0;
pub const SETTINGS_MAX_WIDTH_DIP: f32 = 520.0;
pub const SETTINGS_CARD_GAP_DIP: f32 = 12.0;
pub const TITLE_MAX_CHARS: usize = 48;
pub const PREVIEW_MAX_CHARS: usize = 180;
pub const PREVIEW_MAX_LINES: usize = 4;

const HEADER_BTN_SIZE: f32 = 34.0;
const LOGO_SIZE_DIP: f32 = 24.0;
const SEARCH_BOX_HEIGHT: f32 = 34.0;
const FILTER_CHIP_HEIGHT: f32 = 24.0;
const TOGGLE_ALL_BTN_W: f32 = 28.0;
const EYE_BTN_SIZE: f32 = 26.0;
const CARD_ACTION_BTN_SIZE: f32 = 26.0;
const CARD_ACTION_BTN_GAP: f32 = 4.0;
pub const CARD_FOOTER_HEIGHT_DIP: f32 = 30.0;
const MORE_BTN_W: f32 = 28.0;
const MORE_BTN_H: f32 = 20.0;
const TOGGLE_W: f32 = 44.0;
const TOGGLE_H: f32 = 24.0;
const STEPPER_BTN_SIZE: f32 = 30.0;
const STEPPER_VAL_W: f32 = 60.0;
const PRESET_BTN_H: f32 = 28.0;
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManagerTab {
    Notes,
    Settings,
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
            Self::Expanded => "Mở",
            Self::RolledUp => "Bong bóng",
            Self::Hidden => "Ẩn",
        }
    }

    pub const fn matches(self, visibility: Visibility) -> bool {
        match self {
            Self::All => true,
            Self::Expanded => matches!(visibility, Visibility::Expanded),
            Self::RolledUp => matches!(visibility, Visibility::RolledUp | Visibility::Bubble),
            Self::Hidden => matches!(visibility, Visibility::Hidden),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StickyCardLayout {
    pub note_id: NoteId,
    pub rect: RectF,
    pub title: String,
    pub preview: String,
    pub is_empty_note: bool,
    pub visibility: Visibility,
    pub theme: String,
    pub updated_at: i64,
    pub more_btn: RectF,
    pub color_btn: RectF,
    pub toggle_vis_btn: RectF,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NotesViewLayout {
    pub width: f32,
    pub height: f32,
    pub header_rect: RectF,
    pub new_note_btn: RectF,
    pub logo_rect: RectF,
    pub brand_rect: RectF,
    pub settings_btn: RectF,
    pub search_row_rect: RectF,
    pub search_box_rect: RectF,
    pub search_edit_rect: RectF,
    pub search_clear_btn: Option<RectF>,
    pub filter_strip_rect: RectF,
    pub filter_chips: [(VisibilityFilter, RectF, usize); 4],
    pub toggle_all_btn: RectF,
    pub any_visible_notes: bool,
    pub viewport_rect: RectF,
    pub content_height: f32,
    pub max_scroll: f32,
    pub scroll_y: f32,
    pub scrollbar_track: Option<RectF>,
    pub scrollbar_thumb: Option<RectF>,
    pub cards: Vec<StickyCardLayout>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SettingsViewLayout {
    pub width: f32,
    pub height: f32,
    pub header_rect: RectF,
    pub back_btn: RectF,
    pub title_rect: RectF,
    pub saved_badge_rect: RectF,
    pub viewport_rect: RectF,
    pub content_height: f32,
    pub max_scroll: f32,
    pub scroll_y: f32,
    pub scrollbar_track: Option<RectF>,
    pub scrollbar_thumb: Option<RectF>,
    pub startup_card_rect: RectF,
    pub startup_toggle_rect: RectF,
    pub autohide_card_rect: RectF,
    pub autohide_toggle_rect: RectF,
    pub autohide_preset_btns: [(u32, RectF); 4],
    pub autohide_minus_btn: RectF,
    pub autohide_value_rect: RectF,
    pub autohide_plus_btn: RectF,
    pub defaults_card_rect: RectF,
    pub always_on_top_toggle_rect: RectF,
    pub width_minus_btn: RectF,
    pub width_value_rect: RectF,
    pub width_plus_btn: RectF,
    pub height_minus_btn: RectF,
    pub height_value_rect: RectF,
    pub height_plus_btn: RectF,
    pub theme_swatches: [(String, RectF); 5],
    pub opacity_section_divider_y: f32,
    pub opacity_slider_track: RectF,
    pub storage_card_rect: RectF,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManagerHit {
    None,
    NewNote,
    SearchBox,
    SearchClear,
    OpenSettings,
    BackToNotes,
    FilterChip(VisibilityFilter),
    ToggleAllVisibility,
    ScrollbarTrack,
    ScrollbarThumb,
    CardBody(NoteId),
    CardMore(NoteId),
    CardColor(NoteId),
    CardToggleVisibility(NoteId),
    SettingStartupToggle,
    SettingAutoHideToggle,
    SettingAutoHidePreset(u32),
    SettingAutoHideMinus,
    SettingAutoHidePlus,
    SettingAlwaysOnTopToggle,
    SettingWidthMinus,
    SettingWidthPlus,
    SettingHeightMinus,
    SettingHeightPlus,
    SettingTheme(String),
    SettingOpacitySlider,
}

/// Counts `[All, Expanded, RolledUp | Bubble, Hidden]` notes from `notes`.
pub fn filter_counts(notes: &[Note]) -> [usize; 4] {
    let mut expanded = 0usize;
    let mut rolled_up = 0usize;
    let mut hidden = 0usize;
    for note in notes {
        match note.visibility {
            Visibility::Expanded => expanded += 1,
            Visibility::RolledUp | Visibility::Bubble => rolled_up += 1,
            Visibility::Hidden => hidden += 1,
        }
    }
    [notes.len(), expanded, rolled_up, hidden]
}

/// Formats a note's `updated_at` Unix timestamp as a concise Vietnamese relative time string.
pub fn format_note_timestamp(updated_at: i64, now_secs: i64) -> String {
    let diff = now_secs.saturating_sub(updated_at).max(0);
    if diff < 60 {
        "Vừa xong".to_string()
    } else if diff < 3600 {
        format!("{} phút trước", diff / 60)
    } else if diff < 86_400 {
        format!("{} giờ trước", diff / 3600)
    } else {
        format!("{} ngày trước", diff / 86_400)
    }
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

    let inner_w = (card_width - 24.0).max(80.0);
    let title_cpl = (inner_w / 7.2).max(10.0);
    let title_lines = (title.chars().count() as f32 / title_cpl).ceil().clamp(1.0, 2.0);
    let title_h = title_lines * 19.0;

    let preview_h = if preview.is_empty() {
        0.0
    } else {
        let body_cpl = (inner_w / 6.3).max(12.0);
        let est_lines: f32 = preview
            .lines()
            .map(|line| (line.chars().count() as f32 / body_cpl).ceil().max(1.0))
            .sum();
        est_lines.min(3.5) * 17.0 + 4.0
    };

    // Accent strip (5) + metadata row (24) + gap (2) + title + preview + footer reserve (34).
    (65.0 + title_h + preview_h).clamp(CARD_MIN_HEIGHT_DIP, CARD_MAX_HEIGHT_DIP)
}

fn compute_scrollbar(
    width: f32,
    viewport_top: f32,
    viewport_bottom: f32,
    content_height: f32,
    scroll_y: f32,
) -> (f32, f32, Option<RectF>, Option<RectF>) {
    let viewport_h = (viewport_bottom - viewport_top).max(0.0);
    let max_scroll = (content_height - viewport_h).max(0.0);
    let safe_scroll = if scroll_y.is_finite() { scroll_y } else { 0.0 };
    let clamped_scroll = safe_scroll.clamp(0.0, max_scroll);

    let (track, thumb) = if max_scroll > 0.5 && viewport_h > 20.0 {
        let track = RectF::new(
            (width - 9.0).max(0.0),
            viewport_top + 6.0,
            (width - 9.0 + SCROLLBAR_WIDTH_DIP).max(0.0).min(width),
            viewport_bottom - 6.0,
        );
        let track_h = track.height();
        let thumb_h = ((viewport_h / content_height.max(1.0)) * track_h)
            .clamp(SCROLLBAR_MIN_THUMB_DIP.min(track_h), track_h);
        let thumb_top = track.top + (clamped_scroll / max_scroll) * (track_h - thumb_h);
        let thumb = RectF::from_xywh(track.left, thumb_top, track.width(), thumb_h);
        (Some(track), Some(thumb))
    } else {
        (None, None)
    };

    (max_scroll, clamped_scroll, track, thumb)
}

struct CardContent<'a> {
    note: &'a Note,
    title: String,
    preview: String,
    is_empty_note: bool,
}

fn stack_single_column(items: &[CardContent<'_>], card_w: f32) -> (Vec<(RectF, usize)>, f32) {
    if items.is_empty() {
        return (Vec::new(), 0.0);
    }

    let top_pad = 10.0_f32;
    let bottom_pad = 14.0_f32;
    let mut y = top_pad;
    let mut placements = Vec::with_capacity(items.len());
    for (idx, item) in items.iter().enumerate() {
        let h = estimate_card_height(&item.title, &item.preview, item.is_empty_note, card_w);
        placements.push((RectF::from_xywh(OUTER_PAD_DIP, y, card_w, h), idx));
        y += h + CARD_GAP_DIP;
    }

    let content_height = (y - CARD_GAP_DIP) + bottom_pad;
    (placements, content_height)
}

pub fn compute_notes_view(
    width: f32,
    height: f32,
    notes: &[Note],
    filter: VisibilityFilter,
    has_search_text: bool,
    scroll_y: f32,
    any_visible_notes: bool,
) -> NotesViewLayout {
    let w = width.max(0.0);
    let h = height.max(0.0);

    // Header bar (52 DIP): [+]  [logo] RiNotes                [gear]
    let header_rect = RectF::from_xywh(0.0, 0.0, w, HEADER_HEIGHT_DIP);
    let btn_y = (HEADER_HEIGHT_DIP - HEADER_BTN_SIZE) * 0.5;
    let new_note_btn = RectF::from_xywh(OUTER_PAD_DIP, btn_y, HEADER_BTN_SIZE, HEADER_BTN_SIZE);
    let settings_btn = RectF::from_xywh(
        (w - OUTER_PAD_DIP - HEADER_BTN_SIZE).max(0.0),
        btn_y,
        HEADER_BTN_SIZE,
        HEADER_BTN_SIZE,
    );
    let logo_rect = RectF::from_xywh(
        new_note_btn.right + 10.0,
        (HEADER_HEIGHT_DIP - LOGO_SIZE_DIP) * 0.5,
        LOGO_SIZE_DIP,
        LOGO_SIZE_DIP,
    );
    let brand_left = logo_rect.right + 8.0;
    let brand_right = (settings_btn.left - 8.0).max(brand_left);
    let brand_rect = RectF::new(brand_left, 10.0, brand_right, HEADER_HEIGHT_DIP - 10.0);

    // Search row (44 DIP).
    let search_row_rect = RectF::from_xywh(0.0, HEADER_HEIGHT_DIP, w, SEARCH_ROW_HEIGHT_DIP);
    let search_box_w = (w - OUTER_PAD_DIP * 2.0).max(0.0);
    let search_box_y = search_row_rect.top + (SEARCH_ROW_HEIGHT_DIP - SEARCH_BOX_HEIGHT) * 0.5;
    let search_box_rect =
        RectF::from_xywh(OUTER_PAD_DIP, search_box_y, search_box_w, SEARCH_BOX_HEIGHT);

    let search_clear_btn = if has_search_text && search_box_rect.width() >= 90.0 {
        let size = 24.0;
        Some(RectF::from_xywh(
            search_box_rect.right - 5.0 - size,
            search_box_rect.center_y() - size * 0.5,
            size,
            size,
        ))
    } else {
        None
    };

    let edit_left = (search_box_rect.left + 34.0).min(search_box_rect.right);
    let edit_right = match search_clear_btn {
        Some(clear) => (clear.left - 4.0).max(edit_left),
        None => (search_box_rect.right - 10.0).max(edit_left),
    };
    let search_edit_rect = RectF::new(
        edit_left,
        search_box_rect.top + 6.0,
        edit_right,
        (search_box_rect.bottom - 6.0).max(search_box_rect.top + 6.0),
    );

    // Compact filter bar (34 DIP).
    let filter_top = search_row_rect.bottom;
    let filter_strip_rect = RectF::from_xywh(0.0, filter_top, w, FILTER_HEIGHT_DIP);
    let eye_y = filter_top + (FILTER_HEIGHT_DIP - EYE_BTN_SIZE) * 0.5;
    let toggle_all_btn = RectF::from_xywh(
        (w - OUTER_PAD_DIP - TOGGLE_ALL_BTN_W).max(0.0),
        eye_y,
        TOGGLE_ALL_BTN_W,
        EYE_BTN_SIZE,
    );

    let counts = filter_counts(notes);
    let chip_y = filter_top + (FILTER_HEIGHT_DIP - FILTER_CHIP_HEIGHT) * 0.5;
    let chip_gap = 4.0_f32;
    let chip_max_right = (toggle_all_btn.left - 8.0).max(OUTER_PAD_DIP);
    let chip_avail = (chip_max_right - OUTER_PAD_DIP).max(0.0);
    let total_chip_gaps = chip_gap * 3.0;
    let chip_pad = if w >= 380.0 { 18.0 } else { 15.0 };

    let ideal_widths: [f32; 4] = std::array::from_fn(|i| {
        let label_chars = VisibilityFilter::ALL[i].label().chars().count() as f32;
        let digits = counts[i].to_string().len() as f32;
        (label_chars * 5.8 + digits * 6.2 + chip_pad).max(40.0)
    });
    let ideal_sum: f32 = ideal_widths.iter().sum();
    let usable_for_chips = (chip_avail - total_chip_gaps).max(0.0);
    let scale = if ideal_sum > usable_for_chips && ideal_sum > 0.0 {
        usable_for_chips / ideal_sum
    } else {
        1.0
    };

    let mut chip_x = OUTER_PAD_DIP;
    let mut filter_chips = [
        (VisibilityFilter::All, RectF::new(0.0, 0.0, 0.0, 0.0), 0),
        (VisibilityFilter::Expanded, RectF::new(0.0, 0.0, 0.0, 0.0), 0),
        (VisibilityFilter::RolledUp, RectF::new(0.0, 0.0, 0.0, 0.0), 0),
        (VisibilityFilter::Hidden, RectF::new(0.0, 0.0, 0.0, 0.0), 0),
    ];
    for (i, &vis_filter) in VisibilityFilter::ALL.iter().enumerate() {
        let cw = ideal_widths[i] * scale;
        let right = (chip_x + cw).min(chip_max_right);
        let rect = RectF::new(chip_x, chip_y, right.max(chip_x), chip_y + FILTER_CHIP_HEIGHT);
        filter_chips[i] = (vis_filter, rect, counts[i]);
        chip_x = rect.right + chip_gap;
    }

    // Viewport fills cleanly to the bottom edge.
    let viewport_top = filter_strip_rect.bottom;
    let viewport_bottom = h.max(viewport_top);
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

    let full_card_w = (w - OUTER_PAD_DIP * 2.0).max(100.0);
    let (mut placements, mut content_height) = stack_single_column(&filtered_items, full_card_w);
    let needs_scrollbar =
        content_height > viewport_rect.height() + 0.5 && viewport_rect.height() > 20.0;
    if needs_scrollbar {
        let sb_card_w = (full_card_w - SCROLLBAR_RESERVE_DIP).max(100.0);
        let recomputed = stack_single_column(&filtered_items, sb_card_w);
        placements = recomputed.0;
        content_height = recomputed.1;
    }

    let (max_scroll, clamped_scroll, scrollbar_track, scrollbar_thumb) =
        compute_scrollbar(w, viewport_top, viewport_bottom, content_height, scroll_y);

    let mut cards = Vec::with_capacity(placements.len());
    for (doc_rect, idx) in placements {
        let item = &filtered_items[idx];
        let rect = RectF::from_xywh(
            doc_rect.left,
            viewport_top + doc_rect.top - clamped_scroll,
            doc_rect.width(),
            doc_rect.height(),
        );
        let more_btn = RectF::from_xywh(
            (rect.right - 8.0 - MORE_BTN_W).max(rect.left),
            rect.top + CARD_ACCENT_BAR_DIP + 4.0,
            MORE_BTN_W,
            MORE_BTN_H,
        );
        let footer_btn_y = (rect.bottom
            - CARD_FOOTER_HEIGHT_DIP
            + (CARD_FOOTER_HEIGHT_DIP - CARD_ACTION_BTN_SIZE) * 0.5)
            .max(rect.top);
        let toggle_vis_btn = RectF::from_xywh(
            (rect.right - 8.0 - CARD_ACTION_BTN_SIZE).max(rect.left),
            footer_btn_y,
            CARD_ACTION_BTN_SIZE,
            CARD_ACTION_BTN_SIZE,
        );
        let color_btn = RectF::from_xywh(
            (toggle_vis_btn.left - CARD_ACTION_BTN_GAP - CARD_ACTION_BTN_SIZE).max(rect.left),
            footer_btn_y,
            CARD_ACTION_BTN_SIZE,
            CARD_ACTION_BTN_SIZE,
        );

        cards.push(StickyCardLayout {
            note_id: item.note.id.clone(),
            rect,
            title: item.title.clone(),
            preview: item.preview.clone(),
            is_empty_note: item.is_empty_note,
            visibility: item.note.visibility,
            theme: item.note.style.theme.clone(),
            updated_at: item.note.updated_at,
            more_btn,
            color_btn,
            toggle_vis_btn,
        });
    }

    NotesViewLayout {
        width: w,
        height: h,
        header_rect,
        new_note_btn,
        logo_rect,
        brand_rect,
        settings_btn,
        search_row_rect,
        search_box_rect,
        search_edit_rect,
        search_clear_btn,
        filter_strip_rect,
        filter_chips,
        toggle_all_btn,
        any_visible_notes,
        viewport_rect,
        content_height,
        max_scroll,
        scroll_y: clamped_scroll,
        scrollbar_track,
        scrollbar_thumb,
        cards,
    }
}

pub fn compute_settings_view(width: f32, height: f32, scroll_y: f32) -> SettingsViewLayout {
    let w = width.max(0.0);
    let h = height.max(0.0);

    let header_rect = RectF::from_xywh(0.0, 0.0, w, HEADER_HEIGHT_DIP);
    let back_btn = RectF::from_xywh(OUTER_PAD_DIP, 10.0, 96.0, 32.0);
    let saved_w = 82.0_f32;
    let saved_badge_rect =
        RectF::from_xywh((w - OUTER_PAD_DIP - saved_w).max(0.0), 13.0, saved_w, 26.0);
    let title_left = back_btn.right + 10.0;
    let title_right = (saved_badge_rect.left - 8.0).max(title_left);
    let title_rect = RectF::new(title_left, 0.0, title_right, HEADER_HEIGHT_DIP);

    let viewport_top = HEADER_HEIGHT_DIP;
    let viewport_bottom = h.max(viewport_top);
    let viewport_rect = RectF::new(0.0, viewport_top, w, viewport_bottom);

    let startup_h = 86.0_f32;
    let autohide_h = 154.0_f32;
    let defaults_h = 268.0_f32;
    let storage_h = 102.0_f32;
    let content_height =
        12.0 + startup_h + SETTINGS_CARD_GAP_DIP + autohide_h + SETTINGS_CARD_GAP_DIP + defaults_h + SETTINGS_CARD_GAP_DIP + storage_h + 16.0;

    let needs_scrollbar =
        content_height > viewport_rect.height() + 0.5 && viewport_rect.height() > 20.0;
    let sb_reserve = if needs_scrollbar {
        SCROLLBAR_RESERVE_DIP
    } else {
        0.0
    };
    let (max_scroll, clamped_scroll, scrollbar_track, scrollbar_thumb) =
        compute_scrollbar(w, viewport_top, viewport_bottom, content_height, scroll_y);

    let usable_w = (w - sb_reserve).max(0.0);
    let col_w = (usable_w - OUTER_PAD_DIP * 2.0).clamp(200.0, SETTINGS_MAX_WIDTH_DIP);
    let col_x = ((usable_w - col_w) * 0.5).max(0.0);

    let mut doc_y = 12.0_f32;
    let shift = |dy: f32| viewport_top + dy - clamped_scroll;
    let stepper_total_w = STEPPER_BTN_SIZE * 2.0 + STEPPER_VAL_W + 8.0;

    // Card 1: Startup & Reminders.
    let startup_card_rect = RectF::from_xywh(col_x, shift(doc_y), col_w, startup_h);
    let startup_toggle_rect = RectF::from_xywh(
        (startup_card_rect.right - 16.0 - TOGGLE_W).max(startup_card_rect.left + 12.0),
        startup_card_rect.top + 42.0,
        TOGGLE_W,
        TOGGLE_H,
    );
    doc_y += startup_h + SETTINGS_CARD_GAP_DIP;

    // Card 2: Auto-hide inactive notes.
    let autohide_card_rect = RectF::from_xywh(col_x, shift(doc_y), col_w, autohide_h);
    let autohide_toggle_rect = RectF::from_xywh(
        (autohide_card_rect.right - 16.0 - TOGGLE_W).max(autohide_card_rect.left + 12.0),
        autohide_card_rect.top + 36.0,
        TOGGLE_W,
        TOGGLE_H,
    );
    let preset_gap = 8.0_f32;
    let inner_w = (autohide_card_rect.width() - 32.0).max(120.0);
    let preset_w = (inner_w - preset_gap * 3.0) / 4.0;
    let preset_x0 = autohide_card_rect.left + 16.0;
    let preset_y = autohide_card_rect.top + 72.0;
    let autohide_preset_btns: [(u32, RectF); 4] = std::array::from_fn(|i| {
        let px = preset_x0 + i as f32 * (preset_w + preset_gap);
        (
            AUTO_HIDE_PRESETS[i],
            RectF::from_xywh(px, preset_y, preset_w, PRESET_BTN_H),
        )
    });
    let ah_stepper_left =
        (autohide_card_rect.right - 16.0 - stepper_total_w).max(autohide_card_rect.left + 12.0);
    let ah_stepper_y = autohide_card_rect.top + 110.0;
    let autohide_minus_btn =
        RectF::from_xywh(ah_stepper_left, ah_stepper_y, STEPPER_BTN_SIZE, STEPPER_BTN_SIZE);
    let autohide_value_rect = RectF::from_xywh(
        autohide_minus_btn.right + 4.0,
        ah_stepper_y,
        STEPPER_VAL_W,
        STEPPER_BTN_SIZE,
    );
    let autohide_plus_btn = RectF::from_xywh(
        autohide_value_rect.right + 4.0,
        ah_stepper_y,
        STEPPER_BTN_SIZE,
        STEPPER_BTN_SIZE,
    );
    doc_y += autohide_h + SETTINGS_CARD_GAP_DIP;

    // Card 3: Default note settings.
    let defaults_card_rect = RectF::from_xywh(col_x, shift(doc_y), col_w, defaults_h);
    let always_on_top_toggle_rect = RectF::from_xywh(
        (defaults_card_rect.right - 16.0 - TOGGLE_W).max(defaults_card_rect.left + 12.0),
        defaults_card_rect.top + 36.0,
        TOGGLE_W,
        TOGGLE_H,
    );
    let def_stepper_left =
        (defaults_card_rect.right - 16.0 - stepper_total_w).max(defaults_card_rect.left + 12.0);

    let width_y = defaults_card_rect.top + 70.0;
    let width_minus_btn =
        RectF::from_xywh(def_stepper_left, width_y, STEPPER_BTN_SIZE, STEPPER_BTN_SIZE);
    let width_value_rect = RectF::from_xywh(
        width_minus_btn.right + 4.0,
        width_y,
        STEPPER_VAL_W,
        STEPPER_BTN_SIZE,
    );
    let width_plus_btn = RectF::from_xywh(
        width_value_rect.right + 4.0,
        width_y,
        STEPPER_BTN_SIZE,
        STEPPER_BTN_SIZE,
    );

    let height_y = defaults_card_rect.top + 108.0;
    let height_minus_btn =
        RectF::from_xywh(def_stepper_left, height_y, STEPPER_BTN_SIZE, STEPPER_BTN_SIZE);
    let height_value_rect = RectF::from_xywh(
        height_minus_btn.right + 4.0,
        height_y,
        STEPPER_VAL_W,
        STEPPER_BTN_SIZE,
    );
    let height_plus_btn = RectF::from_xywh(
        height_value_rect.right + 4.0,
        height_y,
        STEPPER_BTN_SIZE,
        STEPPER_BTN_SIZE,
    );

    let opacity_section_divider_y = defaults_card_rect.top + 148.0;
    let swatch_gap = 10.0_f32;
    let swatch_x0 = defaults_card_rect.left + 16.0;
    let swatch_y = defaults_card_rect.top + 178.0;
    let theme_swatches: [(String, RectF); 5] = std::array::from_fn(|i| {
        let sx = swatch_x0 + i as f32 * (SWATCH_SIZE + swatch_gap);
        (
            THEME_IDS[i].to_string(),
            RectF::from_xywh(sx, swatch_y, SWATCH_SIZE, SWATCH_SIZE),
        )
    });
    let opacity_slider_w = 38.0_f32;
    let opacity_slider_h = 96.0_f32;
    let opacity_slider_track = RectF::from_xywh(
        (defaults_card_rect.right - 16.0 - opacity_slider_w).max(defaults_card_rect.left + 12.0),
        defaults_card_rect.top + 159.0,
        opacity_slider_w,
        opacity_slider_h,
    );
    doc_y += defaults_h + SETTINGS_CARD_GAP_DIP;

    // Card 4: Storage & roadmap.
    let storage_card_rect = RectF::from_xywh(col_x, shift(doc_y), col_w, storage_h);

    SettingsViewLayout {
        width: w,
        height: h,
        header_rect,
        back_btn,
        title_rect,
        saved_badge_rect,
        viewport_rect,
        content_height,
        max_scroll,
        scroll_y: clamped_scroll,
        scrollbar_track,
        scrollbar_thumb,
        startup_card_rect,
        startup_toggle_rect,
        autohide_card_rect,
        autohide_toggle_rect,
        autohide_preset_btns,
        autohide_minus_btn,
        autohide_value_rect,
        autohide_plus_btn,
        defaults_card_rect,
        always_on_top_toggle_rect,
        width_minus_btn,
        width_value_rect,
        width_plus_btn,
        height_minus_btn,
        height_value_rect,
        height_plus_btn,
        theme_swatches,
        opacity_section_divider_y,
        opacity_slider_track,
        storage_card_rect,
    }
}

pub fn hit_test_notes(layout: &NotesViewLayout, x: f32, y: f32) -> ManagerHit {
    if layout.new_note_btn.contains(x, y) {
        return ManagerHit::NewNote;
    }
    if layout.settings_btn.contains(x, y) {
        return ManagerHit::OpenSettings;
    }
    if let Some(clear) = layout.search_clear_btn
        && clear.contains(x, y)
    {
        return ManagerHit::SearchClear;
    }
    if layout.search_box_rect.contains(x, y) {
        return ManagerHit::SearchBox;
    }

    for (filter, rect, _) in &layout.filter_chips {
        if rect.contains(x, y) {
            return ManagerHit::FilterChip(*filter);
        }
    }
    if layout.toggle_all_btn.contains(x, y) {
        return ManagerHit::ToggleAllVisibility;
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
            if card.more_btn.contains(x, y) {
                return ManagerHit::CardMore(card.note_id.clone());
            }
            if card.color_btn.contains(x, y) {
                return ManagerHit::CardColor(card.note_id.clone());
            }
            if card.toggle_vis_btn.contains(x, y) {
                return ManagerHit::CardToggleVisibility(card.note_id.clone());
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

    if !layout.viewport_rect.contains(x, y) {
        return ManagerHit::None;
    }

    if layout.startup_toggle_rect.contains(x, y) {
        return ManagerHit::SettingStartupToggle;
    }
    if layout.autohide_toggle_rect.contains(x, y) {
        return ManagerHit::SettingAutoHideToggle;
    }
    for (mins, rect) in &layout.autohide_preset_btns {
        if rect.contains(x, y) {
            return ManagerHit::SettingAutoHidePreset(*mins);
        }
    }
    if layout.autohide_minus_btn.contains(x, y) {
        return ManagerHit::SettingAutoHideMinus;
    }
    if layout.autohide_plus_btn.contains(x, y) {
        return ManagerHit::SettingAutoHidePlus;
    }
    if layout.always_on_top_toggle_rect.contains(x, y) {
        return ManagerHit::SettingAlwaysOnTopToggle;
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
    if layout.opacity_slider_track.contains(x, y) {
        return ManagerHit::SettingOpacitySlider;
    }

    ManagerHit::None
}

/// Maps a DIP vertical coordinate inside `track` to `MIN_OPACITY..=255` (top = opaque, bottom = min).
pub fn opacity_from_vertical_slider(y_dip: f32, track: RectF) -> u8 {
    let h = track.height();
    if h <= 0.0 {
        return u8::MAX;
    }
    let ratio = (track.bottom - y_dip) / h;
    rinotes_core::settings::opacity_from_ratio(ratio)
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
            updated_at: 1_000,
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
    fn sticky_notes_single_column_layout_and_filter_chips_fit_at_340x500() {
        let notes = vec![
            make_note("n1", "Ghi chú một", Visibility::Expanded, "pastel_yellow"),
            make_note(
                "n2",
                "Ghi chú hai\nDòng mô tả dài để tăng chiều cao thẻ ghi chú.\nDòng ba.\nDòng bốn.",
                Visibility::RolledUp,
                "pastel_blue",
            ),
            make_note("n3", "Ghi chú ba", Visibility::Hidden, "pastel_mint"),
            make_note("n4", "Ghi chú bốn", Visibility::Bubble, "pastel_pink"),
        ];

        let layout = compute_notes_view(
            340.0,
            500.0,
            &notes,
            VisibilityFilter::All,
            true,
            0.0,
            true,
        );
        assert_eq!(layout.cards.len(), 4);
        assert_eq!(filter_counts(&notes), [4, 1, 2, 1]);
        assert!(layout.any_visible_notes);
        assert!(VisibilityFilter::RolledUp.matches(Visibility::Bubble));
        assert!(VisibilityFilter::RolledUp.matches(Visibility::RolledUp));
        assert!(!VisibilityFilter::Expanded.matches(Visibility::Bubble));
        assert!(!VisibilityFilter::Hidden.matches(Visibility::Bubble));

        let hidden_only = vec![make_note("h1", "Ẩn", Visibility::Hidden, "pastel_white")];
        let hidden_layout = compute_notes_view(
            340.0,
            500.0,
            &hidden_only,
            VisibilityFilter::All,
            false,
            0.0,
            false,
        );
        assert!(!hidden_layout.any_visible_notes);
        let filtered_with_global_visible = compute_notes_view(
            340.0,
            500.0,
            &hidden_only,
            VisibilityFilter::All,
            true,
            0.0,
            true,
        );
        assert!(filtered_with_global_visible.any_visible_notes);

        // Ensure "Bong bóng" and all chips still fit cleanly at 340 DIP even with 3-digit counts.
        let many_notes: Vec<Note> = (0..120)
            .map(|i| {
                let vis = match i % 3 {
                    0 => Visibility::Expanded,
                    1 => Visibility::Bubble,
                    _ => Visibility::Hidden,
                };
                make_note(&format!("m{i}"), "Note", vis, "pastel_yellow")
            })
            .collect();
        let many_layout = compute_notes_view(
            340.0,
            500.0,
            &many_notes,
            VisibilityFilter::All,
            false,
            0.0,
            true,
        );
        for (i, (filter, rect, _)) in many_layout.filter_chips.iter().enumerate() {
            assert!(
                rect.width() >= 36.0,
                "chip {filter:?} too narrow with 3-digit counts: {rect:?}"
            );
            assert!(rect.right <= many_layout.toggle_all_btn.left);
            if i + 1 < many_layout.filter_chips.len() {
                assert!(rect.right <= many_layout.filter_chips[i + 1].1.left);
            }
        }

        // Header elements fit without overlap.
        assert!(layout.new_note_btn.right < layout.logo_rect.left);
        assert!(layout.logo_rect.right < layout.brand_rect.left);
        assert!(layout.brand_rect.right < layout.settings_btn.left);
        assert!(layout.search_clear_btn.is_some());

        // All 4 filter chips + single toggle-all eye button have positive width and never overlap.
        for (i, (filter, rect, _)) in layout.filter_chips.iter().enumerate() {
            assert!(rect.width() >= 36.0, "chip {filter:?} too narrow: {rect:?}");
            assert!(
                rect.right <= layout.toggle_all_btn.left,
                "chip {filter:?} overlaps toggle_all_btn"
            );
            if i + 1 < layout.filter_chips.len() {
                assert!(
                    rect.right <= layout.filter_chips[i + 1].1.left,
                    "chip {filter:?} overlaps next chip"
                );
            }
        }
        assert!((layout.toggle_all_btn.width() - 28.0).abs() < 0.01);
        assert!((layout.toggle_all_btn.height() - 26.0).abs() < 0.01);
        assert_eq!(
            hit_test_notes(
                &layout,
                layout.toggle_all_btn.center_x(),
                layout.toggle_all_btn.center_y()
            ),
            ManagerHit::ToggleAllVisibility
        );

        // Single-column stacking from top to bottom.
        for pair in layout.cards.windows(2) {
            assert!((pair[0].rect.left - pair[1].rect.left).abs() < 0.01);
            assert!((pair[0].rect.width() - pair[1].rect.width()).abs() < 0.01);
            assert!((pair[1].rect.top - (pair[0].rect.bottom + CARD_GAP_DIP)).abs() < 0.01);
        }
        assert!(layout.cards[1].rect.height() > layout.cards[0].rect.height());
        assert!((layout.viewport_rect.bottom - 500.0).abs() < 0.01);
    }

    #[test]
    fn card_hit_test_prioritizes_more_button_and_clips_to_viewport() {
        let notes: Vec<Note> = (0..10)
            .map(|i| {
                make_note(
                    &format!("n{i}"),
                    &format!("Note {i}\nBody line one\nBody line two"),
                    Visibility::Expanded,
                    "pastel_yellow",
                )
            })
            .collect();

        let scrolled = compute_notes_view(
            380.0,
            420.0,
            &notes,
            VisibilityFilter::All,
            true,
            9999.0,
            true,
        );
        assert!(scrolled.max_scroll > 0.0);
        assert!((scrolled.scroll_y - scrolled.max_scroll).abs() < 0.001);
        assert!(scrolled.scrollbar_track.is_some());
        assert!(scrolled.scrollbar_thumb.is_some());

        // Scrolled-off top card must not intercept header or search hits.
        assert!(scrolled.cards[0].rect.top < scrolled.viewport_rect.top);
        assert_eq!(
            hit_test_notes(
                &scrolled,
                scrolled.new_note_btn.center_x(),
                scrolled.new_note_btn.center_y()
            ),
            ManagerHit::NewNote
        );
        assert_eq!(
            hit_test_notes(
                &scrolled,
                scrolled.settings_btn.center_x(),
                scrolled.settings_btn.center_y()
            ),
            ManagerHit::OpenSettings
        );
        let clear = scrolled.search_clear_btn.expect("clear button visible");
        assert_eq!(
            hit_test_notes(&scrolled, clear.center_x(), clear.center_y()),
            ManagerHit::SearchClear
        );
        assert_eq!(
            hit_test_notes(
                &scrolled,
                scrolled.search_edit_rect.center_x(),
                scrolled.search_edit_rect.center_y()
            ),
            ManagerHit::SearchBox
        );

        let visible = scrolled
            .cards
            .iter()
            .find(|c| {
                c.rect.top >= scrolled.viewport_rect.top
                    && c.rect.bottom <= scrolled.viewport_rect.bottom
            })
            .expect("at least one fully visible card");
        assert_eq!(
            hit_test_notes(&scrolled, visible.more_btn.center_x(), visible.more_btn.center_y()),
            ManagerHit::CardMore(visible.note_id.clone())
        );
        assert_eq!(
            hit_test_notes(
                &scrolled,
                visible.color_btn.center_x(),
                visible.color_btn.center_y()
            ),
            ManagerHit::CardColor(visible.note_id.clone())
        );
        assert_eq!(
            hit_test_notes(
                &scrolled,
                visible.toggle_vis_btn.center_x(),
                visible.toggle_vis_btn.center_y()
            ),
            ManagerHit::CardToggleVisibility(visible.note_id.clone())
        );
        assert_eq!(
            hit_test_notes(&scrolled, visible.rect.center_x(), visible.rect.center_y()),
            ManagerHit::CardBody(visible.note_id.clone())
        );

        let content_bottom = visible.rect.bottom - CARD_FOOTER_HEIGHT_DIP - 4.0;
        assert!(content_bottom < visible.color_btn.top);
        assert!(content_bottom < visible.toggle_vis_btn.top);
        assert!(visible.color_btn.right <= visible.toggle_vis_btn.left);
        assert_eq!(visible.color_btn.width(), 26.0);
        assert_eq!(visible.toggle_vis_btn.width(), 26.0);

        // NaN / infinite scroll resets to 0.
        let nan_layout = compute_notes_view(
            380.0,
            420.0,
            &notes,
            VisibilityFilter::All,
            false,
            f32::NAN,
            true,
        );
        assert_eq!(nan_layout.scroll_y, 0.0);
    }

    #[test]
    fn settings_view_scrolls_and_hits_startup_autohide_presets_steppers_swatches() {
        let top = compute_settings_view(340.0, 500.0, 0.0);
        assert!(top.max_scroll > 0.0, "settings must scroll at 340x500");
        assert!(top.scrollbar_track.is_some());
        assert!(top.scrollbar_thumb.is_some());

        assert_eq!(
            hit_test_settings(&top, top.back_btn.center_x(), top.back_btn.center_y()),
            ManagerHit::BackToNotes
        );
        assert_eq!(
            hit_test_settings(
                &top,
                top.startup_toggle_rect.center_x(),
                top.startup_toggle_rect.center_y()
            ),
            ManagerHit::SettingStartupToggle
        );
        assert_eq!(
            hit_test_settings(
                &top,
                top.autohide_toggle_rect.center_x(),
                top.autohide_toggle_rect.center_y()
            ),
            ManagerHit::SettingAutoHideToggle
        );
        for (mins, rect) in &top.autohide_preset_btns {
            assert_eq!(
                hit_test_settings(&top, rect.center_x(), rect.center_y()),
                ManagerHit::SettingAutoHidePreset(*mins)
            );
        }
        assert_eq!(
            hit_test_settings(
                &top,
                top.autohide_minus_btn.center_x(),
                top.autohide_minus_btn.center_y()
            ),
            ManagerHit::SettingAutoHideMinus
        );
        assert_eq!(
            hit_test_settings(
                &top,
                top.autohide_plus_btn.center_x(),
                top.autohide_plus_btn.center_y()
            ),
            ManagerHit::SettingAutoHidePlus
        );

        // Scroll to bottom so defaults card controls are cleanly inside viewport.
        let bottom = compute_settings_view(340.0, 500.0, 9999.0);
        assert!((bottom.scroll_y - bottom.max_scroll).abs() < 0.001);
        assert!(bottom.storage_card_rect.bottom <= bottom.viewport_rect.bottom);
        assert_eq!(
            hit_test_settings(
                &bottom,
                bottom.always_on_top_toggle_rect.center_x(),
                bottom.always_on_top_toggle_rect.center_y()
            ),
            ManagerHit::SettingAlwaysOnTopToggle
        );
        assert_eq!(
            hit_test_settings(
                &bottom,
                bottom.width_minus_btn.center_x(),
                bottom.width_minus_btn.center_y()
            ),
            ManagerHit::SettingWidthMinus
        );
        assert_eq!(
            hit_test_settings(
                &bottom,
                bottom.width_plus_btn.center_x(),
                bottom.width_plus_btn.center_y()
            ),
            ManagerHit::SettingWidthPlus
        );
        assert_eq!(
            hit_test_settings(
                &bottom,
                bottom.height_minus_btn.center_x(),
                bottom.height_minus_btn.center_y()
            ),
            ManagerHit::SettingHeightMinus
        );
        assert_eq!(
            hit_test_settings(
                &bottom,
                bottom.height_plus_btn.center_x(),
                bottom.height_plus_btn.center_y()
            ),
            ManagerHit::SettingHeightPlus
        );
        for (theme_id, rect) in &bottom.theme_swatches {
            assert_eq!(
                hit_test_settings(&bottom, rect.center_x(), rect.center_y()),
                ManagerHit::SettingTheme(theme_id.clone())
            );
        }
        assert_eq!(
            hit_test_settings(
                &bottom,
                bottom.opacity_slider_track.center_x(),
                bottom.opacity_slider_track.center_y()
            ),
            ManagerHit::SettingOpacitySlider
        );
        assert_eq!(
            opacity_from_vertical_slider(
                bottom.opacity_slider_track.top,
                bottom.opacity_slider_track
            ),
            u8::MAX
        );
        assert_eq!(
            opacity_from_vertical_slider(
                bottom.opacity_slider_track.bottom,
                bottom.opacity_slider_track
            ),
            rinotes_core::settings::MIN_OPACITY
        );

        // Scrolled-off startup toggle sits above viewport and must not intercept header clicks.
        assert!(bottom.startup_toggle_rect.bottom < bottom.viewport_rect.top);
        assert_eq!(
            hit_test_settings(
                &bottom,
                bottom.startup_toggle_rect.center_x(),
                bottom.startup_toggle_rect.center_y()
            ),
            ManagerHit::None
        );
    }

    #[test]
    fn format_note_timestamp_formats_vietnamese_relative_times() {
        let now = 10_000_000;
        assert_eq!(format_note_timestamp(now + 120, now), "Vừa xong");
        assert_eq!(format_note_timestamp(now, now), "Vừa xong");
        assert_eq!(format_note_timestamp(now - 59, now), "Vừa xong");
        assert_eq!(format_note_timestamp(now - 60, now), "1 phút trước");
        assert_eq!(format_note_timestamp(now - 3599, now), "59 phút trước");
        assert_eq!(format_note_timestamp(now - 3600, now), "1 giờ trước");
        assert_eq!(format_note_timestamp(now - 86_399, now), "23 giờ trước");
        assert_eq!(format_note_timestamp(now - 86_400, now), "1 ngày trước");
        assert_eq!(format_note_timestamp(now - 5 * 86_400, now), "5 ngày trước");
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
}
