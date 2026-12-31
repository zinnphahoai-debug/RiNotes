use rinotes_core::model::Visibility;
use rinotes_core::settings::{
    AppSettings, AppearanceMode, NOTE_SIZE_PRESETS, NoteBorderStyle, NoteFontSize,
    opacity_to_percent, opacity_to_ratio,
};
use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_IGNORE, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F,
    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_PROPERTIES,
    D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_LINE_JOIN_ROUND,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_QUADRATIC_BEZIER_SEGMENT, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES, D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE, D2D1CreateFactory,
    ID2D1Bitmap, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1PathGeometry, ID2D1SolidColorBrush,
    ID2D1StrokeStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_ITALIC,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_MEDIUM,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
    DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP, DWriteCreateFactory, IDWriteFactory,
    IDWriteInlineObject, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::core::{HRESULT, Result, w};

use crate::mgr_layout::{
    CARD_ACCENT_BAR_DIP, CARD_FOOTER_HEIGHT_DIP, CARD_RADIUS_DIP, ConfirmModalLayout,
    ContextMenuLayout, ManagerHit, NotesViewLayout, RectF, SIDEBAR_RADIUS_DIP,
    STUDIO_GROUP_RADIUS_DIP, StickyCardLayout, StudioSection, StudioViewLayout, ToastLayout,
    VisibilityFilter, WorkspaceShellLayout, format_note_timestamp,
};
use crate::theme::{LOGO_64_BGRA, PaperPalette};

const D2DERR_RECREATE_TARGET: HRESULT = HRESULT(0x8899_000Cu32 as i32);

const fn rgb(r: u8, g: u8, b: u8) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }
}

const fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a,
    }
}

const fn with_alpha(color: D2D1_COLOR_F, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: color.r,
        g: color.g,
        b: color.b,
        a,
    }
}

const fn to_d2d_rect(r: RectF) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

const fn rounded(r: RectF, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: to_d2d_rect(r),
        radiusX: radius,
        radiusY: radius,
    }
}

const fn pt(x: f32, y: f32) -> Vector2 {
    Vector2 { x, y }
}

/// Semantic macOS-inspired Light and stepped Dark surface palette for Direct2D rendering.
#[derive(Clone, Copy)]
struct UiPalette {
    is_dark: bool,
    bg_canvas: D2D1_COLOR_F,
    bg_sidebar: D2D1_COLOR_F,
    bg_surface: D2D1_COLOR_F,
    bg_search: D2D1_COLOR_F,
    bg_control: D2D1_COLOR_F,
    bg_control_thumb: D2D1_COLOR_F,
    bg_hover: D2D1_COLOR_F,
    bg_press: D2D1_COLOR_F,
    bg_selected_row: D2D1_COLOR_F,
    bg_keycap: D2D1_COLOR_F,
    bg_preview_stage: D2D1_COLOR_F,
    bg_preview_doc: D2D1_COLOR_F,
    bg_preview_doc_bar: D2D1_COLOR_F,
    border_hairline: D2D1_COLOR_F,
    border_subtle: D2D1_COLOR_F,
    specular_top: D2D1_COLOR_F,
    shadow_soft: D2D1_COLOR_F,
    accent: D2D1_COLOR_F,
    accent_hover: D2D1_COLOR_F,
    accent_soft: D2D1_COLOR_F,
    accent_on_fill: D2D1_COLOR_F,
    text_primary: D2D1_COLOR_F,
    text_body: D2D1_COLOR_F,
    text_secondary: D2D1_COLOR_F,
    text_muted: D2D1_COLOR_F,
    success_bg: D2D1_COLOR_F,
    success_fg: D2D1_COLOR_F,
    toggle_on: D2D1_COLOR_F,
    dot_expanded: D2D1_COLOR_F,
    dot_bubble: D2D1_COLOR_F,
    dot_hidden: D2D1_COLOR_F,
}

impl UiPalette {
    const fn for_mode(is_dark: bool) -> Self {
        if is_dark {
            Self {
                is_dark: true,
                bg_canvas: rgb(0x1E, 0x1E, 0x1E),
                bg_sidebar: rgb(0x25, 0x25, 0x28),
                bg_surface: rgb(0x2C, 0x2C, 0x2E),
                bg_search: rgb(0x36, 0x36, 0x3A),
                bg_control: rgb(0x3A, 0x3A, 0x3D),
                bg_control_thumb: rgb(0x52, 0x52, 0x56),
                bg_hover: rgba(255, 255, 255, 0.07),
                bg_press: rgba(255, 255, 255, 0.13),
                bg_selected_row: rgba(242, 201, 76, 0.20),
                bg_keycap: rgb(0x3A, 0x3A, 0x3D),
                bg_preview_stage: rgb(0x24, 0x26, 0x2C),
                bg_preview_doc: rgb(0x31, 0x33, 0x3A),
                bg_preview_doc_bar: rgb(0x3C, 0x3F, 0x47),
                border_hairline: rgba(255, 255, 255, 0.08),
                border_subtle: rgba(255, 255, 255, 0.15),
                specular_top: rgba(255, 255, 255, 0.12),
                shadow_soft: rgba(0, 0, 0, 0.34),
                accent: rgb(0xF2, 0xC9, 0x4C),
                accent_hover: rgb(0xF7, 0xD6, 0x6E),
                accent_soft: rgba(242, 201, 76, 0.22),
                accent_on_fill: rgb(0x1C, 0x19, 0x17),
                text_primary: rgb(0xF5, 0xF5, 0xF7),
                text_body: rgb(0xE5, 0xE5, 0xEA),
                text_secondary: rgb(0xA1, 0xA1, 0xA6),
                text_muted: rgb(0x8E, 0x8E, 0x93),
                success_bg: rgba(48, 209, 88, 0.20),
                success_fg: rgb(0x4A, 0xDE, 0x80),
                toggle_on: rgb(0x30, 0xD1, 0x58),
                dot_expanded: rgb(0x30, 0xD1, 0x58),
                dot_bubble: rgb(0x60, 0xA5, 0xFA),
                dot_hidden: rgb(0x8E, 0x8E, 0x93),
            }
        } else {
            Self {
                is_dark: false,
                bg_canvas: rgb(0xF5, 0xF5, 0xF7),
                bg_sidebar: rgb(0xEB, 0xEB, 0xEF),
                bg_surface: rgb(0xFF, 0xFF, 0xFF),
                bg_search: rgb(0xE0, 0xE0, 0xE6),
                bg_control: rgb(0xE5, 0xE5, 0xEA),
                bg_control_thumb: rgb(0xFF, 0xFF, 0xFF),
                bg_hover: rgba(0, 0, 0, 0.055),
                bg_press: rgba(0, 0, 0, 0.10),
                bg_selected_row: rgba(217, 154, 0, 0.16),
                bg_keycap: rgb(0xF2, 0xF2, 0xF7),
                bg_preview_stage: rgb(0xE8, 0xEC, 0xF3),
                bg_preview_doc: rgb(0xFF, 0xFF, 0xFF),
                bg_preview_doc_bar: rgb(0xF1, 0xF3, 0xF7),
                border_hairline: rgba(0, 0, 0, 0.075),
                border_subtle: rgba(0, 0, 0, 0.13),
                specular_top: rgba(255, 255, 255, 0.85),
                shadow_soft: rgba(0, 0, 0, 0.08),
                accent: rgb(0xF2, 0xC9, 0x4C),
                accent_hover: rgb(0xE5, 0xB8, 0x35),
                accent_soft: rgba(242, 201, 76, 0.24),
                accent_on_fill: rgb(0x1C, 0x19, 0x17),
                text_primary: rgb(0x1D, 0x1D, 0x1F),
                text_body: rgb(0x3A, 0x3A, 0x3C),
                text_secondary: rgb(0x63, 0x63, 0x66),
                text_muted: rgb(0x86, 0x86, 0x8B),
                success_bg: rgb(0xE3, 0xF5, 0xE9),
                success_fg: rgb(0x15, 0x7A, 0x34),
                toggle_on: rgb(0x34, 0xC7, 0x59),
                dot_expanded: rgb(0x28, 0xA7, 0x45),
                dot_bubble: rgb(0x25, 0x63, 0xEB),
                dot_hidden: rgb(0x86, 0x86, 0x8B),
            }
        }
    }
}

#[derive(Clone, Copy)]
struct StickyCardColors {
    strip: D2D1_COLOR_F,
    body: D2D1_COLOR_F,
    border: D2D1_COLOR_F,
}

fn sticky_card_colors(theme: &str, is_dark: bool) -> StickyCardColors {
    if is_dark {
        match theme {
            "pastel_blue" => StickyCardColors {
                strip: rgb(0x60, 0xA5, 0xFA),
                body: rgb(0x1F, 0x29, 0x38),
                border: rgb(0x31, 0x42, 0x5B),
            },
            "pastel_mint" => StickyCardColors {
                strip: rgb(0x34, 0xD3, 0x99),
                body: rgb(0x1C, 0x30, 0x2B),
                border: rgb(0x2B, 0x4B, 0x42),
            },
            "pastel_pink" => StickyCardColors {
                strip: rgb(0xF4, 0x72, 0xB6),
                body: rgb(0x35, 0x22, 0x2B),
                border: rgb(0x52, 0x34, 0x43),
            },
            "pastel_white" => StickyCardColors {
                strip: rgb(0x9C, 0xA3, 0xAF),
                body: rgb(0x2C, 0x2C, 0x2E),
                border: rgb(0x43, 0x43, 0x47),
            },
            _ => StickyCardColors {
                strip: rgb(0xF2, 0xC9, 0x4C),
                body: rgb(0x33, 0x2F, 0x21),
                border: rgb(0x4D, 0x46, 0x2D),
            },
        }
    } else {
        match theme {
            "pastel_blue" => StickyCardColors {
                strip: rgb(0x6A, 0xA6, 0xF8),
                body: rgb(0xED, 0xF4, 0xFF),
                border: rgb(0xC5, 0xD9, 0xF8),
            },
            "pastel_mint" => StickyCardColors {
                strip: rgb(0x43, 0xC9, 0x9D),
                body: rgb(0xE8, 0xFA, 0xF3),
                border: rgb(0xB8, 0xE6, 0xD6),
            },
            "pastel_pink" => StickyCardColors {
                strip: rgb(0xF0, 0x8B, 0xB0),
                body: rgb(0xFE, 0xF0, 0xF5),
                border: rgb(0xF1, 0xC8, 0xD7),
            },
            "pastel_white" => StickyCardColors {
                strip: rgb(0xCB, 0xD5, 0xE1),
                body: rgb(0xFF, 0xFF, 0xFF),
                border: rgb(0xDE, 0xE2, 0xE6),
            },
            _ => StickyCardColors {
                strip: rgb(0xF2, 0xC9, 0x4C),
                body: rgb(0xFF, 0xF9, 0xDB),
                border: rgb(0xEA, 0xDF, 0xB0),
            },
        }
    }
}

/// Per-frame visual state supplied when painting the Sticky Notes Manager view.
#[derive(Debug)]
pub struct NotesRenderState<'a> {
    pub is_dark: bool,
    pub filter: VisibilityFilter,
    pub search_focused: bool,
    pub has_search_text: bool,
    pub hover: &'a ManagerHit,
    pub pressed: &'a ManagerHit,
    pub hovered_card: Option<&'a str>,
    pub selected_card: Option<&'a str>,
    pub total_notes_count: usize,
    pub now_secs: i64,
}

/// Per-frame visual state supplied when painting the Customization Studio view.
#[derive(Debug)]
pub struct StudioRenderState<'a> {
    pub is_dark: bool,
    pub settings: &'a AppSettings,
    pub data_dir_display: &'a str,
    pub saved_badge_visible: bool,
    pub has_search_text: bool,
    pub hover: &'a ManagerHit,
    pub pressed: &'a ManagerHit,
}

/// Semantic severity level for in-app floating toast banners.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Success,
    Info,
    Warning,
    Error,
}

/// Per-frame state for an active floating toast notification banner.
#[derive(Debug)]
pub struct ToastRenderState<'a> {
    pub kind: ToastKind,
    pub message: &'a str,
    pub layout: &'a ToastLayout,
}

/// Per-frame state for an active centered macOS-style confirmation sheet.
#[derive(Debug)]
pub struct ConfirmModalRenderState<'a> {
    pub title: &'a str,
    pub message: &'a str,
    pub cancel_label: &'a str,
    pub confirm_label: &'a str,
    pub confirm_focused: bool,
    pub is_destructive: bool,
    pub layout: &'a ConfirmModalLayout,
}

/// Vector icon displayed beside an item in the floating card context menu popover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextMenuIcon {
    Open,
    Bubble,
    Delete,
}

/// Render entry for a single row in the floating card context menu popover.
#[derive(Debug)]
pub struct ContextMenuItemRender<'a> {
    pub label: &'a str,
    pub icon: ContextMenuIcon,
    pub destructive: bool,
}

/// Per-frame state for an active floating Light/Dark context menu popover.
#[derive(Debug)]
pub struct ContextMenuRenderState<'a> {
    pub items: &'a [ContextMenuItemRender<'a>],
    pub layout: &'a ContextMenuLayout,
}

/// Optional overlays drawn on top of either Notes or Studio views.
#[derive(Debug, Default)]
pub struct OverlayRenderState<'a> {
    pub context_menu: Option<ContextMenuRenderState<'a>>,
    pub confirm_modal: Option<ConfirmModalRenderState<'a>>,
    pub toast: Option<ToastRenderState<'a>>,
}

struct TextFormats {
    brand: IDWriteTextFormat,
    toolbar_title: IDWriteTextFormat,
    toolbar_subtitle: IDWriteTextFormat,
    sidebar_heading: IDWriteTextFormat,
    sidebar_item: IDWriteTextFormat,
    sidebar_badge: IDWriteTextFormat,
    card_title: IDWriteTextFormat,
    card_body: IDWriteTextFormat,
    card_empty: IDWriteTextFormat,
    ui_medium: IDWriteTextFormat,
    ui_semibold: IDWriteTextFormat,
    ui_small: IDWriteTextFormat,
    ui_small_center: IDWriteTextFormat,
    ui_semibold_center: IDWriteTextFormat,
    empty_title: IDWriteTextFormat,
    empty_body: IDWriteTextFormat,
    toast_body: IDWriteTextFormat,
    preview_title_sm: IDWriteTextFormat,
    preview_title_md: IDWriteTextFormat,
    preview_title_lg: IDWriteTextFormat,
    preview_body_sm: IDWriteTextFormat,
    preview_body_md: IDWriteTextFormat,
    preview_body_lg: IDWriteTextFormat,
}

impl TextFormats {
    fn new(factory: &IDWriteFactory) -> Result<Self> {
        let make = |weight,
                    style,
                    size: f32,
                    wrap,
                    h_align,
                    v_align,
                    ellipsis|
         -> Result<IDWriteTextFormat> {
            // SAFETY: `factory` is a live DirectWrite factory; font family and locale are valid
            // NUL-terminated UTF-16 literals.
            let fmt = unsafe {
                factory.CreateTextFormat(
                    w!("Segoe UI"),
                    None,
                    weight,
                    style,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("vi-VN"),
                )?
            };
            // SAFETY: `fmt` is freshly constructed and valid for the duration of this call.
            unsafe {
                fmt.SetWordWrapping(wrap)?;
                fmt.SetTextAlignment(h_align)?;
                fmt.SetParagraphAlignment(v_align)?;
                if ellipsis {
                    let sign: IDWriteInlineObject = factory.CreateEllipsisTrimmingSign(&fmt)?;
                    let trimming = DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        delimiter: 0,
                        delimiterCount: 0,
                    };
                    fmt.SetTrimming(&trimming, &sign)?;
                }
            }
            Ok(fmt)
        };

        Ok(Self {
            brand: make(
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                15.5,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            toolbar_title: make(
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                15.5,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            toolbar_subtitle: make(
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                11.5,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            sidebar_heading: make(
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                11.5,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            sidebar_item: make(
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_FONT_STYLE_NORMAL,
                12.5,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            sidebar_badge: make(
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_FONT_STYLE_NORMAL,
                11.5,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_TRAILING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?,
            card_title: make(
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                13.5,
                DWRITE_WORD_WRAPPING_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                true,
            )?,
            card_body: make(
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                12.0,
                DWRITE_WORD_WRAPPING_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                true,
            )?,
            card_empty: make(
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_ITALIC,
                12.0,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            ui_medium: make(
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_FONT_STYLE_NORMAL,
                12.5,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            ui_semibold: make(
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                13.0,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            ui_small: make(
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                11.5,
                DWRITE_WORD_WRAPPING_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                true,
            )?,
            ui_small_center: make(
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_FONT_STYLE_NORMAL,
                11.5,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            ui_semibold_center: make(
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                12.5,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            empty_title: make(
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                15.5,
                DWRITE_WORD_WRAPPING_WRAP,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?,
            empty_body: make(
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                12.5,
                DWRITE_WORD_WRAPPING_WRAP,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                false,
            )?,
            toast_body: make(
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_FONT_STYLE_NORMAL,
                12.5,
                DWRITE_WORD_WRAPPING_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            preview_title_sm: make(
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                11.5,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            preview_title_md: make(
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                13.0,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            preview_title_lg: make(
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                14.5,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            preview_body_sm: make(
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                10.5,
                DWRITE_WORD_WRAPPING_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                true,
            )?,
            preview_body_md: make(
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                11.5,
                DWRITE_WORD_WRAPPING_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                true,
            )?,
            preview_body_lg: make(
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                13.0,
                DWRITE_WORD_WRAPPING_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                true,
            )?,
        })
    }
}

/// Hardware-accelerated Direct2D + DirectWrite renderer for the RiNotes Manager & Studio window.
pub struct D2dManagerRenderer {
    d2d_factory: ID2D1Factory,
    formats: TextFormats,
    round_stroke: ID2D1StrokeStyle,
    eye_geom: Option<ID2D1PathGeometry>,
    rt: Option<ID2D1HwndRenderTarget>,
    brush: Option<ID2D1SolidColorBrush>,
    logo_bitmap: Option<ID2D1Bitmap>,
    last_size: D2D_SIZE_U,
    last_dpi: u32,
}

impl D2dManagerRenderer {
    pub fn new() -> Result<Self> {
        // SAFETY: Single-threaded Direct2D factory used strictly on the UI thread.
        let d2d_factory: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        // SAFETY: Shared DirectWrite factory with default options.
        let dwrite_factory: IDWriteFactory =
            unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        let formats = TextFormats::new(&dwrite_factory)?;
        let stroke_props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            dashCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 2.0,
            ..Default::default()
        };
        // SAFETY: `d2d_factory` is live and `stroke_props` is fully initialized on the stack.
        let round_stroke = unsafe { d2d_factory.CreateStrokeStyle(&stroke_props, None)? };

        let eye_geom = build_centered_eye_geometry(&d2d_factory);

        Ok(Self {
            d2d_factory,
            formats,
            round_stroke,
            eye_geom,
            rt: None,
            brush: None,
            logo_bitmap: None,
            last_size: D2D_SIZE_U::default(),
            last_dpi: 0,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_notes(
        &mut self,
        hwnd: HWND,
        pixel_width: u32,
        pixel_height: u32,
        dpi: u32,
        layout: &NotesViewLayout,
        state: &NotesRenderState<'_>,
        overlay: &OverlayRenderState<'_>,
    ) -> Result<()> {
        let pal = UiPalette::for_mode(state.is_dark);
        let (rt, brush, logo) = self.ensure_target(hwnd, pixel_width, pixel_height, dpi)?;
        // SAFETY: `BeginDraw` is strictly paired with `EndDraw` before returning.
        unsafe {
            rt.BeginDraw();
            rt.Clear(Some(&pal.bg_canvas));
        }
        self.draw_notes_scene(&rt, &brush, logo.as_ref(), layout, state, &pal);
        self.draw_overlay(&rt, &brush, overlay, state.hover, state.pressed, &pal);
        self.finish_draw(rt)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_studio(
        &mut self,
        hwnd: HWND,
        pixel_width: u32,
        pixel_height: u32,
        dpi: u32,
        layout: &StudioViewLayout,
        state: &StudioRenderState<'_>,
        overlay: &OverlayRenderState<'_>,
    ) -> Result<()> {
        let pal = UiPalette::for_mode(state.is_dark);
        let (rt, brush, logo) = self.ensure_target(hwnd, pixel_width, pixel_height, dpi)?;
        // SAFETY: `BeginDraw` is strictly paired with `EndDraw` before returning.
        unsafe {
            rt.BeginDraw();
            rt.Clear(Some(&pal.bg_canvas));
        }
        self.draw_studio_scene(&rt, &brush, logo.as_ref(), layout, state, &pal);
        self.draw_overlay(&rt, &brush, overlay, state.hover, state.pressed, &pal);
        self.finish_draw(rt)
    }

    fn finish_draw(&mut self, rt: ID2D1HwndRenderTarget) -> Result<()> {
        // SAFETY: Matches `BeginDraw` call directly above.
        let end = unsafe { rt.EndDraw(None, None) };
        if let Err(err) = end {
            if err.code() == D2DERR_RECREATE_TARGET {
                self.rt = None;
                self.brush = None;
                self.logo_bitmap = None;
                return Ok(());
            }
            return Err(err);
        }
        Ok(())
    }

    fn ensure_target(
        &mut self,
        hwnd: HWND,
        pixel_width: u32,
        pixel_height: u32,
        dpi: u32,
    ) -> Result<(
        ID2D1HwndRenderTarget,
        ID2D1SolidColorBrush,
        Option<ID2D1Bitmap>,
    )> {
        let safe_dpi_u32 = dpi.max(96);
        let safe_dpi = safe_dpi_u32 as f32;
        let safe_size = D2D_SIZE_U {
            width: pixel_width.max(1),
            height: pixel_height.max(1),
        };

        if self.rt.is_none() {
            let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                },
                dpiX: safe_dpi,
                dpiY: safe_dpi,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: Default::default(),
            };
            let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd,
                pixelSize: safe_size,
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            };
            // SAFETY: `self.d2d_factory` and `hwnd` are valid on the UI thread.
            let rt = unsafe {
                self.d2d_factory
                    .CreateHwndRenderTarget(&rt_props, &hwnd_props)?
            };
            // SAFETY: Opaque BGRA target supports crisp ClearType text rendering.
            unsafe {
                rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE);
            }
            let init_color = rgb(0x1D, 0x1D, 0x1F);
            // SAFETY: `rt` is valid and `init_color` is on the stack.
            let brush = unsafe { rt.CreateSolidColorBrush(&init_color, None)? };

            let bmp_props = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
            };
            // SAFETY: `LOGO_64_BGRA` is `'static` and verified at compile time to be 64×64×4 bytes.
            let logo_bitmap = unsafe {
                rt.CreateBitmap(
                    D2D_SIZE_U {
                        width: 64,
                        height: 64,
                    },
                    Some(LOGO_64_BGRA.as_ptr().cast()),
                    64 * 4,
                    &bmp_props,
                )
                .ok()
            };

            self.rt = Some(rt);
            self.brush = Some(brush);
            self.logo_bitmap = logo_bitmap;
            self.last_size = safe_size;
            self.last_dpi = safe_dpi_u32;
        } else if let Some(rt) = &self.rt {
            // SAFETY: `rt` is valid and matches `hwnd`.
            unsafe {
                if self.last_dpi != safe_dpi_u32 {
                    rt.SetDpi(safe_dpi, safe_dpi);
                    self.last_dpi = safe_dpi_u32;
                }
                if self.last_size != safe_size {
                    match rt.Resize(&safe_size) {
                        Ok(()) => {
                            self.last_size = safe_size;
                        }
                        Err(err) if err.code() == D2DERR_RECREATE_TARGET => {
                            self.rt = None;
                            self.brush = None;
                            self.logo_bitmap = None;
                            return Err(err);
                        }
                        Err(_) => {}
                    }
                }
            }
        }

        Ok((
            self.rt.as_ref().expect("rt initialized").clone(),
            self.brush.as_ref().expect("brush initialized").clone(),
            self.logo_bitmap.clone(),
        ))
    }

    fn draw_notes_scene(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        logo: Option<&ID2D1Bitmap>,
        layout: &NotesViewLayout,
        state: &NotesRenderState<'_>,
        pal: &UiPalette,
    ) {
        if let Some(sb) = &layout.shell.sidebar {
            self.draw_sidebar(
                rt,
                brush,
                logo,
                sb,
                Some(state.filter),
                None,
                state.search_focused,
                state.has_search_text,
                state.hover,
                state.pressed,
                pal,
            );
        }

        let title = state.filter.label();
        self.draw_toolbar(
            rt,
            brush,
            &layout.shell,
            title,
            None,
            layout.any_visible_notes,
            false,
            state.hover,
            state.pressed,
            pal,
        );

        // Compact narrow-window search box & segmented filter bar.
        if let Some(sbox) = layout.compact_search_box {
            self.draw_search_box(
                rt,
                brush,
                sbox,
                layout.compact_search_clear,
                state.search_focused,
                state.has_search_text,
                state.hover,
                state.pressed,
                pal,
            );
        }
        if let (Some(fbar), Some(chips)) = (layout.compact_filter_bar, &layout.compact_filter_chips)
        {
            fill_round_rect(rt, brush, fbar, 8.0, pal.bg_control);
            for (f, rect, count) in chips {
                let active = *f == state.filter;
                let hovered = *state.hover == ManagerHit::SelectFilter(*f);
                if active {
                    let shadow_r = RectF::new(rect.left, rect.top + 1.0, rect.right, rect.bottom + 1.0);
                    fill_round_rect(rt, brush, shadow_r, 6.0, pal.shadow_soft);
                    fill_round_rect(rt, brush, *rect, 6.0, pal.bg_control_thumb);
                } else if hovered {
                    fill_round_rect(rt, brush, *rect, 6.0, pal.bg_hover);
                }
                let lbl = if *count > 0 && *f != VisibilityFilter::All {
                    format!("{} ({count})", f.short_label())
                } else {
                    f.short_label().to_string()
                };
                self.draw_text(
                    rt,
                    brush,
                    &lbl,
                    &self.formats.ui_small_center,
                    *rect,
                    if active {
                        pal.text_primary
                    } else {
                        pal.text_secondary
                    },
                );
            }
        }

        let clip = to_d2d_rect(layout.viewport_rect);
        // SAFETY: `PushAxisAlignedClip` is strictly paired with `PopAxisAlignedClip` below.
        unsafe {
            rt.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED);
        }
        if layout.cards.is_empty() {
            self.draw_empty_state(
                rt,
                brush,
                logo,
                layout.viewport_rect,
                layout.empty_cta_btn,
                state.total_notes_count == 0,
                state.hover,
                state.pressed,
                pal,
            );
        } else {
            for card in &layout.cards {
                if card.rect.bottom < layout.viewport_rect.top - 4.0
                    || card.rect.top > layout.viewport_rect.bottom + 4.0
                {
                    continue;
                }
                self.draw_sticky_card(rt, brush, card, state, pal);
            }
        }
        // SAFETY: Matches `PushAxisAlignedClip` directly above.
        unsafe {
            rt.PopAxisAlignedClip();
        }

        self.draw_scrollbar(rt, brush, layout.scrollbar_thumb, state.hover, state.pressed, pal);
    }

    fn draw_studio_scene(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        logo: Option<&ID2D1Bitmap>,
        layout: &StudioViewLayout,
        state: &StudioRenderState<'_>,
        pal: &UiPalette,
    ) {
        if let Some(sb) = &layout.shell.sidebar {
            self.draw_sidebar(
                rt,
                brush,
                logo,
                sb,
                None,
                Some(layout.section),
                false,
                state.has_search_text,
                state.hover,
                state.pressed,
                pal,
            );
        }

        let subtitle = match layout.section {
            StudioSection::Appearance => "Màu sắc, chủ đề sáng/tối và phong cách hiển thị",
            StudioSection::Behavior => "Khởi động, ghim trên cùng và tự động ẩn thông minh",
            StudioSection::DataAbout => "Vị trí lưu trữ JSON, phím tắt và phiên bản",
        };
        self.draw_toolbar(
            rt,
            brush,
            &layout.shell,
            layout.section.label(),
            Some(subtitle),
            false,
            state.saved_badge_visible,
            state.hover,
            state.pressed,
            pal,
        );

        if let (Some(bar), Some(segs)) = (layout.compact_segment_bar, &layout.compact_segments) {
            fill_round_rect(rt, brush, bar, 9.0, pal.bg_control);
            for (sec, rect) in segs {
                let active = *sec == layout.section;
                let hovered = *state.hover == ManagerHit::SelectStudioSection(*sec);
                if active {
                    let sh = RectF::new(rect.left, rect.top + 1.0, rect.right, rect.bottom + 1.0);
                    fill_round_rect(rt, brush, sh, 6.5, pal.shadow_soft);
                    fill_round_rect(rt, brush, *rect, 6.5, pal.bg_control_thumb);
                } else if hovered {
                    fill_round_rect(rt, brush, *rect, 6.5, pal.bg_hover);
                }
                self.draw_text(
                    rt,
                    brush,
                    sec.short_label(),
                    &self.formats.ui_small_center,
                    *rect,
                    if active {
                        pal.text_primary
                    } else {
                        pal.text_secondary
                    },
                );
            }
        }

        // Pinned right Live Preview Studio when wide.
        if layout.split_preview
            && let Some(panel) = layout.preview_panel
        {
            self.draw_live_preview_studio(
                rt,
                brush,
                logo,
                panel,
                layout.preview_note_rect,
                layout.preview_bubble_rect,
                layout.preview_opacity_track,
                state.settings,
                state.hover,
                pal,
            );
        }

        let clip = to_d2d_rect(layout.viewport_rect);
        // SAFETY: `PushAxisAlignedClip` is strictly paired with `PopAxisAlignedClip` below.
        unsafe {
            rt.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED);
        }
        match layout.section {
            StudioSection::Appearance => {
                if !layout.split_preview
                    && let Some(panel) = layout.preview_panel
                {
                    self.draw_live_preview_studio(
                        rt,
                        brush,
                        logo,
                        panel,
                        layout.preview_note_rect,
                        layout.preview_bubble_rect,
                        layout.preview_opacity_track,
                        state.settings,
                        state.hover,
                        pal,
                    );
                }
                self.draw_studio_appearance(rt, brush, layout, state, pal);
            }
            StudioSection::Behavior => self.draw_studio_behavior(rt, brush, layout, state, pal),
            StudioSection::DataAbout => {
                self.draw_studio_data_about(rt, brush, logo, layout, state, pal);
            }
        }
        // SAFETY: Matches `PushAxisAlignedClip` directly above.
        unsafe {
            rt.PopAxisAlignedClip();
        }

        self.draw_scrollbar(rt, brush, layout.scrollbar_thumb, state.hover, state.pressed, pal);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_sidebar(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        logo: Option<&ID2D1Bitmap>,
        sb: &crate::mgr_layout::SidebarLayout,
        active_filter: Option<VisibilityFilter>,
        active_studio: Option<StudioSection>,
        search_focused: bool,
        has_search_text: bool,
        hover: &ManagerHit,
        pressed: &ManagerHit,
        pal: &UiPalette,
    ) {
        let shadow_r = RectF::new(sb.rect.left, sb.rect.top + 2.0, sb.rect.right, sb.rect.bottom + 2.0);
        fill_round_rect(rt, brush, shadow_r, SIDEBAR_RADIUS_DIP, pal.shadow_soft);
        fill_round_rect(rt, brush, sb.rect, SIDEBAR_RADIUS_DIP, pal.bg_sidebar);
        stroke_round_rect(rt, brush, sb.rect, SIDEBAR_RADIUS_DIP, pal.border_hairline, 1.0);
        draw_line(
            rt,
            brush,
            sb.rect.left + SIDEBAR_RADIUS_DIP,
            sb.rect.top + 0.75,
            sb.rect.right - SIDEBAR_RADIUS_DIP,
            sb.rect.top + 0.75,
            pal.specular_top,
            1.0,
            None,
        );

        self.draw_logo_bitmap(rt, brush, logo, sb.logo_rect);
        self.draw_text(rt, brush, "RiNotes", &self.formats.brand, sb.brand_rect, pal.text_primary);

        self.draw_search_box(
            rt,
            brush,
            sb.search_box_rect,
            sb.search_clear_btn,
            search_focused,
            has_search_text,
            hover,
            pressed,
            pal,
        );

        self.draw_text(
            rt,
            brush,
            "GHI CHÚ",
            &self.formats.sidebar_heading,
            sb.notes_heading_rect,
            pal.text_muted,
        );
        for (filter, row, count) in &sb.filter_rows {
            let active = active_filter == Some(*filter);
            let hovered = *hover == ManagerHit::SelectFilter(*filter);
            let is_pressed = *pressed == ManagerHit::SelectFilter(*filter);
            if active {
                fill_round_rect(rt, brush, *row, 8.0, pal.bg_selected_row);
            } else if is_pressed {
                fill_round_rect(rt, brush, *row, 8.0, pal.bg_press);
            } else if hovered {
                fill_round_rect(rt, brush, *row, 8.0, pal.bg_hover);
            }

            let dot_color = match filter {
                VisibilityFilter::All => pal.accent,
                VisibilityFilter::Expanded => pal.dot_expanded,
                VisibilityFilter::RolledUp => pal.dot_bubble,
                VisibilityFilter::Hidden => pal.dot_hidden,
            };
            fill_circle(rt, brush, row.left + 13.0, row.center_y(), 4.0, dot_color);

            let label_rect = RectF::new(row.left + 26.0, row.top, row.right - 34.0, row.bottom);
            self.draw_text(
                rt,
                brush,
                filter.label(),
                &self.formats.sidebar_item,
                label_rect,
                if active {
                    pal.text_primary
                } else {
                    pal.text_body
                },
            );
            let badge_rect = RectF::new(row.right - 32.0, row.top, row.right - 10.0, row.bottom);
            self.draw_text(
                rt,
                brush,
                &count.to_string(),
                &self.formats.sidebar_badge,
                badge_rect,
                if active {
                    pal.text_primary
                } else {
                    pal.text_muted
                },
            );
        }

        self.draw_text(
            rt,
            brush,
            "TÙY BIẾN",
            &self.formats.sidebar_heading,
            sb.studio_heading_rect,
            pal.text_muted,
        );
        for (sec, row) in &sb.studio_rows {
            let active = active_studio == Some(*sec);
            let hovered = *hover == ManagerHit::SelectStudioSection(*sec);
            let is_pressed = *pressed == ManagerHit::SelectStudioSection(*sec);
            if active {
                fill_round_rect(rt, brush, *row, 8.0, pal.bg_selected_row);
            } else if is_pressed {
                fill_round_rect(rt, brush, *row, 8.0, pal.bg_press);
            } else if hovered {
                fill_round_rect(rt, brush, *row, 8.0, pal.bg_hover);
            }

            let tile_rect = RectF::from_xywh(row.left + 6.0, row.center_y() - 9.0, 18.0, 18.0);
            let (tile_bg, glyph_kind) = match sec {
                StudioSection::Appearance => (rgb(0xE6, 0x99, 0x00), SquircleGlyph::Palette),
                StudioSection::Behavior => (rgb(0x0A, 0x84, 0xFF), SquircleGlyph::Sliders),
                StudioSection::DataAbout => (rgb(0x5E, 0x5C, 0xE6), SquircleGlyph::Folder),
            };
            self.draw_squircle_tile(rt, brush, tile_rect, 5.0, tile_bg, glyph_kind);

            let label_rect = RectF::new(tile_rect.right + 8.0, row.top, row.right - 8.0, row.bottom);
            self.draw_text(
                rt,
                brush,
                sec.short_label(),
                &self.formats.sidebar_item,
                label_rect,
                if active {
                    pal.text_primary
                } else {
                    pal.text_body
                },
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_toolbar(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        shell: &WorkspaceShellLayout,
        title: &str,
        subtitle: Option<&str>,
        any_visible_notes: bool,
        saved_badge_visible: bool,
        hover: &ManagerHit,
        pressed: &ManagerHit,
        pal: &UiPalette,
    ) {
        if shell.sidebar_toggle_btn.width() > 0.0 {
            self.draw_icon_btn_bg(
                rt,
                brush,
                shell.sidebar_toggle_btn,
                *hover == ManagerHit::ToggleSidebar,
                *pressed == ManagerHit::ToggleSidebar,
                pal,
            );
            self.draw_sidebar_toggle_icon(
                rt,
                brush,
                shell.sidebar_toggle_btn.center_x(),
                shell.sidebar_toggle_btn.center_y(),
                shell.sidebar_visible,
                pal.text_secondary,
            );
        }

        if let Some(back) = shell.back_btn {
            self.draw_icon_btn_bg(
                rt,
                brush,
                back,
                *hover == ManagerHit::BackToNotes,
                *pressed == ManagerHit::BackToNotes,
                pal,
            );
            self.draw_back_chevron(rt, brush, back.center_x(), back.center_y(), pal.text_primary);
        }

        self.draw_text(
            rt,
            brush,
            title,
            &self.formats.toolbar_title,
            shell.toolbar_title_rect,
            pal.text_primary,
        );
        if let Some(sub) = subtitle
            && shell.toolbar_subtitle_rect.height() > 0.0
        {
            self.draw_text(
                rt,
                brush,
                sub,
                &self.formats.toolbar_subtitle,
                shell.toolbar_subtitle_rect,
                pal.text_secondary,
            );
        }

        if let Some(toggle_all) = shell.toggle_all_btn {
            self.draw_icon_btn_bg(
                rt,
                brush,
                toggle_all,
                *hover == ManagerHit::ToggleAllNotes,
                *pressed == ManagerHit::ToggleAllNotes,
                pal,
            );
            self.draw_visibility_icon(
                rt,
                brush,
                toggle_all.center_x(),
                toggle_all.center_y(),
                !any_visible_notes,
                if any_visible_notes {
                    pal.text_primary
                } else {
                    pal.text_secondary
                },
            );
        }

        if let Some(new_btn) = shell.new_note_btn {
            let hovered = *hover == ManagerHit::NewNote;
            let is_pressed = *pressed == ManagerHit::NewNote;
            let bg = if is_pressed || hovered {
                pal.accent_hover
            } else {
                pal.accent
            };
            fill_round_rect(rt, brush, new_btn, 8.0, bg);
            if new_btn.width() > 60.0 {
                self.draw_plus_icon(
                    rt,
                    brush,
                    new_btn.left + 14.0,
                    new_btn.center_y(),
                    5.0,
                    pal.accent_on_fill,
                );
                let text_r = RectF::new(new_btn.left + 22.0, new_btn.top, new_btn.right - 8.0, new_btn.bottom);
                self.draw_text(
                    rt,
                    brush,
                    "Ghi chú mới",
                    &self.formats.ui_semibold_center,
                    text_r,
                    pal.accent_on_fill,
                );
            } else {
                self.draw_plus_icon(
                    rt,
                    brush,
                    new_btn.center_x(),
                    new_btn.center_y(),
                    6.0,
                    pal.accent_on_fill,
                );
            }
        }

        if let Some(sbtn) = shell.settings_btn {
            self.draw_icon_btn_bg(
                rt,
                brush,
                sbtn,
                *hover == ManagerHit::OpenSettings,
                *pressed == ManagerHit::OpenSettings,
                pal,
            );
            self.draw_gear_icon(rt, brush, sbtn.center_x(), sbtn.center_y(), pal.text_primary);
        }

        if saved_badge_visible
            && let Some(badge) = shell.saved_badge_rect
        {
            fill_round_rect(rt, brush, badge, badge.height() * 0.5, pal.success_bg);
            self.draw_text(
                rt,
                brush,
                "✓ Đã lưu",
                &self.formats.ui_small_center,
                badge,
                pal.success_fg,
            );
        }

        draw_line(
            rt,
            brush,
            shell.main_rect.left,
            shell.toolbar_rect.bottom - 0.5,
            shell.main_rect.right,
            shell.toolbar_rect.bottom - 0.5,
            pal.border_hairline,
            1.0,
            None,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_search_box(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        sbox: RectF,
        clear_btn: Option<RectF>,
        focused: bool,
        has_search_text: bool,
        hover: &ManagerHit,
        pressed: &ManagerHit,
        pal: &UiPalette,
    ) {
        fill_round_rect(rt, brush, sbox, 8.0, pal.bg_search);
        stroke_round_rect(
            rt,
            brush,
            sbox,
            8.0,
            if focused {
                pal.accent
            } else {
                pal.border_hairline
            },
            if focused { 1.4 } else { 0.75 },
        );
        self.draw_search_icon(rt, brush, sbox.left + 15.0, sbox.center_y(), pal.text_muted);

        if !focused && !has_search_text {
            let ph_rect = RectF::new(sbox.left + 28.0, sbox.top, sbox.right - 10.0, sbox.bottom);
            self.draw_text(
                rt,
                brush,
                "Tìm kiếm (Ctrl+F)",
                &self.formats.ui_small,
                RectF::new(ph_rect.left, ph_rect.top + 8.0, ph_rect.right, ph_rect.bottom),
                pal.text_muted,
            );
        }

        if let Some(cb) = clear_btn {
            let active = *hover == ManagerHit::ClearSearch;
            let press = *pressed == ManagerHit::ClearSearch;
            if press || active {
                fill_circle(
                    rt,
                    brush,
                    cb.center_x(),
                    cb.center_y(),
                    8.5,
                    if press { pal.bg_press } else { pal.bg_hover },
                );
            }
            self.draw_x_icon(rt, brush, cb.center_x(), cb.center_y(), 3.2, pal.text_secondary);
        }
    }

    fn draw_sticky_card(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        card: &StickyCardLayout,
        state: &NotesRenderState<'_>,
        pal: &UiPalette,
    ) {
        let colors = sticky_card_colors(&card.theme, pal.is_dark);
        let hovered = state.hovered_card == Some(card.note_id.as_str());
        let selected = state.selected_card == Some(card.note_id.as_str());

        let shadow_r = RectF::new(
            card.rect.left,
            card.rect.top + if hovered { 2.5 } else { 1.5 },
            card.rect.right,
            card.rect.bottom + if hovered { 2.5 } else { 1.5 },
        );
        fill_round_rect(rt, brush, shadow_r, CARD_RADIUS_DIP, pal.shadow_soft);
        fill_round_rect(rt, brush, card.rect, CARD_RADIUS_DIP, colors.body);

        // Top rounded pastel accent strip clipped cleanly inside the card bounds.
        let strip_clip = RectF::new(
            card.rect.left,
            card.rect.top,
            card.rect.right,
            card.rect.top + CARD_ACCENT_BAR_DIP,
        );
        let d2d_strip_clip = to_d2d_rect(strip_clip);
        // SAFETY: `PushAxisAlignedClip` is strictly paired with `PopAxisAlignedClip` below.
        unsafe {
            rt.PushAxisAlignedClip(&d2d_strip_clip, D2D1_ANTIALIAS_MODE_ALIASED);
        }
        fill_round_rect(rt, brush, card.rect, CARD_RADIUS_DIP, colors.strip);
        // SAFETY: Matches `PushAxisAlignedClip` directly above.
        unsafe {
            rt.PopAxisAlignedClip();
        }

        let border_col = if selected {
            pal.accent
        } else if hovered {
            pal.border_subtle
        } else {
            colors.border
        };
        stroke_round_rect(
            rt,
            brush,
            card.rect,
            CARD_RADIUS_DIP,
            border_col,
            if selected { 1.8 } else { 1.0 },
        );

        // Metadata row: visibility dot + status + timestamp + `⋯`
        let meta_top = card.rect.top + CARD_ACCENT_BAR_DIP + 4.0;
        let meta_cy = meta_top + 9.0;
        let (dot_col, status_label) = match card.visibility {
            Visibility::Expanded => (pal.dot_expanded, "Đang mở"),
            Visibility::RolledUp | Visibility::Bubble => (pal.dot_bubble, "Bong bóng"),
            Visibility::Hidden => (pal.dot_hidden, "Đang ẩn"),
        };
        fill_circle(rt, brush, card.rect.left + 13.0, meta_cy, 3.2, dot_col);
        let time_str = format_note_timestamp(card.updated_at, state.now_secs);
        let meta_text = format!("{status_label} · {time_str}");
        self.draw_text(
            rt,
            brush,
            &meta_text,
            &self.formats.ui_small,
            RectF::new(
                card.rect.left + 21.0,
                meta_top + 1.0,
                card.more_btn.left - 4.0,
                meta_top + 18.0,
            ),
            pal.text_muted,
        );

        let more_hit = ManagerHit::CardMore(card.note_id.clone());
        self.draw_icon_btn_bg(
            rt,
            brush,
            card.more_btn,
            *state.hover == more_hit,
            *state.pressed == more_hit,
            pal,
        );
        self.draw_dots_icon(rt, brush, card.more_btn.center_x(), card.more_btn.center_y(), pal.text_secondary);

        // Title + preview body.
        let body_left = card.rect.left + 12.0;
        let body_right = card.rect.right - 12.0;
        let body_top = meta_top + 22.0;
        let body_bottom = card.rect.bottom - CARD_FOOTER_HEIGHT_DIP - 2.0;
        if card.is_empty_note {
            self.draw_text(
                rt,
                brush,
                "Ghi chú trống — bấm để viết",
                &self.formats.card_empty,
                RectF::new(body_left, body_top, body_right, body_bottom.max(body_top + 20.0)),
                pal.text_muted,
            );
        } else {
            let title_h = if card.preview.is_empty() {
                (body_bottom - body_top).max(20.0)
            } else {
                22.0_f32.min((body_bottom - body_top).max(18.0))
            };
            self.draw_text(
                rt,
                brush,
                &card.title,
                &self.formats.card_title,
                RectF::new(body_left, body_top, body_right, body_top + title_h),
                pal.text_primary,
            );
            if !card.preview.is_empty() && body_bottom > body_top + title_h + 4.0 {
                self.draw_text(
                    rt,
                    brush,
                    &card.preview,
                    &self.formats.card_body,
                    RectF::new(body_left, body_top + title_h + 2.0, body_right, body_bottom),
                    pal.text_body,
                );
            }
        }

        // Subtle footer hairline + opacity pill + theme dot + visibility toggle.
        let footer_top = card.rect.bottom - CARD_FOOTER_HEIGHT_DIP;
        draw_line(
            rt,
            brush,
            card.rect.left + 10.0,
            footer_top,
            card.rect.right - 10.0,
            footer_top,
            pal.border_hairline,
            0.75,
            None,
        );
        if card.opacity < u8::MAX {
            let pct = opacity_to_percent(card.opacity);
            let pill = RectF::from_xywh(card.rect.left + 10.0, footer_top + 6.0, 40.0, 18.0);
            fill_round_rect(rt, brush, pill, 9.0, pal.bg_hover);
            self.draw_text(
                rt,
                brush,
                &format!("{pct}%"),
                &self.formats.ui_small_center,
                pill,
                pal.text_secondary,
            );
        }

        let color_hit = ManagerHit::CardColor(card.note_id.clone());
        self.draw_icon_btn_bg(
            rt,
            brush,
            card.color_btn,
            *state.hover == color_hit,
            *state.pressed == color_hit,
            pal,
        );
        fill_circle(
            rt,
            brush,
            card.color_btn.center_x(),
            card.color_btn.center_y(),
            5.5,
            colors.strip,
        );
        stroke_circle(
            rt,
            brush,
            card.color_btn.center_x(),
            card.color_btn.center_y(),
            5.5,
            pal.border_subtle,
            1.0,
        );

        let vis_hit = ManagerHit::CardToggleVisibility(card.note_id.clone());
        self.draw_icon_btn_bg(
            rt,
            brush,
            card.toggle_vis_btn,
            *state.hover == vis_hit,
            *state.pressed == vis_hit,
            pal,
        );
        self.draw_visibility_icon(
            rt,
            brush,
            card.toggle_vis_btn.center_x(),
            card.toggle_vis_btn.center_y(),
            card.visibility == Visibility::Hidden,
            pal.text_secondary,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_empty_state(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        logo: Option<&ID2D1Bitmap>,
        viewport: RectF,
        cta_btn: Option<RectF>,
        no_notes_at_all: bool,
        hover: &ManagerHit,
        pressed: &ManagerHit,
        pal: &UiPalette,
    ) {
        let cx = viewport.center_x();
        let cy = viewport.center_y() - 18.0;
        self.draw_logo_bitmap(rt, brush, logo, RectF::from_xywh(cx - 26.0, cy - 64.0, 52.0, 52.0));

        let (title, body, cta_label) = if no_notes_at_all {
            (
                "Chưa có ghi chú nào",
                "Tạo một tờ ghi chú dán mới để ghim nhanh ý tưởng lên màn hình desktop.",
                "+ Tạo ghi chú đầu tiên",
            )
        } else {
            (
                "Không tìm thấy ghi chú phù hợp",
                "Thử xóa từ khóa tìm kiếm hoặc chuyển sang bộ lọc khác trong sidebar.",
                "+ Ghi chú mới",
            )
        };
        self.draw_text(
            rt,
            brush,
            title,
            &self.formats.empty_title,
            RectF::from_xywh(cx - 170.0, cy - 2.0, 340.0, 26.0),
            pal.text_primary,
        );
        self.draw_text(
            rt,
            brush,
            body,
            &self.formats.empty_body,
            RectF::from_xywh(cx - 180.0, cy + 26.0, 360.0, 42.0),
            pal.text_secondary,
        );
        if let Some(btn) = cta_btn {
            let bg = if *pressed == ManagerHit::EmptyStateAction
                || *hover == ManagerHit::EmptyStateAction
            {
                pal.accent_hover
            } else {
                pal.accent
            };
            fill_round_rect(rt, brush, btn, btn.height() * 0.5, bg);
            self.draw_text(
                rt,
                brush,
                cta_label,
                &self.formats.ui_semibold_center,
                btn,
                pal.accent_on_fill,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_live_preview_studio(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        logo: Option<&ID2D1Bitmap>,
        panel: RectF,
        note_rect: RectF,
        bubble_rect: RectF,
        slider_track: RectF,
        settings: &AppSettings,
        hover: &ManagerHit,
        pal: &UiPalette,
    ) {
        fill_round_rect(rt, brush, panel, STUDIO_GROUP_RADIUS_DIP, pal.bg_preview_stage);
        stroke_round_rect(
            rt,
            brush,
            panel,
            STUDIO_GROUP_RADIUS_DIP,
            pal.border_hairline,
            1.0,
        );

        // Header badge inside preview stage
        self.draw_text(
            rt,
            brush,
            "XEM TRƯỚC TRỰC TIẾP",
            &self.formats.sidebar_heading,
            RectF::new(panel.left + 14.0, panel.top + 10.0, panel.right - 64.0, panel.top + 28.0),
            pal.text_muted,
        );
        let pct_label = format!("{}%", opacity_to_percent(settings.default_style.opacity));
        self.draw_text(
            rt,
            brush,
            &pct_label,
            &self.formats.sidebar_badge,
            RectF::new(panel.right - 58.0, panel.top + 10.0, panel.right - 14.0, panel.top + 28.0),
            pal.text_secondary,
        );

        // Subtle mock background document window so transparency is visibly apparent!
        let doc = RectF::new(panel.left + 14.0, panel.top + 38.0, panel.right - 14.0, panel.bottom - 14.0);
        fill_round_rect(rt, brush, doc, 10.0, pal.bg_preview_doc);
        let doc_bar = RectF::new(doc.left, doc.top, doc.right, doc.top + 22.0);
        fill_round_rect(rt, brush, doc_bar, 10.0, pal.bg_preview_doc_bar);
        for i in 0..3 {
            fill_circle(rt, brush, doc.left + 12.0 + i as f32 * 10.0, doc.top + 11.0, 2.8, pal.border_subtle);
        }
        // Faux text lines behind the note to show opacity live!
        for i in 0..7 {
            let ly = doc.top + 36.0 + i as f32 * 16.0;
            if ly + 6.0 > doc.bottom - 10.0 {
                break;
            }
            let lw = (doc.width() - 28.0) * if i % 3 == 2 { 0.62 } else { 0.92 };
            fill_round_rect(
                rt,
                brush,
                RectF::from_xywh(doc.left + 14.0, ly, lw, 6.0),
                3.0,
                pal.border_hairline,
            );
        }

        // Dynamically scale sticky note preview to reflect default_width / default_height live!
        let _ = logo;
        let max_pw = (doc.width() - 28.0).max(80.0);
        let max_ph = (note_rect.bottom - (doc.top + 30.0)).max(68.0);
        let ref_max_w = 500.0_f32;
        let ref_max_h = 460.0_f32;
        let raw_w = (settings.default_width as f32).clamp(180.0, 800.0);
        let raw_h = (settings.default_height as f32).clamp(120.0, 800.0);
        let scale = (max_pw / ref_max_w).min(max_ph / ref_max_h);
        let pw = (raw_w * scale).clamp(84.0, max_pw);
        let ph = (raw_h * scale).clamp(62.0, max_ph);
        let area_cx = doc.center_x();
        let area_cy = (doc.top + 30.0 + note_rect.bottom) * 0.5;
        let preview_note = RectF::from_xywh(area_cx - pw * 0.5, area_cy - ph * 0.5, pw, ph);

        // Real translucent sticky note preview!
        let alpha = (settings.default_style.opacity as f32 / 255.0).clamp(0.22, 1.0);
        let paper_pal = PaperPalette::from_theme(&settings.default_style.theme);
        let paper_col = rgba(
            paper_pal.paper_rgb.0,
            paper_pal.paper_rgb.1,
            paper_pal.paper_rgb.2,
            alpha,
        );
        let border_col = match settings.note_border_style {
            NoteBorderStyle::SoftMac => rgba(
                paper_pal.outline_rgb.0,
                paper_pal.outline_rgb.1,
                paper_pal.outline_rgb.2,
                alpha,
            ),
            NoteBorderStyle::Classic => rgba(0x3A, 0x3A, 0x3A, alpha),
        };
        let border_w = match settings.note_border_style {
            NoteBorderStyle::SoftMac => 1.0,
            NoteBorderStyle::Classic => 1.8,
        };
        let pin_col = rgba(
            paper_pal.pin_head_rgb.0,
            paper_pal.pin_head_rgb.1,
            paper_pal.pin_head_rgb.2,
            alpha,
        );
        let note_shadow = RectF::new(
            preview_note.left,
            preview_note.top + 4.0,
            preview_note.right,
            preview_note.bottom + 4.0,
        );
        fill_round_rect(rt, brush, note_shadow, 11.0, rgba(0, 0, 0, 0.14 * alpha));
        fill_round_rect(rt, brush, preview_note, 11.0, paper_col);
        stroke_round_rect(rt, brush, preview_note, 11.0, border_col, border_w);
        if *hover == ManagerHit::PreviewNoteCard {
            stroke_round_rect(
                rt,
                brush,
                RectF::new(
                    preview_note.left - 2.0,
                    preview_note.top - 2.0,
                    preview_note.right + 2.0,
                    preview_note.bottom + 2.0,
                ),
                12.5,
                with_alpha(pal.accent, 0.72),
                1.5,
            );
        }
        fill_circle(rt, brush, preview_note.center_x(), preview_note.top + 1.0, 5.5, pin_col);
        stroke_circle(rt, brush, preview_note.center_x(), preview_note.top + 1.0, 5.5, border_col, 1.0);

        let (title_fmt, body_fmt) = match settings.default_font_size {
            NoteFontSize::Small => (&self.formats.preview_title_sm, &self.formats.preview_body_sm),
            NoteFontSize::Medium => (&self.formats.preview_title_md, &self.formats.preview_body_md),
            NoteFontSize::Large => (&self.formats.preview_title_lg, &self.formats.preview_body_lg),
        };
        let ink = rgba(0x2B, 0x2B, 0x2B, alpha.max(0.45));
        self.draw_text(
            rt,
            brush,
            "Ghi chú mẫu",
            title_fmt,
            RectF::new(
                preview_note.left + 10.0,
                preview_note.top + 12.0,
                preview_note.right - 10.0,
                (preview_note.top + 32.0).min(preview_note.bottom - 4.0),
            ),
            ink,
        );
        if preview_note.height() > 54.0 {
            self.draw_text(
                rt,
                brush,
                "Nhấn để đổi màu giấy; kéo thanh bên phải chỉnh độ mờ.",
                body_fmt,
                RectF::new(
                    preview_note.left + 10.0,
                    preview_note.top + 32.0,
                    preview_note.right - 10.0,
                    preview_note.bottom - 8.0,
                ),
                rgba(0x3A, 0x3A, 0x3A, alpha.max(0.4)),
            );
        }

        // Miniature floating bubble beside/below the note (redesigned minimalist sticky-note badge)
        if bubble_rect.width() > 20.0 {
            let bcx = bubble_rect.center_x();
            let bcy = bubble_rect.center_y();
            let br = bubble_rect.width() * 0.5;
            fill_circle(rt, brush, bcx, bcy + 2.0, br, rgba(0, 0, 0, 0.14));
            fill_circle(rt, brush, bcx, bcy, br, paper_col);
            stroke_circle(rt, brush, bcx, bcy, br - 0.5, border_col, 1.0);
            stroke_circle(rt, brush, bcx, bcy, (br - 2.0).max(2.0), rgba(255, 255, 255, 0.55 * alpha), 1.0);

            // Clean tiny rounded sticky-note glyph centered in the bubble
            let gw = br * 0.92;
            let gh = br * 0.92;
            let gx = bcx - gw * 0.5;
            let gy = bcy - gh * 0.5;
            let glyph = RectF::from_xywh(gx, gy, gw, gh);
            fill_round_rect(rt, brush, glyph, 4.0, rgba(255, 255, 255, 0.88 * alpha));
            stroke_round_rect(rt, brush, glyph, 4.0, with_alpha(pin_col, 0.85 * alpha), 1.1);
            // Tiny accent header bar
            let hdr = RectF::from_xywh(gx + 2.0, gy + 2.0, gw - 4.0, (gh * 0.24).max(3.0));
            fill_round_rect(rt, brush, hdr, 2.0, with_alpha(pin_col, 0.92 * alpha));
            // Two minimalist text lines
            let line_col = rgba(0x5A, 0x52, 0x45, 0.55 * alpha);
            let l1_y = gy + gh * 0.52;
            let l2_y = gy + gh * 0.72;
            draw_line(rt, brush, gx + 4.0, l1_y, gx + gw - 4.0, l1_y, line_col, 1.4, Some(&self.round_stroke));
            draw_line(rt, brush, gx + 4.0, l2_y, gx + gw * 0.68, l2_y, line_col, 1.4, Some(&self.round_stroke));

            if panel.height() > 240.0 {
                self.draw_text(
                    rt,
                    brush,
                    &format!("{} × {} px", settings.default_width, settings.default_height),
                    &self.formats.ui_small,
                    RectF::new(bubble_rect.right + 12.0, bcy - 8.0, doc.right - 10.0, bcy + 12.0),
                    pal.text_secondary,
                );
            }
        }

        // Interactive Control-Center vertical opacity gauge
        if slider_track.width() > 8.0 {
            self.draw_vertical_opacity_capsule(
                rt,
                brush,
                slider_track,
                settings.default_style.opacity,
                rgb(
                    paper_pal.pin_head_rgb.0,
                    paper_pal.pin_head_rgb.1,
                    paper_pal.pin_head_rgb.2,
                ),
                pal,
            );
            if *hover == ManagerHit::PreviewOpacitySlider {
                stroke_round_rect(
                    rt,
                    brush,
                    RectF::new(
                        slider_track.left - 2.0,
                        slider_track.top - 2.0,
                        slider_track.right + 2.0,
                        slider_track.bottom + 2.0,
                    ),
                    slider_track.width() * 0.5 + 2.0,
                    with_alpha(pal.accent, 0.78),
                    1.5,
                );
            }
        }
    }

    fn draw_studio_appearance(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        layout: &StudioViewLayout,
        state: &StudioRenderState<'_>,
        pal: &UiPalette,
    ) {
        let s = state.settings;

        // 1. Appearance Thumbnails (Light / Dark / System)
        if let Some(group) = layout.appearance_group {
            self.draw_group_card(rt, brush, group, pal);
            self.draw_text(
                rt,
                brush,
                "Giao diện cửa sổ Quản lý",
                &self.formats.ui_semibold,
                layout.appearance_header_rect,
                pal.text_primary,
            );
            for (mode, rect) in &layout.appearance_cards {
                let selected = s.appearance == *mode;
                let hovered = *state.hover == ManagerHit::SettingAppearance(*mode);
                self.draw_appearance_thumbnail(rt, brush, *rect, *mode, selected, hovered, pal);
            }
        }

        // 2. Paper theme swatches
        if let Some(group) = layout.theme_group {
            self.draw_group_card(rt, brush, group, pal);
            let tile = RectF::from_xywh(group.left + 14.0, group.center_y() - 11.0, 22.0, 22.0);
            self.draw_squircle_tile(rt, brush, tile, 6.0, rgb(0xE6, 0x99, 0x00), SquircleGlyph::Palette);
            let label_right = (layout.theme_swatches[0].1.left - 10.0).max(tile.right + 20.0);
            self.draw_text(
                rt,
                brush,
                "Màu giấy mặc định",
                &self.formats.ui_medium,
                RectF::new(tile.right + 10.0, group.top, label_right, group.bottom),
                pal.text_primary,
            );
            for (theme_id, sw) in &layout.theme_swatches {
                let sc = sticky_card_colors(theme_id, false);
                let selected = s.default_style.theme == *theme_id;
                let hovered = *state.hover == ManagerHit::SettingTheme(theme_id.clone());
                let cx = sw.center_x();
                let cy = sw.center_y();
                let r = sw.width() * 0.5;
                if selected {
                    stroke_circle(rt, brush, cx, cy, r + 2.5, pal.accent, 2.0);
                } else if hovered {
                    stroke_circle(rt, brush, cx, cy, r + 2.0, pal.border_subtle, 1.2);
                }
                fill_circle(rt, brush, cx, cy, r - 1.5, sc.strip);
                stroke_circle(rt, brush, cx, cy, r - 1.5, rgba(0, 0, 0, 0.12), 1.0);
                if selected {
                    self.draw_checkmark(rt, brush, cx, cy, 5.0, rgb(0x1C, 0x19, 0x17));
                }
            }
        }

        // 3. Note Border Style (2-way Segmented Control)
        if let Some(group) = layout.border_group {
            self.draw_group_card(rt, brush, group, pal);
            let tile = RectF::from_xywh(group.left + 14.0, group.center_y() - 11.0, 22.0, 22.0);
            self.draw_squircle_tile(rt, brush, tile, 6.0, rgb(0x8E, 0x8E, 0x93), SquircleGlyph::Frame);
            self.draw_text(
                rt,
                brush,
                "Phong cách viền",
                &self.formats.ui_medium,
                RectF::new(tile.right + 10.0, group.top, layout.border_segments[0].1.left - 12.0, group.bottom),
                pal.text_primary,
            );
            let bar = RectF::new(
                layout.border_segments[0].1.left - 3.0,
                layout.border_segments[0].1.top - 3.0,
                layout.border_segments[1].1.right + 3.0,
                layout.border_segments[1].1.bottom + 3.0,
            );
            fill_round_rect(rt, brush, bar, 8.0, pal.bg_control);
            for (style, rect) in &layout.border_segments {
                let active = s.note_border_style == *style;
                let hovered = *state.hover == ManagerHit::SettingBorderStyle(*style);
                if active {
                    let sh = RectF::new(rect.left, rect.top + 1.0, rect.right, rect.bottom + 1.0);
                    fill_round_rect(rt, brush, sh, 6.0, pal.shadow_soft);
                    fill_round_rect(rt, brush, *rect, 6.0, pal.bg_control_thumb);
                } else if hovered {
                    fill_round_rect(rt, brush, *rect, 6.0, pal.bg_hover);
                }
                let lbl = match style {
                    NoteBorderStyle::SoftMac => "Viền mềm",
                    NoteBorderStyle::Classic => "Cổ điển",
                };
                self.draw_text(
                    rt,
                    brush,
                    lbl,
                    &self.formats.ui_small_center,
                    *rect,
                    if active {
                        pal.text_primary
                    } else {
                        pal.text_secondary
                    },
                );
            }
        }

        // 3b. Editor Font Size (Nhỏ / Vừa / Lớn)
        if let Some(group) = layout.font_size_group {
            self.draw_group_card(rt, brush, group, pal);
            let tile = RectF::from_xywh(group.left + 14.0, group.center_y() - 11.0, 22.0, 22.0);
            self.draw_squircle_tile(rt, brush, tile, 6.0, rgb(0x58, 0x56, 0xD6), SquircleGlyph::TextSize);
            self.draw_text(
                rt,
                brush,
                "Cỡ chữ ghi chú",
                &self.formats.ui_medium,
                RectF::new(
                    tile.right + 10.0,
                    group.top,
                    (layout.font_size_segments[0].1.left - 12.0).max(tile.right + 20.0),
                    group.bottom,
                ),
                pal.text_primary,
            );
            let bar = RectF::new(
                layout.font_size_segments[0].1.left - 3.0,
                layout.font_size_segments[0].1.top - 3.0,
                layout.font_size_segments[2].1.right + 3.0,
                layout.font_size_segments[2].1.bottom + 3.0,
            );
            fill_round_rect(rt, brush, bar, 8.0, pal.bg_control);
            for (font_size, rect) in &layout.font_size_segments {
                let active = s.default_font_size == *font_size;
                let hovered = *state.hover == ManagerHit::SettingFontSize(*font_size);
                if active {
                    let sh = RectF::new(rect.left, rect.top + 1.0, rect.right, rect.bottom + 1.0);
                    fill_round_rect(rt, brush, sh, 6.0, pal.shadow_soft);
                    fill_round_rect(rt, brush, *rect, 6.0, pal.bg_control_thumb);
                } else if hovered {
                    fill_round_rect(rt, brush, *rect, 6.0, pal.bg_hover);
                }
                self.draw_text(
                    rt,
                    brush,
                    font_size.label(),
                    &self.formats.ui_small_center,
                    *rect,
                    if active {
                        pal.text_primary
                    } else {
                        pal.text_secondary
                    },
                );
            }
        }

        // 4. Default Opacity (Horizontal macOS slider — new notes only; each note adjusts individually)
        if let Some(group) = layout.opacity_group {
            self.draw_group_card(rt, brush, group, pal);
            let ppal = PaperPalette::from_theme(&s.default_style.theme);
            let accent_col = rgb(ppal.pin_head_rgb.0, ppal.pin_head_rgb.1, ppal.pin_head_rgb.2);
            let pct = opacity_to_percent(s.default_style.opacity);

            let badge = RectF::from_xywh(group.right - 14.0 - 48.0, group.top + 12.0, 48.0, 22.0);
            fill_round_rect(rt, brush, badge, 11.0, pal.bg_control);
            self.draw_text(
                rt,
                brush,
                &format!("{pct}%"),
                &self.formats.ui_small_center,
                badge,
                pal.text_primary,
            );
            self.draw_text(
                rt,
                brush,
                "Độ trong suốt mặc định",
                &self.formats.ui_medium,
                RectF::new(group.left + 14.0, group.top + 12.0, badge.left - 10.0, group.top + 34.0),
                pal.text_primary,
            );

            self.draw_horizontal_opacity_slider(
                rt,
                brush,
                layout.opacity_slider_track,
                s.default_style.opacity,
                accent_col,
                *state.hover == ManagerHit::SettingOpacitySlider,
                pal,
            );

            self.draw_text(
                rt,
                brush,
                "Chỉ áp dụng cho ghi chú tạo mới. Chỉnh riêng trên từng tờ ghi chú.",
                &self.formats.ui_small,
                RectF::new(
                    group.left + 14.0,
                    layout.opacity_slider_track.bottom + 8.0,
                    group.right - 14.0,
                    group.bottom - 8.0,
                ),
                pal.text_secondary,
            );
        }

        // 5. Default Note Size (3 Presets + Width / Height steppers)
        if let Some(group) = layout.size_group {
            self.draw_group_card(rt, brush, group, pal);
            let tile = RectF::from_xywh(group.left + 14.0, group.top + 11.0, 22.0, 22.0);
            self.draw_squircle_tile(rt, brush, tile, 6.0, rgb(0x30, 0xB0, 0xC7), SquircleGlyph::Resize);
            self.draw_text(
                rt,
                brush,
                "Kích thước mặc định",
                &self.formats.ui_medium,
                RectF::new(tile.right + 10.0, group.top + 11.0, group.right - 14.0, group.top + 33.0),
                pal.text_primary,
            );
            let bar = RectF::new(
                layout.size_presets[0].1.left - 3.0,
                layout.size_presets[0].1.top - 3.0,
                layout.size_presets[2].1.right + 3.0,
                layout.size_presets[2].1.bottom + 3.0,
            );
            fill_round_rect(rt, brush, bar, 8.0, pal.bg_control);
            for (idx, rect) in &layout.size_presets {
                let (name, pw, ph) = NOTE_SIZE_PRESETS[*idx];
                let active = s.default_width == pw && s.default_height == ph;
                let hovered = *state.hover == ManagerHit::SettingSizePreset(*idx);
                if active {
                    let sh = RectF::new(rect.left, rect.top + 1.0, rect.right, rect.bottom + 1.0);
                    fill_round_rect(rt, brush, sh, 6.0, pal.shadow_soft);
                    fill_round_rect(rt, brush, *rect, 6.0, pal.bg_control_thumb);
                } else if hovered {
                    fill_round_rect(rt, brush, *rect, 6.0, pal.bg_hover);
                }
                self.draw_text(
                    rt,
                    brush,
                    &format!("{name} ({pw}×{ph})"),
                    &self.formats.ui_small_center,
                    *rect,
                    if active {
                        pal.text_primary
                    } else {
                        pal.text_secondary
                    },
                );
            }

            draw_line(rt, brush, group.left + 14.0, group.top + 74.0, group.right - 14.0, group.top + 74.0, pal.border_hairline, 0.75, None);
            self.draw_stepper_row(
                rt,
                brush,
                "Chiều rộng",
                &format!("{} px", s.default_width),
                RectF::new(group.left + 14.0, layout.width_minus.top, layout.width_minus.left - 8.0, layout.width_minus.bottom),
                layout.width_minus,
                layout.width_value,
                layout.width_plus,
                ManagerHit::SettingWidthMinus,
                ManagerHit::SettingWidthPlus,
                state.hover,
                state.pressed,
                pal,
            );
            draw_line(rt, brush, group.left + 14.0, group.top + 118.0, group.right - 14.0, group.top + 118.0, pal.border_hairline, 0.75, None);
            self.draw_stepper_row(
                rt,
                brush,
                "Chiều cao",
                &format!("{} px", s.default_height),
                RectF::new(group.left + 14.0, layout.height_minus.top, layout.height_minus.left - 8.0, layout.height_minus.bottom),
                layout.height_minus,
                layout.height_value,
                layout.height_plus,
                ManagerHit::SettingHeightMinus,
                ManagerHit::SettingHeightPlus,
                state.hover,
                state.pressed,
                pal,
            );
        }
    }

    fn draw_studio_behavior(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        layout: &StudioViewLayout,
        state: &StudioRenderState<'_>,
        pal: &UiPalette,
    ) {
        let s = state.settings;
        if let Some(group) = layout.startup_group {
            self.draw_group_card(rt, brush, group, pal);

            // Row 1: Startup
            let t1 = RectF::from_xywh(group.left + 14.0, layout.startup_row.center_y() - 11.0, 22.0, 22.0);
            self.draw_squircle_tile(rt, brush, t1, 6.0, rgb(0x34, 0xC7, 0x59), SquircleGlyph::Bolt);
            self.draw_text(
                rt,
                brush,
                "Khởi động cùng Windows",
                &self.formats.ui_medium,
                RectF::new(t1.right + 10.0, layout.startup_row.top, layout.startup_toggle.left - 10.0, layout.startup_row.bottom),
                pal.text_primary,
            );
            self.draw_toggle_switch(rt, brush, layout.startup_toggle, s.launch_on_startup, pal);

            // Inset hairline divider aligned with label start!
            draw_line(
                rt,
                brush,
                t1.right + 10.0,
                layout.startup_row.bottom,
                group.right - 14.0,
                layout.startup_row.bottom,
                pal.border_hairline,
                0.75,
                None,
            );

            // Row 2: Always on top
            let t2 = RectF::from_xywh(group.left + 14.0, layout.topmost_row.center_y() - 11.0, 22.0, 22.0);
            self.draw_squircle_tile(rt, brush, t2, 6.0, rgb(0xFF, 0x95, 0x00), SquircleGlyph::Pin);
            self.draw_text(
                rt,
                brush,
                "Luôn ghim ghi chú trên cùng",
                &self.formats.ui_medium,
                RectF::new(t2.right + 10.0, layout.topmost_row.top, layout.topmost_toggle.left - 10.0, layout.topmost_row.bottom),
                pal.text_primary,
            );
            self.draw_toggle_switch(rt, brush, layout.topmost_toggle, s.default_always_on_top, pal);
        }

        if let Some(group) = layout.autohide_group {
            self.draw_group_card(rt, brush, group, pal);
            let t3 = RectF::from_xywh(group.left + 14.0, layout.autohide_row.center_y() - 11.0, 22.0, 22.0);
            self.draw_squircle_tile(rt, brush, t3, 6.0, rgb(0x0A, 0x84, 0xFF), SquircleGlyph::Clock);
            self.draw_text(
                rt,
                brush,
                "Tự động ẩn thông minh",
                &self.formats.ui_semibold,
                RectF::new(t3.right + 10.0, layout.autohide_row.top + 2.0, layout.autohide_toggle.left - 10.0, layout.autohide_row.bottom - 2.0),
                pal.text_primary,
            );
            self.draw_toggle_switch(rt, brush, layout.autohide_toggle, s.auto_hide_enabled, pal);

            draw_line(rt, brush, group.left + 14.0, layout.autohide_row.bottom, group.right - 14.0, layout.autohide_row.bottom, pal.border_hairline, 0.75, None);

            let ah_enabled = s.auto_hide_enabled;
            let bar_bg = if ah_enabled {
                pal.bg_control
            } else {
                with_alpha(pal.bg_control, 0.45)
            };
            fill_round_rect(rt, brush, layout.autohide_presets_bar, 8.0, bar_bg);
            for (mins, rect) in &layout.autohide_presets {
                let active = s.auto_hide_minutes == *mins;
                let hovered = ah_enabled && *state.hover == ManagerHit::SettingAutoHidePreset(*mins);
                if active {
                    if ah_enabled {
                        let sh = RectF::new(rect.left, rect.top + 1.0, rect.right, rect.bottom + 1.0);
                        fill_round_rect(rt, brush, sh, 6.0, pal.shadow_soft);
                    }
                    fill_round_rect(
                        rt,
                        brush,
                        *rect,
                        6.0,
                        if ah_enabled {
                            pal.bg_control_thumb
                        } else {
                            with_alpha(pal.bg_control_thumb, 0.45)
                        },
                    );
                } else if hovered {
                    fill_round_rect(rt, brush, *rect, 6.0, pal.bg_hover);
                }
                self.draw_text(
                    rt,
                    brush,
                    &format!("{mins}p"),
                    &self.formats.ui_small_center,
                    *rect,
                    if !ah_enabled {
                        with_alpha(pal.text_muted, 0.65)
                    } else if active {
                        pal.text_primary
                    } else {
                        pal.text_secondary
                    },
                );
            }

            self.draw_stepper_row_enabled(
                rt,
                brush,
                "Thời gian chờ tùy chỉnh",
                &format!("{} phút", s.auto_hide_minutes),
                RectF::new(group.left + 14.0, layout.autohide_minus.top, layout.autohide_minus.left - 8.0, layout.autohide_minus.bottom),
                layout.autohide_minus,
                layout.autohide_value,
                layout.autohide_plus,
                ManagerHit::SettingAutoHideMinus,
                ManagerHit::SettingAutoHidePlus,
                ah_enabled,
                state.hover,
                state.pressed,
                pal,
            );
            self.draw_text(
                rt,
                brush,
                "Khi bị cửa sổ khác che và không tương tác quá thời gian chờ, ghi chú tự thu thành bong bóng. Khi thoáng lại trên 1.5 giây, ghi chú tự mở ra.",
                &self.formats.ui_small,
                layout.autohide_desc,
                if ah_enabled {
                    pal.text_secondary
                } else {
                    pal.text_muted
                },
            );
        }
    }

    fn draw_studio_data_about(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        logo: Option<&ID2D1Bitmap>,
        layout: &StudioViewLayout,
        state: &StudioRenderState<'_>,
        pal: &UiPalette,
    ) {
        if let Some(group) = layout.data_group {
            self.draw_group_card(rt, brush, group, pal);
            let tile = RectF::from_xywh(group.left + 14.0, group.top + 13.0, 22.0, 22.0);
            self.draw_squircle_tile(rt, brush, tile, 6.0, rgb(0x5E, 0x5C, 0xE6), SquircleGlyph::Folder);
            self.draw_text(
                rt,
                brush,
                "Thư mục dữ liệu cục bộ",
                &self.formats.ui_semibold,
                RectF::new(tile.right + 10.0, group.top + 12.0, group.right - 14.0, group.top + 36.0),
                pal.text_primary,
            );
            self.draw_text(
                rt,
                brush,
                state.data_dir_display,
                &self.formats.ui_small,
                layout.data_path_rect,
                pal.text_secondary,
            );

            let btn = layout.open_folder_btn;
            let active = *state.hover == ManagerHit::OpenDataFolder;
            let press = *state.pressed == ManagerHit::OpenDataFolder;
            fill_round_rect(
                rt,
                brush,
                btn,
                8.0,
                if press {
                    pal.bg_press
                } else if active {
                    pal.accent_soft
                } else {
                    pal.bg_control
                },
            );
            stroke_round_rect(
                rt,
                brush,
                btn,
                8.0,
                if active { pal.accent } else { pal.border_hairline },
                1.0,
            );
            self.draw_text(
                rt,
                brush,
                "Mở thư mục",
                &self.formats.ui_small_center,
                btn,
                pal.text_primary,
            );
        }

        if let Some(group) = layout.shortcuts_group {
            self.draw_group_card(rt, brush, group, pal);
            self.draw_text(
                rt,
                brush,
                "Phím tắt nhanh",
                &self.formats.ui_semibold,
                RectF::new(group.left + 14.0, group.top + 8.0, group.right - 14.0, group.top + 28.0),
                pal.text_primary,
            );
            let shortcuts = [
                ("Ctrl + N", "Tạo ghi chú mới"),
                ("Ctrl + F", "Tìm kiếm nhanh ghi chú"),
                ("Ctrl + ,", "Mở trang Tùy biến Studio"),
                ("Mũi tên / Enter", "Di chuyển, mở hoặc Delete để xóa ghi chú"),
                ("Esc", "Xóa tìm kiếm hoặc quay về danh sách"),
            ];
            for (i, ((key, desc), row)) in shortcuts.iter().zip(layout.shortcut_rows.iter()).enumerate() {
                if i > 0 {
                    draw_line(rt, brush, row.left, row.top, row.right, row.top, pal.border_hairline, 0.75, None);
                }
                let cap_w = 98.0;
                let cap = RectF::from_xywh(row.left, row.center_y() - 10.5, cap_w, 21.0);
                fill_round_rect(rt, brush, cap, 5.0, pal.bg_keycap);
                stroke_round_rect(rt, brush, cap, 5.0, pal.border_subtle, 0.75);
                self.draw_text(rt, brush, key, &self.formats.ui_small_center, cap, pal.text_primary);
                self.draw_text(
                    rt,
                    brush,
                    desc,
                    &self.formats.ui_small,
                    RectF::new(cap.right + 12.0, row.top + 9.0, row.right, row.bottom),
                    pal.text_secondary,
                );
            }
        }

        if let Some(group) = layout.about_group {
            self.draw_group_card(rt, brush, group, pal);
            self.draw_logo_bitmap(rt, brush, logo, layout.about_logo_rect);
            self.draw_text(
                rt,
                brush,
                "RiNotes",
                &self.formats.brand,
                layout.about_title_rect,
                pal.text_primary,
            );
            self.draw_text(
                rt,
                brush,
                &format!("Phiên bản v{}", env!("CARGO_PKG_VERSION")),
                &self.formats.ui_small,
                layout.about_version_rect,
                pal.text_secondary,
            );
            self.draw_text(
                rt,
                brush,
                "Ứng dụng ghi chú dán gọn nhẹ cho Windows · lưu cục bộ bằng JSON.",
                &self.formats.ui_small,
                layout.about_desc_rect,
                pal.text_muted,
            );
        }

        if layout.reset_defaults_btn.width() > 0.0 {
            let btn = layout.reset_defaults_btn;
            let hovered = *state.hover == ManagerHit::ResetDefaults;
            let pressed = *state.pressed == ManagerHit::ResetDefaults;
            fill_round_rect(
                rt,
                brush,
                btn,
                8.0,
                if pressed {
                    pal.bg_press
                } else if hovered {
                    pal.bg_hover
                } else {
                    pal.bg_surface
                },
            );
            stroke_round_rect(
                rt,
                brush,
                btn,
                8.0,
                if hovered { pal.border_subtle } else { pal.border_hairline },
                1.0,
            );
            self.draw_text(
                rt,
                brush,
                "Khôi phục cài đặt mặc định",
                &self.formats.ui_small_center,
                btn,
                pal.text_secondary,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_appearance_thumbnail(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        rect: RectF,
        mode: AppearanceMode,
        selected: bool,
        hovered: bool,
        pal: &UiPalette,
    ) {
        let preview = RectF::new(rect.left + 2.0, rect.top + 2.0, rect.right - 2.0, rect.bottom - 18.0);
        let draw_mini = |r: RectF, dark: bool| {
            let bg = if dark { rgb(0x22, 0x22, 0x25) } else { rgb(0xF7, 0xF7, 0xF9) };
            let bar = if dark { rgb(0x30, 0x30, 0x34) } else { rgb(0xE8, 0xE8, 0xEC) };
            let note = if dark { rgb(0x45, 0x3C, 0x20) } else { rgb(0xFF, 0xF2, 0xB8) };
            fill_round_rect(rt, brush, r, 7.0, bg);
            let top_b = RectF::new(r.left, r.top, r.right, r.top + 11.0);
            fill_round_rect(rt, brush, top_b, 7.0, bar);
            let card = RectF::new(r.left + 8.0, r.top + 17.0, r.right - 8.0, r.bottom - 7.0);
            fill_round_rect(rt, brush, card, 4.0, note);
        };

        if mode == AppearanceMode::System {
            let mid = preview.center_x();
            let left_clip = to_d2d_rect(RectF::new(preview.left, preview.top, mid, preview.bottom));
            // SAFETY: Paired with `PopAxisAlignedClip`.
            unsafe { rt.PushAxisAlignedClip(&left_clip, D2D1_ANTIALIAS_MODE_ALIASED) };
            draw_mini(preview, false);
            // SAFETY: Matches `PushAxisAlignedClip`.
            unsafe { rt.PopAxisAlignedClip() };
            let right_clip = to_d2d_rect(RectF::new(mid, preview.top, preview.right, preview.bottom));
            // SAFETY: Paired with `PopAxisAlignedClip`.
            unsafe { rt.PushAxisAlignedClip(&right_clip, D2D1_ANTIALIAS_MODE_ALIASED) };
            draw_mini(preview, true);
            // SAFETY: Matches `PushAxisAlignedClip`.
            unsafe { rt.PopAxisAlignedClip() };
        } else {
            draw_mini(preview, mode == AppearanceMode::Dark);
        }

        stroke_round_rect(
            rt,
            brush,
            preview,
            7.0,
            if selected {
                pal.accent
            } else if hovered {
                pal.border_subtle
            } else {
                pal.border_hairline
            },
            if selected { 2.2 } else { 1.0 },
        );

        let label = match mode {
            AppearanceMode::Light => "Sáng",
            AppearanceMode::Dark => "Tối",
            AppearanceMode::System => "Hệ thống",
        };
        let lr = RectF::new(rect.left, preview.bottom + 3.0, rect.right, rect.bottom + 2.0);
        self.draw_text(
            rt,
            brush,
            label,
            &self.formats.ui_small_center,
            lr,
            if selected {
                pal.text_primary
            } else {
                pal.text_secondary
            },
        );
    }

    fn draw_vertical_opacity_capsule(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        track: RectF,
        opacity: u8,
        fill_color: D2D1_COLOR_F,
        pal: &UiPalette,
    ) {
        let radius = track.width() * 0.5;
        fill_round_rect(rt, brush, track, radius, pal.bg_control);

        let ratio = opacity_to_ratio(opacity);
        let min_fill = track.width().min(track.height());
        let fill_h = (track.height() * ratio).max(min_fill).min(track.height());
        let fill_top = (track.bottom - fill_h).clamp(track.top, track.bottom);

        let fill_clip = to_d2d_rect(RectF::new(track.left, fill_top, track.right, track.bottom));
        // SAFETY: Paired with `PopAxisAlignedClip`.
        unsafe {
            rt.PushAxisAlignedClip(&fill_clip, D2D1_ANTIALIAS_MODE_ALIASED);
        }
        fill_round_rect(rt, brush, track, radius, fill_color);
        // SAFETY: Matches `PushAxisAlignedClip`.
        unsafe {
            rt.PopAxisAlignedClip();
        }

        // Crisp white grip bar near the active top level.
        let grip_w = (track.width() * 0.54).max(8.0);
        let grip_h = 2.6;
        let grip_top = (fill_top + 6.0).min(track.bottom - 16.0);
        if grip_top > track.top + 4.0 {
            let grip = RectF::from_xywh(track.center_x() - grip_w * 0.5, grip_top, grip_w, grip_h);
            fill_round_rect(rt, brush, grip, grip_h * 0.5, rgba(255, 255, 255, 0.92));
        }

        // Subtle sun-dot opacity glyph at the bottom of the capsule.
        fill_circle(
            rt,
            brush,
            track.center_x(),
            track.bottom - 9.0,
            2.6,
            rgba(28, 25, 23, 0.55),
        );
        stroke_round_rect(rt, brush, track, radius, pal.border_subtle, 1.0);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_horizontal_opacity_slider(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        track: RectF,
        opacity: u8,
        fill_color: D2D1_COLOR_F,
        hovered: bool,
        pal: &UiPalette,
    ) {
        let cy = track.center_y();
        let rail_h = 6.0;
        let rail = RectF::from_xywh(track.left, cy - rail_h * 0.5, track.width(), rail_h);
        fill_round_rect(rt, brush, rail, rail_h * 0.5, pal.bg_control);
        stroke_round_rect(rt, brush, rail, rail_h * 0.5, pal.border_hairline, 0.75);

        let ratio = opacity_to_ratio(opacity).clamp(0.0, 1.0);
        let thumb_r = 9.0;
        let usable_w = (track.width() - thumb_r * 2.0).max(1.0);
        let thumb_cx = track.left + thumb_r + usable_w * ratio;

        let active_rail = RectF::new(rail.left, rail.top, thumb_cx.max(rail.left + rail_h), rail.bottom);
        fill_round_rect(rt, brush, active_rail, rail_h * 0.5, fill_color);

        // Soft shadow + white circular knob.
        fill_circle(rt, brush, thumb_cx, cy + 1.5, thumb_r + 0.5, rgba(0, 0, 0, 0.16));
        fill_circle(rt, brush, thumb_cx, cy, thumb_r, rgb(0xFF, 0xFF, 0xFF));
        stroke_circle(
            rt,
            brush,
            thumb_cx,
            cy,
            thumb_r,
            if hovered { pal.accent } else { pal.border_subtle },
            if hovered { 1.6 } else { 1.0 },
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_stepper_row(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        label: &str,
        value_text: &str,
        label_rect: RectF,
        minus_rect: RectF,
        val_rect: RectF,
        plus_rect: RectF,
        minus_hit: ManagerHit,
        plus_hit: ManagerHit,
        hover: &ManagerHit,
        pressed: &ManagerHit,
        pal: &UiPalette,
    ) {
        self.draw_stepper_row_enabled(
            rt,
            brush,
            label,
            value_text,
            label_rect,
            minus_rect,
            val_rect,
            plus_rect,
            minus_hit,
            plus_hit,
            true,
            hover,
            pressed,
            pal,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_stepper_row_enabled(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        label: &str,
        value_text: &str,
        label_rect: RectF,
        minus_rect: RectF,
        val_rect: RectF,
        plus_rect: RectF,
        minus_hit: ManagerHit,
        plus_hit: ManagerHit,
        enabled: bool,
        hover: &ManagerHit,
        pressed: &ManagerHit,
        pal: &UiPalette,
    ) {
        let label_col = if enabled {
            pal.text_primary
        } else {
            pal.text_muted
        };
        let value_col = if enabled {
            pal.text_secondary
        } else {
            with_alpha(pal.text_muted, 0.70)
        };
        let glyph_col = if enabled {
            pal.text_primary
        } else {
            with_alpha(pal.text_muted, 0.60)
        };

        self.draw_text(rt, brush, label, &self.formats.ui_medium, label_rect, label_col);
        for (r, is_plus, hit) in [(minus_rect, false, minus_hit), (plus_rect, true, plus_hit)] {
            let bg = if !enabled {
                with_alpha(pal.bg_control, 0.45)
            } else if *pressed == hit {
                pal.bg_press
            } else if *hover == hit {
                pal.bg_hover
            } else {
                pal.bg_control
            };
            fill_round_rect(rt, brush, r, 7.0, bg);
            stroke_round_rect(rt, brush, r, 7.0, pal.border_hairline, 0.75);
            if is_plus {
                self.draw_plus_icon(rt, brush, r.center_x(), r.center_y(), 4.5, glyph_col);
            } else {
                draw_line(
                    rt,
                    brush,
                    r.center_x() - 4.5,
                    r.center_y(),
                    r.center_x() + 4.5,
                    r.center_y(),
                    glyph_col,
                    1.6,
                    Some(&self.round_stroke),
                );
            }
        }
        self.draw_text(
            rt,
            brush,
            value_text,
            &self.formats.ui_small_center,
            val_rect,
            value_col,
        );
    }

    fn draw_group_card(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        rect: RectF,
        pal: &UiPalette,
    ) {
        let shadow = RectF::new(rect.left, rect.top + 1.0, rect.right, rect.bottom + 1.0);
        fill_round_rect(rt, brush, shadow, STUDIO_GROUP_RADIUS_DIP, pal.shadow_soft);
        fill_round_rect(rt, brush, rect, STUDIO_GROUP_RADIUS_DIP, pal.bg_surface);
        stroke_round_rect(rt, brush, rect, STUDIO_GROUP_RADIUS_DIP, pal.border_hairline, 1.0);
    }

    fn draw_toggle_switch(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        rect: RectF,
        enabled: bool,
        pal: &UiPalette,
    ) {
        let r = rect.height() * 0.5;
        fill_round_rect(rt, brush, rect, r, if enabled { pal.toggle_on } else { pal.bg_control });
        let knob_r = r - 2.5;
        let knob_cx = if enabled {
            rect.right - r
        } else {
            rect.left + r
        };
        fill_circle(rt, brush, knob_cx, rect.center_y() + 0.8, knob_r, rgba(0, 0, 0, 0.16));
        fill_circle(rt, brush, knob_cx, rect.center_y(), knob_r, rgb(0xFF, 0xFF, 0xFF));
    }

    fn draw_squircle_tile(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        rect: RectF,
        radius: f32,
        bg: D2D1_COLOR_F,
        glyph: SquircleGlyph,
    ) {
        fill_round_rect(rt, brush, rect, radius, bg);
        let white = rgb(0xFF, 0xFF, 0xFF);
        let cx = rect.center_x();
        let cy = rect.center_y();
        match glyph {
            SquircleGlyph::Palette => {
                fill_circle(rt, brush, cx - 2.6, cy - 2.0, 2.0, white);
                fill_circle(rt, brush, cx + 2.6, cy - 2.0, 2.0, rgba(255, 255, 255, 0.78));
                fill_circle(rt, brush, cx, cy + 2.6, 2.2, rgba(255, 255, 255, 0.9));
            }
            SquircleGlyph::Sliders => {
                draw_line(rt, brush, cx - 4.5, cy - 2.5, cx + 4.5, cy - 2.5, white, 1.3, Some(&self.round_stroke));
                draw_line(rt, brush, cx - 4.5, cy + 2.5, cx + 4.5, cy + 2.5, white, 1.3, Some(&self.round_stroke));
                fill_circle(rt, brush, cx - 1.5, cy - 2.5, 1.8, white);
                fill_circle(rt, brush, cx + 1.8, cy + 2.5, 1.8, white);
            }
            SquircleGlyph::Folder => {
                fill_round_rect(rt, brush, RectF::from_xywh(cx - 5.2, cy - 2.8, 10.4, 7.0), 1.5, white);
                fill_round_rect(rt, brush, RectF::from_xywh(cx - 5.2, cy - 4.5, 5.0, 2.8), 1.0, white);
            }
            SquircleGlyph::Frame => {
                stroke_round_rect(rt, brush, RectF::from_xywh(cx - 4.8, cy - 4.2, 9.6, 8.4), 2.0, white, 1.4);
            }
            SquircleGlyph::TextSize => {
                // Minimalist "T" serif-free typography glyph.
                draw_line(rt, brush, cx - 4.5, cy - 4.0, cx + 4.5, cy - 4.0, white, 1.6, Some(&self.round_stroke));
                draw_line(rt, brush, cx, cy - 4.0, cx, cy + 4.5, white, 1.6, Some(&self.round_stroke));
                draw_line(rt, brush, cx - 2.0, cy + 4.5, cx + 2.0, cy + 4.5, white, 1.3, Some(&self.round_stroke));
            }
            SquircleGlyph::Resize => {
                // Diagonal expand arrows.
                draw_line(rt, brush, cx - 4.2, cy + 4.2, cx + 4.2, cy - 4.2, white, 1.4, Some(&self.round_stroke));
                draw_line(rt, brush, cx + 1.0, cy - 4.2, cx + 4.2, cy - 4.2, white, 1.4, Some(&self.round_stroke));
                draw_line(rt, brush, cx + 4.2, cy - 4.2, cx + 4.2, cy - 1.0, white, 1.4, Some(&self.round_stroke));
                draw_line(rt, brush, cx - 4.2, cy + 1.0, cx - 4.2, cy + 4.2, white, 1.4, Some(&self.round_stroke));
                draw_line(rt, brush, cx - 4.2, cy + 4.2, cx - 1.0, cy + 4.2, white, 1.4, Some(&self.round_stroke));
            }
            SquircleGlyph::Bolt => {
                // SAFETY: `self.d2d_factory` is live and produces an owned `ID2D1PathGeometry`.
                if let Ok(geom) = unsafe { self.d2d_factory.CreatePathGeometry() }
                    // SAFETY: `geom` is freshly created and its sink is closed before drawing.
                    && let Ok(sink) = unsafe { geom.Open() }
                {
                    // SAFETY: Valid open sink matching figure begin/end and close lifecycle.
                    unsafe {
                        sink.BeginFigure(pt(cx + 1.0, cy - 5.5), D2D1_FIGURE_BEGIN_FILLED);
                        sink.AddLine(pt(cx - 3.8, cy + 0.4));
                        sink.AddLine(pt(cx + 0.2, cy + 0.4));
                        sink.AddLine(pt(cx - 1.0, cy + 5.5));
                        sink.AddLine(pt(cx + 3.8, cy - 0.5));
                        sink.AddLine(pt(cx - 0.2, cy - 0.5));
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        let _ = sink.Close();
                        brush.SetColor(&white);
                        rt.FillGeometry(&geom, brush, None);
                    }
                }
            }
            SquircleGlyph::Pin => {
                fill_circle(rt, brush, cx, cy - 2.4, 2.8, white);
                draw_line(rt, brush, cx, cy + 0.2, cx, cy + 5.2, white, 1.5, Some(&self.round_stroke));
            }
            SquircleGlyph::Clock => {
                stroke_circle(rt, brush, cx, cy, 4.8, white, 1.4);
                draw_line(rt, brush, cx, cy - 2.8, cx, cy, white, 1.3, Some(&self.round_stroke));
                draw_line(rt, brush, cx, cy, cx + 2.5, cy + 1.2, white, 1.3, Some(&self.round_stroke));
            }
        }
    }

    fn draw_scrollbar(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        thumb: Option<RectF>,
        hover: &ManagerHit,
        pressed: &ManagerHit,
        pal: &UiPalette,
    ) {
        if let Some(t) = thumb {
            let active = *hover == ManagerHit::ScrollbarThumb || *pressed == ManagerHit::ScrollbarThumb;
            let color = if active {
                with_alpha(pal.text_secondary, 0.72)
            } else {
                with_alpha(pal.text_muted, 0.42)
            };
            fill_round_rect(rt, brush, t, t.width() * 0.5, color);
        }
    }

    fn draw_logo_bitmap(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        logo: Option<&ID2D1Bitmap>,
        rect: RectF,
    ) {
        if let Some(bmp) = logo {
            let dest = to_d2d_rect(rect);
            // SAFETY: `rt` is inside `BeginDraw`/`EndDraw`, `bmp` belongs to `rt`, and `dest` is valid.
            unsafe {
                rt.DrawBitmap(
                    bmp,
                    Some(&dest),
                    1.0,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                );
            }
        } else {
            fill_round_rect(rt, brush, rect, rect.width() * 0.22, rgb(0xF2, 0xC9, 0x4C));
        }
    }

    fn draw_icon_btn_bg(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        rect: RectF,
        hovered: bool,
        pressed: bool,
        pal: &UiPalette,
    ) {
        if pressed {
            fill_round_rect(rt, brush, rect, 7.0, pal.bg_press);
        } else if hovered {
            fill_round_rect(rt, brush, rect, 7.0, pal.bg_hover);
        }
    }

    fn draw_text(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        text: &str,
        format: &IDWriteTextFormat,
        rect: RectF,
        color: D2D1_COLOR_F,
    ) {
        if rect.width() <= 1.0 || rect.height() <= 1.0 || text.is_empty() {
            return;
        }
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let d2d = to_d2d_rect(rect);
        // SAFETY: `rt`, `brush`, `format`, and `utf16` remain alive during `DrawText`.
        unsafe {
            brush.SetColor(&color);
            rt.DrawText(
                &utf16,
                format,
                &d2d,
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                Default::default(),
            );
        }
    }

    fn draw_overlay(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        overlay: &OverlayRenderState<'_>,
        hover: &ManagerHit,
        pressed: &ManagerHit,
        pal: &UiPalette,
    ) {
        if let Some(menu) = &overlay.context_menu {
            self.draw_context_menu(rt, brush, menu, hover, pressed, pal);
        }
        if let Some(modal) = &overlay.confirm_modal {
            self.draw_confirm_modal(rt, brush, modal, hover, pressed, pal);
        }
        if let Some(toast) = &overlay.toast {
            self.draw_toast(rt, brush, toast, hover, pressed, pal);
        }
    }

    fn draw_context_menu(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        menu: &ContextMenuRenderState<'_>,
        hover: &ManagerHit,
        pressed: &ManagerHit,
        pal: &UiPalette,
    ) {
        let card = menu.layout.card;
        let radius = 10.0;

        // Soft layered elevation shadow.
        let s1 = RectF::from_xywh(card.left - 1.5, card.top + 6.0, card.width() + 3.0, card.height() + 2.0);
        let s2 = RectF::from_xywh(card.left, card.top + 2.0, card.width(), card.height());
        fill_round_rect(rt, brush, s1, radius + 1.5, rgba(0, 0, 0, if pal.is_dark { 0.42 } else { 0.14 }));
        fill_round_rect(rt, brush, s2, radius, rgba(0, 0, 0, if pal.is_dark { 0.24 } else { 0.07 }));

        let surface = if pal.is_dark { rgb(0x2C, 0x2C, 0x2F) } else { rgb(0xFF, 0xFF, 0xFF) };
        fill_round_rect(rt, brush, card, radius, surface);
        stroke_round_rect(rt, brush, card, radius, pal.border_subtle, 1.0);
        draw_line(
            rt,
            brush,
            card.left + radius,
            card.top + 1.0,
            card.right - radius,
            card.top + 1.0,
            pal.specular_top,
            1.0,
            None,
        );

        if let Some(sep_y) = menu.layout.separator_y {
            draw_line(
                rt,
                brush,
                card.left + 10.0,
                sep_y,
                card.right - 10.0,
                sep_y,
                pal.border_hairline,
                1.0,
                None,
            );
        }

        let danger_fg = if pal.is_dark {
            rgb(0xFF, 0x69, 0x61)
        } else {
            rgb(0xDC, 0x26, 0x26)
        };
        let danger_hover_bg = if pal.is_dark {
            rgba(255, 69, 58, 0.20)
        } else {
            rgba(220, 38, 38, 0.10)
        };
        let danger_press_bg = if pal.is_dark {
            rgba(255, 69, 58, 0.30)
        } else {
            rgba(220, 38, 38, 0.16)
        };

        for (idx, (item, rect)) in menu.items.iter().zip(menu.layout.item_rects.iter()).enumerate() {
            let is_hover = *hover == ManagerHit::ContextMenuItem(idx);
            let is_press = *pressed == ManagerHit::ContextMenuItem(idx);
            if is_press {
                fill_round_rect(
                    rt,
                    brush,
                    *rect,
                    6.5,
                    if item.destructive { danger_press_bg } else { pal.bg_press },
                );
            } else if is_hover {
                fill_round_rect(
                    rt,
                    brush,
                    *rect,
                    6.5,
                    if item.destructive { danger_hover_bg } else { pal.bg_hover },
                );
            }

            let fg = if item.destructive {
                danger_fg
            } else {
                pal.text_primary
            };
            let icon_fg = if item.destructive {
                danger_fg
            } else if is_hover {
                pal.text_primary
            } else {
                pal.text_secondary
            };

            let icx = rect.left + 15.0;
            let icy = rect.center_y();
            match item.icon {
                ContextMenuIcon::Open => {
                    // Minimal open-window square + diagonal arrow.
                    let bx = RectF::from_xywh(icx - 5.2, icy - 4.4, 9.6, 9.6);
                    stroke_round_rect(rt, brush, bx, 2.0, icon_fg, 1.3);
                    draw_line(rt, brush, icx - 1.0, icy + 1.0, icx + 4.4, icy - 4.4, icon_fg, 1.35, Some(&self.round_stroke));
                    draw_line(rt, brush, icx + 1.2, icy - 4.4, icx + 4.4, icy - 4.4, icon_fg, 1.35, Some(&self.round_stroke));
                    draw_line(rt, brush, icx + 4.4, icy - 4.4, icx + 4.4, icy - 1.2, icon_fg, 1.35, Some(&self.round_stroke));
                }
                ContextMenuIcon::Bubble => {
                    // Minimal circular bubble badge icon.
                    stroke_circle(rt, brush, icx, icy, 5.4, icon_fg, 1.3);
                    fill_circle(rt, brush, icx, icy, 2.1, icon_fg);
                }
                ContextMenuIcon::Delete => {
                    let lid_y = icy - 3.6;
                    draw_line(rt, brush, icx - 5.0, lid_y, icx + 5.0, lid_y, icon_fg, 1.3, Some(&self.round_stroke));
                    draw_line(rt, brush, icx - 2.0, lid_y - 2.0, icx + 2.0, lid_y - 2.0, icon_fg, 1.3, Some(&self.round_stroke));
                    let bin = RectF::from_xywh(icx - 3.7, lid_y + 1.1, 7.4, 7.4);
                    stroke_round_rect(rt, brush, bin, 1.4, icon_fg, 1.25);
                }
            }

            let label_rect = RectF::new(rect.left + 30.0, rect.top, rect.right - 8.0, rect.bottom);
            self.draw_text(rt, brush, item.label, &self.formats.ui_medium, label_rect, fg);
        }
    }

    fn draw_confirm_modal(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        modal: &ConfirmModalRenderState<'_>,
        hover: &ManagerHit,
        pressed: &ManagerHit,
        pal: &UiPalette,
    ) {
        let layout = modal.layout;
        let backdrop_color = if pal.is_dark {
            rgba(0, 0, 0, 0.56)
        } else {
            rgba(0, 0, 0, 0.30)
        };
        let bd = to_d2d_rect(layout.backdrop);
        // SAFETY: `rt` and `brush` are live during `BeginDraw`..`EndDraw`.
        unsafe {
            brush.SetColor(&backdrop_color);
            rt.FillRectangle(&bd, brush);
        }

        // Layered soft shadow beneath the floating alert sheet.
        let card = layout.card;
        let radius = 16.0;
        let s1 = RectF::from_xywh(card.left - 2.0, card.top + 8.0, card.width() + 4.0, card.height() + 4.0);
        let s2 = RectF::from_xywh(card.left + 1.0, card.top + 3.0, card.width() - 2.0, card.height() + 1.0);
        fill_round_rect(rt, brush, s1, radius + 2.0, rgba(0, 0, 0, if pal.is_dark { 0.36 } else { 0.14 }));
        fill_round_rect(rt, brush, s2, radius + 1.0, rgba(0, 0, 0, if pal.is_dark { 0.24 } else { 0.08 }));

        // Main card surface + specular edge + hairline border.
        let surface = if pal.is_dark { rgb(0x2C, 0x2C, 0x2F) } else { rgb(0xFF, 0xFF, 0xFF) };
        fill_round_rect(rt, brush, card, radius, surface);
        stroke_round_rect(rt, brush, card, radius, pal.border_subtle, 1.0);
        let spec_y = card.top + 1.0;
        draw_line(
            rt,
            brush,
            card.left + radius,
            spec_y,
            card.right - radius,
            spec_y,
            pal.specular_top,
            1.0,
            None,
        );

        // Semantic icon badge.
        let (icx, icy) = layout.icon_center;
        let (badge_bg, badge_fg) = if modal.is_destructive {
            if pal.is_dark {
                (rgba(255, 69, 58, 0.20), rgb(0xFF, 0x69, 0x61))
            } else {
                (rgba(255, 59, 48, 0.12), rgb(0xDC, 0x26, 0x26))
            }
        } else if pal.is_dark {
            (rgba(245, 158, 11, 0.20), rgb(0xFB, 0xBF, 0x24))
        } else {
            (rgba(217, 119, 6, 0.13), rgb(0xB4, 0x53, 0x09))
        };
        fill_circle(rt, brush, icx, icy, layout.icon_radius, badge_bg);
        stroke_circle(rt, brush, icx, icy, layout.icon_radius, with_alpha(badge_fg, 0.28), 1.0);

        if modal.is_destructive {
            // Minimalist vector trash icon.
            let lid_y = icy - 6.0;
            draw_line(rt, brush, icx - 7.5, lid_y, icx + 7.5, lid_y, badge_fg, 1.6, Some(&self.round_stroke));
            draw_line(rt, brush, icx - 3.0, lid_y - 3.0, icx + 3.0, lid_y - 3.0, badge_fg, 1.6, Some(&self.round_stroke));
            draw_line(rt, brush, icx - 3.0, lid_y - 3.0, icx - 3.5, lid_y, badge_fg, 1.4, Some(&self.round_stroke));
            draw_line(rt, brush, icx + 3.0, lid_y - 3.0, icx + 3.5, lid_y, badge_fg, 1.4, Some(&self.round_stroke));
            let bin = RectF::from_xywh(icx - 5.5, lid_y + 1.5, 11.0, 11.5);
            stroke_round_rect(rt, brush, bin, 2.2, badge_fg, 1.5);
            draw_line(rt, brush, icx - 2.0, lid_y + 4.8, icx - 2.0, lid_y + 9.8, badge_fg, 1.3, Some(&self.round_stroke));
            draw_line(rt, brush, icx + 2.0, lid_y + 4.8, icx + 2.0, lid_y + 9.8, badge_fg, 1.3, Some(&self.round_stroke));
        } else {
            // Exclamation mark vector icon.
            draw_line(rt, brush, icx, icy - 7.5, icx, icy + 2.0, badge_fg, 2.2, Some(&self.round_stroke));
            fill_circle(rt, brush, icx, icy + 6.8, 1.6, badge_fg);
        }

        // Title & body.
        self.draw_text(rt, brush, modal.title, &self.formats.empty_title, layout.title_rect, pal.text_primary);
        self.draw_text(rt, brush, modal.message, &self.formats.empty_body, layout.body_rect, pal.text_secondary);

        // Secondary button (Cancel).
        let cancel_bg = if *pressed == ManagerHit::ModalCancel {
            pal.bg_press
        } else if *hover == ManagerHit::ModalCancel {
            if pal.is_dark { rgb(0x47, 0x47, 0x4B) } else { rgb(0xDC, 0xDC, 0xE2) }
        } else {
            pal.bg_control
        };
        fill_round_rect(rt, brush, layout.cancel_btn, 8.0, cancel_bg);
        stroke_round_rect(rt, brush, layout.cancel_btn, 8.0, pal.border_subtle, 1.0);
        if !modal.confirm_focused {
            let ring = RectF::new(
                layout.cancel_btn.left - 2.0,
                layout.cancel_btn.top - 2.0,
                layout.cancel_btn.right + 2.0,
                layout.cancel_btn.bottom + 2.0,
            );
            stroke_round_rect(rt, brush, ring, 9.5, with_alpha(pal.accent, 0.72), 1.5);
        }
        self.draw_text(rt, brush, modal.cancel_label, &self.formats.ui_semibold_center, layout.cancel_btn, pal.text_primary);

        // Primary button (Confirm / Destructive).
        let (confirm_base, confirm_hover, confirm_press, confirm_fg) = if modal.is_destructive {
            if pal.is_dark {
                (rgb(0xE0, 0x3E, 0x36), rgb(0xF0, 0x4E, 0x45), rgb(0xC9, 0x31, 0x2A), rgb(0xFF, 0xFF, 0xFF))
            } else {
                (rgb(0xE5, 0x39, 0x35), rgb(0xD3, 0x2F, 0x2F), rgb(0xB7, 0x1C, 0x1C), rgb(0xFF, 0xFF, 0xFF))
            }
        } else {
            (pal.accent, pal.accent_hover, rgb(0xD4, 0xA6, 0x24), pal.accent_on_fill)
        };
        let confirm_bg = if *pressed == ManagerHit::ModalConfirm {
            confirm_press
        } else if *hover == ManagerHit::ModalConfirm {
            confirm_hover
        } else {
            confirm_base
        };
        fill_round_rect(rt, brush, layout.confirm_btn, 8.0, confirm_bg);
        if modal.confirm_focused {
            let ring = RectF::new(
                layout.confirm_btn.left - 2.0,
                layout.confirm_btn.top - 2.0,
                layout.confirm_btn.right + 2.0,
                layout.confirm_btn.bottom + 2.0,
            );
            stroke_round_rect(rt, brush, ring, 9.5, with_alpha(confirm_base, 0.72), 1.5);
        }
        self.draw_text(rt, brush, modal.confirm_label, &self.formats.ui_semibold_center, layout.confirm_btn, confirm_fg);
    }

    fn draw_toast(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        toast: &ToastRenderState<'_>,
        hover: &ManagerHit,
        pressed: &ManagerHit,
        pal: &UiPalette,
    ) {
        let layout = toast.layout;
        let card = layout.card;
        let radius = 12.0;

        // Soft elevation shadow.
        let s1 = RectF::from_xywh(card.left - 1.0, card.top + 5.0, card.width() + 2.0, card.height() + 2.0);
        fill_round_rect(rt, brush, s1, radius + 1.0, rgba(0, 0, 0, if pal.is_dark { 0.40 } else { 0.14 }));

        let (bg, border, icon_bg, icon_fg) = match toast.kind {
            ToastKind::Success => {
                if pal.is_dark {
                    (rgb(0x28, 0x2F, 0x2A), rgba(74, 222, 128, 0.30), rgba(48, 209, 88, 0.22), rgb(0x4A, 0xDE, 0x80))
                } else {
                    (rgb(0xF6, 0xFD, 0xF8), rgba(21, 122, 52, 0.22), rgb(0xE3, 0xF5, 0xE9), rgb(0x15, 0x7A, 0x34))
                }
            }
            ToastKind::Info => {
                if pal.is_dark {
                    (rgb(0x26, 0x2C, 0x34), rgba(96, 165, 250, 0.30), rgba(96, 165, 250, 0.22), rgb(0x60, 0xA5, 0xFA))
                } else {
                    (rgb(0xF5, 0xF9, 0xFF), rgba(37, 99, 235, 0.20), rgb(0xE6, 0xF0, 0xFF), rgb(0x25, 0x63, 0xEB))
                }
            }
            ToastKind::Warning => {
                if pal.is_dark {
                    (rgb(0x32, 0x2D, 0x22), rgba(251, 191, 36, 0.34), rgba(245, 158, 11, 0.22), rgb(0xFB, 0xBF, 0x24))
                } else {
                    (rgb(0xFF, 0xFB, 0xF0), rgba(217, 119, 6, 0.25), rgb(0xFE, 0xF3, 0xC7), rgb(0xB4, 0x53, 0x09))
                }
            }
            ToastKind::Error => {
                if pal.is_dark {
                    (rgb(0x34, 0x25, 0x26), rgba(255, 105, 97, 0.34), rgba(255, 69, 58, 0.24), rgb(0xFF, 0x69, 0x61))
                } else {
                    (rgb(0xFF, 0xF5, 0xF5), rgba(220, 38, 38, 0.24), rgb(0xFE, 0xE2, 0xE2), rgb(0xDC, 0x26, 0x26))
                }
            }
        };

        fill_round_rect(rt, brush, card, radius, bg);
        stroke_round_rect(rt, brush, card, radius, border, 1.0);

        let (icx, icy) = layout.icon_center;
        fill_circle(rt, brush, icx, icy, layout.icon_radius, icon_bg);

        match toast.kind {
            ToastKind::Success => {
                draw_line(rt, brush, icx - 4.2, icy + 0.3, icx - 1.2, icy + 3.2, icon_fg, 1.8, Some(&self.round_stroke));
                draw_line(rt, brush, icx - 1.2, icy + 3.2, icx + 4.4, icy - 3.0, icon_fg, 1.8, Some(&self.round_stroke));
            }
            ToastKind::Info => {
                fill_circle(rt, brush, icx, icy - 3.6, 1.15, icon_fg);
                draw_line(rt, brush, icx, icy - 0.8, icx, icy + 4.3, icon_fg, 1.8, Some(&self.round_stroke));
            }
            ToastKind::Warning | ToastKind::Error => {
                draw_line(rt, brush, icx, icy - 4.4, icx, icy + 1.0, icon_fg, 1.8, Some(&self.round_stroke));
                fill_circle(rt, brush, icx, icy + 4.2, 1.15, icon_fg);
            }
        }

        self.draw_text(rt, brush, toast.message, &self.formats.toast_body, layout.text_rect, pal.text_primary);

        // Close button hover pill + X glyph.
        if *pressed == ManagerHit::ToastClose {
            fill_round_rect(rt, brush, layout.close_btn, 6.0, pal.bg_press);
        } else if *hover == ManagerHit::ToastClose {
            fill_round_rect(rt, brush, layout.close_btn, 6.0, pal.bg_hover);
        }
        let ccx = layout.close_btn.center_x();
        let ccy = layout.close_btn.center_y();
        let ch = 4.0;
        let x_col = if *hover == ManagerHit::ToastClose {
            pal.text_primary
        } else {
            pal.text_muted
        };
        draw_line(rt, brush, ccx - ch, ccy - ch, ccx + ch, ccy + ch, x_col, 1.5, Some(&self.round_stroke));
        draw_line(rt, brush, ccx - ch, ccy + ch, ccx + ch, ccy - ch, x_col, 1.5, Some(&self.round_stroke));
    }

    fn draw_plus_icon(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        half: f32,
        color: D2D1_COLOR_F,
    ) {
        draw_line(rt, brush, cx - half, cy, cx + half, cy, color, 1.8, Some(&self.round_stroke));
        draw_line(rt, brush, cx, cy - half, cx, cy + half, color, 1.8, Some(&self.round_stroke));
    }

    fn draw_x_icon(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        half: f32,
        color: D2D1_COLOR_F,
    ) {
        draw_line(rt, brush, cx - half, cy - half, cx + half, cy + half, color, 1.5, Some(&self.round_stroke));
        draw_line(rt, brush, cx + half, cy - half, cx - half, cy + half, color, 1.5, Some(&self.round_stroke));
    }

    fn draw_dots_icon(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        color: D2D1_COLOR_F,
    ) {
        for dx in [-4.5_f32, 0.0, 4.5] {
            fill_circle(rt, brush, cx + dx, cy, 1.4, color);
        }
    }

    fn draw_search_icon(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        color: D2D1_COLOR_F,
    ) {
        stroke_circle(rt, brush, cx - 1.2, cy - 1.2, 4.5, color, 1.4);
        draw_line(rt, brush, cx + 2.2, cy + 2.2, cx + 5.4, cy + 5.4, color, 1.5, Some(&self.round_stroke));
    }

    fn draw_sidebar_toggle_icon(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        expanded: bool,
        color: D2D1_COLOR_F,
    ) {
        let box_r = RectF::from_xywh(cx - 7.5, cy - 5.8, 15.0, 11.6);
        stroke_round_rect(rt, brush, box_r, 2.2, color, 1.3);
        let split_x = box_r.left + 4.8;
        draw_line(rt, brush, split_x, box_r.top + 1.0, split_x, box_r.bottom - 1.0, color, 1.2, None);
        if expanded {
            fill_round_rect(
                rt,
                brush,
                RectF::new(box_r.left + 1.4, box_r.top + 1.4, split_x - 0.6, box_r.bottom - 1.4),
                1.0,
                with_alpha(color, 0.45),
            );
        }
    }

    fn draw_back_chevron(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        color: D2D1_COLOR_F,
    ) {
        draw_line(rt, brush, cx + 2.5, cy - 5.0, cx - 2.5, cy, color, 1.8, Some(&self.round_stroke));
        draw_line(rt, brush, cx - 2.5, cy, cx + 2.5, cy + 5.0, color, 1.8, Some(&self.round_stroke));
    }

    fn draw_gear_icon(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        color: D2D1_COLOR_F,
    ) {
        stroke_circle(rt, brush, cx, cy, 4.4, color, 1.6);
        stroke_circle(rt, brush, cx, cy, 1.6, color, 1.2);
        for i in 0..8 {
            let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
            let (s, c) = ang.sin_cos();
            draw_line(
                rt,
                brush,
                cx + c * 5.2,
                cy + s * 5.2,
                cx + c * 7.2,
                cy + s * 7.2,
                color,
                1.7,
                Some(&self.round_stroke),
            );
        }
    }

    fn draw_visibility_icon(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        hidden: bool,
        color: D2D1_COLOR_F,
    ) {
        if let Some(geom) = &self.eye_geom {
            let translate = Matrix3x2 {
                m11: 1.0,
                m12: 0.0,
                m21: 0.0,
                m22: 1.0,
                m31: cx,
                m32: cy,
            };
            let identity = Matrix3x2 {
                m11: 1.0,
                m12: 0.0,
                m21: 0.0,
                m22: 1.0,
                m31: 0.0,
                m32: 0.0,
            };
            // SAFETY: `rt`, `brush`, and cached `geom` are live; transform is restored to identity
            // immediately after drawing the centered eye geometry.
            unsafe {
                rt.SetTransform(&translate);
                brush.SetColor(&color);
                rt.DrawGeometry(geom, brush, 1.35, Some(&self.round_stroke));
                rt.SetTransform(&identity);
            }
        }
        fill_circle(rt, brush, cx, cy, 1.9, color);
        if hidden {
            draw_line(
                rt,
                brush,
                cx - 5.6,
                cy + 4.8,
                cx + 5.6,
                cy - 4.8,
                color,
                1.5,
                Some(&self.round_stroke),
            );
        }
    }

    fn draw_checkmark(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        r: f32,
        color: D2D1_COLOR_F,
    ) {
        draw_line(
            rt,
            brush,
            cx - r * 0.85,
            cy + r * 0.05,
            cx - r * 0.15,
            cy + r * 0.72,
            color,
            1.8,
            Some(&self.round_stroke),
        );
        draw_line(
            rt,
            brush,
            cx - r * 0.15,
            cy + r * 0.72,
            cx + r * 0.9,
            cy - r * 0.62,
            color,
            1.8,
            Some(&self.round_stroke),
        );
    }
}

fn build_centered_eye_geometry(factory: &ID2D1Factory) -> Option<ID2D1PathGeometry> {
    // SAFETY: `factory` is live and produces an owned `ID2D1PathGeometry`.
    let geom = unsafe { factory.CreatePathGeometry().ok()? };
    // SAFETY: `geom` is freshly created and its sink is closed before returning.
    let sink = unsafe { geom.Open().ok()? };
    // SAFETY: Valid open sink matching figure begin/end and close lifecycle.
    unsafe {
        sink.BeginFigure(pt(-6.6, 0.0), D2D1_FIGURE_BEGIN_HOLLOW);
        sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
            point1: pt(0.0, -5.2),
            point2: pt(6.6, 0.0),
        });
        sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
            point1: pt(0.0, 5.2),
            point2: pt(-6.6, 0.0),
        });
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close().ok()?;
    }
    Some(geom)
}

#[derive(Clone, Copy)]
enum SquircleGlyph {
    Palette,
    Sliders,
    Folder,
    Frame,
    TextSize,
    Resize,
    Bolt,
    Pin,
    Clock,
}

fn fill_round_rect(
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    rect: RectF,
    radius: f32,
    color: D2D1_COLOR_F,
) {
    let rr = rounded(rect, radius);
    // SAFETY: `rt` and `brush` are live during `BeginDraw`..`EndDraw`.
    unsafe {
        brush.SetColor(&color);
        rt.FillRoundedRectangle(&rr, brush);
    }
}

fn stroke_round_rect(
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    rect: RectF,
    radius: f32,
    color: D2D1_COLOR_F,
    width: f32,
) {
    let rr = rounded(rect, radius);
    // SAFETY: `rt` and `brush` are live during `BeginDraw`..`EndDraw`.
    unsafe {
        brush.SetColor(&color);
        rt.DrawRoundedRectangle(&rr, brush, width, None);
    }
}

fn fill_circle(
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    cx: f32,
    cy: f32,
    radius: f32,
    color: D2D1_COLOR_F,
) {
    let e = D2D1_ELLIPSE {
        point: pt(cx, cy),
        radiusX: radius,
        radiusY: radius,
    };
    // SAFETY: `rt` and `brush` are live during `BeginDraw`..`EndDraw`.
    unsafe {
        brush.SetColor(&color);
        rt.FillEllipse(&e, brush);
    }
}

fn stroke_circle(
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    cx: f32,
    cy: f32,
    radius: f32,
    color: D2D1_COLOR_F,
    width: f32,
) {
    let e = D2D1_ELLIPSE {
        point: pt(cx, cy),
        radiusX: radius,
        radiusY: radius,
    };
    // SAFETY: `rt` and `brush` are live during `BeginDraw`..`EndDraw`.
    unsafe {
        brush.SetColor(&color);
        rt.DrawEllipse(&e, brush, width, None);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_line(
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    color: D2D1_COLOR_F,
    width: f32,
    style: Option<&ID2D1StrokeStyle>,
) {
    // SAFETY: `rt` and `brush` are live during `BeginDraw`..`EndDraw`.
    unsafe {
        brush.SetColor(&color);
        rt.DrawLine(pt(x0, y0), pt(x1, y1), brush, width, style);
    }
}
