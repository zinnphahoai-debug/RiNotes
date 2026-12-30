use rinotes_core::model::Visibility;
use rinotes_core::settings::{AppSettings, opacity_to_percent, opacity_to_ratio};
use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_IGNORE, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_PROPERTIES,
    D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_LINE_JOIN_ROUND,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_QUADRATIC_BEZIER_SEGMENT, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES, D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE, D2D1CreateFactory,
    ID2D1Bitmap, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_ITALIC,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_MEDIUM,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP, DWriteCreateFactory, IDWriteFactory, IDWriteInlineObject,
    IDWriteTextFormat,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::core::{HRESULT, Result, w};

use crate::mgr_layout::{
    CARD_ACCENT_BAR_DIP, CARD_FOOTER_HEIGHT_DIP, CARD_RADIUS_DIP, ManagerHit, NotesViewLayout,
    RectF, SettingsViewLayout, StickyCardLayout, VisibilityFilter, format_note_timestamp,
};
use crate::theme::LOGO_64_BGRA;

const D2DERR_RECREATE_TARGET: HRESULT = HRESULT(0x8899_000Cu32 as i32);

const BG_CANVAS: D2D1_COLOR_F = rgb(0xF6, 0xF7, 0xF9);
const BG_SURFACE: D2D1_COLOR_F = rgb(0xFF, 0xFF, 0xFF);
const BG_SEARCH: D2D1_COLOR_F = rgb(0xF1, 0xF3, 0xF5);
const BG_HOVER_NEUTRAL: D2D1_COLOR_F = rgb(0xEB, 0xEE, 0xF1);
const BG_PRESS_NEUTRAL: D2D1_COLOR_F = rgb(0xDE, 0xE2, 0xE6);
const BORDER_HAIRLINE: D2D1_COLOR_F = rgb(0xE5, 0xE7, 0xEB);
const BORDER_SUBTLE: D2D1_COLOR_F = rgb(0xD4, 0xD8, 0xDD);

const ACCENT_AMBER: D2D1_COLOR_F = rgb(0xF2, 0xC9, 0x4C);
const ACCENT_AMBER_ACTIVE: D2D1_COLOR_F = rgb(0xE6, 0xA8, 0x00);
const ACCENT_AMBER_SOFT: D2D1_COLOR_F = rgb(0xFF, 0xE6, 0x99);

const TEXT_PRIMARY: D2D1_COLOR_F = rgb(0x20, 0x21, 0x24);
const TEXT_BODY: D2D1_COLOR_F = rgb(0x3C, 0x40, 0x43);
const TEXT_SECONDARY: D2D1_COLOR_F = rgb(0x5F, 0x63, 0x68);
const TEXT_MUTED: D2D1_COLOR_F = rgb(0x80, 0x86, 0x8B);
const TEXT_DISABLED: D2D1_COLOR_F = rgb(0xA0, 0xA5, 0xAB);

const SUCCESS_BG: D2D1_COLOR_F = rgb(0xE6, 0xF4, 0xEA);
const SUCCESS_FG: D2D1_COLOR_F = rgb(0x13, 0x73, 0x33);
const DOT_EXPANDED: D2D1_COLOR_F = rgb(0x18, 0x80, 0x38);
const DOT_ROLLED: D2D1_COLOR_F = rgb(0xE3, 0x74, 0x00);
const DOT_BUBBLE: D2D1_COLOR_F = rgb(0x1A, 0x73, 0xE8);
const DOT_HIDDEN: D2D1_COLOR_F = rgb(0x80, 0x86, 0x8B);

const ROADMAP_PILLS: [&str; 2] = ["Hình dạng giấy", "Checklist"];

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

#[derive(Clone, Copy)]
struct StickyCardColors {
    strip: D2D1_COLOR_F,
    body: D2D1_COLOR_F,
    border: D2D1_COLOR_F,
}

fn sticky_card_colors(theme: &str) -> StickyCardColors {
    match theme {
        "pastel_blue" => StickyCardColors {
            strip: rgb(0x6A, 0xA6, 0xF8),
            body: rgb(0xED, 0xF4, 0xFF),
            border: rgb(0xCA, 0xDB, 0xF7),
        },
        "pastel_mint" => StickyCardColors {
            strip: rgb(0x4F, 0xD1, 0xA5),
            body: rgb(0xE9, 0xFB, 0xF4),
            border: rgb(0xBF, 0xE8, 0xD9),
        },
        "pastel_pink" => StickyCardColors {
            strip: rgb(0xF0, 0x8B, 0xB0),
            body: rgb(0xFE, 0xF0, 0xF5),
            border: rgb(0xF2, 0xCD, 0xD9),
        },
        "pastel_white" => StickyCardColors {
            strip: rgb(0xCB, 0xD5, 0xE1),
            body: rgb(0xFF, 0xFF, 0xFF),
            border: rgb(0xE0, 0xE3, 0xE7),
        },
        _ => StickyCardColors {
            strip: rgb(0xF2, 0xC9, 0x4C),
            body: rgb(0xFF, 0xF9, 0xDB),
            border: rgb(0xEC, 0xE2, 0xB6),
        },
    }
}

/// Per-frame visual state supplied when painting the Sticky Notes Manager view.
#[derive(Debug)]
pub struct NotesRenderState<'a> {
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

/// Per-frame visual state supplied when painting the Settings view.
#[derive(Debug)]
pub struct SettingsRenderState<'a> {
    pub settings: &'a AppSettings,
    pub data_dir_display: &'a str,
    pub saved_badge_visible: bool,
    pub hover: &'a ManagerHit,
    pub pressed: &'a ManagerHit,
}

struct TextFormats {
    brand: IDWriteTextFormat,
    card_title: IDWriteTextFormat,
    card_body: IDWriteTextFormat,
    card_empty: IDWriteTextFormat,
    ui_regular: IDWriteTextFormat,
    ui_medium: IDWriteTextFormat,
    ui_semibold: IDWriteTextFormat,
    ui_small: IDWriteTextFormat,
    ui_small_right: IDWriteTextFormat,
    ui_small_center: IDWriteTextFormat,
    ui_semibold_center: IDWriteTextFormat,
    section_title: IDWriteTextFormat,
    empty_title: IDWriteTextFormat,
    empty_body: IDWriteTextFormat,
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
                16.0,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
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
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                true,
            )?,
            ui_regular: make(
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                12.5,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            ui_medium: make(
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_FONT_STYLE_NORMAL,
                11.5,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            ui_semibold: make(
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                12.5,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            ui_small: make(
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_FONT_STYLE_NORMAL,
                10.5,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            ui_small_right: make(
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                10.5,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_TRAILING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            ui_small_center: make(
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_FONT_STYLE_NORMAL,
                11.0,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            ui_semibold_center: make(
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                12.0,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            section_title: make(
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                13.5,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            empty_title: make(
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                14.5,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?,
            empty_body: make(
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                12.0,
                DWRITE_WORD_WRAPPING_WRAP,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                false,
            )?,
        })
    }
}

/// Hardware-accelerated Direct2D + DirectWrite renderer for the Windows Sticky Notes–style
/// Manager & Settings UI.
pub struct D2dManagerRenderer {
    d2d_factory: ID2D1Factory,
    dwrite_factory: IDWriteFactory,
    round_stroke: ID2D1StrokeStyle,
    formats: TextFormats,
    rt: Option<ID2D1HwndRenderTarget>,
    brush: Option<ID2D1SolidColorBrush>,
    logo_bitmap: Option<ID2D1Bitmap>,
    cached_hwnd: HWND,
    last_size: (u32, u32),
    last_dpi: u32,
}

impl D2dManagerRenderer {
    pub fn new() -> Result<Self> {
        // SAFETY: Creating a single-threaded Direct2D factory with default options.
        let d2d_factory: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        // SAFETY: Creating a shared DirectWrite factory.
        let dwrite_factory: IDWriteFactory =
            unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };

        let stroke_props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            dashCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 10.0,
            ..Default::default()
        };
        // SAFETY: `d2d_factory` is live and `stroke_props` is a valid stack struct with no dashes.
        let round_stroke = unsafe { d2d_factory.CreateStrokeStyle(&stroke_props, None)? };
        let formats = TextFormats::new(&dwrite_factory)?;

        Ok(Self {
            d2d_factory,
            dwrite_factory,
            round_stroke,
            formats,
            rt: None,
            brush: None,
            logo_bitmap: None,
            cached_hwnd: HWND::default(),
            last_size: (0, 0),
            last_dpi: 0,
        })
    }

    pub fn resize(&mut self, phys_w: u32, phys_h: u32, dpi: u32) {
        if let Some(rt) = &self.rt {
            let safe_dpi_u32 = dpi.max(96);
            let safe_size = (phys_w.max(1), phys_h.max(1));
            // SAFETY: `rt` is a valid live `ID2D1HwndRenderTarget` created by this renderer.
            unsafe {
                if self.last_dpi != safe_dpi_u32 {
                    let safe_dpi = safe_dpi_u32 as f32;
                    rt.SetDpi(safe_dpi, safe_dpi);
                    self.last_dpi = safe_dpi_u32;
                }
                if self.last_size != safe_size {
                    let size = D2D_SIZE_U {
                        width: safe_size.0,
                        height: safe_size.1,
                    };
                    if rt.Resize(&size).is_ok() {
                        self.last_size = safe_size;
                    }
                }
            }
        }
    }

    fn reset_target(&mut self) {
        self.rt = None;
        self.brush = None;
        self.logo_bitmap = None;
        self.last_size = (0, 0);
        self.last_dpi = 0;
    }

    pub fn paint_notes_view(
        &mut self,
        hwnd: HWND,
        phys_w: u32,
        phys_h: u32,
        dpi: u32,
        layout: &NotesViewLayout,
        state: &NotesRenderState<'_>,
    ) -> Result<()> {
        for attempt in 0..2 {
            let (rt, brush, logo) = self.ensure_target(hwnd, phys_w, phys_h, dpi)?;
            // SAFETY: `rt` is valid and `BeginDraw`/`EndDraw` are strictly paired below.
            unsafe {
                rt.BeginDraw();
                rt.Clear(Some(&BG_CANVAS));
            }

            self.draw_notes_scene(&rt, &brush, logo.as_ref(), layout, state);

            // SAFETY: Pairs the `BeginDraw` call directly above on the same `rt`.
            let end_res = unsafe { rt.EndDraw(None, None) };
            match end_res {
                Ok(()) => return Ok(()),
                Err(err) if err.code() == D2DERR_RECREATE_TARGET => {
                    self.reset_target();
                    if attempt == 1 {
                        return Err(err);
                    }
                }
                Err(err) => return Err(err),
            }
        }
        Ok(())
    }

    pub fn paint_settings_view(
        &mut self,
        hwnd: HWND,
        phys_w: u32,
        phys_h: u32,
        dpi: u32,
        layout: &SettingsViewLayout,
        state: &SettingsRenderState<'_>,
    ) -> Result<()> {
        for attempt in 0..2 {
            let (rt, brush, _logo) = self.ensure_target(hwnd, phys_w, phys_h, dpi)?;
            // SAFETY: `rt` is valid and `BeginDraw`/`EndDraw` are strictly paired below.
            unsafe {
                rt.BeginDraw();
                rt.Clear(Some(&BG_CANVAS));
            }

            self.draw_settings_scene(&rt, &brush, layout, state);

            // SAFETY: Pairs the `BeginDraw` call directly above on the same `rt`.
            let end_res = unsafe { rt.EndDraw(None, None) };
            match end_res {
                Ok(()) => return Ok(()),
                Err(err) if err.code() == D2DERR_RECREATE_TARGET => {
                    self.reset_target();
                    if attempt == 1 {
                        return Err(err);
                    }
                }
                Err(err) => return Err(err),
            }
        }
        Ok(())
    }

    fn ensure_target(
        &mut self,
        hwnd: HWND,
        phys_w: u32,
        phys_h: u32,
        dpi: u32,
    ) -> Result<(ID2D1HwndRenderTarget, ID2D1SolidColorBrush, Option<ID2D1Bitmap>)> {
        if self.cached_hwnd != hwnd {
            self.reset_target();
            self.cached_hwnd = hwnd;
        }

        let safe_dpi_u32 = dpi.max(96);
        let safe_dpi = safe_dpi_u32 as f32;
        let safe_size = (phys_w.max(1), phys_h.max(1));
        let size = D2D_SIZE_U {
            width: safe_size.0,
            height: safe_size.1,
        };

        if self.rt.is_none() || self.brush.is_none() {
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
                pixelSize: size,
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            };
            // SAFETY: `hwnd` is supplied by the owning `ManagerWindow` and remains alive while
            // rendering; `rt_props` and `hwnd_props` are valid stack structs.
            let rt = unsafe {
                self.d2d_factory
                    .CreateHwndRenderTarget(&rt_props, &hwnd_props)?
            };
            // SAFETY: Opaque BGRA target supports crisp ClearType text rendering.
            unsafe {
                rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE);
            }
            // SAFETY: `rt` is valid and `TEXT_PRIMARY` is a valid stack color.
            let brush = unsafe { rt.CreateSolidColorBrush(&TEXT_PRIMARY, None)? };

            let bmp_props = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
            };
            // SAFETY: `LOGO_64_BGRA` is a `'static` slice verified at compile time to contain
            // exactly `64 * 64 * 4` premultiplied BGRA bytes matching `size` and `pitch = 64 * 4`.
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
                if self.last_size != safe_size && rt.Resize(&size).is_ok() {
                    self.last_size = safe_size;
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
    ) {
        self.draw_notes_header(rt, brush, logo, layout, state);
        self.draw_search_row(rt, brush, layout, state);
        self.draw_filter_strip(rt, brush, layout, state);

        let clip_rect = to_d2d_rect(layout.viewport_rect);
        // SAFETY: `PushAxisAlignedClip` is strictly paired with `PopAxisAlignedClip` below.
        unsafe {
            rt.PushAxisAlignedClip(&clip_rect, D2D1_ANTIALIAS_MODE_ALIASED);
        }
        if layout.cards.is_empty() {
            self.draw_empty_state(rt, brush, layout.viewport_rect, state.total_notes_count == 0);
        } else {
            for card in &layout.cards {
                if card.rect.bottom < layout.viewport_rect.top - 4.0
                    || card.rect.top > layout.viewport_rect.bottom + 4.0
                {
                    continue;
                }
                self.draw_sticky_card(rt, brush, card, state);
            }
        }
        // SAFETY: Matches `PushAxisAlignedClip` directly above.
        unsafe {
            rt.PopAxisAlignedClip();
        }

        self.draw_scrollbar(rt, brush, layout.scrollbar_thumb, state.hover, state.pressed);
    }

    fn draw_notes_header(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        logo: Option<&ID2D1Bitmap>,
        layout: &NotesViewLayout,
        state: &NotesRenderState<'_>,
    ) {
        fill_rect(rt, brush, layout.header_rect, BG_SURFACE);

        // Left `+` new note button (Microsoft Sticky Notes style).
        self.draw_icon_button(
            rt,
            brush,
            layout.new_note_btn,
            *state.hover == ManagerHit::NewNote,
            *state.pressed == ManagerHit::NewNote,
        );
        self.draw_plus_icon(
            rt,
            brush,
            layout.new_note_btn.center_x(),
            layout.new_note_btn.center_y(),
            6.5,
            TEXT_PRIMARY,
        );

        // Concept 04 logo + brand title.
        if let Some(bmp) = logo {
            let dest = to_d2d_rect(layout.logo_rect);
            // SAFETY: `rt` is inside `BeginDraw`/`EndDraw`, `bmp` belongs to `rt`, and `dest` is
            // a valid DIP rectangle.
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
            fill_round_rect(rt, brush, layout.logo_rect, 5.0, ACCENT_AMBER);
        }
        self.draw_text(
            rt,
            brush,
            "RiNotes",
            &self.formats.brand,
            layout.brand_rect,
            TEXT_PRIMARY,
        );

        // Right gear Settings button.
        self.draw_icon_button(
            rt,
            brush,
            layout.settings_btn,
            *state.hover == ManagerHit::OpenSettings,
            *state.pressed == ManagerHit::OpenSettings,
        );
        self.draw_gear_icon(
            rt,
            brush,
            layout.settings_btn.center_x(),
            layout.settings_btn.center_y(),
            TEXT_SECONDARY,
        );
    }

    fn draw_search_row(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        layout: &NotesViewLayout,
        state: &NotesRenderState<'_>,
    ) {
        fill_rect(rt, brush, layout.search_row_rect, BG_SURFACE);

        let fill = if state.search_focused {
            BG_SURFACE
        } else {
            BG_SEARCH
        };
        fill_round_rect(rt, brush, layout.search_box_rect, 6.0, fill);
        if state.search_focused {
            stroke_round_rect(rt, brush, layout.search_box_rect, 6.0, ACCENT_AMBER_ACTIVE, 1.5);
        } else {
            stroke_round_rect(rt, brush, layout.search_box_rect, 6.0, BORDER_HAIRLINE, 1.0);
        }

        self.draw_magnifier(
            rt,
            brush,
            layout.search_box_rect.left + 16.0,
            layout.search_box_rect.center_y(),
            if state.search_focused {
                TEXT_PRIMARY
            } else {
                TEXT_SECONDARY
            },
        );

        if !state.has_search_text && !state.search_focused {
            self.draw_text(
                rt,
                brush,
                "Tìm kiếm...",
                &self.formats.ui_regular,
                layout.search_edit_rect,
                TEXT_MUTED,
            );
        }

        if let Some(clear) = layout.search_clear_btn {
            let is_hover = *state.hover == ManagerHit::SearchClear;
            let is_press = *state.pressed == ManagerHit::SearchClear;
            if is_hover || is_press {
                fill_circle(
                    rt,
                    brush,
                    clear.center_x(),
                    clear.center_y(),
                    clear.width() * 0.5,
                    if is_press {
                        BG_PRESS_NEUTRAL
                    } else {
                        BG_HOVER_NEUTRAL
                    },
                );
            }
            self.draw_clear_x(rt, brush, clear.center_x(), clear.center_y(), 4.2, TEXT_SECONDARY);
        }
    }

    fn draw_filter_strip(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        layout: &NotesViewLayout,
        state: &NotesRenderState<'_>,
    ) {
        fill_rect(rt, brush, layout.filter_strip_rect, BG_SURFACE);
        draw_line(
            rt,
            brush,
            0.0,
            layout.filter_strip_rect.bottom - 0.5,
            layout.width,
            layout.filter_strip_rect.bottom - 0.5,
            BORDER_HAIRLINE,
            1.0,
            None,
        );

        for (filter, rect, count) in &layout.filter_chips {
            if rect.width() < 20.0 {
                continue;
            }
            let active = *filter == state.filter;
            let hit = ManagerHit::FilterChip(*filter);
            let hover = *state.hover == hit;
            let press = *state.pressed == hit;
            let fill = if active {
                ACCENT_AMBER_SOFT
            } else if press {
                BG_PRESS_NEUTRAL
            } else if hover {
                BG_HOVER_NEUTRAL
            } else {
                BG_SEARCH
            };
            let border = if active {
                ACCENT_AMBER_ACTIVE
            } else {
                BORDER_HAIRLINE
            };
            let fg = if active { TEXT_PRIMARY } else { TEXT_SECONDARY };
            let r = rect.height() * 0.5;
            fill_round_rect(rt, brush, *rect, r, fill);
            stroke_round_rect(rt, brush, *rect, r, border, 1.0);
            let label = format!("{} {}", filter.label(), count);
            self.draw_text(rt, brush, &label, &self.formats.ui_small_center, *rect, fg);
        }

        let hit = ManagerHit::ToggleAllVisibility;
        let hover = *state.hover == hit;
        let press = *state.pressed == hit;
        if hover || press {
            fill_round_rect(
                rt,
                brush,
                layout.toggle_all_btn,
                5.0,
                if press {
                    BG_PRESS_NEUTRAL
                } else {
                    BG_HOVER_NEUTRAL
                },
            );
        }
        self.draw_visibility_icon(
            rt,
            brush,
            layout.toggle_all_btn.center_x(),
            layout.toggle_all_btn.center_y(),
            layout.any_visible_notes,
            TEXT_SECONDARY,
        );
    }

    fn draw_sticky_card(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        card: &StickyCardLayout,
        state: &NotesRenderState<'_>,
    ) {
        let colors = sticky_card_colors(&card.theme);
        let is_hovered = state.hovered_card == Some(card.note_id.as_str());
        let is_selected = state.selected_card == Some(card.note_id.as_str());
        let more_hit = ManagerHit::CardMore(card.note_id.clone());
        let more_hover = *state.hover == more_hit;
        let more_press = *state.pressed == more_hit;
        let color_hit = ManagerHit::CardColor(card.note_id.clone());
        let color_hover = *state.hover == color_hit;
        let color_press = *state.pressed == color_hit;
        let vis_hit = ManagerHit::CardToggleVisibility(card.note_id.clone());
        let vis_hover = *state.hover == vis_hit;
        let vis_press = *state.pressed == vis_hit;
        let show_more = is_hovered || is_selected || more_hover || more_press;

        // Subtle shadow elevation.
        let shadow = RectF::from_xywh(
            card.rect.left,
            card.rect.top + if is_hovered || is_selected { 2.0 } else { 1.0 },
            card.rect.width(),
            card.rect.height(),
        );
        fill_round_rect(
            rt,
            brush,
            shadow,
            CARD_RADIUS_DIP,
            rgba(0, 0, 0, if is_hovered || is_selected { 0.08 } else { 0.04 }),
        );

        // Card pastel body fill.
        fill_round_rect(rt, brush, card.rect, CARD_RADIUS_DIP, colors.body);

        // Crisp 5 DIP saturated top accent bar clipped cleanly to the rounded top corners.
        let strip_clip = to_d2d_rect(RectF::new(
            card.rect.left,
            card.rect.top,
            card.rect.right,
            card.rect.top + CARD_ACCENT_BAR_DIP,
        ));
        // SAFETY: `PushAxisAlignedClip` is strictly paired with `PopAxisAlignedClip` below.
        unsafe {
            rt.PushAxisAlignedClip(&strip_clip, D2D1_ANTIALIAS_MODE_ALIASED);
        }
        fill_round_rect(rt, brush, card.rect, CARD_RADIUS_DIP, colors.strip);
        // SAFETY: Matches `PushAxisAlignedClip` directly above.
        unsafe {
            rt.PopAxisAlignedClip();
        }

        // Card outline.
        let (border_color, border_w) = if is_selected {
            (ACCENT_AMBER_ACTIVE, 1.5)
        } else if is_hovered {
            (rgba(0x20, 0x21, 0x24, 0.32), 1.2)
        } else {
            (colors.border, 1.0)
        };
        stroke_round_rect(rt, brush, card.rect, CARD_RADIUS_DIP, border_color, border_w);

        // Top metadata row below accent bar: timestamp at top-right (left of `⋯` when visible).
        let meta_top = card.rect.top + CARD_ACCENT_BAR_DIP + 4.0;
        let meta_bottom = meta_top + 20.0;
        let ts_text = format_note_timestamp(card.updated_at, state.now_secs);
        let ts_right = if show_more {
            card.more_btn.left - 6.0
        } else {
            card.rect.right - 12.0
        };
        let ts_left = (card.rect.left + 12.0).min(ts_right);
        if ts_right - ts_left > 24.0 {
            let ts_rc = RectF::new(ts_left, meta_top, ts_right, meta_bottom);
            self.draw_text(rt, brush, &ts_text, &self.formats.ui_small_right, ts_rc, TEXT_MUTED);
        }

        if show_more {
            let bg = if more_press {
                rgba(0, 0, 0, 0.14)
            } else if more_hover {
                rgba(0, 0, 0, 0.08)
            } else {
                rgba(255, 255, 255, 0.55)
            };
            fill_round_rect(rt, brush, card.more_btn, 5.0, bg);
            let cy = card.more_btn.center_y();
            let cx = card.more_btn.center_x();
            for dx in [-5.0, 0.0, 5.0] {
                fill_circle(rt, brush, cx + dx, cy, 1.5, TEXT_BODY);
            }
        }

        // Title and preview body (reserves bottom footer strip).
        let text_left = card.rect.left + 12.0;
        let text_right = (card.rect.right - 12.0).max(text_left);
        let title_top = meta_bottom + 2.0;
        let content_bottom = (card.rect.bottom - CARD_FOOTER_HEIGHT_DIP - 4.0).max(title_top);

        if card.is_empty_note {
            let empty_rc = RectF::new(text_left, title_top, text_right, content_bottom);
            self.draw_text(
                rt,
                brush,
                "Ghi chú trống",
                &self.formats.card_empty,
                empty_rc,
                TEXT_MUTED,
            );
        } else {
            let title_h = 36.0_f32.min((content_bottom - title_top).max(0.0));
            let title_rc = RectF::new(text_left, title_top, text_right, title_top + title_h);
            let measured_h = self.draw_text_measured(
                rt,
                brush,
                &card.title,
                &self.formats.card_title,
                title_rc,
                TEXT_PRIMARY,
            );

            if !card.preview.is_empty() {
                let body_top = title_top + measured_h.clamp(16.0_f32.min(title_h), title_h) + 3.0;
                if body_top + 14.0 <= content_bottom {
                    let body_rc = RectF::new(text_left, body_top, text_right, content_bottom);
                    self.draw_text(
                        rt,
                        brush,
                        &card.preview,
                        &self.formats.card_body,
                        body_rc,
                        TEXT_BODY,
                    );
                }
            }
        }

        // Bottom footer: status pill at bottom-left, color dot & eye toggle at bottom-right.
        let footer_top = (card.rect.bottom - CARD_FOOTER_HEIGHT_DIP).max(card.rect.top);
        let footer_bottom = (card.rect.bottom - 2.0).max(footer_top);
        let footer_cy = card.color_btn.center_y();
        let (status_label, dot_color) = match card.visibility {
            Visibility::Expanded => ("Đang mở", DOT_EXPANDED),
            Visibility::RolledUp => ("Cuộn gọn", DOT_ROLLED),
            Visibility::Bubble => ("Bong bóng", DOT_BUBBLE),
            Visibility::Hidden => ("Đang ẩn", DOT_HIDDEN),
        };
        fill_circle(rt, brush, card.rect.left + 14.0, footer_cy, 3.0, dot_color);
        let status_left = card.rect.left + 21.0;
        let status_right = (card.color_btn.left - 6.0).max(status_left);
        if status_right - status_left > 16.0 {
            let status_rc = RectF::new(status_left, footer_top, status_right, footer_bottom);
            self.draw_text(rt, brush, status_label, &self.formats.ui_small, status_rc, TEXT_SECONDARY);
        }

        // Circular pastel Color Dot button.
        if color_hover || color_press {
            fill_circle(
                rt,
                brush,
                card.color_btn.center_x(),
                card.color_btn.center_y(),
                card.color_btn.width() * 0.5,
                rgba(0, 0, 0, if color_press { 0.14 } else { 0.08 }),
            );
        }
        fill_circle(
            rt,
            brush,
            card.color_btn.center_x(),
            card.color_btn.center_y(),
            7.0,
            colors.strip,
        );
        stroke_circle(
            rt,
            brush,
            card.color_btn.center_x(),
            card.color_btn.center_y(),
            7.0,
            rgba(0x20, 0x21, 0x24, 0.28),
            1.0,
        );

        // Direct Eye / Eye-Off visibility toggle button.
        if vis_hover || vis_press {
            fill_circle(
                rt,
                brush,
                card.toggle_vis_btn.center_x(),
                card.toggle_vis_btn.center_y(),
                card.toggle_vis_btn.width() * 0.5,
                rgba(0, 0, 0, if vis_press { 0.14 } else { 0.08 }),
            );
        }
        let is_hidden = card.visibility == Visibility::Hidden;
        self.draw_visibility_icon(
            rt,
            brush,
            card.toggle_vis_btn.center_x(),
            card.toggle_vis_btn.center_y(),
            is_hidden,
            if is_hidden { TEXT_MUTED } else { TEXT_SECONDARY },
        );
    }

    fn draw_empty_state(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        viewport: RectF,
        no_notes_at_all: bool,
    ) {
        let cx = viewport.center_x();
        let cy = viewport.center_y() - 18.0;
        let note_icon = RectF::from_xywh(cx - 22.0, cy - 48.0, 44.0, 44.0);
        let yellow = sticky_card_colors("pastel_yellow");
        fill_round_rect(rt, brush, note_icon, 6.0, yellow.body);
        let clip = to_d2d_rect(RectF::new(
            note_icon.left,
            note_icon.top,
            note_icon.right,
            note_icon.top + 8.0,
        ));
        // SAFETY: Strictly paired with `PopAxisAlignedClip` directly below.
        unsafe {
            rt.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED);
        }
        fill_round_rect(rt, brush, note_icon, 6.0, yellow.strip);
        // SAFETY: Matches `PushAxisAlignedClip` above.
        unsafe {
            rt.PopAxisAlignedClip();
        }
        stroke_round_rect(rt, brush, note_icon, 6.0, yellow.border, 1.2);
        for dy in [18.0, 26.0, 34.0] {
            draw_line(
                rt,
                brush,
                note_icon.left + 9.0,
                note_icon.top + dy,
                note_icon.right - if dy > 30.0 { 16.0 } else { 9.0 },
                note_icon.top + dy,
                yellow.border,
                1.6,
                Some(&self.round_stroke),
            );
        }

        let title = if no_notes_at_all {
            "Chưa có ghi chú nào"
        } else {
            "Không tìm thấy ghi chú phù hợp"
        };
        let subtitle = if no_notes_at_all {
            "Nhấn nút \"+\" ở góc trên bên trái hoặc Ctrl+N để tạo ghi chú đầu tiên."
        } else {
            "Thử từ khóa khác hoặc chuyển bộ lọc sang \"Tất cả\"."
        };
        let title_rc = RectF::from_xywh(
            viewport.left + 20.0,
            cy + 10.0,
            (viewport.width() - 40.0).max(0.0),
            24.0,
        );
        let sub_rc = RectF::from_xywh(
            viewport.left + 28.0,
            cy + 36.0,
            (viewport.width() - 56.0).max(0.0),
            44.0,
        );
        self.draw_text(rt, brush, title, &self.formats.empty_title, title_rc, TEXT_PRIMARY);
        self.draw_text(rt, brush, subtitle, &self.formats.empty_body, sub_rc, TEXT_SECONDARY);
    }

    fn draw_scrollbar(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        thumb: Option<RectF>,
        state_hover: &ManagerHit,
        state_pressed: &ManagerHit,
    ) {
        let Some(thumb) = thumb else {
            return;
        };
        let active =
            *state_hover == ManagerHit::ScrollbarThumb || *state_pressed == ManagerHit::ScrollbarThumb;
        fill_round_rect(
            rt,
            brush,
            thumb,
            thumb.width() * 0.5,
            if active {
                rgba(0x5F, 0x63, 0x68, 0.65)
            } else {
                rgba(0x80, 0x86, 0x8B, 0.36)
            },
        );
    }

    fn draw_settings_scene(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        layout: &SettingsViewLayout,
        state: &SettingsRenderState<'_>,
    ) {
        // Header.
        fill_rect(rt, brush, layout.header_rect, BG_SURFACE);
        draw_line(
            rt,
            brush,
            0.0,
            layout.header_rect.bottom - 0.5,
            layout.width,
            layout.header_rect.bottom - 0.5,
            BORDER_HAIRLINE,
            1.0,
            None,
        );

        let back_hover = *state.hover == ManagerHit::BackToNotes;
        let back_press = *state.pressed == ManagerHit::BackToNotes;
        let back_fill = if back_press {
            BG_PRESS_NEUTRAL
        } else if back_hover {
            BG_HOVER_NEUTRAL
        } else {
            BG_SEARCH
        };
        fill_round_rect(rt, brush, layout.back_btn, 16.0, back_fill);
        self.draw_back_arrow(
            rt,
            brush,
            layout.back_btn.left + 15.0,
            layout.back_btn.center_y(),
            TEXT_PRIMARY,
        );
        let back_text_rc = RectF::new(
            layout.back_btn.left + 25.0,
            layout.back_btn.top,
            layout.back_btn.right - 8.0,
            layout.back_btn.bottom,
        );
        self.draw_text(rt, brush, "Quay lại", &self.formats.ui_semibold, back_text_rc, TEXT_PRIMARY);

        self.draw_text(
            rt,
            brush,
            "Cài đặt",
            &self.formats.brand,
            layout.title_rect,
            TEXT_PRIMARY,
        );

        if state.saved_badge_visible {
            fill_round_rect(rt, brush, layout.saved_badge_rect, 13.0, SUCCESS_BG);
            self.draw_checkmark(
                rt,
                brush,
                layout.saved_badge_rect.right - 15.0,
                layout.saved_badge_rect.center_y(),
                3.8,
                SUCCESS_FG,
            );
            let badge_rc = RectF::new(
                layout.saved_badge_rect.left + 8.0,
                layout.saved_badge_rect.top,
                layout.saved_badge_rect.right - 22.0,
                layout.saved_badge_rect.bottom,
            );
            self.draw_text(rt, brush, "Đã lưu", &self.formats.ui_small_center, badge_rc, SUCCESS_FG);
        }

        // Clipped scrollable Settings body.
        let clip_rect = to_d2d_rect(layout.viewport_rect);
        // SAFETY: `PushAxisAlignedClip` is strictly paired with `PopAxisAlignedClip` below.
        unsafe {
            rt.PushAxisAlignedClip(&clip_rect, D2D1_ANTIALIAS_MODE_ALIASED);
        }

        // Card 1: Khởi động & Nhắc việc.
        self.draw_settings_card(rt, brush, layout.startup_card_rect, "Khởi động & Nhắc việc");
        let startup_label_right = (layout.startup_toggle_rect.left - 12.0)
            .max(layout.startup_card_rect.left + 16.0);
        self.draw_text(
            rt,
            brush,
            "Khởi động cùng Windows",
            &self.formats.ui_regular,
            RectF::new(
                layout.startup_card_rect.left + 16.0,
                layout.startup_card_rect.top + 36.0,
                startup_label_right,
                layout.startup_card_rect.top + 56.0,
            ),
            TEXT_BODY,
        );
        self.draw_text(
            rt,
            brush,
            "Tự động chạy RiNotes khi đăng nhập",
            &self.formats.ui_small,
            RectF::new(
                layout.startup_card_rect.left + 16.0,
                layout.startup_card_rect.top + 56.0,
                startup_label_right,
                layout.startup_card_rect.top + 74.0,
            ),
            TEXT_MUTED,
        );
        self.draw_toggle_switch(rt, brush, layout.startup_toggle_rect, state.settings.launch_on_startup);

        // Card 2: Tự động ẩn ghi chú.
        let ah_enabled = state.settings.auto_hide_enabled;
        self.draw_settings_card(rt, brush, layout.autohide_card_rect, "Tự động ẩn ghi chú");
        self.draw_text(
            rt,
            brush,
            "Tự thu gọn thành bong bóng nổi khi làm việc; tự hiện lại khi trống",
            &self.formats.ui_regular,
            RectF::new(
                layout.autohide_card_rect.left + 16.0,
                layout.autohide_toggle_rect.top,
                (layout.autohide_toggle_rect.left - 12.0)
                    .max(layout.autohide_card_rect.left + 16.0),
                layout.autohide_toggle_rect.bottom,
            ),
            TEXT_BODY,
        );
        self.draw_toggle_switch(rt, brush, layout.autohide_toggle_rect, ah_enabled);

        for (mins, rect) in &layout.autohide_preset_btns {
            let active = ah_enabled && state.settings.auto_hide_minutes == *mins;
            let hit = ManagerHit::SettingAutoHidePreset(*mins);
            let hover = *state.hover == hit;
            let press = *state.pressed == hit;
            let (fill, border, fg) = if !ah_enabled {
                let f = if press {
                    BG_PRESS_NEUTRAL
                } else if hover {
                    BG_HOVER_NEUTRAL
                } else {
                    BG_SEARCH
                };
                (f, BORDER_HAIRLINE, TEXT_DISABLED)
            } else if active {
                (ACCENT_AMBER_SOFT, ACCENT_AMBER_ACTIVE, TEXT_PRIMARY)
            } else if press {
                (BG_PRESS_NEUTRAL, BORDER_SUBTLE, TEXT_PRIMARY)
            } else if hover {
                (BG_HOVER_NEUTRAL, BORDER_SUBTLE, TEXT_PRIMARY)
            } else {
                (BG_SURFACE, BORDER_SUBTLE, TEXT_BODY)
            };
            fill_round_rect(rt, brush, *rect, 6.0, fill);
            stroke_round_rect(rt, brush, *rect, 6.0, border, if active { 1.4 } else { 1.0 });
            let label = format!("{mins}p");
            self.draw_text(rt, brush, &label, &self.formats.ui_semibold_center, *rect, fg);
        }

        let ah_val_text = format!("{}p", state.settings.auto_hide_minutes);
        self.draw_stepper_row(
            rt,
            brush,
            RectF::new(
                layout.autohide_card_rect.left + 16.0,
                layout.autohide_minus_btn.top,
                (layout.autohide_minus_btn.left - 8.0).max(layout.autohide_card_rect.left + 16.0),
                layout.autohide_minus_btn.bottom,
            ),
            "Tùy chỉnh (phút)",
            &ah_val_text,
            layout.autohide_minus_btn,
            layout.autohide_value_rect,
            layout.autohide_plus_btn,
            ManagerHit::SettingAutoHideMinus,
            ManagerHit::SettingAutoHidePlus,
            ah_enabled,
            state,
        );

        // Card 3: Ghi chú mặc định.
        self.draw_settings_card(rt, brush, layout.defaults_card_rect, "Ghi chú mặc định");
        self.draw_text(
            rt,
            brush,
            "Luôn ghim trên cùng",
            &self.formats.ui_regular,
            RectF::new(
                layout.defaults_card_rect.left + 16.0,
                layout.always_on_top_toggle_rect.top,
                (layout.always_on_top_toggle_rect.left - 12.0)
                    .max(layout.defaults_card_rect.left + 16.0),
                layout.always_on_top_toggle_rect.bottom,
            ),
            TEXT_BODY,
        );
        self.draw_toggle_switch(
            rt,
            brush,
            layout.always_on_top_toggle_rect,
            state.settings.default_always_on_top,
        );

        self.draw_stepper_row(
            rt,
            brush,
            RectF::new(
                layout.defaults_card_rect.left + 16.0,
                layout.width_minus_btn.top,
                (layout.width_minus_btn.left - 8.0).max(layout.defaults_card_rect.left + 16.0),
                layout.width_minus_btn.bottom,
            ),
            "Chiều rộng (px)",
            &state.settings.default_width.to_string(),
            layout.width_minus_btn,
            layout.width_value_rect,
            layout.width_plus_btn,
            ManagerHit::SettingWidthMinus,
            ManagerHit::SettingWidthPlus,
            true,
            state,
        );
        self.draw_stepper_row(
            rt,
            brush,
            RectF::new(
                layout.defaults_card_rect.left + 16.0,
                layout.height_minus_btn.top,
                (layout.height_minus_btn.left - 8.0).max(layout.defaults_card_rect.left + 16.0),
                layout.height_minus_btn.bottom,
            ),
            "Chiều cao (px)",
            &state.settings.default_height.to_string(),
            layout.height_minus_btn,
            layout.height_value_rect,
            layout.height_plus_btn,
            ManagerHit::SettingHeightMinus,
            ManagerHit::SettingHeightPlus,
            true,
            state,
        );

        draw_line(
            rt,
            brush,
            layout.defaults_card_rect.left + 16.0,
            layout.opacity_section_divider_y,
            layout.defaults_card_rect.right - 16.0,
            layout.opacity_section_divider_y,
            BORDER_HAIRLINE,
            1.0,
            None,
        );

        let left_x = layout.defaults_card_rect.left + 16.0;
        let left_max_x = (layout.opacity_slider_track.left - 14.0).max(left_x + 40.0);
        self.draw_text(
            rt,
            brush,
            "Màu mặc định",
            &self.formats.ui_small,
            RectF::new(
                left_x,
                layout.opacity_section_divider_y + 8.0,
                left_max_x,
                layout.opacity_section_divider_y + 26.0,
            ),
            TEXT_MUTED,
        );

        for (theme_id, rect) in &layout.theme_swatches {
            let colors = sticky_card_colors(theme_id);
            let selected = state.settings.default_style.theme == *theme_id;
            let hit = ManagerHit::SettingTheme(theme_id.clone());
            let hover = *state.hover == hit;

            if selected || hover {
                let ring = RectF::new(rect.left - 2.5, rect.top - 2.5, rect.right + 2.5, rect.bottom + 2.5);
                stroke_round_rect(
                    rt,
                    brush,
                    ring,
                    8.0,
                    if selected {
                        ACCENT_AMBER_ACTIVE
                    } else {
                        BORDER_SUBTLE
                    },
                    if selected { 1.8 } else { 1.3 },
                );
            }

            fill_round_rect(rt, brush, *rect, 6.0, colors.body);
            let strip_clip = to_d2d_rect(RectF::new(rect.left, rect.top, rect.right, rect.top + 7.0));
            // SAFETY: Strictly paired with `PopAxisAlignedClip` directly below.
            unsafe {
                rt.PushAxisAlignedClip(&strip_clip, D2D1_ANTIALIAS_MODE_ALIASED);
            }
            fill_round_rect(rt, brush, *rect, 6.0, colors.strip);
            // SAFETY: Matches `PushAxisAlignedClip` above.
            unsafe {
                rt.PopAxisAlignedClip();
            }
            stroke_round_rect(rt, brush, *rect, 6.0, colors.border, 1.0);
            if selected {
                self.draw_checkmark(rt, brush, rect.center_x(), rect.center_y() + 2.0, 5.0, TEXT_PRIMARY);
            }
        }

        let opacity_pct = opacity_to_percent(state.settings.default_style.opacity);
        let opacity_label = format!("Độ trong suốt mặc định: {opacity_pct}%");
        self.draw_text(
            rt,
            brush,
            &opacity_label,
            &self.formats.ui_regular,
            RectF::new(
                left_x,
                layout.defaults_card_rect.top + 218.0,
                left_max_x,
                layout.defaults_card_rect.top + 236.0,
            ),
            TEXT_BODY,
        );
        self.draw_text(
            rt,
            brush,
            "Kéo thanh dọc hoặc cuộn chuột",
            &self.formats.ui_small,
            RectF::new(
                left_x,
                layout.defaults_card_rect.top + 237.0,
                left_max_x,
                layout.defaults_card_rect.top + 255.0,
            ),
            TEXT_MUTED,
        );

        let slider_active = *state.hover == ManagerHit::SettingOpacitySlider
            || *state.pressed == ManagerHit::SettingOpacitySlider;
        self.draw_vertical_opacity_slider(
            rt,
            brush,
            layout.opacity_slider_track,
            state.settings.default_style.opacity,
            slider_active,
        );

        // Card 4: Lưu trữ & Lộ trình.
        self.draw_settings_card(rt, brush, layout.storage_card_rect, "Lưu trữ & Lộ trình");
        let dir_rc = RectF::new(
            layout.storage_card_rect.left + 16.0,
            layout.storage_card_rect.top + 38.0,
            layout.storage_card_rect.right - 16.0,
            layout.storage_card_rect.top + 58.0,
        );
        self.draw_text(
            rt,
            brush,
            state.data_dir_display,
            &self.formats.ui_medium,
            dir_rc,
            TEXT_SECONDARY,
        );

        let mut pill_x = layout.storage_card_rect.left + 16.0;
        let pill_y = layout.storage_card_rect.top + 66.0;
        for label in ROADMAP_PILLS {
            let pw = label.chars().count() as f32 * 6.0 + 14.0;
            let prc = RectF::from_xywh(pill_x, pill_y, pw, 22.0);
            if prc.right <= layout.storage_card_rect.right - 12.0 {
                fill_round_rect(rt, brush, prc, 11.0, BG_SEARCH);
                self.draw_text(rt, brush, label, &self.formats.ui_small_center, prc, TEXT_MUTED);
            }
            pill_x = prc.right + 4.0;
        }

        // SAFETY: Matches `PushAxisAlignedClip` above.
        unsafe {
            rt.PopAxisAlignedClip();
        }

        self.draw_scrollbar(rt, brush, layout.scrollbar_thumb, state.hover, state.pressed);
    }

    fn draw_settings_card(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        rect: RectF,
        title: &str,
    ) {
        let shadow = RectF::from_xywh(rect.left, rect.top + 1.0, rect.width(), rect.height());
        fill_round_rect(rt, brush, shadow, 8.0, rgba(0, 0, 0, 0.03));
        fill_round_rect(rt, brush, rect, 8.0, BG_SURFACE);
        stroke_round_rect(rt, brush, rect, 8.0, BORDER_HAIRLINE, 1.0);
        let title_rc = RectF::new(rect.left + 16.0, rect.top + 10.0, rect.right - 16.0, rect.top + 30.0);
        self.draw_text(rt, brush, title, &self.formats.section_title, title_rc, TEXT_PRIMARY);
    }

    fn draw_toggle_switch(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        rect: RectF,
        on: bool,
    ) {
        let fill = if on { ACCENT_AMBER_ACTIVE } else { BORDER_SUBTLE };
        fill_round_rect(rt, brush, rect, rect.height() * 0.5, fill);
        let thumb_r = rect.height() * 0.5 - 3.0;
        let thumb_x = if on {
            rect.right - 3.0 - thumb_r
        } else {
            rect.left + 3.0 + thumb_r
        };
        fill_circle(rt, brush, thumb_x, rect.center_y(), thumb_r, BG_SURFACE);
    }

    fn draw_vertical_opacity_slider(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        track: RectF,
        opacity: u8,
        active: bool,
    ) {
        let radius = track.width() * 0.5;
        fill_round_rect(rt, brush, track, radius, BG_SEARCH);
        stroke_round_rect(
            rt,
            brush,
            track,
            radius,
            if active {
                ACCENT_AMBER_ACTIVE
            } else {
                BORDER_SUBTLE
            },
            if active { 1.6 } else { 1.0 },
        );

        let pad = 3.0_f32;
        let inner_left = track.left + pad;
        let inner_right = (track.right - pad).max(inner_left + 1.0);
        let inner_top = track.top + pad;
        let inner_bottom = (track.bottom - pad).max(inner_top + 1.0);
        let inner_w = inner_right - inner_left;
        let inner_h = inner_bottom - inner_top;
        let inner_r = inner_w * 0.5;

        let ratio = opacity_to_ratio(opacity);
        let fill_h =
            (inner_w + (inner_h - inner_w).max(0.0) * ratio).clamp(inner_w.min(inner_h), inner_h);
        let fill_rc = RectF::new(inner_left, inner_bottom - fill_h, inner_right, inner_bottom);
        fill_round_rect(
            rt,
            brush,
            fill_rc,
            inner_r,
            if active {
                ACCENT_AMBER_ACTIVE
            } else {
                ACCENT_AMBER
            },
        );

        // Phone-volume-style horizontal grip notch near the top of the active bar.
        let grip_w = (inner_w * 0.52).max(10.0);
        let grip_h = 3.0_f32;
        let grip_left = inner_left + (inner_w - grip_w) * 0.5;
        let grip_top = (fill_rc.top + 8.0).min(fill_rc.bottom - grip_h - 6.0);
        if grip_top > inner_top + 2.0 {
            let grip_rc = RectF::from_xywh(grip_left, grip_top, grip_w, grip_h);
            fill_round_rect(rt, brush, grip_rc, grip_h * 0.5, rgba(0xFF, 0xFF, 0xFF, 0.88));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_stepper_row(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        label_rc: RectF,
        label: &str,
        value: &str,
        minus_rc: RectF,
        val_rc: RectF,
        plus_rc: RectF,
        minus_hit: ManagerHit,
        plus_hit: ManagerHit,
        enabled: bool,
        state: &SettingsRenderState<'_>,
    ) {
        self.draw_text(
            rt,
            brush,
            label,
            &self.formats.ui_regular,
            label_rc,
            if enabled { TEXT_BODY } else { TEXT_DISABLED },
        );
        self.draw_stepper_button(
            rt,
            brush,
            minus_rc,
            false,
            enabled,
            *state.hover == minus_hit,
            *state.pressed == minus_hit,
        );
        fill_round_rect(rt, brush, val_rc, 6.0, BG_SEARCH);
        self.draw_text(
            rt,
            brush,
            value,
            &self.formats.ui_semibold_center,
            val_rc,
            if enabled { TEXT_PRIMARY } else { TEXT_DISABLED },
        );
        self.draw_stepper_button(
            rt,
            brush,
            plus_rc,
            true,
            enabled,
            *state.hover == plus_hit,
            *state.pressed == plus_hit,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_stepper_button(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        rect: RectF,
        is_plus: bool,
        enabled: bool,
        hover: bool,
        press: bool,
    ) {
        let fill = if press {
            BG_PRESS_NEUTRAL
        } else if hover {
            BG_HOVER_NEUTRAL
        } else if enabled {
            BG_SURFACE
        } else {
            BG_SEARCH
        };
        let border = if enabled { BORDER_SUBTLE } else { BORDER_HAIRLINE };
        let fg = if enabled { TEXT_PRIMARY } else { TEXT_DISABLED };
        fill_round_rect(rt, brush, rect, 6.0, fill);
        stroke_round_rect(rt, brush, rect, 6.0, border, 1.0);
        let cx = rect.center_x();
        let cy = rect.center_y();
        draw_line(rt, brush, cx - 5.0, cy, cx + 5.0, cy, fg, 1.6, Some(&self.round_stroke));
        if is_plus {
            draw_line(rt, brush, cx, cy - 5.0, cx, cy + 5.0, fg, 1.6, Some(&self.round_stroke));
        }
    }

    fn draw_icon_button(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        rect: RectF,
        hover: bool,
        press: bool,
    ) {
        if hover || press {
            fill_round_rect(
                rt,
                brush,
                rect,
                6.0,
                if press {
                    BG_PRESS_NEUTRAL
                } else {
                    BG_HOVER_NEUTRAL
                },
            );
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
        let _ = self.draw_text_measured(rt, brush, text, format, rect, color);
    }

    fn draw_text_measured(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        text: &str,
        format: &IDWriteTextFormat,
        rect: RectF,
        color: D2D1_COLOR_F,
    ) -> f32 {
        if rect.width() <= 0.5 || rect.height() <= 0.5 || text.is_empty() {
            return 0.0;
        }
        let utf16: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: `dwrite_factory` and `format` are live; `utf16` lives across all calls below.
        let Ok(layout) = (unsafe {
            self.dwrite_factory
                .CreateTextLayout(&utf16, format, rect.width(), rect.height())
        }) else {
            return 0.0;
        };
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: `layout` is valid and `metrics` is a writable stack struct.
        let measured_h = unsafe {
            if layout.GetMetrics(&mut metrics).is_ok() {
                metrics.height
            } else {
                0.0
            }
        };
        // SAFETY: `rt`, `brush`, and `layout` are valid; `D2D1_DRAW_TEXT_OPTIONS_CLIP` bounds
        // glyphs cleanly to `rect`.
        unsafe {
            brush.SetColor(&color);
            rt.DrawTextLayout(
                pt(rect.left, rect.top),
                &layout,
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
        measured_h
    }

    fn draw_plus_icon(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        r: f32,
        color: D2D1_COLOR_F,
    ) {
        draw_line(rt, brush, cx - r, cy, cx + r, cy, color, 1.9, Some(&self.round_stroke));
        draw_line(rt, brush, cx, cy - r, cx, cy + r, color, 1.9, Some(&self.round_stroke));
    }

    fn draw_magnifier(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        color: D2D1_COLOR_F,
    ) {
        stroke_circle(rt, brush, cx - 1.5, cy - 1.5, 4.8, color, 1.5);
        draw_line(
            rt,
            brush,
            cx + 2.0,
            cy + 2.0,
            cx + 5.5,
            cy + 5.5,
            color,
            1.6,
            Some(&self.round_stroke),
        );
    }

    fn draw_clear_x(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        r: f32,
        color: D2D1_COLOR_F,
    ) {
        draw_line(rt, brush, cx - r, cy - r, cx + r, cy + r, color, 1.5, Some(&self.round_stroke));
        draw_line(rt, brush, cx + r, cy - r, cx - r, cy + r, color, 1.5, Some(&self.round_stroke));
    }

    fn draw_gear_icon(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        color: D2D1_COLOR_F,
    ) {
        stroke_circle(rt, brush, cx, cy, 4.8, color, 1.7);
        stroke_circle(rt, brush, cx, cy, 2.0, color, 1.3);
        for i in 0..8 {
            let angle = (i as f32) * std::f32::consts::FRAC_PI_4;
            let (sin_a, cos_a) = angle.sin_cos();
            draw_line(
                rt,
                brush,
                cx + cos_a * 5.2,
                cy + sin_a * 5.2,
                cx + cos_a * 7.6,
                cy + sin_a * 7.6,
                color,
                1.8,
                Some(&self.round_stroke),
            );
        }
    }

    fn draw_back_arrow(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        color: D2D1_COLOR_F,
    ) {
        draw_line(rt, brush, cx - 5.0, cy, cx + 5.0, cy, color, 1.7, Some(&self.round_stroke));
        draw_line(rt, brush, cx - 5.0, cy, cx - 0.8, cy - 4.2, color, 1.7, Some(&self.round_stroke));
        draw_line(rt, brush, cx - 5.0, cy, cx - 0.8, cy + 4.2, color, 1.7, Some(&self.round_stroke));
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
        // SAFETY: `self.d2d_factory` is live and produces an owned `ID2D1PathGeometry`.
        if let Ok(geom) = unsafe { self.d2d_factory.CreatePathGeometry() }
            // SAFETY: `geom` is freshly created and its returned sink is closed before drawing.
            && let Ok(sink) = unsafe { geom.Open() }
        {
            // SAFETY: Valid open sink matching figure begin/end and close lifecycle.
            unsafe {
                sink.BeginFigure(pt(cx - 6.8, cy), D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                    point1: pt(cx, cy - 5.4),
                    point2: pt(cx + 6.8, cy),
                });
                sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                    point1: pt(cx, cy + 5.4),
                    point2: pt(cx - 6.8, cy),
                });
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                let _ = sink.Close();
                brush.SetColor(&color);
                rt.DrawGeometry(&geom, brush, 1.35, Some(&self.round_stroke));
            }
        }
        fill_circle(rt, brush, cx, cy, 1.9, color);
        if hidden {
            draw_line(
                rt,
                brush,
                cx - 5.8,
                cy + 5.0,
                cx + 5.8,
                cy - 5.0,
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

fn fill_rect(
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    rect: RectF,
    color: D2D1_COLOR_F,
) {
    let d2d = to_d2d_rect(rect);
    // SAFETY: `rt` and `brush` are live during `BeginDraw`..`EndDraw`.
    unsafe {
        brush.SetColor(&color);
        rt.FillRectangle(&d2d, brush);
    }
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
    // SAFETY: `rt` and `brush` are live during `BeginDraw`..`EndDraw`; optional `style` borrows
    // a live `ID2D1StrokeStyle` for this call.
    unsafe {
        brush.SetColor(&color);
        rt.DrawLine(pt(x0, y0), pt(x1, y1), brush, width, style);
    }
}
