use rinotes_core::model::{Note, NoteId, Visibility};
use rinotes_core::settings::{
    AUTO_HIDE_PRESETS, AppearanceMode, NOTE_SIZE_PRESETS, NoteBorderStyle, NoteFontSize,
};
use rinotes_core::store::derive_title;

use crate::theme::THEME_IDS;

pub const DEFAULT_MANAGER_WIDTH_DIP: i32 = 920;
pub const DEFAULT_MANAGER_HEIGHT_DIP: i32 = 640;
pub const MIN_MANAGER_WIDTH_DIP: i32 = 420;
pub const MIN_MANAGER_HEIGHT_DIP: i32 = 560;

pub const SIDEBAR_AUTO_OPEN_WIDTH_DIP: f32 = 660.0;
pub const SIDEBAR_FORCE_HIDE_WIDTH_DIP: f32 = 540.0;
pub const SIDEBAR_WIDTH_DIP: f32 = 216.0;
pub const SIDEBAR_MARGIN_DIP: f32 = 10.0;
pub const SIDEBAR_RADIUS_DIP: f32 = 14.0;

pub const TOOLBAR_HEIGHT_DIP: f32 = 52.0;
pub const OUTER_PAD_DIP: f32 = 18.0;
pub const COMPACT_PAD_DIP: f32 = 14.0;
pub const CARD_GAP_DIP: f32 = 14.0;
pub const CARD_MIN_HEIGHT_DIP: f32 = 96.0;
pub const CARD_MAX_HEIGHT_DIP: f32 = 180.0;
pub const CARD_RADIUS_DIP: f32 = 12.0;
pub const CARD_ACCENT_BAR_DIP: f32 = 4.0;
pub const CARD_FOOTER_HEIGHT_DIP: f32 = 30.0;

pub const SCROLLBAR_WIDTH_DIP: f32 = 6.0;
pub const SCROLLBAR_RESERVE_DIP: f32 = 10.0;
pub const SCROLLBAR_MIN_THUMB_DIP: f32 = 32.0;

pub const CONTENT_MAX_WIDTH_DIP: f32 = 1080.0;
pub const STUDIO_MAX_WIDTH_DIP: f32 = 920.0;
pub const STUDIO_LEFT_MAX_WIDTH_DIP: f32 = 520.0;
pub const STUDIO_SPLIT_BREAKPOINT_DIP: f32 = 640.0;
pub const STUDIO_GROUP_RADIUS_DIP: f32 = 12.0;

pub const TITLE_MAX_CHARS: usize = 48;
pub const PREVIEW_MAX_CHARS: usize = 180;
pub const PREVIEW_MAX_LINES: usize = 4;

const LOGO_SIZE_DIP: f32 = 24.0;
const SEARCH_BOX_HEIGHT: f32 = 32.0;
const SIDEBAR_ROW_HEIGHT: f32 = 30.0;
const SIDEBAR_ROW_GAP: f32 = 2.0;
const TOOLBAR_BTN_SIZE: f32 = 32.0;
const CARD_ACTION_BTN_SIZE: f32 = 24.0;
const CARD_ACTION_BTN_GAP: f32 = 3.0;
const MORE_BTN_W: f32 = 26.0;
const MORE_BTN_H: f32 = 20.0;
const TOGGLE_W: f32 = 38.0;
const TOGGLE_H: f32 = 22.0;
const STEPPER_BTN_SIZE: f32 = 28.0;
const STEPPER_VAL_W: f32 = 54.0;
const SWATCH_SIZE: f32 = 28.0;
const SUBBAR_HEIGHT_DIP: f32 = 34.0;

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
pub enum StudioSection {
    Appearance,
    Behavior,
    DataAbout,
}

impl StudioSection {
    pub const ALL: [Self; 3] = [Self::Appearance, Self::Behavior, Self::DataAbout];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Appearance => "Giao diện & Phong cách",
            Self::Behavior => "Hành vi & Tự động ẩn",
            Self::DataAbout => "Dữ liệu & Phím tắt",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Appearance => "Giao diện",
            Self::Behavior => "Hành vi",
            Self::DataAbout => "Dữ liệu",
        }
    }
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
            Self::RolledUp => "Bong bóng",
            Self::Hidden => "Đang ẩn",
        }
    }

    pub const fn short_label(self) -> &'static str {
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManagerHit {
    None,
    ToggleSidebar,
    SelectFilter(VisibilityFilter),
    SelectStudioSection(StudioSection),
    NewNote,
    OpenSettings,
    BackToNotes,
    SearchBox,
    ClearSearch,
    ToggleAllNotes,
    EmptyStateAction,
    CardBody(NoteId),
    CardMore(NoteId),
    CardColor(NoteId),
    CardToggleVisibility(NoteId),
    ScrollbarThumb,
    ScrollbarTrack,
    // Studio: Appearance
    SettingAppearance(AppearanceMode),
    SettingTheme(String),
    SettingBorderStyle(NoteBorderStyle),
    SettingFontSize(NoteFontSize),
    SettingOpacitySlider,
    PreviewOpacitySlider,
    PreviewNoteCard,
    SettingSizePreset(usize),
    SettingWidthMinus,
    SettingWidthPlus,
    SettingHeightMinus,
    SettingHeightPlus,
    // Studio: Behavior
    SettingStartupToggle,
    SettingTopmostToggle,
    SettingAutoHideToggle,
    SettingAutoHidePreset(u32),
    SettingAutoHideMinus,
    SettingAutoHidePlus,
    // Studio: Data & About
    OpenDataFolder,
    ResetDefaults,
    // Overlays (Confirm modal & toast banner)
    ModalBackdrop,
    ModalCancel,
    ModalConfirm,
    ToastClose,
    ToastBody,
    ContextMenuBackdrop,
    ContextMenuItem(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub struct SidebarLayout {
    pub rect: RectF,
    pub logo_rect: RectF,
    pub brand_rect: RectF,
    pub search_box_rect: RectF,
    pub search_edit_rect: RectF,
    pub search_clear_btn: Option<RectF>,
    pub notes_heading_rect: RectF,
    pub filter_rows: [(VisibilityFilter, RectF, usize); 4],
    pub studio_heading_rect: RectF,
    pub studio_rows: [(StudioSection, RectF); 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct WorkspaceShellLayout {
    pub width: f32,
    pub height: f32,
    pub sidebar_visible: bool,
    pub sidebar: Option<SidebarLayout>,
    pub main_rect: RectF,
    pub toolbar_rect: RectF,
    pub sidebar_toggle_btn: RectF,
    pub toolbar_title_rect: RectF,
    pub toolbar_subtitle_rect: RectF,
    pub saved_badge_rect: Option<RectF>,
    pub toggle_all_btn: Option<RectF>,
    pub new_note_btn: Option<RectF>,
    pub back_btn: Option<RectF>,
    pub settings_btn: Option<RectF>,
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
    pub opacity: u8,
    pub updated_at: i64,
    pub more_btn: RectF,
    pub color_btn: RectF,
    pub toggle_vis_btn: RectF,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NotesViewLayout {
    pub shell: WorkspaceShellLayout,
    pub compact_search_box: Option<RectF>,
    pub compact_search_edit: Option<RectF>,
    pub compact_search_clear: Option<RectF>,
    pub compact_filter_bar: Option<RectF>,
    pub compact_filter_chips: Option<[(VisibilityFilter, RectF, usize); 4]>,
    pub search_edit_rect: RectF,
    pub any_visible_notes: bool,
    pub viewport_rect: RectF,
    pub columns: usize,
    pub cards: Vec<StickyCardLayout>,
    pub empty_cta_btn: Option<RectF>,
    pub content_height: f32,
    pub scroll_y: f32,
    pub max_scroll: f32,
    pub scrollbar_track: Option<RectF>,
    pub scrollbar_thumb: Option<RectF>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StudioViewLayout {
    pub shell: WorkspaceShellLayout,
    pub section: StudioSection,
    pub compact_segment_bar: Option<RectF>,
    pub compact_segments: Option<[(StudioSection, RectF); 3]>,
    pub viewport_rect: RectF,
    pub split_preview: bool,
    pub preview_panel: Option<RectF>,
    pub preview_note_rect: RectF,
    pub preview_bubble_rect: RectF,
    pub preview_opacity_track: RectF,
    // Appearance section
    pub appearance_group: Option<RectF>,
    pub appearance_cards: [(AppearanceMode, RectF); 3],
    pub appearance_header_rect: RectF,
    pub theme_group: Option<RectF>,
    pub theme_swatches: [(String, RectF); 5],
    pub border_group: Option<RectF>,
    pub border_segments: [(NoteBorderStyle, RectF); 2],
    pub font_size_group: Option<RectF>,
    pub font_size_segments: [(NoteFontSize, RectF); 3],
    pub opacity_group: Option<RectF>,
    pub opacity_slider_track: RectF,
    pub opacity_apply_all_btn: RectF,
    pub size_group: Option<RectF>,
    pub size_presets: [(usize, RectF); 3],
    pub width_minus: RectF,
    pub width_plus: RectF,
    pub width_value: RectF,
    pub height_minus: RectF,
    pub height_plus: RectF,
    pub height_value: RectF,
    // Behavior section
    pub startup_group: Option<RectF>,
    pub startup_row: RectF,
    pub startup_toggle: RectF,
    pub topmost_row: RectF,
    pub topmost_toggle: RectF,
    pub autohide_group: Option<RectF>,
    pub autohide_row: RectF,
    pub autohide_toggle: RectF,
    pub autohide_presets_bar: RectF,
    pub autohide_presets: [(u32, RectF); 4],
    pub autohide_minus: RectF,
    pub autohide_plus: RectF,
    pub autohide_value: RectF,
    pub autohide_desc: RectF,
    // Data & About section
    pub data_group: Option<RectF>,
    pub data_path_rect: RectF,
    pub open_folder_btn: RectF,
    pub shortcuts_group: Option<RectF>,
    pub shortcut_rows: [RectF; 5],
    pub about_group: Option<RectF>,
    pub about_logo_rect: RectF,
    pub about_title_rect: RectF,
    pub about_version_rect: RectF,
    pub about_desc_rect: RectF,
    pub reset_defaults_btn: RectF,
    // Scroll
    pub content_height: f32,
    pub scroll_y: f32,
    pub max_scroll: f32,
    pub scrollbar_track: Option<RectF>,
    pub scrollbar_thumb: Option<RectF>,
}

const ZERO_RECT: RectF = RectF::new(0.0, 0.0, 0.0, 0.0);

/// Decides whether the Floating Inset Sidebar is shown at the given window width.
pub fn resolve_sidebar_visible(width: f32, sidebar_override: Option<bool>) -> bool {
    if width < SIDEBAR_FORCE_HIDE_WIDTH_DIP {
        false
    } else if let Some(forced) = sidebar_override {
        forced
    } else {
        width >= SIDEBAR_AUTO_OPEN_WIDTH_DIP
    }
}

/// Computes `[all, expanded, rolled_up_or_bubble, hidden]` counts across `notes`.
pub fn compute_filter_counts(notes: &[Note]) -> [usize; 4] {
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

    let inner_w = (card_width - 26.0).max(80.0);
    let title_cpl = (inner_w / 7.2).max(10.0);
    let title_lines = (title.chars().count() as f32 / title_cpl)
        .ceil()
        .clamp(1.0, 2.0);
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

    // Accent strip (4) + metadata row (24) + gap (2) + title + preview + footer reserve (34).
    (66.0 + title_h + preview_h).clamp(CARD_MIN_HEIGHT_DIP, CARD_MAX_HEIGHT_DIP)
}

fn compute_scrollbar(
    right_edge: f32,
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
        let left = (right_edge - 9.0).max(0.0);
        let track = RectF::new(
            left,
            viewport_top + 6.0,
            (left + SCROLLBAR_WIDTH_DIP).min(right_edge),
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

fn build_sidebar_layout(
    height: f32,
    filter_counts: [usize; 4],
    has_search_text: bool,
) -> SidebarLayout {
    let rect = RectF::new(
        SIDEBAR_MARGIN_DIP,
        SIDEBAR_MARGIN_DIP,
        SIDEBAR_MARGIN_DIP + SIDEBAR_WIDTH_DIP,
        (height - SIDEBAR_MARGIN_DIP).max(SIDEBAR_MARGIN_DIP + 120.0),
    );
    let inner_left = rect.left + 12.0;
    let inner_right = rect.right - 12.0;
    let inner_w = (inner_right - inner_left).max(40.0);

    let logo_rect = RectF::from_xywh(inner_left + 2.0, rect.top + 14.0, LOGO_SIZE_DIP, LOGO_SIZE_DIP);
    let brand_rect = RectF::new(
        logo_rect.right + 8.0,
        logo_rect.top - 1.0,
        inner_right,
        logo_rect.bottom + 1.0,
    );

    let search_top = logo_rect.bottom + 14.0;
    let search_box_rect = RectF::from_xywh(inner_left, search_top, inner_w, SEARCH_BOX_HEIGHT);
    let search_clear_btn = if has_search_text {
        Some(RectF::from_xywh(
            search_box_rect.right - 26.0,
            search_box_rect.top + 4.0,
            22.0,
            24.0,
        ))
    } else {
        None
    };
    let edit_right = search_clear_btn.map_or(search_box_rect.right - 8.0, |c| c.left - 2.0);
    let search_edit_rect = RectF::new(
        search_box_rect.left + 28.0,
        search_box_rect.top + 5.0,
        edit_right.max(search_box_rect.left + 32.0),
        search_box_rect.bottom - 5.0,
    );

    let notes_heading_rect = RectF::from_xywh(inner_left + 6.0, search_box_rect.bottom + 16.0, inner_w - 6.0, 18.0);
    let mut y = notes_heading_rect.bottom + 4.0;
    let filter_rows = VisibilityFilter::ALL.map(|filter| {
        let row = RectF::from_xywh(inner_left, y, inner_w, SIDEBAR_ROW_HEIGHT);
        y += SIDEBAR_ROW_HEIGHT + SIDEBAR_ROW_GAP;
        let idx = match filter {
            VisibilityFilter::All => 0,
            VisibilityFilter::Expanded => 1,
            VisibilityFilter::RolledUp => 2,
            VisibilityFilter::Hidden => 3,
        };
        (filter, row, filter_counts[idx])
    });

    let studio_heading_rect = RectF::from_xywh(inner_left + 6.0, y + 16.0, inner_w - 6.0, 18.0);
    let mut sy = studio_heading_rect.bottom + 4.0;
    let studio_rows = StudioSection::ALL.map(|sec| {
        let row = RectF::from_xywh(inner_left, sy, inner_w, SIDEBAR_ROW_HEIGHT);
        sy += SIDEBAR_ROW_HEIGHT + SIDEBAR_ROW_GAP;
        (sec, row)
    });

    SidebarLayout {
        rect,
        logo_rect,
        brand_rect,
        search_box_rect,
        search_edit_rect,
        search_clear_btn,
        notes_heading_rect,
        filter_rows,
        studio_heading_rect,
        studio_rows,
    }
}

fn build_shell(
    width: f32,
    height: f32,
    tab: ManagerTab,
    title_is_studio: bool,
    sidebar_override: Option<bool>,
    filter_counts: [usize; 4],
    has_search_text: bool,
) -> WorkspaceShellLayout {
    let w = width.max(0.0);
    let h = height.max(0.0);
    let sidebar_visible = resolve_sidebar_visible(w, sidebar_override);
    let sidebar = sidebar_visible.then(|| build_sidebar_layout(h, filter_counts, has_search_text));

    let main_left = sidebar
        .as_ref()
        .map_or(0.0, |sb| sb.rect.right + SIDEBAR_MARGIN_DIP);
    let main_rect = RectF::new(main_left, 0.0, w.max(main_left), h);
    let toolbar_rect = RectF::new(main_rect.left, 0.0, main_rect.right, TOOLBAR_HEIGHT_DIP);

    let pad_x = if sidebar_visible {
        OUTER_PAD_DIP
    } else {
        COMPACT_PAD_DIP
    };
    let tb_cy = TOOLBAR_HEIGHT_DIP * 0.5;
    let show_toggle_btn = w >= SIDEBAR_FORCE_HIDE_WIDTH_DIP;

    let (sidebar_toggle_btn, mut title_left) = if show_toggle_btn {
        let btn = RectF::from_xywh(
            main_rect.left + pad_x - 4.0,
            tb_cy - TOOLBAR_BTN_SIZE * 0.5,
            TOOLBAR_BTN_SIZE,
            TOOLBAR_BTN_SIZE,
        );
        (btn, btn.right + 8.0)
    } else {
        (ZERO_RECT, main_rect.left + pad_x)
    };

    let right_edge = main_rect.right - pad_x;
    let (toggle_all_btn, new_note_btn, back_btn, settings_btn, saved_badge_rect, title_right) =
        match tab {
            ManagerTab::Notes => {
                let settings_b = if !sidebar_visible {
                    Some(RectF::from_xywh(
                        right_edge - TOOLBAR_BTN_SIZE,
                        tb_cy - TOOLBAR_BTN_SIZE * 0.5,
                        TOOLBAR_BTN_SIZE,
                        TOOLBAR_BTN_SIZE,
                    ))
                } else {
                    None
                };
                let new_right = settings_b.map_or(right_edge, |b| b.left - 6.0);
                let new_w = if main_rect.width() >= 520.0 {
                    124.0
                } else {
                    TOOLBAR_BTN_SIZE
                };
                let new_btn = RectF::from_xywh(
                    (new_right - new_w).max(main_rect.left + 80.0),
                    tb_cy - 15.0,
                    new_w,
                    30.0,
                );
                let toggle_all = RectF::from_xywh(
                    (new_btn.left - 6.0 - TOOLBAR_BTN_SIZE).max(main_rect.left + 40.0),
                    tb_cy - TOOLBAR_BTN_SIZE * 0.5,
                    TOOLBAR_BTN_SIZE,
                    TOOLBAR_BTN_SIZE,
                );
                (
                    Some(toggle_all),
                    Some(new_btn),
                    None,
                    settings_b,
                    None,
                    (toggle_all.left - 10.0).max(title_left),
                )
            }
            ManagerTab::Settings => {
                let back = if !sidebar_visible {
                    let b = RectF::from_xywh(title_left, tb_cy - 15.0, 28.0, 30.0);
                    title_left = b.right + 6.0;
                    Some(b)
                } else {
                    None
                };
                let badge_w = 72.0;
                let badge = RectF::from_xywh(
                    (right_edge - badge_w).max(title_left),
                    tb_cy - 11.0,
                    badge_w,
                    22.0,
                );
                (
                    None,
                    None,
                    back,
                    None,
                    Some(badge),
                    (badge.left - 8.0).max(title_left),
                )
            }
        };

    let (toolbar_title_rect, toolbar_subtitle_rect) = if title_is_studio {
        (
            RectF::new(title_left, 8.0, title_right, 30.0),
            RectF::new(title_left, 29.0, title_right, 45.0),
        )
    } else {
        (
            RectF::new(title_left, tb_cy - 13.0, title_right, tb_cy + 13.0),
            ZERO_RECT,
        )
    };

    WorkspaceShellLayout {
        width: w,
        height: h,
        sidebar_visible,
        sidebar,
        main_rect,
        toolbar_rect,
        sidebar_toggle_btn,
        toolbar_title_rect,
        toolbar_subtitle_rect,
        saved_badge_rect,
        toggle_all_btn,
        new_note_btn,
        back_btn,
        settings_btn,
    }
}

struct CardContent<'a> {
    note: &'a Note,
    title: String,
    preview: String,
    is_empty_note: bool,
}

fn masonry_columns(avail_width: f32) -> usize {
    if avail_width >= 820.0 {
        3
    } else if avail_width >= 520.0 {
        2
    } else {
        1
    }
}

fn layout_masonry_cards(
    items: &[CardContent<'_>],
    area_left: f32,
    area_width: f32,
    viewport_top: f32,
) -> (usize, Vec<(RectF, usize)>, f32) {
    let cols = masonry_columns(area_width);
    if items.is_empty() {
        return (cols, Vec::new(), 0.0);
    }

    let total_gap = CARD_GAP_DIP * (cols.saturating_sub(1) as f32);
    let card_w = ((area_width - total_gap) / cols as f32).max(160.0);
    let mut col_heights = vec![10.0_f32; cols];
    let mut placements = Vec::with_capacity(items.len());

    for (idx, item) in items.iter().enumerate() {
        // Place each card into the shortest column to keep multi-column rhythm balanced.
        let mut best_col = 0usize;
        let mut best_y = col_heights[0];
        for (c, &cy) in col_heights.iter().enumerate().skip(1) {
            if cy < best_y - 0.5 {
                best_y = cy;
                best_col = c;
            }
        }
        let x = area_left + best_col as f32 * (card_w + CARD_GAP_DIP);
        let h = estimate_card_height(&item.title, &item.preview, item.is_empty_note, card_w);
        placements.push((RectF::from_xywh(x, viewport_top + best_y, card_w, h), idx));
        col_heights[best_col] = best_y + h + CARD_GAP_DIP;
    }

    let max_col = col_heights
        .into_iter()
        .fold(0.0_f32, f32::max);
    let content_height = (max_col - CARD_GAP_DIP).max(0.0) + 18.0;
    (cols, placements, content_height)
}

#[allow(clippy::too_many_arguments)]
pub fn compute_notes_view(
    width: f32,
    height: f32,
    notes: &[Note],
    filter: VisibilityFilter,
    has_search_text: bool,
    scroll_y: f32,
    any_visible_notes: bool,
    sidebar_override: Option<bool>,
) -> NotesViewLayout {
    let counts = compute_filter_counts(notes);
    let shell = build_shell(
        width,
        height,
        ManagerTab::Notes,
        false,
        sidebar_override,
        counts,
        has_search_text,
    );

    let mut viewport_top = TOOLBAR_HEIGHT_DIP + 2.0;
    let (compact_search_box, compact_search_edit, compact_search_clear, compact_filter_bar, compact_filter_chips) =
        if !shell.sidebar_visible {
            let left = shell.main_rect.left + COMPACT_PAD_DIP;
            let right = shell.main_rect.right - COMPACT_PAD_DIP;
            let w = (right - left).max(60.0);
            let sbox = RectF::from_xywh(left, viewport_top + 4.0, w, SEARCH_BOX_HEIGHT);
            let sclear = if has_search_text {
                Some(RectF::from_xywh(sbox.right - 26.0, sbox.top + 4.0, 22.0, 24.0))
            } else {
                None
            };
            let edit_r = sclear.map_or(sbox.right - 10.0, |c| c.left - 2.0);
            let sedit = RectF::new(sbox.left + 28.0, sbox.top + 5.0, edit_r.max(sbox.left + 32.0), sbox.bottom - 5.0);

            let fbar = RectF::from_xywh(left, sbox.bottom + 8.0, w, SUBBAR_HEIGHT_DIP - 4.0);
            let seg_w = (fbar.width() - 6.0).max(40.0) / 4.0;
            let chips = [
                VisibilityFilter::All,
                VisibilityFilter::Expanded,
                VisibilityFilter::RolledUp,
                VisibilityFilter::Hidden,
            ]
            .into_iter()
            .enumerate()
            .map(|(i, f)| {
                let chip = RectF::from_xywh(fbar.left + 3.0 + i as f32 * seg_w, fbar.top + 3.0, seg_w, fbar.height() - 6.0);
                (f, chip, counts[i])
            })
            .collect::<Vec<_>>();
            let chips_arr = [
                chips[0],
                chips[1],
                chips[2],
                chips[3],
            ];
            viewport_top = fbar.bottom + 6.0;
            (Some(sbox), Some(sedit), sclear, Some(fbar), Some(chips_arr))
        } else {
            (None, None, None, None, None)
        };

    let search_edit_rect = shell
        .sidebar
        .as_ref()
        .map(|sb| sb.search_edit_rect)
        .or(compact_search_edit)
        .unwrap_or(ZERO_RECT);

    let viewport_rect = RectF::new(
        shell.main_rect.left,
        viewport_top,
        shell.main_rect.right,
        shell.main_rect.bottom.max(viewport_top),
    );

    let filtered_items: Vec<CardContent<'_>> = notes
        .iter()
        .filter(|n| filter.matches(n.visibility))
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

    let pad_x = if shell.sidebar_visible {
        OUTER_PAD_DIP
    } else {
        COMPACT_PAD_DIP
    };
    let raw_avail = (viewport_rect.width() - pad_x * 2.0 - SCROLLBAR_RESERVE_DIP).max(160.0);
    let area_width = raw_avail.min(CONTENT_MAX_WIDTH_DIP);
    let area_left = viewport_rect.left + pad_x + (raw_avail - area_width) * 0.5;

    let (columns, raw_placements, content_height) =
        layout_masonry_cards(&filtered_items, area_left, area_width, viewport_rect.top);
    let (max_scroll, clamped_scroll, scrollbar_track, scrollbar_thumb) = compute_scrollbar(
        viewport_rect.right,
        viewport_rect.top,
        viewport_rect.bottom,
        content_height,
        scroll_y,
    );

    let cards = raw_placements
        .into_iter()
        .map(|(base_rect, idx)| {
            let item = &filtered_items[idx];
            let rect = RectF::new(
                base_rect.left,
                base_rect.top - clamped_scroll,
                base_rect.right,
                base_rect.bottom - clamped_scroll,
            );
            let meta_top = rect.top + CARD_ACCENT_BAR_DIP + 3.0;
            let more_btn = RectF::from_xywh(rect.right - 8.0 - MORE_BTN_W, meta_top, MORE_BTN_W, MORE_BTN_H);
            let footer_cy = rect.bottom - CARD_FOOTER_HEIGHT_DIP * 0.5;
            let btn_top = footer_cy - CARD_ACTION_BTN_SIZE * 0.5;
            let toggle_vis_btn = RectF::from_xywh(
                rect.right - 8.0 - CARD_ACTION_BTN_SIZE,
                btn_top,
                CARD_ACTION_BTN_SIZE,
                CARD_ACTION_BTN_SIZE,
            );
            let color_btn = RectF::from_xywh(
                toggle_vis_btn.left - CARD_ACTION_BTN_GAP - CARD_ACTION_BTN_SIZE,
                btn_top,
                CARD_ACTION_BTN_SIZE,
                CARD_ACTION_BTN_SIZE,
            );
            StickyCardLayout {
                note_id: item.note.id.clone(),
                rect,
                title: item.title.clone(),
                preview: item.preview.clone(),
                is_empty_note: item.is_empty_note,
                visibility: item.note.visibility,
                theme: item.note.style.theme.clone(),
                opacity: item.note.style.opacity,
                updated_at: item.note.updated_at,
                more_btn,
                color_btn,
                toggle_vis_btn,
            }
        })
        .collect();

    let empty_cta_btn = if filtered_items.is_empty() {
        let btn_w = 166.0;
        let btn_h = 34.0;
        let cx = viewport_rect.center_x();
        let cy = viewport_rect.center_y() + 42.0;
        Some(RectF::from_xywh(cx - btn_w * 0.5, cy, btn_w, btn_h))
    } else {
        None
    };

    NotesViewLayout {
        shell,
        compact_search_box,
        compact_search_edit,
        compact_search_clear,
        compact_filter_bar,
        compact_filter_chips,
        search_edit_rect,
        any_visible_notes,
        viewport_rect,
        columns,
        cards,
        empty_cta_btn,
        content_height,
        scroll_y: clamped_scroll,
        max_scroll,
        scrollbar_track,
        scrollbar_thumb,
    }
}

/// Computes the 2-column Customization Studio layout with a pinned Live Preview Studio when wide.
pub fn compute_studio_view(
    width: f32,
    height: f32,
    section: StudioSection,
    scroll_y: f32,
    sidebar_override: Option<bool>,
    has_search_text: bool,
    filter_counts: [usize; 4],
) -> StudioViewLayout {
    let shell = build_shell(
        width,
        height,
        ManagerTab::Settings,
        true,
        sidebar_override,
        filter_counts,
        has_search_text,
    );

    let mut viewport_top = TOOLBAR_HEIGHT_DIP + 2.0;
    let (compact_segment_bar, compact_segments) = if !shell.sidebar_visible {
        let left = shell.main_rect.left + COMPACT_PAD_DIP;
        let w = (shell.main_rect.width() - COMPACT_PAD_DIP * 2.0).max(80.0);
        let bar = RectF::from_xywh(left, viewport_top + 4.0, w, SUBBAR_HEIGHT_DIP - 2.0);
        let seg_w = (bar.width() - 6.0).max(30.0) / 3.0;
        let arr = [
            (
                StudioSection::Appearance,
                RectF::from_xywh(bar.left + 3.0, bar.top + 3.0, seg_w, bar.height() - 6.0),
            ),
            (
                StudioSection::Behavior,
                RectF::from_xywh(bar.left + 3.0 + seg_w, bar.top + 3.0, seg_w, bar.height() - 6.0),
            ),
            (
                StudioSection::DataAbout,
                RectF::from_xywh(
                    bar.left + 3.0 + seg_w * 2.0,
                    bar.top + 3.0,
                    seg_w,
                    bar.height() - 6.0,
                ),
            ),
        ];
        viewport_top = bar.bottom + 8.0;
        (Some(bar), Some(arr))
    } else {
        (None, None)
    };

    let viewport_rect = RectF::new(
        shell.main_rect.left,
        viewport_top,
        shell.main_rect.right,
        shell.main_rect.bottom.max(viewport_top),
    );
    let pad_x = if shell.sidebar_visible {
        OUTER_PAD_DIP
    } else {
        COMPACT_PAD_DIP
    };

    let split_preview = section == StudioSection::Appearance
        && shell.main_rect.width() >= STUDIO_SPLIT_BREAKPOINT_DIP;

    let inner_avail = (viewport_rect.width() - pad_x * 2.0 - SCROLLBAR_RESERVE_DIP).max(200.0);
    let content_total_w = inner_avail.min(STUDIO_MAX_WIDTH_DIP);
    let content_left = viewport_rect.left + pad_x + (inner_avail - content_total_w) * 0.5;

    let (left_x, left_w, preview_panel) = if split_preview {
        let preview_gap = 18.0;
        let preview_w = (content_total_w * 0.37).clamp(224.0, 290.0);
        let lw = (content_total_w - preview_w - preview_gap)
            .clamp(220.0, STUDIO_LEFT_MAX_WIDTH_DIP);
        let pair_w = lw + preview_gap + preview_w;
        let lx = viewport_rect.left + pad_x + (inner_avail - pair_w) * 0.5;
        let panel_top = viewport_rect.top + 10.0;
        let panel_h = (viewport_rect.height() - 26.0).clamp(260.0, 460.0);
        let panel = RectF::from_xywh(lx + lw + preview_gap, panel_top, preview_w, panel_h);
        (lx, lw, Some(panel))
    } else {
        let lw = content_total_w.min(STUDIO_LEFT_MAX_WIDTH_DIP + 60.0);
        let lx = content_left + (content_total_w - lw) * 0.5;
        (lx, lw, None)
    };

    let (preview_note_rect, preview_bubble_rect, preview_opacity_track) =
        if let Some(panel) = preview_panel {
            let note_w = (panel.width() - 62.0).clamp(120.0, 196.0);
            let note_h = (note_w * 0.90).clamp(112.0, 178.0);
            let note = RectF::from_xywh(panel.left + 16.0, panel.top + 66.0, note_w, note_h);
            let bubble = RectF::from_xywh(note.left + 6.0, note.bottom + 20.0, 48.0, 48.0);
            let slider = RectF::from_xywh(panel.right - 34.0, note.top + 16.0, 18.0, note_h - 32.0);
            (note, bubble, slider)
        } else {
            (ZERO_RECT, ZERO_RECT, ZERO_RECT)
        };

    // Pass 1: measure section content height for scroll clamping, then offset by `scroll_y`.
    let mut out = StudioViewLayout {
        shell,
        section,
        compact_segment_bar,
        compact_segments,
        viewport_rect,
        split_preview,
        preview_panel,
        preview_note_rect,
        preview_bubble_rect,
        preview_opacity_track,
        appearance_group: None,
        appearance_cards: [
            (AppearanceMode::Light, ZERO_RECT),
            (AppearanceMode::Dark, ZERO_RECT),
            (AppearanceMode::System, ZERO_RECT),
        ],
        appearance_header_rect: ZERO_RECT,
        theme_group: None,
        theme_swatches: [
            (THEME_IDS[0].to_string(), ZERO_RECT),
            (THEME_IDS[1].to_string(), ZERO_RECT),
            (THEME_IDS[2].to_string(), ZERO_RECT),
            (THEME_IDS[3].to_string(), ZERO_RECT),
            (THEME_IDS[4].to_string(), ZERO_RECT),
        ],
        border_group: None,
        border_segments: [
            (NoteBorderStyle::SoftMac, ZERO_RECT),
            (NoteBorderStyle::Classic, ZERO_RECT),
        ],
        font_size_group: None,
        font_size_segments: [
            (NoteFontSize::Small, ZERO_RECT),
            (NoteFontSize::Medium, ZERO_RECT),
            (NoteFontSize::Large, ZERO_RECT),
        ],
        opacity_group: None,
        opacity_slider_track: ZERO_RECT,
        opacity_apply_all_btn: ZERO_RECT,
        size_group: None,
        size_presets: [(0, ZERO_RECT), (1, ZERO_RECT), (2, ZERO_RECT)],
        width_minus: ZERO_RECT,
        width_plus: ZERO_RECT,
        width_value: ZERO_RECT,
        height_minus: ZERO_RECT,
        height_plus: ZERO_RECT,
        height_value: ZERO_RECT,
        startup_group: None,
        startup_row: ZERO_RECT,
        startup_toggle: ZERO_RECT,
        topmost_row: ZERO_RECT,
        topmost_toggle: ZERO_RECT,
        autohide_group: None,
        autohide_row: ZERO_RECT,
        autohide_toggle: ZERO_RECT,
        autohide_presets_bar: ZERO_RECT,
        autohide_presets: [
            (AUTO_HIDE_PRESETS[0], ZERO_RECT),
            (AUTO_HIDE_PRESETS[1], ZERO_RECT),
            (AUTO_HIDE_PRESETS[2], ZERO_RECT),
            (AUTO_HIDE_PRESETS[3], ZERO_RECT),
        ],
        autohide_minus: ZERO_RECT,
        autohide_plus: ZERO_RECT,
        autohide_value: ZERO_RECT,
        autohide_desc: ZERO_RECT,
        data_group: None,
        data_path_rect: ZERO_RECT,
        open_folder_btn: ZERO_RECT,
        shortcuts_group: None,
        shortcut_rows: [ZERO_RECT; 5],
        about_group: None,
        about_logo_rect: ZERO_RECT,
        about_title_rect: ZERO_RECT,
        about_version_rect: ZERO_RECT,
        about_desc_rect: ZERO_RECT,
        reset_defaults_btn: ZERO_RECT,
        content_height: 0.0,
        scroll_y: 0.0,
        max_scroll: 0.0,
        scrollbar_track: None,
        scrollbar_thumb: None,
    };

    let content_height = layout_studio_section_rects(&mut out, section, left_x, left_w, viewport_rect.top, 0.0);
    let scrollbar_right = viewport_rect.right;
    let (max_scroll, clamped_scroll, scrollbar_track, scrollbar_thumb) = compute_scrollbar(
        scrollbar_right,
        viewport_rect.top,
        viewport_rect.bottom,
        content_height,
        scroll_y,
    );
    if clamped_scroll.abs() > 0.01 {
        let _ = layout_studio_section_rects(
            &mut out,
            section,
            left_x,
            left_w,
            viewport_rect.top,
            clamped_scroll,
        );
    }

    out.content_height = content_height;
    out.scroll_y = clamped_scroll;
    out.max_scroll = max_scroll;
    out.scrollbar_track = scrollbar_track;
    out.scrollbar_thumb = scrollbar_thumb;
    out
}

fn layout_studio_section_rects(
    out: &mut StudioViewLayout,
    section: StudioSection,
    left_x: f32,
    left_w: f32,
    viewport_top: f32,
    scroll_y: f32,
) -> f32 {
    let mut y = viewport_top + 10.0 - scroll_y;
    let start_y = y;
    let inner_pad = 14.0;
    let group_gap = 12.0;

    match section {
        StudioSection::Appearance => {
            // Optional stacked live preview card when narrow (< STUDIO_SPLIT_BREAKPOINT_DIP).
            if !out.split_preview {
                let preview_h = 152.0;
                let note = RectF::from_xywh(left_x + 16.0, y + 38.0, 114.0, 96.0);
                let bubble = RectF::from_xywh(note.right + 18.0, note.top + 24.0, 44.0, 44.0);
                let slider = RectF::from_xywh(left_x + left_w - 38.0, y + 36.0, 18.0, 98.0);
                out.preview_panel = Some(RectF::from_xywh(left_x, y, left_w, preview_h));
                out.preview_note_rect = note;
                out.preview_bubble_rect = bubble;
                out.preview_opacity_track = slider;
                y += preview_h + group_gap;
            }

            // 1. Appearance Mode (Light / Dark / System thumbnails)
            let app_h = 112.0;
            let app_group = RectF::from_xywh(left_x, y, left_w, app_h);
            out.appearance_group = Some(app_group);
            out.appearance_header_rect = RectF::new(
                app_group.left + inner_pad,
                app_group.top + 10.0,
                app_group.right - inner_pad,
                app_group.top + 28.0,
            );
            let card_gap = 10.0;
            let card_w = ((left_w - inner_pad * 2.0 - card_gap * 2.0) / 3.0).max(58.0);
            let card_top = app_group.top + 34.0;
            let card_h = 64.0;
            out.appearance_cards = [
                (
                    AppearanceMode::Light,
                    RectF::from_xywh(app_group.left + inner_pad, card_top, card_w, card_h),
                ),
                (
                    AppearanceMode::Dark,
                    RectF::from_xywh(
                        app_group.left + inner_pad + card_w + card_gap,
                        card_top,
                        card_w,
                        card_h,
                    ),
                ),
                (
                    AppearanceMode::System,
                    RectF::from_xywh(
                        app_group.left + inner_pad + (card_w + card_gap) * 2.0,
                        card_top,
                        card_w,
                        card_h,
                    ),
                ),
            ];
            y += app_h + group_gap;

            // 2. Default Paper Theme swatches
            let theme_h = 66.0;
            let tg = RectF::from_xywh(left_x, y, left_w, theme_h);
            out.theme_group = Some(tg);
            let sw_gap = 8.0;
            let total_sw = SWATCH_SIZE * 5.0 + sw_gap * 4.0;
            let sw_start_x = (tg.right - inner_pad - total_sw).max(tg.left + inner_pad + 100.0);
            let sw_top = tg.center_y() - SWATCH_SIZE * 0.5;
            for (i, theme_id) in THEME_IDS.iter().enumerate() {
                out.theme_swatches[i] = (
                    (*theme_id).to_string(),
                    RectF::from_xywh(
                        sw_start_x + i as f32 * (SWATCH_SIZE + sw_gap),
                        sw_top,
                        SWATCH_SIZE,
                        SWATCH_SIZE,
                    ),
                );
            }
            y += theme_h + group_gap;

            // 3. Note Border Style (2-way Segmented Control)
            let border_h = 56.0;
            let bg = RectF::from_xywh(left_x, y, left_w, border_h);
            out.border_group = Some(bg);
            let seg_w = (left_w * 0.44).clamp(112.0, 168.0);
            let seg_bar = RectF::from_xywh(
                bg.right - inner_pad - seg_w,
                bg.center_y() - 14.0,
                seg_w,
                28.0,
            );
            let half = (seg_bar.width() - 6.0) * 0.5;
            out.border_segments = [
                (
                    NoteBorderStyle::SoftMac,
                    RectF::from_xywh(seg_bar.left + 3.0, seg_bar.top + 3.0, half, seg_bar.height() - 6.0),
                ),
                (
                    NoteBorderStyle::Classic,
                    RectF::from_xywh(
                        seg_bar.left + 3.0 + half,
                        seg_bar.top + 3.0,
                        half,
                        seg_bar.height() - 6.0,
                    ),
                ),
            ];
            y += border_h + group_gap;

            // 3b. Editor Font Size (Nhỏ / Vừa / Lớn)
            let font_h = 54.0;
            let fg = RectF::from_xywh(left_x, y, left_w, font_h);
            out.font_size_group = Some(fg);
            let fseg_w = (left_w * 0.48).clamp(150.0, 210.0);
            let fseg_bar = RectF::from_xywh(
                fg.right - inner_pad - fseg_w,
                fg.center_y() - 14.0,
                fseg_w,
                28.0,
            );
            let third = (fseg_bar.width() - 6.0) / 3.0;
            out.font_size_segments = [
                (
                    NoteFontSize::Small,
                    RectF::from_xywh(fseg_bar.left + 3.0, fseg_bar.top + 3.0, third, fseg_bar.height() - 6.0),
                ),
                (
                    NoteFontSize::Medium,
                    RectF::from_xywh(
                        fseg_bar.left + 3.0 + third,
                        fseg_bar.top + 3.0,
                        third,
                        fseg_bar.height() - 6.0,
                    ),
                ),
                (
                    NoteFontSize::Large,
                    RectF::from_xywh(
                        fseg_bar.left + 3.0 + third * 2.0,
                        fseg_bar.top + 3.0,
                        third,
                        fseg_bar.height() - 6.0,
                    ),
                ),
            ];
            y += font_h + group_gap;

            // 4. Default Opacity (horizontal macOS slider — new notes only; each note adjusts individually)
            let op_h = 98.0;
            let og = RectF::from_xywh(left_x, y, left_w, op_h);
            out.opacity_group = Some(og);
            out.opacity_slider_track = RectF::from_xywh(
                og.left + inner_pad,
                og.top + 42.0,
                (og.width() - inner_pad * 2.0).max(80.0),
                22.0,
            );
            out.opacity_apply_all_btn = ZERO_RECT;
            y += op_h + group_gap;

            // 5. Default Note Size (3 Presets + Width / Height Steppers)
            let sz_h = 166.0;
            let sg = RectF::from_xywh(left_x, y, left_w, sz_h);
            out.size_group = Some(sg);
            let seg_bar_w = (left_w - inner_pad * 2.0).max(120.0);
            let seg_top = sg.top + 36.0;
            let seg_item_w = (seg_bar_w - 6.0) / NOTE_SIZE_PRESETS.len() as f32;
            for (i, slot) in out
                .size_presets
                .iter_mut()
                .enumerate()
                .take(NOTE_SIZE_PRESETS.len())
            {
                *slot = (
                    i,
                    RectF::from_xywh(
                        sg.left + inner_pad + 3.0 + i as f32 * seg_item_w,
                        seg_top + 3.0,
                        seg_item_w,
                        24.0,
                    ),
                );
            }
            let row1_cy = sg.top + 96.0;
            let row2_cy = sg.top + 140.0;
            let right_end = sg.right - inner_pad;
            let make_stepper = |cy: f32| {
                let plus = RectF::from_xywh(
                    right_end - STEPPER_BTN_SIZE,
                    cy - STEPPER_BTN_SIZE * 0.5,
                    STEPPER_BTN_SIZE,
                    STEPPER_BTN_SIZE,
                );
                let val = RectF::from_xywh(plus.left - STEPPER_VAL_W, plus.top, STEPPER_VAL_W, STEPPER_BTN_SIZE);
                let minus = RectF::from_xywh(val.left - STEPPER_BTN_SIZE, plus.top, STEPPER_BTN_SIZE, STEPPER_BTN_SIZE);
                (minus, val, plus)
            };
            let (wm, wv, wp) = make_stepper(row1_cy);
            let (hm, hv, hp) = make_stepper(row2_cy);
            out.width_minus = wm;
            out.width_value = wv;
            out.width_plus = wp;
            out.height_minus = hm;
            out.height_value = hv;
            out.height_plus = hp;
            y += sz_h;
        }
        StudioSection::Behavior => {
            // 1. General toggles (Launch on startup + Always on top)
            let gen_h = 104.0;
            let gg = RectF::from_xywh(left_x, y, left_w, gen_h);
            out.startup_group = Some(gg);
            out.startup_row = RectF::from_xywh(gg.left, gg.top, gg.width(), 52.0);
            out.startup_toggle = RectF::from_xywh(
                gg.right - inner_pad - TOGGLE_W,
                out.startup_row.center_y() - TOGGLE_H * 0.5,
                TOGGLE_W,
                TOGGLE_H,
            );
            out.topmost_row = RectF::from_xywh(gg.left, gg.top + 52.0, gg.width(), 52.0);
            out.topmost_toggle = RectF::from_xywh(
                gg.right - inner_pad - TOGGLE_W,
                out.topmost_row.center_y() - TOGGLE_H * 0.5,
                TOGGLE_W,
                TOGGLE_H,
            );
            y += gen_h + group_gap;

            // 2. Smart Auto-Hide
            let ah_h = 204.0;
            let ag = RectF::from_xywh(left_x, y, left_w, ah_h);
            out.autohide_group = Some(ag);
            out.autohide_row = RectF::from_xywh(ag.left, ag.top, ag.width(), 56.0);
            out.autohide_toggle = RectF::from_xywh(
                ag.right - inner_pad - TOGGLE_W,
                out.autohide_row.center_y() - TOGGLE_H * 0.5,
                TOGGLE_W,
                TOGGLE_H,
            );
            let bar = RectF::from_xywh(
                ag.left + inner_pad,
                out.autohide_row.bottom + 8.0,
                ag.width() - inner_pad * 2.0,
                32.0,
            );
            out.autohide_presets_bar = bar;
            let seg_w = (bar.width() - 6.0) / AUTO_HIDE_PRESETS.len() as f32;
            for (i, mins) in AUTO_HIDE_PRESETS.iter().enumerate() {
                out.autohide_presets[i] = (
                    *mins,
                    RectF::from_xywh(bar.left + 3.0 + i as f32 * seg_w, bar.top + 3.0, seg_w, bar.height() - 6.0),
                );
            }
            let step_cy = bar.bottom + 28.0;
            let plus = RectF::from_xywh(
                ag.right - inner_pad - STEPPER_BTN_SIZE,
                step_cy - STEPPER_BTN_SIZE * 0.5,
                STEPPER_BTN_SIZE,
                STEPPER_BTN_SIZE,
            );
            let val = RectF::from_xywh(plus.left - STEPPER_VAL_W, plus.top, STEPPER_VAL_W, STEPPER_BTN_SIZE);
            let minus = RectF::from_xywh(val.left - STEPPER_BTN_SIZE, plus.top, STEPPER_BTN_SIZE, STEPPER_BTN_SIZE);
            out.autohide_minus = minus;
            out.autohide_value = val;
            out.autohide_plus = plus;
            out.autohide_desc = RectF::new(
                ag.left + inner_pad,
                step_cy + 22.0,
                ag.right - inner_pad,
                ag.bottom - 10.0,
            );
            y += ah_h;
        }
        StudioSection::DataAbout => {
            // 1. Data folder
            let data_h = 92.0;
            let dg = RectF::from_xywh(left_x, y, left_w, data_h);
            out.data_group = Some(dg);
            let btn_w = 104.0;
            out.open_folder_btn = RectF::from_xywh(
                dg.right - inner_pad - btn_w,
                dg.top + 46.0,
                btn_w,
                30.0,
            );
            out.data_path_rect = RectF::new(
                dg.left + inner_pad,
                dg.top + 44.0,
                (out.open_folder_btn.left - 10.0).max(dg.left + inner_pad + 40.0),
                dg.top + 78.0,
            );
            y += data_h + group_gap;

            // 2. Keyboard shortcuts (5 rows)
            let row_h = 34.0;
            let sc_h = 34.0 + row_h * 5.0;
            let scg = RectF::from_xywh(left_x, y, left_w, sc_h);
            out.shortcuts_group = Some(scg);
            for (i, slot) in out.shortcut_rows.iter_mut().enumerate() {
                *slot = RectF::from_xywh(
                    scg.left + inner_pad,
                    scg.top + 30.0 + i as f32 * row_h,
                    scg.width() - inner_pad * 2.0,
                    row_h,
                );
            }
            y += sc_h + group_gap;

            // 3. About card with Logo B
            let ab_h = 106.0;
            let abg = RectF::from_xywh(left_x, y, left_w, ab_h);
            out.about_group = Some(abg);
            let logo_sz = 56.0;
            out.about_logo_rect = RectF::from_xywh(
                abg.left + inner_pad,
                abg.center_y() - logo_sz * 0.5,
                logo_sz,
                logo_sz,
            );
            let tx = out.about_logo_rect.right + 14.0;
            let tr = abg.right - inner_pad;
            out.about_title_rect = RectF::new(tx, abg.top + 22.0, tr, abg.top + 46.0);
            out.about_version_rect = RectF::new(tx, abg.top + 46.0, tr, abg.top + 66.0);
            out.about_desc_rect = RectF::new(tx, abg.top + 66.0, tr, abg.bottom - 14.0);
            y += ab_h + group_gap;

            // 4. Reset defaults action button
            let reset_w = 204.0_f32.min(left_w);
            let reset_h = 34.0;
            out.reset_defaults_btn = RectF::from_xywh(left_x, y, reset_w, reset_h);
            y += reset_h;
        }
    }

    (y - start_y) + 28.0
}

/// Maps a client DIP `y` coordinate on a vertical opacity slider track to `MIN_OPACITY..=255`.
/// Top of track = `255` (opaque), bottom = `MIN_OPACITY`.
pub fn opacity_from_vertical_slider(y_dip: f32, track: RectF) -> u8 {
    let h = track.height();
    if h <= 0.0 || !y_dip.is_finite() {
        return u8::MAX;
    }
    let ratio = ((track.bottom - y_dip) / h).clamp(0.0, 1.0);
    rinotes_core::settings::opacity_from_ratio(ratio)
}

/// Maps a client DIP `x` coordinate on a horizontal opacity slider track to `MIN_OPACITY..=255`.
/// Left of track = `MIN_OPACITY`, right = `255` (opaque).
pub fn opacity_from_horizontal_slider(x_dip: f32, track: RectF) -> u8 {
    let w = track.width();
    if w <= 0.0 || !x_dip.is_finite() {
        return u8::MAX;
    }
    let ratio = ((x_dip - track.left) / w).clamp(0.0, 1.0);
    rinotes_core::settings::opacity_from_ratio(ratio)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridKeyDir {
    Up,
    Down,
    Left,
    Right,
}

/// Computes the next selected card index for arrow-key navigation in the responsive notes grid.
pub fn next_grid_selection_index(
    current: Option<usize>,
    len: usize,
    cols: usize,
    dir: GridKeyDir,
) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let cols = cols.max(1);
    let idx = match current {
        Some(i) if i < len => i,
        _ => return Some(0),
    };
    let next = match dir {
        GridKeyDir::Left => idx.saturating_sub(1),
        GridKeyDir::Right => (idx + 1).min(len - 1),
        GridKeyDir::Up => idx.saturating_sub(cols),
        GridKeyDir::Down => (idx + cols).min(len - 1),
    };
    Some(next)
}

/// Adjusts vertical scroll offset minimally so `[item_top, item_bottom]` sits inside `[viewport_top, viewport_bottom]`.
pub fn compute_scroll_into_view(
    current_scroll: f32,
    viewport_top: f32,
    viewport_bottom: f32,
    item_top: f32,
    item_bottom: f32,
    max_scroll: f32,
) -> f32 {
    let mut next = current_scroll;
    let margin = 12.0;
    if item_top < viewport_top + margin {
        next -= (viewport_top + margin) - item_top;
    } else if item_bottom > viewport_bottom - margin {
        next += item_bottom - (viewport_bottom - margin);
    }
    next.clamp(0.0, max_scroll.max(0.0))
}

fn hit_test_shell(shell: &WorkspaceShellLayout, x: f32, y: f32) -> ManagerHit {
    if let Some(sb) = &shell.sidebar {
        if sb.search_clear_btn.is_some_and(|r| r.contains(x, y)) {
            return ManagerHit::ClearSearch;
        }
        if sb.search_box_rect.contains(x, y) {
            return ManagerHit::SearchBox;
        }
        for (filter, rect, _) in &sb.filter_rows {
            if rect.contains(x, y) {
                return ManagerHit::SelectFilter(*filter);
            }
        }
        for (sec, rect) in &sb.studio_rows {
            if rect.contains(x, y) {
                return ManagerHit::SelectStudioSection(*sec);
            }
        }
    }

    if shell.sidebar_toggle_btn.width() > 0.0 && shell.sidebar_toggle_btn.contains(x, y) {
        return ManagerHit::ToggleSidebar;
    }
    if shell.new_note_btn.is_some_and(|r| r.contains(x, y)) {
        return ManagerHit::NewNote;
    }
    if shell.toggle_all_btn.is_some_and(|r| r.contains(x, y)) {
        return ManagerHit::ToggleAllNotes;
    }
    if shell.settings_btn.is_some_and(|r| r.contains(x, y)) {
        return ManagerHit::OpenSettings;
    }
    if shell.back_btn.is_some_and(|r| r.contains(x, y)) {
        return ManagerHit::BackToNotes;
    }
    ManagerHit::None
}

pub fn hit_test_notes(layout: &NotesViewLayout, x: f32, y: f32) -> ManagerHit {
    let shell_hit = hit_test_shell(&layout.shell, x, y);
    if shell_hit != ManagerHit::None {
        return shell_hit;
    }
    if layout.compact_search_clear.is_some_and(|r| r.contains(x, y)) {
        return ManagerHit::ClearSearch;
    }
    if layout.compact_search_box.is_some_and(|r| r.contains(x, y)) {
        return ManagerHit::SearchBox;
    }
    if let Some(chips) = &layout.compact_filter_chips {
        for (f, rect, _) in chips {
            if rect.contains(x, y) {
                return ManagerHit::SelectFilter(*f);
            }
        }
    }
    if layout.scrollbar_thumb.is_some_and(|r| r.contains(x, y)) {
        return ManagerHit::ScrollbarThumb;
    }
    if layout.scrollbar_track.is_some_and(|r| r.contains(x, y)) {
        return ManagerHit::ScrollbarTrack;
    }
    if layout.viewport_rect.contains(x, y) {
        if layout.empty_cta_btn.is_some_and(|r| r.contains(x, y)) {
            return ManagerHit::EmptyStateAction;
        }
        for card in layout.cards.iter().rev() {
            if !card.rect.contains(x, y) {
                continue;
            }
            if card.more_btn.contains(x, y) {
                return ManagerHit::CardMore(card.note_id.clone());
            }
            if card.toggle_vis_btn.contains(x, y) {
                return ManagerHit::CardToggleVisibility(card.note_id.clone());
            }
            if card.color_btn.contains(x, y) {
                return ManagerHit::CardColor(card.note_id.clone());
            }
            return ManagerHit::CardBody(card.note_id.clone());
        }
    }
    ManagerHit::None
}

pub fn hit_test_studio(layout: &StudioViewLayout, x: f32, y: f32) -> ManagerHit {
    let shell_hit = hit_test_shell(&layout.shell, x, y);
    if shell_hit != ManagerHit::None {
        return shell_hit;
    }
    if let Some(segs) = &layout.compact_segments {
        for (sec, rect) in segs {
            if rect.contains(x, y) {
                return ManagerHit::SelectStudioSection(*sec);
            }
        }
    }
    if layout.scrollbar_thumb.is_some_and(|r| r.contains(x, y)) {
        return ManagerHit::ScrollbarThumb;
    }
    if layout.scrollbar_track.is_some_and(|r| r.contains(x, y)) {
        return ManagerHit::ScrollbarTrack;
    }
    if layout.section == StudioSection::Appearance
        && layout.split_preview
        && layout.preview_panel.is_some_and(|p| p.contains(x, y))
    {
        if layout.preview_opacity_track.contains(x, y) {
            return ManagerHit::PreviewOpacitySlider;
        }
        if layout.preview_note_rect.contains(x, y) {
            return ManagerHit::PreviewNoteCard;
        }
        return ManagerHit::None;
    }
    if !layout.viewport_rect.contains(x, y) {
        return ManagerHit::None;
    }

    match layout.section {
        StudioSection::Appearance => {
            if !layout.split_preview && layout.preview_panel.is_some() {
                if layout.preview_opacity_track.contains(x, y) {
                    return ManagerHit::PreviewOpacitySlider;
                }
                if layout.preview_note_rect.contains(x, y) {
                    return ManagerHit::PreviewNoteCard;
                }
            }
            for (mode, rect) in &layout.appearance_cards {
                if rect.contains(x, y) {
                    return ManagerHit::SettingAppearance(*mode);
                }
            }
            for (theme_id, rect) in &layout.theme_swatches {
                if rect.contains(x, y) {
                    return ManagerHit::SettingTheme(theme_id.clone());
                }
            }
            for (style, rect) in &layout.border_segments {
                if rect.contains(x, y) {
                    return ManagerHit::SettingBorderStyle(*style);
                }
            }
            for (font_size, rect) in &layout.font_size_segments {
                if rect.contains(x, y) {
                    return ManagerHit::SettingFontSize(*font_size);
                }
            }
            if layout.opacity_slider_track.contains(x, y) {
                return ManagerHit::SettingOpacitySlider;
            }
            for (idx, rect) in &layout.size_presets {
                if rect.contains(x, y) {
                    return ManagerHit::SettingSizePreset(*idx);
                }
            }
            if layout.width_minus.contains(x, y) {
                return ManagerHit::SettingWidthMinus;
            }
            if layout.width_plus.contains(x, y) {
                return ManagerHit::SettingWidthPlus;
            }
            if layout.height_minus.contains(x, y) {
                return ManagerHit::SettingHeightMinus;
            }
            if layout.height_plus.contains(x, y) {
                return ManagerHit::SettingHeightPlus;
            }
        }
        StudioSection::Behavior => {
            if layout.startup_row.contains(x, y) || layout.startup_toggle.contains(x, y) {
                return ManagerHit::SettingStartupToggle;
            }
            if layout.topmost_row.contains(x, y) || layout.topmost_toggle.contains(x, y) {
                return ManagerHit::SettingTopmostToggle;
            }
            if layout.autohide_row.contains(x, y) || layout.autohide_toggle.contains(x, y) {
                return ManagerHit::SettingAutoHideToggle;
            }
            for (mins, rect) in &layout.autohide_presets {
                if rect.contains(x, y) {
                    return ManagerHit::SettingAutoHidePreset(*mins);
                }
            }
            if layout.autohide_minus.contains(x, y) {
                return ManagerHit::SettingAutoHideMinus;
            }
            if layout.autohide_plus.contains(x, y) {
                return ManagerHit::SettingAutoHidePlus;
            }
        }
        StudioSection::DataAbout => {
            if layout.open_folder_btn.contains(x, y) {
                return ManagerHit::OpenDataFolder;
            }
            if layout.reset_defaults_btn.contains(x, y) {
                return ManagerHit::ResetDefaults;
            }
        }
    }
    ManagerHit::None
}

/// Layout geometry for the centered macOS-style confirmation sheet inside the manager window.
#[derive(Debug, Clone, PartialEq)]
pub struct ConfirmModalLayout {
    pub backdrop: RectF,
    pub card: RectF,
    pub icon_center: (f32, f32),
    pub icon_radius: f32,
    pub title_rect: RectF,
    pub body_rect: RectF,
    pub cancel_btn: RectF,
    pub confirm_btn: RectF,
}

/// Computes the centered confirmation modal geometry in DIPs, adapting cleanly to narrow windows.
pub fn compute_confirm_modal_layout(w: f32, h: f32, body_line_estimate: usize) -> ConfirmModalLayout {
    let safe_w = w.max(240.0);
    let safe_h = h.max(240.0);
    let card_w = (safe_w - 40.0).clamp(240.0, 396.0);
    let lines = body_line_estimate.clamp(1, 5) as f32;
    let body_h = (lines * 18.0 + 6.0).clamp(36.0, 108.0);
    let pad_x = 24.0;
    let pad_top = 24.0;
    let pad_bottom = 20.0;
    let icon_r = 22.0;
    let title_h = 24.0;
    let btn_h = 34.0;
    let gap_icon_title = 14.0;
    let gap_title_body = 8.0;
    let gap_body_btns = 22.0;

    let card_h = (pad_top + icon_r * 2.0 + gap_icon_title + title_h + gap_title_body + body_h + gap_body_btns + btn_h + pad_bottom)
        .min((safe_h - 32.0).max(180.0));
    let left = (safe_w - card_w) * 0.5;
    let top = (safe_h - card_h) * 0.5;
    let card = RectF::from_xywh(left, top, card_w, card_h);

    let icon_center = (card.center_x(), top + pad_top + icon_r);
    let title_top = icon_center.1 + icon_r + gap_icon_title;
    let title_rect = RectF::from_xywh(left + pad_x, title_top, card_w - pad_x * 2.0, title_h);
    let body_top = title_rect.bottom + gap_title_body;
    let btn_top = card.bottom - pad_bottom - btn_h;
    let actual_body_h = (btn_top - gap_body_btns - body_top).max(24.0);
    let body_rect = RectF::from_xywh(left + pad_x, body_top, card_w - pad_x * 2.0, actual_body_h);

    let btn_gap = 10.0;
    let btn_w = (card_w - pad_x * 2.0 - btn_gap) * 0.5;
    let cancel_btn = RectF::from_xywh(left + pad_x, btn_top, btn_w, btn_h);
    let confirm_btn = RectF::from_xywh(cancel_btn.right + btn_gap, btn_top, btn_w, btn_h);

    ConfirmModalLayout {
        backdrop: RectF::from_xywh(0.0, 0.0, safe_w, safe_h),
        card,
        icon_center,
        icon_radius: icon_r,
        title_rect,
        body_rect,
        cancel_btn,
        confirm_btn,
    }
}

/// Estimates wrapped line count for modal body copy (rough heuristic at ~44 chars per line).
pub fn estimate_modal_body_lines(message: &str) -> usize {
    message
        .split('\n')
        .map(|para| {
            let chars = para.chars().count();
            if chars == 0 { 1 } else { chars.div_ceil(44) }
        })
        .sum::<usize>()
        .clamp(2, 5)
}

pub fn hit_test_confirm_modal(layout: &ConfirmModalLayout, x: f32, y: f32) -> ManagerHit {
    if layout.confirm_btn.contains(x, y) {
        ManagerHit::ModalConfirm
    } else if layout.cancel_btn.contains(x, y) {
        ManagerHit::ModalCancel
    } else if layout.card.contains(x, y) {
        ManagerHit::None
    } else {
        ManagerHit::ModalBackdrop
    }
}

/// Layout geometry for the floating bottom-center toast banner inside the manager window.
#[derive(Debug, Clone, PartialEq)]
pub struct ToastLayout {
    pub card: RectF,
    pub icon_center: (f32, f32),
    pub icon_radius: f32,
    pub text_rect: RectF,
    pub close_btn: RectF,
}

/// Computes the floating toast banner geometry anchored above the bottom edge of the window.
pub fn compute_toast_layout(w: f32, h: f32, message: &str) -> ToastLayout {
    let safe_w = w.max(240.0);
    let safe_h = h.max(200.0);
    let max_w = (safe_w - 36.0).clamp(220.0, 500.0);
    let chars = message.chars().count();
    let has_newline = message.contains('\n');
    let ideal_w = (chars as f32 * 6.8 + 86.0).clamp(230.0, max_w);
    let line_chars = ((ideal_w - 86.0) / 6.5).max(20.0) as usize;
    let lines = if has_newline {
        message
            .split('\n')
            .map(|p| p.chars().count().max(1).div_ceil(line_chars))
            .sum::<usize>()
    } else {
        chars.max(1).div_ceil(line_chars)
    }
    .clamp(1, 4);

    let card_h = match lines {
        1 => 42.0,
        2 => 58.0,
        3 => 74.0,
        _ => 90.0,
    };
    let card_w = ideal_w.min(max_w);
    let left = (safe_w - card_w) * 0.5;
    let bottom = (safe_h - 18.0).max(card_h + 12.0);
    let top = bottom - card_h;
    let card = RectF::from_xywh(left, top, card_w, card_h);

    let icon_r = 10.0;
    let icon_center = (left + 22.0, card.center_y());
    let close_size = 24.0;
    let close_btn = RectF::from_xywh(
        card.right - 8.0 - close_size,
        card.center_y() - close_size * 0.5,
        close_size,
        close_size,
    );
    let text_rect = RectF::new(
        icon_center.0 + icon_r + 10.0,
        card.top + 8.0,
        close_btn.left - 6.0,
        card.bottom - 8.0,
    );

    ToastLayout {
        card,
        icon_center,
        icon_radius: icon_r,
        text_rect,
        close_btn,
    }
}

pub fn hit_test_toast(layout: &ToastLayout, x: f32, y: f32) -> Option<ManagerHit> {
    if layout.close_btn.contains(x, y) {
        Some(ManagerHit::ToastClose)
    } else if layout.card.contains(x, y) {
        Some(ManagerHit::ToastBody)
    } else {
        None
    }
}

/// Layout geometry for the floating Light/Dark-synchronized card context menu popover.
#[derive(Debug, Clone, PartialEq)]
pub struct ContextMenuLayout {
    pub card: RectF,
    pub item_rects: Vec<RectF>,
    pub separator_y: Option<f32>,
}

/// Computes a viewport-clamped floating context menu anchored near `(anchor_x, anchor_y)`.
pub fn compute_context_menu_layout(
    w: f32,
    h: f32,
    anchor_x: f32,
    anchor_y: f32,
    item_count: usize,
    separator_before: Option<usize>,
) -> ContextMenuLayout {
    let menu_w = 188.0_f32.min((w - 16.0).max(120.0));
    let pad_y = 6.0;
    let row_h = 32.0;
    let sep_h = 9.0;
    let has_sep = separator_before.is_some_and(|i| i > 0 && i < item_count);
    let menu_h = pad_y * 2.0 + item_count as f32 * row_h + if has_sep { sep_h } else { 0.0 };

    let margin = 8.0;
    let mut left = anchor_x;
    if left + menu_w > w - margin {
        left = (anchor_x - menu_w).max(margin);
    }
    left = left.clamp(margin, (w - menu_w - margin).max(margin));

    let mut top = anchor_y;
    if top + menu_h > h - margin {
        top = (anchor_y - menu_h).max(margin);
    }
    top = top.clamp(margin, (h - menu_h - margin).max(margin));

    let card = RectF::from_xywh(left, top, menu_w, menu_h);
    let mut item_rects = Vec::with_capacity(item_count);
    let mut y = top + pad_y;
    let mut separator_y = None;
    for i in 0..item_count {
        if has_sep && separator_before == Some(i) {
            separator_y = Some(y + sep_h * 0.5);
            y += sep_h;
        }
        item_rects.push(RectF::from_xywh(left + 5.0, y, menu_w - 10.0, row_h));
        y += row_h;
    }

    ContextMenuLayout {
        card,
        item_rects,
        separator_y,
    }
}

pub fn hit_test_context_menu(layout: &ContextMenuLayout, x: f32, y: f32) -> ManagerHit {
    for (idx, rect) in layout.item_rects.iter().enumerate() {
        if rect.contains(x, y) {
            return ManagerHit::ContextMenuItem(idx);
        }
    }
    if layout.card.contains(x, y) {
        ManagerHit::None
    } else {
        ManagerHit::ContextMenuBackdrop
    }
}

#[cfg(test)]
mod tests {
    use rinotes_core::model::{NoteKind, NoteRect, NoteStyle};

    use super::*;

    fn sample_note(id: &str, content: &str, vis: Visibility) -> Note {
        Note {
            id: id.to_string(),
            content: content.to_string(),
            created_at: 100,
            updated_at: 100,
            rect: NoteRect {
                x: 10,
                y: 10,
                width: 280,
                height: 260,
            },
            visibility: vis,
            was_rolled_up: false,
            was_bubble: false,
            auto_bubbled: false,
            always_on_top: true,
            style: NoteStyle::default(),
            kind: NoteKind::PlainText,
            checklist: Vec::new(),
        }
    }

    #[test]
    fn responsive_columns_and_sidebar_adapt_from_narrow_to_maximized() {
        let notes = vec![
            sample_note("1", "Một\nDòng phụ", Visibility::Expanded),
            sample_note("2", "Hai\nNội dung dài hơn chút", Visibility::Bubble),
            sample_note("3", "Ba", Visibility::Hidden),
            sample_note("4", "Bốn", Visibility::Expanded),
        ];

        let narrow = compute_notes_view(420.0, 560.0, &notes, VisibilityFilter::All, false, 0.0, true, None);
        assert!(!narrow.shell.sidebar_visible);
        assert_eq!(narrow.columns, 1);
        assert!(narrow.compact_search_box.is_some());
        assert!(narrow.compact_filter_chips.is_some());
        assert!(narrow.shell.settings_btn.is_some());

        let medium = compute_notes_view(920.0, 640.0, &notes, VisibilityFilter::All, false, 0.0, true, None);
        assert!(medium.shell.sidebar_visible);
        assert_eq!(medium.columns, 2);
        assert!(medium.compact_search_box.is_none());
        assert!(medium.shell.settings_btn.is_none());

        let wide = compute_notes_view(1440.0, 900.0, &notes, VisibilityFilter::All, false, 0.0, true, None);
        assert!(wide.shell.sidebar_visible);
        assert_eq!(wide.columns, 3);
        let max_card_r = wide.cards.iter().map(|c| c.rect.right).fold(0.0_f32, f32::max);
        assert!(max_card_r <= wide.shell.main_rect.right);

        // Forced collapse override works on wide window, ignored below force-hide breakpoint.
        assert!(!resolve_sidebar_visible(920.0, Some(false)));
        assert!(!resolve_sidebar_visible(500.0, Some(true)));
        assert!(resolve_sidebar_visible(600.0, Some(true)));
    }

    #[test]
    fn studio_view_splits_preview_when_wide_and_hits_all_controls() {
        let wide_app = compute_studio_view(920.0, 640.0, StudioSection::Appearance, 0.0, None, false, [3, 2, 1, 0]);
        assert!(wide_app.split_preview);
        assert!(wide_app.preview_panel.is_some());
        let (mode, light_r) = wide_app.appearance_cards[0];
        assert_eq!(mode, AppearanceMode::Light);
        assert_eq!(
            hit_test_studio(&wide_app, light_r.center_x(), light_r.center_y()),
            ManagerHit::SettingAppearance(AppearanceMode::Light)
        );
        assert_eq!(
            hit_test_studio(
                &wide_app,
                wide_app.font_size_segments[2].1.center_x(),
                wide_app.font_size_segments[2].1.center_y()
            ),
            ManagerHit::SettingFontSize(NoteFontSize::Large)
        );
        assert_eq!(
            hit_test_studio(
                &wide_app,
                wide_app.opacity_slider_track.center_x(),
                wide_app.opacity_slider_track.center_y()
            ),
            ManagerHit::SettingOpacitySlider
        );
        assert_eq!(
            hit_test_studio(
                &wide_app,
                wide_app.border_segments[1].1.center_x(),
                wide_app.border_segments[1].1.center_y()
            ),
            ManagerHit::SettingBorderStyle(NoteBorderStyle::Classic)
        );

        let narrow_app = compute_studio_view(420.0, 560.0, StudioSection::Appearance, 0.0, None, false, [3, 2, 1, 0]);
        assert!(!narrow_app.split_preview);
        assert!(narrow_app.compact_segment_bar.is_some());
        assert!(narrow_app.preview_panel.is_some());

        let behavior = compute_studio_view(920.0, 640.0, StudioSection::Behavior, 0.0, None, false, [3, 2, 1, 0]);
        assert_eq!(
            hit_test_studio(&behavior, behavior.startup_toggle.center_x(), behavior.startup_toggle.center_y()),
            ManagerHit::SettingStartupToggle
        );
        assert_eq!(
            hit_test_studio(&behavior, behavior.autohide_presets[2].1.center_x(), behavior.autohide_presets[2].1.center_y()),
            ManagerHit::SettingAutoHidePreset(30)
        );

        let data = compute_studio_view(920.0, 640.0, StudioSection::DataAbout, 0.0, None, false, [3, 2, 1, 0]);
        assert_eq!(
            hit_test_studio(&data, data.open_folder_btn.center_x(), data.open_folder_btn.center_y()),
            ManagerHit::OpenDataFolder
        );
        assert_eq!(
            hit_test_studio(&data, data.reset_defaults_btn.center_x(), data.reset_defaults_btn.center_y()),
            ManagerHit::ResetDefaults
        );
        assert_eq!(
            hit_test_studio(
                &wide_app,
                wide_app.preview_opacity_track.center_x(),
                wide_app.preview_opacity_track.center_y()
            ),
            ManagerHit::PreviewOpacitySlider
        );
        assert_eq!(
            hit_test_studio(
                &wide_app,
                wide_app.preview_note_rect.center_x(),
                wide_app.preview_note_rect.center_y()
            ),
            ManagerHit::PreviewNoteCard
        );
    }

    #[test]
    fn horizontal_opacity_and_grid_navigation_helpers_behave_accurately() {
        let track = RectF::from_xywh(100.0, 20.0, 200.0, 22.0);
        assert_eq!(
            opacity_from_horizontal_slider(100.0, track),
            rinotes_core::settings::MIN_OPACITY
        );
        assert_eq!(opacity_from_horizontal_slider(300.0, track), 255);
        assert_eq!(opacity_from_horizontal_slider(50.0, track), rinotes_core::settings::MIN_OPACITY);
        assert_eq!(opacity_from_horizontal_slider(350.0, track), 255);

        assert_eq!(next_grid_selection_index(None, 0, 2, GridKeyDir::Down), None);
        assert_eq!(next_grid_selection_index(None, 5, 2, GridKeyDir::Down), Some(0));
        assert_eq!(next_grid_selection_index(Some(0), 5, 2, GridKeyDir::Right), Some(1));
        assert_eq!(next_grid_selection_index(Some(0), 5, 2, GridKeyDir::Down), Some(2));
        assert_eq!(next_grid_selection_index(Some(4), 5, 2, GridKeyDir::Up), Some(2));
        assert_eq!(next_grid_selection_index(Some(4), 5, 2, GridKeyDir::Right), Some(4));

        assert_eq!(compute_scroll_into_view(0.0, 100.0, 400.0, 420.0, 500.0, 300.0), 112.0);
        assert_eq!(compute_scroll_into_view(120.0, 100.0, 400.0, 80.0, 160.0, 300.0), 88.0);
    }

    #[test]
    fn notes_hit_test_resolves_card_actions_and_empty_cta() {
        let notes = vec![sample_note("a", "Tiêu đề\nNội dung", Visibility::Expanded)];
        let layout = compute_notes_view(920.0, 640.0, &notes, VisibilityFilter::All, false, 0.0, true, None);
        let card = &layout.cards[0];
        assert_eq!(
            hit_test_notes(&layout, card.more_btn.center_x(), card.more_btn.center_y()),
            ManagerHit::CardMore("a".into())
        );
        assert_eq!(
            hit_test_notes(&layout, card.color_btn.center_x(), card.color_btn.center_y()),
            ManagerHit::CardColor("a".into())
        );
        assert_eq!(
            hit_test_notes(&layout, card.toggle_vis_btn.center_x(), card.toggle_vis_btn.center_y()),
            ManagerHit::CardToggleVisibility("a".into())
        );

        let empty = compute_notes_view(920.0, 640.0, &[], VisibilityFilter::All, false, 0.0, false, None);
        let cta = empty.empty_cta_btn.expect("empty CTA button");
        assert_eq!(
            hit_test_notes(&empty, cta.center_x(), cta.center_y()),
            ManagerHit::EmptyStateAction
        );
    }

    #[test]
    fn format_note_timestamp_formats_vietnamese_relative_times() {
        assert_eq!(format_note_timestamp(1000, 1000), "Vừa xong");
        assert_eq!(format_note_timestamp(1000, 1180), "3 phút trước");
        assert_eq!(format_note_timestamp(1000, 8200), "2 giờ trước");
        assert_eq!(format_note_timestamp(1000, 173_800), "2 ngày trước");
    }

    #[test]
    fn confirm_modal_and_toast_layouts_hit_test_cleanly() {
        let modal = compute_confirm_modal_layout(920.0, 640.0, estimate_modal_body_lines("Bạn có chắc chắn muốn xóa vĩnh viễn \"Ghi chú\"?"));
        assert!(modal.card.left > 0.0 && modal.card.right < 920.0);
        assert_eq!(
            hit_test_confirm_modal(&modal, modal.confirm_btn.center_x(), modal.confirm_btn.center_y()),
            ManagerHit::ModalConfirm
        );
        assert_eq!(
            hit_test_confirm_modal(&modal, modal.cancel_btn.center_x(), modal.cancel_btn.center_y()),
            ManagerHit::ModalCancel
        );
        assert_eq!(hit_test_confirm_modal(&modal, 10.0, 10.0), ManagerHit::ModalBackdrop);
        assert_eq!(
            hit_test_confirm_modal(&modal, modal.card.center_x(), modal.title_rect.center_y()),
            ManagerHit::None
        );

        let toast = compute_toast_layout(920.0, 640.0, "Đã áp dụng độ trong suốt cho 3 ghi chú");
        assert!(toast.card.bottom < 640.0 && toast.card.top > 500.0);
        assert_eq!(
            hit_test_toast(&toast, toast.close_btn.center_x(), toast.close_btn.center_y()),
            Some(ManagerHit::ToastClose)
        );
        assert_eq!(
            hit_test_toast(&toast, toast.text_rect.center_x(), toast.text_rect.center_y()),
            Some(ManagerHit::ToastBody)
        );
        assert_eq!(hit_test_toast(&toast, 10.0, 10.0), None);
    }
}
